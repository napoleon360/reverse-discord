use super::crowded::Crowded;
use super::*;
use crate::e2e_security::capture_logs;
use rcord_db::repos::voice_rights::Pace;
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::voice::VoiceTarget;
use rcord_server::gateway::{presence, voice_rights};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

const SLOW: Duration = Duration::from_millis(20);
const SPARE: Duration = Duration::from_millis(50);
const AFTER_A_STOP: Duration = Duration::from_millis(250);
const APART: Duration = Duration::from_secs(1);
const FAR: Duration = Duration::from_secs(20);
const SHORT: Duration = Duration::from_secs(3);
const MARKER: &str = "page-abimee-";
const MARKERS_IN_A_NAME: usize = 80;
const NAMES_IN_A_FULL_PAGE: usize = 4;
const HEADER_OF_A_PAGE: usize = 100;
const RESERVED: usize = 4;

struct Torn {
    page: u64,
    kept: Vec<u8>,
}

fn pages_with(file: &Path, marker: &str) -> (u64, Vec<u64>) {
    let bytes = std::fs::read(file).expect("the database");
    let size = usize::from(u16::from_be_bytes([bytes[16], bytes[17]]));
    let full = MARKERS_IN_A_NAME * NAMES_IN_A_FULL_PAGE;
    let found = bytes.chunks(size).enumerate().filter(|(_, page)| {
        let markers = page
            .windows(marker.len())
            .filter(|window| *window == marker.as_bytes());
        markers.count() >= full
    });
    let without_older_names = found.skip(1);
    let numbers = without_older_names
        .map(|(number, _)| number as u64)
        .collect();
    (size as u64, numbers)
}

fn tears(file: &Path, marker: &str) -> Vec<Torn> {
    let (size, pages) = pages_with(file, marker);
    let mut opened = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open(file)
        .expect("the database");
    let torn = pages.into_iter().map(|page| {
        let mut kept = vec![0; HEADER_OF_A_PAGE];
        opened.seek(SeekFrom::Start(page * size)).expect("the page");
        opened.read_exact(&mut kept).expect("its header");
        opened.seek(SeekFrom::Start(page * size)).expect("the page");
        opened
            .write_all(&[0xEE; HEADER_OF_A_PAGE])
            .expect("a torn page");
        Torn {
            page: page * size,
            kept,
        }
    });
    torn.collect()
}

fn mends(file: &Path, torn: Vec<Torn>) {
    let mut opened = std::fs::OpenOptions::new()
        .write(true)
        .open(file)
        .expect("the database");
    for Torn { page, kept } in torn {
        opened.seek(SeekFrom::Start(page)).expect("the page");
        opened.write_all(&kept).expect("a mended page");
    }
}

impl Crowded {
    async fn settles_on_the_disk(&self) {
        let pool = &self.scene.state.db.pool;
        let written = within(PATIENCE, async || {
            let row: (i64, i64, i64) = sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
                .fetch_one(pool)
                .await
                .expect("a checkpoint");
            row.0 == 0
        });
        assert!(written.await, "the database is on the disk");
    }

    async fn turns_the_page(&self) {
        sqlx::query("UPDATE users SET bio = 'x' WHERE id = ?")
            .bind(self.scene.owner.id.as_u64() as i64)
            .execute(&self.scene.state.db.pool)
            .await
            .expect("a write that every connection notices");
    }

    async fn crowd_in(&mut self, room: Room, from: u64, count: u64) -> Vec<Snowflake> {
        let mut seated = Vec::new();
        for number in from..from + count {
            let id = self.somebody(number).await;
            guilds::add_member(&self.scene.state.db.pool, room.guild_id, id)
                .await
                .expect("a member");
            self.scene.takes_a_seat(room, id).await;
            seated.push(id);
        }
        seated
    }

    async fn many_roles(&self, room: Room, count: u32, name: &str, holder: Snowflake) {
        let pool = &self.scene.state.db.pool;
        let mut middle = room.guild_id;
        for position in 0..count {
            let role = self.scene.state.next_id().await;
            if position == count / 2 {
                middle = role;
            }
            sqlx::query(
                "INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (?, ?, ?, 0, ?)",
            )
            .bind(role.as_u64() as i64)
            .bind(room.guild_id.as_u64() as i64)
            .bind(name)
            .bind(position)
            .execute(pool)
            .await
            .expect("a role");
            sqlx::query(
                "INSERT INTO channel_overwrites (channel_id, target_id, target_kind, allow_bits, deny_bits)
                 VALUES (?, ?, 'role', 0, 0)",
            )
            .bind(room.channel_id.as_u64() as i64)
            .bind(role.as_u64() as i64)
            .execute(pool)
            .await
            .expect("an exception");
        }
        assert!(roles::assign(pool, room.guild_id, holder, middle)
            .await
            .expect("a role"));
    }
}

fn enters(
    state: &AppState,
    id: Snowflake,
    room: Room,
) -> impl std::future::Future<Output = Result<(), rcord_server::error::AppError>> + '_ {
    let target = VoiceTarget::Guild {
        guild_id: room.guild_id,
        channel_id: room.channel_id,
    };
    async move {
        let seat = (Some(id), false);
        let entry = voice_rights::enter(state, id, target, seat, VoiceMode::P2p).await;
        entry.map(|_| ())
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reader_stopped_by_force_starts_again_and_applies_what_was_withdrawn_meanwhile() {
    let mut crowded = Crowded::open("stopped").await;
    crowded.seats(5).await;
    let rounds = &crowded.scene.state.rights.rounds;
    for stopped_after in [0, 40, 120, 200] {
        crowded.clock.slow(SLOW);
        voice_round::sweep(&crowded.scene.state);
        tokio::time::sleep(Duration::from_millis(stopped_after)).await;
        let (withdrawal, stopped) = tokio::join!(crowded.withdraws(), async {
            tokio::time::sleep(Duration::from_millis(5)).await;
            rounds.interrupt()
        });
        let bound = withdrawal.longest * 3 + AFTER_A_STOP + SPARE;
        println!("stopped {stopped_after} ms after a sweep: {withdrawal:?}, bound {bound:?}");
        assert!(stopped, "a reader to stop");
        assert!(withdrawal.took <= bound, "{withdrawal:?}");
        crowded.gives_back().await;
    }
    let honest = crowded.crowd[0];
    voice_state::leave(&crowded.scene.state, honest);
    crowded.clock.slow(SLOW);
    let entry = enters(&crowded.scene.state, honest, crowded.scene.room);
    let (entry, stopped) = tokio::join!(entry, async {
        tokio::time::sleep(SLOW * 3).await;
        rounds.interrupt()
    });
    assert!(stopped && entry.is_ok(), "{entry:?}");
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reading_that_panics_cuts_nobody_and_opens_no_door() {
    let mut crowded = Crowded::open("panics").await;
    crowded.seats(5).await;
    let state = crowded.scene.state.clone();
    let panics = Arc::new(AtomicUsize::new(0));
    let counted = panics.clone();
    let pace: Pace = Arc::new(move |statement| {
        if statement == 3 {
            counted.fetch_add(1, Ordering::Relaxed);
        }
        Box::pin(async move {
            assert!(statement != 3, "a reading that breaks");
            Ok(())
        })
    });
    state.rights.rounds.keep_pace(Some(pace));
    voice_round::sweep(&state);
    let several = within(PATIENCE, async || panics.load(Ordering::Relaxed) >= 4).await;
    assert!(several, "readings that break");
    assert_eq!(crowded.seated(), 5);
    let honest = crowded.crowd[0];
    let entry = enters(&state, honest, crowded.scene.room).await;
    assert!(entry.is_err_and(|error| error.is_failure()));
    state.rights.rounds.keep_pace(None);
    let entry = enters(&state, honest, crowded.scene.room).await;
    assert!(entry.is_ok(), "{entry:?}");
    assert_eq!(crowded.seated(), 5);
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_change_whose_client_hangs_up_while_waiting_is_applied_all_the_same() {
    let mut crowded = Crowded::open("hangs-up").await;
    crowded.seats(5).await;
    crowded.clock.slow(Duration::from_millis(100));
    let scene = &crowded.scene;
    let path = format!(
        "{}/api/v1/channels/{}/overwrites/{}",
        scene.api.http, scene.room.channel_id, crowded.role
    );
    let started = Instant::now();
    let answer = Client::new()
        .put(path)
        .bearer_auth(&scene.owner.token)
        .json(&json!({ "target_kind": "role", "allow": 0, "deny": 0 }))
        .timeout(Duration::from_millis(400))
        .send()
        .await;
    assert!(answer.is_err_and(|error| error.is_timeout()));
    assert_eq!(crowded.seated(), 5, "still within the first reading");
    let out = within(FAR, async || crowded.seated() == 0).await;
    println!("hung up after 400 ms, withdrawn in {:?}", started.elapsed());
    assert!(out && started.elapsed() <= Duration::from_millis(3 * 1_300) + SPARE);
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_that_cannot_be_read_suspends_nobody_elsewhere_and_holds_back_no_withdrawal() {
    let mut crowded = Crowded::patient("torn", Some(SHORT)).await;
    crowded.seats(5).await;
    let owner = crowded.somebody(6_000).await;
    let room = crowded.guild_of(owner).await;
    let there = crowded.crowd_in(room, 6_001, 3).await;
    let name = MARKER.repeat(MARKERS_IN_A_NAME);
    crowded.many_roles(room, 40, &name, there[0]).await;
    let state = crowded.scene.state.clone();
    crowded.settles_on_the_disk().await;
    let file = crowded.file();
    let torn = tears(&file, MARKER);
    assert!(!torn.is_empty(), "pages to tear");
    crowded.turns_the_page().await;
    crowded.clock.slow(SLOW);
    voice_round::sweep(&state);
    let started = Instant::now();
    let mut slowest = Duration::ZERO;
    let mut withdrawals = 0;
    let mut suspended = None;
    while started.elapsed() < SHORT * 3 || suspended.is_none() {
        assert!(
            started.elapsed() < FAR,
            "the torn server is never suspended"
        );
        let withdrawal = crowded.withdraws().await;
        slowest = slowest.max(withdrawal.took);
        withdrawals += 1;
        crowded.gives_back().await;
        crowded.clock.slow(SLOW);
        let kept: Vec<_> = state.voice.held().into_iter().map(|(id, _)| id).collect();
        assert!(kept.iter().all(|id| *id == there[0]), "{kept:?}");
        if !kept.is_empty() {
            suspended.get_or_insert(started.elapsed());
        }
    }
    let one = crowded.clock.longest_since(started);
    let bound = (one + APART + one) * 3 + SPARE;
    println!(
        "{} torn pages: {withdrawals} withdrawals elsewhere, the slowest {slowest:?}, bound {bound:?}, the torn server suspended after {suspended:?}",
        torn.len()
    );
    assert!(slowest <= bound);
    let seated: Vec<bool> = there
        .iter()
        .map(|id| state.voice.get(*id).is_some())
        .collect();
    assert_eq!(
        seated,
        [false, true, true],
        "only who cannot be read is out"
    );
    mends(&file, torn);
    crowded.turns_the_page().await;
    let mended = Instant::now();
    let back = within(FAR, async || {
        voice_round::sweep(&state);
        enters(&state, there[0], room).await.is_ok()
    });
    assert!(back.await, "the door opens again without a hand");
    println!(
        "open again {:?} after the page was mended",
        mended.elapsed()
    );
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_with_thousands_of_rules_holds_back_nobody_elsewhere() {
    let mut crowded = Crowded::open("enormous").await;
    crowded.seats(5).await;
    let before = crowded.withdraws().await;
    crowded.gives_back().await;
    let owner = crowded.somebody(6_000).await;
    let room = crowded.guild_of(owner).await;
    let there = crowded.crowd_in(room, 6_001, 40).await;
    crowded.many_roles(room, 4_000, "role", there[0]).await;
    let after = crowded.withdraws().await;
    println!("before {before:?}, with 4000 roles and exceptions elsewhere {after:?}");
    assert!(after.took < Duration::from_millis(500));
    assert!(there
        .iter()
        .all(|id| crowded.scene.state.voice.get(*id).is_some()));
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn without_any_reserved_connection_nobody_enters_nor_leaves_and_everything_comes_back() {
    let mut crowded = Crowded::open("reserved").await;
    crowded.seats(5).await;
    let state = crowded.scene.state.clone();
    let mut taken = Vec::new();
    for _ in 0..RESERVED {
        taken.push(state.db.rights.acquire().await.expect("a connection"));
    }
    let started = Instant::now();
    voice_round::sweep(&state);
    let honest = crowded.crowd[0];
    let entry = enters(&state, honest, crowded.scene.room).await;
    println!("refused after {:?}", started.elapsed());
    assert!(entry.is_err_and(|error| error.is_failure()));
    assert!(started.elapsed() <= voice_round::ASK_LIMIT + PROMPT);
    assert_eq!(
        crowded.overwrite(Permissions::empty()).await,
        StatusCode::OK
    );
    assert_eq!(crowded.seated(), 5, "nothing is read, nobody is out");
    let freed = Instant::now();
    drop(taken);
    let out = within(FAR, async || crowded.seated() == 0).await;
    println!(
        "withdrawn {:?} after the connections came back",
        freed.elapsed()
    );
    assert!(out && freed.elapsed() <= PROMPT * 3);
    crowded.gives_back().await;
    crowded.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_lines_read_in_each_round_never_outnumber_the_connections_allowed() {
    const ALLOWED: usize = 6;
    let relay = relay_on("127.0.0.1:0").await;
    let wire = wire_to(relay.control).await;
    let mut config = config_for(None);
    config.max_ws_connections = ALLOWED;
    let scene = Scene::serving(relay, wire, config, None).await;
    let bot = scene.bot().await;
    scene.api.join(&scene.guest, scene.room).await;
    let mut open: Vec<(Option<Gateway>, Option<Link>)> = Vec::new();
    let mut most = 0;
    for turn in 0..ALLOWED * 3 {
        let account = if turn % 3 == 0 {
            &bot.account
        } else {
            &scene.guest
        };
        let upgraded = crate::common::connect_async(&scene.api.ws("/gateway")).await;
        let gateway = match upgraded {
            Ok((socket, _)) => {
                let mut gateway = Gateway { socket };
                let token = json!({ "token": account.token });
                gateway.send(OP_IDENTIFY, token).await;
                gateway.dispatch("READY", PROMPT).await.map(|_| gateway)
            }
            Err(_) => None,
        };
        let link = match scene.api.try_link(&scene.guest).await {
            Some(mut link) => link.next(PROMPT).await.map(|_| link),
            None => None,
        };
        open.push((gateway, link));
        most = most.max(scene.state.voice.lines());
    }
    let gateways = open.iter().filter(|(gateway, _)| gateway.is_some()).count();
    println!("{most} lines at most, {gateways} gateways open, {ALLOWED} connections allowed");
    assert!(gateways >= ALLOWED - 1, "{gateways}");
    assert!(most <= ALLOWED * 2, "{most}");
    drop(open);
    let closed = within(PATIENCE, async || scene.state.voice.lines() == 0).await;
    assert!(closed, "{} lines left", scene.state.voice.lines());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_reader_never_waits_for_itself_even_when_it_brings_a_robot_back() {
    let scene = Scene::with_patience(true, None, Some(Duration::from_secs(1))).await;
    let bot = scene.bot().await;
    let mut played = scene.api.gateway(&bot.account).await;
    let _organ = scene.seat_bot(&bot, &mut played).await;
    let _gateway = scene.api.gateway(&scene.guest).await;
    scene.api.join(&scene.guest, scene.room).await;
    let (capture, guard) = capture_logs().await;
    scene.hide("channel_overwrites").await;
    voice_round::sweep(&scene.state);
    assert!(within(FAR, async || scene.state.voice.held().len() == 2).await);
    scene.show("channel_overwrites").await;
    let back = within(FAR, async || scene.occupation_of(&bot.account).is_some()).await;
    assert!(back, "the robot is brought back");
    scene
        .set_quietly(
            scene.room,
            bot.account.id,
            Permissions::empty(),
            Permissions::CONNECT,
        )
        .await;
    voice_round::sweep(&scene.state);
    let gone = within(PATIENCE, async || {
        scene.occupation_of(&bot.account).is_none()
    })
    .await;
    assert!(gone, "the robot is out");
    drop(guard);
    let written = capture.text();
    assert!(written.contains("voice suspended"), "{written}");
    assert!(!written.contains("the reading of the voice rights cannot"));
}

impl Scene {
    fn watches(&self, id: Snowflake) -> bool {
        self.state.whiteboards.shows(self.room.channel_id, id)
    }

    fn plays(&self, id: Snowflake) -> bool {
        !self.state.activities.sessions_of(id).is_empty()
    }

    async fn sits_down_to_draw_and_play(&self) {
        let place = format!("/channels/{}", self.room.channel_id);
        let board = format!("{place}/whiteboard");
        let nothing = json!({});
        self.api
            .done(Method::POST, &board, &self.guest, nothing)
            .await;
        let game = json!({ "activity_id": "rcord:chess" });
        let launch = format!("{place}/activities");
        self.api
            .done(Method::POST, &launch, &self.guest, game)
            .await;
        assert!(self.watches(self.guest.id) && self.plays(self.guest.id));
    }

    async fn nobody_draws_nor_plays(&self, limit: Duration) -> bool {
        let id = self.guest.id;
        within(limit, async || !self.watches(id) && !self.plays(id)).await
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_draws_or_plays_without_a_seat_leaves_as_soon_as_the_right_is_withdrawn() {
    let mut scene = Scene::with_patience(false, None, Some(SHORT)).await;
    let _gateway = scene.api.gateway(&scene.guest).await;
    let path = format!("/guilds/{}/channels", scene.room.guild_id);
    let body = json!({ "name": "atelier", "kind": "text" });
    let created = scene
        .api
        .done(Method::POST, &path, &scene.owner, body)
        .await;
    scene.room.channel_id = created["id"].snowflake().expect("a text channel");
    let (room, id) = (scene.room, scene.guest.id);
    let nothing = Permissions::empty();
    let all = Permissions::VIEW_CHANNEL;
    let exception = format!("/channels/{}/overwrites/{id}", room.channel_id);
    let hidden = json!({ "target_kind": "member", "allow": 0, "deny": all.bits() });
    presence::connect(id, id, PresenceStatus::Online, None);
    scene.sits_down_to_draw_and_play().await;
    let started = Instant::now();
    let write = scene.send(Method::PUT, &exception, &scene.owner, hidden.clone());
    let (_, gone) = tokio::join!(write, scene.nobody_draws_nor_plays(PATIENCE));
    println!("announced: out in {:?}", started.elapsed());
    assert!(gone && started.elapsed() < PROMPT);
    scene.set_quietly(room, id, all, nothing).await;
    scene.sits_down_to_draw_and_play().await;
    let failed = Arc::new(AtomicUsize::new(0));
    let failing = failed.clone();
    let pace: Pace = Arc::new(move |statement| {
        let fails = statement == 0 && failing.fetch_add(1, Ordering::Relaxed) == 0;
        Box::pin(async move {
            if fails {
                return Err(sqlx::Error::PoolTimedOut);
            }
            Ok(())
        })
    });
    scene.state.rights.rounds.keep_pace(Some(pace));
    let write = scene.send(Method::PUT, &exception, &scene.owner, hidden);
    let (_, gone) = tokio::join!(write, scene.nobody_draws_nor_plays(PATIENCE));
    assert!(
        gone && failed.load(Ordering::Relaxed) >= 2,
        "a missed reading is made up for"
    );
    scene.state.rights.rounds.keep_pace(None);
    scene.set_quietly(room, id, all, nothing).await;
    scene.sits_down_to_draw_and_play().await;
    scene.hide("channel_overwrites").await;
    voice_round::sweep(&scene.state);
    let started = Instant::now();
    assert!(
        !scene.nobody_draws_nor_plays(SHORT / 2).await,
        "one missed reading ends nothing"
    );
    assert!(scene.nobody_draws_nor_plays(FAR).await);
    println!(
        "unreadable: out after {:?}, patience {SHORT:?}",
        started.elapsed()
    );
    scene.show("channel_overwrites").await;
    presence::disconnect(id, id);
}

#[tokio::test]
async fn a_whiteboard_stays_open_when_its_place_cannot_be_read_again_and_a_mere_viewer_never_draws()
{
    let scene = Scene::open().await;
    let _gateways = [
        scene.api.gateway(&scene.owner).await,
        scene.api.gateway(&scene.guest).await,
    ];
    for person in [&scene.owner, &scene.guest] {
        scene.api.join(person, scene.room).await;
    }
    let place = format!("/channels/{}", scene.room.channel_id);
    let board = format!("{place}/whiteboard");
    let game = json!({ "activity_id": "rcord:whiteboard" });
    let launched = scene
        .api
        .done(
            Method::POST,
            &format!("{place}/activities"),
            &scene.owner,
            game,
        )
        .await;
    let session = launched["session"]["session_id"]
        .snowflake()
        .expect("a session");
    let opened = scene
        .api
        .done(Method::POST, &board, &scene.guest, json!({}))
        .await;
    assert_eq!(opened["can_draw"], true, "{opened}");
    let join = format!("/activities/{session}/join");
    let watching = json!({ "role": "spectator" });
    scene
        .api
        .done(Method::POST, &join, &scene.guest, watching)
        .await;
    let seen = scene
        .api
        .done(Method::GET, &board, &scene.guest, Value::Null)
        .await;
    assert_eq!(seen["can_draw"], false, "{seen}");
    scene.hide("channel_overwrites").await;
    let leave = format!("/activities/{session}/leave");
    scene
        .api
        .done(Method::POST, &leave, &scene.guest, json!({}))
        .await;
    assert!(scene.watches(scene.guest.id), "closed by a failed reading");
    let boards = &scene.state.whiteboards;
    let unread = boards.snapshot(scene.room.channel_id, scene.guest.id);
    assert_eq!(
        unread.map(|held| held.can_draw),
        Some(false),
        "nothing given while unreadable"
    );
    scene.show("channel_overwrites").await;
    let opened = scene
        .api
        .done(Method::POST, &board, &scene.guest, json!({}))
        .await;
    assert_eq!(opened["can_draw"], true, "{opened}");
}
