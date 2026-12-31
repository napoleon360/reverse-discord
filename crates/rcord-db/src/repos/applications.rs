use super::admission::{self, Entry};
use super::users::{twin_exists, Bearer};
use super::{begin_immediate, id_list, roles};
use rcord_proto::application::{
    ApplicationCommand, AvailableCommand, CommandOption, CommandSpec, CommandType, IntegrationType,
    Intents, InteractionContext,
};
use rcord_proto::ids::{ApplicationId, CommandId, GuildId, RoleId, Snowflake, UserId};
use rcord_proto::oauth::ShownApplication;
use rcord_proto::rest::Role;
use rcord_proto::Permissions;
use sqlx::{Sqlite, SqliteExecutor, SqlitePool, Transaction};
use std::collections::HashSet;

pub const UNUSABLE_PASSWORD_HASH: &str = "!";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplicationRecord {
    pub id: ApplicationId,
    pub owner_id: UserId,
    pub name: String,
    pub description: String,
    pub icon_hash: Option<String>,
    pub bot_user_id: UserId,
    pub intents: Intents,
    pub created_at: i64,
    pub integration_types: Vec<IntegrationType>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BotAuth {
    pub application_id: ApplicationId,
    pub bot_user_id: UserId,
    pub intents: Intents,
}

#[derive(Clone, Debug)]
pub struct NewApplication<'a> {
    pub id: ApplicationId,
    pub owner_id: UserId,
    pub name: &'a str,
    pub description: &'a str,
    pub bot_user_id: UserId,
    pub bot_username: &'a str,
    pub token_hash: &'a str,
    pub intents: Intents,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallRecord {
    pub guild_id: GuildId,
    pub application_id: ApplicationId,
    pub role_id: Option<RoleId>,
    pub installed_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Removal {
    pub bot_user_id: UserId,
    pub guilds: Vec<GuildId>,
    pub roles: Vec<(GuildId, RoleId)>,
}

type ApplicationRow = (i64, i64, String, String, Option<String>, i64, i64, i64, i64);
pub(crate) type CommandRow = (
    i64,
    i64,
    Option<i64>,
    String,
    String,
    String,
    i64,
    Option<i64>,
    i64,
    Option<i64>,
);

const COMMAND_COLUMNS: &str =
    "id, application_id, guild_id, name, description, options_json, kind, default_member_permissions, contexts, integration_types";

const APPLICATION_COLUMNS: &str =
    "a.id, a.owner_id, a.name, a.description, a.icon_hash, a.bot_user_id, a.intents, a.created_at, a.integration_types";

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

fn map_application(row: ApplicationRow) -> ApplicationRecord {
    let (id, owner_id, name, description, icon_hash, bot_user_id, intents, created_at, kinds) = row;
    ApplicationRecord {
        id: snowflake(id),
        owner_id: snowflake(owner_id),
        name,
        description,
        icon_hash,
        bot_user_id: snowflake(bot_user_id),
        intents: Intents::from_bits_truncate(intents as u64),
        created_at,
        integration_types: IntegrationType::from_bits(kinds),
    }
}

pub(crate) fn map_command(row: CommandRow) -> ApplicationCommand {
    let (
        id,
        application_id,
        guild_id,
        name,
        description,
        options_json,
        kind,
        gate,
        contexts,
        kinds,
    ) = row;
    ApplicationCommand {
        id: snowflake(id),
        application_id: snowflake(application_id),
        guild_id: guild_id.map(snowflake),
        name,
        description,
        options: serde_json::from_str::<Vec<CommandOption>>(&options_json).unwrap_or_default(),
        kind: u8::try_from(kind)
            .ok()
            .and_then(CommandType::from_code)
            .unwrap_or_default(),
        default_member_permissions: gate.map(|bits| Permissions::from_bits_truncate(bits as u64)),
        contexts: InteractionContext::from_bits(contexts),
        integration_types: kinds.map(IntegrationType::from_bits),
    }
}

pub(crate) async fn insert_bot_user(
    tx: &mut Transaction<'static, Sqlite>,
    id: UserId,
    username: &str,
    display_name: &str,
    avatar_path: Option<&str>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO users (id, username, username_canonical, password_hash, display_name, avatar_path, is_bot)
         VALUES (?, ?, ?, ?, ?, ?, 1)",
    )
    .bind(id.as_u64() as i64)
    .bind(username)
    .bind(rcord_proto::canonical::canonical_username(username))
    .bind(UNUSABLE_PASSWORD_HASH)
    .bind(display_name)
    .bind(avatar_path)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Creation {
    Created,
    LimitReached,
    NameTaken,
}

pub async fn create(
    pool: &SqlitePool,
    draft: &NewApplication<'_>,
    owner_limit: i64,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    if owned_in(&mut tx, draft.owner_id).await? >= owner_limit {
        tx.rollback().await?;
        return Ok(false);
    }
    insert(&mut tx, draft).await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn create_unlike_others(
    pool: &SqlitePool,
    draft: &NewApplication<'_>,
    owner_limit: i64,
) -> sqlx::Result<Creation> {
    let mut tx = begin_immediate(pool).await?;
    let refused = if owned_in(&mut tx, draft.owner_id).await? >= owner_limit {
        Some(Creation::LimitReached)
    } else if looks_taken(&mut tx, draft.name, draft.owner_id).await? {
        Some(Creation::NameTaken)
    } else {
        None
    };
    if let Some(reason) = refused {
        tx.rollback().await?;
        return Ok(reason);
    }
    insert(&mut tx, draft).await?;
    tx.commit().await?;
    Ok(Creation::Created)
}

async fn owned_in(tx: &mut Transaction<'static, Sqlite>, owner_id: UserId) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM applications WHERE owner_id = ?")
        .bind(owner_id.as_u64() as i64)
        .fetch_one(&mut **tx)
        .await
}

async fn looks_taken(
    tx: &mut Transaction<'static, Sqlite>,
    name: &str,
    owner: UserId,
) -> sqlx::Result<bool> {
    twin_exists(tx, name, Bearer::Robot { owner }).await
}

async fn insert(
    tx: &mut Transaction<'static, Sqlite>,
    draft: &NewApplication<'_>,
) -> sqlx::Result<()> {
    insert_bot_user(tx, draft.bot_user_id, draft.bot_username, draft.name, None).await?;
    sqlx::query(
        "INSERT INTO applications
             (id, owner_id, name, description, bot_user_id, bot_token_hash, intents, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(draft.id.as_u64() as i64)
    .bind(draft.owner_id.as_u64() as i64)
    .bind(draft.name)
    .bind(draft.description)
    .bind(draft.bot_user_id.as_u64() as i64)
    .bind(draft.token_hash)
    .bind(draft.intents.bits() as i64)
    .bind(draft.created_at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn count_for_owner(pool: &SqlitePool, owner_id: UserId) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM applications WHERE owner_id = ?")
        .bind(owner_id.as_u64() as i64)
        .fetch_one(pool)
        .await
}

pub async fn list_for_owner(
    pool: &SqlitePool,
    owner_id: UserId,
) -> sqlx::Result<Vec<ApplicationRecord>> {
    let rows = sqlx::query_as::<_, ApplicationRow>(&format!(
        "SELECT {APPLICATION_COLUMNS} FROM applications a WHERE a.owner_id = ? ORDER BY a.id"
    ))
    .bind(owner_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_application).collect())
}

pub async fn get(pool: &SqlitePool, id: ApplicationId) -> sqlx::Result<Option<ApplicationRecord>> {
    let row = sqlx::query_as::<_, ApplicationRow>(&format!(
        "SELECT {APPLICATION_COLUMNS} FROM applications a WHERE a.id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_application))
}

pub async fn by_bot_user(
    pool: &SqlitePool,
    bot_user_id: UserId,
) -> sqlx::Result<Option<ApplicationRecord>> {
    let row = sqlx::query_as::<_, ApplicationRow>(&format!(
        "SELECT {APPLICATION_COLUMNS} FROM applications a WHERE a.bot_user_id = ?"
    ))
    .bind(bot_user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_application))
}

pub async fn authenticate(pool: &SqlitePool, token_hash: &str) -> sqlx::Result<Option<BotAuth>> {
    let row = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT a.id, a.bot_user_id, a.intents FROM applications a
         JOIN users u ON u.id = a.bot_user_id
         JOIN users o ON o.id = a.owner_id
         WHERE a.bot_token_hash = ? AND u.is_bot = 1 AND u.is_disabled = 0 AND u.deleted_at IS NULL
           AND o.is_disabled = 0 AND o.deleted_at IS NULL",
    )
    .bind(token_hash)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, bot_user_id, intents)| BotAuth {
        application_id: snowflake(id),
        bot_user_id: snowflake(bot_user_id),
        intents: Intents::from_bits_truncate(intents as u64),
    }))
}

pub async fn update_profile(
    pool: &SqlitePool,
    id: ApplicationId,
    name: Option<&str>,
    description: Option<&str>,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let updated = write_profile(&mut tx, id, name, description).await?;
    tx.commit().await?;
    Ok(updated)
}

pub async fn rename_unlike_others(
    pool: &SqlitePool,
    id: ApplicationId,
    owner: UserId,
    name: &str,
    description: Option<&str>,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    if looks_taken(&mut tx, name, owner).await? {
        tx.rollback().await?;
        return Ok(false);
    }
    write_profile(&mut tx, id, Some(name), description).await?;
    tx.commit().await?;
    Ok(true)
}

async fn write_profile(
    tx: &mut Transaction<'static, Sqlite>,
    id: ApplicationId,
    name: Option<&str>,
    description: Option<&str>,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE applications SET
             name = COALESCE(?, name),
             description = COALESCE(?, description)
         WHERE id = ?",
    )
    .bind(name)
    .bind(description)
    .bind(id.as_u64() as i64)
    .execute(&mut **tx)
    .await?
    .rows_affected()
        == 1;
    if updated && name.is_some() {
        sqlx::query(
            "UPDATE users SET display_name = ?
             WHERE id = (SELECT bot_user_id FROM applications WHERE id = ?)",
        )
        .bind(name)
        .bind(id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
    }
    Ok(updated)
}

pub async fn set_integration_types(
    pool: &SqlitePool,
    id: ApplicationId,
    kinds: &[IntegrationType],
) -> sqlx::Result<bool> {
    let updated = sqlx::query("UPDATE applications SET integration_types = ? WHERE id = ?")
        .bind(IntegrationType::bits_of(kinds).clamp(1, 3))
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn set_icon(
    pool: &SqlitePool,
    id: ApplicationId,
    icon_hash: Option<&str>,
) -> sqlx::Result<bool> {
    let updated = sqlx::query("UPDATE applications SET icon_hash = ? WHERE id = ?")
        .bind(icon_hash)
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn set_intents(
    pool: &SqlitePool,
    id: ApplicationId,
    intents: Intents,
) -> sqlx::Result<bool> {
    let updated = sqlx::query("UPDATE applications SET intents = ? WHERE id = ?")
        .bind(intents.bits() as i64)
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn replace_token(
    pool: &SqlitePool,
    id: ApplicationId,
    token_hash: &str,
) -> sqlx::Result<bool> {
    let updated = sqlx::query("UPDATE applications SET bot_token_hash = ? WHERE id = ?")
        .bind(token_hash)
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(updated.rows_affected() == 1)
}

pub async fn delete(
    pool: &SqlitePool,
    id: ApplicationId,
    now: i64,
) -> sqlx::Result<Option<Removal>> {
    let mut tx = begin_immediate(pool).await?;
    let Some(bot_user_id) =
        sqlx::query_scalar::<_, i64>("SELECT bot_user_id FROM applications WHERE id = ?")
            .bind(id.as_u64() as i64)
            .fetch_optional(&mut *tx)
            .await?
    else {
        tx.rollback().await?;
        return Ok(None);
    };
    let guilds: Vec<i64> = sqlx::query_scalar(
        "SELECT guild_id FROM guild_members WHERE user_id = ? ORDER BY guild_id",
    )
    .bind(bot_user_id)
    .fetch_all(&mut *tx)
    .await?;
    let roles: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT guild_id, role_id FROM application_installs
         WHERE application_id = ? AND role_id IS NOT NULL",
    )
    .bind(id.as_u64() as i64)
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM guild_members WHERE user_id = ?")
        .bind(bot_user_id)
        .execute(&mut *tx)
        .await?;
    for (_, role_id) in &roles {
        sqlx::query("DELETE FROM roles WHERE id = ?")
            .bind(role_id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query("DELETE FROM applications WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    sqlx::query("UPDATE users SET deleted_at = ?, is_disabled = 1 WHERE id = ? AND is_bot = 1")
        .bind(now)
        .bind(bot_user_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(Removal {
        bot_user_id: snowflake(bot_user_id),
        guilds: guilds.into_iter().map(snowflake).collect(),
        roles: roles
            .into_iter()
            .map(|(guild_id, role_id)| (snowflake(guild_id), snowflake(role_id)))
            .collect(),
    }))
}

pub async fn guild_count(pool: &SqlitePool, bot_user_id: UserId) -> sqlx::Result<i64> {
    sqlx::query_scalar("SELECT COUNT(*) FROM guild_members WHERE user_id = ?")
        .bind(bot_user_id.as_u64() as i64)
        .fetch_one(pool)
        .await
}

pub async fn command_count(pool: &SqlitePool, id: ApplicationId) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM application_commands WHERE application_id = ? AND kind = 1",
    )
    .bind(id.as_u64() as i64)
    .fetch_one(pool)
    .await
}

pub async fn is_bot(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<bool> {
    let flag: Option<i64> = sqlx::query_scalar("SELECT is_bot FROM users WHERE id = ?")
        .bind(user_id.as_u64() as i64)
        .fetch_optional(pool)
        .await?;
    Ok(flag.is_some_and(|flag| flag != 0))
}

pub async fn bots_among(pool: &SqlitePool, user_ids: &[UserId]) -> sqlx::Result<HashSet<UserId>> {
    if user_ids.is_empty() {
        return Ok(HashSet::new());
    }
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT id FROM users WHERE is_bot = 1 AND id IN (SELECT value FROM json_each(?))",
    )
    .bind(id_list(user_ids))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(snowflake).collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandReplacement {
    Replaced,
    TooMany,
}

pub async fn replace_commands(
    pool: &SqlitePool,
    application_id: ApplicationId,
    guild_id: Option<GuildId>,
    commands: &[(CommandId, CommandSpec)],
    limit: usize,
) -> sqlx::Result<CommandReplacement> {
    let mut tx = begin_immediate(pool).await?;
    let scope = guild_id.map(|guild_id| guild_id.as_u64() as i64);
    let others: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM application_commands
         WHERE application_id = ? AND IFNULL(guild_id, 0) <> IFNULL(?, 0) AND kind = 1",
    )
    .bind(application_id.as_u64() as i64)
    .bind(scope)
    .fetch_one(&mut *tx)
    .await?;
    let slash = commands
        .iter()
        .filter(|(_, spec)| spec.kind == CommandType::ChatInput)
        .count();
    if usize::try_from(others).unwrap_or(usize::MAX) + slash > limit {
        tx.rollback().await?;
        return Ok(CommandReplacement::TooMany);
    }
    sqlx::query(
        "DELETE FROM application_commands
         WHERE application_id = ? AND IFNULL(guild_id, 0) = IFNULL(?, 0)",
    )
    .bind(application_id.as_u64() as i64)
    .bind(scope)
    .execute(&mut *tx)
    .await?;
    for (id, spec) in commands {
        sqlx::query(
            "INSERT INTO application_commands
                 (id, application_id, guild_id, name, description, options_json, kind,
                  default_member_permissions, contexts, integration_types)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(id.as_u64() as i64)
        .bind(application_id.as_u64() as i64)
        .bind(scope)
        .bind(&spec.name)
        .bind(spec.description.trim())
        .bind(serde_json::to_string(&spec.options).unwrap_or_else(|_| "[]".into()))
        .bind(i64::from(spec.kind.code()))
        .bind(
            spec.default_member_permissions
                .map(|gate| gate.bits() as i64),
        )
        .bind(InteractionContext::bits_of(&spec.contexts).clamp(1, 7))
        .bind(
            spec.integration_types
                .as_deref()
                .map(IntegrationType::bits_of),
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(CommandReplacement::Replaced)
}

pub async fn commands(
    pool: &SqlitePool,
    application_id: ApplicationId,
    guild_id: Option<GuildId>,
) -> sqlx::Result<Vec<ApplicationCommand>> {
    let rows = sqlx::query_as::<_, CommandRow>(&format!(
        "SELECT {COMMAND_COLUMNS}
         FROM application_commands
         WHERE application_id = ? AND (? IS NULL OR guild_id = ?)
         ORDER BY IFNULL(guild_id, 0), kind, name"
    ))
    .bind(application_id.as_u64() as i64)
    .bind(guild_id.map(|guild_id| guild_id.as_u64() as i64))
    .bind(guild_id.map(|guild_id| guild_id.as_u64() as i64))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_command).collect())
}

pub async fn command(pool: &SqlitePool, id: CommandId) -> sqlx::Result<Option<ApplicationCommand>> {
    let row = sqlx::query_as::<_, CommandRow>(&format!(
        "SELECT {COMMAND_COLUMNS} FROM application_commands WHERE id = ?"
    ))
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_command))
}

pub async fn guild_commands(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Vec<AvailableCommand>> {
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            Option<i64>,
            String,
            String,
            String,
            i64,
            Option<i64>,
            i64,
            Option<i64>,
            String,
            Option<String>,
        ),
    >(
        "SELECT c.id, c.application_id, c.guild_id, c.name, c.description, c.options_json,
                c.kind, c.default_member_permissions, c.contexts, c.integration_types, a.name,
                u.avatar_path
         FROM application_commands c
         JOIN applications a ON a.id = c.application_id
         JOIN users u ON u.id = a.bot_user_id
         JOIN guild_members m ON m.user_id = a.bot_user_id AND m.guild_id = ?
         WHERE (c.guild_id IS NULL OR c.guild_id = ?) AND u.deleted_at IS NULL
           AND (IFNULL(c.integration_types, 1) & 1) <> 0
         ORDER BY c.name, a.name",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                application_id,
                guild,
                name,
                description,
                options,
                kind,
                gate,
                contexts,
                kinds,
                app_name,
                avatar,
            )| {
                AvailableCommand {
                    command: map_command((
                        id,
                        application_id,
                        guild,
                        name,
                        description,
                        options,
                        kind,
                        gate,
                        contexts,
                        kinds,
                    )),
                    application_name: app_name,
                    application_icon_url: avatar,
                    automation_id: None,
                    personal: false,
                }
            },
        )
        .collect())
}

pub async fn record_install(
    pool: &SqlitePool,
    install: &InstallRecord,
    installed_by: UserId,
) -> sqlx::Result<()> {
    write_install(pool, install, installed_by).await
}

async fn write_install<'c>(
    executor: impl SqliteExecutor<'c>,
    install: &InstallRecord,
    installed_by: UserId,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO application_installs (guild_id, application_id, role_id, installed_by, installed_at)
         VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (guild_id, application_id) DO UPDATE SET
             role_id = excluded.role_id,
             installed_by = excluded.installed_by,
             installed_at = excluded.installed_at",
    )
    .bind(install.guild_id.as_u64() as i64)
    .bind(install.application_id.as_u64() as i64)
    .bind(install.role_id.map(|role_id| role_id.as_u64() as i64))
    .bind(installed_by.as_u64() as i64)
    .bind(install.installed_at)
    .execute(executor)
    .await?;
    Ok(())
}

pub async fn identity<'c>(
    executor: impl SqliteExecutor<'c>,
    application_id: ApplicationId,
) -> sqlx::Result<Option<ShownApplication>> {
    let row = sqlx::query_as::<_, (String, Option<String>, bool)>(
        "SELECT a.name, b.avatar_path,
                COALESCE((SELECT d.verified FROM application_discovery d
                          WHERE d.application_id = a.id), 0) = 1
         FROM applications a JOIN users b ON b.id = a.bot_user_id
         WHERE a.id = ?",
    )
    .bind(application_id.as_u64() as i64)
    .fetch_optional(executor)
    .await?;
    Ok(row.map(|(name, icon_url, verified)| ShownApplication {
        name,
        icon_url,
        verified,
    }))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seating {
    Seated,
    Already,
    ReadAgain,
    Banned,
    ApplicationRequired,
}

pub struct Seat<'a> {
    pub bot_user_id: UserId,
    pub role: &'a Role,
    pub install: &'a InstallRecord,
    pub installed_by: UserId,
    pub shown: Option<&'a ShownApplication>,
}

pub async fn seat(pool: &SqlitePool, seat: Seat<'_>) -> sqlx::Result<Seating> {
    let guild_id = seat.install.guild_id;
    let mut tx = begin_immediate(pool).await?;
    if let Some(shown) = seat.shown {
        let known = identity(&mut *tx, seat.install.application_id).await?;
        if known.as_ref() != Some(shown) {
            tx.rollback().await?;
            return Ok(Seating::ReadAgain);
        }
    }
    let refused = match admission::admit(&mut tx, guild_id, seat.bot_user_id).await? {
        Entry::Joined => None,
        Entry::Already => Some(Seating::Already),
        Entry::Banned => Some(Seating::Banned),
        Entry::ApplicationRequired => Some(Seating::ApplicationRequired),
    };
    if let Some(refused) = refused {
        tx.rollback().await?;
        return Ok(refused);
    }
    roles::insert_with(&mut *tx, seat.role).await?;
    sqlx::query("INSERT INTO member_roles (guild_id, user_id, role_id) VALUES (?, ?, ?)")
        .bind(guild_id.as_u64() as i64)
        .bind(seat.bot_user_id.as_u64() as i64)
        .bind(seat.role.id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    write_install(&mut *tx, seat.install, seat.installed_by).await?;
    tx.commit().await?;
    Ok(Seating::Seated)
}

pub async fn install(
    pool: &SqlitePool,
    guild_id: GuildId,
    application_id: ApplicationId,
) -> sqlx::Result<Option<InstallRecord>> {
    let row = sqlx::query_as::<_, (Option<i64>, i64)>(
        "SELECT role_id, installed_at FROM application_installs
         WHERE guild_id = ? AND application_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(application_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(role_id, installed_at)| InstallRecord {
        guild_id,
        application_id,
        role_id: role_id.map(snowflake),
        installed_at,
    }))
}

pub async fn is_managed_role(
    pool: &SqlitePool,
    guild_id: GuildId,
    role_id: RoleId,
) -> sqlx::Result<bool> {
    let found = sqlx::query_scalar::<_, i64>(
        "SELECT 1 FROM application_installs WHERE guild_id = ? AND role_id = ? LIMIT 1",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(role_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(found.is_some())
}

pub async fn forget_install(
    pool: &SqlitePool,
    guild_id: GuildId,
    application_id: ApplicationId,
) -> sqlx::Result<Option<RoleId>> {
    let role: Option<Option<i64>> = sqlx::query_scalar(
        "DELETE FROM application_installs WHERE guild_id = ? AND application_id = ?
         RETURNING role_id",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(application_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(role.flatten().map(snowflake))
}

pub async fn guild_applications(
    pool: &SqlitePool,
    guild_id: GuildId,
) -> sqlx::Result<Vec<(ApplicationRecord, Option<RoleId>)>> {
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            String,
            String,
            Option<String>,
            i64,
            i64,
            i64,
            i64,
            Option<i64>,
        ),
    >(&format!(
        "SELECT {APPLICATION_COLUMNS}, i.role_id
         FROM applications a
         JOIN guild_members m ON m.user_id = a.bot_user_id AND m.guild_id = ?
         LEFT JOIN application_installs i ON i.application_id = a.id AND i.guild_id = m.guild_id
         ORDER BY a.name"
    ))
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                owner_id,
                name,
                description,
                icon_hash,
                bot_user_id,
                intents,
                created_at,
                kinds,
                role_id,
            )| {
                (
                    map_application((
                        id,
                        owner_id,
                        name,
                        description,
                        icon_hash,
                        bot_user_id,
                        intents,
                        created_at,
                        kinds,
                    )),
                    role_id.map(snowflake),
                )
            },
        )
        .collect())
}

pub async fn member_guilds(pool: &SqlitePool, bot_user_id: UserId) -> sqlx::Result<Vec<GuildId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT guild_id FROM guild_members WHERE user_id = ? ORDER BY guild_id",
    )
    .bind(bot_user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(snowflake).collect())
}
