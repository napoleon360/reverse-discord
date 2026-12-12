use super::activity_apps::{self, ActivityConfig};
use crate::Db;
use rcord_proto::activity::ActivityApproval;
use rcord_proto::ids::{ApplicationId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ADMIN: UserId = UserId::from_u64(1);
const GAME: ApplicationId = ApplicationId::from_u64(500);
const OTHER: ApplicationId = ApplicationId::from_u64(501);
const URL: &str = "https://games.example/play/";
const MOVED: &str = "https://games.example/v2/";

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0050: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (5, 'jeu~000005', '!', 1);
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (6, 'autre~000006', '!', 1);
     INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, created_at)
         VALUES (500, 2, 'Jeu', 'Un jeu', 5, 'hash-jeu', 1);
     INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, created_at)
         VALUES (501, 2, 'Autre', '', 6, 'hash-autre', 2);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j52-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0050(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 50)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0050");
    sqlx::raw_sql(ROWS_AT_0050)
        .execute(&old_pool)
        .await
        .expect("rows at 0050");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0051 on a 0050 database")
}

fn config(entry_url: Option<&str>, enabled: bool) -> ActivityConfig<'_> {
    ActivityConfig {
        entry_url,
        description: "Parties rapides",
        max_players: 4,
        enabled,
    }
}

#[tokio::test]
async fn migration_0051_adds_a_disabled_activity_to_existing_applications() {
    let directory = scratch("migration");
    let db = migrated_from_0050(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 60);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        60
    );
    let record = activity_apps::get(pool, GAME)
        .await
        .expect("read")
        .expect("application kept");
    assert_eq!(record.name, "Jeu");
    assert_eq!(record.entry_url, None);
    assert_eq!(record.description, "");
    assert_eq!(record.max_players, 8);
    assert!(!record.enabled);
    assert_eq!(record.approval, ActivityApproval::None);
    assert!(!record.mountable());
    assert!(activity_apps::mountable(pool, 32)
        .await
        .expect("mountable")
        .is_empty());
    let backups = directory.join(crate::pool::BACKUP_DIR);
    let copies = std::fs::read_dir(&backups)
        .expect("backups directory")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("pre-migration-0050-to-0060-")
        })
        .count();
    assert_eq!(copies, 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn the_schema_refuses_clear_text_fragments_and_out_of_range_values() {
    let directory = scratch("checks");
    let db = migrated_from_0050(&directory).await;
    let pool = &db.pool;
    for refused in [
        "UPDATE applications SET activity_entry_url = 'http://games.example/' WHERE id = 500",
        "UPDATE applications SET activity_entry_url = 'https://games.example/#token' WHERE id = 500",
        "UPDATE applications SET activity_entry_url = 'javascript:alert(1)' WHERE id = 500",
        "UPDATE applications SET activity_max_players = 0 WHERE id = 500",
        "UPDATE applications SET activity_max_players = 26 WHERE id = 500",
        "UPDATE applications SET activity_enabled = 2 WHERE id = 500",
        "UPDATE applications SET activity_approval = 'trusted' WHERE id = 500",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }
    let long = format!("https://games.example/{}", "a".repeat(600));
    assert!(
        sqlx::query("UPDATE applications SET activity_entry_url = ? WHERE id = 500")
            .bind(&long)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE applications SET activity_entry_url = ? WHERE id = 500")
            .bind(URL)
            .execute(pool)
            .await
            .is_ok()
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn an_activity_is_mountable_only_enabled_and_approved_for_its_exact_url() {
    let directory = scratch("approval");
    let db = migrated_from_0050(&directory).await;
    let pool = &db.pool;

    let (before, drafted) = activity_apps::configure(pool, GAME, &config(Some(URL), false))
        .await
        .expect("draft")
        .expect("application");
    assert_eq!(before.entry_url, None);
    assert_eq!(drafted.approval, ActivityApproval::None);
    assert!(!drafted.enabled);
    assert!(activity_apps::review(pool, GAME, true, ADMIN, 10)
        .await
        .expect("review of a disabled activity")
        .is_none());

    let (_, requested) = activity_apps::configure(pool, GAME, &config(Some(URL), true))
        .await
        .expect("request")
        .expect("application");
    assert_eq!(requested.approval, ActivityApproval::Pending);
    assert!(!requested.mountable());
    assert!(activity_apps::mountable(pool, 32)
        .await
        .expect("pending is not mountable")
        .is_empty());
    let listed = activity_apps::reviewable(pool, 32).await.expect("queue");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].application_id, GAME);

    let approved = activity_apps::review(pool, GAME, true, ADMIN, 20)
        .await
        .expect("approve")
        .expect("application");
    assert_eq!(approved.approval, ActivityApproval::Approved);
    assert_eq!(approved.approved_url.as_deref(), Some(URL));
    assert_eq!(approved.reviewed_at, Some(20));
    assert!(approved.mountable());
    let mounted = activity_apps::mountable(pool, 32).await.expect("mountable");
    assert_eq!(mounted.len(), 1);
    assert_eq!(mounted[0].entry_url.as_deref(), Some(URL));
    assert_eq!(mounted[0].max_players, 4);

    let (_, paused) = activity_apps::configure(pool, GAME, &config(Some(URL), false))
        .await
        .expect("pause")
        .expect("application");
    assert_eq!(paused.approval, ActivityApproval::Approved);
    assert!(!paused.mountable());
    assert!(activity_apps::mountable(pool, 32)
        .await
        .expect("paused")
        .is_empty());
    let (_, resumed) = activity_apps::configure(pool, GAME, &config(Some(URL), true))
        .await
        .expect("resume")
        .expect("application");
    assert!(resumed.mountable());

    let (previous, moved) = activity_apps::configure(pool, GAME, &config(Some(MOVED), true))
        .await
        .expect("move")
        .expect("application");
    assert!(previous.mountable());
    assert_eq!(moved.approval, ActivityApproval::Pending);
    assert_eq!(moved.approved_url, None);
    assert_eq!(moved.reviewed_at, None);
    assert!(!moved.mountable());
    assert!(activity_apps::mountable(pool, 32)
        .await
        .expect("a new url needs a new review")
        .is_empty());

    let rejected = activity_apps::review(pool, GAME, false, ADMIN, 30)
        .await
        .expect("reject")
        .expect("application");
    assert_eq!(rejected.approval, ActivityApproval::Rejected);
    assert_eq!(rejected.approved_url, None);
    let (_, insisted) = activity_apps::configure(pool, GAME, &config(Some(MOVED), true))
        .await
        .expect("same url again")
        .expect("application");
    assert_eq!(insisted.approval, ActivityApproval::Rejected);
    assert_eq!(insisted.reviewed_at, Some(30));

    let (_, cleared) = activity_apps::configure(pool, GAME, &config(None, true))
        .await
        .expect("clear")
        .expect("application");
    assert_eq!(cleared.entry_url, None);
    assert!(!cleared.enabled);
    assert_eq!(cleared.approval, ActivityApproval::None);
    assert!(activity_apps::reviewable(pool, 32)
        .await
        .expect("queue")
        .is_empty());
    assert!(
        activity_apps::configure(pool, ApplicationId::from_u64(999), &config(None, false))
            .await
            .expect("unknown")
            .is_none()
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn a_disabled_or_deleted_owner_takes_the_activity_out_of_the_mountable_list() {
    let directory = scratch("owner");
    let db = migrated_from_0050(&directory).await;
    let pool = &db.pool;
    for id in [GAME, OTHER] {
        activity_apps::configure(pool, id, &config(Some(URL), true))
            .await
            .expect("request")
            .expect("application");
        activity_apps::review(pool, id, true, ADMIN, 5)
            .await
            .expect("approve")
            .expect("application");
    }
    assert_eq!(
        activity_apps::mountable(pool, 32)
            .await
            .expect("both")
            .len(),
        2
    );
    assert_eq!(
        activity_apps::mountable(pool, 1)
            .await
            .expect("capped")
            .len(),
        1
    );
    sqlx::query("UPDATE users SET is_disabled = 1 WHERE id = 2")
        .execute(pool)
        .await
        .expect("disable the owner");
    assert!(activity_apps::mountable(pool, 32)
        .await
        .expect("none")
        .is_empty());
    assert!(activity_apps::reviewable(pool, 32)
        .await
        .expect("none")
        .is_empty());
    db.pool.close().await;
    remove_scratch(&directory).await;
}
