use super::applications::{self, CommandReplacement, InstallRecord, NewApplication};
use super::message_apps;
use super::webhooks::{self, NewWebhook};
use super::{guilds, users};
use crate::Db;
use rcord_proto::application::{CommandOption, CommandOptionType, CommandSpec, Intents};
use rcord_proto::ids::{ApplicationId, ChannelId, CommandId, GuildId, MessageId, UserId};
use rcord_proto::interaction::{AppMessage, MessageInteraction, RichEmbed};
use rcord_proto::rest::Message;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const BOT: UserId = UserId::from_u64(40);
const APP: ApplicationId = ApplicationId::from_u64(41);
const GUILD: GuildId = GuildId::from_u64(100);
const CHANNEL: ChannelId = ChannelId::from_u64(200);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Atelier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'general', 'text', 0);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (300, 200, 1, 'avant les robots');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j31-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0029(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 29)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0029");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0029 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0030 on a 0029 database")
}

fn draft<'a>(token_hash: &'a str) -> NewApplication<'a> {
    NewApplication {
        id: APP,
        owner_id: ALICE,
        name: "Écho",
        description: "Répète",
        bot_user_id: BOT,
        bot_username: "cho~000040",
        token_hash,
        intents: Intents::default(),
        created_at: 1_000,
    }
}

#[tokio::test]
async fn migration_0030_marks_existing_accounts_as_humans_and_adds_the_bot_tables() {
    let directory = scratch("migration");
    let db = migrated_from_0029(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 89);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        89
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
            .any(|name| name.starts_with("pre-migration-0029-to-0089-")),
        "{copies:?}"
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM users WHERE is_bot = 0").await,
        1
    );
    for table in [
        "applications",
        "application_commands",
        "application_installs",
        "webhooks",
        "message_app_data",
    ] {
        assert_eq!(
            count(pool, &format!("SELECT COUNT(*) FROM {table}")).await,
            0,
            "{table}"
        );
    }
    assert!(sqlx::query("UPDATE users SET is_bot = 2 WHERE id = 1")
        .execute(pool)
        .await
        .is_err());
    let alice = users::find_by_id(pool, ALICE)
        .await
        .expect("lookup")
        .expect("alice");
    assert!(!alice.bot);
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn bot_accounts_authenticate_by_hash_and_never_by_password() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    sqlx::raw_sql(HISTORY).execute(pool).await.expect("history");
    assert!(applications::create(pool, &draft("hash-one"), 10)
        .await
        .expect("application"));
    assert_eq!(
        applications::count_for_owner(pool, ALICE)
            .await
            .expect("count"),
        1
    );
    assert!(
        !applications::create(pool, &draft("hash-two"), 1)
            .await
            .expect("cap checked inside the transaction"),
        "the owner cap is counted in the same transaction as the insert"
    );
    assert_eq!(
        applications::count_for_owner(pool, ALICE)
            .await
            .expect("count"),
        1
    );
    let bot = users::find_by_id(pool, BOT)
        .await
        .expect("lookup")
        .expect("bot");
    assert!(bot.bot);
    assert_eq!(bot.display_name.as_deref(), Some("Écho"));
    let (found, hash) = users::find_by_username(pool, "cho~000040")
        .await
        .expect("lookup")
        .expect("bot row");
    assert_eq!(found.id, BOT);
    assert_eq!(hash, applications::UNUSABLE_PASSWORD_HASH);
    let auth = applications::authenticate(pool, "hash-one")
        .await
        .expect("auth")
        .expect("bot auth");
    assert_eq!(auth.application_id, APP);
    assert_eq!(auth.bot_user_id, BOT);
    assert_eq!(auth.intents, Intents::default());
    assert!(applications::replace_token(pool, APP, "hash-two")
        .await
        .expect("reset"));
    assert!(applications::authenticate(pool, "hash-one")
        .await
        .expect("auth")
        .is_none());
    assert!(applications::authenticate(pool, "hash-two")
        .await
        .expect("auth")
        .is_some());
    assert!(applications::set_intents(pool, APP, Intents::all())
        .await
        .expect("intents"));
    assert!(
        applications::update_profile(pool, APP, Some("Écho 2"), None)
            .await
            .expect("rename")
    );
    let renamed = users::find_by_id(pool, BOT)
        .await
        .expect("lookup")
        .expect("bot");
    assert_eq!(renamed.display_name.as_deref(), Some("Écho 2"));
    let record = applications::get(pool, APP)
        .await
        .expect("get")
        .expect("record");
    assert_eq!(record.intents, Intents::all());
    assert_eq!(record.description, "Répète");
    assert_eq!(
        applications::by_bot_user(pool, BOT)
            .await
            .expect("by bot")
            .map(|app| app.id),
        Some(APP)
    );
    guilds::add_member(pool, GUILD, BOT).await.expect("member");
    let members = guilds::list_members(pool, GUILD).await.expect("members");
    assert!(members.iter().any(|member| member.id == BOT && member.bot));
    assert!(members
        .iter()
        .any(|member| member.id == ALICE && !member.bot));
    let removal = applications::delete(pool, APP, 2_000)
        .await
        .expect("delete")
        .expect("removal");
    assert_eq!(removal.guilds, [GUILD]);
    assert!(!guilds::is_member(pool, GUILD, BOT).await.expect("member"));
    assert!(applications::authenticate(pool, "hash-two")
        .await
        .expect("auth")
        .is_none());
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM users WHERE id = 40 AND deleted_at = 2000"
        )
        .await,
        1
    );
}

#[tokio::test]
async fn commands_are_replaced_per_scope_and_capped_across_scopes() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    sqlx::raw_sql(HISTORY).execute(pool).await.expect("history");
    applications::create(pool, &draft("hash"), 10)
        .await
        .expect("application");
    let spec = |name: &str| {
        CommandSpec::chat_input(
            name,
            "Répète le texte",
            vec![CommandOption::simple(
                "text",
                "Texte",
                CommandOptionType::String,
                true,
            )],
        )
    };
    let global = [(CommandId::from_u64(500), spec("echo"))];
    assert_eq!(
        applications::replace_commands(pool, APP, None, &global, 2)
            .await
            .expect("global"),
        CommandReplacement::Replaced
    );
    let scoped = [(CommandId::from_u64(501), spec("ping"))];
    assert_eq!(
        applications::replace_commands(pool, APP, Some(GUILD), &scoped, 2)
            .await
            .expect("guild"),
        CommandReplacement::Replaced
    );
    let crowded = [
        (CommandId::from_u64(502), spec("a")),
        (CommandId::from_u64(503), spec("b")),
    ];
    assert_eq!(
        applications::replace_commands(pool, APP, Some(GUILD), &crowded, 2)
            .await
            .expect("crowded"),
        CommandReplacement::TooMany
    );
    assert_eq!(
        applications::command_count(pool, APP).await.expect("count"),
        2
    );
    assert!(applications::guild_commands(pool, GUILD)
        .await
        .expect("listed")
        .is_empty());
    guilds::add_member(pool, GUILD, BOT).await.expect("member");
    let available = applications::guild_commands(pool, GUILD)
        .await
        .expect("listed");
    let names: Vec<&str> = available
        .iter()
        .map(|entry| entry.command.name.as_str())
        .collect();
    assert_eq!(names, ["echo", "ping"]);
    assert_eq!(available[0].application_name, "Écho");
    assert_eq!(
        available[0].command.options[0].kind,
        CommandOptionType::String
    );
    let echo = applications::command(pool, CommandId::from_u64(500))
        .await
        .expect("command")
        .expect("echo");
    assert_eq!(echo.guild_id, None);
    assert_eq!(
        applications::commands(pool, APP, Some(GUILD))
            .await
            .expect("scoped")
            .len(),
        1
    );
    applications::replace_commands(pool, APP, None, &[], 2)
        .await
        .expect("cleared");
    assert_eq!(
        applications::command_count(pool, APP).await.expect("count"),
        1
    );
    applications::record_install(
        pool,
        &InstallRecord {
            guild_id: GUILD,
            application_id: APP,
            role_id: None,
            installed_at: 3,
        },
        ALICE,
    )
    .await
    .expect("install");
    let installs = applications::guild_applications(pool, GUILD)
        .await
        .expect("installs");
    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].0.id, APP);
    assert_eq!(
        applications::install(pool, GUILD, APP)
            .await
            .expect("install")
            .map(|i| i.installed_at),
        Some(3)
    );
    assert_eq!(
        applications::forget_install(pool, GUILD, APP)
            .await
            .expect("forget"),
        None
    );
}

#[tokio::test]
async fn webhooks_post_as_their_own_tombstoned_identity_with_app_data() {
    let db = Db::connect("sqlite::memory:").await.expect("database");
    let pool = &db.pool;
    sqlx::raw_sql(HISTORY).execute(pool).await.expect("history");
    let id = UserId::from_u64(77);
    assert!(webhooks::create(
        pool,
        &NewWebhook {
            id,
            guild_id: GUILD,
            channel_id: CHANNEL,
            name: "CI",
            username: "webhook~77",
            avatar_hash: None,
            token_hash: "token-hash",
            created_by: ALICE,
            created_at: 5,
        },
        1,
    )
    .await
    .expect("webhook"));
    assert_eq!(
        webhooks::count_for_guild(pool, GUILD).await.expect("count"),
        1
    );
    assert!(!webhooks::create(
        pool,
        &NewWebhook {
            id: UserId::from_u64(78),
            guild_id: GUILD,
            channel_id: CHANNEL,
            name: "CI bis",
            username: "webhook~78",
            avatar_hash: None,
            token_hash: "token-hash-bis",
            created_by: ALICE,
            created_at: 6,
        },
        1,
    )
    .await
    .expect("refused at the cap inside the transaction"));
    assert_eq!(
        webhooks::count_for_guild(pool, GUILD).await.expect("count"),
        1
    );
    let record = webhooks::get(pool, id).await.expect("get").expect("record");
    assert_eq!(record.token_hash, "token-hash");
    assert_eq!(record.created_by, Some(ALICE));
    sqlx::query("INSERT INTO messages (id, channel_id, author_id, content) VALUES (301, 200, 77, 'build vert')")
        .execute(pool)
        .await
        .expect("webhook message");
    let app = AppMessage {
        webhook_id: Some(id),
        author_name: Some("Pipeline".into()),
        embeds: vec![RichEmbed {
            title: Some("Build".into()),
            color: Some(0x2ECC71),
            ..RichEmbed::default()
        }],
        interaction: Some(MessageInteraction {
            id: UserId::from_u64(9),
            name: "echo".into(),
            user_id: ALICE,
            deferred: false,
            context_menu: false,
            personal: false,
            control: None,
        }),
        ..AppMessage::default()
    };
    message_apps::insert(pool, MessageId::from_u64(301), &app)
        .await
        .expect("app data");
    let mut listed = vec![
        Message::plain(MessageId::from_u64(300), CHANNEL, ALICE, "avant les robots"),
        Message::plain(MessageId::from_u64(301), CHANNEL, id, "build vert"),
    ];
    message_apps::attach(pool, &mut listed)
        .await
        .expect("attach");
    assert!(!listed[0].author_bot);
    assert!(listed[0].app.is_none());
    assert!(listed[1].author_bot);
    assert_eq!(listed[1].app.as_deref(), Some(&app));
    assert!(webhooks::delete(pool, id, 9).await.expect("delete"));
    assert!(webhooks::get(pool, id).await.expect("get").is_none());
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM users WHERE id = 77 AND deleted_at = 9"
        )
        .await,
        1
    );
    assert_eq!(
        message_apps::get(pool, MessageId::from_u64(301))
            .await
            .expect("kept")
            .and_then(|kept| kept.author_name),
        Some("Pipeline".into())
    );
}
