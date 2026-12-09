use crate::common;

use futures_util::{SinkExt, StreamExt};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rcord_db::repos::sessions::token_hash;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::auth::totp::{base32_decode, code_for_step, step_of};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::middleware::client_ip::{ProxySecret, TrustedProxies, PROXY_SECRET_HEADER};
use rcord_server::middleware::security_headers::{AllowedOrigins, CONTENT_POLICY};
use rcord_server::state::AppState;
use reqwest::header::{HeaderMap, CONTENT_TYPE};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::io::Write;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};
use tracing::{Level, Metadata};
use tracing_subscriber::filter::{self, LevelFilter};
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::Layer;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_INVALID_SESSION: u64 = 9;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j6 correct horse battery";
const BOUNDARY: &str = "rcord-j6-boundary-7d2e";
const LOCAL_ORIGIN: &str = "http://127.0.0.1:4173";
const FOREIGN_ORIGIN: &str = "https://evil.example";
const TOTP_KEY: &str = "j15 e2e security totp sealing key 0123456789";
const PROXY_SECRET: &str = "j15-e2e-security-proxy-secret-0123456789abc";

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

#[derive(Clone, Default)]
pub(crate) struct Capture(Arc<Mutex<Vec<u8>>>);

impl Capture {
    pub(crate) fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap_or_else(PoisonError::into_inner)).into_owned()
    }
}

impl Write for Capture {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

static CAPTURING: AtomicBool = AtomicBool::new(false);
static ACTIVE_CAPTURE: Mutex<Option<Capture>> = Mutex::new(None);

fn capturing(metadata: &Metadata<'_>) -> bool {
    *metadata.level() <= Level::DEBUG && CAPTURING.load(Ordering::Acquire)
}

struct ActiveCapture;

impl<'a> MakeWriter<'a> for ActiveCapture {
    type Writer = Capture;

    fn make_writer(&'a self) -> Self::Writer {
        ACTIVE_CAPTURE
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_default()
    }
}

static CAPTURE_TURN: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub(crate) struct CaptureGuard {
    _turn: tokio::sync::MutexGuard<'static, ()>,
}

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        CAPTURING.store(false, Ordering::Release);
        *ACTIVE_CAPTURE
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }
}

pub(crate) async fn capture_logs() -> (Capture, CaptureGuard) {
    let turn = CAPTURE_TURN.lock().await;
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        tracing_subscriber::registry()
            .with(
                tracing_subscriber::fmt::layer()
                    .with_ansi(false)
                    .with_writer(ActiveCapture)
                    .with_filter(
                        filter::dynamic_filter_fn(|metadata, _| capturing(metadata))
                            .with_max_level_hint(LevelFilter::DEBUG),
                    ),
            )
            .init();
    });
    let capture = Capture::default();
    *ACTIVE_CAPTURE
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Some(capture.clone());
    CAPTURING.store(true, Ordering::Release);
    (capture, CaptureGuard { _turn: turn })
}

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
    state: AppState,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

fn config_in(root: &std::path::Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "127.0.0.1".into(),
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
    std::env::temp_dir().join(format!(
        "rcord-e2e-j6-{label}-{}-{stamp}",
        std::process::id()
    ))
}

async fn spawn_server() -> TestServer {
    spawn_server_with(HttpPolicy::default()).await
}

async fn spawn_server_with(policy: HttpPolicy) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(&format!("w{worker}"));
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    let mut policy = policy;
    policy.trusted_proxies = policy
        .trusted_proxies
        .with_secret(ProxySecret::parse(PROXY_SECRET).expect("proxy secret"));
    state.http = Arc::new(policy);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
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
        files,
        state,
    }
}

fn png() -> Vec<u8> {
    let picture = DynamicImage::ImageRgb8(RgbImage::from_fn(64, 64, |x, y| {
        Rgb([(x * 4) as u8, (y * 4) as u8, 120])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, ImageFormat::Png)
        .expect("png");
    cursor.into_inner()
}

fn multipart(fields: &[(&str, String)], file: (&str, &str, &[u8])) -> Vec<u8> {
    let mut body = Vec::new();
    for (name, value) in fields {
        let part = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
        );
        body.extend_from_slice(part.as_bytes());
    }
    let (filename, content_type, bytes) = file;
    let head = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {content_type}\r\n\r\n"
    );
    body.extend_from_slice(head.as_bytes());
    body.extend_from_slice(bytes);
    body.extend_from_slice(b"\r\n");
    body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn totp_now(secret: &str, offset_steps: u64) -> String {
    let key = base32_decode(secret).expect("base32 secret");
    code_for_step(&key, step_of(unix_now()) + offset_steps)
}

fn code_outside_the_window(secret: &str) -> String {
    let key = base32_decode(secret).expect("base32 secret");
    let current = step_of(unix_now());
    let near: Vec<String> = (current.saturating_sub(2)..=current + 3)
        .map(|step| code_for_step(&key, step))
        .collect();
    (0..10u32)
        .map(|candidate| format!("{candidate:06}"))
        .find(|candidate| !near.contains(candidate))
        .expect("a code outside the window")
}

fn parsed(text: String) -> Value {
    serde_json::from_str(&text).unwrap_or(Value::String(text))
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> (StatusCode, HeaderMap, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if headers
            .iter()
            .any(|(name, _)| name.starts_with("x-forwarded-"))
        {
            request = request.header(PROXY_SECRET_HEADER, PROXY_SECRET);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("request");
        let status = response.status();
        let headers = response.headers().clone();
        let text = response.text().await.expect("body");
        (status, headers, parsed(text))
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, _, value) = self
            .send(method, path, Some(&account.token), &[], body)
            .await;
        (status, value)
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn register_as(&self, username: &str, agent: &str) -> Account {
        let (status, _, body) = self
            .send(
                Method::POST,
                "/auth/register",
                None,
                &[("user-agent", agent)],
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn register(&self, username: &str) -> Account {
        self.register_as(username, "rcord-e2e").await
    }

    async fn login_with(
        &self,
        username: &str,
        password: &str,
        totp_code: Option<&str>,
        headers: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let mut body = json!({ "username": username, "password": password });
        if let Some(code) = totp_code {
            body["totp_code"] = json!(code);
        }
        let (status, _, value) = self
            .send(Method::POST, "/auth/login", None, headers, Some(body))
            .await;
        (status, value)
    }

    async fn session(&self, username: &str, id: Snowflake, headers: &[(&str, &str)]) -> Account {
        let (status, body) = self.login_with(username, PASSWORD, None, headers).await;
        assert_eq!(status, StatusCode::OK, "login {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id,
        }
    }

    fn cleanup(&self) {
        let _ = std::fs::remove_dir_all(&self.files);
    }
}

async fn next_frame(socket: &mut Socket) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("gateway frame before timeout")
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).expect("gateway json");
        }
    }
}

async fn next_dispatch(socket: &mut Socket, event: &str) -> Value {
    loop {
        let frame = next_frame(socket).await;
        assert_ne!(
            frame["op"], OP_INVALID_SESSION,
            "session invalidated while waiting for {event}"
        );
        if frame["op"] == OP_DISPATCH && frame["t"] == event {
            return frame["d"].clone();
        }
    }
}

async fn invalidated(socket: &mut Socket) {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_INVALID_SESSION {
            return;
        }
    }
}

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    let hello = next_frame(&mut socket).await;
    assert_eq!(hello["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    next_dispatch(&mut socket, "READY").await;
    socket
}

fn session_ids(list: &Value) -> Vec<Snowflake> {
    list.as_array()
        .expect("sessions")
        .iter()
        .filter_map(|session| session["id"].snowflake())
        .collect()
}

#[tokio::test]
async fn sessions_are_stored_hashed_listed_and_revoked_with_their_gateway() {
    let server = spawn_server().await;
    let alice = server
        .register_as("alice", "Mozilla/5.0 (Windows NT 10.0) Chrome/130.0")
        .await;
    let laptop = server
        .session(
            "alice",
            alice.id,
            &[("user-agent", "Mozilla/5.0 (X11; Linux) Firefox/131.0")],
        )
        .await;
    let phone = server
        .session(
            "alice",
            alice.id,
            &[
                ("user-agent", "rcord-mobile/1.0"),
                ("x-forwarded-for", "198.51.100.23"),
                ("x-forwarded-proto", "https"),
            ],
        )
        .await;
    let bob = server.register("bob").await;

    let pool = &server.state.db.pool;
    let stored: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT token_hash, user_agent, ip_addr FROM sessions WHERE user_id = ? ORDER BY created_at, id",
    )
    .bind(alice.id.as_u64() as i64)
    .fetch_all(pool)
    .await
    .expect("stored sessions");
    assert_eq!(stored.len(), 3);
    let columns: Vec<String> =
        sqlx::query_as::<_, (String,)>("SELECT name FROM pragma_table_info('sessions')")
            .fetch_all(pool)
            .await
            .expect("columns")
            .into_iter()
            .map(|(name,)| name)
            .collect();
    assert!(!columns.iter().any(|name| name == "token"));
    let mut hashes = Vec::new();
    for account in [&alice, &laptop, &phone, &bob] {
        let hash = token_hash(&account.token);
        assert_eq!(hash.len(), 64);
        assert_ne!(hash, account.token);
        let (clear,) = sqlx::query_as::<_, (i64,)>(
            "SELECT COUNT(*) FROM sessions
             WHERE token_hash = ?1 OR instr(token_hash, ?1) > 0
                OR instr(COALESCE(user_agent, ''), ?1) > 0 OR instr(COALESCE(ip_addr, ''), ?1) > 0",
        )
        .bind(&account.token)
        .fetch_one(pool)
        .await
        .expect("clear token lookup");
        assert_eq!(clear, 0, "a clear token reached the sessions table");
        let (hashed,) =
            sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM sessions WHERE token_hash = ?")
                .bind(&hash)
                .fetch_one(pool)
                .await
                .expect("hash lookup");
        assert_eq!(hashed, 1);
        hashes.push(hash);
    }
    assert!(stored.iter().all(|(hash, _, _)| hashes.contains(hash)));

    let (status, list) = server.get("/auth/sessions", &alice).await;
    assert_eq!(status, StatusCode::OK, "{list}");
    let entries = list.as_array().expect("sessions");
    assert_eq!(entries.len(), 3);
    let current: Vec<&Value> = entries.iter().filter(|s| s["current"] == true).collect();
    assert_eq!(current.len(), 1);
    assert!(entries
        .iter()
        .any(|s| s["user_agent"] == "rcord-mobile/1.0" && s["ip_addr"] == "198.51.100.0/24"));
    assert!(entries
        .iter()
        .any(|s| s["current"] == true
            && s["user_agent"] == "Mozilla/5.0 (Windows NT 10.0) Chrome/130.0"));
    assert!(entries.iter().all(|s| s["ip_addr"].is_string()
        && s["created_at"].as_i64().is_some_and(|t| t > 1_700_000_000)
        && s["last_seen_at"].as_i64() >= s["created_at"].as_i64()
        && s["expires_at"].as_i64() > s["created_at"].as_i64()));
    assert!(!list.to_string().contains(&alice.token));
    let (status, laptop_view) = server.get("/auth/sessions", &laptop).await;
    assert_eq!(status, StatusCode::OK);
    let laptop_id = laptop_view
        .as_array()
        .expect("sessions")
        .iter()
        .find(|s| s["current"] == true)
        .and_then(|s| s["id"].snowflake())
        .expect("laptop session id");
    let (_, bob_view) = server.get("/auth/sessions", &bob).await;
    assert_eq!(session_ids(&bob_view).len(), 1);

    let mut alice_socket = connect_as(&server, &alice).await;
    let mut laptop_socket = connect_as(&server, &laptop).await;
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/auth/sessions/{laptop_id}"),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, revoked) = server
        .call(
            Method::DELETE,
            &format!("/auth/sessions/{laptop_id}"),
            &alice,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    assert_eq!(revoked["revoked_sessions"], 1);
    tokio::time::timeout(Duration::from_secs(3), invalidated(&mut laptop_socket))
        .await
        .expect("the revoked session is cut off at once");
    assert_eq!(
        server.get("/users/me", &laptop).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, _) = server
        .call(
            Method::PATCH,
            "/users/me",
            &alice,
            Some(json!({ "bio": "toujours là" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let update = next_dispatch(&mut alice_socket, "USER_UPDATE").await;
    assert_eq!(update["bio"], "toujours là");
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/auth/sessions/{laptop_id}"),
            &alice,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, list) = server.get("/auth/sessions", &alice).await;
    assert_eq!(session_ids(&list).len(), 2);
    let (status, others) = server
        .call(Method::DELETE, "/auth/sessions", &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(others["revoked_sessions"], 1);
    assert_eq!(
        server.get("/users/me", &phone).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (_, list) = server.get("/auth/sessions", &alice).await;
    assert_eq!(session_ids(&list).len(), 1);
    assert_eq!(list[0]["current"], true);
    assert_eq!(server.get("/users/me", &bob).await.0, StatusCode::OK);

    let (status, _, _) = server
        .send(Method::POST, "/auth/logout", Some(&alice.token), &[], None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        server.get("/auth/sessions", &alice).await.0,
        StatusCode::UNAUTHORIZED
    );
    server.cleanup();
}

#[tokio::test]
async fn two_factor_authentication_guards_login_until_it_is_disabled() {
    let server = spawn_server().await;
    let carol = server.register("carol").await;
    let other = server.session("carol", carol.id, &[]).await;
    let mut other_socket = connect_as(&server, &other).await;

    let (status, _) = server
        .post("/auth/totp/enable", &carol, json!({ "code": "123456" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .post(
            "/auth/totp/setup",
            &carol,
            json!({ "password": "wrong password" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, first) = server
        .post("/auth/totp/setup", &carol, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, setup) = server
        .post("/auth/totp/setup", &carol, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let secret = setup["secret"].as_str().expect("secret").to_string();
    assert_ne!(first["secret"], setup["secret"]);
    assert_eq!(secret.len(), 32);
    assert_eq!(
        setup["uri"],
        format!("otpauth://totp/rcord:carol?secret={secret}&issuer=rcord&algorithm=SHA1&digits=6&period=30")
    );
    let (status, _) = server
        .post("/auth/totp/enable", &carol, json!({ "code": "12ab56" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let stale_secret = first["secret"].as_str().expect("first secret");
    let (status, _) = server
        .post(
            "/auth/totp/enable",
            &carol,
            json!({ "code": totp_now(stale_secret, 0) }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, enabled) = server
        .post(
            "/auth/totp/enable",
            &carol,
            json!({ "code": totp_now(&secret, 0) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{enabled}");
    assert_eq!(enabled["revoked_sessions"], 1);
    let backup_codes: Vec<String> = enabled["backup_codes"]
        .as_array()
        .expect("backup codes")
        .iter()
        .map(|code| code.as_str().expect("code").to_string())
        .collect();
    assert_eq!(backup_codes.len(), 8);
    assert!(backup_codes
        .iter()
        .all(|code| code.len() == 19 && code.matches('-').count() == 3));
    tokio::time::timeout(Duration::from_secs(3), invalidated(&mut other_socket))
        .await
        .expect("other sessions are closed when two-factor authentication is enabled");
    assert_eq!(
        server.get("/users/me", &other).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (_, account) = server.get("/users/@me/account", &carol).await;
    assert_eq!(account["totp_enabled"], true);
    let (status, _) = server
        .post("/auth/totp/setup", &carol, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .post(
            "/auth/totp/enable",
            &carol,
            json!({ "code": totp_now(&secret, 0) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let pool = &server.state.db.pool;
    let (stored_codes,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM user_backup_codes WHERE user_id = ? AND used = 0",
    )
    .bind(carol.id.as_u64() as i64)
    .fetch_one(pool)
    .await
    .expect("backup code rows");
    assert_eq!(stored_codes, 8);
    for code in &backup_codes {
        let (clear,) = sqlx::query_as::<_, (i64,)>(
            "SELECT COUNT(*) FROM user_backup_codes WHERE code_hash = ? OR code_hash = ?",
        )
        .bind(code)
        .bind(code.replace('-', ""))
        .fetch_one(pool)
        .await
        .expect("clear backup code lookup");
        assert_eq!(clear, 0);
    }

    let (status, refused) = server.login_with("carol", PASSWORD, None, &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refused["code"], 40011);
    assert_eq!(refused["message"], "mfa_required");
    let (status, refused) = server.login_with("carol", PASSWORD, Some(""), &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refused["code"], 40011);
    let (status, refused) = server
        .login_with(
            "carol",
            "not the password",
            Some(&totp_now(&secret, 1)),
            &[],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refused["code"], 40061);
    let wrong = code_outside_the_window(&secret);
    let (status, refused) = server
        .login_with("carol", PASSWORD, Some(&wrong), &[])
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refused["code"], 40012);
    assert_eq!(refused["message"], "mfa_invalid");

    let next_code = totp_now(&secret, 1);
    let (status, signed_in) = server
        .login_with("carol", PASSWORD, Some(&next_code), &[])
        .await;
    assert_eq!(status, StatusCode::OK, "{signed_in}");
    assert!(signed_in["token"].is_string());
    let (status, replayed) = server
        .login_with("carol", PASSWORD, Some(&next_code), &[])
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(replayed["code"], 40012);

    let shouted = format!(" {} ", backup_codes[0].to_uppercase().replace('-', " "));
    let (status, rescued) = server
        .login_with("carol", PASSWORD, Some(&shouted), &[])
        .await;
    assert_eq!(status, StatusCode::OK, "{rescued}");
    let (status, reused) = server
        .login_with("carol", PASSWORD, Some(&backup_codes[0]), &[])
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(reused["code"], 40012);

    let (status, _) = server
        .post(
            "/auth/totp/disable",
            &carol,
            json!({ "password": "wrong password", "code": backup_codes[1] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .post(
            "/auth/totp/disable",
            &carol,
            json!({ "password": PASSWORD, "code": backup_codes[0] }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, disabled) = server
        .post(
            "/auth/totp/disable",
            &carol,
            json!({ "password": PASSWORD, "code": backup_codes[1] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    assert_eq!(disabled["totp_enabled"], false);
    assert_eq!(
        disabled["device_token"].as_str().map(str::len),
        Some(64),
        "the device that disabled the second factor is renewed: {disabled}"
    );
    let (status, _) = server
        .post(
            "/auth/totp/disable",
            &carol,
            json!({ "password": PASSWORD, "code": backup_codes[2] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, account) = server.get("/users/@me/account", &carol).await;
    assert_eq!(account["totp_enabled"], false);
    let (status, _) = server.login_with("carol", PASSWORD, None, &[]).await;
    assert_eq!(status, StatusCode::OK);
    let (remaining,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM user_backup_codes WHERE user_id = ?")
            .bind(carol.id.as_u64() as i64)
            .fetch_one(pool)
            .await
            .expect("backup codes after disable");
    assert_eq!(remaining, 0);
    let (secret_left,) =
        sqlx::query_as::<_, (Option<String>,)>("SELECT totp_secret FROM users WHERE id = ?")
            .bind(carol.id.as_u64() as i64)
            .fetch_one(pool)
            .await
            .expect("secret after disable");
    assert_eq!(secret_left, None);
    server.cleanup();
}

#[tokio::test]
async fn headers_cors_rate_tiers_and_redacted_logs_protect_the_api() {
    let (capture, _capturing) = capture_logs().await;
    let server = spawn_server().await;
    let (status, headers, _) = server.send(Method::GET, "/instance", None, &[], None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers["content-security-policy"], CONTENT_POLICY);
    let policy = headers["content-security-policy"].to_str().expect("policy");
    for directive in [
        "default-src 'self'",
        "script-src 'self'",
        "object-src 'none'",
        "frame-ancestors 'none'",
    ] {
        assert!(policy.contains(directive), "{directive}");
    }
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert_eq!(headers["referrer-policy"], "no-referrer");
    assert_eq!(headers["x-frame-options"], "DENY");
    assert!(!headers.contains_key("strict-transport-security"));
    let health = server
        .client
        .get(format!("{}/health", server.http))
        .send()
        .await
        .expect("health");
    assert_eq!(health.headers()["x-content-type-options"], "nosniff");
    let (_, behind_proxy, _) = server
        .send(
            Method::GET,
            "/instance",
            None,
            &[("x-forwarded-proto", "https")],
            None,
        )
        .await;
    assert_eq!(
        behind_proxy["strict-transport-security"],
        "max-age=31536000"
    );

    let dave = server.register("dave").await;
    let form = multipart(&[], ("avatar.png", "image/png", &png()));
    let response = server
        .client
        .post(server.url("/users/@me/avatar"))
        .bearer_auth(&dave.token)
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(form)
        .send()
        .await
        .expect("avatar upload");
    assert_eq!(response.status(), StatusCode::OK);
    let user: Value = response.json().await.expect("avatar user");
    let avatar = user["avatar_url"].as_str().expect("avatar url").to_string();
    let served = server
        .client
        .get(format!("{}{avatar}", server.http))
        .send()
        .await
        .expect("avatar");
    assert_eq!(served.status(), StatusCode::OK);
    assert_eq!(
        served.headers()["content-security-policy"],
        "default-src 'none'; img-src 'self'; sandbox"
    );
    assert_eq!(served.headers()["x-frame-options"], "DENY");

    let preflight = |origin: &'static str| {
        server
            .client
            .request(Method::OPTIONS, server.url("/auth/login"))
            .header("origin", origin)
            .header("access-control-request-method", "POST")
            .header(
                "access-control-request-headers",
                "content-type,authorization",
            )
            .send()
    };
    let allowed = preflight(LOCAL_ORIGIN).await.expect("allowed preflight");
    assert!(allowed.status().is_success());
    assert_eq!(
        allowed.headers()["access-control-allow-origin"],
        LOCAL_ORIGIN
    );
    let methods = allowed.headers()["access-control-allow-methods"]
        .to_str()
        .expect("methods")
        .to_ascii_uppercase();
    assert!(methods.contains("POST") && methods.contains("DELETE"));
    let allowed_headers = allowed.headers()["access-control-allow-headers"]
        .to_str()
        .expect("headers")
        .to_ascii_lowercase();
    assert!(allowed_headers.contains("authorization") && allowed_headers.contains("content-type"));
    assert!(allowed.headers().contains_key("content-security-policy"));
    let refused = preflight(FOREIGN_ORIGIN).await.expect("foreign preflight");
    assert!(!refused
        .headers()
        .contains_key("access-control-allow-origin"));
    let (_, simple, _) = server
        .send(
            Method::GET,
            "/instance",
            None,
            &[("origin", FOREIGN_ORIGIN)],
            None,
        )
        .await;
    assert!(!simple.contains_key("access-control-allow-origin"));
    let (_, simple, _) = server
        .send(
            Method::GET,
            "/instance",
            None,
            &[("origin", LOCAL_ORIGIN)],
            None,
        )
        .await;
    assert_eq!(simple["access-control-allow-origin"], LOCAL_ORIGIN);
    let exposed = simple["access-control-expose-headers"]
        .to_str()
        .expect("exposed")
        .to_ascii_lowercase();
    assert!(exposed.contains("content-disposition"));

    let listed = spawn_server_with(HttpPolicy {
        allowed_origins: AllowedOrigins::parse("https://chat.example.org").expect("origins"),
        trusted_proxies: TrustedProxies::default(),
        ui_dir: None,
        metrics_token: None,
    })
    .await;
    let (_, from_listed, _) = listed
        .send(
            Method::GET,
            "/instance",
            None,
            &[("origin", "https://chat.example.org")],
            None,
        )
        .await;
    assert_eq!(
        from_listed["access-control-allow-origin"],
        "https://chat.example.org"
    );
    let (_, from_local, _) = listed
        .send(
            Method::GET,
            "/instance",
            None,
            &[("origin", LOCAL_ORIGIN)],
            None,
        )
        .await;
    assert!(!from_local.contains_key("access-control-allow-origin"));
    let (status, desktop_preflight, _) = listed
        .send(
            Method::OPTIONS,
            "/users/@me",
            None,
            &[
                ("origin", "http://tauri.localhost"),
                ("access-control-request-method", "GET"),
                ("access-control-request-headers", "authorization"),
            ],
            None,
        )
        .await;
    assert!(status.is_success(), "{status}");
    assert_eq!(
        desktop_preflight["access-control-allow-origin"],
        "http://tauri.localhost"
    );
    let allowed_headers = desktop_preflight["access-control-allow-headers"]
        .to_str()
        .expect("allowed headers")
        .to_ascii_lowercase();
    assert!(allowed_headers.contains("authorization"));
    assert!(!desktop_preflight.contains_key("access-control-allow-credentials"));

    let mut limited_after = None;
    for attempt in 1..=40 {
        let (status, _) = server
            .login_with(
                "!",
                "x",
                None,
                &[
                    ("x-forwarded-for", "198.51.100.200"),
                    ("x-forwarded-proto", "https"),
                ],
            )
            .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited_after = Some(attempt);
            break;
        }
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(limited_after, Some(31));
    let (status, _) = server
        .login_with(
            "!",
            "x",
            None,
            &[
                ("x-forwarded-for", "198.51.100.201"),
                ("x-forwarded-proto", "https"),
            ],
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, refused) = server
        .login_with("!", "x", None, &[("x-forwarded-for", "198.51.100.202")])
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["code"], 40030);
    let mut registrations_refused_after = None;
    for attempt in 1..=30 {
        let (status, _, _) = server
            .send(
                Method::POST,
                "/auth/register",
                None,
                &[
                    ("x-forwarded-for", "203.0.113.90"),
                    ("x-forwarded-proto", "https"),
                ],
                Some(json!({ "username": "!", "password": "short" })),
            )
            .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            registrations_refused_after = Some(attempt);
            break;
        }
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    assert_eq!(registrations_refused_after, Some(21));

    let invite_code = "J6SecretInviteCode0042";
    let search_term = "j6confidentialterm";
    let message_text = "j6 message très privé";
    let login_secret = "j6 password never logged";
    let (status, _) = server
        .post(&format!("/invites/{invite_code}"), &dave, json!({}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .post(&format!("/invites/{invite_code}/accept"), &dave, json!({}))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, guild) = server
        .post("/guilds", &dave, json!({ "name": "Coffre" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let guild_id = guild["id"].snowflake().expect("guild id");
    let (_, channels) = server
        .get(&format!("/guilds/{guild_id}/channels"), &dave)
        .await;
    let text_id = channels
        .as_array()
        .expect("channels")
        .iter()
        .find(|channel| channel["kind"] == "text")
        .and_then(|channel| channel["id"].snowflake())
        .expect("text channel");
    let (status, _) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &dave,
            json!({ "content": message_text }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .get(
            &format!("/guilds/{guild_id}/search?q={search_term}&sort=date"),
            &dave,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.login_with("dave", login_secret, None, &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, invite) = server
        .post(&format!("/guilds/{guild_id}/invites"), &dave, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let real_code = invite["code"].as_str().expect("invite code").to_string();
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/guilds/{guild_id}/invites/{real_code}"),
            &dave,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    tokio::time::sleep(Duration::from_millis(200)).await;
    let logs = capture.text();
    assert!(logs.contains("path=/api/v1/invites/[REDACTED]"), "{logs}");
    assert!(logs.contains("path=/api/v1/invites/[REDACTED]/accept"));
    assert!(logs.contains(&format!(
        "path=/api/v1/guilds/{guild_id}/invites/[REDACTED]"
    )));
    assert!(logs.contains(&format!("path=/api/v1/guilds/{guild_id}/search?[REDACTED]")));
    assert!(logs.contains("started processing request"));
    for secret in [
        invite_code,
        real_code.as_str(),
        search_term,
        message_text,
        login_secret,
        PASSWORD,
        dave.token.as_str(),
        "sort=date",
    ] {
        assert!(!logs.contains(secret), "{secret} reached the logs");
    }
    server.cleanup();
    listed.cleanup();
}

#[tokio::test]
async fn the_data_export_holds_what_the_user_wrote_and_no_secret() {
    let server = spawn_server().await;
    let erin = server.register("erin").await;
    let frank = server.register("frank").await;
    let (status, guild) = server
        .post("/guilds", &erin, json!({ "name": "Archives" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let guild_id = guild["id"].snowflake().expect("guild id");
    let (_, channels) = server
        .get(&format!("/guilds/{guild_id}/channels"), &erin)
        .await;
    let text_id = channels
        .as_array()
        .expect("channels")
        .iter()
        .find(|channel| channel["kind"] == "text")
        .and_then(|channel| channel["id"].snowflake())
        .expect("text channel");
    let form = multipart(
        &[("channel_id", text_id.to_string())],
        ("carnet.txt", "text/plain", b"notes de voyage"),
    );
    let response = server
        .client
        .post(server.url("/uploads"))
        .bearer_auth(&erin.token)
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(form)
        .send()
        .await
        .expect("upload");
    assert_eq!(response.status(), StatusCode::OK);
    let upload: Value = response.json().await.expect("upload body");
    let attachment_id = upload["id"].as_str().expect("attachment id").to_string();
    let (status, first) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &erin,
            json!({ "content": "premier message", "attachment_ids": [attachment_id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, removed) = server
        .post(
            &format!("/channels/{text_id}/messages"),
            &erin,
            json!({ "content": "message retiré" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let removed_id = removed["id"].snowflake().expect("removed id");
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/channels/{text_id}/messages/{removed_id}"),
            &erin,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post("/friends", &erin, json!({ "username": "frank" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .call(Method::PUT, &format!("/friends/{}", erin.id), &frank, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, dm) = server
        .post(
            "/dms",
            &erin,
            json!({ "recipient_ids": [frank.id.to_string()] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = dm["id"].snowflake().expect("dm id");
    let (status, _) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &erin,
            json!({ "content": "message privé d'erin" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &frank,
            json!({ "content": "réponse de frank" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let response = server
        .client
        .get(server.url("/users/@me/export"))
        .bearer_auth(&erin.token)
        .send()
        .await
        .expect("export");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()["content-disposition"],
        format!("attachment; filename=\"rcord-export-{}.json\"", erin.id).as_str()
    );
    assert!(response.headers()["content-type"]
        .to_str()
        .expect("type")
        .starts_with("application/json"));
    assert_eq!(response.headers()["cache-control"], "no-store");
    let text = response.text().await.expect("export text");
    let exported: Value = serde_json::from_str(&text).expect("export json");
    assert_eq!(exported["format"], "rcord-export");
    assert_eq!(exported["version"], 1);
    assert_eq!(exported["profile"]["username"], "erin");
    assert_eq!(exported["profile"]["id"], erin.id.to_string());
    assert_eq!(exported["account"]["totp_enabled"], false);
    let guilds = exported["guilds"].as_array().expect("guilds");
    assert_eq!(guilds.len(), 1);
    assert_eq!(guilds[0]["name"], "Archives");
    assert_eq!(guilds[0]["owner"], true);
    let contents: Vec<&str> = exported["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .filter_map(|message| message["content"].as_str())
        .collect();
    assert_eq!(contents, ["premier message"]);
    assert_eq!(exported["messages"][0]["channel_id"], text_id.to_string());
    let dm_contents: Vec<&str> = exported["dm_messages"]
        .as_array()
        .expect("dm messages")
        .iter()
        .filter_map(|message| message["content"].as_str())
        .collect();
    assert_eq!(dm_contents, ["message privé d'erin"]);
    assert_eq!(exported["relationships"][0]["username"], "frank");
    assert_eq!(exported["relationships"][0]["kind"], "friend");
    let files = exported["attachments"].as_array().expect("attachments");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["filename"], "carnet.txt");
    assert_eq!(files[0]["message_id"], first["id"]);
    let sessions = exported["sessions"].as_array().expect("sessions");
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0]["current"], true);
    for secret in [
        erin.token.as_str(),
        token_hash(&erin.token).as_str(),
        frank.token.as_str(),
        "$argon2",
        PASSWORD,
        "réponse de frank",
        "message retiré",
    ] {
        assert!(!text.contains(secret), "{secret} must not be exported");
    }
    for _ in 0..4 {
        assert_eq!(
            server.get("/users/@me/export", &erin).await.0,
            StatusCode::OK
        );
    }
    assert_eq!(
        server.get("/users/@me/export", &erin).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        server
            .send(Method::GET, "/users/@me/export", None, &[], None)
            .await
            .0,
        StatusCode::UNAUTHORIZED
    );
    server.cleanup();
}

#[tokio::test]
async fn an_administrator_reset_recovers_an_account_locked_by_its_second_factor() {
    let server = spawn_server().await;
    let admin = server.register("gerante").await;
    let lost = server.register("henri").await;
    rcord_db::repos::instance::set_admin_by_username(&server.state.db.pool, "gerante", true)
        .await
        .expect("promotion")
        .expect("administrator");
    common::arm_admin(
        &server.client,
        &format!("{}/api/v1", server.http),
        &admin.token,
        PASSWORD,
    )
    .await;
    let (_, setup) = server
        .post("/auth/totp/setup", &lost, json!({ "password": PASSWORD }))
        .await;
    let secret = setup["secret"].as_str().expect("secret").to_string();
    let (status, _) = server
        .post(
            "/auth/totp/enable",
            &lost,
            json!({ "code": totp_now(&secret, 0) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, refused) = server.login_with("henri", PASSWORD, None, &[]).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refused["code"], 40011);

    let (status, reset) = server
        .post(
            &format!("/admin/users/{}/password", lost.id),
            &admin,
            json!({ "new_password": "un mot de passe neuf" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{reset}");
    assert_eq!(reset["revoked_sessions"], 1);
    let (status, recovered) = server
        .login_with("henri", "un mot de passe neuf", None, &[])
        .await;
    assert_eq!(status, StatusCode::OK, "{recovered}");
    let recovered = Account {
        token: recovered["token"].as_str().expect("token").to_string(),
        id: lost.id,
    };
    let (_, account) = server.get("/users/@me/account", &recovered).await;
    assert_eq!(account["totp_enabled"], false);
    let (remaining,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM user_backup_codes WHERE user_id = ?")
            .bind(lost.id.as_u64() as i64)
            .fetch_one(&server.state.db.pool)
            .await
            .expect("backup codes after reset");
    assert_eq!(remaining, 0);
    server.cleanup();
}
