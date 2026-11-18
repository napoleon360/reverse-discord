use super::security;
use super::{devices, throttle, users};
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
const LEGACY_CODE: &str = "aaaabbbbccccdddd";

static LEGACY: Migrator = sqlx::migrate!("./migrations");

fn history() -> String {
    format!(
        "INSERT INTO users (id, username, password_hash, avatar_path, banner_path, totp_secret, totp_enabled)
             VALUES (1, 'alice', 'hash-a', 'https://cdn.example.org/alice.png', '/api/v1/avatars/1_00ff00ff00ff00ff', 'JBSWY3DPEHPK3PXP', 1);
         INSERT INTO users (id, username, password_hash, avatar_path, banner_path)
             VALUES (2, 'bob', 'hash-b', '/api/v1/avatars/2_1122334455667788', 'HTTP://cdn.example.org/bob-banner.png');
         INSERT INTO guilds (id, name, owner_id, icon_path, banner_path)
             VALUES (100, 'HQ', 1, '//cdn.example.org/hq.png', '/api/v1/avatars/g_100_abcdefabcdefabcd');
         INSERT INTO guilds (id, name, owner_id, icon_path) VALUES (101, 'Annexe', 2, '/api/v1/avatars/g_101_0123456789abcdef');
         INSERT INTO guild_members (guild_id, user_id, guild_avatar_path) VALUES (100, 1, 'https://cdn.example.org/alice-hq.png');
         INSERT INTO guild_members (guild_id, user_id, guild_avatar_path) VALUES (100, 2, '/api/v1/avatars/m_100_2_aabbccddeeff0011');
         INSERT INTO user_backup_codes (user_id, code_hash) VALUES (1, '{}');",
        security::legacy_backup_code_hash(LEGACY_CODE)
    )
}

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j15-{name}-{}-{stamp}", std::process::id()));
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

async fn text(pool: &SqlitePool, sql: &str) -> Option<String> {
    let (value,) = sqlx::query_as::<_, (Option<String>,)>(sql)
        .fetch_one(pool)
        .await
        .expect(sql);
    value
}

async fn migrated_from_0017(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 17)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0017");
    let populated = history();
    sqlx::raw_sql(&populated)
        .execute(&legacy_pool)
        .await
        .expect("populated 0017 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0018 on a 0017 database")
}

#[tokio::test]
async fn migration_0018_drops_linked_images_and_keeps_old_backup_codes_until_renewed() {
    let directory = scratch("migration");
    let db = migrated_from_0017(&directory).await;
    let pool = &db.pool;
    assert_eq!(
        text(pool, "SELECT avatar_path FROM users WHERE id = 1").await,
        None
    );
    assert_eq!(
        text(pool, "SELECT banner_path FROM users WHERE id = 1")
            .await
            .as_deref(),
        Some("/api/v1/avatars/1_00ff00ff00ff00ff")
    );
    assert_eq!(
        text(pool, "SELECT avatar_path FROM users WHERE id = 2")
            .await
            .as_deref(),
        Some("/api/v1/avatars/2_1122334455667788")
    );
    assert_eq!(
        text(pool, "SELECT banner_path FROM users WHERE id = 2").await,
        None
    );
    assert_eq!(
        text(pool, "SELECT icon_path FROM guilds WHERE id = 100").await,
        None
    );
    assert_eq!(
        text(pool, "SELECT banner_path FROM guilds WHERE id = 100")
            .await
            .as_deref(),
        Some("/api/v1/avatars/g_100_abcdefabcdefabcd")
    );
    assert_eq!(
        text(pool, "SELECT icon_path FROM guilds WHERE id = 101")
            .await
            .as_deref(),
        Some("/api/v1/avatars/g_101_0123456789abcdef")
    );
    assert_eq!(
        text(
            pool,
            "SELECT guild_avatar_path FROM guild_members WHERE user_id = 1"
        )
        .await,
        None
    );
    assert_eq!(
        text(
            pool,
            "SELECT guild_avatar_path FROM guild_members WHERE user_id = 2"
        )
        .await
        .as_deref(),
        Some("/api/v1/avatars/m_100_2_aabbccddeeff0011")
    );

    assert_eq!(
        text(pool, "SELECT salt FROM user_backup_codes WHERE user_id = 1").await,
        None
    );
    assert!(security::has_outdated_backup_codes(pool, ALICE)
        .await
        .expect("outdated"));
    assert!(!security::has_outdated_backup_codes(pool, BOB)
        .await
        .expect("no codes"));
    let renewed: Vec<String> = ["eeeeffffgggghhhh", "iiiijjjjkkkkllll"]
        .iter()
        .map(|code| code.to_string())
        .collect();
    assert!(security::replace_backup_codes(pool, ALICE, &renewed)
        .await
        .expect("renewal"));
    assert!(!security::has_outdated_backup_codes(pool, ALICE)
        .await
        .expect("renewed"));
    assert!(!security::consume_backup_code(pool, ALICE, LEGACY_CODE)
        .await
        .expect("old code after renewal"));
    assert!(
        security::consume_backup_code(pool, ALICE, "iiiijjjjkkkkllll")
            .await
            .expect("renewed code")
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn an_old_unsalted_code_still_works_once_before_renewal() {
    let directory = scratch("legacy");
    let db = migrated_from_0017(&directory).await;
    assert!(security::consume_backup_code(&db.pool, ALICE, LEGACY_CODE)
        .await
        .expect("legacy code"));
    assert!(!security::consume_backup_code(&db.pool, ALICE, LEGACY_CODE)
        .await
        .expect("single use"));
    assert!(!security::has_outdated_backup_codes(&db.pool, ALICE)
        .await
        .expect("only used codes left"));
    db.pool.close().await;
    remove_scratch(&directory).await;
}

async fn fresh() -> SqlitePool {
    let pool = Db::connect("sqlite::memory:")
        .await
        .expect("in-memory database")
        .pool;
    users::insert(&pool, ALICE, "alice", "hash-a")
        .await
        .expect("alice");
    users::insert(&pool, BOB, "bob", "hash-b")
        .await
        .expect("bob");
    pool
}

#[tokio::test]
async fn new_backup_codes_are_salted_one_by_one() {
    let pool = fresh().await;
    sqlx::query("UPDATE users SET totp_secret = 'JBSWY3DPEHPK3PXP' WHERE id = 1")
        .execute(&pool)
        .await
        .expect("pending secret");
    let codes: Vec<String> = ["aaaabbbbccccdddd", "aaaabbbbccccdddd"]
        .iter()
        .map(|code| code.to_string())
        .collect();
    assert!(security::enable(&pool, ALICE, 1, &codes[..1])
        .await
        .expect("enable"));
    assert!(security::replace_backup_codes(&pool, ALICE, &codes)
        .await
        .expect("duplicate codes"));
    let rows = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT code_hash, salt FROM user_backup_codes WHERE user_id = 1",
    )
    .fetch_all(&pool)
    .await
    .expect("stored codes");
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0].0, rows[1].0, "the same code twice gets two hashes");
    for (hash, salt) in &rows {
        let salt = salt.as_deref().expect("salt");
        assert_eq!(salt.len(), 2 * security::BACKUP_SALT_BYTES);
        assert_ne!(hash, &security::legacy_backup_code_hash(LEGACY_CODE));
        assert_eq!(
            hash,
            &security::salted_backup_code_hash(&hex::decode(salt).expect("hex salt"), LEGACY_CODE)
        );
    }
    assert!(!security::has_outdated_backup_codes(&pool, ALICE)
        .await
        .expect("salted"));
    assert!(security::consume_backup_code(&pool, ALICE, LEGACY_CODE)
        .await
        .expect("first"));
    assert!(security::consume_backup_code(&pool, ALICE, LEGACY_CODE)
        .await
        .expect("second"));
    assert!(!security::consume_backup_code(&pool, ALICE, LEGACY_CODE)
        .await
        .expect("spent"));
    assert!(!security::consume_backup_code(&pool, BOB, LEGACY_CODE)
        .await
        .expect("bob"));
}

#[tokio::test]
async fn authentication_counters_persist_reset_and_expire() {
    let pool = fresh().await;
    assert_eq!(
        throttle::hits(&pool, "login:alice", 1_000, 300)
            .await
            .expect("empty"),
        0
    );
    for expected in 1..=3 {
        assert_eq!(
            throttle::record(&pool, "login:alice", 1_000 + expected, 300)
                .await
                .expect("record"),
            expected as u32
        );
    }
    assert_eq!(
        throttle::hits(&pool, "login:alice", 1_200, 300)
            .await
            .expect("open"),
        3
    );
    assert_eq!(
        throttle::hits(&pool, "login:bob", 1_200, 300)
            .await
            .expect("other"),
        0
    );
    assert_eq!(
        throttle::hits(&pool, "login:alice", 1_300, 300)
            .await
            .expect("last second"),
        3
    );
    assert_eq!(
        throttle::hits(&pool, "login:alice", 1_301, 300)
            .await
            .expect("ended"),
        0
    );
    assert_eq!(
        throttle::record(&pool, "login:alice", 1_301, 300)
            .await
            .expect("new window"),
        1
    );
    let long_key = format!("login:{}", "x".repeat(400));
    assert_eq!(
        throttle::record(&pool, &long_key, 1_301, 300)
            .await
            .expect("bounded"),
        1
    );
    assert_eq!(
        throttle::hits(&pool, &long_key, 1_302, 300)
            .await
            .expect("bounded"),
        1
    );
    throttle::clear(&pool, "login:alice").await.expect("clear");
    assert_eq!(
        throttle::hits(&pool, "login:alice", 1_302, 300)
            .await
            .expect("cleared"),
        0
    );
    throttle::record(&pool, "mfa:1", 5_000, 900)
        .await
        .expect("mfa");
    assert_eq!(throttle::purge(&pool, 2_000).await.expect("purge"), 1);
    assert_eq!(
        throttle::hits(&pool, "mfa:1", 5_001, 900)
            .await
            .expect("kept"),
        1
    );
}

#[tokio::test]
async fn login_devices_follow_their_owner_stay_bounded_and_expire() {
    let pool = fresh().await;
    let token = "a".repeat(64);
    assert_eq!(
        devices::owner(&pool, &token, 10).await.expect("unknown"),
        None
    );
    devices::remember(&pool, ALICE, &token, 10)
        .await
        .expect("remember");
    assert_eq!(
        devices::owner(&pool, &token, 20).await.expect("known"),
        Some(ALICE)
    );
    devices::remember(&pool, BOB, &token, 30)
        .await
        .expect("foreign reuse");
    assert_eq!(
        devices::owner(&pool, &token, 40)
            .await
            .expect("still alice"),
        Some(ALICE)
    );
    assert_eq!(
        devices::owner(&pool, &token, 10 + devices::DEVICE_IDLE_SECS)
            .await
            .expect("idle"),
        None
    );
    devices::remember(&pool, ALICE, &token, 1_000)
        .await
        .expect("touched");
    assert_eq!(
        devices::owner(&pool, &token, 900 + devices::DEVICE_IDLE_SECS)
            .await
            .expect("refreshed"),
        Some(ALICE)
    );
    for index in 0..devices::DEVICES_PER_USER + 5 {
        let other = format!("{index:064x}");
        devices::remember(&pool, ALICE, &other, 2_000 + index)
            .await
            .expect("more devices");
    }
    let (kept,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM login_devices WHERE user_id = 1")
            .fetch_one(&pool)
            .await
            .expect("count");
    assert_eq!(kept, devices::DEVICES_PER_USER);
    assert_eq!(
        devices::owner(&pool, &token, 3_000)
            .await
            .expect("oldest evicted"),
        None
    );
    let newest = format!("{:064x}", devices::DEVICES_PER_USER + 4);
    assert_eq!(
        devices::owner(&pool, &newest, 3_000).await.expect("newest"),
        Some(ALICE)
    );
    devices::remember(&pool, BOB, &"b".repeat(64), 3_000)
        .await
        .expect("bob");
    assert_eq!(
        devices::forget_user(&pool, ALICE).await.expect("forget"),
        kept as u64
    );
    assert_eq!(
        devices::owner(&pool, &newest, 3_001)
            .await
            .expect("forgotten"),
        None
    );
    assert_eq!(
        devices::purge(&pool, 3_000 + devices::DEVICE_IDLE_SECS)
            .await
            .expect("purge"),
        1
    );
}
