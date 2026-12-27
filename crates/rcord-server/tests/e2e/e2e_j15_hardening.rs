use crate::common;

use image::{DynamicImage, ImageFormat, Rgb, RgbImage};
use rcord_db::repos::export::{self, EXPORT_PAGE_ROWS};
use rcord_db::repos::{instance, security, users};
use rcord_db::Db;
use rcord_proto::admin::{InstanceSettings, RegistrationMode};
use rcord_proto::ids::{SessionId, Snowflake, SnowflakeGenerator, UserId};
use rcord_proto::security::DataExport;
use rcord_server::api::auth::{
    LOGIN_FAILURES, NETWORK_REGISTRATIONS_PER_HOUR, OPEN_REGISTRATIONS_PER_HOUR,
};
use rcord_server::api::export_stream::CHUNK_BYTES;
use rcord_server::api::search::SEARCH_SLOTS;
use rcord_server::api::security::SECOND_FACTOR_FAILURES;
use rcord_server::auth::totp::{base32_decode, code_for_step, step_of};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::middleware::client_ip::{ProxySecret, TrustedProxies, PROXY_SECRET_HEADER};
use rcord_server::state::AppState;
use reqwest::header::{CONTENT_LENGTH, CONTENT_TYPE};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;

const PASSWORD: &str = "j15 correct horse battery";
const TOTP_KEY: &str = "j15 hardening totp sealing key 0123456789abcdef";
const PROXY_SECRET: &str = "j15-proxy-secret-shared-with-caddy-0123456789";
const BOUNDARY: &str = "rcord-j15-boundary-4c1a";

struct TestServer {
    http: String,
    authority: String,
    client: Client,
    files: PathBuf,
    state: AppState,
}

struct Account {
    token: String,
    id: Snowflake,
    device: String,
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-j15-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

fn file_database(root: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        root.join("rcord.db").to_string_lossy().replace('\\', "/")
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

async fn spawn_on(files: PathBuf, database_url: &str) -> TestServer {
    let worker = crate::common::next_worker();
    let config = config_in(&files, database_url);
    let db = Db::connect(&config.database_url).await.expect("database");
    let mut state = AppState::new(db, config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    state.http = Arc::new(HttpPolicy {
        trusted_proxies: TrustedProxies::default()
            .with_secret(ProxySecret::parse(PROXY_SECRET).expect("proxy secret")),
        ..HttpPolicy::default()
    });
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
        authority: addr.to_string(),
        client: Client::new(),
        files,
        state,
    }
}

async fn spawn(label: &str) -> TestServer {
    spawn_on(scratch(label), "sqlite::memory:").await
}

fn png() -> Vec<u8> {
    let picture = DynamicImage::ImageRgb8(RgbImage::from_fn(48, 48, |x, y| {
        Rgb([(x * 5) as u8, (y * 5) as u8, 90])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut cursor, ImageFormat::Png)
        .expect("png");
    cursor.into_inner()
}

fn multipart(target: (&str, Snowflake), file: (&str, &str, &[u8])) -> Vec<u8> {
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{}\r\n",
        target.0, target.1
    )
    .into_bytes();
    body.extend_from_slice(
        format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
            file.0, file.1
        )
        .as_bytes(),
    );
    body.extend_from_slice(file.2);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    body
}

fn code_now(secret: &str) -> String {
    let key = base32_decode(secret).expect("base32 secret");
    code_for_step(&key, step_of(unix_now()))
}

fn wrong_code(secret: &str) -> String {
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

fn forwarded(address: &str) -> [(&'static str, String); 3] {
    [
        ("x-forwarded-for", address.to_string()),
        ("x-forwarded-proto", "https".to_string()),
        (PROXY_SECRET_HEADER, PROXY_SECRET.to_string()),
    ]
}

impl TestServer {
    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        headers: &[(&'static str, String)],
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("request");
        let status = response.status();
        let text = response.text().await.expect("body");
        (
            status,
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
        self.send(method, path, Some(&account.token), &[], body)
            .await
    }

    async fn register_from(&self, username: &str, address: &str) -> (StatusCode, Value) {
        self.send(
            Method::POST,
            "/auth/register",
            None,
            &forwarded(address),
            Some(json!({ "username": username, "password": PASSWORD })),
        )
        .await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self.register_from(username, "198.51.100.1").await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: id_of(&body["user"]["id"]),
            device: body["device_token"]
                .as_str()
                .expect("device token")
                .to_string(),
        }
    }

    async fn login(
        &self,
        username: &str,
        password: &str,
        totp_code: Option<&str>,
        device: Option<&str>,
        address: &str,
    ) -> (StatusCode, Value) {
        let mut body = json!({ "username": username, "password": password });
        if let Some(code) = totp_code {
            body["totp_code"] = json!(code);
        }
        if let Some(device) = device {
            body["device_token"] = json!(device);
        }
        self.send(
            Method::POST,
            "/auth/login",
            None,
            &forwarded(address),
            Some(body),
        )
        .await
    }

    async fn upload(
        &self,
        account: &Account,
        target: (&str, Snowflake),
        file: (&str, &str, &[u8]),
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .post(format!("{}/api/v1/uploads", self.http))
            .bearer_auth(&account.token)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(multipart(target, file))
            .send()
            .await
            .expect("upload");
        let status = response.status();
        let text = response.text().await.expect("upload body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn fetch(&self, relative: &str) -> StatusCode {
        self.client
            .get(format!("{}{relative}", self.http))
            .send()
            .await
            .expect("download")
            .status()
    }

    async fn arm(&self, account: &Account) {
        common::arm_admin(
            &self.client,
            &format!("{}/api/v1", self.http),
            &account.token,
            PASSWORD,
        )
        .await;
    }

    async fn enable_totp(&self, account: &mut Account) -> String {
        let (status, setup) = self
            .call(
                Method::POST,
                "/auth/totp/setup",
                account,
                Some(json!({ "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{setup}");
        let secret = setup["secret"].as_str().expect("secret").to_string();
        let (status, enabled) = self
            .call(
                Method::POST,
                "/auth/totp/enable",
                account,
                Some(json!({ "code": code_now(&secret) })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{enabled}");
        account.device = enabled["device_token"]
            .as_str()
            .expect("the enabling device is renewed")
            .to_string();
        secret
    }

    async fn shared_channel(&self, owner: &Account, guest: &Account) -> Snowflake {
        let (status, guild) = self
            .call(
                Method::POST,
                "/guilds",
                owner,
                Some(json!({ "name": "Atelier" })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = id_of(&guild["id"]);
        let (_, invite) = self
            .call(
                Method::POST,
                &format!("/guilds/{guild_id}/invites"),
                owner,
                Some(json!({})),
            )
            .await;
        let code = invite["code"].as_str().expect("invite code").to_string();
        let (status, _) = self
            .call(
                Method::POST,
                &format!("/invites/{code}"),
                guest,
                Some(json!({})),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        let (_, channels) = self
            .call(
                Method::GET,
                &format!("/guilds/{guild_id}/channels"),
                owner,
                None,
            )
            .await;
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "text")
            .map(|channel| id_of(&channel["id"]))
            .expect("text channel")
    }

    async fn cleanup(&self) {
        self.state.db.pool.close().await;
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
    }
}

#[tokio::test]
async fn a_stranger_locks_unknown_devices_while_known_devices_keep_working() {
    let server = spawn("device").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    assert_eq!(alice.device.len(), 64);
    assert!(alice.device.bytes().all(|byte| byte.is_ascii_hexdigit()));
    assert_ne!(alice.device, bob.device);

    let (status, fresh) = server
        .login("alice", PASSWORD, None, None, "198.51.100.20")
        .await;
    assert_eq!(status, StatusCode::OK, "{fresh}");
    let second_device = fresh["device_token"].as_str().expect("device token");
    assert_ne!(
        second_device, alice.device,
        "a new device gets its own token"
    );

    for attempt in 0..LOGIN_FAILURES {
        let address = format!("203.0.113.{}", 10 + attempt);
        let (status, _) = server.login("alice", "guessed", None, None, &address).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "attempt {attempt}");
    }
    let (status, _) = server
        .login("alice", "guessed again", None, None, "203.0.113.98")
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "wrong guesses from unknown devices are refused"
    );
    let (status, locked) = server
        .login("alice", PASSWORD, None, None, "203.0.113.99")
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "a locked account refuses even the right password from an unknown device: {locked}"
    );
    assert_eq!(locked["code"], 40064);
    let (status, _) = server
        .login(
            "ALICE",
            PASSWORD,
            None,
            Some("not-a-device-token"),
            "198.51.100.21",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "a malformed token is ignored"
    );
    let (status, _) = server
        .login("alice", PASSWORD, None, Some(&bob.device), "198.51.100.22")
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "bob's device is ignored for alice"
    );
    let (status, _) = server
        .login(
            "alice",
            "still guessing",
            None,
            Some(&bob.device),
            "203.0.113.97",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "the right password does not reopen the account to guesses"
    );

    let (status, holder) = server
        .login(
            "alice",
            PASSWORD,
            None,
            Some(&alice.device),
            "198.51.100.23",
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{holder}");
    assert_eq!(holder["device_token"], json!(alice.device));
    let (status, _) = server
        .login(
            "alice",
            PASSWORD,
            None,
            Some(second_device),
            "198.51.100.24",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "every known device of the holder works"
    );
    let (status, _) = server
        .login("bob", PASSWORD, None, None, "198.51.100.25")
        .await;
    assert_eq!(status, StatusCode::OK, "other accounts are untouched");

    for _ in 0..LOGIN_FAILURES {
        let (status, _) = server
            .login("bob", "typo", None, Some(&bob.device), "198.51.100.26")
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let (status, _) = server
        .login(
            "bob",
            "typo again",
            None,
            Some(&bob.device),
            "198.51.100.27",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "a device has its own limit"
    );
    let (status, _) = server
        .login("bob", PASSWORD, None, Some(&bob.device), "198.51.100.27")
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "a locked device refuses even the right password until the delay ends"
    );
    let (status, _) = server
        .login("bob", "typo", None, None, "198.51.100.27")
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "typos on a known device leave unknown devices alone"
    );
    let (status, _) = server
        .login("bob", PASSWORD, None, None, "198.51.100.28")
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "failures on a known device do not lock the account"
    );

    let (status, changed) = server
        .call(
            Method::POST,
            "/auth/password",
            &alice,
            Some(json!({ "current_password": PASSWORD, "new_password": "j15 another long passphrase" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let renewed = changed["device_token"]
        .as_str()
        .expect("the holder's device is renewed")
        .to_string();
    let (status, _) = server
        .login(
            "alice",
            "j15 another long passphrase",
            None,
            Some(&alice.device),
            "198.51.100.29",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "changing the password forgets the former devices"
    );
    let (status, _) = server
        .login(
            "alice",
            "j15 another long passphrase",
            None,
            Some(&renewed),
            "198.51.100.29",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the device that changed the password stays known"
    );
    let admin = server.register("gerant").await;
    sqlx::query("UPDATE users SET is_instance_admin = 1 WHERE id = ?")
        .bind(admin.id.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("promotion");
    server.arm(&admin).await;
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/admin/users/{}/password", alice.id),
            &admin,
            Some(json!({ "new_password": "j15 reset by the administrator" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .login(
            "alice",
            "a typo after the reset",
            None,
            Some(&alice.device),
            "198.51.100.31",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "an administrator reset forgets the devices, which may be an intruder's"
    );
    sqlx::query("DELETE FROM login_lockouts")
        .execute(&server.state.db.pool)
        .await
        .expect("lock delay elapsed");
    let (status, _) = server
        .login(
            "alice",
            "j15 reset by the administrator",
            None,
            Some(&alice.device),
            "198.51.100.32",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the new password still opens the account"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn the_authentication_counters_survive_a_restart() {
    let files = scratch("restart");
    let database = file_database(&files);
    let first = spawn_on(files.clone(), &database).await;
    let alice = first.register("alice").await;
    for attempt in 0..LOGIN_FAILURES {
        let address = format!("203.0.113.{}", 40 + attempt);
        let (status, _) = first.login("alice", "guessed", None, None, &address).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    first.state.db.pool.close().await;

    let second = spawn_on(files, &database).await;
    let (status, _) = second
        .login("alice", "guessed", None, None, "203.0.113.90")
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "the counter outlives the process"
    );
    let (status, _) = second
        .login("alice", PASSWORD, None, None, "203.0.113.91")
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "the lock outlives the process, even for the right password"
    );
    let (status, _) = second
        .login(
            "alice",
            PASSWORD,
            None,
            Some(&alice.device),
            "198.51.100.30",
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    second.cleanup().await;
}

#[tokio::test]
async fn second_factor_guesses_are_limited_per_account_and_need_the_password() {
    let server = spawn("second-factor").await;
    let mut carol = server.register("carol").await;
    let secret = server.enable_totp(&mut carol).await;

    for _ in 0..SECOND_FACTOR_FAILURES + 2 {
        let (status, body) = server
            .login(
                "carol",
                PASSWORD,
                None,
                Some(&carol.device),
                "198.51.100.40",
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(body["code"], 40011, "asking for the code is not a failure");
    }
    for _ in 0..LOGIN_FAILURES {
        let (status, _) = server
            .login(
                "carol",
                "wrong password",
                Some("123456"),
                None,
                "203.0.113.60",
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    for attempt in 0..LOGIN_FAILURES {
        let (status, body) = server
            .login(
                "carol",
                PASSWORD,
                Some(&wrong_code(&secret)),
                Some(&carol.device),
                "198.51.100.41",
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "attempt {attempt}");
        assert_eq!(body["code"], 40012);
    }
    let (status, locked) = server
        .login(
            "carol",
            PASSWORD,
            Some(&code_now(&secret)),
            Some(&carol.device),
            "198.51.100.42",
        )
        .await;
    assert_eq!(
        (status, locked["code"].as_u64()),
        (StatusCode::TOO_MANY_REQUESTS, Some(40064)),
        "wrong second factors lock the login like wrong passwords"
    );
    for attempt in LOGIN_FAILURES..SECOND_FACTOR_FAILURES {
        let (status, _) = server
            .call(
                Method::POST,
                "/auth/totp/disable",
                &carol,
                Some(json!({ "password": PASSWORD, "code": wrong_code(&secret) })),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "attempt {attempt}");
    }
    let (status, _) = server
        .call(
            Method::POST,
            "/auth/totp/disable",
            &carol,
            Some(json!({ "password": PASSWORD, "code": code_now(&secret) })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "the same counter guards disabling"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn open_registrations_are_capped_for_the_whole_instance() {
    let server = spawn("registrations").await;
    let pool = &server.state.db.pool;
    for index in 0..OPEN_REGISTRATIONS_PER_HOUR {
        users::insert(
            pool,
            UserId::from_u64(9_000 + index as u64),
            &format!("seeded{index}"),
            "hash",
        )
        .await
        .expect("recent account");
    }
    let (status, body) = server.register_from("latecomer", "198.51.100.50").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    sqlx::query("UPDATE users SET created_at = datetime('now', '-2 hours')")
        .execute(pool)
        .await
        .expect("an hour later");
    let (status, body) = server.register_from("latecomer", "198.51.100.51").await;
    assert_eq!(status, StatusCode::OK, "{body}");

    let recent: Vec<String> = (0..OPEN_REGISTRATIONS_PER_HOUR)
        .map(|index| format!("burst{index}"))
        .collect();
    for (index, name) in recent.iter().enumerate() {
        users::insert(pool, UserId::from_u64(9_500 + index as u64), name, "hash")
            .await
            .expect("recent account");
    }
    instance::save_settings(
        pool,
        &InstanceSettings {
            registration_mode: RegistrationMode::InviteOnly,
            ..instance::settings(pool).await.expect("settings")
        },
    )
    .await
    .expect("invite only");
    instance::create_invite(
        pool,
        "J15InviteCode0001",
        Some(UserId::from_u64(9_000)),
        Some(1),
        None,
    )
    .await
    .expect("instance invite");
    let (status, body) = server
        .send(
            Method::POST,
            "/auth/register",
            None,
            &forwarded("198.51.100.52"),
            Some(json!({ "username": "invited", "password": PASSWORD, "invite_code": "J15InviteCode0001" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "invitations escape the cap: {body}");
    server.cleanup().await;
}

#[tokio::test]
async fn one_network_never_takes_every_open_registration_of_the_hour() {
    let server = spawn("shares").await;
    for index in 0..NETWORK_REGISTRATIONS_PER_HOUR {
        let address = format!("8.8.4.{}", 1 + index);
        let (status, body) = server
            .register_from(&format!("crowd{index}"), &address)
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    let (status, body) = server.register_from("onemore", "8.8.4.200").await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    for (name, address) in [("neighbour", "9.9.9.9"), ("athome", "192.168.1.20")] {
        let (status, body) = server.register_from(name, address).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn only_a_few_searches_run_at_once_and_the_next_one_is_told_to_come_back() {
    let server = spawn("searches").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.shared_channel(&alice, &bob).await;
    let (_, guilds) = server.call(Method::GET, "/guilds", &alice, None).await;
    let rooms = format!("/guilds/{}/search?q=bonjour", id_of(&guilds[0]["id"]));
    let mut held = Vec::new();
    for stranger in (1..).map(UserId::from_u64).take(SEARCH_SLOTS) {
        held.push(server.state.searches.pass(stranger).await.expect("a slot"));
    }
    let (in_rooms, in_messages) = tokio::join!(
        server.call(Method::GET, &rooms, &alice, None),
        server.call(Method::GET, "/dms/search?q=bonjour", &alice, None)
    );
    assert_eq!(in_rooms.0, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(in_messages.0, StatusCode::SERVICE_UNAVAILABLE);
    drop(held);
    let own = server
        .state
        .searches
        .pass(UserId::from_u64(bob.id.as_u64()))
        .await;
    for path in [rooms.as_str(), "/dms/search?q=bonjour"] {
        let (status, found) = server.call(Method::GET, path, &alice, None).await;
        assert_eq!(status, StatusCode::OK, "{found}");
    }
    let (status, _) = server.call(Method::GET, &rooms, &bob, None).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    drop(own);
    server.cleanup().await;
}

#[tokio::test]
async fn losing_access_to_a_guild_revokes_its_signed_links_only() {
    let server = spawn("links").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let general = server.shared_channel(&alice, &bob).await;
    let (_, guilds) = server.call(Method::GET, "/guilds", &alice, None).await;
    let guild_id = id_of(&guilds[0]["id"]);
    let image = png();
    let (status, uploaded) = server
        .upload(
            &alice,
            ("channel_id", general),
            ("photo.png", "image/png", &image),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{uploaded}");
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/channels/{general}/messages"),
            &alice,
            Some(json!({ "content": "photo", "attachment_ids": [uploaded["id"]] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, dm) = server
        .call(
            Method::POST,
            "/dms",
            &alice,
            Some(json!({ "recipient_ids": [bob.id.to_string()] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = id_of(&dm["id"]);
    let (status, private_file) = server
        .upload(
            &alice,
            ("dm_id", dm_id),
            ("note.txt", "text/plain", b"note privee"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{private_file}");
    let (status, sent) = server
        .call(
            Method::POST,
            &format!("/dms/{dm_id}/messages"),
            &alice,
            Some(json!({ "content": "fichier", "attachment_ids": [private_file["id"]] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let private_link = sent["attachments"][0]["url"]
        .as_str()
        .expect("private link")
        .to_string();

    let link_of = |history: &Value| {
        history
            .as_array()
            .and_then(|messages| messages.first())
            .and_then(|message| message["attachments"][0]["url"].as_str())
            .map(str::to_string)
            .expect("attachment link")
    };
    let (_, seen_by_bob) = server
        .call(
            Method::GET,
            &format!("/channels/{general}/messages"),
            &bob,
            None,
        )
        .await;
    let bob_link = link_of(&seen_by_bob);
    let (_, seen_by_alice) = server
        .call(
            Method::GET,
            &format!("/channels/{general}/messages"),
            &alice,
            None,
        )
        .await;
    let alice_link = link_of(&seen_by_alice);
    assert_eq!(server.fetch(&bob_link).await, StatusCode::OK);
    assert_eq!(server.fetch(&private_link).await, StatusCode::OK);

    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/guilds/{guild_id}/members/{}", bob.id),
            &alice,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(server.fetch(&bob_link).await, StatusCode::FORBIDDEN);
    assert_eq!(server.fetch(&alice_link).await, StatusCode::FORBIDDEN);
    assert_eq!(
        server.fetch(&private_link).await,
        StatusCode::OK,
        "a guild event leaves private links alone"
    );
    let (_, renewed) = server
        .call(
            Method::GET,
            &format!("/channels/{general}/messages"),
            &alice,
            None,
        )
        .await;
    let fresh = link_of(&renewed);
    assert_ne!(fresh, alice_link);
    assert_eq!(server.fetch(&fresh).await, StatusCode::OK);

    sqlx::query("UPDATE users SET is_instance_admin = 1 WHERE id = ?")
        .bind(alice.id.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("promotion");
    server.arm(&alice).await;
    let (status, _) = server
        .call(
            Method::PATCH,
            &format!("/admin/users/{}", bob.id),
            &alice,
            Some(json!({ "is_disabled": true })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        server.fetch(&private_link).await,
        StatusCode::FORBIDDEN,
        "disabling an account revokes every link it may hold"
    );
    assert_eq!(server.fetch(&fresh).await, StatusCode::FORBIDDEN);
    server.cleanup().await;
}

#[tokio::test]
async fn websocket_upgrades_refuse_foreign_origins() {
    let server = spawn("origins").await;
    for path in ["/gateway", "/api/v1/voice/relay"] {
        let url = format!("ws://{}{path}", server.authority);
        let bare = url.clone().into_client_request().expect("request");
        assert!(connect_async(bare).await.is_ok(), "{path} without Origin");
        let mut same = url.clone().into_client_request().expect("request");
        same.headers_mut().insert(
            "origin",
            HeaderValue::from_str(&server.http).expect("origin"),
        );
        assert!(
            connect_async(same).await.is_ok(),
            "{path} from its own origin"
        );
        let mut foreign = url.clone().into_client_request().expect("request");
        foreign
            .headers_mut()
            .insert("origin", HeaderValue::from_static("https://evil.example"));
        match connect_async(foreign).await {
            Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
                assert_eq!(response.status().as_u16(), 403, "{path}");
            }
            other => panic!("{path} accepted a foreign origin: {:?}", other.map(|_| ())),
        }
    }
    server.cleanup().await;
}

#[tokio::test]
async fn the_instance_quota_caps_uploads_for_everyone() {
    let server = spawn("quota").await;
    let admin = server.register("gerante").await;
    let member = server.register("membre").await;
    sqlx::query("UPDATE users SET is_instance_admin = 1 WHERE id = ?")
        .bind(admin.id.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("promotion");
    server.arm(&admin).await;
    let general = server.shared_channel(&admin, &member).await;
    let target = ("channel_id", general);
    let (status, settings) = server
        .call(
            Method::PATCH,
            "/admin/settings",
            &admin,
            Some(json!({ "instance_storage_quota_bytes": 3_000 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(settings["instance_storage_quota_bytes"], 3_000);
    let (status, refused) = server
        .call(
            Method::PATCH,
            "/admin/settings",
            &admin,
            Some(json!({ "instance_storage_quota_bytes": -1 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, _) = server
        .call(
            Method::PATCH,
            "/admin/settings",
            &member,
            Some(json!({ "instance_storage_quota_bytes": null })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let first = vec![b'a'; 1_000];
    let (status, body) = server
        .upload(&member, target, ("a.txt", "text/plain", &first))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let second = vec![b'b'; 2_500];
    let (status, _) = server
        .upload(&admin, target, ("b.txt", "text/plain", &second))
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "the quota is shared");
    let small = vec![b'c'; 1_500];
    let (status, body) = server
        .upload(&admin, target, ("c.txt", "text/plain", &small))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, _) = server
        .upload(&member, target, ("d.txt", "text/plain", &small))
        .await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);

    let (status, settings) = server
        .call(
            Method::PATCH,
            "/admin/settings",
            &admin,
            Some(json!({ "instance_storage_quota_bytes": null })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(settings["instance_storage_quota_bytes"].is_null());
    let (status, _) = server
        .upload(&member, target, ("d.txt", "text/plain", &small))
        .await;
    assert_eq!(status, StatusCode::OK);
    server.cleanup().await;
}

#[tokio::test]
async fn old_backup_codes_are_reported_until_they_are_renewed() {
    let server = spawn("backup-codes").await;
    let mut dora = server.register("dora").await;
    let (_, account) = server
        .call(Method::GET, "/users/@me/account", &dora, None)
        .await;
    assert_eq!(account["backup_codes_outdated"], false);
    server.enable_totp(&mut dora).await;
    let (_, account) = server
        .call(Method::GET, "/users/@me/account", &dora, None)
        .await;
    assert_eq!(account["totp_enabled"], true);
    assert_eq!(account["backup_codes_outdated"], false);
    let pool = &server.state.db.pool;
    sqlx::query("INSERT INTO user_backup_codes (user_id, code_hash) VALUES (?, ?)")
        .bind(dora.id.as_u64() as i64)
        .bind(security::legacy_backup_code_hash("mmmmnnnnoooopppp"))
        .execute(pool)
        .await
        .expect("code written before J15");
    let (_, account) = server
        .call(Method::GET, "/users/@me/account", &dora, None)
        .await;
    assert_eq!(account["backup_codes_outdated"], true);
    let (status, body) = server
        .login(
            "dora",
            PASSWORD,
            Some("mmmm-nnnn-oooo-pppp"),
            Some(&dora.device),
            "198.51.100.60",
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an old code still opens the account once: {body}"
    );
    let (_, account) = server
        .call(Method::GET, "/users/@me/account", &dora, None)
        .await;
    assert_eq!(account["backup_codes_outdated"], false);
    server.cleanup().await;
}

#[tokio::test]
async fn profiles_are_shown_only_to_friends_and_guild_mates() {
    let server = spawn("profiles").await;
    let erin = server.register("erin").await;
    let frank = server.register("frank").await;
    let gina = server.register("gina").await;
    let path = |account: &Account| format!("/users/{}", account.id);

    let (status, own) = server.call(Method::GET, &path(&erin), &erin, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(own["username"], "erin");
    let (status, hidden) = server.call(Method::GET, &path(&frank), &erin, None).await;
    let (unknown_status, unknown) = server
        .call(Method::GET, "/users/4242424242", &erin, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(unknown_status, StatusCode::NOT_FOUND);
    assert_eq!(hidden, unknown, "a stranger looks like an unknown account");

    server.shared_channel(&erin, &frank).await;
    let (status, seen) = server.call(Method::GET, &path(&frank), &erin, None).await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["username"], "frank");
    let (status, _) = server.call(Method::GET, &path(&erin), &frank, None).await;
    assert_eq!(status, StatusCode::OK, "guild mates see each other");
    let (status, _) = server.call(Method::GET, &path(&gina), &frank, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (_, guilds) = server.call(Method::GET, "/guilds", &frank, None).await;
    let guild = id_of(&guilds[0]["id"]);
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/guilds/{guild}/members/me"),
            &frank,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.call(Method::GET, &path(&frank), &erin, None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "leaving the guild hides the profile"
    );

    let (status, _) = server
        .call(
            Method::POST,
            "/friends",
            &gina,
            Some(json!({ "user_id": frank.id })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.call(Method::GET, &path(&gina), &frank, None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a pending request is not a friendship"
    );
    let (status, _) = server
        .call(Method::PUT, &format!("/friends/{}", gina.id), &frank, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, friend) = server.call(Method::GET, &path(&gina), &frank, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(friend["username"], "gina");
    let (status, _) = server.call(Method::GET, &path(&frank), &gina, None).await;
    assert_eq!(status, StatusCode::OK);
    server.cleanup().await;
}

#[tokio::test]
async fn a_local_forwarder_cannot_choose_the_client_address() {
    let server = spawn("forwarder").await;
    let spoofed = |address: &str| {
        [
            ("x-forwarded-for", address.to_string()),
            ("x-forwarded-proto", "https".to_string()),
        ]
    };
    let (status, registered) = server
        .send(
            Method::POST,
            "/auth/register",
            None,
            &spoofed("198.51.100.200"),
            Some(json!({ "username": "hana", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{registered}");
    let hana = Account {
        token: registered["token"].as_str().expect("token").to_string(),
        id: id_of(&registered["user"]["id"]),
        device: String::new(),
    };
    let (_, sessions) = server
        .call(Method::GET, "/auth/sessions", &hana, None)
        .await;
    assert_eq!(
        sessions[0]["ip_addr"], "127.0.0.0/24",
        "the session keeps the forwarder address"
    );

    let mut limited_after = None;
    for attempt in 1..=40u32 {
        let (status, _) = server
            .send(
                Method::POST,
                "/auth/login",
                None,
                &spoofed(&format!("203.0.113.{attempt}")),
                Some(json!({ "username": "!", "password": "x" })),
            )
            .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited_after = Some(attempt);
            break;
        }
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    assert_eq!(
        limited_after,
        Some(31),
        "every spoofed address shares the bucket of the forwarder"
    );
    let mut vouched = spoofed("203.0.113.250").to_vec();
    vouched.push((
        PROXY_SECRET_HEADER,
        "not-the-proxy-secret-0123456789abcdef".to_string(),
    ));
    let (status, _) = server
        .send(
            Method::POST,
            "/auth/login",
            None,
            &vouched,
            Some(json!({ "username": "!", "password": "x" })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "a wrong secret changes nothing"
    );
    let (status, _) = server
        .send(
            Method::POST,
            "/auth/login",
            None,
            &forwarded("203.0.113.251"),
            Some(json!({ "username": "!", "password": "x" })),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "the proxy that knows the secret names the client"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn the_export_is_streamed_page_by_page_and_matches_the_archive() {
    let server = spawn("export").await;
    let ines = server.register("ines").await;
    let jules = server.register("jules").await;
    let channel = server.shared_channel(&ines, &jules).await;
    let archived = 2 * EXPORT_PAGE_ROWS + 203;
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < ?)
         INSERT INTO messages (id, channel_id, author_id, content)
         SELECT 1000000 + i, ?, ?, 'message archivé numéro ' || i || ' ' || hex(randomblob(64)) FROM n",
    )
    .bind(archived)
    .bind(channel.as_u64() as i64)
    .bind(ines.id.as_u64() as i64)
    .execute(&server.state.db.pool)
    .await
    .expect("archived messages");
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/channels/{channel}/messages"),
            &ines,
            Some(json!({ "content": "le plus récent" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let response = server
        .client
        .get(format!("{}/api/v1/users/@me/export", server.http))
        .bearer_auth(&ines.token)
        .send()
        .await
        .expect("export");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        response.headers().get(CONTENT_LENGTH).is_none(),
        "the archive is streamed, not built first"
    );
    assert!(response.headers()["content-disposition"]
        .to_str()
        .expect("disposition")
        .contains("rcord-export-"));
    let bytes = response.bytes().await.expect("export body");
    assert!(bytes.len() > 2 * CHUNK_BYTES, "{}", bytes.len());
    let streamed: DataExport = serde_json::from_slice(&bytes).expect("a whole DataExport");
    assert_eq!(streamed.messages.len() as i64, archived + 1);
    assert_eq!(
        streamed.messages.last().expect("last").content,
        "le plus récent"
    );

    let (_, sessions) = server
        .call(Method::GET, "/auth/sessions", &ines, None)
        .await;
    let current = sessions
        .as_array()
        .expect("sessions")
        .iter()
        .find(|session| session["current"] == json!(true))
        .map(|session| id_of(&session["id"]))
        .expect("current session");
    let mut expected = export::collect(
        &server.state.db.pool,
        UserId::from_u64(ines.id.as_u64()),
        SessionId::from_u64(current.as_u64()),
        streamed.generated_at,
    )
    .await
    .expect("collect")
    .expect("account");
    expected.sessions = streamed.sessions.clone();
    assert_eq!(streamed, expected);
    server.cleanup().await;
}

#[tokio::test]
async fn departed_authors_keep_a_minimal_profile_where_their_messages_are_visible() {
    let server = spawn("departed").await;
    let kim = server.register("kim").await;
    let lea = server.register("lea").await;
    let max = server.register("max").await;
    let noe = server.register("noe").await;
    let channel = server.shared_channel(&kim, &lea).await;
    let (_, guilds) = server.call(Method::GET, "/guilds", &kim, None).await;
    let guild = id_of(&guilds[0]["id"]);
    let (_, invite) = server
        .call(
            Method::POST,
            &format!("/guilds/{guild}/invites"),
            &kim,
            Some(json!({})),
        )
        .await;
    let code = invite["code"].as_str().expect("invite code").to_string();
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/invites/{code}"),
            &max,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, _) = server
        .call(
            Method::PATCH,
            "/users/me",
            &lea,
            Some(json!({ "display_name": "Léa D.", "bio": "bio privée", "custom_status": "en pause" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .call(
            Method::POST,
            &format!("/channels/{channel}/messages"),
            &lea,
            Some(json!({ "content": "au revoir" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/guilds/{guild}/members/me"),
            &lea,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let path = format!("/users/{}", lea.id);
    for reader in [&kim, &max] {
        let (status, card) = server.call(Method::GET, &path, reader, None).await;
        assert_eq!(status, StatusCode::OK, "{card}");
        assert_eq!(card["username"], "lea");
        assert_eq!(card["display_name"], "Léa D.");
        assert!(card.get("avatar_url").is_some());
        assert!(
            card["bio"].is_null()
                && card["custom_status"].is_null()
                && card["banner_url"].is_null(),
            "only the name and the avatar of a departed author: {card}"
        );
    }
    let (status, hidden) = server.call(Method::GET, &path, &noe, None).await;
    let (_, unknown) = server
        .call(Method::GET, "/users/4242424242", &noe, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(hidden, unknown, "no message in common is no link at all");

    let (status, _) = server
        .call(
            Method::PUT,
            &format!("/channels/{channel}/overwrites/{guild}"),
            &kim,
            Some(json!({ "target_kind": "role", "deny": 1 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.call(Method::GET, &path, &max, None).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a channel the reader can no longer view gives no profile"
    );
    let (status, _) = server.call(Method::GET, &path, &kim, None).await;
    assert_eq!(status, StatusCode::OK, "the owner still views the channel");

    let (status, _) = server
        .call(
            Method::POST,
            "/friends",
            &lea,
            Some(json!({ "user_id": kim.id })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .call(Method::PUT, &format!("/friends/{}", lea.id), &kim, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, friend) = server.call(Method::GET, &path, &kim, None).await;
    assert_eq!(
        friend["bio"], "bio privée",
        "a friend sees the whole profile"
    );
    server.cleanup().await;
}
