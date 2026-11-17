use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::voice::{
    SfuCommand, SfuParticipantStatus, SfuReply, SimulcastLayer, StreamQuality, TrackKind,
    VideoSource,
};
use rcord_proto::Permissions;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use rcord_voice::simulcast::{select_layer, LayerPlan};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const MEDIA_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const VIDEO_INTERVAL: Duration = Duration::from_millis(33);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_VOICE_STATE_UPDATE: u64 = 4;
const OP_HELLO: u64 = 10;
const SIMULCAST: [&str; 3] = ["low", "mid", "high"];

static NEXT_WORKER: AtomicU8 = AtomicU8::new(70);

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

fn test_config(voice_control_addr: SocketAddr) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j4-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 16,
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: Some(voice_control_addr.to_string()),
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(voice_control_addr: SocketAddr) -> TestServer {
    let config = test_config(voice_control_addr);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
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

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "correct horse battery" }))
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
            .request(method, self.url(path))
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

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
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

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn create_guild(&self, owner: &Account, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Salle de diffusion" }))
            .await;
        assert_eq!(status, StatusCode::OK);
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK);
        let code = invite["code"].as_str().expect("invite code").to_string();
        for guest in guests {
            let (status, _) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK);
        }
        guild_id
    }

    async fn voice_channel(&self, account: &Account, guild_id: Snowflake) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .and_then(|channel| channel["id"].snowflake())
            .expect("voice channel")
    }

    async fn streamers_role(&self, owner: &Account, guild_id: Snowflake) -> Snowflake {
        let permissions = Permissions::everyone_default() | Permissions::STREAM;
        let (status, role) = self
            .post(
                &format!("/guilds/{guild_id}/roles"),
                owner,
                json!({ "name": "Diffuseurs", "permissions": permissions.bits(), "position": 1 }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{role}");
        role["id"].snowflake().expect("role id")
    }

    async fn stream_state(&self, account: &Account, body: Value) -> (StatusCode, Value) {
        self.patch("/voice/state", account, body).await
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

async fn next_dispatch(socket: &mut Socket, event: &str) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event {
            return frame;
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

async fn connect_as(server: &TestServer, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    next_dispatch(&mut socket, "READY").await;
    socket
}

async fn voice_state_where(
    socket: &mut Socket,
    user_id: Snowflake,
    check: impl Fn(&Value) -> bool,
) -> Value {
    loop {
        let frame = next_dispatch(socket, "VOICE_STATE_UPDATE").await;
        if frame["d"]["user_id"].snowflake() == Some(user_id) && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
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

    fn show(&mut self, source: VideoSource, layers: &[(Option<&str>, &[u8])]) -> usize {
        let written = self.client.send_video(Instant::now(), source, layers);
        self.service();
        written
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

async fn broadcast(
    peers: &mut [&mut Peer],
    publisher: usize,
    source: VideoSource,
    frames: &[(Option<&str>, Vec<u8>)],
    rounds: usize,
) {
    let layers: Vec<(Option<&str>, &[u8])> = frames
        .iter()
        .map(|(rid, frame)| (*rid, frame.as_slice()))
        .collect();
    for _ in 0..rounds {
        peers[publisher].show(source, &layers);
        let deadline = Instant::now() + VIDEO_INTERVAL;
        while Instant::now() < deadline {
            for peer in peers.iter_mut() {
                peer.service();
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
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

async fn resubscribe(server: &TestServer, account: &Account, peer: &Peer) -> (StatusCode, Value) {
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
        resubscribe(server, account, peer).await
    } else {
        negotiate(server, account, peer, None, sources).await
    };
    assert_eq!(status, StatusCode::OK, "{answer}");
}

async fn enter(
    server: &TestServer,
    account: &Account,
    peer: &mut Peer,
    guild_id: Snowflake,
    channel_id: Snowflake,
) {
    let (status, joined) = server
        .post(
            "/voice/join",
            account,
            json!({ "guild_id": guild_id, "channel_id": channel_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert_eq!(joined["mode"], "sfu", "{joined}");
    let token = joined["token"].as_str().expect("voice token").to_owned();
    let sources: Vec<Snowflake> = joined["participants"]
        .as_array()
        .expect("participants")
        .iter()
        .filter_map(|id| id.snowflake())
        .collect();
    let (status, answer) = negotiate(server, account, peer, Some(&token), &sources).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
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

fn status_of(statuses: &[SfuParticipantStatus], user_id: Snowflake) -> &SfuParticipantStatus {
    statuses
        .iter()
        .find(|status| status.user_id == user_id)
        .expect("participant status")
}

fn keyframe(tag: u8) -> Vec<u8> {
    let mut frame = vec![0x10, tag, 0x9d, 0x01, 0x2a];
    frame.resize(600, tag);
    frame
}

fn delta(tag: u8) -> Vec<u8> {
    let mut frame = vec![0x11, tag];
    frame.resize(200, tag);
    frame
}

fn simulcast(frame: fn(u8) -> Vec<u8>) -> Vec<(Option<&'static str>, Vec<u8>)> {
    vec![
        (Some(SIMULCAST[0]), frame(b'L')),
        (Some(SIMULCAST[1]), frame(b'M')),
        (Some(SIMULCAST[2]), frame(b'H')),
    ]
}

fn single(frame: Vec<u8>) -> Vec<(Option<&'static str>, Vec<u8>)> {
    vec![(None, frame)]
}

fn last_tag(peer: &Peer, publisher: Snowflake, source: VideoSource) -> Option<u8> {
    peer.client
        .last_video_from(publisher, source)
        .and_then(|frame| frame.get(1).copied())
}

#[tokio::test]
async fn screen_shares_and_cameras_reach_only_their_viewers_through_the_sfu() {
    let control = spawn_sfu().await;
    let server = spawn_server(control).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server.create_guild(&alice, &[&bob, &carol, &dave]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let streamers = server.streamers_role(&alice, guild_id).await;
    let (status, _) = server
        .put(
            &format!("/guilds/{guild_id}/members/{}/roles/{streamers}", bob.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mut alice_ws = connect_as(&server, &alice).await;
    let _bob_ws = connect_as(&server, &bob).await;
    let mut carol_ws = connect_as(&server, &carol).await;
    let mut dave_ws = connect_as(&server, &dave).await;

    let (status, _) = server
        .stream_state(&dave, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let mut a = Peer::bind(alice.id).await;
    let mut b = Peer::bind(bob.id).await;
    let mut c = Peer::bind(carol.id).await;
    let mut d = Peer::bind(dave.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby).await;
    enter(&server, &bob, &mut b, guild_id, lobby).await;
    enter(&server, &carol, &mut c, guild_id, lobby).await;
    enter(&server, &dave, &mut d, guild_id, lobby).await;
    let everyone = [alice.id, bob.id, carol.id, dave.id];
    for (account, peer) in [(&alice, &mut a), (&bob, &mut b), (&carol, &mut c)] {
        let others: Vec<Snowflake> = everyone
            .iter()
            .copied()
            .filter(|id| *id != account.id)
            .collect();
        let (status, answer) = negotiate(&server, account, peer, None, &others).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
    assert!(
        settle(&mut [&mut a, &mut b, &mut c, &mut d], |peers| peers
            .iter()
            .all(|peer| peer.client.connected()))
        .await
    );

    for body in [
        json!({ "self_stream": true }),
        json!({ "self_video": true }),
        json!({ "self_stream": true, "self_video": false }),
    ] {
        let (status, refused) = server.stream_state(&dave, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    }
    let (status, _) = server.stream_state(&dave, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, quiet) = server
        .stream_state(&dave, json!({ "self_stream": false, "self_video": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{quiet}");
    send_op(
        &mut dave_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": lobby, "self_mute": true, "self_stream": true, "self_video": true }),
    )
    .await;
    let gated = voice_state_where(&mut alice_ws, dave.id, |state| state["self_mute"] == true).await;
    assert_eq!(gated["self_stream"], false);
    assert_eq!(gated["self_video"], false);

    let (status, live) = server
        .stream_state(&alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{live}");
    assert_eq!(live["self_stream"], true);
    assert_eq!(live["self_video"], false);
    let seen = voice_state_where(&mut carol_ws, alice.id, |state| {
        state["self_stream"] == true
    })
    .await;
    assert_eq!(seen["channel_id"].snowflake(), Some(lobby));
    let (status, live) = server
        .stream_state(&bob, json!({ "self_stream": true, "self_video": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{live}");
    assert_eq!(live["self_video"], true);
    voice_state_where(&mut carol_ws, bob.id, |state| {
        state["self_stream"] == true && state["self_video"] == true
    })
    .await;

    a.client.publish(VideoSource::Screen, &SIMULCAST);
    let peers_of_alice = [bob.id, carol.id, dave.id];
    let (status, answer) = negotiate(&server, &alice, &mut a, None, &peers_of_alice).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    b.client.publish(VideoSource::Screen, &[]);
    b.client.publish(VideoSource::Camera, &[]);
    let peers_of_bob = [alice.id, carol.id, dave.id];
    let (status, answer) = negotiate(&server, &bob, &mut b, None, &peers_of_bob).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    idle(&mut [&mut a, &mut b, &mut c, &mut d], QUIET).await;
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        0,
        VideoSource::Screen,
        &simulcast(keyframe),
        3,
    )
    .await;
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        1,
        VideoSource::Screen,
        &single(keyframe(b'S')),
        2,
    )
    .await;
    assert_eq!(c.client.video_frames_received(), 0);
    assert_eq!(d.client.video_frames_received(), 0);
    let statuses = sfu_status(control).await;
    let alice_status = status_of(&statuses, alice.id);
    assert!(alice_status.stream && !alice_status.video);
    assert_eq!(alice_status.publishing.len(), 1);
    assert_eq!(
        alice_status.publishing[0].layers,
        [
            SimulcastLayer::Low,
            SimulcastLayer::Mid,
            SimulcastLayer::High
        ]
    );
    assert_eq!(status_of(&statuses, bob.id).publishing.len(), 2);
    let asked_before = a
        .client
        .keyframe_requests(VideoSource::Screen, Some("high"));

    let peers_of_carol = [alice.id, bob.id, dave.id];
    watch(
        &server,
        &carol,
        &mut c,
        &peers_of_carol,
        alice.id,
        VideoSource::Screen,
        StreamQuality::Hd1080,
    )
    .await;
    watch(
        &server,
        &carol,
        &mut c,
        &peers_of_carol,
        bob.id,
        VideoSource::Screen,
        StreamQuality::Auto,
    )
    .await;
    assert!(
        settle(&mut [&mut a, &mut b, &mut c, &mut d], |peers| peers[0]
            .client
            .keyframe_requests(VideoSource::Screen, Some("high"))
            > asked_before)
        .await,
        "subscribing asks the publisher for a keyframe"
    );
    assert_eq!(
        a.client.keyframe_requests(VideoSource::Screen, Some("mid")),
        0
    );
    for _ in 0..3 {
        broadcast(
            &mut [&mut a, &mut b, &mut c, &mut d],
            0,
            VideoSource::Screen,
            &simulcast(keyframe),
            1,
        )
        .await;
        broadcast(
            &mut [&mut a, &mut b, &mut c, &mut d],
            1,
            VideoSource::Screen,
            &single(keyframe(b'S')),
            1,
        )
        .await;
        broadcast(
            &mut [&mut a, &mut b, &mut c, &mut d],
            1,
            VideoSource::Camera,
            &single(keyframe(b'C')),
            1,
        )
        .await;
    }
    assert!(
        settle(&mut [&mut a, &mut b, &mut c, &mut d], |peers| {
            peers[2]
                .client
                .video_frames_from(alice.id, VideoSource::Screen)
                >= 2
                && peers[2]
                    .client
                    .video_frames_from(bob.id, VideoSource::Screen)
                    >= 2
        })
        .await
    );
    assert_eq!(last_tag(&c, alice.id, VideoSource::Screen), Some(b'H'));
    assert_eq!(last_tag(&c, bob.id, VideoSource::Screen), Some(b'S'));
    assert_eq!(c.client.video_frames_from(bob.id, VideoSource::Camera), 0);
    assert_eq!(d.client.video_frames_received(), 0);
    assert_eq!(b.client.video_frames_received(), 0);
    assert!(a.client.connected() && d.client.connected());
    assert!(a
        .client
        .send_frame(Instant::now(), b"alice speaks over her screen"));
    assert!(
        settle(&mut [&mut a, &mut b, &mut c, &mut d], |peers| peers[3]
            .client
            .frames_from(alice.id)
            > 0)
        .await
    );
    assert_eq!(d.client.video_frames_received(), 0);

    let peers_of_dave = [alice.id, bob.id, carol.id];
    watch(
        &server,
        &dave,
        &mut d,
        &peers_of_dave,
        bob.id,
        VideoSource::Camera,
        StreamQuality::Auto,
    )
    .await;
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        1,
        VideoSource::Camera,
        &single(keyframe(b'C')),
        3,
    )
    .await;
    assert!(
        settle(&mut [&mut a, &mut b, &mut c, &mut d], |peers| peers[3]
            .client
            .video_frames_from(bob.id, VideoSource::Camera)
            > 0)
        .await
    );
    assert_eq!(last_tag(&d, bob.id, VideoSource::Camera), Some(b'C'));
    assert_eq!(d.client.video_frames_from(alice.id, VideoSource::Screen), 0);
    assert_eq!(d.client.video_frames_from(bob.id, VideoSource::Screen), 0);

    assert!(c
        .client
        .watch(alice.id, VideoSource::Screen, StreamQuality::Hd720));
    let (status, answer) = resubscribe(&server, &carol, &c).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        0,
        VideoSource::Screen,
        &simulcast(delta),
        3,
    )
    .await;
    assert_eq!(last_tag(&c, alice.id, VideoSource::Screen), Some(b'H'));
    assert!(
        settle(&mut [&mut a, &mut b, &mut c, &mut d], |peers| peers[0]
            .client
            .keyframe_requests(VideoSource::Screen, Some("mid"))
            > 0)
        .await,
        "switching to 720p30 asks for a keyframe on the middle layer"
    );
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        0,
        VideoSource::Screen,
        &simulcast(keyframe),
        2,
    )
    .await;
    assert!(
        settle(&mut [&mut a, &mut b, &mut c, &mut d], |peers| last_tag(
            &*peers[2],
            alice.id,
            VideoSource::Screen
        ) == Some(
            b'M'
        ))
        .await
    );
    let statuses = sfu_status(control).await;
    let carol_status = status_of(&statuses, carol.id);
    let watching_alice = carol_status
        .watching
        .iter()
        .find(|watch| watch.user_id == alice.id)
        .expect("carol watches alice");
    assert_eq!(watching_alice.quality, StreamQuality::Hd720);
    assert_eq!(watching_alice.layer, Some(SimulcastLayer::Mid));

    assert!(c
        .client
        .watch(alice.id, VideoSource::Screen, StreamQuality::Auto));
    let (status, answer) = resubscribe(&server, &carol, &c).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let before = status_of(&sfu_status(control).await, carol.id).downlink_kbps;
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        0,
        VideoSource::Screen,
        &simulcast(keyframe),
        3,
    )
    .await;
    idle(&mut [&mut a, &mut b, &mut c, &mut d], QUIET).await;
    let statuses = sfu_status(control).await;
    let carol_status = status_of(&statuses, carol.id);
    let after = carol_status.downlink_kbps;
    let automatic = carol_status
        .watching
        .iter()
        .find(|watch| watch.user_id == alice.id)
        .expect("carol watches alice");
    assert_eq!(automatic.quality, StreamQuality::Auto);
    let layer = automatic.layer.expect("a layer is forwarded");
    assert!(
        [
            select_layer(before, None, &LayerPlan::DEFAULT),
            select_layer(after, None, &LayerPlan::DEFAULT),
        ]
        .contains(&layer),
        "{layer:?} for {before} then {after} kbit/s"
    );

    assert!(c.client.unwatch(bob.id, VideoSource::Screen));
    let (status, answer) = resubscribe(&server, &carol, &c).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let from_bob = c.client.video_frames_from(bob.id, VideoSource::Screen);
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        1,
        VideoSource::Screen,
        &single(keyframe(b'S')),
        3,
    )
    .await;
    idle(&mut [&mut a, &mut b, &mut c, &mut d], QUIET).await;
    assert_eq!(
        c.client.video_frames_from(bob.id, VideoSource::Screen),
        from_bob
    );

    let (status, stopped) = server
        .stream_state(&alice, json!({ "self_stream": false }))
        .await;
    assert_eq!(status, StatusCode::OK, "{stopped}");
    voice_state_where(&mut carol_ws, alice.id, |state| {
        state["self_stream"] == false
    })
    .await;
    idle(&mut [&mut a, &mut b, &mut c, &mut d], QUIET).await;
    let from_alice = c.client.video_frames_from(alice.id, VideoSource::Screen);
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        0,
        VideoSource::Screen,
        &simulcast(keyframe),
        3,
    )
    .await;
    idle(&mut [&mut a, &mut b, &mut c, &mut d], QUIET).await;
    assert_eq!(
        c.client.video_frames_from(alice.id, VideoSource::Screen),
        from_alice
    );

    let (status, _) = server
        .delete(
            &format!("/guilds/{guild_id}/members/{}/roles/{streamers}", bob.id),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let revoked = voice_state_where(&mut carol_ws, bob.id, |state| {
        state["self_stream"] == false && state["self_video"] == false
    })
    .await;
    assert_eq!(revoked["channel_id"].snowflake(), Some(lobby));
    idle(&mut [&mut a, &mut b, &mut c, &mut d], QUIET).await;
    let camera_frames = d.client.video_frames_from(bob.id, VideoSource::Camera);
    broadcast(
        &mut [&mut a, &mut b, &mut c, &mut d],
        1,
        VideoSource::Camera,
        &single(keyframe(b'C')),
        3,
    )
    .await;
    idle(&mut [&mut a, &mut b, &mut c, &mut d], QUIET).await;
    assert_eq!(
        d.client.video_frames_from(bob.id, VideoSource::Camera),
        camera_frames
    );
    let (status, _) = server
        .stream_state(&bob, json!({ "self_video": true }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let statuses = sfu_status(control).await;
    let bob_status = status_of(&statuses, bob.id);
    assert!(!bob_status.stream && !bob_status.video);
}

async fn negotiate_profiled(
    server: &TestServer,
    account: &Account,
    peer: &mut Peer,
    sources: &[Snowflake],
    profile: &str,
) -> (StatusCode, Value) {
    let (sdp, subscriptions) = peer.client.offer(sources).expect("offer");
    let mut publications = serde_json::to_value(peer.client.publications()).expect("publications");
    for publication in publications.as_array_mut().expect("publication list") {
        if publication.get("track").is_none() {
            publication["profile"] = json!(profile);
        }
    }
    let body = json!({
        "session": peer.session.clone(),
        "sdp": sdp,
        "subscriptions": serde_json::to_value(&subscriptions).expect("subscriptions"),
        "publications": publications,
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

#[tokio::test]
async fn sixty_frame_profiles_and_screen_audio_reach_only_screen_viewers_through_the_sfu() {
    let control = spawn_sfu().await;
    let server = spawn_server(control).await;
    let alice = server.register("alice_sixty").await;
    let bob = server.register("bob_sixty").await;
    let carol = server.register("carol_sixty").await;
    let guild_id = server.create_guild(&alice, &[&bob, &carol]).await;
    let lobby = server.voice_channel(&alice, guild_id).await;
    let mut a = Peer::bind(alice.id).await;
    let mut b = Peer::bind(bob.id).await;
    let mut c = Peer::bind(carol.id).await;
    enter(&server, &alice, &mut a, guild_id, lobby).await;
    enter(&server, &bob, &mut b, guild_id, lobby).await;
    enter(&server, &carol, &mut c, guild_id, lobby).await;
    assert!(
        settle(&mut [&mut a, &mut b, &mut c], |peers| peers
            .iter()
            .all(|peer| peer.client.connected()))
        .await
    );
    let (status, live) = server
        .stream_state(&alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{live}");

    a.client.publish(VideoSource::Screen, &SIMULCAST);
    a.client.publish_screen_audio();
    let (status, answer) =
        negotiate_profiled(&server, &alice, &mut a, &[bob.id, carol.id], "1080p60").await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (status, refused) = server
        .post(
            "/voice/sfu",
            &alice,
            json!({
                "session": a.session.clone(),
                "sdp": "v=0",
                "publications": [
                    { "mid": "8", "source": "camera", "track": "audio" }
                ],
            }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");

    assert!(!b
        .client
        .watch(alice.id, VideoSource::Screen, StreamQuality::Auto));
    assert!(!b.client.hear_screen(alice.id));
    let (status, answer) = negotiate(&server, &bob, &mut b, None, &[alice.id, carol.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(!c.client.hear_screen(alice.id));
    let (status, answer) = negotiate(&server, &carol, &mut c, None, &[alice.id, bob.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;

    for round in 0..40 {
        let frames = if round % 10 == 0 {
            simulcast(keyframe)
        } else {
            simulcast(delta)
        };
        let layers: Vec<(Option<&str>, &[u8])> = frames
            .iter()
            .map(|(rid, frame)| (*rid, frame.as_slice()))
            .collect();
        a.show(VideoSource::Screen, &layers);
        assert!(a.client.send_screen_audio(Instant::now(), &[0x5a; 160]));
        let deadline = Instant::now() + VIDEO_INTERVAL;
        while Instant::now() < deadline {
            for peer in [&mut a, &mut b, &mut c] {
                peer.service();
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    }
    assert!(
        settle(&mut [&mut a, &mut b, &mut c], |peers| peers[1]
            .client
            .screen_audio_from(alice.id)
            > 10)
        .await
    );
    idle(&mut [&mut a, &mut b, &mut c], QUIET).await;
    assert_eq!(c.client.screen_audio_from(alice.id), 0);
    assert_eq!(c.client.video_frames_received(), 0);
    assert!(b.client.video_frames_from(alice.id, VideoSource::Screen) > 0);

    let statuses = sfu_status(control).await;
    let publisher = status_of(&statuses, alice.id);
    assert!(publisher
        .publishing
        .iter()
        .any(|published| published.source == VideoSource::Screen
            && published.track == TrackKind::Video
            && published.profile == Some(StreamQuality::Hd1080p60)));
    assert!(publisher
        .publishing
        .iter()
        .any(|published| published.track == TrackKind::Audio && published.layers.is_empty()));
    assert!(publisher.screen_audio_frames_in > 20);
    assert!(publisher.video_frames_in > 0);
    let viewer = status_of(&statuses, bob.id);
    assert!(viewer.screen_audio_frames_out > 10);
    assert!(viewer
        .watching
        .iter()
        .any(|watch| watch.user_id == alice.id && watch.track == TrackKind::Audio));
    let listener = status_of(&statuses, carol.id);
    assert_eq!(listener.screen_audio_frames_out, 0);
    assert_eq!(listener.video_frames_out, 0);
    assert!(listener
        .watching
        .iter()
        .all(|watch| watch.track == TrackKind::Audio));
}
