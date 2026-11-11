use super::messages::{map_message, MessageRow};
use super::{begin_immediate, id_list};
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::rest::Message;
use rcord_proto::social::ReactionSummary;
use sqlx::SqlitePool;
use std::collections::HashMap;

pub const MAX_DISTINCT_EMOJIS: i64 = 20;
pub const MAX_PINS: i64 = 50;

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
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
) -> sqlx::Result<AddOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let known = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM message_reactions WHERE message_id = ? AND emoji = ? LIMIT 1",
    )
    .bind(message_id.as_u64() as i64)
    .bind(emoji)
    .fetch_optional(&mut *tx)
    .await?
    .is_some();
    if !known {
        let (distinct,) = sqlx::query_as::<_, (i64,)>(
            "SELECT COUNT(DISTINCT emoji) FROM message_reactions WHERE message_id = ?",
        )
        .bind(message_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
        if distinct >= MAX_DISTINCT_EMOJIS {
            tx.rollback().await?;
            return Ok(AddOutcome::TooManyEmojis);
        }
    }
    let inserted = sqlx::query(
        "INSERT OR IGNORE INTO message_reactions (message_id, user_id, emoji) VALUES (?, ?, ?)",
    )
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
    message_id: MessageId,
    user_id: UserId,
    emoji: &str,
) -> sqlx::Result<bool> {
    let deleted = sqlx::query(
        "DELETE FROM message_reactions WHERE message_id = ? AND user_id = ? AND emoji = ?",
    )
    .bind(message_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(emoji)
    .execute(pool)
    .await?;
    Ok(deleted.rows_affected() > 0)
}

pub async fn summaries(
    pool: &SqlitePool,
    message_ids: &[MessageId],
    viewer: UserId,
) -> sqlx::Result<HashMap<MessageId, Vec<ReactionSummary>>> {
    let mut grouped: HashMap<MessageId, Vec<ReactionSummary>> = HashMap::new();
    if message_ids.is_empty() {
        return Ok(grouped);
    }
    let rows = sqlx::query_as::<_, (i64, String, i64, i64)>(
        "SELECT r.message_id, r.emoji, COUNT(*), MAX(r.user_id = ?)
         FROM message_reactions r
         WHERE r.message_id IN (SELECT value FROM json_each(?))
         GROUP BY r.message_id, r.emoji
         ORDER BY r.message_id, MIN(r.rowid)",
    )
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
    let mut grouped = summaries(pool, &ids, viewer).await?;
    for message in messages {
        message.reactions = grouped.remove(&message.id).unwrap_or_default();
    }
    Ok(())
}

pub async fn set_pinned(
    pool: &SqlitePool,
    channel_id: ChannelId,
    message_id: MessageId,
    pinned: bool,
) -> sqlx::Result<PinOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let current = sqlx::query_as::<_, (i32,)>(
        "SELECT pinned FROM messages WHERE id = ? AND channel_id = ? AND deleted = 0",
    )
    .bind(message_id.as_u64() as i64)
    .bind(channel_id.as_u64() as i64)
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
        let (count,) = sqlx::query_as::<_, (i64,)>(
            "SELECT COUNT(*) FROM messages WHERE channel_id = ? AND pinned = 1 AND deleted = 0",
        )
        .bind(channel_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
        if count >= MAX_PINS {
            tx.rollback().await?;
            return Ok(PinOutcome::LimitReached);
        }
    }
    sqlx::query("UPDATE messages SET pinned = ? WHERE id = ?")
        .bind(pinned)
        .bind(message_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(PinOutcome::Changed)
}

pub async fn list_pinned(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<Vec<Message>> {
    let rows = sqlx::query_as::<_, MessageRow>(
        "SELECT id, channel_id, author_id, content, edited, reply_to, pinned FROM messages
         WHERE channel_id = ? AND pinned = 1 AND deleted = 0
         ORDER BY id DESC LIMIT ?",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(MAX_PINS)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_message).collect())
}
