use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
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
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_PRESENCE: u64 = 3;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j26 correct horse battery";
const SECRET: &str = "0123456789abcdef0123456789abcdef";

static NEXT_WORKER: AtomicU8 = AtomicU8::new(110);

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
    username: String,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j26-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_millis() as i64)
        .unwrap_or_default()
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
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: rcord_server::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: rcord_server::config::DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(label: &str) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy::default());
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

    async fn call(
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

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, Some(&account.token), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, path, Some(&account.token), Some(body))
            .await
    }

    async fn status(&self, account: &Account, body: Value) -> (StatusCode, Value) {
        self.put("/users/@me/status", account, body).await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .call(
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
            username: username.to_string(),
        }
    }

    async fn second_login(&self, account: &Account) -> Account {
        let (status, body) = self
            .call(
                Method::POST,
                "/auth/login",
                None,
                Some(json!({ "username": account.username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "login {}: {body}", account.username);
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: account.id,
            username: account.username.clone(),
        }
    }

    async fn guild_with(&self, owner: &Account, members: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": "HQ" })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = id_of(&guild["id"]);
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        guild_id
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        let (status, asked) = self
            .post("/friends", left, json!({ "username": right.username }))
            .await;
        assert_eq!(status, StatusCode::OK, "{asked}");
        let (status, accepted) = self
            .put(&format!("/friends/{}", left.id), right, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{accepted}");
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

async fn presence_of(socket: &mut Socket, user: &Account) -> Value {
    loop {
        let update = next_dispatch(socket, "PRESENCE_UPDATE").await;
        if id_of(&update["user_id"]) == user.id {
            return update;
        }
    }
}

async fn presence_until(
    socket: &mut Socket,
    user: &Account,
    wanted: impl Fn(&Value) -> bool,
) -> Value {
    loop {
        let update = presence_of(socket, user).await;
        if wanted(&update) {
            return update;
        }
    }
}

async fn no_presence_of(socket: &mut Socket, user: &Account) {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        match tokio::time::timeout_at(deadline, socket.next()).await {
            Err(_) => return,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                let about_user = frame["t"] == "PRESENCE_UPDATE"
                    && frame["d"]["user_id"] == json!(user.id.to_string());
                assert!(!about_user, "unexpected presence: {frame}");
            }
            Ok(Some(Ok(_))) => {}
            Ok(other) => panic!("gateway closed while waiting: {other:?}"),
        }
    }
}

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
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
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

async fn send_presence(socket: &mut Socket, data: Value) {
    let frame = json!({ "op": OP_PRESENCE, "d": data });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("presence frame");
}

fn ready_presence<'a>(ready: &'a Value, user: &Account) -> Option<&'a Value> {
    ready["presences"]
        .as_array()
        .expect("presences")
        .iter()
        .find(|entry| id_of(&entry["user_id"]) == user.id)
}

fn names(update: &Value) -> Vec<String> {
    update["activities"]
        .as_array()
        .map(|list| {
            list.iter()
                .map(|activity| activity["name"].as_str().unwrap_or_default().to_string())
                .collect()
        })
        .unwrap_or_default()
}

fn game(name: &str) -> Value {
    json!({
        "kind": "playing",
        "name": name,
        "started_at": now_ms() - 60_000,
        "app_icon_hint": "game"
    })
}

fn track() -> Value {
    let started = now_ms() - 30_000;
    json!({
        "kind": "listening",
        "name": "Spotify",
        "details": "Song 2",
        "state": "Blur",
        "started_at": started,
        "ends_at": started + 122_000,
        "app_icon_hint": "spotify"
    })
}

#[tokio::test]
async fn custom_status_reaches_members_friends_profiles_and_expires() {
    let server = spawn_server("custom").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    server.guild_with(&alice, &[&bob]).await;
    server.befriend(&alice, &carol).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;
    let (mut alice_ws, alice_ready) = connect_as(&server, &alice).await;
    assert!(alice_ready["user"].get("custom_status").is_none());
    presence_of(&mut bob_ws, &alice).await;
    presence_of(&mut carol_ws, &alice).await;

    let expires_at = now_secs() + 1_800;
    let (status, own) = server
        .status(
            &alice,
            json!({ "custom_status": { "text": "  En raid  ", "emoji": "🎮", "expires_at": expires_at } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(own["status"], "online");
    assert_eq!(own["custom_status"]["text"], "En raid");
    assert_eq!(own["custom_status"]["emoji"], "🎮");
    assert_eq!(own["custom_status"]["expires_at"], expires_at);
    assert_eq!(own["activities"], json!([]));

    let profile_update = next_dispatch(&mut bob_ws, "USER_UPDATE").await;
    assert_eq!(profile_update["custom_status"], "En raid");
    let seen = presence_of(&mut bob_ws, &alice).await;
    assert_eq!(seen["custom_status"]["text"], "En raid");
    assert_eq!(seen["status"], "online");
    assert!(seen["guild_id"].is_string());
    let friend_seen = presence_of(&mut carol_ws, &alice).await;
    assert_eq!(friend_seen["custom_status"]["emoji"], "🎮");
    assert!(friend_seen["guild_id"].is_null());
    let own_seen = presence_until(&mut alice_ws, &alice, |update| {
        update.get("custom_status").is_some()
    })
    .await;
    assert_eq!(own_seen["custom_status"]["text"], "En raid");
    assert!(own_seen["guild_id"].is_string());
    let owner_view =
        presence_until(&mut alice_ws, &alice, |update| update["guild_id"].is_null()).await;
    assert_eq!(owner_view["custom_status"]["emoji"], "🎮");

    let (status, profile) = server
        .get(&format!("/users/{}/profile", alice.id), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    assert_eq!(profile["custom_status"], "En raid");
    assert_eq!(profile["presence"]["status"], "online");
    assert_eq!(profile["presence"]["custom_status"]["text"], "En raid");
    let (status, plain) = server.get(&format!("/users/{}", alice.id), &carol).await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    assert_eq!(plain["presence"]["custom_status"]["emoji"], "🎮");
    let (status, _) = server
        .get(&format!("/users/{}/profile", alice.id), &dave)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (mut bob_again, bob_ready) = connect_as(&server, &bob).await;
    let listed = ready_presence(&bob_ready, &alice).expect("alice in READY");
    assert_eq!(listed["custom_status"]["text"], "En raid");
    let (_, carol_ready) = connect_as(&server, &carol).await;
    let befriended = ready_presence(&carol_ready, &alice).expect("friend in READY");
    assert!(befriended["guild_id"].is_null());
    assert_eq!(befriended["custom_status"]["text"], "En raid");
    let (mut alice_again, alice_ready) = connect_as(&server, &alice).await;
    assert_eq!(alice_ready["user"]["custom_status"]["text"], "En raid");

    for (body, label) in [
        (
            json!({ "custom_status": { "text": "a".repeat(129) } }),
            "long text",
        ),
        (
            json!({ "custom_status": { "emoji": "🎮 🎧" } }),
            "spaced emoji",
        ),
        (
            json!({ "custom_status": { "emoji": "x".repeat(33) } }),
            "wide emoji",
        ),
        (
            json!({ "custom_status": { "text": "Pause", "expires_at": now_secs() - 5 } }),
            "past expiry",
        ),
        (
            json!({ "custom_status": { "text": "Pause", "expires_at": now_secs() + 8 * 86_400 } }),
            "far expiry",
        ),
        (json!({}), "empty"),
        (json!({ "status": "invisible" }), "unknown status"),
    ] {
        let (status, body) = server.status(&alice, body).await;
        assert!(
            status == StatusCode::BAD_REQUEST || status == StatusCode::UNPROCESSABLE_ENTITY,
            "{label}: {status} {body}"
        );
    }

    sqlx::query("UPDATE users SET custom_status_expires_at = ? WHERE id = ?")
        .bind(now_secs() - 1)
        .bind(alice.id.as_u64() as i64)
        .execute(&server.state.db.pool)
        .await
        .expect("back-dated status");
    let expired = rcord_server::timers::expire_custom_statuses(&server.state, now_secs())
        .await
        .expect("sweep");
    assert_eq!(expired, 1);
    let cleared = presence_of(&mut bob_again, &alice).await;
    assert!(cleared.get("custom_status").is_none(), "{cleared}");
    assert_eq!(cleared["status"], "online");
    let (_, profile) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert!(profile["custom_status"].is_null());
    assert!(profile["presence"]["custom_status"].is_null());
    let own_cleared = presence_of(&mut alice_again, &alice).await;
    assert!(own_cleared.get("custom_status").is_none());

    let (status, patched) = server
        .call(
            Method::PATCH,
            "/users/me",
            Some(&alice.token),
            Some(json!({ "custom_status": "Au travail" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{patched}");
    let via_profile = presence_of(&mut bob_again, &alice).await;
    assert_eq!(via_profile["custom_status"]["text"], "Au travail");
    assert!(via_profile["custom_status"]["expires_at"].is_null());

    let (status, cleared) = server
        .status(&alice, json!({ "custom_status": null }))
        .await;
    assert_eq!(status, StatusCode::OK, "{cleared}");
    assert!(cleared["custom_status"].is_null());
    let gone = presence_of(&mut bob_again, &alice).await;
    assert!(gone.get("custom_status").is_none());

    let mut limited = false;
    for round in 0..12 {
        let (status, _) = server
            .status(
                &alice,
                json!({ "custom_status": { "text": format!("essai {round}") } }),
            )
            .await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            limited = true;
            break;
        }
        assert_eq!(status, StatusCode::OK);
    }
    assert!(limited, "custom status updates are rate limited");
    server.cleanup().await;
}

#[tokio::test]
async fn activities_follow_their_session_audience_and_invisibility() {
    let server = spawn_server("activity").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    server.guild_with(&alice, &[&bob]).await;
    server.befriend(&alice, &carol).await;
    let alice_web = server.second_login(&alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let (mut carol_ws, _) = connect_as(&server, &carol).await;
    let (mut desktop, _) = connect_as(&server, &alice).await;
    presence_of(&mut bob_ws, &alice).await;
    presence_of(&mut carol_ws, &alice).await;

    send_presence(&mut desktop, json!({ "activities": [game("Elden Ring")] })).await;
    let member_view = presence_of(&mut bob_ws, &alice).await;
    assert_eq!(member_view["status"], "online");
    assert!(member_view.get("activities").is_none(), "{member_view}");
    let friend_view = presence_of(&mut carol_ws, &alice).await;
    assert_eq!(names(&friend_view), ["Elden Ring"]);
    assert_eq!(friend_view["activities"][0]["kind"], "playing");
    assert_eq!(friend_view["activities"][0]["app_icon_hint"], "game");

    send_presence(
        &mut desktop,
        json!({ "activities": [game("Elden Ring"), track()], "activities_in_guilds": true }),
    )
    .await;
    let shared = presence_of(&mut bob_ws, &alice).await;
    assert_eq!(names(&shared), ["Elden Ring", "Spotify"]);
    assert_eq!(shared["activities"][1]["details"], "Song 2");
    assert_eq!(shared["activities"][1]["state"], "Blur");
    let span = shared["activities"][1]["ends_at"]
        .as_i64()
        .expect("ends_at")
        - shared["activities"][1]["started_at"]
            .as_i64()
            .expect("started_at");
    assert_eq!(span, 122_000);
    presence_of(&mut carol_ws, &alice).await;

    send_presence(
        &mut desktop,
        json!({ "activities": [game("Hades"), game("Celeste"), track()], "activities_in_guilds": true }),
    )
    .await;
    send_presence(
        &mut desktop,
        json!({ "activities": [{ "kind": "playing", "name": "Hades", "app_icon_hint": "https://evil.example/i.png" }] }),
    )
    .await;
    no_presence_of(&mut bob_ws, &alice).await;
    let (_, profile) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert_eq!(names(&profile["presence"]), ["Elden Ring", "Spotify"]);

    let (status, refused) = server
        .status(&alice_web, json!({ "activities": [game("Hades")] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let (mut web, _) = connect_as(&server, &alice_web).await;
    let (status, own) = server
        .status(
            &alice_web,
            json!({ "activities": [game("Hades")], "activities_in_guilds": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{own}");
    assert_eq!(names(&own), ["Elden Ring", "Spotify", "Hades"]);
    assert_eq!(
        names(&presence_of(&mut bob_ws, &alice).await),
        ["Elden Ring", "Spotify", "Hades"]
    );
    presence_of(&mut carol_ws, &alice).await;

    send_presence(&mut desktop, json!({ "status": "offline" })).await;
    let hidden = presence_of(&mut bob_ws, &alice).await;
    assert_eq!(hidden["status"], "offline");
    assert!(hidden.get("activities").is_none(), "{hidden}");
    assert!(hidden.get("custom_status").is_none(), "{hidden}");
    let hidden_friend = presence_of(&mut carol_ws, &alice).await;
    assert_eq!(hidden_friend["status"], "offline");
    assert!(hidden_friend.get("activities").is_none());
    send_presence(&mut desktop, json!({ "activities": [game("Elden Ring")] })).await;
    no_presence_of(&mut bob_ws, &alice).await;
    let (_, profile) = server.get(&format!("/users/{}", alice.id), &carol).await;
    assert!(profile.get("presence").is_none(), "{profile}");
    let (_, own_profile) = server.get(&format!("/users/{}", alice.id), &alice).await;
    assert_eq!(own_profile["presence"]["status"], "offline");
    assert_eq!(own_profile["presence"]["activities"], json!([]));
    let (_, carol_ready) = connect_as(&server, &carol).await;
    assert!(ready_presence(&carol_ready, &alice).is_none());

    send_presence(&mut desktop, json!({ "status": "online" })).await;
    let back = presence_of(&mut bob_ws, &alice).await;
    assert_eq!(back["status"], "online");
    assert!(back.get("activities").is_none(), "{back}");
    presence_of(&mut carol_ws, &alice).await;

    send_presence(
        &mut desktop,
        json!({ "activities": [track()], "activities_in_guilds": true }),
    )
    .await;
    assert_eq!(names(&presence_of(&mut bob_ws, &alice).await), ["Spotify"]);
    desktop.close(None).await.expect("desktop closed");
    let dropped = presence_of(&mut bob_ws, &alice).await;
    assert_eq!(dropped["status"], "online");
    assert!(dropped.get("activities").is_none(), "{dropped}");
    web.close(None).await.expect("web closed");
    let offline = presence_of(&mut bob_ws, &alice).await;
    assert_eq!(offline["status"], "offline");
    server.cleanup().await;
}
