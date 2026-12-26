use super::reactions::{self, AddOutcome, Board, BurstAllowance};
use crate::Db;
use rcord_proto::ids::{GuildId, MessageId, UserId};
use rcord_proto::super_reactions::SUPER_REACTION_WINDOW_SECS;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);
const GUILD: GuildId = GuildId::from_u64(10);
const OTHER_GUILD: GuildId = GuildId::from_u64(11);
const FIRST: MessageId = MessageId::from_u64(30);
const SECOND: MessageId = MessageId::from_u64(31);
const ELSEWHERE: MessageId = MessageId::from_u64(32);
const DIRECT: MessageId = MessageId::from_u64(70);
const NOW: i64 = 1_900_000_000;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0060: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (11, 'Jardin', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (21, 11, 'serre', 'text', 0);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, 'Bonjour');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (31, 20, 2, 'Salut');
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (32, 21, 2, 'Ailleurs');
     INSERT INTO dm_channels (id, is_group) VALUES (60, 0);
     INSERT INTO dm_messages (id, dm_id, author_id, content) VALUES (70, 60, 1, 'coucou');
     INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (30, 2, '🔥');
     INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (30, 1, '🎉');
     INSERT INTO message_reactions (message_id, user_id, emoji) VALUES (30, 3, '🔥');
     INSERT INTO dm_message_reactions (message_id, user_id, emoji) VALUES (70, 2, '👍');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j58b-{name}-{}-{stamp}", std::process::id()));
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
    sqlx::raw_sql(ROWS_AT_0060)
        .execute(&db.pool)
        .await
        .expect("rows");
    db
}

fn allowance(now: i64, instance_limit: u32, guild_limit: Option<u32>) -> BurstAllowance {
    BurstAllowance {
        now,
        instance_limit,
        guild_id: Some(GUILD),
        guild_limit,
    }
}

#[tokio::test]
async fn migration_0061_rebuilds_both_reaction_tables_and_keeps_rows_and_order() {
    let directory = scratch("migration-0061");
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
                .filter(|migration| migration.version <= 60)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0060");
    sqlx::raw_sql(ROWS_AT_0060)
        .execute(&old_pool)
        .await
        .expect("rows at 0060");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0061 on a 0060 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 71);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        71
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM message_reactions WHERE burst = 0"
        )
        .await,
        3
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM dm_message_reactions WHERE burst = 0"
        )
        .await,
        1
    );
    let summaries = reactions::summaries(pool, Board::Channel, &[FIRST], ALICE)
        .await
        .expect("summaries");
    let kept = &summaries[&FIRST];
    assert_eq!(
        kept.iter()
            .map(|entry| entry.emoji.as_str())
            .collect::<Vec<_>>(),
        ["🔥", "🎉"]
    );
    assert_eq!(kept[0].count, 2);
    assert_eq!(kept[0].count_details.normal, 2);
    assert_eq!(kept[0].count_details.burst, 0);
    assert!(kept[1].me);
    assert!(!kept[1].me_burst);
    let (total, users) = reactions::users(pool, Board::Channel, FIRST, ALICE, "🔥", false, 10)
        .await
        .expect("reactors");
    assert_eq!(total, 2);
    assert_eq!(
        users.iter().map(|user| user.id).collect::<Vec<_>>(),
        [BOB, CAROL]
    );
    let direct = reactions::summaries(pool, Board::Dm, &[DIRECT], BOB)
        .await
        .expect("direct summaries");
    assert!(direct[&DIRECT][0].me);
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0060-to-0071-")),
        "{backups:?}"
    );
    for refused in [
        "UPDATE message_reactions SET burst = 2",
        "UPDATE dm_message_reactions SET burst = 2",
        "INSERT INTO guild_super_reactions (guild_id, per_hour) VALUES (10, 501)",
        "INSERT INTO guild_super_reactions (guild_id, per_hour) VALUES (10, -1)",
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
async fn a_normal_and_a_super_reaction_of_one_emoji_coexist_and_count_apart() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            FIRST,
            BOB,
            "🔥",
            Some(allowance(NOW, 20, None))
        )
        .await
        .expect("super"),
        AddOutcome::Added
    );
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            FIRST,
            BOB,
            "🔥",
            Some(allowance(NOW, 20, None))
        )
        .await
        .expect("repeated super"),
        AddOutcome::AlreadyPresent
    );
    assert_eq!(
        reactions::add(pool, Board::Channel, FIRST, BOB, "🔥", None)
            .await
            .expect("normal already there"),
        AddOutcome::AlreadyPresent
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM super_reaction_uses WHERE user_id = 2"
        )
        .await,
        1
    );
    let seen_by_bob = reactions::summaries(pool, Board::Channel, &[FIRST], BOB)
        .await
        .expect("summaries");
    let fire = &seen_by_bob[&FIRST][0];
    assert_eq!(fire.emoji, "🔥");
    assert_eq!(fire.count, 3);
    assert_eq!(fire.count_details.normal, 2);
    assert_eq!(fire.count_details.burst, 1);
    assert!(fire.me);
    assert!(fire.me_burst);
    let seen_by_carol = reactions::summaries(pool, Board::Channel, &[FIRST], CAROL)
        .await
        .expect("summaries");
    assert!(seen_by_carol[&FIRST][0].me);
    assert!(!seen_by_carol[&FIRST][0].me_burst);
    let (burst_total, burst_users) =
        reactions::users(pool, Board::Channel, FIRST, ALICE, "🔥", true, 10)
            .await
            .expect("super reactors");
    assert_eq!(burst_total, 1);
    assert_eq!(burst_users[0].id, BOB);
    let (normal_total, _) = reactions::users(pool, Board::Channel, FIRST, ALICE, "🔥", false, 10)
        .await
        .expect("reactors");
    assert_eq!(normal_total, 2);
    assert_eq!(
        reactions::kinds_held(pool, Board::Channel, FIRST, BOB, "🔥")
            .await
            .expect("held"),
        2
    );
    assert!(
        reactions::remove(pool, Board::Channel, FIRST, BOB, "🔥", true)
            .await
            .expect("remove super")
    );
    assert!(
        !reactions::remove(pool, Board::Channel, FIRST, BOB, "🔥", true)
            .await
            .expect("remove super twice")
    );
    assert_eq!(
        reactions::kinds_held(pool, Board::Channel, FIRST, BOB, "🔥")
            .await
            .expect("held"),
        1
    );
    let after = reactions::summaries(pool, Board::Channel, &[FIRST], BOB)
        .await
        .expect("summaries");
    assert_eq!(after[&FIRST][0].count_details.burst, 0);
    assert!(after[&FIRST][0].me);
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM super_reaction_uses WHERE user_id = 2"
        )
        .await,
        1
    );
    assert_eq!(
        reactions::add(
            pool,
            Board::Dm,
            DIRECT,
            BOB,
            "👍",
            Some(BurstAllowance {
                now: NOW,
                instance_limit: 20,
                guild_id: None,
                guild_limit: None,
            })
        )
        .await
        .expect("direct super"),
        AddOutcome::Added
    );
    let direct = reactions::summaries(pool, Board::Dm, &[DIRECT], BOB)
        .await
        .expect("direct");
    assert_eq!(direct[&DIRECT][0].count_details.burst, 1);
    assert_eq!(direct[&DIRECT][0].count_details.normal, 1);
    sqlx::query("DELETE FROM messages WHERE id = 30")
        .execute(pool)
        .await
        .expect("delete message");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM message_reactions WHERE message_id = 30"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn the_hourly_cap_counts_additions_per_person_and_a_guild_can_lower_it() {
    let db = seeded().await;
    let pool = &db.pool;
    for (step, emoji) in ["😀", "😃"].into_iter().enumerate() {
        assert_eq!(
            reactions::add(
                pool,
                Board::Channel,
                SECOND,
                ALICE,
                emoji,
                Some(allowance(NOW + step as i64, 3, Some(2)))
            )
            .await
            .expect("within the guild cap"),
            AddOutcome::Added
        );
    }
    assert!(
        reactions::remove(pool, Board::Channel, SECOND, ALICE, "😃", true)
            .await
            .expect("removal")
    );
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            SECOND,
            ALICE,
            "😃",
            Some(allowance(NOW + 2, 3, Some(2)))
        )
        .await
        .expect("removing gives nothing back"),
        AddOutcome::LimitReached
    );
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            ELSEWHERE,
            ALICE,
            "😃",
            Some(BurstAllowance {
                now: NOW + 2,
                instance_limit: 3,
                guild_id: Some(OTHER_GUILD),
                guild_limit: None,
            })
        )
        .await
        .expect("another guild keeps the instance cap"),
        AddOutcome::Added
    );
    assert_eq!(
        reactions::add(
            pool,
            Board::Dm,
            DIRECT,
            ALICE,
            "🎉",
            Some(BurstAllowance {
                now: NOW + 3,
                instance_limit: 3,
                guild_id: None,
                guild_limit: None,
            })
        )
        .await
        .expect("the instance cap covers every place"),
        AddOutcome::LimitReached
    );
    let usage = reactions::burst_usage(pool, ALICE, Some(GUILD), NOW + 3)
        .await
        .expect("usage");
    assert_eq!(usage.instance_used, 3);
    assert_eq!(usage.guild_used, 2);
    assert_eq!(usage.instance_oldest, Some(NOW));
    assert_eq!(usage.guild_oldest, Some(NOW));
    let none = reactions::burst_usage(pool, ALICE, None, NOW + 3)
        .await
        .expect("usage without guild");
    assert_eq!(none.guild_used, 0);
    assert_eq!(none.guild_oldest, None);
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            SECOND,
            BOB,
            "😃",
            Some(allowance(NOW + 3, 3, Some(0)))
        )
        .await
        .expect("a guild at zero refuses"),
        AddOutcome::LimitReached
    );
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            SECOND,
            BOB,
            "😃",
            Some(allowance(NOW + 3, 0, None))
        )
        .await
        .expect("an instance at zero refuses"),
        AddOutcome::LimitReached
    );
    let later = NOW + SUPER_REACTION_WINDOW_SECS + 1;
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            SECOND,
            ALICE,
            "😃",
            Some(allowance(later, 3, Some(2)))
        )
        .await
        .expect("the window slides"),
        AddOutcome::Added
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM super_reaction_uses WHERE user_id = 1"
        )
        .await,
        2
    );
    assert_eq!(
        reactions::purge_burst_uses(pool, later + 1)
            .await
            .expect("purge"),
        1
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM super_reaction_uses").await,
        1
    );
    assert_eq!(
        reactions::purge_burst_uses(pool, later + 1)
            .await
            .expect("second purge"),
        0
    );
}

#[tokio::test]
async fn the_distinct_emoji_limit_ignores_a_super_twin_and_guild_caps_round_trip() {
    let db = seeded().await;
    let pool = &db.pool;
    let emojis: Vec<String> = (0..reactions::MAX_DISTINCT_EMOJIS)
        .map(|index| {
            char::from_u32(0x1F600 + index as u32)
                .expect("emoji")
                .to_string()
        })
        .collect();
    for emoji in &emojis {
        assert_eq!(
            reactions::add(pool, Board::Channel, SECOND, CAROL, emoji, None)
                .await
                .expect("distinct"),
            AddOutcome::Added
        );
    }
    assert_eq!(
        reactions::add(pool, Board::Channel, SECOND, CAROL, "🧪", None)
            .await
            .expect("one too many"),
        AddOutcome::TooManyEmojis
    );
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            SECOND,
            CAROL,
            &emojis[0],
            Some(allowance(NOW, 20, None))
        )
        .await
        .expect("a super twin of a present emoji"),
        AddOutcome::Added
    );
    assert_eq!(
        reactions::add(
            pool,
            Board::Channel,
            SECOND,
            CAROL,
            "🧪",
            Some(allowance(NOW, 20, None))
        )
        .await
        .expect("a new emoji as super"),
        AddOutcome::TooManyEmojis
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM super_reaction_uses WHERE user_id = 3"
        )
        .await,
        1
    );
    assert_eq!(
        reactions::guild_burst_limit(pool, GUILD)
            .await
            .expect("unset"),
        None
    );
    assert!(reactions::set_guild_burst_limit(pool, GUILD, Some(5))
        .await
        .expect("set"));
    assert!(!reactions::set_guild_burst_limit(pool, GUILD, Some(5))
        .await
        .expect("same value"));
    assert_eq!(
        reactions::guild_burst_limit(pool, GUILD)
            .await
            .expect("read"),
        Some(5)
    );
    assert!(reactions::set_guild_burst_limit(pool, GUILD, Some(0))
        .await
        .expect("lowered"));
    assert_eq!(
        reactions::guild_burst_limit(pool, GUILD)
            .await
            .expect("read"),
        Some(0)
    );
    assert!(reactions::set_guild_burst_limit(pool, GUILD, None)
        .await
        .expect("cleared"));
    assert!(!reactions::set_guild_burst_limit(pool, GUILD, None)
        .await
        .expect("cleared twice"));
    assert_eq!(
        reactions::guild_burst_limit(pool, GUILD)
            .await
            .expect("read"),
        None
    );
    sqlx::query("INSERT INTO guild_super_reactions (guild_id, per_hour) VALUES (11, 3)")
        .execute(pool)
        .await
        .expect("seed");
    sqlx::query("DELETE FROM guilds WHERE id = 11")
        .execute(pool)
        .await
        .expect("delete guild");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM guild_super_reactions").await,
        0
    );
}
