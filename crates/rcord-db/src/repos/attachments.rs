use rcord_proto::ids::{AttachmentId, MessageId};
use sqlx::SqlitePool;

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
