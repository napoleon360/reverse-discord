use super::*;
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::voice::VoiceTarget;
use rcord_server::gateway::dispatcher::GatewayEvent;
use rcord_server::gateway::{presence, voice_rights};
use rcord_server::maintenance;

const CROWD: u64 = 40;
const FIRST_OF_THE_CROWD: u64 = 9_100_000;
const STORM: Duration = Duration::from_secs(34);
const BETWEEN_ENTRIES: Duration = Duration::from_millis(3_500);

impl Scene {
    async fn sits(&self, number: u64) -> Snowflake {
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
        guilds::add_member(pool, self.room.guild_id, id)
            .await
            .expect("a member");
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
        let target = VoiceTarget::Guild {
            guild_id: self.room.guild_id,
            channel_id: self.room.channel_id,
        };
        voice_rights::enter(&self.state, id, target, (Some(id), false), VoiceMode::P2p)
            .await
            .expect("a seat");
        id
    }
}

async fn slowed(pool: sqlx::SqlitePool) {
    while let Ok(held) = pool.acquire().await {
        tokio::time::sleep(SLOW_READ).await;
        drop(held);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_backup_a_write_longer_than_a_sweep_and_slow_readings_cut_nobody() {
    let root = std::env::temp_dir().join(format!("rcord-j61a-storm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch directory");
    let file = root.join("rcord.db").to_string_lossy().replace('\\', "/");
    let database = format!("sqlite://{file}?mode=rwc");
    let scene = Scene::stored_in(true, Some(database.clone())).await;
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
            let until = Instant::now() + STORM;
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
    let sweep = tokio::spawn(voice_state::sweep_orphans(scene.state.clone()));
    let entries = async {
        let mut slowest = Duration::ZERO;
        let until = Instant::now() + STORM;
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
        let until = Instant::now() + STORM;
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
    assert_eq!(occupations(), before);
    let (copies, longest) = backups.await.expect("the backups");
    assert!(copies > 1);
    sqlx::query("COMMIT")
        .execute(&mut writer)
        .await
        .expect("the end of the write");
    writer.close().await.expect("a closed writer");
    let started = Instant::now();
    voice_state::reconcile(&scene.state, scene.room.guild_id).await;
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
        "{CROWD} seats, {STORM:?} of writing, {copies} backups (longest {longest:?}), \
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
