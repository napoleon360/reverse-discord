use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::{automod, dms, friends, guilds, moderation, roles, sessions, voice};
use rcord_db::Db;
use rcord_proto::ids::{SessionId, Snowflake, SnowflakeGenerator};
use rcord_proto::relay::{RelayDownlink, RelayKind, RelayUplink};
use rcord_proto::social::{ChannelOverwrite, OverwriteTarget};
use rcord_proto::voice::{
    SfuCommand, SfuEnvelope, SfuParticipantStatus, SfuReply, SfuSession, VoiceMode,
};
use rcord_proto::Permissions;
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::gateway::relay_census::{Census, CENSUS_INTERVAL};
use rcord_server::gateway::voice_rights::RightsDesk;
use rcord_server::gateway::voice_state::rounds::Mark;
use rcord_server::gateway::voice_state::Occupation;
use rcord_server::gateway::{bot_voice, voice_places, voice_round, voice_state};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sqlx::{Connection, SqliteConnection};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{watch as gate, Notify};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

mod breakdowns;
mod busy_database;
mod confirmations;
mod crowded;
mod endings;
mod losses;
mod outages;
mod returns;
mod rights_matrix;
mod shared_readings;
mod suspension;
mod withdrawals;
mod writes;

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "correct horse battery";
const PATIENCE: Duration = Duration::from_secs(10);
const PROMPT: Duration = Duration::from_secs(2);
const OPUS_20MS: [u8; 6] = [0xF8, 0xFF, 0xFE, 0x10, 0x20, 0x30];
const OP_IDENTIFY: u64 = 2;
const OP_VOICE_SIGNAL: u64 = 12;
const INTENT_GUILDS: u64 = 1;
const INTENT_GUILD_VOICE_STATES: u64 = 1 << 7;

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Open,
    Cut,
    Legacy,
}

struct Wire {
    address: SocketAddr,
    line: gate::Sender<Line>,
    held: gate::Sender<Option<&'static str>>,
    stuck: Arc<Notify>,
}

impl Wire {
    fn set(&self, line: Line) {
        self.line.send_replace(line);
    }

    fn hold(&self, op: Option<&'static str>) {
        self.held.send_replace(op);
    }

    async fn is_stuck(&self) {
        tokio::time::timeout(PATIENCE, self.stuck.notified())
            .await
            .expect("the held request reached the wire");
    }
}

fn op_of(request: &SfuEnvelope) -> String {
    serde_json::from_str::<Value>(&request.body)
        .ok()
        .and_then(|body| body["op"].as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default()
}

async fn carry(
    server: TcpStream,
    sfu: SocketAddr,
    line: Line,
    mut held: gate::Receiver<Option<&'static str>>,
    stuck: Arc<Notify>,
) -> std::io::Result<()> {
    let mut server = BufReader::new(server);
    let mut request = Vec::new();
    server.read_until(b'\n', &mut request).await?;
    let envelope: SfuEnvelope = serde_json::from_slice(&request)?;
    let op = op_of(&envelope);
    if line == Line::Cut {
        return Ok(());
    }
    if held.borrow().is_some_and(|name| name == op) {
        stuck.notify_one();
        let _ = held
            .wait_for(|name| name.is_none_or(|name| name != op))
            .await;
    }
    if line == Line::Legacy && op == "SESSIONS" {
        let refusal = SfuReply::Error {
            reason: "unauthorized".into(),
        };
        let sealed = SfuEnvelope::seal_reply(SECRET, &envelope, now_secs(), &refusal);
        let mut encoded = serde_json::to_vec(&sealed)?;
        encoded.push(b'\n');
        return server.write_all(&encoded).await;
    }
    let mut upstream = TcpStream::connect(sfu).await?;
    upstream.write_all(&request).await?;
    tokio::io::copy_bidirectional(&mut server, &mut upstream).await?;
    Ok(())
}

async fn wire_to(sfu: SocketAddr) -> Wire {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("wire socket");
    let address = listener.local_addr().expect("wire address");
    let (line, lines) = gate::channel(Line::Open);
    let (held, holds) = gate::channel(None);
    let stuck = Arc::new(Notify::new());
    let arrived = stuck.clone();
    tokio::spawn(async move {
        while let Ok((server, _)) = listener.accept().await {
            let line = *lines.borrow();
            tokio::spawn(carry(server, sfu, line, holds.clone(), arrived.clone()));
        }
    });
    Wire {
        address,
        line,
        held,
        stuck,
    }
}

struct Relay {
    control: SocketAddr,
    task: tokio::task::JoinHandle<anyhow::Result<()>>,
}

async fn relay_on(control: &str) -> Relay {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let listener = TcpListener::bind(control).await.expect("control socket");
    let control = listener.local_addr().expect("control address");
    let task = tokio::spawn(rcord_voice::sfu::serve(
        media,
        listener,
        Engine::new(SECRET, candidate),
        SECRET.to_owned(),
    ));
    Relay { control, task }
}

async fn open_sessions(control: SocketAddr) -> Vec<SfuSession> {
    match rcord_voice::sfu::request(control, SECRET, &SfuCommand::Sessions, PATIENCE)
        .await
        .expect("sfu sessions")
    {
        SfuReply::Sessions { sessions } => sessions,
        other => panic!(
            "expected the open sessions, got {other:?}: rebuild rcord-voice (cargo build -p rcord-voice)"
        ),
    }
}

async fn session_of(control: SocketAddr, user_id: Snowflake) -> Option<String> {
    open_sessions(control)
        .await
        .into_iter()
        .find(|open| open.user_id == user_id)
        .map(|open| open.session)
}

async fn status_of(control: SocketAddr, user_id: Snowflake) -> Option<SfuParticipantStatus> {
    match rcord_voice::sfu::request(control, SECRET, &SfuCommand::Status, PATIENCE)
        .await
        .expect("sfu status")
    {
        SfuReply::Status { participants, .. } => participants
            .into_iter()
            .find(|status| status.user_id == user_id),
        other => panic!("expected a status, got {other:?}"),
    }
}

async fn change_followed(state: &AppState, guild_id: Snowflake) {
    let marked = voice_round::mark(state, Mark::Guild(guild_id));
    voice_round::after(state, marked).await;
}

async fn read_again(state: &AppState) {
    let asked = voice_round::sweep(state);
    voice_round::after(state, asked).await;
}

async fn within(limit: Duration, mut check: impl AsyncFnMut() -> bool) -> bool {
    let deadline = Instant::now() + limit;
    loop {
        if check().await {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

struct Account {
    token: String,
    id: Snowflake,
}

#[derive(Clone, Copy)]
struct Room {
    guild_id: Snowflake,
    channel_id: Snowflake,
}

impl Room {
    fn target(self) -> Value {
        json!({ "guild_id": self.guild_id, "channel_id": self.channel_id })
    }
}

struct Api {
    client: Client,
    http: String,
}

impl Api {
    fn at(address: SocketAddr) -> Self {
        Self {
            client: Client::new(),
            http: format!("http://{address}"),
        }
    }

    fn ws(&self, path: &str) -> String {
        format!("{}{path}", self.http.replacen("http", "ws", 1))
    }

    async fn authenticate(&self, action: &str, username: &str) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/{action}", self.http))
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("authentication request");
        assert_eq!(response.status(), StatusCode::OK, "{action} {username}");
        let body: Value = response.json().await.expect("authentication body");
        Account {
            token: body["token"].as_str().expect("token").to_owned(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http))
            .bearer_auth(&account.token)
            .json(&body)
            .send()
            .await
            .expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn done(&self, method: Method, path: &str, account: &Account, body: Value) -> Value {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    async fn voice_channel(&self, owner: &Account, guild_id: Snowflake, name: &str) -> Room {
        let channel = self
            .done(
                Method::POST,
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": "voice" }),
            )
            .await;
        Room {
            guild_id,
            channel_id: channel["id"].snowflake().expect("channel id"),
        }
    }

    async fn room(&self, owner: &Account, guests: &[&Account]) -> Room {
        let guild = self
            .done(
                Method::POST,
                "/guilds",
                owner,
                json!({ "name": "Salle de voix" }),
            )
            .await;
        let guild_id = guild["id"].snowflake().expect("guild id");
        let invite = self
            .done(
                Method::POST,
                &format!("/guilds/{guild_id}/invites"),
                owner,
                json!({}),
            )
            .await;
        let code = invite["code"].as_str().expect("invite code");
        for guest in guests {
            self.done(Method::POST, &format!("/invites/{code}"), guest, json!({}))
                .await;
        }
        self.voice_channel(owner, guild_id, "Atelier").await
    }

    async fn join(&self, account: &Account, room: Room) -> Value {
        self.done(Method::POST, "/voice/join", account, room.target())
            .await
    }

    async fn offer(
        &self,
        account: &Account,
        peer: &mut Peer,
        token: Option<&str>,
        sources: &[Snowflake],
    ) -> (StatusCode, Value) {
        let (sdp, subscriptions) = peer.client.offer(sources).expect("an offer to send");
        let body = json!({
            "token": token,
            "session": if token.is_some() { None } else { peer.session.clone() },
            "sdp": sdp,
            "subscriptions": subscriptions,
        });
        let (status, answer) = self.call(Method::POST, "/voice/sfu", account, body).await;
        if status == StatusCode::OK {
            assert!(peer
                .client
                .accept(answer["sdp"].as_str().expect("answer sdp")));
            peer.session = answer["session"].as_str().map(str::to_owned);
        }
        (status, answer)
    }

    async fn enter(&self, account: &Account, room: Room, sources: &[Snowflake]) -> Peer {
        let joined = self.join(account, room).await;
        assert_eq!(joined["mode"], "sfu", "{joined}");
        let mut peer = Peer::bind(account.id).await;
        let (status, answer) = self
            .offer(account, &mut peer, joined["token"].as_str(), sources)
            .await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        peer
    }

    async fn subscribe(&self, account: &Account, session: &str) -> (StatusCode, Value) {
        self.call(
            Method::POST,
            "/voice/sfu",
            account,
            json!({ "session": session, "subscriptions": [] }),
        )
        .await
    }

    async fn link(&self, account: &Account) -> Link {
        self.try_link(account).await.expect("relay upgrade")
    }

    async fn try_link(&self, account: &Account) -> Option<Link> {
        let opened = tokio_tungstenite::connect_async(self.ws("/api/v1/voice/relay")).await;
        let (mut socket, _) = opened.ok()?;
        let hello = json!({ "op": "hello", "token": account.token, "webrtc": false });
        socket
            .send(Message::Text(hello.to_string().into()))
            .await
            .expect("hello");
        Some(Link { socket })
    }

    async fn gateway(&self, account: &Account) -> Gateway {
        let (socket, _) = crate::common::connect_async(&self.ws("/gateway"))
            .await
            .expect("gateway upgrade");
        let mut gateway = Gateway { socket };
        gateway
            .send(OP_IDENTIFY, json!({ "token": account.token }))
            .await;
        gateway
            .dispatch("READY", PATIENCE)
            .await
            .expect("a gateway session");
        gateway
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

    fn key(&self) -> &str {
        self.session.as_deref().expect("a session key")
    }

    fn service(&mut self) {
        let mut buffer = [0u8; 2048];
        loop {
            let now = Instant::now();
            if self.client.next_timeout() <= now {
                self.client.timeout(now);
            }
            let socket = &self.socket;
            self.client.drain(&mut |destination, payload| {
                let _ = socket.try_send_to(payload, destination);
            });
            match self.socket.try_recv_from(&mut buffer) {
                Ok((length, source)) => {
                    self.client
                        .handle(Instant::now(), source, &buffer[..length]);
                }
                Err(_) => return,
            }
        }
    }
}

async fn talk(speaker: &mut Peer, others: &mut [&mut Peer], period: Duration) {
    let started = Instant::now();
    let mut spoken = started;
    while started.elapsed() < period {
        if spoken <= Instant::now() {
            speaker.client.send_frame(Instant::now(), &OPUS_20MS);
            spoken += Duration::from_millis(20);
        }
        speaker.service();
        for other in others.iter_mut() {
            other.service();
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
}

async fn talk_until(
    speaker: &mut Peer,
    others: &mut [&mut Peer],
    done: impl Fn(&Peer, &[&mut Peer]) -> bool,
) -> bool {
    let deadline = Instant::now() + PATIENCE;
    while Instant::now() < deadline {
        talk(speaker, others, Duration::from_millis(40)).await;
        if done(speaker, others) {
            return true;
        }
    }
    false
}

struct Link {
    socket: Socket,
}

impl Link {
    async fn next(&mut self, wait: Duration) -> Option<Message> {
        match tokio::time::timeout(wait, self.socket.next()).await {
            Ok(Some(Ok(Message::Close(_)))) | Ok(Some(Err(_))) | Ok(None) => {
                Some(Message::Close(None))
            }
            Ok(Some(Ok(message))) => Some(message),
            Err(_) => None,
        }
    }

    async fn first(&mut self) -> Value {
        loop {
            match self.next(PATIENCE).await.expect("a first message") {
                Message::Text(text) => {
                    let value: Value = serde_json::from_str(&text).expect("relay json");
                    if value["op"] == "ready" || value["op"] == "error" {
                        return value;
                    }
                }
                Message::Close(_) => panic!("the link closed before its first message"),
                _ => {}
            }
        }
    }

    async fn ready(&mut self) {
        let first = self.first().await;
        assert_eq!(first["op"], "ready", "{first}");
    }

    async fn speak(&mut self, stamp: u64) {
        let frame = RelayUplink {
            kind: RelayKind::Audio,
            flags: 0,
            timestamp_us: stamp,
            payload: &OPUS_20MS,
        }
        .encode();
        self.socket
            .send(Message::Binary(frame.into()))
            .await
            .expect("media frame");
    }

    async fn hears(&mut self, wait: Duration) -> Option<Snowflake> {
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.next(left).await? {
                Message::Binary(bytes) => {
                    return RelayDownlink::parse(&bytes).map(|heard| heard.sender)
                }
                Message::Close(_) => return None,
                _ => {}
            }
        }
    }

    async fn closes_within(&mut self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.next(left).await {
                Some(Message::Close(_)) => return true,
                Some(_) => {}
                None => return false,
            }
        }
    }
}

struct Gateway {
    socket: crate::common::GatewaySocket,
}

impl Gateway {
    async fn send(&mut self, op: u64, data: Value) {
        self.socket
            .send(Message::Text(
                json!({ "op": op, "d": data }).to_string().into(),
            ))
            .await
            .expect("gateway send");
    }

    async fn dispatch(&mut self, event: &str, wait: Duration) -> Option<Value> {
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let message = tokio::time::timeout(left, self.socket.next())
                .await
                .ok()??
                .ok()?;
            if let Message::Text(text) = message {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["t"] == event {
                    return Some(frame["d"].clone());
                }
            }
        }
    }
}

struct Scene {
    api: Api,
    state: AppState,
    relay: Relay,
    wire: Wire,
    owner: Account,
    guest: Account,
    room: Room,
}

fn config_for(control: Option<SocketAddr>) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j61a-occupations-unused");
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
        voice_control_addr: control.map(|control| control.to_string()),
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn serve(config: Config, patience: Option<Duration>) -> (Api, AppState) {
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    serve_on(db, config, patience).await
}

async fn serve_on(db: Db, config: Config, patience: Option<Duration>) -> (Api, AppState) {
    let mut state = AppState::new(db, config);
    if let Some(patience) = patience {
        state.rights = Arc::new(RightsDesk::patient(patience));
    }
    *state.ids.lock().await = SnowflakeGenerator::new(crate::common::next_worker());
    let app = rcord_server::app::router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    let address = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    (Api::at(address), state)
}

impl Scene {
    async fn open() -> Self {
        Self::with_relay(true).await
    }

    async fn with_relay(relayed: bool) -> Self {
        Self::stored_in(relayed, None).await
    }

    async fn stored_in(relayed: bool, database: Option<String>) -> Self {
        Self::with_patience(relayed, database, None).await
    }

    async fn with_patience(
        relayed: bool,
        database: Option<String>,
        patience: Option<Duration>,
    ) -> Self {
        let relay = relay_on("127.0.0.1:0").await;
        let wire = wire_to(relay.control).await;
        let mut config = config_for(relayed.then_some(wire.address));
        if let Some(database) = database {
            config.database_url = database;
        }
        Self::serving(relay, wire, config, patience).await
    }

    async fn serving(relay: Relay, wire: Wire, config: Config, patience: Option<Duration>) -> Self {
        let (api, state) = serve(config, patience).await;
        let owner = api.authenticate("register", "alice_host").await;
        let guest = api.authenticate("register", "bob_guest").await;
        let room = api.room(&owner, &[&guest]).await;
        Self {
            api,
            state,
            relay,
            wire,
            owner,
            guest,
            room,
        }
    }

    async fn restarts(&mut self) {
        voice_places::wind_down(&self.state).await;
        self.starts_again().await;
        voice_places::recall(&self.state)
            .await
            .expect("the places written by the server before");
    }

    async fn starts_again(&mut self) {
        let config = self.state.config.clone();
        let (api, state) = serve_on(self.state.db.clone(), config, None).await;
        self.api = api;
        self.state = state;
    }

    async fn phone(&self) -> Account {
        self.api.authenticate("login", "bob_guest").await
    }

    async fn session_of(&self, account: &Account) -> Option<String> {
        session_of(self.relay.control, account.id).await
    }

    async fn loses(&self, account: &Account, key: &str) -> bool {
        within(PROMPT, async || {
            self.session_of(account).await.as_deref() != Some(key)
        })
        .await
    }

    async fn deny_quietly(&self, room: Room, account: &Account, denied: Permissions) {
        roles::upsert_overwrite(
            &self.state.db.pool,
            &ChannelOverwrite {
                channel_id: room.channel_id,
                target_id: account.id,
                target_kind: OverwriteTarget::Member,
                allow: Permissions::empty(),
                deny: denied,
            },
        )
        .await
        .expect("overwrite");
    }

    async fn deny(&self, account: &Account, denied: Permissions) {
        self.api
            .done(
                Method::PUT,
                &format!(
                    "/channels/{}/overwrites/{}",
                    self.room.channel_id, account.id
                ),
                &self.owner,
                json!({ "target_kind": "member", "allow": 0, "deny": denied.bits() }),
            )
            .await;
    }

    async fn moves(&self, account: &Account, room: Room) {
        self.api
            .done(
                Method::PATCH,
                &format!("/guilds/{}/voice-states/{}", room.guild_id, account.id),
                &self.owner,
                json!({ "channel_id": room.channel_id }),
            )
            .await;
    }

    fn device(&self, account: &Account) -> SessionId {
        self.state
            .voice
            .get(account.id)
            .and_then(|seat| seat.session)
            .expect("a seat held by a device")
    }

    fn linked(&self, account: &Account) -> usize {
        self.state.relay.links_of(account.id).len()
    }

    async fn leave(&self, account: &Account) {
        self.api
            .done(Method::POST, "/voice/leave", account, json!({}))
            .await;
    }
}

#[tokio::test]
async fn a_session_opened_before_a_new_entry_is_closed_and_its_key_refused() {
    let scene = Scene::open().await;
    let first = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let (status, _) = scene.api.subscribe(&scene.guest, first.key()).await;
    assert_eq!(status, StatusCode::OK);
    scene.leave(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    assert!(scene.loses(&scene.guest, first.key()).await);
    let (status, refused) = scene.api.subscribe(&scene.guest, first.key()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let mut stale = first;
    let (status, refused) = scene
        .api
        .offer(&scene.guest, &mut stale, None, &[scene.owner.id])
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(scene.session_of(&scene.guest).await, None);
}

#[tokio::test]
async fn entering_again_from_the_same_device_keeps_its_session_with_the_speech_of_the_moment() {
    let scene = Scene::open().await;
    let peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let before = scene.state.voice.get(scene.guest.id).expect("a seat");
    let relayed = status_of(scene.relay.control, scene.guest.id).await;
    assert!(relayed.is_some_and(|status| !status.mute));
    scene
        .deny_quietly(scene.room, &scene.guest, Permissions::SPEAK)
        .await;
    scene.api.join(&scene.guest, scene.room).await;
    let after = scene.state.voice.get(scene.guest.id).expect("a seat");
    assert_eq!(after.occupation, before.occupation);
    assert!(after.speak_denied);
    let (status, answer) = scene.api.subscribe(&scene.guest, peer.key()).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(
        within(PROMPT, async || {
            status_of(scene.relay.control, scene.guest.id)
                .await
                .is_some_and(|status| status.mute)
        })
        .await
    );
}

#[tokio::test]
async fn a_key_kept_from_an_earlier_entry_never_reopens_a_door_even_when_its_closing_was_lost() {
    let scene = Scene::open().await;
    let first = scene.api.enter(&scene.guest, scene.room, &[]).await;
    scene.wire.set(Line::Cut);
    scene.leave(&scene.guest).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    scene.wire.set(Line::Open);
    scene
        .state
        .sfu
        .request(&SfuCommand::Status)
        .await
        .expect("the wire is back");
    scene.api.join(&scene.guest, scene.room).await;
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(first.key()),
        "the closing was lost"
    );
    let (status, refused) = scene.api.subscribe(&scene.guest, first.key()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    let mut census = Census::default();
    let start = Instant::now();
    assert_eq!(census.pass(&scene.state, start).await, 0);
    assert_eq!(
        census.pass(&scene.state, start + CENSUS_INTERVAL).await,
        1,
        "a new seat in the same room does not cover the old session"
    );
    assert!(scene.loses(&scene.guest, first.key()).await);
    assert!(scene.state.voice.get(scene.guest.id).is_some());
}

#[tokio::test]
async fn peer_signals_pass_only_from_the_device_that_holds_the_seat() {
    let scene = Scene::with_relay(false).await;
    let phone = scene.phone().await;
    let mut heard = scene.api.gateway(&scene.owner).await;
    let mut computer = scene.api.gateway(&scene.guest).await;
    let mut mobile = scene.api.gateway(&phone).await;
    for account in [&scene.owner, &scene.guest] {
        assert_eq!(scene.api.join(account, scene.room).await["mode"], "p2p");
    }
    let signal =
        |sdp: &str| json!({ "user_id": scene.owner.id, "kind": "offer", "sdp": sdp.to_owned() });
    mobile.send(OP_VOICE_SIGNAL, signal("without a seat")).await;
    assert_eq!(
        heard
            .dispatch("VOICE_SIGNAL", Duration::from_millis(500))
            .await,
        None
    );
    computer
        .send(OP_VOICE_SIGNAL, signal("from the seat"))
        .await;
    let received = heard
        .dispatch("VOICE_SIGNAL", PATIENCE)
        .await
        .expect("the signal of the seat");
    assert_eq!(received["sdp"], "from the seat");
}

#[tokio::test]
async fn a_seat_taken_by_another_device_is_announced_as_a_departure_before_the_arrival() {
    let scene = Scene::with_relay(false).await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    let phone = scene.phone().await;
    let mut heard = scene.api.gateway(&scene.owner).await;
    let mut computer = scene.api.gateway(&scene.guest).await;
    let mut handset = scene.api.gateway(&phone).await;
    let told = async |gateway: &mut Gateway| {
        let update = gateway
            .dispatch("VOICE_STATE_UPDATE", PATIENCE)
            .await
            .expect("a voice update");
        assert_eq!(update["user_id"].snowflake(), Some(scene.guest.id));
        update["channel_id"].snowflake()
    };
    for account in [&scene.owner, &scene.guest] {
        assert_eq!(scene.api.join(account, scene.room).await["mode"], "p2p");
    }
    for gateway in [&mut heard, &mut computer, &mut handset] {
        gateway
            .dispatch("VOICE_STATE_UPDATE", PATIENCE)
            .await
            .expect("the entry of the owner");
        assert_eq!(told(gateway).await, Some(scene.room.channel_id));
    }
    for (device, room) in [
        (&phone, scene.room),
        (&scene.guest, scene.room),
        (&phone, elsewhere),
    ] {
        scene.api.join(device, room).await;
        let (seated, former) = if device.token == phone.token {
            (&mut handset, &mut computer)
        } else {
            (&mut computer, &mut handset)
        };
        for gateway in [&mut heard, former] {
            assert_eq!(told(gateway).await, None, "the former link must close");
            assert_eq!(told(gateway).await, Some(room.channel_id));
        }
        assert_eq!(
            told(seated).await,
            Some(room.channel_id),
            "the device now seated is never told to leave"
        );
    }
    scene.api.join(&phone, scene.room).await;
    scene.api.join(&phone, scene.room).await;
    for gateway in [&mut heard, &mut computer, &mut handset] {
        for _ in 0..2 {
            assert_eq!(told(gateway).await, Some(scene.room.channel_id));
        }
    }
}

#[tokio::test]
async fn losing_speak_during_an_entry_mutes_the_seat_and_its_session() {
    let scene = Scene::open().await;
    scene.wire.hold(Some("STATUS"));
    let (joined, ()) = tokio::join!(scene.api.join(&scene.guest, scene.room), async {
        scene.wire.is_stuck().await;
        scene.deny(&scene.guest, Permissions::SPEAK).await;
        scene.wire.hold(None);
    });
    let seat = scene.state.voice.get(scene.guest.id).expect("a seat");
    assert!(seat.speak_denied, "the lost right applies to the new seat");
    let mut peer = Peer::bind(scene.guest.id).await;
    let (status, answer) = scene
        .api
        .offer(&scene.guest, &mut peer, joined["token"].as_str(), &[])
        .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let relayed = status_of(scene.relay.control, scene.guest.id)
        .await
        .expect("a relayed participant");
    assert!(relayed.mute);
}

#[tokio::test]
async fn a_moved_member_gets_the_speech_and_the_sanctions_of_the_moment() {
    let scene = Scene::open().await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    scene.api.join(&scene.guest, scene.room).await;
    scene
        .deny_quietly(elsewhere, &scene.guest, Permissions::SPEAK)
        .await;
    voice::set_moderation(
        &scene.state.db.pool,
        scene.room.guild_id,
        scene.guest.id,
        None,
        Some(true),
    )
    .await
    .expect("sanction");
    let before = scene.state.voice.get(scene.guest.id).expect("a seat");
    assert!(!before.speak_denied && !before.server_deaf);
    scene.moves(&scene.guest, elsewhere).await;
    let after = scene.state.voice.get(scene.guest.id).expect("a seat");
    assert_eq!(after.channel_id, elsewhere.channel_id);
    assert_ne!(after.occupation, before.occupation);
    assert!(after.speak_denied && after.server_deaf);
}

#[tokio::test]
async fn the_relay_link_reads_the_rights_again_at_its_door() {
    let scene = Scene::open().await;
    scene.api.join(&scene.guest, scene.room).await;
    let mut allowed = scene.api.link(&scene.guest).await;
    allowed.ready().await;
    scene
        .deny_quietly(scene.room, &scene.guest, Permissions::CONNECT)
        .await;
    let mut refused = scene.api.link(&scene.guest).await;
    let first = refused.first().await;
    assert_eq!(first["op"], "error", "{first}");
    assert_eq!(scene.linked(&scene.guest), 0);
    assert!(allowed.closes_within(PROMPT).await);
}

#[tokio::test]
async fn a_device_without_a_seat_keeps_its_link_until_the_moment_it_is_revoked() {
    let scene = Scene::open().await;
    scene.api.join(&scene.owner, scene.room).await;
    let mut speaker = scene.api.link(&scene.owner).await;
    speaker.ready().await;
    scene.api.join(&scene.guest, scene.room).await;
    let computer = scene.device(&scene.guest);
    let mut link = scene.api.link(&scene.guest).await;
    link.ready().await;
    let phone = scene.phone().await;
    scene.api.join(&phone, scene.room).await;
    assert_ne!(scene.device(&phone), computer);
    tokio::time::sleep(Duration::from_millis(1_200)).await;
    speaker.speak(1).await;
    assert_eq!(link.hears(PATIENCE).await, Some(scene.owner.id));
    let revoked_at = Instant::now();
    scene
        .api
        .done(
            Method::DELETE,
            &format!("/auth/sessions/{computer}"),
            &phone,
            json!({}),
        )
        .await;
    assert!(link.closes_within(PROMPT).await);
    println!(
        "revoked link closed after {} ms",
        revoked_at.elapsed().as_millis()
    );
    assert_eq!(scene.linked(&scene.guest), 0);
    let seat = scene.state.voice.get(phone.id).expect("the phone stays");
    assert_eq!(seat.channel_id, scene.room.channel_id);
}

#[tokio::test]
async fn a_second_device_never_takes_the_relay_link_of_the_one_that_holds_the_seat() {
    let scene = Scene::open().await;
    scene.api.join(&scene.owner, scene.room).await;
    let mut speaker = scene.api.link(&scene.owner).await;
    speaker.ready().await;
    scene.api.join(&scene.guest, scene.room).await;
    let mut link = scene.api.link(&scene.guest).await;
    link.ready().await;
    let phone = scene.phone().await;
    let mut intruder = scene.api.link(&phone).await;
    let answer = intruder.first().await;
    assert_eq!(answer["op"], "error", "{answer}");
    speaker.speak(1).await;
    assert_eq!(link.hears(PATIENCE).await, Some(scene.owner.id));
    scene.api.join(&phone, scene.room).await;
    let mut taken_over = scene.api.link(&phone).await;
    taken_over.ready().await;
    speaker.speak(2).await;
    assert_eq!(taken_over.hears(PATIENCE).await, Some(scene.owner.id));
}

#[tokio::test]
async fn every_way_out_closes_the_relay_link_before_the_request_ends() {
    let scene = Scene::open().await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    for exit in ["leaves", "is moved", "is disconnected"] {
        scene.api.join(&scene.guest, scene.room).await;
        let mut link = scene.api.link(&scene.guest).await;
        link.ready().await;
        assert_eq!(scene.linked(&scene.guest), 1, "{exit}");
        match exit {
            "leaves" => scene.leave(&scene.guest).await,
            "is moved" => scene.moves(&scene.guest, elsewhere).await,
            _ => {
                scene
                    .api
                    .done(
                        Method::PATCH,
                        &format!(
                            "/guilds/{}/voice-states/{}",
                            scene.room.guild_id, scene.guest.id
                        ),
                        &scene.owner,
                        json!({ "disconnect": true }),
                    )
                    .await;
            }
        }
        assert_eq!(scene.linked(&scene.guest), 0, "{exit}");
        assert!(link.closes_within(PROMPT).await, "{exit}");
    }
}

#[tokio::test]
async fn a_seat_whose_revocation_was_never_announced_ends_at_the_next_sweep() {
    let scene = Scene::open().await;
    let peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let device = scene.device(&scene.guest);
    assert!(
        sessions::revoke_by_id(&scene.state.db.pool, scene.guest.id, device)
            .await
            .expect("revocation")
    );
    let sweep = tokio::spawn(voice_state::sweep_orphans(scene.state.clone()));
    assert!(
        within(PROMPT, async || {
            scene.state.voice.get(scene.guest.id).is_none()
        })
        .await
    );
    assert!(scene.loses(&scene.guest, peer.key()).await);
    sweep.abort();
}

impl Scene {
    async fn swept(&self, mut settled: impl AsyncFnMut() -> bool) -> bool {
        let sweep = tokio::spawn(voice_state::sweep_orphans(self.state.clone()));
        let done = within(PROMPT, async || settled().await).await;
        sweep.abort();
        done
    }

    async fn swept_out(&self, account: &Account) -> bool {
        self.swept(async || self.state.voice.get(account.id).is_none())
            .await
    }
}

#[tokio::test]
async fn a_link_without_a_seat_whose_revocation_was_never_announced_ends_at_the_next_sweep() {
    let scene = Scene::open().await;
    scene.api.join(&scene.guest, scene.room).await;
    let computer = scene.device(&scene.guest);
    let mut link = scene.api.link(&scene.guest).await;
    link.ready().await;
    let phone = scene.phone().await;
    scene.api.join(&phone, scene.room).await;
    assert!(
        sessions::revoke_by_id(&scene.state.db.pool, scene.guest.id, computer)
            .await
            .expect("revocation")
    );
    assert_eq!(scene.linked(&scene.guest), 1);
    assert!(scene.swept(async || scene.linked(&scene.guest) == 0).await);
    assert!(link.closes_within(PROMPT).await);
    assert!(scene.state.voice.get(phone.id).is_some());
}

#[tokio::test]
async fn a_right_lost_without_any_announcement_ends_the_seat_at_the_next_sweep() {
    let scene = Scene::open().await;
    let pool = &scene.state.db.pool;
    let guild_id = scene.room.guild_id;
    let guest = scene.guest.id;
    let now = i64::try_from(now_secs()).expect("a date");
    for loss in ["connect", "sight", "timeout", "lockdown", "membership"] {
        let peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
        match loss {
            "connect" | "sight" => {
                let denied = if loss == "connect" {
                    Permissions::CONNECT
                } else {
                    Permissions::VIEW_CHANNEL
                };
                scene.deny_quietly(scene.room, &scene.guest, denied).await;
            }
            "timeout" => {
                assert!(
                    moderation::set_timeout(pool, guild_id, guest, Some(now + 600))
                        .await
                        .expect("timeout")
                );
            }
            "lockdown" => {
                let lockdown = automod::Lockdown {
                    rule_id: None,
                    started_at: now,
                    since: now - 3_600,
                    until: now + 600,
                    joins: 1,
                    pause_invites: false,
                    hold_newcomers: true,
                };
                assert!(automod::start_lockdown(pool, guild_id, &lockdown, now)
                    .await
                    .expect("lockdown"));
            }
            _ => assert!(guilds::remove_member(pool, guild_id, guest)
                .await
                .expect("departure")),
        }
        assert!(scene.state.voice.get(guest).is_some(), "{loss}");
        assert!(scene.swept_out(&scene.guest).await, "{loss}");
        assert!(scene.loses(&scene.guest, peer.key()).await, "{loss}");
        match loss {
            "connect" | "sight" => {
                roles::delete_overwrite(pool, scene.room.channel_id, guest)
                    .await
                    .expect("overwrite removed");
            }
            "timeout" => {
                moderation::set_timeout(pool, guild_id, guest, None)
                    .await
                    .expect("timeout lifted");
            }
            "lockdown" => {
                automod::lift_lockdown(pool, guild_id, now)
                    .await
                    .expect("lockdown lifted");
            }
            _ => {}
        }
    }
    assert!(scene.state.voice.get(scene.owner.id).is_none());
}

#[tokio::test]
async fn a_bot_that_lost_speak_without_any_announcement_leaves_at_the_next_sweep() {
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let mut gateway = scene.api.gateway(&bot.account).await;
    bot_voice::update(&scene.state, bot.account.id, Some(scene.room.target())).await;
    gateway
        .dispatch("VOICE_SERVER_UPDATE", PATIENCE)
        .await
        .expect("a voice ticket");
    scene
        .deny_quietly(scene.room, &bot.account, Permissions::SPEAK)
        .await;
    assert!(scene.state.voice.get(bot.account.id).is_some());
    assert!(scene.swept_out(&bot.account).await);
}

impl Gateway {
    async fn overheard(&mut self, period: Duration) -> Vec<(String, Value)> {
        let mut frames = Vec::new();
        let end = Instant::now() + period;
        while let Ok(Some(Ok(message))) = tokio::time::timeout(
            end.saturating_duration_since(Instant::now()),
            self.socket.next(),
        )
        .await
        {
            if let Message::Text(text) = message {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if let Some(event) = frame["t"].as_str() {
                    frames.push((event.to_owned(), frame["d"].clone()));
                }
            }
        }
        frames
    }
}

impl Scene {
    async fn befriend(&self, other: &Account) {
        let asked = json!({ "user_id": other.id });
        self.api
            .done(Method::POST, "/friends", &self.owner, asked)
            .await;
        let accepted = format!("/friends/{}", self.owner.id);
        self.api
            .done(Method::PUT, &accepted, other, json!({}))
            .await;
    }

    async fn conversation(&self, others: &[&Account]) -> Value {
        let recipients: Vec<_> = others.iter().map(|other| other.id).collect();
        let opened = self
            .api
            .done(
                Method::POST,
                "/dms",
                &self.owner,
                json!({ "recipient_ids": recipients }),
            )
            .await;
        json!({ "dm_id": opened["id"].snowflake().expect("a conversation") })
    }

    async fn call(&self, account: &Account, conversation: &Value) {
        self.api
            .done(Method::POST, "/voice/join", account, conversation.clone())
            .await;
    }
}

#[tokio::test]
async fn a_right_to_a_call_lost_without_any_announcement_ends_the_seat_at_the_next_sweep() {
    let scene = Scene::open().await;
    let pool = &scene.state.db.pool;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    for friend in [&scene.guest, &carol] {
        scene.befriend(friend).await;
    }
    let group = scene.conversation(&[&scene.guest, &carol]).await;
    scene.call(&scene.guest, &group).await;
    let group_id = group["dm_id"].snowflake().expect("a group");
    dms::remove_recipient(pool, group_id, scene.guest.id)
        .await
        .expect("removal")
        .expect("a member of the group");
    assert!(scene.state.voice.get(scene.guest.id).is_some());
    assert!(scene.swept_out(&scene.guest).await, "group");
    let direct = scene.conversation(&[&scene.guest]).await;
    scene.call(&scene.guest, &direct).await;
    friends::block(pool, scene.owner.id, scene.guest.id)
        .await
        .expect("block");
    assert!(scene.state.voice.get(scene.guest.id).is_some());
    assert!(scene.swept_out(&scene.guest).await, "block");
}

#[tokio::test]
async fn a_call_carried_on_from_another_device_neither_ends_nor_rings_again() {
    let scene = Scene::with_relay(false).await;
    scene.befriend(&scene.guest).await;
    let direct = scene.conversation(&[&scene.guest]).await;
    let phone = scene.phone().await;
    let mut heard = scene.api.gateway(&scene.owner).await;
    scene.call(&scene.owner, &direct).await;
    scene.call(&scene.guest, &direct).await;
    heard.overheard(Duration::from_millis(700)).await;
    scene.call(&phone, &direct).await;
    let events = heard.overheard(Duration::from_millis(700)).await;
    let named = |name: &str| {
        events
            .iter()
            .filter(|(event, _)| event == name)
            .map(|(_, data)| data)
            .collect::<Vec<_>>()
    };
    let rooms: Vec<_> = named("VOICE_STATE_UPDATE")
        .iter()
        .map(|update| update["channel_id"].snowflake())
        .collect();
    assert_eq!(rooms, [None, direct["dm_id"].snowflake()]);
    assert!(named("CALL_ENDED").is_empty(), "{events:?}");
    assert!(named("CALL_RINGING").is_empty(), "{events:?}");
    let updates = named("CALL_UPDATE");
    let last = updates.last().expect("the state of the call");
    assert_eq!(
        last["participants"].as_array().map(Vec::len),
        Some(2),
        "{last}"
    );
}

#[tokio::test]
async fn a_sweep_applies_a_lost_speech_and_spares_the_members_it_cannot_read() {
    let scene = Scene::open().await;
    let peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let before = scene.state.voice.get(scene.guest.id).expect("a seat");
    scene
        .deny_quietly(scene.room, &scene.guest, Permissions::SPEAK)
        .await;
    assert!(
        scene
            .swept(async || {
                status_of(scene.relay.control, scene.guest.id)
                    .await
                    .is_some_and(|status| status.mute)
            })
            .await
    );
    let after = scene.state.voice.get(scene.guest.id).expect("a seat");
    assert_eq!(after.occupation, before.occupation);
    assert!(after.speak_denied);
    scene
        .deny_quietly(scene.room, &scene.guest, Permissions::CONNECT)
        .await;
    let rename = async |from: &str, to: &str| {
        sqlx::query(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .execute(&scene.state.db.pool)
            .await
            .expect("a renamed table");
    };
    rename("channel_overwrites", "channel_overwrites_away").await;
    assert!(!scene.swept_out(&scene.guest).await);
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(peer.key())
    );
    rename("channel_overwrites_away", "channel_overwrites").await;
    assert!(scene.swept_out(&scene.guest).await);
}

const READ_FOR_A_ROOM: [&str; 11] = [
    "sessions",
    "users",
    "channels",
    "guilds",
    "guild_members",
    "guild_member_sanctions",
    "guild_screening_pending",
    "guild_raid_states",
    "roles",
    "member_roles",
    "channel_overwrites",
];
const READ_FOR_A_CALL: [&str; 4] = ["sessions", "dm_channels", "dm_recipients", "relationships"];
const POOLED_CONNECTIONS: usize = 8;
const SLOW_READ: Duration = Duration::from_millis(40);

impl Scene {
    fn occupation_of(&self, account: &Account) -> Option<Occupation> {
        self.state.voice.get(account.id).map(|seat| seat.occupation)
    }

    async fn enters(&self, account: &Account, target: &Value) -> StatusCode {
        self.api
            .call(Method::POST, "/voice/join", account, target.clone())
            .await
            .0
    }

    async fn one_sweep(&self) {
        let sweep = tokio::spawn(voice_state::sweep_orphans(self.state.clone()));
        tokio::time::sleep(Duration::from_millis(250)).await;
        sweep.abort();
    }
}

#[tokio::test]
async fn an_unreadable_table_ends_no_seat_and_opens_none() {
    let scene = Scene::open().await;
    let pool = &scene.state.db.pool;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    let dave = scene.api.authenticate("register", "dave_guest").await;
    guilds::add_member(pool, scene.room.guild_id, carol.id)
        .await
        .expect("a member");
    scene.befriend(&dave).await;
    let direct = scene.conversation(&[&dave]).await;
    let room = scene.room.target();
    let peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    scene.call(&dave, &direct).await;
    let seats = (
        scene.occupation_of(&scene.guest),
        scene.occupation_of(&dave),
    );
    assert!(seats.0.is_some() && seats.1.is_some());
    let rename = async |from: &str, to: &str| {
        sqlx::query(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .execute(pool)
            .await
            .expect("a renamed table");
    };
    let doors = [
        (&READ_FOR_A_ROOM[..], &carol, &room),
        (&READ_FOR_A_CALL[..], &scene.owner, &direct),
    ];
    for (tables, newcomer, target) in doors {
        for table in tables {
            let away = format!("{table}_away");
            rename(table, &away).await;
            scene.one_sweep().await;
            let status = scene.enters(newcomer, target).await;
            assert!(!status.is_success(), "{table}: {status}");
            assert!(scene.state.voice.get(newcomer.id).is_none(), "{table}");
            if std::ptr::eq(target, &room) {
                let mut link = scene.api.link(&scene.guest).await;
                assert_eq!(link.first().await["op"], "error", "{table}");
            }
            rename(&away, table).await;
            let kept = (
                scene.occupation_of(&scene.guest),
                scene.occupation_of(&dave),
            );
            assert_eq!(kept, seats, "{table}");
        }
        assert_eq!(scene.enters(newcomer, target).await, StatusCode::OK);
        scene.leave(newcomer).await;
    }
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(peer.key())
    );
}

#[tokio::test]
async fn a_database_busy_with_a_large_write_or_a_backup_ends_no_seat_and_opens_none() {
    let root = std::env::temp_dir().join(format!("rcord-j61a-busy-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch directory");
    let stored = |name: &str| root.join(name).to_string_lossy().replace('\\', "/");
    let database = format!("sqlite://{}?mode=rwc", stored("rcord.db"));
    let scene = Scene::stored_in(true, Some(database.clone())).await;
    let pool = &scene.state.db.pool;
    let carol = scene.api.authenticate("register", "carol_guest").await;
    let dave = scene.api.authenticate("register", "dave_guest").await;
    for member in [&carol, &dave] {
        guilds::add_member(pool, scene.room.guild_id, member.id)
            .await
            .expect("a member");
    }
    scene
        .deny_quietly(scene.room, &carol, Permissions::CONNECT)
        .await;
    sqlx::query("CREATE TABLE ballast (id INTEGER PRIMARY KEY, content BLOB)")
        .execute(pool)
        .await
        .expect("ballast");
    let room = scene.room.target();
    let peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let seat = scene.occupation_of(&scene.guest);
    assert!(seat.is_some());

    let mut writer = SqliteConnection::connect(&database).await.expect("writer");
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut writer)
        .await
        .expect("a write in progress");
    sqlx::query(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 4000)
         INSERT INTO ballast (content) SELECT randomblob(4000) FROM n",
    )
    .execute(&mut writer)
    .await
    .expect("a large write");
    scene.one_sweep().await;
    assert_eq!(scene.enters(&dave, &room).await, StatusCode::OK);
    assert_eq!(scene.enters(&carol, &room).await, StatusCode::FORBIDDEN);
    assert_eq!(scene.occupation_of(&scene.guest), seat, "large write");
    sqlx::query("COMMIT")
        .execute(&mut writer)
        .await
        .expect("the end of the write");
    scene.leave(&dave).await;

    let copied = sqlx::query("VACUUM INTO ?").bind(stored("copy.db"));
    let (copied, entered, refused, ()) = tokio::join!(
        copied.execute(&mut writer),
        scene.enters(&dave, &room),
        scene.enters(&carol, &room),
        scene.one_sweep(),
    );
    copied.expect("a backup");
    writer.close().await.expect("a closed writer");
    assert_eq!(
        (entered, refused),
        (StatusCode::OK, StatusCode::FORBIDDEN),
        "backup"
    );
    assert_eq!(scene.occupation_of(&scene.guest), seat, "backup");

    scene
        .deny_quietly(scene.room, &dave, Permissions::CONNECT)
        .await;
    let load: Vec<_> = (0..POOLED_CONNECTIONS)
        .map(|_| {
            let pool = pool.clone();
            tokio::spawn(async move {
                while let Ok(held) = pool.acquire().await {
                    tokio::time::sleep(SLOW_READ).await;
                    drop(held);
                }
            })
        })
        .collect();
    tokio::time::sleep(SLOW_READ / 2).await;
    let sweep = tokio::spawn(voice_state::sweep_orphans(scene.state.clone()));
    let refused = scene.enters(&carol, &room).await;
    let left = within(PATIENCE, async || scene.occupation_of(&dave).is_none()).await;
    sweep.abort();
    for task in load {
        task.abort();
    }
    assert_eq!(refused, StatusCode::FORBIDDEN, "slow reads");
    assert!(left, "slow reads");
    assert_eq!(scene.occupation_of(&scene.guest), seat, "slow reads");
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(peer.key())
    );
    scene.state.db.rights.close().await;
    pool.close().await;
    drop(scene);
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn a_lost_closing_is_made_up_for_by_the_second_pass() {
    let scene = Scene::open().await;
    let staying = scene.api.enter(&scene.owner, scene.room, &[]).await;
    let leaving = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let mut census = Census::default();
    let start = Instant::now();
    assert_eq!(census.pass(&scene.state, start).await, 0);
    scene.wire.set(Line::Cut);
    scene.leave(&scene.guest).await;
    assert_eq!(census.pass(&scene.state, start).await, 0);
    scene.wire.set(Line::Open);
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(leaving.key()),
        "the closing was lost"
    );
    assert_eq!(census.pass(&scene.state, start).await, 0);
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(leaving.key())
    );
    assert_eq!(
        census.pass(&scene.state, start + CENSUS_INTERVAL).await,
        1,
        "the second pass closes it"
    );
    assert!(scene.loses(&scene.guest, leaving.key()).await);
    assert_eq!(
        census
            .pass(&scene.state, start + CENSUS_INTERVAL * 10)
            .await,
        0
    );
    assert_eq!(
        scene.session_of(&scene.owner).await.as_deref(),
        Some(staying.key()),
        "the member who stayed is never closed"
    );
}

#[tokio::test]
async fn a_member_back_in_the_same_room_between_two_passes_is_never_closed() {
    for line in [Line::Open, Line::Legacy] {
        let scene = Scene::open().await;
        let mut census = Census::default();
        let start = Instant::now();
        let old = scene.api.enter(&scene.guest, scene.room, &[]).await;
        scene.wire.set(Line::Cut);
        scene.leave(&scene.guest).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        scene.wire.set(line);
        assert_eq!(census.pass(&scene.state, start).await, 0);
        let new = scene.api.enter(&scene.guest, scene.room, &[]).await;
        assert_ne!(old.key(), new.key());
        for round in 1..=3 {
            assert_eq!(
                census
                    .pass(&scene.state, start + CENSUS_INTERVAL * round)
                    .await,
                0,
                "{line:?}"
            );
        }
        assert_eq!(
            scene.session_of(&scene.guest).await.as_deref(),
            Some(new.key()),
            "{line:?}"
        );
    }
}

#[tokio::test]
async fn a_pass_during_an_offer_never_closes_the_session_being_opened() {
    let scene = Scene::open().await;
    let mut census = Census::default();
    let start = Instant::now();
    let joined = scene.api.join(&scene.guest, scene.room).await;
    let mut peer = Peer::bind(scene.guest.id).await;
    scene.wire.hold(Some("OFFER"));
    let ((status, answer), early) = tokio::join!(
        scene
            .api
            .offer(&scene.guest, &mut peer, joined["token"].as_str(), &[]),
        async {
            scene.wire.is_stuck().await;
            let pass = census.pass(&scene.state, start);
            tokio::pin!(pass);
            assert!(futures_util::poll!(&mut pass).is_pending());
            scene.wire.hold(None);
            pass.await
        }
    );
    assert_eq!((status, early), (StatusCode::OK, 0), "{answer}");
    for round in 1..=3 {
        assert_eq!(
            census
                .pass(&scene.state, start + CENSUS_INTERVAL * round)
                .await,
            0
        );
    }
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(peer.key())
    );
}

#[tokio::test]
async fn a_relay_restarted_alone_makes_the_census_close_nothing() {
    let scene = Scene::open().await;
    let mut census = Census::default();
    let start = Instant::now();
    scene.api.enter(&scene.guest, scene.room, &[]).await;
    scene.relay.task.abort();
    let control = scene.relay.control.to_string();
    assert!(
        within(PATIENCE, async || {
            TcpStream::connect(scene.relay.control).await.is_err()
        })
        .await
    );
    assert_eq!(census.pass(&scene.state, start).await, 0);
    let _relay = relay_on(&control).await;
    assert_eq!(
        census.pass(&scene.state, start + CENSUS_INTERVAL).await,
        0,
        "nothing is open"
    );
    let again = scene.api.enter(&scene.guest, scene.room, &[]).await;
    for round in 2..=4 {
        assert_eq!(
            census
                .pass(&scene.state, start + CENSUS_INTERVAL * round)
                .await,
            0
        );
    }
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(again.key())
    );
}

#[tokio::test]
async fn an_older_relay_is_compared_by_person_and_channel() {
    let scene = Scene::open().await;
    let mut census = Census::default();
    let start = Instant::now();
    scene.wire.set(Line::Legacy);
    let staying = scene.api.enter(&scene.owner, scene.room, &[]).await;
    let leaving = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let (capture, guard) = crate::e2e_security::capture_logs().await;
    assert_eq!(census.pass(&scene.state, start).await, 0);
    assert_eq!(census.pass(&scene.state, start).await, 0);
    drop(guard);
    let told = capture
        .text()
        .matches("the SFU is older than this server")
        .count();
    assert_eq!(told, 1, "said once, not at every pass");
    scene.wire.set(Line::Cut);
    scene.leave(&scene.guest).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    scene.wire.set(Line::Legacy);
    assert_eq!(census.pass(&scene.state, start).await, 0);
    assert_eq!(
        scene.session_of(&scene.guest).await.as_deref(),
        Some(leaving.key())
    );
    assert_eq!(census.pass(&scene.state, start + CENSUS_INTERVAL).await, 1);
    assert!(scene.loses(&scene.guest, leaving.key()).await);
    for round in 2..=4 {
        assert_eq!(
            census
                .pass(&scene.state, start + CENSUS_INTERVAL * round)
                .await,
            0
        );
    }
    assert_eq!(
        scene.session_of(&scene.owner).await.as_deref(),
        Some(staying.key())
    );
}

struct Bot {
    account: Account,
    application_id: Snowflake,
}

impl Scene {
    async fn bot(&self) -> Bot {
        let created = self
            .api
            .done(
                Method::POST,
                "/applications",
                &self.owner,
                json!({ "name": "Orgue", "description": "Robot musical" }),
            )
            .await;
        let application_id = created["application"]["id"]
            .snowflake()
            .expect("application id");
        self.api
            .done(
                Method::PUT,
                &format!("/applications/{application_id}/intents"),
                &self.owner,
                json!({ "intents": INTENT_GUILDS | INTENT_GUILD_VOICE_STATES }),
            )
            .await;
        let speaking = Permissions::VIEW_CHANNEL | Permissions::CONNECT | Permissions::SPEAK;
        self.api
            .done(
                Method::POST,
                &format!("/applications/{application_id}/install"),
                &self.owner,
                json!({ "guild_id": self.room.guild_id, "permissions": speaking.bits() }),
            )
            .await;
        Bot {
            application_id,
            account: Account {
                token: format!("Bot {}", created["token"].as_str().expect("bot token")),
                id: created["application"]["bot"]["id"]
                    .snowflake()
                    .expect("bot user id"),
            },
        }
    }

    async fn seat_bot(&self, bot: &Bot, gateway: &mut Gateway) -> Link {
        bot_voice::update(&self.state, bot.account.id, Some(self.room.target())).await;
        let update = gateway
            .dispatch("VOICE_SERVER_UPDATE", PATIENCE)
            .await
            .expect("a voice ticket");
        let (mut socket, _) = tokio_tungstenite::connect_async(self.api.ws("/api/v1/voice/bot"))
            .await
            .expect("bot voice upgrade");
        let hello =
            json!({ "op": "hello", "token": bot.account.token, "ticket": update["ticket"] });
        socket
            .send(Message::Text(hello.to_string().into()))
            .await
            .expect("hello");
        let mut link = Link { socket };
        link.ready().await;
        link
    }

    async fn injected(&self, bot: &Bot) -> Option<u64> {
        status_of(self.relay.control, bot.account.id)
            .await
            .filter(|status| status.injected)
            .map(|status| status.frames_in)
    }
}

async fn play(link: &mut Link, frames: usize) {
    for _ in 0..frames {
        let _ = link
            .socket
            .send(Message::Binary(OPUS_20MS.to_vec().into()))
            .await;
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

#[tokio::test]
async fn a_late_closing_never_silences_the_bot_that_came_back() {
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let mut gateway = scene.api.gateway(&bot.account).await;
    let mut first = scene.seat_bot(&bot, &mut gateway).await;
    play(&mut first, 5).await;
    assert!(scene.injected(&bot).await.is_some_and(|frames| frames > 0));
    scene.wire.hold(Some("DISCONNECT"));
    voice_state::leave(&scene.state, bot.account.id);
    play(&mut first, 3).await;
    assert!(first.closes_within(PATIENCE).await);
    assert!(within(PROMPT, async || scene.injected(&bot).await.is_none()).await);
    let mut second = scene.seat_bot(&bot, &mut gateway).await;
    play(&mut second, 5).await;
    let before = scene.injected(&bot).await.expect("a feed for the new seat");
    scene.wire.hold(None);
    tokio::time::sleep(Duration::from_millis(300)).await;
    play(&mut second, 5).await;
    assert!(scene
        .injected(&bot)
        .await
        .is_some_and(|frames| frames > before));
}

#[tokio::test]
async fn the_link_of_a_bot_ends_with_the_seat_it_was_opened_for() {
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let mut gateway = scene.api.gateway(&bot.account).await;
    let mut first = scene.seat_bot(&bot, &mut gateway).await;
    play(&mut first, 5).await;
    voice_state::leave(&scene.state, bot.account.id);
    bot_voice::update(&scene.state, bot.account.id, Some(scene.room.target())).await;
    assert!(scene.state.voice.get(bot.account.id).is_some());
    play(&mut first, 3).await;
    assert!(first.closes_within(Duration::from_secs(1)).await);
    assert!(within(PROMPT, async || scene.injected(&bot).await.is_none()).await);
}

#[tokio::test]
async fn a_silent_bot_leaves_the_relay_with_its_seat() {
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let mut gateway = scene.api.gateway(&bot.account).await;
    let mut link = scene.seat_bot(&bot, &mut gateway).await;
    play(&mut link, 5).await;
    assert!(scene.injected(&bot).await.is_some());
    voice_state::leave(&scene.state, bot.account.id);
    assert!(link.closes_within(Duration::from_secs(1)).await);
    assert!(within(PROMPT, async || scene.injected(&bot).await.is_none()).await);
}

#[tokio::test]
async fn a_new_bot_token_ends_the_seat_and_the_link_opened_with_the_old_one() {
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let mut gateway = scene.api.gateway(&bot.account).await;
    let mut link = scene.seat_bot(&bot, &mut gateway).await;
    play(&mut link, 5).await;
    scene
        .api
        .done(
            Method::POST,
            &format!("/applications/{}/bot/reset-token", bot.application_id),
            &scene.owner,
            json!({}),
        )
        .await;
    assert!(scene.state.voice.get(bot.account.id).is_none());
    assert!(link.closes_within(PROMPT).await);
    assert!(within(PROMPT, async || scene.injected(&bot).await.is_none()).await);
}

#[tokio::test]
async fn a_bot_moved_while_it_plays_gets_a_ticket_for_the_other_room() {
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let elsewhere = scene
        .api
        .voice_channel(&scene.owner, scene.room.guild_id, "Ailleurs")
        .await;
    let mut gateway = scene.api.gateway(&bot.account).await;
    let mut link = scene.seat_bot(&bot, &mut gateway).await;
    play(&mut link, 5).await;
    scene.moves(&bot.account, elsewhere).await;
    play(&mut link, 5).await;
    assert!(link.closes_within(Duration::from_secs(1)).await);
    let update = gateway
        .dispatch("VOICE_SERVER_UPDATE", PATIENCE)
        .await
        .expect("a ticket for the other room");
    assert_eq!(update["channel_id"].snowflake(), Some(elsewhere.channel_id));
    assert!(within(PROMPT, async || scene.injected(&bot).await.is_none()).await);
}

#[tokio::test]
async fn neither_the_seat_number_nor_the_session_key_leaves_the_owner_of_the_seat() {
    let (logs, _capture) = crate::e2e_security::capture_logs().await;
    let scene = Scene::open().await;
    let bot = scene.bot().await;
    let mut witness = scene.api.gateway(&scene.owner).await;
    let mut robot = scene.api.gateway(&bot.account).await;
    let peer = scene.api.enter(&scene.guest, scene.room, &[]).await;
    let mut seen = Vec::new();
    for gateway in [&mut witness, &mut robot] {
        while let Some(update) = gateway
            .dispatch("VOICE_STATE_UPDATE", Duration::from_millis(500))
            .await
        {
            seen.push(update);
        }
    }
    assert!(!seen.is_empty(), "the entry was announced");
    seen.push(scene.api.join(&scene.owner, scene.room).await);
    for path in ["/voice/sfu/stats", "/voice/codec-notices"] {
        let (_, answer) = scene
            .api
            .call(Method::GET, path, &scene.guest, json!({}))
            .await;
        seen.push(answer);
    }
    scene.leave(&scene.guest).await;
    let shown = serde_json::to_string(&seen).expect("payloads");
    assert!(!shown.contains(peer.key()));
    assert!(!shown.contains("occupation"));
    let journal = logs.text();
    assert!(journal.contains("voice participant opened a WebRTC session"));
    assert!(!journal.contains(peer.key()));
    assert!(!journal.contains("Occupation("));
}

struct Program {
    child: Child,
    log: PathBuf,
}

impl Program {
    fn journal(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn free_port() -> u16 {
    std::net::TcpListener::bind(("127.0.0.1", 0))
        .and_then(|listener| listener.local_addr())
        .expect("free port")
        .port()
}

fn server_program() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_rcord-server"))
}

fn relay_program() -> PathBuf {
    let path =
        server_program().with_file_name(format!("rcord-voice{}", std::env::consts::EXE_SUFFIX));
    assert!(
        path.is_file(),
        "{} is missing: build it with cargo build -p rcord-voice",
        path.display()
    );
    path
}

struct Installation {
    root: PathBuf,
    server: PathBuf,
    http: SocketAddr,
    control: SocketAddr,
    started: usize,
}

impl Installation {
    fn at(label: &str, server: PathBuf) -> Self {
        let root = std::env::temp_dir().join(format!("rcord-j61a-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch directory");
        Self {
            root,
            server,
            http: SocketAddr::from(([127, 0, 0, 1], free_port())),
            control: SocketAddr::from(([127, 0, 0, 1], free_port())),
            started: 0,
        }
    }

    fn launch(&mut self, program: &Path, variables: &[(&str, String)]) -> Program {
        self.started += 1;
        let log = self.root.join(format!("program-{}.log", self.started));
        let output = std::fs::File::create(&log).expect("program log");
        let errors = output.try_clone().expect("program log");
        let child = Command::new(program)
            .current_dir(&self.root)
            .envs(variables.iter().map(|(name, value)| (*name, value)))
            .env("RCORD_VOICE_TOKEN_SECRET", SECRET)
            .env("RCORD_PUBLIC_HOST", "127.0.0.1")
            .env("RUST_LOG", "info")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .stdout(output)
            .stderr(errors)
            .spawn()
            .expect("the program starts");
        Program { child, log }
    }

    async fn relay(&mut self, program: &Path) -> Program {
        let media = format!("127.0.0.1:{}", free_port());
        let mut relay = self.launch(
            program,
            &[
                ("RCORD_VOICE_BIND", media),
                ("RCORD_VOICE_CONTROL_BIND", self.control.to_string()),
            ],
        );
        let control = self.control;
        let ready = within(PATIENCE, async || TcpStream::connect(control).await.is_ok()).await;
        assert!(ready && relay.alive(), "{}", relay.journal());
        relay
    }

    async fn serve(&mut self) -> Program {
        let database = format!(
            "sqlite://{}?mode=rwc",
            self.root
                .join("rcord.db")
                .to_string_lossy()
                .replace('\\', "/")
        );
        let program = self.server.clone();
        let mut server = self.launch(
            &program,
            &[
                ("DATABASE_URL", database),
                ("RCORD_DATA_DIR", self.root.to_string_lossy().into_owned()),
                ("RCORD_HTTP_BIND", self.http.to_string()),
                ("RCORD_VOICE_CONTROL_ADDR", self.control.to_string()),
                ("RCORD_OFFICIAL_BOT_PROVISION", "0".into()),
                ("RCORD_OFFICIAL_BOT_AUTOSTART", "0".into()),
            ],
        );
        let client = Client::new();
        let health = format!("http://{}/health", self.http);
        let deadline = Instant::now() + Duration::from_secs(90);
        while !client
            .get(&health)
            .send()
            .await
            .is_ok_and(|response| response.status().is_success())
        {
            assert!(server.alive(), "{}", server.journal());
            assert!(Instant::now() < deadline, "{}", server.journal());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        server
    }
}

impl Drop for Installation {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[tokio::test]
async fn a_server_restarted_alone_closes_the_old_link_and_spares_those_who_come_back() {
    let mut site = Installation::at("restart", server_program());
    let relay = site.relay(&relay_program()).await;
    let server = site.serve().await;
    let api = Api::at(site.http);
    let control = site.control;
    let owner = api.authenticate("register", "alice_host").await;
    let guest = api.authenticate("register", "bob_guest").await;
    let stray = api.authenticate("register", "carol_third").await;
    let room = api.room(&owner, &[&guest, &stray]).await;
    let everyone = [owner.id, guest.id, stray.id];
    let others = |own: Snowflake| -> Vec<Snowflake> {
        everyone.iter().copied().filter(|id| *id != own).collect()
    };
    let mut speaker = api.enter(&owner, room, &others(owner.id)).await;
    let mut listener = api.enter(&guest, room, &others(guest.id)).await;
    let mut ghost = api.enter(&stray, room, &others(stray.id)).await;
    let ghost_key = ghost.key().to_owned();
    let listener_key = listener.key().to_owned();
    assert!(
        talk_until(
            &mut speaker,
            &mut [&mut listener, &mut ghost],
            |_, peers| {
                peers
                    .iter()
                    .all(|peer| peer.client.connected() && peer.client.frames_from(owner.id) >= 25)
            }
        )
        .await,
        "every link is established and carries sound"
    );

    drop(server);
    let heard = ghost.client.frames_from(owner.id);
    talk(
        &mut speaker,
        &mut [&mut listener, &mut ghost],
        Duration::from_secs(1),
    )
    .await;
    assert!(
        ghost.client.frames_from(owner.id) > heard + 25,
        "the relay goes on without its server"
    );

    let mut server = site.serve().await;
    let restarted = Instant::now();
    let mut returned = api.enter(&owner, room, &others(owner.id)).await;
    let late = CENSUS_INTERVAL - Duration::from_secs(8);
    let mut guest_returned = false;
    let mut closed_after = None;
    let mut polled = Instant::now();
    let mut heard_at_closing = 0;
    let mut spoken = Instant::now();
    let watched = CENSUS_INTERVAL * 2 + Duration::from_secs(5);
    while restarted.elapsed() < watched {
        if !guest_returned && restarted.elapsed() >= late {
            assert_eq!(
                session_of(control, guest.id).await.as_deref(),
                Some(listener_key.as_str()),
                "a member who is still coming back keeps the sound"
            );
            listener = api.enter(&guest, room, &others(guest.id)).await;
            guest_returned = true;
        }
        if spoken <= Instant::now() {
            returned.client.send_frame(Instant::now(), &OPUS_20MS);
            spoken += Duration::from_millis(20);
        }
        for peer in [&mut returned, &mut listener, &mut ghost] {
            peer.service();
        }
        if polled.elapsed() >= Duration::from_millis(250) {
            polled = Instant::now();
            let open = open_sessions(control).await;
            let holds = |key: &str| open.iter().any(|session| session.session == key);
            assert!(holds(returned.key()), "the first to return is never cut");
            assert!(holds(listener.key()), "the second to return is never cut");
            if closed_after.is_none() && !holds(&ghost_key) {
                closed_after = Some(restarted.elapsed());
                ghost.service();
                heard_at_closing = ghost.client.frames_from(owner.id);
            }
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    let closed_after = closed_after.unwrap_or_else(|| {
        panic!(
            "the link of the member who never came back is still open after {watched:?}: {}",
            server.journal()
        )
    });
    println!(
        "the old link closed {} ms after the server answered again",
        closed_after.as_millis()
    );
    assert!(closed_after <= CENSUS_INTERVAL * 2);
    assert_eq!(
        ghost.client.frames_from(owner.id),
        heard_at_closing,
        "the member who never came back hears nothing more"
    );
    let heard = listener.client.frames_from(owner.id);
    assert!(
        talk_until(&mut returned, &mut [&mut listener], |_, peers| {
            peers[0].client.frames_from(owner.id) > heard + 25
        })
        .await,
        "those who came back still hear each other"
    );
    assert!(server.alive());
    drop(relay);
}

#[tokio::test]
async fn a_room_without_the_relay_opens_no_session_on_it() {
    let scene = Scene::with_relay(false).await;
    let joined = scene.api.join(&scene.guest, scene.room).await;
    assert_eq!(
        scene.state.voice.mode_of(scene.room.channel_id),
        Some(VoiceMode::P2p)
    );
    let mut peer = Peer::bind(scene.guest.id).await;
    let (status, refused) = scene
        .api
        .offer(&scene.guest, &mut peer, joined["token"].as_str(), &[])
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert!(open_sessions(scene.relay.control).await.is_empty());
}
