use aes_gcm::aead::{Aead, KeyInit, Nonce};
use aes_gcm::Aes128Gcm;
use axum::extract::{Path as RoutePath, State as RouteState};
use axum::http::{HeaderMap, StatusCode as RouteStatus};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use futures_util::{SinkExt, StreamExt};
use hkdf::Hkdf;
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use p256::{PublicKey, SecretKey};
use rcord_db::Db;
use rcord_proto::e2ee::{decode_base64url, encode_base64url};
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::relay::{RelayDownlink, RelayKind, RelayUplink};
use rcord_server::config::Config;
use rcord_server::push::{public_point, random_secret};
use rcord_server::state::AppState;
use rcord_server::storage::unfurl::{Network, Outbound};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::Sha256;
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(350);
const REFRESH: Duration = Duration::from_millis(900);
const PASSWORD: &str = "correct horse battery";
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;

#[derive(Default)]
struct Remote {
    blog_version: u8,
    ignore_etag: bool,
    flaky_broken: bool,
    empty_filled: bool,
    not_modified: usize,
    pushes: Vec<Delivered>,
}

#[derive(Clone)]
struct Delivered {
    endpoint: String,
    authorization: String,
    encoding: String,
    ttl: String,
    body: Vec<u8>,
}

type Shared = Arc<Mutex<Remote>>;

struct TestServer {
    http: String,
    relay: String,
    gateway: String,
    client: Client,
    state: AppState,
    remote: Shared,
    files: PathBuf,
}

struct Account {
    token: String,
    id: Snowflake,
}

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

fn item(id: &str, title: &str) -> String {
    format!(
        "<item><title>{title}</title><link>https://feeds.example.test/{id}</link><guid>{id}</guid><description>&lt;p&gt;Contenu de {title}&lt;/p&gt;</description></item>"
    )
}

fn rss(title: &str, items: &[String]) -> String {
    format!(
        "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>{title}</title>{}</channel></rss>",
        items.concat()
    )
}

fn blog_body(version: u8) -> String {
    let mut items = vec![item("deux", "Deuxième"), item("un", "Premier")];
    if version >= 2 {
        items.insert(0, item("trois", "Troisième"));
    }
    if version >= 3 {
        items.insert(0, item("quatre", "Quatrième zutalors"));
        items.insert(0, item("cinq", "Cinquième"));
    }
    rss("Blog", &items)
}

async fn blog(RouteState(remote): RouteState<Shared>, headers: HeaderMap) -> impl IntoResponse {
    let mut remote = remote.lock().expect("remote");
    let version = remote.blog_version.max(1);
    let etag = format!("\"v{version}\"");
    let matches = headers
        .get("if-none-match")
        .and_then(|value| value.to_str().ok())
        == Some(etag.as_str());
    if matches && !remote.ignore_etag {
        remote.not_modified += 1;
        return (RouteStatus::NOT_MODIFIED, [("etag", etag)], String::new());
    }
    (RouteStatus::OK, [("etag", etag)], blog_body(version))
}

async fn releases() -> impl IntoResponse {
    (
        [("content-type", "application/atom+xml")],
        "<?xml version=\"1.0\"?><feed xmlns=\"http://www.w3.org/2005/Atom\"><title>Release notes from r</title><entry><id>tag:github.com,2008:Repository/1/v1.0.0</id><title>v1.0.0</title><link rel=\"alternate\" href=\"https://github.com/o/r/releases/tag/v1.0.0\"/></entry></feed>",
    )
}

async fn flaky(RouteState(remote): RouteState<Shared>) -> impl IntoResponse {
    if remote.lock().expect("remote").flaky_broken {
        return (RouteStatus::INTERNAL_SERVER_ERROR, String::new());
    }
    (RouteStatus::OK, rss("Instable", &[item("x", "X")]))
}

async fn empty(RouteState(remote): RouteState<Shared>) -> impl IntoResponse {
    if remote.lock().expect("remote").empty_filled {
        rss("Vide", &[item("premier", "Enfin un article")])
    } else {
        rss("Vide", &[])
    }
}

async fn many(RoutePath(name): RoutePath<String>) -> impl IntoResponse {
    rss(&format!("Flux {name}"), &[item(&name, &name)])
}

async fn private_redirect() -> impl IntoResponse {
    (
        RouteStatus::FOUND,
        [("location", "https://127.0.0.1/latest/meta-data")],
    )
}

async fn push_service(
    RouteState(remote): RouteState<Shared>,
    RoutePath(id): RoutePath<String>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> impl IntoResponse {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
            .to_string()
    };
    remote.lock().expect("remote").pushes.push(Delivered {
        endpoint: id,
        authorization: header("authorization"),
        encoding: header("content-encoding"),
        ttl: header("ttl"),
        body: body.to_vec(),
    });
    RouteStatus::CREATED
}

async fn spawn_remote() -> (Shared, SocketAddr) {
    let remote: Shared = Arc::new(Mutex::new(Remote {
        blog_version: 1,
        ..Remote::default()
    }));
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("remote port");
    let address = listener.local_addr().expect("remote address");
    let app = axum::Router::new()
        .route("/blog/feed.xml", get(blog))
        .route("/o/r/releases.atom", get(releases))
        .route("/flaky.xml", get(flaky))
        .route("/empty.xml", get(empty))
        .route("/many/{name}", get(many))
        .route("/redirect-private", get(private_redirect))
        .route("/push/{id}", post(push_service))
        .with_state(remote.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (remote, address)
}

fn config_in(root: &std::path::Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "chat.example.test".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: String::new(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: rcord_server::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: rcord_server::config::DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-j35-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

async fn spawn_server(label: &str) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    let config = config_in(&files);
    let db = Db::connect(&config.database_url).await.expect("database");
    let (remote, address) = spawn_remote().await;
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    state.outbound = Arc::new(Outbound::new(Network::pinned([
        ("feeds.example.test", address),
        ("github.com", address),
        ("push.example.test", address),
    ])));
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    let app = rcord_server::app::router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    let addr = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    TestServer {
        http: format!("http://{addr}"),
        relay: format!("ws://{addr}/api/v1/voice/relay"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        state,
        remote,
        files,
    }
}

impl TestServer {
    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.send(Method::GET, path, Some(&account.token), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.send(Method::DELETE, path, Some(&account.token), None)
            .await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .send(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn guild_with(&self, owner: &Account, name: &str, members: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "invite: {invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "join: {joined}");
        }
        guild_id
    }

    async fn channel(&self, owner: &Account, guild_id: Snowflake, body: Value) -> Snowflake {
        let (status, channel) = self
            .post(&format!("/guilds/{guild_id}/channels"), owner, body)
            .await;
        assert_eq!(status, StatusCode::OK, "channel: {channel}");
        channel["id"].snowflake().expect("channel id")
    }

    async fn text_channel(&self, owner: &Account, guild_id: Snowflake) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "channels: {channels}");
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .and_then(|channel| channel["id"].snowflake())
            .expect("text channel")
    }

    async fn messages(&self, account: &Account, channel_id: Snowflake) -> Vec<Value> {
        let (status, listed) = self
            .get(&format!("/channels/{channel_id}/messages"), account)
            .await;
        assert_eq!(status, StatusCode::OK, "history: {listed}");
        listed.as_array().cloned().unwrap_or_default()
    }

    fn pushes(&self) -> Vec<Delivered> {
        self.remote.lock().expect("remote").pushes.clone()
    }

    async fn pushes_after(&self, count: usize) -> Vec<Delivered> {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            let pushes = self.pushes();
            if pushes.len() > count {
                return pushes;
            }
            assert!(
                tokio::time::Instant::now() < deadline,
                "no push after {count}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

struct Relay {
    socket: Socket,
    controls: VecDeque<Value>,
    frames: VecDeque<Vec<u8>>,
    closed: bool,
}

impl Relay {
    async fn open(server: &TestServer, account: &Account) -> Relay {
        let (mut socket, _) = connect_async(&server.relay).await.expect("relay upgrade");
        socket
            .send(Message::Text(
                json!({ "op": "hello", "token": account.token })
                    .to_string()
                    .into(),
            ))
            .await
            .expect("hello");
        let mut relay = Relay {
            socket,
            controls: VecDeque::new(),
            frames: VecDeque::new(),
            closed: false,
        };
        relay.control("ready").await;
        relay
    }

    async fn pump(&mut self, wait: Duration) -> bool {
        if self.closed {
            return false;
        }
        match tokio::time::timeout(wait, self.socket.next()).await {
            Err(_) => false,
            Ok(Some(Ok(Message::Text(text)))) => {
                self.controls
                    .push_back(serde_json::from_str(&text).expect("control json"));
                true
            }
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                self.frames.push_back(bytes.to_vec());
                true
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) => {
                self.closed = true;
                false
            }
            Ok(Some(Ok(_))) => true,
        }
    }

    async fn control(&mut self, op: &str) -> Value {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            if let Some(at) = self.controls.iter().position(|message| message["op"] == op) {
                let found = self.controls.remove(at).expect("queued control");
                self.controls.drain(..at);
                return found;
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(!left.is_zero() && !self.closed, "no {op} message");
            self.pump(left).await;
        }
    }

    async fn say(&mut self, message: Value) {
        self.socket
            .send(Message::Text(message.to_string().into()))
            .await
            .expect("control message");
    }

    async fn push_audio(&mut self, stamp: u64) {
        let frame = RelayUplink {
            kind: RelayKind::Audio,
            flags: 0,
            timestamp_us: stamp,
            payload: &[7, 7, 7],
        }
        .encode();
        self.socket
            .send(Message::Binary(frame.into()))
            .await
            .expect("media frame");
    }

    async fn heard_from(&mut self) -> Snowflake {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            if let Some(frame) = self.frames.pop_front() {
                return RelayDownlink::parse(&frame).expect("downlink").sender;
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(!left.is_zero() && !self.closed, "no media frame");
            self.pump(left).await;
        }
    }

    async fn silent(&mut self) -> bool {
        let deadline = tokio::time::Instant::now() + QUIET;
        loop {
            if !self.frames.is_empty() {
                self.frames.clear();
                return false;
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() || self.closed {
                return true;
            }
            self.pump(left).await;
        }
    }
}

async fn next_frame(socket: &mut Socket) -> Value {
    loop {
        let message = tokio::time::timeout(WAIT, socket.next())
            .await
            .expect("gateway activity before timeout")
            .and_then(Result::ok)
            .expect("gateway still open");
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).expect("gateway json");
        }
    }
}

async fn dispatch_where(socket: &mut Socket, event: &str, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn connect(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

fn ids(value: &Value) -> Vec<Snowflake> {
    value
        .as_array()
        .map(|items| items.iter().filter_map(JsonId::snowflake).collect())
        .unwrap_or_default()
}

#[tokio::test]
async fn a_stage_keeps_listeners_silent_until_a_moderator_promotes_them() {
    let server = spawn_server("stage").await;
    let host = server.register("host_j35").await;
    let guest = server.register("guest_j35").await;
    let other = server.register("other_j35").await;
    let guild_id = server
        .guild_with(&host, "Conférences", &[&guest, &other])
        .await;
    let stage_id = server
        .channel(&host, guild_id, json!({ "name": "Scène", "kind": "stage" }))
        .await;
    let (status, listed) = server
        .get(&format!("/guilds/{guild_id}/channels"), &guest)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(listed
        .as_array()
        .expect("channels")
        .iter()
        .any(|channel| channel["kind"] == "stage" && channel["id"].snowflake() == Some(stage_id)));
    let mut watcher = connect(&server, &host).await;

    for account in [&host, &guest, &other] {
        let (status, joined) = server
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild_id, "channel_id": stage_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "stage join: {joined}");
        assert_eq!(
            joined["mode"], "sfu",
            "a stage never negotiates peer-to-peer"
        );
    }
    let staged = dispatch_where(&mut watcher, "STAGE_STATE_UPDATE", |data| {
        ids(&data["listeners"]).len() == 2
    })
    .await;
    assert_eq!(ids(&staged["speakers"]), [host.id]);
    let (status, stage) = server
        .get(&format!("/channels/{stage_id}/stage"), &guest)
        .await;
    assert_eq!(status, StatusCode::OK, "stage: {stage}");
    assert_eq!(ids(&stage["speakers"]), [host.id]);
    assert!(ids(&stage["listeners"]).contains(&guest.id));

    let mut host_relay = Relay::open(&server, &host).await;
    let mut guest_relay = Relay::open(&server, &guest).await;
    host_relay
        .say(json!({ "op": "status", "webrtc": false }))
        .await;
    guest_relay
        .say(json!({ "op": "status", "webrtc": false }))
        .await;
    tokio::time::sleep(REFRESH).await;
    guest_relay.push_audio(1_000).await;
    assert!(
        host_relay.silent().await,
        "a listener is muted by the server"
    );
    host_relay.push_audio(1_500).await;
    assert_eq!(guest_relay.heard_from().await, host.id);

    let (status, refused) = server
        .send(
            Method::PATCH,
            "/voice/state",
            Some(&guest.token),
            Some(json!({ "self_video": true })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(refused["code"], 40070);
    let (status, refused) = server
        .post(
            &format!("/channels/{stage_id}/stage/speakers/{}", guest.id),
            &other,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, raised) = server
        .post(
            &format!("/channels/{stage_id}/stage/request-speak"),
            &guest,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "raise hand: {raised}");
    assert_eq!(raised["requests"][0]["user_id"].snowflake(), Some(guest.id));
    let hand = dispatch_where(&mut watcher, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(guest.id) && data["request_to_speak_at"].is_u64()
    })
    .await;
    assert_eq!(hand["stage_role"], "listener");

    let (status, promoted) = server
        .post(
            &format!("/channels/{stage_id}/stage/speakers/{}", guest.id),
            &host,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "promote: {promoted}");
    assert!(ids(&promoted["speakers"]).contains(&guest.id));
    assert!(promoted["requests"]
        .as_array()
        .expect("requests")
        .is_empty());
    dispatch_where(&mut watcher, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(guest.id) && data["stage_role"] == "speaker"
    })
    .await;
    tokio::time::sleep(REFRESH).await;
    guest_relay.push_audio(2_000).await;
    assert_eq!(
        host_relay.heard_from().await,
        guest.id,
        "speakers are routed"
    );

    let (status, demoted) = server
        .delete(
            &format!("/channels/{stage_id}/stage/speakers/{}", guest.id),
            &host,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "demote: {demoted}");
    assert!(ids(&demoted["listeners"]).contains(&guest.id));
    tokio::time::sleep(REFRESH).await;
    guest_relay.push_audio(3_000).await;
    assert!(
        host_relay.silent().await,
        "back in the audience, muted again"
    );

    server
        .post(
            &format!("/channels/{stage_id}/stage/request-speak"),
            &guest,
            json!({}),
        )
        .await;
    let (status, declined) = server
        .delete(
            &format!("/channels/{stage_id}/stage/requests/{}", guest.id),
            &host,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "decline: {declined}");
    assert!(declined["requests"]
        .as_array()
        .expect("requests")
        .is_empty());

    let (status, topic) = server
        .send(
            Method::PATCH,
            &format!("/channels/{stage_id}/stage"),
            Some(&host.token),
            Some(json!({ "topic": "  Questions   ouvertes " })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "topic: {topic}");
    assert_eq!(topic["topic"], "Questions ouvertes");
    let (status, _) = server
        .send(
            Method::PATCH,
            &format!("/channels/{stage_id}/stage"),
            Some(&guest.token),
            Some(json!({ "topic": "Pirate" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, stepped) = server
        .delete(
            &format!("/channels/{stage_id}/stage/speakers/{}", host.id),
            &host,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "step down: {stepped}");
    assert!(ids(&stepped["listeners"]).contains(&host.id));
    drop(watcher);
    let _ = std::fs::remove_dir_all(&server.files);
}

#[tokio::test]
async fn a_server_exports_its_structure_and_clones_without_messages_or_secrets() {
    let server = spawn_server("template").await;
    let owner = server.register("owner_j35t").await;
    let cloner = server.register("cloner_j35t").await;
    let guild_id = server.guild_with(&owner, "Atelier", &[]).await;
    let text_id = server.text_channel(&owner, guild_id).await;
    let category_id = server
        .channel(
            &owner,
            guild_id,
            json!({ "name": "Projets", "kind": "category" }),
        )
        .await;
    let forum_id = server
        .channel(
            &owner,
            guild_id,
            json!({ "name": "idées", "kind": "forum", "parent_id": category_id.to_string() }),
        )
        .await;
    let stage_id = server
        .channel(
            &owner,
            guild_id,
            json!({ "name": "Amphi", "kind": "stage", "parent_id": category_id.to_string() }),
        )
        .await;
    let (status, _) = server
        .send(
            Method::PATCH,
            &format!("/channels/{stage_id}/stage"),
            Some(&owner.token),
            Some(json!({ "topic": "Démo du vendredi" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, role) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &owner,
            json!({ "name": "Mentor", "color": 3447003, "permissions": 8192 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "role: {role}");
    let role_id = role["id"].snowflake().expect("role id");
    let (status, overwrite) = server
        .send(
            Method::PUT,
            &format!("/channels/{forum_id}/overwrites/{role_id}"),
            Some(&owner.token),
            Some(json!({ "target_kind": "role", "allow": 2 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "overwrite: {overwrite}");
    let (status, rule) = server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            &owner,
            json!({
                "name": "Gros mots",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["zut"] },
                "actions": [{ "type": "block_message" }, { "type": "send_alert", "channel_id": text_id.to_string() }],
                "exempt_role_ids": [role_id.to_string()]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "automod: {rule}");
    let (status, automation) = server
        .post(
            &format!("/guilds/{guild_id}/automations"),
            &owner,
            json!({
                "name": "Accueil",
                "trigger": { "type": "member_join" },
                "actions": [{ "type": "assign_role", "role_id": role_id.to_string() }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "automation: {automation}");
    let (status, webhook) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &owner,
            json!({ "channel_id": text_id.to_string(), "name": "Déploiements" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "webhook: {webhook}");
    let webhook_token = webhook["token"]
        .as_str()
        .expect("webhook token")
        .to_string();
    let (status, _) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &owner,
            json!({ "content": "message très confidentiel" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, refused) = server
        .get(&format!("/guilds/{guild_id}/template"), &cloner)
        .await;
    assert!(
        status == StatusCode::FORBIDDEN || status == StatusCode::NOT_FOUND,
        "{status} {refused}"
    );
    let (status, template) = server
        .get(&format!("/guilds/{guild_id}/template"), &owner)
        .await;
    assert_eq!(status, StatusCode::OK, "export: {template}");
    assert_eq!(template["format"], "rcord_template_v1");
    let wire = template.to_string();
    let identifiers =
        [guild_id, text_id, role_id, owner.id, forum_id, stage_id].map(|id| id.to_string());
    let mut secrets: Vec<&str> = vec![
        "message très confidentiel",
        webhook_token.as_str(),
        "Déploiements",
        "password",
        "token",
    ];
    secrets.extend(identifiers.iter().map(String::as_str));
    for secret in secrets {
        assert!(!wire.contains(secret), "{secret} leaked: {wire}");
    }
    assert_eq!(template["channels"].as_array().expect("channels").len(), 5);

    let (status, clone) = server
        .post("/guilds/from-template", &cloner, template.clone())
        .await;
    assert_eq!(status, StatusCode::OK, "clone: {clone}");
    let clone_id = clone["id"].snowflake().expect("clone id");
    assert_ne!(clone_id, guild_id);
    assert_eq!(clone["name"], "Atelier");
    assert_eq!(clone["owner_id"].snowflake(), Some(cloner.id));
    let (status, channels) = server
        .get(&format!("/guilds/{clone_id}/channels"), &cloner)
        .await;
    assert_eq!(status, StatusCode::OK);
    let channels = channels.as_array().expect("cloned channels").clone();
    let named = |name: &str| {
        channels
            .iter()
            .find(|channel| channel["name"] == name)
            .cloned()
            .unwrap_or_else(|| panic!("{name} missing from {channels:?}"))
    };
    let category = named("Projets");
    assert_eq!(named("idées")["kind"], "forum");
    assert_eq!(named("idées")["parent_id"], category["id"]);
    let amphi = named("Amphi");
    assert_eq!(amphi["kind"], "stage");
    assert_eq!(amphi["parent_id"], category["id"]);
    let amphi_id = amphi["id"].snowflake().expect("cloned stage");
    assert_ne!(amphi_id, stage_id);
    let (status, stage) = server
        .get(&format!("/channels/{amphi_id}/stage"), &cloner)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stage["topic"], "Démo du vendredi");
    let cloned_text = channels
        .iter()
        .find(|channel| channel["kind"] == "text")
        .and_then(|channel| channel["id"].snowflake())
        .expect("cloned text");
    assert!(server.messages(&cloner, cloned_text).await.is_empty());
    let (status, roles) = server
        .get(&format!("/guilds/{clone_id}/roles"), &cloner)
        .await;
    assert_eq!(status, StatusCode::OK);
    let mentor = roles
        .as_array()
        .expect("roles")
        .iter()
        .find(|role| role["name"] == "Mentor")
        .cloned()
        .expect("cloned role");
    assert_eq!(mentor["color"], 3447003);
    let mentor_id = mentor["id"].snowflake().expect("mentor id");
    assert_ne!(mentor_id, role_id);
    let (status, overwrites) = server
        .get(&format!("/guilds/{clone_id}/overwrites"), &cloner)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(overwrites
        .as_array()
        .expect("overwrites")
        .iter()
        .any(|overwrite| overwrite["target_id"].snowflake() == Some(mentor_id)));
    let (status, rules) = server
        .get(&format!("/guilds/{clone_id}/automod/rules"), &cloner)
        .await;
    assert_eq!(status, StatusCode::OK);
    let rule = &rules[0];
    assert_eq!(
        rule["actions"][1]["channel_id"].snowflake(),
        Some(cloned_text)
    );
    assert_eq!(ids(&rule["exempt_role_ids"]), [mentor_id]);
    let (status, automations) = server
        .get(&format!("/guilds/{clone_id}/automations"), &cloner)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        automations[0]["actions"][0]["role_id"].snowflake(),
        Some(mentor_id)
    );
    let (status, hooks) = server
        .get(&format!("/guilds/{clone_id}/webhooks"), &cloner)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(hooks.as_array().expect("webhooks").is_empty());

    let mut tampered = template.clone();
    tampered["messages"] = json!([{ "content": "x" }]);
    let (status, invalid) = server
        .post("/guilds/from-template", &cloner, tampered)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");
    assert_eq!(invalid["code"], 40071);
    let mut dangling = template.clone();
    dangling["channels"][1]["parent_id"] = json!("424242");
    let (status, invalid) = server
        .post("/guilds/from-template", &cloner, dangling)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}");
    let huge = json!({
        "format": "rcord_template_v1",
        "guild": { "name": "X", "description": "y".repeat(600 * 1024) }
    });
    let (status, _) = server.post("/guilds/from-template", &cloner, huge).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
    let _ = std::fs::remove_dir_all(&server.files);
}

#[tokio::test]
async fn feeds_post_new_items_once_and_refuse_private_addresses() {
    let server = spawn_server("feeds").await;
    let admin = server.register("admin_j35f").await;
    let member = server.register("member_j35f").await;
    let guild_id = server.guild_with(&admin, "Veille", &[&member]).await;
    let text_id = server.text_channel(&admin, guild_id).await;
    let feeds_path = format!("/guilds/{guild_id}/feeds");
    let create = |url: &str| json!({ "channel_id": text_id.to_string(), "url": url });

    let (status, _) = server
        .post(
            &feeds_path,
            &member,
            create("https://feeds.example.test/blog/feed.xml"),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, blog) = server
        .post(
            &feeds_path,
            &admin,
            create("https://feeds.example.test/blog/feed.xml"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "blog: {blog}");
    assert_eq!(blog["title"], "Blog");
    assert_eq!(blog["kind"], "rss");
    let blog_id = blog["id"].snowflake().expect("feed id");
    let (status, github) = server
        .post(&feeds_path, &admin, create("https://github.com/o/r"))
        .await;
    assert_eq!(status, StatusCode::OK, "github: {github}");
    assert_eq!(github["kind"], "github_releases");
    assert_eq!(
        github["normalized_url"],
        "https://github.com/o/r/releases.atom"
    );

    for refused in [
        "http://127.0.0.1/feed.xml",
        "https://127.0.0.1/feed.xml",
        "https://169.254.169.254/latest/meta-data",
        "https://[::1]/feed",
        "file:///etc/passwd",
    ] {
        let (status, error) = server.post(&feeds_path, &admin, create(refused)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {error}");
        assert_eq!(error["code"], 40072, "{refused}: {error}");
    }
    let (status, error) = server
        .post(
            &feeds_path,
            &admin,
            create("https://feeds.example.test/redirect-private"),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    assert_eq!(error["code"], 40074);
    assert!(error["message"]
        .as_str()
        .unwrap_or_default()
        .contains("public"));

    assert!(
        server.messages(&admin, text_id).await.is_empty(),
        "no backlog"
    );
    let check = format!("{feeds_path}/{blog_id}/check");
    let (status, unchanged) = server.post(&check, &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{unchanged}");
    assert_eq!(unchanged["not_modified"], true);
    assert_eq!(server.remote.lock().expect("remote").not_modified, 1);

    server.remote.lock().expect("remote").blog_version = 2;
    let (status, fresh) = server.post(&check, &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{fresh}");
    assert_eq!(fresh["posted"], 1);
    let history = server.messages(&member, text_id).await;
    assert_eq!(history.len(), 1);
    let posted = &history[0];
    assert_eq!(posted["app"]["feed_id"].snowflake(), Some(blog_id));
    assert_eq!(posted["app"]["embeds"][0]["title"], "Troisième");
    assert_eq!(
        posted["app"]["embeds"][0]["url"],
        "https://feeds.example.test/trois"
    );
    assert!(posted["app"]["embeds"][0]["footer"]["text"]
        .as_str()
        .unwrap_or_default()
        .starts_with("FLUX"));
    assert_eq!(
        posted["app"]["embeds"][0]["description"],
        "Contenu de Troisième"
    );

    let (status, again) = server.post(&check, &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["not_modified"], true);
    server.remote.lock().expect("remote").ignore_etag = true;
    let (status, replayed) = server.post(&check, &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{replayed}");
    assert_eq!(replayed["posted"], 0);
    assert_eq!(
        server.messages(&admin, text_id).await.len(),
        1,
        "zero duplicates"
    );

    let (status, rule) = server
        .post(
            &format!("/guilds/{guild_id}/automod/rules"),
            &admin,
            json!({
                "name": "Mot interdit",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["zutalors"] },
                "actions": [{ "type": "block_message" }]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "automod: {rule}");
    {
        let mut remote = server.remote.lock().expect("remote");
        remote.blog_version = 3;
        remote.ignore_etag = false;
    }
    let (status, screened) = server.post(&check, &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{screened}");
    assert_eq!(
        screened["posted"], 1,
        "the refused item is skipped, its neighbour posted"
    );
    let titles: Vec<String> = server
        .messages(&admin, text_id)
        .await
        .iter()
        .map(|message| {
            message["app"]["embeds"][0]["title"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect();
    assert!(
        titles.iter().any(|title| title == "Cinquième"),
        "{titles:?}"
    );
    assert!(
        !titles.iter().any(|title| title.contains("zutalors")),
        "{titles:?}"
    );
    server.remote.lock().expect("remote").ignore_etag = true;
    let (status, replay) = server.post(&check, &admin, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{replay}");
    assert_eq!(replay["posted"], 0, "a skipped item is never replayed");
    assert_eq!(server.messages(&admin, text_id).await.len(), 2);

    let (status, empty) = server
        .post(
            &feeds_path,
            &admin,
            create("https://feeds.example.test/empty.xml"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    let empty_id = empty["id"].snowflake().expect("empty feed");
    server.remote.lock().expect("remote").empty_filled = true;
    let checked = rcord_server::feeds::check(&server.state, empty_id)
        .await
        .expect("empty feed check");
    assert_eq!(
        checked.posted, 1,
        "a feed added while empty posts its first article"
    );

    let (status, flaky) = server
        .post(
            &feeds_path,
            &admin,
            create("https://feeds.example.test/flaky.xml"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{flaky}");
    let flaky_id = flaky["id"].snowflake().expect("flaky id");
    server.remote.lock().expect("remote").flaky_broken = true;
    for _ in 0..10 {
        assert!(rcord_server::feeds::check(&server.state, flaky_id)
            .await
            .is_err());
    }
    let (status, listed) = server.get(&feeds_path, &admin).await;
    assert_eq!(status, StatusCode::OK);
    let flaky = listed
        .as_array()
        .expect("feeds")
        .iter()
        .find(|feed| feed["id"].snowflake() == Some(flaky_id))
        .cloned()
        .expect("flaky listed");
    assert_eq!(flaky["disabled"], true);
    assert_eq!(flaky["error_count"], 10);
    let (status, _) = server
        .post(&format!("{feeds_path}/{flaky_id}/check"), &admin, json!({}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    for index in 0..6 {
        let (status, created) = server
            .post(
                &feeds_path,
                &admin,
                create(&format!("https://feeds.example.test/many/{index}")),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{index}: {created}");
    }
    let (status, overflow) = server
        .post(
            &feeds_path,
            &admin,
            create("https://feeds.example.test/many/overflow"),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{overflow}");
    assert_eq!(overflow["code"], 40073);
    let (status, _) = server
        .delete(&format!("{feeds_path}/{blog_id}"), &admin)
        .await;
    assert_eq!(status, StatusCode::OK);
    let _ = std::fs::remove_dir_all(&server.files);
}

#[tokio::test]
async fn a_feed_left_on_a_forum_or_media_channel_fails_visibly_and_stops_without_posting() {
    let server = spawn_server("feeds-forum").await;
    let admin = server.register("admin_j35ff").await;
    let guild_id = server.guild_with(&admin, "Veille des forums", &[]).await;
    let text_id = server.text_channel(&admin, guild_id).await;
    let forum_id = server
        .channel(
            &admin,
            guild_id,
            json!({ "name": "debats", "kind": "forum" }),
        )
        .await;
    let media_id = server
        .channel(
            &admin,
            guild_id,
            json!({ "name": "affiches", "kind": "media" }),
        )
        .await;
    let feeds_path = format!("/guilds/{guild_id}/feeds");
    let blog = "https://feeds.example.test/blog/feed.xml";
    let mut refusals = Vec::new();
    for target in [forum_id, media_id] {
        let (status, refused) = server
            .post(
                &feeds_path,
                &admin,
                json!({ "channel_id": target.to_string(), "url": blog }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
        refusals.push(refused);
    }
    assert_eq!(refusals[0], refusals[1]);
    assert_eq!(
        refusals[0]["message"],
        "channel_id must name a text channel of this server"
    );
    let (status, created) = server
        .post(
            &feeds_path,
            &admin,
            json!({ "channel_id": text_id.to_string(), "url": blog }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let feed_id = created["id"].snowflake().expect("feed id");
    for target in [forum_id, media_id] {
        let (status, moved) = server
            .send(
                Method::PATCH,
                &format!("{feeds_path}/{feed_id}"),
                Some(&admin.token),
                Some(json!({ "channel_id": target.to_string() })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{moved}");
        assert_eq!(moved, refusals[0]);
    }
    let pool = &server.state.db.pool;
    let posted_in = |channel: Snowflake| async move {
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM messages WHERE channel_id = ?")
            .bind(channel.as_u64() as i64)
            .fetch_one(pool)
            .await
            .expect("count")
    };
    let mut failures = 0;
    for (target, version) in [(forum_id, 2), (media_id, 3)] {
        sqlx::query("UPDATE channel_feeds SET channel_id = ? WHERE id = ?")
            .bind(target.as_u64() as i64)
            .bind(feed_id.as_u64() as i64)
            .execute(pool)
            .await
            .expect("a row written before the refusal existed");
        server.remote.lock().expect("remote").blog_version = version;
        for _ in 0..5 {
            let outcome = rcord_server::feeds::check(&server.state, feed_id).await;
            assert_eq!(
                outcome.err().as_deref(),
                Some("the target channel no longer exists")
            );
            failures += 1;
            let (status, listed) = server.get(&feeds_path, &admin).await;
            assert_eq!(status, StatusCode::OK, "{listed}");
            assert_eq!(listed[0]["error_count"], failures, "{listed}");
            assert_eq!(
                listed[0]["last_error"], "the target channel no longer exists",
                "{listed}"
            );
            assert_eq!(listed[0]["disabled"], failures >= 10, "{listed}");
        }
        assert_eq!(posted_in(target).await, 0);
    }
    let (status, stopped) = server
        .post(&format!("{feeds_path}/{feed_id}/check"), &admin, json!({}))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{stopped}");
    assert_eq!(posted_in(text_id).await, 0);
    let (status, moved) = server
        .send(
            Method::PATCH,
            &format!("{feeds_path}/{feed_id}"),
            Some(&admin.token),
            Some(json!({ "channel_id": text_id.to_string(), "enabled": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    assert_eq!(moved["disabled"], false, "{moved}");
    let (status, resumed) = server
        .post(&format!("{feeds_path}/{feed_id}/check"), &admin, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{resumed}");
    assert!(posted_in(text_id).await > 0, "{resumed}");
    let _ = std::fs::remove_dir_all(&server.files);
}

fn decrypt(body: &[u8], secret: &SecretKey, auth: &[u8]) -> Value {
    assert_eq!(&body[16..20], 4096u32.to_be_bytes());
    assert_eq!(body[20], 65);
    let salt = &body[..16];
    let server_key = &body[21..86];
    let shared =
        secret.diffie_hellman(&PublicKey::from_sec1_bytes(server_key).expect("server key"));
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(&public_point(secret));
    info.extend_from_slice(server_key);
    let mut ikm = [0u8; 32];
    Hkdf::<Sha256>::new(Some(auth), shared.raw_secret_bytes().as_slice())
        .expand(&info, &mut ikm)
        .expect("ikm");
    let content = Hkdf::<Sha256>::new(Some(salt), &ikm);
    let mut cek = [0u8; 16];
    let mut nonce = [0u8; 12];
    content
        .expand(b"Content-Encoding: aes128gcm\0", &mut cek)
        .expect("cek");
    content
        .expand(b"Content-Encoding: nonce\0", &mut nonce)
        .expect("nonce");
    let plain = Aes128Gcm::new_from_slice(&cek)
        .expect("cipher")
        .decrypt(&Nonce::<Aes128Gcm>::from(nonce), &body[86..])
        .expect("decrypted record");
    assert_eq!(plain.last(), Some(&2));
    serde_json::from_slice(&plain[..plain.len() - 1]).expect("payload json")
}

fn verify_vapid(authorization: &str, public_key: &str) {
    let (token, key) = authorization
        .strip_prefix("vapid t=")
        .and_then(|rest| rest.split_once(", k="))
        .expect("vapid authorization");
    assert_eq!(key, public_key);
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 3);
    let claims: Value =
        serde_json::from_slice(&decode_base64url(parts[1]).expect("claims")).expect("claims json");
    assert_eq!(claims["aud"], "https://push.example.test");
    assert_eq!(claims["sub"], "https://chat.example.test");
    let signature =
        Signature::from_slice(&decode_base64url(parts[2]).expect("signature")).expect("raw r||s");
    VerifyingKey::from_sec1_bytes(&decode_base64url(public_key).expect("public key"))
        .expect("verifying key")
        .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
        .expect("valid ES256 signature");
}

#[tokio::test]
async fn web_push_subscriptions_deliver_encrypted_payloads_that_respect_preferences() {
    let server = spawn_server("push").await;
    let alice = server.register("alice_j35p").await;
    let bob = server.register("bob_j35p").await;
    let guild_id = server.guild_with(&alice, "Notifs", &[&bob]).await;
    let text_id = server.text_channel(&alice, guild_id).await;

    let (status, key) = server.get("/push/vapid-public-key", &bob).await;
    assert_eq!(status, StatusCode::OK, "{key}");
    let public_key = key["public_key"].as_str().expect("vapid key").to_string();
    let raw_key = decode_base64url(&public_key).expect("decoded key");
    assert_eq!((raw_key.len(), raw_key[0]), (65, 0x04));
    let (_, again) = server.get("/push/vapid-public-key", &alice).await;
    assert_eq!(again["public_key"], public_key.as_str());

    let secret = random_secret();
    let auth = [9u8; 16];
    let keys = json!({
        "p256dh": encode_base64url(&public_point(&secret)),
        "auth": encode_base64url(&auth)
    });
    for refused in [
        "http://push.example.test/push/bob",
        "https://127.0.0.1/push/bob",
        "https://169.254.169.254/push/bob",
        "not a url",
    ] {
        let (status, error) = server
            .post(
                "/push/subscribe",
                &bob,
                json!({ "endpoint": refused, "keys": keys }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {error}");
        assert_eq!(error["code"], 40075, "{refused}");
    }
    let (status, error) = server
        .post(
            "/push/subscribe",
            &bob,
            json!({
                "endpoint": "https://push.example.test/push/bob",
                "keys": { "p256dh": "AAAA", "auth": "AAAA" }
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{error}");
    assert_eq!(error["code"], 40076);
    let (status, subscribed) = server
        .post(
            "/push/subscribe",
            &bob,
            json!({
                "endpoint": "https://push.example.test/push/bob",
                "expirationTime": null,
                "keys": keys
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{subscribed}");
    assert_eq!(subscribed["subscriptions"], 1);
    let (status, _) = server
        .post(
            "/push/subscribe",
            &alice,
            json!({ "endpoint": "https://push.example.test/push/bob", "keys": keys }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "an endpoint belongs to one account"
    );

    let (status, dm) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = dm["id"].snowflake().expect("dm id");
    let (status, sent) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "Salut Bob, tu viens ce soir ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let message_id = sent["id"].snowflake().expect("message id");
    let pushes = server.pushes_after(0).await;
    let delivered = &pushes[0];
    assert_eq!(delivered.endpoint, "bob");
    assert_eq!(delivered.encoding, "aes128gcm");
    assert_eq!(delivered.ttl, "3600");
    verify_vapid(&delivered.authorization, &public_key);
    let payload = decrypt(&delivered.body, &secret, &auth);
    assert_eq!(payload["title"], "alice_j35p");
    assert_eq!(payload["body"], "Salut Bob, tu viens ce soir ?");
    assert_eq!(
        payload["url"],
        format!("/channels/@me/{dm_id}/{message_id}")
    );
    assert_eq!(payload["tag"], format!("dm-{dm_id}"));

    let (status, _) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "@silent message discret" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .send(
            Method::PUT,
            "/users/@me/status",
            Some(&bob.token),
            Some(json!({ "status": "dnd" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "Tu dors ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(
        server.pushes().len(),
        1,
        "silent messages and DND send nothing"
    );
    let (status, _) = server
        .send(
            Method::PUT,
            "/users/@me/status",
            Some(&bob.token),
            Some(json!({ "status": "online" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &alice,
            json!({ "content": "Bonne nouvelle pour tout le monde" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(
        server.pushes().len(),
        1,
        "plain channel chatter stays quiet"
    );
    let (status, mention) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &alice,
            json!({ "content": format!("<@{}> regarde ça", bob.id) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{mention}");
    let pushes = server.pushes_after(1).await;
    let mentioned = decrypt(&pushes[1].body, &secret, &auth);
    assert!(mentioned["title"]
        .as_str()
        .unwrap_or_default()
        .ends_with("#general"));
    assert_eq!(
        mentioned["url"],
        format!(
            "/channels/{guild_id}/{text_id}/{}",
            mention["id"].as_str().expect("message id")
        )
    );

    let (status, muted) = server
        .send(
            Method::PATCH,
            "/users/@me/settings",
            Some(&bob.token),
            Some(json!({ "notifications": [{ "scope": "channel", "scope_id": text_id.to_string(), "level": "mentions", "muted_until": 9_999_999_999i64 }] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{muted}");
    let (status, _) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &alice,
            json!({ "content": format!("<@{}> encore", bob.id) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(server.pushes().len(), 2, "a muted channel sends nothing");

    let (status, gone) = server
        .send(
            Method::DELETE,
            "/push/subscribe",
            Some(&bob.token),
            Some(json!({ "endpoint": "https://push.example.test/push/bob" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{gone}");
    assert_eq!(gone["subscriptions"], 0);
    let (status, _) = server
        .send(
            Method::DELETE,
            "/push/subscribe",
            Some(&bob.token),
            Some(json!({ "endpoint": "https://push.example.test/push/bob" })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "Plus personne ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(
        server.pushes().len(),
        2,
        "unsubscribed devices hear nothing"
    );
    let _ = std::fs::remove_dir_all(&server.files);
}
