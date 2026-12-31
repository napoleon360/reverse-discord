use super::bookmarks::{self, InsertOutcome, SavedPlace, SavedTarget};
use super::dms::{self, NewDmMessage};
use super::instance::{self, AccountDeletion};
use super::messages::{self, NewMessage};
use super::{export, guilds, polls, search, users};
use crate::Db;
use rcord_proto::bookmark::{BookmarkId, BOOKMARKS_MAX};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, SessionId, UserId};
use rcord_proto::poll::Poll;
use rcord_proto::rest::{Channel, ChannelType, Guild, Message};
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
const HQ: GuildId = GuildId::from_u64(100);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const PAIR: ChannelId = ChannelId::from_u64(10);
const FOREIGN: ChannelId = ChannelId::from_u64(20);
const GROUP: ChannelId = ChannelId::from_u64(30);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO dm_channels (id, is_group) VALUES (10, 0);
     INSERT INTO dm_channels (id, is_group) VALUES (20, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (10, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (10, 2);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (20, 2);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (20, 3);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (1000, 10, 1, 'bonjour lanterne');
     INSERT INTO dm_messages (id, dm_id, author_id, content, deleted) VALUES (1001, 10, 2, 'lanterne effacée', 1);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (1002, 20, 3, 'lanterne voisine');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j13-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0016(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 16)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0016");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0016 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0017 on a 0016 database")
}

async fn found(
    pool: &SqlitePool,
    word: &str,
    user_id: UserId,
    scope: &[ChannelId],
    sort: SearchSort,
) -> (i64, Vec<u64>) {
    let terms = search::match_expression(word).expect("terms");
    let page = search::dm_messages(pool, &terms, user_id, scope, sort, 25, 0)
        .await
        .expect("direct message search");
    (
        page.total,
        page.hits
            .into_iter()
            .map(|(message, _)| message.id.as_u64())
            .collect(),
    )
}

#[tokio::test]
async fn migration_0017_indexes_existing_direct_messages_but_not_deleted_ones() {
    let directory = scratch("migration");
    let db = migrated_from_0016(&directory).await;
    let pool = &db.pool;
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        89
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM dm_messages_fts").await, 2);
    let alice = dms::conversation_ids(pool, ALICE).await.expect("alice");
    assert_eq!(alice, vec![PAIR]);
    assert_eq!(
        found(pool, "lanterne", ALICE, &alice, SearchSort::Date).await,
        (1, vec![1000])
    );
    let carol = dms::conversation_ids(pool, CAROL).await.expect("carol");
    assert_eq!(
        found(pool, "lanterne", CAROL, &carol, SearchSort::Relevance).await,
        (1, vec![1002])
    );
    let mut message = dms::get_message(pool, MessageId::from_u64(1000))
        .await
        .expect("message")
        .expect("kept");
    message.content = "bonsoir phare".into();
    dms::edit_message(pool, &message).await.expect("edit");
    assert_eq!(
        found(pool, "lanterne", ALICE, &alice, SearchSort::Date).await,
        (0, vec![])
    );
    assert_eq!(
        found(pool, "phare", ALICE, &alice, SearchSort::Date).await,
        (1, vec![1000])
    );
    dms::soft_delete_message(pool, &message)
        .await
        .expect("delete");
    assert_eq!(
        found(pool, "phare", ALICE, &alice, SearchSort::Date).await,
        (0, vec![])
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM dm_messages_fts").await, 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

async fn base() -> SqlitePool {
    let pool = Db::connect("sqlite::memory:")
        .await
        .expect("in-memory database")
        .pool;
    for (id, name) in [(ALICE, "alice"), (BOB, "bob"), (CAROL, "carol")] {
        users::insert(&pool, id, name, "hash").await.expect("user");
    }
    let guild = Guild {
        id: HQ,
        name: "HQ".into(),
        owner_id: CAROL,
        icon_url: None,
        banner_url: None,
        summaries_enabled: false,
        summaries_adult_rooms: false,
    };
    let general = Channel {
        id: GENERAL,
        guild_id: HQ,
        name: "general".into(),
        kind: ChannelType::Text,
        parent_id: None,
        position: 0,
        topic: String::new(),
        slowmode_secs: 0,
        user_limit: 0,
        voice_status: String::new(),
        is_temp_voice_generator: false,
        temp_voice_owner_id: None,
        is_announcement: false,
        default_spoiler: false,
        permission_overwrites: Vec::new(),
        summaries_disabled: false,
        voice_encrypted: false,
        nsfw: false,
        public_web: false,
    };
    guilds::create(&pool, &guild, &[general])
        .await
        .expect("guild");
    guilds::add_member(&pool, HQ, ALICE).await.expect("member");
    sqlx::raw_sql(
        "INSERT INTO dm_channels (id, is_group) VALUES (10, 0), (20, 0), (30, 1);
         INSERT INTO dm_recipients (dm_id, user_id) VALUES
             (10, 1), (10, 2), (20, 2), (20, 3), (30, 1), (30, 2), (30, 3);",
    )
    .execute(&pool)
    .await
    .expect("conversations");
    pool
}

async fn send_dm(pool: &SqlitePool, id: u64, dm_id: ChannelId, author: UserId, content: &str) {
    let message = DmMessage::plain(MessageId::from_u64(id), dm_id, author, content);
    assert!(dms::create_message(
        pool,
        &NewDmMessage {
            message: &message,
            attachment_ids: &[],
        },
    )
    .await
    .expect("direct message"));
}

#[tokio::test]
async fn direct_message_search_stays_inside_the_callers_conversations() {
    let pool = base().await;
    send_dm(&pool, 2000, PAIR, ALICE, "projet du lundi").await;
    send_dm(&pool, 2001, FOREIGN, BOB, "projet secret de carol").await;
    send_dm(&pool, 2002, GROUP, CAROL, "projet projet du groupe").await;
    send_dm(&pool, 2003, PAIR, BOB, "rien à voir 20").await;
    send_dm(&pool, 2004, GROUP, BOB, "un autre projet").await;
    let mine = dms::conversation_ids(&pool, ALICE).await.expect("scope");
    assert_eq!(mine, vec![PAIR, GROUP]);
    assert_eq!(
        found(&pool, "projet", ALICE, &mine, SearchSort::Date).await,
        (3, vec![2004, 2002, 2000])
    );
    let (total, relevance) = found(&pool, "projet", ALICE, &mine, SearchSort::Relevance).await;
    assert_eq!(total, 3);
    assert_eq!(relevance[0], 2002);
    assert!(!relevance.contains(&2001));
    let mut wide: Vec<ChannelId> = (500..600).map(ChannelId::from_u64).collect();
    wide.extend([PAIR, FOREIGN, GROUP]);
    assert!(wide.len() > search::DM_SCOPE_TERMS);
    assert_eq!(
        found(&pool, "projet", ALICE, &wide, SearchSort::Date).await,
        (3, vec![2004, 2002, 2000])
    );
    assert_eq!(
        found(&pool, "projet", ALICE, &[FOREIGN], SearchSort::Date).await,
        (0, vec![])
    );
    assert_eq!(
        found(&pool, "projet", ALICE, &[GROUP], SearchSort::Date).await,
        (2, vec![2004, 2002])
    );
    assert_eq!(
        found(&pool, "20", BOB, &[PAIR, FOREIGN, GROUP], SearchSort::Date).await,
        (1, vec![2003])
    );
    assert_eq!(
        found(&pool, "30", ALICE, &mine, SearchSort::Date).await,
        (0, vec![])
    );
    let terms = search::match_expression("projet").expect("terms");
    let second = search::dm_messages(&pool, &terms, ALICE, &mine, SearchSort::Date, 2, 2)
        .await
        .expect("second page");
    assert_eq!(second.total, 3);
    assert_eq!(second.hits.len(), 1);
    assert_eq!(second.hits[0].0.id, MessageId::from_u64(2000));
    let none = search::dm_messages(&pool, &terms, ALICE, &[], SearchSort::Date, 25, 0)
        .await
        .expect("no conversation");
    assert_eq!(none.total, 0);
}

fn poll(answers: &[&str], allow_multiselect: bool) -> Poll {
    Poll::fresh(
        "Quel jour ?".into(),
        answers.iter().map(|answer| answer.to_string()).collect(),
        allow_multiselect,
    )
}

async fn send_channel(pool: &SqlitePool, id: u64, author: UserId, poll: Option<Poll>) -> Message {
    let message = Message {
        poll,
        ..Message::plain(MessageId::from_u64(id), GENERAL, author, "")
    };
    assert!(messages::create(
        pool,
        &NewMessage {
            message: &message,
            attachment_ids: &[],
            notified: &[],
        },
    )
    .await
    .expect("channel message"));
    message
}

fn votes(poll: &Poll) -> Vec<(u32, bool)> {
    poll.answers
        .iter()
        .map(|answer| (answer.votes, answer.me_voted))
        .collect()
}

#[tokio::test]
async fn polls_are_stored_with_their_message_tallied_and_discarded() {
    let pool = base().await;
    let survey = send_channel(&pool, 3000, ALICE, Some(poll(&["Lundi", "Mardi"], false))).await;
    let plain = send_channel(&pool, 3001, BOB, None).await;
    let mut listed = vec![survey.clone(), plain.clone()];
    for message in &mut listed {
        message.poll = None;
    }
    polls::attach(&pool, &mut listed, ALICE)
        .await
        .expect("attach");
    assert_eq!(listed[0].poll, survey.poll);
    assert_eq!(listed[1].poll, None);
    polls::vote(&pool, survey.id, ALICE, &[1])
        .await
        .expect("alice");
    polls::vote(&pool, survey.id, BOB, &[2]).await.expect("bob");
    let seen = polls::get(&pool, survey.id, ALICE)
        .await
        .expect("poll")
        .expect("stored");
    assert_eq!(votes(&seen), vec![(1, true), (1, false)]);
    assert_eq!(seen.voters, 2);
    polls::vote(&pool, survey.id, BOB, &[1])
        .await
        .expect("change");
    let seen = polls::get(&pool, survey.id, BOB)
        .await
        .expect("poll")
        .expect("stored");
    assert_eq!(votes(&seen), vec![(2, true), (0, false)]);
    polls::vote(&pool, survey.id, BOB, &[])
        .await
        .expect("withdraw");
    let seen = polls::get(&pool, survey.id, BOB)
        .await
        .expect("poll")
        .expect("stored");
    assert_eq!(votes(&seen), vec![(1, false), (0, false)]);
    assert_eq!(seen.voters, 1);

    let ballot = DmMessage {
        poll: Some(poll(&["Pâtes", "Riz", "Soupe"], true)),
        ..DmMessage::plain(MessageId::from_u64(3002), GROUP, BOB, "")
    };
    assert!(dms::create_message(
        &pool,
        &NewDmMessage {
            message: &ballot,
            attachment_ids: &[],
        },
    )
    .await
    .expect("direct poll"));
    polls::vote(&pool, ballot.id, ALICE, &[1, 3])
        .await
        .expect("multi");
    let mut thread = vec![ballot.clone()];
    polls::attach_dm(&pool, &mut thread, ALICE)
        .await
        .expect("attach direct");
    let seen = thread[0].poll.clone().expect("direct poll");
    assert!(seen.allow_multiselect);
    assert_eq!(votes(&seen), vec![(1, true), (0, false), (1, true)]);
    assert_eq!(seen.voters, 1);
    assert_eq!(
        polls::votes_of(&pool, ALICE).await.expect("votes"),
        vec![(survey.id, vec![1]), (ballot.id, vec![1, 3])]
    );

    messages::soft_delete(&pool, &survey).await.expect("delete");
    assert_eq!(
        polls::get(&pool, survey.id, ALICE).await.expect("gone"),
        None
    );
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM poll_votes WHERE poll_id = 3000"
        )
        .await,
        0
    );
    let bulk = send_channel(&pool, 3003, BOB, Some(poll(&["Oui", "Non"], false))).await;
    polls::vote(&pool, bulk.id, ALICE, &[1])
        .await
        .expect("vote");
    bookmarks::insert(
        &pool,
        BookmarkId::from_u64(77),
        ALICE,
        SavedTarget::Channel(bulk.id),
        None,
        1,
    )
    .await
    .expect("bookmark");
    let purged = messages::soft_delete_many(&pool, GENERAL, &[bulk.id, plain.id])
        .await
        .expect("bulk delete");
    assert_eq!(purged.count(), 2);
    assert_eq!(polls::get(&pool, bulk.id, ALICE).await.expect("gone"), None);
    assert_eq!(
        count(
            &pool,
            "SELECT COUNT(*) FROM poll_votes WHERE poll_id = 3003"
        )
        .await,
        0
    );
    assert!(bookmarks::keys(&pool, ALICE)
        .await
        .expect("keys")
        .is_empty());
    let rejected = sqlx::query(
        "INSERT INTO polls (id, message_id, dm_message_id, question, answers) VALUES (3001, 3001, 3002, 'x', '[\"a\",\"b\"]')",
    )
    .execute(&pool)
    .await;
    assert!(rejected.is_err());
    let rejected = sqlx::query(
        "INSERT INTO polls (id, message_id, question, answers) VALUES (3001, 3001, 'x', '[\"a\"]')",
    )
    .execute(&pool)
    .await;
    assert!(rejected.is_err());
}

#[tokio::test]
async fn bookmarks_follow_access_deletion_and_account_erasure() {
    let pool = base().await;
    let shared = send_channel(&pool, 4000, CAROL, Some(poll(&["Oui", "Non"], false))).await;
    send_dm(&pool, 4001, PAIR, BOB, "le fichier est là").await;
    sqlx::query(
        "INSERT INTO attachments (id, dm_message_id, uploader_id, filename, stored_name, size_bytes)
         VALUES (4100, 4001, 2, 'plan.pdf', 'stored-plan', 10)",
    )
    .execute(&pool)
    .await
    .expect("attachment");
    let file = AttachmentId::from_u64(4100);
    let saved = |id: u64, target: SavedTarget, attachment: Option<AttachmentId>, now: i64| {
        let pool = pool.clone();
        async move {
            bookmarks::insert(
                &pool,
                BookmarkId::from_u64(id),
                ALICE,
                target,
                attachment,
                now,
            )
            .await
            .expect("bookmark")
        }
    };
    let channel = saved(1, SavedTarget::Channel(shared.id), None, 10).await;
    assert!(
        matches!(channel, InsertOutcome::Created(key, 10) if key.id == BookmarkId::from_u64(1))
    );
    let again = saved(9, SavedTarget::Channel(shared.id), None, 11).await;
    assert!(matches!(again, InsertOutcome::Existing(key, 10) if key.id == BookmarkId::from_u64(1)));
    let direct = MessageId::from_u64(4001);
    saved(2, SavedTarget::Dm(direct), None, 12).await;
    saved(3, SavedTarget::Dm(direct), Some(file), 13).await;
    polls::vote(&pool, shared.id, ALICE, &[2])
        .await
        .expect("vote");

    let listed = bookmarks::list(&pool, ALICE, None, 10).await.expect("list");
    let ids: Vec<u64> = listed.iter().map(|record| record.key.id.as_u64()).collect();
    assert_eq!(ids, vec![3, 2, 1]);
    assert_eq!(listed[0].key.attachment_id, Some(file));
    assert_eq!(listed[0].place, SavedPlace::Dm { dm_id: PAIR });
    assert_eq!(
        listed[2].place,
        SavedPlace::Channel {
            guild_id: HQ,
            channel_id: GENERAL
        }
    );
    let older = bookmarks::list(&pool, ALICE, Some(BookmarkId::from_u64(2)), 10)
        .await
        .expect("older");
    assert_eq!(older.len(), 1);
    assert_eq!(older[0].key.id, BookmarkId::from_u64(1));

    sqlx::query("DELETE FROM guild_members WHERE guild_id = 100 AND user_id = 1")
        .execute(&pool)
        .await
        .expect("leave");
    let listed = bookmarks::list(&pool, ALICE, None, 10).await.expect("list");
    assert_eq!(listed.len(), 2);
    assert_eq!(bookmarks::keys(&pool, ALICE).await.expect("keys").len(), 3);
    guilds::add_member(&pool, HQ, ALICE).await.expect("back");
    assert_eq!(
        bookmarks::list(&pool, ALICE, None, 10)
            .await
            .expect("list")
            .len(),
        3
    );

    let exported = export::collect(&pool, ALICE, SessionId::from_u64(1), 99)
        .await
        .expect("export")
        .expect("account");
    assert_eq!(exported.bookmarks.len(), 3);
    assert!(exported
        .bookmarks
        .iter()
        .any(|entry| entry.direct && entry.attachment_id == Some(file)));
    assert_eq!(exported.poll_votes.len(), 1);
    assert_eq!(exported.poll_votes[0].answer_ids, vec![2]);

    assert_eq!(
        bookmarks::delete(&pool, BOB, BookmarkId::from_u64(2))
            .await
            .expect("foreign"),
        None
    );
    let removed = bookmarks::delete(&pool, ALICE, BookmarkId::from_u64(2))
        .await
        .expect("delete")
        .expect("own");
    assert_eq!(removed.message_id, direct);
    assert_eq!(
        bookmarks::delete(&pool, ALICE, BookmarkId::from_u64(2))
            .await
            .expect("twice"),
        None
    );
    let message = dms::get_message(&pool, direct)
        .await
        .expect("message")
        .expect("kept");
    dms::soft_delete_message(&pool, &message)
        .await
        .expect("soft delete");
    let keys = bookmarks::keys(&pool, ALICE).await.expect("keys");
    assert_eq!(keys.len(), 1);
    assert_eq!(keys[0].message_id, shared.id);

    sqlx::raw_sql(
        "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 999)
         INSERT INTO messages (id, channel_id, author_id, content) SELECT 10000 + i, 110, 3, 'x' FROM n;
         WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 999)
         INSERT INTO bookmarks (id, user_id, message_id, created_at) SELECT 20000 + i, 1, 10000 + i, 0 FROM n;",
    )
    .execute(&pool)
    .await
    .expect("filled");
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM bookmarks WHERE user_id = 1").await,
        BOOKMARKS_MAX as i64
    );
    let plain = send_channel(&pool, 4002, CAROL, None).await;
    assert_eq!(
        saved(5, SavedTarget::Channel(plain.id), None, 14).await,
        InsertOutcome::Full
    );

    let deletion = instance::delete_account(&pool, ALICE, "deleted-alice", "Compte supprimé", 50)
        .await
        .expect("delete account");
    assert!(matches!(deletion, AccountDeletion::Deleted(_)));
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM bookmarks WHERE user_id = 1").await,
        0
    );
    assert_eq!(
        count(&pool, "SELECT COUNT(*) FROM poll_votes WHERE user_id = 1").await,
        0
    );
}
