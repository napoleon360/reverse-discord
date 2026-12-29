use crate::common::{connect_async, GatewaySocket};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::api::public_web::PublicWeb;
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const PASSWORD: &str = "j64b porte unique";
const TOTP_KEY: &str = "j64b public pages totp sealing key 0123456789";
const BOUNDARY: &str = "rcord-j64b-boundary";
const HOST: &str = "chat.example.test";
const TIMED_OUT: i64 = 40035;
const CHANGED: i64 = 40183;
const TOO_YOUNG: i64 = 40184;
const NONE_LEFT: i64 = 40185;
const OFF: i64 = 40186;
const PRIVATE: i64 = 40187;
const SHELTERED: i64 = 40188;
const PLACE: &[u8] = b"GPS 48.8584N 2.2945E";

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    state: AppState,
}

struct Account {
    authorization: String,
    identify: String,
    id: Snowflake,
}

struct Page {
    status: StatusCode,
    headers: reqwest::header::HeaderMap,
    text: String,
}

struct Open {
    server: TestServer,
    owner: Account,
    bob: Account,
    guild: Snowflake,
    room: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j64b-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: HOST.into(),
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

async fn spawn_with(label: &str, prepare: impl FnOnce(&mut AppState)) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    prepare(&mut state);
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    rcord_server::system::ensure(&state)
        .await
        .expect("system account");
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
        files,
        state,
    }
}

fn allowed(state: &mut AppState) {
    state.public_web = Arc::new(PublicWeb::new(true, None, HOST));
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

fn form(channel: Snowflake, name: &str, content_type: &str, bytes: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"channel_id\"\r\n\r\n{channel}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {content_type}\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn drawing(format: ImageFormat) -> Vec<u8> {
    let picture = DynamicImage::ImageRgb8(RgbImage::from_fn(40, 20, |x, y| {
        Rgb([(x * 6) as u8, (y * 12) as u8, 90])
    }));
    let mut bytes = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut bytes, format)
        .expect("encoded picture");
    bytes.into_inner()
}

fn located_jpeg() -> Vec<u8> {
    let plain = drawing(ImageFormat::Jpeg);
    let mut tagged = plain[..2].to_vec();
    tagged.extend_from_slice(&[0xFF, 0xE1]);
    let length = u16::try_from(PLACE.len() + 8).expect("short");
    tagged.extend_from_slice(&length.to_be_bytes());
    tagged.extend_from_slice(b"Exif\0\0");
    tagged.extend_from_slice(PLACE);
    tagged.extend_from_slice(&plain[2..]);
    tagged
}

impl TestServer {
    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http))
            .header("authorization", &account.authorization);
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

    async fn ok(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> Value {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    async fn get(&self, path: &str, account: &Account) -> Value {
        self.ok(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::POST, path, account, Some(body)).await
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::PUT, path, account, Some(body)).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::PATCH, path, account, Some(body)).await
    }

    async fn refused(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
        code: i64,
    ) {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {answer}");
        assert_eq!(answer["code"], code, "{path}: {answer}");
    }

    async fn register_as(&self, username: &str, protected: bool) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
            .json(&json!({ "username": username, "password": PASSWORD, "protected": protected }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            identify: token,
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn register(&self, username: &str) -> Account {
        self.register_as(username, false).await
    }

    async fn enter(&self, owner: &Account, guild: Snowflake, member: &Account) {
        let invite = self
            .post(&format!("/guilds/{guild}/invites"), owner, json!({}))
            .await;
        let code = invite["code"].as_str().expect("invite code").to_string();
        self.post(&format!("/invites/{code}"), member, json!({}))
            .await;
    }

    async fn guild(&self, owner: &Account, name: &str) -> Snowflake {
        id_of(&self.post("/guilds", owner, json!({ "name": name })).await["id"])
    }

    async fn channels(&self, account: &Account, guild: Snowflake) -> Vec<Value> {
        self.get(&format!("/guilds/{guild}/channels"), account)
            .await
            .as_array()
            .expect("channels")
            .clone()
    }

    async fn text_room(&self, owner: &Account, guild: Snowflake) -> Snowflake {
        self.channels(owner, guild)
            .await
            .iter()
            .find(|channel| channel["kind"] == "text")
            .map(|channel| id_of(&channel["id"]))
            .expect("text channel")
    }

    async fn channel(&self, owner: &Account, guild: Snowflake, body: Value) -> Snowflake {
        id_of(
            &self
                .post(&format!("/guilds/{guild}/channels"), owner, body)
                .await["id"],
        )
    }

    async fn role(
        &self,
        owner: &Account,
        guild: Snowflake,
        name: &str,
        permissions: Permissions,
        member: &Account,
    ) -> Snowflake {
        let role = self
            .post(
                &format!("/guilds/{guild}/roles"),
                owner,
                json!({ "name": name, "permissions": permissions }),
            )
            .await;
        let role = id_of(&role["id"]);
        self.ok(
            Method::PUT,
            &format!("/guilds/{guild}/members/{}/roles/{role}", member.id),
            owner,
            None,
        )
        .await;
        role
    }

    async fn deny(&self, owner: &Account, channel: Snowflake, target: Snowflake) {
        self.put(
            &format!("/channels/{channel}/overwrites/{target}"),
            owner,
            json!({ "target_kind": "role", "allow": Permissions::empty(), "deny": Permissions::VIEW_CHANNEL }),
        )
        .await;
    }

    async fn settings(&self, account: &Account, guild: Snowflake) -> Value {
        self.get(&format!("/guilds/{guild}/public-web"), account)
            .await
    }

    async fn allow(&self, owner: &Account, guild: Snowflake, enabled: bool) -> Value {
        let known = self.settings(owner, guild).await;
        self.put(
            &format!("/guilds/{guild}/public-web"),
            owner,
            json!({ "enabled": enabled, "updated_at": known["updated_at"] }),
        )
        .await
    }

    async fn switch(
        &self,
        owner: &Account,
        guild: Snowflake,
        channel: Snowflake,
        open: bool,
    ) -> Value {
        let known = self.settings(owner, guild).await;
        self.put(
            &format!("/guilds/{guild}/public-web/channels/{channel}"),
            owner,
            json!({ "open": open, "updated_at": known["updated_at"] }),
        )
        .await
    }

    async fn sent(&self, author: &Account, channel: Snowflake, body: Value) -> Snowflake {
        let mut body = body;
        body["public_web"] = json!(true);
        self.sent_as_is(author, channel, body).await
    }

    async fn sent_as_is(&self, author: &Account, channel: Snowflake, body: Value) -> Snowflake {
        id_of(
            &self
                .post(&format!("/channels/{channel}/messages"), author, body)
                .await["id"],
        )
    }

    async fn say(&self, author: &Account, channel: Snowflake, content: &str) -> Snowflake {
        self.sent(author, channel, json!({ "content": content }))
            .await
    }

    async fn upload(
        &self,
        author: &Account,
        channel: Snowflake,
        name: &str,
        content_type: &str,
        bytes: &[u8],
    ) -> Snowflake {
        let response = self
            .client
            .post(format!("{}/api/v1/uploads", self.http))
            .header("authorization", &author.authorization)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(form(channel, name, content_type, bytes))
            .send()
            .await
            .expect("upload request");
        assert_eq!(response.status(), StatusCode::OK, "{name}");
        let body: Value = response.json().await.expect("upload body");
        id_of(&body["id"])
    }

    async fn bytes(&self, path: &str) -> (StatusCode, reqwest::header::HeaderMap, Vec<u8>) {
        let response = self
            .client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("public request");
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = response.bytes().await.expect("public body").to_vec();
        (status, headers, bytes)
    }

    async fn page(&self, path: &str) -> Page {
        let (status, headers, bytes) = self.bytes(path).await;
        Page {
            status,
            headers,
            text: String::from_utf8(bytes).expect("utf-8"),
        }
    }

    async fn nowhere(&self, path: &str) {
        let page = self.page(path).await;
        assert_eq!(page.status, StatusCode::NOT_FOUND, "{path}: {}", page.text);
        assert_eq!(page.headers["x-robots-tag"], "noindex", "{path}");
        assert!(page.text.contains("n’existe pas ou n’est pas publique"));
    }

    async fn run(&self, sql: &str) {
        sqlx::raw_sql(sql)
            .execute(&self.state.db.pool)
            .await
            .expect(sql);
    }

    async fn connect(&self, account: &Account) -> (GatewaySocket, Value) {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.identify } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        let ready = dispatched(&mut socket, "READY").await;
        (socket, ready)
    }

    async fn cleanup(self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

async fn dispatched(socket: &mut GatewaySocket, event: &str) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .unwrap_or_else(|_| panic!("{event} before timeout"))
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            if frame["op"] == OP_DISPATCH && frame["t"] == event {
                return frame["d"].clone();
            }
        }
    }
}

impl Open {
    async fn new(label: &str) -> Self {
        let server = spawn_with(label, allowed).await;
        let owner = server.register("alice").await;
        let bob = server.register("bob").await;
        let guild = server.guild(&owner, "Atelier").await;
        server.enter(&owner, guild, &bob).await;
        let room = server.text_room(&owner, guild).await;
        server.allow(&owner, guild, true).await;
        let opened = server.switch(&owner, guild, room, true).await;
        assert_eq!(opened["channels"][0]["open"], true, "{opened}");
        Self {
            server,
            owner,
            bob,
            guild,
            room,
        }
    }

    fn path(&self) -> String {
        format!("/public/g/{}/c/{}", self.guild, self.room)
    }

    async fn shown(&self) -> String {
        let page = self.server.page(&self.path()).await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.text);
        page.text
    }

    async fn witness(&self) -> String {
        self.server
            .say(&self.bob, self.room, "phrase témoin visible")
            .await;
        let shown = self.shown().await;
        assert!(shown.contains("phrase témoin visible"), "{shown}");
        shown
    }

    async fn never(&self, secrets: &[&str]) {
        let shown = self.witness().await;
        for secret in secrets {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
    }

    async fn end(self) {
        self.server.cleanup().await;
    }
}

fn traits(page: &Page) -> (StatusCode, String, Vec<(String, String)>) {
    let mut headers: Vec<(String, String)> = page
        .headers
        .iter()
        .filter(|(name, _)| *name != "date")
        .map(|(name, value)| {
            (
                name.to_string(),
                value.to_str().expect("header").to_string(),
            )
        })
        .collect();
    headers.sort();
    (page.status, page.text.clone(), headers)
}

#[tokio::test]
async fn a_page_needs_three_yes_and_every_refusal_is_the_same_answer() {
    let closed = spawn_with("instance", |_| {}).await;
    let alice = closed.register("alice").await;
    let guild = closed.guild(&alice, "Atelier").await;
    let room = closed.text_room(&alice, guild).await;
    let settings = closed.settings(&alice, guild).await;
    assert_eq!(settings["available"], false);
    assert_eq!(settings["enabled"], false);
    closed
        .refused(
            Method::PUT,
            &format!("/guilds/{guild}/public-web"),
            &alice,
            Some(json!({ "enabled": true })),
            OFF,
        )
        .await;
    let witness = closed.page(&format!("/public/g/{guild}/c/{room}")).await;
    assert_eq!(witness.status, StatusCode::NOT_FOUND);
    assert_eq!(witness.headers["x-robots-tag"], "noindex");
    assert_eq!(witness.headers["cache-control"], "no-store");
    assert!(witness.headers.get("set-cookie").is_none());
    assert!(witness.text.len() < 400);
    let same = traits(&witness);

    let open = Open::new("trois-oui").await;
    let server = &open.server;
    let (guild, room) = (open.guild, open.room);
    let quiet = server.text_room(&open.owner, guild).await;
    assert_eq!(quiet, room);
    let other = server
        .channel(
            &open.owner,
            guild,
            json!({ "name": "fermé", "kind": "text" }),
        )
        .await;
    let voice = server
        .channel(
            &open.owner,
            guild,
            json!({ "name": "vocal", "kind": "voice" }),
        )
        .await;
    let forum = server
        .channel(
            &open.owner,
            guild,
            json!({ "name": "forum", "kind": "forum" }),
        )
        .await;
    let foreign = server.guild(&open.owner, "Autre").await;
    let foreign_room = server.text_room(&open.owner, foreign).await;
    for path in [
        "/public".to_string(),
        "/public/".to_string(),
        "/public/nothing/here".to_string(),
        format!("/public/g/{guild}"),
        format!("/public/g/{guild}/c/{other}"),
        format!("/public/g/{guild}/c/{voice}"),
        format!("/public/g/{guild}/c/{forum}"),
        format!("/public/g/{guild}/c/1"),
        format!("/public/g/{guild}/c/abc"),
        format!("/public/g/{guild}/c/{foreign_room}"),
        format!("/public/g/{foreign}/c/{foreign_room}"),
        format!("/public/g/{foreign}/c/{room}"),
        format!("/public/g/0{guild}/c/{room}"),
        format!("/public/g/{guild}/c/{room}?avant=abc"),
        format!("/public/g/{guild}/m/{}", open.bob.id),
        "/public/i/1".to_string(),
        "/public/i/abc".to_string(),
    ] {
        let started = Instant::now();
        let page = server.page(&path).await;
        assert!(started.elapsed() >= Duration::from_millis(55), "{path}");
        assert_eq!(traits(&page), same, "{path}");
    }
    let started = Instant::now();
    closed.page(&format!("/public/g/{guild}/c/{room}")).await;
    assert!(started.elapsed() >= Duration::from_millis(55));
    let posted = server
        .client
        .post(format!("{}{}", server.http, open.path()))
        .send()
        .await
        .expect("post");
    assert_eq!(posted.status(), StatusCode::NOT_FOUND);
    closed.cleanup().await;
    open.end().await;
}

#[tokio::test]
async fn a_room_opens_is_read_without_an_account_and_closes_at_once() {
    let server = spawn_with("parcours", allowed).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild = server.guild(&alice, "Atelier <b>").await;
    server.enter(&alice, guild, &bob).await;
    let room = server.text_room(&alice, guild).await;
    let path = format!("/public/g/{guild}/c/{room}");
    let before = server.say(&bob, room, "écrit avant ouverture").await;
    server.allow(&alice, guild, true).await;
    server.nowhere(&path).await;

    let (mut socket, _) = server.connect(&bob).await;
    let opened = server.switch(&alice, guild, room, true).await;
    assert_eq!(opened["channels"][0]["open"], true);
    assert!(opened["channels"][0]["public_since"].is_i64());
    let told = dispatched(&mut socket, "CHANNEL_UPDATE").await;
    assert_eq!(id_of(&told["id"]), room);
    assert_eq!(told["public_web"], true);
    dispatched(&mut socket, "GUILD_PUBLIC_WEB_UPDATE").await;
    let listed = server.channels(&bob, guild).await;
    let flagged = listed.iter().find(|channel| id_of(&channel["id"]) == room);
    assert_eq!(flagged.expect("room")["public_web"], true);

    let empty = server.page(&path).await;
    assert_eq!(empty.status, StatusCode::OK);
    assert!(empty.text.contains("Aucun message public"));
    assert!(empty.text.contains("Atelier &lt;b&gt;"));

    let reply = server
        .sent(
            &bob,
            room,
            json!({ "content": "réponse à l’ancien", "reply_to": before }),
        )
        .await;
    let written = server
        .say(
            &bob,
            room,
            "**gras** <script>alert(1)</script> https://example.org/a?b=1&c=2",
        )
        .await;
    server
        .sent(
            &alice,
            room,
            json!({ "content": "bien vu", "reply_to": written }),
        )
        .await;
    let page = server.page(&path).await;
    assert_eq!(page.status, StatusCode::OK);
    let policy = page.headers["content-security-policy"]
        .to_str()
        .expect("policy");
    assert!(policy.starts_with("default-src 'none'; style-src 'unsafe-inline'; img-src 'self'"));
    assert!(!policy.contains("script-src"));
    assert_eq!(page.headers["cache-control"], "private, max-age=30");
    assert!(page.headers.get("set-cookie").is_none());
    assert!(!page.text.contains("<script"));
    assert!(page.text.contains("<strong>gras</strong> &lt;script&gt;"));
    assert!(page
        .text
        .contains("href=\"https://example.org/a?b=1&amp;c=2\""));
    assert!(page.text.contains("En réponse à Membre : gras"));
    assert!(!page.text.contains("écrit avant ouverture"));
    assert_eq!(page.text.matches("En réponse à").count(), 1);

    server
        .patch(
            &format!("/channels/{room}/messages/{before}"),
            &bob,
            json!({ "content": "ancien corrigé" }),
        )
        .await;
    server
        .patch(
            &format!("/channels/{room}/messages/{reply}"),
            &bob,
            json!({ "content": "réponse corrigée" }),
        )
        .await;
    let page = server.page(&path).await.text;
    assert!(!page.contains("ancien corrigé"));
    assert!(page.contains("réponse corrigée") && page.contains("(modifié)"));

    server
        .ok(
            Method::DELETE,
            &format!("/channels/{room}/messages/{written}"),
            &bob,
            None,
        )
        .await;
    let page = server.page(&path).await.text;
    assert!(!page.contains("gras"), "{page}");
    assert!(page.contains("bien vu") && !page.contains("En réponse à"));

    server.switch(&alice, guild, room, false).await;
    server.nowhere(&path).await;
    let told = dispatched(&mut socket, "CHANNEL_UPDATE").await;
    assert!(told.get("public_web").is_none(), "{told}");
    server.say(&bob, room, "pendant la fermeture").await;
    server.switch(&alice, guild, room, true).await;
    let page = server.page(&path).await.text;
    assert!(page.contains("Aucun message public"), "{page}");
    let journal = server
        .get(&format!("/guilds/{guild}/audit-logs"), &alice)
        .await
        .to_string();
    assert!(journal.contains("public_web_update"), "{journal}");
    server.cleanup().await;
}

#[tokio::test]
async fn whatever_hides_the_room_withdraws_the_page_and_tells_the_clients() {
    for (label, case) in [
        ("adulte", 0),
        ("salon", 1),
        ("role", 2),
        ("categorie", 3),
        ("serveur", 4),
    ] {
        let open = Open::new(label).await;
        let server = &open.server;
        open.witness().await;
        let category = server
            .channel(
                &open.owner,
                open.guild,
                json!({ "name": "Coin", "kind": "category" }),
            )
            .await;
        server
            .patch(
                &format!("/channels/{}", open.room),
                &open.owner,
                json!({ "parent_id": category }),
            )
            .await;
        open.witness().await;
        let (mut socket, _) = server.connect(&open.owner).await;
        match case {
            0 => {
                let hidden = server
                    .patch(
                        &format!("/channels/{}", open.room),
                        &open.owner,
                        json!({ "nsfw": true }),
                    )
                    .await;
                assert!(hidden.get("public_web").is_none(), "{hidden}");
            }
            1 => server.deny(&open.owner, open.room, open.guild).await,
            2 => {
                server
                    .patch(
                        &format!("/guilds/{0}/roles/{0}", open.guild),
                        &open.owner,
                        json!({ "permissions": Permissions::SEND_MESSAGES }),
                    )
                    .await;
            }
            3 => server.deny(&open.owner, category, open.guild).await,
            _ => {
                server.allow(&open.owner, open.guild, false).await;
            }
        }
        server.nowhere(&open.path()).await;
        dispatched(&mut socket, "GUILD_PUBLIC_WEB_UPDATE").await;
        let settings = server.settings(&open.owner, open.guild).await;
        assert_eq!(settings["channels"][0]["open"], false, "{label}");
        open.end().await;
    }
}

#[tokio::test]
async fn a_member_is_called_membre_and_never_linked_to_an_account() {
    let open = Open::new("membre").await;
    open.server.say(&open.bob, open.room, "un premier").await;
    let id = open.bob.id.to_string();
    open.never(&["bob", "Bob", id.as_str(), "avatar"]).await;
    assert_eq!(
        open.shown().await.matches("class=\"qui\">Membre<").count(),
        2
    );
    open.end().await;
}

#[tokio::test]
async fn a_private_file_address_is_never_shown() {
    let open = Open::new("adresse").await;
    let file = open
        .server
        .upload(
            &open.bob,
            open.room,
            "carnet-de-paul.txt",
            "text/plain",
            b"note",
        )
        .await;
    open.server
        .sent(
            &open.bob,
            open.room,
            json!({ "content": format!("https://{HOST}/api/v1/attachments/{file}?exp=1&sig=abcd"), "attachment_ids": [file] }),
        )
        .await;
    let file = file.to_string();
    open.never(&["carnet-de-paul", "sig=", "/api/v1/", file.as_str()])
        .await;
    assert!(open.shown().await.contains("Pièce jointe"));
    open.end().await;
}

#[tokio::test]
async fn a_hidden_room_is_never_named() {
    let open = Open::new("salon-cache").await;
    let secret = open
        .server
        .channel(
            &open.owner,
            open.guild,
            json!({ "name": "coulisses-secretes", "kind": "text" }),
        )
        .await;
    open.server.deny(&open.owner, secret, open.guild).await;
    open.server
        .say(
            &open.owner,
            open.room,
            &format!("voir <#{secret}> et <#{}>", open.room),
        )
        .await;
    let secret = secret.to_string();
    open.never(&["coulisses-secretes", secret.as_str()]).await;
    assert!(open.shown().await.contains("voir #salon et #"));
    open.end().await;
}

#[tokio::test]
async fn a_role_is_never_named() {
    let open = Open::new("role-cite").await;
    let role = open
        .server
        .role(
            &open.owner,
            open.guild,
            "Tresorerie-discrete",
            Permissions::empty(),
            &open.bob,
        )
        .await;
    open.server
        .say(&open.owner, open.room, &format!("appel <@&{role}>"))
        .await;
    let role = role.to_string();
    open.never(&["Tresorerie-discrete", role.as_str()]).await;
    open.end().await;
}

#[tokio::test]
async fn someone_outside_the_server_is_never_named() {
    let open = Open::new("dehors").await;
    let carol = open.server.register("carol").await;
    open.server
        .say(
            &open.owner,
            open.room,
            &format!("<@{0}> `<@{0}>` @carol **@Carol** \\@carol", carol.id),
        )
        .await;
    let id = carol.id.to_string();
    open.never(&["carol", "Carol", id.as_str()]).await;
    assert_eq!(open.shown().await.matches("@Membre").count(), 5);
    for name in ["@carol", "@personne-de-ce-nom"] {
        open.server
            .say(
                &open.owner,
                open.room,
                &format!("question pour {name}, merci"),
            )
            .await;
    }
    let shown = open.shown().await;
    assert_eq!(
        shown.matches("question pour @Membre, merci").count(),
        2,
        "a typed name reads the same whether an account has it or not: {shown}"
    );
    open.end().await;
}

#[tokio::test]
async fn a_message_is_public_only_when_its_author_was_told() {
    let open = Open::new("averti").await;
    let server = &open.server;
    let messages = format!("/channels/{}/messages", open.room);
    let silent = server
        .sent_as_is(
            &open.bob,
            open.room,
            json!({ "content": "phrase sans marque" }),
        )
        .await;
    server
        .sent_as_is(
            &open.bob,
            open.room,
            json!({ "content": "phrase démentie", "public_web": false }),
        )
        .await;
    server
        .sent_as_is(
            &open.bob,
            open.room,
            json!({ "content": "", "poll": { "question": "sondage muet", "answers": ["oui", "non"] } }),
        )
        .await;
    server
        .sent_as_is(
            &open.bob,
            open.room,
            json!({ "content": "réponse avertie", "reply_to": silent, "public_web": true }),
        )
        .await;
    server
        .patch(
            &format!("{messages}/{silent}"),
            &open.bob,
            json!({ "content": "phrase sans marque, corrigée", "public_web": true }),
        )
        .await;
    let shown = open.shown().await;
    assert!(shown.contains("réponse avertie"), "{shown}");
    for hidden in ["sans marque", "démentie", "Sondage", "En réponse à"] {
        assert!(!shown.contains(hidden), "{hidden} in {shown}");
    }
    let inside = server.get(&messages, &open.owner).await.to_string();
    assert!(inside.contains("sans marque, corrigée") && inside.contains("démentie"));

    server
        .switch(&open.owner, open.guild, open.room, false)
        .await;
    server
        .sent(
            &open.bob,
            open.room,
            json!({ "content": "écrit salon fermé" }),
        )
        .await;
    server
        .switch(&open.owner, open.guild, open.room, true)
        .await;
    open.never(&["salon fermé", "réponse avertie"]).await;
    open.end().await;
}

#[tokio::test]
async fn someone_who_leaves_or_is_removed_takes_their_messages_off_the_page() {
    let open = Open::new("depart").await;
    let server = &open.server;
    let carol = server.register("carol").await;
    server.enter(&open.owner, open.guild, &carol).await;
    let left = server.say(&carol, open.room, "parole de carol").await;
    server
        .sent(
            &open.owner,
            open.room,
            json!({ "content": "bien reçu", "reply_to": left }),
        )
        .await;
    server.say(&open.bob, open.room, "parole de bob").await;
    let name = format!("/guilds/{}/public-web/name", open.guild);
    server.put(&name, &carol, json!({ "shown": true })).await;
    let shown = open.shown().await;
    assert!(shown.contains("qui\">carol<") && shown.contains("En réponse à carol"));

    server
        .ok(
            Method::DELETE,
            &format!("/guilds/{}/members/me", open.guild),
            &carol,
            None,
        )
        .await;
    server
        .ok(
            Method::DELETE,
            &format!("/guilds/{}/members/{}", open.guild, open.bob.id),
            &open.owner,
            None,
        )
        .await;
    let shown = open.shown().await;
    assert!(shown.contains("bien reçu"), "{shown}");
    for gone in ["parole de", "carol", "En réponse à"] {
        assert!(!shown.contains(gone), "{gone} in {shown}");
    }

    server.enter(&open.owner, open.guild, &carol).await;
    let shown = open.shown().await;
    assert!(shown.contains("parole de carol"), "{shown}");
    assert!(shown.contains("En réponse à Membre"), "{shown}");
    assert!(!shown.contains("qui\">carol<") && !shown.contains("parole de bob"));
    open.end().await;
}

#[tokio::test]
async fn a_forwarded_text_never_leaves_its_room() {
    let open = Open::new("transfert").await;
    let secret = open
        .server
        .channel(
            &open.owner,
            open.guild,
            json!({ "name": "bureau", "kind": "text" }),
        )
        .await;
    open.server.deny(&open.owner, secret, open.guild).await;
    let source = open
        .server
        .say(&open.owner, secret, "budget confidentiel")
        .await;
    open.server
        .post(
            &format!("/channels/{secret}/messages/{source}/forward"),
            &open.owner,
            json!({ "channel_id": open.room }),
        )
        .await;
    open.never(&["budget confidentiel", "bureau"]).await;
    open.end().await;
}

#[tokio::test]
async fn a_deleted_or_banned_person_disappears_with_their_messages() {
    let open = Open::new("parti").await;
    let carol = open.server.register("carol").await;
    open.server.enter(&open.owner, open.guild, &carol).await;
    open.server
        .say(&open.bob, open.room, "parole de banni")
        .await;
    open.server
        .say(&carol, open.room, "parole de compte supprimé")
        .await;
    let page = open.shown().await;
    assert!(page.contains("parole de banni") && page.contains("parole de compte supprimé"));
    open.server
        .run(&format!(
            "INSERT INTO guild_bans (guild_id, user_id) VALUES ({}, {})",
            open.guild, open.bob.id
        ))
        .await;
    assert!(!open.shown().await.contains("parole de banni"));
    open.server
        .ok(
            Method::DELETE,
            "/users/@me",
            &carol,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    let page = open.shown().await;
    assert!(!page.contains("parole"), "{page}");
    open.end().await;
}

#[tokio::test]
async fn a_robot_and_its_embeds_stay_inside() {
    let open = Open::new("robot").await;
    let created = open
        .server
        .post(
            "/applications",
            &open.owner,
            json!({ "name": "Facteur", "description": "Robot communautaire" }),
        )
        .await;
    let application = id_of(&created["application"]["id"]);
    open.server
        .post(
            &format!("/applications/{application}/install"),
            &open.owner,
            json!({ "guild_id": open.guild, "permissions": 3 }),
        )
        .await;
    let token = format!("Bot {}", created["token"].as_str().expect("token"));
    let robot = Account {
        authorization: token.clone(),
        identify: token,
        id: id_of(&created["application"]["bot"]["id"]),
    };
    open.server
        .sent(
            &robot,
            open.room,
            json!({ "content": "annonce du robot", "embeds": [{ "title": "encart privé", "description": "détail privé" }] }),
        )
        .await;
    open.never(&[
        "annonce du robot",
        "encart privé",
        "détail privé",
        "Facteur",
    ])
    .await;
    open.end().await;
}

#[tokio::test]
async fn a_poll_shows_neither_its_question_nor_its_answers() {
    let open = Open::new("sondage").await;
    open.server
        .sent(
            &open.bob,
            open.room,
            json!({ "content": "", "poll": { "question": "Quel mardi secret ?", "answers": ["Le premier", "Le second"] } }),
        )
        .await;
    open.never(&["mardi secret", "Le premier", "Le second"])
        .await;
    assert!(open.shown().await.contains("Sondage"));
    open.end().await;
}

#[tokio::test]
async fn a_message_held_by_moderation_is_never_shown_nor_its_alert() {
    let open = Open::new("retenu").await;
    let rule = open
        .server
        .post(
            &format!("/guilds/{}/automod/rules", open.guild),
            &open.owner,
            json!({
                "name": "Mot retenu",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["tournesol"] },
                "actions": [
                    { "type": "block_message" },
                    { "type": "send_alert", "channel_id": open.room.to_string() }
                ]
            }),
        )
        .await;
    assert_eq!(rule["enabled"], true, "{rule}");
    let messages = format!("/channels/{}/messages", open.room);
    let (status, answer) = open
        .server
        .call(
            Method::POST,
            &messages,
            &open.bob,
            Some(json!({ "content": "un tournesol caché", "public_web": true })),
        )
        .await;
    assert!(status.is_client_error(), "{status}: {answer}");
    let mut alerted = false;
    for _ in 0..50 {
        let inside = open.server.get(&messages, &open.owner).await.to_string();
        alerted = inside.contains("tournesol");
        if alerted {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(alerted, "the team reads the alert in the room");
    open.never(&["tournesol", "Mot retenu"]).await;
    open.end().await;
}

#[tokio::test]
async fn an_answer_for_one_person_is_never_shown() {
    let open = Open::new("reponse-privee").await;
    let created = open
        .server
        .post(
            &format!("/guilds/{}/automations", open.guild),
            &open.owner,
            json!({
                "name": "Commande /regles",
                "trigger": { "type": "slash_command", "name": "regles", "description": "Affiche les règles" },
                "actions": [{ "type": "reply_ephemeral", "content": "réponse pour une seule personne" }]
            }),
        )
        .await;
    let (mut socket, _) = open.server.connect(&open.bob).await;
    let (status, accepted) = open
        .server
        .call(
            Method::POST,
            "/interactions",
            &open.bob,
            Some(
                json!({ "type": "command", "channel_id": open.room, "command_id": created["id"] }),
            ),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let reply = dispatched(&mut socket, "MESSAGE_CREATE").await;
    assert_eq!(reply["app"]["ephemeral"], true, "{reply}");
    assert_eq!(reply["content"], "réponse pour une seule personne");
    open.never(&["réponse pour une seule personne", "regles"])
        .await;
    open.end().await;
}

#[tokio::test]
async fn a_message_that_disappears_is_never_shown() {
    let open = Open::new("duree").await;
    open.server
        .patch(
            "/users/@me/preferences",
            &open.bob,
            json!({ "disappearing_ttl_secs": 3600 }),
        )
        .await;
    let sent = open.server.say(&open.bob, open.room, "vite oublié").await;
    open.server
        .run(&format!(
            "UPDATE messages SET expires_at = {} WHERE id = {sent}",
            AppState::now_secs() + 3_600
        ))
        .await;
    open.server
        .say(&open.owner, open.room, "autre phrase")
        .await;
    let page = open.shown().await;
    assert!(page.contains("autre phrase") && !page.contains("vite oublié"));
    open.end().await;
}

#[tokio::test]
async fn threads_reactions_and_system_lines_have_no_place_on_the_page() {
    let open = Open::new("fils").await;
    let start = open.server.say(&open.bob, open.room, "sujet du fil").await;
    let thread = open
        .server
        .post(
            &format!("/channels/{}/messages/{start}/threads", open.room),
            &open.bob,
            json!({ "name": "fil-discret" }),
        )
        .await;
    let thread = id_of(&thread["id"]);
    open.server
        .post(
            &format!("/threads/{thread}/messages"),
            &open.bob,
            json!({ "content": "dit dans le fil" }),
        )
        .await;
    open.server
        .ok(
            Method::PUT,
            &format!(
                "/channels/{}/messages/{start}/reactions/%F0%9F%91%8D",
                open.room
            ),
            &open.owner,
            None,
        )
        .await;
    open.never(&["fil-discret", "dit dans le fil", "👍", "alice"])
        .await;
    open.server
        .nowhere(&format!("/public/g/{}/c/{thread}", open.guild))
        .await;
    open.end().await;
}

#[tokio::test]
async fn spoilers_leave_only_a_line_behind() {
    let open = Open::new("spoiler").await;
    open.server
        .say(&open.bob, open.room, "la fin : ||tout le monde survit||")
        .await;
    let source = open
        .server
        .sent(
            &open.bob,
            open.room,
            json!({ "content": "entièrement caché", "spoiler": true }),
        )
        .await;
    open.server
        .sent(
            &open.owner,
            open.room,
            json!({ "content": "je réponds", "reply_to": source }),
        )
        .await;
    open.never(&["tout le monde survit"]).await;
    assert!(open.shown().await.contains("Contenu masqué"));
    open.end().await;
}

#[tokio::test]
async fn a_revised_message_changes_its_page_and_its_quote_at_once() {
    let open = Open::new("reprise").await;
    let server = &open.server;
    let first = server.say(&open.bob, open.room, "première version").await;
    let message = format!("/channels/{}/messages/{first}", open.room);
    server
        .sent(
            &open.owner,
            open.room,
            json!({ "content": "bien noté", "reply_to": first }),
        )
        .await;
    assert_eq!(open.shown().await.matches("première version").count(), 2);
    for (content, text, quote, hidden) in [
        (
            "suite ||surprise||".to_string(),
            "suite <span class=\"voile\">Contenu masqué</span>",
            "En réponse à Membre : suite [spoiler]<",
            "surprise".to_string(),
        ),
        (
            format!("vu avec <@{}>", open.bob.id),
            "<p>vu avec @Membre</p>",
            "En réponse à Membre : vu avec @Membre<",
            open.bob.id.to_string(),
        ),
        (
            format!("https://{HOST}/invite/passage"),
            "<p>lien interne</p>",
            "En réponse à Membre : lien interne<",
            "passage".to_string(),
        ),
    ] {
        server
            .patch(&message, &open.bob, json!({ "content": content }))
            .await;
        let shown = open.shown().await;
        assert!(shown.contains(text) && shown.contains(quote), "{shown}");
        assert!(
            !shown.contains("première version") && !shown.contains(&hidden),
            "{hidden} in {shown}"
        );
    }
    server.ok(Method::DELETE, &message, &open.bob, None).await;
    let shown = open.shown().await;
    assert!(shown.contains("bien noté") && !shown.contains("En réponse à"));
    open.end().await;
}

#[tokio::test]
async fn a_name_appears_only_by_choice_and_never_for_a_protected_account() {
    let open = Open::new("nom").await;
    let server = &open.server;
    let junior = server.register_as("junior", true).await;
    server.enter(&open.owner, open.guild, &junior).await;
    server.say(&junior, open.room, "mot du protégé").await;
    server.say(&open.bob, open.room, "mot de bob").await;
    let path = format!("/guilds/{}/public-web/name", open.guild);
    let own = server.get(&path, &junior).await;
    assert_eq!(
        (&own["shown"], &own["sheltered"]),
        (&json!(false), &json!(true))
    );
    server
        .refused(
            Method::PUT,
            &path,
            &junior,
            Some(json!({ "shown": true })),
            SHELTERED,
        )
        .await;
    let chosen = server.put(&path, &open.bob, json!({ "shown": true })).await;
    assert_eq!(
        (&chosen["shown"], &chosen["name"]),
        (&json!(true), &json!("bob"))
    );
    let page = open.shown().await;
    assert!(
        page.contains("mot du protégé") && !page.contains("junior"),
        "{page}"
    );
    assert!(page.contains("class=\"qui\">bob<"), "{page}");
    let export = server.get("/users/@me/export", &open.bob).await;
    assert_eq!(export["public_names"], json!([open.guild]));
    server
        .put(&path, &open.bob, json!({ "shown": false }))
        .await;
    assert!(!open.shown().await.contains("qui\">bob<"));
    open.end().await;
}

#[tokio::test]
async fn pictures_lose_their_place_and_their_name_and_leave_with_the_message() {
    let open = Open::new("images").await;
    let server = &open.server;
    let mut published = Vec::new();
    for (name, kind, bytes) in [
        ("IMG_paul_dupont.jpg", "image/jpeg", located_jpeg()),
        ("capture_paul.png", "image/png", drawing(ImageFormat::Png)),
    ] {
        let file = server
            .upload(&open.bob, open.room, name, kind, &bytes)
            .await;
        let message = server
            .sent(
                &open.bob,
                open.room,
                json!({ "content": "", "attachment_ids": [file] }),
            )
            .await;
        published.push((file, message, kind));
    }
    for (name, kind, body) in [
        (
            "dessin_paul.svg",
            "image/svg+xml",
            "<svg xmlns=\"http://www.w3.org/2000/svg\"><script>1</script></svg>",
        ),
        (
            "page_paul.html",
            "text/html",
            "<html><script>1</script></html>",
        ),
    ] {
        let file = server
            .upload(&open.bob, open.room, name, kind, body.as_bytes())
            .await;
        server
            .sent(
                &open.bob,
                open.room,
                json!({ "content": "", "attachment_ids": [file] }),
            )
            .await;
        server.nowhere(&format!("/public/i/{file}")).await;
    }
    open.never(&["paul"]).await;
    let page = open.shown().await;
    assert_eq!(page.matches("<img ").count(), 2);
    assert_eq!(page.matches("Pièce jointe").count(), 2);
    for (file, _, kind) in &published {
        let (status, headers, bytes) = server.bytes(&format!("/public/i/{file}")).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers["content-type"], *kind);
        assert_eq!(headers["x-robots-tag"], "noindex");
        let disposition = headers["content-disposition"].to_str().expect("name");
        assert!(
            disposition.starts_with("inline; filename=\"image."),
            "{disposition}"
        );
        assert!(!bytes.windows(PLACE.len()).any(|part| part == PLACE));
        assert!(!bytes.windows(4).any(|part| part == b"Exif"));
    }
    let (jpeg, message, _) = published[0];
    server
        .ok(
            Method::DELETE,
            &format!("/channels/{}/messages/{message}", open.room),
            &open.bob,
            None,
        )
        .await;
    server.nowhere(&format!("/public/i/{jpeg}")).await;
    let (png, message, _) = published[1];
    let sensitive = format!("/channels/{}/messages/{message}/sensitive", open.room);
    server
        .put(&sensitive, &open.owner, json!({ "sensitive": true }))
        .await;
    server.nowhere(&format!("/public/i/{png}")).await;
    let page = open.shown().await;
    assert!(page.contains("Image masquée") && !page.contains("<img "));
    server
        .put(&sensitive, &open.owner, json!({ "sensitive": false }))
        .await;
    assert_eq!(
        server.bytes(&format!("/public/i/{png}")).await.0,
        StatusCode::OK
    );
    server
        .switch(&open.owner, open.guild, open.room, false)
        .await;
    server.nowhere(&format!("/public/i/{png}")).await;
    open.end().await;
}

#[tokio::test]
async fn managers_learn_nothing_about_rooms_they_cannot_see_and_never_overwrite_each_other() {
    let open = Open::new("gestion").await;
    let server = &open.server;
    let guild = open.guild;
    let role = server
        .role(
            &open.owner,
            guild,
            "Gestion",
            Permissions::MANAGE_GUILD,
            &open.bob,
        )
        .await;
    let secret = server
        .channel(
            &open.owner,
            guild,
            json!({ "name": "salle-des-coffres", "kind": "text" }),
        )
        .await;
    server.switch(&open.owner, guild, secret, true).await;
    server.deny(&open.owner, secret, role).await;
    let seen = server.settings(&open.bob, guild).await;
    assert_eq!(seen["concealed"], 1, "{seen}");
    let text = seen.to_string();
    assert!(!text.contains("salle-des-coffres") && !text.contains(&secret.to_string()));
    let (status, _) = server
        .call(
            Method::PUT,
            &format!("/guilds/{guild}/public-web/channels/{secret}"),
            &open.bob,
            Some(json!({ "open": false, "updated_at": seen["updated_at"] })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server
        .nowhere(&format!("/public/g/{guild}/c/{}", Snowflake::from_u64(5)))
        .await;

    let other = server
        .channel(
            &open.owner,
            guild,
            json!({ "name": "annonces", "kind": "text" }),
        )
        .await;
    server.switch(&open.owner, guild, other, true).await;
    server.switch(&open.owner, guild, other, false).await;
    server
        .refused(
            Method::PUT,
            &format!("/guilds/{guild}/public-web/channels/{other}"),
            &open.bob,
            Some(json!({ "open": true, "updated_at": seen["updated_at"] })),
            CHANGED,
        )
        .await;
    server.deny(&open.owner, other, guild).await;
    let fresh = server.settings(&open.owner, guild).await;
    server
        .refused(
            Method::PUT,
            &format!("/guilds/{guild}/public-web/channels/{other}"),
            &open.owner,
            Some(json!({ "open": true, "updated_at": fresh["updated_at"] })),
            PRIVATE,
        )
        .await;

    let carol = server.register("carol").await;
    server.enter(&open.owner, guild, &carol).await;
    for path in [
        "public-web".to_string(),
        format!("public-web/channels/{other}"),
    ] {
        let (status, _) = server
            .call(
                Method::PUT,
                &format!("/guilds/{guild}/{path}"),
                &carol,
                Some(if path.contains("channels") {
                    json!({ "open": true })
                } else {
                    json!({ "enabled": true })
                }),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    let (status, _) = server
        .call(
            Method::GET,
            &format!("/guilds/{guild}/public-web"),
            &carol,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server
        .patch(
            &format!("/guilds/{guild}/members/{}/timeout", open.bob.id),
            &open.owner,
            json!({ "duration_secs": 3_600 }),
        )
        .await;
    server
        .refused(
            Method::GET,
            &format!("/guilds/{guild}/public-web"),
            &open.bob,
            None,
            TIMED_OUT,
        )
        .await;
    open.end().await;
}

#[tokio::test]
async fn addresses_follow_the_server_and_the_sitemap_lists_only_what_is_open() {
    let open = Open::new("adresses").await;
    let server = &open.server;
    let page = open.shown().await;
    assert!(!page.contains("Rejoindre le serveur"));
    let map = server.page("/public/sitemap.xml").await;
    assert_eq!(map.status, StatusCode::OK);
    assert!(map
        .text
        .contains(&format!("<loc>https://{HOST}{}</loc>", open.path())));
    assert_eq!(map.text.matches("<url>").count(), 1);
    assert!(!map.text.contains("Atelier"));
    let robots = server.page("/robots.txt").await;
    assert!(robots
        .text
        .contains("Sitemap: https://chat.example.test/public/sitemap.xml"));
    assert!(!robots.text.contains("Disallow: /public"));

    let vanity = format!("/guilds/{}/vanity", open.guild);
    server
        .put(&vanity, &open.owner, json!({ "slug": "les-amis" }))
        .await;
    let named = format!("/public/g/les-amis/c/{}", open.room);
    let page = server.page(&named).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("href=\"/invite/les-amis\""));
    assert!(page
        .text
        .contains(&format!("rel=\"canonical\" href=\"https://{HOST}{named}\"")));
    server
        .put(&vanity, &open.owner, json!({ "slug": "les-proches" }))
        .await;
    server.nowhere(&named).await;
    let rival = server.guild(&open.bob, "Voisins").await;
    let other = server.text_room(&open.bob, rival).await;
    server
        .run("DELETE FROM guild_vanities WHERE slug = 'les-amis'")
        .await;
    server
        .put(
            &format!("/guilds/{rival}/vanity"),
            &open.bob,
            json!({ "slug": "les-amis" }),
        )
        .await;
    let taken = format!("/public/g/les-amis/c/{other}");
    server.nowhere(&taken).await;
    server.allow(&open.bob, rival, true).await;
    server.switch(&open.bob, rival, other, true).await;
    server.nowhere(&named).await;
    let page = server.page(&taken).await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(page.text.contains("Voisins") && !page.text.contains("Atelier"));
    server.allow(&open.bob, rival, false).await;
    server
        .put(
            &format!("/guilds/{}/admission", open.guild),
            &open.owner,
            json!({ "applications": true, "questions": [{ "id": "motif", "title": "Pourquoi venir ici ?", "kind": "short", "required": true }] }),
        )
        .await;
    let page = open.shown().await;
    assert!(page.contains("href=\"/invite/les-proches\""));
    assert!(!page.contains("Pourquoi venir"));
    server
        .switch(&open.owner, open.guild, open.room, false)
        .await;
    server.nowhere("/public/sitemap.xml").await;
    assert!(!server.page("/robots.txt").await.text.contains("Sitemap"));
    open.end().await;
}

#[tokio::test]
async fn long_rooms_are_paged_and_a_hurried_reader_waits() {
    let open = Open::new("pagination").await;
    let server = &open.server;
    let first = server.say(&open.bob, open.room, "message numéro 0").await;
    let mut rows = Vec::new();
    for index in 1..=54_u64 {
        rows.push(format!(
            "({}, {}, {}, 'message numéro {index}', 1)",
            first.as_u64() + index,
            open.room,
            open.bob.id
        ));
    }
    server
        .run(&format!(
            "INSERT INTO messages (id, channel_id, author_id, content, public_web) VALUES {}",
            rows.join(",")
        ))
        .await;
    let latest = open.shown().await;
    assert_eq!(latest.matches("<li id=").count(), 50);
    assert!(latest.contains("message numéro 54<") && !latest.contains("message numéro 4<"));
    let older = format!("{}?avant={}", open.path(), first.as_u64() + 5);
    assert!(latest.contains(&older), "{latest}");
    let page = server.page(&older).await;
    assert_eq!(page.text.matches("<li id=").count(), 5);
    assert_eq!(page.headers["x-robots-tag"], "noindex, follow, noarchive");
    assert!(page.text.contains("Messages plus récents"));
    let newer = format!("{}?apres={}", open.path(), first.as_u64() + 4);
    let page = server.page(&newer).await;
    assert_eq!(page.text.matches("<li id=").count(), 50);
    let mut limited = None;
    for _ in 0..80 {
        let page = server.page(&open.path()).await;
        if page.status == StatusCode::TOO_MANY_REQUESTS {
            limited = Some(page);
            break;
        }
    }
    let limited = limited.expect("a limit");
    assert!(limited.headers.contains_key("retry-after"));
    assert_eq!(limited.headers["x-robots-tag"], "noindex");
    assert!(limited.text.contains("lang=\"fr\""), "{}", limited.text);
    assert!(
        limited.text.contains("rechargez la page"),
        "{}",
        limited.text
    );
    server.get("/guilds", &open.owner).await;
    open.end().await;
}

#[tokio::test]
async fn boosts_unlock_slots_and_move_only_after_a_week() {
    let server = spawn_with("boosts", |state| {
        state.boosts.thresholds = [1, 2, 3];
    })
    .await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild = server.guild(&alice, "Atelier").await;
    let other = server.guild(&alice, "Autre").await;
    for id in [guild, other] {
        server.enter(&alice, id, &bob).await;
    }
    let path = format!("/guilds/{guild}/boosts");
    let seen = server.get(&path, &bob).await;
    assert_eq!((&seen["count"], &seen["tier"]), (&json!(0), &json!(0)));
    assert_eq!(
        seen["limits"],
        json!({ "emojis": 200, "stickers": 60, "sounds": 48 })
    );
    assert!(seen["own"]["account_ready_at"].is_i64(), "{seen}");
    server
        .refused(
            Method::PUT,
            &path,
            &bob,
            Some(json!({ "slots": 1 })),
            TOO_YOUNG,
        )
        .await;
    server
        .run("UPDATE users SET created_at = datetime('now', '-3 days')")
        .await;

    let filler: Vec<String> = (0..200)
        .map(|index| {
            format!(
                "({0}, {guild}, 'plein_{index}', {1}, '{0}_png')",
                5_000 + index,
                alice.id
            )
        })
        .collect();
    server
        .run(&format!(
            "INSERT INTO custom_emojis (id, guild_id, name, creator_id, stored_name) VALUES {}",
            filler.join(",")
        ))
        .await;
    let emoji = || async {
        let png = drawing(ImageFormat::Png);
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nnouvel\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"e.png\"\r\nContent-Type: image/png\r\n\r\n"
        )
        .into_bytes();
        body.extend_from_slice(&png);
        body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
        server
            .client
            .post(format!("{}/api/v1/guilds/{guild}/emojis", server.http))
            .header("authorization", &alice.authorization)
            .header(
                "content-type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body)
            .send()
            .await
            .expect("emoji")
            .status()
    };
    assert_eq!(emoji().await, StatusCode::BAD_REQUEST);

    let (mut socket, _) = server.connect(&alice).await;
    let placed = server.put(&path, &bob, json!({ "slots": 1 })).await;
    assert_eq!((&placed["count"], &placed["tier"]), (&json!(1), &json!(1)));
    assert_eq!(placed["limits"]["emojis"], 250);
    assert_eq!(
        (&placed["own"]["placed"], &placed["own"]["available"]),
        (&json!(1), &json!(1))
    );
    let told = dispatched(&mut socket, "GUILD_BOOSTS_UPDATE").await;
    assert_eq!(told, json!({ "guild_id": guild }));
    assert_eq!(emoji().await, StatusCode::CREATED);
    let journal = server
        .get(&format!("/guilds/{guild}/audit-logs"), &alice)
        .await
        .to_string();
    assert!(journal.contains("boost_update"));

    let badge = |place: Snowflake| {
        let path = format!("/users/{}/profile?guild_id={place}", bob.id);
        let server = &server;
        let alice = &alice;
        async move {
            server
                .get(&path, alice)
                .await
                .to_string()
                .contains("guild_supporter")
        }
    };
    assert!(badge(guild).await);
    assert!(
        !badge(other).await,
        "the badge never tells about another server"
    );
    let export = server.get("/users/@me/export", &bob).await;
    assert_eq!(export["guild_boosts"][0]["guild_id"], json!(guild));

    server
        .refused(
            Method::PUT,
            &path,
            &bob,
            Some(json!({ "slots": 3 })),
            NONE_LEFT,
        )
        .await;
    let withdrawn = server.put(&path, &bob, json!({ "slots": 0 })).await;
    assert_eq!(withdrawn["count"], 0);
    assert_eq!(withdrawn["used"]["emojis"], 201, "nothing is ever lost");
    assert_eq!(emoji().await, StatusCode::BAD_REQUEST);
    let elsewhere = format!("/guilds/{other}/boosts");
    server
        .refused(
            Method::PUT,
            &elsewhere,
            &bob,
            Some(json!({ "slots": 2 })),
            NONE_LEFT,
        )
        .await;
    server.put(&elsewhere, &bob, json!({ "slots": 1 })).await;
    server
        .run("UPDATE guild_boost_rests SET ready_at = 1")
        .await;
    server.put(&elsewhere, &bob, json!({ "slots": 2 })).await;
    server
        .ok(
            Method::DELETE,
            &format!("/guilds/{other}/members/me"),
            &bob,
            None,
        )
        .await;
    assert_eq!(server.get(&elsewhere, &alice).await["count"], 0);
    let carol = server.register("carol").await;
    let (status, _) = server.call(Method::GET, &path, &carol, None).await;
    assert_ne!(status, StatusCode::OK);
    server.cleanup().await;
}

#[tokio::test]
async fn role_styles_are_shared_live_and_checked_everywhere() {
    let server = spawn_with("roles", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild = server.guild(&alice, "Atelier").await;
    server.enter(&alice, guild, &bob).await;
    let (mut socket, _) = server.connect(&bob).await;
    let roles = format!("/guilds/{guild}/roles");
    let made = server
        .post(
            &roles,
            &alice,
            json!({ "name": "Aurore", "color": 255, "color_secondary": 65280, "style": "gradient" }),
        )
        .await;
    let told = dispatched(&mut socket, "GUILD_ROLE_CREATE").await;
    for shown in [&made, &told] {
        assert_eq!(shown["style"], "gradient");
        assert_eq!(shown["color_secondary"], 65_280);
    }
    let role = format!("{roles}/{}", id_of(&made["id"]));
    let shiny = server
        .patch(&role, &alice, json!({ "style": "holographic" }))
        .await;
    assert_eq!(shiny["style"], "holographic");
    assert!(shiny.get("color_secondary").is_none());
    dispatched(&mut socket, "GUILD_ROLE_UPDATE").await;
    let listed = server.get(&roles, &bob).await;
    assert!(listed
        .as_array()
        .expect("roles")
        .iter()
        .any(|role| role["style"] == "holographic"));
    let template = server
        .get(&format!("/guilds/{guild}/template"), &alice)
        .await
        .to_string();
    assert!(template.contains("holographic"), "{template}");
    for wrong in [
        json!({ "style": "gradient" }),
        json!({ "style": "gradient", "color_secondary": 16_777_216 }),
        json!({ "style": "rainbow" }),
        json!({ "style": "holographic", "color": 0 }),
    ] {
        let (status, answer) = server
            .call(Method::PATCH, &role, &alice, Some(wrong.clone()))
            .await;
        assert!(status.is_client_error(), "{wrong} {answer}");
    }
    let plain = server.patch(&role, &alice, json!({ "color": 0 })).await;
    assert!(plain.get("style").is_none(), "{plain}");
    let (status, _) = server
        .call(
            Method::PATCH,
            &format!("{roles}/{guild}"),
            &alice,
            Some(json!({ "style": "holographic", "color": 5 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    server.cleanup().await;
}

#[tokio::test]
async fn a_moderator_in_timeout_reads_nothing_of_the_team() {
    let server = spawn_with("suspendu", |_| {}).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild = server.guild(&alice, "Atelier").await;
    server.enter(&alice, guild, &bob).await;
    server.enter(&alice, guild, &carol).await;
    server
        .role(
            &alice,
            guild,
            "Moderation",
            Permissions::KICK_MEMBERS | Permissions::MANAGE_GUILD,
            &bob,
        )
        .await;
    let reports = format!("/guilds/{guild}/reports");
    server
        .post(
            &reports,
            &alice,
            json!({ "target_user_id": carol.id, "reason": "motif confidentiel" }),
        )
        .await;
    let listed = server.get(&reports, &bob).await;
    let report = id_of(&listed[0]["id"]);
    let one = format!("{reports}/{report}");
    let invites = format!("/guilds/{guild}/invites");
    assert_eq!(
        server
            .get(&invites, &bob)
            .await
            .as_array()
            .expect("list")
            .len(),
        2
    );
    server
        .patch(
            &format!("/guilds/{guild}/members/{}/timeout", bob.id),
            &alice,
            json!({ "duration_secs": 3_600 }),
        )
        .await;
    server
        .refused(Method::GET, &reports, &bob, None, TIMED_OUT)
        .await;
    server
        .refused(
            Method::PATCH,
            &one,
            &bob,
            Some(json!({ "status": "resolved" })),
            TIMED_OUT,
        )
        .await;
    let left = server.get(&invites, &bob).await;
    assert_eq!(left, json!([]), "only their own invitations are left");
    let listed = server.get(&reports, &alice).await;
    assert_eq!(listed[0]["status"], "open", "{listed}");
    server.cleanup().await;
}
