use super::*;
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::voice::VoiceTarget;
use rcord_server::gateway::dispatcher::GatewayEvent;
use rcord_server::gateway::presence;
use rcord_server::gateway::voice_rights::{self, Entry};
use rcord_server::maintenance;

const CROWD: u64 = 40;
const FIRST_OF_THE_CROWD: u64 = 9_100_000;
const STORM: Duration = Duration::from_secs(34);
const SHORT_STORM: Duration = Duration::from_secs(20);
const MISSED: Duration = Duration::from_millis(5_500);
const RESERVED: usize = 4;
const BETWEEN_ENTRIES: Duration = Duration::from_millis(3_500);

impl Scene {
    async fn misses_a_reading(&self) {
        let mut taken = Vec::new();
        for _ in 0..RESERVED {
            taken.push(self.state.db.rights.acquire().await.expect("a connection"));
        }
        tokio::time::sleep(MISSED).await;
        assert_ne!(self.state.voice.late_seats(), 0);
        drop(taken);
        assert!(within(SHORT_STORM, async || self.state.voice.late_seats() == 0).await);
    }

    pub(super) async fn sits(&self, number: u64) -> Snowflake {
        self.sits_in(self.room, number).await
    }

    pub(super) async fn sits_in(&self, room: Room, number: u64) -> Snowflake {
        let id = self.somebody(number).await;
        guilds::add_member(&self.state.db.pool, room.guild_id, id)
            .await
            .expect("a member");
        self.takes_a_seat(room, id).await;
        id
    }

    pub(super) async fn takes_a_seat(&self, room: Room, id: Snowflake) {
        let target = VoiceTarget::Guild {
            guild_id: room.guild_id,
            channel_id: room.channel_id,
        };
        let entry =
            voice_rights::enter(&self.state, id, target, (Some(id), false), VoiceMode::P2p).await;
        assert!(matches!(entry, Ok(Entry::Seated(_))), "a seat");
    }

    pub(super) async fn somebody(&self, number: u64) -> Snowflake {
        let pool = &self.state.db.pool;
        let id = Snowflake::from_u64(FIRST_OF_THE_CROWD + number);
        let name = format!("place_{number}");
        sqlx::query(
            "INSERT INTO users (id, username, username_canonical, password_hash)
             VALUES (?, ?, ?, 'x')",
        )
        .bind(id.as_u64() as i64)
        .bind(&name)
        .bind(&name)
        .execute(pool)
        .await
        .expect("an account");
        let now = i64::try_from(now_secs()).expect("a date");
        sessions::insert(
            pool,
            &sessions::NewSession {
                id,
                token: &name,
                user_id: id,
                user_agent: None,
                ip_addr: None,
                created_at: now,
                expires_at: now + 3_600,
                access_expires_at: None,
            },
        )
        .await
        .expect("a session");
        presence::connect(id, id, PresenceStatus::Online, None);
        id
    }
}

pub(super) async fn slowed(pool: sqlx::SqlitePool) {
    while let Ok(held) = pool.acquire().await {
        tokio::time::sleep(SLOW_READ).await;
        drop(held);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_backup_a_write_longer_than_a_sweep_and_slow_readings_cut_nobody() {
    storm(STORM, None).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_same_storm_four_times_longer_than_the_delay_suspends_nobody() {
    storm(SHORT_STORM, Some(SHORT_STORM / 4)).await;
}

async fn storm(length: Duration, patience: Option<Duration>) {
    let name = format!(
        "rcord-j61a-storm-{}-{}",
        length.as_secs(),
        std::process::id()
    );
    let root = std::env::temp_dir().join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch directory");
    let file = root.join("rcord.db").to_string_lossy().replace('\\', "/");
    let database = format!("sqlite://{file}?mode=rwc");
    let scene = Scene::with_patience(true, Some(database.clone()), patience).await;
    let pool = scene.state.db.pool.clone();
    let carol = scene.api.authenticate("register", "carol_guest").await;
    let dave = scene.api.authenticate("register", "dave_guest").await;
    for member in [&carol, &dave] {
        guilds::add_member(&pool, scene.room.guild_id, member.id)
            .await
            .expect("a member");
    }
    scene
        .deny_quietly(scene.room, &carol, Permissions::CONNECT)
        .await;
    for statement in [
        "CREATE TABLE ballast (id INTEGER PRIMARY KEY, content BLOB)",
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 8000)
         INSERT INTO ballast (content) SELECT randomblob(4000) FROM n",
    ] {
        sqlx::query(statement)
            .execute(&pool)
            .await
            .expect("ballast");
    }
    let mut crowd = Vec::new();
    for number in 0..CROWD {
        crowd.push(scene.sits(number).await);
    }
    let occupations = || {
        crowd
            .iter()
            .map(|id| scene.state.voice.get(*id).map(|seat| seat.occupation))
            .collect::<Vec<_>>()
    };
    let before = occupations();
    assert!(before.iter().all(Option::is_some));
    let mut events = scene.state.events.subscribe();
    let watched = crowd.clone();
    let departures = tokio::spawn(async move {
        let mut seen = 0;
        while let Ok(event) = events.recv().await {
            let frame = serde_json::to_value(&event.frame).unwrap_or_default();
            let left = frame["t"] == "VOICE_STATE_UPDATE" && frame["d"]["channel_id"].is_null();
            let whose = frame["d"]["user_id"].snowflake();
            if frame["t"] == "END" {
                break;
            }
            seen += usize::from(left && whose.is_some_and(|id| watched.contains(&id)));
        }
        seen
    });

    let mut writer = SqliteConnection::connect(&database).await.expect("writer");
    sqlx::query("BEGIN IMMEDIATE")
        .execute(&mut writer)
        .await
        .expect("a write in progress");
    let backups = {
        let config = Config {
            database_url: database.clone(),
            data_dir: root.clone(),
            attachment_dir: root.join("attachments"),
            ..config_for(None)
        };
        let copied = Db::connect(&database).await.expect("a second process");
        tokio::spawn(async move {
            let mut longest = Duration::ZERO;
            let mut count = 0u32;
            let until = Instant::now() + length;
            while Instant::now() < until {
                let started = Instant::now();
                maintenance::backup(&copied.pool, &config)
                    .await
                    .expect("a backup");
                longest = longest.max(started.elapsed());
                count += 1;
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            copied.pool.close().await;
            (count, longest)
        })
    };
    let mut load = Vec::new();
    for (busy, connections) in [(&pool, 6), (&scene.state.db.rights, 4)] {
        for _ in 0..connections {
            load.push(tokio::spawn(slowed(busy.clone())));
        }
    }
    if patience.is_some() {
        let state = scene.state.clone();
        load.push(tokio::spawn(async move {
            loop {
                read_again(&state).await;
            }
        }));
    }
    let sweep = tokio::spawn(voice_state::sweep_orphans(scene.state.clone()));
    let entries = async {
        let mut slowest = Duration::ZERO;
        let until = Instant::now() + length;
        while Instant::now() < until {
            let started = Instant::now();
            assert_eq!(
                scene.enters(&dave, &scene.room.target()).await,
                StatusCode::OK
            );
            slowest = slowest.max(started.elapsed());
            assert_eq!(
                scene.enters(&carol, &scene.room.target()).await,
                StatusCode::FORBIDDEN
            );
            scene.leave(&dave).await;
            tokio::time::sleep(BETWEEN_ENTRIES).await;
        }
        slowest
    };
    let writing = async {
        let until = Instant::now() + length;
        while Instant::now() < until {
            sqlx::query(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 60)
                 INSERT INTO ballast (content) SELECT randomblob(4000) FROM n",
            )
            .execute(&mut writer)
            .await
            .expect("a large write");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        sqlx::query(
            "INSERT INTO channel_overwrites
             (channel_id, target_id, target_kind, allow_bits, deny_bits)
             VALUES (?, ?, 'member', 0, ?)",
        )
        .bind(scene.room.channel_id.as_u64() as i64)
        .bind(crowd[0].as_u64() as i64)
        .bind(Permissions::CONNECT.bits() as i64)
        .execute(&mut writer)
        .await
        .expect("a right taken by the same write");
    };
    let (slowest, ()) = tokio::join!(entries, writing);
    if patience.is_some() {
        scene.misses_a_reading().await;
    }
    assert!(!scene.state.voice.holds_any());
    assert_eq!(occupations(), before);
    let (copies, longest) = backups.await.expect("the backups");
    assert!(copies > 1);
    sqlx::query("COMMIT")
        .execute(&mut writer)
        .await
        .expect("the end of the write");
    writer.close().await.expect("a closed writer");
    let started = Instant::now();
    change_followed(&scene.state, scene.room.guild_id).await;
    let reread = started.elapsed();
    assert!(scene.state.voice.get(crowd[0]).is_none());
    assert_eq!(occupations()[1..], before[1..]);
    sweep.abort();
    for task in load {
        task.abort();
    }
    let last = GatewayEvent::user(scene.guest.id, "END", json!({}));
    scene.state.events.send(last).expect("a listener");
    assert_eq!(departures.await.expect("the events"), 1);
    println!(
        "{CROWD} seats, {length:?} of writing, {copies} backups (longest {longest:?}), \
         slowest entry {slowest:?}, {CROWD} seats read again in {reread:?}"
    );
    for id in crowd {
        presence::disconnect(id, id);
    }
    scene.state.db.rights.close().await;
    pool.close().await;
    drop(scene);
    let _ = std::fs::remove_dir_all(&root);
}
