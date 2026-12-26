use super::dms::{self, NewDmMessage, Posting};
use super::ignores::{self, IgnoreOutcome};
use super::preferences::{self, SettingsUpdate};
use super::reactions::{self, Board};
use super::{export, friends, inbox, instance, message_requests, messages, read_states};
use crate::Db;
use rcord_proto::ids::{ChannelId, MessageId, SessionId, UserId};
use rcord_proto::ignores::MESSAGE_REQUEST_LIMIT;
use rcord_proto::preferences::{DmPrivacy, UiPreferences};
use rcord_proto::rest::{Message, User};
use rcord_proto::social::DmMessage;
use sqlx::migrate::Migrator;
use sqlx::SqlitePool;
use std::borrow::Cow;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const ROBOT: UserId = UserId::from_u64(4);
const NEX: UserId = UserId::from_u64(5);
const GENERAL: ChannelId = ChannelId::from_u64(20);
const NOW: i64 = 1_900_000_000;

static ALL: Migrator = sqlx::migrate!("./migrations");

const ROWS: &str =
    "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
     INSERT INTO users (id, username, username_canonical, password_hash) VALUES (2, 'bob', 'bob', 'h');
     INSERT INTO users (id, username, username_canonical, password_hash) VALUES (3, 'carol', 'carol', 'h');
     INSERT INTO users (id, username, username_canonical, password_hash, is_bot) VALUES (4, 'robot', 'robot', 'h', 1);
     INSERT INTO users (id, username, username_canonical, password_hash, is_bot, is_official) VALUES (5, 'nex', 'nex', 'h', 1, 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 3);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (10, 3);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO channel_read_states (user_id, channel_id, last_read_message_id, mention_count) VALUES (1, 20, 0, 0);";

async fn seeded() -> SqlitePool {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(ROWS).execute(&db.pool).await.expect("rows");
    db.pool
}

async fn privacy(pool: &SqlitePool, user_id: UserId, dm_privacy: DmPrivacy) {
    let ui = UiPreferences {
        dm_privacy,
        ..preferences::ui(pool, user_id).await.expect("preferences")
    };
    preferences::update(
        pool,
        user_id,
        SettingsUpdate {
            ui: Some(&ui),
            notifications: &[],
            reset: &[],
            now: NOW,
        },
    )
    .await
    .expect("update");
    assert_eq!(
        preferences::privacy(pool, user_id)
            .await
            .expect("privacy")
            .0,
        dm_privacy
    );
    assert_eq!(
        preferences::ui(pool, user_id).await.expect("ui").dm_privacy,
        dm_privacy
    );
}

async fn write(pool: &SqlitePool, id: u64, dm_id: ChannelId, author: UserId) -> Posting {
    let message = DmMessage::plain(
        MessageId::from_u64(id),
        dm_id,
        author,
        format!("message {id}"),
    );
    dms::post_message(
        pool,
        &NewDmMessage {
            message: &message,
            attachment_ids: &[],
        },
        None,
    )
    .await
    .expect("post")
}

async fn mention(pool: &SqlitePool, id: u64, author: UserId, target: UserId) -> Message {
    let message = Message {
        mentions: vec![User::named(target, "alice")],
        ..Message::plain(MessageId::from_u64(id), GENERAL, author, "<@1> ?")
    };
    let deaf = ignores::deaf_among(pool, &[target], author)
        .await
        .expect("listeners");
    let notified: Vec<UserId> = [target]
        .into_iter()
        .filter(|listener| !deaf.contains(listener))
        .collect();
    assert!(messages::create(
        pool,
        &messages::NewMessage {
            message: &message,
            attachment_ids: &[],
            notified: &notified,
        },
    )
    .await
    .expect("message"));
    message
}

async fn channel_state(pool: &SqlitePool) -> (Option<u64>, u32) {
    let state = read_states::channel(pool, ALICE, GENERAL)
        .await
        .expect("state")
        .expect("visible");
    (
        state.last_message_id.map(|id| id.as_u64()),
        state.mention_count,
    )
}

async fn unread(pool: &SqlitePool, user_id: UserId, dm_id: ChannelId) -> u32 {
    read_states::dm(pool, user_id, dm_id)
        .await
        .expect("state")
        .expect("recipient")
        .unread_count
}

#[tokio::test]
async fn migration_0071_keeps_every_existing_setting_and_only_offers_the_new_mode() {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("memory");
    let before = Migrator {
        migrations: Cow::Owned(
            ALL.iter()
                .filter(|migration| migration.version <= 70)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&pool).await.expect("schema 0070");
    sqlx::raw_sql(
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (1, 'alice', 'alice', 'h');
         INSERT INTO users (id, username, username_canonical, password_hash) VALUES (2, 'bob', 'bob', 'h');
         INSERT INTO users (id, username, username_canonical, password_hash) VALUES (3, 'carol', 'carol', 'h');
         INSERT INTO user_ui_preferences (user_id, theme, dm_privacy, updated_at) VALUES (2, 'light', 'everyone', 7);
         INSERT INTO user_ui_preferences (user_id, dm_privacy, updated_at) VALUES (3, 'friends_only', 8);
         INSERT INTO dm_channels (id, is_group) VALUES (300, 0);
         INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 1);
         INSERT INTO dm_recipients (dm_id, user_id) VALUES (300, 2);",
    )
    .execute(&pool)
    .await
    .expect("rows at 0070");
    ALL.run(&pool).await.expect("migration 0071");
    let ui = async |user_id| preferences::ui(&pool, user_id).await.expect("ui");
    assert_eq!(
        ui(ALICE).await,
        UiPreferences {
            dm_privacy: DmPrivacy::GuildMembers,
            message_requests_offer: true,
            ..UiPreferences::default()
        }
    );
    let bob = ui(BOB).await;
    assert_eq!(bob.dm_privacy, DmPrivacy::Everyone);
    assert_eq!(bob.theme.as_str(), "light");
    assert_eq!(bob.updated_at, Some(7));
    assert!(bob.message_requests_offer);
    let carol = ui(CAROL).await;
    assert_eq!(carol.dm_privacy, DmPrivacy::FriendsOnly);
    assert!(!carol.message_requests_offer);
    assert_eq!(
        message_requests::held(&pool, ALICE).await.expect("held"),
        []
    );
    assert_eq!(dms::list_for_user(&pool, BOB).await.expect("list").len(), 1);
    sqlx::raw_sql(
        "INSERT INTO users (id, username, username_canonical, password_hash) VALUES (9, 'dave', 'dave', 'h');
         INSERT INTO user_ui_preferences (user_id, updated_at) VALUES (9, 0);",
    )
    .execute(&pool)
    .await
    .expect("a new account");
    assert_eq!(ui(UserId::from_u64(9)).await, UiPreferences::default());
}

#[tokio::test]
async fn every_privacy_mode_is_stored_and_only_one_holds_strangers() {
    let pool = seeded().await;
    assert_eq!(
        preferences::privacy(&pool, BOB).await.expect("default").0,
        DmPrivacy::Requests
    );
    for (index, level) in DmPrivacy::ALL.into_iter().enumerate() {
        privacy(&pool, BOB, level).await;
        let dm_id = ChannelId::from_u64(400 + index as u64);
        let opened = dms::open_direct(&pool, dm_id, ALICE, BOB)
            .await
            .expect("open");
        assert_eq!(
            message_requests::is_held(&pool, BOB, opened)
                .await
                .expect("held"),
            level.holds_strangers(),
            "{level:?}"
        );
        assert!(!message_requests::is_held(&pool, ALICE, opened)
            .await
            .expect("opener"));
        sqlx::query("DELETE FROM dm_channels WHERE id = ?")
            .bind(opened.as_u64() as i64)
            .execute(&pool)
            .await
            .expect("cleanup");
    }
}

#[tokio::test]
async fn an_ignored_author_no_longer_counts_until_the_ignore_is_lifted() {
    let pool = seeded().await;
    let first = mention(&pool, 100, BOB, ALICE).await;
    mention(&pool, 101, CAROL, ALICE).await;
    mention(&pool, 102, BOB, ALICE).await;
    assert_eq!(channel_state(&pool).await, (Some(102), 3));
    assert_eq!(
        ignores::add(&pool, ALICE, BOB, NOW).await.expect("ignore"),
        IgnoreOutcome::Ignored
    );
    assert_eq!(
        ignores::add(&pool, ALICE, BOB, NOW).await.expect("again"),
        IgnoreOutcome::AlreadyIgnored
    );
    assert_eq!(channel_state(&pool).await, (Some(101), 1));
    mention(&pool, 103, BOB, ALICE).await;
    assert_eq!(channel_state(&pool).await, (Some(101), 1));
    messages::soft_delete(&pool, &first).await.expect("delete");
    assert_eq!(channel_state(&pool).await, (Some(101), 1));
    let mentions = inbox::channel_mentions(&pool, ALICE, None, 10)
        .await
        .expect("inbox");
    assert_eq!(mentions.len(), 1);
    assert_eq!(mentions[0].message.author_id, CAROL);
    read_states::ack_channel(&pool, ALICE, GENERAL, Some(MessageId::from_u64(100)))
        .await
        .expect("ack");
    assert_eq!(channel_state(&pool).await, (Some(101), 1));
    assert_eq!(
        ignores::list(&pool, ALICE)
            .await
            .expect("list")
            .into_iter()
            .map(|entry| (entry.user.id, entry.created_at))
            .collect::<Vec<_>>(),
        [(BOB, NOW)]
    );
    assert!(ignores::remove(&pool, ALICE, BOB).await.expect("lift"));
    assert!(!ignores::remove(&pool, ALICE, BOB).await.expect("twice"));
    assert_eq!(channel_state(&pool).await, (Some(103), 3));
    ignores::add(&pool, CAROL, BOB, NOW).await.expect("ignore");
    sqlx::query("DELETE FROM channel_read_states WHERE user_id = 3")
        .execute(&pool)
        .await
        .expect("a channel Carol never opened");
    mention(&pool, 104, BOB, CAROL).await;
    privacy(&pool, CAROL, DmPrivacy::Everyone).await;
    let dm_id = dms::open_direct(&pool, ChannelId::from_u64(320), BOB, CAROL)
        .await
        .expect("open");
    write(&pool, 520, dm_id, BOB).await;
    ignores::remove(&pool, CAROL, BOB).await.expect("lift");
    assert_eq!(unread(&pool, CAROL, dm_id).await, 1, "never heard before");
    let state = read_states::channel(&pool, CAROL, GENERAL)
        .await
        .expect("state")
        .expect("visible");
    assert_eq!(state.mention_count, 1);
}

#[tokio::test]
async fn an_ignored_author_leaves_no_trace_in_the_private_conversations() {
    let pool = seeded().await;
    privacy(&pool, ALICE, DmPrivacy::Everyone).await;
    let dm_id = dms::open_direct(&pool, ChannelId::from_u64(300), BOB, ALICE)
        .await
        .expect("open");
    write(&pool, 500, dm_id, BOB).await;
    write(&pool, 501, dm_id, BOB).await;
    assert_eq!(unread(&pool, ALICE, dm_id).await, 2);
    ignores::add(&pool, ALICE, BOB, NOW).await.expect("ignore");
    assert_eq!(unread(&pool, ALICE, dm_id).await, 0);
    dms::close(&pool, ALICE, dm_id).await.expect("close");
    write(&pool, 502, dm_id, BOB).await;
    assert_eq!(unread(&pool, ALICE, dm_id).await, 0);
    assert_eq!(
        dms::reopen_for_everyone(&pool, dm_id).await.expect("ring"),
        0,
        "a call from Bob does not bring the conversation back"
    );
    assert!(dms::list_open_for_user(&pool, ALICE)
        .await
        .expect("open")
        .is_empty());
    assert_eq!(
        dms::list_open_for_user(&pool, BOB)
            .await
            .expect("bob")
            .len(),
        1
    );
    for user_id in [BOB, CAROL] {
        reactions::add(
            &pool,
            Board::Dm,
            MessageId::from_u64(500),
            user_id,
            "👍",
            None,
        )
        .await
        .expect("reaction");
    }
    let count = async |viewer| {
        let mut found = reactions::summaries(&pool, Board::Dm, &[MessageId::from_u64(500)], viewer)
            .await
            .expect("summaries");
        found
            .remove(&MessageId::from_u64(500))
            .map_or(0, |entries| entries[0].count)
    };
    assert_eq!((count(ALICE).await, count(BOB).await), (1, 2));
    let mut shared = vec![DmMessage::plain(
        MessageId::from_u64(500),
        dm_id,
        BOB,
        "message 500",
    )];
    reactions::attach_dm_shared(&pool, &mut shared, ALICE)
        .await
        .expect("shared");
    assert_eq!(shared[0].reactions[0].count, 2);
    let (seen, names) = reactions::users(
        &pool,
        Board::Dm,
        MessageId::from_u64(500),
        ALICE,
        "👍",
        false,
        10,
    )
    .await
    .expect("reactors");
    assert_eq!((seen, names.len(), names[0].id), (1, 1, CAROL));
    ignores::remove(&pool, ALICE, BOB).await.expect("lift");
    assert_eq!(unread(&pool, ALICE, dm_id).await, 3);
    assert_eq!(
        dms::list_open_for_user(&pool, ALICE)
            .await
            .expect("open")
            .len(),
        1
    );
}

#[tokio::test]
async fn a_request_stays_out_of_sight_and_stops_after_three_messages() {
    let pool = seeded().await;
    let plain = dms::open_direct(&pool, ChannelId::from_u64(300), BOB, ALICE)
        .await
        .expect("open");
    assert_eq!(
        message_requests::list(&pool, ALICE).await.expect("list"),
        []
    );
    let untouched = dms::open_direct(&pool, ChannelId::from_u64(309), CAROL, ALICE)
        .await
        .expect("open");
    assert_eq!(
        message_requests::accept_unwritten(&pool, ALICE, untouched)
            .await
            .expect("unwritten"),
        [untouched]
    );
    sqlx::query("DELETE FROM dm_channels WHERE id = 309")
        .execute(&pool)
        .await
        .expect("cleanup");
    write(&pool, 500, plain, BOB).await;
    let (secret, _) = dms::open_secret(&pool, ChannelId::from_u64(301), BOB, ALICE)
        .await
        .expect("secret");
    write(&pool, 501, secret, BOB).await;
    write(&pool, 502, plain, BOB).await;
    assert_eq!(MESSAGE_REQUEST_LIMIT, 3);
    assert_eq!(
        message_requests::accept_unwritten(&pool, ALICE, plain)
            .await
            .expect("written"),
        []
    );
    for (id, dm_id) in [(503, plain), (504, secret)] {
        assert_eq!(
            write(&pool, id, dm_id, BOB).await,
            Posting::AwaitingAcceptance
        );
    }
    let removed = DmMessage::plain(MessageId::from_u64(502), plain, BOB, "message 502");
    dms::soft_delete_message(&pool, &removed)
        .await
        .expect("delete");
    assert_eq!(
        write(&pool, 505, plain, BOB).await,
        Posting::AwaitingAcceptance,
        "deleting a message gives nothing back"
    );
    let listed = message_requests::list(&pool, ALICE).await.expect("list");
    assert_eq!(
        listed
            .iter()
            .map(|entry| (entry.dm_id, entry.is_encrypted, entry.message_count))
            .collect::<Vec<_>>(),
        [(secret, true, 1), (plain, false, 1)]
    );
    assert_eq!(listed[1].excerpt, "message 500");
    assert_eq!(listed[1].sender.id, BOB);
    assert!(dms::list_open_for_user(&pool, ALICE)
        .await
        .expect("open")
        .is_empty());
    assert!(dms::list_reachable_for_user(&pool, ALICE)
        .await
        .expect("reachable")
        .is_empty());
    assert_eq!(
        dms::list_for_user(&pool, ALICE).await.expect("all").len(),
        2
    );
    assert_eq!(
        dms::conversation_ids(&pool, ALICE).await.expect("scope"),
        []
    );
    assert_eq!(read_states::dms(&pool, ALICE).await.expect("states"), []);
    assert_eq!(
        dms::list_open_for_user(&pool, BOB)
            .await
            .expect("bob")
            .len(),
        2
    );
    assert_eq!(message_requests::held(&pool, BOB).await.expect("bob"), []);
    assert_eq!(
        message_requests::accept(&pool, BOB, plain)
            .await
            .expect("bob"),
        [],
        "the sender accepts nothing"
    );
    ignores::add(&pool, ALICE, BOB, NOW).await.expect("ignore");
    assert_eq!(
        message_requests::list(&pool, ALICE).await.expect("list"),
        []
    );
    ignores::remove(&pool, ALICE, BOB).await.expect("lift");
    let mut accepted = message_requests::accept(&pool, ALICE, plain)
        .await
        .expect("accept");
    accepted.sort();
    assert_eq!(accepted, [plain, secret]);
    assert_eq!(unread(&pool, ALICE, plain).await, 1);
    assert_eq!(
        write(&pool, 506, plain, BOB).await,
        Posting::Stored {
            settled: Vec::new()
        }
    );
    assert_eq!(unread(&pool, ALICE, plain).await, 2);
}

#[tokio::test]
async fn a_dismissed_request_stays_silent_and_an_answer_settles_it() {
    let pool = seeded().await;
    let plain = dms::open_direct(&pool, ChannelId::from_u64(300), BOB, ALICE)
        .await
        .expect("open");
    write(&pool, 500, plain, BOB).await;
    assert_eq!(
        message_requests::dismiss(&pool, ALICE, plain)
            .await
            .expect("dismiss"),
        [plain]
    );
    write(&pool, 501, plain, BOB).await;
    let (secret, _) = dms::open_secret(&pool, ChannelId::from_u64(301), BOB, ALICE)
        .await
        .expect("secret");
    write(&pool, 502, secret, BOB).await;
    assert_eq!(
        message_requests::list(&pool, ALICE).await.expect("list"),
        []
    );
    assert_eq!(
        write(&pool, 503, secret, BOB).await,
        Posting::AwaitingAcceptance
    );
    let Posting::Stored { mut settled } = write(&pool, 504, plain, ALICE).await else {
        panic!("an answer is always stored");
    };
    settled.sort();
    assert_eq!(settled, [plain, secret]);
    let from_carol = dms::open_direct(&pool, ChannelId::from_u64(302), CAROL, ALICE)
        .await
        .expect("open");
    let (own_secret, _) = dms::open_secret(&pool, ChannelId::from_u64(303), ALICE, CAROL)
        .await
        .expect("secret");
    assert_eq!(
        write(&pool, 510, own_secret, ALICE).await,
        Posting::Stored {
            settled: vec![from_carol]
        },
        "writing first elsewhere is an answer too"
    );
    assert_eq!(
        write(&pool, 505, plain, BOB).await,
        Posting::Stored {
            settled: Vec::new()
        }
    );
    assert_eq!(
        message_requests::held(&pool, ALICE).await.expect("held"),
        []
    );
}

#[tokio::test]
async fn friends_official_robots_and_earlier_conversations_need_no_request() {
    let pool = seeded().await;
    let held = async |opener: UserId, id: u64| {
        let dm_id = dms::open_direct(&pool, ChannelId::from_u64(id), opener, ALICE)
            .await
            .expect("open");
        message_requests::is_held(&pool, ALICE, dm_id)
            .await
            .expect("held")
    };
    assert!(held(ROBOT, 300).await);
    assert!(!held(NEX, 301).await);
    assert!(held(CAROL, 302).await);
    friends::request(&pool, BOB, ALICE).await.expect("request");
    assert!(friends::accept(&pool, ALICE, BOB).await.expect("accept"));
    assert!(!held(BOB, 303).await);
    let (secret, _) = dms::open_secret(&pool, ChannelId::from_u64(304), BOB, ALICE)
        .await
        .expect("secret");
    assert!(!message_requests::is_held(&pool, ALICE, secret)
        .await
        .expect("held"));
    write(&pool, 500, ChannelId::from_u64(302), CAROL).await;
    friends::request(&pool, CAROL, ALICE)
        .await
        .expect("request");
    friends::accept(&pool, ALICE, CAROL).await.expect("accept");
    assert_eq!(
        message_requests::accept_between(&pool, CAROL, ALICE)
            .await
            .expect("settled"),
        [(ALICE, vec![ChannelId::from_u64(302)])]
    );
}

#[tokio::test]
async fn an_export_names_only_the_people_its_owner_ignores() {
    let pool = seeded().await;
    ignores::add(&pool, ALICE, BOB, NOW).await.expect("ignore");
    let export = async |user_id| {
        let exported = export::head(&pool, user_id, SessionId::from_u64(1), NOW)
            .await
            .expect("export")
            .expect("account");
        serde_json::to_value(&exported).expect("json")
    };
    let own = export(ALICE).await;
    assert_eq!(own["ignored_users"][0]["username"], "bob");
    let theirs = export(BOB).await;
    assert!(theirs.get("ignored_users").is_none());
    assert!(!theirs.to_string().contains("ignore"));
    instance::delete_account(&pool, BOB, "deleted:2", "Utilisateur supprimé", NOW)
        .await
        .expect("deletion");
    assert_eq!(ignores::ids(&pool, ALICE).await.expect("ids"), []);
}
