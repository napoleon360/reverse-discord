use super::link_previews::{self, StoredPreview, StoredThumb};
use super::{dms, instance, messages, reactions, search};
use crate::Db;
use rcord_proto::admin::InstanceSettings;
use rcord_proto::embed::{EmbedKind, EmbedProvider, YOUTUBE_SITE_NAME, YOUTUBE_THEME_COLOR};
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::rest::HistoryWindow;
use rcord_proto::social::SearchSort;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const PAIR: ChannelId = ChannelId::from_u64(10);
const CHANNEL_LINK: MessageId = MessageId::from_u64(1000);
const CHANNEL_PLAIN: MessageId = MessageId::from_u64(1001);
const DIRECT_LINK: MessageId = MessageId::from_u64(2000);
const VIDEO_URL: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
const PAGE_URL: &str = "https://example.org/article";

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO channels (id, guild_id, name, kind) VALUES (110, 100, 'general', 'text');
     INSERT INTO messages (id, channel_id, author_id, content, pinned)
         VALUES (1000, 110, 1, 'regarde lanterne https://www.youtube.com/watch?v=dQw4w9WgXcQ', 1);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (1001, 110, 2, 'lanterne sans lien');
     INSERT INTO dm_channels (id, is_group) VALUES (10, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (10, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (10, 2);
     INSERT INTO dm_messages (id, dm_id, author_id, content, pinned)
         VALUES (2000, 10, 1, 'lanterne https://example.org/article', 1);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j18-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0019(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 19)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0019");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0019 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0020 on a 0019 database")
}

fn video(fetched_at: i64) -> StoredPreview {
    StoredPreview {
        site_name: Some(YOUTUBE_SITE_NAME.into()),
        author_name: Some("Rick Astley".into()),
        title: Some("Never Gonna Give You Up".into()),
        theme_color: Some(YOUTUBE_THEME_COLOR.into()),
        kind: EmbedKind::Video,
        provider: EmbedProvider::Youtube,
        video_id: Some("dQw4w9WgXcQ".into()),
        thumb: Some(StoredThumb {
            name: "0123456789abcdef0123456789abcdef_jpg".into(),
            width: 480,
            height: 360,
        }),
        ..StoredPreview::blank(VIDEO_URL, fetched_at, fetched_at + 86_400)
    }
}

#[tokio::test]
async fn migration_0020_keeps_messages_and_adds_the_embed_tables() {
    let directory = scratch("migration");
    let db = migrated_from_0019(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 32);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM messages").await, 2);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM dm_messages").await, 1);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM link_previews").await, 0);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM messages WHERE embeds_suppressed = 0"
        )
        .await,
        2
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_messages WHERE embeds_suppressed = 0"
        )
        .await,
        1
    );
    let listed = messages::history(pool, GENERAL, HistoryWindow::Latest, 50)
        .await
        .expect("history");
    assert_eq!(listed.len(), 2);
    assert!(listed.iter().all(|message| !message.embeds_suppressed));
    assert!(listed.iter().all(|message| message.embeds.is_empty()));
    assert_eq!(
        instance::settings(pool).await.expect("settings"),
        InstanceSettings::default()
    );
    assert!(InstanceSettings::default().link_previews_enabled);
    for refused in [
        "INSERT INTO link_previews (url_hash, url, fetched_at, expires_at) VALUES ('short', 'https://example.org/', 1, 2)",
        "INSERT INTO link_previews (url_hash, url, embed_kind, fetched_at, expires_at)
             VALUES ('0000000000000000000000000000000000000000000000000000000000000001', 'https://example.org/', 'rich', 1, 2)",
        "INSERT INTO link_previews (url_hash, url, provider, fetched_at, expires_at)
             VALUES ('0000000000000000000000000000000000000000000000000000000000000002', 'https://example.org/', 'vimeo', 1, 2)",
        "INSERT INTO link_previews (url_hash, url, video_id, fetched_at, expires_at)
             VALUES ('0000000000000000000000000000000000000000000000000000000000000003', 'https://example.org/', 'short', 1, 2)",
        "INSERT INTO link_previews (url_hash, url, thumb_stored_name, fetched_at, expires_at)
             VALUES ('0000000000000000000000000000000000000000000000000000000000000004', 'https://example.org/', 'abcd', 1, 2)",
        "INSERT INTO link_previews (url_hash, url, thumb_width, thumb_height, fetched_at, expires_at)
             VALUES ('0000000000000000000000000000000000000000000000000000000000000005', 'https://example.org/', 10, 10, 1, 2)",
    ] {
        assert!(
            sqlx::query(refused).execute(pool).await.is_err(),
            "{refused}"
        );
    }
    assert_eq!(count(pool, "SELECT COUNT(*) FROM link_previews").await, 0);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn previews_are_cached_refreshed_and_expired_with_their_thumbnails() {
    let directory = scratch("cache");
    let db = migrated_from_0019(&directory).await;
    let pool = &db.pool;
    let first = video(1_000);
    assert_eq!(
        link_previews::upsert(pool, &first).await.expect("insert"),
        link_previews::Replaced::default()
    );
    let stored = link_previews::get(pool, &first.url_hash)
        .await
        .expect("lookup")
        .expect("stored preview");
    assert_eq!(stored, first);
    assert!(stored.is_fresh(1_000 + 86_399));
    assert!(!stored.is_fresh(1_000 + 86_400));
    assert!(!stored.is_blank());

    let page = StoredPreview {
        site_name: Some("Example".into()),
        title: Some("Un article".into()),
        description: Some("Résumé de l'article".into()),
        theme_color: Some("#1a2b3c".into()),
        ..StoredPreview::blank(PAGE_URL, 2_000, 2_000 + 86_400)
    };
    link_previews::upsert(pool, &page).await.expect("page");
    let failed = StoredPreview::blank("https://example.org/absent", 2_500, 2_500 + 600);
    link_previews::upsert(pool, &failed).await.expect("blank");
    let found = link_previews::by_hashes(
        pool,
        &[
            first.url_hash.clone(),
            page.url_hash.clone(),
            failed.url_hash.clone(),
            link_previews::url_hash("https://example.org/unknown"),
        ],
    )
    .await
    .expect("batch lookup");
    assert_eq!(found.len(), 3);
    assert_eq!(found[&page.url_hash].title.as_deref(), Some("Un article"));
    assert_eq!(found[&page.url_hash].thumb, None);
    assert!(found[&failed.url_hash].is_blank());
    assert!(link_previews::by_hashes(pool, &[])
        .await
        .expect("empty lookup")
        .is_empty());

    let refreshed = StoredPreview {
        title: Some("Never Gonna Give You Up (Remastered)".into()),
        thumb: Some(StoredThumb {
            name: "0123456789abcdef0123456789abcdef".into(),
            width: 800,
            height: 450,
        }),
        ..video(3_000)
    };
    let replaced = link_previews::upsert(pool, &refreshed)
        .await
        .expect("refresh");
    assert_eq!(
        replaced.stale_thumb.as_deref(),
        Some("0123456789abcdef0123456789abcdef_jpg")
    );
    assert_eq!(
        link_previews::upsert(pool, &refreshed)
            .await
            .expect("same thumbnail"),
        link_previews::Replaced::default()
    );
    assert_eq!(
        link_previews::get(pool, &first.url_hash)
            .await
            .expect("lookup")
            .expect("refreshed preview"),
        refreshed
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM link_previews").await, 3);
    assert_eq!(
        link_previews::thumb_names(pool).await.expect("names"),
        std::collections::HashSet::from(["0123456789abcdef0123456789abcdef".to_string()])
    );

    let none = link_previews::take_fetched_before(pool, 2_000)
        .await
        .expect("nothing old enough");
    assert_eq!(none, link_previews::Expired::default());
    let expired = link_previews::take_fetched_before(pool, 2_600)
        .await
        .expect("old pages");
    assert_eq!(expired.removed, 2);
    assert!(expired.thumbs.is_empty());
    let last = link_previews::take_fetched_before(pool, 3_001)
        .await
        .expect("old video");
    assert_eq!(last.removed, 1);
    assert_eq!(last.thumbs, ["0123456789abcdef0123456789abcdef"]);
    assert_eq!(count(pool, "SELECT COUNT(*) FROM link_previews").await, 0);
    assert!(link_previews::thumb_names(pool)
        .await
        .expect("names")
        .is_empty());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn suppressed_embeds_follow_messages_through_every_listing() {
    let directory = scratch("suppressed");
    let db = migrated_from_0019(&directory).await;
    let pool = &db.pool;
    messages::set_embeds_suppressed(pool, CHANNEL_LINK, true)
        .await
        .expect("suppress in a channel");
    dms::set_message_embeds_suppressed(pool, DIRECT_LINK, true)
        .await
        .expect("suppress in a conversation");

    let one = messages::get(pool, CHANNEL_LINK)
        .await
        .expect("lookup")
        .expect("message");
    assert!(one.embeds_suppressed);
    assert!(!one.edited, "hiding previews is not an edit");
    let other = messages::get(pool, CHANNEL_PLAIN)
        .await
        .expect("lookup")
        .expect("message");
    assert!(!other.embeds_suppressed);
    let listed = messages::history(pool, GENERAL, HistoryWindow::Latest, 50)
        .await
        .expect("history");
    assert_eq!(
        listed
            .iter()
            .map(|message| message.embeds_suppressed)
            .collect::<Vec<_>>(),
        [true, false]
    );
    let batch = messages::by_ids(pool, &[CHANNEL_LINK, CHANNEL_PLAIN])
        .await
        .expect("by ids");
    assert_eq!(
        batch
            .iter()
            .filter(|message| message.embeds_suppressed)
            .count(),
        1
    );
    let pinned = reactions::list_pinned(pool, GENERAL).await.expect("pins");
    assert_eq!(pinned.len(), 1);
    assert!(pinned[0].embeds_suppressed);
    let terms = search::match_expression("lanterne").expect("terms");
    for sort in [SearchSort::Relevance, SearchSort::Date] {
        let page = search::messages(pool, &terms, &[GENERAL], sort, 25, 0)
            .await
            .expect("channel search");
        assert_eq!(page.total, 2);
        let hit = page
            .hits
            .iter()
            .find(|(message, _)| message.id == CHANNEL_LINK)
            .expect("hit");
        assert!(hit.0.embeds_suppressed);
        let private = search::dm_messages(pool, &terms, ALICE, &[PAIR], sort, 25, 0)
            .await
            .expect("direct search");
        assert_eq!(private.total, 1);
        assert!(private.hits[0].0.embeds_suppressed);
    }

    let direct = dms::get_message(pool, DIRECT_LINK)
        .await
        .expect("lookup")
        .expect("direct message");
    assert!(direct.embeds_suppressed);
    assert!(!direct.edited);
    let conversation = dms::history(pool, PAIR, HistoryWindow::Latest, 50)
        .await
        .expect("direct history");
    assert!(conversation[0].embeds_suppressed);
    let direct_pins = dms::list_pinned(pool, PAIR).await.expect("direct pins");
    assert!(direct_pins[0].embeds_suppressed);

    messages::set_embeds_suppressed(pool, CHANNEL_LINK, false)
        .await
        .expect("restore in a channel");
    dms::set_message_embeds_suppressed(pool, DIRECT_LINK, false)
        .await
        .expect("restore in a conversation");
    assert!(
        !messages::get(pool, CHANNEL_LINK)
            .await
            .expect("lookup")
            .expect("message")
            .embeds_suppressed
    );
    assert!(
        !dms::get_message(pool, DIRECT_LINK)
            .await
            .expect("lookup")
            .expect("direct message")
            .embeds_suppressed
    );

    let disabled = InstanceSettings {
        link_previews_enabled: false,
        ..InstanceSettings::default()
    };
    instance::save_settings(pool, &disabled)
        .await
        .expect("disable previews");
    assert_eq!(instance::settings(pool).await.expect("settings"), disabled);
    instance::save_settings(pool, &InstanceSettings::default())
        .await
        .expect("enable previews");
    assert!(
        instance::settings(pool)
            .await
            .expect("settings")
            .link_previews_enabled
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}
