use super::system::{self, NewAnnouncement, Slot};
use super::{dms, preferences, users};
use crate::Db;
use rcord_proto::ids::{ChannelId, MessageId, Snowflake, UserId};
use rcord_proto::system::{
    AnnouncementSeverity, SystemNoticeKind, SYSTEM_FALLBACK_USERNAME, SYSTEM_PASSWORD_HASH,
    SYSTEM_USERNAME,
};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const SYSTEM: UserId = UserId::from_u64(50);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO user_ui_preferences (user_id, updated_at) VALUES (1, 10);
     INSERT INTO dm_channels (id, is_group) VALUES (500, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (500, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (500, 2);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (600, 500, 1, 'avant le compte officiel');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j33-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0031(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 31)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0031");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0031 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0032 on a 0031 database")
}

fn slot(user_id: UserId, dm: u64, message: u64) -> Slot {
    Slot {
        user_id,
        new_dm_id: ChannelId::from_u64(dm),
        message_id: MessageId::from_u64(message),
    }
}

#[tokio::test]
async fn migration_0032_adds_the_system_columns_with_safe_defaults() {
    let directory = scratch("migration");
    let db = migrated_from_0031(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 46);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        46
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
            .any(|name| name.starts_with("pre-migration-0031-to-0046-")),
        "{copies:?}"
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM users WHERE is_system = 0").await,
        2
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE system_notice_kind IS NULL"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            pool,
            "SELECT receive_system_announcements FROM user_ui_preferences WHERE user_id = 1"
        )
        .await,
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM system_announcements").await,
        0
    );
    assert!(
        sqlx::query("UPDATE dm_messages SET system_notice_kind = 'html' WHERE id = 600")
            .execute(pool)
            .await
            .is_err()
    );
    assert!(sqlx::query("UPDATE users SET is_system = 2 WHERE id = 1")
        .execute(pool)
        .await
        .is_err());
    let kept = dms::get(pool, ChannelId::from_u64(500))
        .await
        .expect("dm")
        .expect("kept");
    assert!(!kept.is_system_dm);
    let ui = preferences::ui(pool, ALICE).await.expect("ui");
    assert!(ui.receive_system_announcements);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn the_system_account_is_seeded_once_never_adopts_a_human_and_stays_locked() {
    let directory = scratch("seed");
    let db = migrated_from_0031(&directory).await;
    let pool = &db.pool;
    let first = system::ensure_account(pool, SYSTEM).await.expect("seed");
    assert!(first.created);
    assert_eq!(first.username, SYSTEM_USERNAME);
    let again = system::ensure_account(pool, UserId::from_u64(51))
        .await
        .expect("seed again");
    assert_eq!((again.id, again.created), (SYSTEM, false));
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM users WHERE is_system = 1").await,
        1
    );
    assert!(sqlx::query(
        "INSERT INTO users (id, username, password_hash, is_system) VALUES (52, 'clone', 'x', 1)"
    )
    .execute(pool)
    .await
    .is_err());
    sqlx::query("UPDATE users SET password_hash = 'stolen', is_instance_admin = 1 WHERE id = 50")
        .execute(pool)
        .await
        .expect("tamper");
    system::ensure_account(pool, UserId::from_u64(53))
        .await
        .expect("repair");
    let (hash, admin): (String, i64) =
        sqlx::query_as("SELECT password_hash, is_instance_admin FROM users WHERE id = 50")
            .fetch_one(pool)
            .await
            .expect("repaired");
    assert_eq!((hash.as_str(), admin), (SYSTEM_PASSWORD_HASH, 0));
    let account = users::find_by_id(pool, SYSTEM)
        .await
        .expect("user")
        .expect("system row");
    assert!(account.system && !account.bot);
    assert_eq!(account.display_name.as_deref(), Some("rcord"));
    assert!(system::is_system(pool, SYSTEM).await.expect("flag"));
    assert!(!system::is_system(pool, ALICE).await.expect("flag"));
    assert!(system::includes_system(pool, &[ALICE, SYSTEM])
        .await
        .expect("among"));
    assert!(!system::includes_system(pool, &[ALICE, BOB])
        .await
        .expect("among"));
    db.pool.close().await;
    remove_scratch(&directory).await;

    let squatted = scratch("squat");
    let db = migrated_from_0031(&squatted).await;
    sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (7, 'RCord', 'human')")
        .execute(&db.pool)
        .await
        .expect("human squatter");
    let seeded = system::ensure_account(&db.pool, SYSTEM)
        .await
        .expect("seed");
    assert_eq!(seeded.username, SYSTEM_FALLBACK_USERNAME);
    let human = users::find_by_id(&db.pool, UserId::from_u64(7))
        .await
        .expect("user")
        .expect("human");
    assert!(!human.system);
    db.pool.close().await;
    remove_scratch(&squatted).await;
}

#[tokio::test]
async fn notices_land_in_one_read_only_dm_per_user_and_announcements_respect_the_opt_out() {
    let directory = scratch("deliver");
    let db = migrated_from_0031(&directory).await;
    let pool = &db.pool;
    system::ensure_account(pool, SYSTEM).await.expect("seed");
    let placed = system::deliver(
        pool,
        SYSTEM,
        &[slot(ALICE, 700, 800), slot(BOB, 701, 801)],
        SystemNoticeKind::Security,
        "**Mot de passe modifié**",
    )
    .await
    .expect("deliver");
    assert_eq!(placed.len(), 2);
    let again = system::deliver(
        pool,
        SYSTEM,
        &[slot(ALICE, 702, 802)],
        SystemNoticeKind::Announcement,
        "**[Information] Bienvenue**",
    )
    .await
    .expect("second notice");
    assert_eq!(again[0].dm_id, ChannelId::from_u64(700));
    let channel = dms::get(pool, ChannelId::from_u64(700))
        .await
        .expect("dm")
        .expect("system dm");
    assert!(channel.is_system_dm);
    assert!(channel.recipients.iter().any(|member| member.system));
    let listed = dms::list_for_user(pool, ALICE).await.expect("list");
    assert!(listed
        .iter()
        .any(|channel| channel.id == ChannelId::from_u64(700) && channel.is_system_dm));
    let message = dms::get_message(pool, MessageId::from_u64(802))
        .await
        .expect("message")
        .expect("notice");
    assert_eq!(
        message.system_notice_kind,
        Some(SystemNoticeKind::Announcement)
    );
    assert_eq!(
        count(
            pool,
            "SELECT unread_count FROM dm_read_states WHERE user_id = 1 AND dm_id = 700"
        )
        .await,
        2
    );
    sqlx::query(
        "UPDATE user_ui_preferences SET receive_system_announcements = 0 WHERE user_id = 1",
    )
    .execute(pool)
    .await
    .expect("opt out");
    assert!(!system::wants_announcements(pool, ALICE)
        .await
        .expect("pref"));
    assert!(system::wants_announcements(pool, BOB).await.expect("pref"));
    let general = system::audience_page(pool, false, None, 100)
        .await
        .expect("page");
    assert_eq!(
        general.iter().map(|user| user.id).collect::<Vec<_>>(),
        vec![BOB]
    );
    let forced = system::audience_page(pool, true, None, 100)
        .await
        .expect("page");
    assert_eq!(
        forced.iter().map(|user| user.id).collect::<Vec<_>>(),
        vec![ALICE, BOB]
    );
    let after = system::audience_page(pool, true, Some(ALICE), 1)
        .await
        .expect("page");
    assert_eq!(after.iter().map(|user| user.id).collect::<Vec<_>>(), [BOB]);
    assert_eq!(system::last_global_at(pool).await.expect("none"), None);
    system::insert_announcement(
        pool,
        &NewAnnouncement {
            id: Snowflake::from_u64(900),
            author_id: Some(ALICE),
            severity: AnnouncementSeverity::Maintenance,
            title: "Coupure",
            body: "À 22 h.",
            target_user_id: None,
            created_at: 1_000,
        },
    )
    .await
    .expect("announcement");
    let stored = system::set_recipient_count(pool, Snowflake::from_u64(900), 1)
        .await
        .expect("count")
        .expect("stored");
    assert_eq!(stored.recipient_count, 1);
    assert_eq!(system::last_global_at(pool).await.expect("at"), Some(1_000));
    let listed = system::announcements(pool, 10).await.expect("history");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].severity, AnnouncementSeverity::Maintenance);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn the_system_account_cannot_be_deleted_and_a_deleted_user_loses_its_official_thread() {
    let directory = scratch("delete");
    let db = migrated_from_0031(&directory).await;
    let pool = &db.pool;
    system::ensure_account(pool, SYSTEM).await.expect("seed");
    system::deliver(
        pool,
        SYSTEM,
        &[slot(ALICE, 700, 800), slot(BOB, 701, 801)],
        SystemNoticeKind::Security,
        "**Nouvelle connexion** depuis `203.0.113.0`",
    )
    .await
    .expect("deliver");
    assert!(matches!(
        super::instance::delete_account(pool, SYSTEM, "deleted-system", "Supprimé", 2_000)
            .await
            .expect("refused"),
        super::instance::AccountDeletion::Unknown
    ));
    assert!(system::account_id(pool)
        .await
        .expect("still there")
        .is_some());
    assert!(matches!(
        super::instance::delete_account(pool, ALICE, "deleted-alice", "Supprimé", 2_000)
            .await
            .expect("deleted"),
        super::instance::AccountDeletion::Deleted(_)
    ));
    assert!(dms::get(pool, ChannelId::from_u64(700))
        .await
        .expect("lookup")
        .is_none());
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM dm_messages WHERE dm_id = 700").await,
        0
    );
    assert!(dms::get(pool, ChannelId::from_u64(701))
        .await
        .expect("lookup")
        .is_some_and(|channel| channel.is_system_dm));
    db.pool.close().await;
    remove_scratch(&directory).await;
}
