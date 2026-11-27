mod support;

use axum::routing::post;
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::{instance, users};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::auth::totp::{base32_decode, code_for_step, step_of};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j33 correct horse battery";
const TOTP_KEY: &str = "j34 system account administrator totp key 0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const LOCKED: u64 = 40054;
const READ_ONLY: u64 = 40055;
const RESERVED: u64 = 40056;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(200);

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
    db: Db,
    state: AppState,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j33-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(companion_timeout: Duration) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db.clone(), config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    state.companion_timeout = companion_timeout;
    state.announcement_pace = Duration::from_millis(10);
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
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
        db,
        state,
    }
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn seed(&self) -> Snowflake {
        rcord_server::system::ensure(&self.state)
            .await
            .expect("official account")
    }

    async fn register_raw(&self, username: &str) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("register request");
        let status = response.status();
        (status, response.json().await.unwrap_or(Value::Null))
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self.register_raw(username).await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            authorization: format!("Bearer {}", body["token"].as_str().expect("token")),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn login(&self, username: &str, password: &str, agent: &str) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url("/auth/login"))
            .header("User-Agent", agent)
            .json(&json!({ "username": username, "password": password }))
            .send()
            .await
            .expect("login request");
        let status = response.status();
        (status, response.json().await.unwrap_or(Value::Null))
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
            .header("Authorization", &account.authorization);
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

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn put(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, Some(json!({}))).await
    }

    async fn promote(&self, account: &Account) {
        sqlx::query("UPDATE users SET is_instance_admin = 1 WHERE id = ?")
            .bind(account.id.as_u64() as i64)
            .execute(&self.db.pool)
            .await
            .expect("promote");
        support::arm_admin(
            &self.client,
            &format!("{}/api/v1", self.http),
            account.authorization.trim_start_matches("Bearer "),
            PASSWORD,
        )
        .await;
    }

    async fn official_dm(
        &self,
        account: &Account,
        kind: &str,
        count: usize,
    ) -> (Value, Vec<Value>) {
        let deadline = Instant::now() + FRAME_TIMEOUT;
        loop {
            let (status, listed) = self.get("/dms", account).await;
            assert_eq!(status, StatusCode::OK, "{listed}");
            let channel = listed
                .as_array()
                .expect("dms")
                .iter()
                .find(|channel| channel["is_system_dm"] == true)
                .cloned();
            if let Some(channel) = channel {
                let id = channel["id"].as_str().expect("dm id").to_string();
                let (status, messages) = self.get(&format!("/dms/{id}/messages"), account).await;
                assert_eq!(status, StatusCode::OK, "{messages}");
                let notices: Vec<Value> = messages
                    .as_array()
                    .expect("messages")
                    .iter()
                    .filter(|message| message["system_notice_kind"] == kind)
                    .cloned()
                    .collect();
                if notices.len() >= count {
                    return (channel, notices);
                }
            }
            assert!(
                Instant::now() < deadline,
                "no {kind} notice reached the official conversation"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

fn code_of(body: &Value) -> u64 {
    body["code"].as_u64().unwrap_or_default()
}

fn totp_now(secret: &str) -> String {
    let key = base32_decode(secret).expect("base32 secret");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    code_for_step(&key, step_of(now))
}

async fn next_frame(socket: &mut Socket) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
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
    let token = account
        .authorization
        .strip_prefix("Bearer ")
        .expect("bearer token");
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": token } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

#[tokio::test]
async fn the_official_account_is_seeded_once_reserved_and_locked_everywhere() {
    let server = spawn_server(Duration::from_secs(15)).await;
    let system_id = server.seed().await;
    assert_eq!(server.seed().await, system_id);
    let (count, flag): (i64, i64) =
        sqlx::query_as("SELECT COUNT(*), MAX(is_system) FROM users WHERE is_system = 1")
            .fetch_one(&server.db.pool)
            .await
            .expect("system rows");
    assert_eq!((count, flag), (1, 1));
    let official = users::find_by_id(&server.db.pool, system_id)
        .await
        .expect("user")
        .expect("official row");
    assert_eq!(official.username, "rcord");
    assert_eq!(official.display_name.as_deref(), Some("rcord"));
    assert!(official.system);

    for reserved in [
        "rcord",
        "RCORD",
        "r.cord",
        "Écho",
        "Système",
        "Adm1n",
        "official",
        "clyde",
        "rcord_team",
    ] {
        let (status, body) = server.register_raw(reserved).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{reserved}: {body}");
        assert_eq!(code_of(&body), RESERVED, "{reserved}: {body}");
    }
    let alice = server.register("alice_j33").await;
    let bob = server.register("bob_j33").await;
    let (status, _) = server.register_raw("administrateur").await;
    assert_eq!(status, StatusCode::OK);
    for name in [
        "r\u{200B}cord",
        "Ｒｃｏｒｄ",
        "e\u{301}cho",
        "M o d e r a t o r",
    ] {
        let (status, body) = server
            .patch("/users/@me", &alice, json!({ "display_name": name }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{name:?}: {body}");
        assert_eq!(code_of(&body), RESERVED, "{name:?}");
    }
    let (status, _) = server
        .patch("/users/@me", &alice, json!({ "display_name": "Alice" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = server
        .post("/applications", &alice, json!({ "name": "Écho" }))
        .await;
    assert_eq!(
        (status, code_of(&body)),
        (StatusCode::BAD_REQUEST, RESERVED),
        "{body}"
    );

    let started = Instant::now();
    for (username, password) in [("rcord", "anything"), ("RCord", PASSWORD), ("rcord", "")] {
        let (status, body) = server.login(username, password, "j33-test").await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{username}: {body}");
        assert_eq!(code_of(&body), LOCKED);
    }
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "refused before any hashing"
    );
    let throttled: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM auth_throttle")
        .fetch_one(&server.db.pool)
        .await
        .expect("throttle rows");
    assert_eq!(throttled, 0);

    for body in [
        json!({ "user_id": system_id }),
        json!({ "username": "rcord" }),
    ] {
        let (status, refused) = server.post("/friends", &alice, body).await;
        assert_eq!(
            (status, code_of(&refused)),
            (StatusCode::FORBIDDEN, LOCKED),
            "{refused}"
        );
    }
    let (status, refused) = server
        .put(&format!("/friends/{system_id}/block"), &alice)
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, LOCKED),
        "{refused}"
    );
    let (status, refused) = server
        .post("/dms", &alice, json!({ "recipient_ids": [system_id] }))
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, LOCKED),
        "{refused}"
    );
    let (status, refused) = server
        .post(
            "/dms",
            &alice,
            json!({ "recipient_ids": [bob.id, system_id] }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, LOCKED),
        "{refused}"
    );

    server.promote(&alice).await;
    let (status, refused) = server
        .post(
            &format!("/admin/users/{system_id}/password"),
            &alice,
            json!({ "new_password": "another long password" }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, LOCKED),
        "{refused}"
    );
    let (status, refused) = server
        .patch(
            &format!("/admin/users/{system_id}"),
            &alice,
            json!({ "is_disabled": true }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, LOCKED),
        "{refused}"
    );
    let (status, refused) = server
        .patch(
            &format!("/admin/users/{system_id}"),
            &alice,
            json!({ "is_instance_admin": true }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, 40060),
        "{refused}"
    );
    let (status, refused) = server
        .post(
            &format!("/admin/users/{system_id}/warnings"),
            &alice,
            json!({ "reason": "test" }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, LOCKED),
        "{refused}"
    );
    assert_eq!(
        instance::set_admin_by_username(&server.db.pool, "rcord", true)
            .await
            .expect("promotion attempt"),
        None
    );
    let (status, listed) = server.get("/admin/users", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!listed
        .as_array()
        .expect("users")
        .iter()
        .any(|entry| entry["user"]["id"].snowflake() == Some(system_id)));
}

#[tokio::test]
async fn security_alerts_reach_a_read_only_official_conversation() {
    let server = spawn_server(Duration::from_secs(15)).await;
    let system_id = server.seed().await;
    let alice = server.register("alice_j33").await;
    let bob = server.register("bob_j33").await;
    let mut socket = connect(&server, &alice).await;

    let (status, changed) = server
        .post(
            "/auth/password",
            &alice,
            json!({ "current_password": PASSWORD, "new_password": "j33 brand new password" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let pushed = dispatch_where(&mut socket, "DM_MESSAGE_CREATE", |event| {
        event["message"]["system_notice_kind"] == "security"
    })
    .await;
    assert_eq!(pushed["channel"]["is_system_dm"], true);
    assert!(pushed["message"]["content"]
        .as_str()
        .expect("content")
        .contains("Mot de passe modifié"));
    assert_eq!(pushed["message"]["author_id"].snowflake(), Some(system_id));
    let (channel, notices) = server.official_dm(&alice, "security", 1).await;
    assert!(channel["recipients"]
        .as_array()
        .expect("recipients")
        .iter()
        .any(|member| member["system"] == true && member["id"].snowflake() == Some(system_id)));
    let dm_id = channel["id"].as_str().expect("dm id").to_string();
    let notice_id = notices[0]["id"].as_str().expect("notice id").to_string();

    let (status, setup) = server
        .post(
            "/auth/totp/setup",
            &alice,
            json!({ "password": "j33 brand new password" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{setup}");
    let secret = setup["secret"].as_str().expect("secret").to_string();
    let (status, enabled) = server
        .post(
            "/auth/totp/enable",
            &alice,
            json!({ "code": totp_now(&secret) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{enabled}");
    let (_, notices) = server.official_dm(&alice, "security", 2).await;
    assert!(notices.iter().any(|notice| notice["content"]
        .as_str()
        .unwrap_or_default()
        .contains("Double authentification activée")));

    let (status, _) = server
        .login(
            "bob_j33",
            PASSWORD,
            "Mozilla/5.0 (X11; Linux) J33Browser/1.0 `<b>`",
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, notices) = server.official_dm(&bob, "security", 1).await;
    let content = notices[0]["content"].as_str().expect("content");
    assert!(content.contains("Nouvelle connexion"), "{content}");
    assert!(content.contains("J33Browser/1.0"), "{content}");
    assert!(!content.contains("<b>"), "{content}");
    let mut latest = None;
    for _ in 0..21 {
        let (status, session) = server.login("bob_j33", PASSWORD, "j33-cli").await;
        assert_eq!(status, StatusCode::OK);
        latest = Some(session);
    }
    let session = latest.expect("last login");
    let bob = Account {
        authorization: format!("Bearer {}", session["token"].as_str().expect("token")),
        id: bob.id,
    };
    let (_, notices) = server.official_dm(&bob, "security", 20).await;
    let logins = notices
        .iter()
        .filter(|notice| {
            notice["content"]
                .as_str()
                .unwrap_or_default()
                .contains("Nouvelle connexion")
        })
        .count();
    assert_eq!(logins, 20, "login notices are capped at 20 per hour");
    let (status, changed) = server
        .post(
            "/auth/password",
            &bob,
            json!({ "current_password": PASSWORD, "new_password": "j33 bob brand new password" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    let (_, notices) = server.official_dm(&bob, "security", 21).await;
    assert!(notices.iter().any(|notice| notice["content"]
        .as_str()
        .unwrap_or_default()
        .contains("Mot de passe modifié")));

    let (status, refused) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "merci" }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, READ_ONLY),
        "{refused}"
    );
    for (method, path) in [
        (
            Method::PUT,
            format!("/dms/{dm_id}/messages/{notice_id}/reactions/%F0%9F%91%8D"),
        ),
        (Method::PUT, format!("/dms/{dm_id}/pins/{notice_id}")),
        (Method::POST, format!("/dms/{dm_id}/typing")),
        (Method::DELETE, format!("/dms/{dm_id}/recipients/@me")),
        (Method::DELETE, format!("/dms/{dm_id}/messages/{notice_id}")),
        (Method::PATCH, format!("/dms/{dm_id}")),
        (Method::POST, format!("/dms/{dm_id}/call/ring")),
    ] {
        let body = if method == Method::PATCH {
            Some(json!({ "name": "renommé" }))
        } else if method == Method::DELETE {
            None
        } else {
            Some(json!({}))
        };
        let (status, refused) = server.call(method.clone(), &path, &alice, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}: {refused}");
        assert_eq!(code_of(&refused), READ_ONLY, "{method} {path}: {refused}");
    }
    let (status, _) = server
        .post(
            &format!("/dms/{dm_id}/ack"),
            &alice,
            json!({ "message_id": notice_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, history) = server.get(&format!("/dms/{dm_id}/messages"), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(history
        .as_array()
        .expect("history")
        .iter()
        .all(|message| message["author_id"].snowflake() == Some(system_id)));
}

#[tokio::test]
async fn announcements_are_admin_only_batched_and_honour_the_opt_out_except_for_security() {
    let server = spawn_server(Duration::from_secs(15)).await;
    let system_id = server.seed().await;
    let alice = server.register("alice_j33").await;
    let bob = server.register("bob_j33").await;
    server.promote(&alice).await;
    let (status, _) = server
        .patch(
            "/users/@me/settings",
            &bob,
            json!({ "ui": { "receive_system_announcements": false } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, settings) = server.get("/users/@me/settings", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(settings["ui"]["receive_system_announcements"], false);
    let mut bob_socket = connect(&server, &bob).await;

    let mut ids = SnowflakeGenerator::new(9);
    for index in 0..150 {
        let id = ids.generate();
        users::insert(&server.db.pool, id, &format!("simule{index:03}"), "!")
            .await
            .expect("simulated user");
        if index < 10 {
            sqlx::query(
                "INSERT INTO user_ui_preferences (user_id, receive_system_announcements, updated_at) VALUES (?, 0, 1)",
            )
            .bind(id.as_u64() as i64)
            .execute(&server.db.pool)
            .await
            .expect("opt out");
        }
    }

    let (status, refused) = server
        .post(
            "/admin/system-announcements",
            &bob,
            json!({ "title": "Intrus", "body": "Pas admin" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    for (body, expected) in [
        (
            json!({ "title": "t".repeat(121), "body": "corps" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "title": "Titre", "body": "é".repeat(4001) }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "title": "Titre", "body": "<script>alert(1)</script>" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "title": "Titre", "body": "[x](javascript:alert(1))" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "title": "Titre", "body": "corps", "severity": "critical" }),
            StatusCode::UNPROCESSABLE_ENTITY,
        ),
    ] {
        let (status, refused) = server
            .post("/admin/system-announcements", &alice, body.clone())
            .await;
        assert_eq!(status, expected, "{body}: {refused}");
    }

    let started = Instant::now();
    let (status, announced) = server
        .post(
            "/admin/system-announcements",
            &alice,
            json!({ "title": "Maintenance du Pi", "body": "Redémarrage **ce soir** à 22 h.", "severity": "maintenance" }),
        )
        .await;
    let elapsed = started.elapsed();
    assert_eq!(status, StatusCode::OK, "{announced}");
    assert_eq!(announced["recipient_count"], 141, "{announced}");
    assert_eq!(announced["severity"], "maintenance");
    assert!(elapsed < Duration::from_secs(10), "{elapsed:?}");
    println!("announcement to 141 of 152 accounts written in {elapsed:?}");
    let written: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dm_messages WHERE system_notice_kind = 'announcement' AND author_id = ?",
    )
    .bind(system_id.as_u64() as i64)
    .fetch_one(&server.db.pool)
    .await
    .expect("announcement rows");
    assert_eq!(written, 141);
    let channels: i64 =
        sqlx::query_scalar("SELECT COUNT(DISTINCT dm_id) FROM dm_recipients WHERE user_id = ?")
            .bind(system_id.as_u64() as i64)
            .fetch_one(&server.db.pool)
            .await
            .expect("official dms");
    assert_eq!(channels, 141);
    let (_, notices) = server.official_dm(&alice, "announcement", 1).await;
    assert!(notices[0]["content"]
        .as_str()
        .expect("content")
        .starts_with("**[Maintenance] Maintenance du Pi**"));
    let (status, listed) = server.get("/dms", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!listed
        .as_array()
        .expect("dms")
        .iter()
        .any(|channel| channel["is_system_dm"] == true));

    let (status, refused) = server
        .post(
            "/admin/system-announcements",
            &alice,
            json!({ "title": "Encore", "body": "Trop tôt" }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{refused}");

    let (status, targeted) = server
        .post(
            "/admin/system-announcements",
            &alice,
            json!({ "title": "Votre compte", "body": "Merci de vérifier vos sessions.", "severity": "security", "target_user_id": bob.id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{targeted}");
    assert_eq!(targeted["recipient_count"], 1);
    let pushed = dispatch_where(&mut bob_socket, "DM_MESSAGE_CREATE", |event| {
        event["message"]["system_notice_kind"] == "security"
    })
    .await;
    assert_eq!(pushed["channel"]["is_system_dm"], true);
    assert!(pushed["message"]["content"]
        .as_str()
        .expect("content")
        .contains("[Sécurité] Votre compte"));
    let (status, quiet) = server
        .post(
            "/admin/system-announcements",
            &alice,
            json!({ "title": "Info ciblée", "body": "Ignorée", "target_user_id": bob.id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{quiet}");
    assert_eq!(quiet["recipient_count"], 0);
    let (status, history) = server.get("/admin/system-announcements", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history.as_array().map(Vec::len), Some(3));
    let (status, _) = server.get("/admin/system-announcements", &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, warned) = server
        .post(
            &format!("/admin/users/{}/warnings", bob.id),
            &alice,
            json!({ "reason": "Spam répété" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{warned}");
    let (_, notices) = server.official_dm(&bob, "moderation", 1).await;
    assert!(notices[0]["content"]
        .as_str()
        .expect("content")
        .contains("> Spam répété"));
}

#[derive(Clone, Default)]
struct Engine {
    seen: Arc<StdMutex<Vec<Value>>>,
}

async fn spawn_engine() -> (String, Engine) {
    let engine = Engine::default();
    let recorder = engine.clone();
    let slow_recorder = engine.clone();
    let app = Router::new()
        .route(
            "/v1/chat/completions",
            post(move |Json(body): Json<Value>| {
                let recorder = recorder.clone();
                async move {
                    recorder.seen.lock().expect("seen").push(body);
                    Json(json!({ "choices": [{ "message": { "content": format!("Réponse locale {}", "é".repeat(2500)) } }] }))
                }
            }),
        )
        .route(
            "/slow",
            post(move |Json(body): Json<Value>| {
                let recorder = slow_recorder.clone();
                async move {
                    recorder.seen.lock().expect("seen").push(body);
                    tokio::time::sleep(Duration::from_secs(5)).await;
                    Json(json!({ "choices": [{ "message": { "content": "trop tard" } }] }))
                }
            }),
        );
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("engine port");
    let addr = listener.local_addr().expect("engine address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), engine)
}

#[tokio::test]
async fn ask_stays_hidden_until_an_admin_enables_a_private_engine_then_is_bounded() {
    let server = spawn_server(Duration::from_millis(800)).await;
    let alice = server.register("alice_j33").await;
    let bob = server.register("bob_j33").await;
    let carol = server.register("carol_j33").await;
    server.promote(&alice).await;
    let (status, guild) = server
        .post("/guilds", &alice, json!({ "name": "Atelier J33" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{guild}");
    let guild_id = guild["id"].as_str().expect("guild id").to_string();
    let (status, since) = server
        .get(
            &format!("/guilds/{guild_id}/members/{}/joined", alice.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{since}");
    assert!(
        since["joined_at"]
            .as_i64()
            .is_some_and(|at| at > 1_700_000_000),
        "{since}"
    );
    let (status, _) = server
        .get(
            &format!("/guilds/{guild_id}/members/{}/joined", alice.id),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .get(
            &format!("/guilds/{guild_id}/members/{}/joined", bob.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, idle) = server.get("/companion/status", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(idle["ask_enabled"], false);
    assert!(idle["version"]
        .as_str()
        .is_some_and(|version| !version.is_empty()));
    let (status, _) = server
        .post("/companion/ask", &bob, json!({ "question": "Bonjour ?" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (base, engine) = spawn_engine().await;
    let (status, _) = server
        .patch(
            "/admin/companion-ai",
            &bob,
            json!({ "enabled": true, "endpoint": base, "model": "llama3.2" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.get("/admin/companion-ai", &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, refused) = server
        .patch(
            "/admin/companion-ai",
            &alice,
            json!({ "enabled": true, "endpoint": "https://api.example.com", "model": "llama3.2" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, saved) = server
        .patch(
            "/admin/companion-ai",
            &alice,
            json!({ "enabled": true, "endpoint": base, "model": "llama3.2" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["enabled"], true);
    let (status, ready) = server.get("/companion/status", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ready["ask_enabled"], true);
    assert!(ready.get("endpoint").is_none());

    let (status, refused) = server
        .post(
            "/companion/ask",
            &bob,
            json!({ "question": "q".repeat(1001) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, answer) = server
        .post(
            "/companion/ask",
            &bob,
            json!({ "question": "Quelle heure est-il ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["local"], true);
    assert_eq!(answer["truncated"], true);
    assert_eq!(answer["model"], "llama3.2");
    assert_eq!(
        answer["answer"].as_str().expect("answer").chars().count(),
        2000
    );
    {
        let seen = engine.seen.lock().expect("seen");
        assert_eq!(seen.len(), 1);
        let messages = seen[0]["messages"].as_array().expect("messages");
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[1]["content"], "Quelle heure est-il ?");
        assert_eq!(seen[0]["model"], "llama3.2");
    }
    for _ in 0..4 {
        let (status, _) = server
            .post("/companion/ask", &bob, json!({ "question": "Encore ?" }))
            .await;
        assert_eq!(status, StatusCode::OK);
    }
    let (status, _) = server
        .post(
            "/companion/ask",
            &bob,
            json!({ "question": "Une de trop ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    let (status, _) = server
        .patch(
            "/admin/companion-ai",
            &alice,
            json!({ "endpoint": format!("{base}/slow") }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let started = Instant::now();
    let (status, _) = server
        .post("/companion/ask", &carol, json!({ "question": "Lent ?" }))
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );

    let (status, _) = server
        .patch("/admin/companion-ai", &alice, json!({ "enabled": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post(
            "/companion/ask",
            &carol,
            json!({ "question": "Et maintenant ?" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

async fn cli(config: &Config, args: &[&str]) -> anyhow::Result<String> {
    use clap::Parser;
    let mut full = vec!["rcord-cli"];
    full.extend_from_slice(args);
    let parsed = rcord_cli::Cli::try_parse_from(full)?;
    let mut out = Vec::new();
    rcord_cli::execute(parsed, Some(config.clone()), &mut out).await?;
    Ok(String::from_utf8(out)?)
}

#[tokio::test]
async fn the_cli_announces_from_the_database_and_freezes_the_ai_endpoint() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let root = std::env::temp_dir().join(format!("rcord-j33-cli-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&root).expect("scratch");
    let mut config = test_config();
    config.database_url = format!(
        "sqlite://{}?mode=rwc",
        root.join("rcord.db").to_string_lossy().replace('\\', "/")
    );
    config.data_dir = root.clone();
    config.attachment_dir = root.join("attachments");
    let db = Db::connect(&config.database_url)
        .await
        .expect("file database");
    let mut ids = SnowflakeGenerator::new(12);
    let reader = ids.generate();
    users::insert(&db.pool, reader, "lecteur_j33", "!")
        .await
        .expect("reader");

    let printed = cli(
        &config,
        &[
            "admin",
            "announce",
            "--title",
            "Mise à jour",
            "--body",
            "Version **0.2** déployée.",
            "--severity",
            "maintenance",
        ],
    )
    .await
    .expect("announce");
    let announced: Value = serde_json::from_str(printed.trim()).expect("announcement json");
    assert_eq!(announced["recipient_count"], 1);
    assert_eq!(announced["author_id"], Value::Null);
    let error = cli(
        &config,
        &[
            "admin",
            "announce",
            "--title",
            "Encore",
            "--body",
            "Trop tôt",
        ],
    )
    .await
    .expect_err("one instance-wide announcement per minute");
    assert!(format!("{error:#}").contains("per minute"), "{error:#}");
    let target = reader.as_u64().to_string();
    let printed = cli(
        &config,
        &[
            "admin",
            "announce",
            "--title",
            "Pour vous",
            "--body",
            "Message ciblé",
            "--user",
            &target,
        ],
    )
    .await
    .expect("targeted");
    let targeted: Value = serde_json::from_str(printed.trim()).expect("targeted json");
    assert_eq!(targeted["recipient_count"], 1);
    let error = cli(
        &config,
        &["admin", "announce", "--title", "x", "--body", "<b>html</b>"],
    )
    .await
    .expect_err("raw html");
    assert!(format!("{error:#}").contains("HTML"), "{error:#}");
    let stored: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM dm_messages WHERE system_notice_kind = 'announcement'",
    )
    .fetch_one(&db.pool)
    .await
    .expect("notices");
    assert_eq!(stored, 2);

    assert!(cli(
        &config,
        &[
            "admin",
            "companion-ai",
            "--enabled",
            "true",
            "--endpoint",
            "https://api.example.com",
            "--model",
            "llama3.2"
        ]
    )
    .await
    .is_err());
    let printed = cli(
        &config,
        &[
            "admin",
            "companion-ai",
            "--enabled",
            "true",
            "--endpoint",
            "http://192.168.1.20:11434/",
            "--model",
            "llama3.2",
        ],
    )
    .await
    .expect("companion settings");
    let settings: Value = serde_json::from_str(printed.trim()).expect("settings json");
    assert_eq!(settings["enabled"], true);
    assert_eq!(settings["endpoint"], "http://192.168.1.20:11434");
    assert!(
        instance::companion_ai(&db.pool)
            .await
            .expect("stored")
            .enabled
    );
    let printed = cli(&config, &["admin", "companion-ai", "--enabled", "false"])
        .await
        .expect("disable");
    let disabled: Value = serde_json::from_str(printed.trim()).expect("disabled json");
    assert_eq!(disabled["enabled"], false);
    db.pool.close().await;
    for _ in 0..50 {
        if std::fs::remove_dir_all(&root).is_ok() || !root.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}
