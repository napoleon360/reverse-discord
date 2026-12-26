use axum::extract::{Path, State};
use axum::Json;
use futures_util::poll;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::voice::{SfuCommand, SfuOfferRequest, SfuParticipantStatus, SfuReply};
use rcord_proto::Permissions;
use rcord_server::api::voice::{moderate, sfu_offer};
use rcord_server::auth::{AuthUser, Caller};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::error::AppError;
use rcord_server::gateway::voice_state::rounds::Mark;
use rcord_server::gateway::{bot_voice, calls, voice_round, voice_state};
use rcord_server::state::AppState;
use rcord_voice::client::SfuClient;
use rcord_voice::engine::Engine;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::future::Future;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{watch as gate, Notify};

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "correct horse battery";
const PATIENCE: Duration = Duration::from_secs(10);
const LINGER: Duration = Duration::from_secs(3);

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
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

async fn spawn_sfu() -> SocketAddr {
    let media = UdpSocket::bind("127.0.0.1:0").await.expect("media socket");
    let candidate = media.local_addr().expect("media address");
    let control = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("control socket");
    let address = control.local_addr().expect("control address");
    tokio::spawn(rcord_voice::sfu::serve(
        media,
        control,
        Engine::new(SECRET, candidate),
        SECRET.to_owned(),
    ));
    address
}

fn test_config(control: SocketAddr) -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j61a-departures-unused");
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
        voice_control_addr: Some(control.to_string()),
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

struct Account {
    token: String,
    id: Snowflake,
}

struct Peer {
    client: SfuClient,
    session: Option<String>,
}

impl Peer {
    fn of(account: &Account) -> Self {
        Self {
            client: SfuClient::new(
                account.id,
                SocketAddr::from(([127, 0, 0, 1], 9)),
                Instant::now(),
            ),
            session: None,
        }
    }

    fn offer(&mut self, token: Option<&str>, sources: &[Snowflake]) -> Value {
        let (sdp, subscriptions) = self.client.offer(sources).expect("an offer to send");
        json!({
            "token": token,
            "session": if token.is_some() { None } else { self.session.clone() },
            "sdp": sdp,
            "subscriptions": subscriptions,
        })
    }

    fn accept(&mut self, answer: &Value) {
        assert!(self
            .client
            .accept(answer["sdp"].as_str().expect("answer sdp")));
        self.session = answer["session"].as_str().map(str::to_owned);
    }
}

struct Scene {
    state: AppState,
    http: String,
    client: Client,
    sfu: SocketAddr,
    control: HeldControl,
    owner: Account,
    guest: Account,
}

impl Scene {
    async fn open() -> Self {
        let sfu = spawn_sfu().await;
        let control = hold_control(sfu).await;
        let config = test_config(control.address);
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
        let http = format!("http://{}", listener.local_addr().expect("local address"));
        tokio::spawn(async move {
            let service = app.into_make_service_with_connect_info::<SocketAddr>();
            let _ = axum::serve(listener, service).await;
        });
        let client = Client::new();
        let owner = authenticate(&client, &http, "register", "alice_host").await;
        let guest = authenticate(&client, &http, "register", "bob_guest").await;
        Self {
            state,
            http,
            client,
            sfu,
            control,
            owner,
            guest,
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
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn done(&self, method: Method, path: &str, account: &Account, body: Value) -> Value {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    async fn guild(&self) -> Snowflake {
        let guild = self
            .done(
                Method::POST,
                "/guilds",
                &self.owner,
                json!({ "name": "Salle de voix" }),
            )
            .await;
        let guild_id = guild["id"].snowflake().expect("guild id");
        let invite = self
            .done(
                Method::POST,
                &format!("/guilds/{guild_id}/invites"),
                &self.owner,
                json!({}),
            )
            .await;
        let code = invite["code"].as_str().expect("invite code");
        self.done(
            Method::POST,
            &format!("/invites/{code}"),
            &self.guest,
            json!({}),
        )
        .await;
        guild_id
    }

    async fn voice_channel(&self, guild_id: Snowflake, name: &str) -> Snowflake {
        self.done(
            Method::POST,
            &format!("/guilds/{guild_id}/channels"),
            &self.owner,
            json!({ "name": name, "kind": "voice" }),
        )
        .await["id"]
            .snowflake()
            .expect("channel id")
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        self.done(
            Method::POST,
            "/friends",
            left,
            json!({ "user_id": right.id }),
        )
        .await;
        self.done(
            Method::PUT,
            &format!("/friends/{}", left.id),
            right,
            json!({}),
        )
        .await;
    }

    async fn dm(&self, others: &[&Account]) -> Snowflake {
        for other in others {
            self.befriend(&self.owner, other).await;
        }
        let recipients: Vec<Snowflake> = others.iter().map(|other| other.id).collect();
        self.done(
            Method::POST,
            "/dms",
            &self.owner,
            json!({ "recipient_ids": recipients }),
        )
        .await["id"]
            .snowflake()
            .expect("dm id")
    }

    async fn another_device(&self, name: &str) -> Account {
        authenticate(&self.client, &self.http, "login", name).await
    }

    async fn join(&self, account: &Account, room: Room) -> (StatusCode, Value) {
        self.call(Method::POST, "/voice/join", account, room.target())
            .await
    }

    async fn ticket(&self, account: &Account, room: Room) -> String {
        let (status, joined) = self.join(account, room).await;
        assert_eq!(status, StatusCode::OK, "{joined}");
        assert_eq!(joined["mode"], "sfu", "{joined}");
        joined["token"].as_str().expect("voice token").to_owned()
    }

    async fn enter(&self, account: &Account, room: Room) -> Peer {
        let token = self.ticket(account, room).await;
        let mut peer = Peer::of(account);
        let offer = peer.offer(Some(&token), &[]);
        let answer = self.done(Method::POST, "/voice/sfu", account, offer).await;
        peer.accept(&answer);
        peer
    }

    async fn relayed(&self, account: &Account) -> Option<SfuParticipantStatus> {
        let reply = rcord_voice::sfu::request(self.sfu, SECRET, &SfuCommand::Status, PATIENCE)
            .await
            .expect("sfu status");
        match reply {
            SfuReply::Status { participants, .. } => participants
                .into_iter()
                .find(|status| status.user_id == account.id),
            other => panic!("expected a status, got {other:?}"),
        }
    }

    async fn leaves_the_relay(&self, account: &Account) -> bool {
        let deadline = Instant::now() + LINGER;
        loop {
            let present = self.relayed(account).await.is_some();
            if !present || Instant::now() >= deadline {
                return !present;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    async fn stays_in_the_relay(&self, account: &Account, peer: &Peer) -> bool {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let (status, _) = self
            .call(
                Method::POST,
                "/voice/sfu",
                account,
                json!({ "session": peer.session, "subscriptions": [] }),
            )
            .await;
        status == StatusCode::OK && self.relayed(account).await.is_some()
    }

    fn seat(&self, account: &Account) -> Option<Snowflake> {
        self.state.voice.get(account.id).map(|seat| seat.channel_id)
    }

    async fn held_by_the_relay(&self) {
        tokio::time::timeout(PATIENCE, self.control.waiting.notified())
            .await
            .expect("the relay answered");
    }

    async fn while_the_answer_is_held<T>(
        &self,
        account: &Account,
        offer: Value,
        exit: impl Future<Output = T>,
    ) -> (StatusCode, Value, T) {
        self.control.held.send_replace(true);
        let ((status, answer), exited) = tokio::join!(
            self.call(Method::POST, "/voice/sfu", account, offer),
            async {
                self.held_by_the_relay().await;
                let exited = exit.await;
                self.control.held.send_replace(false);
                exited
            }
        );
        (status, answer, exited)
    }

    async fn offer_interrupted_by(&self, room: Room, exit: impl Future<Output = ()>) {
        let token = self.ticket(&self.guest, room).await;
        let offer = Peer::of(&self.guest).offer(Some(&token), &[]);
        let (status, answer, ()) = self
            .while_the_answer_is_held(&self.guest, offer, exit)
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
        assert!(answer["sdp"].is_null(), "{answer}");
        assert_ne!(self.seat(&self.guest), Some(room.channel()));
        assert!(self.leaves_the_relay(&self.guest).await);
    }

    async fn entry_interrupted_by(&self, room: Room, exit: impl Future<Output = ()>) {
        self.control.held.send_replace(true);
        let ((status, joined), ()) = tokio::join!(self.join(&self.guest, room), async {
            self.held_by_the_relay().await;
            exit.await;
            self.control.held.send_replace(false);
        });
        assert_ne!(status, StatusCode::OK, "{joined}");
        assert!(joined["token"].is_null(), "{joined}");
        assert_eq!(self.seat(&self.guest), None);
        assert!(self.leaves_the_relay(&self.guest).await);
    }
}

async fn authenticate(client: &Client, http: &str, action: &str, username: &str) -> Account {
    let response = client
        .post(format!("{http}/api/v1/auth/{action}"))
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

#[derive(Clone, Copy)]
enum Room {
    Guild(Snowflake, Snowflake),
    Dm(Snowflake),
}

impl Room {
    fn channel(self) -> Snowflake {
        match self {
            Room::Guild(_, channel_id) | Room::Dm(channel_id) => channel_id,
        }
    }

    fn target(self) -> Value {
        match self {
            Room::Guild(guild_id, channel_id) => {
                json!({ "guild_id": guild_id, "channel_id": channel_id })
            }
            Room::Dm(dm_id) => json!({ "dm_id": dm_id }),
        }
    }
}

struct GuildScene {
    scene: Scene,
    guild_id: Snowflake,
    room: Room,
}

async fn guild_scene() -> GuildScene {
    let scene = Scene::open().await;
    let guild_id = scene.guild().await;
    let channel_id = scene.voice_channel(guild_id, "Atelier").await;
    GuildScene {
        scene,
        guild_id,
        room: Room::Guild(guild_id, channel_id),
    }
}

impl GuildScene {
    async fn owner_does(&self, method: Method, path: String, body: Value) {
        self.scene
            .done(method, &path, &self.scene.owner, body)
            .await;
    }

    async fn deny(&self, permission: Permissions) {
        self.owner_does(
            Method::PUT,
            format!(
                "/channels/{}/overwrites/{}",
                self.room.channel(),
                self.scene.guest.id
            ),
            json!({ "target_kind": "member", "allow": 0, "deny": permission.bits() }),
        )
        .await;
    }

    fn guest_path(&self, kind: &str, suffix: &str) -> String {
        format!(
            "/guilds/{}/{kind}/{}{suffix}",
            self.guild_id, self.scene.guest.id
        )
    }

    async fn moderate(&self, body: Value) {
        self.owner_does(Method::PATCH, self.guest_path("voice-states", ""), body)
            .await;
    }
}

async fn interrupted_in_a_guild<'a, F>(exit: impl Fn(&'a GuildScene) -> F, scenes: &'a [GuildScene])
where
    F: Future<Output = ()> + 'a,
{
    let [offering, entering] = scenes else {
        panic!("one scene for the offer, one for the entry");
    };
    offering
        .scene
        .offer_interrupted_by(offering.room, exit(offering))
        .await;
    entering
        .scene
        .entry_interrupted_by(entering.room, exit(entering))
        .await;
}

#[tokio::test]
async fn a_kick_ends_the_offer_or_the_entry_it_interrupts() {
    let scenes = [guild_scene().await, guild_scene().await];
    interrupted_in_a_guild(
        |guild| guild.owner_does(Method::DELETE, guild.guest_path("members", ""), json!({})),
        &scenes,
    )
    .await;
}

#[tokio::test]
async fn a_ban_ends_the_offer_or_the_entry_it_interrupts() {
    let scenes = [guild_scene().await, guild_scene().await];
    interrupted_in_a_guild(
        |guild| guild.owner_does(Method::PUT, guild.guest_path("bans", ""), json!({})),
        &scenes,
    )
    .await;
}

#[tokio::test]
async fn a_timeout_ends_the_offer_or_the_entry_it_interrupts() {
    let scenes = [guild_scene().await, guild_scene().await];
    interrupted_in_a_guild(
        |guild| {
            guild.owner_does(
                Method::PATCH,
                guild.guest_path("members", "/timeout"),
                json!({ "duration_secs": 600 }),
            )
        },
        &scenes,
    )
    .await;
}

#[tokio::test]
async fn losing_connect_ends_the_offer_or_the_entry_it_interrupts() {
    let scenes = [guild_scene().await, guild_scene().await];
    interrupted_in_a_guild(|guild| guild.deny(Permissions::CONNECT), &scenes).await;
}

#[tokio::test]
async fn losing_sight_of_the_channel_ends_the_offer_or_the_entry_it_interrupts() {
    let scenes = [guild_scene().await, guild_scene().await];
    interrupted_in_a_guild(|guild| guild.deny(Permissions::VIEW_CHANNEL), &scenes).await;
}

#[tokio::test]
async fn deleting_the_channel_ends_the_offer_or_the_entry_it_interrupts() {
    let scenes = [guild_scene().await, guild_scene().await];
    interrupted_in_a_guild(
        |guild| {
            guild.owner_does(
                Method::DELETE,
                format!("/channels/{}", guild.room.channel()),
                json!({}),
            )
        },
        &scenes,
    )
    .await;
}

#[tokio::test]
async fn deleting_the_guild_ends_the_offer_or_the_entry_it_interrupts() {
    let scenes = [guild_scene().await, guild_scene().await];
    interrupted_in_a_guild(
        |guild| {
            guild.owner_does(
                Method::DELETE,
                format!("/guilds/{}", guild.guild_id),
                json!({}),
            )
        },
        &scenes,
    )
    .await;
}

async fn sign_out(guild: &GuildScene) {
    let scene = &guild.scene;
    let seated = scene.seat(&scene.guest).is_some();
    scene
        .done(Method::POST, "/auth/logout", &scene.guest, json!({}))
        .await;
    let deadline = Instant::now() + PATIENCE;
    while seated && scene.seat(&scene.guest).is_some() {
        assert!(
            Instant::now() < deadline,
            "the signed out session kept its seat"
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn signing_out_ends_the_offer_or_the_entry_it_interrupts() {
    let scenes = [guild_scene().await, guild_scene().await];
    interrupted_in_a_guild(sign_out, &scenes).await;
}

#[tokio::test]
async fn a_moderator_who_disconnects_a_member_ends_the_offer_in_progress() {
    let guild = guild_scene().await;
    guild
        .scene
        .offer_interrupted_by(guild.room, guild.moderate(json!({ "disconnect": true })))
        .await;
    assert_eq!(guild.scene.seat(&guild.scene.guest), None);
}

#[tokio::test]
async fn a_moderator_who_moves_a_member_ends_the_offer_in_progress_and_spares_the_next_one() {
    let guild = guild_scene().await;
    let scene = &guild.scene;
    let elsewhere = scene.voice_channel(guild.guild_id, "Ailleurs").await;
    scene
        .offer_interrupted_by(
            guild.room,
            guild.moderate(json!({ "channel_id": elsewhere })),
        )
        .await;
    assert_eq!(scene.seat(&scene.guest), Some(elsewhere));
    let peer = scene
        .enter(&scene.guest, Room::Guild(guild.guild_id, elsewhere))
        .await;
    assert!(scene.stays_in_the_relay(&scene.guest, &peer).await);
}

#[tokio::test]
async fn being_removed_from_a_group_ends_the_offer_or_the_entry_it_interrupts() {
    for entering in [false, true] {
        let scene = Scene::open().await;
        let carol = authenticate(&scene.client, &scene.http, "register", "carol_third").await;
        let group = scene.dm(&[&scene.guest, &carol]).await;
        let removal = async {
            scene
                .done(
                    Method::DELETE,
                    &format!("/dms/{group}/recipients/{}", scene.guest.id),
                    &scene.owner,
                    json!({}),
                )
                .await;
        };
        if entering {
            scene.entry_interrupted_by(Room::Dm(group), removal).await;
        } else {
            scene.enter(&scene.owner, Room::Dm(group)).await;
            scene.offer_interrupted_by(Room::Dm(group), removal).await;
            assert!(scene.relayed(&scene.owner).await.is_some());
        }
    }
}

#[tokio::test]
async fn being_blocked_ends_the_offer_or_the_entry_it_interrupts() {
    for entering in [false, true] {
        let scene = Scene::open().await;
        let direct = scene.dm(&[&scene.guest]).await;
        let block = async {
            scene
                .done(
                    Method::PUT,
                    &format!("/friends/{}/block", scene.guest.id),
                    &scene.owner,
                    json!({}),
                )
                .await;
        };
        if entering {
            scene.entry_interrupted_by(Room::Dm(direct), block).await;
        } else {
            scene.enter(&scene.owner, Room::Dm(direct)).await;
            scene.offer_interrupted_by(Room::Dm(direct), block).await;
            assert!(scene.leaves_the_relay(&scene.owner).await);
        }
    }
}

#[tokio::test]
async fn a_revoked_device_keeps_no_session_when_another_device_took_its_seat() {
    let guild = guild_scene().await;
    let scene = &guild.scene;
    let token = scene.ticket(&scene.guest, guild.room).await;
    let offer = Peer::of(&scene.guest).offer(Some(&token), &[]);
    let phone = scene.another_device("bob_guest").await;
    let (status, answer, ()) = scene
        .while_the_answer_is_held(&scene.guest, offer, async {
            scene.ticket(&phone, guild.room).await;
            scene
                .done(Method::POST, "/auth/logout", &scene.guest, json!({}))
                .await;
        })
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{answer}");
    assert!(scene.leaves_the_relay(&scene.guest).await);
    assert_eq!(scene.seat(&phone), Some(guild.room.channel()));
}

#[tokio::test]
async fn another_device_that_takes_the_seat_closes_the_session_of_the_first_one() {
    let guild = guild_scene().await;
    let scene = &guild.scene;
    let laptop = scene.enter(&scene.guest, guild.room).await;
    assert!(scene.stays_in_the_relay(&scene.guest, &laptop).await);
    let phone = scene.another_device("bob_guest").await;
    let token = scene.ticket(&phone, guild.room).await;
    assert!(scene.leaves_the_relay(&scene.guest).await);
    for (path, body) in [
        (
            "/voice/sfu",
            Peer::of(&scene.guest).offer(Some(&token), &[]),
        ),
        ("/voice/token", json!({})),
    ] {
        let (status, refused) = scene.call(Method::POST, path, &scene.guest, body).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {refused}");
    }
    let mut peer = Peer::of(&phone);
    let offer = peer.offer(Some(&token), &[]);
    let answer = scene.done(Method::POST, "/voice/sfu", &phone, offer).await;
    peer.accept(&answer);
    assert!(scene.stays_in_the_relay(&phone, &peer).await);
}

#[tokio::test]
async fn a_refused_entry_never_frees_the_seat_taken_since() {
    let guild = guild_scene().await;
    let scene = &guild.scene;
    let phone = scene.another_device("bob_guest").await;
    let seat = || scene.state.voice.get(scene.guest.id);
    scene.ticket(&scene.guest, guild.room).await;
    let refused = seat().expect("the first seat");
    scene.ticket(&phone, guild.room).await;
    let taken = seat().expect("the seat taken since");
    assert!(!voice_state::vacate(&scene.state, scene.guest.id, &refused));
    assert_eq!(seat().and_then(|seat| seat.session), taken.session);
    assert!(voice_state::vacate(&scene.state, scene.guest.id, &taken));
    assert!(seat().is_none());
}

#[tokio::test]
async fn a_late_answer_never_cuts_the_session_opened_since() {
    for scenario in ["comes back", "moves", "second device"] {
        let guild = guild_scene().await;
        let scene = &guild.scene;
        let elsewhere = scene.voice_channel(guild.guild_id, "Ailleurs").await;
        let phone = scene.another_device("bob_guest").await;
        let (account, room) = match scenario {
            "moves" => (&scene.guest, Room::Guild(guild.guild_id, elsewhere)),
            "second device" => (&phone, guild.room),
            _ => (&scene.guest, guild.room),
        };
        let token = scene.ticket(&scene.guest, guild.room).await;
        let first = Peer::of(&scene.guest).offer(Some(&token), &[]);
        let mut peer = Peer::of(account);
        let mut sent = None;
        scene
            .while_the_answer_is_held(&scene.guest, first, async {
                if scenario == "comes back" {
                    scene
                        .done(Method::POST, "/voice/leave", &scene.guest, json!({}))
                        .await;
                }
                let token = scene.ticket(account, room).await;
                let second = peer.offer(Some(&token), &[]);
                let request = scene
                    .client
                    .post(format!("{}/api/v1/voice/sfu", scene.http))
                    .bearer_auth(&account.token)
                    .json(&second);
                sent = Some(tokio::spawn(request.send()));
                tokio::time::sleep(Duration::from_millis(200)).await;
            })
            .await;
        let sending = sent.expect("the second offer is on its way");
        let response = sending.await.expect("offer task").expect("second offer");
        assert_eq!(response.status(), StatusCode::OK, "{scenario}");
        let answer: Value = response.json().await.expect("second answer");
        peer.accept(&answer);
        assert!(scene.stays_in_the_relay(account, &peer).await, "{scenario}");
        assert_eq!(scene.seat(account), Some(room.channel()), "{scenario}");
    }
}

#[tokio::test]
async fn a_room_that_fell_back_to_peers_still_closes_the_sessions_of_those_who_leave() {
    let guild = guild_scene().await;
    let scene = &guild.scene;
    let token = scene.ticket(&scene.guest, guild.room).await;
    let mut peer = Peer::of(&scene.guest);
    let offer = peer.offer(Some(&token), &[]);
    let (status, answer, fell_back) = scene
        .while_the_answer_is_held(&scene.guest, offer, async {
            let seat = scene.state.voice.get(scene.guest.id).expect("guest seat");
            voice_state::fall_back_to_peers(&scene.state, &seat)
        })
        .await;
    assert!(fell_back);
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(scene.relayed(&scene.guest).await.is_some());
    scene
        .done(Method::POST, "/voice/leave", &scene.guest, json!({}))
        .await;
    assert!(scene.leaves_the_relay(&scene.guest).await);
}

#[derive(Clone, Copy, Debug)]
enum Departure {
    Leaves,
    GoesElsewhere,
    IsRemovedFromTheGroup,
    LosesItsSession,
}

#[tokio::test]
async fn a_departure_the_relay_hears_of_before_the_offer_leaves_no_session() {
    let mut kept = Vec::new();
    for departure in [
        Departure::Leaves,
        Departure::GoesElsewhere,
        Departure::IsRemovedFromTheGroup,
        Departure::LosesItsSession,
    ] {
        let guild = guild_scene().await;
        let scene = &guild.scene;
        let carol = authenticate(&scene.client, &scene.http, "register", "carol_third").await;
        let dm_id = scene.dm(&[&scene.guest, &carol]).await;
        scene.enter(&scene.owner, Room::Dm(dm_id)).await;
        let token = scene.ticket(&scene.guest, Room::Dm(dm_id)).await;
        let request: SfuOfferRequest =
            serde_json::from_value(Peer::of(&scene.guest).offer(Some(&token), &[]))
                .expect("offer body");
        let session_id = scene
            .state
            .voice
            .get(scene.guest.id)
            .and_then(|seat| seat.session)
            .expect("the session that holds the seat");
        let mut locked = scene.state.db.pool.acquire().await.expect("connection");
        for statement in [
            "BEGIN IMMEDIATE",
            "UPDATE dm_recipients SET user_id = user_id WHERE dm_id = -1",
        ] {
            sqlx::query(statement)
                .execute(&mut *locked)
                .await
                .expect("the recipients are locked");
        }
        let mut offer = std::pin::pin!(sfu_offer(
            State(scene.state.clone()),
            AuthUser {
                id: scene.guest.id,
                session_id,
                sudo_until: None,
            },
            Json(request),
        ));
        assert!(poll!(&mut offer).is_pending(), "{departure:?}");
        let read_elsewhere = matches!(departure, Departure::GoesElsewhere);
        let release = async |locked: &mut sqlx::SqliteConnection| {
            sqlx::query("COMMIT")
                .execute(locked)
                .await
                .expect("the recipients are free");
        };
        if read_elsewhere {
            release(&mut locked).await;
        }
        match departure {
            Departure::Leaves => {
                scene
                    .done(Method::POST, "/voice/leave", &scene.guest, json!({}))
                    .await;
            }
            Departure::GoesElsewhere => {
                scene.ticket(&scene.guest, guild.room).await;
            }
            Departure::IsRemovedFromTheGroup => calls::resync(
                &scene.state,
                dm_id,
                &[scene.owner.id, carol.id],
                Some(scene.guest.id),
            ),
            Departure::LosesItsSession => {
                voice_state::leave(&scene.state, scene.guest.id);
            }
        }
        assert_ne!(scene.seat(&scene.guest), Some(dm_id), "{departure:?}");
        if !read_elsewhere {
            release(&mut locked).await;
        }
        let refused = offer.await.err();
        assert!(
            matches!(&refused, Some(AppError::BadRequest(reason)) if reason.contains("before the SFU answered")),
            "{departure:?}: {refused:?}"
        );
        if !scene.leaves_the_relay(&scene.guest).await {
            kept.push(departure);
        }
    }
    assert!(kept.is_empty(), "still in the relay after {kept:?}");
}

#[tokio::test]
async fn a_member_moved_while_losing_connect_keeps_no_seat_in_the_destination() {
    let guild = guild_scene().await;
    let scene = &guild.scene;
    let elsewhere = scene.voice_channel(guild.guild_id, "Ailleurs").await;
    scene.enter(&scene.guest, guild.room).await;
    let mut locked = scene.state.db.pool.acquire().await.expect("connection");
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut *locked)
        .await
        .expect("the writers wait");
    let mut moving = std::pin::pin!(moderate(
        State(scene.state.clone()),
        Caller {
            id: scene.owner.id,
            application_id: None,
        },
        Path((guild.guild_id.as_u64(), scene.guest.id.as_u64())),
        Json(
            serde_json::from_value(json!({ "server_mute": false, "channel_id": elsewhere }))
                .expect("moderation body")
        ),
    ));
    let checked = Instant::now() + Duration::from_secs(1);
    while Instant::now() < checked {
        assert!(poll!(&mut moving).is_pending(), "the writers wait");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    sqlx::query(
        "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
         VALUES (?, ?, 'member', 0, ?)",
    )
    .bind(elsewhere.as_u64() as i64)
    .bind(scene.guest.id.as_u64() as i64)
    .bind(Permissions::CONNECT.bits() as i64)
    .execute(&mut *locked)
    .await
    .expect("the destination is closed to the guest");
    sqlx::query("COMMIT")
        .execute(&mut *locked)
        .await
        .expect("the writers resume");
    let marked = voice_round::mark(&scene.state, Mark::Guild(guild.guild_id));
    voice_round::after(&scene.state, marked).await;
    assert_eq!(scene.seat(&scene.guest), Some(guild.room.channel()));
    let held = scene.state.voice.get(scene.guest.id).expect("a seat");
    let answered = moving.await.map(|Json(described)| described);
    assert!(matches!(answered, Err(AppError::Forbidden)), "{answered:?}");
    let kept = scene.state.voice.get(scene.guest.id).expect("a seat");
    assert_eq!(
        (kept.occupation, kept.channel_id),
        (held.occupation, guild.room.channel())
    );
    assert!(!scene.leaves_the_relay(&scene.guest).await);
}

#[tokio::test]
async fn a_bot_removed_while_it_enters_keeps_no_seat() {
    let guild = guild_scene().await;
    let scene = &guild.scene;
    let created = scene
        .done(
            Method::POST,
            "/applications",
            &scene.owner,
            json!({ "name": "Orgue", "description": "Robot musical" }),
        )
        .await;
    let bot_id = created["application"]["bot"]["id"]
        .snowflake()
        .expect("bot user id");
    let application_id = created["application"]["id"]
        .snowflake()
        .expect("application id");
    let speaking = Permissions::VIEW_CHANNEL | Permissions::CONNECT | Permissions::SPEAK;
    scene
        .done(
            Method::POST,
            &format!("/applications/{application_id}/install"),
            &scene.owner,
            json!({ "guild_id": guild.guild_id, "permissions": speaking.bits() }),
        )
        .await;
    let seated = || scene.state.voice.get(bot_id).is_some();
    let entry = || bot_voice::update(&scene.state, bot_id, Some(guild.room.target()));
    entry().await;
    assert!(seated(), "an allowed bot enters");
    voice_state::leave(&scene.state, bot_id);
    tokio::time::sleep(Duration::from_millis(5_500)).await;
    scene.control.held.send_replace(true);
    tokio::join!(entry(), async {
        scene.held_by_the_relay().await;
        guild
            .owner_does(
                Method::DELETE,
                format!("/guilds/{}/members/{bot_id}", guild.guild_id),
                json!({}),
            )
            .await;
        scene.control.held.send_replace(false);
    });
    assert!(!seated(), "a removed bot does not");
}

#[tokio::test]
async fn a_member_removed_from_a_group_hears_nothing_more_of_its_call() {
    let scene = Scene::open().await;
    let carol = authenticate(&scene.client, &scene.http, "register", "carol_third").await;
    let group = scene.dm(&[&scene.guest, &carol]).await;
    scene.enter(&scene.owner, Room::Dm(group)).await;
    let listed = || {
        scene
            .state
            .voice
            .recipients(group)
            .contains(&scene.guest.id)
    };
    assert!(listed());
    tokio::time::sleep(Duration::from_millis(5_500)).await;
    scene.control.held.send_replace(true);
    let ((status, joined), ()) = tokio::join!(scene.join(&carol, Room::Dm(group)), async {
        scene.held_by_the_relay().await;
        let path = format!("/dms/{group}/recipients/{}", scene.guest.id);
        scene
            .done(Method::DELETE, &path, &scene.owner, json!({}))
            .await;
        assert!(!listed());
        scene.control.held.send_replace(false);
    });
    assert_eq!(status, StatusCode::OK, "{joined}");
    assert!(!listed(), "an entry that began earlier brings nobody back");
}

impl Scene {
    async fn entry_cut_once_seated(&self, room: Room, meanwhile: impl Future<Output = ()>) {
        let account = &self.guest;
        let address = self.http.trim_start_matches("http://");
        let body = room.target().to_string();
        let request = format!(
            "POST /api/v1/voice/join HTTP/1.1\r\nhost: {address}\r\n\
             authorization: Bearer {}\r\ncontent-type: application/json\r\n\
             content-length: {}\r\n\r\n{body}",
            account.token,
            body.len()
        );
        let mut wire = TcpStream::connect(address).await.expect("connection");
        self.control.held.send_replace(true);
        wire.write_all(request.as_bytes()).await.expect("request");
        self.held_by_the_relay().await;
        meanwhile.await;
        let pool = &self.state.db.pool;
        let mut kept = Vec::new();
        for _ in 0..pool.options().get_max_connections() {
            kept.push(pool.acquire().await.expect("a database connection"));
        }
        self.control.held.send_replace(false);
        tokio::time::sleep(Duration::from_millis(300)).await;
        let mut following = Box::pin(pool.acquire());
        assert!(poll!(&mut following).is_pending());
        kept.pop();
        let last = following.await.expect("the connection given back");
        let deadline = Instant::now() + PATIENCE;
        while self.seat(account) != Some(room.channel()) {
            assert!(Instant::now() < deadline, "the entry took no seat");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        drop(wire);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(self.seat(account), Some(room.channel()));
        drop(last);
    }

    async fn entry_cut_while_read(&self, room: Room, meanwhile: impl Future<Output = ()>) {
        let account = &self.guest;
        let address = self.http.trim_start_matches("http://");
        let body = room.target().to_string();
        let request = format!(
            "POST /api/v1/voice/join HTTP/1.1\r\nhost: {address}\r\n\
             authorization: Bearer {}\r\ncontent-type: application/json\r\n\
             content-length: {}\r\n\r\n{body}",
            account.token,
            body.len()
        );
        let mut events = self.state.events.subscribe();
        let mut wire = TcpStream::connect(address).await.expect("connection");
        self.control.held.send_replace(true);
        wire.write_all(request.as_bytes()).await.expect("request");
        self.held_by_the_relay().await;
        meanwhile.await;
        let pool = &self.state.db.rights;
        let mut kept = Vec::new();
        for _ in 0..pool.options().get_max_connections() {
            kept.push(pool.acquire().await.expect("a database connection"));
        }
        self.control.held.send_replace(false);
        let waiting = || self.state.voice.expected(room.channel());
        let deadline = Instant::now() + PATIENCE;
        while !waiting() {
            assert!(Instant::now() < deadline, "the entry asked for no seat");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(self.seat(account), None, "a seat before its rights");
        drop(wire);
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(waiting(), "the entry stopped with its request");
        drop(kept);
        let deadline = Instant::now() + LINGER;
        while waiting() {
            assert!(Instant::now() < deadline, "the entry never ended");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        assert_eq!(self.seat(account), None);
        while let Ok(event) = events.try_recv() {
            let frame = serde_json::to_value(&event.frame).expect("a frame");
            assert_ne!(frame["t"], "VOICE_STATE_UPDATE", "{frame}");
        }
    }
}

#[tokio::test]
async fn an_entry_whose_request_is_cut_still_ends_with_the_right_lost_meanwhile() {
    let guild = guild_scene().await;
    guild
        .scene
        .entry_cut_while_read(guild.room, guild.deny(Permissions::CONNECT))
        .await;
    let scene = Scene::open().await;
    let direct = scene.dm(&[&scene.guest]).await;
    let block = async {
        scene
            .done(
                Method::PUT,
                &format!("/friends/{}/block", scene.guest.id),
                &scene.owner,
                json!({}),
            )
            .await;
    };
    scene.entry_cut_while_read(Room::Dm(direct), block).await;
}

#[tokio::test]
async fn an_entry_whose_request_is_cut_is_still_announced_to_the_room() {
    let guild = guild_scene().await;
    let scene = &guild.scene;
    let mut events = scene.state.events.subscribe();
    scene.entry_cut_once_seated(guild.room, async {}).await;
    let announced = tokio::time::timeout(LINGER, async {
        loop {
            let event = events.recv().await.expect("the event bus");
            let frame = serde_json::to_value(&event.frame).expect("a frame");
            if frame["t"] == "VOICE_STATE_UPDATE"
                && frame["d"]["user_id"].snowflake() == Some(scene.guest.id)
            {
                return frame["d"]["channel_id"].snowflake();
            }
        }
    })
    .await
    .expect("the entry is announced");
    assert_eq!(announced, Some(guild.room.channel()));
}
