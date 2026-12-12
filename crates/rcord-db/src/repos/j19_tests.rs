use super::channels::{self, SlowmodeClaim};
use super::{read_states, roles};
use crate::Db;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::social::{ChannelOverwrite, OverwriteTarget};
use rcord_proto::Permissions;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const HQ: GuildId = GuildId::from_u64(100);
const TEAM: ChannelId = ChannelId::from_u64(105);
const GENERAL: ChannelId = ChannelId::from_u64(110);
const LOBBY: ChannelId = ChannelId::from_u64(111);
const PLANS: ChannelId = ChannelId::from_u64(112);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'HQ', 1);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (100, 100, '@everyone', 12315, 0);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (105, 100, 'Équipe', 'category', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (110, 100, 'general', 'text', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (111, 100, 'vocal', 'voice', 2);
     INSERT INTO channels (id, guild_id, name, kind, parent_id, position)
         VALUES (112, 100, 'plans', 'text', 105, 3);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (1000, 110, 1, 'bonjour');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (1001, 112, 1, 'plan du trimestre');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j19-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0020(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 20)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0020");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0020 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0021 on a 0020 database")
}

fn deny_view(
    channel_id: ChannelId,
    target_id: u64,
    target_kind: OverwriteTarget,
) -> ChannelOverwrite {
    ChannelOverwrite {
        channel_id,
        target_id: rcord_proto::ids::Snowflake::from_u64(target_id),
        target_kind,
        allow: Permissions::empty(),
        deny: Permissions::VIEW_CHANNEL,
    }
}

#[tokio::test]
async fn migration_0021_keeps_channels_and_gives_them_neutral_settings() {
    let directory = scratch("migration");
    let db = migrated_from_0020(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 60);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        60
    );
    assert_eq!(count(pool, "SELECT COUNT(*) FROM messages").await, 2);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channel_slowmode").await,
        0
    );
    let listed = channels::list_guild(pool, HQ).await.expect("channels");
    assert_eq!(listed.len(), 4);
    for channel in &listed {
        assert_eq!(channel.topic, "");
        assert_eq!((channel.slowmode_secs, channel.user_limit), (0, 0));
    }
    let plans = channels::get(pool, PLANS)
        .await
        .expect("query")
        .expect("channel kept");
    assert_eq!(plans.parent_id, Some(TEAM));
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
            .any(|name| name.starts_with("pre-migration-0020-to-0060-")),
        "{copies:?}"
    );

    let described = Channel {
        topic: "Annonces de la semaine".into(),
        slowmode_secs: 21_600,
        ..channels::get(pool, GENERAL)
            .await
            .expect("query")
            .expect("general")
    };
    assert!(channels::update(pool, &described).await.expect("update"));
    assert_eq!(
        channels::get(pool, GENERAL).await.expect("query"),
        Some(described.clone())
    );
    let limited = Channel {
        user_limit: 99,
        ..Channel::new(LOBBY, HQ, "vocal", ChannelType::Voice, None, 2)
    };
    assert!(channels::update(pool, &limited).await.expect("update"));
    for refused in [
        Channel {
            slowmode_secs: 21_601,
            ..described.clone()
        },
        Channel {
            topic: "a".repeat(1_025),
            ..described.clone()
        },
        Channel {
            user_limit: 100,
            ..limited.clone()
        },
    ] {
        assert!(
            channels::update(pool, &refused).await.is_err(),
            "the schema bounds topic, slowmode and user limit"
        );
    }
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn slowmode_marks_are_claimed_once_per_interval_restored_and_purged() {
    let directory = scratch("slowmode");
    let db = migrated_from_0020(&directory).await;
    let pool = &db.pool;
    let first = channels::claim_slowmode(pool, GENERAL, BOB, 10_000, 5_000)
        .await
        .expect("first claim");
    assert_eq!(first, SlowmodeClaim::Granted { previous: None });
    let early = channels::claim_slowmode(pool, GENERAL, BOB, 12_000, 5_000)
        .await
        .expect("early claim");
    assert_eq!(
        early,
        SlowmodeClaim::Wait {
            remaining_ms: 3_000
        }
    );
    let other = channels::claim_slowmode(pool, GENERAL, ALICE, 12_000, 5_000)
        .await
        .expect("another member");
    assert_eq!(other, SlowmodeClaim::Granted { previous: None });
    let elsewhere = channels::claim_slowmode(pool, PLANS, BOB, 12_000, 5_000)
        .await
        .expect("another channel");
    assert_eq!(elsewhere, SlowmodeClaim::Granted { previous: None });
    let later = channels::claim_slowmode(pool, GENERAL, BOB, 15_000, 5_000)
        .await
        .expect("after the interval");
    assert_eq!(
        later,
        SlowmodeClaim::Granted {
            previous: Some(10_000)
        }
    );
    channels::restore_slowmode(pool, GENERAL, BOB, Some(10_000))
        .await
        .expect("restore");
    let retried = channels::claim_slowmode(pool, GENERAL, BOB, 15_000, 5_000)
        .await
        .expect("retry after a restored mark");
    assert_eq!(
        retried,
        SlowmodeClaim::Granted {
            previous: Some(10_000)
        }
    );
    channels::restore_slowmode(pool, PLANS, BOB, None)
        .await
        .expect("forget");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channel_slowmode").await,
        2
    );
    assert_eq!(
        channels::purge_slowmode(pool, 13_000).await.expect("purge"),
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channel_slowmode").await,
        1
    );
    channels::delete(pool, GENERAL)
        .await
        .expect("delete")
        .expect("channel existed");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM channel_slowmode").await,
        0
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn category_overwrites_reach_their_channels_and_a_guild_ack_skips_hidden_ones() {
    let directory = scratch("inheritance");
    let db = migrated_from_0020(&directory).await;
    let pool = &db.pool;
    let can_view = |granted: Option<Permissions>| {
        granted.is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL))
    };
    assert!(can_view(
        roles::channel_permissions(pool, HQ, PLANS, BOB)
            .await
            .expect("permissions")
    ));
    roles::upsert_overwrite(pool, &deny_view(TEAM, HQ.as_u64(), OverwriteTarget::Role))
        .await
        .expect("category overwrite");
    assert!(!can_view(
        roles::channel_permissions(pool, HQ, PLANS, BOB)
            .await
            .expect("permissions")
    ));
    assert!(can_view(
        roles::channel_permissions(pool, HQ, PLANS, ALICE)
            .await
            .expect("owner permissions")
    ));
    assert!(can_view(
        roles::channel_permissions(pool, HQ, GENERAL, BOB)
            .await
            .expect("permissions outside the category")
    ));
    let scoped = roles::scoped_overwrites(pool, PLANS).await.expect("scoped");
    assert_eq!(scoped.len(), 1);
    assert_eq!(scoped[0].channel_id, PLANS);
    assert!(roles::overwrites(pool, PLANS)
        .await
        .expect("own overwrites")
        .is_empty());
    let visible = roles::visible_channel_ids(pool, HQ, BOB)
        .await
        .expect("query")
        .expect("member");
    assert!(visible.contains(&GENERAL) && visible.contains(&LOBBY));
    assert!(!visible.contains(&PLANS) && !visible.contains(&TEAM));
    assert_eq!(
        roles::channel_viewers(pool, HQ, PLANS, &[ALICE, BOB])
            .await
            .expect("viewers"),
        [ALICE]
    );

    let changed = read_states::ack_channels(pool, BOB, &visible)
        .await
        .expect("guild ack");
    assert_eq!(changed, [GENERAL]);
    assert!(read_states::ack_channels(pool, BOB, &visible)
        .await
        .expect("second ack")
        .is_empty());
    assert!(read_states::ack_channels(pool, BOB, &[])
        .await
        .expect("empty ack")
        .is_empty());
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM channel_read_states WHERE user_id = 2 AND channel_id = 112"
        )
        .await,
        0
    );

    let reopened = ChannelOverwrite {
        allow: Permissions::VIEW_CHANNEL,
        deny: Permissions::empty(),
        ..deny_view(PLANS, HQ.as_u64(), OverwriteTarget::Role)
    };
    roles::upsert_overwrite(pool, &reopened)
        .await
        .expect("channel overwrite");
    assert!(can_view(
        roles::channel_permissions(pool, HQ, PLANS, BOB)
            .await
            .expect("permissions")
    ));
    let removed = roles::clear_overwrites(pool, PLANS).await.expect("sync");
    assert_eq!(removed, [reopened]);
    assert!(roles::clear_overwrites(pool, PLANS)
        .await
        .expect("second sync")
        .is_empty());
    assert!(!can_view(
        roles::channel_permissions(pool, HQ, PLANS, BOB)
            .await
            .expect("permissions")
    ));
    db.pool.close().await;
    remove_scratch(&directory).await;
}
