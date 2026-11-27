use super::close_friends::{self, AddOutcome};
use super::instance::{self, AccountDeletion};
use super::preferences::{self, SettingsUpdate};
use super::{export, friends};
use crate::Db;
use rcord_proto::ids::{SessionId, UserId};
use rcord_proto::preferences::{Theme, UiPreferences};
use rcord_proto::social::CLOSE_FRIENDS_MAX;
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
const NOW: i64 = 1_800_000_000;
const CROWD_FIRST: u64 = 1_000;

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO users (id, username, password_hash) VALUES (4, 'dave', 'hash-d');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 2, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (2, 1, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 3, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (3, 1, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 4, 'pending_out');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (4, 1, 'pending_in');
     INSERT INTO user_ui_preferences
         (user_id, theme, font_scale, ptt_enabled, ptt_key, ptt_release_ms, vad_threshold,
          dm_privacy, friend_request_privacy, updated_at)
         VALUES (1, 'light', 110, 0, 'Backquote', 200, 0.02, 'friends_only', 'none', 1700000000);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j22-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0022(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 22)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0022");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0022 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0023 on a 0022 database")
}

async fn befriend(pool: &SqlitePool, left: UserId, right: UserId) {
    for (from, to) in [(left, right), (right, left)] {
        sqlx::query(
            "INSERT INTO relationships (user_id, target_id, kind) VALUES (?, ?, 'friend')
             ON CONFLICT (user_id, target_id) DO UPDATE SET kind = 'friend'",
        )
        .bind(from.as_u64() as i64)
        .bind(to.as_u64() as i64)
        .execute(pool)
        .await
        .expect("friendship");
    }
}

#[tokio::test]
async fn migration_0023_adds_close_friends_and_keeps_preferences_with_the_exception_on() {
    let directory = scratch("migration");
    let db = migrated_from_0022(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 39);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        39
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
            .any(|name| name.starts_with("pre-migration-0022-to-0039-")),
        "{copies:?}"
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_close_friends").await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT dnd_allow_close_friends FROM user_ui_preferences WHERE user_id = 1"
        )
        .await,
        1
    );
    let kept = preferences::ui(pool, ALICE)
        .await
        .expect("migrated preferences");
    assert_eq!(kept.theme, Theme::Light);
    assert_eq!(kept.font_scale, 110);
    assert!(kept.dnd_allow_close_friends);
    assert_eq!(kept.updated_at, Some(1_700_000_000));
    assert!(
        preferences::ui(pool, BOB)
            .await
            .expect("defaults")
            .dnd_allow_close_friends
    );
    let chosen = UiPreferences {
        dnd_allow_close_friends: false,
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
    .expect("exception switched off");
    let stored = preferences::ui(pool, ALICE).await.expect("stored");
    assert!(!stored.dnd_allow_close_friends);
    assert_eq!(stored.theme, Theme::Light);
    for refused in [
        "UPDATE user_ui_preferences SET dnd_allow_close_friends = 2 WHERE user_id = 1",
        "INSERT INTO user_close_friends (user_id, friend_id, created_at) VALUES (1, 1, 0)",
        "INSERT INTO user_close_friends (user_id, friend_id, created_at) VALUES (1, 999, 0)",
    ] {
        assert!(
            sqlx::query(refused).execute(pool).await.is_err(),
            "{refused}"
        );
    }
    sqlx::query("INSERT INTO user_close_friends (user_id, friend_id, created_at) VALUES (1, 2, 5)")
        .execute(pool)
        .await
        .expect("first row");
    assert!(sqlx::query(
        "INSERT INTO user_close_friends (user_id, friend_id, created_at) VALUES (1, 2, 6)"
    )
    .execute(pool)
    .await
    .is_err());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn close_friends_need_an_accepted_friendship_and_follow_unfriending_and_blocking() {
    let directory = scratch("lifecycle");
    let db = migrated_from_0022(&directory).await;
    let pool = &db.pool;

    assert_eq!(
        close_friends::add(pool, ALICE, BOB, NOW)
            .await
            .expect("add"),
        AddOutcome::Added
    );
    assert_eq!(
        close_friends::add(pool, ALICE, BOB, NOW + 1)
            .await
            .expect("again"),
        AddOutcome::AlreadyClose
    );
    for refused in [DAVE, ALICE, UserId::from_u64(999)] {
        assert_eq!(
            close_friends::add(pool, ALICE, refused, NOW)
                .await
                .expect("refused"),
            AddOutcome::NotFriend
        );
    }
    assert_eq!(
        close_friends::add(pool, ALICE, CAROL, NOW + 2)
            .await
            .expect("carol"),
        AddOutcome::Added
    );
    assert_eq!(
        close_friends::add(pool, BOB, ALICE, NOW + 3)
            .await
            .expect("mutual"),
        AddOutcome::Added
    );
    assert_eq!(
        close_friends::list(pool, ALICE).await.expect("list"),
        [BOB, CAROL]
    );

    let removal = friends::remove(pool, ALICE, BOB)
        .await
        .expect("unfriend")
        .expect("was a friend");
    assert!(removal.mirrored);
    assert_eq!(removal.severed, [ALICE, BOB]);
    assert_eq!(
        close_friends::list(pool, ALICE).await.expect("list"),
        [CAROL]
    );
    assert!(close_friends::list(pool, BOB)
        .await
        .expect("bob")
        .is_empty());
    assert_eq!(
        close_friends::add(pool, ALICE, BOB, NOW)
            .await
            .expect("no longer"),
        AddOutcome::NotFriend
    );

    assert_eq!(
        close_friends::add(pool, CAROL, ALICE, NOW + 4)
            .await
            .expect("carol side"),
        AddOutcome::Added
    );
    let blocking = friends::block(pool, CAROL, ALICE).await.expect("block");
    assert!(blocking.mirrored);
    assert_eq!(blocking.severed, [ALICE, CAROL]);
    assert!(close_friends::list(pool, ALICE)
        .await
        .expect("list")
        .is_empty());
    assert!(close_friends::list(pool, CAROL)
        .await
        .expect("list")
        .is_empty());
    assert!(friends::block(pool, CAROL, ALICE)
        .await
        .expect("block again")
        .severed
        .is_empty());

    befriend(pool, ALICE, DAVE).await;
    assert_eq!(
        close_friends::add(pool, ALICE, DAVE, NOW)
            .await
            .expect("dave"),
        AddOutcome::Added
    );
    assert!(close_friends::remove(pool, ALICE, DAVE)
        .await
        .expect("remove"));
    assert!(!close_friends::remove(pool, ALICE, DAVE)
        .await
        .expect("idempotent"));
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn close_friends_are_capped_exported_and_erased_with_the_account() {
    let directory = scratch("cap");
    let db = migrated_from_0022(&directory).await;
    let pool = &db.pool;
    let crowd: Vec<UserId> = (0..CLOSE_FRIENDS_MAX as u64 + 1)
        .map(|offset| UserId::from_u64(CROWD_FIRST + offset))
        .collect();
    for (index, member) in crowd.iter().enumerate() {
        sqlx::query("INSERT INTO users (id, username, password_hash) VALUES (?, ?, 'hash')")
            .bind(member.as_u64() as i64)
            .bind(format!("crowd{index}"))
            .execute(pool)
            .await
            .expect("crowd member");
        befriend(pool, ALICE, *member).await;
    }
    for (index, member) in crowd.iter().take(CLOSE_FRIENDS_MAX).enumerate() {
        assert_eq!(
            close_friends::add(pool, ALICE, *member, NOW + index as i64)
                .await
                .expect("within the cap"),
            AddOutcome::Added
        );
    }
    assert_eq!(
        close_friends::add(pool, ALICE, crowd[CLOSE_FRIENDS_MAX], NOW)
            .await
            .expect("over the cap"),
        AddOutcome::LimitReached
    );
    assert_eq!(
        close_friends::list(pool, ALICE).await.expect("list").len(),
        CLOSE_FRIENDS_MAX
    );
    assert!(close_friends::remove(pool, ALICE, crowd[0])
        .await
        .expect("room"));
    assert_eq!(
        close_friends::add(pool, ALICE, BOB, NOW + 100)
            .await
            .expect("bob"),
        AddOutcome::Added
    );
    assert_eq!(
        close_friends::add(pool, CAROL, ALICE, NOW + 101)
            .await
            .expect("carol"),
        AddOutcome::Added
    );

    let exported = export::head(pool, ALICE, SessionId::from_u64(1), NOW)
        .await
        .expect("export")
        .expect("account");
    assert_eq!(exported.close_friends.len(), CLOSE_FRIENDS_MAX);
    let last = exported.close_friends.last().expect("bob exported");
    assert_eq!(last.user_id, BOB);
    assert_eq!(last.username, "bob");
    assert_eq!(last.created_at, NOW + 100);
    assert_eq!(
        serde_json::to_value(last).expect("json"),
        serde_json::json!({ "user_id": "2", "username": "bob", "created_at": NOW + 100 })
    );

    let deleted = instance::delete_account(pool, ALICE, "deleted:1", "Utilisateur supprimé", NOW)
        .await
        .expect("deletion");
    let AccountDeletion::Deleted(account) = deleted else {
        panic!("deletion expected");
    };
    assert_eq!(account.close_friend_owners, [CAROL]);
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM user_close_friends").await,
        0
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}
