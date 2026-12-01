use super::preferences::{self, SettingsUpdate, UpdateOutcome};
use crate::Db;
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::preferences::{Theme, UiPreferences};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Atelier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO user_ui_preferences (user_id, theme, font_scale, guild_folders_json, updated_at)
         VALUES (1, 'light', 110, '[{\"id\":4,\"guild_ids\":[\"100\"]}]', 77);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j29-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0027(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 27)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0027");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0027 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0028 on a 0027 database")
}

async fn save(pool: &SqlitePool, user: UserId, ui: &UiPreferences, now: i64) {
    assert_eq!(
        preferences::update(
            pool,
            user,
            SettingsUpdate {
                ui: Some(ui),
                notifications: &[],
                reset: &[],
                now,
            },
        )
        .await
        .expect("preferences saved"),
        UpdateOutcome::Applied
    );
}

#[tokio::test]
async fn migration_0028_adds_empty_user_volumes_and_keeps_existing_preferences() {
    let directory = scratch("migration");
    let db = migrated_from_0027(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 45);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        45
    );
    let copies: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok())
                .map(|entry| entry.file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(
        copies
            .iter()
            .any(|name| name.starts_with("pre-migration-0027-to-0045-")),
        "{copies:?}"
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_ui_preferences WHERE user_volumes_json = '{}' AND updated_at > 0"
        )
        .await,
        1
    );
    let kept = preferences::ui(pool, ALICE)
        .await
        .expect("alice preferences");
    assert_eq!(kept.theme, Theme::Light);
    assert_eq!(kept.font_scale, 110);
    assert_eq!(kept.updated_at, Some(77));
    assert_eq!(kept.guild_folders.len(), 1);
    assert_eq!(
        kept.guild_folders[0].guild_ids,
        vec![GuildId::from_u64(100)]
    );
    assert!(kept.user_volumes.is_empty());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn user_volumes_survive_a_round_trip_and_a_corrupted_column_reads_as_empty() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(HISTORY)
        .execute(&db.pool)
        .await
        .expect("seeded history");
    let pool = &db.pool;
    let mut chosen = preferences::ui(pool, ALICE)
        .await
        .expect("alice preferences");
    chosen.user_volumes = BTreeMap::from([(BOB, 150), (CAROL, 0)]);
    save(pool, ALICE, &chosen, 900).await;
    let read = preferences::ui(pool, ALICE)
        .await
        .expect("saved preferences");
    assert_eq!(read.user_volumes, chosen.user_volumes);
    assert_eq!(read.theme, Theme::Light);
    assert_eq!(read.updated_at, Some(900));
    let stored: (String,) =
        sqlx::query_as("SELECT user_volumes_json FROM user_ui_preferences WHERE user_id = 1")
            .fetch_one(pool)
            .await
            .expect("stored volumes");
    assert_eq!(stored.0, "{\"2\":150,\"3\":0}");
    let fresh = UiPreferences {
        user_volumes: BTreeMap::from([(ALICE, 40)]),
        ..UiPreferences::default()
    };
    save(pool, BOB, &fresh, 901).await;
    assert_eq!(
        preferences::ui(pool, BOB).await.expect("bob").user_volumes,
        BTreeMap::from([(ALICE, 40)])
    );
    sqlx::query(
        "UPDATE user_ui_preferences SET user_volumes_json = 'pas du json' WHERE user_id = 1",
    )
    .execute(pool)
    .await
    .expect("corrupted column");
    let damaged = preferences::ui(pool, ALICE)
        .await
        .expect("damaged preferences");
    assert!(damaged.user_volumes.is_empty());
    assert_eq!(damaged.theme, Theme::Light);
    chosen.user_volumes.clear();
    save(pool, ALICE, &chosen, 902).await;
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_ui_preferences WHERE user_id = 1 AND user_volumes_json = '{}'"
        )
        .await,
        1
    );
}
