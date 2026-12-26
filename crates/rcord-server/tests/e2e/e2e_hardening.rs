use crate::common;

use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::plugins::{
    sandbox_document, sandbox_policy, SANDBOX_PERMISSIONS_POLICY, SANDBOX_ROUTE,
    SANDBOX_WEB_ANCESTORS,
};
use rcord_server::app::UI_CONTENT_POLICY;
use rcord_server::auth::totp::{base32_decode, code_for_step, step_of};
use rcord_server::auth::vault::{TotpVault, SEALED_PREFIX};
use rcord_server::config::{Config, HttpPolicy, MetricsToken};
use rcord_server::middleware::client_ip::{ProxySecret, PROXY_SECRET_HEADER};
use rcord_server::state::AppState;
use reqwest::header::{HeaderMap, CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const PROXY_SECRET: &str = "j15-e2e-hardening-proxy-secret-0123456789ab";
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j9 correct horse battery";
const SEALING_SECRET: &str = "j9-voice-token-secret-0123456789abcdef";
const METRICS_TOKEN: &str = "j9-metrics-token-0123456789abcdef0123";
const LEGACY_SECRET: &str = "JBSWY3DPEHPK3PXP";
const LONG_AGO: &str = "2019-03-01 10:00:00";
const STEP_SAFETY_SECS: u64 = 24;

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

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j9-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path, voice_token_secret: &str) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: voice_token_secret.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: rcord_server::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: rcord_server::config::DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(label: &str, voice_token_secret: &str, policy: HttpPolicy) -> TestServer {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files, voice_token_secret);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    let mut policy = policy;
    policy.trusted_proxies = policy
        .trusted_proxies
        .with_secret(ProxySecret::parse(PROXY_SECRET).expect("proxy secret"));
    state.http = Arc::new(policy);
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
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, self.url(path));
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

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.send(Method::GET, path, Some(&account.token), None)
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

    async fn login(&self, username: &str, totp_code: Option<&str>) -> (StatusCode, Value) {
        let mut body = json!({ "username": username, "password": PASSWORD });
        if let Some(code) = totp_code {
            body["totp_code"] = json!(code);
        }
        self.send(Method::POST, "/auth/login", None, Some(body))
            .await
    }

    async fn promote(&self, username: &str, account: &Account) {
        let promoted =
            rcord_db::repos::instance::set_admin_by_username(&self.state.db.pool, username, true)
                .await
                .expect("promotion");
        assert!(promoted.is_some(), "{username} promoted");
        common::arm_admin(&self.client, &self.url(""), &account.token, PASSWORD).await;
    }

    async fn stored_secret(&self, user: Snowflake) -> Option<String> {
        let (secret,) =
            sqlx::query_as::<_, (Option<String>,)>("SELECT totp_secret FROM users WHERE id = ?")
                .bind(user.as_u64() as i64)
                .fetch_one(&self.state.db.pool)
                .await
                .expect("stored secret");
        secret
    }

    async fn metrics(
        &self,
        forwarded: Option<&str>,
        token: Option<&str>,
    ) -> (StatusCode, HeaderMap) {
        let mut request = self.client.get(format!("{}/metrics", self.http));
        if let Some(forwarded) = forwarded {
            request = request
                .header("x-forwarded-for", forwarded)
                .header("x-forwarded-proto", "https")
                .header(PROXY_SECRET_HEADER, PROXY_SECRET);
        }
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        let response = request.send().await.expect("metrics request");
        (response.status(), response.headers().clone())
    }

    async fn cleanup(&self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

fn code_at(secret: &str, step: u64) -> String {
    let key = base32_decode(secret).expect("base32 secret");
    code_for_step(&key, step)
}

fn spaced(code: &str) -> String {
    format!("{} {}", &code[..3], &code[3..])
}

fn dashed(code: &str) -> String {
    format!("{}-{}", &code[..3], &code[3..])
}

async fn fresh_step() -> u64 {
    let into_step = unix_now() % 30;
    if into_step >= STEP_SAFETY_SECS {
        tokio::time::sleep(Duration::from_secs(31 - into_step)).await;
    }
    step_of(unix_now())
}

fn strings(value: &Value) -> Vec<String> {
    value
        .as_array()
        .expect("array")
        .iter()
        .map(|item| item.as_str().expect("string").to_string())
        .collect()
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
        if frame["op"] == OP_DISPATCH && frame["t"] == event {
            return frame["d"].clone();
        }
    }
}

async fn never_dispatched(socket: &mut Socket, event: &str) {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        match tokio::time::timeout_at(deadline, socket.next()).await {
            Err(_) => return,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                assert!(
                    !(frame["op"] == OP_DISPATCH && frame["t"] == event),
                    "unexpected {event}: {frame}"
                );
            }
            Ok(Some(Ok(_))) => {}
            Ok(other) => panic!("gateway closed while waiting: {other:?}"),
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

#[tokio::test]
async fn totp_secrets_are_sealed_at_rest_codes_are_normalised_and_backup_codes_renewed() {
    let server = spawn_server("totp", SEALING_SECRET, HttpPolicy::default()).await;
    let dora = server.register("dora").await;
    let (status, setup) = server
        .post("/auth/totp/setup", &dora, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::OK, "{setup}");
    let secret = setup["secret"].as_str().expect("secret").to_string();
    let stored = server.stored_secret(dora.id).await.expect("pending secret");
    assert!(stored.starts_with(SEALED_PREFIX), "{stored}");
    assert!(!stored.contains(&secret));
    assert_eq!(
        server.state.totp_vault.open(dora.id, &stored).as_deref(),
        Some(secret.as_str())
    );

    let step = fresh_step().await;
    let (status, enabled) = server
        .post(
            "/auth/totp/enable",
            &dora,
            json!({ "code": spaced(&code_at(&secret, step - 1)) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{enabled}");
    let first_codes = strings(&enabled["backup_codes"]);
    assert_eq!(first_codes.len(), 8);
    let sealed = server.stored_secret(dora.id).await.expect("active secret");
    assert!(sealed.starts_with(SEALED_PREFIX));

    let (status, signed_in) = server
        .login("dora", Some(&dashed(&code_at(&secret, step))))
        .await;
    assert_eq!(status, StatusCode::OK, "{signed_in}");
    let dora = Account {
        token: signed_in["token"].as_str().expect("token").to_string(),
        id: dora.id,
    };

    let renew = "/auth/totp/backup-codes";
    let (status, _) = server
        .post(
            renew,
            &dora,
            json!({ "password": "pas le bon", "code": code_at(&secret, step + 1) }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, refused) = server
        .post(
            renew,
            &dora,
            json!({ "password": PASSWORD, "code": first_codes[0] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (status, _) = server
        .post(
            renew,
            &dora,
            json!({ "password": PASSWORD, "code": code_at(&secret, step) }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "a used step is refused");
    let (status, renewed) = server
        .post(
            renew,
            &dora,
            json!({ "password": PASSWORD, "code": format!(" {} ", spaced(&code_at(&secret, step + 1))) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{renewed}");
    let second_codes = strings(&renewed["backup_codes"]);
    assert_eq!(second_codes.len(), 8);
    assert!(second_codes.iter().all(|code| !first_codes.contains(code)));
    let (rows,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM user_backup_codes WHERE user_id = ? AND used = 0",
    )
    .bind(dora.id.as_u64() as i64)
    .fetch_one(&server.state.db.pool)
    .await
    .expect("backup code rows");
    assert_eq!(rows, 8);

    let (status, refused) = server.login("dora", Some(&first_codes[1])).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refused["code"], 40012);
    let typed = format!(
        "  {}  ",
        second_codes[0].to_uppercase().replace('-', " \u{2013} ")
    );
    let (status, rescued) = server.login("dora", Some(&typed)).await;
    assert_eq!(status, StatusCode::OK, "{rescued}");

    let (status, disabled) = server
        .post(
            "/auth/totp/disable",
            &dora,
            json!({ "password": PASSWORD, "code": second_codes[1].replace('-', "") }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    let (status, _) = server
        .post(
            renew,
            &dora,
            json!({ "password": PASSWORD, "code": code_at(&secret, step + 1) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "two-factor is now off");
    server.cleanup().await;
}

#[tokio::test]
async fn clear_secrets_keep_working_and_are_sealed_on_startup() {
    let server = spawn_server("legacy", SEALING_SECRET, HttpPolicy::default()).await;
    let erin = server.register("erin").await;
    let lost = server.register("lost").await;
    let pool = &server.state.db.pool;
    sqlx::query(
        "UPDATE users SET totp_secret = ?, totp_enabled = 1, totp_last_step = 0 WHERE id = ?",
    )
    .bind(LEGACY_SECRET)
    .bind(erin.id.as_u64() as i64)
    .execute(pool)
    .await
    .expect("clear secret written by an older version");
    sqlx::query(
        "UPDATE users SET totp_secret = 'enc1:00ff', totp_enabled = 1, totp_last_step = 0 WHERE id = ?",
    )
    .bind(lost.id.as_u64() as i64)
    .execute(pool)
    .await
    .expect("unreadable secret");

    let step = fresh_step().await;
    let (status, signed_in) = server
        .login("erin", Some(&code_at(LEGACY_SECRET, step - 1)))
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "clear secrets stay readable: {signed_in}"
    );

    let report = server
        .state
        .totp_vault
        .reseal_stored(pool)
        .await
        .expect("reseal");
    assert_eq!(report.sealed, 1);
    assert_eq!(report.unreadable, 1);
    let sealed = server.stored_secret(erin.id).await.expect("sealed secret");
    assert!(sealed.starts_with(SEALED_PREFIX));
    assert!(!sealed.contains(LEGACY_SECRET));
    let again = server
        .state
        .totp_vault
        .reseal_stored(pool)
        .await
        .expect("second reseal");
    assert_eq!(again.sealed, 0);
    assert_eq!(
        server.stored_secret(erin.id).await.as_deref(),
        Some(sealed.as_str())
    );

    let (status, signed_in) = server
        .login("erin", Some(&spaced(&code_at(LEGACY_SECRET, step))))
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "sealed secrets verify codes: {signed_in}"
    );
    let (status, refused) = server
        .login("lost", Some(&code_at(LEGACY_SECRET, step)))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(refused["code"], 40012);

    let rotated =
        TotpVault::from_sources(&["j9-dedicated-totp-secret-0123456789abcdef", SEALING_SECRET]);
    let moved = rotated.reseal_stored(pool).await.expect("rotation");
    assert_eq!(moved.sealed, 1);
    let rotated_secret = server.stored_secret(erin.id).await.expect("rotated secret");
    assert_ne!(rotated_secret, sealed);
    assert_eq!(
        rotated.open(erin.id, &rotated_secret).as_deref(),
        Some(LEGACY_SECRET)
    );
    assert_eq!(server.state.totp_vault.open(erin.id, &rotated_secret), None);

    let plain = spawn_server("plain", "", HttpPolicy::default()).await;
    let fred = plain.register("fred").await;
    let (status, refused) = plain
        .post("/auth/totp/setup", &fred, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{refused}");
    assert_eq!(
        plain.stored_secret(fred.id).await,
        None,
        "without any configured key no two-factor secret is ever written"
    );
    plain.cleanup().await;
    server.cleanup().await;
}

#[tokio::test]
async fn metrics_need_a_dedicated_token_or_an_instance_administrator_even_from_the_loopback() {
    let policy = HttpPolicy {
        metrics_token: MetricsToken::parse(METRICS_TOKEN).expect("token"),
        ..HttpPolicy::default()
    };
    let server = spawn_server("metrics", SEALING_SECRET, policy).await;
    let member = server.register("membre").await;
    let admin = server.register("gerant").await;
    server.promote("gerant", &admin).await;

    let (status, headers) = server.metrics(None, None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a local forwarder is no longer trusted"
    );
    assert_eq!(headers["www-authenticate"], "Bearer realm=\"metrics\"");
    let (status, headers) = server.metrics(None, Some(METRICS_TOKEN)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[CONTENT_TYPE]
        .to_str()
        .expect("type")
        .starts_with("text/plain; version=0.0.4"));
    assert_eq!(headers[CACHE_CONTROL], "no-store");

    let remote = Some("203.0.113.9");
    let (status, headers) = server.metrics(remote, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers["www-authenticate"], "Bearer realm=\"metrics\"");
    let (status, _) = server.metrics(Some("127.0.0.1, 203.0.113.9"), None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "a forged hop does not pass"
    );
    let (status, _) = server.metrics(remote, Some("not-the-metrics-token")).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = server.metrics(remote, Some(METRICS_TOKEN)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.metrics(remote, Some(&member.token)).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.metrics(remote, Some(&admin.token)).await;
    assert_eq!(status, StatusCode::OK);

    let open = spawn_server("metrics-open", "", HttpPolicy::default()).await;
    let (status, _) = open.metrics(remote, Some(METRICS_TOKEN)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "no token configured");
    let (status, _) = open.metrics(None, None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    open.cleanup().await;
    server.cleanup().await;
}

#[tokio::test]
async fn the_served_interface_ships_its_manifest_worker_and_icons() {
    let interface = scratch("interface");
    std::fs::create_dir_all(interface.join("icons")).expect("interface directory");
    std::fs::write(
        interface.join("index.html"),
        "<!doctype html><html><head></head><body></body></html>",
    )
    .expect("index");
    std::fs::write(
        interface.join("manifest.webmanifest"),
        r##"{"name":"rcord","display":"standalone","start_url":"/"}"##,
    )
    .expect("manifest");
    std::fs::write(
        interface.join("sw.js"),
        "self.addEventListener(\"install\", () => {});",
    )
    .expect("worker");
    std::fs::write(interface.join("favicon.ico"), [0u8, 0, 1, 0, 0, 0]).expect("ico");
    std::fs::write(
        interface.join("icons").join("icon-192.png"),
        [0x89u8, b'P', b'N', b'G'],
    )
    .expect("png");
    let server = spawn_server(
        "interface",
        "",
        HttpPolicy {
            ui_dir: Some(interface.clone()),
            ..HttpPolicy::default()
        },
    )
    .await;
    let fetch = |path: &str| {
        let request = server.client.get(format!("{}{path}", server.http));
        async move {
            let response = request.send().await.expect("interface request");
            let status = response.status();
            let headers = response.headers().clone();
            let body = response.bytes().await.expect("body");
            (status, headers, body)
        }
    };
    for (path, content_type, cache) in [
        (
            "/manifest.webmanifest",
            "application/manifest+json",
            "no-cache",
        ),
        ("/sw.js", "text/javascript; charset=utf-8", "no-cache"),
        ("/favicon.ico", "image/x-icon", "public, max-age=86400"),
    ] {
        let (status, headers, body) = fetch(path).await;
        assert_eq!(status, StatusCode::OK, "{path}");
        assert_eq!(headers[CONTENT_TYPE], content_type, "{path}");
        assert_eq!(headers[CACHE_CONTROL], cache, "{path}");
        assert_eq!(
            headers[CONTENT_SECURITY_POLICY], UI_CONTENT_POLICY,
            "{path}"
        );
        assert_eq!(headers["x-content-type-options"], "nosniff", "{path}");
        assert!(!body.is_empty(), "{path}");
    }
    assert!(UI_CONTENT_POLICY.contains("manifest-src 'self'"));
    assert!(UI_CONTENT_POLICY.contains("worker-src 'self'"));
    let (status, headers, _) = fetch("/favicon.svg").await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a missing icon is not the page"
    );
    assert_eq!(headers[CONTENT_SECURITY_POLICY], UI_CONTENT_POLICY);
    let (status, headers, _) = fetch("/icons/icon-192.png").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[CONTENT_TYPE], "image/png");
    let (status, headers, body) = fetch("/").await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[CONTENT_TYPE]
        .to_str()
        .expect("type")
        .starts_with("text/html"));
    assert!(String::from_utf8_lossy(&body).contains("rcord-api"));
    server.cleanup().await;
    let _ = std::fs::remove_dir_all(&interface);
}

#[tokio::test]
async fn the_plugin_sandbox_is_served_with_its_own_closed_policy_beside_the_interface() {
    let interface = scratch("sandbox");
    std::fs::create_dir_all(&interface).expect("interface directory");
    std::fs::write(
        interface.join("index.html"),
        "<!doctype html><html><head></head><body></body></html>",
    )
    .expect("index");
    for ui_dir in [None, Some(interface.clone())] {
        let served = ui_dir.is_some();
        let server = spawn_server(
            "sandbox",
            "",
            HttpPolicy {
                ui_dir,
                ..HttpPolicy::default()
            },
        )
        .await;
        let response = server
            .client
            .get(format!("{}{SANDBOX_ROUTE}", server.http))
            .send()
            .await
            .expect("sandbox request");
        assert_eq!(response.status(), StatusCode::OK, "{served}");
        let headers = response.headers().clone();
        assert_eq!(
            headers[CONTENT_SECURITY_POLICY],
            sandbox_policy(SANDBOX_WEB_ANCESTORS).as_str()
        );
        assert_eq!(headers.get_all(CONTENT_SECURITY_POLICY).iter().count(), 1);
        assert_eq!(headers["x-frame-options"], "SAMEORIGIN");
        assert_eq!(headers["permissions-policy"], SANDBOX_PERMISSIONS_POLICY);
        assert_eq!(headers[CONTENT_TYPE], "text/html; charset=utf-8");
        assert_eq!(headers[CACHE_CONTROL], "no-cache");
        assert_eq!(headers["x-content-type-options"], "nosniff");
        assert!(headers.get("set-cookie").is_none());
        let body = response.text().await.expect("sandbox body");
        assert_eq!(body, sandbox_document());
        let refused = server
            .client
            .post(format!("{}{SANDBOX_ROUTE}", server.http))
            .send()
            .await
            .expect("sandbox post");
        assert_eq!(refused.status(), StatusCode::METHOD_NOT_ALLOWED);
        let nested = server
            .client
            .get(format!("{}{SANDBOX_ROUTE}/other", server.http))
            .send()
            .await
            .expect("nested request");
        assert_ne!(
            nested
                .headers()
                .get(CONTENT_SECURITY_POLICY)
                .map(|value| value.as_bytes()),
            Some(sandbox_policy(SANDBOX_WEB_ANCESTORS).as_bytes())
        );
        if served {
            let page = server
                .client
                .get(format!("{}/", server.http))
                .send()
                .await
                .expect("interface request");
            assert_eq!(page.headers()[CONTENT_SECURITY_POLICY], UI_CONTENT_POLICY);
            assert!(
                UI_CONTENT_POLICY.contains("frame-src https://www.youtube-nocookie.com 'self';")
            );
            assert_eq!(page.headers()["x-frame-options"], "DENY");
        }
        server.cleanup().await;
    }
    let _ = std::fs::remove_dir_all(&interface);
}

#[tokio::test]
async fn the_retention_purge_removes_expired_messages_from_connected_clients() {
    let server = spawn_server("retention", SEALING_SECRET, HttpPolicy::default()).await;
    let alice = server.register("alice_j9").await;
    let bob = server.register("bob_j9").await;
    let carol = server.register("carol_j9").await;
    server.promote("alice_j9", &alice).await;
    let (status, guild) = server
        .post("/guilds", &alice, json!({ "name": "Archives" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{guild}");
    let guild_id = guild["id"].snowflake().expect("guild id");
    let (status, invite) = server
        .post(&format!("/guilds/{guild_id}/invites"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{invite}");
    let code = invite["code"].as_str().expect("invite code");
    let (status, _) = server
        .post(&format!("/invites/{code}"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, channels) = server
        .get(&format!("/guilds/{guild_id}/channels"), &alice)
        .await;
    let channel_id = channels
        .as_array()
        .expect("channels")
        .iter()
        .find(|channel| channel["kind"] == "text")
        .and_then(|channel| channel["id"].snowflake())
        .expect("text channel");
    let mut said = Vec::new();
    for content in ["vieux un", "vieux deux", "récent"] {
        let (status, message) = server
            .post(
                &format!("/channels/{channel_id}/messages"),
                &alice,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{message}");
        said.push(message["id"].snowflake().expect("message id"));
    }
    let (status, direct) = server
        .post("/dms", &alice, json!({ "recipient_ids": [bob.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{direct}");
    let dm_id = direct["id"].snowflake().expect("dm id");
    let (status, private) = server
        .post(
            &format!("/dms/{dm_id}/messages"),
            &alice,
            json!({ "content": "vieux secret" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{private}");
    let private_id = private["id"].snowflake().expect("dm message id");
    let pool = &server.state.db.pool;
    sqlx::query("UPDATE messages SET created_at = ? WHERE id IN (?, ?)")
        .bind(LONG_AGO)
        .bind(said[0].as_u64() as i64)
        .bind(said[1].as_u64() as i64)
        .execute(pool)
        .await
        .expect("aged messages");
    sqlx::query("UPDATE dm_messages SET created_at = ? WHERE id = ?")
        .bind(LONG_AGO)
        .bind(private_id.as_u64() as i64)
        .execute(pool)
        .await
        .expect("aged direct message");
    let (status, settings) = server
        .send(
            Method::PATCH,
            "/admin/settings",
            Some(&alice.token),
            Some(json!({ "message_retention_days": 30 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");

    let mut bob_socket = connect_as(&server, &bob).await;
    let mut carol_socket = connect_as(&server, &carol).await;
    let (status, report) = server.post("/admin/purge", &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{report}");
    assert_eq!(report["expired_messages"], 3);

    let mut channel_event = None;
    let mut dm_event = None;
    while channel_event.is_none() || dm_event.is_none() {
        let event = next_dispatch(&mut bob_socket, "MESSAGE_DELETE_BULK").await;
        if event.get("dm_id").is_some() {
            dm_event = Some(event);
        } else {
            channel_event = Some(event);
        }
    }
    let channel_event = channel_event.expect("channel event");
    assert_eq!(channel_event["channel_id"].snowflake(), Some(channel_id));
    assert_eq!(channel_event["guild_id"].snowflake(), Some(guild_id));
    let mut removed: Vec<Snowflake> = channel_event["ids"]
        .as_array()
        .expect("ids")
        .iter()
        .filter_map(|id| id.snowflake())
        .collect();
    removed.sort();
    assert_eq!(removed, [said[0], said[1]]);
    let dm_event = dm_event.expect("dm event");
    assert_eq!(dm_event["dm_id"].snowflake(), Some(dm_id));
    assert_eq!(dm_event["ids"], json!([private_id.to_string()]));
    never_dispatched(&mut carol_socket, "MESSAGE_DELETE_BULK").await;

    let (_, history) = server
        .get(&format!("/channels/{channel_id}/messages?limit=50"), &bob)
        .await;
    let left: Vec<Snowflake> = history
        .as_array()
        .expect("history")
        .iter()
        .filter_map(|message| message["id"].snowflake())
        .collect();
    assert_eq!(left, [said[2]]);
    let (status, report) = server.post("/admin/purge", &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(report["expired_messages"], 0);
    never_dispatched(&mut bob_socket, "MESSAGE_DELETE_BULK").await;
    server.cleanup().await;
}
