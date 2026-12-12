use super::sounds::{self, NewSound};
use crate::Db;
use rcord_proto::ids::{GuildId, Snowflake, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const HQ: GuildId = GuildId::from_u64(100);
const ANNEX: GuildId = GuildId::from_u64(200);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash, presence_status) VALUES (1, 'alice', 'hash-a', 'dnd');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (200, 'Annexe', 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (200, 2);
     INSERT INTO channels (id, guild_id, name, kind) VALUES (110, 100, 'general', 'text');
     INSERT INTO channels (id, guild_id, name, kind) VALUES (111, 100, 'vocal', 'voice');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (500, 110, 2, 'bonjour');
     INSERT INTO audit_logs (id, guild_id, actor_id, target_id, action_type) VALUES (700, 100, 1, 2, 'member_kick');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-soundboard-{name}-{}-{stamp}",
        std::process::id()
    ));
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
    let (value,) = sqlx::query_as::<_, (i64,)>(sql)
        .fetch_one(pool)
        .await
        .expect(sql);
    value
}

fn clip<'a>(id: u64, guild_id: GuildId, name: &'a str, stored_name: &'a str) -> NewSound<'a> {
    NewSound {
        id: Snowflake::from_u64(id),
        guild_id,
        name,
        emoji: Some("🎺"),
        uploader_id: ALICE,
        stored_name,
        duration_ms: 1_250,
        volume: 0.8,
    }
}

#[tokio::test]
async fn migration_0015_replays_on_a_populated_0014_database() {
    let directory = scratch("migration");
    let database = directory.join("rcord.db");
    let options = SqliteConnectOptions::from_str(&url_of(&database))
        .expect("connection options")
        .foreign_keys(true);
    let legacy_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("file database");
    let legacy = Migrator {
        migrations: Cow::Owned(
            LEGACY
                .iter()
                .filter(|migration| migration.version <= 14)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0014");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0014 database");
    assert_eq!(
        count(
            &legacy_pool,
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'guild_sounds'"
        )
        .await,
        0
    );
    legacy_pool.close().await;

    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0015 on a 0014 database");
    let pool = &db.pool;
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        60
    );
    assert_eq!(crate::pool::latest_migration(), 60);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM guild_sounds").await, 0);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM messages").await, 1);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM audit_logs").await, 1);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM users WHERE presence_status = 'dnd'"
        )
        .await,
        1
    );
    let stored = sounds::insert(pool, &clip(900, HQ, "Klaxon", "900.ogg"), 48)
        .await
        .expect("insert")
        .expect("below the cap");
    assert_eq!(stored.name, "Klaxon");
    assert_eq!(stored.emoji.as_deref(), Some("🎺"));
    assert_eq!(stored.duration_ms, 1_250);
    assert!((stored.volume - 0.8).abs() < f64::EPSILON);
    assert!(stored.created_at > 0);
    for refused in [
        "INSERT INTO guild_sounds (id, guild_id, name, uploader_id, stored_name, duration_ms) VALUES (901, 100, '', 1, '901.ogg', 100)",
        "INSERT INTO guild_sounds (id, guild_id, name, uploader_id, stored_name, duration_ms) VALUES (902, 100, 'Trop long', 1, '902.ogg', 5001)",
        "INSERT INTO guild_sounds (id, guild_id, name, uploader_id, stored_name, duration_ms, volume) VALUES (903, 100, 'Fort', 1, '903.ogg', 100, 1.5)",
        "INSERT INTO guild_sounds (id, guild_id, name, uploader_id, stored_name, duration_ms) VALUES (904, 100, 'Double', 1, '900.ogg', 100)",
        "INSERT INTO guild_sounds (id, guild_id, name, uploader_id, stored_name, duration_ms) VALUES (905, 999, 'Orphelin', 1, '905.ogg', 100)",
        "INSERT INTO guild_sounds (id, guild_id, name, emoji, uploader_id, stored_name, duration_ms) VALUES (906, 100, 'Emoji', '12345678901234567', 1, '906.ogg', 100)",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }

    let backups: Vec<PathBuf> = std::fs::read_dir(directory.join(crate::pool::BACKUP_DIR))
        .expect("backup directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    assert_eq!(backups.len(), 1);
    let name = backups[0]
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    assert!(name.is_some_and(|n| n.starts_with("pre-migration-0014-to-0060-")));
    let saved = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::from_str(&url_of(&backups[0])).expect("backup options"))
        .await
        .expect("backup database");
    assert_eq!(
        count(&saved, "SELECT MAX(version) FROM _sqlx_migrations").await,
        14
    );
    assert_eq!(
        count(
            &saved,
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'guild_sounds'"
        )
        .await,
        0
    );
    saved.close().await;
    db.pool.close().await;

    let reopened = Db::connect(&url_of(&database))
        .await
        .expect("reopened database");
    assert_eq!(
        sounds::list(&reopened.pool, HQ).await.expect("list").len(),
        1
    );
    assert_eq!(
        std::fs::read_dir(directory.join(crate::pool::BACKUP_DIR))
            .expect("backup directory")
            .count(),
        1
    );
    reopened.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn guild_sounds_are_capped_listed_deleted_and_follow_their_guild() {
    let pool = Db::connect("sqlite::memory:")
        .await
        .expect("in-memory database")
        .pool;
    sqlx::raw_sql(HISTORY)
        .execute(&pool)
        .await
        .expect("history");
    let names = ["a.ogg", "b.mp3", "c.wav"];
    for (offset, stored_name) in names.iter().enumerate() {
        let inserted = sounds::insert(&pool, &clip(910 + offset as u64, HQ, "Son", stored_name), 3)
            .await
            .expect("insert");
        assert!(inserted.is_some());
    }
    assert!(sounds::insert(&pool, &clip(913, HQ, "Son", "d.ogg"), 3)
        .await
        .expect("insert")
        .is_none());
    assert_eq!(sounds::count(&pool, HQ).await.expect("count"), 3);
    let annex = NewSound {
        uploader_id: BOB,
        emoji: None,
        ..clip(920, ANNEX, "Annexe", "e.ogg")
    };
    let other = sounds::insert(&pool, &annex, 3)
        .await
        .expect("insert")
        .expect("another guild has its own cap");
    assert_eq!(other.emoji, None);
    assert_eq!(other.uploader_id, BOB);

    let listed = sounds::list(&pool, HQ).await.expect("list");
    assert_eq!(
        listed
            .iter()
            .map(|sound| sound.stored_name.as_str())
            .collect::<Vec<_>>(),
        names
    );
    assert!(sounds::find(&pool, ANNEX, Snowflake::from_u64(910))
        .await
        .expect("find")
        .is_none());
    let removed = sounds::delete(&pool, HQ, Snowflake::from_u64(911))
        .await
        .expect("delete")
        .expect("deleted");
    assert_eq!(removed.stored_name, "b.mp3");
    assert!(sounds::delete(&pool, HQ, Snowflake::from_u64(911))
        .await
        .expect("delete")
        .is_none());
    assert!(sounds::delete(&pool, ANNEX, Snowflake::from_u64(910))
        .await
        .expect("delete")
        .is_none());
    let everything = sounds::stored_names(&pool).await.expect("stored names");
    assert_eq!(everything.len(), 3);
    assert!(everything.contains("e.ogg") && !everything.contains("b.mp3"));
    assert_eq!(
        sounds::stored_names_in_guild(&pool, HQ)
            .await
            .expect("guild names"),
        ["a.ogg", "c.wav"]
    );

    sqlx::query("DELETE FROM guilds WHERE id = ?")
        .bind(HQ.as_u64() as i64)
        .execute(&pool)
        .await
        .expect("guild deleted");
    assert!(sounds::list(&pool, HQ).await.expect("list").is_empty());
    assert_eq!(sounds::list(&pool, ANNEX).await.expect("list").len(), 1);
}
