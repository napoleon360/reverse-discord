use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::gateway::{CLOSE_HEARTBEAT_TIMEOUT, CLOSE_SESSION_LAGGED};
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::gateway::dispatcher::GatewayEvent;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const METRICS_TOKEN: &str = "j15-e2e-metrics-token-0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_HEARTBEAT: u64 = 1;
const OP_IDENTIFY: u64 = 2;
const OP_VOICE_SIGNAL: u64 = 12;
const OP_RESUME: u64 = 6;
const OP_RECONNECT: u64 = 7;
const OP_INVALID_SESSION: u64 = 9;
const OP_HELLO: u64 = 10;
const OP_HEARTBEAT_ACK: u64 = 11;
const JAVASCRIPT_SAFE_INTEGER_MAX: u64 = (1 << 53) - 1;
const UNKNOWN_ID: Snowflake = Snowflake::from_u64(424_242);

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    state: AppState,
    files: PathBuf,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.files);
    }
}

struct Account {
    token: String,
    id: Snowflake,
}

fn scratch() -> PathBuf {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-j1-{}-{}-{stamp}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

fn test_config() -> Config {
    let data_dir = scratch();
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: format!(
            "sqlite://{}?mode=rwc",
            data_dir
                .join("rcord.db")
                .to_string_lossy()
                .replace('\\', "/")
        ),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 16,
        voice_token_secret: String::new(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server() -> TestServer {
    spawn_configured(test_config()).await
}

async fn spawn_configured(config: Config) -> TestServer {
    let files = config.data_dir.clone();
    let db = Db::connect(&config.database_url).await.expect("database");
    let mut state = AppState::new(db, config);
    state.http = std::sync::Arc::new(rcord_server::config::HttpPolicy {
        metrics_token: rcord_server::config::MetricsToken::parse(METRICS_TOKEN)
            .expect("metrics token"),
        ..rcord_server::config::HttpPolicy::default()
    });
    let worker = crate::common::next_worker();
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
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        state,
        files,
    }
}

fn bits(permissions: Permissions) -> u64 {
    permissions.bits()
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "correct horse battery" }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.url(path))
            .bearer_auth(&account.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn put(&self, path: &str, account: &Account, body: Option<Value>) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, body).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn create_invite(
        &self,
        inviter: &Account,
        guild_id: Snowflake,
        options: Value,
    ) -> String {
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), inviter, options)
            .await;
        assert_eq!(status, StatusCode::OK);
        invite["code"].as_str().expect("invite code").to_string()
    }

    async fn join(&self, guest: &Account, code: &str) -> StatusCode {
        self.post(&format!("/invites/{code}"), guest, json!({}))
            .await
            .0
    }

    async fn create_guild(&self, owner: &Account, name: &str, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK);
        let guild_id = guild["id"].snowflake().expect("guild id");
        if !guests.is_empty() {
            let code = self.create_invite(owner, guild_id, json!({})).await;
            for guest in guests {
                assert_eq!(self.join(guest, &code).await, StatusCode::OK);
            }
        }
        guild_id
    }

    async fn channels(&self, account: &Account, guild_id: Snowflake) -> Vec<Value> {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels.as_array().expect("channel list").clone()
    }

    async fn channel_of_kind(
        &self,
        account: &Account,
        guild_id: Snowflake,
        kind: &str,
    ) -> Snowflake {
        self.channels(account, guild_id)
            .await
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("channel of the requested kind")
    }

    async fn create_channel(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
        kind: &str,
        parent_id: Option<Snowflake>,
    ) -> Value {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": kind, "parent_id": parent_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "create {name}");
        channel
    }

    async fn send_message(
        &self,
        author: &Account,
        channel_id: Snowflake,
        content: &str,
    ) -> Snowflake {
        let (status, message) = self
            .post(
                &format!("/channels/{channel_id}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "send {content}");
        message["id"].snowflake().expect("message id")
    }

    async fn metric(&self, name: &str) -> u64 {
        let text = self
            .client
            .get(format!("{}/metrics", self.http))
            .bearer_auth(METRICS_TOKEN)
            .send()
            .await
            .expect("metrics request")
            .text()
            .await
            .expect("metrics body");
        text.lines()
            .find(|line| line.starts_with(&format!("{name} ")))
            .and_then(|line| line.rsplit(' ').next())
            .and_then(|value| value.parse().ok())
            .expect("metric sample")
    }
}

async fn next_message(socket: &mut Socket) -> Option<Message> {
    tokio::time::timeout(FRAME_TIMEOUT, socket.next())
        .await
        .expect("gateway activity before timeout")
        .and_then(Result::ok)
}

async fn next_frame(socket: &mut Socket) -> Value {
    loop {
        let message = next_message(socket).await.expect("gateway still open");
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).expect("gateway json");
        }
    }
}

async fn next_dispatch(socket: &mut Socket, event: &str) -> Value {
    loop {
        let frame = any_dispatch(socket).await;
        if frame["t"] == event {
            return frame;
        }
    }
}

async fn any_dispatch(socket: &mut Socket) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH {
            return frame;
        }
    }
}

fn posted_in(frames: &[Value]) -> Vec<Snowflake> {
    frames
        .iter()
        .filter(|frame| frame["t"] == "MESSAGE_CREATE")
        .filter_map(|frame| frame["d"]["id"].snowflake())
        .collect()
}

fn resumptions_in(frames: &[Value]) -> usize {
    frames
        .iter()
        .filter(|frame| frame["t"] == "RESUMED")
        .count()
}

fn assert_unbroken(frames: &[Value], after: u64) {
    let numbers: Vec<Option<u64>> = frames.iter().map(|frame| frame["s"].as_u64()).collect();
    let expected: Vec<Option<u64>> = (after + 1..).take(frames.len()).map(Some).collect();
    assert_eq!(numbers, expected);
}

async fn dispatches_until(socket: &mut Socket, event: &str) -> Vec<Value> {
    let mut seen = Vec::new();
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] != OP_DISPATCH {
            continue;
        }
        let reached = frame["t"] == event;
        seen.push(frame);
        if reached {
            return seen;
        }
    }
}

async fn frames_until_close(socket: &mut Socket) -> (Vec<Value>, Option<u16>) {
    let mut frames = Vec::new();
    loop {
        match next_message(socket).await {
            Some(Message::Text(text)) => {
                frames.push(serde_json::from_str(&text).expect("gateway json"));
            }
            Some(Message::Close(frame)) => {
                return (frames, frame.map(|close| u16::from(close.code)));
            }
            Some(_) => {}
            None => return (frames, None),
        }
    }
}

async fn send_op(socket: &mut Socket, op: u64, data: Value) {
    let frame = json!({ "op": op, "d": data });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("gateway send");
}

async fn open_gateway(server: &TestServer) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    let hello = next_frame(&mut socket).await;
    assert_eq!(hello["op"], OP_HELLO);
    (socket, hello)
}

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = open_gateway(server).await;
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

fn ids_of(list: &[Value], pointer: &str) -> Vec<Snowflake> {
    list.iter()
        .filter_map(|entry| entry.pointer(pointer).and_then(JsonId::snowflake))
        .collect()
}

fn is_decimal_string(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|raw| !raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit()))
}

fn channel_named<'a>(channels: &'a [Value], name: &str) -> &'a Value {
    channels
        .iter()
        .find(|channel| channel["name"] == name)
        .expect("channel with the requested name")
}

#[tokio::test]
async fn identifiers_travel_as_strings_and_are_accepted_in_both_forms() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    assert!(alice.id.as_u64() > JAVASCRIPT_SAFE_INTEGER_MAX);

    let (status, me) = server.get("/users/me", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["id"], json!(alice.id.to_string()));
    assert!(is_decimal_string(&me["id"]));

    let guild_id = server.create_guild(&alice, "Identifiants", &[&bob]).await;
    let (status, guild) = server.get(&format!("/guilds/{guild_id}"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(is_decimal_string(&guild["id"]));
    assert!(is_decimal_string(&guild["owner_id"]));
    assert_eq!(guild["owner_id"].snowflake(), Some(alice.id));

    let channels = server.channels(&alice, guild_id).await;
    for channel in &channels {
        assert!(is_decimal_string(&channel["id"]));
        assert_eq!(channel["guild_id"], json!(guild_id.to_string()));
        assert!(channel["parent_id"].is_null());
        assert!(channel["position"].is_u64());
    }
    let text_id = server.channel_of_kind(&alice, guild_id, "text").await;
    let voice_id = server.channel_of_kind(&alice, guild_id, "voice").await;

    let messages_path = format!("/channels/{text_id}/messages");
    let (status, first) = server
        .post(&messages_path, &alice, json!({ "content": "premier" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let first_id = first["id"].snowflake().expect("message id");
    assert!(is_decimal_string(&first["channel_id"]));
    assert!(is_decimal_string(&first["author_id"]));
    assert!(first["reply_to"].is_null());

    let (status, as_string) = server
        .post(
            &messages_path,
            &bob,
            json!({ "content": "réponse en chaîne", "reply_to": first_id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(as_string["reply_to"], json!(first_id.to_string()));
    let (status, as_number) = server
        .post(
            &messages_path,
            &bob,
            json!({ "content": "réponse en nombre", "reply_to": first_id.as_u64() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(as_number["reply_to"], json!(first_id.to_string()));
    for malformed in [json!("abc"), json!("-5"), json!(1.5), json!(true)] {
        let (status, _) = server
            .post(
                &messages_path,
                &bob,
                json!({ "content": "refusé", "reply_to": malformed }),
            )
            .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    }

    let (status, history) = server
        .get(
            &format!(
                "{messages_path}?limit=2&before={}",
                as_number["id"].snowflake().expect("id")
            ),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids_of(history.as_array().expect("history"), "/id"),
        [first_id, as_string["id"].snowflake().expect("id")]
    );

    let (status, _) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id.as_u64(), "channel_id": voice_id.as_u64() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, joined) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id.to_string(), "channel_id": voice_id.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(joined["guild_id"], json!(guild_id.to_string()));
    assert_eq!(joined["channel_id"], json!(voice_id.to_string()));
    assert!(joined["ssrc"].is_u64());

    let (status, direct) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id.to_string(), bob.id.as_u64()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(is_decimal_string(&direct["id"]));
    assert_eq!(
        ids_of(direct["recipients"].as_array().expect("recipients"), "/id"),
        [alice.id, bob.id]
    );
    let (status, _) = server
        .post("/dms", &alice, json!({ "recipient_ids": ["bob"] }))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, pending) = server
        .post("/friends", &alice, json!({ "user_id": bob.id.to_string() }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pending["user"]["id"], json!(bob.id.to_string()));

    let (mut alice_ws, ready) = connect_as(&server, &alice).await;
    assert_eq!(ready["d"]["user"]["id"], json!(alice.id.to_string()));
    assert_eq!(ready["d"]["guilds"][0]["id"], json!(guild_id.to_string()));
    assert!(ready["d"]["guilds"][0]["icon_url"].is_null());
    for channel in ready["d"]["channels"].as_array().expect("ready channels") {
        assert!(is_decimal_string(&channel["id"]));
        assert!(is_decimal_string(&channel["guild_id"]));
    }
    for presence in ready["d"]["presences"].as_array().expect("presences") {
        assert!(is_decimal_string(&presence["user_id"]));
        assert!(is_decimal_string(&presence["guild_id"]));
    }
    let voice_states = ready["d"]["voice_states"].as_array().expect("voice states");
    assert_eq!(voice_states.len(), 2);
    for voice_state in voice_states {
        assert!(is_decimal_string(&voice_state["user_id"]));
        assert_eq!(voice_state["channel_id"], json!(voice_id.to_string()));
    }
    let occupied_since = voice_states[0]["occupied_since"]
        .as_u64()
        .expect("occupancy start");
    assert!(occupied_since > 1_700_000_000_000);
    assert_eq!(voice_states[1]["occupied_since"], json!(occupied_since));
    assert!(ready["s"].is_u64());

    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    send_op(
        &mut bob_ws,
        OP_VOICE_SIGNAL,
        json!({ "user_id": alice.id.to_string(), "kind": "offer", "sdp": "v=0 chaîne" }),
    )
    .await;
    let offer = next_dispatch(&mut alice_ws, "VOICE_SIGNAL").await;
    assert_eq!(offer["d"]["user_id"], json!(bob.id.to_string()));
    assert_eq!(offer["d"]["guild_id"], json!(guild_id.to_string()));
    assert_eq!(offer["d"]["sdp"], "v=0 chaîne");
    send_op(
        &mut bob_ws,
        OP_VOICE_SIGNAL,
        json!({ "user_id": alice.id.as_u64(), "kind": "offer", "sdp": "v=0 nombre" }),
    )
    .await;
    let offer = next_dispatch(&mut alice_ws, "VOICE_SIGNAL").await;
    assert_eq!(offer["d"]["sdp"], "v=0 nombre");

    let message_id = server.send_message(&bob, text_id, "temps réel").await;
    let created = next_dispatch(&mut alice_ws, "MESSAGE_CREATE").await;
    assert_eq!(created["d"]["id"], json!(message_id.to_string()));
    assert_eq!(created["d"]["channel_id"], json!(text_id.to_string()));
    assert_eq!(created["d"]["guild_id"], json!(guild_id.to_string()));
    assert_eq!(created["d"]["author_id"], json!(bob.id.to_string()));
}

#[tokio::test]
async fn guilds_are_updated_transferred_and_deleted_by_the_right_people() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server
        .create_guild(&alice, "Atelier", &[&bob, &carol])
        .await;
    let guild_path = format!("/guilds/{guild_id}");
    let text_id = server.channel_of_kind(&alice, guild_id, "text").await;
    server
        .send_message(&alice, text_id, "avant la fermeture")
        .await;
    let code = server.create_invite(&alice, guild_id, json!({})).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;

    let rename = json!({ "name": "  Atelier Rust " });
    let (status, _) = server.patch(&guild_path, &bob, rename.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.patch(&guild_path, &dave, rename.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, renamed) = server.patch(&guild_path, &alice, rename).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["name"], "Atelier Rust");
    assert_eq!(renamed["owner_id"].snowflake(), Some(alice.id));
    assert!(renamed["icon_url"].is_null());
    let updated = next_dispatch(&mut bob_ws, "GUILD_UPDATE").await;
    assert_eq!(updated["d"]["id"].snowflake(), Some(guild_id));
    assert_eq!(updated["d"]["name"], "Atelier Rust");

    for rejected in [
        json!({}),
        json!({ "name": "   " }),
        json!({ "name": "a".repeat(65) }),
        json!({ "icon_url": "javascript:alert(1)" }),
        json!({ "icon_url": "https://cdn.example.org/atelier.png" }),
    ] {
        let (status, _) = server.patch(&guild_path, &alice, rejected).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, fetched) = server.get(&guild_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["name"], "Atelier Rust");
    assert!(fetched["icon_url"].is_null());
    let (status, cleared) = server
        .patch(&guild_path, &alice, json!({ "icon_url": null }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(cleared["icon_url"].is_null());
    let (status, listed) = server.get("/guilds", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["name"], "Atelier Rust");

    let owner_path = format!("{guild_path}/owner");
    let to_bob = json!({ "user_id": bob.id });
    let (status, _) = server.put(&owner_path, &bob, Some(to_bob.clone())).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.put(&owner_path, &dave, Some(to_bob.clone())).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .put(&owner_path, &alice, Some(json!({ "user_id": alice.id })))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .put(&owner_path, &alice, Some(json!({ "user_id": dave.id })))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.delete(&guild_path, &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, transferred) = server.put(&owner_path, &alice, Some(to_bob)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(transferred["owner_id"].snowflake(), Some(bob.id));
    for socket in [&mut bob_ws, &mut carol_ws] {
        let mut handed_over = next_dispatch(socket, "GUILD_UPDATE").await;
        while handed_over["d"]["owner_id"].snowflake() != Some(bob.id) {
            handed_over = next_dispatch(socket, "GUILD_UPDATE").await;
        }
        assert_eq!(handed_over["d"]["id"].snowflake(), Some(guild_id));
    }

    let (status, _) = server
        .patch(&guild_path, &alice, json!({ "name": "Reprise" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.delete(&guild_path, &alice).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .put(&owner_path, &alice, Some(json!({ "user_id": carol.id })))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, granted) = server
        .get(&format!("/channels/{text_id}/permissions"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        granted["permissions"].as_u64(),
        Some(bits(Permissions::all()))
    );
    let (status, renamed) = server
        .patch(&guild_path, &bob, json!({ "name": "Atelier de Bob" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["name"], "Atelier de Bob");

    let (status, _) = server.delete(&guild_path, &dave).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.delete(&guild_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    for socket in [&mut bob_ws, &mut carol_ws] {
        let deleted = next_dispatch(socket, "GUILD_DELETE").await;
        assert_eq!(deleted["d"], json!({ "id": guild_id }));
    }
    for account in [&alice, &bob, &carol] {
        let (status, _) = server.get(&guild_path, account).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, listed) = server.get("/guilds", account).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed, json!([]));
        let (status, _) = server
            .get(&format!("/channels/{text_id}/messages"), account)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    assert_eq!(server.join(&dave, &code).await, StatusCode::NOT_FOUND);
    let (status, _) = server.delete(&guild_path, &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_late_ws, ready) = connect_as(&server, &carol).await;
    assert_eq!(ready["d"]["guilds"], json!([]));
    assert_eq!(ready["d"]["channels"], json!([]));

    let second = server.create_guild(&alice, "Suite", &[&carol]).await;
    let created = next_dispatch(&mut carol_ws, "GUILD_CREATE").await;
    assert_eq!(created["d"]["guild"]["id"].snowflake(), Some(second));
}

#[tokio::test]
async fn members_leave_and_arrivals_and_departures_are_announced() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let dave = server.register("dave").await;
    let guild_id = server.create_guild(&alice, "Passage", &[]).await;
    let text_id = server.channel_of_kind(&alice, guild_id, "text").await;
    let voice_id = server.channel_of_kind(&alice, guild_id, "voice").await;
    let code = server.create_invite(&alice, guild_id, json!({})).await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    assert_eq!(server.join(&bob, &code).await, StatusCode::OK);
    let arrived = next_dispatch(&mut alice_ws, "GUILD_MEMBER_ADD").await;
    assert_eq!(arrived["d"]["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(arrived["d"]["user"]["id"].snowflake(), Some(bob.id));
    assert_eq!(arrived["d"]["user"]["username"], "bob");
    assert_eq!(arrived["d"]["status"], "online");
    let created = next_dispatch(&mut bob_ws, "GUILD_CREATE").await;
    assert_eq!(created["d"]["guild"]["id"].snowflake(), Some(guild_id));
    assert_eq!(created["d"]["channels"].as_array().map(Vec::len), Some(2));
    let present = created["d"]["presences"]
        .as_array()
        .expect("presences of the members already there");
    let alice_presence = present
        .iter()
        .find(|entry| entry["user_id"].snowflake() == Some(alice.id))
        .expect("connected owner listed");
    assert_eq!(alice_presence["status"], "online");
    assert_eq!(alice_presence["guild_id"].snowflake(), Some(guild_id));
    assert!(present
        .iter()
        .all(|entry| entry["user_id"].snowflake() != Some(dave.id)));

    let (status, role) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &alice,
            json!({ "name": "Invités", "position": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let role_id = role["id"].snowflake().expect("role id");
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{role_id}", bob.id),
            &alice,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let overwrites_path = format!("/channels/{text_id}/overwrites");
    let (status, _) = server
        .put(
            &format!("{overwrites_path}/{}", bob.id),
            &alice,
            Some(json!({ "target_kind": "member", "deny": bits(Permissions::ADD_REACTIONS) })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": voice_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let leave_path = format!("/guilds/{guild_id}/members/me");
    let (status, _) = server.delete(&leave_path, &alice).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server.delete(&leave_path, &dave).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .delete(&format!("/guilds/{UNKNOWN_ID}/members/me"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = server.delete(&leave_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    let closed = next_dispatch(&mut bob_ws, "GUILD_DELETE").await;
    assert_eq!(closed["d"], json!({ "id": guild_id }));
    let mut silenced = next_dispatch(&mut alice_ws, "VOICE_STATE_UPDATE").await;
    while !silenced["d"]["channel_id"].is_null() {
        silenced = next_dispatch(&mut alice_ws, "VOICE_STATE_UPDATE").await;
    }
    assert_eq!(silenced["d"]["user_id"].snowflake(), Some(bob.id));
    let departed = next_dispatch(&mut alice_ws, "GUILD_MEMBER_REMOVE").await;
    assert_eq!(
        departed["d"],
        json!({ "guild_id": guild_id, "user_id": bob.id })
    );

    let (status, _) = server.delete(&leave_path, &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, listed) = server.get("/guilds", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, json!([]));
    let (status, _) = server
        .get(&format!("/guilds/{guild_id}/channels"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &bob,
            json!({ "content": "encore là ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids_of(members.as_array().expect("members"), "/id"),
        [alice.id]
    );
    let (status, assignments) = server
        .get(&format!("/guilds/{guild_id}/member-roles"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(assignments, json!([]));
    let (status, overwrites) = server.get(&overwrites_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overwrites, json!([]));

    server
        .send_message(&alice, text_id, "après le départ de bob")
        .await;
    let (status, _) = server
        .patch("/users/me", &bob, json!({ "custom_status": "parti" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let received = dispatches_until(&mut bob_ws, "USER_UPDATE").await;
    assert!(received
        .iter()
        .all(|frame| frame["t"] != "MESSAGE_CREATE" && frame["t"] != "VOICE_STATE_UPDATE"));
    let own = received.last().expect("own profile update");
    assert_eq!(own["d"]["id"].snowflake(), Some(bob.id));
    assert_eq!(own["d"]["custom_status"], "parti");

    assert_eq!(server.join(&bob, &code).await, StatusCode::OK);
    let returned = next_dispatch(&mut alice_ws, "GUILD_MEMBER_ADD").await;
    assert_eq!(returned["d"]["user"]["id"].snowflake(), Some(bob.id));
    assert!(returned["d"]["user"]["custom_status"].is_null());
    next_dispatch(&mut bob_ws, "GUILD_CREATE").await;
    let message_id = server.send_message(&alice, text_id, "bon retour").await;
    let delivered = next_dispatch(&mut bob_ws, "MESSAGE_CREATE").await;
    assert_eq!(delivered["d"]["id"].snowflake(), Some(message_id));
    let (status, assignments) = server
        .get(&format!("/guilds/{guild_id}/member-roles"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(assignments, json!([]));

    let (status, _) = server
        .patch("/users/me", &alice, json!({ "display_name": "Alice L." }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let seen = next_dispatch(&mut bob_ws, "USER_UPDATE").await;
    assert_eq!(seen["d"]["id"].snowflake(), Some(alice.id));
    assert_eq!(seen["d"]["display_name"], "Alice L.");
}

#[tokio::test]
async fn invites_are_listed_and_revoked() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let guild_id = server.create_guild(&alice, "Portes", &[]).await;
    let invites_path = format!("/guilds/{guild_id}/invites");

    let (status, listed) = server.get(&invites_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, json!([]));

    let limited = server
        .create_invite(&alice, guild_id, json!({ "max_uses": 2, "ttl_secs": 3600 }))
        .await;
    assert_eq!(server.join(&bob, &limited).await, StatusCode::OK);
    let own = server.create_invite(&bob, guild_id, json!({})).await;
    let single = server
        .create_invite(&alice, guild_id, json!({ "max_uses": 1 }))
        .await;
    assert_eq!(server.join(&carol, &single).await, StatusCode::OK);

    let (status, listed) = server.get(&invites_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    let listed = listed.as_array().expect("invite list").clone();
    assert_eq!(listed.len(), 2);
    let detail = listed
        .iter()
        .find(|invite| invite["code"] == limited.as_str())
        .expect("limited invite");
    assert_eq!(detail["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(detail["inviter_id"].snowflake(), Some(alice.id));
    assert_eq!(detail["max_uses"], 2);
    assert_eq!(detail["uses"], 1);
    let created_at = detail["created_at"].as_i64().expect("creation time");
    let expires_at = detail["expires_at"].as_i64().expect("expiry time");
    assert!(created_at > 1_700_000_000);
    assert!((3_590..=3_610).contains(&(expires_at - created_at)));
    let open = listed
        .iter()
        .find(|invite| invite["code"] == own.as_str())
        .expect("open invite");
    assert_eq!(open["inviter_id"].snowflake(), Some(bob.id));
    assert!(open["max_uses"].is_null());
    assert!(open["expires_at"].is_null());
    assert_eq!(open["uses"], 0);
    assert!(listed
        .iter()
        .all(|invite| invite["code"] != single.as_str()));

    let (status, visible) = server.get(&invites_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    let visible = visible.as_array().expect("invite list").clone();
    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0]["code"], own.as_str());
    let (status, visible) = server.get(&invites_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(visible, json!([]));
    let (status, _) = server.get(&invites_path, &dave).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let revoke = |code: &str| format!("{invites_path}/{code}");
    let (status, _) = server.delete(&revoke(&limited), &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.delete(&revoke(&limited), &dave).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.delete(&revoke("0000000000000000"), &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.delete(&revoke("pas%20un%20code"), &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.delete(&revoke(&own), &bob).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.delete(&revoke(&own), &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(server.join(&dave, &own).await, StatusCode::NOT_FOUND);

    assert_eq!(server.join(&dave, &limited).await, StatusCode::OK);
    assert_eq!(server.join(&erin, &limited).await, StatusCode::NOT_FOUND);
    let (status, listed) = server.get(&invites_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, json!([]));
    let (status, _) = server.delete(&revoke(&limited), &alice).await;
    assert_eq!(status, StatusCode::OK);

    let last = server.create_invite(&alice, guild_id, json!({})).await;
    let (status, _) = server.delete(&revoke(&last), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(server.join(&erin, &last).await, StatusCode::NOT_FOUND);
    let (status, guilds) = server.get("/guilds", &erin).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(guilds, json!([]));
}

#[tokio::test]
async fn channels_are_edited_moved_reordered_and_deleted() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let dave = server.register("dave").await;
    let guild_id = server.create_guild(&alice, "Salons", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let lobby = server.channel_of_kind(&alice, guild_id, "voice").await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let news = server
        .create_channel(&alice, guild_id, "annonces", "text", None)
        .await;
    let news_id = news["id"].snowflake().expect("channel id");
    assert_eq!(news["position"], 2);
    let projects = server
        .create_channel(&alice, guild_id, "Projets", "category", None)
        .await;
    let projects_id = projects["id"].snowflake().expect("category id");
    assert_eq!(projects["position"], 3);
    assert_eq!(projects["kind"], "category");
    let nested = server
        .create_channel(&alice, guild_id, "rust", "text", Some(projects_id))
        .await;
    let nested_id = nested["id"].snowflake().expect("channel id");
    assert_eq!(nested["parent_id"].snowflake(), Some(projects_id));
    assert_eq!(nested["position"], 4);
    let channels_path = format!("/guilds/{guild_id}/channels");
    for rejected in [
        json!({ "name": "Sous-catégorie", "kind": "category", "parent_id": projects_id }),
        json!({ "name": "orphelin", "kind": "text", "parent_id": general }),
        json!({ "name": "ailleurs", "kind": "text", "parent_id": UNKNOWN_ID }),
    ] {
        let (status, _) = server.post(&channels_path, &alice, rejected).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    for _ in 0..3 {
        next_dispatch(&mut bob_ws, "CHANNEL_CREATE").await;
    }

    let news_path = format!("/channels/{news_id}");
    let rename = json!({ "name": "  nouvelles " });
    let (status, _) = server.patch(&news_path, &bob, rename.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.patch(&news_path, &dave, rename.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .patch(&format!("/channels/{UNKNOWN_ID}"), &alice, rename.clone())
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, renamed) = server.patch(&news_path, &alice, rename).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["name"], "nouvelles");
    assert_eq!(renamed["position"], 2);
    assert!(renamed["parent_id"].is_null());
    let updated = next_dispatch(&mut bob_ws, "CHANNEL_UPDATE").await;
    assert_eq!(updated["d"]["id"].snowflake(), Some(news_id));
    assert_eq!(updated["d"]["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(updated["d"]["name"], "nouvelles");

    let (status, moved) = server
        .patch(
            &news_path,
            &alice,
            json!({ "parent_id": projects_id, "position": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(moved["parent_id"].snowflake(), Some(projects_id));
    assert_eq!(moved["position"], 0);
    assert_eq!(moved["name"], "nouvelles");
    let updated = next_dispatch(&mut bob_ws, "CHANNEL_UPDATE").await;
    assert_eq!(updated["d"]["parent_id"].snowflake(), Some(projects_id));
    for rejected in [
        json!({}),
        json!({ "name": "   " }),
        json!({ "position": -1 }),
        json!({ "position": 10_001 }),
        json!({ "parent_id": general }),
        json!({ "parent_id": UNKNOWN_ID }),
    ] {
        let (status, _) = server.patch(&news_path, &alice, rejected).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = server
        .patch(
            &format!("/channels/{projects_id}"),
            &alice,
            json!({ "parent_id": projects_id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, detached) = server
        .patch(&news_path, &alice, json!({ "parent_id": null }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(detached["parent_id"].is_null());
    next_dispatch(&mut bob_ws, "CHANNEL_UPDATE").await;
    let (status, unchanged) = server
        .patch(&news_path, &alice, json!({ "name": "nouvelles" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unchanged, detached);

    let layout = json!([
        { "id": projects_id, "position": 0 },
        { "id": nested_id, "position": 0 },
        { "id": news_id, "position": 1, "parent_id": projects_id },
        { "id": general, "position": 1 },
        { "id": lobby, "position": 2, "parent_id": null }
    ]);
    let (status, _) = server.patch(&channels_path, &bob, layout.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.patch(&channels_path, &dave, layout.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, ordered) = server.patch(&channels_path, &alice, layout).await;
    assert_eq!(status, StatusCode::OK);
    let ordered = ordered.as_array().expect("ordered channels").clone();
    assert_eq!(
        ids_of(&ordered, "/id"),
        [projects_id, nested_id, general, news_id, lobby]
    );
    assert_eq!(
        channel_named(&ordered, "nouvelles")["parent_id"].snowflake(),
        Some(projects_id)
    );
    assert_eq!(channel_named(&ordered, "rust")["position"], 0);
    assert_eq!(server.channels(&bob, guild_id).await, ordered);
    let mut repositioned = Vec::new();
    for _ in 0..5 {
        let frame = next_dispatch(&mut bob_ws, "CHANNEL_UPDATE").await;
        repositioned.push(frame["d"]["id"].snowflake().expect("channel id"));
    }
    assert_eq!(
        repositioned,
        [projects_id, nested_id, news_id, general, lobby]
    );
    for (rejected, expected) in [
        (json!([]), StatusCode::BAD_REQUEST),
        (
            json!([{ "id": general, "position": 0 }, { "id": general, "position": 1 }]),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!([{ "id": UNKNOWN_ID, "position": 0 }]),
            StatusCode::NOT_FOUND,
        ),
        (
            json!([{ "id": general, "position": -3 }]),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!([{ "id": projects_id, "position": 0, "parent_id": projects_id }]),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!([{ "id": general, "position": 0, "parent_id": lobby }]),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, _) = server.patch(&channels_path, &alice, rejected).await;
        assert_eq!(status, expected);
    }
    assert_eq!(server.channels(&alice, guild_id).await, ordered);

    server
        .send_message(&alice, news_id, "une licorne passe")
        .await;
    let search_path = format!("/guilds/{guild_id}/search?q=licorne");
    let (status, found) = server.get(&search_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 1);
    let (status, _) = server.delete(&news_path, &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.delete(&news_path, &dave).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.delete(&news_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    let deleted = next_dispatch(&mut bob_ws, "CHANNEL_DELETE").await;
    assert_eq!(deleted["d"], json!({ "id": news_id, "guild_id": guild_id }));
    let (status, _) = server.delete(&news_path, &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .get(&format!("/channels/{news_id}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, found) = server.get(&search_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 0);

    let (status, _) = server
        .delete(&format!("/channels/{projects_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let deleted = next_dispatch(&mut bob_ws, "CHANNEL_DELETE").await;
    assert_eq!(deleted["d"]["id"].snowflake(), Some(projects_id));
    let remaining = server.channels(&alice, guild_id).await;
    assert_eq!(ids_of(&remaining, "/id"), [nested_id, general, lobby]);
    assert!(channel_named(&remaining, "rust")["parent_id"].is_null());

    let (status, _) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": lobby }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let joined = next_dispatch(&mut bob_ws, "VOICE_STATE_UPDATE").await;
    assert_eq!(joined["d"]["channel_id"].snowflake(), Some(lobby));
    let (status, _) = server.delete(&format!("/channels/{lobby}"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    let evicted = next_dispatch(&mut bob_ws, "VOICE_STATE_UPDATE").await;
    assert_eq!(evicted["d"]["user_id"].snowflake(), Some(bob.id));
    assert!(evicted["d"]["channel_id"].is_null());
    let deleted = next_dispatch(&mut bob_ws, "CHANNEL_DELETE").await;
    assert_eq!(deleted["d"]["id"].snowflake(), Some(lobby));
    let (status, _) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": lobby }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_late_ws, ready) = connect_as(&server, &bob).await;
    let ready_channels = ready["d"]["channels"].as_array().expect("ready channels");
    assert_eq!(ids_of(ready_channels, "/id"), [nested_id, general]);
    assert_eq!(ready["d"]["voice_states"], json!([]));
}

#[tokio::test]
async fn the_everyone_role_is_a_real_protected_and_editable_role() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Tous", &[&bob, &carol]).await;
    let text_id = server.channel_of_kind(&alice, guild_id, "text").await;
    let roles_path = format!("/guilds/{guild_id}/roles");
    let everyone_path = format!("{roles_path}/{guild_id}");
    let permissions_path = format!("/channels/{text_id}/permissions");
    let messages_path = format!("/channels/{text_id}/messages");
    let defaults = Permissions::everyone_default();
    let (mut carol_ws, _) = connect_as(&server, &carol).await;

    let (status, listed) = server.get(&roles_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        listed,
        json!([{
            "id": guild_id,
            "guild_id": guild_id,
            "name": "@everyone",
            "permissions": bits(defaults),
            "position": 0,
            "color": 0,
            "hoist": false,
            "mentionable": true
        }])
    );
    let (status, granted) = server.get(&permissions_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(granted["permissions"].as_u64(), Some(bits(defaults)));

    let (status, _) = server.delete(&everyone_path, &alice).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let member_everyone = format!("/guilds/{guild_id}/members/{}/roles/{guild_id}", bob.id);
    let (status, _) = server.put(&member_everyone, &alice, None).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server.delete(&member_everyone, &alice).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    for refused in [
        json!({ "name": "Tout le monde" }),
        json!({ "color": 255 }),
        json!({ "hoist": true }),
        json!({ "position": 3 }),
    ] {
        let (status, _) = server.patch(&everyone_path, &alice, refused).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = server
        .patch(&everyone_path, &bob, json!({ "permissions": 0 }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let read_only = defaults - Permissions::SEND_MESSAGES;
    let (status, restricted) = server
        .patch(
            &everyone_path,
            &alice,
            json!({ "permissions": bits(read_only) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restricted["id"].snowflake(), Some(guild_id));
    assert_eq!(restricted["name"], "@everyone");
    assert_eq!(restricted["permissions"].as_u64(), Some(bits(read_only)));
    let updated = next_dispatch(&mut carol_ws, "GUILD_ROLE_UPDATE").await;
    assert_eq!(updated["d"]["id"].snowflake(), Some(guild_id));
    assert_eq!(updated["d"]["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(updated["d"]["permissions"].as_u64(), Some(bits(read_only)));
    for muted in [&bob, &carol] {
        let (status, _) = server
            .post(&messages_path, muted, json!({ "content": "lecture seule" }))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, granted) = server.get(&permissions_path, muted).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(granted["permissions"].as_u64(), Some(bits(read_only)));
    }
    server
        .send_message(&alice, text_id, "annonce du propriétaire")
        .await;
    let (status, history) = server.get(&messages_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history.as_array().map(Vec::len), Some(1));

    let (status, moderators) = server
        .post(
            &roles_path,
            &alice,
            json!({
                "name": "Modération",
                "position": 5,
                "permissions": bits(Permissions::MANAGE_GUILD | Permissions::MANAGE_MESSAGES)
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let moderators_id = moderators["id"].snowflake().expect("role id");
    let created = next_dispatch(&mut carol_ws, "GUILD_ROLE_CREATE").await;
    assert_eq!(created["d"]["id"].snowflake(), Some(moderators_id));
    assert_eq!(created["d"]["name"], "Modération");
    let (status, listed) = server.get(&roles_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids_of(listed.as_array().expect("roles"), "/id"),
        [moderators_id, guild_id]
    );

    let bob_role = format!(
        "/guilds/{guild_id}/members/{}/roles/{moderators_id}",
        bob.id
    );
    let (status, _) = server.put(&bob_role, &alice, None).await;
    assert_eq!(status, StatusCode::OK);
    let assigned = next_dispatch(&mut carol_ws, "GUILD_MEMBER_UPDATE").await;
    assert_eq!(
        assigned["d"],
        json!({ "guild_id": guild_id, "user_id": bob.id, "role_ids": [moderators_id] })
    );
    let (status, _) = server.put(&bob_role, &alice, None).await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = server
        .patch(
            &everyone_path,
            &bob,
            json!({ "permissions": bits(read_only | Permissions::BAN_MEMBERS) }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let widened = defaults | Permissions::MANAGE_MESSAGES;
    let (status, _) = server
        .patch(
            &everyone_path,
            &bob,
            json!({ "permissions": bits(widened) }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let moderated = read_only | Permissions::MANAGE_MESSAGES;
    let (status, shared) = server
        .patch(
            &everyone_path,
            &bob,
            json!({ "permissions": bits(moderated) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(shared["permissions"].as_u64(), Some(bits(moderated)));
    let updated = next_dispatch(&mut carol_ws, "GUILD_ROLE_UPDATE").await;
    assert_eq!(updated["d"]["permissions"].as_u64(), Some(bits(moderated)));
    let (status, restored) = server
        .patch(
            &everyone_path,
            &alice,
            json!({ "permissions": bits(widened) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(restored["permissions"].as_u64(), Some(bits(widened)));
    let updated = next_dispatch(&mut carol_ws, "GUILD_ROLE_UPDATE").await;
    assert_eq!(updated["d"]["permissions"].as_u64(), Some(bits(widened)));
    let spoken = server.send_message(&carol, text_id, "de retour").await;
    let (status, granted) = server.get(&permissions_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(granted["permissions"].as_u64(), Some(bits(widened)));
    let (status, _) = server
        .put(&format!("/channels/{text_id}/pins/{spoken}"), &carol, None)
        .await;
    assert_eq!(status, StatusCode::OK);

    let overwrite_path = format!("/channels/{text_id}/overwrites/{guild_id}");
    let (status, overwrite) = server
        .put(
            &overwrite_path,
            &alice,
            Some(json!({ "target_kind": "role", "deny": bits(Permissions::ADD_REACTIONS) })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(overwrite["target_id"].snowflake(), Some(guild_id));
    let changed = next_dispatch(&mut carol_ws, "CHANNEL_OVERWRITE_UPDATE").await;
    assert_eq!(
        changed["d"],
        json!({
            "guild_id": guild_id,
            "channel_id": text_id,
            "target_id": guild_id,
            "target_kind": "role",
            "allow": 0,
            "deny": bits(Permissions::ADD_REACTIONS)
        })
    );
    let (status, granted) = server.get(&permissions_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        granted["permissions"].as_u64(),
        Some(bits(widened - Permissions::ADD_REACTIONS))
    );
    let (status, _) = server
        .put(
            &format!("/channels/{text_id}/overwrites/{UNKNOWN_ID}"),
            &alice,
            Some(json!({ "target_kind": "role", "deny": 2 })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.delete(&overwrite_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    let removed = next_dispatch(&mut carol_ws, "CHANNEL_OVERWRITE_DELETE").await;
    assert_eq!(
        removed["d"],
        json!({ "guild_id": guild_id, "channel_id": text_id, "target_id": guild_id })
    );

    let (status, _) = server.delete(&bob_role, &alice).await;
    assert_eq!(status, StatusCode::OK);
    let withdrawn = next_dispatch(&mut carol_ws, "GUILD_MEMBER_UPDATE").await;
    assert_eq!(
        withdrawn["d"],
        json!({ "guild_id": guild_id, "user_id": bob.id, "role_ids": [] })
    );
    let (status, _) = server
        .delete(&format!("{roles_path}/{moderators_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let deleted = next_dispatch(&mut carol_ws, "GUILD_ROLE_DELETE").await;
    assert_eq!(
        deleted["d"],
        json!({ "guild_id": guild_id, "role_id": moderators_id })
    );
    let (status, listed) = server.get(&roles_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(listed.as_array().expect("roles"), "/id"), [guild_id]);

    let second = server.create_guild(&bob, "Autre", &[]).await;
    let (status, listed) = server.get(&format!("/guilds/{second}/roles"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["id"].snowflake(), Some(second));
    assert_eq!(listed[0]["permissions"].as_u64(), Some(bits(defaults)));
    let (status, _) = server
        .patch(
            &format!("/guilds/{second}/roles/{guild_id}"),
            &bob,
            json!({ "permissions": 0 }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn silent_connections_are_closed_after_two_heartbeat_intervals_and_stay_resumable() {
    let mut config = test_config();
    config.gateway_heartbeat_ms = 200;
    let server = spawn_configured(config).await;
    let alice = server.register("alice").await;
    let timeouts_before = server.metric("gateway_heartbeat_timeouts_total").await;

    let (mut anonymous, hello) = open_gateway(&server).await;
    assert_eq!(hello["d"]["heartbeat_interval"], 200);
    let opened = Instant::now();
    let (frames, code) = frames_until_close(&mut anonymous).await;
    assert_eq!(code, Some(CLOSE_HEARTBEAT_TIMEOUT));
    assert!(frames.is_empty());
    assert!(opened.elapsed() >= Duration::from_millis(350));

    let (mut socket, ready) = connect_as(&server, &alice).await;
    let session_id = ready["d"]["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let last_seq = ready["s"].as_u64().expect("sequence");
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(150)).await;
        send_op(&mut socket, OP_HEARTBEAT, json!(last_seq)).await;
        assert_eq!(next_frame(&mut socket).await["op"], OP_HEARTBEAT_ACK);
    }
    let last_beat = Instant::now();
    let (frames, code) = frames_until_close(&mut socket).await;
    assert_eq!(code, Some(CLOSE_HEARTBEAT_TIMEOUT));
    assert!(frames.iter().all(|frame| frame["op"] == OP_DISPATCH));
    let silence = last_beat.elapsed();
    assert!(silence >= Duration::from_millis(350), "{silence:?}");
    assert!(silence < Duration::from_secs(5), "{silence:?}");
    assert!(server.metric("gateway_heartbeat_timeouts_total").await >= timeouts_before + 2);

    let (status, me) = server.get("/users/me", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "alice");
    let (mut resumed, _) = open_gateway(&server).await;
    send_op(
        &mut resumed,
        OP_RESUME,
        json!({ "token": alice.token, "session_id": session_id, "seq": last_seq }),
    )
    .await;
    let replayed = dispatches_until(&mut resumed, "RESUMED").await;
    let confirmation = replayed.last().expect("resumed frame");
    assert!(confirmation["s"].as_u64().is_some_and(|seq| seq > last_seq));
}

#[tokio::test]
async fn resume_replays_missed_events_and_a_refused_resume_falls_back_to_identify() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, "Reprise", &[&bob]).await;
    let text_id = server.channel_of_kind(&alice, guild_id, "text").await;

    let (socket, ready) = connect_as(&server, &bob).await;
    let session_id = ready["d"]["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let last_seq = ready["s"].as_u64().expect("sequence");
    drop(socket);
    let first = server
        .send_message(&alice, text_id, "pendant la coupure")
        .await;
    let second = server.send_message(&alice, text_id, "toujours coupé").await;

    let (mut resumed, _) = open_gateway(&server).await;
    send_op(
        &mut resumed,
        OP_RESUME,
        json!({ "token": bob.token, "session_id": session_id, "seq": last_seq }),
    )
    .await;
    let mut received = dispatches_until(&mut resumed, "RESUMED").await;
    let third = server.send_message(&alice, text_id, "en direct").await;
    loop {
        let frame = any_dispatch(&mut resumed).await;
        let live = frame["d"]["id"].snowflake() == Some(third);
        received.push(frame);
        if live {
            break;
        }
    }
    assert_eq!(posted_in(&received), [first, second, third]);
    assert_eq!(resumptions_in(&received), 1);
    assert_unbroken(&received, last_seq);

    drop(resumed);
    let known = received.len();
    let (mut again, _) = open_gateway(&server).await;
    send_op(
        &mut again,
        OP_RESUME,
        json!({ "token": bob.token, "session_id": session_id, "seq": last_seq }),
    )
    .await;
    let mut replayed = Vec::new();
    while resumptions_in(&replayed) < 2 {
        replayed.push(any_dispatch(&mut again).await);
    }
    assert_eq!(
        replayed[..known],
        received[..],
        "a second resume from the same number replays the same frames, in the same order"
    );
    assert_eq!(posted_in(&replayed), [first, second, third]);
    assert_unbroken(&replayed, last_seq);

    let (mut refused, _) = open_gateway(&server).await;
    send_op(
        &mut refused,
        OP_RESUME,
        json!({ "token": bob.token, "session_id": "session-inconnue", "seq": 4 }),
    )
    .await;
    let invalid = next_frame(&mut refused).await;
    assert_eq!(invalid["op"], OP_INVALID_SESSION);
    assert_eq!(invalid["d"], false);
    send_op(&mut refused, OP_IDENTIFY, json!({ "token": bob.token })).await;
    let fresh = next_dispatch(&mut refused, "READY").await;
    assert_eq!(fresh["s"], 1);
    assert_ne!(fresh["d"]["session_id"], json!(session_id));
    assert_eq!(fresh["d"]["guilds"][0]["id"].snowflake(), Some(guild_id));
    assert_eq!(fresh["d"]["channels"].as_array().map(Vec::len), Some(2));

    let (mut ahead, _) = open_gateway(&server).await;
    send_op(
        &mut ahead,
        OP_RESUME,
        json!({ "token": bob.token, "session_id": session_id, "seq": 9_999 }),
    )
    .await;
    assert_eq!(next_frame(&mut ahead).await["op"], OP_INVALID_SESSION);

    let (mut forged, _) = open_gateway(&server).await;
    send_op(
        &mut forged,
        OP_RESUME,
        json!({ "token": "not-a-token", "session_id": session_id, "seq": last_seq }),
    )
    .await;
    assert_eq!(next_frame(&mut forged).await["op"], OP_INVALID_SESSION);
    assert!(next_message(&mut forged)
        .await
        .is_none_or(|message| message.is_close()));
}

#[tokio::test]
async fn sessions_that_fall_behind_are_told_to_reconnect_and_reload() {
    let mut config = test_config();
    config.gateway_event_buffer = 16;
    let server = spawn_configured(config).await;
    let alice = server.register("alice").await;
    let guild_id = server.create_guild(&alice, "Débordement", &[]).await;
    let text_id = server.channel_of_kind(&alice, guild_id, "text").await;
    let lagged_before = server.metric("gateway_sessions_lagged_total").await;

    let (mut socket, ready) = connect_as(&server, &alice).await;
    let session_id = ready["d"]["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let last_seq = ready["s"].as_u64().expect("sequence");
    for burst in 0..256 {
        let _ = server.state.events.send(GatewayEvent::guild(
            guild_id,
            "MESSAGE_CREATE",
            json!({ "guild_id": guild_id, "channel_id": text_id, "content": burst }),
        ));
    }

    let (frames, code) = frames_until_close(&mut socket).await;
    assert_eq!(code, Some(CLOSE_SESSION_LAGGED));
    let farewell = frames.last().expect("reconnect frame before the close");
    assert_eq!(farewell["op"], OP_RECONNECT);
    assert!(frames[..frames.len() - 1]
        .iter()
        .all(|frame| frame["op"] == OP_DISPATCH));
    assert!(frames.len() < 256);
    assert!(server.metric("gateway_sessions_lagged_total").await > lagged_before);

    let (mut reconnected, _) = open_gateway(&server).await;
    send_op(
        &mut reconnected,
        OP_RESUME,
        json!({ "token": alice.token, "session_id": session_id, "seq": last_seq }),
    )
    .await;
    let fresh = next_frame(&mut reconnected).await;
    assert_eq!(
        fresh["t"], "READY",
        "a lagging session resumes on a fresh snapshot: {fresh}"
    );
    assert_eq!(fresh["d"]["session_id"], json!(session_id));
    assert_eq!(fresh["d"]["guilds"][0]["id"].snowflake(), Some(guild_id));
    next_dispatch(&mut reconnected, "RESUMED").await;

    let message_id = server
        .send_message(&alice, text_id, "après la reprise")
        .await;
    let delivered = next_dispatch(&mut reconnected, "MESSAGE_CREATE").await;
    assert_eq!(delivered["d"]["id"].snowflake(), Some(message_id));
    let (status, history) = server
        .get(&format!("/channels/{text_id}/messages"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids_of(history.as_array().expect("history"), "/id"),
        [message_id]
    );
}

fn concerns(frame: &Value, channel_id: Snowflake) -> bool {
    frame["d"]["channel_id"].snowflake() == Some(channel_id)
}

#[tokio::test]
async fn channel_events_only_reach_members_who_can_view_the_channel() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server
        .create_guild(&alice, "Coulisses", &[&bob, &carol])
        .await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let staff = server
        .create_channel(&alice, guild_id, "staff", "text", None)
        .await["id"]
        .snowflake()
        .expect("channel id");
    let overwrites = format!("/channels/{staff}/overwrites");
    let hidden = json!({ "target_kind": "role", "deny": bits(Permissions::VIEW_CHANNEL) });
    let (status, _) = server
        .put(&format!("{overwrites}/{guild_id}"), &alice, Some(hidden))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(
            &format!("{overwrites}/{}", bob.id),
            &alice,
            Some(json!({ "target_kind": "member", "allow": bits(Permissions::VIEW_CHANNEL) })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let guild_overwrites = format!("/guilds/{guild_id}/overwrites");
    let (status, listed) = server.get(&guild_overwrites, &carol).await;
    assert_eq!((status, listed), (StatusCode::OK, json!([])));
    let (status, listed) = server.get(&guild_overwrites, &bob).await;
    assert_eq!(status, StatusCode::OK);
    let listed = listed.as_array().expect("guild overwrites").clone();
    assert_eq!(listed.len(), 2);
    assert!(listed
        .iter()
        .all(|entry| entry["channel_id"].snowflake() == Some(staff)));
    let everyone = listed
        .iter()
        .find(|entry| entry["target_id"].snowflake() == Some(guild_id))
        .expect("everyone overwrite");
    assert_eq!(everyone["target_kind"], "role");
    assert_eq!(everyone["deny"], bits(Permissions::VIEW_CHANNEL));
    assert!(listed.iter().any(|entry| {
        entry["target_id"].snowflake() == Some(bob.id) && entry["target_kind"] == "member"
    }));
    let outsider = server.register("dave").await;
    let (status, _) = server.get(&guild_overwrites, &outsider).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;

    let secret = server
        .send_message(&alice, staff, "réunion à huis clos")
        .await;
    let staff_messages = format!("/channels/{staff}/messages");
    let (status, _) = server
        .patch(
            &format!("{staff_messages}/{secret}"),
            &alice,
            json!({ "content": "réunion déplacée" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(
            &format!("{staff_messages}/{secret}/reactions/%F0%9F%91%8D"),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(&format!("/channels/{staff}/pins/{secret}"), &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let doomed = server.send_message(&alice, staff, "à effacer").await;
    let (status, _) = server
        .delete(&format!("{staff_messages}/{doomed}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let public = server
        .send_message(&alice, general, "pour tout le monde")
        .await;

    let seen_by_carol = dispatches_until(&mut carol_ws, "MESSAGE_CREATE").await;
    assert!(seen_by_carol.iter().all(|frame| !concerns(frame, staff)));
    assert_eq!(
        seen_by_carol.last().expect("public message")["d"]["id"].snowflake(),
        Some(public)
    );
    for socket in [&mut alice_ws, &mut bob_ws] {
        let mut kinds = Vec::new();
        loop {
            let frame = next_frame(socket).await;
            if frame["op"] != OP_DISPATCH {
                continue;
            }
            if frame["t"] == "MESSAGE_CREATE" && frame["d"]["id"].snowflake() == Some(public) {
                break;
            }
            if concerns(&frame, staff) {
                kinds.push(frame["t"].as_str().unwrap_or_default().to_string());
            }
        }
        assert_eq!(
            kinds,
            [
                "MESSAGE_CREATE",
                "MESSAGE_UPDATE",
                "REACTION_ADD",
                "CHANNEL_PINS_UPDATE",
                "MESSAGE_CREATE",
                "MESSAGE_DELETE"
            ]
        );
    }

    let (status, _) = server
        .delete(&format!("{overwrites}/{guild_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    next_dispatch(&mut carol_ws, "CHANNEL_OVERWRITE_DELETE").await;
    let opened = server.send_message(&alice, staff, "porte ouverte").await;
    let delivered = next_dispatch(&mut carol_ws, "MESSAGE_CREATE").await;
    assert_eq!(delivered["d"]["id"].snowflake(), Some(opened));
    assert_eq!(delivered["d"]["channel_id"].snowflake(), Some(staff));

    let (status, _) = server
        .put(
            &format!("{overwrites}/{}", bob.id),
            &alice,
            Some(json!({ "target_kind": "member", "deny": bits(Permissions::VIEW_CHANNEL) })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    next_dispatch(&mut bob_ws, "CHANNEL_OVERWRITE_UPDATE").await;
    server.send_message(&alice, staff, "sans bob").await;
    let after = server.send_message(&alice, general, "bob lit ici").await;
    let seen_by_bob = dispatches_until(&mut bob_ws, "MESSAGE_CREATE").await;
    assert!(seen_by_bob.iter().all(|frame| !concerns(frame, staff)));
    assert_eq!(
        seen_by_bob.last().expect("general message")["d"]["id"].snowflake(),
        Some(after)
    );

    let (status, role) = server
        .post(
            &format!("/guilds/{guild_id}/roles"),
            &alice,
            json!({ "name": "Équipe", "position": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let role_id = role["id"].snowflake().expect("role id");
    let (status, _) = server
        .put(
            &format!("{overwrites}/{role_id}"),
            &alice,
            Some(json!({ "target_kind": "role", "deny": bits(Permissions::VIEW_CHANNEL) })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{role_id}", carol.id),
            &alice,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    next_dispatch(&mut carol_ws, "GUILD_MEMBER_UPDATE").await;
    server.send_message(&alice, staff, "équipe exclue").await;
    let last = server.send_message(&alice, general, "dernier mot").await;
    let seen_by_carol = dispatches_until(&mut carol_ws, "MESSAGE_CREATE").await;
    assert!(seen_by_carol.iter().all(|frame| !concerns(frame, staff)));
    assert_eq!(
        seen_by_carol.last().expect("general message")["d"]["id"].snowflake(),
        Some(last)
    );
}
