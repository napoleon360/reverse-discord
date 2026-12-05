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
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

const HEALTH_ENABLED: &str = "health_report_enabled";
const HEALTH_INTERVAL: &str = "health_report_interval_days";
const HEALTH_LAST_SENT: &str = "health_report_last_sent_at";
const SERVER_ERRORS: &str = "health_report_server_errors";
const USER_FIELDS: &str = "u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status, u.is_bot + 2 * u.is_official, u.is_system";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredAfk {
    pub user_id: UserId,
    pub reason: String,
    pub since: i64,
    pub previous_status: Option<String>,
    pub until: Option<i64>,
    pub absence_id: i64,
    pub missed: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewAfk<'a> {
    pub user_id: UserId,
    pub reason: &'a str,
    pub since: i64,
    pub until: Option<i64>,
    pub previous_status: Option<&'a str>,
    pub absence_id: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AfkMentionRow {
    pub user_id: UserId,
    pub message_id: MessageId,
    pub absence_id: i64,
    pub guild_id: Option<GuildId>,
    pub channel_id: Option<ChannelId>,
    pub dm_id: Option<ChannelId>,
    pub author_id: UserId,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VisibleMention {
    pub row: AfkMentionRow,
    pub content: String,
    pub encrypted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MentionOutcome {
    Recorded,
    Missed,
    Ignored,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuthorTally {
    pub user_id: UserId,
    pub name: String,
    pub messages: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeTally {
    pub messages: i64,
    pub messages_week: i64,
    pub authors: i64,
    pub mine: i64,
    pub top_authors: Vec<AuthorTally>,
    pub hours_utc: Vec<(i64, i64)>,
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

type AfkRow = (i64, String, i64, Option<String>, Option<i64>, i64, i64);

const AFK_COLUMNS: &str = "user_id, reason, since, previous_status, until, absence_id, missed";

fn map_afk(row: AfkRow) -> StoredAfk {
    let (user_id, reason, since, previous_status, until, absence_id, missed) = row;
    StoredAfk {
        user_id: UserId::from_u64(user_id as u64),
        reason,
        since,
        previous_status,
        until,
        absence_id,
        missed,
    }
}

type MentionRow = (
    i64,
    i64,
    i64,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    i64,
    i64,
);

const MENTION_COLUMNS: &str =
    "user_id, message_id, absence_id, guild_id, channel_id, dm_id, author_id, created_at";

fn map_mention(row: MentionRow) -> AfkMentionRow {
    let (user_id, message_id, absence_id, guild_id, channel_id, dm_id, author_id, created_at) = row;
    AfkMentionRow {
        user_id: UserId::from_u64(user_id as u64),
        message_id: MessageId::from_u64(message_id as u64),
        absence_id,
        guild_id: guild_id.map(|id| GuildId::from_u64(id as u64)),
        channel_id: channel_id.map(|id| ChannelId::from_u64(id as u64)),
        dm_id: dm_id.map(|id| ChannelId::from_u64(id as u64)),
        author_id: UserId::from_u64(author_id as u64),
        created_at,
    }
}

pub async fn set_afk(pool: &SqlitePool, afk: &NewAfk<'_>) -> sqlx::Result<StoredAfk> {
    let row = sqlx::query_as::<_, AfkRow>(&format!(
        "INSERT INTO user_afk (user_id, reason, since, previous_status, until, absence_id)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET reason = excluded.reason, until = excluded.until
         RETURNING {AFK_COLUMNS}"
    ))
    .bind(afk.user_id.as_u64() as i64)
    .bind(afk.reason)
    .bind(afk.since)
    .bind(afk.previous_status)
    .bind(afk.until)
    .bind(afk.absence_id)
    .fetch_one(pool)
    .await?;
    Ok(map_afk(row))
}

pub async fn end_absence(
    pool: &SqlitePool,
    user_id: UserId,
    absence_id: Option<i64>,
    now: i64,
) -> sqlx::Result<Option<(StoredAfk, i64)>> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, AfkRow>(&format!(
        "DELETE FROM user_afk WHERE user_id = ?1 AND (?2 IS NULL OR absence_id = ?2)
         RETURNING {AFK_COLUMNS}"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(absence_id)
    .fetch_optional(&mut *tx)
    .await?;
    let Some(row) = row else {
        tx.commit().await?;
        return Ok(None);
    };
    let stored = map_afk(row);
    let closed = sqlx::query(
        "UPDATE user_afk_mentions SET closed_at = ? WHERE user_id = ? AND absence_id = ?",
    )
    .bind(now)
    .bind(user_id.as_u64() as i64)
    .bind(stored.absence_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some((stored, closed.rows_affected() as i64)))
}

pub async fn afk_of(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<StoredAfk>> {
    let row = sqlx::query_as::<_, AfkRow>(&format!(
        "SELECT {AFK_COLUMNS} FROM user_afk WHERE user_id = ?"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_afk))
}

pub async fn all_afk(pool: &SqlitePool) -> sqlx::Result<Vec<StoredAfk>> {
    let rows = sqlx::query_as::<_, AfkRow>(
        "SELECT a.user_id, a.reason, a.since, a.previous_status, a.until, a.absence_id, a.missed
         FROM user_afk a JOIN users u ON u.id = a.user_id
         WHERE u.deleted_at IS NULL",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_afk).collect())
}

pub async fn record_mention(
    pool: &SqlitePool,
    mention: &AfkMentionRow,
    cap: i64,
) -> sqlx::Result<MentionOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let user_id = mention.user_id.as_u64() as i64;
    let open = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM user_afk WHERE user_id = ? AND absence_id = ?",
    )
    .bind(user_id)
    .bind(mention.absence_id)
    .fetch_one(&mut *tx)
    .await?;
    if open == 0 {
        tx.commit().await?;
        return Ok(MentionOutcome::Ignored);
    }
    let kept = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM user_afk_mentions WHERE user_id = ? AND absence_id = ?",
    )
    .bind(user_id)
    .bind(mention.absence_id)
    .fetch_one(&mut *tx)
    .await?;
    let outcome = if kept >= cap {
        sqlx::query("UPDATE user_afk SET missed = missed + 1 WHERE user_id = ? AND absence_id = ?")
            .bind(user_id)
            .bind(mention.absence_id)
            .execute(&mut *tx)
            .await?;
        MentionOutcome::Missed
    } else {
        let inserted = sqlx::query(
            "INSERT INTO user_afk_mentions
             (user_id, message_id, absence_id, guild_id, channel_id, dm_id, author_id, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT (user_id, message_id) DO NOTHING",
        )
        .bind(user_id)
        .bind(mention.message_id.as_u64() as i64)
        .bind(mention.absence_id)
        .bind(mention.guild_id.map(|id| id.as_u64() as i64))
        .bind(mention.channel_id.map(|id| id.as_u64() as i64))
        .bind(mention.dm_id.map(|id| id.as_u64() as i64))
        .bind(mention.author_id.as_u64() as i64)
        .bind(mention.created_at)
        .execute(&mut *tx)
        .await?;
        if inserted.rows_affected() > 0 {
            MentionOutcome::Recorded
        } else {
            MentionOutcome::Ignored
        }
    };
    tx.commit().await?;
    Ok(outcome)
}

pub async fn mentions_of(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<AfkMentionRow>> {
    let rows = sqlx::query_as::<_, MentionRow>(&format!(
        "SELECT {MENTION_COLUMNS} FROM user_afk_mentions WHERE user_id = ?
         ORDER BY created_at, message_id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_mention).collect())
}

pub async fn visible_mentions(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<VisibleMention>> {
    let rows = mentions_of(pool, user_id).await?;
    if rows.is_empty() {
        return Ok(Vec::new());
    }
    let conversations: HashSet<ChannelId> = super::dms::conversation_ids(pool, user_id)
        .await?
        .into_iter()
        .collect();
    let mut visible: HashMap<GuildId, HashSet<ChannelId>> = HashMap::new();
    let mut in_channels: Vec<MessageId> = Vec::new();
    let mut in_dms: Vec<MessageId> = Vec::new();
    for row in &rows {
        match (row.guild_id, row.channel_id, row.dm_id) {
            (Some(guild_id), Some(channel_id), None) => {
                let seen = match visible.entry(guild_id) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(slot) => slot.insert(
                        super::roles::visible_channel_ids(pool, guild_id, user_id)
                            .await?
                            .unwrap_or_default()
                            .into_iter()
                            .collect(),
                    ),
                };
                if seen.contains(&channel_id) {
                    in_channels.push(row.message_id);
                }
            }
            (None, None, Some(dm_id)) if conversations.contains(&dm_id) => {
                in_dms.push(row.message_id);
            }
            _ => {}
        }
    }
    let mut found: HashMap<MessageId, (String, bool)> = HashMap::new();
    for message in super::messages::by_ids(pool, &in_channels).await? {
        if message.thread_id.is_none() {
            found.insert(message.id, (message.content, false));
        }
    }
    for message in super::dms::messages_by_ids(pool, &in_dms).await? {
        found.insert(message.id, (message.content, message.encrypted.is_some()));
    }
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            found
                .remove(&row.message_id)
                .map(|(content, encrypted)| VisibleMention {
                    row,
                    content,
                    encrypted,
                })
        })
        .collect())
}

pub async fn forget_mentions(
    pool: &SqlitePool,
    user_id: UserId,
    keep_absence: Option<i64>,
) -> sqlx::Result<u64> {
    let removed = sqlx::query(
        "DELETE FROM user_afk_mentions WHERE user_id = ?1 AND (?2 IS NULL OR absence_id <> ?2)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(keep_absence)
    .execute(pool)
    .await?;
    Ok(removed.rows_affected())
}

pub async fn sweep_mentions(
    pool: &SqlitePool,
    kept_before: i64,
    closed_before: i64,
) -> sqlx::Result<u64> {
    let removed = sqlx::query(
        "DELETE FROM user_afk_mentions
         WHERE created_at < ?1
            OR (closed_at IS NOT NULL AND closed_at < ?2)
            OR (closed_at IS NULL AND created_at < ?2 AND NOT EXISTS (
                SELECT 1 FROM user_afk a
                WHERE a.user_id = user_afk_mentions.user_id
                  AND a.absence_id = user_afk_mentions.absence_id))",
    )
    .bind(kept_before)
    .bind(closed_before)
    .execute(pool)
    .await?;
    Ok(removed.rows_affected())
}

pub async fn exported_voice_days(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<(i64, i64)>> {
    sqlx::query_as::<_, (i64, i64)>(
        "SELECT day, seconds FROM user_voice_stats WHERE user_id = ? ORDER BY day",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await
}

fn top_authors(rows: Vec<(i64, Option<String>, String, i64)>) -> Vec<AuthorTally> {
    rows.into_iter()
        .map(|(id, display, username, messages)| AuthorTally {
            user_id: UserId::from_u64(id as u64),
            name: display.filter(|name| !name.is_empty()).unwrap_or(username),
            messages,
        })
        .collect()
}

pub async fn scope_tally(
    pool: &SqlitePool,
    channel_ids: &[ChannelId],
    viewer: UserId,
    floor: MessageId,
    week: MessageId,
    limit: usize,
) -> sqlx::Result<ScopeTally> {
    if channel_ids.is_empty() {
        return Ok(ScopeTally {
            messages: 0,
            messages_week: 0,
            authors: 0,
            mine: 0,
            top_authors: Vec::new(),
            hours_utc: Vec::new(),
        });
    }
    let scope = super::id_list(channel_ids);
    let (messages, messages_week, authors, mine) = sqlx::query_as::<_, (i64, i64, i64, i64)>(
        "SELECT COUNT(*),
                COALESCE(SUM(m.id >= ?3), 0),
                COUNT(DISTINCT m.author_id),
                COALESCE(SUM(m.author_id = ?4), 0)
         FROM messages m
         WHERE m.channel_id IN (SELECT value FROM json_each(?1))
           AND m.deleted = 0 AND m.thread_id IS NULL AND m.id >= ?2",
    )
    .bind(&scope)
    .bind(floor.as_u64() as i64)
    .bind(week.as_u64() as i64)
    .bind(viewer.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    let ranked = sqlx::query_as::<_, (i64, Option<String>, String, i64)>(
        "SELECT m.author_id, u.display_name, u.username, COUNT(*) AS sent
         FROM messages m JOIN users u ON u.id = m.author_id
         WHERE m.channel_id IN (SELECT value FROM json_each(?1))
           AND m.deleted = 0 AND m.thread_id IS NULL AND m.id >= ?2
         GROUP BY m.author_id
         ORDER BY sent DESC, m.author_id
         LIMIT ?3",
    )
    .bind(&scope)
    .bind(floor.as_u64() as i64)
    .bind(limit.max(1) as i64)
    .fetch_all(pool)
    .await?;
    let hours_utc = sqlx::query_as::<_, (i64, i64)>(
        "SELECT (((m.id >> 22) + ?3) / 3600000) % 24 AS hour, COUNT(*)
         FROM messages m
         WHERE m.channel_id IN (SELECT value FROM json_each(?1))
           AND m.deleted = 0 AND m.thread_id IS NULL AND m.id >= ?2
         GROUP BY hour",
    )
    .bind(&scope)
    .bind(floor.as_u64() as i64)
    .bind(rcord_proto::ids::RCORD_EPOCH_MS as i64)
    .fetch_all(pool)
    .await?;
    Ok(ScopeTally {
        messages,
        messages_week,
        authors,
        mine,
        top_authors: top_authors(ranked),
        hours_utc,
    })
}

pub async fn channel_extremes(
    pool: &SqlitePool,
    channel_id: ChannelId,
) -> sqlx::Result<(Option<MessageId>, i64)> {
    let (first, pinned) = sqlx::query_as::<_, (Option<i64>, i64)>(
        "SELECT MIN(id), COALESCE(SUM(pinned), 0) FROM messages
         WHERE channel_id = ? AND deleted = 0 AND thread_id IS NULL",
    )
    .bind(channel_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok((first.map(|id| MessageId::from_u64(id as u64)), pinned))
}

pub async fn channel_ranking(
    pool: &SqlitePool,
    channel_ids: &[ChannelId],
    floor: MessageId,
    limit: usize,
) -> sqlx::Result<Vec<(ChannelId, String, i64)>> {
    if channel_ids.is_empty() {
        return Ok(Vec::new());
    }
    let rows = sqlx::query_as::<_, (i64, String, i64)>(
        "SELECT m.channel_id, c.name, COUNT(*) AS sent
         FROM messages m JOIN channels c ON c.id = m.channel_id
         WHERE m.channel_id IN (SELECT value FROM json_each(?1))
           AND m.deleted = 0 AND m.thread_id IS NULL AND m.id >= ?2
         GROUP BY m.channel_id
         ORDER BY sent DESC, m.channel_id
         LIMIT ?3",
    )
    .bind(super::id_list(channel_ids))
    .bind(floor.as_u64() as i64)
    .bind(limit.max(1) as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, name, sent)| (ChannelId::from_u64(id as u64), name, sent))
        .collect())
}

pub async fn membership_tally(
    pool: &SqlitePool,
    guild_id: GuildId,
    viewer: UserId,
    week_start: i64,
) -> sqlx::Result<(i64, i64, Option<i64>)> {
    sqlx::query_as::<_, (i64, i64, Option<i64>)>(
        "SELECT COUNT(*),
                COALESCE(SUM(CAST(strftime('%s', gm.joined_at) AS INTEGER) >= ?2), 0),
                MAX(CASE WHEN gm.user_id = ?3 THEN CAST(strftime('%s', gm.joined_at) AS INTEGER) END)
         FROM guild_members gm JOIN users u ON u.id = gm.user_id
         WHERE gm.guild_id = ?1 AND u.deleted_at IS NULL",
    )
    .bind(guild_id.as_u64() as i64)
    .bind(week_start)
    .bind(viewer.as_u64() as i64)
    .fetch_one(pool)
    .await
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
