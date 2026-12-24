use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::voice::{
    SfuCodecs, SfuCommand, SfuLimits, SfuParticipantStatus, SfuReply, SimulcastLayer,
    StreamQuality, VideoCodec, VideoSource,
};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const MEDIA_TIMEOUT: Duration = Duration::from_secs(10);
const VIDEO_INTERVAL: Duration = Duration::from_millis(33);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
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

async fn spawn_sfu(limits: SfuLimits) -> SocketAddr {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let control_addr = control.local_addr().expect("control address");
    let mut engine = Engine::new(SECRET, candidate);
    engine.set_limits(limits);
    tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        engine,
        SECRET.to_owned(),
    ));
    control_addr
}

fn test_config(voice_control_addr: SocketAddr) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j61a-unused");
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
    let worker = crate::common::next_worker();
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

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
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

struct Peer {
    client: SfuClient,
    socket: UdpSocket,
    session: Option<String>,
    drop_every: u32,
    seen: u32,
}

impl Peer {
    async fn bind(user_id: Snowflake) -> Self {
        Self::bind_with(user_id, None).await
    }

    async fn bind_with(user_id: Snowflake, codecs: Option<SfuCodecs>) -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("client socket");
        let local = socket.local_addr().expect("client address");
        let client = match codecs {
            Some(codecs) => SfuClient::with_codecs(user_id, local, Instant::now(), codecs),
            None => SfuClient::new(user_id, local, Instant::now()),
        };
        Self {
            client,
            socket,
            session: None,
            drop_every: 0,
            seen: 0,
        }
    }

    fn throttle(&mut self, every: u32) {
        self.drop_every = every;
    }

    fn lost(&mut self, datagram: &[u8]) -> bool {
        let rtp = datagram.first().is_some_and(|first| first >> 6 == 2)
            && datagram
                .get(1)
                .is_some_and(|kind| !(64..=95).contains(&(kind & 0x7F)));
        if !rtp || self.drop_every == 0 {
            return false;
        }
        self.seen = self.seen.wrapping_add(1);
        self.seen.is_multiple_of(self.drop_every)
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
                    if !self.lost(&buf[..len]) {
                        self.client.handle(Instant::now(), source, &buf[..len]);
                    }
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
        "codecs": peer.client.codecs(),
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

fn last_tag(peer: &Peer, publisher: Snowflake, source: VideoSource) -> Option<u8> {
    peer.client
        .last_video_from(publisher, source)
        .and_then(|frame| frame.get(1).copied())
}

fn av1_frame(key: bool, tag: u8) -> Vec<u8> {
    let mut frame = if key {
        vec![0x0A, 0x01, 0x00, 0x32, 0x40]
    } else {
        vec![0x32, 0x40]
    };
    frame.extend(std::iter::repeat_n(tag, 0x40));
    frame
}

fn av1_layers(key: bool) -> Vec<(Option<&'static str>, Vec<u8>)> {
    vec![
        (Some(SIMULCAST[0]), av1_frame(key, b'L')),
        (Some(SIMULCAST[1]), av1_frame(key, b'M')),
        (Some(SIMULCAST[2]), av1_frame(key, b'H')),
    ]
}

fn every_codec() -> SfuCodecs {
    SfuCodecs {
        send: VideoCodec::PREFERENCE.to_vec(),
        receive: VideoCodec::PREFERENCE.to_vec(),
    }
}

async fn layer_of(server: &TestServer, viewer: &Account) -> Option<SimulcastLayer> {
    let (status, stats) = server.get("/voice/sfu/stats", viewer).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    let stats: SfuParticipantStatus = serde_json::from_value(stats).expect("stats shape");
    stats.watching.first().and_then(|watching| watching.layer)
}

async fn stream_until(
    server: &TestServer,
    peers: &mut [&mut Peer],
    viewers: &[&Account],
    expected: &[Option<SimulcastLayer>],
    within: Duration,
) -> Vec<Option<SimulcastLayer>> {
    let deadline = Instant::now() + within;
    let mut round = 0usize;
    let mut seen = Vec::new();
    while Instant::now() < deadline {
        let frames = if round.is_multiple_of(30) {
            simulcast(keyframe)
        } else {
            simulcast(delta)
        };
        broadcast(peers, 0, VideoSource::Screen, &frames, 1).await;
        if round % 15 == 14 {
            seen.clear();
            for viewer in viewers {
                seen.push(layer_of(server, viewer).await);
            }
            if seen == expected {
                return seen;
            }
        }
        round += 1;
    }
    seen
}

async fn stream_until_status(
    control: SocketAddr,
    peers: &mut [&mut Peer],
    within: Duration,
    until: impl Fn(&[SfuParticipantStatus]) -> bool,
) -> Vec<SfuParticipantStatus> {
    let deadline = Instant::now() + within;
    let mut round = 0usize;
    loop {
        let statuses = sfu_status(control).await;
        if until(&statuses) || Instant::now() >= deadline {
            return statuses;
        }
        let frames = if round.is_multiple_of(30) {
            simulcast(keyframe)
        } else {
            simulcast(delta)
        };
        broadcast(peers, 0, VideoSource::Screen, &frames, 1).await;
        round += 1;
    }
}

#[tokio::test]
async fn a_clean_viewer_climbs_to_high_while_a_lossy_one_stays_low_and_manual_choices_win() {
    let control = spawn_sfu(SfuLimits::default()).await;
    let server = spawn_server(control).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, &[&bob, &carol]).await;
    let channel_id = server.voice_channel(&alice, guild_id).await;
    let mut alice_peer = Peer::bind(alice.id).await;
    let mut bob_peer = Peer::bind(bob.id).await;
    let mut carol_peer = Peer::bind(carol.id).await;
    enter(&server, &alice, &mut alice_peer, guild_id, channel_id).await;
    enter(&server, &bob, &mut bob_peer, guild_id, channel_id).await;
    enter(&server, &carol, &mut carol_peer, guild_id, channel_id).await;
    assert!(
        settle(
            &mut [&mut alice_peer, &mut bob_peer, &mut carol_peer],
            |peers| peers.iter().all(|peer| peer.client.connected())
        )
        .await
    );
    let (status, body) = server
        .stream_state(&alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    alice_peer.client.publish(VideoSource::Screen, &SIMULCAST);
    let (status, answer) =
        negotiate(&server, &alice, &mut alice_peer, None, &[bob.id, carol.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["limits"], json!({}), "{answer}");
    for (account, peer) in [(&bob, &mut bob_peer), (&carol, &mut carol_peer)] {
        watch(
            &server,
            account,
            peer,
            &[alice.id],
            alice.id,
            VideoSource::Screen,
            StreamQuality::Auto,
        )
        .await;
    }
    carol_peer.throttle(3);
    let reached = stream_until(
        &server,
        &mut [&mut alice_peer, &mut bob_peer, &mut carol_peer],
        &[&bob, &carol],
        &[Some(SimulcastLayer::High), Some(SimulcastLayer::Low)],
        Duration::from_secs(25),
    )
    .await;
    assert_eq!(
        reached,
        [Some(SimulcastLayer::High), Some(SimulcastLayer::Low)]
    );
    assert!(
        settle(&mut [&mut bob_peer, &mut carol_peer], |peers| {
            last_tag(peers[0], alice.id, VideoSource::Screen) == Some(b'H')
                && last_tag(peers[1], alice.id, VideoSource::Screen) == Some(b'L')
        })
        .await
    );
    let statuses = stream_until_status(
        control,
        &mut [&mut alice_peer, &mut bob_peer, &mut carol_peer],
        Duration::from_secs(25),
        |statuses| {
            let publishing = &status_of(statuses, alice.id).publishing;
            status_of(statuses, carol.id)
                .loss_permille
                .unwrap_or_default()
                >= 20
                && publishing
                    .first()
                    .is_some_and(|layers| layers.audience == [1, 0, 1])
        },
    )
    .await;
    let lossy = status_of(&statuses, carol.id);
    assert!(lossy.loss_permille.unwrap_or_default() >= 20, "{lossy:?}");
    let alice_status = status_of(&statuses, alice.id);
    assert_eq!(alice_status.publishing[0].audience, [1, 0, 1]);

    watch(
        &server,
        &carol,
        &mut carol_peer,
        &[alice.id],
        alice.id,
        VideoSource::Screen,
        StreamQuality::High,
    )
    .await;
    watch(
        &server,
        &bob,
        &mut bob_peer,
        &[alice.id],
        alice.id,
        VideoSource::Screen,
        StreamQuality::DataSaver,
    )
    .await;
    let chosen = stream_until(
        &server,
        &mut [&mut alice_peer, &mut bob_peer, &mut carol_peer],
        &[&bob, &carol],
        &[Some(SimulcastLayer::Low), Some(SimulcastLayer::High)],
        Duration::from_secs(10),
    )
    .await;
    assert_eq!(
        chosen,
        [Some(SimulcastLayer::Low), Some(SimulcastLayer::High)]
    );
    let (status, stats) = server.get("/voice/sfu/stats", &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stats["user_id"], json!(carol.id.to_string()));
    assert_eq!(stats["watching"][0]["quality"], "high");
    assert_eq!(stats["watching"][0]["codec"], "vp8");
}

#[tokio::test]
async fn the_stream_codec_is_the_best_every_viewer_decodes_and_comes_back_when_the_last_one_leaves()
{
    let control = spawn_sfu(SfuLimits {
        layer_kbps: Some(8_000),
        egress_kbps: Some(40_000),
    })
    .await;
    let server = spawn_server(control).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, &[&bob, &carol]).await;
    let channel_id = server.voice_channel(&alice, guild_id).await;
    let mut alice_gateway = connect_as(&server, &alice).await;
    let mut alice_peer = Peer::bind_with(alice.id, Some(every_codec())).await;
    let mut bob_peer = Peer::bind_with(
        bob.id,
        Some(SfuCodecs {
            send: vec![VideoCodec::Vp8],
            receive: vec![VideoCodec::Av1, VideoCodec::Vp8],
        }),
    )
    .await;
    let mut carol_peer = Peer::bind(carol.id).await;
    enter(&server, &alice, &mut alice_peer, guild_id, channel_id).await;
    enter(&server, &bob, &mut bob_peer, guild_id, channel_id).await;
    enter(&server, &carol, &mut carol_peer, guild_id, channel_id).await;
    assert!(
        settle(
            &mut [&mut alice_peer, &mut bob_peer, &mut carol_peer],
            |peers| peers.iter().all(|peer| peer.client.connected())
        )
        .await
    );
    let (status, body) = server
        .stream_state(&alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    alice_peer.client.publish(VideoSource::Screen, &SIMULCAST);
    let (status, answer) =
        negotiate(&server, &alice, &mut alice_peer, None, &[bob.id, carol.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(
        answer["limits"],
        json!({ "layer_kbps": 8000, "egress_kbps": 40000 })
    );
    assert_eq!(
        answer["codecs"],
        json!([{ "channel_id": channel_id.to_string(), "source": "screen", "codec": "av1" }])
    );
    let pushed = next_dispatch(&mut alice_gateway, "VOICE_CODEC_UPDATE").await;
    assert_eq!(pushed["d"]["codec"], "av1");
    alice_peer.client.set_send_codec(VideoCodec::Av1);

    watch(
        &server,
        &bob,
        &mut bob_peer,
        &[alice.id],
        alice.id,
        VideoSource::Screen,
        StreamQuality::High,
    )
    .await;
    broadcast(
        &mut [&mut alice_peer, &mut bob_peer],
        0,
        VideoSource::Screen,
        &av1_layers(true),
        3,
    )
    .await;
    broadcast(
        &mut [&mut alice_peer, &mut bob_peer],
        0,
        VideoSource::Screen,
        &av1_layers(false),
        3,
    )
    .await;
    assert!(
        settle(&mut [&mut bob_peer], |peers| {
            peers[0]
                .client
                .last_video_from(alice.id, VideoSource::Screen)
                .and_then(|frame| frame.last().copied())
                == Some(b'H')
        })
        .await
    );
    let (status, stats) = server.get("/voice/sfu/stats", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stats["watching"][0]["codec"], "av1");

    watch(
        &server,
        &carol,
        &mut carol_peer,
        &[alice.id],
        alice.id,
        VideoSource::Screen,
        StreamQuality::High,
    )
    .await;
    let fallback = next_dispatch(&mut alice_gateway, "VOICE_CODEC_UPDATE").await;
    assert_eq!(
        fallback["d"],
        json!({ "channel_id": channel_id.to_string(), "source": "screen", "codec": "vp8" })
    );
    alice_peer.client.set_send_codec(VideoCodec::Vp8);
    let mut peers = [&mut alice_peer, &mut bob_peer, &mut carol_peer];
    broadcast(&mut peers, 0, VideoSource::Screen, &simulcast(keyframe), 3).await;
    broadcast(&mut peers, 0, VideoSource::Screen, &simulcast(delta), 3).await;
    assert!(
        settle(&mut [&mut bob_peer, &mut carol_peer], |peers| {
            peers
                .iter()
                .all(|peer| last_tag(peer, alice.id, VideoSource::Screen) == Some(b'H'))
        })
        .await
    );
    let (status, stats) = server.get("/voice/sfu/stats", &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(stats["watching"][0]["codec"], "vp8");

    let (status, _) = server.post("/voice/leave", &carol, json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let upgraded = next_dispatch(&mut alice_gateway, "VOICE_CODEC_UPDATE").await;
    assert_eq!(upgraded["d"]["codec"], "av1");
}

#[tokio::test]
async fn a_codec_change_decided_outside_any_request_reaches_the_streamer_through_the_server_sweep()
{
    let control = spawn_sfu(SfuLimits::default()).await;
    let server = spawn_server(control).await;
    let alice = server.register("alice").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, &[&carol]).await;
    let channel_id = server.voice_channel(&alice, guild_id).await;
    let mut alice_gateway = connect_as(&server, &alice).await;
    let mut alice_peer = Peer::bind_with(alice.id, Some(every_codec())).await;
    let mut carol_peer = Peer::bind(carol.id).await;
    enter(&server, &alice, &mut alice_peer, guild_id, channel_id).await;
    enter(&server, &carol, &mut carol_peer, guild_id, channel_id).await;
    assert!(
        settle(&mut [&mut alice_peer, &mut carol_peer], |peers| peers
            .iter()
            .all(|peer| peer.client.connected()))
        .await
    );
    let (status, body) = server
        .stream_state(&alice, json!({ "self_stream": true }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    alice_peer.client.publish(VideoSource::Screen, &SIMULCAST);
    let (status, answer) = negotiate(&server, &alice, &mut alice_peer, None, &[carol.id]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let pushed = next_dispatch(&mut alice_gateway, "VOICE_CODEC_UPDATE").await;
    assert_eq!(pushed["d"]["codec"], "av1");
    watch(
        &server,
        &carol,
        &mut carol_peer,
        &[alice.id],
        alice.id,
        VideoSource::Screen,
        StreamQuality::Auto,
    )
    .await;
    let fallback = next_dispatch(&mut alice_gateway, "VOICE_CODEC_UPDATE").await;
    assert_eq!(fallback["d"]["codec"], "h264");

    let reply = rcord_voice::sfu::request(
        control,
        SECRET,
        &SfuCommand::Disconnect {
            user_id: carol.id,
            channel_id: Some(channel_id),
            session: None,
        },
        Duration::from_secs(5),
    )
    .await
    .expect("the relay drops carol on its own");
    assert_eq!(reply, SfuReply::Done { applied: true });
    tokio::spawn(rcord_server::timers::run_every(
        server.state.clone(),
        Duration::from_millis(200),
        Duration::from_secs(60),
    ));
    let upgraded = next_dispatch(&mut alice_gateway, "VOICE_CODEC_UPDATE").await;
    assert_eq!(
        upgraded["d"],
        json!({ "channel_id": channel_id.to_string(), "source": "screen", "codec": "av1" }),
        "no request of alice or carol carried this change: only the sweep can deliver it"
    );
}

#[tokio::test]
async fn the_stats_route_and_the_codec_list_refuse_what_they_must() {
    let control = spawn_sfu(SfuLimits::default()).await;
    let server = spawn_server(control).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, &[&bob]).await;
    let channel_id = server.voice_channel(&alice, guild_id).await;

    let anonymous = server
        .client
        .get(server.url("/voice/sfu/stats"))
        .send()
        .await
        .expect("anonymous stats");
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    let (status, _) = server.get("/voice/sfu/stats", &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, joined) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id, "channel_id": channel_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{joined}");
    let (status, _) = server.get("/voice/sfu/stats", &alice).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a member without an SFU session has nothing to read"
    );
    let token = joined["token"].as_str().expect("voice token").to_owned();
    let mut alice_peer = Peer::bind(alice.id).await;
    let (sdp, subscriptions) = alice_peer.client.offer(&[]).expect("offer");
    for codecs in [
        json!({ "send": ["vp8", "vp8"], "receive": [] }),
        json!({ "send": ["vp8", "vp9", "av1", "h264", "h265", "vp8", "vp9", "av1", "h264"] }),
    ] {
        let (status, body) = server
            .post(
                "/voice/sfu",
                &alice,
                json!({ "token": token, "sdp": sdp, "subscriptions": subscriptions, "codecs": codecs }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    }
    let (status, body) = server
        .post(
            "/voice/sfu",
            &alice,
            json!({ "token": token, "sdp": sdp, "subscriptions": subscriptions, "codecs": { "send": ["mpeg2"] } }),
        )
        .await;
    assert!(status.is_client_error(), "{status} {body}");
    let (status, answer) = negotiate(&server, &alice, &mut alice_peer, Some(&token), &[]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let (status, body) = server
        .post(
            "/voice/sfu",
            &alice,
            json!({ "session": alice_peer.session, "subscriptions": [], "codecs": { "send": ["vp8"] } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");

    let (status, stats) = server.get("/voice/sfu/stats", &alice).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    assert_eq!(stats["user_id"], json!(alice.id.to_string()));
    assert_eq!(stats["watching"], json!([]));
    let (status, _) = server.get("/voice/sfu/stats", &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let mut last = StatusCode::OK;
    for _ in 0..60 {
        last = server.get("/voice/sfu/stats", &alice).await.0;
        if last == StatusCode::TOO_MANY_REQUESTS {
            break;
        }
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
}
