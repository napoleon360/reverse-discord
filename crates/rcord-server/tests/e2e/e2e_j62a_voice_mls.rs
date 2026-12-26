use crate::common::{connect_async, GatewaySocket};
use crate::e2e_j62b_voice_frames::{heard_with, keys, sealed_by, OP_WITHDRAW};
use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_mls::{Fault, Session, SERVER_IDENTITY};
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::voice::{VoiceMode, VoiceTarget};
use rcord_proto::voice_mls::{decode_bounded, encode};
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::gateway::voice_rights;
use rcord_server::gateway::voice_state::{self, SeatRights, Settled};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const SETTLE_LIMIT: Duration = Duration::from_secs(30);
const BOUND_FOR_THREE: Duration = Duration::from_secs(121);
const POLL: Duration = Duration::from_millis(40);
const QUIET: Duration = Duration::from_millis(600);
const OP_DISPATCH: u64 = 0;
const OP_HEARTBEAT: u64 = 1;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const OP_HEARTBEAT_ACK: u64 = 11;
const OP_KEY_PACKAGE: u64 = 17;
const OP_COMMIT: u64 = 18;
const OP_GROUP_INFO: u64 = 19;
const OP_FAILURE: u64 = 20;
const PASSWORD: &str = "j62a groupe mls vocal";
const LABEL: &str = "rcord j62a";
const BLOB_LIMIT: usize = 1 << 20;

pub(crate) struct TestServer {
    pub(crate) http: String,
    pub(crate) gateway: String,
    pub(crate) client: Client,
    pub(crate) files: PathBuf,
    pub(crate) state: AppState,
}

#[derive(Clone)]
pub(crate) struct Account {
    pub(crate) token: String,
    pub(crate) id: Snowflake,
}

pub(crate) struct Guild {
    pub(crate) id: Snowflake,
    pub(crate) lobby: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j62a-{label}-{}-{stamp}",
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

pub(crate) async fn spawn_server(label: &str) -> TestServer {
    let server = spawn_server_without_a_timer(label).await;
    let ticking = server.state.clone();
    tokio::spawn(async move { rcord_server::gateway::voice_mls::run(ticking).await });
    server
}

async fn spawn_server_without_a_timer(label: &str) -> TestServer {
    let files = scratch(label);
    let config = config_in(&files);
    serve(files, config).await
}

pub(crate) async fn spawn_server_with(label: &str, adjust: impl FnOnce(&mut Config)) -> TestServer {
    let files = scratch(label);
    let mut config = config_in(&files);
    adjust(&mut config);
    let server = serve(files, config).await;
    let ticking = server.state.clone();
    tokio::spawn(async move { rcord_server::gateway::voice_mls::run(ticking).await });
    server
}

async fn serve(files: PathBuf, config: Config) -> TestServer {
    let worker = crate::common::next_worker();
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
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

pub(crate) fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

impl TestServer {
    pub(crate) async fn call(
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

    pub(crate) async fn post(
        &self,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    pub(crate) async fn put(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::PUT, path, Some(&account.token), Some(json!({})))
            .await
    }

    pub(crate) async fn register(&self, username: &str) -> Account {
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
        }
    }

    pub(crate) async fn guild(&self, owner: &Account, members: &[&Account]) -> Guild {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Salon J62a" }))
            .await;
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
        let (status, listed) = self
            .call(
                Method::GET,
                &format!("/guilds/{guild_id}/channels"),
                Some(&owner.token),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        let lobby = listed
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .map(|channel| id_of(&channel["id"]))
            .expect("default voice channel");
        Guild {
            id: guild_id,
            lobby,
        }
    }

    pub(crate) async fn join(&self, account: &Account, guild: &Guild, channel: Snowflake) {
        let (status, joined) = self
            .post(
                "/voice/join",
                account,
                json!({ "guild_id": guild.id.to_string(), "channel_id": channel.to_string() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
    }

    pub(crate) async fn leave(&self, account: &Account) {
        let (status, left) = self.post("/voice/leave", account, json!({})).await;
        assert!(status.is_success(), "{left}");
    }

    pub(crate) async fn cleanup(&self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

pub(crate) async fn next_frame(socket: &mut GatewaySocket, within: Duration) -> Option<Value> {
    loop {
        let message = tokio::time::timeout(within, socket.next())
            .await
            .ok()?
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            return Some(serde_json::from_str(&text).expect("gateway json"));
        }
    }
}

pub(crate) async fn connect_as(server: &TestServer, account: &Account) -> GatewaySocket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    let hello = next_frame(&mut socket, FRAME_TIMEOUT).await.expect("hello");
    assert_eq!(hello["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    loop {
        let frame = next_frame(&mut socket, FRAME_TIMEOUT).await.expect("ready");
        if frame["op"] == OP_DISPATCH && frame["t"] == "READY" {
            return socket;
        }
    }
}

pub(crate) fn blob(value: &Value) -> Vec<u8> {
    decode_bounded(value.as_str().expect("base64 field"), BLOB_LIMIT).expect("base64 bytes")
}

pub(crate) struct Peer {
    pub(crate) account: Account,
    pub(crate) socket: GatewaySocket,
    pub(crate) session: Option<Session>,
    pub(crate) channel: Snowflake,
    pub(crate) roster: Vec<u64>,
    pub(crate) wire: Vec<Vec<u8>>,
    pub(crate) texts: Vec<String>,
    pub(crate) rejections: Vec<Value>,
    pub(crate) resyncs: usize,
    pub(crate) secrets: Vec<Vec<u8>>,
    pub(crate) hostile: bool,
    pub(crate) hostile_welcome: bool,
    pub(crate) forged: Vec<(Vec<u8>, Vec<u8>)>,
    pub(crate) garbled: usize,
    pub(crate) published: usize,
    pub(crate) reports: usize,
    pub(crate) committers: Vec<u64>,
}

impl Peer {
    pub(crate) async fn new(server: &TestServer, account: &Account, channel: Snowflake) -> Self {
        Self {
            account: account.clone(),
            socket: connect_as(server, account).await,
            session: None,
            channel,
            roster: Vec::new(),
            wire: Vec::new(),
            texts: Vec::new(),
            rejections: Vec::new(),
            resyncs: 0,
            secrets: Vec::new(),
            hostile: false,
            hostile_welcome: false,
            forged: Vec::new(),
            garbled: 0,
            published: 0,
            reports: 0,
            committers: Vec::new(),
        }
    }

    pub(crate) async fn send(&mut self, op: u64, data: Value) {
        let frame = json!({ "op": op, "d": data }).to_string();
        self.texts.push(frame.clone());
        self.socket
            .send(Message::Text(frame.into()))
            .await
            .expect("mls frame");
    }

    pub(crate) async fn publish(&mut self) {
        let session = Session::new(self.account.id.as_u64()).expect("session");
        let package = session.key_package().to_vec();
        self.session = Some(session);
        self.published += 1;
        self.wire.push(package.clone());
        self.send(OP_KEY_PACKAGE, json!({ "key_package": encode(&package) }))
            .await;
    }

    pub(crate) fn record(&mut self) {
        let Some(session) = &self.session else {
            return;
        };
        for length in [16, 32, 64] {
            if let Some(secret) = session.export_secret(LABEL, length) {
                self.secrets.push(secret);
            }
        }
        if let Some(authenticator) = session.authenticator() {
            self.secrets.push(authenticator);
        }
    }

    pub(crate) async fn drain(&mut self) {
        while let Some(frame) = next_frame(&mut self.socket, POLL).await {
            if frame["op"] != OP_DISPATCH {
                continue;
            }
            let name = frame["t"].as_str().unwrap_or_default().to_string();
            if !name.starts_with("VOICE_MLS_") {
                continue;
            }
            self.texts.push(frame.to_string());
            self.react(&name, &frame["d"]).await;
        }
    }

    pub(crate) async fn react(&mut self, name: &str, data: &Value) {
        if name == "VOICE_MLS_REJECTED" {
            self.rejections.push(data.clone());
        }
        let Some(session) = self.session.as_mut() else {
            return;
        };
        if data["channel_id"].is_string() {
            assert_eq!(id_of(&data["channel_id"]), self.channel, "{name} {data}");
        }
        if let Some(to) = data["to"].as_str() {
            if blob(&json!(to)) != session.signature_key() {
                return;
            }
        }
        let mut reply = None;
        let outcome: Result<(), Fault> = match name {
            "VOICE_MLS_EXTERNAL_SENDER" => {
                assert_eq!(data["identity"], "rcord-voice-ds");
                assert_eq!(data["ciphersuite"], 1);
                session.accept_external_sender(&blob(&data["signature_key"]), SERVER_IDENTITY)
            }
            "VOICE_MLS_CREATE" => {
                let group_id = blob(&data["group_id"]);
                session.create(&group_id).map(|founded| {
                    self.wire.push(founded.group_info.clone());
                    self.wire.push(founded.ratchet_tree.clone());
                    reply = Some((
                        OP_GROUP_INFO,
                        json!({
                            "group_id": encode(&group_id),
                            "group_info": encode(&founded.group_info),
                            "ratchet_tree": encode(&founded.ratchet_tree),
                        }),
                    ));
                })
            }
            "VOICE_MLS_PROPOSALS" => {
                let proposals: Vec<Vec<u8>> = data["proposals"]
                    .as_array()
                    .expect("proposals")
                    .iter()
                    .map(blob)
                    .collect();
                self.wire.extend(proposals.iter().cloned());
                let committer = id_of(&data["committer"]).as_u64();
                if self.committers.last() != Some(&committer) {
                    self.committers.push(committer);
                }
                session
                    .proposals(
                        &blob(&data["group_id"]),
                        data["epoch"].as_u64().expect("epoch"),
                        &proposals,
                        committer,
                        &self.roster,
                    )
                    .map(|submitted| {
                        if let Some(submitted) = submitted {
                            let mut sent = submitted.commit.clone();
                            if self.hostile {
                                if let Some(last) = sent.last_mut() {
                                    *last ^= 0x01;
                                }
                                self.forged.push((sent.clone(), submitted.commit.clone()));
                            }
                            self.wire.push(sent.clone());
                            let mut body = json!({
                                "epoch": submitted.epoch,
                                "commit": encode(&sent),
                            });
                            if let Some(welcome) = &submitted.welcome {
                                let mut welcome = welcome.clone();
                                if self.hostile_welcome {
                                    if let Some(last) = welcome.last_mut() {
                                        *last ^= 0x01;
                                    }
                                    self.garbled += 1;
                                }
                                self.wire.push(welcome.clone());
                                body["welcome"] = json!(encode(&welcome));
                            }
                            reply = Some((OP_COMMIT, body));
                        }
                    })
            }
            "VOICE_MLS_COMMIT" => {
                let commit = blob(&data["commit"]);
                self.wire.push(commit.clone());
                let own = self
                    .forged
                    .iter()
                    .find(|(sent, _)| *sent == commit)
                    .map(|(_, original)| original.clone());
                session
                    .commit(
                        &blob(&data["group_id"]),
                        data["epoch"].as_u64().expect("epoch"),
                        own.as_deref().unwrap_or(&commit),
                    )
                    .map(|_| ())
            }
            "VOICE_MLS_WELCOME" => {
                let welcome = blob(&data["welcome"]);
                self.wire.push(welcome.clone());
                session.welcome(
                    &blob(&data["group_id"]),
                    data["epoch"].as_u64().expect("epoch"),
                    &welcome,
                    &blob(&data["confirmation_tag"]),
                )
            }
            "VOICE_MLS_REJECTED" => session.rejected(),
            "VOICE_MLS_RESET" => Err(Fault::Resync),
            other => panic!("unexpected event {other}"),
        };
        match outcome {
            Ok(()) | Err(Fault::Ignored) => {}
            Err(fault) => {
                self.resyncs += 1;
                if fault == Fault::Corrupt {
                    self.reports += 1;
                    self.send(
                        OP_FAILURE,
                        json!({ "group_id": data["group_id"], "epoch": data["epoch"] }),
                    )
                    .await;
                }
                self.publish().await;
                return;
            }
        }
        self.record();
        if let Some((op, body)) = reply {
            self.send(op, body).await;
        }
    }

    pub(crate) fn overhear(&mut self, other: &Peer) {
        let session = self.session.as_mut().expect("a session");
        for text in &other.texts {
            let frame: Value = serde_json::from_str(text).expect("a gateway frame");
            let data = &frame["d"];
            let group_id = || blob(&data["group_id"]);
            let epoch = || data["epoch"].as_u64().expect("epoch");
            let _ = match frame["t"].as_str().unwrap_or_default() {
                "VOICE_MLS_PROPOSALS" => {
                    let proposals: Vec<Vec<u8>> = data["proposals"]
                        .as_array()
                        .expect("proposals")
                        .iter()
                        .map(blob)
                        .collect();
                    session
                        .proposals(&group_id(), epoch(), &proposals, 0, &self.roster)
                        .map(|_| ())
                }
                "VOICE_MLS_COMMIT" => session
                    .commit(&group_id(), epoch(), &blob(&data["commit"]))
                    .map(|_| ()),
                "VOICE_MLS_WELCOME" => session.welcome(
                    &group_id(),
                    epoch(),
                    &blob(&data["welcome"]),
                    &blob(&data["confirmation_tag"]),
                ),
                _ => Ok(()),
            };
        }
    }

    pub(crate) fn epoch(&self) -> Option<u64> {
        self.session.as_ref().and_then(Session::epoch)
    }

    pub(crate) fn authenticator(&self) -> Option<Vec<u8>> {
        self.session.as_ref().and_then(Session::authenticator)
    }

    pub(crate) fn members(&self) -> Vec<u64> {
        self.session
            .as_ref()
            .map(Session::members)
            .unwrap_or_default()
    }
}

pub(crate) fn expected(accounts: &[&Account]) -> Vec<u64> {
    let mut members: Vec<u64> = accounts.iter().map(|account| account.id.as_u64()).collect();
    members.sort_unstable();
    members
}

fn converged(
    server: &TestServer,
    channel: Snowflake,
    peers: &[&mut Peer],
    members: &[u64],
) -> bool {
    let Some(epoch) = server.state.voice_mls.epoch_of(channel) else {
        return false;
    };
    let mut on_server: Vec<u64> = server
        .state
        .voice_mls
        .members_of(channel)
        .into_iter()
        .map(Snowflake::as_u64)
        .collect();
    on_server.sort_unstable();
    let authenticators: BTreeSet<Option<Vec<u8>>> =
        peers.iter().map(|peer| peer.authenticator()).collect();
    on_server == members
        && authenticators.len() == 1
        && peers
            .iter()
            .all(|peer| peer.epoch() == Some(epoch) && peer.members() == members)
}

pub(crate) async fn settle(
    server: &TestServer,
    channel: Snowflake,
    peers: &mut [&mut Peer],
    members: &[u64],
) {
    settle_within(server, channel, peers, members, SETTLE_LIMIT).await;
}

async fn settle_within(
    server: &TestServer,
    channel: Snowflake,
    peers: &mut [&mut Peer],
    members: &[u64],
    limit: Duration,
) {
    let deadline = tokio::time::Instant::now() + limit;
    loop {
        for peer in peers.iter_mut() {
            peer.drain().await;
        }
        if converged(server, channel, peers, members) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "no shared epoch: server {:?} {:?}, peers {:?}",
            server.state.voice_mls.epoch_of(channel),
            server.state.voice_mls.members_of(channel),
            peers
                .iter()
                .map(|peer| (peer.epoch(), peer.members(), peer.rejections.clone()))
                .collect::<Vec<_>>()
        );
    }
}

async fn mls_events_within(socket: &mut GatewaySocket, window: Duration) -> Vec<String> {
    let deadline = tokio::time::Instant::now() + window;
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return seen;
        }
        let Some(frame) = next_frame(socket, left).await else {
            return seen;
        };
        if let Some(name) = frame["t"].as_str() {
            if name.starts_with("VOICE_MLS_") {
                seen.push(name.to_string());
            }
        }
    }
}

pub(crate) async fn rejection(peer: &mut Peer) -> Value {
    let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
    loop {
        if let Some(frame) = next_frame(&mut peer.socket, POLL).await {
            if frame["t"] == "VOICE_MLS_REJECTED" {
                return frame["d"].clone();
            }
        }
        assert!(tokio::time::Instant::now() < deadline, "no rejection");
    }
}

#[tokio::test]
async fn three_participants_share_an_epoch_and_a_departure_opens_the_next_one() {
    let server = spawn_server("scenario").await;
    let alice = server.register("alice_j62a").await;
    let bob = server.register("bob_j62a").await;
    let carol = server.register("carol_j62a").await;
    let dave = server.register("dave_j62a").await;
    let guild = server.guild(&alice, &[&bob, &carol, &dave]).await;
    let roster = expected(&[&alice, &bob, &carol]);
    let mut dave_feed = connect_as(&server, &dave).await;
    let mut a = Peer::new(&server, &alice, guild.lobby).await;
    let mut b = Peer::new(&server, &bob, guild.lobby).await;
    let mut c = Peer::new(&server, &carol, guild.lobby).await;
    for peer in [&mut a, &mut b, &mut c] {
        peer.roster = roster.clone();
    }

    server.join(&alice, &guild, guild.lobby).await;
    a.publish().await;
    settle(&server, guild.lobby, &mut [&mut a], &expected(&[&alice])).await;
    assert_eq!(server.state.voice_mls.epoch_of(guild.lobby), Some(0));

    server.join(&bob, &guild, guild.lobby).await;
    b.publish().await;
    server.join(&carol, &guild, guild.lobby).await;
    c.publish().await;
    settle(&server, guild.lobby, &mut [&mut a, &mut b, &mut c], &roster).await;
    let three = server.state.voice_mls.epoch_of(guild.lobby).expect("epoch");
    let shared = a.authenticator();
    let carol_secret = c
        .session
        .as_ref()
        .and_then(|session| session.export_secret(LABEL, 32))
        .expect("carol secret");

    server.leave(&carol).await;
    settle(
        &server,
        guild.lobby,
        &mut [&mut a, &mut b],
        &expected(&[&alice, &bob]),
    )
    .await;
    assert_eq!(
        server.state.voice_mls.epoch_of(guild.lobby),
        Some(three + 1)
    );
    assert_ne!(a.authenticator(), shared);
    let after = a
        .session
        .as_ref()
        .and_then(|session| session.export_secret(LABEL, 32))
        .expect("alice secret");
    assert_ne!(after, carol_secret);
    assert_eq!(c.epoch(), Some(three), "carol stays on the epoch she left");
    for peer in [&a, &b, &c] {
        assert_eq!(peer.resyncs, 0);
        assert!(peer.rejections.is_empty(), "{:?}", peer.rejections);
    }
    assert!(
        mls_events_within(&mut dave_feed, QUIET).await.is_empty(),
        "a member outside the voice room hears nothing"
    );

    server.leave(&alice).await;
    server.leave(&bob).await;
    let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
    while server.state.voice_mls.room_count() > 0 {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the empty room is dropped"
        );
        tokio::time::sleep(POLL).await;
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_suspended_participant_misses_the_next_epoch_and_shares_another_after_the_return() {
    let server = spawn_server("suspension").await;
    let alice = server.register("alice_j62a").await;
    let bob = server.register("bob_j62a").await;
    let carol = server.register("carol_j62a").await;
    let guild = server.guild(&alice, &[&bob, &carol]).await;
    let roster = expected(&[&alice, &bob, &carol]);
    let mut a = Peer::new(&server, &alice, guild.lobby).await;
    let mut b = Peer::new(&server, &bob, guild.lobby).await;
    let mut c = Peer::new(&server, &carol, guild.lobby).await;
    for (peer, account) in [(&mut a, &alice), (&mut b, &bob), (&mut c, &carol)] {
        peer.roster = roster.clone();
        server.join(account, &guild, guild.lobby).await;
        peer.publish().await;
    }
    settle(&server, guild.lobby, &mut [&mut a, &mut b, &mut c], &roster).await;
    let before = c.epoch();
    let secret = |peer: &Peer| {
        peer.session
            .as_ref()
            .and_then(|session| session.export_secret(LABEL, 32))
            .expect("a secret")
    };
    let known = secret(&c);
    let rename = async |from: &str, to: &str| {
        sqlx::query(&format!("ALTER TABLE {from} RENAME TO {to}"))
            .execute(&server.state.db.pool)
            .await
            .expect("a renamed table");
    };

    rename("guild_member_sanctions", "sanctions_away").await;
    voice_rights::suspend_person(&server.state, carol.id);
    let remaining = expected(&[&alice, &bob]);
    settle(&server, guild.lobby, &mut [&mut a, &mut b], &remaining).await;
    c.drain().await;
    assert_eq!((c.epoch(), secret(&c)), (before, known.clone()));
    assert!(a.epoch() > before);
    assert_ne!(secret(&a), known);
    c.publish().await;
    let refused = rejection(&mut c).await;
    assert_eq!(refused["reason"], "not_in_voice", "{refused}");
    let (status, answer) = server
        .post(
            "/voice/join",
            &carol,
            json!({ "guild_id": guild.id.to_string(), "channel_id": guild.lobby.to_string() }),
        )
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{answer}");
    settle(&server, guild.lobby, &mut [&mut a, &mut b], &remaining).await;
    assert_ne!(secret(&a), known);
    let during = a.epoch();
    assert!(during > before);

    rename("sanctions_away", "guild_member_sanctions").await;
    server.join(&carol, &guild, guild.lobby).await;
    c.publish().await;
    settle(&server, guild.lobby, &mut [&mut a, &mut b, &mut c], &roster).await;
    assert!(a.epoch() > during);
    assert_eq!(secret(&a), secret(&c));
    server.cleanup().await;
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Exit {
    Leave,
    Cut,
    Kick,
    Ban,
    Move,
}

impl TestServer {
    pub(crate) async fn send_away(
        &self,
        exit: Exit,
        owner: &Account,
        guild: &Guild,
        elsewhere: Snowflake,
        peer: Peer,
    ) -> Option<Peer> {
        let gone = peer.account.id;
        let (method, path, body) = match exit {
            Exit::Leave => {
                self.leave(&peer.account).await;
                return Some(peer);
            }
            Exit::Cut => return None,
            Exit::Kick => (Method::DELETE, format!("members/{gone}"), json!({})),
            Exit::Ban => (Method::PUT, format!("bans/{gone}"), json!({})),
            Exit::Move => (
                Method::PATCH,
                format!("voice-states/{gone}"),
                json!({ "channel_id": elsewhere.to_string() }),
            ),
        };
        let path = format!("/guilds/{}/{path}", guild.id);
        let (status, answer) = self
            .call(method, &path, Some(&owner.token), Some(body))
            .await;
        assert!(status.is_success(), "{exit:?} {status} {answer}");
        Some(peer)
    }
}

async fn agree_again_after(exit: Exit) {
    let server = spawn_server(&format!("exit-{exit:?}")).await;
    let first = server.register("first_silent62").await;
    let second = server.register("second_silent62").await;
    let carol = server.register("carol_exit62").await;
    let dave = server.register("dave_exit62").await;
    let erin = server.register("erin_exit62").await;
    let stopped = server.register("stopped_exit62").await;
    let guild = server
        .guild(&carol, &[&first, &second, &dave, &erin, &stopped])
        .await;
    let (status, elsewhere) = server
        .post(
            &format!("/guilds/{}/channels", guild.id),
            &carol,
            json!({ "name": "Ailleurs", "kind": "voice" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{elsewhere}");
    let elsewhere = id_of(&elsewhere["id"]);
    let everyone = expected(&[&first, &second, &carol, &dave, &erin]);
    let mut peers = Vec::new();
    for account in [&first, &second, &carol, &dave, &erin] {
        let mut peer = Peer::new(&server, account, guild.lobby).await;
        peer.roster = everyone.clone();
        peers.push(peer);
    }
    let [mut f, mut s, mut c, mut d, mut e]: [Peer; 5] =
        peers.try_into().ok().expect("five participants");
    for peer in [&mut f, &mut s, &mut c, &mut d] {
        let account = peer.account.clone();
        server.join(&account, &guild, guild.lobby).await;
        peer.publish().await;
    }
    let mut without_module = Peer::new(&server, &stopped, guild.lobby).await;
    server.join(&stopped, &guild, guild.lobby).await;
    without_module.send(OP_WITHDRAW, json!({})).await;
    let four = expected(&[&first, &second, &carol, &dave]);
    settle(
        &server,
        guild.lobby,
        &mut [&mut f, &mut s, &mut c, &mut d],
        &four,
    )
    .await;
    let secret = |peer: &Peer| {
        peer.session
            .as_ref()
            .and_then(|session| session.export_secret(LABEL, 32))
    };
    let known = secret(&f);
    assert!(known.is_some());
    let before = f.epoch();

    server.join(&erin, &guild, guild.lobby).await;
    e.publish().await;
    let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
    while c.committers.last() != Some(&first.id.as_u64()) {
        c.drain().await;
        assert!(tokio::time::Instant::now() < deadline, "no batch announced");
    }
    assert_eq!(server.state.voice_mls.epoch_of(guild.lobby), before);

    let f = server.send_away(exit, &carol, &guild, elsewhere, f).await;
    let one_left = expected(&[&second, &carol, &dave, &erin]);
    settle(
        &server,
        guild.lobby,
        &mut [&mut c, &mut d, &mut e],
        &one_left,
    )
    .await;
    assert_ne!(secret(&c), known);
    let last_exit = tokio::time::Instant::now();
    let s = server.send_away(exit, &carol, &guild, elsewhere, s).await;
    let honest = expected(&[&carol, &dave, &erin]);
    settle(&server, guild.lobby, &mut [&mut c, &mut d, &mut e], &honest).await;
    println!(
        "{exit:?}: agreed {} ms later",
        last_exit.elapsed().as_millis()
    );
    assert_ne!(secret(&c), known);
    let frame = sealed_by(&c, 0, b"de nouveau");
    for listener in [&d, &e] {
        assert_eq!(
            heard_with(&keys(listener), Some(&frame)).as_deref(),
            Some(b"de nouveau".as_slice()),
            "{exit:?}"
        );
    }
    for mut gone in [f, s].into_iter().flatten() {
        assert_eq!(heard_with(&keys(&gone), Some(&frame)), None, "{exit:?}");
        assert_eq!((gone.epoch(), secret(&gone)), (before, known.clone()));
        gone.overhear(&c);
        assert!(gone.epoch() < c.epoch(), "{exit:?} {:?}", gone.epoch());
        assert_ne!(secret(&gone), secret(&c), "{exit:?}");
    }
    assert_eq!(c.resyncs + d.resyncs + e.resyncs, 0, "{exit:?}");
    server.cleanup().await;
}

#[tokio::test]
async fn the_others_agree_again_when_the_silent_ones_leave() {
    Box::pin(agree_again_after(Exit::Leave)).await;
}

#[tokio::test]
async fn the_others_agree_again_when_the_silent_ones_are_cut_off() {
    Box::pin(agree_again_after(Exit::Cut)).await;
}

#[tokio::test]
async fn the_others_agree_again_when_the_silent_ones_are_kicked() {
    Box::pin(agree_again_after(Exit::Kick)).await;
}

#[tokio::test]
async fn the_others_agree_again_when_the_silent_ones_are_banned() {
    Box::pin(agree_again_after(Exit::Ban)).await;
}

#[tokio::test]
async fn the_others_agree_again_when_the_silent_ones_are_moved() {
    Box::pin(agree_again_after(Exit::Move)).await;
}

#[tokio::test]
async fn the_others_agree_again_beside_a_silent_one_once_those_who_misreported_have_left() {
    let server = spawn_server("misreports").await;
    let alice = server.register("alice_misreports62").await;
    let bob = server.register("bob_misreports62").await;
    let carol = server.register("carol_misreports62").await;
    let dave = server.register("dave_misreports62").await;
    let erin = server.register("erin_misreports62").await;
    let guild = server.guild(&alice, &[&bob, &carol, &dave, &erin]).await;
    let everyone = expected(&[&alice, &bob, &carol, &dave, &erin]);
    let mut peers = Vec::new();
    for account in [&alice, &bob, &carol, &dave, &erin] {
        let mut peer = Peer::new(&server, account, guild.lobby).await;
        peer.roster = everyone.clone();
        server.join(account, &guild, guild.lobby).await;
        peer.publish().await;
        peers.push(peer);
    }
    let mut every: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut every, &everyone).await;

    for (returning, author) in [(2, &alice), (3, &bob)] {
        peers[returning].publish().await;
        let mut every: Vec<&mut Peer> = peers.iter_mut().collect();
        settle(&server, guild.lobby, &mut every, &everyone).await;
        assert_eq!(peers[4].committers.last(), Some(&author.id.as_u64()));
        for reporter in [2, 3] {
            let session = peers[reporter].session.as_ref().expect("a session");
            let group_id = session.group_id().expect("a group");
            let body = json!({ "group_id": encode(&group_id), "epoch": session.epoch() });
            peers[reporter].send(OP_FAILURE, body).await;
        }
        let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
        while !server
            .state
            .voice_mls
            .demoted_of(guild.lobby)
            .contains(&author.id)
        {
            assert!(tokio::time::Instant::now() < deadline, "reports unheard");
            tokio::time::sleep(POLL).await;
        }
    }

    let [mut a, mut b, _c, _d, mut e]: [Peer; 5] = peers.try_into().ok().expect("five peers");
    let before = a.epoch();
    e.publish().await;
    let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
    while a.committers.last() == Some(&bob.id.as_u64()) {
        a.drain().await;
        assert!(tokio::time::Instant::now() < deadline, "no batch announced");
    }
    assert_eq!(server.state.voice_mls.epoch_of(guild.lobby), before);
    server.leave(&carol).await;
    server.leave(&dave).await;
    let three = expected(&[&alice, &bob, &erin]);
    settle_within(
        &server,
        guild.lobby,
        &mut [&mut a, &mut b],
        &three,
        BOUND_FOR_THREE,
    )
    .await;
    assert!(a.epoch() > before);

    server.leave(&erin).await;
    let pair = expected(&[&alice, &bob]);
    settle(&server, guild.lobby, &mut [&mut a, &mut b], &pair).await;
    server.cleanup().await;
}

#[tokio::test]
async fn a_departure_counts_before_any_message_is_read() {
    let server = spawn_server_without_a_timer("contract").await;
    let alice = server.register("alice_contract62").await;
    let mut accounts = vec![alice.clone()];
    for name in ["bob", "carol", "dave", "erin", "frank", "grace"] {
        accounts.push(server.register(&format!("{name}_contract62")).await);
    }
    let guests: Vec<&Account> = accounts[1..].iter().collect();
    let guild = server.guild(&alice, &guests).await;
    let mut there: Vec<u64> = expected(&accounts.iter().collect::<Vec<_>>());
    let mut peers = Vec::new();
    for account in &accounts {
        let mut peer = Peer::new(&server, account, guild.lobby).await;
        peer.roster = there.clone();
        server.join(account, &guild, guild.lobby).await;
        peer.publish().await;
        peers.push(peer);
    }
    let mut every: Vec<&mut Peer> = peers.iter_mut().collect();
    settle(&server, guild.lobby, &mut every, &there).await;

    let messages = [
        Some((OP_KEY_PACKAGE, json!({ "key_package": "AAAA" }))),
        Some((
            OP_COMMIT,
            json!({ "epoch": 99, "commit": encode(b"commit") }),
        )),
        Some((
            OP_GROUP_INFO,
            json!({
                "group_id": encode(&[0_u8; 16]),
                "group_info": encode(b"info"),
                "ratchet_tree": encode(b"tree"),
            }),
        )),
        Some((
            OP_FAILURE,
            json!({ "group_id": encode(&[7_u8; 16]), "epoch": 1 }),
        )),
        None,
    ];
    for message in messages {
        let gone = peers.pop().expect("somebody to leave");
        let before = server.state.voice_mls.epoch_of(guild.lobby);
        server.leave(&gone.account).await;
        there.retain(|user| *user != gone.account.id.as_u64());
        let quiet = mls_events_within(&mut peers[0].socket, QUIET).await;
        assert!(quiet.is_empty(), "{quiet:?}");
        assert_eq!(server.state.voice_mls.epoch_of(guild.lobby), before);
        match message {
            Some((op, body)) => peers[1].send(op, body).await,
            None => rcord_server::gateway::voice_mls::reconcile(
                &server.state,
                std::time::Instant::now(),
            ),
        }
        let mut every: Vec<&mut Peer> = peers.iter_mut().collect();
        settle(&server, guild.lobby, &mut every, &there).await;
        assert!(server.state.voice_mls.epoch_of(guild.lobby) > before);
    }
    server.cleanup().await;
}

#[tokio::test]
async fn no_message_seen_by_the_server_carries_an_epoch_secret() {
    let server = spawn_server("secrets").await;
    let alice = server.register("alice_secret").await;
    let bob = server.register("bob_secret").await;
    let carol = server.register("carol_secret").await;
    let guild = server.guild(&alice, &[&bob, &carol]).await;
    let roster = expected(&[&alice, &bob, &carol]);
    let mut a = Peer::new(&server, &alice, guild.lobby).await;
    let mut b = Peer::new(&server, &bob, guild.lobby).await;
    let mut c = Peer::new(&server, &carol, guild.lobby).await;
    for (peer, account) in [(&mut a, &alice), (&mut b, &bob), (&mut c, &carol)] {
        peer.roster = roster.clone();
        server.join(account, &guild, guild.lobby).await;
        peer.publish().await;
    }
    settle(&server, guild.lobby, &mut [&mut a, &mut b, &mut c], &roster).await;
    c.publish().await;
    settle(&server, guild.lobby, &mut [&mut a, &mut b, &mut c], &roster).await;
    server.leave(&bob).await;
    settle(
        &server,
        guild.lobby,
        &mut [&mut a, &mut c],
        &expected(&[&alice, &carol]),
    )
    .await;

    let secrets: Vec<Vec<u8>> = [&a, &b, &c]
        .iter()
        .flat_map(|peer| peer.secrets.iter().cloned())
        .collect();
    assert!(secrets.len() >= 12, "secrets of several epochs");
    let blobs: Vec<Vec<u8>> = [&a, &b, &c]
        .iter()
        .flat_map(|peer| peer.wire.iter().cloned())
        .collect();
    let texts: Vec<String> = [&a, &b, &c]
        .iter()
        .flat_map(|peer| peer.texts.iter().cloned())
        .collect();
    assert!(blobs.len() > 10 && texts.len() > 10);
    for secret in &secrets {
        let encoded = encode(secret);
        let hex: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
        for blob in &blobs {
            assert!(
                !blob
                    .windows(secret.len())
                    .any(|window| window == secret.as_slice()),
                "an exported secret crossed the gateway"
            );
        }
        for text in &texts {
            assert!(!text.contains(&encoded) && !text.contains(&hex));
        }
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_seat_nobody_was_told_of_takes_no_part_in_the_agreement() {
    let server = spawn_server("annonce").await;
    let alice = server.register("alice_annonce").await;
    let bob = server.register("bob_annonce").await;
    let guild = server.guild(&alice, &[&bob]).await;
    let mut first = Peer::new(&server, &alice, guild.lobby).await;
    let mut second = Peer::new(&server, &bob, guild.lobby).await;
    server.join(&alice, &guild, guild.lobby).await;
    first.publish().await;
    settle(
        &server,
        guild.lobby,
        &mut [&mut first],
        &expected(&[&alice]),
    )
    .await;
    server.join(&bob, &guild, guild.lobby).await;
    let voice = &server.state.voice;
    let session = voice.get(bob.id).expect("a seat").session;
    server.leave(&bob).await;
    let target = VoiceTarget::Guild {
        guild_id: guild.id,
        channel_id: guild.lobby,
    };
    let claim = voice.claim(bob.id, target, false, session, None, false);
    let settled = voice.settle(claim, u64::MAX, &SeatRights::default(), VoiceMode::P2p);
    assert!(matches!(settled, Settled::Seated(_)));
    second.publish().await;
    let refused = rejection(&mut second).await;
    assert_eq!(refused["reason"], "not_in_voice", "{refused}");
    assert_eq!(server.state.voice_mls.members_of(guild.lobby), [alice.id]);
    let seat = voice.get(bob.id).expect("a seat");
    voice_state::announce_state(&server.state, bob.id, &seat);
    second.publish().await;
    let both = expected(&[&alice, &bob]);
    first.roster.clone_from(&both);
    second.roster.clone_from(&both);
    settle(&server, guild.lobby, &mut [&mut first, &mut second], &both).await;
    server.cleanup().await;
}

#[tokio::test]
async fn private_calls_get_their_own_group() {
    let server = spawn_server("dm").await;
    let alice = server.register("alice_dm62").await;
    let bob = server.register("bob_dm62").await;
    let (status, body) = server
        .post("/friends", &alice, json!({ "user_id": bob.id }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, body) = server.put(&format!("/friends/{}", alice.id), &bob).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let (status, dm) = server
        .post("/dms", &alice, json!({ "recipient_ids": [bob.id] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = id_of(&dm["id"]);
    let roster = expected(&[&alice, &bob]);
    let mut a = Peer::new(&server, &alice, dm_id).await;
    let mut b = Peer::new(&server, &bob, dm_id).await;
    for (peer, account) in [(&mut a, &alice), (&mut b, &bob)] {
        peer.roster = roster.clone();
        let (status, joined) = server
            .post("/voice/join", account, json!({ "dm_id": dm_id }))
            .await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        peer.publish().await;
    }
    settle(&server, dm_id, &mut [&mut a, &mut b], &roster).await;
    assert_eq!(server.state.voice_mls.epoch_of(dm_id), Some(1));
    server.cleanup().await;
}

#[tokio::test]
async fn mls_frames_are_checked_bounded_and_rate_limited() {
    let server = spawn_server("limits").await;
    let alice = server.register("alice_limits").await;
    let mallory = server.register("mallory_limits").await;
    let guild = server.guild(&alice, &[&mallory]).await;
    let mut a = Peer::new(&server, &alice, guild.lobby).await;
    let mut m = Peer::new(&server, &mallory, guild.lobby).await;

    a.publish().await;
    let refused = rejection(&mut a).await;
    assert_eq!(refused["op"], OP_KEY_PACKAGE);
    assert_eq!(refused["reason"], "not_in_voice");
    assert!(refused.get("channel_id").is_none());

    server.join(&alice, &guild, guild.lobby).await;
    server.join(&mallory, &guild, guild.lobby).await;
    m.send(OP_KEY_PACKAGE, json!({ "key_package": "pas du base64 !" }))
        .await;
    assert_eq!(rejection(&mut m).await["reason"], "invalid");
    m.send(
        OP_KEY_PACKAGE,
        json!({ "key_package": encode(&vec![0_u8; 4_096]) }),
    )
    .await;
    assert_eq!(rejection(&mut m).await["reason"], "invalid");
    let forged = Session::new(alice.id.as_u64()).expect("forged session");
    m.send(
        OP_KEY_PACKAGE,
        json!({ "key_package": encode(forged.key_package()) }),
    )
    .await;
    assert_eq!(rejection(&mut m).await["reason"], "invalid");
    m.send(
        OP_COMMIT,
        json!({ "epoch": 0, "commit": encode(b"commit") }),
    )
    .await;
    assert_eq!(rejection(&mut m).await["reason"], "no_group");
    for _ in 3..rcord_server::gateway::voice_mls::KEY_PACKAGE_LIMIT {
        m.send(OP_KEY_PACKAGE, json!({ "key_package": "AAAA" }))
            .await;
        assert_eq!(rejection(&mut m).await["reason"], "invalid");
    }
    m.send(OP_KEY_PACKAGE, json!({ "key_package": "AAAA" }))
        .await;
    let limited = rejection(&mut m).await;
    assert_eq!(limited["reason"], "rate_limited");
    assert_eq!(id_of(&limited["channel_id"]), guild.lobby);

    a.roster = expected(&[&alice, &mallory]);
    a.publish().await;
    settle(&server, guild.lobby, &mut [&mut a], &expected(&[&alice])).await;
    let epoch = server.state.voice_mls.epoch_of(guild.lobby).expect("epoch");
    m.send(
        OP_GROUP_INFO,
        json!({
            "group_id": encode(&[0_u8; 16]),
            "group_info": encode(b"info"),
            "ratchet_tree": encode(b"tree"),
        }),
    )
    .await;
    assert_eq!(rejection(&mut m).await["reason"], "not_founder");
    m.send(
        OP_COMMIT,
        json!({ "epoch": epoch + 3, "commit": encode(b"commit") }),
    )
    .await;
    let stale = rejection(&mut m).await;
    assert_eq!(stale["reason"], "stale_epoch");
    assert_eq!(stale["expected_epoch"], epoch);
    assert_eq!(server.state.voice_mls.epoch_of(guild.lobby), Some(epoch));
    server.cleanup().await;
}

#[tokio::test]
async fn a_device_that_does_not_hold_the_seat_takes_no_part_in_the_agreement() {
    let server = spawn_server("devices").await;
    let alice = server.register("alice_devices").await;
    let (status, body) = server
        .call(
            Method::POST,
            "/auth/login",
            None,
            Some(json!({ "username": "alice_devices", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let elsewhere = Account {
        token: body["token"].as_str().expect("token").to_string(),
        id: alice.id,
    };
    let guild = server.guild(&alice, &[]).await;
    let roster = expected(&[&alice]);
    let mut seated = Peer::new(&server, &alice, guild.lobby).await;
    let mut other = Peer::new(&server, &elsewhere, guild.lobby).await;
    seated.roster = roster.clone();
    let limit = rcord_server::gateway::voice_mls::KEY_PACKAGE_LIMIT;
    for _ in 0..=limit {
        other.publish().await;
    }
    let mut reasons = Vec::new();
    for _ in 0..=limit {
        let refused = rejection(&mut other).await;
        reasons.push(refused["reason"].as_str().unwrap_or_default().to_string());
    }
    let alone = reasons.iter().filter(|reason| *reason == "not_in_voice");
    assert_eq!(alone.count(), usize::try_from(limit).unwrap_or(usize::MAX));
    assert_eq!(reasons.last().map(String::as_str), Some("rate_limited"));
    let seen = mls_events_within(&mut seated.socket, QUIET).await;
    assert!(seen.is_empty(), "{seen:?}");
    server.join(&alice, &guild, guild.lobby).await;
    seated.publish().await;
    settle(&server, guild.lobby, &mut [&mut seated], &roster).await;
    let epoch = server.state.voice_mls.epoch_of(guild.lobby);
    mls_events_within(&mut other.socket, QUIET).await;
    for _ in 0..=limit {
        other.publish().await;
    }
    other
        .send(
            OP_COMMIT,
            json!({ "epoch": epoch.unwrap_or_default(), "commit": encode(b"commit") }),
        )
        .await;
    other
        .send(
            OP_FAILURE,
            json!({ "group_id": encode(&[0_u8; 16]), "epoch": epoch.unwrap_or_default() }),
        )
        .await;
    for socket in [&mut other.socket, &mut seated.socket] {
        let seen = mls_events_within(socket, QUIET).await;
        assert!(seen.is_empty(), "{seen:?}");
    }
    assert_eq!(server.state.voice_mls.epoch_of(guild.lobby), epoch);
    assert_eq!(seated.epoch(), epoch);
    seated.publish().await;
    settle(&server, guild.lobby, &mut [&mut seated], &roster).await;
    assert!(seated.rejections.is_empty(), "{:?}", seated.rejections);
    assert_eq!(seated.published, 2);
    server.cleanup().await;
}

#[tokio::test]
async fn a_session_that_takes_the_seat_shares_the_rate_of_its_account() {
    let server = spawn_server("seat_rate").await;
    let alice = server.register("alice_seat_rate").await;
    let (status, body) = server
        .call(
            Method::POST,
            "/auth/login",
            None,
            Some(json!({ "username": "alice_seat_rate", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    let elsewhere = Account {
        token: body["token"].as_str().expect("token").to_string(),
        id: alice.id,
    };
    let guild = server.guild(&alice, &[]).await;
    let mut first = Peer::new(&server, &alice, guild.lobby).await;
    let mut second = Peer::new(&server, &elsewhere, guild.lobby).await;
    let limit = rcord_server::gateway::voice_mls::KEY_PACKAGE_LIMIT;
    server.join(&alice, &guild, guild.lobby).await;
    for _ in 0..limit {
        first.publish().await;
    }
    first.drain().await;
    assert!(
        first
            .rejections
            .iter()
            .all(|refused| refused["reason"] != "rate_limited"),
        "{:?}",
        first.rejections
    );
    server.join(&elsewhere, &guild, guild.lobby).await;
    second.publish().await;
    let refused = rejection(&mut second).await;
    assert_eq!(refused["op"], OP_KEY_PACKAGE, "{refused}");
    assert_eq!(refused["reason"], "rate_limited", "{refused}");
    server.cleanup().await;
}

#[tokio::test]
async fn stage_channels_have_no_group() {
    let server = spawn_server("stage").await;
    let alice = server.register("alice_stage62").await;
    let guild = server.guild(&alice, &[]).await;
    let (status, stage) = server
        .post(
            &format!("/guilds/{}/channels", guild.id),
            &alice,
            json!({ "name": "Scène", "kind": "stage" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stage}");
    let stage_id = id_of(&stage["id"]);
    let mut a = Peer::new(&server, &alice, stage_id).await;
    server.join(&alice, &guild, stage_id).await;
    a.publish().await;
    let refused = rejection(&mut a).await;
    assert_eq!(refused["reason"], "unsupported");
    assert_eq!(server.state.voice_mls.room_count(), 0);
    server.cleanup().await;
}

async fn next_json(
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("bot frame")
            .expect("bot gateway open")
            .expect("bot frame");
        if let Message::Text(raw) = message {
            return serde_json::from_str(&raw).expect("json");
        }
    }
}

#[tokio::test]
async fn bot_sessions_are_kept_out_of_voice_groups() {
    let server = spawn_server("bots").await;
    let alice = server.register("alice_bots62").await;
    let (status, created) = server
        .post(
            "/applications",
            &alice,
            json!({ "name": "Robot J62a", "description": "Robot de test" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let token = created["token"].as_str().expect("bot token").to_string();
    let bot_id = id_of(&created["application"]["bot"]["id"]);
    let (mut socket, _) = tokio_tungstenite::connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    let text = |frame: Value| Message::Text(frame.to_string().into());
    socket
        .send(text(
            json!({ "op": OP_IDENTIFY, "d": { "token": format!("Bot {token}") } }),
        ))
        .await
        .expect("identify");
    let mut seen = Vec::new();
    loop {
        let frame = next_json(&mut socket).await;
        seen.push(frame["t"].as_str().unwrap_or_default().to_owned());
        if frame["t"] == "READY" {
            assert_eq!(frame["d"]["user"]["bot"], true);
            break;
        }
    }
    let session = Session::new(bot_id.as_u64()).expect("bot session");
    for _ in 0..rcord_server::gateway::voice_mls::KEY_PACKAGE_LIMIT {
        socket
            .send(text(json!({
                "op": OP_KEY_PACKAGE,
                "d": { "key_package": encode(session.key_package()) },
            })))
            .await
            .expect("key package frame");
    }
    socket
        .send(text(
            json!({ "op": OP_COMMIT, "d": { "epoch": 0, "commit": "AAAA" } }),
        ))
        .await
        .expect("commit frame");
    for _ in 0..rcord_server::gateway::voice_mls::HANDSHAKE_LIMIT {
        socket
            .send(text(json!({
                "op": OP_FAILURE,
                "d": { "group_id": encode(&[0_u8; 16]), "epoch": 1 },
            })))
            .await
            .expect("failure frame");
    }
    socket
        .send(text(json!({ "op": OP_HEARTBEAT, "d": null })))
        .await
        .expect("heartbeat");
    loop {
        let frame = next_json(&mut socket).await;
        seen.push(frame["t"].as_str().unwrap_or_default().to_owned());
        if frame["op"] == OP_HEARTBEAT_ACK {
            break;
        }
    }
    assert!(
        seen.iter().all(|name| !name.starts_with("VOICE_MLS_")),
        "{seen:?}"
    );
    assert!(
        server
            .state
            .rate_limiter
            .take(
                &format!("voice-mls-key-package:{bot_id}"),
                f64::from(rcord_server::gateway::voice_mls::KEY_PACKAGE_LIMIT),
                0.1,
            )
            .is_ok(),
        "the bot frames never reached the MLS handlers"
    );
    assert!(
        server
            .state
            .throttle(
                &format!("voice-mls-handshake:{bot_id}"),
                rcord_server::gateway::voice_mls::HANDSHAKE_LIMIT,
                rcord_server::gateway::voice_mls::HANDSHAKE_WINDOW,
            )
            .is_ok(),
        "the bot commit and failure frames never reached the MLS handlers"
    );
    assert_eq!(server.state.voice_mls.room_count(), 0);
    server.cleanup().await;
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after the epoch")
        .as_secs()
}

#[tokio::test]
async fn key_packages_the_group_could_not_use_are_refused_through_the_gateway() {
    use rcord_mls::forge::openmls::prelude::Lifetime;
    use rcord_mls::forge::{low_order_point, Forger};
    let server = spawn_server("forged").await;
    let alice = server.register("alice_forged62").await;
    let bob = server.register("bob_forged62").await;
    let carol = server.register("carol_forged62").await;
    let guild = server.guild(&alice, &[&bob, &carol]).await;
    let mut a = Peer::new(&server, &alice, guild.lobby).await;
    let mut b = Peer::new(&server, &bob, guild.lobby).await;
    let mut c = Peer::new(&server, &carol, guild.lobby).await;
    let roster = expected(&[&alice, &bob, &carol]);
    for peer in [&mut a, &mut b, &mut c] {
        peer.roster = roster.clone();
    }
    server.join(&alice, &guild, guild.lobby).await;
    server.join(&bob, &guild, guild.lobby).await;
    a.publish().await;
    b.publish().await;
    let pair = expected(&[&alice, &bob]);
    settle(&server, guild.lobby, &mut [&mut a, &mut b], &pair).await;
    let epoch = server.state.voice_mls.epoch_of(guild.lobby);

    server.join(&carol, &guild, guild.lobby).await;
    let forger = Forger::new(carol.id.as_u64());
    let now = unix_now();
    let margin = rcord_mls::KEY_PACKAGE_CLOCK_MARGIN.as_secs();
    let month = rcord_mls::KEY_PACKAGE_MIN_REMAINING.as_secs();
    let longest = rcord_mls::KEY_PACKAGE_MAX_VALIDITY.as_secs();
    let forged = [
        forger.with_keys(None, Some(&low_order_point())),
        forger.with_keys(Some(&[0_u8; 32]), None),
        forger.package(|builder| {
            builder.key_package_lifetime(Lifetime::init(now - 3_600, now + month - 3_600))
        }),
        forger.package(|builder| {
            builder.key_package_lifetime(Lifetime::init(now - margin + 60, now + 2 * month))
        }),
        forger.package(|builder| {
            builder.key_package_lifetime(Lifetime::init(now - 3_600, now - 3_599 + longest))
        }),
    ];
    for package in &forged {
        c.send(OP_KEY_PACKAGE, json!({ "key_package": encode(package) }))
            .await;
        let refused = rejection(&mut c).await;
        assert_eq!(refused["op"], OP_KEY_PACKAGE);
        assert_eq!(refused["reason"], "invalid");
    }
    a.drain().await;
    b.drain().await;
    assert_eq!(server.state.voice_mls.epoch_of(guild.lobby), epoch);
    assert_eq!(server.state.voice_mls.members_of(guild.lobby).len(), 2);
    assert_eq!(a.resyncs + b.resyncs, 0);

    c.publish().await;
    settle(&server, guild.lobby, &mut [&mut a, &mut b, &mut c], &roster).await;
    assert_eq!(a.resyncs + b.resyncs + c.resyncs, 0);
    server.cleanup().await;
}

#[tokio::test]
async fn a_designee_whose_commits_nobody_can_process_loses_its_turn_through_the_gateway() {
    let server = spawn_server("hostile").await;
    let alice = server.register("alice_hostile62").await;
    let bob = server.register("bob_hostile62").await;
    let carol = server.register("carol_hostile62").await;
    let dave = server.register("dave_hostile62").await;
    let erin = server.register("erin_hostile62").await;
    let guild = server.guild(&alice, &[&bob, &carol, &dave, &erin]).await;
    let mut a = Peer::new(&server, &alice, guild.lobby).await;
    let mut b = Peer::new(&server, &bob, guild.lobby).await;
    let mut c = Peer::new(&server, &carol, guild.lobby).await;
    let mut d = Peer::new(&server, &dave, guild.lobby).await;
    let mut e = Peer::new(&server, &erin, guild.lobby).await;
    let everyone = expected(&[&alice, &bob, &carol, &dave, &erin]);
    for peer in [&mut a, &mut b, &mut c, &mut d, &mut e] {
        peer.roster = everyone.clone();
    }
    for (account, peer) in [(&alice, &mut a), (&bob, &mut b), (&carol, &mut c)] {
        server.join(account, &guild, guild.lobby).await;
        peer.publish().await;
    }
    let three = expected(&[&alice, &bob, &carol]);
    settle(&server, guild.lobby, &mut [&mut a, &mut b, &mut c], &three).await;

    a.hostile = true;
    server.join(&dave, &guild, guild.lobby).await;
    d.publish().await;
    let four = expected(&[&alice, &bob, &carol, &dave]);
    settle(
        &server,
        guild.lobby,
        &mut [&mut a, &mut b, &mut c, &mut d],
        &four,
    )
    .await;
    assert!(
        !a.forged.is_empty(),
        "the oldest member committed the batch"
    );
    assert_eq!(b.reports + c.reports, 2);
    let since = d.committers.len();

    server.join(&erin, &guild, guild.lobby).await;
    e.publish().await;
    settle(
        &server,
        guild.lobby,
        &mut [&mut a, &mut b, &mut c, &mut d, &mut e],
        &everyone,
    )
    .await;
    assert!(
        !d.committers[since..].contains(&alice.id.as_u64()),
        "{:?}",
        d.committers
    );
    assert_eq!(a.forged.len(), 1);
    assert_eq!(b.reports + c.reports + d.reports + e.reports, 2);
    assert_eq!(a.resyncs, 0);
    server.cleanup().await;
}

#[tokio::test]
async fn failure_reports_are_checked_and_a_lone_one_takes_no_turn_away() {
    let server = spawn_server("reports").await;
    let alice = server.register("alice_reports62").await;
    let bob = server.register("bob_reports62").await;
    let carol = server.register("carol_reports62").await;
    let guild = server.guild(&alice, &[&bob, &carol]).await;
    let mut a = Peer::new(&server, &alice, guild.lobby).await;
    let mut b = Peer::new(&server, &bob, guild.lobby).await;
    let mut c = Peer::new(&server, &carol, guild.lobby).await;
    let roster = expected(&[&alice, &bob, &carol]);
    for peer in [&mut a, &mut b, &mut c] {
        peer.roster = roster.clone();
    }

    b.send(
        OP_FAILURE,
        json!({ "group_id": encode(&[0_u8; 16]), "epoch": 1 }),
    )
    .await;
    let outside = rejection(&mut b).await;
    assert_eq!(outside["op"], OP_FAILURE);
    assert_eq!(outside["reason"], "not_in_voice");

    server.join(&alice, &guild, guild.lobby).await;
    server.join(&bob, &guild, guild.lobby).await;
    a.publish().await;
    b.publish().await;
    let pair = expected(&[&alice, &bob]);
    settle(&server, guild.lobby, &mut [&mut a, &mut b], &pair).await;
    let epoch = server.state.voice_mls.epoch_of(guild.lobby).expect("epoch");
    let group_id = encode(
        &a.session
            .as_ref()
            .and_then(Session::group_id)
            .expect("group id"),
    );

    for body in [
        json!({ "group_id": encode(&[0_u8; 15]), "epoch": epoch }),
        json!({ "group_id": group_id, "epoch": epoch, "commit": "AAAA" }),
        json!({ "group_id": group_id }),
        json!({ "group_id": encode(&[7_u8; 16]), "epoch": epoch }),
        json!({ "group_id": group_id, "epoch": epoch + 1 }),
    ] {
        b.send(OP_FAILURE, body.clone()).await;
        let refused = rejection(&mut b).await;
        assert_eq!(refused["op"], OP_FAILURE, "{body}");
        assert_eq!(refused["reason"], "invalid", "{body}");
    }
    a.send(OP_FAILURE, json!({ "group_id": group_id, "epoch": epoch }))
        .await;
    let own = rejection(&mut a).await;
    assert_eq!(
        own["reason"], "invalid",
        "the committer cannot report itself"
    );

    b.send(OP_FAILURE, json!({ "group_id": group_id, "epoch": epoch }))
        .await;
    b.send(OP_FAILURE, json!({ "group_id": group_id, "epoch": epoch }))
        .await;
    let quiet = mls_events_within(&mut b.socket, QUIET).await;
    assert!(quiet.is_empty(), "{quiet:?}");
    assert_eq!(server.state.voice_mls.epoch_of(guild.lobby), Some(epoch));

    server.join(&carol, &guild, guild.lobby).await;
    c.publish().await;
    settle(&server, guild.lobby, &mut [&mut a, &mut b, &mut c], &roster).await;
    assert_eq!(b.committers.last(), Some(&alice.id.as_u64()));
    assert_eq!(a.resyncs + b.resyncs + c.resyncs, 0);
    server.cleanup().await;
}

#[tokio::test]
async fn a_hostile_member_alone_with_a_newcomer_is_held_back_by_the_key_package_limit() {
    let server = spawn_server("pair").await;
    let alice = server.register("alice_pair62").await;
    let bob = server.register("bob_pair62").await;
    let guild = server.guild(&alice, &[&bob]).await;
    let mut a = Peer::new(&server, &alice, guild.lobby).await;
    let mut b = Peer::new(&server, &bob, guild.lobby).await;
    let pair = expected(&[&alice, &bob]);
    a.roster = pair.clone();
    b.roster = pair.clone();
    server.join(&alice, &guild, guild.lobby).await;
    a.publish().await;
    settle(&server, guild.lobby, &mut [&mut a], &expected(&[&alice])).await;

    a.hostile_welcome = true;
    server.join(&bob, &guild, guild.lobby).await;
    b.publish().await;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    while tokio::time::Instant::now() < deadline {
        a.drain().await;
        b.drain().await;
    }
    let limit = rcord_server::gateway::voice_mls::KEY_PACKAGE_LIMIT as usize;
    assert!(
        b.rejections
            .iter()
            .any(|refused| refused["op"] == OP_KEY_PACKAGE && refused["reason"] == "rate_limited"),
        "{:?}",
        b.rejections
    );
    assert!(a.garbled >= 2 && a.garbled <= limit, "{}", a.garbled);
    assert_eq!(b.reports, a.garbled);
    assert!(b.epoch().is_none());
    assert!(server.state.voice_mls.demoted_of(guild.lobby).is_empty());

    let garbled = a.garbled;
    let published = b.published;
    let quiet = tokio::time::Instant::now() + Duration::from_secs(2);
    while tokio::time::Instant::now() < quiet {
        a.drain().await;
        b.drain().await;
    }
    assert_eq!(
        a.garbled, garbled,
        "the loop stops at the key package limit"
    );
    assert_eq!(b.published, published);
    assert_eq!(a.resyncs, 0);
    server.cleanup().await;
}
