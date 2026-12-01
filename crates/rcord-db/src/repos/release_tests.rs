use super::{export, instance, retention, users};
use crate::Db;
use rcord_proto::admin::InstanceSettings;
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, SessionId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const FAR_FUTURE: i64 = 32_472_144_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-release-{name}-{}-{stamp}",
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

async fn used_storage(pool: &SqlitePool, user: i64) -> i64 {
    let (used,) = sqlx::query_as::<_, (i64,)>("SELECT storage_used_bytes FROM users WHERE id = ?")
        .bind(user)
        .fetch_one(pool)
        .await
        .expect("storage counter");
    used
}

const HISTORY: &str = "INSERT INTO users (id, username, password_hash, is_instance_admin) VALUES (1, 'alice', 'hash-a', 1);
     INSERT INTO users (id, username, password_hash, display_name) VALUES (2, 'bob', 'hash-b', 'Bob');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO channels (id, guild_id, name, kind) VALUES (110, 100, 'general', 'text');
     INSERT INTO messages (id, channel_id, author_id, content, created_at) VALUES (500, 110, 2, 'très ancien message', '2019-03-01 10:00:00');
     INSERT INTO messages (id, channel_id, author_id, content, created_at) VALUES (501, 110, 1, 'ancien message avec fichier', '2019-03-02 10:00:00');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (502, 110, 1, 'message récent');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (503, 110, 2, 'message récent avec vieux fichier');
     INSERT INTO dm_channels (id) VALUES (300);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 2);
     INSERT INTO dm_messages (id, dm_id, author_id, content, created_at) VALUES (600, 300, 1, 'vieux message privé', '2019-03-03 10:00:00');
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (601, 300, 2, 'message privé récent');
     INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes, created_at) VALUES (800, 501, 1, 'plan.png', 'stored-800', 10, '2019-03-02 10:00:00');
     INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes, created_at) VALUES (801, 503, 2, 'vieux.png', 'stored-801', 20, '2019-03-04 10:00:00');
     INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes) VALUES (802, 502, 1, 'neuf.png', 'stored-802', 30);
     INSERT INTO attachments (id, dm_message_id, uploader_id, filename, stored_name, size_bytes, created_at) VALUES (803, 600, 1, 'prive.png', 'stored-803', 40, '2019-03-03 10:00:00');
     INSERT INTO attachments (id, uploader_id, filename, stored_name, size_bytes, created_at) VALUES (804, 2, 'en-attente.png', 'stored-804', 50, '2019-03-05 10:00:00');
     INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (500, 1, '👍');
     INSERT INTO audit_logs (id, guild_id, actor_id, target_id, action_type, created_at) VALUES (700, 100, 1, 2, 'member_kick', 1551434400);
     INSERT INTO audit_logs (id, guild_id, actor_id, target_id, action_type) VALUES (701, 100, 1, 2, 'member_ban');";

async fn history() -> SqlitePool {
    let pool = Db::connect("sqlite::memory:")
        .await
        .expect("in-memory database")
        .pool;
    sqlx::raw_sql(HISTORY)
        .execute(&pool)
        .await
        .expect("history");
    pool
}

#[tokio::test]
async fn migration_0014_replays_on_a_populated_0013_database() {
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
                .filter(|migration| migration.version <= 13)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0013");
    let token = format!("{:064x}", 1);
    let seed = format!(
        "{HISTORY}
         INSERT INTO sessions (id, token_hash, user_id, user_agent, ip_addr, created_at, last_seen_at, expires_at)
             VALUES (900, '{token}', 1, 'Chrome', '203.0.113.0/24', 1000, 1000, {FAR_FUTURE});
         INSERT INTO user_ui_preferences (user_id, theme, font_scale, updated_at) VALUES (2, 'light', 125, 2000);
         INSERT INTO user_notification_settings (user_id, scope_type, scope_id, level) VALUES (2, 'guild', 100, 'nothing');
         UPDATE instance_settings SET value = 'closed' WHERE key = 'registration_mode';"
    );
    sqlx::raw_sql(&seed)
        .execute(&legacy_pool)
        .await
        .expect("populated 0013 database");
    assert_eq!(
        count(
            &legacy_pool,
            "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'presence_status'"
        )
        .await,
        0
    );
    legacy_pool.close().await;

    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0014 on a 0013 database");
    let pool = &db.pool;
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        45
    );
    assert_eq!(crate::pool::latest_migration(), 45);
    for user in [ALICE, BOB] {
        assert_eq!(
            users::presence_status(pool, user).await.expect("status"),
            PresenceStatus::Online
        );
    }
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM users WHERE presence_status = 'online'"
        )
        .await,
        2
    );
    let settings = instance::settings(pool).await.expect("settings");
    assert_eq!(settings.message_retention_days, None);
    assert_eq!(settings.attachment_retention_days, None);
    assert_eq!(settings.audit_log_retention_days, None);
    assert_eq!(
        settings.registration_mode,
        rcord_proto::admin::RegistrationMode::Closed
    );
    let notice = instance::privacy_notice(pool).await.expect("notice");
    assert_eq!(notice.policy, "");
    assert_eq!(notice.updated_at, None);
    assert_eq!(notice.message_retention_days, None);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM messages").await, 4);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM dm_messages").await, 2);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM attachments").await, 5);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM audit_logs").await, 2);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM sessions").await, 1);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_ui_preferences WHERE theme = 'light'"
        )
        .await,
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_notification_settings").await,
        1
    );
    assert!(
        sqlx::query("UPDATE users SET presence_status = 'away' WHERE id = 2")
            .execute(pool)
            .await
            .is_err()
    );

    let backups: Vec<PathBuf> = std::fs::read_dir(directory.join(crate::pool::BACKUP_DIR))
        .expect("backup directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect();
    assert_eq!(backups.len(), 1);
    let name = backups[0]
        .file_name()
        .map(|n| n.to_string_lossy().into_owned());
    assert!(name.is_some_and(|n| n.starts_with("pre-migration-0013-to-0045-")));
    let saved = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(SqliteConnectOptions::from_str(&url_of(&backups[0])).expect("backup options"))
        .await
        .expect("backup database");
    assert_eq!(
        count(&saved, "SELECT MAX(version) FROM _sqlx_migrations").await,
        13
    );
    assert_eq!(
        count(
            &saved,
            "SELECT COUNT(*) FROM pragma_table_info('users') WHERE name = 'presence_status'"
        )
        .await,
        0
    );
    assert_eq!(count(&saved, "SELECT COUNT(*) FROM messages").await, 4);
    saved.close().await;
    db.pool.close().await;

    let reopened = Db::connect(&url_of(&database))
        .await
        .expect("reopened database");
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
async fn presence_status_is_stored_per_account_and_exported() {
    let pool = history().await;
    assert_eq!(
        users::presence_status(&pool, ALICE).await.expect("default"),
        PresenceStatus::Online
    );
    for status in [
        PresenceStatus::Dnd,
        PresenceStatus::Offline,
        PresenceStatus::Idle,
    ] {
        assert!(users::set_presence_status(&pool, ALICE, status)
            .await
            .expect("stored"));
        assert_eq!(
            users::presence_status(&pool, ALICE).await.expect("read"),
            status
        );
        assert_eq!(
            users::presence_status(&pool, BOB).await.expect("other"),
            PresenceStatus::Online
        );
    }
    let exported = export::collect(&pool, ALICE, SessionId::from_u64(1), 5_000)
        .await
        .expect("export")
        .expect("alice");
    assert_eq!(exported.account.presence_status, PresenceStatus::Idle);
    assert!(
        !users::set_presence_status(&pool, UserId::from_u64(404), PresenceStatus::Dnd)
            .await
            .expect("unknown account")
    );
    assert_eq!(
        users::presence_status(&pool, UserId::from_u64(404))
            .await
            .expect("unknown account"),
        PresenceStatus::Online
    );
}

#[tokio::test]
async fn retention_removes_only_what_is_older_than_the_window() {
    let pool = history().await;
    assert_eq!(
        retention::expire_messages(&pool, 36_500)
            .await
            .expect("nothing that old"),
        0
    );
    assert_eq!(
        retention::expire_attachments(&pool, 36_500)
            .await
            .expect("nothing that old"),
        0
    );
    assert_eq!(
        retention::expire_audit_entries(&pool, 36_500)
            .await
            .expect("nothing that old"),
        0
    );
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM messages").await, 4);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM attachments").await, 5);
    assert_eq!(used_storage(&pool, 1).await, 80);
    assert_eq!(used_storage(&pool, 2).await, 70);

    assert_eq!(
        retention::expire_attachments(&pool, 30)
            .await
            .expect("old files"),
        3
    );
    let kept: Vec<(i64,)> = sqlx::query_as("SELECT id FROM attachments ORDER BY id")
        .fetch_all(&pool)
        .await
        .expect("attachments");
    assert_eq!(kept, [(802,), (804,)]);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM messages").await, 4);
    assert_eq!(used_storage(&pool, 1).await, 30);
    assert_eq!(used_storage(&pool, 2).await, 50);

    assert_eq!(
        retention::expire_messages(&pool, 30)
            .await
            .expect("old messages"),
        3
    );
    let messages: Vec<(i64,)> = sqlx::query_as("SELECT id FROM messages ORDER BY id")
        .fetch_all(&pool)
        .await
        .expect("messages");
    assert_eq!(messages, [(502,), (503,)]);
    let direct: Vec<(i64,)> = sqlx::query_as("SELECT id FROM dm_messages ORDER BY id")
        .fetch_all(&pool)
        .await
        .expect("direct messages");
    assert_eq!(direct, [(601,)]);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM messages_fts").await, 2);
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM message_reactions").await,
        0
    );
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM attachments").await, 2);

    assert_eq!(
        retention::expire_audit_entries(&pool, 30)
            .await
            .expect("old entries"),
        1
    );
    let entries: Vec<(i64,)> = sqlx::query_as("SELECT id FROM audit_logs")
        .fetch_all(&pool)
        .await
        .expect("audit entries");
    assert_eq!(entries, [(701,)]);
    assert_eq!(
        retention::expire_messages(&pool, 30)
            .await
            .expect("second pass"),
        0
    );
}

#[tokio::test]
async fn expired_messages_are_listed_by_channel_and_conversation() {
    let pool = history().await;
    sqlx::query(
        "INSERT INTO messages (id, channel_id, author_id, content, deleted, created_at)
         VALUES (504, 110, 1, 'déjà effacé', 1, '2019-03-06 10:00:00')",
    )
    .execute(&pool)
    .await
    .expect("soft-deleted message");
    let expired = retention::expire_messages_listed(&pool, 30)
        .await
        .expect("old messages");
    assert_eq!(expired.removed, 4);
    assert_eq!(
        expired.channels,
        [(
            GuildId::from_u64(100),
            ChannelId::from_u64(110),
            vec![MessageId::from_u64(500), MessageId::from_u64(501)]
        )]
    );
    assert_eq!(
        expired.dms,
        [(ChannelId::from_u64(300), vec![MessageId::from_u64(600)])]
    );
    assert_eq!(expired.announced(), 3);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM messages").await, 2);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM dm_messages").await, 1);
    let again = retention::expire_messages_listed(&pool, 30)
        .await
        .expect("second pass");
    assert_eq!(again, retention::ExpiredMessages::default());
}

#[tokio::test]
async fn expired_messages_release_the_storage_of_their_files() {
    let pool = history().await;
    assert_eq!(used_storage(&pool, 1).await, 80);
    assert_eq!(used_storage(&pool, 2).await, 70);
    assert_eq!(
        retention::expire_messages(&pool, 30)
            .await
            .expect("old messages"),
        3
    );
    let kept: Vec<(i64,)> = sqlx::query_as("SELECT id FROM attachments ORDER BY id")
        .fetch_all(&pool)
        .await
        .expect("attachments");
    assert_eq!(kept, [(801,), (802,), (804,)]);
    assert_eq!(used_storage(&pool, 1).await, 30);
    assert_eq!(used_storage(&pool, 2).await, 70);
}

#[tokio::test]
async fn retention_drains_more_than_one_batch() {
    let pool = history().await;
    let mut tx = pool.begin().await.expect("transaction");
    for index in 0..1_203 {
        sqlx::query(
            "INSERT INTO messages (id, channel_id, author_id, content, created_at)
             VALUES (?, 110, 1, 'archive', '2018-01-01 00:00:00')",
        )
        .bind(10_000 + index)
        .execute(&mut *tx)
        .await
        .expect("old message");
    }
    tx.commit().await.expect("commit");
    assert_eq!(
        retention::expire_messages(&pool, 365)
            .await
            .expect("drained"),
        1_206
    );
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM messages").await, 2);
    assert_eq!(count(&pool, "SELECT COUNT(*) FROM messages_fts").await, 2);
}

#[tokio::test]
async fn retention_settings_and_privacy_policy_round_trip() {
    let pool = history().await;
    let defaults = instance::settings(&pool).await.expect("defaults");
    assert_eq!(defaults, InstanceSettings::default());
    let chosen = InstanceSettings {
        message_retention_days: Some(365),
        attachment_retention_days: Some(90),
        audit_log_retention_days: Some(30),
        ..defaults
    };
    instance::save_settings(&pool, &chosen).await.expect("save");
    assert_eq!(instance::settings(&pool).await.expect("load"), chosen);
    let empty = instance::privacy_notice(&pool).await.expect("empty notice");
    assert_eq!(empty.policy, "");
    assert_eq!(empty.updated_at, None);
    assert_eq!(empty.message_retention_days, Some(365));
    assert_eq!(empty.attachment_retention_days, Some(90));
    assert_eq!(empty.audit_log_retention_days, Some(30));
    assert_eq!(
        empty.pending_upload_retention_hours,
        defaults.pending_upload_retention_hours
    );
    instance::save_privacy_policy(&pool, "Vos données restent sur ce serveur.", 7_000)
        .await
        .expect("policy");
    instance::save_privacy_policy(&pool, "Deuxième version.\nSur deux lignes.", 8_000)
        .await
        .expect("policy update");
    let notice = instance::privacy_notice(&pool).await.expect("notice");
    assert_eq!(notice.policy, "Deuxième version.\nSur deux lignes.");
    assert_eq!(notice.updated_at, Some(8_000));
    let unlimited = InstanceSettings {
        message_retention_days: None,
        ..chosen
    };
    instance::save_settings(&pool, &unlimited)
        .await
        .expect("unlimited");
    assert_eq!(instance::settings(&pool).await.expect("reload"), unlimited);
    assert_eq!(
        instance::privacy_notice(&pool)
            .await
            .expect("notice kept")
            .policy,
        "Deuxième version.\nSur deux lignes."
    );
}
