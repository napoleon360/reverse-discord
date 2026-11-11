use rcord_proto::ids::{AttachmentId, GuildId, MessageId};
use sqlx::SqlitePool;

type AttachmentRow = (i64, i64, i64, String, String, Option<String>, i64);

#[derive(Clone, Debug)]
pub struct StoredAttachment {
    pub id: AttachmentId,
    pub message_id: MessageId,
    pub guild_id: GuildId,
    pub filename: String,
    pub stored_name: String,
    pub content_type: Option<String>,
    pub size_bytes: i64,
}

pub async fn insert(
    pool: &SqlitePool,
    id: AttachmentId,
    message_id: MessageId,
    filename: &str,
    stored_name: &str,
    content_type: Option<&str>,
    size_bytes: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO attachments (id, message_id, filename, stored_name, content_type, size_bytes)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(id.as_u64() as i64)
    .bind(message_id.as_u64() as i64)
    .bind(filename)
    .bind(stored_name)
    .bind(content_type)
    .bind(size_bytes)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn get(pool: &SqlitePool, id: AttachmentId) -> sqlx::Result<Option<StoredAttachment>> {
    let row = sqlx::query_as::<_, AttachmentRow>(
        "SELECT a.id, a.message_id, c.guild_id, a.filename, a.stored_name, a.content_type, a.size_bytes
         FROM attachments a
         JOIN messages m ON m.id = a.message_id
         JOIN channels c ON c.id = m.channel_id
         WHERE a.id = ? AND m.deleted = 0",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map_attachment))
}

pub async fn list_for_message(
    pool: &SqlitePool,
    message_id: MessageId,
) -> sqlx::Result<Vec<StoredAttachment>> {
    let rows = sqlx::query_as::<_, AttachmentRow>(
        "SELECT a.id, a.message_id, c.guild_id, a.filename, a.stored_name, a.content_type, a.size_bytes
         FROM attachments a
         JOIN messages m ON m.id = a.message_id
         JOIN channels c ON c.id = m.channel_id
         WHERE a.message_id = ? AND m.deleted = 0
         ORDER BY a.id",
    )
    .bind(message_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_attachment).collect())
}

fn map_attachment(row: AttachmentRow) -> StoredAttachment {
    let (id, message_id, guild_id, filename, stored_name, content_type, size_bytes) = row;
    StoredAttachment {
        id: AttachmentId::from_u64(id as u64),
        message_id: MessageId::from_u64(message_id as u64),
        guild_id: GuildId::from_u64(guild_id as u64),
        filename,
        stored_name,
        content_type,
        size_bytes,
    }
}
