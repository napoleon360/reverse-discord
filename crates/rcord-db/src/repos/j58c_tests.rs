use super::dms::{self, DepartureNotice};
use super::instance::{self, AccountDeletion};
use super::online_alerts::{self, WatchOutcome};
use super::summaries::{self, Generated, ReportOutcome, SourceMessage, StoreOutcome};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, Snowflake, UserId};
use rcord_proto::summaries::{GroupEvent, ONLINE_ALERTS_MAX};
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
const GUILD: GuildId = GuildId::from_u64(10);
const GENERAL: ChannelId = ChannelId::from_u64(20);
const SPOILED: ChannelId = ChannelId::from_u64(21);
const QUIET: ChannelId = ChannelId::from_u64(22);
const GROUP: ChannelId = ChannelId::from_u64(60);
const OLD_GROUP: ChannelId = ChannelId::from_u64(61);
const NOW: i64 = 1_900_000_000;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0061: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO users (id, username, password_hash) VALUES (4, 'dave', 'hash-d');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position, default_spoiler) VALUES (21, 10, 'intrigues', 'text', 1, 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (22, 10, 'calme', 'text', 2);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (100, 20, 1, 'On part samedi ?');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (101, 20, 2, 'Oui, à 9 h');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (102, 20, 3, 'Je prends la voiture');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (103, 20, 1, 'Parfait');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (104, 21, 2, 'Le meurtrier est...');
     INSERT INTO user_ui_preferences (user_id, updated_at) VALUES (2, 5);
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 2, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (2, 1, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 3, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (3, 1, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 4, 'pending_out');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (4, 1, 'pending_in');
     INSERT INTO dm_channels (id, is_group, name, owner_id) VALUES (60, 1, 'Sortie', 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (60, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (60, 2);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (60, 3);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (5000, 60, 2, 'coucou');
     INSERT INTO dm_channels (id, is_group, name, owner_id) VALUES (61, 1, 'Ancien', 2);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (61, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (61, 2);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (70, 61, 2, 'il y a longtemps');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j58c-{name}-{}-{stamp}", std::process::id()));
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
    sqlx::raw_sql(ROWS_AT_0061)
        .execute(&db.pool)
        .await
        .expect("rows");
    db
}

async fn summarized() -> Db {
    let db = seeded().await;
    sqlx::query("UPDATE guilds SET summaries_enabled = 1")
        .execute(&db.pool)
        .await
        .expect("summaries on");
    db
}

fn source(id: u64, author: UserId, content: &str) -> SourceMessage {
    SourceMessage {
        id: MessageId::from_u64(id),
        author_id: author,
        author_name: String::new(),
        content: content.into(),
        spoiler: false,
    }
}

async fn covered_general(pool: &SqlitePool) -> Vec<SourceMessage> {
    summaries::covered(
        pool,
        GENERAL,
        MessageId::from_u64(100),
        MessageId::from_u64(103),
        50,
    )
    .await
    .expect("covered")
}

fn generated<'a>(id: u64, covered: &'a [SourceMessage], topic: &'a str) -> Generated<'a> {
    Generated {
        id: Snowflake::from_u64(id),
        guild_id: GUILD,
        channel_id: GENERAL,
        topic,
        summary: "Organisation de la sortie de samedi.",
        covered,
        model: "llama3.2",
        now: NOW,
    }
}

async fn listed(pool: &SqlitePool, viewer: UserId) -> Vec<rcord_proto::summaries::ChannelSummary> {
    summaries::list(pool, GENERAL, viewer, false, None, None, 10)
        .await
        .expect("list")
        .0
}

#[tokio::test]
async fn migration_0062_adds_alerts_notices_and_summaries_and_keeps_rows() {
    let directory = scratch("migration-0062");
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
                .filter(|migration| migration.version <= 61)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0061");
    sqlx::raw_sql(ROWS_AT_0061)
        .execute(&old_pool)
        .await
        .expect("rows at 0061");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0062 on a 0061 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 84);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        84
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM messages").await, 5);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE group_event IS NULL"
        )
        .await,
        2
    );
    assert_eq!(
        count(pool, "SELECT summaries_enabled FROM guilds WHERE id = 10").await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT summaries_disabled FROM channels WHERE id = 20"
        )
        .await,
        0
    );
    let kept = super::preferences::ui(pool, BOB)
        .await
        .expect("preferences");
    assert!(kept.friend_online_alerts);
    assert!(kept.missed_digest);
    assert_eq!(kept.updated_at, Some(5));
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0061-to-0084-")),
        "{backups:?}"
    );
    for refused in [
        "UPDATE dm_messages SET group_event = 'join' WHERE id = 70",
        "INSERT INTO user_online_alerts (user_id, friend_id, created_at) VALUES (1, 1, 0)",
        "UPDATE user_ui_preferences SET friend_online_alerts = 2",
        "UPDATE guilds SET summaries_enabled = 2",
        "UPDATE channels SET summaries_disabled = 3",
        "INSERT INTO channel_summaries (id, guild_id, channel_id, topic, summary, first_message_id, last_message_id, message_count, participant_count, model, created_at) VALUES (1, 10, 20, '', 'x', 1, 2, 1, 1, 'm', 0)",
        "INSERT INTO channel_summaries (id, guild_id, channel_id, topic, summary, first_message_id, last_message_id, message_count, participant_count, model, created_at) VALUES (1, 10, 20, 't', 'x', 3, 2, 1, 1, 'm', 0)",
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
async fn online_alerts_need_a_mutual_friend_follow_the_switch_and_end_with_the_friendship() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        online_alerts::add(pool, ALICE, DAVE, NOW)
            .await
            .expect("add"),
        WatchOutcome::NotFriend
    );
    assert_eq!(
        online_alerts::add(pool, ALICE, ALICE, NOW)
            .await
            .expect("self"),
        WatchOutcome::NotFriend
    );
    assert_eq!(
        online_alerts::add(pool, ALICE, BOB, NOW)
            .await
            .expect("add"),
        WatchOutcome::Added
    );
    assert_eq!(
        online_alerts::add(pool, ALICE, BOB, NOW + 1)
            .await
            .expect("again"),
        WatchOutcome::AlreadyWatched
    );
    assert_eq!(
        online_alerts::add(pool, CAROL, ALICE, NOW)
            .await
            .expect("carol"),
        WatchOutcome::Added
    );
    assert_eq!(online_alerts::list(pool, ALICE).await.expect("list"), [BOB]);
    assert_eq!(
        online_alerts::watchers(pool, BOB).await.expect("watchers"),
        [ALICE]
    );
    sqlx::query("INSERT INTO user_ui_preferences (user_id, updated_at, friend_online_alerts) VALUES (1, 0, 0)")
        .execute(pool)
        .await
        .expect("switch off");
    assert!(online_alerts::watchers(pool, BOB)
        .await
        .expect("muted")
        .is_empty());
    sqlx::query("UPDATE user_ui_preferences SET friend_online_alerts = 1 WHERE user_id = 1")
        .execute(pool)
        .await
        .expect("switch on");
    let exported = online_alerts::exported(pool, ALICE).await.expect("export");
    assert_eq!(exported.len(), 1);
    assert_eq!(exported[0].username, "bob");
    let removal = super::friends::remove(pool, BOB, ALICE)
        .await
        .expect("unfriend")
        .expect("was a friend");
    assert_eq!(removal.alerts_severed, [ALICE]);
    assert!(online_alerts::list(pool, ALICE)
        .await
        .expect("list")
        .is_empty());
    assert!(online_alerts::watchers(pool, BOB)
        .await
        .expect("none")
        .is_empty());
    let blocking = super::friends::block(pool, ALICE, CAROL)
        .await
        .expect("block");
    assert_eq!(blocking.alerts_severed, [CAROL]);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_online_alerts").await,
        0
    );
}

#[tokio::test]
async fn online_alerts_are_capped_and_forgotten_with_the_account() {
    let db = seeded().await;
    let pool = &db.pool;
    for index in 0..=ONLINE_ALERTS_MAX as i64 {
        let friend = 1_000 + index;
        sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, ?, 'hash')")
            .bind(friend)
            .bind(format!("ami{index}"))
            .execute(pool)
            .await
            .expect("user");
        for (left, right) in [(1, friend), (friend, 1)] {
            sqlx::query(
                "INSERT INTO relationships (user_id, target_id, kind) VALUES (?, ?, 'friend')",
            )
            .bind(left)
            .bind(right)
            .execute(pool)
            .await
            .expect("friendship");
        }
    }
    for index in 0..ONLINE_ALERTS_MAX as u64 {
        assert_eq!(
            online_alerts::add(pool, ALICE, UserId::from_u64(1_000 + index), NOW)
                .await
                .expect("add"),
            WatchOutcome::Added
        );
    }
    assert_eq!(
        online_alerts::add(
            pool,
            ALICE,
            UserId::from_u64(1_000 + ONLINE_ALERTS_MAX as u64),
            NOW
        )
        .await
        .expect("over"),
        WatchOutcome::LimitReached
    );
    online_alerts::add(pool, UserId::from_u64(1_000), ALICE, NOW)
        .await
        .expect("reverse");
    let mut connection = pool.acquire().await.expect("connection");
    let owners = online_alerts::forget_user(&mut connection, ALICE)
        .await
        .expect("forget");
    assert_eq!(owners, [UserId::from_u64(1_000)]);
    drop(connection);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_online_alerts").await,
        0
    );
}

#[tokio::test]
async fn a_departure_posts_a_notice_that_neither_counts_as_unread_nor_as_activity() {
    let db = seeded().await;
    let pool = &db.pool;
    sqlx::query("INSERT INTO dm_read_states (user_id, dm_id, last_read_message_id, unread_count) VALUES (2, 60, 5000, 0), (3, 60, 5000, 0)")
        .execute(pool)
        .await
        .expect("read states");
    let departure = dms::leave_group(
        pool,
        GROUP,
        ALICE,
        Some(DepartureNotice {
            id: MessageId::from_u64(9_000),
            name: "Alice",
        }),
    )
    .await
    .expect("leave")
    .expect("member");
    assert!(!departure.emptied);
    assert_eq!(departure.owner_id, Some(BOB));
    let notice = departure.notice.expect("notice");
    assert_eq!(notice.group_event, Some(GroupEvent::Leave));
    assert_eq!(notice.content, "Alice");
    assert_eq!(notice.author_id, ALICE);
    let stored = dms::get_message(pool, notice.id)
        .await
        .expect("read")
        .expect("stored");
    assert_eq!(stored.group_event, Some(GroupEvent::Leave));
    assert_eq!(
        count(
            pool,
            "SELECT SUM(unread_count) FROM dm_read_states WHERE dm_id = 60"
        )
        .await,
        0
    );
    let mut tx = super::begin_immediate(pool).await.expect("tx");
    super::read_states::recount_dm(&mut tx, GROUP)
        .await
        .expect("recount");
    tx.commit().await.expect("commit");
    assert_eq!(
        count(
            pool,
            "SELECT SUM(unread_count) FROM dm_read_states WHERE dm_id = 60"
        )
        .await,
        0
    );
    let mark = super::read_states::dm(pool, BOB, GROUP)
        .await
        .expect("mark")
        .expect("member");
    assert_eq!(mark.last_message_id, Some(MessageId::from_u64(5_000)));
    assert!(super::read_states::dms(pool, BOB)
        .await
        .expect("marks")
        .iter()
        .all(|state| state.last_message_id != Some(MessageId::from_u64(9_000))));
    sqlx::query("INSERT INTO dm_closures (user_id, dm_id, closed_through) VALUES (2, 60, 5000)")
        .execute(pool)
        .await
        .expect("closure");
    assert!(dms::list_open_for_user(pool, BOB)
        .await
        .expect("open")
        .iter()
        .all(|channel| channel.id != GROUP));
    sqlx::query("DELETE FROM dm_closures WHERE user_id = 2 AND dm_id = 60")
        .execute(pool)
        .await
        .expect("reopen");
    let inactive = dms::inactive_groups(pool, BOB, 6_000)
        .await
        .expect("inactive");
    let ids: Vec<ChannelId> = inactive.iter().map(|(group, _)| group.id).collect();
    assert_eq!(ids, [OLD_GROUP, GROUP]);
    assert_eq!(inactive[0].1, 70);
    assert_eq!(inactive[1].1, 5_000);
    assert!(dms::inactive_groups(pool, BOB, 70)
        .await
        .expect("none")
        .is_empty());
    let silent = dms::leave_group(pool, GROUP, CAROL, None)
        .await
        .expect("silent")
        .expect("member");
    assert!(silent.notice.is_none());
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE dm_id = 60 AND group_event = 'leave'"
        )
        .await,
        1
    );
    let last = dms::leave_group(
        pool,
        GROUP,
        BOB,
        Some(DepartureNotice {
            id: MessageId::from_u64(9_001),
            name: "Bob",
        }),
    )
    .await
    .expect("last")
    .expect("member");
    assert!(last.emptied);
    assert!(last.notice.is_none());
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM dm_messages WHERE dm_id = 60").await,
        0
    );
    assert!(dms::leave_group(pool, OLD_GROUP, CAROL, None)
        .await
        .expect("stranger")
        .is_none());
}

#[tokio::test]
async fn a_summary_goes_stale_when_a_covered_message_changes_and_never_lists_meanwhile() {
    let db = summarized().await;
    let pool = &db.pool;
    let covered = covered_general(pool).await;
    assert_eq!(covered.len(), 4);
    assert_eq!(covered[0].author_name, "alice");
    let print = summaries::fingerprint(&covered);
    assert_eq!(
        summaries::store(pool, &generated(500, &covered, "Sortie de samedi"), print)
            .await
            .expect("store"),
        StoreOutcome::Stored
    );
    let shown = listed(pool, ALICE).await;
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].message_count, 4);
    assert_eq!(shown[0].participant_count, 3);
    assert_eq!(shown[0].report_count, None);
    assert_eq!(
        count(
            pool,
            "SELECT last_message_id FROM channel_summary_cursors WHERE channel_id = 20"
        )
        .await,
        103
    );
    sqlx::query("UPDATE messages SET edited = 1 WHERE id = 101")
        .execute(pool)
        .await
        .expect("flag only");
    assert_eq!(listed(pool, ALICE).await.len(), 1);
    sqlx::query("UPDATE messages SET content = 'Non, dimanche' WHERE id = 101")
        .execute(pool)
        .await
        .expect("edit");
    assert!(listed(pool, ALICE).await.is_empty());
    assert_eq!(summaries::stale(pool, 10).await.expect("stale").len(), 1);
    let refreshed = covered_general(pool).await;
    assert_eq!(
        summaries::replace(pool, &generated(500, &covered, "Ancien"), print)
            .await
            .expect("mismatch"),
        StoreOutcome::ChangedMeanwhile
    );
    assert_eq!(
        summaries::replace(
            pool,
            &generated(500, &refreshed, "Sortie de dimanche"),
            summaries::fingerprint(&refreshed)
        )
        .await
        .expect("replace"),
        StoreOutcome::Replaced
    );
    let shown = listed(pool, BOB).await;
    assert_eq!(shown[0].topic, "Sortie de dimanche");
    sqlx::query("UPDATE messages SET deleted = 1 WHERE id = 102")
        .execute(pool)
        .await
        .expect("soft delete");
    assert!(listed(pool, ALICE).await.is_empty());
    let shrunk = covered_general(pool).await;
    assert_eq!(shrunk.len(), 3);
    summaries::replace(
        pool,
        &generated(500, &shrunk, "Sortie"),
        summaries::fingerprint(&shrunk),
    )
    .await
    .expect("replace");
    sqlx::query("DELETE FROM messages WHERE id = 103")
        .execute(pool)
        .await
        .expect("hard delete");
    assert!(listed(pool, ALICE).await.is_empty());
    assert!(summaries::delete(pool, Snowflake::from_u64(500), GENERAL)
        .await
        .expect("delete"));
    assert!(!summaries::delete(pool, Snowflake::from_u64(500), GENERAL)
        .await
        .expect("gone"));
}

#[tokio::test]
async fn a_deleted_account_makes_the_topics_that_quote_it_stale() {
    let db = summarized().await;
    let pool = &db.pool;
    let covered = covered_general(pool).await;
    assert_eq!(covered[1].author_name, "bob");
    let print = summaries::fingerprint(&covered);
    summaries::store(pool, &generated(500, &covered, "Sortie de samedi"), print)
        .await
        .expect("store");
    sqlx::query("INSERT INTO messages (id, channel_id, author_id, content) VALUES (200, 22, 3, 'Calme plat')")
        .execute(pool)
        .await
        .expect("quiet message");
    let quiet = summaries::covered(
        pool,
        QUIET,
        MessageId::from_u64(200),
        MessageId::from_u64(200),
        50,
    )
    .await
    .expect("quiet covered");
    summaries::store(
        pool,
        &Generated {
            channel_id: QUIET,
            ..generated(501, &quiet, "Calme")
        },
        summaries::fingerprint(&quiet),
    )
    .await
    .expect("store quiet");
    let deletion = instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", NOW)
        .await
        .expect("delete account");
    assert!(matches!(deletion, AccountDeletion::Deleted(_)));
    assert!(listed(pool, ALICE).await.is_empty());
    let stale = summaries::stale(pool, 10).await.expect("stale");
    assert_eq!(stale.len(), 1);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM channel_summaries WHERE id = 501 AND stale = 0"
        )
        .await,
        1
    );
    let refreshed = covered_general(pool).await;
    assert_eq!(refreshed.len(), 4);
    assert!(refreshed.iter().all(|message| message.author_name != "bob"));
}

#[tokio::test]
async fn a_deleted_account_leaves_no_name_in_its_notices_nor_in_a_topic_written_meanwhile() {
    let db = summarized().await;
    let pool = &db.pool;
    dms::leave_group(
        pool,
        GROUP,
        BOB,
        Some(DepartureNotice {
            id: MessageId::from_u64(9_000),
            name: "Bob",
        }),
    )
    .await
    .expect("leave")
    .expect("member");
    let covered = covered_general(pool).await;
    assert_eq!(covered[1].author_name, "bob");
    let print = summaries::fingerprint(&covered);
    let deletion = instance::delete_account(pool, BOB, "deleted:2", "Utilisateur supprimé", NOW)
        .await
        .expect("delete account");
    assert!(matches!(deletion, AccountDeletion::Deleted(_)));
    let notice = dms::get_message(pool, MessageId::from_u64(9_000))
        .await
        .expect("read")
        .expect("kept");
    assert_eq!(notice.group_event, Some(GroupEvent::Leave));
    assert_eq!(notice.author_id, BOB);
    assert_eq!(notice.content, "Utilisateur supprimé");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages_fts WHERE dm_messages_fts MATCH 'bob'"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE id = 5000 AND content = 'coucou'"
        )
        .await,
        1
    );
    assert_eq!(
        summaries::store(pool, &generated(502, &covered, "Sortie de samedi"), print)
            .await
            .expect("store"),
        StoreOutcome::StoredStale
    );
    assert!(listed(pool, ALICE).await.is_empty());
    assert_eq!(summaries::stale(pool, 10).await.expect("stale").len(), 1);
}

#[tokio::test]
async fn a_change_between_reading_and_storing_stores_the_summary_as_stale() {
    let db = summarized().await;
    let pool = &db.pool;
    let covered = covered_general(pool).await;
    let print = summaries::fingerprint(&covered);
    sqlx::query("UPDATE messages SET spoiler = 1 WHERE id = 100")
        .execute(pool)
        .await
        .expect("masked meanwhile");
    assert_eq!(
        summaries::store(pool, &generated(501, &covered, "Sortie"), print)
            .await
            .expect("store"),
        StoreOutcome::StoredStale
    );
    assert!(listed(pool, ALICE).await.is_empty());
    let mixed = [
        source(100, ALICE, "a"),
        source(101, BOB, "b"),
        source(102, ALICE, "c"),
    ];
    assert_eq!(summaries::participants(&mixed), 2);
    assert_ne!(
        summaries::fingerprint(&mixed[..2]),
        summaries::fingerprint(&mixed[1..])
    );
}

#[tokio::test]
async fn reports_count_once_per_member_and_retention_sweeps_old_topics() {
    let db = summarized().await;
    let pool = &db.pool;
    let covered = covered_general(pool).await;
    let print = summaries::fingerprint(&covered);
    summaries::store(pool, &generated(502, &covered, "Sortie"), print)
        .await
        .expect("store");
    let id = Snowflake::from_u64(502);
    assert_eq!(
        summaries::report(pool, id, GENERAL, ALICE, NOW)
            .await
            .expect("report"),
        ReportOutcome::Counted(1)
    );
    assert_eq!(
        summaries::report(pool, id, GENERAL, ALICE, NOW)
            .await
            .expect("again"),
        ReportOutcome::AlreadyReported(1)
    );
    assert_eq!(
        summaries::report(pool, id, QUIET, BOB, NOW)
            .await
            .expect("elsewhere"),
        ReportOutcome::Missing
    );
    assert_eq!(
        summaries::report(pool, id, GENERAL, BOB, NOW)
            .await
            .expect("bob"),
        ReportOutcome::Counted(2)
    );
    let mine = listed(pool, ALICE).await;
    assert!(mine[0].reported);
    let staff = summaries::list(pool, GENERAL, CAROL, true, None, None, 10)
        .await
        .expect("staff")
        .0;
    assert!(!staff[0].reported);
    assert_eq!(staff[0].report_count, Some(2));
    let (page, more) = summaries::list(
        pool,
        GENERAL,
        ALICE,
        false,
        Some(MessageId::from_u64(103)),
        None,
        10,
    )
    .await
    .expect("before");
    assert!(page.is_empty());
    assert!(!more);
    let (page, _) = summaries::list(
        pool,
        GENERAL,
        ALICE,
        false,
        None,
        Some(MessageId::from_u64(102)),
        10,
    )
    .await
    .expect("after");
    assert_eq!(page.len(), 1);
    assert!(summaries::sweep(pool, NOW).await.expect("young").is_empty());
    assert_eq!(
        summaries::sweep(pool, NOW + 1).await.expect("old"),
        [(GUILD, GENERAL)]
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channel_summary_reports").await,
        0
    );
}

#[tokio::test]
async fn enabling_a_guild_starts_every_channel_at_the_floor_and_disabling_forgets_everything() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(summaries::candidates(pool, 10)
        .await
        .expect("off")
        .is_empty());
    assert_eq!(
        summaries::set_guild_enabled(pool, GUILD, true, 99, NOW)
            .await
            .expect("enable"),
        summaries::GuildSwitch {
            changed: true,
            cleared: Vec::new(),
        }
    );
    assert!(
        !summaries::set_guild_enabled(pool, GUILD, true, 99, NOW)
            .await
            .expect("unchanged")
            .changed
    );
    assert!(summaries::guild_enabled(pool, GUILD).await.expect("read"));
    let found = summaries::candidates(pool, 10).await.expect("candidates");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].channel_id, GENERAL);
    assert_eq!(found[0].cursor, 99);
    assert!(found
        .iter()
        .all(|candidate| candidate.channel_id != SPOILED));
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM messages WHERE channel_id = 21").await,
        1
    );
    sqlx::query("UPDATE channels SET summaries_disabled = 1 WHERE id = 20")
        .execute(pool)
        .await
        .expect("channel off");
    assert!(summaries::candidates(pool, 10)
        .await
        .expect("none")
        .is_empty());
    sqlx::query("UPDATE channels SET summaries_disabled = 0 WHERE id = 20")
        .execute(pool)
        .await
        .expect("channel on");
    let pending = summaries::pending(pool, GENERAL, 101, 10)
        .await
        .expect("pending");
    assert_eq!(
        pending
            .iter()
            .map(|message| message.id.as_u64())
            .collect::<Vec<_>>(),
        [102, 103]
    );
    summaries::advance_cursor(pool, GENERAL, 103)
        .await
        .expect("advance");
    summaries::advance_cursor(pool, GENERAL, 50)
        .await
        .expect("never back");
    assert!(summaries::candidates(pool, 10)
        .await
        .expect("drained")
        .is_empty());
    let covered = covered_general(pool).await;
    summaries::store(
        pool,
        &generated(503, &covered, "Sortie"),
        summaries::fingerprint(&covered),
    )
    .await
    .expect("store");
    let topics = "SELECT COUNT(*) FROM channel_summaries WHERE channel_id = 20";
    assert_eq!(count(pool, topics).await, 1);
    for (disabled, topics_left, cursor) in [(1, 0, i64::MAX), (0, 0, 7)] {
        sqlx::query("UPDATE channels SET summaries_disabled = ? WHERE id = 20")
            .bind(disabled)
            .execute(pool)
            .await
            .expect("channel switch");
        assert_eq!(
            summaries::channel_settled(pool, GENERAL, 7)
                .await
                .expect("settled"),
            disabled == 0
        );
        assert_eq!(count(pool, topics).await, topics_left);
        assert_eq!(
            count(
                pool,
                "SELECT last_message_id FROM channel_summary_cursors WHERE channel_id = 20"
            )
            .await,
            cursor
        );
    }
    summaries::store(
        pool,
        &generated(504, &covered, "Sortie"),
        summaries::fingerprint(&covered),
    )
    .await
    .expect("store again");
    assert_eq!(
        summaries::set_guild_enabled(pool, GUILD, false, 0, NOW)
            .await
            .expect("disable"),
        summaries::GuildSwitch {
            changed: true,
            cleared: vec![GENERAL],
        }
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channel_summaries").await,
        0
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channel_summary_cursors").await,
        0
    );
}
