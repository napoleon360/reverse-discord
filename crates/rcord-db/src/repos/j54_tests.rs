use super::activity_stats::{self, StatLine};
use crate::Db;
use rcord_proto::ids::{GuildId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0052: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO users (id, username, password_hash) VALUES (4, 'dave', 'hash-d');
     INSERT INTO guilds (id, name, owner_id) VALUES (30, 'Soirée', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (31, 'Autre', 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (30, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (30, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (30, 3);
     INSERT INTO guild_members (guild_id, user_id) VALUES (31, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (31, 4);";

const GUILD: GuildId = GuildId::from_u64(30);
const OTHER: GuildId = GuildId::from_u64(31);
const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const DAVE: UserId = UserId::from_u64(4);
const PETITBAC: &str = "rcord:petitbac";
const CODENAMES: &str = "rcord:codenames";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j54-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0052(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 52)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0052");
    sqlx::raw_sql(ROWS_AT_0052)
        .execute(&old_pool)
        .await
        .expect("rows at 0052");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0053 on a 0052 database")
}

fn line(user_id: UserId, won: bool, score: Option<i64>) -> StatLine {
    StatLine {
        user_id,
        won,
        score,
    }
}

#[tokio::test]
async fn migration_0053_adds_empty_stats_and_settings_and_keeps_the_rows() {
    let directory = scratch("migration");
    let db = migrated_from_0052(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 86);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM users").await, 4);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM activity_stats").await, 0);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guild_activity_settings").await,
        0
    );
    assert!(activity_stats::enabled(pool, GUILD).await.expect("flag"));
    let backups = directory.join(crate::pool::BACKUP_DIR);
    let copies = std::fs::read_dir(&backups)
        .expect("backups directory")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("pre-migration-0052-to-0086-")
        })
        .count();
    assert_eq!(copies, 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn games_wins_and_best_scores_add_up_and_rank_members_only() {
    let directory = scratch("increments");
    let db = migrated_from_0052(&directory).await;
    let pool = &db.pool;
    let first = activity_stats::record(
        pool,
        GUILD,
        PETITBAC,
        &[
            line(ALICE, true, Some(120)),
            line(BOB, false, Some(80)),
            line(CAROL, false, Some(40)),
        ],
        1_000,
    )
    .await
    .expect("first game")
    .expect("enabled");
    assert!(first.is_empty(), "no record on a first game");
    let second = activity_stats::record(
        pool,
        GUILD,
        PETITBAC,
        &[line(ALICE, false, Some(90)), line(BOB, true, Some(150))],
        2_000,
    )
    .await
    .expect("second game")
    .expect("enabled");
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].user_id, BOB);
    assert_eq!(second[0].score, 150);
    assert_eq!(second[0].previous, Some(80));
    assert!(second[0].server, "150 beats the server best of 120");
    activity_stats::record(
        pool,
        GUILD,
        CODENAMES,
        &[line(ALICE, true, None), line(BOB, false, None)],
        3_000,
    )
    .await
    .expect("codenames")
    .expect("enabled");
    let board = activity_stats::board(pool, GUILD, PETITBAC, ALICE, 10)
        .await
        .expect("board");
    assert_eq!(board.len(), 3);
    assert_eq!(board[0].user_id, BOB);
    assert_eq!(
        (board[0].games_played, board[0].wins, board[0].best_score),
        (2, 1, Some(150))
    );
    assert_eq!(board[1].user_id, ALICE);
    assert_eq!(
        (board[1].games_played, board[1].wins, board[1].best_score),
        (2, 1, Some(120))
    );
    assert_eq!(board[2].user_id, CAROL);
    assert_eq!(
        board.iter().map(|entry| entry.rank).collect::<Vec<_>>(),
        [1, 2, 3]
    );
    let top = activity_stats::board(pool, GUILD, PETITBAC, ALICE, 1)
        .await
        .expect("top one");
    assert_eq!(top.len(), 1);
    let carol = activity_stats::standing_of(pool, GUILD, PETITBAC, CAROL)
        .await
        .expect("standing")
        .expect("carol ranked");
    assert_eq!(carol.rank, 3);
    let duel = activity_stats::board(pool, GUILD, CODENAMES, ALICE, 10)
        .await
        .expect("codenames board");
    assert_eq!(duel[0].user_id, ALICE);
    assert_eq!(duel[0].best_score, None);
    sqlx::query("DELETE FROM guild_members WHERE guild_id = 30 AND user_id = 3")
        .execute(pool)
        .await
        .expect("carol leaves");
    let after = activity_stats::board(pool, GUILD, PETITBAC, ALICE, 10)
        .await
        .expect("board after leave");
    assert_eq!(after.len(), 2, "a former member is not listed");
    assert!(activity_stats::standing_of(pool, OTHER, PETITBAC, BOB)
        .await
        .expect("other guild")
        .is_none());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn a_disabled_guild_writes_nothing_until_enabled_again() {
    let directory = scratch("disabled");
    let db = migrated_from_0052(&directory).await;
    let pool = &db.pool;
    activity_stats::set_enabled(pool, GUILD, false, 10)
        .await
        .expect("disable");
    assert!(!activity_stats::enabled(pool, GUILD).await.expect("flag"));
    assert!(activity_stats::enabled(pool, OTHER).await.expect("flag"));
    let skipped = activity_stats::record(
        pool,
        GUILD,
        PETITBAC,
        &[line(ALICE, true, Some(50)), line(BOB, false, Some(10))],
        20,
    )
    .await
    .expect("record");
    assert!(skipped.is_none());
    assert_eq!(count(pool, "SELECT COUNT(*) FROM activity_stats").await, 0);
    activity_stats::set_enabled(pool, GUILD, true, 30)
        .await
        .expect("enable");
    activity_stats::record(
        pool,
        GUILD,
        PETITBAC,
        &[line(ALICE, true, Some(50)), line(BOB, false, Some(10))],
        40,
    )
    .await
    .expect("record")
    .expect("enabled");
    assert_eq!(count(pool, "SELECT COUNT(*) FROM activity_stats").await, 2);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn an_admin_reset_clears_one_game_or_the_whole_guild_only() {
    let directory = scratch("reset");
    let db = migrated_from_0052(&directory).await;
    let pool = &db.pool;
    for (guild, game, users) in [
        (GUILD, PETITBAC, [ALICE, BOB]),
        (GUILD, CODENAMES, [ALICE, CAROL]),
        (OTHER, PETITBAC, [BOB, DAVE]),
    ] {
        activity_stats::record(
            pool,
            guild,
            game,
            &[
                line(users[0], true, Some(30)),
                line(users[1], false, Some(20)),
            ],
            5,
        )
        .await
        .expect("record")
        .expect("enabled");
    }
    assert_eq!(
        activity_stats::reset(pool, GUILD, Some(PETITBAC))
            .await
            .expect("reset one game"),
        2
    );
    assert_eq!(
        activity_stats::rows_of_guild(pool, GUILD)
            .await
            .expect("count"),
        2
    );
    assert_eq!(
        activity_stats::reset(pool, GUILD, None)
            .await
            .expect("reset guild"),
        2
    );
    assert_eq!(
        activity_stats::rows_of_guild(pool, GUILD)
            .await
            .expect("count"),
        0
    );
    assert_eq!(
        activity_stats::rows_of_guild(pool, OTHER)
            .await
            .expect("other guild untouched"),
        2
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn the_schema_keeps_stats_to_guilds_and_refuses_inconsistent_counts() {
    let directory = scratch("checks");
    let db = migrated_from_0052(&directory).await;
    let pool = &db.pool;
    let direct = GuildId::from_u64(9_999);
    assert!(
        activity_stats::record(
            pool,
            direct,
            PETITBAC,
            &[line(ALICE, true, Some(10)), line(BOB, false, Some(5))],
            1,
        )
        .await
        .is_err(),
        "a conversation id is not a guild: nothing is written"
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM activity_stats").await, 0);
    for sql in [
        "INSERT INTO activity_stats (guild_id, game_id, user_id, games_played, wins, best_score, updated_at) VALUES (30, 'app:1', 1, 1, 0, NULL, 1)",
        "INSERT INTO activity_stats (guild_id, game_id, user_id, games_played, wins, best_score, updated_at) VALUES (30, 'rcord:chess', 1, 1, 2, NULL, 1)",
        "INSERT INTO activity_stats (guild_id, game_id, user_id, games_played, wins, best_score, updated_at) VALUES (30, 'rcord:chess', 1, -1, 0, NULL, 1)",
        "INSERT INTO guild_activity_settings (guild_id, stats_enabled, updated_at) VALUES (30, 2, 1)",
    ] {
        assert!(sqlx::query(sql).execute(pool).await.is_err(), "{sql}");
    }
    db.pool.close().await;
    remove_scratch(&directory).await;
}
