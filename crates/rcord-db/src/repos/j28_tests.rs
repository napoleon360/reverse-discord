use super::attachments::{self, StoredAttachment};
use super::dms::{self, NewDmMessage};
use super::guild_events::{self, DueReminder};
use super::instance::{self, AccountDeletion};
use super::search;
use crate::Db;
use rcord_proto::event::{GuildEvent, GuildEventStatus, GUILD_EVENT_REMINDER_LEAD_SECS};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildEventId, GuildId, MessageId, UserId};
use rcord_proto::social::{DmMessage, SearchSort};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const GUILD: GuildId = GuildId::from_u64(100);
const LOUNGE: ChannelId = ChannelId::from_u64(111);
const NOW: i64 = 1_800_000_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Atelier', 3);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 3);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (110, 100, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (111, 100, 'vocal', 'voice', 1);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (1000, 110, 1, 'bonjour');
     INSERT INTO dm_channels (id, is_group) VALUES (300, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 2);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (3000, 300, 1, 'coucou');
     INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes)
         VALUES (4000, 1000, 1, 'SPOILER_fin.png', '4000', 10);
     INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes)
         VALUES (4001, 1000, 1, 'plan.png', '4001', 10);
     INSERT INTO attachments (id, dm_message_id, uploader_id, filename, stored_name, size_bytes)
         VALUES (4002, 3000, 1, 'spoiler_photo.jpg', '4002', 10);
     INSERT INTO guild_events (id, guild_id, channel_id, creator_id, name, starts_at, created_at)
         VALUES (7000, 100, 111, 3, 'Soirée', 1800003600, 10);
     INSERT INTO guild_event_rsvps (event_id, user_id, created_at) VALUES (7000, 2, 20);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j28-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0026(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 26)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0026");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0026 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0027 on a 0026 database")
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(HISTORY)
        .execute(&db.pool)
        .await
        .expect("seeded history");
    db
}

fn upload(id: u64, uploader: UserId, filename: &str) -> StoredAttachment {
    StoredAttachment {
        id: AttachmentId::from_u64(id),
        message_id: None,
        dm_message_id: None,
        uploader_id: Some(uploader),
        filename: filename.into(),
        stored_name: id.to_string(),
        content_type: Some("image/png".into()),
        size_bytes: 64,
        width: Some(8),
        height: Some(8),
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

fn event(id: u64, starts_at: i64) -> GuildEvent {
    GuildEvent {
        id: GuildEventId::from_u64(id),
        guild_id: GUILD,
        channel_id: Some(LOUNGE),
        creator_id: CAROL,
        name: format!("Événement {id}"),
        description: String::new(),
        starts_at,
        ends_at: None,
        status: GuildEventStatus::Scheduled,
        interested_count: 0,
        interested: false,
        reminder_at: None,
    }
}

async fn seen(pool: &SqlitePool, id: u64, viewer: UserId, now: i64) -> GuildEvent {
    guild_events::get(pool, GUILD, GuildEventId::from_u64(id), viewer, now)
        .await
        .expect("event")
        .expect("known event")
}

#[tokio::test]
async fn migration_0027_flags_spoilers_and_arms_existing_interests_without_touching_history() {
    let directory = scratch("migration");
    let db = migrated_from_0026(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 81);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        81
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
            .any(|name| name.starts_with("pre-migration-0026-to-0081-")),
        "{copies:?}"
    );
    for (sql, expected) in [
        ("SELECT COUNT(*) FROM messages", 1),
        ("SELECT COUNT(*) FROM dm_messages", 1),
        ("SELECT COUNT(*) FROM attachments", 3),
        ("SELECT COUNT(*) FROM attachments WHERE spoiler = 1", 2),
        ("SELECT spoiler FROM attachments WHERE id = 4001", 0),
        ("SELECT COUNT(*) FROM dm_channels WHERE saved_notes = 1", 0),
        (
            "SELECT COUNT(*) FROM guild_event_rsvps WHERE reminded_for IS NULL",
            1,
        ),
    ] {
        assert_eq!(count(pool, sql).await, expected, "{sql}");
    }
    let files = attachments::for_dm_messages(pool, &[MessageId::from_u64(3000)])
        .await
        .expect("dm files");
    assert!(files[&MessageId::from_u64(3000)][0].spoiler);
    let armed = seen(pool, 7000, BOB, NOW).await;
    assert!(armed.interested);
    assert_eq!(
        armed.reminder_at,
        Some(1_800_003_600 - GUILD_EVENT_REMINDER_LEAD_SECS)
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn the_saved_channel_is_created_once_listed_first_and_never_taken_for_a_direct_message() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        dms::saved_channel_id(pool, ALICE).await.expect("none"),
        None
    );
    let (first, created) = dms::ensure_saved_channel(pool, ChannelId::from_u64(500), ALICE)
        .await
        .expect("created");
    assert!(created);
    assert_eq!(first, ChannelId::from_u64(500));
    let (again, created_again) = dms::ensure_saved_channel(pool, ChannelId::from_u64(501), ALICE)
        .await
        .expect("idempotent");
    assert!(!created_again);
    assert_eq!(again, first);
    assert_eq!(
        dms::saved_channel_id(pool, ALICE).await.expect("known"),
        Some(first)
    );
    assert_eq!(dms::saved_channel_id(pool, BOB).await.expect("bob"), None);
    let channel = dms::get(pool, first).await.expect("get").expect("channel");
    assert!(channel.saved_notes);
    assert!(!channel.is_group);
    assert_eq!(channel.owner_id, Some(ALICE));
    assert_eq!(
        channel
            .recipients
            .iter()
            .map(|user| user.id)
            .collect::<Vec<_>>(),
        vec![ALICE]
    );
    sqlx::query("INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (3500, 300, 2, 'plus récent')")
        .execute(pool)
        .await
        .expect("recent direct message");
    let listed = dms::list_for_user(pool, ALICE).await.expect("list");
    assert_eq!(listed[0].id, first);
    assert!(listed[0].saved_notes);
    assert!(listed[1..].iter().all(|entry| !entry.saved_notes));
    assert!(dms::list_for_user(pool, BOB)
        .await
        .expect("bob list")
        .iter()
        .all(|entry| entry.id != first));
    let direct = dms::open_direct(pool, ChannelId::from_u64(502), ALICE, ALICE)
        .await
        .expect("self direct");
    assert_ne!(direct, first);
    assert!(dms::is_recipient(pool, first, ALICE).await.expect("alice"));
    assert!(!dms::is_recipient(pool, first, BOB).await.expect("bob"));
    let duplicate = sqlx::query(
        "INSERT INTO dm_channels (id, is_group, owner_id, saved_notes) VALUES (503, 0, 1, 1)",
    )
    .execute(pool)
    .await;
    assert!(duplicate.is_err());
}

#[tokio::test]
async fn saved_notes_are_searchable_and_deleted_with_the_account_and_their_files() {
    let db = seeded().await;
    let pool = &db.pool;
    let (notes, _) = dms::ensure_saved_channel(pool, ChannelId::from_u64(600), ALICE)
        .await
        .expect("notes");
    attachments::insert_pending(pool, &upload(6100, ALICE, "carnet.png"))
        .await
        .expect("pending upload");
    let note = DmMessage::plain(
        MessageId::from_u64(6000),
        notes,
        ALICE,
        "liste de courses : tomates cerises",
    );
    assert!(dms::create_message(
        pool,
        &NewDmMessage {
            message: &note,
            attachment_ids: &[AttachmentId::from_u64(6100)],
        },
    )
    .await
    .expect("note stored"));
    let found = search::dm_messages(
        pool,
        "cerises",
        ALICE,
        &[notes],
        SearchSort::Relevance,
        10,
        0,
    )
    .await
    .expect("search");
    assert_eq!(found.total, 1);
    assert_eq!(found.hits[0].0.id, note.id);
    let elsewhere = search::dm_messages(
        pool,
        "cerises",
        BOB,
        &[ChannelId::from_u64(300)],
        SearchSort::Relevance,
        10,
        0,
    )
    .await
    .expect("search bob");
    assert_eq!(elsewhere.total, 0);
    let deletion = instance::delete_account(pool, ALICE, "deleted-1", "Compte supprimé", NOW)
        .await
        .expect("deletion");
    let AccountDeletion::Deleted(deleted) = deletion else {
        panic!("account kept: {deletion:?}");
    };
    assert!(deleted.stored.contains(&"6100".to_string()));
    for (sql, expected) in [
        ("SELECT COUNT(*) FROM dm_channels WHERE id = 600", 0),
        ("SELECT COUNT(*) FROM dm_messages WHERE dm_id = 600", 0),
        ("SELECT COUNT(*) FROM attachments WHERE id = 6100", 0),
        ("SELECT COUNT(*) FROM dm_messages_fts WHERE rowid = 6000", 0),
        ("SELECT COUNT(*) FROM dm_channels WHERE id = 300", 1),
    ] {
        assert_eq!(count(pool, sql).await, expected, "{sql}");
    }
}

#[tokio::test]
async fn the_spoiler_flag_changes_only_on_the_uploaders_pending_files() {
    let db = seeded().await;
    let pool = &db.pool;
    attachments::insert_pending(pool, &upload(4100, ALICE, "fin.png"))
        .await
        .expect("pending");
    let veiled =
        attachments::set_pending_veil(pool, AttachmentId::from_u64(4100), ALICE, Some(true), None)
            .await
            .expect("set")
            .expect("own pending upload");
    assert!(veiled.spoiler);
    assert_eq!(
        attachments::set_pending_veil(pool, AttachmentId::from_u64(4100), BOB, Some(false), None)
            .await
            .expect("foreign"),
        None
    );
    assert_eq!(
        attachments::set_pending_veil(pool, AttachmentId::from_u64(4001), ALICE, Some(true), None)
            .await
            .expect("linked"),
        None
    );
    let stored = attachments::get(pool, AttachmentId::from_u64(4100))
        .await
        .expect("get")
        .expect("stored");
    assert!(stored.spoiler);
    let unveiled =
        attachments::set_pending_veil(pool, AttachmentId::from_u64(4100), ALICE, Some(false), None)
            .await
            .expect("unset")
            .expect("still pending");
    assert!(!unveiled.spoiler);
}

#[tokio::test]
async fn event_reminders_fire_once_follow_the_start_time_and_vanish_with_the_interest() {
    let db = seeded().await;
    let pool = &db.pool;
    let start = NOW + 3_600;
    assert!(guild_events::insert(pool, &event(7100, start), NOW)
        .await
        .expect("insert"));
    let interest =
        guild_events::set_interested(pool, GuildEventId::from_u64(7100), ALICE, true, NOW)
            .await
            .expect("interested");
    assert!(interest.changed);
    let armed = seen(pool, 7100, ALICE, NOW).await;
    assert_eq!(
        armed.reminder_at,
        Some(start - GUILD_EVENT_REMINDER_LEAD_SECS)
    );
    assert_eq!(seen(pool, 7100, BOB, NOW).await.reminder_at, None);
    sqlx::query("DELETE FROM guild_event_rsvps WHERE event_id = 7000")
        .execute(pool)
        .await
        .expect("legacy interest");
    assert!(guild_events::fire_due_reminders(pool, NOW, 10)
        .await
        .expect("nothing due")
        .is_empty());
    let due_at = start - GUILD_EVENT_REMINDER_LEAD_SECS;
    assert_eq!(
        guild_events::fire_due_reminders(pool, due_at, 10)
            .await
            .expect("due"),
        vec![DueReminder {
            event_id: GuildEventId::from_u64(7100),
            guild_id: GUILD,
            user_id: ALICE,
        }]
    );
    assert!(guild_events::fire_due_reminders(pool, due_at + 5, 10)
        .await
        .expect("fired once")
        .is_empty());
    let fired = seen(pool, 7100, ALICE, due_at + 5).await;
    assert!(fired.interested);
    assert_eq!(fired.reminder_at, None);
    let later = start + 7_200;
    assert!(guild_events::update(
        pool,
        &GuildEvent {
            starts_at: later,
            ..event(7100, start)
        },
    )
    .await
    .expect("moved"));
    let rearmed = seen(pool, 7100, ALICE, due_at + 5).await;
    assert_eq!(
        rearmed.reminder_at,
        Some(later - GUILD_EVENT_REMINDER_LEAD_SECS)
    );
    guild_events::set_interested(pool, GuildEventId::from_u64(7100), ALICE, false, due_at + 5)
        .await
        .expect("withdrawn");
    assert!(guild_events::fire_due_reminders(pool, later - 60, 10)
        .await
        .expect("withdrawn interest")
        .is_empty());

    assert!(guild_events::insert(pool, &event(7200, NOW + 600), NOW)
        .await
        .expect("soon"));
    guild_events::set_interested(pool, GuildEventId::from_u64(7200), BOB, true, NOW)
        .await
        .expect("late interest");
    let late = seen(pool, 7200, BOB, NOW).await;
    assert!(late.interested);
    assert_eq!(late.reminder_at, None);
    assert!(guild_events::fire_due_reminders(pool, NOW + 60, 10)
        .await
        .expect("late interest stays quiet")
        .is_empty());

    assert!(guild_events::insert(pool, &event(7300, NOW + 7_200), NOW)
        .await
        .expect("canceled"));
    guild_events::set_interested(pool, GuildEventId::from_u64(7300), BOB, true, NOW)
        .await
        .expect("interest");
    assert!(guild_events::update(
        pool,
        &GuildEvent {
            status: GuildEventStatus::Canceled,
            ..event(7300, NOW + 7_200)
        },
    )
    .await
    .expect("cancel"));
    assert_eq!(seen(pool, 7300, BOB, NOW).await.reminder_at, None);
    assert!(guild_events::fire_due_reminders(pool, NOW + 7_000, 10)
        .await
        .expect("canceled stays quiet")
        .is_empty());
    assert!(guild_events::fire_due_reminders(pool, NOW + 8_000, 10)
        .await
        .expect("started stays quiet")
        .is_empty());
}
