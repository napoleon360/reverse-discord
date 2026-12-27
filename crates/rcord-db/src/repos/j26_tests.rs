use super::instance::{self, AccountDeletion};
use super::users;
use crate::Db;
use rcord_proto::ids::UserId;
use rcord_proto::presence::CustomStatus;
use rcord_proto::social::UpdateProfileRequest;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const NOW: i64 = 1_800_000_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str =
    "INSERT INTO users (id, username, password_hash, custom_status) VALUES (1, 'alice', 'hash-a', '  En raid  ');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash, custom_status) VALUES (3, 'carol', 'hash-c', '   ');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j26-{name}-{}-{stamp}", std::process::id()));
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

async fn legacy_text(pool: &SqlitePool, id: UserId) -> Option<String> {
    let (value,) =
        sqlx::query_as::<_, (Option<String>,)>("SELECT custom_status FROM users WHERE id = ?")
            .bind(id.as_u64() as i64)
            .fetch_one(pool)
            .await
            .expect("legacy column");
    value
}

async fn migrated_from_0024(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 24)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0024");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0024 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0025 on a 0024 database")
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(HISTORY)
        .execute(&db.pool)
        .await
        .expect("seeded users");
    db
}

fn status(text: Option<&str>, emoji: Option<&str>, expires_at: Option<i64>) -> CustomStatus {
    CustomStatus {
        text: text.map(str::to_string),
        emoji: emoji.map(str::to_string),
        expires_at,
    }
}

#[tokio::test]
async fn migration_0025_moves_the_old_status_text_into_the_structured_columns() {
    let directory = scratch("migration");
    let db = migrated_from_0024(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 75);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        75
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
            .any(|name| name.starts_with("pre-migration-0024-to-0075-")),
        "{copies:?}"
    );
    assert_eq!(
        users::custom_status(pool, ALICE).await.expect("alice"),
        Some(status(Some("En raid"), None, None))
    );
    assert_eq!(users::custom_status(pool, BOB).await.expect("bob"), None);
    assert_eq!(
        users::custom_status(pool, CAROL).await.expect("carol"),
        None
    );
    for refused in [
        "UPDATE users SET custom_status_text = '' WHERE id = 2",
        "UPDATE users SET custom_status_text = substr(replace(hex(zeroblob(129)), '0', 'a'), 1, 129) WHERE id = 2",
        "UPDATE users SET custom_status_emoji = substr(replace(hex(zeroblob(33)), '0', 'x'), 1, 33) WHERE id = 2",
        "UPDATE users SET custom_status_expires_at = 0 WHERE id = 2",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }
    assert!(sqlx::query("UPDATE users SET custom_status_text = substr(replace(hex(zeroblob(128)), '0', 'a'), 1, 128) WHERE id = 2")
        .execute(pool)
        .await
        .is_ok());
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM sqlite_master WHERE name = 'idx_users_custom_status_expiry'"
        )
        .await,
        1
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn custom_statuses_round_trip_keep_the_profile_text_in_step_and_expire() {
    let db = seeded().await;
    let pool = &db.pool;
    let raid = status(Some("En raid"), Some("🎮"), Some(NOW + 1_800));
    assert!(users::set_custom_status(pool, BOB, Some(&raid))
        .await
        .expect("set"));
    assert_eq!(
        users::custom_status(pool, BOB).await.expect("read"),
        Some(raid.clone())
    );
    assert_eq!(legacy_text(pool, BOB).await.as_deref(), Some("En raid"));
    let profile = users::find_by_id(pool, BOB)
        .await
        .expect("profile")
        .expect("bob");
    assert_eq!(profile.custom_status, None, "a shared card carries no text");
    let own = users::with_own_status(pool, profile)
        .await
        .expect("own card");
    assert_eq!(own.custom_status.as_deref(), Some("En raid"));

    let emoji_only = status(None, Some("🎧"), None);
    assert!(users::set_custom_status(pool, CAROL, Some(&emoji_only))
        .await
        .expect("emoji only"));
    assert_eq!(legacy_text(pool, CAROL).await, None);
    assert_eq!(
        users::custom_status(pool, CAROL).await.expect("carol"),
        Some(emoji_only)
    );

    assert!(users::expire_custom_statuses(pool, NOW)
        .await
        .expect("nothing due")
        .is_empty());
    let expired = users::expire_custom_statuses(pool, NOW + 1_800)
        .await
        .expect("due");
    assert_eq!(expired, vec![BOB]);
    assert_eq!(
        users::custom_status(pool, BOB).await.expect("cleared"),
        None
    );
    assert_eq!(legacy_text(pool, BOB).await, None);
    assert!(users::custom_status(pool, CAROL)
        .await
        .expect("kept")
        .is_some());

    assert!(users::set_custom_status(pool, BOB, Some(&raid))
        .await
        .expect("again"));
    let patch = UpdateProfileRequest {
        custom_status: Some(Some("Au travail".into())),
        ..UpdateProfileRequest::default()
    };
    let updated = users::update_profile(pool, BOB, &patch)
        .await
        .expect("profile patch")
        .expect("bob");
    assert_eq!(updated.custom_status, None);
    assert_eq!(legacy_text(pool, BOB).await.as_deref(), Some("Au travail"));
    assert_eq!(
        users::custom_status(pool, BOB).await.expect("patched"),
        Some(status(Some("Au travail"), Some("🎮"), None))
    );
    let untouched = UpdateProfileRequest {
        bio: Some(Some("bio".into())),
        ..UpdateProfileRequest::default()
    };
    users::update_profile(pool, BOB, &untouched)
        .await
        .expect("bio patch");
    assert_eq!(
        users::custom_status(pool, BOB).await.expect("unchanged"),
        Some(status(Some("Au travail"), Some("🎮"), None))
    );

    assert!(users::set_custom_status(pool, ALICE, None)
        .await
        .expect("clear"));
    assert_eq!(
        users::custom_status(pool, ALICE).await.expect("alice"),
        None
    );
    assert_eq!(legacy_text(pool, ALICE).await, None);

    let deleted = instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", NOW)
        .await
        .expect("delete account");
    assert!(matches!(deleted, AccountDeletion::Deleted(_)));
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM users WHERE id = 2 AND (custom_status_text IS NOT NULL OR custom_status_emoji IS NOT NULL OR custom_status_expires_at IS NOT NULL)"
        )
        .await,
        0
    );
    assert!(!users::set_custom_status(pool, BOB, Some(&raid))
        .await
        .expect("deleted account"));
}
