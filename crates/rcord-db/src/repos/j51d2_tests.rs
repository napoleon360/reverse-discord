use super::{instance, notices, official_bot, users};
use crate::Db;
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::ids::{MessageId, UserId};
use rcord_proto::notices::SystemCard;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const DAVE: UserId = UserId::from_u64(4);
const NEX: UserId = UserId::from_u64(5);
const ALERT: MessageId = MessageId::from_u64(800);
const DROPPED: [&str; 3] = ["user_afk", "user_afk_mentions", "user_voice_stats"];

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0049: &str =
    "INSERT INTO users (id, username, password_hash, presence_status) VALUES (1, 'alice', 'hash-a', 'idle');
     INSERT INTO users (id, username, password_hash, presence_status) VALUES (2, 'bob', 'hash-b', 'idle');
     INSERT INTO users (id, username, password_hash, presence_status) VALUES (3, 'carol', 'hash-c', 'idle');
     INSERT INTO users (id, username, password_hash, presence_status) VALUES (4, 'dave', 'hash-d', 'dnd');
     INSERT INTO users (id, username, password_hash, is_bot, is_official) VALUES (5, 'nex~000005', '!', 1, 1);
     INSERT INTO users (id, username, password_hash, is_system) VALUES (50, 'rcord', '!system', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Atelier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'général', 'text', 0);
     INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, created_at)
         VALUES (500, 50, 'Nex', 'Bot officiel de l’instance : commandes, compagnon, modération et outils du serveur.', 5, 'hash-nex', 1);
     INSERT INTO instance_settings (key, value) VALUES ('official_bot_application_id', '500');
     INSERT INTO official_bot_optouts (guild_id, opted_out_by, opted_out_at) VALUES (100, 1, 7);
     INSERT INTO dm_channels (id, is_group) VALUES (700, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (700, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (700, 50);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (800, 700, 50, 'Nouvelle connexion');
     INSERT INTO system_notice_cards (message_id, user_id, kind, session_id, state, data_json, updated_at)
         VALUES (800, 1, 'login_alert', 900, 'pending', '{\"kind\":\"login_alert\",\"session_id\":\"900\",\"state\":\"pending\"}', 5);
     INSERT INTO dm_channels (id, is_group) VALUES (710, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (710, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (710, 5);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (810, 710, 5, '');
     INSERT INTO dm_message_app_data (message_id, application_id, embeds_json) VALUES (810, 500, '[{\"title\":\"Aide\"}]');
     INSERT INTO user_ui_preferences (user_id, updated_at, onboarding_completed, last_seen_server_version)
         VALUES (1, 3, 1, '0.1.0');
     INSERT INTO instance_settings (key, value) VALUES ('companion_ai_enabled', 'true');
     INSERT INTO instance_settings (key, value) VALUES ('companion_ai_endpoint', 'http://127.0.0.1:11434');
     INSERT INTO instance_settings (key, value) VALUES ('companion_ai_model', 'llama3.2');
     INSERT INTO instance_settings (key, value) VALUES ('health_report_enabled', 'true');
     INSERT INTO instance_settings (key, value) VALUES ('health_report_interval_days', '7');
     INSERT INTO user_afk (user_id, reason, since, previous_status, until, absence_id, missed)
         VALUES (1, 'Déjeuner', 10, 'online', 7210, 11, 1);
     INSERT INTO user_afk (user_id, reason, since, previous_status, absence_id) VALUES (2, '', 20, 'idle', 21);
     INSERT INTO user_afk (user_id, reason, since, previous_status, absence_id) VALUES (4, 'Réunion', 30, 'online', 31);
     INSERT INTO user_afk_mentions (user_id, message_id, absence_id, guild_id, channel_id, author_id, created_at)
         VALUES (1, 300, 11, 100, 200, 2, 40);
     INSERT INTO user_voice_stats (user_id, day, seconds) VALUES (1, 20000, 1800);
     INSERT INTO user_voice_stats (user_id, day, seconds) VALUES (2, 20001, 600);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j51d2-{name}-{}-{stamp}", std::process::id()));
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

async fn table_exists(pool: &SqlitePool, name: &str) -> bool {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sqlite_master WHERE type IN ('table', 'index') AND name = ?",
    )
    .bind(name)
    .fetch_one(pool)
    .await
    .expect("sqlite_master")
        > 0
}

async fn migrated_from_0049(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 49)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0049");
    sqlx::raw_sql(ROWS_AT_0049)
        .execute(&old_pool)
        .await
        .expect("rows at 0049");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0050 on a 0049 database")
}

fn pre_migration_copy(directory: &Path) -> PathBuf {
    let backups = directory.join(crate::pool::BACKUP_DIR);
    let found: Vec<PathBuf> = std::fs::read_dir(&backups)
        .expect("backups directory")
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("pre-migration-0049-to-0060-"))
        })
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found[0].clone()
}

#[tokio::test]
async fn migration_0050_drops_the_companion_tables_after_a_full_copy() {
    let directory = scratch("migration");
    let db = migrated_from_0049(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 60);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        60
    );
    for table in DROPPED {
        assert!(!table_exists(pool, table).await, "{table}");
    }
    assert!(!table_exists(pool, "idx_user_afk_mentions_created").await);
    let copy = pre_migration_copy(&directory);
    let options = SqliteConnectOptions::from_str(&url_of(&copy))
        .expect("copy options")
        .read_only(true);
    let saved = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(options)
        .await
        .expect("pre-migration copy");
    assert_eq!(count(&saved, "SELECT COUNT(*) FROM user_afk").await, 3);
    assert_eq!(
        count(&saved, "SELECT COUNT(*) FROM user_afk_mentions").await,
        1
    );
    assert_eq!(
        count(&saved, "SELECT SUM(seconds) FROM user_voice_stats").await,
        2400
    );
    assert_eq!(
        count(&saved, "SELECT MAX(version) FROM _sqlx_migrations").await,
        49
    );
    saved.close().await;
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn migration_0050_gives_back_the_presence_an_absence_had_imposed() {
    let directory = scratch("presence");
    let db = migrated_from_0049(&directory).await;
    let pool = &db.pool;
    let presence =
        |user: UserId| async move { users::presence_status(pool, user).await.expect("presence") };
    assert_eq!(presence(ALICE).await, PresenceStatus::Online);
    assert_eq!(presence(BOB).await, PresenceStatus::Idle);
    assert_eq!(presence(CAROL).await, PresenceStatus::Idle);
    assert_eq!(presence(DAVE).await, PresenceStatus::Dnd);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn migration_0050_keeps_the_system_account_and_the_official_bot_whole() {
    let directory = scratch("system");
    let db = migrated_from_0049(&directory).await;
    let pool = &db.pool;
    let cards = notices::cards_for(pool, &[ALERT]).await.expect("cards");
    assert!(matches!(
        cards.get(&ALERT),
        Some(SystemCard::LoginAlert { .. })
    ));
    let designated = official_bot::designated(pool)
        .await
        .expect("designation")
        .expect("official bot kept");
    assert_eq!(designated.bot_user_id, NEX);
    assert!(official_bot::is_official(pool, NEX).await.expect("flag"));
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM official_bot_optouts").await,
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM dm_message_app_data").await,
        1
    );
    assert_eq!(
        sqlx::query_scalar::<_, String>("SELECT description FROM applications WHERE id = 500")
            .fetch_one(pool)
            .await
            .expect("description"),
        "Bot officiel de l’instance : aide, absences, minuteurs, modération et outils du serveur."
    );
    let ai = instance::ai_settings(pool).await.expect("ai settings");
    assert!(ai.enabled);
    assert_eq!(ai.model.as_deref(), Some("llama3.2"));
    assert!(
        notices::health_report_settings(pool)
            .await
            .expect("health")
            .enabled
    );
    assert_eq!(
        notices::last_seen_server_version(pool, ALICE)
            .await
            .expect("version"),
        Some("0.1.0".into())
    );
    assert_eq!(
        count(
            pool,
            "SELECT onboarding_completed FROM user_ui_preferences WHERE user_id = 1"
        )
        .await,
        1
    );
    assert!(table_exists(pool, "idx_messages_author_recent").await);
    db.pool.close().await;
    remove_scratch(&directory).await;
}
