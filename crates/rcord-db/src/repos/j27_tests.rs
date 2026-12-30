use super::forums::{self, PostChanges, PostFilter, TagOutcome};
use super::{automod, channels, preferences};
use crate::Db;
use rcord_proto::automod::{
    AutomodAction, AutomodAlert, AutomodRule, AutomodTrigger, AutomodTriggerMetadata,
    AUTOMOD_RULES_MAX,
};
use rcord_proto::forum::{ForumSort, ForumTag, DEFAULT_AUTO_ARCHIVE_SECS};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, RoleId, Snowflake, ThreadId, UserId};
use rcord_proto::preferences::{GuildFolder, UiPreferences};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::thread::Thread;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const GUILD: GuildId = GuildId::from_u64(100);
const OTHER_GUILD: GuildId = GuildId::from_u64(200);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const NOW: i64 = 1_800_000_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Atelier', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (200, 'Annexe', 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (200, 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (110, 100, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (111, 100, 'vocal', 'voice', 1);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (1000, 110, 1, 'bonjour');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (1001, 110, 2, 'salut');
     INSERT INTO threads (id, guild_id, parent_channel_id, starter_message_id, creator_id, name, created_at)
         VALUES (5000, 100, 110, 1000, 1, 'Fil', 10);
     INSERT INTO messages (id, channel_id, author_id, content, thread_id) VALUES (1002, 110, 2, 'réponse', 5000);
     INSERT INTO user_ui_preferences (user_id, theme, updated_at) VALUES (1, 'light', 5);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j27-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0025(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 25)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0025");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0025 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0026 on a 0025 database")
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(HISTORY)
        .execute(&db.pool)
        .await
        .expect("seeded history");
    db
}

fn folder(id: Option<u32>, guilds: &[GuildId]) -> GuildFolder {
    GuildFolder {
        id,
        name: id.map(|_| "Jeux".to_string()),
        color: id.map(|_| 0x5865F2),
        guild_ids: guilds.to_vec(),
    }
}

fn forum_channel(id: u64) -> Channel {
    Channel::new(
        ChannelId::from_u64(id),
        GUILD,
        "entraide",
        ChannelType::Forum,
        None,
        2,
    )
}

async fn starter(pool: &SqlitePool, id: u64, channel: ChannelId, content: &str) -> MessageId {
    sqlx::query("INSERT INTO messages (id, channel_id, author_id, content) VALUES (?, ?, 1, ?)")
        .bind(id as i64)
        .bind(channel.as_u64() as i64)
        .bind(content)
        .execute(pool)
        .await
        .expect("starter message");
    MessageId::from_u64(id)
}

fn thread(id: u64, channel: ChannelId, starter: MessageId, name: &str) -> Thread {
    Thread {
        id: ThreadId::from_u64(id),
        guild_id: GUILD,
        parent_channel_id: channel,
        starter_message_id: Some(starter),
        creator_id: ALICE,
        name: name.into(),
        archived: false,
        message_count: 0,
        last_message_id: None,
        created_at: NOW,
    }
}

fn tag(id: u64, channel: ChannelId, name: &str, moderated: bool) -> ForumTag {
    ForumTag {
        id: Snowflake::from_u64(id),
        channel_id: channel,
        name: name.into(),
        emoji: Some("🐛".into()),
        moderated,
        position: 0,
    }
}

fn filter(
    tags: &[u64],
    search: Option<&str>,
    sort: ForumSort,
    archived: Option<bool>,
) -> PostFilter {
    PostFilter {
        tags: tags.iter().map(|id| Snowflake::from_u64(*id)).collect(),
        search: search.map(str::to_string),
        sort,
        archived,
        limit: 25,
        offset: 0,
    }
}

#[tokio::test]
async fn migration_0026_adds_forums_automod_and_folders_without_touching_history() {
    let directory = scratch("migration");
    let db = migrated_from_0025(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 85);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        85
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
            .any(|name| name.starts_with("pre-migration-0025-to-0085-")),
        "{copies:?}"
    );
    for (sql, expected) in [
        ("SELECT COUNT(*) FROM messages", 3),
        ("SELECT COUNT(*) FROM threads", 1),
        ("SELECT COUNT(*) FROM channels", 2),
        ("SELECT COUNT(*) FROM guild_members", 3),
        ("SELECT COUNT(*) FROM messages WHERE thread_id = 5000", 1),
        ("SELECT COUNT(*) FROM forum_channels", 0),
        ("SELECT COUNT(*) FROM automod_rules", 0),
    ] {
        assert_eq!(count(pool, sql).await, expected, "{sql}");
    }
    let kept = preferences::ui(pool, ALICE).await.expect("preferences");
    assert_eq!(kept.theme, rcord_proto::preferences::Theme::Light);
    assert!(kept.guild_folders.is_empty());
    let listed = channels::list_guild(pool, GUILD).await.expect("channels");
    assert_eq!(
        listed
            .iter()
            .map(|channel| channel.kind)
            .collect::<Vec<_>>(),
        vec![ChannelType::Text, ChannelType::Voice]
    );
    for refused in [
        "INSERT INTO forum_channels (channel_id, auto_archive_secs) VALUES (110, 3600)",
        "INSERT INTO automod_rules (id, guild_id, name, trigger_type, created_at, updated_at) VALUES (1, 100, 'x', 'flood', 1, 1)",
        "INSERT INTO forum_tags (id, channel_id, name) VALUES (1, 999, 'orphelin')",
    ] {
        assert!(sqlx::query(refused).execute(pool).await.is_err(), "{refused}");
    }
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn guild_folders_round_trip_and_drop_guilds_the_member_left() {
    let db = seeded().await;
    let pool = &db.pool;
    let chosen = UiPreferences {
        guild_folders: vec![folder(Some(7), &[GUILD, OTHER_GUILD])],
        ..UiPreferences::default()
    };
    let applied = preferences::update(
        pool,
        ALICE,
        preferences::SettingsUpdate {
            ui: Some(&chosen),
            notifications: &[],
            reset: &[],
            now: NOW,
        },
    )
    .await
    .expect("update");
    assert_eq!(applied, preferences::UpdateOutcome::Applied);
    let read = preferences::ui(pool, ALICE).await.expect("read");
    assert_eq!(read.guild_folders, vec![folder(Some(7), &[GUILD])]);
    sqlx::query("DELETE FROM guild_members WHERE guild_id = 100 AND user_id = 1")
        .execute(pool)
        .await
        .expect("leave");
    assert!(preferences::ui(pool, ALICE)
        .await
        .expect("after leaving")
        .guild_folders
        .is_empty());
}

#[tokio::test]
async fn forum_channels_hold_tagged_posts_that_filter_sort_and_archive() {
    let db = seeded().await;
    let pool = &db.pool;
    let forum = forum_channel(120);
    channels::insert(pool, &forum).await.expect("forum");
    let read = channels::get(pool, forum.id)
        .await
        .expect("read")
        .expect("forum row");
    assert_eq!(read.kind, ChannelType::Forum);
    let info = forums::info(pool, forum.id)
        .await
        .expect("info")
        .expect("forum info");
    assert_eq!(info.auto_archive_secs, DEFAULT_AUTO_ARCHIVE_SECS);
    assert!(forums::info(pool, GENERAL)
        .await
        .expect("text info")
        .is_none());
    assert!(forums::set_auto_archive(pool, forum.id, 86_400)
        .await
        .expect("archive"));

    assert_eq!(
        forums::insert_tag(pool, &tag(30, forum.id, "Bug", false))
            .await
            .expect("bug"),
        TagOutcome::Applied
    );
    assert_eq!(
        forums::insert_tag(pool, &tag(31, forum.id, "Annonce", true))
            .await
            .expect("annonce"),
        TagOutcome::Applied
    );
    assert_eq!(
        forums::insert_tag(pool, &tag(32, forum.id, "Bug", false))
            .await
            .expect("twice"),
        TagOutcome::Duplicate
    );
    let mut renamed = tag(30, forum.id, "Bogue", false);
    renamed.position = 4;
    assert_eq!(
        forums::update_tag(pool, &renamed).await.expect("rename"),
        TagOutcome::Applied
    );
    assert_eq!(
        forums::update_tag(pool, &tag(99, forum.id, "Rien", false))
            .await
            .expect("missing"),
        TagOutcome::Missing
    );
    let tags = forums::tags(pool, forum.id).await.expect("tags");
    assert_eq!(
        tags.iter().map(|tag| tag.name.as_str()).collect::<Vec<_>>(),
        vec!["Annonce", "Bogue"]
    );

    let first = starter(pool, 2000, forum.id, "Comment installer le serveur ?").await;
    assert!(forums::create_post(
        pool,
        &thread(6000, forum.id, first, "Installation sur Pi"),
        &[Snowflake::from_u64(30)],
        NOW
    )
    .await
    .expect("first post"));
    let second = starter(pool, 2001, forum.id, "Règles du forum").await;
    assert!(forums::create_post(
        pool,
        &thread(6001, forum.id, second, "Lisez-moi"),
        &[Snowflake::from_u64(31)],
        NOW + 10
    )
    .await
    .expect("second post"));
    let foreign = starter(pool, 2002, GENERAL, "ailleurs").await;
    assert!(!forums::create_post(
        pool,
        &thread(6002, forum.id, foreign, "Mauvais salon"),
        &[],
        NOW
    )
    .await
    .expect("foreign starter"));
    sqlx::query("INSERT INTO messages (id, channel_id, author_id, content, thread_id) VALUES (2003, 120, 2, 'merci', 6000)")
        .execute(pool)
        .await
        .expect("reply");

    let post = forums::post(pool, ThreadId::from_u64(6000))
        .await
        .expect("post")
        .expect("found");
    assert_eq!(post.thread.message_count, 1);
    assert_eq!(post.tag_ids, vec![Snowflake::from_u64(30)]);
    assert_eq!(post.preview, "Comment installer le serveur ?");
    assert!(!post.pinned && !post.locked);

    let (by_activity, total) = forums::posts(
        pool,
        forum.id,
        &filter(&[], None, ForumSort::Activity, None),
    )
    .await
    .expect("all");
    assert_eq!(total, 2);
    assert_eq!(by_activity[0].thread.id, ThreadId::from_u64(6001));
    let (tagged, total) = forums::posts(
        pool,
        forum.id,
        &filter(&[30], None, ForumSort::Created, None),
    )
    .await
    .expect("tagged");
    assert_eq!((tagged.len(), total), (1, 1));
    assert_eq!(tagged[0].thread.id, ThreadId::from_u64(6000));
    let (searched, _) = forums::posts(
        pool,
        forum.id,
        &filter(&[], Some("LISEZ"), ForumSort::Activity, None),
    )
    .await
    .expect("search");
    assert_eq!(searched.len(), 1);
    assert_eq!(searched[0].thread.name, "Lisez-moi");

    assert!(forums::touch(pool, ThreadId::from_u64(6000), NOW + 20)
        .await
        .expect("touch"));
    assert!(!forums::touch(pool, ThreadId::from_u64(5000), NOW + 20)
        .await
        .expect("plain thread"));
    let (resorted, _) = forums::posts(
        pool,
        forum.id,
        &filter(&[], None, ForumSort::Activity, None),
    )
    .await
    .expect("resorted");
    assert_eq!(resorted[0].thread.id, ThreadId::from_u64(6000));
    let pin = PostChanges {
        pinned: Some(true),
        name: Some("Lisez-moi d'abord"),
        tag_ids: Some(&[Snowflake::from_u64(30), Snowflake::from_u64(31)]),
        ..PostChanges::default()
    };
    assert!(
        forums::update_post(pool, ThreadId::from_u64(6001), &pin, NOW + 30)
            .await
            .expect("pin")
    );
    let pinned = forums::post(pool, ThreadId::from_u64(6001))
        .await
        .expect("pinned")
        .expect("found");
    assert!(pinned.pinned);
    assert_eq!(pinned.thread.name, "Lisez-moi d'abord");
    assert_eq!(pinned.tag_ids.len(), 2);
    let (pinned_first, _) = forums::posts(
        pool,
        forum.id,
        &filter(&[], None, ForumSort::Activity, None),
    )
    .await
    .expect("pinned first");
    assert_eq!(pinned_first[0].thread.id, ThreadId::from_u64(6001));

    assert!(forums::archive_idle(pool, NOW + 86_000, 10)
        .await
        .expect("early")
        .is_empty());
    let archived = forums::archive_idle(pool, NOW + 20 + 86_400, 10)
        .await
        .expect("due");
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].thread_id, ThreadId::from_u64(6000));
    assert_eq!(archived[0].guild_id, GUILD);
    let (active, total) = forums::posts(
        pool,
        forum.id,
        &filter(&[], None, ForumSort::Activity, Some(false)),
    )
    .await
    .expect("active");
    assert_eq!((active.len(), total), (1, 1));
    assert!(forums::touch(pool, ThreadId::from_u64(6000), NOW + 100_000)
        .await
        .expect("revive"));
    assert!(
        !forums::post(pool, ThreadId::from_u64(6000))
            .await
            .expect("revived")
            .expect("found")
            .thread
            .archived
    );
    let lock = PostChanges {
        locked: Some(true),
        archived: Some(true),
        ..PostChanges::default()
    };
    assert!(
        forums::update_post(pool, ThreadId::from_u64(6000), &lock, NOW)
            .await
            .expect("lock")
    );
    let locked = forums::post(pool, ThreadId::from_u64(6000))
        .await
        .expect("locked")
        .expect("found");
    assert!(locked.locked && locked.thread.archived);

    assert!(forums::delete_tag(pool, forum.id, Snowflake::from_u64(31))
        .await
        .expect("delete tag"));
    assert_eq!(
        forums::post(pool, ThreadId::from_u64(6001))
            .await
            .expect("untagged")
            .expect("found")
            .tag_ids,
        vec![Snowflake::from_u64(30)]
    );
    assert_eq!(forums::post_count(pool, forum.id).await.expect("count"), 2);
    channels::delete(pool, forum.id)
        .await
        .expect("delete forum")
        .expect("deleted");
    for sql in [
        "SELECT COUNT(*) FROM forum_channels",
        "SELECT COUNT(*) FROM forum_tags",
        "SELECT COUNT(*) FROM forum_posts",
        "SELECT COUNT(*) FROM forum_post_tags",
    ] {
        assert_eq!(count(pool, sql).await, 0, "{sql}");
    }
}

fn rule(id: u64, trigger: AutomodTrigger) -> AutomodRule {
    AutomodRule {
        id: Snowflake::from_u64(id),
        guild_id: GUILD,
        name: format!("Règle {id}"),
        enabled: true,
        trigger_type: trigger,
        trigger_metadata: AutomodTriggerMetadata {
            keywords: vec!["arnaque".into()],
            ..AutomodTriggerMetadata::default()
        },
        actions: vec![
            AutomodAction::BlockMessage,
            AutomodAction::SendAlert {
                channel_id: GENERAL,
            },
        ],
        exempt_role_ids: vec![RoleId::from_u64(5)],
        exempt_channel_ids: Vec::new(),
        creator_id: Some(ALICE),
        outside_ack: None,
        created_at: NOW,
        updated_at: NOW,
    }
}

#[tokio::test]
async fn automod_rules_and_alerts_round_trip_with_a_per_guild_ceiling() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        automod::insert(pool, &rule(1, AutomodTrigger::Keyword))
            .await
            .expect("insert"),
        automod::InsertOutcome::Created
    );
    let stored = automod::get(pool, GUILD, Snowflake::from_u64(1))
        .await
        .expect("get")
        .expect("rule");
    assert_eq!(stored, rule(1, AutomodTrigger::Keyword));
    let mut disabled = stored.clone();
    disabled.enabled = false;
    disabled.actions = vec![AutomodAction::Timeout { duration_secs: 60 }];
    disabled.updated_at = NOW + 5;
    assert!(automod::update(pool, &disabled, NOW).await.expect("update"));
    assert!(automod::enabled(pool, GUILD)
        .await
        .expect("enabled")
        .is_empty());
    assert_eq!(
        automod::list(pool, GUILD).await.expect("list"),
        vec![disabled.clone()]
    );
    for id in 2..=AUTOMOD_RULES_MAX as u64 {
        assert_eq!(
            automod::insert(pool, &rule(id, AutomodTrigger::Invite))
                .await
                .expect("fill"),
            automod::InsertOutcome::Created
        );
    }
    assert_eq!(
        automod::insert(pool, &rule(999, AutomodTrigger::Link))
            .await
            .expect("ceiling"),
        automod::InsertOutcome::LimitReached
    );
    let alert = AutomodAlert {
        rule_id: Snowflake::from_u64(1),
        rule_name: "Règle 1".into(),
        trigger_type: AutomodTrigger::Keyword,
        channel_id: GENERAL,
        matched: Some("arnaque".into()),
        blocked: true,
        timeout_secs: Some(60),
        deleted: false,
        confidence: None,
        reason: None,
        message_id: None,
        false_positive: false,
    };
    automod::record_alert(pool, MessageId::from_u64(1001), &alert)
        .await
        .expect("alert");
    let alerts = automod::alerts_for(
        pool,
        &[MessageId::from_u64(1000), MessageId::from_u64(1001)],
    )
    .await
    .expect("alerts");
    assert_eq!(alerts.len(), 1);
    assert_eq!(alerts.get(&MessageId::from_u64(1001)), Some(&alert));
    assert_eq!(
        automod::delete(pool, GUILD, Snowflake::from_u64(1))
            .await
            .expect("delete")
            .map(|rule| rule.name),
        Some("Règle 1".into())
    );
    assert!(automod::delete(pool, GUILD, Snowflake::from_u64(1))
        .await
        .expect("again")
        .is_none());
    sqlx::query("DELETE FROM guilds WHERE id = 100")
        .execute(pool)
        .await
        .expect("guild removed");
    assert_eq!(count(pool, "SELECT COUNT(*) FROM automod_rules").await, 0);
}
