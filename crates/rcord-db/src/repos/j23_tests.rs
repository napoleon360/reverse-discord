use super::dms::{self, NewDmMessage};
use super::ephemeral;
use super::inbox;
use super::instance::{self, AccountDeletion};
use super::messages::{self, NewMessage};
use super::reminders::{self, InsertOutcome};
use super::{export, search};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, SessionId, UserId};
use rcord_proto::inbox::MentionReason;
use rcord_proto::reminder::{Reminder, ReminderId, REMINDERS_ACTIVE_MAX};
use rcord_proto::rest::{HistoryWindow, Message};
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
const GUILD: GuildId = GuildId::from_u64(10);
const GENERAL: ChannelId = ChannelId::from_u64(20);
const SECRET: ChannelId = ChannelId::from_u64(21);
const DIRECT: ChannelId = ChannelId::from_u64(40);
const NOW: i64 = 1_800_000_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'HQ', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 3);
     INSERT INTO roles (id, guild_id, name) VALUES (30, 10, 'ops');
     INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (10, 2, 30);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (21, 10, 'secret', 'text', 1);
     INSERT INTO dm_channels (id, is_group) VALUES (40, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (40, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (40, 2);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (90, 20, 1, 'avant la migration');
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (91, 40, 2, 'privé ancien');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j23-{name}-{}-{stamp}", std::process::id()));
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

async fn run(pool: &SqlitePool, sql: &str) {
    sqlx::raw_sql(sql).execute(pool).await.expect(sql);
}

async fn migrated_from_0023(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 23)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0023");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0023 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0024 on a 0023 database")
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    run(&db.pool, HISTORY).await;
    db
}

fn reminder(id: u64, message: u64, remind_at: i64, place: Option<ChannelId>) -> Reminder {
    Reminder {
        id: ReminderId::from_u64(id),
        guild_id: place.map(|_| GUILD),
        channel_id: place,
        dm_id: if place.is_none() { Some(DIRECT) } else { None },
        message_id: MessageId::from_u64(message),
        note: Some(format!("rappel {id}")),
        remind_at,
        fired: false,
        created_at: NOW,
        preview: None,
    }
}

#[tokio::test]
async fn migration_0024_adds_silence_expiry_and_reminders_without_touching_old_messages() {
    let directory = scratch("migration");
    let db = migrated_from_0023(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 29);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        29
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
            .any(|name| name.starts_with("pre-migration-0023-to-0029-")),
        "{copies:?}"
    );
    let old = messages::get(pool, MessageId::from_u64(90))
        .await
        .expect("lookup")
        .expect("old message");
    assert!(!old.silent);
    assert_eq!(old.expires_at, None);
    let old_dm = dms::get_message(pool, MessageId::from_u64(91))
        .await
        .expect("lookup")
        .expect("old direct message");
    assert!(!old_dm.silent);
    assert_eq!(old_dm.expires_at, None);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM message_reminders").await,
        0
    );
    for refused in [
        "INSERT INTO message_reminders (id, user_id, message_id, remind_at, created_at) VALUES (1, 1, 90, 5, 1)",
        "INSERT INTO message_reminders (id, user_id, guild_id, channel_id, dm_id, message_id, remind_at, created_at) VALUES (2, 1, 10, 20, 40, 90, 5, 1)",
        "INSERT INTO message_reminders (id, user_id, channel_id, message_id, remind_at, created_at) VALUES (3, 1, 20, 90, 5, 1)",
        "INSERT INTO message_reminders (id, user_id, dm_id, message_id, note, remind_at, created_at) VALUES (4, 1, 40, 91, '', 5, 1)",
        "INSERT INTO message_reminders (id, user_id, dm_id, message_id, remind_at, fired, created_at) VALUES (5, 1, 40, 91, 5, 2, 1)",
        "UPDATE messages SET silent = 2 WHERE id = 90",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn silent_and_expiring_messages_round_trip_through_history_and_search() {
    let db = seeded().await;
    let pool = &db.pool;
    let quiet = Message {
        silent: true,
        expires_at: Some(NOW + 300),
        ..Message::plain(MessageId::from_u64(100), GENERAL, ALICE, "chut éphémère")
    };
    assert!(messages::create(
        pool,
        &NewMessage {
            message: &quiet,
            attachment_ids: &[],
            notified: &[],
        },
    )
    .await
    .expect("silent message"));
    let listed = messages::history(pool, GENERAL, HistoryWindow::Latest, 10)
        .await
        .expect("history");
    let stored = listed
        .iter()
        .find(|message| message.id == quiet.id)
        .expect("stored");
    assert!(stored.silent);
    assert_eq!(stored.expires_at, Some(NOW + 300));
    let expression = search::match_expression("chut").expect("expression");
    let found = search::messages(pool, &expression, &[GENERAL], SearchSort::Date, 10, 0)
        .await
        .expect("search");
    assert_eq!(found.hits.len(), 1);
    assert!(found.hits[0].0.silent);
    let direct = DmMessage {
        silent: true,
        expires_at: Some(NOW + 3_600),
        ..DmMessage::plain(MessageId::from_u64(101), DIRECT, BOB, "psst")
    };
    assert!(dms::create_message(
        pool,
        &NewDmMessage {
            message: &direct,
            attachment_ids: &[],
        },
    )
    .await
    .expect("silent direct message"));
    let read = dms::get_message(pool, direct.id)
        .await
        .expect("lookup")
        .expect("direct message");
    assert!(read.silent);
    assert_eq!(read.expires_at, Some(NOW + 3_600));
}

#[tokio::test]
async fn expired_messages_vanish_with_their_files_bookmarks_and_reminders() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        "INSERT INTO messages (id, channel_id, author_id, content, expires_at) VALUES (110, 20, 1, 'éphémère passé', 1799999999);
         INSERT INTO messages (id, channel_id, author_id, content, expires_at) VALUES (111, 20, 1, 'éphémère futur', 1800000300);
         INSERT INTO messages (id, channel_id, author_id, content, pinned, expires_at) VALUES (112, 21, 2, 'épinglé passé', 1, 1800000000);
         INSERT INTO dm_messages (id, dm_id, author_id, content, expires_at) VALUES (113, 40, 2, 'privé passé', 1799999000);
         INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes, thumb_path) VALUES (500, 110, 1, 'a.png', 'stored-a', 10, 'thumb-a');
         INSERT INTO attachments (id, dm_message_id, uploader_id, filename, stored_name, size_bytes) VALUES (501, 113, 2, 'b.txt', 'stored-b', 10);
         INSERT INTO bookmarks (id, user_id, message_id, created_at) VALUES (600, 2, 110, 1);
         INSERT INTO message_reminders (id, user_id, guild_id, channel_id, message_id, remind_at, created_at) VALUES (700, 2, 10, 20, 110, 1900000000, 1);
         INSERT INTO message_reminders (id, user_id, dm_id, message_id, remind_at, created_at) VALUES (701, 1, 40, 113, 1900000000, 1);
         INSERT INTO message_reminders (id, user_id, guild_id, channel_id, message_id, remind_at, created_at) VALUES (702, 2, 10, 20, 111, 1900000000, 1);",
    )
    .await;
    let vanished = ephemeral::take_expired(pool, NOW).await.expect("sweep");
    assert_eq!(vanished.expired.removed, 3);
    assert_eq!(
        vanished.expired.channels,
        vec![
            (GUILD, GENERAL, vec![MessageId::from_u64(110)]),
            (GUILD, SECRET, vec![MessageId::from_u64(112)]),
        ]
    );
    assert_eq!(
        vanished.expired.dms,
        vec![(DIRECT, vec![MessageId::from_u64(113)])]
    );
    let mut files = vanished.stored.clone();
    files.sort();
    assert_eq!(files, ["stored-a", "stored-b", "thumb-a"]);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM messages WHERE id IN (110, 112) AND deleted = 1 AND content = '' AND pinned = 0"
        )
        .await,
        2
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE id = 113 AND deleted = 1 AND content = ''"
        )
        .await,
        1
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM messages_fts WHERE rowid IN (110, 112)"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages_fts WHERE rowid = 113"
        )
        .await,
        0
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM bookmarks").await, 0);
    assert_eq!(count(pool, "SELECT id FROM message_reminders").await, 702);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM attachments WHERE id IN (500, 501)"
        )
        .await,
        0
    );
    assert!(messages::get(pool, MessageId::from_u64(111))
        .await
        .expect("lookup")
        .is_some());
    let again = ephemeral::take_expired(pool, NOW)
        .await
        .expect("second sweep");
    assert_eq!(again, ephemeral::Vanished::default());
    let later = ephemeral::take_expired(pool, NOW + 300)
        .await
        .expect("later sweep");
    assert_eq!(
        later.expired.channels,
        vec![(GUILD, GENERAL, vec![MessageId::from_u64(111)])]
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM message_reminders").await,
        0
    );
}

#[tokio::test]
async fn reminders_are_capped_fired_once_deleted_purged_exported_and_forgotten() {
    let db = seeded().await;
    let pool = &db.pool;
    for index in 0..REMINDERS_ACTIVE_MAX as u64 {
        let outcome = reminders::insert(
            pool,
            BOB,
            &reminder(1_000 + index, 90, NOW + 60 + index as i64, Some(GENERAL)),
        )
        .await
        .expect("reminder");
        assert!(matches!(outcome, InsertOutcome::Created(_)));
    }
    assert_eq!(
        reminders::insert(pool, BOB, &reminder(2_000, 90, NOW + 999, Some(GENERAL)))
            .await
            .expect("over the cap"),
        InsertOutcome::Full
    );
    let created = reminders::insert(pool, ALICE, &reminder(2_001, 91, NOW + 10, None))
        .await
        .expect("alice reminder");
    let InsertOutcome::Created(alice_reminder) = created else {
        panic!("alice reminder refused");
    };
    assert_eq!(alice_reminder.dm_id, Some(DIRECT));
    assert_eq!(alice_reminder.guild_id, None);
    let fired = reminders::fire_due(pool, NOW + 61, 50).await.expect("due");
    assert_eq!(
        fired
            .iter()
            .map(|(user, reminder)| (*user, reminder.id.as_u64()))
            .collect::<Vec<_>>(),
        vec![(ALICE, 2_001), (BOB, 1_000), (BOB, 1_001)]
    );
    assert!(fired.iter().all(|(_, reminder)| reminder.fired));
    assert!(reminders::fire_due(pool, NOW + 61, 50)
        .await
        .expect("nothing new")
        .is_empty());
    let outcome = reminders::insert(pool, BOB, &reminder(2_002, 90, NOW + 5_000, Some(GENERAL)))
        .await
        .expect("room again");
    assert!(matches!(outcome, InsertOutcome::Created(_)));
    let listed = reminders::list(pool, BOB).await.expect("list");
    assert_eq!(listed.len(), REMINDERS_ACTIVE_MAX + 1);
    assert!(listed[0].fired && listed[1].fired && !listed[2].fired);
    assert!(listed
        .windows(2)
        .all(|pair| pair[0].remind_at <= pair[1].remind_at));
    assert_eq!(
        reminders::delete(pool, ALICE, ReminderId::from_u64(1_000))
            .await
            .expect("foreign delete"),
        None
    );
    let removed = reminders::delete(pool, BOB, ReminderId::from_u64(1_000))
        .await
        .expect("delete")
        .expect("own reminder");
    assert_eq!(removed.message_id, MessageId::from_u64(90));
    assert_eq!(
        reminders::purge_fired(pool, NOW + 62).await.expect("purge"),
        2
    );
    let exported = export::head(pool, ALICE, SessionId::from_u64(1), NOW)
        .await
        .expect("export")
        .expect("alice export");
    assert!(exported.reminders.is_empty());
    let kept = reminders::exported(pool, BOB).await.expect("bob export");
    assert_eq!(kept.len(), REMINDERS_ACTIVE_MAX - 1);
    assert_eq!(kept[0].channel_id, Some(GENERAL));
    assert!(!kept[0].fired);
    let deleted = instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", NOW)
        .await
        .expect("delete account");
    assert!(matches!(deleted, AccountDeletion::Deleted(_)));
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM message_reminders WHERE user_id = 2"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn reminders_follow_their_message_channel_and_conversation() {
    let db = seeded().await;
    let pool = &db.pool;
    for (id, message, place) in [(1, 90, Some(GENERAL)), (2, 91, None), (3, 90, Some(SECRET))] {
        reminders::insert(pool, ALICE, &reminder(id, message, NOW + 100, place))
            .await
            .expect("reminder");
    }
    let message = messages::get(pool, MessageId::from_u64(90))
        .await
        .expect("lookup")
        .expect("message");
    messages::soft_delete(pool, &message).await.expect("delete");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM message_reminders").await,
        1
    );
    run(pool, "DELETE FROM dm_channels WHERE id = 40").await;
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM message_reminders").await,
        0
    );
}

#[tokio::test]
async fn the_inbox_lists_mentions_by_reason_and_skips_own_deleted_and_foreign_messages() {
    let db = seeded().await;
    let pool = &db.pool;
    run(
        pool,
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (120, 20, 1, '<@2> regarde');
         INSERT INTO message_mentions (message_id, user_id) VALUES (120, 2);
         INSERT INTO messages (id, channel_id, author_id, content) VALUES (121, 20, 1, '<@&30> réunion');
         INSERT INTO message_role_mentions (message_id, role_id) VALUES (121, 30);
         INSERT INTO messages (id, channel_id, author_id, content, mention_everyone) VALUES (122, 21, 3, '@everyone alerte', 1);
         INSERT INTO messages (id, channel_id, author_id, content, mention_everyone) VALUES (123, 20, 2, '@everyone moi', 1);
         INSERT INTO messages (id, channel_id, author_id, content, deleted) VALUES (124, 20, 1, '<@2> effacé', 1);
         INSERT INTO message_mentions (message_id, user_id) VALUES (124, 2);
         INSERT INTO messages (id, channel_id, author_id, content, mention_everyone) VALUES (125, 20, 1, '<@2> @everyone double', 1);
         INSERT INTO message_mentions (message_id, user_id) VALUES (125, 2);
         INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (130, 40, 1, 'coucou ami proche');
         INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (131, 40, 1, '<@2> dans le privé');
         INSERT INTO dm_message_mentions (message_id, user_id) VALUES (131, 2);
         INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (132, 40, 2, 'moi-même');
         INSERT INTO user_close_friends (user_id, friend_id, created_at) VALUES (2, 1, 1);",
    )
    .await;
    let channel = inbox::channel_mentions(pool, BOB, None, 10)
        .await
        .expect("channel mentions");
    assert_eq!(
        channel
            .iter()
            .map(|hit| (hit.message.id.as_u64(), hit.reason, hit.guild_id))
            .collect::<Vec<_>>(),
        vec![
            (125, MentionReason::User, GUILD),
            (122, MentionReason::Everyone, GUILD),
            (121, MentionReason::Role, GUILD),
            (120, MentionReason::User, GUILD),
        ]
    );
    let page = inbox::channel_mentions(pool, BOB, Some(MessageId::from_u64(122)), 1)
        .await
        .expect("next page");
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].message.id, MessageId::from_u64(121));
    let direct = inbox::dm_mentions(pool, BOB, None, 10)
        .await
        .expect("direct mentions");
    assert_eq!(
        direct
            .iter()
            .map(|hit| (hit.message.id.as_u64(), hit.reason))
            .collect::<Vec<_>>(),
        vec![
            (131, MentionReason::User),
            (130, MentionReason::CloseFriend),
        ]
    );
    assert!(inbox::channel_mentions(pool, CAROL, None, 10)
        .await
        .expect("carol")
        .iter()
        .all(|hit| hit.message.author_id != CAROL));
    run(
        pool,
        "DELETE FROM dm_recipients WHERE dm_id = 40 AND user_id = 2",
    )
    .await;
    assert!(inbox::dm_mentions(pool, BOB, None, 10)
        .await
        .expect("left conversation")
        .is_empty());
    run(
        pool,
        "DELETE FROM guild_members WHERE guild_id = 10 AND user_id = 2",
    )
    .await;
    assert!(inbox::channel_mentions(pool, BOB, None, 10)
        .await
        .expect("left guild")
        .is_empty());
}
