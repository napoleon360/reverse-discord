use super::begin_immediate;
use sqlx::SqlitePool;

const BATCH: i64 = 500;

fn window(days: i64) -> String {
    format!("-{} days", days.max(1))
}

async fn drain(pool: &SqlitePool, statement: &str, days: i64) -> sqlx::Result<u64> {
    let window = window(days);
    let mut removed = 0u64;
    loop {
        let mut tx = begin_immediate(pool).await?;
        let batch = sqlx::query(statement)
            .bind(&window)
            .bind(BATCH)
            .execute(&mut *tx)
            .await?
            .rows_affected();
        tx.commit().await?;
        removed += batch;
        if batch < BATCH as u64 {
            return Ok(removed);
        }
        tokio::task::yield_now().await;
    }
}

pub async fn expire_messages(pool: &SqlitePool, days: i64) -> sqlx::Result<u64> {
    let channel = drain(
        pool,
        "DELETE FROM messages WHERE id IN (
             SELECT id FROM messages WHERE created_at < datetime('now', ?) LIMIT ?)",
        days,
    )
    .await?;
    let direct = drain(
        pool,
        "DELETE FROM dm_messages WHERE id IN (
             SELECT id FROM dm_messages WHERE created_at < datetime('now', ?) LIMIT ?)",
        days,
    )
    .await?;
    Ok(channel + direct)
}

pub async fn expire_attachments(pool: &SqlitePool, days: i64) -> sqlx::Result<u64> {
    drain(
        pool,
        "DELETE FROM attachments WHERE id IN (
             SELECT id FROM attachments
             WHERE created_at < datetime('now', ?)
               AND (message_id IS NOT NULL OR dm_message_id IS NOT NULL)
             LIMIT ?)",
        days,
    )
    .await
}

pub async fn expire_audit_entries(pool: &SqlitePool, days: i64) -> sqlx::Result<u64> {
    drain(
        pool,
        "DELETE FROM audit_logs WHERE id IN (
             SELECT id FROM audit_logs
             WHERE created_at < CAST(strftime('%s', 'now', ?) AS INTEGER)
             LIMIT ?)",
        days,
    )
    .await
}
