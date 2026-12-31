use crate::common;
use crate::common::{connect_async, GatewaySocket};
use rcord_db::Db;
use rcord_proto::activity::{
    ACTIVITY_ACTION_LIMIT, ACTIVITY_GRACE_SECS, ACTIVITY_PAYLOAD_MAX_BYTES,
};
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::api::activity_apps::{ActivityApps, EntryResolver};
use rcord_server::app::UI_CONTENT_POLICY;
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{
    Config, HttpPolicy, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS,
};
use rcord_server::gateway::activities::{self, ActivityHub};
use rcord_server::middleware::security_headers::CONTENT_POLICY;
use rcord_server::state::AppState;
use reqwest::header::{AUTHORIZATION, CONTENT_SECURITY_POLICY};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

type Socket = GatewaySocket;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const TOTP_KEY: &str = "j52-totp-sealing-key-0123456789abcdef";
const PASSWORD: &str = "j52 correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const SHORT_GRACE: Duration = Duration::from_millis(500);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_RESUME: u64 = 6;
const OP_HELLO: u64 = 10;
const OP_ACTIVITY_ACTION: u64 = 15;
const OP_ACTIVITY_STATE_PATCH: u64 = 16;
const WHITEBOARD: &str = "rcord:whiteboard";
const YOUTUBE: &str = "https://www.youtube-nocookie.com";
const SANDBOX: &str = "'self'";
const GAMES_URL: &str = "https://games.example.org/play/";
const GAMES_ORIGIN: &str = "https://games.example.org";
const QUIZ_URL: &str = "https://quiz.example.net/";
const QUIZ_ORIGIN: &str = "https://quiz.example.net";
const CHANNEL_BUSY: i64 = 40115;
const FULL: i64 = 40116;
const NOT_IN_VOICE: i64 = 40117;
const UNAVAILABLE: i64 = 40118;
const ENTRY_URL_REFUSED: i64 = 40119;
const CODE_REFUSED: i64 = 40121;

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
}

struct Account {
    token: String,
    id: Snowflake,
}

#[derive(Default)]
struct Options {
    interface: Option<PathBuf>,
    grace: Option<Duration>,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j52-unused");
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

fn resolver() -> EntryResolver {
    let public = |last: u8| vec![IpAddr::V4(Ipv4Addr::new(93, 184, 216, last))];
    EntryResolver::fixed([
        ("games.example.org", public(34)),
        ("quiz.example.net", public(35)),
        (
            "rebind.example.org",
            vec![
                IpAddr::V4(Ipv4Addr::new(93, 184, 216, 36)),
                IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)),
            ],
        ),
        ("loop.example.org", vec![IpAddr::V4(Ipv4Addr::LOCALHOST)]),
        (
            "meta.example.org",
            vec![IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254))],
        ),
    ])
}

async fn spawn_server(options: Options) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    let worker = common::next_worker();
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    state.activity_apps = Arc::new(ActivityApps::with_resolver(resolver()));
    if let Some(grace) = options.grace {
        state.activities = Arc::new(ActivityHub::with_grace(grace));
    }
    if let Some(interface) = options.interface {
        state.http = Arc::new(HttpPolicy {
            ui_dir: Some(interface),
            ..HttpPolicy::default()
        });
    }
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
    }
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": PASSWORD }))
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

    async fn send(
        &self,
        method: Method,
        path: &str,
        authorization: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.url(path))
            .header(AUTHORIZATION, authorization);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.send(method, path, &format!("Bearer {}", account.token), body)
            .await
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, Some(body)).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn create_guild(&self, owner: &Account, name: &str, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for guest in guests {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
        guild_id
    }

    async fn channel_of_kind(&self, owner: &Account, guild_id: Snowflake, kind: &str) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("a channel of that kind")
    }

    async fn join_voice(&self, account: &Account, guild_id: Snowflake, channel_id: Snowflake) {
        let (status, body) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild_id, "channel_id": channel_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn leave_voice(&self, account: &Account) {
        let (status, body) = self.post("/voice/leave", account, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn befriend(&self, requester: &Account, target: &Account) {
        let (status, body) = self
            .post(
                "/friends",
                requester,
                json!({ "user_id": requester_target(target) }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        let (status, body) = self
            .call(
                Method::PUT,
                &format!("/friends/{}", requester.id),
                target,
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }

    async fn launch(&self, place: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.post(&format!("{place}/activities"), account, body)
            .await
    }

    async fn launched(&self, place: &str, account: &Account, body: Value) -> (Snowflake, Value) {
        let (status, launched) = self.launch(place, account, body).await;
        assert_eq!(status, StatusCode::OK, "{launched}");
        let session_id = launched["session"]["session_id"]
            .snowflake()
            .expect("session id");
        (session_id, launched)
    }

    async fn join(
        &self,
        session_id: Snowflake,
        account: &Account,
        role: &str,
    ) -> (StatusCode, Value) {
        self.post(
            &format!("/activities/{session_id}/join"),
            account,
            json!({ "role": role }),
        )
        .await
    }

    async fn joined(&self, session_id: Snowflake, account: &Account, role: &str) -> Value {
        let (status, session) = self.join(session_id, account, role).await;
        assert_eq!(status, StatusCode::OK, "{session}");
        session
    }

    async fn promote(&self, username: &str, account: &Account) {
        let promoted =
            rcord_db::repos::instance::set_admin_by_username(&self.state.db.pool, username, true)
                .await
                .expect("promotion");
        assert!(promoted.is_some(), "{username} promoted");
        common::arm_admin(&self.client, &self.url(""), &account.token, PASSWORD).await;
    }

    async fn create_app(&self, owner: &Account, name: &str) -> (Snowflake, String) {
        let (status, created) = self
            .post(
                "/applications",
                owner,
                json!({ "name": name, "description": "Mini-jeu" }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{created}");
        (
            created["application"]["id"].snowflake().expect("app id"),
            format!("Bot {}", created["token"].as_str().expect("bot token")),
        )
    }

    async fn configure(
        &self,
        owner: &Account,
        application_id: Snowflake,
        body: Value,
    ) -> (StatusCode, Value) {
        self.patch(
            &format!("/applications/{application_id}/activity"),
            owner,
            body,
        )
        .await
    }

    async fn review(
        &self,
        admin: &Account,
        application_id: Snowflake,
        approved: bool,
    ) -> (StatusCode, Value) {
        self.put(
            &format!("/admin/activity-apps/{application_id}"),
            admin,
            json!({ "approved": approved }),
        )
        .await
    }

    async fn page_policy(&self, path: &str) -> String {
        let response = self
            .client
            .get(format!("{}{path}", self.http))
            .send()
            .await
            .expect("interface request");
        response.headers()[CONTENT_SECURITY_POLICY]
            .to_str()
            .expect("policy text")
            .to_string()
    }
}

fn requester_target(target: &Account) -> Snowflake {
    target.id
}

fn code_of(body: &Value) -> i64 {
    body["code"].as_i64().unwrap_or_default()
}

fn seats(session: &Value) -> Vec<(Snowflake, String)> {
    session["participants"]
        .as_array()
        .expect("participants")
        .iter()
        .map(|seat| {
            (
                seat["user_id"].snowflake().expect("seat user"),
                seat["role"].as_str().expect("seat role").to_string(),
            )
        })
        .collect()
}

fn seat_of<'a>(session: &'a Value, account: &Account) -> Option<&'a Value> {
    session["participants"]
        .as_array()
        .expect("participants")
        .iter()
        .find(|seat| seat["user_id"].snowflake() == Some(account.id))
}

fn frame_sources(policy: &str) -> Vec<String> {
    policy
        .split(';')
        .map(str::trim)
        .find_map(|directive| directive.strip_prefix("frame-src "))
        .map(|sources| sources.split_whitespace().map(str::to_string).collect())
        .unwrap_or_default()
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

async fn quiet(socket: &mut Socket, events: &[&str]) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return true;
        }
        match tokio::time::timeout(remaining, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if events.iter().any(|event| frame["t"] == *event) {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(_) => return true,
        }
    }
}

async fn count_until_quiet(socket: &mut Socket, event: &str, settle: Duration) -> usize {
    let mut seen = 0;
    loop {
        match tokio::time::timeout(settle, socket.next()).await {
            Err(_) => return seen,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["t"] == event {
                    seen += 1;
                }
            }
            Ok(Some(Ok(_))) => continue,
            Ok(_) => return seen,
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

async fn connect_ready(server: &TestServer, account: &Account) -> (Socket, String) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    let session_id = ready["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    (socket, session_id)
}

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    connect_ready(server, account).await.0
}

async fn hang_up(server: &TestServer, socket: Socket, session_id: Snowflake, account: &Account) {
    let mut socket = socket;
    let _ = socket.close(None).await;
    drop(socket);
    for _ in 0..100 {
        let lost = server
            .state
            .activities
            .get(session_id)
            .and_then(|session| {
                session
                    .participants
                    .iter()
                    .find(|seat| seat.user_id == account.id)
                    .map(|seat| !seat.connected)
            })
            .unwrap_or(true);
        if lost {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the closed socket never marked its seat as disconnected");
}

fn of_session(session_id: Snowflake) -> impl Fn(&Value) -> bool {
    move |data: &Value| data["session_id"].snowflake() == Some(session_id)
}

#[tokio::test]
async fn an_activity_is_launched_from_a_channel_joined_and_followed_in_real_time() {
    let server = spawn_server(Options::default()).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let guild_id = server
        .create_guild(&alice, "Jeux", &[&bob, &carol, &dave])
        .await;
    server.create_guild(&erin, "Ailleurs", &[]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let place = format!("/channels/{general}");
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;
    let mut dave_ws = connect_as(&server, &dave).await;
    let mut erin_ws = connect_as(&server, &erin).await;

    let (status, catalog) = server.get("/activities/catalog", &bob).await;
    assert_eq!(status, StatusCode::OK, "{catalog}");
    let listed: Vec<(&str, &str)> = catalog["activities"]
        .as_array()
        .expect("activities")
        .iter()
        .map(|entry| {
            (
                entry["activity_id"].as_str().expect("id"),
                entry["launch"].as_str().expect("launch"),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("rcord:whiteboard", "session"),
            ("rcord:watch", "panel"),
            ("rcord:connect4", "session"),
            ("rcord:chess", "session"),
            ("rcord:sketch", "session"),
            ("rcord:trivia", "session"),
            ("rcord:poker", "session"),
            ("rcord:codenames", "session"),
            ("rcord:gartic", "session"),
            ("rcord:petitbac", "session")
        ]
    );
    let (status, empty) = server.get("/activities/active", &bob).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert!(empty["sessions"].as_array().is_none_or(Vec::is_empty));

    for (body, expected) in [
        (
            json!({ "activity_id": "rcord:unknown" }),
            StatusCode::FORBIDDEN,
        ),
        (json!({ "activity_id": "app:999" }), StatusCode::FORBIDDEN),
        (
            json!({ "activity_id": "rcord:watch" }),
            StatusCode::BAD_REQUEST,
        ),
        (
            json!({ "activity_id": WHITEBOARD, "settings": [1, 2] }),
            StatusCode::BAD_REQUEST,
        ),
    ] {
        let (status, refused) = server.launch(&place, &alice, body.clone()).await;
        assert_eq!(status, expected, "{body}: {refused}");
    }
    let (status, outsider) = server
        .launch(&place, &erin, json!({ "activity_id": WHITEBOARD }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{outsider}");

    let (session_id, launched) = server
        .launched(
            &place,
            &alice,
            json!({ "activity_id": WHITEBOARD, "max_players": 2 }),
        )
        .await;
    let session = &launched["session"];
    assert_eq!(session["activity_id"], WHITEBOARD);
    assert_eq!(session["name"], "Tableau blanc");
    assert_eq!(session["state"], "lobby");
    assert_eq!(session["max_players"], 2);
    assert_eq!(session["seq"], 1);
    assert_eq!(session["channel_id"].snowflake(), Some(general));
    assert_eq!(session["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(session["host_id"].snowflake(), Some(alice.id));
    assert_eq!(seats(session), [(alice.id, "player".to_string())]);
    let message_id = launched["message_id"].snowflake().expect("invitation card");

    let created = dispatch_where(
        &mut alice_ws,
        "ACTIVITY_SESSION_CREATE",
        of_session(session_id),
    )
    .await;
    assert_eq!(created["host_id"].snowflake(), Some(alice.id));
    let badge = dispatch_where(&mut bob_ws, "ACTIVITY_CHANNEL_UPDATE", |data| {
        data["channel_id"].snowflake() == Some(general)
    })
    .await;
    assert_eq!(
        badge["sessions"][0]["session_id"].snowflake(),
        Some(session_id)
    );
    assert_eq!(badge["sessions"][0]["players"], 1);
    assert_eq!(badge["sessions"][0]["max_players"], 2);
    let link = format!("rcord://activity/{session_id}");
    let card = dispatch_where(&mut bob_ws, "MESSAGE_CREATE", |data| {
        data["id"].snowflake() == Some(message_id)
    })
    .await;
    assert_eq!(card["content"], link.as_str());
    assert_eq!(card["author_id"].snowflake(), Some(alice.id));
    assert!(
        quiet(
            &mut erin_ws,
            &["ACTIVITY_CHANNEL_UPDATE", "ACTIVITY_SESSION_CREATE"]
        )
        .await,
        "another server hears nothing"
    );

    let (status, shown) = server.get(&format!("/activities/{session_id}"), &bob).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["session"]["session_id"].snowflake(), Some(session_id));
    assert_ne!(shown["joined"], true);
    for (path, account) in [
        (format!("/activities/{session_id}"), &erin),
        ("/activities/123456".to_string(), &bob),
    ] {
        let (status, hidden) = server.get(&path, account).await;
        assert_eq!(status, StatusCode::OK, "{hidden}");
        assert!(hidden["session"].is_null(), "{hidden}");
    }
    let (status, busy) = server
        .launch(&place, &bob, json!({ "activity_id": WHITEBOARD }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{busy}");
    assert_eq!(code_of(&busy), CHANNEL_BUSY);

    let session = server.joined(session_id, &bob, "player").await;
    assert_eq!(
        seats(&session),
        [
            (alice.id, "player".to_string()),
            (bob.id, "player".to_string())
        ]
    );
    let fresh = dispatch_where(
        &mut bob_ws,
        "ACTIVITY_SESSION_CREATE",
        of_session(session_id),
    )
    .await;
    assert_eq!(fresh["participants"].as_array().expect("seats").len(), 2);
    let updated = dispatch_where(
        &mut alice_ws,
        "ACTIVITY_SESSION_UPDATE",
        of_session(session_id),
    )
    .await;
    assert_eq!(updated["participants"].as_array().expect("seats").len(), 2);
    assert!(updated["seq"].as_u64() > created["seq"].as_u64());
    let badge = dispatch_where(&mut dave_ws, "ACTIVITY_CHANNEL_UPDATE", |data| {
        data["sessions"][0]["players"] == 2
    })
    .await;
    assert_eq!(badge["sessions"][0]["spectators"], 0);

    let (status, full) = server.join(session_id, &carol, "player").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{full}");
    assert_eq!(code_of(&full), FULL);
    let session = server.joined(session_id, &carol, "spectator").await;
    assert_eq!(
        seat_of(&session, &carol).expect("carol")["role"],
        "spectator"
    );
    dispatch_where(
        &mut carol_ws,
        "ACTIVITY_SESSION_CREATE",
        of_session(session_id),
    )
    .await;
    let (status, hidden) = server.join(session_id, &erin, "spectator").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{hidden}");
    let (status, unknown) = server
        .join(Snowflake::from_u64(424_242), &bob, "player")
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");

    let (status, ready) = server
        .post(
            &format!("/activities/{session_id}/join"),
            &bob,
            json!({ "role": "player", "ready": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{ready}");
    assert_eq!(seat_of(&ready, &bob).expect("bob")["ready"], true);
    server.joined(session_id, &bob, "spectator").await;
    let session = server.joined(session_id, &carol, "player").await;
    assert_eq!(seat_of(&session, &carol).expect("carol")["role"], "player");
    assert_eq!(seat_of(&session, &bob).expect("bob")["role"], "spectator");

    let settings = format!("/activities/{session_id}/settings");
    let (status, refused) = server
        .patch(&settings, &bob, json!({ "state": "playing" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, hidden) = server
        .patch(&settings, &erin, json!({ "state": "playing" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{hidden}");
    let (status, playing) = server
        .patch(
            &settings,
            &alice,
            json!({ "state": "playing", "settings": { "theme": "nuit" } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{playing}");
    assert_eq!(playing["state"], "playing");
    assert_eq!(playing["settings"]["theme"], "nuit");
    let seen = dispatch_where(&mut carol_ws, "ACTIVITY_SESSION_UPDATE", |data| {
        data["state"] == "playing"
    })
    .await;
    assert_eq!(seen["settings"]["theme"], "nuit");
    for invalid in [
        json!({}),
        json!({ "max_players": 1 }),
        json!({ "max_players": 26 }),
        json!({ "host_id": dave.id }),
        json!({ "settings": "texte" }),
    ] {
        let (status, refused) = server.patch(&settings, &alice, invalid.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}: {refused}");
    }
    let (status, handed) = server
        .patch(&settings, &alice, json!({ "host_id": carol.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{handed}");
    assert_eq!(handed["host_id"].snowflake(), Some(carol.id));

    let (status, active) = server.get("/activities/active", &bob).await;
    assert_eq!(status, StatusCode::OK, "{active}");
    assert_eq!(
        active["sessions"][0]["session_id"].snowflake(),
        Some(session_id)
    );
    assert_eq!(active["sessions"][0]["state"], "playing");
    assert_eq!(active["channels"][0]["players"], 2);
    assert_eq!(active["channels"][0]["spectators"], 1);
    let (_, bystander) = server.get("/activities/active", &dave).await;
    assert!(bystander["sessions"].as_array().is_none_or(Vec::is_empty));
    assert_eq!(bystander["channels"].as_array().expect("badges").len(), 1);
    let (_, outside) = server.get("/activities/active", &erin).await;
    assert!(outside["channels"].as_array().is_none_or(Vec::is_empty));

    let invite = format!("/activities/{session_id}/invite");
    let (status, refused) = server.post(&invite, &dave, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, again) = server.post(&invite, &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{again}");
    let reposted = again["message_id"].snowflake().expect("second card");
    let card = dispatch_where(&mut dave_ws, "MESSAGE_CREATE", |data| {
        data["id"].snowflake() == Some(reposted)
    })
    .await;
    assert_eq!(card["content"], link.as_str());
    assert_eq!(card["author_id"].snowflake(), Some(bob.id));

    let (status, left) = server
        .post(&format!("/activities/{session_id}/leave"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{left}");
    let gone = dispatch_where(
        &mut bob_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(session_id),
    )
    .await;
    assert_eq!(gone["reason"], "left");
    let (status, refused) = server
        .delete(&format!("/activities/{session_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, closed) = server
        .delete(&format!("/activities/{session_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "a moderator closes it: {closed}");
    let ended = dispatch_where(
        &mut carol_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(session_id),
    )
    .await;
    assert_eq!(ended["reason"], "closed");
    dispatch_where(&mut dave_ws, "ACTIVITY_CHANNEL_UPDATE", |data| {
        data["sessions"].as_array().is_none_or(Vec::is_empty)
    })
    .await;
    let (status, missing) = server.join(session_id, &bob, "player").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{missing}");
    let (_, shown) = server.get(&format!("/activities/{session_id}"), &bob).await;
    assert!(
        shown["session"].is_null(),
        "an ended card stays readable: {shown}"
    );
    let (status, kept) = server
        .get(&format!("/channels/{general}/messages"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        kept.as_array()
            .expect("messages")
            .iter()
            .filter(|message| message["content"] == link.as_str())
            .count(),
        2
    );
}

#[tokio::test]
async fn actions_and_state_patches_reach_only_the_session_and_obey_the_bucket() {
    let server = spawn_server(Options::default()).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server
        .create_guild(&alice, "Jeux", &[&bob, &carol, &dave])
        .await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let (status, annex) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "annexe", "kind": "text" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{annex}");
    let annex = annex["id"].snowflake().expect("annex id");
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;
    let mut dave_ws = connect_as(&server, &dave).await;

    let (session_id, _) = server
        .launched(
            &format!("/channels/{general}"),
            &alice,
            json!({ "activity_id": WHITEBOARD }),
        )
        .await;
    server.joined(session_id, &bob, "player").await;
    server.joined(session_id, &carol, "spectator").await;
    let (other_id, _) = server
        .launched(
            &format!("/channels/{annex}"),
            &dave,
            json!({ "activity_id": WHITEBOARD }),
        )
        .await;

    send_op(
        &mut alice_ws,
        OP_ACTIVITY_ACTION,
        json!({ "session_id": session_id, "payload": { "move": "e4" } }),
    )
    .await;
    let mut seqs = Vec::new();
    for socket in [&mut alice_ws, &mut bob_ws, &mut carol_ws] {
        let action = dispatch_where(socket, "ACTIVITY_ACTION", of_session(session_id)).await;
        assert_eq!(action["user_id"].snowflake(), Some(alice.id));
        assert_eq!(action["payload"]["move"], "e4");
        seqs.push(action["seq"].as_u64().expect("seq"));
    }
    assert!(seqs.iter().all(|seq| *seq == seqs[0]), "{seqs:?}");
    assert!(
        quiet(&mut dave_ws, &["ACTIVITY_ACTION"]).await,
        "another channel of the same server hears nothing"
    );

    send_op(
        &mut carol_ws,
        OP_ACTIVITY_ACTION,
        json!({ "session_id": session_id, "payload": { "move": "d5" } }),
    )
    .await;
    let rejected = dispatch_where(&mut carol_ws, "ACTIVITY_REJECTED", of_session(session_id)).await;
    assert_eq!(rejected["reason"], "spectator");
    send_op(
        &mut dave_ws,
        OP_ACTIVITY_ACTION,
        json!({ "session_id": session_id, "payload": { "move": "d5" } }),
    )
    .await;
    let rejected = dispatch_where(&mut dave_ws, "ACTIVITY_REJECTED", of_session(session_id)).await;
    assert_eq!(rejected["reason"], "not_participant");
    send_op(
        &mut bob_ws,
        OP_ACTIVITY_ACTION,
        json!({
            "session_id": session_id,
            "payload": { "blob": "x".repeat(ACTIVITY_PAYLOAD_MAX_BYTES + 1) }
        }),
    )
    .await;
    let rejected = dispatch_where(&mut bob_ws, "ACTIVITY_REJECTED", of_session(session_id)).await;
    assert_eq!(rejected["reason"], "payload_too_large");
    assert!(
        quiet(&mut alice_ws, &["ACTIVITY_ACTION"]).await,
        "no refused action is relayed"
    );

    tokio::time::sleep(Duration::from_millis(1_100)).await;
    let burst = ACTIVITY_ACTION_LIMIT + 6;
    for step in 0..burst {
        send_op(
            &mut alice_ws,
            OP_ACTIVITY_ACTION,
            json!({ "session_id": session_id, "payload": { "step": step } }),
        )
        .await;
    }
    let relayed =
        count_until_quiet(&mut bob_ws, "ACTIVITY_ACTION", Duration::from_millis(700)).await;
    assert_eq!(
        relayed,
        usize::try_from(ACTIVITY_ACTION_LIMIT).expect("limit"),
        "twenty actions a second per participant"
    );
    let limited = dispatch_where(&mut alice_ws, "ACTIVITY_REJECTED", of_session(session_id)).await;
    assert_eq!(limited["reason"], "rate_limited");

    tokio::time::sleep(Duration::from_millis(1_100)).await;
    send_op(
        &mut bob_ws,
        OP_ACTIVITY_STATE_PATCH,
        json!({ "session_id": session_id, "set": { "round": 9 } }),
    )
    .await;
    let rejected = dispatch_where(&mut bob_ws, "ACTIVITY_REJECTED", of_session(session_id)).await;
    assert_eq!(rejected["reason"], "not_host");
    send_op(
        &mut alice_ws,
        OP_ACTIVITY_STATE_PATCH,
        json!({ "session_id": session_id, "set": { "round": 2, "board": [0, 1] } }),
    )
    .await;
    let patch = dispatch_where(
        &mut carol_ws,
        "ACTIVITY_STATE_PATCH",
        of_session(session_id),
    )
    .await;
    assert_eq!(patch["set"]["round"], 2);
    assert_eq!(patch["user_id"].snowflake(), Some(alice.id));
    assert!(patch["seq"].as_u64().expect("seq") > seqs[0]);
    send_op(
        &mut alice_ws,
        OP_ACTIVITY_STATE_PATCH,
        json!({ "session_id": session_id, "unset": ["board"] }),
    )
    .await;
    dispatch_where(&mut carol_ws, "ACTIVITY_STATE_PATCH", |data| {
        data["unset"][0] == "board"
    })
    .await;
    assert!(
        quiet(&mut dave_ws, &["ACTIVITY_STATE_PATCH", "ACTIVITY_ACTION"]).await,
        "the other session saw none of it"
    );
    let (status, active) = server.get("/activities/active", &carol).await;
    assert_eq!(status, StatusCode::OK, "{active}");
    assert_eq!(active["sessions"][0]["shared_state"]["round"], 2);
    assert!(active["sessions"][0]["shared_state"]["board"].is_null());
    let (_, other) = server.get("/activities/active", &dave).await;
    assert_eq!(
        other["sessions"][0]["session_id"].snowflake(),
        Some(other_id)
    );
    assert!(other["sessions"][0]["shared_state"]["round"].is_null());
}

#[tokio::test]
async fn a_voice_channel_runs_one_activity_and_evicts_whoever_leaves_it() {
    let server = spawn_server(Options::default()).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Salon", &[&bob, &carol]).await;
    let lounge = server.channel_of_kind(&alice, guild_id, "voice").await;
    let place = format!("/channels/{lounge}");
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;

    let (status, outside) = server
        .launch(&place, &alice, json!({ "activity_id": WHITEBOARD }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");
    assert_eq!(code_of(&outside), NOT_IN_VOICE);
    server.join_voice(&alice, guild_id, lounge).await;
    server.join_voice(&bob, guild_id, lounge).await;
    let (first, _) = server
        .launched(&place, &alice, json!({ "activity_id": WHITEBOARD }))
        .await;
    dispatch_where(&mut alice_ws, "ACTIVITY_SESSION_CREATE", of_session(first)).await;

    for body in [
        json!({ "activity_id": WHITEBOARD }),
        json!({ "activity_id": WHITEBOARD, "replace": true }),
    ] {
        let (status, busy) = server.launch(&place, &bob, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {busy}");
        assert_eq!(code_of(&busy), CHANNEL_BUSY);
    }
    let (status, busy) = server
        .launch(&place, &alice, json!({ "activity_id": WHITEBOARD }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{busy}");
    assert_eq!(
        code_of(&busy),
        CHANNEL_BUSY,
        "replacing needs a confirmation"
    );
    let (second, _) = server
        .launched(
            &place,
            &alice,
            json!({ "activity_id": WHITEBOARD, "replace": true }),
        )
        .await;
    let replaced =
        dispatch_where(&mut alice_ws, "ACTIVITY_SESSION_DELETE", of_session(first)).await;
    assert_eq!(replaced["reason"], "replaced");
    dispatch_where(&mut alice_ws, "ACTIVITY_SESSION_CREATE", of_session(second)).await;
    let badge = dispatch_where(&mut carol_ws, "ACTIVITY_CHANNEL_UPDATE", |data| {
        data["sessions"][0]["session_id"].snowflake() == Some(second)
    })
    .await;
    assert_eq!(badge["sessions"].as_array().expect("sessions").len(), 1);

    let (status, outside) = server.join(second, &carol, "spectator").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{outside}");
    assert_eq!(code_of(&outside), NOT_IN_VOICE);
    server.join_voice(&carol, guild_id, lounge).await;
    server.joined(second, &carol, "spectator").await;
    server.joined(second, &bob, "player").await;
    dispatch_where(&mut bob_ws, "ACTIVITY_SESSION_CREATE", of_session(second)).await;

    server.leave_voice(&bob).await;
    let evicted = dispatch_where(&mut bob_ws, "ACTIVITY_SESSION_DELETE", of_session(second)).await;
    assert_eq!(evicted["reason"], "removed");
    let after = dispatch_where(&mut alice_ws, "ACTIVITY_SESSION_UPDATE", |data| {
        data["participants"]
            .as_array()
            .is_some_and(|seats| seats.len() == 2)
    })
    .await;
    assert!(seat_of(&after, &bob).is_none());

    server.leave_voice(&alice).await;
    let evicted =
        dispatch_where(&mut alice_ws, "ACTIVITY_SESSION_DELETE", of_session(second)).await;
    assert_eq!(evicted["reason"], "removed");
    let handed = dispatch_where(&mut carol_ws, "ACTIVITY_SESSION_UPDATE", |data| {
        data["host_id"].snowflake() == Some(carol.id)
    })
    .await;
    assert_eq!(seats(&handed), [(carol.id, "spectator".to_string())]);

    server.join_voice(&alice, guild_id, lounge).await;
    server.join_voice(&bob, guild_id, lounge).await;
    let (third, _) = server
        .launched(
            &place,
            &alice,
            json!({ "activity_id": WHITEBOARD, "replace": true }),
        )
        .await;
    let replaced =
        dispatch_where(&mut carol_ws, "ACTIVITY_SESSION_DELETE", of_session(second)).await;
    assert_eq!(
        replaced["reason"], "replaced",
        "a moderator replaces another host"
    );
    server.leave_voice(&alice).await;
    dispatch_where(&mut bob_ws, "ACTIVITY_CHANNEL_UPDATE", |data| {
        data["sessions"].as_array().is_none_or(Vec::is_empty)
    })
    .await;
    assert!(server.state.activities.get(third).is_none());
}

#[tokio::test]
async fn kicks_bans_timeouts_and_blocks_evict_participants_at_once() {
    let server = spawn_server(Options::default()).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let erin = server.register("erin").await;
    let frank = server.register("frank").await;
    let gina = server.register("gina").await;
    let guild_id = server
        .create_guild(&alice, "Jeux", &[&bob, &carol, &dave, &erin])
        .await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;
    let mut dave_ws = connect_as(&server, &dave).await;
    let mut erin_ws = connect_as(&server, &erin).await;
    let mut frank_ws = connect_as(&server, &frank).await;

    let (session_id, _) = server
        .launched(
            &format!("/channels/{general}"),
            &alice,
            json!({ "activity_id": WHITEBOARD }),
        )
        .await;
    for guest in [&bob, &carol, &dave, &erin] {
        server.joined(session_id, guest, "player").await;
    }
    dispatch_where(&mut alice_ws, "ACTIVITY_SESSION_UPDATE", |data| {
        data["participants"]
            .as_array()
            .is_some_and(|seats| seats.len() == 5)
    })
    .await;

    let (status, kicked) = server
        .delete(&format!("/guilds/{guild_id}/members/{}", carol.id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{kicked}");
    let gone = dispatch_where(
        &mut carol_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(session_id),
    )
    .await;
    assert_eq!(gone["reason"], "removed");
    let (status, refused) = server.join(session_id, &carol, "player").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");

    let (status, banned) = server
        .put(
            &format!("/guilds/{guild_id}/bans/{}", dave.id),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{banned}");
    let gone = dispatch_where(
        &mut dave_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(session_id),
    )
    .await;
    assert_eq!(gone["reason"], "removed");

    let (status, muted) = server
        .patch(
            &format!("/guilds/{guild_id}/members/{}/timeout", erin.id),
            &alice,
            json!({ "duration_secs": 600 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{muted}");
    let gone = dispatch_where(
        &mut erin_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(session_id),
    )
    .await;
    assert_eq!(gone["reason"], "removed");
    let (status, refused) = server.join(session_id, &erin, "spectator").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, blocked) = server
        .call(
            Method::PUT,
            &format!("/friends/{}/block", alice.id),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked}");
    let gone = dispatch_where(
        &mut bob_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(session_id),
    )
    .await;
    assert_eq!(gone["reason"], "removed");
    let (status, refused) = server.join(session_id, &bob, "spectator").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let alone = dispatch_where(&mut alice_ws, "ACTIVITY_SESSION_UPDATE", |data| {
        data["participants"]
            .as_array()
            .is_some_and(|seats| seats.len() == 1)
    })
    .await;
    assert_eq!(seats(&alone), [(alice.id, "player".to_string())]);

    server.befriend(&alice, &frank).await;
    let (status, direct) = server
        .post("/dms", &alice, json!({ "recipient_ids": [frank.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{direct}");
    let dm_id = direct["id"].snowflake().expect("dm id");
    let (private_id, launched) = server
        .launched(
            &format!("/dms/{dm_id}"),
            &alice,
            json!({ "activity_id": WHITEBOARD }),
        )
        .await;
    assert!(launched["session"]["guild_id"].is_null());
    assert!(launched["message_id"].snowflake().is_some());
    let badge = dispatch_where(&mut frank_ws, "ACTIVITY_CHANNEL_UPDATE", |data| {
        data["channel_id"].snowflake() == Some(dm_id)
    })
    .await;
    assert_eq!(
        badge["sessions"][0]["session_id"].snowflake(),
        Some(private_id)
    );
    let (status, stranger) = server.join(private_id, &gina, "player").await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{stranger}");
    let (_, hidden) = server
        .get(&format!("/activities/{private_id}"), &gina)
        .await;
    assert!(hidden["session"].is_null(), "{hidden}");
    server.joined(private_id, &frank, "player").await;
    dispatch_where(
        &mut frank_ws,
        "ACTIVITY_SESSION_CREATE",
        of_session(private_id),
    )
    .await;
    let (status, blocked) = server
        .call(
            Method::PUT,
            &format!("/friends/{}/block", alice.id),
            &frank,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked}");
    let gone = dispatch_where(
        &mut frank_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(private_id),
    )
    .await;
    assert_eq!(gone["reason"], "removed");
    let (status, refused) = server.join(private_id, &frank, "player").await;
    assert_ne!(status, StatusCode::OK, "{refused}");
    let (status, refused) = server
        .launch(
            &format!("/dms/{dm_id}"),
            &frank,
            json!({ "activity_id": WHITEBOARD, "replace": true }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
}

#[tokio::test]
async fn the_host_seat_waits_out_the_grace_and_a_deserted_session_closes_after_it() {
    assert_eq!(
        ActivityHub::default().grace(),
        Duration::from_secs(ACTIVITY_GRACE_SECS)
    );
    assert_eq!(ACTIVITY_GRACE_SECS, 30);
    let server = spawn_server(Options {
        grace: Some(SHORT_GRACE),
        ..Options::default()
    })
    .await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Jeux", &[&bob, &carol]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let place = format!("/channels/{general}");
    let alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;

    let (session_id, _) = server
        .launched(&place, &alice, json!({ "activity_id": WHITEBOARD }))
        .await;
    server.joined(session_id, &bob, "spectator").await;
    hang_up(&server, alice_ws, session_id, &alice).await;
    let dropped = dispatch_where(&mut bob_ws, "ACTIVITY_SESSION_UPDATE", |data| {
        seat_of(data, &alice).is_some_and(|seat| seat["connected"] == false)
    })
    .await;
    assert_eq!(
        dropped["host_id"].snowflake(),
        Some(alice.id),
        "the host keeps the seat for the whole grace"
    );
    assert_eq!(activities::sweep(&server.state), 0, "the grace is not over");
    tokio::time::sleep(SHORT_GRACE + Duration::from_millis(150)).await;
    assert!(activities::sweep(&server.state) > 0);
    let after = dispatch_where(&mut bob_ws, "ACTIVITY_SESSION_UPDATE", |data| {
        data["participants"]
            .as_array()
            .is_some_and(|seats| seats.len() == 1)
    })
    .await;
    assert_eq!(seats(&after), [(bob.id, "spectator".to_string())]);
    assert_eq!(
        after["host_id"].snowflake(),
        Some(bob.id),
        "handed over once the grace ends"
    );

    hang_up(&server, bob_ws, session_id, &bob).await;
    let (_, waiting) = server
        .get(&format!("/activities/{session_id}"), &carol)
        .await;
    assert_eq!(
        waiting["session"]["session_id"].snowflake(),
        Some(session_id),
        "a deserted session waits for its host"
    );
    tokio::time::sleep(SHORT_GRACE + Duration::from_millis(150)).await;
    assert!(activities::sweep(&server.state) > 0);
    dispatch_where(&mut carol_ws, "ACTIVITY_CHANNEL_UPDATE", |data| {
        data["sessions"].as_array().is_none_or(Vec::is_empty)
    })
    .await;
    let (_, closed) = server
        .get(&format!("/activities/{session_id}"), &carol)
        .await;
    assert!(closed["session"].is_null(), "{closed}");

    let alice_ws = connect_as(&server, &alice).await;
    let (again, _) = server
        .launched(&place, &alice, json!({ "activity_id": WHITEBOARD }))
        .await;
    hang_up(&server, alice_ws, again, &alice).await;
    let mut alice_ws = connect_as(&server, &alice).await;
    let back = dispatch_where(&mut alice_ws, "ACTIVITY_SESSION_UPDATE", of_session(again)).await;
    assert_eq!(seat_of(&back, &alice).expect("alice")["connected"], true);
    assert_eq!(back["host_id"].snowflake(), Some(alice.id));
    tokio::time::sleep(SHORT_GRACE + Duration::from_millis(150)).await;
    assert_eq!(
        activities::sweep(&server.state),
        0,
        "a host who came back keeps the session"
    );
    assert!(server.state.activities.get(again).is_some());
}

#[tokio::test]
async fn a_resumed_gateway_session_receives_the_current_activity_snapshot() {
    let server = spawn_server(Options::default()).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, "Jeux", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let (mut alice_ws, gateway_session) = connect_ready(&server, &alice).await;
    let (session_id, _) = server
        .launched(
            &format!("/channels/{general}"),
            &alice,
            json!({ "activity_id": WHITEBOARD }),
        )
        .await;
    let last_seq = loop {
        let frame = next_frame(&mut alice_ws).await;
        if frame["t"] == "ACTIVITY_SESSION_CREATE" {
            break frame["s"].as_u64().expect("sequence");
        }
    };
    hang_up(&server, alice_ws, session_id, &alice).await;
    let session = server.joined(session_id, &bob, "player").await;
    assert_eq!(
        seat_of(&session, &alice).expect("alice")["connected"],
        false
    );
    assert_eq!(
        session["host_id"].snowflake(),
        Some(alice.id),
        "the host keeps the seat while the grace runs"
    );

    let (mut resumed, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut resumed).await["op"], OP_HELLO);
    send_op(
        &mut resumed,
        OP_RESUME,
        json!({ "token": alice.token, "session_id": gateway_session, "seq": last_seq }),
    )
    .await;
    let missed = dispatch_where(&mut resumed, "ACTIVITY_SESSION_UPDATE", |data| {
        data["participants"]
            .as_array()
            .is_some_and(|seats| seats.len() == 2)
    })
    .await;
    assert_eq!(missed["session_id"].snowflake(), Some(session_id));
    dispatch_where(&mut resumed, "RESUMED", |_| true).await;
    let snapshot = dispatch_where(&mut resumed, "ACTIVITY_SESSION_UPDATE", |data| {
        data["participants"]
            .as_array()
            .is_some_and(|seats| seats.iter().all(|seat| seat["connected"] == true))
    })
    .await;
    assert_eq!(snapshot["session_id"].snowflake(), Some(session_id));
    assert_eq!(
        snapshot["host_id"].snowflake(),
        Some(alice.id),
        "RESUME gives the host seat back untouched"
    );
    assert_eq!(snapshot["participants"].as_array().expect("seats").len(), 2);
    assert_eq!(snapshot["state"], "lobby");
    let current = server.state.activities.get(session_id).expect("session");
    assert!(snapshot["seq"].as_u64().expect("seq") <= current.seq);
}

#[tokio::test]
async fn entry_urls_are_strict_and_an_embedded_app_needs_the_approval_of_an_administrator() {
    let server = spawn_server(Options::default()).await;
    let admin = server.register("alice").await;
    let developer = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    server.promote("alice", &admin).await;
    let guild_id = server
        .create_guild(&admin, "Jeux", &[&developer, &carol, &dave])
        .await;
    let general = server.channel_of_kind(&admin, guild_id, "text").await;
    let place = format!("/channels/{general}");
    let (app_id, bot) = server.create_app(&developer, "Quiz").await;
    let (other_app, other_bot) = server.create_app(&developer, "Autre").await;
    let activity_id = format!("app:{app_id}");
    let mut developer_ws = connect_as(&server, &developer).await;
    let mut carol_ws = connect_as(&server, &carol).await;

    for refused in [
        "http://games.example.org/",
        "ftp://games.example.org/",
        "javascript:alert(1)",
        "//games.example.org/",
        "https://127.0.0.1/",
        "https://10.0.0.8/app",
        "https://192.168.1.20/",
        "https://169.254.169.254/latest/meta-data/",
        "https://[::1]/",
        "https://[fd00::1]/",
        "https://2130706433/",
        "https://localhost/",
        "https://printer.local/",
        "https://metadata.google.internal/",
        "https://user:pass@games.example.org/",
        "https://user@games.example.org/",
        "https://games.example.org/#jeton",
        "https://games.example.org/play#",
        "https://games.example.org:8443/",
        "https://rebind.example.org/",
        "https://loop.example.org/",
        "https://meta.example.org/",
        "https://absent.example.org/",
    ] {
        let (status, body) = server
            .configure(&developer, app_id, json!({ "entry_url": refused }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {body}");
        assert_eq!(code_of(&body), ENTRY_URL_REFUSED, "{refused}");
    }
    let (status, body) = server
        .configure(&developer, app_id, json!({ "enabled": true }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "no url yet: {body}");
    let (status, body) = server
        .configure(&carol, app_id, json!({ "entry_url": GAMES_URL }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "not the owner: {body}");

    let (status, drafted) = server
        .configure(
            &developer,
            app_id,
            json!({ "entry_url": GAMES_URL, "description": "Quiz musical", "max_players": 6 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{drafted}");
    assert_eq!(drafted["activity"]["entry_url"], GAMES_URL);
    assert_eq!(drafted["activity"]["origin"], GAMES_ORIGIN);
    assert_ne!(drafted["activity"]["enabled"], true, "disabled by default");
    assert_eq!(drafted["activity"]["approval"], "none");
    let (status, queue) = server.get("/admin/activity-apps", &admin).await;
    assert_eq!(status, StatusCode::OK, "{queue}");
    assert!(queue["applications"].as_array().is_none_or(Vec::is_empty));
    let (status, early) = server.review(&admin, app_id, true).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "nothing was requested: {early}"
    );

    let (status, requested) = server
        .configure(&developer, app_id, json!({ "enabled": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{requested}");
    assert_eq!(requested["activity"]["approval"], "pending");
    let apps_of = |catalog: &Value| -> Vec<Value> {
        catalog["activities"]
            .as_array()
            .expect("activities")
            .iter()
            .filter(|entry| entry["kind"] == "application")
            .cloned()
            .collect()
    };
    let (_, catalog) = server.get("/activities/catalog", &carol).await;
    assert!(apps_of(&catalog).is_empty(), "a pending app is not listed");
    let (status, refused) = server
        .launch(&place, &developer, json!({ "activity_id": activity_id }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(code_of(&refused), UNAVAILABLE);

    let (status, refused) = server.get("/admin/activity-apps", &developer).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (status, refused) = server.review(&developer, app_id, true).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    let (_, queue) = server.get("/admin/activity-apps", &admin).await;
    assert_eq!(
        queue["applications"][0]["application_id"].snowflake(),
        Some(app_id)
    );
    assert_eq!(queue["applications"][0]["activity"]["approval"], "pending");
    assert_eq!(
        queue["applications"][0]["owner"]["id"].snowflake(),
        Some(developer.id)
    );
    assert!(queue["frame_origins"].as_array().is_none_or(Vec::is_empty));
    let (status, approved) = server.review(&admin, app_id, true).await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    assert_eq!(approved["frame_origins"], json!([GAMES_ORIGIN]));
    assert_eq!(
        approved["applications"][0]["activity"]["approval"],
        "approved"
    );

    let (_, catalog) = server.get("/activities/catalog", &carol).await;
    let apps = apps_of(&catalog);
    assert_eq!(apps.len(), 1, "{catalog}");
    assert_eq!(apps[0]["activity_id"], activity_id.as_str());
    assert_eq!(apps[0]["name"], "Quiz");
    assert_eq!(apps[0]["description"], "Quiz musical");
    assert_eq!(apps[0]["max_players"], 6);
    assert_eq!(apps[0]["entry_url"], GAMES_URL);
    assert_eq!(apps[0]["origin"], GAMES_ORIGIN);

    let (session_id, launched) = server
        .launched(&place, &developer, json!({ "activity_id": activity_id }))
        .await;
    assert_eq!(launched["session"]["name"], "Quiz");
    assert_eq!(launched["session"]["max_players"], 6);
    server.joined(session_id, &carol, "player").await;
    dispatch_where(
        &mut carol_ws,
        "ACTIVITY_SESSION_CREATE",
        of_session(session_id),
    )
    .await;

    let authorize = format!("/activities/{session_id}/authorize");
    let (status, refused) = server.post(&authorize, &dave, json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "not seated: {refused}");
    let (status, issued) = server.post(&authorize, &carol, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    let code = issued["code"].as_str().expect("code").to_string();
    assert_eq!(code.len(), 64, "256 bits in hexadecimal");
    assert_eq!(issued["expires_in"], 60);
    let exchange = |authorization: String, code: String| {
        let server = &server;
        async move {
            server
                .send(
                    Method::POST,
                    "/activities/codes/exchange",
                    &authorization,
                    Some(json!({ "code": code })),
                )
                .await
        }
    };
    let (status, refused) = exchange(format!("Bearer {}", carol.token), code.clone()).await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "only the app redeems: {refused}"
    );
    let (status, refused) = exchange(other_bot.clone(), code.clone()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(
        code_of(&refused),
        CODE_REFUSED,
        "another app learns nothing"
    );
    let (status, identity) = exchange(bot.clone(), code.clone()).await;
    assert_eq!(status, StatusCode::OK, "{identity}");
    assert_eq!(identity["user"]["id"].snowflake(), Some(carol.id));
    assert_eq!(identity["user"]["username"], "carol");
    assert_eq!(identity["session_id"].snowflake(), Some(session_id));
    assert_eq!(identity["activity_id"], activity_id.as_str());
    assert_eq!(identity["channel_id"].snowflake(), Some(general));
    assert_eq!(identity["role"], "player");
    assert_eq!(identity["host"], false);
    let exposed = identity.to_string();
    for secret in ["token", "email", "password", carol.token.as_str()] {
        assert!(!exposed.contains(secret), "{secret} in {exposed}");
    }
    let (status, replayed) = exchange(bot.clone(), code).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{replayed}");
    assert_eq!(code_of(&replayed), CODE_REFUSED, "a code is redeemed once");
    let (status, forged) = exchange(bot.clone(), "0".repeat(64)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{forged}");

    let moved = "https://games.example.org/v2/";
    let (status, pending) = server
        .configure(&developer, app_id, json!({ "entry_url": moved }))
        .await;
    assert_eq!(status, StatusCode::OK, "{pending}");
    assert_eq!(
        pending["activity"]["approval"], "pending",
        "a new url needs a new review"
    );
    let revoked = dispatch_where(
        &mut carol_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(session_id),
    )
    .await;
    assert_eq!(revoked["reason"], "revoked");
    dispatch_where(
        &mut developer_ws,
        "ACTIVITY_SESSION_DELETE",
        of_session(session_id),
    )
    .await;
    let (_, catalog) = server.get("/activities/catalog", &carol).await;
    assert!(apps_of(&catalog).is_empty());
    let (_, queue) = server.get("/admin/activity-apps", &admin).await;
    assert!(queue["frame_origins"].as_array().is_none_or(Vec::is_empty));
    let (status, refused) = server
        .launch(&place, &developer, json!({ "activity_id": activity_id }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, approved) = server.review(&admin, app_id, true).await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    let (second, _) = server
        .launched(&place, &developer, json!({ "activity_id": activity_id }))
        .await;
    server.joined(second, &carol, "spectator").await;
    let (_, catalog) = server.get("/activities/catalog", &carol).await;
    let listed = apps_of(&catalog).remove(0);
    let asked =
        |name: &Value| json!({ "shown": { "name": name, "entry_url": listed["entry_url"] } });
    let (status, renamed) = server
        .post(
            &format!("/activities/{second}/authorize"),
            &carol,
            asked(&json!("Un autre nom")),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{renamed}");
    assert_eq!(code_of(&renamed), 40_183);
    let (status, issued) = server
        .post(
            &format!("/activities/{second}/authorize"),
            &carol,
            asked(&listed["name"]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{issued}");
    let pending_code = issued["code"].as_str().expect("code").to_string();
    let (status, revoked) = server.review(&admin, app_id, false).await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    assert!(revoked["frame_origins"]
        .as_array()
        .is_none_or(Vec::is_empty));
    let ended = dispatch_where(&mut carol_ws, "ACTIVITY_SESSION_DELETE", of_session(second)).await;
    assert_eq!(ended["reason"], "revoked");
    let (status, refused) = server
        .launch(&place, &developer, json!({ "activity_id": activity_id }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    assert_eq!(code_of(&refused), UNAVAILABLE);
    let (status, late) = exchange(bot, pending_code).await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "the session is gone: {late}"
    );
    let (status, shown) = server
        .get(&format!("/applications/{app_id}"), &developer)
        .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert_eq!(shown["activity"]["approval"], "rejected");
    let (status, untouched) = server
        .get(&format!("/applications/{other_app}"), &developer)
        .await;
    assert_eq!(status, StatusCode::OK, "{untouched}");
    assert_ne!(untouched["activity"]["enabled"], true);
    assert!(untouched["activity"]["entry_url"].is_null());
}

#[tokio::test]
async fn the_web_content_policy_frames_only_the_origins_an_administrator_approved() {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let interface = std::env::temp_dir().join(format!(
        "rcord-e2e-j52-interface-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(&interface).expect("interface directory");
    std::fs::write(
        interface.join("index.html"),
        "<!doctype html><html><head><title>rcord</title></head><body></body></html>",
    )
    .expect("index");
    let server = spawn_server(Options {
        interface: Some(interface.clone()),
        ..Options::default()
    })
    .await;
    let admin = server.register("alice").await;
    let developer = server.register("bob").await;
    server.promote("alice", &admin).await;
    let guild_id = server.create_guild(&admin, "Jeux", &[&developer]).await;
    let general = server.channel_of_kind(&admin, guild_id, "text").await;
    let place = format!("/channels/{general}");
    let (games, _) = server.create_app(&developer, "Quiz").await;
    let (quiz, _) = server.create_app(&developer, "Dessin").await;
    let pages = ["/", "/index.html", "/channels/1/2", "/invite/abcdef"];

    for page in pages {
        assert_eq!(server.page_policy(page).await, UI_CONTENT_POLICY, "{page}");
    }
    for (application_id, url) in [(games, GAMES_URL), (quiz, QUIZ_URL)] {
        let (status, body) = server
            .configure(
                &developer,
                application_id,
                json!({ "entry_url": url, "enabled": true }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    for page in pages {
        assert_eq!(
            server.page_policy(page).await,
            UI_CONTENT_POLICY,
            "a pending origin is not framed: {page}"
        );
    }

    let (status, approved) = server.review(&admin, games, true).await;
    assert_eq!(status, StatusCode::OK, "{approved}");
    for page in pages {
        let policy = server.page_policy(page).await;
        assert_eq!(
            frame_sources(&policy),
            [YOUTUBE, SANDBOX, GAMES_ORIGIN],
            "{page}"
        );
        assert!(!policy.contains(QUIZ_ORIGIN), "unapproved origin in {page}");
        assert_eq!(
            policy,
            UI_CONTENT_POLICY.replace(
                &format!("frame-src {YOUTUBE} {SANDBOX};"),
                &format!("frame-src {YOUTUBE} {SANDBOX} {GAMES_ORIGIN};")
            ),
            "{page}"
        );
        assert_eq!(
            policy.matches("https:").count(),
            2,
            "no scheme-wide source: {page}"
        );
        assert!(!policy.contains("frame-src https: "), "{page}");
        assert!(!policy.contains('*'), "{page}");
    }
    let (status, refused) = server
        .launch(
            &place,
            &developer,
            json!({ "activity_id": format!("app:{quiz}") }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "unapproved app: {refused}");
    assert_eq!(code_of(&refused), UNAVAILABLE);
    let api = server
        .client
        .get(server.url("/activities/catalog"))
        .bearer_auth(&developer.token)
        .send()
        .await
        .expect("api request");
    assert_eq!(api.headers()[CONTENT_SECURITY_POLICY], CONTENT_POLICY);

    let (status, both) = server.review(&admin, quiz, true).await;
    assert_eq!(status, StatusCode::OK, "{both}");
    assert_eq!(
        frame_sources(&server.page_policy("/").await),
        [YOUTUBE, SANDBOX, GAMES_ORIGIN, QUIZ_ORIGIN]
    );

    let (status, revoked) = server.review(&admin, games, false).await;
    assert_eq!(status, StatusCode::OK, "{revoked}");
    for page in pages {
        let policy = server.page_policy(page).await;
        assert_eq!(
            frame_sources(&policy),
            [YOUTUBE, SANDBOX, QUIZ_ORIGIN],
            "{page}"
        );
        assert!(!policy.contains(GAMES_ORIGIN), "revoked origin in {page}");
    }
    let (status, refused) = server
        .launch(
            &place,
            &developer,
            json!({ "activity_id": format!("app:{games}") }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "revoked app: {refused}");
    assert_eq!(code_of(&refused), UNAVAILABLE);

    let (status, paused) = server
        .configure(&developer, quiz, json!({ "enabled": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{paused}");
    assert_eq!(server.page_policy("/").await, UI_CONTENT_POLICY);
    let (status, resumed) = server
        .configure(&developer, quiz, json!({ "enabled": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{resumed}");
    assert_eq!(
        frame_sources(&server.page_policy("/").await),
        [YOUTUBE, SANDBOX, QUIZ_ORIGIN]
    );
    let (status, disabled) = server
        .patch(
            &format!("/admin/users/{}", developer.id),
            &admin,
            json!({ "is_disabled": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{disabled}");
    for page in pages {
        assert_eq!(
            server.page_policy(page).await,
            UI_CONTENT_POLICY,
            "a disabled owner takes the origin away: {page}"
        );
    }
    let _ = std::fs::remove_dir_all(&interface);
}
