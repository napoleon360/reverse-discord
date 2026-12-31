use super::{applications, dm_apps, dms, official_bot, users};
use crate::Db;
use rcord_proto::application::{CommandSpec, InteractionContext};
use rcord_proto::ids::{ApplicationId, CommandId, GuildId, MessageId, UserId};
use rcord_proto::interaction::{AppMessage, MessageInteraction};
use rcord_proto::social::DmMessage;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const NEX: UserId = UserId::from_u64(2);
const OTHER_BOT: UserId = UserId::from_u64(3);
const NEX_APP: ApplicationId = ApplicationId::from_u64(500);
const OTHER_APP: ApplicationId = ApplicationId::from_u64(501);
const ATELIER: GuildId = GuildId::from_u64(100);
const CAVE: GuildId = GuildId::from_u64(110);
const GRENIER: GuildId = GuildId::from_u64(120);
const DM: u64 = 700;

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0048: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (2, 'nex~000002', '!', 1);
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (3, 'robot~000003', '!', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Atelier', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (110, 'Cave', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (120, 'Grenier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (110, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (120, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO guild_bans (guild_id, user_id) VALUES (120, 2);
     INSERT INTO applications (id, owner_id, name, bot_user_id, bot_token_hash, created_at)
         VALUES (500, 1, 'Nex', 2, 'hash-nex', 1);
     INSERT INTO applications (id, owner_id, name, bot_user_id, bot_token_hash, created_at)
         VALUES (501, 1, 'Robot', 3, 'hash-robot', 1);
     INSERT INTO application_commands (id, application_id, guild_id, name, description)
         VALUES (600, 500, NULL, 'ping', 'Pong');
     INSERT INTO dm_channels (id, is_group) VALUES (700, 0);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (700, 1);
     INSERT INTO dm_recipients (dm_id, user_id) VALUES (700, 2);";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j51d-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0048(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 48)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0048");
    sqlx::raw_sql(ROWS_AT_0048)
        .execute(&old_pool)
        .await
        .expect("rows at 0048");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0049 on a 0048 database")
}

#[tokio::test]
async fn migration_0049_keeps_every_bot_unofficial_and_commands_in_servers() {
    let directory = scratch("migration");
    let db = migrated_from_0048(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 89);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        89
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM users WHERE is_official = 1").await,
        0
    );
    let nex = users::find_by_id(pool, NEX)
        .await
        .expect("read")
        .expect("nex");
    assert!(nex.bot);
    assert!(!nex.official);
    let ping = applications::command(pool, CommandId::from_u64(600))
        .await
        .expect("read")
        .expect("ping");
    assert_eq!(ping.contexts, vec![InteractionContext::Guild]);
    assert!(official_bot::designated(pool)
        .await
        .expect("read")
        .is_none());
    let refused = sqlx::query("UPDATE application_commands SET contexts = 0 WHERE id = 600")
        .execute(pool)
        .await;
    assert!(refused.is_err());
    let refused = sqlx::query("UPDATE users SET is_official = 2 WHERE id = 2")
        .execute(pool)
        .await;
    assert!(refused.is_err());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn one_official_bot_at_a_time_and_cleared_on_request() {
    let directory = scratch("designation");
    let db = migrated_from_0048(&directory).await;
    let pool = &db.pool;
    let chosen = official_bot::designate(pool, NEX_APP)
        .await
        .expect("designate")
        .expect("known application");
    assert_eq!(chosen.bot_user_id, NEX);
    assert_eq!(
        official_bot::designated(pool).await.expect("read"),
        Some(chosen)
    );
    let nex = users::find_by_id(pool, NEX)
        .await
        .expect("read")
        .expect("nex");
    assert!(nex.bot && nex.official);
    assert!(official_bot::is_official(pool, NEX).await.expect("read"));
    let moved = official_bot::designate(pool, OTHER_APP)
        .await
        .expect("designate")
        .expect("known application");
    assert_eq!(moved.bot_user_id, OTHER_BOT);
    assert!(!official_bot::is_official(pool, NEX).await.expect("read"));
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM users WHERE is_official = 1").await,
        1
    );
    assert!(official_bot::designate(pool, ApplicationId::from_u64(999))
        .await
        .expect("designate")
        .is_none());
    assert_eq!(
        official_bot::designated(pool)
            .await
            .expect("read")
            .map(|bot| bot.application_id),
        Some(OTHER_APP)
    );
    assert!(official_bot::clear(pool).await.expect("clear"));
    assert!(official_bot::designated(pool)
        .await
        .expect("read")
        .is_none());
    assert_eq!(
        official_bot::designation_key(pool).await.expect("read"),
        Some(official_bot::CLEARED.to_string())
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM users WHERE is_official = 1").await,
        0
    );
    assert!(!official_bot::clear(pool).await.expect("clear twice"));
    official_bot::designate(pool, NEX_APP)
        .await
        .expect("designate")
        .expect("known application");
    sqlx::query("UPDATE users SET deleted_at = '2026-12-05' WHERE id = 2")
        .execute(pool)
        .await
        .expect("delete bot");
    assert!(official_bot::designated(pool)
        .await
        .expect("read")
        .is_none());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn opted_out_and_banned_servers_are_never_joined_again() {
    let directory = scratch("optouts");
    let db = migrated_from_0048(&directory).await;
    let pool = &db.pool;
    let missing = official_bot::guilds_to_join(pool, NEX).await.expect("list");
    assert_eq!(missing, vec![CAVE]);
    assert!(!missing.contains(&GRENIER));
    assert!(!missing.contains(&ATELIER));
    official_bot::opt_out(pool, CAVE, Some(ALICE), 10)
        .await
        .expect("opt out");
    official_bot::opt_out(pool, CAVE, Some(ALICE), 20)
        .await
        .expect("opt out twice");
    assert!(official_bot::opted_out(pool, CAVE).await.expect("read"));
    assert!(!official_bot::opted_out(pool, ATELIER).await.expect("read"));
    assert!(official_bot::guilds_to_join(pool, NEX)
        .await
        .expect("list")
        .is_empty());
    official_bot::opt_out(pool, GuildId::from_u64(999), None, 30)
        .await
        .expect("unknown server is ignored");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM official_bot_optouts").await,
        1
    );
    assert!(official_bot::opt_in(pool, CAVE).await.expect("opt in"));
    assert!(!official_bot::opt_in(pool, CAVE)
        .await
        .expect("opt in twice"));
    assert_eq!(
        official_bot::guilds_to_join(pool, NEX).await.expect("list"),
        vec![CAVE]
    );
    official_bot::opt_out(pool, CAVE, None, 40)
        .await
        .expect("opt out again");
    sqlx::query("DELETE FROM guilds WHERE id = 110")
        .execute(pool)
        .await
        .expect("delete server");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM official_bot_optouts").await,
        0
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn rich_direct_messages_keep_their_parts_and_contexts_round_trip() {
    let directory = scratch("rich");
    let db = migrated_from_0048(&directory).await;
    let pool = &db.pool;
    let app = AppMessage {
        application_id: Some(NEX_APP),
        components: serde_json::from_value(serde_json::json!([
            { "type": "action_row", "components": [
                { "type": "button", "custom_id": "timer:stop", "label": "Arrêter", "style": "danger" }
            ]}
        ]))
        .expect("components"),
        interaction: Some(MessageInteraction {
            id: rcord_proto::ids::InteractionId::from_u64(42),
            name: "timer".into(),
            user_id: ALICE,
            deferred: false,
            context_menu: false,
            personal: false,
            control: None,
        }),
        ..AppMessage::default()
    };
    let message = DmMessage::plain(
        MessageId::from_u64(800),
        rcord_proto::ids::ChannelId::from_u64(DM),
        NEX,
        "Minuteur lancé",
    );
    let draft = dms::NewDmMessage {
        message: &message,
        attachment_ids: &[],
    };
    assert!(dms::create_rich_message(pool, &draft, Some(&app))
        .await
        .expect("create"));
    let stored = dm_apps::get(pool, message.id)
        .await
        .expect("read")
        .expect("parts");
    assert_eq!(stored.components, app.components);
    assert_eq!(stored.application_id, Some(NEX_APP));
    assert_eq!(
        stored.interaction.map(|origin| origin.name),
        Some("timer".into())
    );
    let mut listed = vec![message.clone()];
    dm_apps::attach(pool, &mut listed).await.expect("attach");
    assert!(listed[0].app.is_some());
    let next = DmMessage {
        content: "Minuteur arrêté".into(),
        edited: true,
        ..message.clone()
    };
    let cleared = AppMessage {
        components: Vec::new(),
        ..app.clone()
    };
    assert!(dms::rewrite_rich_message(pool, &next, &cleared, &[])
        .await
        .expect("rewrite"));
    let rewritten = dm_apps::get(pool, message.id)
        .await
        .expect("read")
        .expect("parts");
    assert!(rewritten.components.is_empty());
    sqlx::query("DELETE FROM dm_messages WHERE id = 800")
        .execute(pool)
        .await
        .expect("delete message");
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM dm_message_app_data").await,
        0
    );
    let mut direct = CommandSpec::chat_input("calc", "Calculer", Vec::new());
    direct.contexts = vec![InteractionContext::Guild, InteractionContext::BotDm];
    let numbered = vec![(CommandId::from_u64(601), direct)];
    applications::replace_commands(pool, NEX_APP, None, &numbered, 100)
        .await
        .expect("replace");
    let calc = applications::command(pool, CommandId::from_u64(601))
        .await
        .expect("read")
        .expect("calc");
    assert!(calc.runs_in(InteractionContext::BotDm));
    assert!(calc.runs_in(InteractionContext::Guild));
    assert_eq!(
        count(
            pool,
            "SELECT contexts FROM application_commands WHERE id = 601"
        )
        .await,
        3
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}
