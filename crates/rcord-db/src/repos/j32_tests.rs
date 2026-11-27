use super::automations::{self, Identity, WriteOutcome};
use super::message_apps;
use super::users;
use crate::Db;
use rcord_proto::automation::{
    Automation, AutomationAction, AutomationTrigger, TriggerKind, AUTOMATIONS_MAX,
};
use rcord_proto::ids::{AutomationId, ChannelId, GuildId, MessageId, RoleId, UserId};
use rcord_proto::interaction::AppMessage;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const ALICE: UserId = UserId::from_u64(1);
const GUILD: GuildId = GuildId::from_u64(100);
const OTHER_GUILD: GuildId = GuildId::from_u64(101);
const CHANNEL: ChannelId = ChannelId::from_u64(200);
const IDENTITY: UserId = UserId::from_u64(900);

static LEGACY: Migrator = sqlx::migrate!("./migrations");

const HISTORY: &str = "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Atelier', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (101, 'Annexe', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'general', 'text', 0);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (300, 200, 1, 'avant les automatisations');
     INSERT INTO message_app_data (message_id, application_id, embeds_json) VALUES (300, 41, '[]');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j32-{name}-{}-{stamp}", std::process::id()));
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

async fn migrated_from_0030(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 30)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    legacy.run(&legacy_pool).await.expect("schema 0030");
    sqlx::raw_sql(HISTORY)
        .execute(&legacy_pool)
        .await
        .expect("populated 0030 database");
    legacy_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0031 on a 0030 database")
}

fn rule(id: u64, guild_id: GuildId, trigger: AutomationTrigger) -> Automation {
    Automation {
        id: AutomationId::from_u64(id),
        guild_id,
        name: format!("Règle {id}"),
        enabled: true,
        cooldown_secs: trigger.kind().default_cooldown_secs(),
        trigger,
        actions: vec![AutomationAction::ReplyEphemeral {
            content: "Soyez courtois.".into(),
        }],
        created_by: Some(ALICE),
        created_at: 1_000 + id as i64,
    }
}

fn slash(name: &str) -> AutomationTrigger {
    AutomationTrigger::SlashCommand {
        name: name.into(),
        description: "Affiche les règles".into(),
    }
}

fn identity() -> Identity<'static> {
    Identity {
        user_id: IDENTITY,
        username: "Automatisations~000900",
        display_name: "Automatisations",
    }
}

#[tokio::test]
async fn migration_0031_adds_the_automation_tables_and_keeps_app_messages() {
    let directory = scratch("migration");
    let db = migrated_from_0030(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 35);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        35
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
            .any(|name| name.starts_with("pre-migration-0030-to-0035-")),
        "{copies:?}"
    );
    for table in ["guild_automations", "automation_identities"] {
        assert_eq!(
            count(pool, &format!("SELECT COUNT(*) FROM {table}")).await,
            0,
            "{table}"
        );
    }
    let kept = message_apps::get(pool, MessageId::from_u64(300))
        .await
        .expect("app row")
        .expect("kept");
    assert_eq!(kept.automation_id, None);
    assert_eq!(kept.application_id.map(|id| id.as_u64()), Some(41));
    assert!(sqlx::query(
        "INSERT INTO guild_automations (id, guild_id, name, trigger_kind, created_at)
         VALUES (1, 100, 'x', 'cron', 0)"
    )
    .execute(pool)
    .await
    .is_err());
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn automations_are_capped_named_uniquely_and_share_one_identity() {
    let directory = scratch("rules");
    let db = migrated_from_0030(&directory).await;
    let pool = &db.pool;
    let regles = rule(1, GUILD, slash("regles"));
    assert_eq!(
        automations::insert(pool, &regles, identity())
            .await
            .expect("insert"),
        WriteOutcome::Written
    );
    assert_eq!(
        automations::identity(pool, GUILD).await.expect("identity"),
        Some(IDENTITY)
    );
    let robot = users::find_by_id(pool, IDENTITY)
        .await
        .expect("user")
        .expect("identity row");
    assert!(robot.bot);
    assert_eq!(robot.display_name.as_deref(), Some("Automatisations"));
    assert_eq!(
        automations::insert(pool, &rule(2, GUILD, slash("regles")), identity())
            .await
            .expect("insert"),
        WriteOutcome::CommandTaken
    );
    assert_eq!(
        automations::insert(
            pool,
            &rule(3, OTHER_GUILD, slash("regles")),
            Identity {
                user_id: UserId::from_u64(901),
                username: "Automatisations~000901",
                display_name: "Automatisations",
            }
        )
        .await
        .expect("other guild"),
        WriteOutcome::Written,
    );
    assert_eq!(
        count(pool, "SELECT COUNT(*) FROM automation_identities").await,
        2
    );
    let reaction = AutomationTrigger::ReactionAdd {
        channel_id: CHANNEL,
        message_id: MessageId::from_u64(300),
        emoji: "✅".into(),
        remove_on_unreact: true,
    };
    let mut roles = rule(4, GUILD, reaction.clone());
    roles.actions = vec![AutomationAction::AssignRole {
        role_id: RoleId::from_u64(77),
    }];
    roles.enabled = false;
    automations::insert(pool, &roles, identity())
        .await
        .expect("reaction rule");
    for id in 5..(4 + AUTOMATIONS_MAX as u64 - 1) {
        assert_eq!(
            automations::insert(
                pool,
                &rule(id, GUILD, AutomationTrigger::MemberJoin),
                identity()
            )
            .await
            .expect("filler"),
            WriteOutcome::Written
        );
    }
    assert_eq!(
        automations::list(pool, GUILD).await.expect("list").len(),
        AUTOMATIONS_MAX
    );
    assert_eq!(
        automations::insert(
            pool,
            &rule(99, GUILD, AutomationTrigger::MemberJoin),
            identity()
        )
        .await
        .expect("over the cap"),
        WriteOutcome::LimitReached
    );
    assert!(automations::enabled(pool, GUILD, TriggerKind::ReactionAdd)
        .await
        .expect("enabled")
        .is_empty());
    let stored = automations::get(pool, GUILD, AutomationId::from_u64(4))
        .await
        .expect("get")
        .expect("found");
    assert_eq!(stored.trigger, reaction);
    assert_eq!(stored, roles);
    let mut renamed = rule(1, GUILD, slash("aide"));
    renamed.enabled = false;
    assert_eq!(
        automations::update(pool, &renamed).await.expect("update"),
        WriteOutcome::Written
    );
    let mut clash = rule(4, GUILD, slash("aide"));
    clash.created_at = roles.created_at;
    assert_eq!(
        automations::update(pool, &clash).await.expect("clash"),
        WriteOutcome::CommandTaken
    );
    assert_eq!(
        automations::update(pool, &rule(404, GUILD, slash("absente")))
            .await
            .expect("missing"),
        WriteOutcome::Missing
    );
    assert_eq!(
        automations::enabled(pool, GUILD, TriggerKind::SlashCommand)
            .await
            .expect("slash")
            .len(),
        0
    );
    let removed = automations::delete(pool, GUILD, AutomationId::from_u64(1))
        .await
        .expect("delete")
        .expect("removed");
    assert_eq!(removed.trigger.command_name(), Some("aide"));
    assert!(
        automations::delete(pool, OTHER_GUILD, AutomationId::from_u64(4))
            .await
            .expect("foreign delete")
            .is_none()
    );
    sqlx::query("DELETE FROM guilds WHERE id = 101")
        .execute(pool)
        .await
        .expect("guild removed");
    assert_eq!(
        count(
            pool,
            "SELECT COUNT(*) FROM guild_automations WHERE guild_id = 101"
        )
        .await,
        0
    );
    let app = AppMessage {
        automation_id: Some(AutomationId::from_u64(4)),
        author_name: Some("Automatisations".into()),
        ..AppMessage::default()
    };
    sqlx::query(
        "INSERT INTO messages (id, channel_id, author_id, content) VALUES (301, 200, 900, 'Bienvenue')",
    )
    .execute(pool)
    .await
    .expect("automation message");
    message_apps::insert(pool, MessageId::from_u64(301), &app)
        .await
        .expect("automation app row");
    let read = message_apps::get(pool, MessageId::from_u64(301))
        .await
        .expect("read")
        .expect("row");
    assert_eq!(read.automation_id, Some(AutomationId::from_u64(4)));
    assert_eq!(read.author_name.as_deref(), Some("Automatisations"));
    db.pool.close().await;
    remove_scratch(&directory).await;
}
