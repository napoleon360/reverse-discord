use super::activity_stats::{self, StatLine};
use super::activity_time::{self, TimeDelta, DELTA_MAX_SECS};
use super::full_profile::{self, ActivityAudience, DetailsChanges, DetailsView};
use crate::Db;
use rcord_proto::full_profile::{BadgeTier, ProfileBadge, RankedBadge, RankedBadgeKind};
use rcord_proto::ids::{GuildId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0053: &str =
    "INSERT INTO users (id, username, password_hash, created_at) VALUES (1, 'alice', 'hash-a', '2026-01-01 10:00:00');
     INSERT INTO users (id, username, password_hash, created_at) VALUES (2, 'bob', 'hash-b', '2026-02-01 10:00:00');
     INSERT INTO users (id, username, password_hash, created_at) VALUES (3, 'carol', 'hash-c', '2026-06-01 10:00:00');
     INSERT INTO users (id, username, password_hash, is_bot, created_at) VALUES (4, 'robot', '!', 1, '2025-12-01 10:00:00');
     INSERT INTO users (id, username, password_hash, is_system, created_at) VALUES (5, 'system', '!', 1, '2025-11-01 10:00:00');
     INSERT INTO guilds (id, name, owner_id) VALUES (30, 'Soirée', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (31, 'Discret', 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (30, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (30, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (31, 2);";

const SOIREE: GuildId = GuildId::from_u64(30);
const DISCRET: GuildId = GuildId::from_u64(31);
const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const ROBOT: UserId = UserId::from_u64(4);
const SYSTEM: UserId = UserId::from_u64(5);
const JUNE_2026: i64 = 1_780_000_000;

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j55-{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

fn url_of(path: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

async fn remove_scratch(directory: &Path) {
    for _ in 0..50 {
        if std::fs::remove_dir_all(directory).is_ok() || !directory.exists() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .expect(sql)
}

async fn migrated_from_0053(directory: &Path) -> Db {
    let database = directory.join("rcord.db");
    let options = SqliteConnectOptions::from_str(&url_of(&database))
        .expect("connection options")
        .foreign_keys(true);
    let old_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database");
    let before = Migrator {
        migrations: Cow::Owned(
            BEFORE
                .iter()
                .filter(|migration| migration.version <= 53)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0053");
    sqlx::raw_sql(ROWS_AT_0053)
        .execute(&old_pool)
        .await
        .expect("rows at 0053");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0054 on a 0053 database")
}

fn delta(user_id: UserId, voice: i64, stream: i64, game: i64) -> TimeDelta {
    TimeDelta {
        user_id,
        voice_secs: voice,
        stream_secs: stream,
        game_secs: game,
    }
}

fn view(own: bool, moderator: bool) -> DetailsView {
    DetailsView {
        activities: ActivityAudience::Everything,
        guild: None,
        now: JUNE_2026,
        own,
        moderator,
        supporter: false,
    }
}

fn win(user_id: UserId) -> StatLine {
    StatLine {
        user_id,
        won: true,
        score: None,
    }
}

#[tokio::test]
async fn migration_0054_adds_empty_counters_and_a_visible_default() {
    let directory = scratch("migration");
    let db = migrated_from_0053(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 86);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM users").await, 5);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_activity_time").await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM users WHERE hide_activity_badges = 0"
        )
        .await,
        5
    );
    assert!(
        sqlx::query("UPDATE users SET hide_activity_badges = 2 WHERE id = 1")
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "INSERT INTO user_activity_time (user_id, voice_secs, updated_at) VALUES (1, -1, 0)"
    )
    .execute(pool)
    .await
    .is_err());
    let backups = directory.join(crate::pool::BACKUP_DIR);
    let copies = std::fs::read_dir(&backups)
        .expect("backups directory")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("pre-migration-0053-to-0086-")
        })
        .count();
    assert_eq!(copies, 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn checkpoints_add_up_in_one_row_and_skip_bots_the_system_and_empty_deltas() {
    let directory = scratch("deltas");
    let db = migrated_from_0053(&directory).await;
    let pool = &db.pool;
    let written = activity_time::add(
        pool,
        &[
            delta(ALICE, 60, 0, 0),
            delta(BOB, 0, 0, 0),
            delta(ROBOT, 60, 60, 60),
            delta(SYSTEM, 60, 0, 0),
            delta(UserId::from_u64(99), 60, 0, 0),
        ],
        100,
    )
    .await
    .expect("first checkpoint");
    assert_eq!(written, 1);
    activity_time::add(
        pool,
        &[
            delta(ALICE, 840, 120, 30),
            delta(BOB, DELTA_MAX_SECS * 10, -5, 0),
        ],
        160,
    )
    .await
    .expect("second checkpoint");
    let alice = activity_time::totals(pool, ALICE).await.expect("alice");
    assert_eq!(
        (alice.voice_secs, alice.stream_secs, alice.game_secs),
        (900, 120, 30)
    );
    let bob = activity_time::totals(pool, BOB).await.expect("bob");
    assert_eq!((bob.voice_secs, bob.stream_secs), (DELTA_MAX_SECS, 0));
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_activity_time").await,
        2
    );
    assert_eq!(
        count(
            pool,
            "SELECT updated_at FROM user_activity_time WHERE user_id = 1"
        )
        .await,
        160
    );
    assert_eq!(
        activity_time::add(pool, &[], 200).await.expect("nothing"),
        0
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn wins_come_only_from_guilds_that_keep_statistics() {
    let directory = scratch("wins");
    let db = migrated_from_0053(&directory).await;
    let pool = &db.pool;
    for _ in 0..3 {
        activity_stats::record(pool, SOIREE, "rcord:connect4", &[win(BOB)], 10)
            .await
            .expect("soirée");
    }
    for _ in 0..8 {
        activity_stats::record(pool, DISCRET, "rcord:chess", &[win(BOB)], 10)
            .await
            .expect("discret");
    }
    assert_eq!(
        activity_time::totals(pool, BOB).await.expect("bob").wins,
        11
    );
    activity_stats::set_enabled(pool, DISCRET, false, 20)
        .await
        .expect("statistics off");
    assert_eq!(activity_time::totals(pool, BOB).await.expect("bob").wins, 3);
    let details = full_profile::details(pool, BOB, view(false, false))
        .await
        .expect("details")
        .expect("bob");
    assert!(details.ranked_badges.contains(&RankedBadge {
        kind: RankedBadgeKind::GameWins,
        tier: BadgeTier::Bronze,
        value: 3,
    }));
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn founder_pioneer_admin_and_moderator_badges_follow_the_instance() {
    let directory = scratch("roles");
    let db = migrated_from_0053(&directory).await;
    let pool = &db.pool;
    sqlx::query("UPDATE users SET is_instance_admin = 1 WHERE id IN (2, 4)")
        .execute(pool)
        .await
        .expect("admins");
    let alice = full_profile::details(pool, ALICE, view(false, true))
        .await
        .expect("details")
        .expect("alice");
    assert_eq!(
        alice.badges,
        vec![ProfileBadge::Founder, ProfileBadge::GuildModerator]
    );
    let bob = full_profile::details(pool, BOB, view(false, false))
        .await
        .expect("details")
        .expect("bob");
    assert_eq!(
        bob.badges,
        vec![ProfileBadge::InstanceAdmin, ProfileBadge::Pioneer]
    );
    let carol = full_profile::details(pool, CAROL, view(false, false))
        .await
        .expect("details")
        .expect("carol");
    assert!(carol.badges.is_empty());
    let robot = full_profile::details(pool, ROBOT, view(false, true))
        .await
        .expect("details")
        .expect("robot");
    assert_eq!(robot.badges, vec![ProfileBadge::Bot]);
    assert!(robot.ranked_badges.is_empty());
    assert_eq!(robot.hide_activity_badges, None);
    let seniority = &alice.ranked_badges[0];
    assert_eq!(seniority.kind, RankedBadgeKind::Seniority);
    assert_eq!(seniority.tier, BadgeTier::Bronze);
    assert_eq!(seniority.value, 147);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn hidden_activity_badges_vanish_for_others_stay_for_the_owner_and_are_erased() {
    let directory = scratch("hidden");
    let db = migrated_from_0053(&directory).await;
    let pool = &db.pool;
    activity_time::add(pool, &[delta(CAROL, 600, 0, 0)], 1)
        .await
        .expect("seed");
    for _ in 0..6 {
        activity_time::add(pool, &[delta(CAROL, 600, 600, 0)], 2)
            .await
            .expect("hour");
    }
    let shown = full_profile::details(pool, CAROL, view(false, false))
        .await
        .expect("details")
        .expect("carol");
    let kinds: Vec<RankedBadgeKind> = shown.ranked_badges.iter().map(|badge| badge.kind).collect();
    assert_eq!(
        kinds,
        [RankedBadgeKind::VoiceHours, RankedBadgeKind::StreamHours]
    );
    assert_eq!(shown.hide_activity_badges, None);
    assert!(full_profile::update(
        pool,
        CAROL,
        DetailsChanges {
            hide_activity_badges: Some(true),
            ..DetailsChanges::default()
        },
    )
    .await
    .expect("hide"));
    assert!(activity_time::hidden(pool, CAROL).await.expect("flag"));
    let hidden = full_profile::details(pool, CAROL, view(false, false))
        .await
        .expect("details")
        .expect("carol");
    assert!(hidden.ranked_badges.is_empty());
    let own = full_profile::details(pool, CAROL, view(true, false))
        .await
        .expect("details")
        .expect("carol");
    assert_eq!(own.ranked_badges.len(), 2);
    assert_eq!(own.hide_activity_badges, Some(true));
    let mut tx = super::begin_immediate(pool).await.expect("transaction");
    full_profile::erase(&mut tx, CAROL).await.expect("erase");
    tx.commit().await.expect("commit");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_activity_time WHERE user_id = 3"
        )
        .await,
        0
    );
    assert!(!activity_time::hidden(pool, CAROL).await.expect("flag"));
    db.pool.close().await;
    remove_scratch(&directory).await;
}
