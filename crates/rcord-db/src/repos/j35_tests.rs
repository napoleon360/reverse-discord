use super::automations::Identity;
use super::feeds::{self, InsertOutcome, NewFeed, Success};
use super::lot5_tests::undone;
use super::push::{self, NewSubscription, SubscribeOutcome, VapidKeys};
use super::templates::{self, Blueprint, StagedChannel};
use super::{channels, instance, message_apps, preferences, stage};
use crate::Db;
use rcord_proto::feed::{ChannelFeed, FeedKind, FEEDS_PER_GUILD_MAX, FEED_FAILURES_MAX};
use rcord_proto::ids::{ChannelId, GuildId, SessionId, Snowflake, UserId};
use rcord_proto::interaction::AppMessage;
use rcord_proto::rest::{Channel, ChannelType, Guild, Role};
use rcord_proto::Permissions;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const GUILD: GuildId = GuildId::from_u64(100);
const TEXT: ChannelId = ChannelId::from_u64(200);
const SESSION: SessionId = SessionId::from_u64(300);
const NOW: i64 = 1_800_000_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'général', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (201, 100, 'Salon', 'voice', 1);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (400, 200, 1, 'ancien');
     INSERT INTO message_app_data (message_id, author_name) VALUES (400, 'Robot');
     INSERT INTO user_ui_preferences (user_id, theme, updated_at) VALUES (1, 'light', 10);";

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'général', 'text', 0);
     INSERT INTO sessions (id, token_hash, user_id, created_at, last_seen_at, expires_at)
         VALUES (300, '0000000000000000000000000000000000000000000000000000000000000000', 1, 1, 1, 9999999999);
     INSERT INTO sessions (id, token_hash, user_id, created_at, last_seen_at, expires_at)
         VALUES (301, '1111111111111111111111111111111111111111111111111111111111111111', 2, 1, 1, 9999999999);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j35-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0034(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 34)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0034");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0034 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0035 on a 0034 database")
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

fn feed(id: u64, url: &str) -> ChannelFeed {
    ChannelFeed {
        id: Snowflake::from_u64(id),
        guild_id: GUILD,
        channel_id: TEXT,
        kind: FeedKind::Rss,
        source_url: url.into(),
        normalized_url: url.into(),
        title: String::new(),
        last_checked_at: Some(NOW),
        last_error: None,
        error_count: 0,
        disabled: false,
        created_by: Some(ALICE),
        created_at: NOW,
    }
}

#[tokio::test]
async fn migration_0035_keeps_channels_messages_and_preferences() {
    let directory = scratch("migration");
    let db = migrated_from_0034(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 89);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        89
    );
    let listed = channels::list_guild(pool, GUILD).await.expect("channels");
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[1].kind, ChannelType::Voice);
    let alice = preferences::ui(pool, ALICE).await.expect("preferences");
    assert!(!alice.data_saver_mode);
    assert_eq!(alice.updated_at, Some(10));
    let app = message_apps::get(pool, Snowflake::from_u64(400))
        .await
        .expect("app data")
        .expect("legacy row");
    assert_eq!(app.author_name.as_deref(), Some("Robot"));
    assert!(app.feed_id.is_none());
    for table in [
        "stage_channels",
        "stage_speakers",
        "channel_feeds",
        "push_subscriptions",
        "instance_vapid_keys",
    ] {
        assert_eq!(
            count(pool, &format!("SELECT COUNT(*) FROM {table}")).await,
            0,
            "{table}"
        );
    }
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn stage_channels_keep_their_kind_topic_and_speakers() {
    let db = seeded().await;
    let pool = &db.pool;
    let stage_channel = Channel::new(
        ChannelId::from_u64(210),
        GUILD,
        "Conférence",
        ChannelType::Stage,
        None,
        1,
    );
    channels::insert(pool, &stage_channel).await.expect("stage");
    let stored = channels::get(pool, stage_channel.id)
        .await
        .expect("read")
        .expect("stage row");
    assert_eq!(stored.kind, ChannelType::Stage);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM channels WHERE id = 210 AND kind = 'voice'"
        )
        .await,
        1
    );
    assert_eq!(
        stage::topic(pool, stage_channel.id).await.expect("topic"),
        Some(String::new())
    );
    assert!(stage::set_topic(pool, stage_channel.id, "AMA", ALICE, NOW)
        .await
        .expect("set topic"));
    assert!(!stage::set_topic(pool, TEXT, "x", ALICE, NOW)
        .await
        .expect("not a stage"));
    stage::grant_speaker(pool, stage_channel.id, BOB, Some(ALICE), NOW)
        .await
        .expect("grant");
    assert!(stage::is_speaker(pool, stage_channel.id, BOB)
        .await
        .expect("speaker"));
    assert!(!stage::is_speaker(pool, stage_channel.id, ALICE)
        .await
        .expect("not a speaker"));
    assert!(stage::revoke_speaker(pool, stage_channel.id, BOB)
        .await
        .expect("revoke"));
    stage::grant_speaker(pool, stage_channel.id, ALICE, None, NOW)
        .await
        .expect("self grant");
    assert_eq!(
        stage::clear_speakers(pool, stage_channel.id)
            .await
            .expect("clear"),
        1
    );
    assert_eq!(
        channels::count_in_guild(pool, GUILD).await.expect("count"),
        2
    );
}

#[tokio::test]
async fn feeds_are_capped_deduplicated_and_disabled_after_failures() {
    let db = seeded().await;
    let pool = &db.pool;
    let first = feed(500, "https://example.org/feed.xml");
    let draft = NewFeed {
        feed: &first,
        last_item_id: Some("item-1"),
        etag: Some("\"v1\""),
        last_modified: None,
    };
    assert_eq!(
        feeds::insert(pool, &draft).await.expect("insert"),
        InsertOutcome::Inserted
    );
    let again = feed(501, "https://example.org/feed.xml");
    assert_eq!(
        feeds::insert(
            pool,
            &NewFeed {
                feed: &again,
                last_item_id: None,
                etag: None,
                last_modified: None
            }
        )
        .await
        .expect("duplicate"),
        InsertOutcome::Duplicate
    );
    for index in 1..FEEDS_PER_GUILD_MAX {
        let other = feed(
            600 + index as u64,
            &format!("https://example.org/{index}.xml"),
        );
        assert_eq!(
            feeds::insert(
                pool,
                &NewFeed {
                    feed: &other,
                    last_item_id: None,
                    etag: None,
                    last_modified: None
                }
            )
            .await
            .expect("insert"),
            InsertOutcome::Inserted
        );
    }
    let overflow = feed(700, "https://example.org/overflow.xml");
    assert_eq!(
        feeds::insert(
            pool,
            &NewFeed {
                feed: &overflow,
                last_item_id: None,
                etag: None,
                last_modified: None
            }
        )
        .await
        .expect("cap"),
        InsertOutcome::LimitReached
    );
    let state = feeds::poll_state(pool, first.id)
        .await
        .expect("state")
        .expect("feed");
    assert_eq!(state.last_item_id.as_deref(), Some("item-1"));
    assert_eq!(state.etag.as_deref(), Some("\"v1\""));
    feeds::record_success(
        pool,
        first.id,
        &Success {
            title: Some("Blog"),
            last_item_id: Some("item-2"),
            etag: None,
            last_modified: Some("Wed, 01 Jan 2025 00:00:00 GMT"),
            now: NOW + 900,
        },
    )
    .await
    .expect("success");
    let state = feeds::poll_state(pool, first.id)
        .await
        .expect("state")
        .expect("feed");
    assert_eq!(state.feed.title, "Blog");
    assert_eq!(state.last_item_id.as_deref(), Some("item-2"));
    assert_eq!(state.etag.as_deref(), Some("\"v1\""));
    assert!(state.last_modified.is_some());
    assert!(feeds::due(pool, NOW + 899, 50)
        .await
        .expect("due")
        .iter()
        .all(|id| *id != first.id));
    let mut last = 0;
    for _ in 0..FEED_FAILURES_MAX {
        last = feeds::record_failure(pool, first.id, "the site answered 500", NOW + 1_000)
            .await
            .expect("failure");
    }
    assert_eq!(last, FEED_FAILURES_MAX);
    let failing = feeds::get(pool, first.id)
        .await
        .expect("get")
        .expect("feed");
    assert!(failing.disabled);
    assert!(!feeds::due(pool, NOW + 100_000, 50)
        .await
        .expect("due")
        .contains(&first.id));
    assert!(feeds::update(pool, first.id, None, true)
        .await
        .expect("revive"));
    let revived = feeds::get(pool, first.id)
        .await
        .expect("get")
        .expect("feed");
    assert!(!revived.disabled && revived.last_error.is_none());
    assert!(feeds::due(pool, NOW, 50)
        .await
        .expect("due")
        .contains(&first.id));
    assert!(feeds::delete(pool, GUILD, first.id).await.expect("delete"));
    assert!(!feeds::delete(pool, GUILD, first.id).await.expect("gone"));
    let tagged = AppMessage {
        feed_id: Some(revived.id),
        author_name: Some("Flux".into()),
        ..AppMessage::default()
    };
    sqlx::query(
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (900, 200, 1, '')",
    )
    .execute(pool)
    .await
    .expect("message");
    message_apps::insert(pool, Snowflake::from_u64(900), &tagged)
        .await
        .expect("app data");
    let read = message_apps::get(pool, Snowflake::from_u64(900))
        .await
        .expect("read")
        .expect("row");
    assert_eq!(read.feed_id, Some(revived.id));
}

#[tokio::test]
async fn push_subscriptions_follow_their_session_and_account() {
    let db = seeded().await;
    let pool = &db.pool;
    assert!(push::vapid_keys(pool).await.expect("keys").is_none());
    let generated = VapidKeys {
        private_key: vec![7; 32],
        public_key: [vec![4], vec![9; 64]].concat(),
    };
    let stored = push::store_vapid_keys(pool, &generated, NOW)
        .await
        .expect("store");
    assert_eq!(stored, generated);
    let rival = VapidKeys {
        private_key: vec![8; 32],
        public_key: [vec![4], vec![1; 64]].concat(),
    };
    assert_eq!(
        push::store_vapid_keys(pool, &rival, NOW)
            .await
            .expect("kept"),
        generated
    );
    let p256dh = [vec![4], vec![2; 64]].concat();
    let auth = vec![3; 16];
    let draft = NewSubscription {
        id: Snowflake::from_u64(800),
        user_id: ALICE,
        session_id: SESSION,
        endpoint: "https://push.example/abc",
        p256dh: &p256dh,
        auth: &auth,
        now: NOW,
    };
    assert_eq!(
        push::subscribe(pool, &draft).await.expect("subscribe"),
        SubscribeOutcome::Stored { subscriptions: 1 }
    );
    assert_eq!(
        push::subscribe(pool, &draft).await.expect("again"),
        SubscribeOutcome::Stored { subscriptions: 1 }
    );
    let stolen = NewSubscription {
        id: Snowflake::from_u64(801),
        user_id: BOB,
        session_id: SessionId::from_u64(301),
        ..draft
    };
    assert_eq!(
        push::subscribe(pool, &stolen).await.expect("taken"),
        SubscribeOutcome::Taken
    );
    let live = push::live_for(pool, ALICE, NOW).await.expect("live");
    assert_eq!(live.len(), 1);
    assert_eq!(live[0].p256dh, p256dh);
    sqlx::query("UPDATE sessions SET revoked = 1 WHERE id = 300")
        .execute(pool)
        .await
        .expect("revoke");
    assert!(push::live_for(pool, ALICE, NOW)
        .await
        .expect("live")
        .is_empty());
    assert_eq!(push::purge_dead(pool, NOW).await.expect("purge"), 1);
    sqlx::query("UPDATE sessions SET revoked = 0 WHERE id = 300")
        .execute(pool)
        .await
        .expect("restore");
    push::subscribe(pool, &draft).await.expect("resubscribe");
    assert!(!push::failed(pool, draft.id, 3)
        .await
        .expect("first failure"));
    assert!(!push::failed(pool, draft.id, 3)
        .await
        .expect("second failure"));
    assert!(push::failed(pool, draft.id, 3).await.expect("dropped"));
    push::subscribe(pool, &draft).await.expect("resubscribe");
    assert!(push::unsubscribe(pool, ALICE, draft.endpoint)
        .await
        .expect("unsubscribe"));
    assert!(!push::unsubscribe(pool, ALICE, draft.endpoint)
        .await
        .expect("already gone"));
    let bob = NewSubscription {
        endpoint: "https://push.example/bob",
        ..stolen
    };
    push::subscribe(pool, &bob).await.expect("bob subscribes");
    assert_eq!(push::count_for(pool, BOB).await.expect("count"), 1);
    instance::delete_account(pool, BOB, "deleted:2", "Compte supprimé", NOW)
        .await
        .expect("delete account");
    assert_eq!(push::count_for(pool, BOB).await.expect("count"), 0);
}

#[tokio::test]
async fn a_blueprint_creates_a_whole_server_in_one_transaction() {
    let db = seeded().await;
    let pool = &db.pool;
    let guild = Guild {
        id: GuildId::from_u64(1_000),
        name: "Clone".into(),
        owner_id: BOB,
        icon_url: None,
        banner_url: None,
        summaries_enabled: false,
    };
    let everyone = Role {
        permissions: Permissions::VIEW_CHANNEL,
        ..Role::everyone(guild.id)
    };
    let moderator = Role {
        id: Snowflake::from_u64(1_001),
        guild_id: guild.id,
        name: "Modo".into(),
        permissions: Permissions::MANAGE_MESSAGES,
        position: 1,
        color: 0x3498db,
        color_secondary: None,
        style: rcord_proto::role_style::RoleStyle::Solid,
        hoist: true,
        mentionable: true,
    };
    let category = Channel::new(
        Snowflake::from_u64(1_010),
        guild.id,
        "Infos",
        ChannelType::Category,
        None,
        0,
    );
    let forum = Channel::new(
        Snowflake::from_u64(1_011),
        guild.id,
        "idées",
        ChannelType::Forum,
        Some(category.id),
        1,
    );
    let scene = Channel::new(
        Snowflake::from_u64(1_012),
        guild.id,
        "Scène",
        ChannelType::Stage,
        Some(category.id),
        2,
    );
    let staged = [
        StagedChannel {
            channel: category,
            stage_topic: String::new(),
        },
        StagedChannel {
            channel: forum,
            stage_topic: String::new(),
        },
        StagedChannel {
            channel: scene.clone(),
            stage_topic: "Questions".into(),
        },
    ];
    let overwrite = rcord_proto::ChannelOverwrite {
        channel_id: scene.id,
        target_id: moderator.id,
        target_kind: rcord_proto::OverwriteTarget::Role,
        allow: Permissions::MUTE_MEMBERS,
        deny: Permissions::empty(),
    };
    let blueprint = Blueprint {
        guild: &guild,
        description: "Un clone",
        roles: &[everyone, moderator],
        channels: &staged,
        overwrites: &[overwrite],
        automod_rules: &[],
        automations: &[],
        identity: Identity {
            user_id: Snowflake::from_u64(1_050),
            username: "automatisations_1050",
            display_name: "Automatisations",
        },
    };
    templates::create(pool, &blueprint).await.expect("create");
    let snapshot = templates::snapshot(pool, guild.id)
        .await
        .expect("snapshot")
        .expect("guild");
    assert_eq!(snapshot.description, "Un clone");
    assert_eq!(snapshot.roles.len(), 2);
    assert_eq!(snapshot.channels.len(), 3);
    assert_eq!(snapshot.channels[1].channel.kind, ChannelType::Forum);
    assert_eq!(snapshot.channels[2].channel.kind, ChannelType::Stage);
    assert_eq!(snapshot.channels[2].stage_topic, "Questions");
    assert_eq!(snapshot.overwrites.len(), 1);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM automation_identities WHERE guild_id = 1000"
        )
        .await,
        0
    );
    let clash = Blueprint {
        guild: &Guild {
            id: GuildId::from_u64(2_000),
            ..guild.clone()
        },
        ..blueprint
    };
    assert!(templates::create(pool, &clash).await.is_err());
    undone(pool).await;
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guilds WHERE id = 2000").await,
        0
    );
}
