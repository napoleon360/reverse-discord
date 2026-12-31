use super::applications::{self, CommandReplacement};
use super::attachments::{self, StoredAttachment};
use crate::Db;
use rcord_proto::application::{CommandSpec, CommandType};
use rcord_proto::ids::{ApplicationId, AttachmentId, CommandId, GuildId, MessageId, UserId};
use rcord_proto::Permissions;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePoolOptions};
use sqlx::SqlitePool;
use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::str::FromStr;

const BOT: UserId = UserId::from_u64(2);
const APPLICATION: ApplicationId = ApplicationId::from_u64(500);
const GUILD: GuildId = GuildId::from_u64(100);
const MESSAGE: MessageId = MessageId::from_u64(300);

static BEFORE: Migrator = sqlx::migrate!("./migrations");

const ROWS_AT_0047: &str =
    "INSERT INTO users (id, username, password_hash) VALUES (1, 'alice', 'hash-a');
     INSERT INTO users (id, username, password_hash, is_bot) VALUES (2, 'robot~000002', '!', 1);
     INSERT INTO guilds (id, name, owner_id) VALUES (100, 'Atelier', 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 1);
     INSERT INTO guild_members (guild_id, user_id) VALUES (100, 2);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (101, 100, 'Gestion', 129, 2);
     INSERT INTO roles (id, guild_id, name, permissions, position) VALUES (102, 100, 'Lecteurs', 1, 1);
     INSERT INTO channels (id, guild_id, name, kind, position) VALUES (200, 100, 'general', 'text', 0);
     INSERT INTO messages (id, channel_id, author_id, content) VALUES (300, 200, 2, 'trois images');
     INSERT INTO applications (id, owner_id, name, bot_user_id, bot_token_hash, created_at)
         VALUES (500, 1, 'Robot', 2, 'hash-token', 1);
     INSERT INTO application_commands (id, application_id, guild_id, name, description)
         VALUES (600, 500, NULL, 'ping', 'Pong');";

fn scratch(name: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory =
        std::env::temp_dir().join(format!("rcord-j50a-{name}-{}-{stamp}", std::process::id()));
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

fn file(id: u64, message_id: Option<MessageId>, description: Option<&str>) -> StoredAttachment {
    StoredAttachment {
        id: AttachmentId::from_u64(id),
        message_id,
        dm_message_id: None,
        uploader_id: Some(BOT),
        filename: format!("image-{id}.png"),
        stored_name: id.to_string(),
        content_type: Some("image/png".into()),
        size_bytes: 64,
        width: Some(8),
        height: Some(8),
        thumb_path: None,
        duration_ms: None,
        waveform: None,
        spoiler: id.is_multiple_of(2),
        sensitive: false,
        encrypted: false,
        animated: false,
        description: description.map(str::to_string),
    }
}

async fn migrated_from_0047(directory: &Path) -> Db {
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
                .filter(|migration| migration.version <= 47)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    };
    before.run(&old_pool).await.expect("schema 0047");
    sqlx::raw_sql(ROWS_AT_0047)
        .execute(&old_pool)
        .await
        .expect("rows at 0047");
    old_pool.close().await;
    Db::connect(&url_of(&database))
        .await
        .expect("migration 0048 on a 0047 database")
}

#[tokio::test]
async fn migration_0048_types_commands_and_hands_manage_roles_to_channel_managers() {
    let directory = scratch("migration");
    let db = migrated_from_0047(&directory).await;
    let pool = &db.pool;
    assert_eq!(crate::pool::latest_migration(), 87);
    assert_eq!(
        count(pool, "SELECT MAX(version) FROM _sqlx_migrations").await,
        87
    );
    let manager = count(pool, "SELECT permissions FROM roles WHERE id = 101").await;
    assert_eq!(
        Permissions::from_bits_truncate(manager as u64),
        Permissions::VIEW_CHANNEL | Permissions::MANAGE_CHANNELS | Permissions::MANAGE_ROLES
    );
    assert_eq!(
        count(pool, "SELECT permissions FROM roles WHERE id = 102").await,
        1,
        "a role without manage channels is left alone"
    );
    let kept = applications::command(pool, CommandId::from_u64(600))
        .await
        .expect("command")
        .expect("kept");
    assert_eq!(kept.kind, CommandType::ChatInput);
    assert_eq!(kept.default_member_permissions, None);
    assert!(
        sqlx::query(
            "INSERT INTO application_commands (id, application_id, name, description, kind)
             VALUES (601, 500, 'ping', '', 2)"
        )
        .execute(pool)
        .await
        .is_ok(),
        "a user command may share the name of a slash command"
    );
    assert!(sqlx::query(
        "INSERT INTO application_commands (id, application_id, name, description, kind)
         VALUES (602, 500, 'ping', '', 2)"
    )
    .execute(pool)
    .await
    .is_err());
    assert!(sqlx::query(
        "INSERT INTO application_commands (id, application_id, name, description, kind)
         VALUES (603, 500, 'autre', '', 4)"
    )
    .execute(pool)
    .await
    .is_err());
    let backups: Vec<String> = std::fs::read_dir(directory.join("backups"))
        .expect("directory")
        .filter_map(|entry| entry.ok())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        backups
            .iter()
            .any(|name| name.starts_with("pre-migration-0047-to-0087-")),
        "{backups:?}"
    );
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn context_menus_are_stored_with_their_gate_beside_slash_commands() {
    let directory = scratch("commands");
    let db = migrated_from_0047(&directory).await;
    let pool = &db.pool;
    let user_menu = CommandSpec {
        name: "Voir le profil".into(),
        description: String::new(),
        options: Vec::new(),
        kind: CommandType::User,
        default_member_permissions: Some(Permissions::MODERATE_MEMBERS),
        contexts: rcord_proto::application::guild_contexts(),
        integration_types: None,
    };
    let message_menu = CommandSpec {
        name: "Signaler".into(),
        kind: CommandType::Message,
        default_member_permissions: None,
        ..user_menu.clone()
    };
    let slash = CommandSpec::chat_input("ping", "Pong", Vec::new());
    let replaced = applications::replace_commands(
        pool,
        APPLICATION,
        Some(GUILD),
        &[
            (CommandId::from_u64(610), user_menu),
            (CommandId::from_u64(611), message_menu),
            (CommandId::from_u64(612), slash),
        ],
        2,
    )
    .await
    .expect("replace");
    assert_eq!(replaced, CommandReplacement::Replaced);
    assert_eq!(
        applications::command_count(pool, APPLICATION)
            .await
            .expect("count"),
        2,
        "only slash commands count against the slash limit"
    );
    let listed = applications::commands(pool, APPLICATION, Some(GUILD))
        .await
        .expect("listed");
    let kinds: Vec<CommandType> = listed.iter().map(|command| command.kind).collect();
    assert_eq!(
        kinds,
        [
            CommandType::ChatInput,
            CommandType::User,
            CommandType::Message
        ]
    );
    assert_eq!(
        listed[1].default_member_permissions,
        Some(Permissions::MODERATE_MEMBERS)
    );
    let available = applications::guild_commands(pool, GUILD)
        .await
        .expect("available");
    assert!(available.iter().any(|entry| {
        entry.command.kind == CommandType::User
            && entry.command.default_member_permissions == Some(Permissions::MODERATE_MEMBERS)
    }));
    db.pool.close().await;
    remove_scratch(&directory).await;
}

#[tokio::test]
async fn files_keep_their_description_and_a_revision_keeps_adds_and_bounds_them() {
    let directory = scratch("files");
    let db = migrated_from_0047(&directory).await;
    let pool = &db.pool;
    for id in [701, 702, 703] {
        attachments::insert_pending(pool, &file(id, None, Some("Un chat roux")))
            .await
            .expect("pending");
    }
    sqlx::query("UPDATE attachments SET message_id = 300 WHERE id IN (701, 702)")
        .execute(pool)
        .await
        .expect("linked");
    let stored = attachments::get(pool, AttachmentId::from_u64(702))
        .await
        .expect("get")
        .expect("stored");
    assert_eq!(stored.description.as_deref(), Some("Un chat roux"));
    assert!(stored.spoiler && !stored.encrypted && !stored.animated);
    assert!(
        sqlx::query("UPDATE attachments SET description = ? WHERE id = 701")
            .bind("é".repeat(1_025))
            .execute(pool)
            .await
            .is_err()
    );
    let removed = attachments::revise_files(
        pool,
        MESSAGE,
        BOT,
        Some(&[AttachmentId::from_u64(701)]),
        &[AttachmentId::from_u64(703)],
        10,
    )
    .await
    .expect("revise")
    .expect("within bounds");
    assert_eq!(removed, ["702"]);
    let held = attachments::for_messages(pool, &[MESSAGE])
        .await
        .expect("held")
        .remove(&MESSAGE)
        .unwrap_or_default();
    let ids: Vec<u64> = held.iter().map(|file| file.id.as_u64()).collect();
    assert_eq!(ids, [701, 703]);
    attachments::insert_pending(pool, &file(704, None, None))
        .await
        .expect("pending");
    assert_eq!(
        attachments::revise_files(pool, MESSAGE, BOT, None, &[AttachmentId::from_u64(704)], 2)
            .await
            .expect("bounded"),
        None,
        "a third file is refused when only two fit"
    );
    assert!(attachments::get(pool, AttachmentId::from_u64(704))
        .await
        .expect("get")
        .expect("still pending")
        .message_id
        .is_none());
    db.pool.close().await;
    remove_scratch(&directory).await;
}
