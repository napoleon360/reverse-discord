use super::{instance, voice_departures};
use crate::Db;
use rcord_proto::ids::UserId;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const NOBODY: UserId = UserId::from_u64(9);
const NOW: i64 = 1_900_000_000;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0069: &str =
    "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'hash-a');
     INSERT INTO users (id, username, username_canonical, password_hash) VALUES (2, 'bob', 'bob', 'hash-b');
     INSERT INTO sessions (id, user_id, token_hash, created_at, last_seen_at, expires_at) VALUES (5, 1, 'aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa', 1, 1, 1900000000);
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (21, 10, 'Vocal', 'voice', 1);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (90, 20, 1, 'un message gardé');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j61a-{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

fn url_of(path: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

async fn opened(path: &Path) -> SqlitePool {
    let options = SqliteConnectOptions::from_str(&url_of(path))
        .expect("connection options")
        .foreign_keys(true);
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database")
}

async fn texts(pool: &SqlitePool, sql: &str) -> Vec<String> {
    sqlx::query_scalar::<_, String>(sql)
        .fetch_all(pool)
        .await
        .expect(sql)
}

async fn contents(pool: &SqlitePool) -> Vec<String> {
    let schema = "SELECT type || ' ' || name || ' ' || COALESCE(sql, '') FROM sqlite_master
                  WHERE name <> 'voice_departures' ORDER BY type, name";
    let mut found = texts(pool, schema).await;
    let tables = "SELECT name FROM sqlite_master WHERE type = 'table'
                  AND name NOT IN ('voice_departures', '_sqlx_migrations')
                  AND sql NOT LIKE 'CREATE VIRTUAL%' ORDER BY name";
    for table in texts(pool, tables).await {
        let columns = texts(
            pool,
            &format!("SELECT 'quote(\"' || name || '\")' FROM pragma_table_info('{table}')"),
        )
        .await
        .join(" || '|' || ");
        let rows = format!("SELECT '{table}: ' || {columns} FROM \"{table}\" ORDER BY 1");
        found.extend(texts(pool, &rows).await);
    }
    found
}

#[tokio::test]
async fn migration_0070_adds_the_departures_to_a_copy_and_changes_nothing_else() {
    let directory = scratch("migration-0070");
    let (origin, copy) = (directory.join("origin.db"), directory.join("copy.db"));
    let old = opened(&origin).await;
    let before = Migrator {
        migrations: Cow::Owned(
            BEFORE
                .iter()
                .filter(|migration| migration.version <= 69)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old).await.expect("schema 0069");
    sqlx::raw_sql(ROWS_AT_0069)
        .execute(&old)
        .await
        .expect("rows at 0069");
    let expected = contents(&old).await;
    assert!(expected.iter().any(|row| row.contains("un message gardé")));
    instance::snapshot_into(&old, &copy).await.expect("a copy");
    let db = Db::connect(&url_of(&copy))
        .await
        .expect("migration 0070 on a copy at 0069");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 70);
    assert_eq!(contents(pool).await, expected);
    assert_eq!(voice_departures::all(pool).await.expect("departures"), []);
    assert_eq!(
        texts(
            pool,
            "SELECT name FROM pragma_table_info('voice_departures')"
        )
        .await,
        ["user_id", "left_at"]
    );
    db.rights.close().await;
    db.pool.close().await;
    let again = Db::connect(&url_of(&copy)).await.expect("a second start");
    assert_eq!(contents(&again.pool).await, expected);
    assert_eq!(contents(&old).await, expected);
    old.close().await;
    again.rights.close().await;
    again.pool.close().await;
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn a_departure_is_one_row_per_account_and_goes_with_it() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    sqlx::raw_sql(ROWS_AT_0069)
        .execute(pool)
        .await
        .expect("rows");
    let stored = async || voice_departures::all(pool).await.expect("departures");
    let changes = [
        (ALICE, Some(NOW)),
        (BOB, Some(NOW + 1)),
        (NOBODY, Some(NOW)),
    ];
    voice_departures::store(pool, &changes)
        .await
        .expect("an unknown account is left aside");
    assert_eq!(stored().await, [(ALICE, NOW), (BOB, NOW + 1)]);
    voice_departures::store(
        pool,
        &[(ALICE, Some(NOW + 60)), (BOB, None), (NOBODY, None)],
    )
    .await
    .expect("changes");
    assert_eq!(stored().await, [(ALICE, NOW + 60)]);
    voice_departures::store(pool, &[(BOB, Some(NOW))])
        .await
        .expect("a departure");
    instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", NOW)
        .await
        .expect("deletion");
    assert_eq!(stored().await, [(ALICE, NOW + 60)]);
    voice_departures::store(pool, &[(BOB, Some(NOW + 2))])
        .await
        .expect("a deleted account is left aside");
    assert_eq!(stored().await, [(ALICE, NOW + 60)]);
}
