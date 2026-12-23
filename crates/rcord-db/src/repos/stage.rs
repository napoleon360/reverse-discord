use rcord_proto::ids::{ChannelId, UserId};
use sqlx::SqlitePool;

pub async fn topic(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar("SELECT stage_topic FROM stage_channels WHERE channel_id = ?")
        .bind(channel_id.as_u64() as i64)
        .fetch_optional(pool)
        .await
}

pub async fn set_topic(
    pool: &SqlitePool,
    channel_id: ChannelId,
    topic: &str,
    editor: UserId,
    now: i64,
) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE stage_channels SET stage_topic = ?, topic_set_by = ?, topic_set_at = ?
         WHERE channel_id = ?",
    )
    .bind(topic)
    .bind(editor.as_u64() as i64)
    .bind(now)
    .bind(channel_id.as_u64() as i64)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(changed > 0)
}

pub async fn grant_speaker(
    pool: &SqlitePool,
    channel_id: ChannelId,
    user_id: UserId,
    promoted_by: Option<UserId>,
    now: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO stage_speakers (channel_id, user_id, promoted_by, promoted_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT (channel_id, user_id) DO UPDATE SET
             promoted_by = excluded.promoted_by,
             promoted_at = excluded.promoted_at",
    )
    .bind(channel_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(promoted_by.map(|id| id.as_u64() as i64))
    .bind(now)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn revoke_speaker(
    pool: &SqlitePool,
    channel_id: ChannelId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM stage_speakers WHERE channel_id = ? AND user_id = ?")
        .bind(channel_id.as_u64() as i64)
        .bind(user_id.as_u64() as i64)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(removed > 0)
}

pub async fn is_speaker(
    pool: &SqlitePool,
    channel_id: ChannelId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM stage_speakers WHERE channel_id = ? AND user_id = ?")
            .bind(channel_id.as_u64() as i64)
            .bind(user_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?;
    Ok(found.is_some())
}

pub async fn has_speakers(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<bool> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM stage_speakers WHERE channel_id = ? LIMIT 1")
            .bind(channel_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?;
    Ok(found.is_some())
}

pub async fn clear_speakers(pool: &SqlitePool, channel_id: ChannelId) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM stage_speakers WHERE channel_id = ?")
            .bind(channel_id.as_u64() as i64)
            .execute(pool)
            .await?
            .rows_affected(),
    )
}
