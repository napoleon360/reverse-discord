use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::relay::{RelayDownlink, RelayKind, RelayUplink, RELAY_FLAG_KEYFRAME};
use rcord_proto::voice::{
    SfuCommand, SfuParticipantStatus, SfuReply, StreamQuality, VideoSource, VoiceTokenClaims,
};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{watch as gate, Notify};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "correct horse battery";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const MEDIA_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const VIDEO_INTERVAL: Duration = Duration::from_millis(33);
const SHORT_RING: Duration = Duration::from_millis(3_000);
const LONG_RING: Duration = Duration::from_secs(45);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_VOICE_STATE_UPDATE: u64 = 4;
const OP_HELLO: u64 = 10;
const SIMULCAST: [&str; 3] = ["low", "mid", "high"];

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

fn ids(value: &Value) -> Vec<Snowflake> {
    value
        .as_array()
        .expect("id list")
        .iter()
        .filter_map(JsonId::snowflake)
        .collect()
}

fn participant_ids(call: &Value) -> Vec<Snowflake> {
    call["participants"]
        .as_array()
        .expect("participants")
        .iter()
        .filter_map(|entry| entry["user_id"].snowflake())
        .collect()
}

fn participant(call: &Value, user_id: Snowflake) -> Value {
    call["participants"]
        .as_array()
        .expect("participants")
        .iter()
        .find(|entry| entry["user_id"].snowflake() == Some(user_id))
        .cloned()
        .expect("participant entry")
}

struct TestServer {
    http: String,
    gateway: String,
    relay: String,
    client: Client,
}

struct Account {
    token: String,
    id: Snowflake,
}

async fn spawn_sfu() -> SocketAddr {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let control_addr = control.local_addr().expect("control address");
    tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        Engine::new(SECRET, candidate),
        SECRET.to_owned(),
    ));
    control_addr
}

fn test_config(voice_control_addr: Option<SocketAddr>) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j10-unused");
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
        voice_control_addr: voice_control_addr.map(|addr| addr.to_string()),
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(voice_control_addr: Option<SocketAddr>, ring: Duration) -> TestServer {
    let config = test_config(voice_control_addr);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.call_ring_timeout = ring;
    let worker = crate::common::next_worker();
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    let app = rcord_server::app::router(state);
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
        relay: format!("ws://{addr}/api/v1/voice/relay"),
        client: Client::new(),
    }
}

impl TestServer {
    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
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
            .bearer_auth(&account.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn put(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, None).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        let (status, body) = self
            .post("/friends", left, json!({ "user_id": right.id }))
            .await;
        assert_eq!(status, StatusCode::OK, "friend request: {body}");
        let (status, body) = self.put(&format!("/friends/{}", left.id), right).await;
        assert_eq!(status, StatusCode::OK, "friend accept: {body}");
    }

    async fn open_dm(&self, owner: &Account, others: &[&Account]) -> Snowflake {
        let recipients: Vec<Snowflake> = others.iter().map(|other| other.id).collect();
        let (status, dm) = self
            .post("/dms", owner, json!({ "recipient_ids": recipients }))
            .await;
        assert_eq!(status, StatusCode::OK, "open dm: {dm}");
        dm["id"].snowflake().expect("dm id")
    }

    async fn join_dm(&self, account: &Account, dm_id: Snowflake) -> (StatusCode, Value) {
        self.post("/voice/join", account, json!({ "dm_id": dm_id }))
            .await
    }

    async fn ring(&self, account: &Account, dm_id: Snowflake) -> (StatusCode, Value) {
        self.post(&format!("/dms/{dm_id}/call/ring"), account, json!({}))
            .await
    }

    async fn decline(&self, account: &Account, dm_id: Snowflake) -> (StatusCode, Value) {
        self.post(&format!("/dms/{dm_id}/call/decline"), account, json!({}))
            .await
    }

    async fn leave(&self, account: &Account) {
        let (status, body) = self.post("/voice/leave", account, json!({})).await;
        assert_eq!(status, StatusCode::OK, "leave: {body}");
    }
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

async fn about(socket: &mut Socket, event: &str, dm_id: Snowflake) -> Value {
    dispatch_where(socket, event, |data| {
        data["dm_id"].snowflake() == Some(dm_id)
    })
    .await
}

async fn voice_state_where(
    socket: &mut Socket,
    user_id: Snowflake,
    check: impl Fn(&Value) -> bool,
) -> Value {
    dispatch_where(socket, "VOICE_STATE_UPDATE", |data| {
        data["user_id"].snowflake() == Some(user_id) && check(data)
    })
    .await
}

async fn hears_nothing_about(socket: &mut Socket, dm_id: Snowflake) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return true;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["d"]["dm_id"].snowflake() == Some(dm_id) {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => {}
            Err(_) | Ok(_) => return true,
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

async fn identify(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = dispatch_where(&mut socket, "READY", |_| true).await;
    (socket, ready)
}

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    identify(server, account).await.0
}

struct Relay {
    socket: Socket,
    controls: VecDeque<Value>,
    frames: VecDeque<Vec<u8>>,
    closed: bool,
}

impl Relay {
    async fn open(server: &TestServer, account: &Account) -> Relay {
        let (mut socket, _) = connect_async(&server.relay).await.expect("relay upgrade");
        let hello = json!({ "op": "hello", "token": account.token });
        socket
            .send(Message::Text(hello.to_string().into()))
            .await
            .expect("hello");
        Relay {
            socket,
            controls: VecDeque::new(),
            frames: VecDeque::new(),
            closed: false,
        }
    }

    async fn pump(&mut self, wait: Duration) -> bool {
        if self.closed {
            return false;
        }
        match tokio::time::timeout(wait, self.socket.next()).await {
            Err(_) => false,
            Ok(Some(Ok(Message::Text(text)))) => {
                self.controls
                    .push_back(serde_json::from_str(&text).expect("control json"));
                true
            }
            Ok(Some(Ok(Message::Binary(bytes)))) => {
                self.frames.push_back(bytes.to_vec());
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
            if let Some(at) = self.controls.iter().position(|message| message["op"] == op) {
                let found = self.controls.remove(at).expect("queued control");
                self.controls.drain(..at);
                return found;
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(
                !left.is_zero() && !self.closed,
                "no {op} message, got {:?}",
                self.controls
            );
            self.pump(left).await;
        }
    }

    async fn say(&mut self, message: Value) {
        self.socket
            .send(Message::Text(message.to_string().into()))
            .await
            .expect("control message");
    }

    async fn push(&mut self, kind: RelayKind, flags: u8, stamp: u64, payload: &[u8]) {
        let frame = RelayUplink {
            kind,
            flags,
            timestamp_us: stamp,
            payload,
        }
        .encode();
        self.socket
            .send(Message::Binary(frame.into()))
            .await
            .expect("media frame");
    }

    async fn media(&mut self) -> (RelayKind, Snowflake, u64, Vec<u8>) {
        let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
        loop {
            if let Some(frame) = self.frames.pop_front() {
                let heard = RelayDownlink::parse(&frame).expect("downlink frame");
                return (
                    heard.kind,
                    heard.sender,
                    heard.timestamp_us,
                    heard.payload.to_vec(),
                );
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(!left.is_zero() && !self.closed, "no media frame");
            self.pump(left).await;
        }
    }

    async fn ended(&mut self) -> bool {
        let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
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

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

#[tokio::test]
async fn direct_calls_ring_the_recipient_share_video_by_relay_and_refuse_strangers() {
    let server = spawn_server(None, LONG_RING).await;
    let alice = server.register("alice_call").await;
    let bob = server.register("bob_call").await;
    let carol = server.register("carol_call").await;
    server.befriend(&alice, &bob).await;
    let dm_id = server.open_dm(&alice, &[&bob]).await;
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;

    let (status, refused) = server.join_dm(&carol, dm_id).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, _) = server.ring(&carol, dm_id).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.decline(&carol, dm_id).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for body in [json!({}), json!({ "dm_id": dm_id, "guild_id": dm_id })] {
        let (status, refused) = server.post("/voice/join", &alice, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    }
    let (status, refused) = server.ring(&alice, dm_id).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    let (status, joined) = server.join_dm(&alice, dm_id).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert!(joined["guild_id"].is_null());
    assert_eq!(joined["dm_id"].snowflake(), Some(dm_id));
    assert_eq!(joined["channel_id"].snowflake(), Some(dm_id));
    assert_eq!(joined["mode"], "p2p");
    assert!(ids(&joined["participants"]).is_empty());
    let claims = VoiceTokenClaims::decode_verified(
        joined["token"].as_str().expect("voice token"),
        SECRET,
        unix_now(),
    )
    .expect("signed token");
    assert_eq!(claims.guild_id, None);
    assert_eq!(claims.channel_id, dm_id);

    let seen = voice_state_where(&mut bob_ws, alice.id, |data| {
        data["dm_id"].snowflake() == Some(dm_id)
    })
    .await;
    assert!(seen["guild_id"].is_null());
    assert_eq!(seen["channel_id"].snowflake(), Some(dm_id));
    let ringing = about(&mut bob_ws, "CALL_RINGING", dm_id).await;
    assert_eq!(ringing["caller_id"].snowflake(), Some(alice.id));
    assert_eq!(ids(&ringing["ringing"]), [bob.id]);
    assert_eq!(participant_ids(&ringing), [alice.id]);
    about(&mut alice_ws, "CALL_RINGING", dm_id).await;
    assert!(hears_nothing_about(&mut carol_ws, dm_id).await);

    let (_late_ws, ready) = identify(&server, &bob).await;
    let calls = ready["calls"].as_array().expect("ready calls");
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0]["dm_id"].snowflake(), Some(dm_id));
    assert_eq!(ids(&calls[0]["ringing"]), [bob.id]);
    assert!(ready["voice_states"]
        .as_array()
        .expect("ready voice states")
        .iter()
        .any(|state| state["user_id"].snowflake() == Some(alice.id)
            && state["dm_id"].snowflake() == Some(dm_id)));
    let (_, stranger_ready) = identify(&server, &carol).await;
    assert!(stranger_ready["calls"]
        .as_array()
        .expect("calls")
        .is_empty());

    let (status, answered) = server.join_dm(&bob, dm_id).await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    assert_eq!(ids(&answered["participants"]), [alice.id]);
    let update = dispatch_where(&mut alice_ws, "CALL_UPDATE", |data| {
        data["dm_id"].snowflake() == Some(dm_id) && participant_ids(data).len() == 2
    })
    .await;
    assert!(ids(&update["ringing"]).is_empty());

    let (status, live) = server
        .patch(
            "/voice/state",
            &bob,
            json!({ "self_stream": true, "self_video": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{live}");
    assert_eq!(live["self_stream"], true);
    assert_eq!(live["self_video"], true);
    assert_eq!(live["dm_id"].snowflake(), Some(dm_id));
    let update = dispatch_where(&mut alice_ws, "CALL_UPDATE", |data| {
        data["dm_id"].snowflake() == Some(dm_id) && participant(data, bob.id)["self_stream"] == true
    })
    .await;
    assert_eq!(participant(&update, bob.id)["self_video"], true);

    send_op(
        &mut alice_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "dm_id": dm_id, "self_mute": true, "self_video": true }),
    )
    .await;
    let muted = voice_state_where(&mut bob_ws, alice.id, |data| data["self_mute"] == true).await;
    assert_eq!(muted["self_video"], true);
    assert_eq!(muted["dm_id"].snowflake(), Some(dm_id));

    let mut alice_relay = Relay::open(&server, &alice).await;
    let mut bob_relay = Relay::open(&server, &bob).await;
    assert_eq!(
        alice_relay.control("ready").await["channel_id"].snowflake(),
        Some(dm_id)
    );
    bob_relay.control("ready").await;
    alice_relay
        .say(json!({ "op": "watch", "streams": [{ "user_id": bob.id, "source": "screen" }] }))
        .await;
    bob_relay.control("demand").await;
    tokio::time::sleep(QUIET).await;
    bob_relay
        .push(RelayKind::Screen, RELAY_FLAG_KEYFRAME, 11, &[1, 2, 3])
        .await;
    let (kind, sender, stamp, payload) = alice_relay.media().await;
    assert_eq!(kind, RelayKind::Screen);
    assert_eq!(sender, bob.id);
    assert_eq!(stamp, 11);
    assert_eq!(payload, [1, 2, 3]);
    alice_relay
        .say(json!({ "op": "status", "webrtc": false }))
        .await;
    assert_eq!(bob_relay.control("demand").await["audio"], true);
    bob_relay.push(RelayKind::Audio, 0, 12, &[7, 7]).await;
    let (kind, sender, stamp, _) = alice_relay.media().await;
    assert_eq!(kind, RelayKind::Audio);
    assert_eq!(sender, bob.id);
    assert_eq!(stamp, 12);
    bob_relay
        .say(json!({ "op": "watch", "streams": [{ "user_id": alice.id, "source": "camera" }] }))
        .await;
    while alice_relay.control("demand").await["camera"] != true {}
    alice_relay
        .push(RelayKind::Camera, RELAY_FLAG_KEYFRAME, 21, &[4, 5])
        .await;
    let (kind, sender, stamp, payload) = bob_relay.media().await;
    assert_eq!(kind, RelayKind::Camera);
    assert_eq!(sender, alice.id);
    assert_eq!(stamp, 21);
    assert_eq!(payload, [4, 5]);
    let mut stranger_relay = Relay::open(&server, &carol).await;
    assert_eq!(
        stranger_relay.control("error").await["message"],
        "not in a voice channel"
    );

    server.leave(&bob).await;
    assert!(bob_relay.ended().await);
    let update = dispatch_where(&mut alice_ws, "CALL_UPDATE", |data| {
        data["dm_id"].snowflake() == Some(dm_id) && participant_ids(data) == [alice.id]
    })
    .await;
    assert_eq!(update["caller_id"].snowflake(), Some(alice.id));
    server.leave(&alice).await;
    let ended = about(&mut bob_ws, "CALL_ENDED", dm_id).await;
    assert_eq!(ended["reason"], "left");
    assert!(alice_relay.ended().await);
}

#[tokio::test]
async fn group_calls_survive_declines_and_unanswered_or_blocked_calls_end() {
    let server = spawn_server(None, SHORT_RING).await;
    let alice = server.register("alice_group").await;
    let bob = server.register("bob_group").await;
    let carol = server.register("carol_group").await;
    let dave = server.register("dave_group").await;
    server.befriend(&alice, &bob).await;
    server.befriend(&alice, &carol).await;
    let group = server.open_dm(&alice, &[&bob, &carol]).await;
    let mut alice_ws = connect_as(&server, &alice).await;
    let mut bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;
    let mut dave_ws = connect_as(&server, &dave).await;

    let (status, _) = server.join_dm(&dave, group).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, joined) = server.join_dm(&alice, group).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let ringing = about(&mut carol_ws, "CALL_RINGING", group).await;
    let mut expected = vec![bob.id, carol.id];
    expected.sort();
    assert_eq!(ids(&ringing["ringing"]), expected);

    let (status, declined) = server.decline(&bob, group).await;
    assert_eq!(status, StatusCode::OK, "{declined}");
    assert_eq!(ids(&declined["ringing"]), [carol.id]);
    assert_eq!(participant_ids(&declined), [alice.id]);
    let update = about(&mut bob_ws, "CALL_UPDATE", group).await;
    assert_eq!(ids(&update["ringing"]), [carol.id]);
    let update = about(&mut carol_ws, "CALL_UPDATE", group).await;
    assert_eq!(ids(&update["ringing"]), [carol.id]);

    let (status, declined) = server.decline(&carol, group).await;
    assert_eq!(status, StatusCode::OK, "{declined}");
    assert!(declined.is_null());
    let evicted = voice_state_where(&mut alice_ws, alice.id, |data| {
        data["channel_id"].is_null() && data["dm_id"].snowflake() == Some(group)
    })
    .await;
    assert!(evicted["guild_id"].is_null());
    let ended = about(&mut alice_ws, "CALL_ENDED", group).await;
    assert_eq!(ended["reason"], "declined");
    about(&mut bob_ws, "CALL_ENDED", group).await;
    assert!(hears_nothing_about(&mut dave_ws, group).await);

    let (status, _) = server.join_dm(&alice, group).await;
    assert_eq!(status, StatusCode::OK);
    let (status, answered) = server.join_dm(&bob, group).await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    assert_eq!(ids(&answered["participants"]), [alice.id]);
    let silenced = dispatch_where(&mut carol_ws, "CALL_UPDATE", |data| {
        data["dm_id"].snowflake() == Some(group)
            && participant_ids(data).len() == 2
            && ids(&data["ringing"]).is_empty()
    })
    .await;
    assert_eq!(silenced["caller_id"].snowflake(), Some(alice.id));
    let (status, rung) = server.ring(&alice, group).await;
    assert_eq!(status, StatusCode::OK, "{rung}");
    assert_eq!(ids(&rung["ringing"]), [carol.id]);
    let again = about(&mut carol_ws, "CALL_RINGING", group).await;
    assert_eq!(ids(&again["ringing"]), [carol.id]);
    let (status, refused) = server.ring(&carol, group).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    server.leave(&bob).await;
    server.leave(&alice).await;
    let ended = about(&mut carol_ws, "CALL_ENDED", group).await;
    assert_eq!(ended["reason"], "left");

    let direct = server.open_dm(&alice, &[&bob]).await;
    let started = Instant::now();
    let (status, _) = server.join_dm(&alice, direct).await;
    assert_eq!(status, StatusCode::OK);
    let ended = about(&mut bob_ws, "CALL_ENDED", direct).await;
    assert_eq!(ended["reason"], "unanswered");
    assert!(started.elapsed() >= SHORT_RING);
    voice_state_where(&mut alice_ws, alice.id, |data| {
        data["channel_id"].is_null() && data["dm_id"].snowflake() == Some(direct)
    })
    .await;

    let (status, _) = server.join_dm(&alice, direct).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.join_dm(&bob, direct).await;
    assert_eq!(status, StatusCode::OK);
    let (status, blocked) = server
        .put(&format!("/friends/{}/block", alice.id), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked}");
    let ended = dispatch_where(&mut alice_ws, "CALL_ENDED", |data| {
        data["dm_id"].snowflake() == Some(direct) && data["reason"] == "blocked"
    })
    .await;
    assert_eq!(ended["reason"], "blocked");
    let (status, _) = server.join_dm(&alice, direct).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.ring(&alice, direct).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, idle) = server.decline(&alice, direct).await;
    assert_eq!(status, StatusCode::OK);
    assert!(idle.is_null());
    let (status, joined) = server.join_dm(&bob, group).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let ringing = about(&mut alice_ws, "CALL_RINGING", group).await;
    assert_eq!(ids(&ringing["ringing"]), [carol.id]);
    server.leave(&bob).await;
}

struct Peer {
    client: SfuClient,
    socket: UdpSocket,
    session: Option<String>,
}

impl Peer {
    async fn bind(user_id: Snowflake) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("client socket");
        let local = socket.local_addr().expect("client address");
        Self {
            client: SfuClient::new(user_id, local, Instant::now()),
            socket,
            session: None,
        }
    }

    fn service(&mut self) {
        let mut buf = [0u8; 2048];
        loop {
            let now = Instant::now();
            if self.client.next_timeout() <= now {
                self.client.timeout(now);
            }
            let socket = &self.socket;
            self.client.drain(&mut |destination, payload| {
                let _ = socket.try_send_to(payload, destination);
            });
            match self.socket.try_recv_from(&mut buf) {
                Ok((len, source)) => {
                    self.client.handle(Instant::now(), source, &buf[..len]);
                }
                Err(_) => return,
            }
        }
    }
}

async fn settle(peers: &mut [&mut Peer], until: impl Fn(&[&mut Peer]) -> bool) -> bool {
    let deadline = Instant::now() + MEDIA_TIMEOUT;
    while Instant::now() < deadline {
        for peer in peers.iter_mut() {
            peer.service();
        }
        if until(peers) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    until(peers)
}

async fn idle(peers: &mut [&mut Peer], period: Duration) {
    let deadline = Instant::now() + period;
    while Instant::now() < deadline {
        for peer in peers.iter_mut() {
            peer.service();
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

async fn show(
    peers: &mut [&mut Peer],
    publisher: usize,
    source: VideoSource,
    frames: &[(Option<&str>, Vec<u8>)],
) {
    let layers: Vec<(Option<&str>, &[u8])> = frames
        .iter()
        .map(|(rid, frame)| (*rid, frame.as_slice()))
        .collect();
    peers[publisher]
        .client
        .send_video(Instant::now(), source, &layers);
    let deadline = Instant::now() + VIDEO_INTERVAL;
    while Instant::now() < deadline {
        for peer in peers.iter_mut() {
            peer.service();
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

fn keyframe(tag: u8) -> Vec<u8> {
    let mut frame = vec![0x10, tag, 0x9d, 0x01, 0x2a];
    frame.resize(600, tag);
    frame
}

async fn negotiate(
    server: &TestServer,
    account: &Account,
    peer: &mut Peer,
    token: Option<&str>,
    sources: &[Snowflake],
) -> (StatusCode, Value) {
    let Some((sdp, subscriptions)) = peer.client.offer(sources) else {
        return (StatusCode::OK, Value::Null);
    };
    let body = json!({
        "token": token,
        "session": if token.is_some() { None } else { peer.session.clone() },
        "sdp": sdp,
        "subscriptions": serde_json::to_value(&subscriptions).expect("subscriptions"),
        "publications": serde_json::to_value(peer.client.publications()).expect("publications"),
    });
    let (status, answer) = server.post("/voice/sfu", account, body).await;
    if status == StatusCode::OK {
        assert!(peer
            .client
            .accept(answer["sdp"].as_str().expect("answer sdp")));
        peer.session = answer["session"].as_str().map(str::to_owned);
    }
    (status, answer)
}

async fn watch(
    server: &TestServer,
    account: &Account,
    peer: &mut Peer,
    sources: &[Snowflake],
    publisher: Snowflake,
    source: VideoSource,
    quality: StreamQuality,
) {
    let (status, answer) = if peer.client.watch(publisher, source, quality) {
        server
            .post(
                "/voice/sfu",
                account,
                json!({
                    "session": peer.session,
                    "subscriptions": serde_json::to_value(peer.client.subscriptions()).expect("subscriptions"),
                }),
            )
            .await
    } else {
        negotiate(server, account, peer, None, sources).await
    };
    assert_eq!(status, StatusCode::OK, "{answer}");
}

async fn enter_call(
    server: &TestServer,
    account: &Account,
    peer: &mut Peer,
    dm_id: Snowflake,
) -> Vec<Snowflake> {
    let (status, joined) = server.join_dm(account, dm_id).await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["mode"], "sfu", "{joined}");
    let token = joined["token"].as_str().expect("voice token").to_owned();
    let sources = ids(&joined["participants"]);
    let (status, answer) = negotiate(server, account, peer, Some(&token), &sources).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    sources
}

async fn sfu_status(control: SocketAddr) -> Vec<SfuParticipantStatus> {
    let reply =
        rcord_voice::sfu::request(control, SECRET, &SfuCommand::Status, Duration::from_secs(5))
            .await
            .expect("sfu status");
    match reply {
        SfuReply::Status { participants, .. } => participants,
        other => panic!("expected a status, got {other:?}"),
    }
}

#[tokio::test]
async fn dm_calls_carry_screens_and_cameras_through_the_sfu() {
    let control = spawn_sfu().await;
    let server = spawn_server(Some(control), LONG_RING).await;
    let alice = server.register("alice_sfu_call").await;
    let bob = server.register("bob_sfu_call").await;
    let carol = server.register("carol_sfu_call").await;
    server.befriend(&alice, &bob).await;
    let dm_id = server.open_dm(&alice, &[&bob]).await;
    let mut alice_ws = connect_as(&server, &alice).await;
    let _bob_ws = connect_as(&server, &bob).await;
    let _carol_ws = connect_as(&server, &carol).await;

    let (status, _) = server
        .post("/voice/sfu", &carol, json!({ "token": "x", "sdp": "v=0" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let mut a = Peer::bind(alice.id).await;
    let mut b = Peer::bind(bob.id).await;
    assert!(enter_call(&server, &alice, &mut a, dm_id).await.is_empty());
    assert_eq!(enter_call(&server, &bob, &mut b, dm_id).await, [alice.id]);
    let (status, answer) = negotiate(&server, &alice, &mut a, None, &[bob.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(
        settle(&mut [&mut a, &mut b], |peers| peers
            .iter()
            .all(|peer| peer.client.connected()))
        .await
    );

    let (status, live) = server
        .patch("/voice/state", &alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{live}");
    let (status, live) = server
        .patch("/voice/state", &bob, json!({ "self_video": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{live}");
    voice_state_where(&mut alice_ws, bob.id, |data| data["self_video"] == true).await;

    a.client.publish(VideoSource::Screen, &SIMULCAST);
    let (status, answer) = negotiate(&server, &alice, &mut a, None, &[bob.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    b.client.publish(VideoSource::Camera, &[]);
    let (status, answer) = negotiate(&server, &bob, &mut b, None, &[alice.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    idle(&mut [&mut a, &mut b], QUIET).await;
    watch(
        &server,
        &bob,
        &mut b,
        &[alice.id],
        alice.id,
        VideoSource::Screen,
        StreamQuality::Hd1080,
    )
    .await;
    watch(
        &server,
        &alice,
        &mut a,
        &[bob.id],
        bob.id,
        VideoSource::Camera,
        StreamQuality::Auto,
    )
    .await;
    let screen: Vec<(Option<&str>, Vec<u8>)> = SIMULCAST
        .iter()
        .zip(*b"LMH")
        .map(|(rid, tag)| (Some(*rid), keyframe(tag)))
        .collect();
    let camera = vec![(None, keyframe(b'C'))];
    for _ in 0..6 {
        show(&mut [&mut a, &mut b], 0, VideoSource::Screen, &screen).await;
        show(&mut [&mut a, &mut b], 1, VideoSource::Camera, &camera).await;
    }
    assert!(
        settle(&mut [&mut a, &mut b], |peers| {
            peers[1]
                .client
                .video_frames_from(alice.id, VideoSource::Screen)
                >= 2
                && peers[0]
                    .client
                    .video_frames_from(bob.id, VideoSource::Camera)
                    >= 2
        })
        .await,
        "screen and camera cross the SFU in a private call"
    );
    assert!(a
        .client
        .send_frame(Instant::now(), b"alice speaks in the call"));
    assert!(
        settle(&mut [&mut a, &mut b], |peers| peers[1]
            .client
            .frames_from(alice.id)
            > 0)
        .await
    );
    let statuses = sfu_status(control).await;
    let alice_status = statuses
        .iter()
        .find(|status| status.user_id == alice.id)
        .expect("alice in the SFU");
    let bob_status = statuses
        .iter()
        .find(|status| status.user_id == bob.id)
        .expect("bob in the SFU");
    assert_eq!(alice_status.channel_id, dm_id);
    assert_eq!(bob_status.channel_id, dm_id);
    assert!(alice_status.stream && !alice_status.video);
    assert!(bob_status.video && !bob_status.stream);
}

struct HeldControl {
    address: SocketAddr,
    held: gate::Sender<bool>,
    waiting: Arc<Notify>,
}

async fn forward_control(
    mut server: TcpStream,
    sfu: SocketAddr,
    mut held: gate::Receiver<bool>,
    waiting: Arc<Notify>,
) -> std::io::Result<()> {
    let mut request = Vec::new();
    BufReader::new(&mut server)
        .read_until(b'\n', &mut request)
        .await?;
    let mut upstream = TcpStream::connect(sfu).await?;
    upstream.write_all(&request).await?;
    let mut reply = Vec::new();
    BufReader::new(&mut upstream)
        .read_until(b'\n', &mut reply)
        .await?;
    if *held.borrow() {
        waiting.notify_one();
        let _ = held.wait_for(|held| !held).await;
    }
    server.write_all(&reply).await
}

async fn hold_control(sfu: SocketAddr) -> HeldControl {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("held control socket");
    let address = listener.local_addr().expect("held control address");
    let (held, watched) = gate::channel(false);
    let waiting = Arc::new(Notify::new());
    let arrived = waiting.clone();
    tokio::spawn(async move {
        while let Ok((server, _)) = listener.accept().await {
            tokio::spawn(forward_control(
                server,
                sfu,
                watched.clone(),
                arrived.clone(),
            ));
        }
    });
    HeldControl {
        address,
        held,
        waiting,
    }
}

async fn leaves_the_sfu(control: SocketAddr, user_id: Snowflake) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        let present = sfu_status(control)
            .await
            .iter()
            .any(|status| status.user_id == user_id);
        if !present || Instant::now() >= deadline {
            return !present;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn an_answer_that_comes_after_its_member_left_the_call_opens_no_session() {
    let sfu = spawn_sfu().await;
    let control = hold_control(sfu).await;
    let server = spawn_server(Some(control.address), LONG_RING).await;
    let alice = server.register("alice_late_answer").await;
    let bob = server.register("bob_late_answer").await;
    let carol = server.register("carol_late_answer").await;
    server.befriend(&alice, &bob).await;
    server.befriend(&alice, &carol).await;
    let dm_id = server.open_dm(&alice, &[&bob]).await;
    let group_id = server.open_dm(&alice, &[&bob, &carol]).await;
    let mut a = Peer::bind(alice.id).await;
    enter_call(&server, &alice, &mut a, dm_id).await;

    for elsewhere in [None, Some(group_id)] {
        let (status, joined) = server.join_dm(&bob, dm_id).await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        let token = joined["token"].as_str().expect("voice token").to_owned();
        let mut b = Peer::bind(bob.id).await;
        control.held.send_replace(true);
        let sources = [alice.id];
        let ((status, answer), ()) = tokio::join!(
            negotiate(&server, &bob, &mut b, Some(&token), &sources),
            async {
                tokio::time::timeout(FRAME_TIMEOUT, control.waiting.notified())
                    .await
                    .expect("the SFU answered the offer");
                let mut leaving = std::pin::pin!(async {
                    match elsewhere {
                        Some(other) => {
                            let (status, joined) = server.join_dm(&bob, other).await;
                            assert_eq!(status, StatusCode::OK, "{joined}");
                        }
                        None => server.leave(&bob).await,
                    }
                });
                let left = tokio::time::timeout(QUIET, &mut leaving).await.is_ok();
                control.held.send_replace(false);
                if !left {
                    leaving.await;
                }
            }
        );
        assert_eq!(status, StatusCode::BAD_REQUEST, "{elsewhere:?}: {answer}");
        assert!(answer["sdp"].is_null(), "{elsewhere:?}: {answer}");
        assert!(leaves_the_sfu(sfu, bob.id).await, "{elsewhere:?}");
        assert!(sfu_status(sfu)
            .await
            .iter()
            .any(|status| status.user_id == alice.id));
    }

    enter_call(&server, &bob, &mut Peer::bind(bob.id).await, dm_id).await;
    assert!(sfu_status(sfu)
        .await
        .iter()
        .any(|status| status.user_id == bob.id));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn members_who_leave_while_they_negotiate_never_stay_in_the_sfu() {
    let control = spawn_sfu().await;
    let server = spawn_server(Some(control), LONG_RING).await;
    let alice = server.register("alice_leaving").await;
    let mut others = Vec::new();
    for name in ["bob_leaving", "carol_leaving", "dave_leaving"] {
        let other = server.register(name).await;
        server.befriend(&alice, &other).await;
        others.push(other);
    }
    let dm_id = server
        .open_dm(&alice, &others.iter().collect::<Vec<_>>())
        .await;
    let mut a = Peer::bind(alice.id).await;
    enter_call(&server, &alice, &mut a, dm_id).await;
    let sources = [alice.id];
    for round in 0..15u64 {
        for (rank, member) in (0u64..).zip(&others) {
            let (status, joined) = server.join_dm(member, dm_id).await;
            assert_eq!(status, StatusCode::OK, "{joined}");
            let token = joined["token"].as_str().expect("voice token").to_owned();
            let mut peer = Peer::bind(member.id).await;
            let pause = Duration::from_micros((round * 3 + rank) * 20);
            tokio::join!(
                negotiate(&server, member, &mut peer, Some(&token), &sources),
                async {
                    let started = Instant::now();
                    while started.elapsed() < pause {
                        tokio::task::yield_now().await;
                    }
                    server.leave(member).await;
                }
            );
            assert!(
                leaves_the_sfu(control, member.id).await,
                "round {round}, {pause:?} between the offer and the departure"
            );
        }
    }
}
