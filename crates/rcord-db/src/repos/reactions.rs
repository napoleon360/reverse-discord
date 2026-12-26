use super::ignores::heard;
use super::messages::{map_message, MessageRow, MESSAGE_COLUMNS};
use super::users::{map_user, UserRow};
use super::{begin_immediate, id_list};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::rest::{Message, User};
use rcord_proto::social::{DmMessage, ReactionCountDetails, ReactionSummary};
use rcord_proto::super_reactions::SUPER_REACTION_WINDOW_SECS;
use sqlx::SqlitePool;
use std::collections::HashMap;

pub const MAX_DISTINCT_EMOJIS: i64 = 20;
pub const MAX_PINS: i64 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Board {
    Channel,
    Dm,
}

impl Board {
    const fn reactions(self) -> &'static str {
        match self {
            Self::Channel => "message_reactions",
            Self::Dm => "dm_message_reactions",
        }
    }

    pub(crate) const fn messages(self) -> &'static str {
        match self {
            Self::Channel => "messages",
            Self::Dm => "dm_messages",
        }
    }

    pub(crate) const fn parent(self) -> &'static str {
        match self {
            Self::Channel => "channel_id",
            Self::Dm => "dm_id",
        }
    }

    const fn pinnable(self) -> &'static str {
        match self {
            Self::Channel => "AND thread_id IS NULL",
            Self::Dm => "",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AddOutcome {
    Added,
    AlreadyPresent,
    TooManyEmojis,
    LimitReached,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BurstAllowance {
    pub now: i64,
    pub instance_limit: u32,
    pub guild_id: Option<GuildId>,
    pub guild_limit: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BurstUsage {
    pub instance_used: u32,
    pub instance_oldest: Option<i64>,
    pub guild_used: u32,
    pub guild_oldest: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinOutcome {
    Changed,
    Unchanged,
    LimitReached,
    Missing,
}

fn count_of(value: i64) -> u32 {
    u32::try_from(value.max(0)).unwrap_or(u32::MAX)
}

async fn usage_in<'c, E>(
    executor: E,
    user_id: UserId,
    guild_id: Option<GuildId>,
    since: i64,
) -> sqlx::Result<BurstUsage>
where
    E: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let (instance_used, instance_oldest, guild_used, guild_oldest) =
        sqlx::query_as::<_, (i64, Option<i64>, i64, Option<i64>)>(
            "SELECT COUNT(*), MIN(used_at),
                    COALESCE(SUM(guild_id IS ?2 AND ?2 IS NOT NULL), 0),
                    MIN(CASE WHEN guild_id IS ?2 AND ?2 IS NOT NULL THEN used_at END)
             FROM super_reaction_uses
             WHERE user_id = ?1 AND used_at > ?3",
        )
        .bind(user_id.as_u64() as i64)
        .bind(guild_id.map(|id| id.as_u64() as i64))
        .bind(since)
        .fetch_one(executor)
        .await?;
    Ok(BurstUsage {
        instance_used: count_of(instance_used),
        instance_oldest,
        guild_used: count_of(guild_used),
        guild_oldest,
    })
}

pub async fn purge_burst_uses(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM super_reaction_uses WHERE used_at <= ?")
            .bind(now - SUPER_REACTION_WINDOW_SECS)
            .execute(pool)
            .await?
            .rows_affected(),
    )
}

pub async fn burst_usage(
    pool: &SqlitePool,
    user_id: UserId,
    guild_id: Option<GuildId>,
    now: i64,
) -> sqlx::Result<BurstUsage> {
    usage_in(pool, user_id, guild_id, now - SUPER_REACTION_WINDOW_SECS).await
}

pub async fn add(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
    burst: Option<BurstAllowance>,
) -> sqlx::Result<AddOutcome> {
    Ok(add_counted(pool, board, message_id, user_id, emoji, burst)
        .await?
        .0)
}

async fn held_in<'c, E>(
    executor: E,
    board: Board,
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
) -> sqlx::Result<u32>
where
    E: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let table = board.reactions();
    let (held,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COUNT(*) FROM {table} WHERE message_id = ? AND user_id = ? AND emoji = ?"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(emoji)
    .fetch_one(executor)
    .await?;
    Ok(count_of(held))
}

pub async fn add_counted(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
    burst: Option<BurstAllowance>,
) -> sqlx::Result<(AddOutcome, u32)> {
    let table = board.reactions();
    let mut tx = begin_immediate(pool).await?;
    let present = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT 1 FROM {table} WHERE message_id = ? AND user_id = ? AND emoji = ? AND burst = ?"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(emoji)
    .bind(burst.is_some())
    .fetch_optional(&mut *tx)
    .await?
    .is_some();
    if present {
        tx.rollback().await?;
        return Ok((AddOutcome::AlreadyPresent, 0));
    }
    let known = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT user_id FROM {table} WHERE message_id = ? AND emoji = ? LIMIT 1"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(emoji)
    .fetch_optional(&mut *tx)
    .await?
    .is_some();
    if !known {
        let (distinct,) = sqlx::query_as::<_, (i64,)>(&format!(
            "SELECT COUNT(DISTINCT emoji) FROM {table} WHERE message_id = ?"
        ))
        .bind(message_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
        if distinct >= MAX_DISTINCT_EMOJIS {
            tx.rollback().await?;
            return Ok((AddOutcome::TooManyEmojis, 0));
        }
    }
    if let Some(allowance) = burst {
        let since = allowance.now - SUPER_REACTION_WINDOW_SECS;
        let usage = usage_in(&mut *tx, user_id, allowance.guild_id, since).await?;
        let guild_full = allowance
            .guild_limit
            .is_some_and(|limit| allowance.guild_id.is_some() && usage.guild_used >= limit);
        if usage.instance_used >= allowance.instance_limit || guild_full {
            tx.rollback().await?;
            return Ok((AddOutcome::LimitReached, 0));
        }
        sqlx::query("DELETE FROM super_reaction_uses WHERE user_id = ? AND used_at <= ?")
            .bind(user_id.as_u64() as i64)
            .bind(since)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO super_reaction_uses (user_id, guild_id, used_at) VALUES (?, ?, ?)",
        )
        .bind(user_id.as_u64() as i64)
        .bind(allowance.guild_id.map(|id| id.as_u64() as i64))
        .bind(allowance.now)
        .execute(&mut *tx)
        .await?;
    }
    sqlx::query(&format!(
        "INSERT INTO {table} (message_id, user_id, emoji, burst) VALUES (?, ?, ?, ?)"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(emoji)
    .bind(burst.is_some())
    .execute(&mut *tx)
    .await?;
    let held = held_in(&mut *tx, board, message_id, user_id, emoji).await?;
    tx.commit().await?;
    Ok((AddOutcome::Added, held))
}

pub async fn remove(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
    burst: bool,
) -> sqlx::Result<bool> {
    Ok(
        remove_counted(pool, board, message_id, user_id, emoji, burst)
            .await?
            .is_some(),
    )
}

pub async fn remove_counted(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
    burst: bool,
) -> sqlx::Result<Option<u32>> {
    let table = board.reactions();
    let mut tx = begin_immediate(pool).await?;
    let deleted = sqlx::query(&format!(
        "DELETE FROM {table} WHERE message_id = ? AND user_id = ? AND emoji = ? AND burst = ?"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(emoji)
    .bind(burst)
    .execute(&mut *tx)
    .await?;
    if deleted.rows_affected() == 0 {
        tx.rollback().await?;
        return Ok(None);
    }
    let held = held_in(&mut *tx, board, message_id, user_id, emoji).await?;
    tx.commit().await?;
    Ok(Some(held))
}

pub async fn kinds_held(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
) -> sqlx::Result<u32> {
    held_in(pool, board, message_id, user_id, emoji).await
}

pub async fn guild_burst_limit(pool: &SqlitePool, guild_id: GuildId) -> sqlx::Result<Option<u32>> {
    let stored = sqlx::query_as::<_, (i64,)>(
        "SELECT per_hour FROM guild_super_reactions WHERE guild_id = ?",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(stored.map(|(per_hour,)| count_of(per_hour)))
}

pub async fn set_guild_burst_limit(
    pool: &SqlitePool,
    guild_id: GuildId,
    per_hour: Option<u32>,
) -> sqlx::Result<bool> {
    let changed = match per_hour {
        Some(value) => sqlx::query(
            "INSERT INTO guild_super_reactions (guild_id, per_hour) VALUES (?, ?)
             ON CONFLICT (guild_id) DO UPDATE SET per_hour = excluded.per_hour
             WHERE per_hour <> excluded.per_hour",
        )
        .bind(guild_id.as_u64() as i64)
        .bind(i64::from(value))
        .execute(pool)
        .await?
        .rows_affected(),
        None => sqlx::query("DELETE FROM guild_super_reactions WHERE guild_id = ?")
            .bind(guild_id.as_u64() as i64)
            .execute(pool)
            .await?
            .rows_affected(),
    };
    Ok(changed > 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lens {
    Everyone,
    Personal,
}

impl Lens {
    fn condition(self, viewer: &str, author: &str) -> String {
        match self {
            Self::Everyone => "1 = 1".to_string(),
            Self::Personal => heard(viewer, author),
        }
    }
}

pub async fn summaries(
    pool: &SqlitePool,
    board: Board,
    message_ids: &[MessageId],
    viewer: UserId,
) -> sqlx::Result<HashMap<MessageId, Vec<ReactionSummary>>> {
    summaries_through(pool, board, message_ids, viewer, Lens::Personal).await
}

async fn summaries_through(
    pool: &SqlitePool,
    board: Board,
    message_ids: &[MessageId],
    viewer: UserId,
    lens: Lens,
) -> sqlx::Result<HashMap<MessageId, Vec<ReactionSummary>>> {
    let mut grouped: HashMap<MessageId, Vec<ReactionSummary>> = HashMap::new();
    if message_ids.is_empty() {
        return Ok(grouped);
    }
    let table = board.reactions();
    let rows = sqlx::query_as::<_, (i64, String, i64, i64, i64, i64)>(&format!(
        "SELECT r.message_id, r.emoji, SUM(r.burst = 0), SUM(r.burst = 1),
                MAX(r.user_id = ?1 AND r.burst = 0), MAX(r.user_id = ?1 AND r.burst = 1)
         FROM {table} r
         WHERE r.message_id IN (SELECT value FROM json_each(?2)) AND {visible}
         GROUP BY r.message_id, r.emoji
         ORDER BY r.message_id, MIN(r.rowid)",
        visible = lens.condition("?1", "r.user_id"),
    ))
    .bind(viewer.as_u64() as i64)
    .bind(id_list(message_ids))
    .fetch_all(pool)
    .await?;
    for (message_id, emoji, normal, burst, mine, mine_burst) in rows {
        let count_details = ReactionCountDetails {
            normal: count_of(normal),
            burst: count_of(burst),
        };
        grouped
            .entry(MessageId::from_u64(message_id as u64))
            .or_default()
            .push(ReactionSummary {
                emoji,
                count: count_details.normal.saturating_add(count_details.burst),
                count_details,
                me: mine != 0,
                me_burst: mine_burst != 0,
            });
    }
    Ok(grouped)
}

pub async fn attach(
    pool: &SqlitePool,
    messages: &mut [Message],
    viewer: UserId,
) -> sqlx::Result<()> {
    attach_through(pool, messages, viewer, Lens::Personal).await
}

pub async fn attach_shared(
    pool: &SqlitePool,
    messages: &mut [Message],
    viewer: UserId,
) -> sqlx::Result<()> {
    attach_through(pool, messages, viewer, Lens::Everyone).await
}

async fn attach_through(
    pool: &SqlitePool,
    messages: &mut [Message],
    viewer: UserId,
    lens: Lens,
) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = messages.iter().map(|message| message.id).collect();
    let mut grouped = summaries_through(pool, Board::Channel, &ids, viewer, lens).await?;
    for message in messages {
        message.reactions = grouped.remove(&message.id).unwrap_or_default();
    }
    Ok(())
}

pub async fn attach_dm(
    pool: &SqlitePool,
    messages: &mut [DmMessage],
    viewer: UserId,
) -> sqlx::Result<()> {
    attach_dm_through(pool, messages, viewer, Lens::Personal).await
}

pub async fn attach_dm_shared(
    pool: &SqlitePool,
    messages: &mut [DmMessage],
    viewer: UserId,
) -> sqlx::Result<()> {
    attach_dm_through(pool, messages, viewer, Lens::Everyone).await
}

async fn attach_dm_through(
    pool: &SqlitePool,
    messages: &mut [DmMessage],
    viewer: UserId,
    lens: Lens,
) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = messages.iter().map(|message| message.id).collect();
    let mut grouped = summaries_through(pool, Board::Dm, &ids, viewer, lens).await?;
    for message in messages {
        message.reactions = grouped.remove(&message.id).unwrap_or_default();
    }
    Ok(())
}

pub async fn users(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    viewer: UserId,
    emoji: &str,
    burst: bool,
    limit: i64,
) -> sqlx::Result<(u32, Vec<User>)> {
    let table = board.reactions();
    let (count,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COUNT(*) FROM {table} r
         WHERE r.message_id = ? AND r.emoji = ? AND r.burst = ? AND {}",
        heard("?", "r.user_id")
    ))
    .bind(message_id.as_u64() as i64)
    .bind(emoji)
    .bind(burst)
    .bind(viewer.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, UserRow>(&format!(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status, u.is_bot + 2 * u.is_official, u.is_system
         FROM {table} r
         JOIN users u ON u.id = r.user_id
         WHERE r.message_id = ? AND r.emoji = ? AND r.burst = ? AND {}
         ORDER BY r.rowid
         LIMIT ?",
        heard("?", "r.user_id")
    ))
    .bind(message_id.as_u64() as i64)
    .bind(emoji)
    .bind(burst)
    .bind(viewer.as_u64() as i64)
    .bind(limit)
    .fetch_all(pool)
    .await?;
    Ok((
        u32::try_from(count).unwrap_or(u32::MAX),
        rows.into_iter().map(map_user).collect(),
    ))
}

pub async fn set_pinned(
    pool: &SqlitePool,
    board: Board,
    parent_id: ChannelId,
    message_id: MessageId,
    pinned: bool,
) -> sqlx::Result<PinOutcome> {
    let table = board.messages();
    let parent = board.parent();
    let mut tx = begin_immediate(pool).await?;
    let current = sqlx::query_as::<_, (i32,)>(&format!(
        "SELECT pinned FROM {table} WHERE id = ? AND {parent} = ? AND deleted = 0 {}",
        board.pinnable()
    ))
    .bind(message_id.as_u64() as i64)
    .bind(parent_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((current,)) = current else {
        tx.rollback().await?;
        return Ok(PinOutcome::Missing);
    };
    if (current != 0) == pinned {
        tx.rollback().await?;
        return Ok(PinOutcome::Unchanged);
    }
    if pinned {
        let (count,) = sqlx::query_as::<_, (i64,)>(&format!(
            "SELECT COUNT(*) FROM {table} WHERE {parent} = ? AND pinned = 1 AND deleted = 0"
        ))
        .bind(parent_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
        if count >= MAX_PINS {
            tx.rollback().await?;
            return Ok(PinOutcome::LimitReached);
        }
    }
    sqlx::query(&format!("UPDATE {table} SET pinned = ? WHERE id = ?"))
        .bind(pinned)
        .bind(message_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(PinOutcome::Changed)
}

pub async fn list_pinned(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query_as::<_, MessageRow>(&format!(
        "SELECT {MESSAGE_COLUMNS} FROM messages
         WHERE channel_id = ? AND pinned = 1 AND deleted = 0
         ORDER BY id DESC LIMIT ?"
    ))
    .bind(channel_id.as_u64() as i64)
    .bind(MAX_PINS)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_message).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_board_names_its_own_tables() {
        assert_eq!(Board::Channel.reactions(), "message_reactions");
        assert_eq!(Board::Channel.messages(), "messages");
        assert_eq!(Board::Channel.parent(), "channel_id");
        assert_eq!(Board::Dm.reactions(), "dm_message_reactions");
        assert_eq!(Board::Dm.messages(), "dm_messages");
        assert_eq!(Board::Dm.parent(), "dm_id");
    }
}
