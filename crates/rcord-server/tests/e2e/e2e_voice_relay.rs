use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator, UserId};
use rcord_proto::relay::{
    RelayDownlink, RelayKind, RelayUplink, RELAY_AUDIO_MAX_BYTES, RELAY_FLAG_KEYFRAME,
    RELAY_VIDEO_MAX_BYTES,
};
use rcord_server::app::{UI_CONTENT_POLICY, UI_SAME_ORIGIN_META};
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(350);
const PASSWORD: &str = "correct horse battery";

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
    relay: String,
    client: Client,
}

struct Account {
    token: String,
    id: Snowflake,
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
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-relay-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

async fn spawn_server(label: &str, interface: Option<PathBuf>) -> (TestServer, PathBuf) {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    let config = config_in(&files);
    let db = Db::connect(&config.database_url).await.expect("database");
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy {
        ui_dir: interface,
        ..HttpPolicy::default()
    });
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
    (
        TestServer {
            http: format!("http://{addr}"),
            relay: format!("ws://{addr}/api/v1/voice/relay"),
            client: Client::new(),
        },
        files,
    )
}

impl TestServer {
    async fn send(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http));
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

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.send(Method::PATCH, path, Some(&account.token), Some(body))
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

    async fn voice_room(&self, owner: &Account, members: &[&Account]) -> (Snowflake, Snowflake) {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Relais" }))
            .await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "invite: {invite}");
        let code = invite["code"].as_str().expect("invite code");
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "join: {joined}");
        }
        let (status, channels) = self
            .send(
                Method::GET,
                &format!("/guilds/{guild_id}/channels"),
                Some(&owner.token),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "channels: {channels}");
        let channel_id = channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .and_then(|channel| channel["id"].snowflake())
            .expect("voice channel");
        (guild_id, channel_id)
    }

    async fn join_voice(&self, account: &Account, guild_id: Snowflake, channel_id: Snowflake) {
        let (status, joined) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild_id, "channel_id": channel_id }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "voice join: {joined}");
    }
}

pub(crate) struct Relay {
    socket: Socket,
    controls: VecDeque<Value>,
    frames: VecDeque<Vec<u8>>,
    closed: bool,
}

impl Relay {
    async fn dial(server: &TestServer, hello: Value) -> Relay {
        Relay::at(&server.relay, hello).await
    }

    pub(crate) async fn at(address: &str, hello: Value) -> Relay {
        let (mut socket, _) = connect_async(address).await.expect("relay upgrade");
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

    async fn open(server: &TestServer, account: &Account) -> Relay {
        let mut relay = Relay::dial(server, json!({ "op": "hello", "token": account.token })).await;
        let ready = relay.control("ready").await;
        assert_eq!(ready["user_id"].snowflake(), Some(account.id));
        assert_eq!(ready["audio_max_bytes"], RELAY_AUDIO_MAX_BYTES);
        assert_eq!(ready["video_max_bytes"], RELAY_VIDEO_MAX_BYTES);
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

    pub(crate) async fn control(&mut self, op: &str) -> Value {
        let deadline = tokio::time::Instant::now() + WAIT;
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

    pub(crate) async fn latest(&mut self, op: &str) -> Value {
        while self.pump(QUIET).await {}
        let found = self
            .controls
            .iter()
            .rev()
            .find(|message| message["op"] == op)
            .cloned()
            .unwrap_or_else(|| panic!("no {op} message, got {:?}", self.controls));
        self.controls.clear();
        found
    }

    pub(crate) async fn say(&mut self, message: Value) {
        self.socket
            .send(Message::Text(message.to_string().into()))
            .await
            .expect("control message");
    }

    pub(crate) async fn push(&mut self, kind: RelayKind, flags: u8, stamp: u64, payload: &[u8]) {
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

    pub(crate) async fn media(&mut self) -> (RelayKind, u8, UserId, u64, Vec<u8>) {
        let deadline = tokio::time::Instant::now() + WAIT;
        loop {
            if let Some(frame) = self.frames.pop_front() {
                let heard = RelayDownlink::parse(&frame).expect("downlink frame");
                return (
                    heard.kind,
                    heard.flags,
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

    pub(crate) async fn silent(&mut self) -> bool {
        let deadline = tokio::time::Instant::now() + QUIET;
        loop {
            if !self.frames.is_empty() {
                return false;
            }
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            if left.is_zero() || self.closed {
                return true;
            }
            self.pump(left).await;
        }
    }

    pub(crate) async fn ended(&mut self) -> bool {
        let deadline = tokio::time::Instant::now() + WAIT;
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

fn ids(value: &Value) -> Vec<Snowflake> {
    value
        .as_array()
        .expect("id list")
        .iter()
        .filter_map(JsonId::snowflake)
        .collect()
}

#[tokio::test]
async fn audio_is_bridged_for_members_without_a_media_path() {
    let (server, files) = spawn_server("audio", None).await;
    let alice = server.register("alice_relay").await;
    let bob = server.register("bob_relay").await;
    let carol = server.register("carol_relay").await;
    let (guild_id, channel_id) = server.voice_room(&alice, &[&bob, &carol]).await;
    for account in [&alice, &bob, &carol] {
        server.join_voice(account, guild_id, channel_id).await;
    }
    let mut alice_relay = Relay::open(&server, &alice).await;
    let mut bob_relay = Relay::open(&server, &bob).await;
    let mut carol_relay = Relay::open(&server, &carol).await;
    let peers = alice_relay.latest("peers").await;
    let mut everyone = vec![alice.id, bob.id, carol.id];
    everyone.sort();
    assert_eq!(ids(&peers["present"]), everyone);
    assert!(ids(&peers["relay_only"]).is_empty());

    alice_relay
        .push(RelayKind::Audio, 0, 1_000, &[1, 2, 3])
        .await;
    assert!(bob_relay.silent().await);
    assert!(carol_relay.silent().await);

    bob_relay
        .say(json!({ "op": "status", "webrtc": false }))
        .await;
    let peers = alice_relay.control("peers").await;
    assert_eq!(ids(&peers["relay_only"]), [bob.id]);
    let demand = alice_relay.control("demand").await;
    assert_eq!(demand["audio"], true);
    assert_eq!(demand["screen"], false);
    assert_eq!(bob_relay.control("demand").await["audio"], true);

    alice_relay
        .push(RelayKind::Audio, 0, 2_000, &[4, 5, 6, 7])
        .await;
    let (kind, flags, sender, stamp, payload) = bob_relay.media().await;
    assert_eq!(kind, RelayKind::Audio);
    assert_eq!(flags, 0);
    assert_eq!(sender, alice.id);
    assert_eq!(stamp, 2_000);
    assert_eq!(payload, [4, 5, 6, 7]);
    assert!(carol_relay.silent().await);

    bob_relay.push(RelayKind::Audio, 0, 3_000, &[8]).await;
    assert_eq!(alice_relay.media().await.2, bob.id);
    assert_eq!(carol_relay.media().await.2, bob.id);

    bob_relay
        .push(
            RelayKind::Audio,
            0,
            3_500,
            &vec![0u8; RELAY_AUDIO_MAX_BYTES + 1],
        )
        .await;
    bob_relay.push(RelayKind::Screen, 0, 3_600, &[9, 9]).await;
    assert!(alice_relay.silent().await);

    let (status, muted) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_mute": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "server mute: {muted}");
    bob_relay.push(RelayKind::Audio, 0, 4_000, &[8]).await;
    assert!(alice_relay.silent().await);
    assert!(carol_relay.silent().await);
    alice_relay.push(RelayKind::Audio, 0, 4_500, &[1]).await;
    assert_eq!(bob_relay.media().await.2, alice.id);

    let (status, deafened) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_mute": false, "server_deaf": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "server deafen: {deafened}");
    tokio::time::sleep(Duration::from_millis(900)).await;
    alice_relay.push(RelayKind::Audio, 0, 5_000, &[1]).await;
    assert!(bob_relay.silent().await);

    bob_relay
        .say(json!({ "op": "status", "webrtc": true, "unreachable": [carol.id] }))
        .await;
    let peers = carol_relay.latest("peers").await;
    assert!(ids(&peers["relay_only"]).is_empty());
    let (status, _) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_deaf": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(900)).await;
    carol_relay.push(RelayKind::Audio, 0, 6_000, &[12]).await;
    assert_eq!(bob_relay.media().await.2, carol.id);
    assert!(alice_relay.silent().await);
    alice_relay.push(RelayKind::Audio, 0, 6_500, &[16]).await;
    assert!(bob_relay.silent().await);
    let _ = std::fs::remove_dir_all(files);
}

#[tokio::test]
async fn whispered_audio_is_bridged_to_the_target_only() {
    let (server, files) = spawn_server("whisper", None).await;
    let alice = server.register("alice_whisper").await;
    let bob = server.register("bob_whisper").await;
    let carol = server.register("carol_whisper").await;
    let (guild_id, channel_id) = server.voice_room(&alice, &[&bob, &carol]).await;
    for account in [&alice, &bob, &carol] {
        server.join_voice(account, guild_id, channel_id).await;
    }
    let mut alice_relay = Relay::open(&server, &alice).await;
    let mut bob_relay = Relay::open(&server, &bob).await;
    let mut carol_relay = Relay::open(&server, &carol).await;
    for relay in [&mut bob_relay, &mut carol_relay] {
        relay.say(json!({ "op": "status", "webrtc": false })).await;
    }
    assert_eq!(alice_relay.latest("demand").await["audio"], true);

    alice_relay.push(RelayKind::Audio, 0, 1_000, &[1]).await;
    assert_eq!(bob_relay.media().await.2, alice.id);
    assert_eq!(carol_relay.media().await.2, alice.id);

    let (status, body) = server
        .patch(
            "/voice/state",
            &alice,
            json!({ "whisper_targets": [bob.id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "whisper: {body}");
    for stamp in 2..6 {
        alice_relay
            .push(RelayKind::Audio, 0, stamp * 1_000, &[12])
            .await;
    }
    for _ in 2..6 {
        let (kind, _, sender, _, payload) = bob_relay.media().await;
        assert_eq!(
            (kind, sender, payload),
            (RelayKind::Audio, alice.id, vec![12])
        );
    }
    assert!(carol_relay.silent().await);
    carol_relay.push(RelayKind::Audio, 0, 6_000, &[20]).await;
    assert_eq!(alice_relay.media().await.2, carol.id);
    assert_eq!(bob_relay.media().await.2, carol.id);

    let (status, body) = server
        .patch("/voice/state", &alice, json!({ "whisper_targets": [] }))
        .await;
    assert_eq!(status, StatusCode::OK, "everyone again: {body}");
    alice_relay.push(RelayKind::Audio, 0, 7_000, &[24]).await;
    assert_eq!(carol_relay.media().await.2, alice.id);
    assert_eq!(bob_relay.media().await.2, alice.id);
    let _ = std::fs::remove_dir_all(files);
}

#[tokio::test]
async fn video_reaches_watchers_only_and_starts_on_a_keyframe() {
    let (server, files) = spawn_server("video", None).await;
    let alice = server.register("alice_stream").await;
    let bob = server.register("bob_stream").await;
    let carol = server.register("carol_stream").await;
    let (guild_id, channel_id) = server.voice_room(&alice, &[&bob, &carol]).await;
    for account in [&alice, &bob, &carol] {
        server.join_voice(account, guild_id, channel_id).await;
    }
    let mut alice_relay = Relay::open(&server, &alice).await;
    let mut bob_relay = Relay::open(&server, &bob).await;
    let mut carol_relay = Relay::open(&server, &carol).await;

    bob_relay
        .say(json!({ "op": "watch", "streams": [{ "user_id": alice.id, "source": "screen" }] }))
        .await;
    alice_relay
        .push(RelayKind::Screen, RELAY_FLAG_KEYFRAME, 1, &[1, 1])
        .await;
    assert!(bob_relay.silent().await);

    let (status, sharing) = server
        .patch("/voice/state", &alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "stream flag: {sharing}");
    let demand = alice_relay.control("demand").await;
    assert_eq!(demand["screen"], true);
    assert_eq!(demand["camera"], false);
    assert_eq!(demand["keyframe"], json!(["screen"]));

    alice_relay.push(RelayKind::Screen, 0, 2, &[2, 2]).await;
    alice_relay
        .push(RelayKind::Screen, RELAY_FLAG_KEYFRAME, 3, &[3, 3, 3])
        .await;
    alice_relay.push(RelayKind::Screen, 0, 4, &[4]).await;
    let (kind, flags, sender, stamp, payload) = bob_relay.media().await;
    assert_eq!(kind, RelayKind::Screen);
    assert_eq!(flags, RELAY_FLAG_KEYFRAME);
    assert_eq!(sender, alice.id);
    assert_eq!(stamp, 3);
    assert_eq!(payload, [3, 3, 3]);
    assert_eq!(bob_relay.media().await.3, 4);
    assert!(carol_relay.silent().await);

    alice_relay
        .push(RelayKind::Camera, RELAY_FLAG_KEYFRAME, 5, &[5])
        .await;
    assert!(bob_relay.silent().await);

    tokio::time::sleep(Duration::from_millis(1_100)).await;
    bob_relay
        .say(json!({ "op": "keyframe", "user_id": alice.id, "source": "screen" }))
        .await;
    let again = alice_relay.control("demand").await;
    assert_eq!(again["keyframe"], json!(["screen"]));
    alice_relay.push(RelayKind::Screen, 0, 6, &[6]).await;
    assert!(bob_relay.silent().await);
    alice_relay
        .push(RelayKind::Screen, RELAY_FLAG_KEYFRAME, 7, &[7])
        .await;
    assert_eq!(bob_relay.media().await.3, 7);

    let (status, _) = server
        .patch("/voice/state", &alice, json!({ "self_stream": false }))
        .await;
    assert_eq!(status, StatusCode::OK);
    alice_relay
        .push(RelayKind::Screen, RELAY_FLAG_KEYFRAME, 8, &[8])
        .await;
    assert!(bob_relay.silent().await);
    let stopped = alice_relay.latest("demand").await;
    assert_eq!(stopped["screen"], false);
    let _ = std::fs::remove_dir_all(files);
}

#[tokio::test]
async fn screen_audio_follows_the_screen_watchers_across_a_publisher_rejoin() {
    let (server, files) = spawn_server("screen-audio", None).await;
    let alice = server.register("alice_sound").await;
    let bob = server.register("bob_sound").await;
    let carol = server.register("carol_sound").await;
    let (guild_id, channel_id) = server.voice_room(&alice, &[&bob, &carol]).await;
    for account in [&alice, &bob, &carol] {
        server.join_voice(account, guild_id, channel_id).await;
    }
    let mut alice_relay = Relay::open(&server, &alice).await;
    let mut bob_relay = Relay::open(&server, &bob).await;
    let mut carol_relay = Relay::open(&server, &carol).await;
    let (status, sharing) = server
        .patch("/voice/state", &alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "stream flag: {sharing}");
    bob_relay
        .say(json!({ "op": "watch", "streams": [{ "user_id": alice.id, "source": "screen" }] }))
        .await;
    carol_relay
        .say(json!({ "op": "watch", "streams": [{ "user_id": alice.id, "source": "camera" }] }))
        .await;
    let demand = alice_relay.control("demand").await;
    assert_eq!(demand["screen"], true);
    assert_eq!(demand["audio"], false);

    let music = [4u8; 240];
    alice_relay
        .push(RelayKind::ScreenAudio, 0, 10, &music)
        .await;
    let (kind, flags, sender, stamp, payload) = bob_relay.media().await;
    assert_eq!(kind, RelayKind::ScreenAudio);
    assert_eq!(flags, 0);
    assert_eq!(sender, alice.id);
    assert_eq!(stamp, 10);
    assert_eq!(payload, music);
    assert!(carol_relay.silent().await);
    alice_relay.push(RelayKind::Audio, 0, 11, &[1]).await;
    assert!(bob_relay.silent().await);

    let (status, _) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_deaf": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(900)).await;
    alice_relay
        .push(RelayKind::ScreenAudio, 0, 12, &music)
        .await;
    assert!(bob_relay.silent().await);
    let (status, _) = server
        .patch(
            &format!("/guilds/{guild_id}/voice-states/{}", bob.id),
            &alice,
            json!({ "server_deaf": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    tokio::time::sleep(Duration::from_millis(900)).await;
    alice_relay
        .push(RelayKind::ScreenAudio, 0, 13, &music)
        .await;
    assert_eq!(bob_relay.media().await.3, 13);

    let (status, left) = server.post("/voice/leave", &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "leave: {left}");
    assert!(alice_relay.ended().await);
    server.join_voice(&alice, guild_id, channel_id).await;
    let mut alice_back = Relay::open(&server, &alice).await;
    let (status, _) = server
        .patch("/voice/state", &alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let resumed = alice_back.control("demand").await;
    assert_eq!(resumed["screen"], true);
    assert_eq!(resumed["keyframe"], json!(["screen"]));
    alice_back.push(RelayKind::Screen, 0, 20, &[2]).await;
    assert!(bob_relay.silent().await);
    alice_back.push(RelayKind::ScreenAudio, 0, 21, &music).await;
    assert_eq!(bob_relay.media().await.0, RelayKind::ScreenAudio);
    alice_back
        .push(RelayKind::Screen, RELAY_FLAG_KEYFRAME, 22, &[3, 3])
        .await;
    let (kind, flags, sender, stamp, _) = bob_relay.media().await;
    assert_eq!(
        (kind, flags, sender, stamp),
        (RelayKind::Screen, RELAY_FLAG_KEYFRAME, alice.id, 22)
    );
    assert!(carol_relay.silent().await);
    let _ = std::fs::remove_dir_all(files);
}

#[tokio::test]
async fn the_relay_is_closed_to_strangers_and_follows_the_voice_session() {
    let (server, files) = spawn_server("access", None).await;
    let alice = server.register("alice_access").await;
    let bob = server.register("bob_access").await;
    let (guild_id, channel_id) = server.voice_room(&alice, &[&bob]).await;

    let mut forged = Relay::dial(&server, json!({ "op": "hello", "token": "faux-jeton" })).await;
    assert_eq!(forged.control("error").await["message"], "unauthorized");
    assert!(forged.ended().await);

    let mut early = Relay::dial(&server, json!({ "op": "status", "webrtc": false })).await;
    assert_eq!(early.control("error").await["message"], "unauthorized");
    assert!(early.ended().await);

    let mut outside = Relay::dial(&server, json!({ "op": "hello", "token": bob.token })).await;
    assert_eq!(
        outside.control("error").await["message"],
        "not in a voice channel"
    );
    assert!(outside.ended().await);

    server.join_voice(&alice, guild_id, channel_id).await;
    server.join_voice(&bob, guild_id, channel_id).await;
    let mut alice_relay = Relay::open(&server, &alice).await;
    let mut bob_relay = Relay::open(&server, &bob).await;
    let mut second = Relay::dial(
        &server,
        json!({ "op": "hello", "token": bob.token, "webrtc": false }),
    )
    .await;
    assert_eq!(
        second.control("ready").await["user_id"].snowflake(),
        Some(bob.id)
    );
    assert!(bob_relay.ended().await);
    second.say(json!({ "op": "inconnu" })).await;
    second
        .socket
        .send(Message::Binary(vec![7u8; 4].into()))
        .await
        .expect("garbage frame");
    assert_eq!(alice_relay.control("demand").await["audio"], true);
    alice_relay.push(RelayKind::Audio, 0, 1, &[1]).await;
    assert_eq!(second.media().await.2, alice.id);

    let (status, _) = server.post("/voice/leave", &bob, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    assert!(second.ended().await);
    let peers = alice_relay.latest("peers").await;
    assert_eq!(ids(&peers["present"]), [alice.id]);

    let (status, _) = server
        .send(Method::GET, "/voice/relay", Some(&alice.token), None)
        .await;
    assert_ne!(status, StatusCode::OK);
    let _ = std::fs::remove_dir_all(files);
}

#[tokio::test]
async fn the_interface_is_served_from_the_api_port_when_configured() {
    let pages = scratch("pages");
    std::fs::create_dir_all(pages.join("assets")).expect("assets directory");
    std::fs::write(
        pages.join("index.html"),
        "<!doctype html><html><head><title>rcord</title></head><body><div id=\"app\"></div></body></html>",
    )
    .expect("index");
    std::fs::write(
        pages.join("assets").join("app.js"),
        "export const marque = 42;",
    )
    .expect("asset");
    let (server, files) = spawn_server("interface", Some(pages.clone())).await;

    for path in ["/", "/index.html", "/channels/12/34"] {
        let response = server
            .client
            .get(format!("{}{path}", server.http))
            .send()
            .await
            .expect("page request");
        assert_eq!(response.status(), StatusCode::OK, "{path}");
        assert_eq!(
            response
                .headers()
                .get("content-security-policy")
                .and_then(|value| value.to_str().ok()),
            Some(UI_CONTENT_POLICY),
            "{path}"
        );
        assert_eq!(
            response
                .headers()
                .get("x-content-type-options")
                .and_then(|value| value.to_str().ok()),
            Some("nosniff")
        );
        let page = response.text().await.expect("page body");
        assert!(page.contains(UI_SAME_ORIGIN_META), "{path}: {page}");
        assert!(page.contains("<div id=\"app\"></div>"));
        assert!(page.find(UI_SAME_ORIGIN_META) < page.find("</head>"));
    }

    let asset = server
        .client
        .get(format!("{}/assets/app.js", server.http))
        .send()
        .await
        .expect("asset request");
    assert_eq!(asset.status(), StatusCode::OK);
    assert!(asset
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|kind| kind.contains("javascript")));
    assert_eq!(
        asset.text().await.expect("asset body"),
        "export const marque = 42;"
    );

    let unknown = server
        .client
        .get(format!("{}/api/v1/route-inconnue", server.http))
        .send()
        .await
        .expect("unknown api route");
    assert_eq!(unknown.status(), StatusCode::NOT_FOUND);
    assert!(!unknown
        .text()
        .await
        .expect("unknown body")
        .contains("<div id=\"app\">"));
    let health = server
        .client
        .get(format!("{}/health", server.http))
        .send()
        .await
        .expect("health");
    assert_eq!(health.text().await.expect("health body"), "ok");
    let (status, instance) = server.send(Method::GET, "/instance", None, None).await;
    assert_eq!(status, StatusCode::OK, "instance: {instance}");

    let (plain, plain_files) = spawn_server("sans-interface", None).await;
    let absent = plain
        .client
        .get(format!("{}/", plain.http))
        .send()
        .await
        .expect("root without interface");
    assert_eq!(absent.status(), StatusCode::NOT_FOUND);
    for directory in [files, plain_files, pages] {
        let _ = std::fs::remove_dir_all(directory);
    }
}
