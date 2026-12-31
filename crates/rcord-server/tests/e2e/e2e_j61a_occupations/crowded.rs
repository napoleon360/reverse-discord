use super::*;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::voice_rights::{Pace, STATEMENTS};
use rcord_proto::ids::UserId;
use rcord_proto::rest::Guild;
use rcord_proto::social::RoleSpec;
use rcord_proto::voice::{VoiceJoinRequest, VoiceTarget};
use rcord_server::api;
use rcord_server::auth::{AuthUser, Caller};
use rcord_server::gateway::{presence, voice_rights};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;
use tokio::task::JoinHandle;

pub(super) const WITHDRAWN: u64 = 40;
const IDLE_ACCOUNTS: u64 = 12;
const CONNECTIONS_EACH: usize = 16;
const EVERY_SECOND: Duration = Duration::from_secs(1);
const BETWEEN_ROUNDS: Duration = Duration::from_millis(25);
const SPARE: Duration = Duration::from_millis(50);
const ROUNDS_TO_WITHDRAW: u32 = 3;
const FAR: Duration = Duration::from_secs(60);
const BETWEEN_CONNECTIONS: Duration = Duration::from_millis(20);
const WITNESS: u64 = 9_999;
const OPENERS: usize = 8;
const DOOR_CYCLE: Duration = Duration::from_millis(3_100);

#[derive(Clone, Copy)]
struct Reading {
    began: Instant,
    last: Instant,
    statements: usize,
}

pub(super) struct Clock {
    each: AtomicU64,
    readings: Mutex<Vec<Reading>>,
}

impl Clock {
    pub(super) fn slow(&self, each: Duration) {
        let each = u64::try_from(each.as_millis()).expect("a short delay");
        self.each.store(each, Ordering::Release);
    }

    fn readings(&self) -> std::sync::MutexGuard<'_, Vec<Reading>> {
        self.readings.lock().expect("the clock")
    }

    fn pace(self: &Arc<Self>) -> Pace {
        let clock = self.clone();
        Arc::new(move |statement| {
            let clock = clock.clone();
            if statement == 0 {
                let began = Instant::now();
                clock.readings().push(Reading {
                    began,
                    last: began,
                    statements: 0,
                });
            }
            Box::pin(async move {
                let each = clock.each.load(Ordering::Acquire);
                if each > 0 {
                    tokio::time::sleep(Duration::from_millis(each)).await;
                }
                if let Some(reading) = clock.readings().last_mut() {
                    reading.last = Instant::now();
                    reading.statements += 1;
                }
                Ok(())
            })
        })
    }

    fn between(&self, start: Instant, end: Instant) -> usize {
        let readings = self.readings();
        let counted = |one: &&Reading| one.last >= start && one.began <= end;
        readings.iter().filter(counted).count()
    }

    pub(super) fn longest_since(&self, start: Instant) -> Duration {
        let readings = self.readings();
        let recent = readings.iter().filter(|one| one.last >= start);
        let longest = recent.map(|one| one.last - one.began).max();
        longest.unwrap_or_default()
    }
}

pub(super) struct Crowded {
    pub(super) scene: Scene,
    pub(super) clock: Arc<Clock>,
    pub(super) role: Snowflake,
    pub(super) crowd: Vec<Snowflake>,
    pub(super) load: Vec<JoinHandle<()>>,
    root: std::path::PathBuf,
    others: Vec<Snowflake>,
    opener: Option<Snowflake>,
}

#[derive(Debug)]
pub(super) struct Withdrawal {
    pub(super) took: Duration,
    pub(super) rounds: usize,
    pub(super) longest: Duration,
}

impl Withdrawal {
    fn bound(&self) -> Duration {
        self.longest * ROUNDS_TO_WITHDRAW + SPARE
    }

    pub(super) fn is_bounded(&self, name: &str) {
        println!(
            "{name}: withdrawn in {:?} and {} rounds, longest round {:?}, bound {:?}",
            self.took,
            self.rounds,
            self.longest,
            self.bound()
        );
        assert!(self.took <= self.bound(), "{name}: {self:?}");
        assert!(
            self.rounds <= ROUNDS_TO_WITHDRAW as usize,
            "{name}: {self:?}"
        );
    }
}

impl Crowded {
    pub(super) async fn open(name: &str) -> Self {
        Self::patient(name, None).await
    }

    pub(super) async fn patient(name: &str, patience: Option<Duration>) -> Self {
        let root = std::env::temp_dir().join(format!("rcord-j61a-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("scratch directory");
        let file = root.join("rcord.db").to_string_lossy().replace('\\', "/");
        let relay = relay_on("127.0.0.1:0").await;
        let wire = wire_to(relay.control).await;
        let mut config = config_for(None);
        config.database_url = format!("sqlite://{file}?mode=rwc");
        config.max_ws_connections = 200;
        let scene = Scene::serving(relay, wire, config, patience).await;
        let given = scene.voice_given_by_a_role().await;
        let role = given.rsplit('/').next().and_then(Snowflake::parse_decimal);
        let clock = Arc::new(Clock {
            each: AtomicU64::new(0),
            readings: Mutex::default(),
        });
        scene.state.rights.rounds.keep_pace(Some(clock.pace()));
        let mut crowded = Self {
            scene,
            clock,
            role: role.expect("a role"),
            crowd: Vec::new(),
            load: Vec::new(),
            root,
            others: Vec::new(),
            opener: None,
        };
        crowded.guest_seated(WITNESS).await;
        crowded
    }

    async fn guest(&mut self, number: u64) -> Snowflake {
        let id = self.somebody(number).await;
        self.lets_in(id).await;
        id
    }

    async fn lets_in(&self, id: Snowflake) {
        let (scene, room) = (&self.scene, self.scene.room);
        guilds::add_member(&scene.state.db.pool, room.guild_id, id)
            .await
            .expect("a member");
        let nothing = Permissions::empty();
        scene
            .set_quietly(room, id, Permissions::CONNECT, nothing)
            .await;
    }

    async fn guest_seated(&mut self, number: u64) -> Snowflake {
        let id = self.guest(number).await;
        self.scene.takes_a_seat(self.scene.room, id).await;
        id
    }

    pub(super) fn file(&self) -> std::path::PathBuf {
        self.root.join("rcord.db")
    }

    pub(super) async fn seats(&mut self, count: u64) {
        let (scene, room) = (&self.scene, self.scene.room);
        for number in 0..count {
            let id = scene.somebody(number).await;
            let pool = &scene.state.db.pool;
            guilds::add_member(pool, room.guild_id, id)
                .await
                .expect("a member");
            assert!(roles::assign(pool, room.guild_id, id, self.role)
                .await
                .expect("a role"));
            scene.takes_a_seat(room, id).await;
            self.crowd.push(id);
        }
    }

    pub(super) async fn somebody(&mut self, number: u64) -> Snowflake {
        let id = self.scene.somebody(number).await;
        self.others.push(id);
        id
    }

    pub(super) async fn guild_of(&self, owner: Snowflake) -> Room {
        let state = &self.scene.state;
        let (guild_id, channel_id) = (state.next_id().await, state.next_id().await);
        let created = Guild {
            id: guild_id,
            name: "Petit serveur".into(),
            owner_id: owner,
            icon_url: None,
            banner_url: None,
            summaries_enabled: false,
            summaries_adult_rooms: false,
        };
        guilds::create(&state.db.pool, &created, &[])
            .await
            .expect("a server");
        sqlx::query(
            "INSERT INTO channels (id, guild_id, name, kind, position) VALUES (?, ?, 'v', 'voice', 0)",
        )
        .bind(channel_id.as_u64() as i64)
        .bind(guild_id.as_u64() as i64)
        .execute(&state.db.pool)
        .await
        .expect("a voice channel");
        Room {
            guild_id,
            channel_id,
        }
    }

    pub(super) async fn idle_connections(&mut self) -> Vec<Gateway> {
        let mut gateways = Vec::new();
        for number in 0..IDLE_ACCOUNTS {
            let number = 1_000 + number;
            let account = Account {
                id: self.somebody(number).await,
                token: format!("place_{number}"),
            };
            for _ in 0..CONNECTIONS_EACH {
                gateways.push(self.scene.api.gateway(&account).await);
                tokio::time::sleep(BETWEEN_CONNECTIONS).await;
            }
        }
        assert!(self.scene.state.voice.lines() >= gateways.len());
        gateways
    }

    pub(super) async fn busy_guilds(&mut self, from: u64, count: u64) -> Arc<AtomicUsize> {
        let renamed = Arc::new(AtomicUsize::new(0));
        for number in from..from + count {
            let owner = self.somebody(2_000 + number).await;
            let room = self.guild_of(owner).await;
            self.scene.takes_a_seat(room, owner).await;
            let role = self.scene.state.next_id().await;
            sqlx::query(
                "INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (?, ?, 'r', 0, 1)",
            )
            .bind(role.as_u64() as i64)
            .bind(room.guild_id.as_u64() as i64)
            .execute(&self.scene.state.db.pool)
            .await
            .expect("a role");
            self.renames(room.guild_id, role, owner, None, &renamed);
        }
        renamed
    }

    fn renames(
        &mut self,
        guild_id: Snowflake,
        role: Snowflake,
        id: UserId,
        application_id: Option<Snowflake>,
        renamed: &Arc<AtomicUsize>,
    ) {
        let (state, renamed) = (self.scene.state.clone(), renamed.clone());
        self.load.push(tokio::spawn(async move {
            let mut tick = tokio::time::interval(EVERY_SECOND);
            for turn in 0u64.. {
                tick.tick().await;
                let spec = RoleSpec {
                    name: Some(format!("nom {turn}")),
                    ..RoleSpec::default()
                };
                let path = Path((guild_id.as_u64(), role.as_u64()));
                let caller = Caller { id, application_id };
                let renaming = api::roles::update(State(state.clone()), caller, path, Json(spec));
                assert!(renaming.await.is_ok(), "a role renamed within the quota");
                renamed.fetch_add(1, Ordering::Relaxed);
            }
        }));
    }

    pub(super) async fn busy_robot(&mut self, renamed: &Arc<AtomicUsize>) {
        let bot = self.scene.bot().await;
        let guild_id = self.scene.room.guild_id;
        let everything = Permissions::ADMINISTRATOR.bits() as i64;
        let pool = &self.scene.state.db.pool;
        sqlx::query(
            "UPDATE roles SET permissions = ?, position = 50 WHERE id IN
             (SELECT role_id FROM member_roles WHERE guild_id = ? AND user_id = ?)",
        )
        .bind(everything)
        .bind(guild_id.as_u64() as i64)
        .bind(bot.account.id.as_u64() as i64)
        .execute(pool)
        .await
        .expect("a robot that manages the roles");
        presence::connect(
            bot.account.id,
            bot.account.id,
            rcord_proto::gateway::PresenceStatus::Online,
            None,
        );
        self.others.push(bot.account.id);
        bot_voice::update(
            &self.scene.state,
            bot.account.id,
            Some(self.scene.room.target()),
        )
        .await;
        assert!(self.scene.occupation_of(&bot.account).is_some());
        let application = Some(bot.application_id);
        self.renames(guild_id, self.role, bot.account.id, application, renamed);
    }

    pub(super) async fn comings_and_goings(&mut self, count: u64) -> Arc<Doors> {
        let doors = Arc::new(Doors::default());
        for number in 0..count {
            let id = self.guest(3_000 + number).await;
            let room = self.scene.room;
            let (state, doors) = (self.scene.state.clone(), doors.clone());
            self.load.push(tokio::spawn(async move {
                loop {
                    let started = Instant::now();
                    let entered = doors.enters(&state, id, room).await;
                    entered.expect("an entry within the quota");
                    tokio::time::sleep(DOOR_CYCLE.saturating_sub(started.elapsed())).await;
                    voice_state::leave(&state, id);
                }
            }));
        }
        doors
    }

    pub(super) async fn links_in_a_loop(&mut self, openers: usize) -> Arc<AtomicUsize> {
        let id = match self.opener {
            Some(id) => id,
            None => self.guest_seated(4_000).await,
        };
        self.opener = Some(id);
        let opened = Arc::new(AtomicUsize::new(0));
        for _ in 0..openers {
            let http = self.scene.api.http.clone();
            let opened = opened.clone();
            self.load.push(tokio::spawn(async move {
                let client = Client::new();
                let api = Api { client, http };
                let account = Account {
                    id,
                    token: "place_4000".into(),
                };
                loop {
                    match api.try_link(&account).await {
                        Some(mut link) => {
                            let _ = link.next(PATIENCE).await;
                            opened.fetch_add(1, Ordering::Relaxed);
                        }
                        None => tokio::time::sleep(BETWEEN_ROUNDS).await,
                    }
                }
            }));
        }
        opened
    }

    pub(super) async fn overwrite(&self, allow: Permissions) -> StatusCode {
        let path = format!(
            "/channels/{}/overwrites/{}",
            self.scene.room.channel_id, self.role
        );
        let body = json!({ "target_kind": "role", "allow": allow.bits(), "deny": 0 });
        let answer = self.scene.send(Method::PUT, &path, &self.scene.owner, body);
        let (status, body) = answer.await.expect("an answer");
        assert_eq!(status, StatusCode::OK, "{body}");
        status
    }

    async fn is_written(&self) -> Instant {
        let written = within(FAR, async || {
            let allowed: Option<i64> = sqlx::query_scalar(
                "SELECT allow_bits FROM channel_overwrites WHERE channel_id = ? AND target_id = ?",
            )
            .bind(self.scene.room.channel_id.as_u64() as i64)
            .bind(self.role.as_u64() as i64)
            .fetch_optional(&self.scene.state.db.pool)
            .await
            .expect("the exception");
            allowed.unwrap_or_default() == 0
        });
        assert!(written.await, "the right is withdrawn");
        Instant::now()
    }

    pub(super) async fn withdraws(&self) -> Withdrawal {
        let started = Instant::now();
        let out = async {
            let out = within(FAR, async || self.seated() == 0).await;
            assert!(out, "{} still seated", self.seated());
            Instant::now()
        };
        let (status, written, left) =
            tokio::join!(self.overwrite(Permissions::empty()), self.is_written(), out);
        assert_eq!(status, StatusCode::OK);
        Withdrawal {
            took: left.saturating_duration_since(written),
            rounds: self.clock.between(written, left),
            longest: self.clock.longest_since(started),
        }
    }

    pub(super) fn seated(&self) -> usize {
        let voice = &self.scene.state.voice;
        let seated = self.crowd.iter().filter(|id| voice.get(**id).is_some());
        seated.count()
    }

    pub(super) async fn gives_back(&self) {
        let pace = Duration::from_millis(self.clock.each.load(Ordering::Acquire));
        self.clock.slow(Duration::ZERO);
        assert_eq!(self.overwrite(Permissions::CONNECT).await, StatusCode::OK);
        for id in &self.crowd {
            self.scene.takes_a_seat(self.scene.room, *id).await;
        }
        self.clock.slow(pace);
    }

    pub(super) async fn close(mut self) {
        for task in self.load.drain(..) {
            task.abort();
            let ended = task.await;
            assert!(
                ended.is_err_and(|error| error.is_cancelled()),
                "the load failed"
            );
        }
        for id in self.crowd.iter().chain(&self.others) {
            presence::disconnect(*id, *id);
        }
        self.clock.slow(Duration::ZERO);
        self.scene.state.db.rights.close().await;
        self.scene.state.db.pool.close().await;
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[derive(Default)]
pub(super) struct Doors {
    waits: Mutex<Vec<Duration>>,
}

impl Doors {
    async fn enters(
        &self,
        state: &AppState,
        id: UserId,
        room: Room,
    ) -> Result<(), rcord_server::error::AppError> {
        let user = AuthUser {
            id,
            session_id: id,
            sudo_until: None,
        };
        let asked: VoiceJoinRequest =
            serde_json::from_value(room.target()).expect("a request to enter");
        let started = Instant::now();
        let Json(joined) = api::voice::join(State(state.clone()), user, Json(asked)).await?;
        assert_eq!(joined.channel_id, room.channel_id);
        self.waits
            .lock()
            .expect("the waits")
            .push(started.elapsed());
        Ok(())
    }

    fn worst(&self) -> (usize, Duration) {
        let waits = self.waits.lock().expect("the waits");
        (waits.len(), waits.iter().max().copied().unwrap_or_default())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn forty_rights_are_withdrawn_as_fast_with_a_hundred_and_ninety_two_idle_connections() {
    let mut crowded = Crowded::open("idle").await;
    crowded.seats(WITHDRAWN).await;
    let mut alone = Vec::new();
    for each in [100, 300] {
        crowded.clock.slow(Duration::from_millis(each));
        let withdrawal = crowded.withdraws().await;
        withdrawal.is_bounded(&format!("{each} ms a request, alone"));
        alone.push(withdrawal);
        crowded.gives_back().await;
    }
    crowded.clock.slow(Duration::ZERO);
    let gateways = crowded.idle_connections().await;
    for (each, alone) in [100, 300].into_iter().zip(alone) {
        crowded.clock.slow(Duration::from_millis(each));
        voice_round::sweep(&crowded.scene.state);
        let withdrawal = crowded.withdraws().await;
        withdrawal.is_bounded(&format!("{each} ms a request, 192 connections"));
        assert!(
            withdrawal.longest < alone.longest * 2,
            "{withdrawal:?}, {alone:?}"
        );
        crowded.gives_back().await;
    }
    drop(gateways);
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn forty_rights_are_withdrawn_as_fast_while_twenty_then_sixty_servers_keep_changing() {
    let mut crowded = Crowded::open("changing").await;
    crowded.seats(WITHDRAWN).await;
    for (from, to) in [(0, 20), (20, 60)] {
        crowded.clock.slow(Duration::ZERO);
        let renamed = crowded.busy_guilds(from, to - from).await;
        if from == 0 {
            crowded.busy_robot(&renamed).await;
        }
        for each in [16, 100] {
            crowded.clock.slow(Duration::from_millis(each));
            tokio::time::sleep(EVERY_SECOND).await;
            let withdrawal = crowded.withdraws().await;
            withdrawal.is_bounded(&format!("{each} ms a request, {to} busy servers"));
            crowded.gives_back().await;
        }
        assert!(renamed.load(Ordering::Relaxed) > 20);
    }
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everything_at_once_delays_no_withdrawal_and_a_route_that_revokes_waits_for_no_round() {
    let mut crowded = Crowded::open("everything").await;
    crowded.seats(WITHDRAWN).await;
    let mut phones = Vec::new();
    for revocation in ["session", "kick", "disconnection"] {
        let phone = crowded.scene.phone().await;
        let gateway = crowded.scene.api.gateway(&phone).await;
        crowded.lets_in(phone.id).await;
        crowded.scene.api.join(&phone, crowded.scene.room).await;
        let device = crowded.scene.device(&phone);
        voice_state::leave(&crowded.scene.state, phone.id);
        phones.push((revocation, phone, device, gateway));
    }
    let gateways = crowded.idle_connections().await;
    let renamed = crowded.busy_guilds(0, 60).await;
    crowded.busy_robot(&renamed).await;
    let doors = crowded.comings_and_goings(12).await;
    let opened = crowded.links_in_a_loop(OPENERS).await;
    for each in [16, 100] {
        crowded.clock.slow(Duration::from_millis(each));
        tokio::time::sleep(EVERY_SECOND).await;
        let withdrawal = crowded.withdraws().await;
        withdrawal.is_bounded(&format!("{each} ms a request, everything at once"));
        crowded.gives_back().await;
    }
    let scene = &crowded.scene;
    let whole_round = Duration::from_secs(1);
    let mut slowest = Duration::ZERO;
    for (revocation, phone, device, mut gateway) in phones {
        crowded.clock.slow(Duration::ZERO);
        crowded.lets_in(phone.id).await;
        let target = VoiceTarget::Guild {
            guild_id: scene.room.guild_id,
            channel_id: scene.room.channel_id,
        };
        let seat = (Some(device), false);
        let entry = voice_rights::enter(&scene.state, phone.id, target, seat, VoiceMode::P2p);
        assert!(entry.await.is_ok(), "{revocation}: a seat");
        crowded.clock.slow(whole_round / 10);
        let guild = format!("/guilds/{}", scene.room.guild_id);
        let (method, path, account, body) = match revocation {
            "session" => (
                Method::DELETE,
                format!("/auth/sessions/{device}"),
                &scene.guest,
                json!({}),
            ),
            "kick" => (
                Method::DELETE,
                format!("{guild}/members/{}", phone.id),
                &scene.owner,
                json!({}),
            ),
            _ => (
                Method::PATCH,
                format!("{guild}/voice-states/{}", phone.id),
                &scene.owner,
                json!({ "disconnect": true }),
            ),
        };
        let revokes = async {
            loop {
                let started = Instant::now();
                let answer = scene.send(method.clone(), &path, account, body.clone());
                let (status, body) = answer.await.expect("an answer");
                if status != StatusCode::TOO_MANY_REQUESTS {
                    assert!(status.is_success(), "{revocation}: {body}");
                    return started;
                }
                tokio::time::sleep(BETWEEN_ROUNDS).await;
            }
        };
        let leaves = async {
            let gone = within(FAR, async || scene.occupation_of(&phone).is_none()).await;
            assert!(gone, "{revocation}");
            let left = Instant::now();
            let closed = revocation != "session" || gateway.closes_within(FAR).await;
            assert!(closed, "{revocation}");
            (left, Instant::now())
        };
        let (started, (left, closed)) = tokio::join!(revokes, leaves);
        println!(
            "{revocation}: seat ended in {:?}, gateway closed in {:?}",
            left - started,
            closed - started
        );
        slowest = slowest.max(closed - started);
    }
    assert!(slowest < whole_round / 2, "{slowest:?}");
    println!(
        "{} roles renamed, {:?} entries and the slowest, {} links opened",
        renamed.load(Ordering::Relaxed),
        doors.worst(),
        opened.load(Ordering::Relaxed)
    );
    drop(gateways);
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_account_that_opens_links_in_a_loop_makes_nobody_wait_at_the_door() {
    let mut crowded = Crowded::open("links").await;
    crowded.seats(3).await;
    let honest = crowded.crowd.clone();
    let room = crowded.scene.room;
    let state = crowded.scene.state.clone();
    let mut openers = 0;
    for (honest, more) in honest.into_iter().zip([0, OPENERS, OPENERS * 2]) {
        crowded.clock.slow(Duration::ZERO);
        let opened = if more > 0 {
            crowded.links_in_a_loop(more).await
        } else {
            Arc::default()
        };
        openers += more;
        for each in [16, 100] {
            crowded.clock.slow(Duration::from_millis(each));
            let doors = Doors::default();
            let started = Instant::now();
            for _ in 0..4 {
                voice_state::leave(&state, honest);
                let entered = doors.enters(&state, honest, room).await;
                assert!(entered.is_ok(), "{openers} openers, {each} ms: {entered:?}");
            }
            let longest = crowded.clock.longest_since(started);
            let (_, worst) = doors.worst();
            println!(
                "{openers} openers, {each} ms a request: worst entry {worst:?}, longest round {longest:?}, {} opened",
                opened.load(Ordering::Relaxed)
            );
            assert!(worst <= longest.max(Duration::from_millis(each) * 11) * 2 + SPARE);
        }
    }
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_number_of_rounds_depends_neither_on_the_seats_nor_on_the_servers() {
    let mut rounds = Vec::new();
    for (seats, servers) in [(1, 0), (40, 0), (200, 0), (40, 1), (40, 100)] {
        let mut crowded = Crowded::open("counted").await;
        crowded.seats(seats).await;
        for number in 0..servers {
            let owner = crowded.somebody(2_000 + number).await;
            let room = crowded.guild_of(owner).await;
            crowded.scene.takes_a_seat(room, owner).await;
        }
        crowded.clock.slow(Duration::from_millis(20));
        voice_round::after(
            &crowded.scene.state,
            voice_round::sweep(&crowded.scene.state),
        )
        .await;
        let withdrawal = crowded.withdraws().await;
        withdrawal.is_bounded(&format!("{seats} seats, {servers} other servers"));
        let latest = crowded.clock.readings().last().map(|one| one.statements);
        assert_eq!(
            latest,
            Some(STATEMENTS),
            "{seats} seats, {servers} other servers"
        );
        rounds.push(withdrawal.rounds);
        crowded.close().await;
    }
    assert_eq!(rounds, [1; 5]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_honest_entry_behind_hundreds_of_questions_waits_for_its_turn_and_no_more() {
    const OF_ONE_ROUND: u64 = 300;
    let mut crowded = Crowded::open("behind").await;
    crowded.seats(1).await;
    let honest = crowded.crowd[0];
    let room = crowded.scene.room;
    let state = crowded.scene.state.clone();
    let mut strangers = Vec::new();
    for number in 0..3 * OF_ONE_ROUND {
        strangers.push(crowded.somebody(5_000 + number).await);
    }
    crowded.clock.slow(Duration::from_millis(20));
    for waiting in [OF_ONE_ROUND, 3 * OF_ONE_ROUND] {
        voice_state::leave(&state, honest);
        let before = state.rights.rounds.count();
        let count = usize::try_from(waiting).expect("a small number");
        let asked: Vec<_> = strangers[..count]
            .iter()
            .map(|id| {
                let (state, id) = (state.clone(), *id);
                tokio::spawn(async move { Doors::default().enters(&state, id, room).await.err() })
            })
            .collect();
        let queued = within(PROMPT, async || state.voice.asked() >= count).await;
        assert!(queued, "{} questions", state.voice.asked());
        let doors = Doors::default();
        doors
            .enters(&state, honest, room)
            .await
            .expect("an honest entry");
        let rounds = state.rights.rounds.count() - before;
        println!(
            "behind {waiting} questions: {:?} and {rounds} rounds",
            doors.worst().1
        );
        assert!(rounds <= waiting / OF_ONE_ROUND + 2, "{rounds}");
        for stranger in asked {
            let refusal = stranger.await.expect("an answer").expect("a refusal");
            assert!(!refusal.is_failure(), "{refusal:?}");
        }
    }
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_person_on_three_devices_at_once_stays_far_from_the_limit_of_questions() {
    const LIMIT: usize = 8;
    let scene = Scene::with_relay(true).await;
    let clock = Arc::new(Clock {
        each: AtomicU64::new(0),
        readings: Mutex::default(),
    });
    scene.state.rights.rounds.keep_pace(Some(clock.pace()));
    scene
        .set_quietly(
            scene.room,
            scene.guest.id,
            Permissions::STREAM,
            Permissions::empty(),
        )
        .await;
    let mut devices = Vec::new();
    for _ in 0..3 {
        let phone = scene.phone().await;
        let gateway = scene.api.gateway(&phone).await;
        devices.push((phone, gateway));
    }
    clock.slow(Duration::from_millis(100));
    let (state, asked) = (scene.state.clone(), Arc::new(AtomicUsize::new(0)));
    let counted = asked.clone();
    let watching = tokio::spawn(async move {
        loop {
            counted.fetch_max(state.voice.asked(), Ordering::Relaxed);
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    });
    let arrivals = devices.into_iter().map(|(phone, mut gateway)| {
        let scene = &scene;
        async move {
            let target = scene.room.target();
            let api = &scene.api;
            let (status, joined) = api.call(Method::POST, "/voice/join", &phone, target).await;
            assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "{joined}");
            let mut peer = Peer::bind(phone.id).await;
            let shown = json!({
                "guild_id": scene.room.guild_id,
                "channel_id": scene.room.channel_id,
                "self_video": true,
                "self_stream": true,
            });
            let offers = api.offer(&phone, &mut peer, joined["token"].as_str(), &[]);
            let ((status, answer), link, ()) =
                tokio::join!(offers, api.try_link(&phone), gateway.send(4, shown));
            assert_ne!(status, StatusCode::TOO_MANY_REQUESTS, "{answer}");
            drop(link);
            gateway
        }
    });
    let gateways = futures_util::future::join_all(arrivals).await;
    watching.abort();
    let most = asked.load(Ordering::Relaxed);
    println!("three devices at once: {most} questions at most, {LIMIT} allowed");
    assert!((3..LIMIT).contains(&most), "{most}");
    drop(gateways);
}
