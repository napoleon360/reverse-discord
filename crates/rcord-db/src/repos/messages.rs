use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::rest::Message;
use sqlx::SqlitePool;

pub(crate) type MessageRow = (i64, i64, i64, String, i32, Option<i64>, i32);

pub async fn insert(pool: &SqlitePool, msg: &Message) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO messages (id, channel_id, author_id, content, reply_to, edited) VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(msg.id.as_u64() as i64)
    .bind(msg.channel_id.as_u64() as i64)
    .bind(msg.author_id.as_u64() as i64)
    .bind(&msg.content)
    .bind(msg.reply_to.map(|id| id.as_u64() as i64))
    .bind(msg.edited as i32)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get(pool: &SqlitePool, id: MessageId) -> sqlx::Result<Option<Message>> {
    let row = sqlx::query_as::<_, MessageRow>(
        "SELECT id, channel_id, author_id, content, edited, reply_to, pinned FROM messages
         WHERE id = ? AND deleted = 0",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_message))
}

pub async fn list_before(
    pool: &SqlitePool,
    channel_id: ChannelId,
    before: Option<MessageId>,
    limit: i64,
) -> sqlx::Result<Vec<Message>> {
    let rows = if let Some(before) = before {
        sqlx::query_as::<_, MessageRow>(
            "SELECT id, channel_id, author_id, content, edited, reply_to, pinned FROM messages
             WHERE channel_id = ? AND deleted = 0 AND id < ?
             ORDER BY id DESC LIMIT ?",
        )
        .bind(channel_id.as_u64() as i64)
        .bind(before.as_u64() as i64)
        .bind(limit)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as::<_, MessageRow>(
            "SELECT id, channel_id, author_id, content, edited, reply_to, pinned FROM messages
             WHERE channel_id = ? AND deleted = 0
             ORDER BY id DESC LIMIT ?",
        )
        .bind(channel_id.as_u64() as i64)
        .bind(limit)
        .fetch_all(pool)
        .await?
    };
    Ok(rows.into_iter().map(map_message).collect())
}

pub async fn edit(pool: &SqlitePool, id: MessageId, content: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE messages SET content = ?, edited = 1 WHERE id = ?")
        .bind(content)
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn soft_delete(pool: &SqlitePool, id: MessageId) -> sqlx::Result<()> {
    sqlx::query("UPDATE messages SET deleted = 1, pinned = 0 WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub(crate) fn map_message(row: MessageRow) -> Message {
    let (id, channel_id, author_id, content, edited, reply_to, pinned) = row;
    Message {
        id: MessageId::from_u64(id as u64),
        channel_id: ChannelId::from_u64(channel_id as u64),
        author_id: UserId::from_u64(author_id as u64),
        content,
        edited: edited != 0,
        reply_to: reply_to.map(|id| MessageId::from_u64(id as u64)),
        pinned: pinned != 0,
        reactions: Vec::new(),
    }
}
