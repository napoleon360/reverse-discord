use super::attachments;
use super::channels;
use super::forums;
use super::messages::{self, NewMessage};
use super::scheduled::{self, CancelOutcome, Changes, CreateOutcome, NewScheduled, UpdateOutcome};
use crate::Db;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::rest::{Channel, ChannelType, Message};
use rcord_proto::scheduled::{ScheduledFailure, ScheduledStatus, SCHEDULED_LATE_GRACE_SECS};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const GUILD: GuildId = GuildId::from_u64(10);
const GENERAL: ChannelId = ChannelId::from_u64(20);
const GALLERY: ChannelId = ChannelId::from_u64(21);
const NOW: i64 = 1_900_000_000;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0058: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (21, 10, 'idees', 'text', 1);
     INSERT INTO forum_channels (channel_id, auto_archive_secs) VALUES (21, 86400);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, 'Bonjour');
     INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, size_bytes)
         VALUES (40, 30, 1, 'plan.png', 'stored-40', 12);
     INSERT INTO attachments (id, uploader_id, filename, stored_name, size_bytes)
         VALUES (41, 1, 'brouillon.png', 'stored-41', 7);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j58a-{name}-{}-{stamp}", std::process::id()));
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
    let db = Db::connect("sqlite::memory:").await.expect("memory db");
    sqlx::raw_sql(
        "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
         INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
         INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);",
    )
    .execute(&db.pool)
    .await
    .expect("seed");
    let mut general = Channel::new(GENERAL, GUILD, "general", ChannelType::Text, None, 0);
    general.default_spoiler = true;
    channels::insert(&db.pool, &general).await.expect("general");
    let gallery = Channel::new(GALLERY, GUILD, "galerie", ChannelType::Media, None, 1);
    channels::insert(&db.pool, &gallery).await.expect("gallery");
    db
}

async fn upload(pool: &SqlitePool, id: u64, uploader: UserId) -> AttachmentId {
    sqlx::query(
        "INSERT INTO attachments (id, uploader_id, filename, stored_name, content_type, size_bytes)
         VALUES (?, ?, ?, ?, 'image/png', 64)",
    )
    .bind(id as i64)
    .bind(uploader.as_u64() as i64)
    .bind(format!("photo-{id}.png"))
    .bind(format!("stored-{id}"))
    .execute(pool)
    .await
    .expect("upload");
    AttachmentId::from_u64(id)
}

fn draft<'a>(id: u64, attachment_ids: &'a [AttachmentId], send_at: i64) -> NewScheduled<'a> {
    NewScheduled {
        id: Snowflake::from_u64(id),
        author_id: ALICE,
        guild_id: Some(GUILD),
        channel_id: Some(GENERAL),
        dm_id: None,
        content: "Rendez-vous demain",
        attachment_ids,
        reply_to: None,
        mention_replied: true,
        silent: false,
        send_at,
        now: NOW,
    }
}

#[tokio::test]
async fn migration_0059_keeps_rows_and_adds_spoiler_media_and_schedule_columns() {
    let directory = scratch("migration");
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
                .filter(|migration| migration.version <= 58)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0058");
    sqlx::raw_sql(ROWS_AT_0058)
        .execute(&old_pool)
        .await
        .expect("rows at 0058");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0059 on a 0058 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 88);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        88
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM attachments").await, 2);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM attachments WHERE scheduled_message_id IS NULL"
        )
        .await,
        2
    );
    assert_eq!(
        count(pool, "SELECT SUM(default_spoiler) FROM channels").await,
        0
    );
    assert_eq!(count(pool, "SELECT SUM(spoiler) FROM messages").await, 0);
    assert_eq!(
        count(pool, "SELECT media + require_tag FROM forum_channels").await,
        0
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM scheduled_messages").await,
        0
    );
    let idees = channels::get(pool, GALLERY)
        .await
        .expect("read")
        .expect("forum");
    assert_eq!(idees.kind, ChannelType::Forum);
    assert!(!idees.default_spoiler);
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0058-to-0088-")),
        "{backups:?}"
    );
    let refused = sqlx::query(
        "INSERT INTO scheduled_messages (id, author_id, channel_id, dm_id, send_at, created_at, updated_at)
         VALUES (1, 1, 20, 30, 5, 5, 5)",
    )
    .execute(pool)
    .await;
    assert!(
        refused.is_err(),
        "a schedule targets a channel or a DM, not both"
    );
    let bad_status = sqlx::query(
        "INSERT INTO scheduled_messages (id, author_id, channel_id, send_at, status, created_at, updated_at)
         VALUES (2, 1, 20, 5, 'lost', 5, 5)",
    )
    .execute(pool)
    .await;
    assert!(bad_status.is_err());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

const ROWS_AT_0059: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO channels (id, guild_id, name, kind, position, default_spoiler)
         VALUES (20, 10, 'general', 'text', 0, 1);
     INSERT INTO messages (id, channel_id, author_id, content, spoiler) VALUES (30, 20, 1, 'fin | du film', 1);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (31, 20, 1, '');
     INSERT INTO message_forwards (message_id, source_kind, source_guild_id, source_channel_id,
                                   source_message_id, source_author_id, author_name, content, attachment_count)
         VALUES (31, 'channel', 10, 20, 30, 1, 'alice', '||fin \\| du film||', 0);
     INSERT INTO reports (id, guild_id, reporter_id, target_user_id, target_message_id, channel_id,
                          message_content, reason)
         VALUES (50, 10, 1, 1, 30, 20, 'fin | du film', 'divulgation');";

#[tokio::test]
async fn migration_0060_keeps_forwards_and_reports_and_adds_their_spoiler_flags() {
    let directory = scratch("migration-0060");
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
                .filter(|migration| migration.version <= 59)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0059");
    sqlx::raw_sql(ROWS_AT_0059)
        .execute(&old_pool)
        .await
        .expect("rows at 0059");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0060 on a 0059 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 88);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        88
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM message_forwards").await,
        1
    );
    assert_eq!(count(pool, "SELECT spoiler FROM message_forwards").await, 0);
    assert_eq!(count(pool, "SELECT message_spoiler FROM reports").await, 0);
    let mut listed = vec![messages::get(pool, MessageId::from_u64(31))
        .await
        .expect("read")
        .expect("forward")];
    super::chat::attach(pool, &mut listed)
        .await
        .expect("extras");
    let kept = listed[0].forwarded.as_deref().expect("snapshot");
    assert_eq!(kept.content, "||fin \\| du film||");
    assert!(!kept.spoiler);
    let reports = super::moderation::reports(pool, Some(GUILD), None)
        .await
        .expect("reports");
    assert_eq!(reports.len(), 1);
    assert_eq!(reports[0].message_content.as_deref(), Some("fin | du film"));
    assert!(!reports[0].message_spoiler);
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0059-to-0088-")),
        "{backups:?}"
    );
    for refused in [
        "UPDATE message_forwards SET spoiler = 2",
        "UPDATE reports SET message_spoiler = 2",
    ] {
        assert!(
            sqlx::query(refused).execute(pool).await.is_err(),
            "{refused}"
        );
    }
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn forwards_and_reports_store_their_spoiler_flag_beside_the_untouched_text() {
    let db = seeded().await;
    let pool = &db.pool;
    let hostile = "# titre\n> citation\n```\ncode\n``` ||| a|b `c` \\| fin |";
    for (id, spoiler) in [(700_u64, true), (701, false)] {
        let message = Message::plain(MessageId::from_u64(id), GENERAL, ALICE, String::new());
        let stored = NewMessage {
            message: &message,
            attachment_ids: &[],
            notified: &[],
        };
        assert!(messages::create(pool, &stored).await.expect("message"));
        let snapshot = rcord_proto::chat::ForwardedMessage {
            kind: rcord_proto::chat::ForwardSourceKind::Channel,
            guild_id: Some(GUILD),
            channel_id: GENERAL,
            message_id: MessageId::from_u64(600),
            author_id: Some(BOB),
            author_name: "bob".into(),
            author_bot: false,
            content: hostile.into(),
            attachment_count: 0,
            spoiler,
        };
        super::chat::insert_forward(pool, message.id, &snapshot)
            .await
            .expect("forward");
        let mut listed = vec![messages::get(pool, message.id)
            .await
            .expect("read")
            .expect("stored")];
        super::chat::attach(pool, &mut listed)
            .await
            .expect("extras");
        assert_eq!(listed[0].forwarded.as_deref(), Some(&snapshot));
    }
    for (id, spoiler) in [(800_u64, true), (801, false)] {
        let filed = super::moderation::file_report(
            pool,
            &super::moderation::NewReport {
                id: Snowflake::from_u64(id),
                guild_id: GUILD,
                reporter_id: BOB,
                target_user_id: Some(ALICE),
                target_message_id: Some(MessageId::from_u64(700)),
                channel_id: Some(GENERAL),
                message_content: Some(hostile),
                message_spoiler: spoiler,
                reason: "divulgation",
            },
        )
        .await
        .expect("report");
        assert_eq!(filed.message_spoiler, spoiler);
        assert_eq!(filed.message_content.as_deref(), Some(hostile));
    }
    let listed = super::moderation::reports(pool, Some(GUILD), None)
        .await
        .expect("reports");
    let flags: Vec<bool> = listed.iter().map(|report| report.message_spoiler).collect();
    assert_eq!(flags.iter().filter(|flag| **flag).count(), 1, "{flags:?}");
}

#[tokio::test]
async fn media_channels_round_trip_and_spoiler_channels_stamp_messages_and_files() {
    let db = seeded().await;
    let pool = &db.pool;
    let gallery = channels::get(pool, GALLERY)
        .await
        .expect("read")
        .expect("gallery");
    assert_eq!(gallery.kind, ChannelType::Media);
    assert!(forums::info(pool, GALLERY).await.expect("info").is_some());
    assert!(forums::set_require_tag(pool, GALLERY, true)
        .await
        .expect("require"));
    assert!(
        forums::info(pool, GALLERY)
            .await
            .expect("info")
            .expect("media")
            .require_tag
    );
    let general = channels::get(pool, GENERAL)
        .await
        .expect("read")
        .expect("general");
    assert!(general.default_spoiler);
    let file = upload(pool, 50, ALICE).await;
    let message = Message::plain(MessageId::from_u64(60), GENERAL, ALICE, "Fin du film");
    assert!(messages::create(
        pool,
        &NewMessage {
            message: &message,
            attachment_ids: &[file],
            notified: &[],
        },
    )
    .await
    .expect("create"));
    let stored = messages::get(pool, message.id)
        .await
        .expect("get")
        .expect("message");
    assert!(
        stored.spoiler,
        "a spoiler channel masks what is posted there"
    );
    let files = attachments::for_messages(pool, &[message.id])
        .await
        .expect("files");
    assert!(files[&message.id].iter().all(|file| file.spoiler));
    let mut opened = general.clone();
    opened.default_spoiler = false;
    assert!(channels::update(pool, &opened).await.expect("update"));
    let later = Message::plain(MessageId::from_u64(61), GENERAL, ALICE, "Plus de secret");
    messages::insert(pool, &later).await.expect("insert");
    assert!(
        !messages::get(pool, later.id)
            .await
            .expect("get")
            .expect("later")
            .spoiler
    );
    assert!(
        messages::get(pool, message.id)
            .await
            .expect("get")
            .expect("kept")
            .spoiler,
        "older messages stay masked once the setting is turned off"
    );
}

#[tokio::test]
async fn schedules_reserve_files_count_against_a_cap_and_free_them_on_cancel() {
    let db = seeded().await;
    let pool = &db.pool;
    let first = upload(pool, 70, ALICE).await;
    let second = upload(pool, 71, ALICE).await;
    let foreign = upload(pool, 72, BOB).await;
    let refused = scheduled::create(pool, &draft(100, &[foreign], NOW + 600), 25)
        .await
        .expect("create");
    assert_eq!(refused, CreateOutcome::ForeignAttachment);
    let CreateOutcome::Created(created) =
        scheduled::create(pool, &draft(101, &[first, second], NOW + 600), 25)
            .await
            .expect("create")
    else {
        panic!("schedule refused");
    };
    assert_eq!(created.status, ScheduledStatus::Pending);
    assert_eq!(created.attachment_ids(), vec![first, second]);
    assert_eq!(
        attachments::count_pending(pool, ALICE)
            .await
            .expect("pending"),
        0,
        "reserved files leave the pending upload count"
    );
    assert!(attachments::delete_pending(pool, first, ALICE)
        .await
        .expect("delete")
        .is_none());
    assert!(attachments::take_orphans(pool, -86_400)
        .await
        .expect("orphans")
        .iter()
        .all(|name| !name.starts_with("stored-70") && !name.starts_with("stored-71")));
    assert!(attachments::get(pool, first).await.expect("get").is_some());
    assert_eq!(
        scheduled::create(pool, &draft(102, &[], NOW + 600), 1)
            .await
            .expect("full"),
        CreateOutcome::Full
    );
    let third = upload(pool, 73, ALICE).await;
    let changes = Changes {
        content: Some("Rendez-vous à 18 h"),
        attachment_ids: Some(&[second, third]),
        silent: Some(true),
        send_at: Some(NOW + 1_200),
        now: NOW + 5,
    };
    let UpdateOutcome::Updated {
        scheduled: updated,
        removed,
    } = scheduled::update(pool, ALICE, created.id, &changes)
        .await
        .expect("update")
    else {
        panic!("update refused");
    };
    assert_eq!(removed, vec!["stored-70".to_string()]);
    assert_eq!(updated.attachment_ids(), vec![second, third]);
    assert!(updated.silent && updated.send_at == NOW + 1_200);
    assert_eq!(updated.content, "Rendez-vous à 18 h");
    assert_eq!(
        scheduled::update(pool, BOB, created.id, &changes)
            .await
            .expect("foreign"),
        UpdateOutcome::Missing
    );
    let CancelOutcome::Canceled {
        scheduled: canceled,
        removed,
    } = scheduled::cancel(pool, ALICE, created.id, NOW + 10)
        .await
        .expect("cancel")
    else {
        panic!("cancel refused");
    };
    assert_eq!(canceled.status, ScheduledStatus::Canceled);
    let mut freed = removed.clone();
    freed.sort();
    assert_eq!(
        freed,
        vec!["stored-71".to_string(), "stored-73".to_string()]
    );
    assert!(attachments::get(pool, second).await.expect("get").is_none());
    assert_eq!(
        scheduled::update(pool, ALICE, created.id, &changes)
            .await
            .expect("settled"),
        UpdateOutcome::Settled
    );
    assert!(matches!(
        scheduled::cancel(pool, ALICE, created.id, NOW + 20)
            .await
            .expect("remove"),
        CancelOutcome::Removed(_)
    ));
    assert!(scheduled::get(pool, ALICE, created.id)
        .await
        .expect("get")
        .is_none());
}

#[tokio::test]
async fn the_worker_claims_once_fails_late_rows_and_recovers_interrupted_sends() {
    let db = seeded().await;
    let pool = &db.pool;
    let file = upload(pool, 80, ALICE).await;
    for (id, send_at) in [
        (200, NOW - 30),
        (201, NOW - SCHEDULED_LATE_GRACE_SECS - 60),
        (202, NOW + 3_600),
    ] {
        let files = if id == 201 { vec![file] } else { Vec::new() };
        assert!(matches!(
            scheduled::create(pool, &draft(id, &files, send_at), 25)
                .await
                .expect("create"),
            CreateOutcome::Created(_)
        ));
    }
    let missed = scheduled::fail_missed(pool, NOW, 50).await.expect("missed");
    assert_eq!(missed.len(), 1);
    assert_eq!(missed[0].scheduled.id, Snowflake::from_u64(201));
    assert_eq!(missed[0].scheduled.failure, Some(ScheduledFailure::Missed));
    assert_eq!(missed[0].removed, vec!["stored-80".to_string()]);
    let claimed = scheduled::claim_due(pool, NOW, 50).await.expect("claim");
    assert_eq!(claimed.len(), 1);
    assert_eq!(claimed[0].id, Snowflake::from_u64(200));
    assert_eq!(claimed[0].status, ScheduledStatus::Sending);
    assert!(scheduled::claim_due(pool, NOW, 50)
        .await
        .expect("again")
        .is_empty());
    assert_eq!(
        scheduled::claim_one(pool, ALICE, claimed[0].id, NOW)
            .await
            .expect("claim one"),
        Err(true)
    );
    let interrupted = scheduled::fail_interrupted(pool, NOW + 1, NOW + 120, 50)
        .await
        .expect("interrupted");
    assert_eq!(interrupted.len(), 1);
    assert_eq!(
        interrupted[0].scheduled.failure,
        Some(ScheduledFailure::Interrupted)
    );
    let now_claim = scheduled::claim_one(pool, ALICE, Snowflake::from_u64(202), NOW)
        .await
        .expect("send now")
        .expect("claimed");
    let postponed = scheduled::postpone(pool, now_claim.id, Some(NOW + 30), NOW)
        .await
        .expect("postpone")
        .expect("row");
    assert_eq!(postponed.retry_at, Some(NOW + 30));
    assert_eq!(postponed.status, ScheduledStatus::Pending);
    let reclaimed = scheduled::claim_one(pool, ALICE, now_claim.id, NOW)
        .await
        .expect("reclaim")
        .expect("claimed again");
    let sent = scheduled::settle_sent(pool, reclaimed.id, MessageId::from_u64(900), NOW + 1)
        .await
        .expect("sent")
        .expect("row");
    assert_eq!(sent.status, ScheduledStatus::Sent);
    assert_eq!(sent.message_id, Some(MessageId::from_u64(900)));
    assert!(
        scheduled::settle_failed(pool, sent.id, ScheduledFailure::Internal, NOW + 2)
            .await
            .expect("no-op")
            .is_none()
    );
    let listed = scheduled::list(pool, ALICE).await.expect("list");
    assert_eq!(listed.len(), 3);
    assert_eq!(
        scheduled::purge_settled(pool, NOW + 10, NOW + 10_000)
            .await
            .expect("purge"),
        3
    );
    assert_eq!(
        scheduled::waiting_count(pool, ALICE).await.expect("count"),
        0
    );
}

#[tokio::test]
async fn the_export_keeps_every_schedule_beyond_what_the_drawer_lists() {
    let db = seeded().await;
    let pool = &db.pool;
    for id in 1_000..1_250_i64 {
        sqlx::query(
            "INSERT INTO scheduled_messages (id, author_id, channel_id, content, send_at, status, created_at, updated_at)
             VALUES (?, 1, 20, 'Archivé', ?, 'canceled', ?, ?)",
        )
        .bind(id)
        .bind(NOW + id)
        .bind(NOW)
        .bind(NOW + id)
        .execute(pool)
        .await
        .expect("settled row");
    }
    sqlx::query(
        "INSERT INTO scheduled_messages (id, author_id, channel_id, content, send_at, status, created_at, updated_at)
         VALUES (2000, 2, 20, 'Chez Bob', ?, 'canceled', ?, ?)",
    )
    .bind(NOW)
    .bind(NOW)
    .bind(NOW)
    .execute(pool)
    .await
    .expect("foreign row");
    let drawer = scheduled::list(pool, ALICE).await.expect("list");
    assert_eq!(drawer.len(), 200);
    let exported = scheduled::exported(pool, ALICE).await.expect("export");
    assert_eq!(exported.len(), 250);
    assert!(exported.iter().all(|row| row.author_id == ALICE));
    assert_eq!(exported[0].id, Snowflake::from_u64(1_000));
}

#[tokio::test]
async fn the_orphan_sweep_spares_files_released_for_an_ongoing_scheduled_send() {
    let db = seeded().await;
    let pool = &db.pool;
    let file = upload(pool, 90, ALICE).await;
    let stray = upload(pool, 91, BOB).await;
    assert!(matches!(
        scheduled::create(pool, &draft(300, &[file], NOW - 5), 25)
            .await
            .expect("create"),
        CreateOutcome::Created(_)
    ));
    let claimed = scheduled::claim_due(pool, NOW, 50).await.expect("claim");
    assert_eq!(claimed.len(), 1);
    let released = scheduled::release_for_send(pool, claimed[0].id)
        .await
        .expect("release");
    assert_eq!(released, vec![file]);
    let swept = attachments::take_orphans(pool, -86_400)
        .await
        .expect("orphans");
    assert_eq!(swept, vec!["stored-91".to_string()]);
    assert!(attachments::get(pool, file).await.expect("get").is_some());
    assert!(attachments::get(pool, stray).await.expect("get").is_none());
    scheduled::settle_sent(pool, claimed[0].id, MessageId::from_u64(901), NOW + 1)
        .await
        .expect("sent");
    let later = attachments::take_orphans(pool, -86_400)
        .await
        .expect("orphans");
    assert_eq!(later, vec!["stored-90".to_string()]);
}
