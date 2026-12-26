use super::upload_sessions::{
    self, Admission, Completion, Lease, ReceivedChunk, Refusal, SessionRecord,
};
use crate::Db;
use rcord_proto::ids::{AttachmentId, ChannelId, Snowflake, UserId};
use rcord_proto::uploads::UploadSessionState;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const GENERAL: ChannelId = ChannelId::from_u64(20);
const NOW: i64 = 1_900_000_000;
const IDLE: i64 = 7_200;
const LIFETIME: i64 = 86_400;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0065: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j59a-{name}-{}-{stamp}", std::process::id()));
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
    sqlx::raw_sql(ROWS_AT_0065)
        .execute(&db.pool)
        .await
        .expect("rows");
    db
}

fn session(id: u64, user: UserId, total_size: i64, chunk_size: i64) -> SessionRecord {
    SessionRecord {
        id: Snowflake::from_u64(id),
        user_id: user,
        channel_id: Some(GENERAL),
        dm_id: None,
        filename: format!("film-{id}.mkv"),
        content_type: Some("video/x-matroska".into()),
        total_size,
        chunk_size,
        chunk_count: rcord_proto::uploads::chunk_count(total_size, chunk_size).expect("chunks"),
        sha256: "ab".repeat(32),
        encrypted: false,
        spoiler: id.is_multiple_of(2),
        state: UploadSessionState::Open,
        attachment_id: None,
        created_at: NOW,
        expires_at: NOW + IDLE,
    }
}

fn free() -> Admission {
    Admission {
        personal_room: None,
        shared_room: None,
        personal_seen: 0,
        shared_seen: 0,
        held_mine: 0,
        held_total: 0,
        max_open: 10,
    }
}

fn lease(now: i64) -> Lease {
    Lease {
        now,
        idle_secs: IDLE,
        lifetime_secs: LIFETIME,
    }
}

fn chunk(index: u32, size: i64) -> ReceivedChunk<'static> {
    ReceivedChunk {
        index,
        size,
        digest: &[7u8; 32],
    }
}

#[tokio::test]
async fn migration_0066_adds_upload_sessions_on_a_0065_database() {
    let directory = scratch("migration-0066");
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
                .filter(|migration| migration.version <= 65)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0065");
    sqlx::raw_sql(ROWS_AT_0065)
        .execute(&old_pool)
        .await
        .expect("rows at 0065");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0066 on a 0065 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 70);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        70
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM users").await, 2);
    let first = session(100, BOB, 9 * 1024 * 1024, 4 * 1024 * 1024);
    assert_eq!(
        upload_sessions::open(pool, &first, free())
            .await
            .expect("open"),
        Ok(())
    );
    assert_eq!(
        upload_sessions::get(pool, first.id).await.expect("get"),
        Some(first.clone())
    );
    for refused in [
        "INSERT INTO upload_sessions (id, user_id, channel_id, dm_id, filename, total_size, chunk_size, chunk_count, sha256, created_at, updated_at, expires_at) VALUES (5, 1, 20, 20, 'a', 1, 1, 1, '0000000000000000000000000000000000000000000000000000000000000000', 1, 1, 2)",
        "INSERT INTO upload_sessions (id, user_id, channel_id, filename, total_size, chunk_size, chunk_count, sha256, created_at, updated_at, expires_at) VALUES (6, 1, 20, 'a', 1, 1, 1, 'court', 1, 1, 2)",
        "INSERT INTO upload_sessions (id, user_id, channel_id, filename, total_size, chunk_size, chunk_count, sha256, state, created_at, updated_at, expires_at) VALUES (7, 1, 20, 'a', 1, 1, 1, '0000000000000000000000000000000000000000000000000000000000000000', 'done', 1, 1, 2)",
        "INSERT INTO upload_sessions (id, user_id, channel_id, filename, total_size, chunk_size, chunk_count, sha256, created_at, updated_at, expires_at) VALUES (8, 1, 20, 'a', 0, 1, 1, '0000000000000000000000000000000000000000000000000000000000000000', 1, 1, 2)",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }
    sqlx::query("DELETE FROM users WHERE id = 2")
        .execute(pool)
        .await
        .expect("account removed");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM upload_sessions").await,
        0,
        "a removed account takes its sessions and their reservation with it"
    );
    db.pool.close().await;
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("scratch listing")
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(backups
        .iter()
        .any(|name| name.starts_with("pre-migration-0065-to-0070-")));
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn opening_reserves_quota_atomically_and_caps_open_sessions() {
    let db = seeded().await;
    let pool = &db.pool;
    let mib = 1024 * 1024;
    let personal = Admission {
        personal_room: Some(100 * mib),
        ..free()
    };
    assert_eq!(
        upload_sessions::open(pool, &session(100, ALICE, 60 * mib, 4 * mib), personal)
            .await
            .expect("first"),
        Ok(())
    );
    assert_eq!(
        upload_sessions::open(pool, &session(101, ALICE, 50 * mib, 4 * mib), personal)
            .await
            .expect("second"),
        Err(Refusal::PersonalFull),
        "the first reservation counts against the personal room"
    );
    assert_eq!(
        upload_sessions::open(
            pool,
            &session(102, ALICE, 30 * mib, 4 * mib),
            Admission {
                held_mine: 20 * mib,
                ..personal
            }
        )
        .await
        .expect("held"),
        Err(Refusal::PersonalFull),
        "bytes held by direct uploads in flight count too"
    );
    assert_eq!(
        upload_sessions::open(
            pool,
            &session(103, BOB, 50 * mib, 4 * mib),
            Admission {
                shared_room: Some(100 * mib),
                ..free()
            }
        )
        .await
        .expect("shared"),
        Err(Refusal::SharedFull),
        "the instance room sums every account"
    );
    assert_eq!(
        upload_sessions::reserved(pool, ALICE)
            .await
            .expect("reserved"),
        (60 * mib, 60 * mib)
    );
    for id in 110..119 {
        assert_eq!(
            upload_sessions::open(pool, &session(id, BOB, mib, 2 * mib), free())
                .await
                .expect("bob"),
            Ok(())
        );
    }
    assert_eq!(
        upload_sessions::open(pool, &session(119, BOB, mib, 2 * mib), free())
            .await
            .expect("tenth"),
        Ok(())
    );
    assert_eq!(
        upload_sessions::open(pool, &session(120, BOB, mib, 2 * mib), free())
            .await
            .expect("eleventh"),
        Err(Refusal::TooMany)
    );
    assert_eq!(
        upload_sessions::open_count(pool, BOB).await.expect("count"),
        10
    );
    assert_eq!(
        upload_sessions::unwritten_bytes(pool)
            .await
            .expect("unwritten"),
        70 * mib
    );
}

#[tokio::test]
async fn bytes_committed_after_the_rooms_were_read_still_count_at_opening() {
    let db = seeded().await;
    let pool = &db.pool;
    let mib = 1024 * 1024;
    let read_before = Admission {
        personal_room: Some(100 * mib),
        shared_room: Some(300 * mib),
        ..free()
    };
    sqlx::query(
        "INSERT INTO attachments (id, uploader_id, filename, stored_name, size_bytes)
         VALUES (700, 1, 'film.mkv', '700', ?)",
    )
    .bind(60 * mib)
    .execute(pool)
    .await
    .expect("alice attachment");
    assert_eq!(
        upload_sessions::open(pool, &session(130, ALICE, 50 * mib, 4 * mib), read_before)
            .await
            .expect("alice"),
        Err(Refusal::PersonalFull),
        "an upload finished between the quota read and the opening counts against the account"
    );
    assert_eq!(
        upload_sessions::open(
            pool,
            &session(132, ALICE, 50 * mib, 4 * mib),
            Admission {
                personal_room: Some(100 * mib),
                personal_seen: 60 * mib,
                ..free()
            }
        )
        .await
        .expect("fits"),
        Ok(()),
        "a reading that already included the attachment does not count it twice"
    );
    sqlx::query(
        "INSERT INTO attachments (id, uploader_id, filename, stored_name, size_bytes)
         VALUES (701, 2, 'serie.mkv', '701', ?)",
    )
    .bind(200 * mib)
    .execute(pool)
    .await
    .expect("bob attachment");
    assert_eq!(
        upload_sessions::open(
            pool,
            &session(133, BOB, 70 * mib, 4 * mib),
            Admission {
                shared_room: Some(300 * mib),
                shared_seen: 60 * mib,
                ..free()
            }
        )
        .await
        .expect("bob"),
        Err(Refusal::SharedFull),
        "bytes stored on the instance after the reading count against the instance room"
    );
    assert_eq!(
        upload_sessions::reserved(pool, ALICE)
            .await
            .expect("reserved"),
        (50 * mib, 50 * mib)
    );
}

#[tokio::test]
async fn chunks_are_recorded_once_and_slide_the_lease() {
    let db = seeded().await;
    let pool = &db.pool;
    let first = session(200, ALICE, 10, 4);
    upload_sessions::open(pool, &first, free())
        .await
        .expect("open")
        .expect("admitted");
    let later = NOW + 3_000;
    let progress = upload_sessions::record_chunk(pool, first.id, chunk(2, 2), lease(later))
        .await
        .expect("record")
        .expect("open session");
    assert_eq!(progress.count, 1);
    assert_eq!(progress.bytes, 2);
    assert_eq!(progress.expires_at, later + IDLE);
    let again = upload_sessions::record_chunk(pool, first.id, chunk(2, 2), lease(later))
        .await
        .expect("again")
        .expect("still open");
    assert_eq!(again.count, 1, "a chunk is recorded once");
    assert_eq!(
        upload_sessions::chunk_digest(pool, first.id, 2)
            .await
            .expect("digest"),
        Some(vec![7u8; 32])
    );
    assert_eq!(
        upload_sessions::chunk_digest(pool, first.id, 0)
            .await
            .expect("missing"),
        None
    );
    assert_eq!(
        upload_sessions::record_chunk(pool, first.id, chunk(1, 4), lease(later + IDLE))
            .await
            .expect("idle"),
        None,
        "two idle hours end a session"
    );
    let long = SessionRecord {
        expires_at: NOW + LIFETIME - 5,
        ..session(201, ALICE, 10, 4)
    };
    upload_sessions::open(pool, &long, free())
        .await
        .expect("long")
        .expect("admitted");
    let capped =
        upload_sessions::record_chunk(pool, long.id, chunk(0, 4), lease(NOW + LIFETIME - 10))
            .await
            .expect("late")
            .expect("lease still running");
    assert_eq!(
        capped.expires_at,
        NOW + LIFETIME,
        "a session never outlives its creation by more than a day"
    );
    upload_sessions::record_chunk(pool, first.id, chunk(0, 4), lease(later))
        .await
        .expect("first chunk")
        .expect("still open");
    assert_eq!(
        upload_sessions::chunks(pool, first.id)
            .await
            .expect("chunks"),
        vec![(0, 4), (2, 2)]
    );
    assert_eq!(
        upload_sessions::unwritten_bytes(pool).await.expect("left"),
        4 + 6
    );
}

#[tokio::test]
async fn completion_needs_every_chunk_and_runs_once() {
    let db = seeded().await;
    let pool = &db.pool;
    let first = session(300, ALICE, 10, 4);
    upload_sessions::open(pool, &first, free())
        .await
        .expect("open")
        .expect("admitted");
    upload_sessions::record_chunk(pool, first.id, chunk(0, 4), lease(NOW))
        .await
        .expect("chunk 0");
    assert_eq!(
        upload_sessions::begin_completion(pool, first.id, ALICE, NOW)
            .await
            .expect("early"),
        Completion::Missing(2)
    );
    assert_eq!(
        upload_sessions::begin_completion(pool, first.id, BOB, NOW)
            .await
            .expect("foreign"),
        Completion::Gone,
        "another account sees nothing"
    );
    for (index, size) in [(1, 4), (2, 2)] {
        upload_sessions::record_chunk(pool, first.id, chunk(index, size), lease(NOW))
            .await
            .expect("chunk");
    }
    let started = upload_sessions::begin_completion(pool, first.id, ALICE, NOW)
        .await
        .expect("complete");
    assert!(
        matches!(started, Completion::Started(ref record) if record.state == UploadSessionState::Completing)
    );
    assert_eq!(
        upload_sessions::begin_completion(pool, first.id, ALICE, NOW)
            .await
            .expect("twice"),
        Completion::Busy,
        "a second completion waits for the first"
    );
    assert_eq!(
        upload_sessions::record_chunk(pool, first.id, chunk(0, 4), lease(NOW))
            .await
            .expect("late chunk"),
        None,
        "no chunk lands during completion"
    );
    assert_eq!(
        upload_sessions::cancel(pool, first.id, ALICE)
            .await
            .expect("cancel"),
        None,
        "a completion in progress cannot be cancelled"
    );
    assert_eq!(
        upload_sessions::reserved(pool, ALICE).await.expect("held"),
        (10, 10)
    );
    let attachment = AttachmentId::from_u64(900);
    upload_sessions::finish(pool, first.id, attachment, NOW)
        .await
        .expect("finish");
    assert_eq!(
        upload_sessions::begin_completion(pool, first.id, ALICE, NOW)
            .await
            .expect("after"),
        Completion::Done(Some(attachment))
    );
    assert_eq!(
        upload_sessions::reserved(pool, ALICE)
            .await
            .expect("released"),
        (0, 0),
        "a finished session no longer reserves quota"
    );
    assert!(upload_sessions::chunks(pool, first.id)
        .await
        .expect("chunks")
        .is_empty());
    assert_eq!(
        upload_sessions::cancel(pool, first.id, ALICE)
            .await
            .expect("forget"),
        Some(UploadSessionState::Done)
    );
}

#[tokio::test]
async fn expiry_and_restart_release_every_reservation() {
    let db = seeded().await;
    let pool = &db.pool;
    let stale = session(400, ALICE, 10, 4);
    let busy = session(401, ALICE, 10, 4);
    let fresh = SessionRecord {
        expires_at: NOW + IDLE * 3,
        ..session(402, BOB, 10, 4)
    };
    for record in [&stale, &busy, &fresh] {
        upload_sessions::open(pool, record, free())
            .await
            .expect("open")
            .expect("admitted");
    }
    for index in 0..3 {
        let size = if index == 2 { 2 } else { 4 };
        upload_sessions::record_chunk(pool, busy.id, chunk(index, size), lease(NOW))
            .await
            .expect("chunk");
    }
    upload_sessions::begin_completion(pool, busy.id, ALICE, NOW)
        .await
        .expect("completing");
    let after = NOW + IDLE + 1;
    assert_eq!(
        upload_sessions::take_expired(pool, after)
            .await
            .expect("expired"),
        vec![stale.id],
        "a completion in progress is never swept"
    );
    assert_eq!(upload_sessions::recover(pool).await.expect("restart"), 1);
    assert_eq!(
        upload_sessions::get(pool, busy.id)
            .await
            .expect("busy")
            .map(|record| record.state),
        Some(UploadSessionState::Open)
    );
    assert_eq!(
        upload_sessions::take_expired(pool, after)
            .await
            .expect("second sweep"),
        vec![busy.id]
    );
    assert_eq!(
        upload_sessions::reserved(pool, ALICE).await.expect("alice"),
        (0, 10)
    );
    assert_eq!(
        upload_sessions::known_ids(pool).await.expect("known"),
        [fresh.id.as_u64()].into_iter().collect()
    );
    assert_eq!(
        upload_sessions::open_before(pool, NOW + 1)
            .await
            .expect("older"),
        vec![fresh.id]
    );
    assert!(upload_sessions::remove(pool, fresh.id)
        .await
        .expect("remove"));
    assert!(!upload_sessions::remove(pool, fresh.id).await.expect("gone"));
    assert_eq!(
        upload_sessions::list_for(pool, BOB, NOW)
            .await
            .expect("list"),
        Vec::new()
    );
}
