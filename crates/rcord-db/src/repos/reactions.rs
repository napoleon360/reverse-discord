use super::messages::{map_message, MessageRow, MESSAGE_COLUMNS};
use super::users::{map_user, UserRow};
use super::{begin_immediate, id_list};
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::rest::{Message, User};
use rcord_proto::social::{DmMessage, ReactionSummary};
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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinOutcome {
    Changed,
    Unchanged,
    LimitReached,
    Missing,
}

pub async fn add(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
) -> sqlx::Result<AddOutcome> {
    let table = board.reactions();
    let mut tx = begin_immediate(pool).await?;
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
            return Ok(AddOutcome::TooManyEmojis);
        }
    }
    let inserted = sqlx::query(&format!(
        "INSERT OR IGNORE INTO {table} (message_id, user_id, emoji) VALUES (?, ?, ?)"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(emoji)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(if inserted == 1 {
        AddOutcome::Added
    } else {
        AddOutcome::AlreadyPresent
    })
}

pub async fn remove(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
) -> sqlx::Result<bool> {
    let table = board.reactions();
    let deleted = sqlx::query(&format!(
        "DELETE FROM {table} WHERE message_id = ? AND user_id = ? AND emoji = ?"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(emoji)
    .execute(pool)
    .await?;
    Ok(deleted.rows_affected() > 0)
}

pub async fn summaries(
    pool: &SqlitePool,
    board: Board,
    message_ids: &[MessageId],
    viewer: UserId,
) -> sqlx::Result<HashMap<MessageId, Vec<ReactionSummary>>> {
    let mut grouped: HashMap<MessageId, Vec<ReactionSummary>> = HashMap::new();
    if message_ids.is_empty() {
        return Ok(grouped);
    }
    let table = board.reactions();
    let rows = sqlx::query_as::<_, (i64, String, i64, i64)>(&format!(
        "SELECT r.message_id, r.emoji, COUNT(*), MAX(r.user_id = ?)
         FROM {table} r
         WHERE r.message_id IN (SELECT value FROM json_each(?))
         GROUP BY r.message_id, r.emoji
         ORDER BY r.message_id, MIN(r.rowid)"
    ))
    .bind(viewer.as_u64() as i64)
    .bind(id_list(message_ids))
    .fetch_all(pool)
    .await?;
    for (message_id, emoji, count, mine) in rows {
        grouped
            .entry(MessageId::from_u64(message_id as u64))
            .or_default()
            .push(ReactionSummary {
                emoji,
                count: u32::try_from(count).unwrap_or(u32::MAX),
                me: mine != 0,
            });
    }
    Ok(grouped)
}

pub async fn attach(
    pool: &SqlitePool,
    messages: &mut [Message],
    viewer: UserId,
) -> sqlx::Result<()> {
    let ids: Vec<MessageId> = messages.iter().map(|message| message.id).collect();
    let mut grouped = summaries(pool, Board::Channel, &ids, viewer).await?;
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
    let ids: Vec<MessageId> = messages.iter().map(|message| message.id).collect();
    let mut grouped = summaries(pool, Board::Dm, &ids, viewer).await?;
    for message in messages {
        message.reactions = grouped.remove(&message.id).unwrap_or_default();
    }
    Ok(())
}

pub async fn users(
    pool: &SqlitePool,
    board: Board,
    message_id: MessageId,
    emoji: &str,
    limit: i64,
) -> sqlx::Result<(u32, Vec<User>)> {
    let table = board.reactions();
    let (count,) = sqlx::query_as::<_, (i64,)>(&format!(
        "SELECT COUNT(*) FROM {table} WHERE message_id = ? AND emoji = ?"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(emoji)
    .fetch_one(pool)
    .await?;
    let rows = sqlx::query_as::<_, UserRow>(&format!(
        "SELECT u.id, u.username, u.display_name, u.avatar_path, u.banner_path, u.bio, u.custom_status, u.is_bot + 2 * u.is_official, u.is_system
         FROM {table} r
         JOIN users u ON u.id = r.user_id
         WHERE r.message_id = ? AND r.emoji = ?
         ORDER BY r.rowid
         LIMIT ?"
    ))
    .bind(message_id.as_u64() as i64)
    .bind(emoji)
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
