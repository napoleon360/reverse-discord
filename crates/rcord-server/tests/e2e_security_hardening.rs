use futures_util::{SinkExt, StreamExt};
use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rcord_db::repos::security_log;
use rcord_db::Db;
use rcord_proto::admin::RegistrationMode;
use rcord_proto::hardening::SecurityLogOutcome;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator, UserId};
use rcord_server::auth::totp::{base32_decode, code_for_step, step_of};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::hardening::{startup_refusal, SecurityPolicy, StartupSecret};
use rcord_server::maintenance;
use rcord_server::state::AppState;
use reqwest::header::{CONTENT_TYPE, RETRY_AFTER, SET_COOKIE};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;

const PASSWORD: &str = "j34 une phrase de passe solide";
const TOTP_KEY: &str = "j34 security hardening totp sealing key 0123456789abcdef";
const BOUNDARY: &str = "rcord-j34-boundary-5d1e";
const ALERT_TIMEOUT: Duration = Duration::from_secs(5);
const PRIVILEGED: u64 = 40060;
const ADMIN_2FA: u64 = 40057;
const SUDO: u64 = 40058;
const NOT_ALLOWLISTED: u64 = 40059;
const INVALID_CREDENTIALS: u64 = 40061;
const WEAK_PASSWORD: u64 = 40062;
const STORAGE_FULL: u64 = 40063;
const LOCKED: u64 = 40064;
const REGISTRATION_LOCKED: u64 = 40065;
const REFRESH_REFUSED: u64 = 40067;
const NOT_PUBLIC: u64 = 40068;
const RESERVED: u64 = 40056;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(150);

struct TestServer {
    http: String,
    client: Client,
    files: PathBuf,
    database_url: String,
    state: AppState,
}

struct Account {
    token: String,
    refresh: String,
    id: Snowflake,
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn totp_now(secret: &str, offset: u64) -> String {
    let key = base32_decode(secret).expect("base32 secret");
    code_for_step(&key, step_of(unix_now() as u64) + offset)
}

fn code_of(body: &Value) -> u64 {
    body["code"].as_u64().unwrap_or_default()
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j34-{label}-{}-{stamp}",
        std::process::id()
    ))
}

async fn remove_scratch(directory: &Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(directory).is_ok() || !directory.exists() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn file_url(path: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

fn config_in(root: &Path, database_url: &str) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: database_url.into(),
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

fn jpeg(width: u32, height: u32) -> Vec<u8> {
    let picture = DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
        Rgb([
            (x * 7 % 256) as u8,
            (y * 13 % 256) as u8,
            ((x + y) % 256) as u8,
        ])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, ImageFormat::Jpeg)
        .expect("jpeg");
    cursor.into_inner()
}

fn image_form(bytes: &[u8]) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"photo.jpg\"\r\nContent-Type: image/jpeg\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

async fn spawn_on(files: PathBuf, database_url: String, policy: SecurityPolicy) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files, &database_url);
    let db = Db::connect(&config.database_url).await.expect("database");
    let mut state = AppState::new(db, config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    state.security = Arc::new(policy);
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
        client: Client::new(),
        files,
        database_url,
        state,
    }
}

async fn spawn(label: &str) -> TestServer {
    spawn_with(label, SecurityPolicy::default()).await
}

async fn spawn_with(label: &str, policy: SecurityPolicy) -> TestServer {
    let files = scratch(label);
    std::fs::create_dir_all(&files).expect("scratch");
    let database_url = file_url(&files.join("rcord.db"));
    spawn_on(files, database_url, policy).await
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
        body: Option<Value>,
    ) -> (StatusCode, reqwest::header::HeaderMap, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("request");
        let status = response.status();
        let headers = response.headers().clone();
        let text = response.text().await.expect("body");
        (
            status,
            headers,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let (status, _, value) = self.send(method, path, Some(&account.token), body).await;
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

    async fn form(&self, path: &str, account: &Account, body: Vec<u8>) -> (StatusCode, Value) {
        let response = self
            .client
            .post(self.url(path))
            .bearer_auth(&account.token)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body)
            .send()
            .await
            .expect("upload");
        let status = response.status();
        let text = response.text().await.expect("body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn try_register(&self, body: Value) -> (StatusCode, Value) {
        let (status, _, value) = self
            .send(Method::POST, "/auth/register", None, Some(body))
            .await;
        (status, value)
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .try_register(json!({ "username": username, "password": PASSWORD }))
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        account_of(&body)
    }

    async fn login(
        &self,
        username: &str,
        password: &str,
    ) -> (StatusCode, reqwest::header::HeaderMap, Value) {
        self.send(
            Method::POST,
            "/auth/login",
            None,
            Some(json!({ "username": username, "password": password })),
        )
        .await
    }

    async fn session(&self, username: &str) -> Account {
        let (status, _, body) = self.login(username, PASSWORD).await;
        assert_eq!(status, StatusCode::OK, "login {username}: {body}");
        account_of(&body)
    }

    async fn host_promote(&self, username: &str) {
        let promoted = maintenance::set_instance_admin(&self.state.db.pool, username, true)
            .await
            .expect("host promotion");
        assert!(promoted.is_some(), "{username} promoted");
    }

    async fn enable_totp(&self, account: &Account) -> String {
        let (status, setup) = self
            .post("/auth/totp/setup", account, json!({ "password": PASSWORD }))
            .await;
        assert_eq!(status, StatusCode::OK, "setup: {setup}");
        let secret = setup["secret"].as_str().expect("secret").to_string();
        let (status, enabled) = self
            .post(
                "/auth/totp/enable",
                account,
                json!({ "code": totp_now(&secret, 0) }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "enable: {enabled}");
        secret
    }

    async fn sudo(&self, account: &Account) {
        let (status, grant) = self
            .post("/auth/sudo", account, json!({ "password": PASSWORD }))
            .await;
        assert_eq!(status, StatusCode::OK, "sudo: {grant}");
    }

    async fn official_notice(&self, account: &Account, needle: &str) -> String {
        let deadline = Instant::now() + ALERT_TIMEOUT;
        loop {
            let (status, listed) = self.get("/dms", account).await;
            assert_eq!(status, StatusCode::OK, "{listed}");
            let official = listed
                .as_array()
                .and_then(|channels| {
                    channels
                        .iter()
                        .find(|channel| channel["is_system_dm"] == true)
                })
                .and_then(|channel| channel["id"].as_str())
                .map(str::to_string);
            if let Some(id) = official {
                let (_, messages) = self.get(&format!("/dms/{id}/messages"), account).await;
                if let Some(found) = messages.as_array().and_then(|messages| {
                    messages
                        .iter()
                        .filter_map(|message| message["content"].as_str())
                        .find(|content| content.contains(needle))
                }) {
                    return found.to_string();
                }
            }
            assert!(
                Instant::now() < deadline,
                "no official notice containing {needle:?}"
            );
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    async fn cli(&self, args: &[&str]) -> anyhow::Result<String> {
        let mut full = vec!["rcord-cli", "--url", self.http.as_str()];
        full.extend_from_slice(args);
        let parsed = <rcord_cli::Cli as clap::Parser>::try_parse_from(full)?;
        let mut out = Vec::new();
        rcord_cli::execute(
            parsed,
            Some(config_in(&self.files, &self.database_url)),
            &mut out,
        )
        .await?;
        Ok(String::from_utf8(out)?)
    }

    async fn cleanup(self) {
        self.state.db.pool.close().await;
        remove_scratch(&self.files).await;
    }
}

fn account_of(body: &Value) -> Account {
    Account {
        token: body["token"].as_str().expect("token").to_string(),
        refresh: body["refresh_token"]
            .as_str()
            .expect("refresh token")
            .to_string(),
        id: body["user"]["id"]
            .as_str()
            .and_then(Snowflake::parse_decimal)
            .expect("user id"),
    }
}

#[tokio::test]
async fn the_first_account_is_never_admin_and_privileged_fields_are_refused() {
    let server = spawn("first").await;
    let alice = server.register("alice_j34").await;
    let (_, account) = server.get("/users/@me/account", &alice).await;
    assert_eq!(account["is_instance_admin"], false, "{account}");
    let (status, denied) = server.get("/admin/overview", &alice).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{denied}");

    let (status, refused) = server
        .try_register(json!({ "username": "mallory_j34", "password": PASSWORD, "is_admin": true }))
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, PRIVILEGED),
        "{refused}"
    );
    let (status, _, _) = server.login("mallory_j34", PASSWORD).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "nothing was created");
    let (status, refused) = server
        .try_register(json!({ "username": "eve_j34", "password": PASSWORD, "admin": true }))
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "unknown fields are refused: {refused}"
    );
    for (path, body) in [
        (
            "/users/@me",
            json!({ "display_name": "Alice", "is_instance_admin": true }),
        ),
        ("/users/@me", json!({ "is_system": true })),
        ("/users/@me", json!({ "system": true })),
    ] {
        let (status, refused) = server.patch(path, &alice, body).await;
        assert_eq!(
            (status, code_of(&refused)),
            (StatusCode::FORBIDDEN, PRIVILEGED),
            "{refused}"
        );
    }
    let (status, refused) = server
        .patch(
            &format!("/admin/users/{}", alice.id),
            &alice,
            json!({ "is_disabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let bob = server.register("bob_j34").await;
    server.host_promote("alice_j34").await;
    server.enable_totp(&alice).await;
    server.sudo(&alice).await;
    let (status, refused) = server
        .patch(
            &format!("/admin/users/{}", bob.id),
            &alice,
            json!({ "is_instance_admin": true }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, PRIVILEGED),
        "no HTTP route grants administration: {refused}"
    );
    let (_, bob_account) = server.get("/users/@me/account", &bob).await;
    assert_eq!(bob_account["is_instance_admin"], false);
    let (status, _) = server.get("/admin/overview", &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, log) = server.get("/admin/security-log", &alice).await;
    assert_eq!(status, StatusCode::OK, "{log}");
    let entries = log.as_array().expect("log entries");
    assert!(entries.iter().any(|entry| entry["outcome"] == "denied"
        && entry["route"] == "/api/v1/admin/overview"
        && entry["user_id"] == json!(bob.id.to_string())
        && entry["status"] == 403
        && entry["ip_addr"] == "127.0.0.1"));
    assert!(entries.iter().any(
        |entry| entry["outcome"] == "denied" && entry["user_id"] == json!(alice.id.to_string())
    ));
    let (status, _, _) = server
        .send(Method::GET, "/admin/overview", None, None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let stored = security_log::recent(&server.state.db.pool, 50)
        .await
        .expect("log");
    assert!(stored
        .iter()
        .any(|entry| entry.status == 401 && entry.user_id.is_none()));
    server.cleanup().await;
}

#[tokio::test]
async fn only_the_host_cli_promotes_and_the_allowlist_has_the_last_word() {
    let files = scratch("allowlist");
    std::fs::create_dir_all(&files).expect("scratch");
    let database_url = file_url(&files.join("rcord.db"));
    let server = spawn_on(
        files.clone(),
        database_url.clone(),
        SecurityPolicy::default(),
    )
    .await;
    let alice = server.register("alice_host").await;
    let bob = server.register("bob_host").await;
    server.enable_totp(&alice).await;
    assert_eq!(
        server.get("/admin/overview", &alice).await.0,
        StatusCode::FORBIDDEN
    );
    let printed = server
        .cli(&["admin", "promote", "alice_host", "--yes"])
        .await
        .expect("host promotion");
    assert!(printed.contains(&alice.id.to_string()), "{printed}");
    assert_eq!(
        server.get("/admin/overview", &alice).await.0,
        StatusCode::OK
    );
    let host_entries = security_log::recent(&server.state.db.pool, 20)
        .await
        .expect("log");
    assert!(host_entries.iter().any(|entry| {
        entry.outcome == SecurityLogOutcome::Host
            && entry.route == "rcord-cli admin promote"
            && entry.user_id == Some(UserId::from_u64(alice.id.as_u64()))
    }));

    let only_bob = SecurityPolicy {
        admin_allowlist: Some(BTreeSet::from([UserId::from_u64(bob.id.as_u64())])),
        ..SecurityPolicy::default()
    };
    let guarded = spawn_on(files.clone(), database_url.clone(), only_bob).await;
    let (status, refused) = guarded.get("/admin/overview", &alice).await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, NOT_ALLOWLISTED),
        "{refused}"
    );
    let (_, account) = guarded.get("/users/@me/account", &alice).await;
    assert_eq!(account["is_instance_admin"], false);

    let listed = SecurityPolicy {
        admin_allowlist: Some(BTreeSet::from([UserId::from_u64(alice.id.as_u64())])),
        ..SecurityPolicy::default()
    };
    let trusted = spawn_on(files.clone(), database_url.clone(), listed).await;
    assert_eq!(
        trusted.get("/admin/overview", &alice).await.0,
        StatusCode::OK
    );
    let (status, refused) = trusted.get("/admin/overview", &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    server
        .cli(&["admin", "demote", "alice_host", "--yes"])
        .await
        .expect("host demotion");
    assert_eq!(
        trusted.get("/admin/overview", &alice).await.0,
        StatusCode::FORBIDDEN
    );
    assert!(server
        .cli(&["admin", "promote", "nobody_host", "--yes"])
        .await
        .is_err());
    guarded.state.db.pool.close().await;
    trusted.state.db.pool.close().await;
    server.cleanup().await;
}

#[tokio::test]
async fn administrators_without_two_factor_are_refused_until_they_enable_it() {
    let server = spawn("admin-2fa").await;
    let alice = server.register("alice_2fa").await;
    server.host_promote("alice_2fa").await;
    let (_, account) = server.get("/users/@me/account", &alice).await;
    assert_eq!(account["is_instance_admin"], true);
    assert_eq!(account["totp_enabled"], false);
    for path in [
        "/admin/overview",
        "/admin/settings",
        "/admin/users",
        "/admin/security-log",
    ] {
        let (status, refused) = server.get(path, &alice).await;
        assert_eq!(
            (status, code_of(&refused)),
            (StatusCode::FORBIDDEN, ADMIN_2FA),
            "{path}: {refused}"
        );
        assert!(refused["message"]
            .as_str()
            .unwrap_or_default()
            .starts_with("ADMIN_2FA_REQUIRED"));
    }
    server.enable_totp(&alice).await;
    let (status, overview) = server.get("/admin/overview", &alice).await;
    assert_eq!(status, StatusCode::OK, "{overview}");
    assert_eq!(overview["admins"], 1);
    server.cleanup().await;
}

#[tokio::test]
async fn sudo_guards_critical_actions_for_ten_minutes_at_most() {
    let server = spawn("sudo").await;
    let alice = server.register("alice_sudo").await;
    let bob = server.register("bob_sudo").await;
    server.host_promote("alice_sudo").await;
    let secret = server.enable_totp(&alice).await;
    for (method, path, body) in [
        (
            Method::PATCH,
            "/admin/settings".to_string(),
            json!({ "link_previews_enabled": false }),
        ),
        (
            Method::PATCH,
            format!("/admin/users/{}", bob.id),
            json!({ "is_disabled": true }),
        ),
        (
            Method::POST,
            "/admin/system-announcements".to_string(),
            json!({ "title": "Maintenance", "body": "Ce soir" }),
        ),
        (
            Method::PATCH,
            "/admin/instance-ai".to_string(),
            json!({ "enabled": false }),
        ),
    ] {
        let (status, refused) = server.call(method, &path, &alice, Some(body)).await;
        assert_eq!(
            (status, code_of(&refused)),
            (StatusCode::FORBIDDEN, SUDO),
            "{path}: {refused}"
        );
    }
    let (status, refused) = server
        .post(
            "/auth/sudo",
            &alice,
            json!({ "password": "pas le bon mot de passe" }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, INVALID_CREDENTIALS),
        "{refused}"
    );
    let (status, grant) = server
        .post(
            "/auth/sudo",
            &alice,
            json!({ "totp_code": totp_now(&secret, 1) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{grant}");
    let until = grant["sudo_until"].as_i64().expect("deadline");
    assert!((unix_now() + 590..=unix_now() + 600).contains(&until));
    let (status, settings) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "link_previews_enabled": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    sqlx::query("UPDATE sessions SET sudo_until = ? WHERE user_id = ?")
        .bind(unix_now() - 1)
        .bind(alice.id.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("expired sudo");
    let (status, refused) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "link_previews_enabled": true }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, SUDO),
        "an expired confirmation is refused: {refused}"
    );

    for (method, path, body) in [
        (
            Method::POST,
            "/auth/password",
            json!({ "new_password": "j34 un autre secret solide" }),
        ),
        (Method::DELETE, "/users/@me", json!({})),
        (
            Method::POST,
            "/auth/totp/disable",
            json!({ "code": totp_now(&secret, 0) }),
        ),
    ] {
        let (status, refused) = server.call(method, path, &alice, Some(body)).await;
        assert_eq!(
            (status, code_of(&refused)),
            (StatusCode::FORBIDDEN, SUDO),
            "{path}: {refused}"
        );
    }
    let (status, changed) = server
        .post(
            "/auth/password",
            &bob,
            json!({ "current_password": PASSWORD, "new_password": "j34 un autre secret solide" }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an inline password is a fresh check: {changed}"
    );
    server.sudo(&alice).await;
    let (status, changed) = server
        .post(
            "/auth/password",
            &alice,
            json!({ "new_password": "j34 le nouveau secret d'alice" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    server.cleanup().await;
}

#[tokio::test]
async fn brute_force_locks_the_account_after_five_failures_and_answers_alike() {
    let server = spawn("bruteforce").await;
    let carol = server.register("carol_lock").await;
    for (password, expected) in [
        ("court", WEAK_PASSWORD),
        ("password1234", WEAK_PASSWORD),
        ("azertyuiopqsd", WEAK_PASSWORD),
        ("dave_policy", WEAK_PASSWORD),
    ] {
        let (status, refused) = server
            .try_register(json!({ "username": "dave_policy", "password": password }))
            .await;
        assert_eq!(
            (status, code_of(&refused)),
            (StatusCode::BAD_REQUEST, expected),
            "{password}: {refused}"
        );
    }
    for name in [
        "Rcord",
        "syst\u{212F}m",
        "r c o r d",
        "\u{1D42B}\u{1D41C}\u{1D428}\u{1D42B}\u{1D41D}",
    ] {
        let (status, refused) = server
            .try_register(json!({ "username": name, "password": PASSWORD }))
            .await;
        assert!(
            status == StatusCode::BAD_REQUEST,
            "{name:?} answered {status}: {refused}"
        );
        if code_of(&refused) != 40000 {
            assert_eq!(code_of(&refused), RESERVED, "{name:?}: {refused}");
        }
    }
    let (status, refused) = server
        .patch("/users/@me", &carol, json!({ "display_name": "SYSTÈME" }))
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::BAD_REQUEST, RESERVED),
        "{refused}"
    );

    let started = Instant::now();
    let (status, _, unknown) = server.login("personne_ici", "un mot de passe faux").await;
    let unknown_time = started.elapsed();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let started = Instant::now();
    let (status, _, wrong) = server.login("carol_lock", "un mot de passe faux").await;
    let wrong_time = started.elapsed();
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(
        unknown, wrong,
        "the same answer whether the account exists or not"
    );
    assert_eq!(code_of(&wrong), INVALID_CREDENTIALS);
    assert_eq!(wrong["message"], "Identifiants invalides");
    assert!(
        unknown_time * 4 >= wrong_time,
        "an unknown account still pays for a hash: {unknown_time:?} against {wrong_time:?}"
    );
    for attempt in 2..=5 {
        let (status, _, body) = server.login("carol_lock", "un mot de passe faux").await;
        assert_eq!(
            status,
            StatusCode::UNAUTHORIZED,
            "attempt {attempt}: {body}"
        );
    }
    let (status, headers, locked) = server.login("carol_lock", PASSWORD).await;
    assert_eq!(
        (status, code_of(&locked)),
        (StatusCode::TOO_MANY_REQUESTS, LOCKED),
        "the right password is refused while locked: {locked}"
    );
    let wait: u64 = headers
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .expect("retry after");
    assert!((1..=30).contains(&wait), "{wait}");
    let alert = server
        .official_notice(&carol, "Tentatives de connexion bloquées")
        .await;
    assert!(alert.contains("5 essais"), "{alert}");
    sqlx::query("UPDATE login_lockouts SET locked_until = ? WHERE key = ?")
        .bind(unix_now() - 1)
        .bind(format!("login:{}", carol.id))
        .execute(&server.state.db.pool)
        .await
        .expect("lock delay elapsed");
    let (status, headers, body) = server.login("carol_lock", "toujours pas le bon").await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a single new failure is judged normally: {body}"
    );
    assert!(headers.get(RETRY_AFTER).is_none());
    let (status, headers, locked) = server.login("carol_lock", PASSWORD).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{locked}");
    let doubled: u64 = headers
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse().ok())
        .expect("retry after");
    assert!(doubled > 30, "the delay doubles: {doubled}");
    sqlx::query("DELETE FROM login_lockouts")
        .execute(&server.state.db.pool)
        .await
        .expect("delay elapsed");
    let (status, _, body) = server.login("carol_lock", PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _, body) = server.login("carol_lock", "une faute de frappe").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{body}");
    let (status, _, body) = server.login("carol_lock", PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "success reset the counter: {body}");
    server.cleanup().await;
}

#[tokio::test]
async fn replaying_a_consumed_refresh_token_revokes_the_whole_family() {
    let server = spawn("refresh").await;
    let dave = server.register("dave_refresh").await;
    let (status, headers, body) = server.login("dave_refresh", PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let cookie = headers
        .get(SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .expect("refresh cookie")
        .to_string();
    assert!(cookie.starts_with("rcord_refresh="));
    assert!(cookie.contains("HttpOnly"));
    assert!(cookie.contains("SameSite=Strict"));
    assert!(cookie.contains("Path=/api/v1/auth"));
    assert!(
        !cookie.contains("Secure"),
        "plain loopback HTTP keeps the cookie usable"
    );
    assert!(body["expires_at"]
        .as_i64()
        .is_some_and(|at| at > unix_now()));
    let first = account_of(&body);

    let (status, _, rotated) = server
        .send(
            Method::POST,
            "/auth/refresh",
            None,
            Some(json!({ "refresh_token": first.refresh })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rotated}");
    let second = account_of(&rotated);
    assert_ne!(second.token, first.token);
    assert_ne!(second.refresh, first.refresh);
    assert_eq!(
        server.get("/users/@me", &first).await.0,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(server.get("/users/@me", &second).await.0, StatusCode::OK);
    let response = server
        .client
        .post(server.url("/auth/refresh"))
        .header("cookie", format!("rcord_refresh={}", second.refresh))
        .json(&json!({}))
        .send()
        .await
        .expect("cookie refresh");
    assert_eq!(response.status(), StatusCode::OK);
    let third = account_of(&response.json::<Value>().await.expect("session"));
    assert_eq!(server.get("/users/@me", &third).await.0, StatusCode::OK);

    let (status, _, replayed) = server
        .send(
            Method::POST,
            "/auth/refresh",
            None,
            Some(json!({ "refresh_token": first.refresh })),
        )
        .await;
    assert_eq!(
        (status, code_of(&replayed)),
        (StatusCode::FORBIDDEN, REFRESH_REFUSED),
        "{replayed}"
    );
    assert_eq!(
        server.get("/users/@me", &third).await.0,
        StatusCode::UNAUTHORIZED,
        "the whole family is revoked"
    );
    let (status, _, refused) = server
        .send(
            Method::POST,
            "/auth/refresh",
            None,
            Some(json!({ "refresh_token": third.refresh })),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, REFRESH_REFUSED)
    );
    assert_eq!(
        server.get("/users/@me", &dave).await.0,
        StatusCode::OK,
        "other families live on"
    );
    let alert = server.official_notice(&dave, "jeton volé").await;
    assert!(alert.contains("Session fermée"), "{alert}");

    let mut tokens = Vec::new();
    for _ in 0..11 {
        tokens.push(server.session("dave_refresh").await);
    }
    let (status, listed) = server.get("/auth/sessions", &tokens[10]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(10), "{listed}");
    assert_eq!(
        server.get("/users/@me", &dave).await.0,
        StatusCode::UNAUTHORIZED,
        "the oldest session is revoked beyond ten"
    );
    assert_eq!(server.get("/users/@me", &tokens[1]).await.0, StatusCode::OK);
    server.cleanup().await;
}

#[tokio::test]
async fn startup_fails_closed_invitations_gate_registration_and_quotas_hold() {
    let public: SocketAddr = "0.0.0.0:8080".parse().expect("address");
    let empty = [StartupSecret {
        name: "RCORD_TOTP_SECRET",
        value: "",
        required: true,
    }];
    assert!(startup_refusal(public, false, &empty).is_some());
    let weak = [StartupSecret {
        name: "RCORD_VOICE_TOKEN_SECRET",
        value: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
        required: true,
    }];
    assert!(startup_refusal(public, false, &weak)
        .expect("weak secret")
        .contains("RCORD_VOICE_TOKEN_SECRET"));
    let files = scratch("fail-closed");
    std::fs::create_dir_all(&files).expect("scratch");
    let secrets_unset = ["RCORD_TOTP_SECRET", "RCORD_VOICE_TOKEN_SECRET", "RCORD_ENV"]
        .iter()
        .all(|name| std::env::var_os(name).is_none());
    if secrets_unset {
        let mut exposed = config_in(&files, &file_url(&files.join("refused.db")));
        exposed.http_bind = SocketAddr::from(([0, 0, 0, 0], 0));
        let refusal = rcord_server::app::serve(exposed)
            .await
            .expect_err("an exposed listener without secrets must not start");
        assert!(
            refusal.to_string().contains("refusing to start"),
            "{refusal:#}"
        );
        assert!(!files.join("refused.db").exists(), "nothing was opened");
    }
    remove_scratch(&files).await;

    let gated = SecurityPolicy {
        registration_mode: Some(RegistrationMode::InviteOnly),
        ..SecurityPolicy::default()
    };
    let server = spawn_with("invite-only", gated).await;
    let (status, _, info) = server.send(Method::GET, "/instance", None, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(info["registration_mode"], "invite_only");
    assert_eq!(info["registration_locked"], true);
    assert_eq!(info["password_min_chars"], 12);
    let (status, _) = server
        .try_register(json!({ "username": "alice_gate", "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let printed = server
        .cli(&["admin", "invite", "--max-uses", "2", "--ttl-secs", "3600"])
        .await
        .expect("host invite");
    let invite: Value = serde_json::from_str(printed.trim()).expect("invite json");
    let code = invite["code"].as_str().expect("code").to_string();
    assert_eq!(invite["max_uses"], 2);
    let (status, body) = server
        .try_register(
            json!({ "username": "alice_gate", "password": PASSWORD, "invite_code": code }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let alice = account_of(&body);
    let (status, body) = server
        .try_register(json!({ "username": "bob_gate", "password": PASSWORD, "invite_code": code }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let bob = account_of(&body);
    let (status, _) = server
        .try_register(json!({ "username": "carl_gate", "password": PASSWORD, "invite_code": code }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the code is used up");
    server.host_promote("alice_gate").await;
    server.enable_totp(&alice).await;
    server.sudo(&alice).await;
    let (status, refused) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "registration_mode": "open" }),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, REGISTRATION_LOCKED),
        "{refused}"
    );

    let picture = jpeg(96, 96);
    assert!(picture.len() > 600);
    let (status, quota) = server
        .patch(
            &format!("/admin/users/{}", bob.id),
            &alice,
            json!({ "storage_quota_bytes": 500 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{quota}");
    let (status, refused) = server
        .form("/users/@me/avatar", &bob, image_form(&picture))
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::PAYLOAD_TOO_LARGE, STORAGE_FULL),
        "avatars count against the quota: {refused}"
    );
    let (status, created) = server
        .post(
            "/applications",
            &bob,
            json!({ "name": "Robot de Bob", "description": "" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let application = created["application"]["id"]
        .as_str()
        .expect("app id")
        .to_string();
    let (status, refused) = server
        .form(
            &format!("/applications/{application}/avatar"),
            &bob,
            image_form(&picture),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::PAYLOAD_TOO_LARGE, STORAGE_FULL),
        "bot images count against their owner: {refused}"
    );
    server
        .patch(
            &format!("/admin/users/{}", bob.id),
            &alice,
            json!({ "storage_quota_bytes": null }),
        )
        .await;
    let (status, uploaded) = server
        .form("/users/@me/avatar", &bob, image_form(&picture))
        .await;
    assert_eq!(status, StatusCode::OK, "{uploaded}");
    let (status, settings) = server
        .patch(
            "/admin/settings",
            &alice,
            json!({ "instance_storage_quota_bytes": 10 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    let (status, refused) = server
        .form("/users/@me/avatar", &alice, image_form(&picture))
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::PAYLOAD_TOO_LARGE, STORAGE_FULL),
        "the instance quota covers every stored image: {refused}"
    );
    assert!(refused["message"]
        .as_str()
        .unwrap_or_default()
        .contains("instance"));
    server.cleanup().await;
}

#[tokio::test]
async fn discover_lists_only_opted_in_servers_and_templates_seed_channels() {
    let server = spawn("discover").await;
    let alice = server.register("alice_disc").await;
    let bob = server.register("bob_disc").await;
    let carol = server.register("carol_disc").await;
    let (status, guild) = server
        .post(
            "/guilds",
            &alice,
            json!({ "name": "Arène", "template": "gaming" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{guild}");
    let guild_id = guild["id"].as_str().expect("guild id").to_string();
    let (_, channels) = server
        .get(&format!("/guilds/{guild_id}/channels"), &alice)
        .await;
    let channels = channels.as_array().expect("channels").clone();
    let categories: Vec<&Value> = channels
        .iter()
        .filter(|c| c["kind"] == "category")
        .collect();
    assert_eq!(categories.len(), 3, "{channels:?}");
    assert!(channels
        .iter()
        .any(|c| c["kind"] == "voice" && c["name"] == "Salon de jeu"));
    assert!(channels
        .iter()
        .filter(|c| c["kind"] != "category")
        .all(|c| c["parent_id"].is_string()));
    let (status, refused) = server
        .post(
            "/guilds",
            &alice,
            json!({ "name": "X", "template": "casino" }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let (status, private) = server
        .post("/guilds", &alice, json!({ "name": "Privé" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let private_id = private["id"].as_str().expect("id").to_string();

    let (status, settings) = server
        .get(&format!("/guilds/{guild_id}/discovery"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(settings["is_discoverable"], false, "private by default");
    let (status, listed) = server.get("/guilds/discover", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(0));
    let (status, refused) = server
        .patch(
            &format!("/guilds/{guild_id}/discovery"),
            &alice,
            json!({ "is_discoverable": true }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a category is needed: {refused}"
    );
    let (status, saved) = server
        .patch(
            &format!("/guilds/{guild_id}/discovery"),
            &alice,
            json!({ "is_discoverable": true, "category": "gaming", "description": "Tournois du vendredi" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(
        server
            .patch(
                &format!("/guilds/{guild_id}/discovery"),
                &bob,
                json!({ "is_discoverable": false })
            )
            .await
            .0,
        StatusCode::NOT_FOUND,
        "only managers of the server change its listing"
    );
    let (_, listed) = server.get("/guilds/discover?category=gaming", &bob).await;
    let listed = listed.as_array().expect("listed").clone();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["name"], "Arène");
    assert_eq!(listed[0]["description"], "Tournois du vendredi");
    assert_eq!(listed[0]["member_count"], 1);
    assert_eq!(listed[0]["joined"], false);
    let (_, music) = server.get("/guilds/discover?category=music", &bob).await;
    assert_eq!(music.as_array().map(Vec::len), Some(0));
    let (_, searched) = server.get("/guilds/discover?q=tournois", &bob).await;
    assert_eq!(searched.as_array().map(Vec::len), Some(1));
    let (_, missed) = server.get("/guilds/discover?q=cuisine", &bob).await;
    assert_eq!(missed.as_array().map(Vec::len), Some(0));
    assert_eq!(
        server.get("/guilds/discover?category=adult", &bob).await.0,
        StatusCode::BAD_REQUEST
    );

    let (status, joined) = server
        .post(
            &format!("/guilds/{guild_id}/discover-join"),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["joined"], true);
    let (_, again) = server
        .post(
            &format!("/guilds/{guild_id}/discover-join"),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(again["joined"], false);
    let (status, refused) = server
        .post(
            &format!("/guilds/{private_id}/discover-join"),
            &bob,
            json!({}),
        )
        .await;
    assert_eq!(
        (status, code_of(&refused)),
        (StatusCode::FORBIDDEN, NOT_PUBLIC),
        "{refused}"
    );
    let (status, banned) = server
        .call(
            Method::PUT,
            &format!("/guilds/{guild_id}/bans/{}", carol.id),
            &alice,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{banned}");
    let (_, hidden) = server.get("/guilds/discover", &carol).await;
    assert_eq!(
        hidden.as_array().map(Vec::len),
        Some(0),
        "banned members do not see it"
    );
    let (status, _) = server
        .post(
            &format!("/guilds/{guild_id}/discover-join"),
            &carol,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a ban is not bypassed");
    let (_, listed) = server.get("/guilds/discover", &bob).await;
    assert_eq!(listed[0]["member_count"], 2);
    assert_eq!(listed[0]["joined"], true);
    server.cleanup().await;
}

#[tokio::test]
async fn the_purge_keeps_referenced_application_images_and_removes_orphans() {
    let server = spawn("app-media").await;
    let alice = server.register("alice_media").await;
    let (status, guild) = server
        .post("/guilds", &alice, json!({ "name": "Médias" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{guild}");
    let guild_id = guild["id"].as_str().expect("guild id").to_string();
    let (_, channels) = server
        .get(&format!("/guilds/{guild_id}/channels"), &alice)
        .await;
    let channel_id = channels
        .as_array()
        .and_then(|list| list.iter().find(|channel| channel["kind"] == "text"))
        .and_then(|channel| channel["id"].as_str())
        .expect("text channel")
        .to_string();
    let directory = server.files.join("app-media");
    std::fs::create_dir_all(&directory).expect("app media directory");
    let kept = directory.join("0123456789abcdef0123_jpg");
    let orphan = directory.join("fedcba9876543210fedc_jpg");
    let recent = directory.join("aaaaaaaaaaaaaaaaaaaa_jpg");
    let aged = SystemTime::now() - Duration::from_secs(2 * 3_600);
    for (path, old) in [(&kept, true), (&orphan, true), (&recent, false)] {
        std::fs::write(path, b"jpeg").expect("image");
        if old {
            std::fs::File::options()
                .write(true)
                .open(path)
                .and_then(|file| file.set_modified(aged))
                .expect("aged image");
        }
    }
    let (status, webhook) = server
        .post(
            &format!("/guilds/{guild_id}/webhooks"),
            &alice,
            json!({
                "channel_id": channel_id,
                "name": "Intégration",
                "avatar_url": "/api/v1/app-media/0123456789abcdef0123_jpg?sig=00"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{webhook}");
    let report = maintenance::purge(&server.state.db.pool, &server.state.config)
        .await
        .expect("purge");
    assert!(report.stray_files >= 1, "{report:?}");
    assert!(kept.is_file(), "a referenced image stays");
    assert!(!orphan.exists(), "an orphan image is removed");
    assert!(recent.is_file(), "a fresh image is left alone");
    server.cleanup().await;
}

async fn gateway_frame(
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    wait: Duration,
) -> Option<Value> {
    loop {
        match tokio::time::timeout(wait, socket.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                return serde_json::from_str(&text).ok();
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => {
                return Some(json!({ "op": 9 }))
            }
            Ok(Some(Ok(_))) => {}
            Err(_) => return None,
        }
    }
}

#[tokio::test]
async fn a_live_gateway_survives_rotation_and_closes_when_the_family_is_revoked() {
    let server = spawn("gateway-rotation").await;
    let dave = server.register("dave_socket").await;
    let other = server.session("dave_socket").await;
    let url = format!("{}/gateway", server.http.replacen("http://", "ws://", 1));
    let (mut socket, _) = connect_async(&url).await.expect("gateway");
    let hello = gateway_frame(&mut socket, Duration::from_secs(5))
        .await
        .expect("hello");
    assert_eq!(hello["op"], 10);
    socket
        .send(Message::Text(
            json!({ "op": 2, "d": { "token": dave.token } })
                .to_string()
                .into(),
        ))
        .await
        .expect("identify");
    loop {
        let frame = gateway_frame(&mut socket, Duration::from_secs(5))
            .await
            .expect("ready");
        assert_ne!(frame["op"], 9, "identify refused");
        if frame["t"] == "READY" {
            break;
        }
    }
    let (status, _, rotated) = server
        .send(
            Method::POST,
            "/auth/refresh",
            None,
            Some(json!({ "refresh_token": dave.refresh })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rotated}");
    let renewed = account_of(&rotated);
    let (_, listed) = server.get("/auth/sessions", &renewed).await;
    let other_id = listed
        .as_array()
        .and_then(|sessions| sessions.iter().find(|session| session["current"] == false))
        .and_then(|session| session["id"].as_str())
        .expect("other session")
        .to_string();
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/auth/sessions/{other_id}"),
            &renewed,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        server.get("/users/@me", &other).await.0,
        StatusCode::UNAUTHORIZED
    );
    let mut survived = true;
    while let Some(frame) = gateway_frame(&mut socket, Duration::from_millis(1_500)).await {
        if frame["op"] == 9 {
            survived = false;
            break;
        }
    }
    assert!(
        survived,
        "a rotated access token does not close the live socket"
    );
    let (status, _, _) = server
        .send(
            Method::POST,
            "/auth/refresh",
            None,
            Some(json!({ "refresh_token": dave.refresh })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let mut closed = false;
    while let Some(frame) = gateway_frame(&mut socket, Duration::from_secs(5)).await {
        if frame["op"] == 9 {
            closed = true;
            break;
        }
    }
    assert!(closed, "the revoked family loses its socket at once");
    server.cleanup().await;
}
