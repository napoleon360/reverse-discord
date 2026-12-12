use super::full_profile::{self, DetailsChanges};
use super::profiles::{self, ProfileChanges};
use super::users;
use crate::Db;
use rcord_proto::full_profile::ProfileTheme;
use rcord_proto::ids::{GuildId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0054: &str =
    "INSERT INTO users (id, username, password_hash, avatar_decoration, theme_primary, theme_accent) VALUES (1, 'alice', 'hash-a', 'neon', 5793266, 15418782);
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO users (id, username, password_hash) VALUES (4, 'dave', 'hash-d');
     INSERT INTO guilds (id, name, owner_id) VALUES (30, 'Soirée', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (31, 'Discret', 2);
     INSERT INTO guilds (id, name, owner_id) VALUES (32, 'Atelier', 3);
     INSERT INTO guild_members (guild_id, user_id) VALUES (30, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (30, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (31, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (31, 3);
     INSERT INTO guild_members (guild_id, user_id) VALUES (32, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (32, 3);
     INSERT INTO relationships (user_id, target_id, kind) VALUES (1, 3, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (3, 1, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (2, 3, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (3, 2, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (2, 4, 'friend');
     INSERT INTO relationships (user_id, target_id, kind) VALUES (4, 2, 'friend');";

const SOIREE: GuildId = GuildId::from_u64(30);
const DISCRET: GuildId = GuildId::from_u64(31);
const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const CAROL: UserId = UserId::from_u64(3);

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j55b-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0054(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 54)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0054");
    sqlx::raw_sql(ROWS_AT_0054)
        .execute(&old_pool)
        .await
        .expect("rows at 0054");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0055 on a 0054 database")
}

async fn refused(pool: &SqlitePool, sql: &str) -> bool {
    sqlx::query(sql).execute(pool).await.is_err()
}

#[tokio::test]
async fn migration_0055_keeps_profiles_and_bounds_the_new_cosmetics() {
    let directory = scratch("migration");
    let db = migrated_from_0054(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 59);
    let alice = users::cosmetics_of(pool, ALICE).await.expect("alice");
    assert_eq!(alice.avatar_decoration.as_deref(), Some("neon"));
    assert_eq!(
        alice.theme,
        Some(ProfileTheme {
            primary: 5_793_266,
            accent: 15_418_782
        })
    );
    assert_eq!(alice.profile_effect, None);
    assert_eq!(alice.nameplate, None);
    assert!(refused(pool, "UPDATE users SET nameplate = '' WHERE id = 2").await);
    assert!(
        refused(
            pool,
            &format!(
                "UPDATE users SET profile_effect = '{}' WHERE id = 2",
                "x".repeat(33)
            )
        )
        .await
    );
    assert!(
        refused(
            pool,
            "UPDATE guild_members SET theme_primary = 16777216 WHERE guild_id = 30 AND user_id = 2"
        )
        .await
    );
    assert!(
        refused(
            pool,
            "UPDATE guild_members SET theme_accent = -1 WHERE guild_id = 30 AND user_id = 2"
        )
        .await
    );
    assert!(
        refused(
            pool,
            "UPDATE guild_members SET avatar_decoration = '' WHERE guild_id = 30 AND user_id = 2"
        )
        .await
    );
    let backups = directory.join(crate::pool::BACKUP_DIR);
    let copies = std::fs::read_dir(&backups)
        .expect("backups directory")
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("pre-migration-0054-to-0059-")
        })
        .count();
    assert_eq!(copies, 1);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn cosmetics_are_read_back_only_from_the_catalogues() {
    let directory = scratch("cosmetics");
    let db = migrated_from_0054(&directory).await;
    let pool = &db.pool;
    assert!(full_profile::update(
        pool,
        BOB,
        DetailsChanges {
            profile_effect: Some(Some("starfall")),
            nameplate: Some(Some("lagoon")),
            ..DetailsChanges::default()
        },
    )
    .await
    .expect("dress bob"));
    sqlx::query("UPDATE users SET nameplate = 'https://evil.test/p.png' WHERE id = 1")
        .execute(pool)
        .await
        .expect("legacy value");
    let guild = users::cosmetics_in_guild(pool, SOIREE)
        .await
        .expect("guild cosmetics");
    assert_eq!(guild.len(), 2);
    let bob = guild.get(&BOB).expect("bob");
    assert_eq!(bob.profile_effect.as_deref(), Some("starfall"));
    assert_eq!(bob.nameplate.as_deref(), Some("lagoon"));
    assert_eq!(
        guild.get(&ALICE).and_then(|found| found.nameplate.clone()),
        None
    );
    assert!(!guild.contains_key(&CAROL));
    let members = vec![
        users::find_by_id(pool, ALICE)
            .await
            .expect("a")
            .expect("alice"),
        users::find_by_id(pool, BOB).await.expect("b").expect("bob"),
    ];
    let dressed = users::members_with_cosmetics(pool, SOIREE, members)
        .await
        .expect("dressed");
    assert!(dressed.iter().all(|member| member.cosmetics.is_some()));
    let mut tx = pool.begin().await.expect("transaction");
    full_profile::erase(&mut tx, BOB).await.expect("erase");
    tx.commit().await.expect("commit");
    let erased = users::cosmetics_of(pool, BOB).await.expect("erased");
    assert_eq!(erased.profile_effect, None);
    assert_eq!(erased.nameplate, None);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn server_profiles_override_the_theme_decoration_and_effect() {
    let directory = scratch("server");
    let db = migrated_from_0054(&directory).await;
    let pool = &db.pool;
    let updated = profiles::update(
        pool,
        DISCRET,
        CAROL,
        ProfileChanges {
            theme: Some(Some(ProfileTheme {
                primary: 0x10_20_30,
                accent: 0xF0_E0_D0,
            })),
            avatar_decoration: Some(Some("crest")),
            profile_effect: Some(Some("golden_mist")),
            nameplate: Some(Some("forest")),
            ..ProfileChanges::default()
        },
    )
    .await
    .expect("update")
    .expect("member");
    assert_eq!(updated.avatar_decoration.as_deref(), Some("crest"));
    assert_eq!(updated.profile_effect.as_deref(), Some("golden_mist"));
    assert_eq!(updated.nameplate.as_deref(), Some("forest"));
    assert_eq!(
        updated.theme,
        Some(ProfileTheme {
            primary: 0x10_20_30,
            accent: 0xF0_E0_D0
        })
    );
    let listed = profiles::list(pool, DISCRET).await.expect("list");
    assert_eq!(listed.len(), 1);
    assert!(profiles::list(pool, SOIREE)
        .await
        .expect("empty")
        .is_empty());
    let cleared = profiles::update(
        pool,
        DISCRET,
        CAROL,
        ProfileChanges {
            theme: Some(None),
            avatar_decoration: Some(None),
            profile_effect: Some(None),
            nameplate: Some(None),
            ..ProfileChanges::default()
        },
    )
    .await
    .expect("clear")
    .expect("member");
    assert_eq!(cleared.theme, None);
    assert_eq!(cleared.avatar_decoration, None);
    assert!(profiles::list(pool, DISCRET)
        .await
        .expect("list")
        .is_empty());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn mutuals_never_name_a_server_or_friend_the_viewer_lacks() {
    let directory = scratch("mutuals");
    let db = migrated_from_0054(&directory).await;
    let pool = &db.pool;
    let shared = users::mutual_guilds(pool, ALICE, CAROL)
        .await
        .expect("alice and carol");
    let names: Vec<&str> = shared.iter().map(|guild| guild.name.as_str()).collect();
    assert_eq!(names, ["Atelier"]);
    let from_bob = users::mutual_guilds(pool, BOB, CAROL).await.expect("bob");
    assert_eq!(
        from_bob
            .iter()
            .map(|guild| guild.name.as_str())
            .collect::<Vec<_>>(),
        ["Discret"]
    );
    let friends = users::mutual_friends(pool, ALICE, BOB)
        .await
        .expect("friends");
    assert_eq!(
        friends
            .iter()
            .map(|user| user.username.as_str())
            .collect::<Vec<_>>(),
        ["carol"]
    );
    assert!(users::mutual_friends(pool, ALICE, CAROL)
        .await
        .expect("none")
        .is_empty());
    db.pool.close().await;
    remove_scratch(&directory).await;
}
