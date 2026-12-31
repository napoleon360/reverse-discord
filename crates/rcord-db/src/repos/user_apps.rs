use super::applications::{map_command, CommandRow};
use super::{begin_immediate, oauth};
use rcord_proto::application::{AvailableCommand, IntegrationType};
use rcord_proto::ids::{ApplicationId, ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::oauth::ShownApplication;
use rcord_proto::personal_apps::{
    ExportedPersonalApplication, PersonalApplication, PERSONAL_APPS_MAX,
};
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, SqlitePool};
use std::path::Path;

const LIVE_APPLICATION: &str = "
    JOIN applications a ON a.id = i.application_id AND (a.integration_types & 2) <> 0
    JOIN users o ON o.id = a.owner_id AND o.is_disabled = 0 AND o.deleted_at IS NULL
    JOIN users b ON b.id = a.bot_user_id AND b.is_disabled = 0 AND b.deleted_at IS NULL";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Installation {
    Installed,
    AlreadyThere,
    ReadAgain,
    NotOffered,
    Full,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PersonalCommand {
    pub available: AvailableCommand,
    pub bot_user_id: UserId,
}

fn raw(id: Snowflake) -> i64 {
    id.as_u64() as i64
}

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

pub async fn install(
    pool: &SqlitePool,
    user_id: UserId,
    application_id: ApplicationId,
    shown: &ShownApplication,
    now: i64,
) -> sqlx::Result<Installation> {
    let mut tx = begin_immediate(pool).await?;
    let outcome = match oauth::client(&mut *tx, application_id).await? {
        None => Installation::Unknown,
        Some(known)
            if known.name != shown.name
                || known.icon_url != shown.icon_url
                || known.verified != shown.verified =>
        {
            Installation::ReadAgain
        }
        Some(_) => {
            let (offered, there, others): (bool, bool, i64) = sqlx::query_as(
                "SELECT (SELECT (integration_types & 2) <> 0 FROM applications WHERE id = ?2),
                        EXISTS (SELECT 1 FROM user_application_installs
                                WHERE user_id = ?1 AND application_id = ?2),
                        (SELECT COUNT(*) FROM user_application_installs WHERE user_id = ?1)",
            )
            .bind(raw(user_id))
            .bind(raw(application_id))
            .fetch_one(&mut *tx)
            .await?;
            if !offered {
                Installation::NotOffered
            } else if there {
                Installation::AlreadyThere
            } else if others >= PERSONAL_APPS_MAX {
                Installation::Full
            } else {
                Installation::Installed
            }
        }
    };
    if outcome != Installation::Installed {
        tx.rollback().await?;
        return Ok(outcome);
    }
    sqlx::query(
        "INSERT INTO user_application_installs (user_id, application_id, installed_at)
         VALUES (?, ?, ?)",
    )
    .bind(raw(user_id))
    .bind(raw(application_id))
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(outcome)
}

pub async fn remove(
    pool: &SqlitePool,
    user_id: UserId,
    application_id: ApplicationId,
) -> sqlx::Result<bool> {
    let removed = sqlx::query(
        "DELETE FROM user_application_installs WHERE user_id = ? AND application_id = ?",
    )
    .bind(raw(user_id))
    .bind(raw(application_id))
    .execute(pool)
    .await?;
    Ok(removed.rows_affected() == 1)
}

pub async fn is_installed(
    pool: &SqlitePool,
    user_id: UserId,
    application_id: ApplicationId,
) -> sqlx::Result<bool> {
    sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM user_application_installs i {LIVE_APPLICATION}
                        JOIN users u ON u.id = i.user_id AND u.is_disabled = 0 AND u.deleted_at IS NULL
                        WHERE i.user_id = ? AND i.application_id = ?)"
    ))
    .bind(raw(user_id))
    .bind(raw(application_id))
    .fetch_one(pool)
    .await
}

pub async fn installers(
    pool: &SqlitePool,
    application_id: ApplicationId,
) -> sqlx::Result<Vec<UserId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT user_id FROM user_application_installs WHERE application_id = ? ORDER BY user_id",
    )
    .bind(raw(application_id))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(snowflake).collect())
}

pub async fn installers_of_owner(
    pool: &SqlitePool,
    owner_id: UserId,
) -> sqlx::Result<Vec<(ApplicationId, UserId)>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT i.application_id, i.user_id
         FROM user_application_installs i JOIN applications a ON a.id = i.application_id
         WHERE a.owner_id = ? ORDER BY i.user_id",
    )
    .bind(raw(owner_id))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(application_id, user_id)| (snowflake(application_id), snowflake(user_id)))
        .collect())
}

pub async fn list(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<PersonalApplication>> {
    let rows =
        sqlx::query_as::<_, (i64, i64, String, String, Option<String>, bool, i64, i64)>(&format!(
            "SELECT a.id, a.bot_user_id, a.name, a.description, b.avatar_path,
                COALESCE((SELECT d.verified FROM application_discovery d
                          WHERE d.application_id = a.id), 0) = 1,
                (SELECT COUNT(*) FROM application_commands c
                 WHERE c.application_id = a.id AND c.guild_id IS NULL
                   AND (IFNULL(c.integration_types, 2) & 2) <> 0 AND (c.contexts & 5) <> 0),
                i.installed_at
         FROM user_application_installs i {LIVE_APPLICATION}
         WHERE i.user_id = ?
         ORDER BY a.name COLLATE NOCASE, a.id"
        ))
        .bind(raw(user_id))
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, bot, name, description, icon_url, verified, commands, installed_at)| {
                PersonalApplication {
                    application_id: snowflake(id),
                    bot_user_id: snowflake(bot),
                    name,
                    description,
                    icon_url,
                    verified,
                    command_count: u32::try_from(commands).unwrap_or(0),
                    installed_at,
                }
            },
        )
        .collect())
}

type PersonalRow = (
    i64,
    i64,
    String,
    String,
    String,
    i64,
    Option<i64>,
    i64,
    Option<i64>,
    String,
    Option<String>,
    i64,
);

fn map_personal(row: PersonalRow) -> PersonalCommand {
    let (
        id,
        application_id,
        name,
        description,
        options,
        kind,
        gate,
        contexts,
        kinds,
        application_name,
        application_icon_url,
        bot_user_id,
    ) = row;
    let stored: CommandRow = (
        id,
        application_id,
        None,
        name,
        description,
        options,
        kind,
        gate,
        contexts,
        kinds,
    );
    PersonalCommand {
        available: AvailableCommand {
            command: map_command(stored),
            application_name,
            application_icon_url,
            automation_id: None,
            personal: true,
        },
        bot_user_id: snowflake(bot_user_id),
    }
}

pub async fn commands(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<PersonalCommand>> {
    let rows = sqlx::query_as::<_, PersonalRow>(&format!(
        "SELECT c.id, c.application_id, c.name, c.description, c.options_json, c.kind,
                c.default_member_permissions, c.contexts, c.integration_types, a.name,
                b.avatar_path, a.bot_user_id
         FROM user_application_installs i {LIVE_APPLICATION}
         JOIN application_commands c ON c.application_id = a.id AND c.guild_id IS NULL
         WHERE i.user_id = ? AND (IFNULL(c.integration_types, 2) & 2) <> 0
         ORDER BY c.name, a.name, c.id"
    ))
    .bind(raw(user_id))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_personal).collect())
}

pub async fn seated_bots(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<UserId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT m.user_id FROM guild_members m JOIN applications a ON a.bot_user_id = m.user_id
         WHERE m.guild_id = ?",
    )
    .bind(raw(guild_id))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(snowflake).collect())
}

pub async fn banned_bots(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Vec<UserId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT g.user_id FROM guild_bans g JOIN applications a ON a.bot_user_id = g.user_id
         WHERE g.guild_id = ?",
    )
    .bind(raw(guild_id))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(snowflake).collect())
}

pub async fn launched_channels(
    pool: &SqlitePool,
    viewer: UserId,
    launcher: UserId,
    limit: i64,
) -> sqlx::Result<Vec<(GuildId, ChannelId)>> {
    let rows: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT DISTINCT c.guild_id, m.channel_id
         FROM message_app_data d
         JOIN messages m ON m.id = d.message_id AND m.deleted = 0
         JOIN channels c ON c.id = m.channel_id
         JOIN guild_members g ON g.guild_id = c.guild_id AND g.user_id = ?
         WHERE d.personal_user_id = ? LIMIT ?",
    )
    .bind(raw(viewer))
    .bind(raw(launcher))
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(guild, channel)| (snowflake(guild), snowflake(channel)))
        .collect())
}

pub async fn met_directly(pool: &SqlitePool, viewer: UserId, person: UserId) -> sqlx::Result<bool> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM user_application_installs i
                        JOIN applications a ON a.id = i.application_id
                        WHERE i.user_id = ?1 AND a.bot_user_id = ?2)
             OR EXISTS (SELECT 1 FROM dm_message_app_data d
                        JOIN dm_messages m ON m.id = d.message_id AND m.deleted = 0
                        JOIN dm_recipients r ON r.dm_id = m.dm_id AND r.user_id = ?1
                        WHERE d.personal_user_id = ?2)
             OR EXISTS (SELECT 1 FROM dm_messages m
                        JOIN dm_message_app_data d
                          ON d.message_id = m.id AND d.personal_user_id IS NOT NULL
                        JOIN dm_recipients r ON r.dm_id = m.dm_id AND r.user_id = ?1
                        WHERE m.author_id = ?2 AND m.deleted = 0)",
    )
    .bind(raw(viewer))
    .bind(raw(person))
    .fetch_one(pool)
    .await
}

pub async fn offers_personal_install(
    pool: &SqlitePool,
    application_id: ApplicationId,
) -> sqlx::Result<bool> {
    let bits: Option<i64> =
        sqlx::query_scalar("SELECT integration_types FROM applications WHERE id = ?")
            .bind(raw(application_id))
            .fetch_optional(pool)
            .await?;
    Ok(bits.is_some_and(|bits| bits & IntegrationType::UserInstall.bit() != 0))
}

pub async fn exported(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<ExportedPersonalApplication>> {
    let rows: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT a.id, a.name, i.installed_at
         FROM user_application_installs i JOIN applications a ON a.id = i.application_id
         WHERE i.user_id = ? ORDER BY i.installed_at, a.id",
    )
    .bind(raw(user_id))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, installed_at)| ExportedPersonalApplication {
            application_id: snowflake(id),
            name,
            installed_at,
        })
        .collect())
}

pub async fn forget_all_in(database: &Path) -> sqlx::Result<u64> {
    let mut connection = SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .foreign_keys(true)
        .connect()
        .await?;
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema
                        WHERE type = 'table' AND name = 'user_application_installs')",
    )
    .fetch_one(&mut connection)
    .await?;
    let forgotten = if known {
        sqlx::query("DELETE FROM user_application_installs")
            .execute(&mut connection)
            .await?
            .rows_affected()
    } else {
        0
    };
    connection.close().await?;
    Ok(forgotten)
}
