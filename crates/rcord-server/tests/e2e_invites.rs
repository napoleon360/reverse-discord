use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator, UserId};
use rcord_server::app::UI_CONTENT_POLICY;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::gateway::presence;
use rcord_server::middleware::client_ip::{ProxySecret, PROXY_SECRET_HEADER};
use rcord_server::middleware::rate_limit::INVITE_TIER;
use rcord_server::state::AppState;
use reqwest::header::{
    HeaderMap, CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, RETRY_AFTER,
};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const SETTLE_ATTEMPTS: usize = 50;
const SETTLE_STEP: Duration = Duration::from_millis(100);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j17 correct horse battery";
const PROXY_SECRET: &str = "j17-e2e-invites-proxy-secret-0123456789abcd";
const PAGE: &str =
    "<!doctype html><html><head><title>rcord</title></head><body><div id=\"app\"></div></body></html>";
const PREVIEW_KEYS: [&str; 11] = [
    "code",
    "expires_at",
    "guild_banner_url",
    "guild_icon_url",
    "guild_id",
    "guild_name",
    "inviter_name",
    "max_uses",
    "member_count",
    "online_count",
    "uses",
];

static NEXT_WORKER: AtomicU8 = AtomicU8::new(100);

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

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j17-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path) -> Config {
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

fn interface(label: &str) -> PathBuf {
    let directory = scratch(label);
    std::fs::create_dir_all(&directory).expect("interface directory");
    std::fs::write(directory.join("index.html"), PAGE).expect("index");
    directory
}

async fn spawn_server(label: &str, ui_dir: Option<PathBuf>) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    let mut policy = HttpPolicy {
        ui_dir,
        ..HttpPolicy::default()
    };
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

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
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

    async fn preview(&self, code: &str) -> (StatusCode, Value) {
        self.send(Method::GET, &format!("/invites/{code}"), None, None)
            .await
    }

    async fn page(&self, path: &str) -> (StatusCode, HeaderMap, String) {
        let response = self
            .client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("page request");
        let status = response.status();
        let headers = response.headers().clone();
        (status, headers, response.text().await.expect("page body"))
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
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn guild(&self, owner: &Account, name: &str) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        id_of(&guild["id"])
    }

    async fn invite(&self, guild_id: Snowflake, inviter: &Account, options: Value) -> String {
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), inviter, options)
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        invite["code"].as_str().expect("invite code").to_string()
    }

    async fn accept(&self, code: &str, account: &Account) -> (StatusCode, Value) {
        self.post(&format!("/invites/{code}"), account, json!({}))
            .await
    }

    async fn expire(&self, code: &str) {
        let expired = sqlx::query(
            "UPDATE invites SET expires_at = datetime('now', '-1 minute') WHERE code = ?",
        )
        .bind(code)
        .execute(&self.state.db.pool)
        .await
        .expect("expiry");
        assert_eq!(expired.rows_affected(), 1, "{code}");
    }

    async fn uses_of(&self, code: &str) -> i64 {
        let (uses,) = sqlx::query_as::<_, (i64,)>("SELECT uses FROM invites WHERE code = ?")
            .bind(code)
            .fetch_one(&self.state.db.pool)
            .await
            .expect("invite uses");
        uses
    }

    async fn online_count(&self, code: &str, members: &[&Account], expected: usize) -> Value {
        let ids: Vec<UserId> = members
            .iter()
            .map(|account| UserId::from_u64(account.id.as_u64()))
            .collect();
        for _ in 0..SETTLE_ATTEMPTS {
            if presence::online_count(&ids) == expected {
                break;
            }
            tokio::time::sleep(SETTLE_STEP).await;
        }
        let (status, preview) = self.preview(code).await;
        assert_eq!(status, StatusCode::OK, "{preview}");
        assert_eq!(preview["online_count"], expected, "{preview}");
        preview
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
async fn the_public_preview_describes_a_usable_invite_and_counts_members() {
    let server = spawn_server("preview", None).await;
    let alice = server.register("alice_j17").await;
    let bob = server.register("bob_j17").await;
    let (status, profile) = server
        .send(
            Method::PATCH,
            "/users/me",
            Some(&alice.token),
            Some(json!({ "display_name": "Alice L." })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    let guild_id = server.guild(&alice, "Les amis du Pi").await;
    let code = server
        .invite(guild_id, &alice, json!({ "max_uses": 5, "ttl_secs": 3600 }))
        .await;

    let (status, preview) = server.preview(&code).await;
    assert_eq!(status, StatusCode::OK, "{preview}");
    let mut keys: Vec<&str> = preview
        .as_object()
        .expect("preview object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, PREVIEW_KEYS);
    assert_eq!(preview["code"], code.as_str());
    assert_eq!(preview["guild_id"], guild_id.to_string());
    assert_eq!(preview["guild_name"], "Les amis du Pi");
    assert_eq!(preview["guild_icon_url"], Value::Null);
    assert_eq!(preview["guild_banner_url"], Value::Null);
    assert_eq!(preview["member_count"], 1);
    assert_eq!(preview["online_count"], 0);
    assert_eq!(preview["inviter_name"], "Alice L.");
    assert_eq!(preview["max_uses"], 5);
    assert_eq!(preview["uses"], 0);
    let expires_at = preview["expires_at"].as_i64().expect("expiry");
    assert!((expires_at - unix_now() - 3600).abs() <= 5, "{expires_at}");

    let (status, signed) = server.get(&format!("/invites/{code}"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{signed}");
    assert_eq!(signed, preview);

    let (status, accepted) = server.accept(&code, &bob).await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    let members = [&alice, &bob];
    let alice_socket = connect_as(&server, &alice).await;
    let counted = server.online_count(&code, &members, 1).await;
    assert_eq!(counted["member_count"], 2);
    assert_eq!(counted["uses"], 1);

    let bob_socket = connect_as(&server, &bob).await;
    server.online_count(&code, &members, 2).await;
    drop(bob_socket);
    let after = server.online_count(&code, &members, 1).await;
    assert_eq!(after["member_count"], 2);
    drop(alice_socket);
    server.online_count(&code, &members, 0).await;

    let open = server.invite(guild_id, &bob, json!({})).await;
    let (status, unlimited) = server.preview(&open).await;
    assert_eq!(status, StatusCode::OK, "{unlimited}");
    assert_eq!(unlimited["inviter_name"], "bob_j17");
    assert_eq!(unlimited["expires_at"], Value::Null);
    assert_eq!(unlimited["max_uses"], Value::Null);
    server.cleanup().await;
}

#[tokio::test]
async fn expired_exhausted_revoked_and_unknown_invites_have_no_preview() {
    let server = spawn_server("unusable", None).await;
    let alice = server.register("alice_j17").await;
    let bob = server.register("bob_j17").await;
    let guild_id = server.guild(&alice, "Archives").await;

    let expiring = server
        .invite(guild_id, &alice, json!({ "ttl_secs": 3600 }))
        .await;
    assert_eq!(server.preview(&expiring).await.0, StatusCode::OK);
    server.expire(&expiring).await;
    let (status, body) = server.preview(&expiring).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let single = server
        .invite(guild_id, &alice, json!({ "max_uses": 1 }))
        .await;
    assert_eq!(server.preview(&single).await.0, StatusCode::OK);
    let (status, accepted) = server.accept(&single, &bob).await;
    assert_eq!(status, StatusCode::OK, "{accepted}");
    let (status, body) = server.preview(&single).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");

    let revoked = server.invite(guild_id, &alice, json!({})).await;
    assert_eq!(server.preview(&revoked).await.0, StatusCode::OK);
    let (status, _) = server
        .send(
            Method::DELETE,
            &format!("/guilds/{guild_id}/invites/{revoked}"),
            Some(&alice.token),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(server.preview(&revoked).await.0, StatusCode::NOT_FOUND);

    for code in [
        "0123456789abcdef",
        "inconnu",
        "a%20b",
        "%C3%A9t%C3%A9",
        "a.b",
    ] {
        let (status, body) = server.preview(code).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{code}: {body}");
    }
    let oversized = "a".repeat(65);
    assert_eq!(
        server.preview(&oversized).await.0,
        StatusCode::NOT_FOUND,
        "oversized code"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn accepting_an_invite_is_idempotent_and_returns_the_guild() {
    let server = spawn_server("idempotent", None).await;
    let alice = server.register("alice_j17").await;
    let bob = server.register("bob_j17").await;
    let carol = server.register("carol_j17").await;
    let dave = server.register("dave_j17").await;
    let guild_id = server.guild(&alice, "Idempotence").await;
    let open = server.invite(guild_id, &alice, json!({})).await;
    let mut alice_socket = connect_as(&server, &alice).await;

    let (status, first) = server.accept(&open, &bob).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    assert_eq!(first["code"], open.as_str());
    assert_eq!(first["guild_id"], guild_id.to_string());
    assert_eq!(first["joined"], true);
    assert_eq!(first["guild"]["id"], guild_id.to_string());
    assert_eq!(first["guild"]["name"], "Idempotence");
    assert_eq!(first["guild"]["owner_id"], alice.id.to_string());
    let arrival = next_dispatch(&mut alice_socket, "GUILD_MEMBER_ADD").await;
    assert_eq!(arrival["user"]["id"], bob.id.to_string());
    assert_eq!(server.uses_of(&open).await, 1);

    let (status, second) = server.accept(&open, &bob).await;
    assert_eq!(status, StatusCode::OK, "{second}");
    assert_eq!(second["joined"], false);
    assert_eq!(second["guild"], first["guild"]);
    assert_eq!(second["guild_id"], first["guild_id"]);
    let (status, alias) = server
        .post(&format!("/invites/{open}/accept"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{alias}");
    assert_eq!(alias["joined"], false);
    let (status, owner) = server.accept(&open, &alice).await;
    assert_eq!(status, StatusCode::OK, "{owner}");
    assert_eq!(owner["joined"], false);
    never_dispatched(&mut alice_socket, "GUILD_MEMBER_ADD").await;
    assert_eq!(server.uses_of(&open).await, 1);
    let (status, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{members}");
    assert_eq!(members.as_array().expect("members").len(), 2);

    let single = server
        .invite(guild_id, &alice, json!({ "max_uses": 1 }))
        .await;
    let (status, joined) = server.accept(&single, &carol).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["joined"], true);
    let (status, again) = server.accept(&single, &carol).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "an exhausted invite still answers its member: {again}"
    );
    assert_eq!(again["joined"], false);
    assert_eq!(again["guild"]["id"], guild_id.to_string());
    assert_eq!(server.uses_of(&single).await, 1);
    let (status, refused) = server.accept(&single, &dave).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");

    let expiring = server
        .invite(guild_id, &alice, json!({ "ttl_secs": 3600 }))
        .await;
    server.expire(&expiring).await;
    let (status, member) = server.accept(&expiring, &bob).await;
    assert_eq!(status, StatusCode::OK, "{member}");
    assert_eq!(member["joined"], false);
    let (status, outsider) = server.accept(&expiring, &dave).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{outsider}");
    assert_eq!(server.uses_of(&expiring).await, 0);

    let (status, unknown) = server.accept("0123456789abcdef", &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");
    let (status, malformed) = server.accept("a%20b", &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{malformed}");
    let (status, anonymous) = server
        .send(
            Method::POST,
            &format!("/invites/{open}"),
            None,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "{anonymous}");

    let (status, ban) = server
        .send(
            Method::PUT,
            &format!("/guilds/{guild_id}/bans/{}", dave.id),
            Some(&alice.token),
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{ban}");
    let (status, banned) = server.accept(&open, &dave).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{banned}");
    assert_eq!(server.uses_of(&open).await, 1);
    server.cleanup().await;
}

#[tokio::test]
async fn the_invitation_page_is_the_interface_with_open_graph_tags() {
    let directory = interface("page-ui");
    let server = spawn_server("page", Some(directory.clone())).await;
    let alice = server.register("alice_j17").await;
    let guild_id = server.guild(&alice, "Les <amis> & \"co\"").await;
    let code = server.invite(guild_id, &alice, json!({})).await;

    let (status, headers, body) = server.page(&format!("/invite/{code}")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(headers[CONTENT_TYPE]
        .to_str()
        .expect("type")
        .starts_with("text/html"));
    assert_eq!(headers[CONTENT_SECURITY_POLICY], UI_CONTENT_POLICY);
    assert_eq!(headers[CACHE_CONTROL], "no-cache");
    assert_eq!(headers["x-content-type-options"], "nosniff");
    assert!(body.contains("<meta name=\"rcord-api\" content=\"same-origin\" />"));
    assert!(body.contains("<div id=\"app\"></div>"));
    assert!(body.contains(
        "<meta property=\"og:title\" content=\"Rejoindre Les &lt;amis&gt; &amp; &quot;co&quot; sur rcord\" />"
    ));
    assert!(body.contains("<meta property=\"og:description\" content=\"1 membre · 0 en ligne\" />"));
    assert!(!body.contains("<amis>"));
    let head_end = body.find("</head>").expect("head");
    assert!(body.find("og:title").expect("tag") < head_end);

    let (status, headers, unknown) = server.page("/invite/0123456789abcdef").await;
    assert_eq!(status, StatusCode::OK, "{unknown}");
    assert_eq!(headers[CONTENT_SECURITY_POLICY], UI_CONTENT_POLICY);
    assert!(unknown.contains("<meta property=\"og:title\" content=\"Invitation rcord\" />"));
    assert!(unknown.contains("<div id=\"app\"></div>"));
    assert!(!unknown.contains("Rejoindre"));

    server.expire(&code).await;
    let (status, _, expired) = server.page(&format!("/invite/{code}")).await;
    assert_eq!(status, StatusCode::OK);
    assert!(expired.contains("content=\"Invitation rcord\""));
    assert!(!expired.contains("amis"));

    for path in [
        format!("/invite/{code}/"),
        "/invite/a/b".to_string(),
        "/invite/".to_string(),
        "/invite".to_string(),
    ] {
        let (status, headers, fallback) = server.page(&path).await;
        assert_eq!(status, StatusCode::OK, "{path}: {fallback}");
        assert_eq!(
            headers[CONTENT_SECURITY_POLICY], UI_CONTENT_POLICY,
            "{path}"
        );
        assert!(fallback.contains("rcord-api"), "{path}");
        assert!(fallback.contains("<div id=\"app\"></div>"), "{path}");
        assert!(!fallback.contains("og:title"), "{path}");
    }
    let (status, _, _) = server.page("/api/v1/unknown").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    server.cleanup().await;
    let _ = std::fs::remove_dir_all(&directory);

    let bare = spawn_server("page-bare", None).await;
    let (status, _, _) = bare.page("/invite/0123456789abcdef").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    bare.cleanup().await;
}

#[tokio::test]
async fn invite_lookups_are_rate_limited_by_address() {
    let directory = interface("limit-ui");
    let server = spawn_server("limit", Some(directory.clone())).await;
    let alice = server.register("alice_j17").await;
    let guild_id = server.guild(&alice, "Limites").await;
    let code = server.invite(guild_id, &alice, json!({})).await;

    let burst = INVITE_TIER.burst as usize;
    for attempt in 0..burst {
        let guess = format!("{attempt:016x}");
        let (status, body) = server.preview(&guess).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "attempt {attempt}: {body}");
    }
    let response = server
        .client
        .get(server.url(&format!("/invites/{code}")))
        .send()
        .await
        .expect("limited request");
    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
    let retry_after: u64 = response.headers()[RETRY_AFTER]
        .to_str()
        .expect("retry-after")
        .parse()
        .expect("seconds");
    assert!(retry_after >= 1, "{retry_after}");
    let (status, headers, limited) = server.page(&format!("/invite/{code}")).await;
    assert_eq!(status, StatusCode::OK, "the page is still the interface");
    assert_eq!(headers[CONTENT_SECURITY_POLICY], UI_CONTENT_POLICY);
    assert!(limited.contains("rcord-api"));
    assert!(limited.contains("<div id=\"app\"></div>"));
    assert!(
        !limited.contains("og:title") && !limited.contains("Limites"),
        "an exhausted bucket serves the page without looking the invite up"
    );
    let (status, _, _) = server.page("/").await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the interface itself is not limited"
    );
    let (status, instance) = server.send(Method::GET, "/instance", None, None).await;
    assert_eq!(status, StatusCode::OK, "{instance}");

    let elsewhere = server
        .client
        .get(server.url(&format!("/invites/{code}")))
        .header("x-forwarded-for", "203.0.113.9")
        .header("x-forwarded-proto", "https")
        .header(PROXY_SECRET_HEADER, PROXY_SECRET)
        .send()
        .await
        .expect("forwarded request");
    assert_eq!(
        elsewhere.status(),
        StatusCode::OK,
        "another address has its own bucket"
    );
    let preview: Value = elsewhere.json().await.expect("preview");
    assert_eq!(preview["guild_name"], "Limites");
    let described = server
        .client
        .get(format!("{}/invite/{code}", server.http))
        .header("x-forwarded-for", "203.0.113.9")
        .header("x-forwarded-proto", "https")
        .header(PROXY_SECRET_HEADER, PROXY_SECRET)
        .send()
        .await
        .expect("forwarded page")
        .text()
        .await
        .expect("page body");
    assert!(described.contains("content=\"Rejoindre Limites sur rcord\""));
    server.cleanup().await;
    let _ = std::fs::remove_dir_all(&directory);
}
