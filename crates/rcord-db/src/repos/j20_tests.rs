use super::dms::{self, AddOutcome, NewDmMessage};
use super::instance::{self, AccountDeletion};
use super::messages::{self, NewMessage};
use super::preferences::{self, SettingsUpdate};
use super::reactions::{self, Board, PinOutcome};
use super::search::{self, Narrowing, Paging};
use super::threads::{self, CreateOutcome};
use super::{channels, guild_events, guilds, notes, read_states, roles, users};
use crate::Db;
use rcord_proto::event::{GuildEvent, GuildEventStatus, GUILD_EVENT_OPEN_ENDED_SECS};
use rcord_proto::ids::{ChannelId, GuildEventId, GuildId, MessageId, ThreadId, UserId};
use rcord_proto::preferences::{DmPrivacy, FriendRequestPrivacy, Theme, UiPreferences};
use rcord_proto::rest::{HistoryWindow, Message};
use rcord_proto::social::{DmMessage, SearchHas, SearchSort};
use rcord_proto::thread::Thread;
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
const HQ: GuildId = GuildId::from_u64(100);
const ANNEX: GuildId = GuildId::from_u64(200);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const LOBBY: ChannelId = ChannelId::from_u64(111);
const PAIR: ChannelId = ChannelId::from_u64(10);
const GROUP: ChannelId = ChannelId::from_u64(20);
const NOW: i64 = 1_800_000_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO users (id, username, password_hash) VALUES (4, 'dave', 'hash-d');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (200, 'Annexe', 2);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (100, 100, '@everyone', 12315, 0);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (200, 200, '@everyone', 12315, 0);
     INSERT INTO roles (id, guild_id, name, permissions, position, color, hoist)
         VALUES (150, 100, 'Modération', 4, 2, 0, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 3);
     INSERT INTO guild_members (guild_id, user_id) VALUES (200, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (200, 3);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (110, 100, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (111, 100, 'vocal', 'voice', 1);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (1000, 110, 1, 'bonjour');
     INSERT INTO messages (id, channel_id, author_id, content)
         VALUES (1001, 110, 2, 'voir https://example.org/page');
     INSERT INTO dm_channels (id, is_group) VALUES (10, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (10, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (10, 2);
     INSERT INTO dm_channels (id, is_group, name) VALUES (20, 1, 'Projet');
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (20, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (20, 2);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (20, 3);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (2000, 20, 1, 'ordre du jour');
     INSERT INTO dm_messages (id, dm_id, author_id, content)
         VALUES (2001, 10, 2, 'photo https://example.org/a');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 2, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (2, 1, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 3, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (3, 1, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (2, 3, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (3, 2, 'friend');
     INSERT INTO user_ui_preferences
         (user_id, theme, font_scale, ptt_enabled, ptt_key, ptt_release_ms, vad_threshold, updated_at)
         VALUES (1, 'light', 110, 0, 'Backquote', 200, 0.02, 1700000000);";

const SEARCHABLE: &str = "INSERT INTO messages (id, channel_id, author_id, content)
         VALUES (1002, 110, 1, 'plan du projet');
     INSERT INTO messages (id, channel_id, author_id, content)
         VALUES (1003, 110, 2, 'compte rendu projet');
     INSERT INTO messages (id, channel_id, author_id, content, embeds_suppressed)
         VALUES (1004, 110, 1, 'lien masqué https://example.org/secret', 1);
     INSERT INTO messages (id, channel_id, author_id, content)
         VALUES (1005, 110, 3, 'ancien http://example.org/vieux');
     INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, content_type, size_bytes)
         VALUES (9000, 1002, 1, 'plan.png', 's9000', 'image/png', 10);
     INSERT INTO attachments (id, message_id, uploader_id, filename, stored_name, content_type, size_bytes)
         VALUES (9001, 1003, 2, 'cr.pdf', 's9001', 'application/pdf', 20);
     INSERT INTO attachments (id, dm_message_id, uploader_id, filename, stored_name, content_type, size_bytes, thumb_path)
         VALUES (9002, 2000, 1, 'odj.png', 's9002', 'image/png', 30, 't9002');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j20-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0021(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 21)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0021");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0021 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0022 on a 0021 database")
}

fn ids(listed: &[Message]) -> Vec<u64> {
    listed.iter().map(|message| message.id.as_u64()).collect()
}

fn hit_ids(hits: &[(Message, f64)]) -> Vec<u64> {
    hits.iter()
        .map(|(message, _)| message.id.as_u64())
        .collect()
}

fn dm_hit_ids(hits: &[(DmMessage, f64)]) -> Vec<u64> {
    hits.iter()
        .map(|(message, _)| message.id.as_u64())
        .collect()
}

fn by_date() -> Paging {
    Paging {
        sort: SearchSort::Date,
        limit: 25,
        offset: 0,
    }
}

fn thread(id: u64, starter: u64, creator: UserId) -> Thread {
    Thread {
        id: ThreadId::from_u64(id),
        guild_id: HQ,
        parent_channel_id: GENERAL,
        starter_message_id: Some(MessageId::from_u64(starter)),
        creator_id: creator,
        name: "Sortie du week-end".into(),
        archived: false,
        message_count: 0,
        last_message_id: None,
        created_at: NOW,
    }
}

async fn post(pool: &SqlitePool, id: u64, author: UserId, content: &str, thread_id: Option<u64>) {
    let message = Message {
        thread_id: thread_id.map(ThreadId::from_u64),
        ..Message::plain(MessageId::from_u64(id), GENERAL, author, content)
    };
    let created = messages::create(
        pool,
        &NewMessage {
            message: &message,
            attachment_ids: &[],
            notified: &[ALICE],
        },
    )
    .await
    .expect("message");
    assert!(created);
}

fn event(
    id: u64,
    starts_at: i64,
    ends_at: Option<i64>,
    channel_id: Option<ChannelId>,
) -> GuildEvent {
    GuildEvent {
        id: GuildEventId::from_u64(id),
        guild_id: HQ,
        channel_id,
        creator_id: ALICE,
        name: format!("Événement {id}"),
        description: "Venez nombreux".into(),
        starts_at,
        ends_at,
        status: GuildEventStatus::Scheduled,
        interested_count: 0,
        interested: false,
        reminder_at: None,
    }
}

#[tokio::test]
async fn migration_0022_keeps_groups_roles_messages_and_preferences_as_they_behaved() {
    let directory = scratch("migration");
    let db = migrated_from_0021(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 50);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        50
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
            .any(|name| name.starts_with("pre-migration-0021-to-0050-")),
        "{copies:?}"
    );
    for table in ["user_notes", "threads", "guild_events", "guild_event_rsvps"] {
        assert_eq!(
            count(pool, &format!("SELECT COUNT(*) FROM {table}")).await,
            0,
            "{table}"
        );
    }

    let group = dms::get(pool, GROUP).await.expect("query").expect("group");
    assert!(group.is_group);
    assert_eq!(group.name.as_deref(), Some("Projet"));
    assert_eq!(group.owner_id, None);
    assert_eq!(group.icon_url, None);
    assert_eq!(group.recipients.len(), 3);
    let pair = dms::get(pool, PAIR).await.expect("query").expect("pair");
    assert!(!pair.is_group);
    assert_eq!(pair.owner_id, None);
    assert_eq!(
        dms::list_for_user(pool, ALICE).await.expect("list").len(),
        2
    );

    let listed = roles::list(pool, HQ).await.expect("roles");
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|role| role.mentionable));
    assert!(listed
        .iter()
        .any(|role| role.name == "Modération" && role.hoist));

    let history = messages::history(pool, GENERAL, HistoryWindow::Latest, 50)
        .await
        .expect("history");
    assert_eq!(ids(&history), [1000, 1001]);
    assert!(history.iter().all(|message| message.thread_id.is_none()));
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM messages WHERE thread_id IS NOT NULL"
        )
        .await,
        0
    );

    let kept = preferences::ui(pool, ALICE).await.expect("preferences");
    assert_eq!(kept.theme, Theme::Light);
    assert_eq!(kept.font_scale, 110);
    assert_eq!(kept.dm_privacy, DmPrivacy::GuildMembers);
    assert_eq!(kept.friend_request_privacy, FriendRequestPrivacy::Everyone);
    for user_id in [ALICE, BOB] {
        assert_eq!(
            preferences::privacy(pool, user_id).await.expect("privacy"),
            (DmPrivacy::GuildMembers, FriendRequestPrivacy::Everyone)
        );
    }
    let chosen = UiPreferences {
        dm_privacy: DmPrivacy::FriendsOnly,
        friend_request_privacy: FriendRequestPrivacy::None,
        ..kept.clone()
    };
    preferences::update(
        pool,
        ALICE,
        SettingsUpdate {
            ui: Some(&chosen),
            notifications: &[],
            reset: &[],
            now: NOW,
        },
    )
    .await
    .expect("privacy update");
    assert_eq!(
        preferences::privacy(pool, ALICE).await.expect("privacy"),
        (DmPrivacy::FriendsOnly, FriendRequestPrivacy::None)
    );
    let stored = preferences::ui(pool, ALICE).await.expect("preferences");
    assert_eq!(stored.theme, Theme::Light);
    assert_eq!(stored.dm_privacy, DmPrivacy::FriendsOnly);
    for refused in [
        "UPDATE user_ui_preferences SET dm_privacy = 'nobody' WHERE user_id = 1",
        "UPDATE user_ui_preferences SET friend_request_privacy = 'friends_only' WHERE user_id = 1",
        "INSERT INTO user_notes (owner_id, target_id, note, updated_at) VALUES (1, 2, '', 5)",
        "INSERT INTO guild_events (id, guild_id, creator_id, name, starts_at, ends_at, created_at)
             VALUES (1, 100, 1, 'Inversé', 200, 100, 5)",
        "INSERT INTO guild_events (id, guild_id, creator_id, name, starts_at, status, created_at)
             VALUES (2, 100, 1, 'Statut', 200, 'postponed', 5)",
        "INSERT INTO threads (id, guild_id, parent_channel_id, creator_id, name, created_at)
             VALUES (3, 100, 110, 1, '', 5)",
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
async fn groups_gain_members_pass_ownership_on_and_vanish_with_their_last_member() {
    let directory = scratch("groups");
    let db = migrated_from_0021(&directory).await;
    let pool = &db.pool;
    sqlx::raw_sql(SEARCHABLE)
        .execute(pool)
        .await
        .expect("attachments");
    let team = ChannelId::from_u64(30);
    dms::create_group(pool, team, Some("Équipe"), &[BOB, ALICE])
        .await
        .expect("group");
    let created = dms::get(pool, team).await.expect("query").expect("group");
    assert_eq!(created.owner_id, Some(BOB));
    assert_eq!(created.recipients.len(), 2);
    let first = DmMessage::plain(MessageId::from_u64(3000), team, BOB, "bienvenue");
    assert!(dms::create_message(
        pool,
        &NewDmMessage {
            message: &first,
            attachment_ids: &[],
        },
    )
    .await
    .expect("message"));

    assert_eq!(
        dms::add_recipient(pool, team, CAROL, 3).await.expect("add"),
        AddOutcome::Added
    );
    assert_eq!(
        dms::add_recipient(pool, team, CAROL, 3).await.expect("add"),
        AddOutcome::AlreadyPresent
    );
    assert_eq!(
        dms::add_recipient(pool, team, DAVE, 3).await.expect("add"),
        AddOutcome::Full
    );
    assert_eq!(
        dms::add_recipient(pool, PAIR, CAROL, 10)
            .await
            .expect("add"),
        AddOutcome::NotGroup
    );
    assert_eq!(
        dms::add_recipient(pool, ChannelId::from_u64(999), CAROL, 10)
            .await
            .expect("add"),
        AddOutcome::NotGroup
    );
    let newcomer = read_states::dm(pool, CAROL, team)
        .await
        .expect("state")
        .expect("recipient state");
    assert_eq!(newcomer.unread_count, 0);
    assert!(!newcomer.is_unread());

    assert!(dms::rename(pool, team, Some("Noyau"))
        .await
        .expect("rename"));
    assert!(!dms::rename(pool, PAIR, Some("Duo")).await.expect("rename"));
    assert_eq!(
        dms::replace_icon(pool, team, Some("/api/v1/avatars/30_ab"))
            .await
            .expect("icon"),
        Some(None)
    );
    assert_eq!(
        dms::replace_icon(pool, team, Some("/api/v1/avatars/30_cd"))
            .await
            .expect("icon"),
        Some(Some("/api/v1/avatars/30_ab".to_string()))
    );
    assert_eq!(
        dms::replace_icon(pool, PAIR, Some("/api/v1/avatars/10_ab"))
            .await
            .expect("icon"),
        None
    );
    let updated = dms::get(pool, team).await.expect("query").expect("group");
    assert_eq!(updated.name.as_deref(), Some("Noyau"));
    assert_eq!(updated.icon_url.as_deref(), Some("/api/v1/avatars/30_cd"));
    assert!(instance::avatar_paths(pool)
        .await
        .expect("paths")
        .contains("/api/v1/avatars/30_cd"));

    assert_eq!(
        dms::remove_recipient(pool, PAIR, ALICE)
            .await
            .expect("leave"),
        None
    );
    assert_eq!(
        dms::remove_recipient(pool, team, DAVE)
            .await
            .expect("leave"),
        None
    );
    let left = dms::remove_recipient(pool, team, CAROL)
        .await
        .expect("leave")
        .expect("departure");
    assert_eq!(left.owner_id, Some(BOB));
    assert!(!left.emptied);
    assert!(read_states::dm(pool, CAROL, team)
        .await
        .expect("state")
        .is_none());
    let passed = dms::remove_recipient(pool, team, BOB)
        .await
        .expect("leave")
        .expect("departure");
    assert_eq!(passed.owner_id, Some(ALICE));
    assert_eq!(
        dms::get(pool, team)
            .await
            .expect("query")
            .expect("group")
            .owner_id,
        Some(ALICE)
    );
    let emptied = dms::remove_recipient(pool, team, ALICE)
        .await
        .expect("leave")
        .expect("departure");
    assert!(emptied.emptied);
    assert_eq!(emptied.icon_path.as_deref(), Some("/api/v1/avatars/30_cd"));
    assert!(emptied.stored.is_empty());
    assert!(dms::get(pool, team).await.expect("query").is_none());
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM dm_messages WHERE dm_id = 30").await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages_fts WHERE dm_messages_fts MATCH 'bienvenue'"
        )
        .await,
        0
    );

    for member in [ALICE, BOB] {
        assert!(dms::remove_recipient(pool, GROUP, member)
            .await
            .expect("leave")
            .is_some_and(|departure| !departure.emptied && departure.owner_id.is_none()));
    }
    let last = dms::remove_recipient(pool, GROUP, CAROL)
        .await
        .expect("leave")
        .expect("departure");
    assert!(last.emptied);
    assert_eq!(last.stored, ["s9002", "t9002"]);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM attachments WHERE id = 9002").await,
        0
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn search_filters_narrow_by_author_bounds_and_content_kind_with_or_without_text() {
    let directory = scratch("search");
    let db = migrated_from_0021(&directory).await;
    let pool = &db.pool;
    sqlx::raw_sql(SEARCHABLE)
        .execute(pool)
        .await
        .expect("searchable rows");
    let narrowed = |narrowing: Narrowing| async move {
        search::filtered_messages(pool, None, &[GENERAL], &narrowing, by_date())
            .await
            .expect("filtered page")
    };
    let has = |has: SearchHas| Narrowing {
        has: Some(has),
        ..Narrowing::default()
    };
    let by_alice = narrowed(Narrowing {
        author_id: Some(1),
        ..Narrowing::default()
    })
    .await;
    assert_eq!(hit_ids(&by_alice.hits), [1004, 1002, 1000]);
    assert_eq!(by_alice.total, 3);
    assert!(by_alice.hits.iter().all(|(_, score)| *score == 0.0));
    assert_eq!(
        hit_ids(&narrowed(has(SearchHas::File)).await.hits),
        [1003, 1002]
    );
    assert_eq!(hit_ids(&narrowed(has(SearchHas::Image)).await.hits), [1002]);
    assert_eq!(
        hit_ids(&narrowed(has(SearchHas::Link)).await.hits),
        [1005, 1004, 1001]
    );
    assert_eq!(hit_ids(&narrowed(has(SearchHas::Embed)).await.hits), [1001]);
    let earlier = narrowed(Narrowing {
        author_id: Some(2),
        before: Some(1002),
        ..Narrowing::default()
    })
    .await;
    assert_eq!(hit_ids(&earlier.hits), [1001]);
    let later = narrowed(Narrowing {
        after: Some(1002),
        has: Some(SearchHas::Link),
        ..Narrowing::default()
    })
    .await;
    assert_eq!(hit_ids(&later.hits), [1005, 1004]);
    let second = search::filtered_messages(
        pool,
        None,
        &[GENERAL],
        &has(SearchHas::Link),
        Paging {
            sort: SearchSort::Relevance,
            limit: 1,
            offset: 1,
        },
    )
    .await
    .expect("second page");
    assert_eq!(hit_ids(&second.hits), [1004]);
    assert_eq!(second.total, 3);

    let terms = search::match_expression("projet").expect("terms");
    for sort in [SearchSort::Relevance, SearchSort::Date] {
        let texted = search::filtered_messages(
            pool,
            Some(&terms),
            &[GENERAL],
            &Narrowing {
                author_id: Some(2),
                ..Narrowing::default()
            },
            Paging {
                sort,
                limit: 25,
                offset: 0,
            },
        )
        .await
        .expect("text and author");
        assert_eq!(hit_ids(&texted.hits), [1003]);
        assert_eq!(texted.total, 1);
        assert!(texted.hits[0].1 > 0.0);
    }
    let plain = search::messages(pool, &terms, &[GENERAL], SearchSort::Date, 25, 0)
        .await
        .expect("unfiltered search");
    assert_eq!(hit_ids(&plain.hits), [1003, 1002]);
    let nothing =
        search::filtered_messages(pool, None, &[GENERAL], &Narrowing::default(), by_date())
            .await
            .expect("no criterion");
    assert_eq!((nothing.total, nothing.hits.len()), (0, 0));
    let elsewhere =
        search::filtered_messages(pool, None, &[LOBBY], &has(SearchHas::Link), by_date())
            .await
            .expect("other channel");
    assert_eq!(elsewhere.total, 0);

    let mine = [PAIR, GROUP];
    let links =
        search::filtered_dm_messages(pool, None, ALICE, &mine, &has(SearchHas::Link), by_date())
            .await
            .expect("dm links");
    assert_eq!(dm_hit_ids(&links.hits), [2001]);
    let images =
        search::filtered_dm_messages(pool, None, ALICE, &mine, &has(SearchHas::Image), by_date())
            .await
            .expect("dm images");
    assert_eq!(dm_hit_ids(&images.hits), [2000]);
    let scoped = search::filtered_dm_messages(
        pool,
        None,
        ALICE,
        &[PAIR],
        &Narrowing {
            author_id: Some(1),
            ..Narrowing::default()
        },
        by_date(),
    )
    .await
    .expect("scoped dm");
    assert_eq!(scoped.total, 0);
    let stranger =
        search::filtered_dm_messages(pool, None, DAVE, &mine, &has(SearchHas::Link), by_date())
            .await
            .expect("stranger");
    assert_eq!(stranger.total, 0);
    let dm_terms = search::match_expression("ordre").expect("terms");
    let texted = search::filtered_dm_messages(
        pool,
        Some(&dm_terms),
        ALICE,
        &mine,
        &Narrowing {
            author_id: Some(1),
            has: Some(SearchHas::File),
            ..Narrowing::default()
        },
        by_date(),
    )
    .await
    .expect("dm text and filters");
    assert_eq!(dm_hit_ids(&texted.hits), [2000]);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn notes_stay_private_and_mutuals_list_shared_guilds_and_friends() {
    let directory = scratch("notes");
    let db = migrated_from_0021(&directory).await;
    let pool = &db.pool;
    assert_eq!(notes::get(pool, ALICE, BOB).await.expect("note"), None);
    assert!(notes::set(pool, ALICE, BOB, Some("collègue"), 10)
        .await
        .expect("note"));
    assert!(notes::set(pool, ALICE, BOB, Some("collègue du lundi"), 20)
        .await
        .expect("note"));
    assert!(notes::set(pool, ALICE, CAROL, Some("voisine"), 30)
        .await
        .expect("note"));
    assert!(notes::set(pool, CAROL, ALICE, Some("cheffe"), 40)
        .await
        .expect("note"));
    assert_eq!(
        notes::get(pool, ALICE, BOB).await.expect("note").as_deref(),
        Some("collègue du lundi")
    );
    assert_eq!(notes::get(pool, BOB, ALICE).await.expect("note"), None);
    let exported = notes::exported(pool, ALICE).await.expect("export");
    assert_eq!(
        exported
            .iter()
            .map(|note| (note.username.as_str(), note.note.as_str(), note.updated_at))
            .collect::<Vec<_>>(),
        [("bob", "collègue du lundi", 20), ("carol", "voisine", 30)]
    );
    assert!(notes::set(pool, ALICE, BOB, None, 50).await.expect("clear"));
    assert_eq!(notes::get(pool, ALICE, BOB).await.expect("note"), None);

    let shared = users::mutual_guilds(pool, ALICE, BOB)
        .await
        .expect("guilds");
    assert_eq!(
        shared.iter().map(|guild| guild.id).collect::<Vec<_>>(),
        [HQ]
    );
    let both = users::mutual_guilds(pool, BOB, CAROL)
        .await
        .expect("guilds");
    assert_eq!(
        both.iter()
            .map(|guild| guild.name.as_str())
            .collect::<Vec<_>>(),
        ["Annexe", "HQ"]
    );
    assert!(users::mutual_guilds(pool, ALICE, DAVE)
        .await
        .expect("guilds")
        .is_empty());
    let friends = users::mutual_friends(pool, ALICE, BOB)
        .await
        .expect("friends");
    assert_eq!(
        friends.iter().map(|user| user.id).collect::<Vec<_>>(),
        [CAROL]
    );
    assert!(users::mutual_friends(pool, ALICE, DAVE)
        .await
        .expect("friends")
        .is_empty());

    let team = ChannelId::from_u64(30);
    dms::create_group(pool, team, None, &[CAROL, BOB, ALICE])
        .await
        .expect("group");
    assert!(
        guild_events::insert(pool, &event(7000, NOW + 100, None, None), NOW)
            .await
            .expect("event")
    );
    guild_events::set_interested(pool, GuildEventId::from_u64(7000), CAROL, true, NOW)
        .await
        .expect("interest");
    let deletion = instance::delete_account(pool, CAROL, "deleted-3", "Compte supprimé", NOW)
        .await
        .expect("deletion");
    assert!(matches!(deletion, AccountDeletion::Deleted(_)));
    assert_eq!(count(pool, "SELECT COUNT(*) FROM user_notes").await, 0);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guild_event_rsvps").await,
        0
    );
    let inherited = dms::get(pool, team).await.expect("query").expect("group");
    assert_eq!(inherited.owner_id, Some(ALICE));
    assert_eq!(inherited.recipients.len(), 2);
    assert!(users::mutual_friends(pool, ALICE, BOB)
        .await
        .expect("friends")
        .is_empty());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn threads_keep_their_messages_out_of_the_channel_history_and_read_states() {
    let directory = scratch("threads");
    let db = migrated_from_0021(&directory).await;
    let pool = &db.pool;
    let outing = ThreadId::from_u64(5000);
    assert_eq!(
        threads::create(pool, &thread(5000, 1000, BOB))
            .await
            .expect("thread"),
        CreateOutcome::Created
    );
    assert_eq!(
        threads::create(pool, &thread(5001, 1000, ALICE))
            .await
            .expect("thread"),
        CreateOutcome::StarterTaken(outing)
    );
    assert_eq!(
        threads::create(pool, &thread(5002, 4242, ALICE))
            .await
            .expect("thread"),
        CreateOutcome::StarterMissing
    );
    let before = read_states::channel(pool, ALICE, GENERAL)
        .await
        .expect("state")
        .expect("channel state");
    post(pool, 1100, BOB, "on part samedi @alice", Some(5000)).await;
    post(pool, 1101, ALICE, "je prends la voiture", Some(5000)).await;
    assert_eq!(
        threads::create(pool, &thread(5003, 1100, ALICE))
            .await
            .expect("thread"),
        CreateOutcome::StarterMissing
    );

    let channel = messages::history(pool, GENERAL, HistoryWindow::Latest, 50)
        .await
        .expect("history");
    assert_eq!(ids(&channel), [1000, 1001]);
    let around = messages::history(
        pool,
        GENERAL,
        HistoryWindow::After(MessageId::from_u64(1001)),
        50,
    )
    .await
    .expect("history");
    assert!(around.is_empty());
    let inside = messages::thread_history(pool, outing, HistoryWindow::Latest, 50)
        .await
        .expect("thread history");
    assert_eq!(ids(&inside), [1100, 1101]);
    assert!(inside
        .iter()
        .all(|message| message.thread_id == Some(outing)));
    assert!(inside.iter().all(|message| message.channel_id == GENERAL));
    let anchored = messages::thread_history(
        pool,
        outing,
        HistoryWindow::Around(MessageId::from_u64(1101)),
        1,
    )
    .await
    .expect("thread history");
    assert_eq!(ids(&anchored), [1101]);
    let older = messages::thread_history(
        pool,
        outing,
        HistoryWindow::Before(MessageId::from_u64(1101)),
        50,
    )
    .await
    .expect("thread history");
    assert_eq!(ids(&older), [1100]);

    let after = read_states::channel(pool, ALICE, GENERAL)
        .await
        .expect("state")
        .expect("channel state");
    assert_eq!(after, before);
    assert_eq!(after.last_message_id, Some(MessageId::from_u64(1001)));
    assert_eq!(after.mention_count, 0);
    read_states::ack_channel(pool, BOB, GENERAL, None)
        .await
        .expect("ack");
    let acknowledged = read_states::channel(pool, BOB, GENERAL)
        .await
        .expect("state")
        .expect("channel state");
    assert_eq!(
        acknowledged.last_read_message_id,
        Some(MessageId::from_u64(1001))
    );
    assert!(read_states::ack_channels(pool, BOB, &[GENERAL])
        .await
        .expect("ack")
        .is_empty());

    let stored = threads::get(pool, outing)
        .await
        .expect("query")
        .expect("thread");
    assert_eq!(stored.message_count, 2);
    assert_eq!(stored.last_message_id, Some(MessageId::from_u64(1101)));
    assert_eq!(stored.creator_id, BOB);
    let mut listed = channel.clone();
    threads::attach(pool, &mut listed).await.expect("attach");
    assert_eq!(
        listed[0].thread.as_ref().map(|thread| thread.message_count),
        Some(2)
    );
    assert_eq!(listed[1].thread, None);
    let mut replies = inside.clone();
    threads::attach(pool, &mut replies).await.expect("attach");
    assert!(replies.iter().all(|message| message.thread.is_none()));

    assert_eq!(
        reactions::set_pinned(
            pool,
            Board::Channel,
            GENERAL,
            MessageId::from_u64(1100),
            true
        )
        .await
        .expect("pin"),
        PinOutcome::Missing
    );
    assert_eq!(
        reactions::set_pinned(
            pool,
            Board::Channel,
            GENERAL,
            MessageId::from_u64(1000),
            true
        )
        .await
        .expect("pin"),
        PinOutcome::Changed
    );
    let terms = search::match_expression("voiture").expect("terms");
    let found = search::messages(pool, &terms, &[GENERAL], SearchSort::Date, 25, 0)
        .await
        .expect("search");
    assert_eq!(hit_ids(&found.hits), [1101]);
    assert_eq!(found.hits[0].0.thread_id, Some(outing));

    messages::soft_delete(pool, &inside[1])
        .await
        .expect("delete");
    let shrunk = threads::get(pool, outing)
        .await
        .expect("query")
        .expect("thread");
    assert_eq!(shrunk.message_count, 1);
    assert_eq!(shrunk.last_message_id, Some(MessageId::from_u64(1100)));

    assert!(
        threads::update(pool, outing, Some("Sortie de samedi"), None)
            .await
            .expect("rename")
    );
    assert!(threads::update(pool, outing, None, Some(true))
        .await
        .expect("archive"));
    assert!(
        !threads::update(pool, ThreadId::from_u64(1), None, Some(true))
            .await
            .expect("unknown")
    );
    let archived = threads::get(pool, outing)
        .await
        .expect("query")
        .expect("thread");
    assert_eq!(archived.name, "Sortie de samedi");
    assert!(archived.archived);
    assert!(threads::list(pool, GENERAL, Some(false))
        .await
        .expect("list")
        .is_empty());
    assert_eq!(
        threads::list(pool, GENERAL, Some(true))
            .await
            .expect("list")
            .len(),
        1
    );
    assert_eq!(
        threads::list(pool, GENERAL, None)
            .await
            .expect("list")
            .len(),
        1
    );
    assert!(threads::list(pool, LOBBY, None)
        .await
        .expect("list")
        .is_empty());

    sqlx::query("DELETE FROM messages WHERE id = 1000")
        .execute(pool)
        .await
        .expect("retention");
    let orphan = threads::get(pool, outing)
        .await
        .expect("query")
        .expect("thread");
    assert_eq!(orphan.starter_message_id, None);
    assert_eq!(orphan.message_count, 1);
    assert!(channels::delete(pool, GENERAL)
        .await
        .expect("channel deletion")
        .is_some());
    assert_eq!(count(pool, "SELECT COUNT(*) FROM threads").await, 0);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM messages").await, 0);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn guild_events_follow_the_clock_and_count_who_is_interested() {
    let directory = scratch("events");
    let db = migrated_from_0021(&directory).await;
    let pool = &db.pool;
    let evening = GuildEventId::from_u64(7000);
    let open = GuildEventId::from_u64(7001);
    assert!(guild_events::insert(
        pool,
        &event(7000, NOW + 3600, Some(NOW + 7200), Some(LOBBY)),
        NOW
    )
    .await
    .expect("event"));
    assert!(
        guild_events::insert(pool, &event(7001, NOW + 100, None, None), NOW)
            .await
            .expect("event")
    );
    let listed = guild_events::list(pool, HQ, ALICE, NOW)
        .await
        .expect("list");
    assert_eq!(
        listed.iter().map(|event| event.id).collect::<Vec<_>>(),
        [open, evening]
    );
    assert!(listed
        .iter()
        .all(|event| event.status == GuildEventStatus::Scheduled && !event.interested));
    assert_eq!(listed[1].channel_id, Some(LOBBY));
    assert!(guild_events::list(pool, ANNEX, BOB, NOW)
        .await
        .expect("list")
        .is_empty());
    assert_eq!(
        guild_events::get(pool, ANNEX, evening, BOB, NOW)
            .await
            .expect("get"),
        None
    );
    let running = guild_events::get(pool, HQ, evening, ALICE, NOW + 4000)
        .await
        .expect("get")
        .expect("event");
    assert_eq!(running.status, GuildEventStatus::Active);
    let later = guild_events::list(pool, HQ, ALICE, NOW + 8000)
        .await
        .expect("list");
    assert_eq!(
        later.iter().map(|event| event.id).collect::<Vec<_>>(),
        [open]
    );
    assert_eq!(later[0].status, GuildEventStatus::Active);
    assert!(
        guild_events::list(pool, HQ, ALICE, NOW + 100 + GUILD_EVENT_OPEN_ENDED_SECS)
            .await
            .expect("list")
            .is_empty()
    );

    let first = guild_events::set_interested(pool, evening, BOB, true, NOW)
        .await
        .expect("interest");
    assert_eq!((first.changed, first.count), (true, 1));
    let repeated = guild_events::set_interested(pool, evening, BOB, true, NOW)
        .await
        .expect("interest");
    assert_eq!((repeated.changed, repeated.count), (false, 1));
    let second = guild_events::set_interested(pool, evening, CAROL, true, NOW)
        .await
        .expect("interest");
    assert_eq!((second.changed, second.count), (true, 2));
    let seen_by_bob = guild_events::get(pool, HQ, evening, BOB, NOW)
        .await
        .expect("get")
        .expect("event");
    assert!(seen_by_bob.interested);
    assert_eq!(seen_by_bob.interested_count, 2);
    let seen_by_alice = guild_events::get(pool, HQ, evening, ALICE, NOW)
        .await
        .expect("get")
        .expect("event");
    assert!(!seen_by_alice.interested);
    assert_eq!(seen_by_alice.interested_count, 2);
    assert!(guilds::remove_member(pool, HQ, CAROL).await.expect("leave"));
    let withdrawn = guild_events::set_interested(pool, evening, BOB, false, NOW)
        .await
        .expect("interest");
    assert_eq!((withdrawn.changed, withdrawn.count), (true, 0));
    let idle = guild_events::set_interested(pool, evening, BOB, false, NOW)
        .await
        .expect("interest");
    assert_eq!((idle.changed, idle.count), (false, 0));

    let renamed = GuildEvent {
        name: "Soirée jeux".into(),
        ends_at: None,
        status: GuildEventStatus::Active,
        ..seen_by_alice.clone()
    };
    assert!(guild_events::update(pool, &renamed).await.expect("update"));
    let started = guild_events::get(pool, HQ, evening, ALICE, NOW)
        .await
        .expect("get")
        .expect("event");
    assert_eq!(started.name, "Soirée jeux");
    assert_eq!(started.status, GuildEventStatus::Active);
    assert_eq!(started.ends_at, None);
    assert!(channels::delete(pool, LOBBY)
        .await
        .expect("channel deletion")
        .is_some());
    let moved = guild_events::get(pool, HQ, evening, ALICE, NOW)
        .await
        .expect("get")
        .expect("event");
    assert_eq!(moved.channel_id, None);
    let canceled = GuildEvent {
        status: GuildEventStatus::Canceled,
        ..guild_events::get(pool, HQ, open, ALICE, NOW)
            .await
            .expect("get")
            .expect("event")
    };
    assert!(guild_events::update(pool, &canceled).await.expect("update"));
    assert_eq!(
        guild_events::list(pool, HQ, ALICE, NOW)
            .await
            .expect("list")
            .iter()
            .map(|event| event.id)
            .collect::<Vec<_>>(),
        [evening]
    );
    assert!(!guild_events::delete(pool, ANNEX, evening)
        .await
        .expect("delete"));
    assert_eq!(guild_events::purge(pool, NOW).await.expect("purge"), 0);
    assert_eq!(
        guild_events::purge(pool, NOW + 400 * 24 * 3600)
            .await
            .expect("purge"),
        2
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM guild_events").await, 0);
    db.pool.close().await;
    remove_scratch(&directory).await;
}
