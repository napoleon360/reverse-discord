use super::attachments::{self, StoredAttachment};
use super::{guilds, lockouts, moderation, security_log, users, voice};
use crate::Db;
use rcord_proto::ids::{AttachmentId, GuildId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const GUILD: GuildId = GuildId::from_u64(100);
const OWNER: UserId = UserId::from_u64(1);
const MEMBER: UserId = UserId::from_u64(2);
const STRANGER: UserId = UserId::from_u64(3);
const FAR: i64 = 4_102_444_800;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const LEGACY_ROWS: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'Kevin', 'hash-k');
     INSERT INTO users (id, username, password_hash) VALUES (4, '\u{212A}evin', 'hash-twin');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id, communication_disabled_until, server_mute)
         VALUES (100, 2, 4102444800, 1);
     INSERT INTO guild_members (guild_id, user_id, communication_disabled_until)
         VALUES (100, 3, 1000);
     INSERT INTO guild_members (guild_id, user_id, server_deaf) VALUES (100, 4, 1);";

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j47d-{name}-{}-{stamp}", std::process::id()));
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

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

#[tokio::test]
async fn migration_0044_moves_live_sanctions_and_flags_canonical_twins() {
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
                .filter(|migration| migration.version <= 43)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0043");
    sqlx::raw_sql(LEGACY_ROWS)
        .execute(&legacy_pool)
        .await
        .expect("rows at 0043");
    legacy_pool.close().await;

    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0044 on a 0043 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 86);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        86
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM pragma_table_info('guild_members')
             WHERE name IN ('communication_disabled_until', 'server_mute', 'server_deaf')"
        )
        .await,
        0
    );
    assert_eq!(
        moderation::timeout_of(pool, GUILD, MEMBER)
            .await
            .expect("timeout"),
        Some(Some(FAR))
    );
    assert_eq!(
        moderation::timeout_of(pool, GUILD, UserId::from_u64(3))
            .await
            .expect("expired timeout"),
        Some(None),
        "an expired timeout is not carried over"
    );
    let member = voice::moderation(pool, GUILD, MEMBER)
        .await
        .expect("voice")
        .expect("member");
    assert!(member.server_mute && !member.server_deaf);
    let twin = voice::moderation(pool, GUILD, UserId::from_u64(4))
        .await
        .expect("voice")
        .expect("twin member");
    assert!(twin.server_deaf && !twin.server_mute);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guild_member_sanctions").await,
        2
    );

    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM users WHERE username_canonical IS NOT NULL"
        )
        .await,
        3
    );
    let (kevin,) =
        sqlx::query_as::<_, (Option<String>,)>("SELECT username_canonical FROM users WHERE id = 3")
            .fetch_one(pool)
            .await
            .expect("kevin");
    assert_eq!(kevin.as_deref(), Some("kevin"));
    let (twin_form,) =
        sqlx::query_as::<_, (Option<String>,)>("SELECT username_canonical FROM users WHERE id = 4")
            .fetch_one(pool)
            .await
            .expect("twin");
    assert_eq!(
        twin_form, None,
        "a colliding twin is left out, never renamed"
    );
    assert!(users::canonical_taken(pool, "KEVIN").await.expect("taken"));
    assert!(users::canonical_taken(pool, "\u{212A}EVIN")
        .await
        .expect("kelvin twin"));
    assert!(!users::canonical_taken(pool, "zoe").await.expect("free"));
    let again = users::backfill_canonical_usernames(pool)
        .await
        .expect("second pass");
    assert_eq!(again.filled, 0);
    assert_eq!(again.collisions, vec![UserId::from_u64(4)]);

    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0043-to-0086-")),
        "{backups:?}"
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn sanctions_outlive_membership_and_vanish_once_lifted() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(moderation::set_timeout(pool, GUILD, MEMBER, Some(FAR))
        .await
        .expect("timeout"));
    assert!(voice::set_moderation(pool, GUILD, MEMBER, Some(true), None)
        .await
        .expect("mute")
        .is_some());
    assert!(!moderation::set_timeout(pool, GUILD, STRANGER, Some(FAR))
        .await
        .expect("stranger"));
    assert_eq!(
        voice::set_moderation(pool, GUILD, STRANGER, Some(true), None)
            .await
            .expect("stranger mute"),
        None
    );

    assert!(guilds::remove_member(pool, GUILD, MEMBER)
        .await
        .expect("leave"));
    assert_eq!(
        moderation::timeout_of(pool, GUILD, MEMBER)
            .await
            .expect("gone"),
        None
    );
    let kept = moderation::participation(pool, GUILD, MEMBER)
        .await
        .expect("participation");
    assert_eq!(kept.timed_out_until, Some(FAR));
    assert!(moderation::active_timeouts(pool, GUILD, 0)
        .await
        .expect("listed")
        .is_empty());

    guilds::add_member(pool, GUILD, MEMBER)
        .await
        .expect("rejoin");
    assert_eq!(
        moderation::timeout_of(pool, GUILD, MEMBER)
            .await
            .expect("back"),
        Some(Some(FAR))
    );
    assert!(
        voice::moderation(pool, GUILD, MEMBER)
            .await
            .expect("voice")
            .expect("member")
            .server_mute
    );
    assert_eq!(
        moderation::active_timeouts(pool, GUILD, 0)
            .await
            .expect("listed")
            .len(),
        1
    );

    assert!(moderation::set_timeout(pool, GUILD, MEMBER, None)
        .await
        .expect("lift"));
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guild_member_sanctions").await,
        1,
        "the mute still holds the row"
    );
    voice::set_moderation(pool, GUILD, MEMBER, Some(false), None)
        .await
        .expect("unmute");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guild_member_sanctions").await,
        0
    );

    moderation::set_timeout(pool, GUILD, MEMBER, Some(500))
        .await
        .expect("short timeout");
    assert_eq!(
        moderation::prune_expired_sanctions(pool, 1_000)
            .await
            .expect("prune"),
        1
    );
    assert_eq!(
        moderation::timeout_of(pool, GUILD, MEMBER)
            .await
            .expect("pruned"),
        Some(None)
    );
}

#[tokio::test]
async fn participation_reports_pending_screening_but_never_for_the_owner() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::raw_sql(
        "INSERT INTO guild_screening_pending (guild_id, user_id, joined_at) VALUES (100, 2, 1);
         INSERT INTO guild_screening_pending (guild_id, user_id, joined_at) VALUES (100, 1, 1);",
    )
    .execute(pool)
    .await
    .expect("pending rows");
    let member = moderation::participation(pool, GUILD, MEMBER)
        .await
        .expect("member");
    assert!(member.screening_pending);
    assert_eq!(member.timed_out_until, None);
    let owner = moderation::participation(pool, GUILD, OWNER)
        .await
        .expect("owner");
    assert!(!owner.screening_pending);
}

#[tokio::test]
async fn new_accounts_receive_their_canonical_form_and_twins_are_refused() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    users::insert(pool, UserId::from_u64(10), "\u{00C9}mile", "hash")
        .await
        .expect("emile");
    let (form,) = sqlx::query_as::<_, (Option<String>,)>(
        "SELECT username_canonical FROM users WHERE id = 10",
    )
    .fetch_one(pool)
    .await
    .expect("form");
    assert_eq!(form.as_deref(), Some("\u{00E9}mile"));
    assert!(users::canonical_taken(pool, "E\u{0301}MILE")
        .await
        .expect("decomposed twin"));
    assert!(
        users::insert(pool, UserId::from_u64(11), "\u{00E9}mile", "hash")
            .await
            .is_err(),
        "the unique index refuses a twin that slipped past the check"
    );
}

#[tokio::test]
async fn attempts_are_reserved_before_checking_and_claimed_once_after_a_lock() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    let key = "login:42";
    let mut reserved = Vec::new();
    for _ in 0..7 {
        reserved.push(
            lockouts::reserve(pool, key, 1_000, 900)
                .await
                .expect("reserve"),
        );
    }
    let counts: Vec<u32> = reserved.iter().map(|lock| lock.failures).collect();
    assert_eq!(counts, [1, 2, 3, 4, 5, 6, 7]);
    assert!(
        !lockouts::claim(pool, key, 1_000, 1_060)
            .await
            .expect("claim"),
        "no lock was ever set: the attempts beyond the threshold wait"
    );
    let locked = lockouts::settle(pool, key, reserved[4], 1_000)
        .await
        .expect("fifth failure");
    assert_eq!(locked.retry_after(1_000), Some(30));
    assert!(!lockouts::claim(pool, key, 1_010, 1_070)
        .await
        .expect("claim while locked"));
    assert!(lockouts::claim(pool, key, 1_031, 1_091)
        .await
        .expect("claim after the lock"));
    assert!(!lockouts::claim(pool, key, 1_031, 1_091)
        .await
        .expect("second claim"));
    lockouts::release(pool, key, Some(1_031))
        .await
        .expect("undo the claimed attempt");
    let after = lockouts::status(pool, key, 1_031, 900)
        .await
        .expect("status");
    assert_eq!(after.failures, 6);
    assert_eq!(after.retry_after(1_031), None, "the claim hold is lifted");
    lockouts::release(pool, key, None)
        .await
        .expect("plain undo");
    assert_eq!(
        lockouts::status(pool, key, 1_031, 900)
            .await
            .expect("status")
            .failures,
        5
    );
}

#[tokio::test]
async fn anonymous_denials_never_push_administrator_actions_out_of_the_log() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    users::insert(pool, UserId::from_u64(5), "gerant", "hash")
        .await
        .expect("admin");
    let entry = |created_at: i64, user_id: Option<UserId>, outcome| security_log::NewEntry {
        created_at,
        user_id,
        ip_addr: Some("203.0.113.9"),
        user_agent: None,
        method: "POST",
        route: "/api/v1/admin/backup",
        status: if user_id.is_some() { 200 } else { 401 },
        outcome,
        detail: None,
    };
    for index in 0..3 {
        security_log::record(
            pool,
            &entry(
                index,
                Some(UserId::from_u64(5)),
                rcord_proto::hardening::SecurityLogOutcome::Allowed,
            ),
        )
        .await
        .expect("admin action");
    }
    for index in 0..40 {
        security_log::record(
            pool,
            &entry(
                100 + index,
                None,
                rcord_proto::hardening::SecurityLogOutcome::Denied,
            ),
        )
        .await
        .expect("anonymous denial");
    }
    security_log::trim(pool, 12).await.expect("trim");
    let left = security_log::recent(pool, 100).await.expect("recent");
    assert_eq!(
        left.iter().filter(|entry| entry.user_id.is_some()).count(),
        3,
        "administrator actions survive the flood"
    );
    assert_eq!(
        left.iter().filter(|entry| entry.user_id.is_none()).count(),
        3
    );
}

fn pending(id: u64, uploader: UserId) -> StoredAttachment {
    StoredAttachment {
        id: AttachmentId::from_u64(id),
        message_id: None,
        dm_message_id: None,
        uploader_id: Some(uploader),
        filename: format!("{id}.bin"),
        stored_name: id.to_string(),
        content_type: Some("application/octet-stream".into()),
        size_bytes: 10,
        width: None,
        height: None,
        thumb_path: None,
        duration_ms: None,
        waveform: None,
        spoiler: false,
        sensitive: false,
        encrypted: false,
        animated: false,
        description: None,
    }
}

#[tokio::test]
async fn the_pending_upload_cap_is_checked_inside_the_insert() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(
        attachments::insert_pending_within(pool, &pending(900, OWNER), 2)
            .await
            .expect("first")
    );
    assert!(
        attachments::insert_pending_within(pool, &pending(901, OWNER), 2)
            .await
            .expect("second")
    );
    assert!(
        !attachments::insert_pending_within(pool, &pending(902, OWNER), 2)
            .await
            .expect("third"),
        "the cap holds even when every caller counted before inserting"
    );
    assert!(
        attachments::insert_pending_within(pool, &pending(903, MEMBER), 2)
            .await
            .expect("another uploader")
    );
    assert_eq!(
        attachments::count_pending(pool, OWNER)
            .await
            .expect("count"),
        2
    );
    assert!(attachments::get(pool, AttachmentId::from_u64(902))
        .await
        .expect("lookup")
        .is_none());
}
