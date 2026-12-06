use super::activity_results;
use crate::Db;
use rcord_proto::activity::GameResult;
use rcord_proto::ids::{ChannelId, GuildId, Snowflake};
use serde_json::json;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0051: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j53a-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0051(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 51)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0051");
    sqlx::raw_sql(ROWS_AT_0051)
        .execute(&old_pool)
        .await
        .expect("rows at 0051");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0052 on a 0051 database")
}

fn result(id: u64, summary: serde_json::Value) -> GameResult {
    GameResult {
        result_id: Snowflake::from_u64(id),
        session_id: Snowflake::from_u64(900),
        activity_id: "rcord:chess".into(),
        channel_id: ChannelId::from_u64(40),
        guild_id: Some(GuildId::from_u64(30)),
        summary,
        created_at: 1_796_569_000,
    }
}

#[tokio::test]
async fn migration_0052_adds_an_empty_results_table_and_keeps_the_rows() {
    let directory = scratch("migration");
    let db = migrated_from_0051(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 52);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        52
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM users").await, 2);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM activity_results").await,
        0
    );
    let backups = directory.join(crate::pool::BACKUP_DIR);
    let copies = std::fs::read_dir(&backups)
        .expect("backups directory")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("pre-migration-0051-to-0052-")
        })
        .count();
    assert_eq!(copies, 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn a_result_is_stored_whole_and_read_back() {
    let directory = scratch("roundtrip");
    let db = migrated_from_0051(&directory).await;
    let pool = &db.pool;
    let summary = json!({
        "kind": "chess",
        "winner": "1",
        "reason": "checkmate",
        "score": [2, 0],
        "record": { "sans": ["e4", "e5", "Bc4", "Nc6", "Qh5", "Nf6", "Qxf7#"] }
    });
    let stored = result(77, summary.clone());
    activity_results::insert(pool, &stored)
        .await
        .expect("insert");
    let read = activity_results::get(pool, Snowflake::from_u64(77))
        .await
        .expect("read")
        .expect("found");
    assert_eq!(read, stored);
    assert_eq!(read.summary, summary);
    let mut direct = result(78, json!({ "kind": "connect4" }));
    direct.guild_id = None;
    direct.activity_id = "rcord:connect4".into();
    activity_results::insert(pool, &direct)
        .await
        .expect("dm result");
    assert_eq!(
        activity_results::get(pool, Snowflake::from_u64(78))
            .await
            .expect("read")
            .and_then(|found| found.guild_id),
        None
    );
    assert!(activity_results::get(pool, Snowflake::from_u64(79))
        .await
        .expect("read")
        .is_none());
    assert!(
        activity_results::insert(pool, &stored).await.is_err(),
        "an id is used once"
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn the_schema_refuses_foreign_activities_and_malformed_summaries() {
    let directory = scratch("checks");
    let db = migrated_from_0051(&directory).await;
    let pool = &db.pool;
    let long = format!("'{{\"pad\":\"{}\"}}'", "a".repeat(50_000));
    for (activity, summary) in [
        ("'app:123'", "'{}'"),
        ("'rcord:chess'", "'not json'"),
        ("'rcord:chess'", "'[1, 2]'"),
        ("'rcord:chess'", long.as_str()),
    ] {
        let sql = format!(
            "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
             VALUES (5, 1, {activity}, 2, NULL, {summary}, 1)"
        );
        assert!(
            sqlx::query(&sql).execute(pool).await.is_err(),
            "{activity} {summary:.40}"
        );
    }
    assert!(sqlx::query(
        "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         VALUES (6, 1, 'rcord:connect4', 2, NULL, '{}', -1)"
    )
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query(
        "INSERT INTO activity_results (id, session_id, activity_id, channel_id, guild_id, summary, created_at)
         VALUES (7, 1, 'rcord:connect4', 2, NULL, '{}', 1)"
    )
    .execute(pool)
    .await
    .is_ok());
    db.pool.close().await;
    remove_scratch(&directory).await;
}
