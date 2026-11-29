use super::echo::{self, AfkMentionRow, MentionOutcome, NewAfk};
use crate::Db;
use rcord_proto::echo::{snowflake_floor, AFK_MENTIONS_MAX};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId, RCORD_EPOCH_MS};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const ARENA: GuildId = GuildId::from_u64(100);
const GENERAL: ChannelId = ChannelId::from_u64(200);
const GAMES: ChannelId = ChannelId::from_u64(201);
const SECRET: ChannelId = ChannelId::from_u64(202);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO user_afk (user_id, reason, since, previous_status) VALUES (1, 'Pause', 1700, 'online');";

const SEED: &str = "INSERT INTO users (id, username, password_hash, display_name) VALUES (1, 'alice', 'hash-a', 'Alice');
     INSERT INTO users (id, username, password_hash, display_name) VALUES (2, 'bob', 'hash-b', '');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (100, 1, '2026-01-10 08:00:00');
     INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (100, 2, '2026-11-25 08:00:00');
     INSERT INTO guild_members (guild_id, user_id, joined_at) VALUES (100, 3, '2026-11-28 08:00:00');
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'général', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (201, 100, 'jeux', 'text', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (202, 100, 'secret', 'text', 2);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j44-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0041(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 41)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0041");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0041 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0042 on a 0041 database")
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

async fn count(pool: &SqlitePool, sql: &str) -> i64 {
    sqlx::query_scalar::<_, i64>(sql)
        .fetch_one(pool)
        .await
        .expect(sql)
}

fn message_at(unix_secs: i64, sequence: u64) -> u64 {
    let millis = u64::try_from(unix_secs).expect("positive") * 1000 - RCORD_EPOCH_MS;
    (millis << 22) | sequence
}

async fn post(pool: &SqlitePool, id: u64, channel: ChannelId, author: UserId) {
    sqlx::query("INSERT INTO messages (id, channel_id, author_id, content) VALUES (?, ?, ?, 'x')")
        .bind(id as i64)
        .bind(channel.as_u64() as i64)
        .bind(author.as_u64() as i64)
        .execute(pool)
        .await
        .expect("message");
}

async fn away(pool: &SqlitePool, user_id: UserId, absence_id: i64) {
    echo::set_afk(
        pool,
        &NewAfk {
            user_id,
            reason: "réunion",
            since: 1_000,
            until: Some(2_800),
            previous_status: Some("online"),
            absence_id,
        },
    )
    .await
    .expect("afk");
}

fn mention(user_id: UserId, message: u64, absence_id: i64, created_at: i64) -> AfkMentionRow {
    AfkMentionRow {
        user_id,
        message_id: MessageId::from_u64(message),
        absence_id,
        guild_id: Some(ARENA),
        channel_id: Some(GENERAL),
        dm_id: None,
        author_id: BOB,
        created_at,
    }
}

#[tokio::test]
async fn migration_0042_gives_each_running_absence_a_token_and_an_empty_recap() {
    let directory = scratch("migration");
    let db = migrated_from_0041(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 42);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        42
    );
    let restored = echo::afk_of(pool, ALICE).await.expect("afk").expect("kept");
    assert_eq!(restored.absence_id, 1700);
    assert_eq!((restored.until, restored.missed), (None, 0));
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_afk_mentions").await,
        0
    );
    assert!(sqlx::query(
        "INSERT INTO user_afk_mentions (user_id, message_id, absence_id, guild_id, channel_id, dm_id, author_id, created_at)
         VALUES (1, 5, 1700, 100, NULL, 300, 1, 1)"
    )
    .execute(pool)
    .await
    .is_err());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn mentions_attach_only_to_the_running_absence_and_overflow_is_counted() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        echo::record_mention(pool, &mention(ALICE, 10, 7, 1_100), AFK_MENTIONS_MAX)
            .await
            .expect("no absence"),
        MentionOutcome::Ignored
    );
    away(pool, ALICE, 7).await;
    assert_eq!(
        echo::record_mention(pool, &mention(ALICE, 10, 6, 1_100), AFK_MENTIONS_MAX)
            .await
            .expect("stale absence"),
        MentionOutcome::Ignored
    );
    for message in 10..12 {
        assert_eq!(
            echo::record_mention(pool, &mention(ALICE, message, 7, 1_100), 2)
                .await
                .expect("recorded"),
            MentionOutcome::Recorded
        );
    }
    assert_eq!(
        echo::record_mention(pool, &mention(ALICE, 10, 7, 1_100), 3)
            .await
            .expect("duplicate"),
        MentionOutcome::Ignored
    );
    assert_eq!(
        echo::record_mention(pool, &mention(ALICE, 12, 7, 1_100), 2)
            .await
            .expect("full"),
        MentionOutcome::Missed
    );
    let listed = echo::mentions_of(pool, ALICE).await.expect("listed");
    assert_eq!(
        listed
            .iter()
            .map(|row| row.message_id.as_u64())
            .collect::<Vec<_>>(),
        [10, 11]
    );
    let (ended, mentions) = echo::end_absence(pool, ALICE, Some(7), 1_500)
        .await
        .expect("end")
        .expect("was away");
    assert_eq!((mentions, ended.missed, ended.until), (2, 1, Some(2_800)));
    assert_eq!(
        echo::record_mention(pool, &mention(ALICE, 13, 7, 1_200), AFK_MENTIONS_MAX)
            .await
            .expect("after return"),
        MentionOutcome::Ignored
    );
    assert_eq!(echo::mentions_of(pool, ALICE).await.expect("kept").len(), 2);
}

#[tokio::test]
async fn recaps_are_forgotten_on_demand_and_swept_when_stale() {
    let db = seeded().await;
    let pool = &db.pool;
    away(pool, ALICE, 7).await;
    echo::record_mention(pool, &mention(ALICE, 10, 7, 1_000), AFK_MENTIONS_MAX)
        .await
        .expect("first");
    echo::end_absence(pool, ALICE, Some(7), 1_100)
        .await
        .expect("end")
        .expect("ended");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_afk_mentions WHERE closed_at = 1100"
        )
        .await,
        1
    );
    away(pool, ALICE, 8).await;
    echo::record_mention(pool, &mention(ALICE, 11, 8, 5_000), AFK_MENTIONS_MAX)
        .await
        .expect("second");
    away(pool, BOB, 9).await;
    echo::record_mention(pool, &mention(BOB, 12, 9, 100), AFK_MENTIONS_MAX)
        .await
        .expect("old but running");
    assert_eq!(
        echo::forget_mentions(pool, ALICE, Some(8))
            .await
            .expect("forget closed"),
        1
    );
    assert_eq!(
        echo::mentions_of(pool, ALICE)
            .await
            .expect("running kept")
            .len(),
        1
    );
    assert_eq!(
        echo::sweep_mentions(pool, 50, 90_000)
            .await
            .expect("nothing stale"),
        0,
        "running absences keep their mentions whatever their age"
    );
    echo::end_absence(pool, ALICE, Some(8), 100_000)
        .await
        .expect("end second")
        .expect("ended");
    assert_eq!(
        echo::sweep_mentions(pool, 50, 99_999)
            .await
            .expect("fresh return"),
        0,
        "a long absence keeps its recap for a day after the return"
    );
    assert_eq!(
        echo::sweep_mentions(pool, 50, 100_001)
            .await
            .expect("closed recap"),
        1
    );
    assert_eq!(
        echo::sweep_mentions(pool, 200, 0).await.expect("too old"),
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_afk_mentions").await,
        0
    );
    assert_eq!(
        echo::forget_mentions(pool, BOB, None)
            .await
            .expect("nothing left"),
        0
    );
}

#[tokio::test]
async fn scope_tallies_count_only_the_listed_channels_outside_threads() {
    let db = seeded().await;
    let pool = &db.pool;
    let now = 1_900_000_000;
    let floor = snowflake_floor(now - 30 * 86_400);
    let week = snowflake_floor(now - 7 * 86_400);
    let old = message_at(now - 40 * 86_400, 1);
    let month = message_at(now - 20 * 86_400 + 3_600 * 3, 2);
    let recent = message_at(now - 86_400, 3);
    post(pool, old, GENERAL, ALICE).await;
    post(pool, month, GENERAL, BOB).await;
    for offset in 0..3 {
        post(pool, recent + offset, GENERAL, ALICE).await;
    }
    post(pool, recent + 10, GAMES, CAROL).await;
    post(pool, recent + 11, SECRET, CAROL).await;
    post(pool, recent + 12, GENERAL, CAROL).await;
    sqlx::query("UPDATE messages SET deleted = 1 WHERE id = ?")
        .bind((recent + 12) as i64)
        .execute(pool)
        .await
        .expect("deleted");
    sqlx::raw_sql(
        "INSERT INTO threads (id, guild_id, parent_channel_id, creator_id, name, created_at)
         VALUES (900, 100, 200, 3, 'fil', 1)",
    )
    .execute(pool)
    .await
    .expect("thread");
    post(pool, recent + 13, GENERAL, CAROL).await;
    sqlx::query("UPDATE messages SET thread_id = 900 WHERE id = ?")
        .bind((recent + 13) as i64)
        .execute(pool)
        .await
        .expect("threaded");
    sqlx::query("UPDATE messages SET pinned = 1 WHERE id = ?")
        .bind(month as i64)
        .execute(pool)
        .await
        .expect("pinned");
    let visible = [GENERAL, GAMES];
    let tally = echo::scope_tally(pool, &visible, ALICE, floor, week, 5)
        .await
        .expect("tally");
    assert_eq!(
        (
            tally.messages,
            tally.messages_week,
            tally.authors,
            tally.mine
        ),
        (5, 4, 3, 3)
    );
    assert_eq!(
        tally
            .top_authors
            .iter()
            .map(|author| (author.name.as_str(), author.messages))
            .collect::<Vec<_>>(),
        [("Alice", 3), ("bob", 1), ("carol", 1)]
    );
    let hours = rcord_proto::echo::hour_buckets(&tally.hours_utc);
    assert_eq!(hours.iter().sum::<i64>(), 5);
    let only_general = echo::scope_tally(pool, &[GENERAL], BOB, floor, week, 1)
        .await
        .expect("general");
    assert_eq!((only_general.messages, only_general.mine), (4, 1));
    assert_eq!(only_general.top_authors.len(), 1);
    let empty = echo::scope_tally(pool, &[], ALICE, floor, week, 5)
        .await
        .expect("empty");
    assert_eq!((empty.messages, empty.top_authors.len()), (0, 0));
    let (first, pinned) = echo::channel_extremes(pool, GENERAL)
        .await
        .expect("extremes");
    assert_eq!((first.map(|id| id.as_u64()), pinned), (Some(old), 1));
    let ranking = echo::channel_ranking(pool, &visible, floor, 5)
        .await
        .expect("ranking");
    assert_eq!(
        ranking
            .iter()
            .map(|(id, name, sent)| (id.as_u64(), name.as_str(), *sent))
            .collect::<Vec<_>>(),
        [(200, "général", 4), (201, "jeux", 1)]
    );
    assert!(echo::channel_ranking(pool, &[], floor, 5)
        .await
        .expect("none")
        .is_empty());
    let week_start = 1_795_305_600;
    let (members, newcomers, joined) = echo::membership_tally(pool, ARENA, ALICE, week_start)
        .await
        .expect("members");
    assert_eq!((members, newcomers), (3, 2));
    assert_eq!(joined, Some(1_768_032_000));
}

#[tokio::test]
async fn the_export_lists_the_absence_its_mentions_and_voice_days() {
    let db = seeded().await;
    let pool = &db.pool;
    away(pool, ALICE, 7).await;
    post(pool, 10, GENERAL, BOB).await;
    post(pool, 12, SECRET, BOB).await;
    sqlx::query("UPDATE messages SET deleted = 1 WHERE id = 12")
        .execute(pool)
        .await
        .expect("deleted");
    for message in [10, 11, 12] {
        echo::record_mention(pool, &mention(ALICE, message, 7, 1_100), AFK_MENTIONS_MAX)
            .await
            .expect("mention");
    }
    assert_eq!(echo::mentions_of(pool, ALICE).await.expect("kept").len(), 3);
    let visible = echo::visible_mentions(pool, ALICE).await.expect("visible");
    assert_eq!(
        visible
            .iter()
            .map(|mention| (mention.row.message_id.as_u64(), mention.encrypted))
            .collect::<Vec<_>>(),
        [(10, false)]
    );
    echo::add_voice_seconds(pool, &[(ALICE, 20_000, 120), (ALICE, 20_001, 30)])
        .await
        .expect("voice");
    let export = super::export::head(pool, ALICE, rcord_proto::ids::SessionId::from_u64(1), 5)
        .await
        .expect("export")
        .expect("account");
    let afk = export.echo.afk.expect("absence");
    assert_eq!(
        (afk.reason.as_str(), afk.since, afk.until),
        ("réunion", 1_000, Some(2_800))
    );
    assert_eq!(export.echo.afk_mentions.len(), 1);
    assert_eq!(export.echo.afk_mentions[0].author_id, BOB);
    assert_eq!(
        export
            .echo
            .voice_days
            .iter()
            .map(|day| (day.day, day.seconds))
            .collect::<Vec<_>>(),
        [(20_000, 120), (20_001, 30)]
    );
}
