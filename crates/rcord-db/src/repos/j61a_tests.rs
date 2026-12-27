use super::instance;
use super::voice_places::{self, KeptPlace};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, SessionId, UserId};
use rcord_proto::voice::VoiceTarget;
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

static ALL: Migrator = sqlx::migrate!("./migrations");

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

const MORE_PLACES: &str =
    "INSERT INTO sessions (id, user_id, token_hash, created_at, last_seen_at, expires_at) VALUES (6, 2, 'bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb', 1, 1, 1900000000);
     INSERT INTO sessions (id, user_id, token_hash, created_at, last_seen_at, expires_at, revoked) VALUES (7, 1, 'cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc', 1, 1, 1900000000, 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (22, 10, 'Autre', 'voice', 2);
     INSERT INTO dm_channels (id, is_group) VALUES (30, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (30, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (30, 2);";

pub(super) fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j61a-{name}-{}-{stamp}", std::process::id()));
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

pub(super) fn url_of(path: &Path) -> String {
    format!(
        "sqlite://{}?mode=rwc",
        path.to_string_lossy().replace('\\', "/")
    )
}

pub(super) async fn opened(path: &Path) -> SqlitePool {
    let options = SqliteConnectOptions::from_str(&url_of(path))
        .expect("connection options")
        .foreign_keys(true);
    SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database")
}

pub(super) async fn texts(pool: &SqlitePool, sql: &str) -> Vec<String> {
    sqlx::query_scalar::<_, String>(sql)
        .fetch_all(pool)
        .await
        .expect(sql)
}

pub(super) async fn contents(pool: &SqlitePool) -> Vec<String> {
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

pub(super) fn up_to(version: i64) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            ALL.iter()
                .filter(|migration| migration.version <= version)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    }
}

#[tokio::test]
async fn migration_0070_adds_the_departures_to_a_copy_and_changes_nothing_else() {
    let directory = scratch("migration-0070");
    let (origin, copy) = (directory.join("origin.db"), directory.join("copy.db"));
    let old = opened(&origin).await;
    up_to(69).run(&old).await.expect("schema 0069");
    sqlx::raw_sql(ROWS_AT_0069)
        .execute(&old)
        .await
        .expect("rows at 0069");
    let expected = contents(&old).await;
    assert!(expected.iter().any(|row| row.contains("un message gardé")));
    instance::snapshot_into(&old, &copy).await.expect("a copy");
    let migrated = opened(&copy).await;
    up_to(70)
        .run(&migrated)
        .await
        .expect("migration 0070 on a copy at 0069");
    let pool = &migrated;
    assert_eq!(contents(pool).await, expected);
    let departures = "SELECT CAST(user_id AS TEXT) FROM voice_departures";
    assert!(texts(pool, departures).await.is_empty());
    assert_eq!(
        texts(
            pool,
            "SELECT name FROM pragma_table_info('voice_departures')"
        )
        .await,
        ["user_id", "left_at"]
    );
    migrated.close().await;
    let again = opened(&copy).await;
    up_to(70).run(&again).await.expect("a second start");
    assert_eq!(contents(&again).await, expected);
    assert_eq!(contents(&old).await, expected);
    old.close().await;
    again.close().await;
    let _ = std::fs::remove_dir_all(&directory);
}

#[tokio::test]
async fn a_kept_place_is_one_row_per_account_and_goes_with_what_it_names() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    sqlx::raw_sql(ROWS_AT_0069)
        .execute(pool)
        .await
        .expect("rows");
    sqlx::raw_sql(MORE_PLACES)
        .execute(pool)
        .await
        .expect("rows");
    let stored = async || voice_places::all(pool).await.expect("places");
    let room = |channel_id| VoiceTarget::Guild {
        guild_id: GuildId::from_u64(10),
        channel_id: ChannelId::from_u64(channel_id),
    };
    let kept = |session: u64, target| KeptPlace {
        session_id: SessionId::from_u64(session),
        target,
        answered: false,
    };
    let call = KeptPlace {
        answered: true,
        ..kept(6, VoiceTarget::Dm(ChannelId::from_u64(30)))
    };
    voice_places::store(
        pool,
        &[
            (ALICE, Some(kept(5, room(21)))),
            (BOB, Some(call)),
            (NOBODY, Some(kept(5, room(21)))),
        ],
    )
    .await
    .expect("an unknown account is left aside");
    assert_eq!(stored().await, [(ALICE, kept(5, room(21))), (BOB, call)]);
    for refused in [
        kept(6, room(21)),
        kept(7, room(21)),
        kept(5, room(99)),
        kept(5, VoiceTarget::Dm(ChannelId::from_u64(99))),
    ] {
        voice_places::store(pool, &[(ALICE, Some(refused))])
            .await
            .expect("a place that names nothing valid");
        assert_eq!(stored().await, [(BOB, call)], "{refused:?}");
    }
    let again = async || {
        let alice = (ALICE, Some(kept(5, room(22))));
        voice_places::store(pool, &[alice]).await.expect("a place");
        assert_eq!(stored().await.len(), 2);
    };
    again().await;
    voice_places::store(pool, &[(ALICE, None), (NOBODY, None)])
        .await
        .expect("an end");
    assert_eq!(stored().await, [(BOB, call)]);
    again().await;
    sqlx::raw_sql("DELETE FROM channels WHERE id = 22")
        .execute(pool)
        .await
        .expect("a deleted channel");
    assert_eq!(stored().await, [(BOB, call)]);
    instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", NOW)
        .await
        .expect("deletion");
    assert_eq!(stored().await, []);
    voice_places::store(pool, &[(BOB, Some(call))])
        .await
        .expect("a deleted account is left aside");
    assert_eq!(stored().await, []);
}
