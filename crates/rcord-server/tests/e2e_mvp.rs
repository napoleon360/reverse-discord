use futures_util::{SinkExt, StreamExt};
use rcord_common::time::unix_now_secs;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::voice::VoiceTokenClaims;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const METRICS_TOKEN: &str = "j15-e2e-metrics-token-0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_PRESENCE_UPDATE: u64 = 3;
const OP_VOICE_STATE_UPDATE: u64 = 4;
const OP_INVALID_SESSION: u64 = 9;
const OP_HELLO: u64 = 10;
const OP_VOICE_SIGNAL: u64 = 12;
const VOICE_SECRET: &str = "e2e-voice-secret-0123456789abcdef";
const STUN_SERVER: &str = "stun:stun.e2e.test:3478";

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

static NEXT_WORKER: AtomicU8 = AtomicU8::new(2);

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
}

fn test_config(max_ws_connections: usize) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections,
        voice_token_secret: String::new(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: vec![STUN_SERVER.into()],
        gateway_heartbeat_ms: rcord_server::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: rcord_server::config::DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(max_ws_connections: usize) -> TestServer {
    spawn_configured(test_config(max_ws_connections)).await
}

async fn spawn_configured(config: Config) -> TestServer {
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.http = std::sync::Arc::new(rcord_server::config::HttpPolicy {
        metrics_token: rcord_server::config::MetricsToken::parse(METRICS_TOKEN)
            .expect("metrics token"),
        ..rcord_server::config::HttpPolicy::default()
    });
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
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
        client: Client::new(),
    }
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> (String, Snowflake) {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "correct horse battery" }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        let token = body["token"].as_str().expect("token").to_string();
        let user_id = body["user"]["id"].snowflake().expect("user id");
        assert_eq!(body["user"]["username"], username);
        (token, user_id)
    }

    async fn call(
        &self,
        method: reqwest::Method,
        path: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.url(path))
            .bearer_auth(token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn get(&self, path: &str, token: &str) -> (StatusCode, Value) {
        self.call(reqwest::Method::GET, path, token, None).await
    }

    async fn post(&self, path: &str, token: &str, body: Value) -> (StatusCode, Value) {
        self.call(reqwest::Method::POST, path, token, Some(body))
            .await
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
            return frame;
        }
    }
}

async fn open_gateway(url: &str) -> Socket {
    let (mut socket, _) = connect_async(url).await.expect("gateway upgrade");
    let hello = next_frame(&mut socket).await;
    assert_eq!(hello["op"], OP_HELLO);
    assert!(hello["d"]["heartbeat_interval"].as_u64().unwrap_or(0) > 0);
    socket
}

async fn send_op(socket: &mut Socket, op: u64, data: Value) {
    let frame = json!({ "op": op, "d": data });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("gateway send");
}

async fn identify(socket: &mut Socket, token: &str) {
    send_op(socket, OP_IDENTIFY, json!({ "token": token })).await;
}

async fn connect_as(server: &TestServer, token: &str) -> (Socket, Value) {
    let mut socket = open_gateway(&server.gateway).await;
    identify(&mut socket, token).await;
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

async fn next_voice(socket: &mut Socket) -> Value {
    loop {
        let frame = next_frame(socket).await;
        let voice_event = frame["t"]
            .as_str()
            .is_some_and(|event| event.starts_with("VOICE_"));
        if frame["op"] == OP_DISPATCH && voice_event {
            return frame;
        }
    }
}

async fn next_presence(socket: &mut Socket, user_id: Snowflake) -> Value {
    loop {
        let frame = next_dispatch(socket, "PRESENCE_UPDATE").await;
        if frame["d"]["user_id"].snowflake() == Some(user_id) {
            return frame;
        }
    }
}

fn assert_voice_state(frame: &Value, user_id: Snowflake, channel_id: Option<Snowflake>) {
    assert_eq!(frame["t"], "VOICE_STATE_UPDATE", "{frame}");
    assert_eq!(frame["d"]["user_id"].snowflake(), Some(user_id), "{frame}");
    assert_eq!(frame["d"]["channel_id"].snowflake(), channel_id, "{frame}");
}

fn presence_of(ready: &Value, user_id: Snowflake) -> Option<&str> {
    ready["d"]["presences"]
        .as_array()?
        .iter()
        .find(|entry| entry["user_id"].snowflake() == Some(user_id))?["status"]
        .as_str()
}

async fn invite_into(server: &TestServer, owner: &str, guild_id: Snowflake, guests: &[&str]) {
    let (status, invite) = server
        .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let code = invite["code"].as_str().expect("invite code");
    for guest in guests {
        let (status, _) = server
            .post(&format!("/invites/{code}"), guest, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK);
    }
}

async fn channel_of_kind(
    server: &TestServer,
    token: &str,
    guild_id: Snowflake,
    kind: &str,
) -> Snowflake {
    let (status, channels) = server
        .get(&format!("/guilds/{guild_id}/channels"), token)
        .await;
    assert_eq!(status, StatusCode::OK);
    channels
        .as_array()
        .expect("channel list")
        .iter()
        .find(|channel| channel["kind"] == kind)
        .and_then(|channel| channel["id"].snowflake())
        .expect("channel of the requested kind")
}

#[tokio::test]
async fn mvp_flow_from_registration_to_realtime_delivery() {
    let server = spawn_server(8).await;
    let (alice, alice_id) = server.register("alice").await;
    let (bob, bob_id) = server.register("bob").await;
    assert_ne!(alice_id, bob_id);

    let (status, me) = server.get("/users/me", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "bob");
    let (status, _) = server.get("/users/me", "not-a-token").await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, guild) = server
        .post("/guilds", &alice, json!({ "name": "Alice HQ" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let guild_id = guild["id"].snowflake().expect("guild id");
    assert_eq!(guild["owner_id"].snowflake(), Some(alice_id));

    let (status, channels) = server
        .get(&format!("/guilds/{guild_id}/channels"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let channel_id = channels
        .as_array()
        .expect("channel list")
        .iter()
        .find(|channel| channel["kind"] == "text")
        .and_then(|channel| channel["id"].snowflake())
        .expect("default text channel");
    let messages_path = format!("/channels/{channel_id}/messages");

    let (status, _) = server
        .get(&format!("/guilds/{guild_id}/channels"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.get(&messages_path, &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .post(&messages_path, &bob, json!({ "content": "let me in" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, guilds) = server.get("/guilds", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(guilds, json!([]));

    let (status, invite) = server
        .post(&format!("/guilds/{guild_id}/invites"), &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let code = invite["code"].as_str().expect("invite code").to_string();
    let (status, _) = server.post("/invites/unknown-code", &bob, json!({})).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, joined) = server
        .post(&format!("/invites/{code}"), &bob, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(joined["guild_id"].snowflake(), Some(guild_id));
    let (status, guilds) = server.get("/guilds", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(guilds[0]["id"].snowflake(), Some(guild_id));

    let mut rejected = open_gateway(&server.gateway).await;
    identify(&mut rejected, "not-a-token").await;
    assert_eq!(next_frame(&mut rejected).await["op"], OP_INVALID_SESSION);

    let mut socket = open_gateway(&server.gateway).await;
    identify(&mut socket, &bob).await;
    let ready = next_dispatch(&mut socket, "READY").await;
    assert_eq!(ready["s"], 1);
    assert_eq!(ready["d"]["user"]["username"], "bob");
    assert_eq!(ready["d"]["user"]["id"].snowflake(), Some(bob_id));
    assert!(ready["d"]["session_id"]
        .as_str()
        .is_some_and(|id| !id.is_empty()));
    assert_eq!(ready["d"]["guilds"].as_array().map(Vec::len), Some(1));
    assert_eq!(ready["d"]["guilds"][0]["id"].snowflake(), Some(guild_id));
    let ready_channels = ready["d"]["channels"].as_array().expect("ready channels");
    assert_eq!(ready_channels.len(), 2);
    assert!(ready_channels
        .iter()
        .any(|channel| channel["id"].snowflake() == Some(channel_id)));
    assert!(ready_channels
        .iter()
        .all(|channel| channel["guild_id"].snowflake() == Some(guild_id)));
    assert_eq!(
        ready["d"]["presences"],
        json!([{ "user_id": bob_id, "guild_id": guild_id, "status": "online" }])
    );
    assert_eq!(ready["d"]["voice_states"], json!([]));

    let (status, message) = server
        .post(&messages_path, &alice, json!({ "content": "hello bob" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let message_id = message["id"].snowflake().expect("message id");
    let created = next_dispatch(&mut socket, "MESSAGE_CREATE").await;
    assert_eq!(created["d"]["id"].snowflake(), Some(message_id));
    assert_eq!(created["d"]["content"], "hello bob");
    assert_eq!(created["d"]["author_id"].snowflake(), Some(alice_id));
    assert_eq!(created["d"]["guild_id"].snowflake(), Some(guild_id));
    let created_seq = created["s"].as_u64().expect("sequence");
    assert!(created_seq > 1);

    let message_path = format!("{messages_path}/{message_id}");
    let (status, _) = server
        .call(
            reqwest::Method::PATCH,
            &message_path,
            &bob,
            Some(json!({ "content": "hijacked" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .call(
            reqwest::Method::PATCH,
            &message_path,
            &alice,
            Some(json!({ "content": "hello bob, edited" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let updated = next_dispatch(&mut socket, "MESSAGE_UPDATE").await;
    assert_eq!(updated["d"]["id"].snowflake(), Some(message_id));
    assert_eq!(updated["d"]["content"], "hello bob, edited");
    assert!(updated["s"].as_u64().is_some_and(|seq| seq > created_seq));

    let (status, history) = server.get(&messages_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history.as_array().map(Vec::len), Some(1));
    assert_eq!(history[0]["content"], "hello bob, edited");
    assert_eq!(history[0]["edited"], true);

    let (status, _) = server
        .call(reqwest::Method::DELETE, &message_path, &bob, None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .call(reqwest::Method::DELETE, &message_path, &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let deleted = next_dispatch(&mut socket, "MESSAGE_DELETE").await;
    assert_eq!(deleted["d"]["id"].snowflake(), Some(message_id));
    let (status, history) = server.get(&messages_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history, json!([]));

    let (status, announcements) = server
        .post(
            &format!("/guilds/{guild_id}/channels"),
            &alice,
            json!({ "name": "annonces", "kind": "text", "parent_id": null }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let channel_created = next_dispatch(&mut socket, "CHANNEL_CREATE").await;
    assert_eq!(channel_created["d"]["id"], announcements["id"]);
    assert_eq!(channel_created["d"]["name"], "annonces");
    assert_eq!(channel_created["d"]["guild_id"].snowflake(), Some(guild_id));

    let (mut alice_socket, alice_ready) = connect_as(&server, &alice).await;
    assert_eq!(presence_of(&alice_ready, bob_id), Some("online"));
    assert_eq!(presence_of(&alice_ready, alice_id), Some("online"));
    assert_eq!(
        alice_ready["d"]["channels"].as_array().map(Vec::len),
        Some(3)
    );
    assert_eq!(
        next_presence(&mut socket, alice_id).await["d"]["status"],
        "online"
    );
    send_op(
        &mut alice_socket,
        OP_PRESENCE_UPDATE,
        json!({ "status": "dnd" }),
    )
    .await;
    assert_eq!(
        next_presence(&mut socket, alice_id).await["d"]["status"],
        "dnd"
    );

    let (status, second_guild) = server
        .post("/guilds", &alice, json!({ "name": "Alice Annex" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let guild_created = next_dispatch(&mut alice_socket, "GUILD_CREATE").await;
    assert_eq!(guild_created["d"]["guild"]["id"], second_guild["id"]);
    assert_eq!(guild_created["d"]["guild"]["name"], "Alice Annex");
    assert_eq!(
        guild_created["d"]["channels"].as_array().map(Vec::len),
        Some(2)
    );

    drop(alice_socket);
    assert_eq!(
        next_presence(&mut socket, alice_id).await["d"]["status"],
        "offline"
    );
    let (_alice_socket, alice_ready) = connect_as(&server, &alice).await;
    assert_eq!(presence_of(&alice_ready, alice_id), Some("dnd"));
    assert_eq!(alice_ready["d"]["guilds"].as_array().map(Vec::len), Some(2));
    assert_eq!(
        next_presence(&mut socket, alice_id).await["d"]["status"],
        "dnd"
    );

    let voice_channel_id = channel_of_kind(&server, &alice, guild_id, "voice").await;
    let (status, voice) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id, "channel_id": voice_channel_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(voice["endpoint"].is_null());
    assert!(voice["token"].is_null());
    assert_eq!(voice["participants"], json!([]));

    let metrics = server
        .client
        .get(format!("{}/metrics", server.http))
        .bearer_auth(METRICS_TOKEN)
        .send()
        .await
        .expect("metrics request")
        .text()
        .await
        .expect("metrics body");
    for name in [
        "http_requests_total",
        "ws_connections_active",
        "messages_dispatched_total",
        "voice_join_total",
    ] {
        assert!(metrics.contains(&format!("# TYPE {name} ")), "{name}");
    }
}

#[tokio::test]
async fn voice_signalling_is_relayed_between_channel_participants() {
    let mut config = test_config(8);
    config.voice_token_secret = VOICE_SECRET.into();
    let server = spawn_configured(config).await;
    let (alice, alice_id) = server.register("alice").await;
    let (bob, bob_id) = server.register("bob").await;
    let (dave, dave_id) = server.register("dave").await;
    let (carol, carol_id) = server.register("carol").await;

    let (status, guild) = server
        .post("/guilds", &alice, json!({ "name": "Voice HQ" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let guild_id = guild["id"].snowflake().expect("guild id");
    invite_into(&server, &alice, guild_id, &[&bob, &dave]).await;
    let voice_id = channel_of_kind(&server, &alice, guild_id, "voice").await;
    let text_id = channel_of_kind(&server, &alice, guild_id, "text").await;
    let join_body = json!({ "guild_id": guild_id, "channel_id": voice_id });

    let (status, _) = server.post("/voice/join", &carol, join_body.clone()).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .post(
            "/voice/join",
            &bob,
            json!({ "guild_id": guild_id, "channel_id": text_id }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let (status, joined) = server.post("/voice/join", &alice, join_body.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(joined["participants"], json!([]));
    assert_eq!(joined["ice_servers"], json!([STUN_SERVER]));
    assert_eq!(joined["endpoint"], "127.0.0.1:50000");
    let token = joined["token"].as_str().expect("signed voice token");
    let claims = VoiceTokenClaims::decode_verified(token, VOICE_SECRET, unix_now_secs())
        .expect("token verifies with the shared secret");
    assert_eq!(claims.user_id, alice_id);
    assert_eq!(claims.guild_id, Some(guild_id));
    assert_eq!(claims.channel_id, voice_id);
    assert_eq!(u64::from(claims.ssrc), joined["ssrc"].as_u64().unwrap_or(0));
    assert_voice_state(&next_voice(&mut bob_ws).await, alice_id, Some(voice_id));
    assert_voice_state(&next_voice(&mut alice_ws).await, alice_id, Some(voice_id));

    let (status, joined) = server.post("/voice/join", &bob, join_body.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(joined["participants"], json!([alice_id]));
    assert_voice_state(&next_voice(&mut alice_ws).await, bob_id, Some(voice_id));
    assert_voice_state(&next_voice(&mut bob_ws).await, bob_id, Some(voice_id));

    let (mut dave_ws, dave_ready) = connect_as(&server, &dave).await;
    let listed = dave_ready["d"]["voice_states"]
        .as_array()
        .expect("voice state snapshot");
    assert_eq!(listed.len(), 2);
    assert_voice_state(
        &json!({ "t": "VOICE_STATE_UPDATE", "d": listed[0] }),
        alice_id,
        Some(voice_id),
    );
    assert_voice_state(
        &json!({ "t": "VOICE_STATE_UPDATE", "d": listed[1] }),
        bob_id,
        Some(voice_id),
    );
    for member in [alice_id, bob_id, dave_id] {
        assert_eq!(presence_of(&dave_ready, member), Some("online"));
    }

    send_op(
        &mut bob_ws,
        OP_VOICE_SIGNAL,
        json!({ "user_id": alice_id, "kind": "offer", "sdp": "v=0 offer" }),
    )
    .await;
    let offer = next_voice(&mut alice_ws).await;
    assert_eq!(offer["t"], "VOICE_SIGNAL");
    assert_eq!(offer["d"]["user_id"].snowflake(), Some(bob_id));
    assert_eq!(offer["d"]["channel_id"].snowflake(), Some(voice_id));
    assert_eq!(offer["d"]["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(offer["d"]["kind"], "offer");
    assert_eq!(offer["d"]["sdp"], "v=0 offer");

    send_op(
        &mut alice_ws,
        OP_VOICE_SIGNAL,
        json!({ "user_id": bob_id, "kind": "answer", "sdp": "v=0 answer" }),
    )
    .await;
    let answer = next_voice(&mut bob_ws).await;
    assert_eq!(answer["t"], "VOICE_SIGNAL");
    assert_eq!(answer["d"]["user_id"].snowflake(), Some(alice_id));
    assert_eq!(answer["d"]["kind"], "answer");
    assert_eq!(answer["d"]["sdp"], "v=0 answer");

    send_op(
        &mut alice_ws,
        OP_VOICE_SIGNAL,
        json!({
            "user_id": bob_id,
            "kind": "candidate",
            "candidate": "candidate:1 1 udp 2122260223 192.0.2.10 50000 typ host",
            "sdp_mid": "0",
            "sdp_mline_index": 0
        }),
    )
    .await;
    let candidate = next_voice(&mut bob_ws).await;
    assert_eq!(candidate["d"]["kind"], "candidate");
    assert_eq!(candidate["d"]["sdp_mid"], "0");
    assert_eq!(candidate["d"]["sdp_mline_index"], 0);
    assert!(candidate["d"]["candidate"]
        .as_str()
        .is_some_and(|line| line.starts_with("candidate:1 ")));

    for outsider in [dave_id, carol_id, bob_id] {
        send_op(
            &mut bob_ws,
            OP_VOICE_SIGNAL,
            json!({ "user_id": outsider, "kind": "offer", "sdp": "v=0 stray" }),
        )
        .await;
    }
    send_op(
        &mut bob_ws,
        OP_VOICE_SIGNAL,
        json!({ "user_id": alice_id, "kind": "offer", "sdp": "" }),
    )
    .await;
    send_op(
        &mut bob_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": voice_id, "self_mute": true }),
    )
    .await;
    for socket in [&mut dave_ws, &mut alice_ws, &mut bob_ws] {
        let muted = next_voice(socket).await;
        assert_voice_state(&muted, bob_id, Some(voice_id));
        assert_eq!(muted["d"]["self_mute"], true);
        assert_eq!(muted["d"]["self_deaf"], false);
    }

    send_op(
        &mut alice_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": null }),
    )
    .await;
    assert_voice_state(&next_voice(&mut dave_ws).await, alice_id, None);
    send_op(
        &mut alice_ws,
        OP_VOICE_SIGNAL,
        json!({ "user_id": bob_id, "kind": "offer", "sdp": "v=0 after leaving" }),
    )
    .await;

    let (status, _) = server.post("/voice/leave", &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert_voice_state(&next_voice(&mut dave_ws).await, bob_id, None);
    assert_voice_state(&next_voice(&mut bob_ws).await, alice_id, None);
    assert_voice_state(&next_voice(&mut bob_ws).await, bob_id, None);

    let (status, joined) = server.post("/voice/join", &bob, join_body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(joined["participants"], json!([]));
    assert_voice_state(&next_voice(&mut dave_ws).await, bob_id, Some(voice_id));
    drop(bob_ws);
    assert_eq!(
        next_presence(&mut dave_ws, bob_id).await["d"]["status"],
        "offline"
    );
    assert_voice_state(&next_voice(&mut dave_ws).await, bob_id, None);
}

#[tokio::test]
async fn gateway_refuses_upgrades_beyond_max_ws_connections() {
    let server = spawn_server(1).await;
    let first = open_gateway(&server.gateway).await;

    match connect_async(&server.gateway).await {
        Err(WsError::Http(response)) => assert_eq!(response.status().as_u16(), 503),
        Err(other) => panic!("expected HTTP 503, got error {other}"),
        Ok(_) => panic!("expected HTTP 503, got a second connection"),
    }

    drop(first);
    let mut reopened = None;
    for _ in 0..50 {
        if let Ok((socket, _)) = connect_async(&server.gateway).await {
            reopened = Some(socket);
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(reopened.is_some(), "slot is released after disconnect");
}

#[tokio::test]
async fn abusive_clients_receive_http_429() {
    let server = spawn_server(1).await;
    let mut limited = None;
    for _ in 0..400 {
        let response = server
            .client
            .get(server.url("/users/me"))
            .send()
            .await
            .expect("request");
        if response.status() == StatusCode::TOO_MANY_REQUESTS {
            limited = Some(response);
            break;
        }
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    }
    let response = limited.expect("rate limit reached within 400 requests");
    assert!(response.headers().contains_key("retry-after"));
    let body: Value = response.json().await.expect("rate limit body");
    assert_eq!(body["code"], 40029);

    let health = server
        .client
        .get(format!("{}/health", server.http))
        .send()
        .await
        .expect("health request");
    assert_eq!(health.status(), StatusCode::OK);
}
