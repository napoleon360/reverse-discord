use super::begin_immediate;
use super::users::{map_user, UserRow};
use rcord_proto::echo::{
    is_newer, HealthReportSettings, LoginAlertState, SystemCard,
    HEALTH_REPORT_DEFAULT_INTERVAL_DAYS,
};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, SessionId, UserId};
use rcord_proto::rest::User;
use rcord_proto::social::DmMessage;
use sqlx::{SqliteConnection, SqlitePool};
use std::collections::HashMap;

const HEALTH_ENABLED: &str = "health_report_enabled";
const HEALTH_INTERVAL: &str = "health_report_interval_days";
const HEALTH_LAST_SENT: &str = "health_report_last_sent_at";
const SERVER_ERRORS: &str = "health_report_server_errors";
const USER_FIELDS: &str = "u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status, u.is_bot, u.is_system";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredAfk {
    pub user_id: UserId,
    pub reason: String,
    pub since: i64,
    pub previous_status: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChannelTally {
    pub channel_id: ChannelId,
    pub guild_id: GuildId,
    pub channel_name: String,
    pub guild_name: String,
    pub messages: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginCard {
    pub owner: UserId,
    pub dm_id: ChannelId,
    pub session_id: SessionId,
    pub state: LoginAlertState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VersionSeen {
    First,
    Same,
    Upgraded { previous: String },
    Older { previous: String },
}

type AfkRow = (i64, String, i64, Option<String>);

fn map_afk(row: AfkRow) -> StoredAfk {
    let (user_id, reason, since, previous_status) = row;
    StoredAfk {
        user_id: UserId::from_u64(user_id as u64),
        reason,
        since,
        previous_status,
    }
}

pub async fn set_afk(
    pool: &SqlitePool,
    user_id: UserId,
    reason: &str,
    since: i64,
    previous_status: Option<&str>,
) -> sqlx::Result<StoredAfk> {
    let row = sqlx::query_as::<_, AfkRow>(
        "INSERT INTO user_afk (user_id, reason, since, previous_status) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET reason = excluded.reason
         RETURNING user_id, reason, since, previous_status",
    )
    .bind(user_id.as_u64() as i64)
    .bind(reason)
    .bind(since)
    .bind(previous_status)
    .fetch_one(pool)
    .await?;
    Ok(map_afk(row))
}

pub async fn clear_afk(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<StoredAfk>> {
    let row = sqlx::query_as::<_, AfkRow>(
        "DELETE FROM user_afk WHERE user_id = ? RETURNING user_id, reason, since, previous_status",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_afk))
}

pub async fn afk_of(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<StoredAfk>> {
    let row = sqlx::query_as::<_, AfkRow>(
        "SELECT user_id, reason, since, previous_status FROM user_afk WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_afk))
}

pub async fn all_afk(pool: &SqlitePool) -> sqlx::Result<Vec<StoredAfk>> {
    let rows = sqlx::query_as::<_, AfkRow>(
        "SELECT a.user_id, a.reason, a.since, a.previous_status
         FROM user_afk a JOIN users u ON u.id = a.user_id
         WHERE u.deleted_at IS NULL",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_afk).collect())
}

pub async fn add_voice_seconds(
    pool: &SqlitePool,
    entries: &[(UserId, i64, i64)],
) -> sqlx::Result<()> {
    if entries.is_empty() {
        return Ok(());
    }
    let mut tx = begin_immediate(pool).await?;
    for (user_id, day, seconds) in entries {
        if *seconds <= 0 {
            continue;
        }
        sqlx::query(
            "INSERT INTO user_voice_stats (user_id, day, seconds)
             SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM users WHERE id = ?1)
             ON CONFLICT (user_id, day) DO UPDATE SET seconds = seconds + excluded.seconds",
        )
        .bind(user_id.as_u64() as i64)
        .bind(day)
        .bind(seconds)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await
}

pub async fn voice_seconds_since(
    pool: &SqlitePool,
    user_id: UserId,
    day: i64,
) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COALESCE(SUM(seconds), 0) FROM user_voice_stats WHERE user_id = ? AND day >= ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(day)
    .fetch_one(pool)
    .await
}

pub async fn purge_voice_stats(pool: &SqlitePool, before_day: i64) -> sqlx::Result<u64> {
    let removed = sqlx::query("DELETE FROM user_voice_stats WHERE day < ?")
        .bind(before_day)
        .execute(pool)
        .await?;
    Ok(removed.rows_affected())
}

pub async fn messages_sent_since(
    pool: &SqlitePool,
    user_id: UserId,
    floor: MessageId,
) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT (SELECT COUNT(*) FROM messages WHERE author_id = ?1 AND deleted = 0 AND id >= ?2)
              + (SELECT COUNT(*) FROM dm_messages WHERE author_id = ?1 AND deleted = 0 AND id >= ?2)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(floor.as_u64() as i64)
    .fetch_one(pool)
    .await
}

pub async fn top_channels(
    pool: &SqlitePool,
    user_id: UserId,
    floor: MessageId,
    limit: usize,
) -> sqlx::Result<Vec<ChannelTally>> {
    let rows = sqlx::query_as::<_, (i64, i64, String, String, i64)>(
        "SELECT m.channel_id, c.guild_id, c.name, g.name, COUNT(*) AS sent
         FROM messages m
         JOIN channels c ON c.id = m.channel_id
         JOIN guilds g ON g.id = c.guild_id
         JOIN guild_members gm ON gm.guild_id = c.guild_id AND gm.user_id = m.author_id
         WHERE m.author_id = ?1 AND m.deleted = 0 AND m.id >= ?2
         GROUP BY m.channel_id
         ORDER BY sent DESC, m.channel_id
         LIMIT ?3",
    )
    .bind(user_id.as_u64() as i64)
    .bind(floor.as_u64() as i64)
    .bind(limit.max(1) as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(channel_id, guild_id, channel_name, guild_name, messages)| ChannelTally {
                channel_id: ChannelId::from_u64(channel_id as u64),
                guild_id: GuildId::from_u64(guild_id as u64),
                channel_name,
                guild_name,
                messages,
            },
        )
        .collect())
}

pub async fn insert_card(
    connection: &mut SqliteConnection,
    message_id: MessageId,
    user_id: UserId,
    card: &SystemCard,
    now: i64,
) -> sqlx::Result<()> {
    let (session_id, state) = match card {
        SystemCard::LoginAlert { session_id, state } => {
            (Some(session_id.as_u64() as i64), Some(state.as_str()))
        }
        _ => (None, None),
    };
    sqlx::query(
        "INSERT INTO system_notice_cards (message_id, user_id, kind, session_id, state, data_json, updated_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(card.kind())
    .bind(session_id)
    .bind(state)
    .bind(serde_json::to_string(card).unwrap_or_else(|_| "{}".into()))
    .bind(now)
    .execute(connection)
    .await?;
    Ok(())
}

fn stored_card(data: &str, state: Option<&str>) -> Option<SystemCard> {
    let card = serde_json::from_str::<SystemCard>(data).ok()?;
    Some(match card {
        SystemCard::LoginAlert {
            session_id,
            state: kept,
        } => SystemCard::LoginAlert {
            session_id,
            state: state.and_then(LoginAlertState::parse).unwrap_or(kept),
        },
        other => other,
    })
}

pub async fn cards_for(
    pool: &SqlitePool,
    ids: &[MessageId],
) -> sqlx::Result<HashMap<MessageId, SystemCard>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let rows = sqlx::query_as::<_, (i64, String, Option<String>)>(
        "SELECT message_id, data_json, state FROM system_notice_cards
         WHERE message_id IN (SELECT value FROM json_each(?))",
    )
    .bind(super::id_list(ids))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|(id, data, state)| {
            stored_card(&data, state.as_deref()).map(|card| (MessageId::from_u64(id as u64), card))
        })
        .collect())
}

pub async fn attach_cards(pool: &SqlitePool, listed: &mut [DmMessage]) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = listed
        .iter()
        .filter(|message| message.system_notice_kind.is_some())
        .map(|message| message.id)
        .collect();
    let mut cards = cards_for(pool, &ids).await?;
    for message in listed.iter_mut() {
        if let Some(card) = cards.remove(&message.id) {
            message.system_card = Some(Box::new(card));
        }
    }
    Ok(())
}

pub async fn login_card(
    pool: &SqlitePool,
    message_id: MessageId,
) -> sqlx::Result<Option<LoginCard>> {
    let row = sqlx::query_as::<_, (i64, i64, Option<i64>, Option<String>)>(
        "SELECT c.user_id, m.dm_id, c.session_id, c.state
         FROM system_notice_cards c JOIN dm_messages m ON m.id = c.message_id
         WHERE c.message_id = ? AND c.kind = 'login_alert' AND m.deleted = 0",
    )
    .bind(message_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(owner, dm_id, session_id, state)| {
        Some(LoginCard {
            owner: UserId::from_u64(owner as u64),
            dm_id: ChannelId::from_u64(dm_id as u64),
            session_id: SessionId::from_u64(session_id? as u64),
            state: state.as_deref().and_then(LoginAlertState::parse)?,
        })
    }))
}

pub async fn set_login_state(
    pool: &SqlitePool,
    message_id: MessageId,
    from: &[LoginAlertState],
    to: LoginAlertState,
    now: i64,
) -> sqlx::Result<bool> {
    let allowed: Vec<&str> = from.iter().map(|state| state.as_str()).collect();
    let changed = sqlx::query(
        "UPDATE system_notice_cards SET state = ?, updated_at = ?
         WHERE message_id = ? AND kind = 'login_alert'
           AND state IN (SELECT value FROM json_each(?))",
    )
    .bind(to.as_str())
    .bind(now)
    .bind(message_id.as_u64() as i64)
    .bind(serde_json::to_string(&allowed).unwrap_or_else(|_| "[]".into()))
    .execute(pool)
    .await?;
    Ok(changed.rows_affected() > 0)
}

pub async fn advance_server_version(
    pool: &SqlitePool,
    user_id: UserId,
    version: &str,
) -> sqlx::Result<VersionSeen> {
    let id = user_id.as_u64() as i64;
    let seen = sqlx::query_scalar::<_, Option<String>>(
        "SELECT last_seen_server_version FROM user_ui_preferences WHERE user_id = ?",
    )
    .bind(id)
    .fetch_optional(pool)
    .await?;
    if seen.flatten().as_deref() == Some(version) {
        return Ok(VersionSeen::Same);
    }
    let mut tx = begin_immediate(pool).await?;
    let stored = sqlx::query_scalar::<_, Option<String>>(
        "SELECT last_seen_server_version FROM user_ui_preferences WHERE user_id = ?",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    let seen = match stored {
        None => {
            sqlx::query(
                "INSERT INTO user_ui_preferences (user_id, updated_at, last_seen_server_version)
                 VALUES (?, 0, ?)",
            )
            .bind(id)
            .bind(version)
            .execute(&mut *tx)
            .await?;
            VersionSeen::First
        }
        Some(previous) if previous.as_deref() == Some(version) => VersionSeen::Same,
        Some(previous) => {
            sqlx::query(
                "UPDATE user_ui_preferences SET last_seen_server_version = ? WHERE user_id = ?",
            )
            .bind(version)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            match previous {
                None => VersionSeen::First,
                Some(previous) if is_newer(version, &previous) => {
                    VersionSeen::Upgraded { previous }
                }
                Some(previous) => VersionSeen::Older { previous },
            }
        }
    };
    tx.commit().await?;
    Ok(seen)
}

pub async fn last_seen_server_version(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Option<String>> {
    Ok(sqlx::query_scalar::<_, Option<String>>(
        "SELECT last_seen_server_version FROM user_ui_preferences WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?
    .flatten())
}

pub async fn health_report_settings(pool: &SqlitePool) -> sqlx::Result<HealthReportSettings> {
    let rows = sqlx::query_as::<_, (String, String)>(
        "SELECT key, value FROM instance_settings WHERE key IN (?, ?, ?)",
    )
    .bind(HEALTH_ENABLED)
    .bind(HEALTH_INTERVAL)
    .bind(HEALTH_LAST_SENT)
    .fetch_all(pool)
    .await?;
    let lookup = |key: &str| {
        rows.iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value)
    };
    Ok(HealthReportSettings {
        enabled: lookup(HEALTH_ENABLED).is_some_and(|raw| raw == "true"),
        interval_days: lookup(HEALTH_INTERVAL)
            .and_then(|raw| raw.parse().ok())
            .unwrap_or(HEALTH_REPORT_DEFAULT_INTERVAL_DAYS),
        last_sent_at: lookup(HEALTH_LAST_SENT).and_then(|raw| raw.parse().ok()),
    })
}

pub async fn save_health_report_settings(
    pool: &SqlitePool,
    settings: &HealthReportSettings,
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    let entries: [(&str, Option<String>); 3] = [
        (HEALTH_ENABLED, Some(settings.enabled.to_string())),
        (HEALTH_INTERVAL, Some(settings.interval_days.to_string())),
        (
            HEALTH_LAST_SENT,
            settings.last_sent_at.map(|at| at.to_string()),
        ),
    ];
    for (key, value) in entries {
        match value {
            Some(value) => {
                sqlx::query(
                    "INSERT INTO instance_settings (key, value) VALUES (?, ?)
                     ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                )
                .bind(key)
                .bind(value)
                .execute(&mut *tx)
                .await?;
            }
            None => {
                sqlx::query("DELETE FROM instance_settings WHERE key = ?")
                    .bind(key)
                    .execute(&mut *tx)
                    .await?;
            }
        }
    }
    tx.commit().await
}

pub async fn mark_health_report_sent(pool: &SqlitePool, at: i64) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO instance_settings (key, value) VALUES (?, ?)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
    )
    .bind(HEALTH_LAST_SENT)
    .bind(at.to_string())
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn add_server_errors(pool: &SqlitePool, count: u64) -> sqlx::Result<()> {
    if count == 0 {
        return Ok(());
    }
    sqlx::query(
        "INSERT INTO instance_settings (key, value) VALUES (?1, CAST(?2 AS TEXT))
         ON CONFLICT (key) DO UPDATE SET value = CAST(CAST(value AS INTEGER) + ?2 AS TEXT)",
    )
    .bind(SERVER_ERRORS)
    .bind(i64::try_from(count).unwrap_or(i64::MAX))
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn take_server_errors(pool: &SqlitePool) -> sqlx::Result<u64> {
    let mut tx = begin_immediate(pool).await?;
    let stored =
        sqlx::query_scalar::<_, String>("SELECT value FROM instance_settings WHERE key = ?")
            .bind(SERVER_ERRORS)
            .fetch_optional(&mut *tx)
            .await?;
    sqlx::query("DELETE FROM instance_settings WHERE key = ?")
        .bind(SERVER_ERRORS)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(stored.and_then(|raw| raw.parse().ok()).unwrap_or_default())
}

pub async fn active_sessions(pool: &SqlitePool, now: i64) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.revoked = 0 AND s.expires_at > ? AND u.is_bot = 0 AND u.is_system = 0",
    )
    .bind(now)
    .fetch_one(pool)
    .await
}

pub async fn instance_admins(pool: &SqlitePool) -> sqlx::Result<Vec<User>> {
    let rows = sqlx::query_as::<_, UserRow>(&format!(
        "SELECT {USER_FIELDS} FROM users u
         WHERE u.is_instance_admin = 1 AND u.is_system = 0 AND u.is_bot = 0
           AND u.is_disabled = 0 AND u.deleted_at IS NULL
         ORDER BY u.id"
    ))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_user).collect())
}
