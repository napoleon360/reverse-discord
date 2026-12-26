use super::preferences::{self, SettingsUpdate};
use super::reactions::{self, AddOutcome, Board, BurstAllowance};
use crate::Db;
use rcord_proto::ids::{GuildId, MessageId, UserId};
use rcord_proto::preferences::{StreamerMode, UiPreferencesPatch};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const GUILD: GuildId = GuildId::from_u64(10);
const FIRST: MessageId = MessageId::from_u64(30);
const NOW: i64 = 1_900_000_000;
const CHECK: &str = "✅";

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0064: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO guilds (id, name, owner_id) VALUES (10, 'Atelier', 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (20, 10, 'general', 'text', 0);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (30, 20, 1, 'Réagissez');
     INSERT INTO user_ui_preferences (user_id, theme, updated_at) VALUES (1, 'light', 1000);";

const STREAMING: StreamerMode = StreamerMode {
    enabled: true,
    hide_invites: true,
    hide_personal: true,
    mute_notifications: false,
    mute_sounds: true,
};

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-j58fixa-{name}-{}-{stamp}",
        std::process::id()
    ));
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
    sqlx::raw_sql(ROWS_AT_0064)
        .execute(&db.pool)
        .await
        .expect("rows");
    db
}

fn allowance() -> BurstAllowance {
    BurstAllowance {
        now: NOW,
        instance_limit: 20,
        guild_id: Some(GUILD),
        guild_limit: None,
    }
}

#[tokio::test]
async fn migration_0065_adds_a_null_streamer_mode_and_keeps_preferences() {
    let directory = scratch("migration-0065");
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
                .filter(|migration| migration.version <= 64)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0064");
    sqlx::raw_sql(ROWS_AT_0064)
        .execute(&old_pool)
        .await
        .expect("rows at 0064");
    old_pool.close().await;
    let db = Db::connect(&url_of(&database))
        .await
        .expect("migration 0065 on a 0064 database");
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 71);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        71
    );
    let accounts = count(pool, "SELECT COUNT(*) FROM users").await;
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM user_ui_preferences WHERE streamer_mode IS NULL"
        )
        .await,
        accounts
    );
    let kept = preferences::settings(pool, ALICE).await.expect("settings");
    assert_eq!(kept.ui.theme.as_str(), "light");
    assert_eq!(kept.ui.streamer_mode, None);
    for refused in ["'oui'", "'[1]'", "'{'"] {
        let outcome = sqlx::query(&format!(
            "UPDATE user_ui_preferences SET streamer_mode = {refused} WHERE user_id = 1"
        ))
        .execute(pool)
        .await;
        assert!(outcome.is_err(), "{refused}");
    }
    drop(db);
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn the_streamer_mode_is_stored_whole_and_read_back_for_push() {
    let db = seeded().await;
    let pool = &db.pool;
    let current = preferences::settings(pool, BOB).await.expect("defaults");
    assert_eq!(current.ui.streamer_mode, None);
    let patch = UiPreferencesPatch {
        streamer_mode: Some(STREAMING),
        ..UiPreferencesPatch::default()
    };
    let ui = patch.apply_to(&current.ui);
    preferences::update(
        pool,
        BOB,
        SettingsUpdate {
            ui: Some(&ui),
            reset: &[],
            notifications: &[],
            now: NOW,
        },
    )
    .await
    .expect("saved");
    let saved = preferences::settings(pool, BOB)
        .await
        .expect("saved settings");
    assert_eq!(saved.ui.streamer_mode, Some(STREAMING));
    let theme_only = UiPreferencesPatch {
        missed_digest: Some(false),
        ..UiPreferencesPatch::default()
    }
    .apply_to(&saved.ui);
    preferences::update(
        pool,
        BOB,
        SettingsUpdate {
            ui: Some(&theme_only),
            reset: &[],
            notifications: &[],
            now: NOW + 1,
        },
    )
    .await
    .expect("saved again");
    let again = preferences::settings(pool, BOB).await.expect("settings");
    assert_eq!(again.ui.streamer_mode, Some(STREAMING));
    assert!(!again.ui.missed_digest);
    sqlx::query(
        "UPDATE user_ui_preferences SET streamer_mode = '{\"enabled\":true}' WHERE user_id = 2",
    )
    .execute(pool)
    .await
    .expect("an incomplete object passes the CHECK");
    let incomplete = preferences::settings(pool, BOB).await.expect("settings");
    assert_eq!(incomplete.ui.streamer_mode, None);
}

#[tokio::test]
async fn each_reaction_change_counts_the_kinds_left_inside_its_own_write() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        reactions::add_counted(pool, Board::Channel, FIRST, BOB, CHECK, None)
            .await
            .expect("normal"),
        (AddOutcome::Added, 1)
    );
    assert_eq!(
        reactions::add_counted(pool, Board::Channel, FIRST, BOB, CHECK, None)
            .await
            .expect("normal twice"),
        (AddOutcome::AlreadyPresent, 0)
    );
    assert_eq!(
        reactions::add_counted(pool, Board::Channel, FIRST, BOB, CHECK, Some(allowance()))
            .await
            .expect("super"),
        (AddOutcome::Added, 2)
    );
    assert_eq!(
        reactions::remove_counted(pool, Board::Channel, FIRST, BOB, CHECK, true)
            .await
            .expect("remove super"),
        Some(1)
    );
    assert_eq!(
        reactions::remove_counted(pool, Board::Channel, FIRST, BOB, CHECK, true)
            .await
            .expect("remove super twice"),
        None
    );
    assert_eq!(
        reactions::remove_counted(pool, Board::Channel, FIRST, BOB, CHECK, false)
            .await
            .expect("remove normal"),
        Some(0)
    );
}

#[tokio::test]
async fn simultaneous_kinds_of_one_emoji_learn_distinct_counts() {
    let directory = scratch("race");
    let db = Db::connect(&url_of(&directory.join("rcord.db")))
        .await
        .expect("file database");
    let pool = &db.pool;
    sqlx::raw_sql(ROWS_AT_0064)
        .execute(pool)
        .await
        .expect("rows");
    for round in 0..20 {
        let (normal, burst) = tokio::join!(
            reactions::add_counted(pool, Board::Channel, FIRST, BOB, CHECK, None),
            reactions::add_counted(pool, Board::Channel, FIRST, BOB, CHECK, Some(allowance())),
        );
        let mut added = [normal.expect("normal"), burst.expect("super")];
        added.sort_by_key(|(_, held)| *held);
        assert_eq!(
            added,
            [(AddOutcome::Added, 1), (AddOutcome::Added, 2)],
            "round {round}: exactly one of the two additions is the first kind"
        );
        let (normal, burst) = tokio::join!(
            reactions::remove_counted(pool, Board::Channel, FIRST, BOB, CHECK, false),
            reactions::remove_counted(pool, Board::Channel, FIRST, BOB, CHECK, true),
        );
        let mut left = [normal.expect("normal"), burst.expect("super")];
        left.sort();
        assert_eq!(
            left,
            [Some(0), Some(1)],
            "round {round}: exactly one of the two removals is the last kind"
        );
        sqlx::query("DELETE FROM super_reaction_uses")
            .execute(pool)
            .await
            .expect("super quota");
    }
    assert_eq!(
        reactions::kinds_held(pool, Board::Channel, FIRST, ALICE, CHECK)
            .await
            .expect("held"),
        0
    );
    drop(db);
    remove_scratch(&directory).await;
}
