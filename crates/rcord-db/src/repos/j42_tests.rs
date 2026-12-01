use super::discovery;
use crate::Db;
use rcord_proto::discovery::{
    AppDiscoverCategory, ApplicationDiscovery, DiscoverCategory, GuildDiscovery,
};
use rcord_proto::ids::{ApplicationId, GuildId, UserId};
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOB: UserId = UserId::from_u64(2);
const QUIZ_BOT: UserId = UserId::from_u64(11);
const GUARD_BOT: UserId = UserId::from_u64(12);
const ARENA: GuildId = GuildId::from_u64(100);
const CAMPUS: GuildId = GuildId::from_u64(101);
const QUIZ: ApplicationId = ApplicationId::from_u64(300);
const GUARD: ApplicationId = ApplicationId::from_u64(301);
const ORPHAN: ApplicationId = ApplicationId::from_u64(302);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const LEGACY_HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO guilds (id, name, owner_id, is_discoverable, discover_category, discover_description)
         VALUES (100, 'Concerts', 1, 1, 'music', 'Des concerts chaque vendredi');
     INSERT INTO guilds (id, name, owner_id) VALUES (101, 'Privé', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (101, 1);";

const SEED: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash) VALUES (2, 'bob', 'hash-b');
     INSERT INTO users (id, username, password_hash) VALUES (3, 'carol', 'hash-c');
     INSERT INTO users (id, username, password_hash, is_bot, avatar_path) VALUES (11, 'quiz~bot', '', 1, '/api/v1/avatars/quiz.png');
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (12, 'garde~bot', '', 1);
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (13, 'orphelin~bot', '', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Arène', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (101, 'Campus', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (101, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (101, 2);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 12);
     INSERT INTO guild_members (guild_id, user_id) VALUES (101, 12);
     INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, created_at)
         VALUES (300, 1, 'Quiz Party', 'Des quiz 100% musique', 11, 'hash-quiz', 10);
     INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, created_at)
         VALUES (301, 2, 'Garde', 'Modère les salons', 12, 'hash-guard', 11);
     INSERT INTO applications (id, owner_id, name, description, bot_user_id, bot_token_hash, created_at)
         VALUES (302, 3, 'Orphelin', 'Une application oubliée', 13, 'hash-orphan', 12);
     INSERT INTO application_commands (id, application_id, name, description) VALUES (400, 300, 'quiz', 'Lance un quiz');
     INSERT INTO application_commands (id, application_id, name, description) VALUES (401, 300, 'score', 'Affiche les scores');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j42-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0040(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 40)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0040");
    sqlx::raw_sql(LEGACY_HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0040 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0041 on a 0040 database")
}

async fn seeded() -> Db {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    sqlx::raw_sql(SEED).execute(&db.pool).await.expect("seed");
    db
}

fn listing(category: AppDiscoverCategory, tags: &[&str]) -> ApplicationDiscovery {
    ApplicationDiscovery {
        is_discoverable: true,
        category: Some(category),
        tags: tags.iter().map(|tag| (*tag).to_string()).collect(),
        verified: false,
    }
}

#[tokio::test]
async fn migration_0041_moves_the_discover_category_to_the_new_column() {
    let directory = scratch("migration");
    let db = migrated_from_0040(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 45);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        45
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
            .any(|name| name.starts_with("pre-migration-0040-to-0045-")),
        "{copies:?}"
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM guilds WHERE discover_category IS NOT NULL"
        )
        .await,
        0
    );
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM guilds WHERE id = 100 AND discover_topic = 'music' AND discover_verified = 0"
        )
        .await,
        1
    );
    let settings = discovery::settings(pool, ARENA)
        .await
        .expect("settings")
        .expect("guild");
    assert_eq!(
        settings,
        GuildDiscovery {
            is_discoverable: true,
            category: Some(DiscoverCategory::Music),
            description: "Des concerts chaque vendredi".into(),
            verified: false,
        }
    );
    let listed = discovery::listed(pool, ALICE, Some(DiscoverCategory::Music), None, 48)
        .await
        .expect("music");
    assert_eq!(
        listed.iter().map(|guild| guild.id).collect::<Vec<_>>(),
        vec![ARENA]
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM application_discovery").await,
        0
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn student_hubs_are_listed_and_verified_servers_come_first() {
    let db = seeded().await;
    let pool = &db.pool;
    for (guild, category, description) in [
        (ARENA, DiscoverCategory::Gaming, "Tournois"),
        (
            CAMPUS,
            DiscoverCategory::StudentHubs,
            "Le pôle des étudiants",
        ),
    ] {
        discovery::save(
            pool,
            guild,
            &GuildDiscovery {
                is_discoverable: true,
                category: Some(category),
                description: description.into(),
                verified: true,
            },
        )
        .await
        .expect("listed");
    }
    assert!(
        !discovery::settings(pool, CAMPUS)
            .await
            .expect("settings")
            .expect("campus")
            .verified,
        "saving the owner settings never verifies a server"
    );
    let all = discovery::listed(pool, BOB, None, None, 48)
        .await
        .expect("all");
    assert_eq!(
        all.iter().map(|guild| guild.id).collect::<Vec<_>>(),
        vec![CAMPUS, ARENA]
    );
    assert!(all[0].joined);
    assert!(discovery::set_guild_verified(pool, ARENA, true)
        .await
        .expect("verified"));
    assert!(
        !discovery::set_guild_verified(pool, GuildId::from_u64(999), true)
            .await
            .expect("unknown")
    );
    let ranked = discovery::listed(pool, BOB, None, None, 48)
        .await
        .expect("ranked");
    assert_eq!(ranked[0].id, ARENA);
    assert!(ranked[0].verified);
    let hubs = discovery::listed(pool, BOB, Some(DiscoverCategory::StudentHubs), None, 48)
        .await
        .expect("hubs");
    assert_eq!(
        hubs.iter().map(|guild| guild.id).collect::<Vec<_>>(),
        vec![CAMPUS]
    );
    assert!(
        sqlx::query("UPDATE guilds SET discover_topic = 'casino' WHERE id = 100")
            .execute(pool)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn applications_are_listed_only_when_opted_in_with_a_category_and_a_live_owner() {
    let db = seeded().await;
    let pool = &db.pool;
    assert_eq!(
        discovery::application_settings(pool, QUIZ)
            .await
            .expect("default"),
        ApplicationDiscovery::default()
    );
    assert!(discovery::listed_applications(pool, None, None, 48)
        .await
        .expect("empty")
        .is_empty());
    discovery::save_application(
        pool,
        QUIZ,
        &listing(AppDiscoverCategory::Games, &["Quiz", "Classements"]),
        20,
    )
    .await
    .expect("quiz");
    discovery::save_application(
        pool,
        GUARD,
        &listing(AppDiscoverCategory::ModerationTools, &["Anti-spam"]),
        21,
    )
    .await
    .expect("guard");
    discovery::save_application(
        pool,
        ORPHAN,
        &ApplicationDiscovery {
            is_discoverable: true,
            category: None,
            tags: Vec::new(),
            verified: false,
        },
        22,
    )
    .await
    .expect("orphan");
    let all = discovery::listed_applications(pool, None, None, 48)
        .await
        .expect("all");
    assert_eq!(
        all.iter().map(|app| app.id).collect::<Vec<_>>(),
        vec![GUARD, QUIZ],
        "an application without a category stays hidden; guilds rank the rest"
    );
    assert_eq!(all[0].guild_count, 2);
    assert_eq!(all[1].command_count, 2);
    assert_eq!(all[1].icon_url.as_deref(), Some("/api/v1/avatars/quiz.png"));
    assert_eq!(all[1].tags, vec!["Quiz", "Classements"]);
    assert_eq!(all[1].bot_id, QUIZ_BOT);
    let games = discovery::listed_applications(pool, Some(AppDiscoverCategory::Games), None, 48)
        .await
        .expect("games");
    assert_eq!(
        games.iter().map(|app| app.id).collect::<Vec<_>>(),
        vec![QUIZ]
    );
    for (search, expected) in [
        ("classements", vec![QUIZ]),
        ("100%", vec![QUIZ]),
        ("_", Vec::new()),
        ("modère", vec![GUARD]),
    ] {
        let found = discovery::listed_applications(pool, None, Some(search), 48)
            .await
            .expect(search);
        assert_eq!(
            found.iter().map(|app| app.id).collect::<Vec<_>>(),
            expected,
            "{search}"
        );
    }
    assert!(discovery::set_application_verified(pool, QUIZ, true, 30)
        .await
        .expect("verified"));
    assert!(
        !discovery::set_application_verified(pool, ApplicationId::from_u64(999), true, 30)
            .await
            .expect("unknown")
    );
    let settings = discovery::application_settings(pool, QUIZ)
        .await
        .expect("quiz settings");
    assert!(settings.verified);
    assert_eq!(settings.tags, vec!["Quiz", "Classements"]);
    discovery::save_application(
        pool,
        QUIZ,
        &listing(AppDiscoverCategory::Games, &["Quiz"]),
        31,
    )
    .await
    .expect("saved again");
    assert!(
        discovery::application_settings(pool, QUIZ)
            .await
            .expect("kept")
            .verified,
        "saving the owner settings keeps the verification"
    );
    let ranked = discovery::listed_applications(pool, None, None, 48)
        .await
        .expect("ranked");
    assert_eq!(ranked[0].id, QUIZ);
    assert!(ranked[0].verified);
    sqlx::query("UPDATE users SET deleted_at = 50 WHERE id = 2")
        .execute(pool)
        .await
        .expect("owner deleted");
    assert_eq!(
        discovery::listed_applications(pool, None, None, 48)
            .await
            .expect("without the deleted owner")
            .iter()
            .map(|app| app.id)
            .collect::<Vec<_>>(),
        vec![QUIZ]
    );
    assert!(
        discovery::missing_from_any(pool, QUIZ_BOT, &[ARENA, CAMPUS])
            .await
            .expect("quiz missing")
    );
    assert!(
        !discovery::missing_from_any(pool, GUARD_BOT, &[ARENA, CAMPUS])
            .await
            .expect("guard everywhere")
    );
    assert!(!discovery::missing_from_any(pool, QUIZ_BOT, &[])
        .await
        .expect("no guild"));
    assert!(sqlx::query(
        "UPDATE application_discovery SET category = 'casino' WHERE application_id = 300"
    )
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query(
        "UPDATE application_discovery SET tags_json = '{}' WHERE application_id = 300"
    )
    .execute(pool)
    .await
    .is_err());
    sqlx::query("DELETE FROM application_commands WHERE application_id = 300")
        .execute(pool)
        .await
        .expect("commands");
    sqlx::query("DELETE FROM applications WHERE id = 300")
        .execute(pool)
        .await
        .expect("application deleted");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM application_discovery WHERE application_id = 300"
        )
        .await,
        0
    );
}
