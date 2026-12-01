use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::relay::{RelayDownlink, RelayKind, RelayUplink};
use rcord_server::config::{
    Config, HttpPolicy, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS,
};
use rcord_server::middleware::client_ip::{ProxySecret, PROXY_SECRET_HEADER};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Semaphore;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PROXY_SECRET: &str = "j47d-proxy-secret-for-the-realtime-tests";
const PASSWORD: &str = "j47d realtime battery staple";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_HEARTBEAT: u64 = 1;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;

static NEXT_WORKER: AtomicU8 = AtomicU8::new(170);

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
    ws: String,
    client: Client,
    state: AppState,
}

#[derive(Clone)]
struct Account {
    authorization: String,
    token: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j47d-realtime-unused");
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

async fn spawn_with(prepare: impl FnOnce(&mut AppState)) -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    let mut policy = HttpPolicy::default();
    policy.trusted_proxies = policy
        .trusted_proxies
        .with_secret(ProxySecret::parse(PROXY_SECRET).expect("proxy secret"));
    state.http = Arc::new(policy);
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    prepare(&mut state);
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
        ws: format!("ws://{addr}"),
        client: Client::new(),
        state,
    }
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        authorization: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(authorization) = authorization {
            request = request.header("Authorization", authorization);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .raw(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            token,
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
        self.raw(method, path, Some(&account.authorization), body)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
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

    async fn login(&self, username: &str) -> Account {
        let (status, body) = self
            .raw(
                Method::POST,
                "/auth/login",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "login {username}: {body}");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            token,
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn join_voice(&self, account: &Account, guild_id: Snowflake, channel_id: Snowflake) {
        let (status, joined) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild_id.to_string(), "channel_id": channel_id.to_string() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "voice join: {joined}");
    }

    fn voice_of(
        &self,
        account: &Account,
    ) -> Option<rcord_server::gateway::voice_state::VoiceState> {
        self.state
            .voice
            .get(rcord_proto::ids::UserId::from_u64(account.id.as_u64()))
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

    async fn channel_of(&self, owner: &Account, guild_id: Snowflake, kind: &str) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK, "{channels}");
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("a channel of that kind")
    }
}

async fn absent(socket: &mut Socket, event: &str, period: Duration) -> bool {
    let deadline = tokio::time::Instant::now() + period;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return true;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH && frame["t"] == event {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => return true,
        }
    }
}

async fn upgrade(server: &TestServer, path: &str, from: Option<&str>) -> Result<Socket, String> {
    let mut request = format!("{}{path}", server.ws)
        .into_client_request()
        .expect("websocket request");
    if let Some(address) = from {
        let headers = request.headers_mut();
        headers.insert("x-forwarded-for", address.parse().expect("address header"));
        headers.insert("x-forwarded-proto", "https".parse().expect("proto header"));
        headers.insert(
            PROXY_SECRET_HEADER,
            PROXY_SECRET.parse().expect("secret header"),
        );
    }
    connect_async(request)
        .await
        .map(|(socket, _)| socket)
        .map_err(|error| error.to_string())
}

async fn next_message(socket: &mut Socket) -> Option<Message> {
    tokio::time::timeout(FRAME_TIMEOUT, socket.next())
        .await
        .expect("websocket activity before timeout")
        .and_then(Result::ok)
}

async fn next_frame(socket: &mut Socket) -> Value {
    loop {
        match next_message(socket).await {
            Some(Message::Text(text)) => {
                return serde_json::from_str(&text).expect("gateway json");
            }
            Some(_) => {}
            None => panic!("gateway closed while a frame was expected"),
        }
    }
}

async fn close_code(socket: &mut Socket) -> Option<u16> {
    loop {
        match next_message(socket).await {
            Some(Message::Close(Some(frame))) => return Some(u16::from(frame.code)),
            Some(Message::Close(None)) | None => return None,
            Some(_) => {}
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

async fn send_op(socket: &mut Socket, op: u64, data: Value) {
    let frame = json!({ "op": op, "d": data });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("gateway send");
}

async fn hello(socket: &mut Socket) {
    assert_eq!(next_frame(socket).await["op"], OP_HELLO);
}

async fn eventually_identified(server: &TestServer, token: &str, from: Option<&str>) -> Socket {
    for _ in 0..40 {
        let Ok(mut socket) = upgrade(server, "/gateway", from).await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        hello(&mut socket).await;
        send_op(&mut socket, OP_IDENTIFY, json!({ "token": token })).await;
        loop {
            match next_message(&mut socket).await {
                Some(Message::Text(text)) => {
                    let frame: Value = serde_json::from_str(&text).expect("gateway json");
                    if frame["op"] == OP_DISPATCH && frame["t"] == "READY" {
                        return socket;
                    }
                }
                Some(Message::Close(_)) | None => break,
                Some(_) => {}
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the gateway never admitted the socket again");
}

async fn identified(server: &TestServer, token: &str, from: Option<&str>) -> Socket {
    let mut socket = upgrade(server, "/gateway", from)
        .await
        .expect("gateway upgrade");
    hello(&mut socket).await;
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": token })).await;
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

#[tokio::test]
async fn anonymous_sockets_wait_in_a_per_network_lobby_and_never_take_live_seats() {
    let server = spawn_with(|state| {
        state.ws_connections = Arc::new(Semaphore::new(2));
    })
    .await;
    let alice = server.register("alice47r").await;
    let bob = server.register("bob47r").await;
    let carol = server.register("carol47r").await;

    let mut idle = Vec::new();
    let mut refused = None;
    for attempt in 0..12 {
        match upgrade(&server, "/gateway", None).await {
            Ok(socket) => idle.push(socket),
            Err(error) => {
                refused = Some((attempt, error));
                break;
            }
        }
    }
    let (attempt, error) = refused.expect("one network cannot hold more than its lobby");
    assert_eq!(attempt, 8, "eight anonymous sockets per network");
    assert!(error.contains("503"), "{error}");
    let relay = upgrade(&server, "/api/v1/voice/relay", None).await;
    assert!(relay.is_err(), "the relay shares the same lobby");

    let mut first = identified(&server, &alice.token, Some("203.0.113.10")).await;
    let _second = identified(&server, &bob.token, Some("203.0.113.11")).await;
    let mut third = upgrade(&server, "/gateway", Some("203.0.113.12"))
        .await
        .expect("a fresh network still enters the lobby");
    hello(&mut third).await;
    send_op(&mut third, OP_IDENTIFY, json!({ "token": carol.token })).await;
    assert_eq!(
        close_code(&mut third).await,
        Some(1013),
        "live seats are only spent once identified"
    );

    first.close(None).await.expect("close");
    drop(first);
    let _carol = eventually_identified(&server, &carol.token, Some("203.0.113.12")).await;

    let mut stale = idle.pop().expect("an idle socket");
    hello(&mut stale).await;
    let farewell = next_frame(&mut stale).await;
    assert_eq!(
        farewell["op"], 9,
        "an anonymous socket is dropped after the deadline"
    );
    drop(idle);
    let mut admitted = false;
    for _ in 0..40 {
        if upgrade(&server, "/gateway", None).await.is_ok() {
            admitted = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        admitted,
        "the lobby frees its seats once anonymous sockets are dropped"
    );
}

#[tokio::test]
async fn one_account_cannot_hoard_gateway_sockets() {
    let server = spawn_with(|_| {}).await;
    let alice = server.register("alice47s").await;
    let mut held = Vec::new();
    for _ in 0..16 {
        held.push(identified(&server, &alice.token, None).await);
    }
    let mut extra = upgrade(&server, "/gateway", None).await.expect("upgrade");
    hello(&mut extra).await;
    send_op(&mut extra, OP_IDENTIFY, json!({ "token": alice.token })).await;
    assert_eq!(close_code(&mut extra).await, Some(4014));
    let user = rcord_proto::ids::UserId::from_u64(alice.id.as_u64());
    assert_eq!(server.state.ws_accounts.held(user), 16);
    if let Some(mut released) = held.pop() {
        released.close(None).await.expect("close");
    }
    held.push(eventually_identified(&server, &alice.token, None).await);
    assert_eq!(server.state.ws_accounts.held(user), 16);
}

#[tokio::test]
async fn gateway_frames_are_metered_before_they_are_parsed() {
    let server = spawn_with(|_| {}).await;
    let mut socket = upgrade(&server, "/gateway", None).await.expect("upgrade");
    hello(&mut socket).await;
    for _ in 0..9 {
        if socket
            .send(Message::Text("{\"op\":99}".to_string().into()))
            .await
            .is_err()
        {
            break;
        }
    }
    assert_eq!(close_code(&mut socket).await, Some(4008));
}

#[tokio::test]
async fn an_identified_human_keeps_a_generous_frame_budget() {
    let server = spawn_with(|_| {}).await;
    let alice = server.register("alice47t").await;
    let mut socket = identified(&server, &alice.token, None).await;
    for _ in 0..200 {
        send_op(&mut socket, OP_HEARTBEAT, json!(null)).await;
    }
    let mut acks = 0;
    while acks < 200 {
        let frame = next_frame(&mut socket).await;
        if frame["op"] == 11 {
            acks += 1;
        }
    }
    let (status, me) = server.get("/users/@me", &alice).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(
        server
            .state
            .ws_accounts
            .held(rcord_proto::ids::UserId::from_u64(alice.id.as_u64())),
        1
    );
}

#[tokio::test]
async fn a_lagging_session_reconnects_and_resumes_from_a_fresh_snapshot() {
    let server = spawn_with(|state| {
        state.events = rcord_server::state::EventBus::new(8, Arc::clone(&state.access));
    })
    .await;
    let alice = server.register("alice47u").await;
    let bob = server.register("bob47u").await;
    let guild_id = server.create_guild(&alice, "Retard", &[&bob]).await;
    let general = server.channel_of(&alice, guild_id, "text").await;
    let mut socket = upgrade(&server, "/gateway", None).await.expect("upgrade");
    hello(&mut socket).await;
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": alice.token })).await;
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    let session_id = ready["session_id"]
        .as_str()
        .expect("session id")
        .to_string();
    let alice_id = rcord_proto::ids::UserId::from_u64(alice.id.as_u64());
    for index in 0..200 {
        let _ = server
            .state
            .events
            .send(rcord_server::gateway::dispatcher::GatewayEvent::user(
                alice_id,
                "J47D_FLOOD",
                json!({ "index": index }),
            ));
    }
    let mut last_seq = 0;
    let mut reconnect = false;
    loop {
        match next_message(&mut socket).await {
            Some(Message::Text(text)) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if let Some(seq) = frame["s"].as_u64() {
                    last_seq = seq;
                }
                if frame["op"] == 7 {
                    reconnect = true;
                }
            }
            Some(Message::Close(Some(frame))) => {
                assert_eq!(u16::from(frame.code), 4010);
                break;
            }
            Some(_) => {}
            None => break,
        }
    }
    assert!(reconnect, "the lagging socket is asked to reconnect");

    let mut resumed = upgrade(&server, "/gateway", None).await.expect("upgrade");
    hello(&mut resumed).await;
    send_op(
        &mut resumed,
        6,
        json!({ "token": alice.token, "session_id": session_id, "seq": last_seq }),
    )
    .await;
    let fresh = next_frame(&mut resumed).await;
    assert_eq!(fresh["t"], "READY", "a fresh snapshot comes first: {fresh}");
    assert_eq!(fresh["d"]["session_id"], session_id.as_str());
    assert!(fresh["d"]["guilds"]
        .as_array()
        .expect("guilds")
        .iter()
        .any(|guild| guild["id"].snowflake() == Some(guild_id)));
    dispatch_where(&mut resumed, "RESUMED", |_| true).await;
    let (status, sent) = server
        .post(
            &format!("/channels/{general}/messages"),
            &bob,
            json!({ "content": "toujours là" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let created = dispatch_where(&mut resumed, "MESSAGE_CREATE", |data| {
        data["content"] == "toujours là"
    })
    .await;
    assert_eq!(created["channel_id"].snowflake(), Some(general));
}

#[tokio::test]
async fn one_status_change_sends_one_presence_per_watcher_whatever_the_shared_guilds() {
    let server = spawn_with(|_| {}).await;
    let alice = server.register("alice47v").await;
    let bob = server.register("bob47v").await;
    let mut guilds = Vec::new();
    for name in ["Un", "Deux", "Trois"] {
        guilds.push(server.create_guild(&alice, name, &[&bob]).await);
    }
    let mut watcher = identified(&server, &bob.token, None).await;
    let _alice_socket = identified(&server, &alice.token, None).await;
    dispatch_where(&mut watcher, "PRESENCE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(alice.id)
    })
    .await;
    assert!(
        absent(&mut watcher, "PRESENCE_UPDATE", Duration::from_millis(400)).await,
        "arrival is announced once"
    );
    let (status, body) = server
        .put("/users/@me/status", &alice, json!({ "status": "dnd" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let update = dispatch_where(&mut watcher, "PRESENCE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(alice.id)
    })
    .await;
    assert_eq!(update["status"], "dnd");
    let shared = update["guild_id"].snowflake().expect("a shared guild");
    assert!(guilds.contains(&shared));
    assert!(
        absent(&mut watcher, "PRESENCE_UPDATE", Duration::from_millis(400)).await,
        "no copy per shared guild"
    );
}

struct Relay {
    socket: Socket,
    controls: Vec<Value>,
    frames: Vec<Vec<u8>>,
    closed: bool,
}

impl Relay {
    async fn open(server: &TestServer, account: &Account) -> Relay {
        let mut socket = upgrade(server, "/api/v1/voice/relay", None)
            .await
            .expect("relay upgrade");
        socket
            .send(Message::Text(
                json!({ "op": "hello", "token": account.token, "webrtc": false })
                    .to_string()
                    .into(),
            ))
            .await
            .expect("relay hello");
        let mut relay = Relay {
            socket,
            controls: Vec::new(),
            frames: Vec::new(),
            closed: false,
        };
        let ready = relay.control("ready").await;
        assert_eq!(ready["user_id"].snowflake(), Some(account.id));
        relay
    }

    async fn pump(&mut self, wait: Duration) -> bool {
        if self.closed {
            return false;
        }
        match tokio::time::timeout(wait, self.socket.next()).await {
            Err(_) => false,
            Ok(Some(Ok(Message::Text(text)))) => {
                self.controls
                    .push(serde_json::from_str(&text).expect("control json"));
                true
            }
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                self.frames.push(bytes.to_vec());
                true
            }
            Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) => {
                self.closed = true;
                false
            }
            Ok(Some(Ok(_))) => true,
        }
    }

    async fn control(&mut self, op: &str) -> Value {
        let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
        loop {
            if let Some(index) = self.controls.iter().position(|message| message["op"] == op) {
                return self.controls.remove(index);
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(!left.is_zero() && !self.closed, "no {op} message");
            self.pump(left).await;
        }
    }

    async fn say(&mut self, message: Value) {
        let _ = self
            .socket
            .send(Message::Text(message.to_string().into()))
            .await;
    }

    async fn push(&mut self, kind: RelayKind, stamp: u64, payload: &[u8]) {
        let frame = RelayUplink {
            kind,
            flags: 0,
            timestamp_us: stamp,
            payload,
        }
        .encode();
        let _ = self.socket.send(Message::Binary(frame.into())).await;
    }

    async fn heard(&mut self, wait: Duration) -> Option<(RelayKind, Vec<u8>)> {
        let deadline = tokio::time::Instant::now() + wait;
        loop {
            if !self.frames.is_empty() {
                let frame = self.frames.remove(0);
                let heard = RelayDownlink::parse(&frame).expect("downlink");
                return Some((heard.kind, heard.payload.to_vec()));
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() || self.closed {
                return None;
            }
            self.pump(left).await;
        }
    }

    async fn closes_within(&mut self, wait: Duration) -> bool {
        let deadline = tokio::time::Instant::now() + wait;
        while !self.closed {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() {
                return false;
            }
            self.pump(left).await;
        }
        true
    }
}

const OPUS_20MS: [u8; 3] = [0xF8, 0xFF, 0xFE];
const QUIET: Duration = Duration::from_millis(700);

async fn voice_room(
    server: &TestServer,
    owner: &Account,
    guests: &[&Account],
) -> (Snowflake, Snowflake) {
    let guild_id = server.create_guild(owner, "Salon vocal", guests).await;
    let channel_id = server.channel_of(owner, guild_id, "voice").await;
    (guild_id, channel_id)
}

#[tokio::test]
async fn a_member_denied_speak_is_suppressed_in_the_relay_until_the_deny_is_lifted() {
    let server = spawn_with(|_| {}).await;
    let alice = server.register("alice47w").await;
    let bob = server.register("bob47w").await;
    let (guild_id, channel_id) = voice_room(&server, &alice, &[&bob]).await;
    const SPEAK: u64 = 1 << 4;
    let (status, body) = server
        .put(
            &format!("/channels/{channel_id}/overwrites/{guild_id}"),
            &alice,
            json!({ "target_kind": "role", "allow": 0, "deny": SPEAK }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut watcher = identified(&server, &alice.token, None).await;
    server.join_voice(&alice, guild_id, channel_id).await;
    server.join_voice(&bob, guild_id, channel_id).await;
    let seen = dispatch_where(&mut watcher, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && data["channel_id"].is_string()
    })
    .await;
    assert_eq!(
        seen["suppress"], true,
        "peers learn bob cannot speak: {seen}"
    );
    let state = server.voice_of(&bob).expect("bob is seated");
    assert!(state.speak_denied && state.muted());
    assert!(
        !server.voice_of(&alice).expect("alice").speak_denied,
        "the owner speaks"
    );

    let mut alice_relay = Relay::open(&server, &alice).await;
    let mut bob_relay = Relay::open(&server, &bob).await;
    bob_relay.push(RelayKind::Audio, 1_000, &OPUS_20MS).await;
    assert!(
        alice_relay.heard(QUIET).await.is_none(),
        "bob's voice stays out"
    );
    alice_relay.push(RelayKind::Audio, 2_000, &OPUS_20MS).await;
    assert_eq!(
        bob_relay.heard(FRAME_TIMEOUT).await.map(|heard| heard.0),
        Some(RelayKind::Audio)
    );

    let (status, body) = server
        .delete(
            &format!("/channels/{channel_id}/overwrites/{guild_id}"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let lifted = dispatch_where(&mut watcher, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(bob.id) && data.get("suppress").is_none()
    })
    .await;
    assert!(lifted["channel_id"].is_string());
    assert!(!server.voice_of(&bob).expect("bob").speak_denied);
    tokio::time::sleep(Duration::from_millis(600)).await;
    bob_relay.push(RelayKind::Audio, 3_000, &OPUS_20MS).await;
    assert_eq!(
        alice_relay.heard(FRAME_TIMEOUT).await.map(|heard| heard.0),
        Some(RelayKind::Audio),
        "once allowed again, bob is heard"
    );
}

#[tokio::test]
async fn revoking_a_session_drops_the_voice_and_relay_it_opened() {
    let server = spawn_with(|_| {}).await;
    let alice = server.register("alice47x").await;
    let stolen = server.login("alice47x").await;
    let (guild_id, channel_id) = voice_room(&server, &alice, &[]).await;
    let _gateway = identified(&server, &stolen.token, None).await;
    server.join_voice(&stolen, guild_id, channel_id).await;
    let mut relay = Relay::open(&server, &stolen).await;
    assert!(server.voice_of(&alice).is_some());
    let (status, listed) = server.get("/auth/sessions", &alice).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let foreign = listed
        .as_array()
        .expect("sessions")
        .iter()
        .find(|session| session["current"] == false)
        .and_then(|session| session["id"].snowflake())
        .expect("the stolen session");
    let _own_gateway = identified(&server, &alice.token, None).await;
    let (status, body) = server
        .delete(&format!("/auth/sessions/{foreign}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert!(
        relay.closes_within(Duration::from_secs(3)).await,
        "the relay of the revoked session is closed"
    );
    assert!(server.voice_of(&alice).is_none(), "the voice seat is gone");

    server.join_voice(&alice, guild_id, channel_id).await;
    let other = server.login("alice47x").await;
    let (status, body) = server.post("/auth/logout", &other, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(
        server.voice_of(&alice).is_some(),
        "logging another session out keeps the voice of the live one"
    );
    let (status, body) = server.post("/auth/logout", &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut gone = false;
    for _ in 0..30 {
        if server.voice_of(&alice).is_none() {
            gone = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(gone, "logging out leaves the voice of that session");
}

#[tokio::test]
async fn relay_control_floods_and_forged_audio_are_refused() {
    let server = spawn_with(|_| {}).await;
    let alice = server.register("alice47y").await;
    let bob = server.register("bob47y").await;
    let (guild_id, channel_id) = voice_room(&server, &alice, &[&bob]).await;
    server.join_voice(&alice, guild_id, channel_id).await;
    server.join_voice(&bob, guild_id, channel_id).await;
    let mut alice_relay = Relay::open(&server, &alice).await;
    let mut bob_relay = Relay::open(&server, &bob).await;
    bob_relay.push(RelayKind::Audio, 1, &[0x02]).await;
    assert!(
        alice_relay.heard(QUIET).await.is_none(),
        "not an Opus packet"
    );
    bob_relay.push(RelayKind::Audio, 2, &OPUS_20MS).await;
    assert!(alice_relay.heard(FRAME_TIMEOUT).await.is_some());
    for index in 0..200u64 {
        bob_relay
            .push(RelayKind::Audio, 10 + index, &OPUS_20MS)
            .await;
    }
    let mut heard = 0;
    while alice_relay.heard(QUIET).await.is_some() {
        heard += 1;
    }
    assert!(
        heard < 200,
        "a burst is capped at a voice rate, {heard} frames relayed"
    );
    assert!(
        heard >= 50,
        "a normal voice still passes, {heard} frames relayed"
    );
    for index in 0..60 {
        bob_relay
            .say(json!({ "op": "status", "webrtc": index % 2 == 0 }))
            .await;
    }
    assert!(
        bob_relay.closes_within(Duration::from_secs(3)).await,
        "a control flood closes the relay"
    );
    assert!(!alice_relay.closed);
}

#[tokio::test]
async fn a_server_mute_also_silences_screen_audio_but_a_self_mute_does_not() {
    let server = spawn_with(|_| {}).await;
    let alice = server.register("alice47z").await;
    let bob = server.register("bob47z").await;
    let carol = server.register("carol47z").await;
    let (guild_id, channel_id) = voice_room(&server, &alice, &[&bob, &carol]).await;
    const STREAM: u64 = 1 << 14;
    const EVERYONE: u64 = 1 | (1 << 1) | (1 << 3) | (1 << 4) | (1 << 12) | (1 << 13);
    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/roles/{guild_id}"),
            &alice,
            json!({ "permissions": EVERYONE | STREAM }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    for account in [&alice, &bob, &carol] {
        server.join_voice(account, guild_id, channel_id).await;
    }
    let (status, body) = server
        .patch("/voice/state", &bob, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut bob_relay = Relay::open(&server, &bob).await;
    let mut carol_relay = Relay::open(&server, &carol).await;
    carol_relay
        .say(json!({ "op": "watch", "streams": [{ "user_id": bob.id, "source": "screen" }] }))
        .await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    bob_relay.push(RelayKind::ScreenAudio, 1, &OPUS_20MS).await;
    assert_eq!(
        carol_relay.heard(FRAME_TIMEOUT).await.map(|heard| heard.0),
        Some(RelayKind::ScreenAudio)
    );
    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_mute": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    tokio::time::sleep(Duration::from_millis(600)).await;
    bob_relay.push(RelayKind::ScreenAudio, 2, &OPUS_20MS).await;
    assert!(
        carol_relay.heard(QUIET).await.is_none(),
        "the mute covers screen audio"
    );
    let (status, body) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_mute": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let mut bob_gateway = identified(&server, &bob.token, None).await;
    send_op(
        &mut bob_gateway,
        4,
        json!({
            "guild_id": guild_id.to_string(),
            "channel_id": channel_id.to_string(),
            "self_mute": true,
            "self_deaf": false,
            "self_stream": true,
            "self_video": false
        }),
    )
    .await;
    let mut muted = false;
    for _ in 0..30 {
        if server.voice_of(&bob).is_some_and(|state| state.self_mute) {
            muted = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(muted, "bob muted himself");
    tokio::time::sleep(Duration::from_millis(600)).await;
    bob_relay.push(RelayKind::ScreenAudio, 3, &OPUS_20MS).await;
    assert_eq!(
        carol_relay.heard(FRAME_TIMEOUT).await.map(|heard| heard.0),
        Some(RelayKind::ScreenAudio),
        "muting oneself keeps the shared screen audible"
    );
}
