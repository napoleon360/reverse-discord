use super::begin_immediate;
use super::sessions::token_hash;
use rcord_proto::ids::UserId;
use sqlx::SqlitePool;

pub const DEVICES_PER_USER: i64 = 20;
pub const DEVICE_IDLE_SECS: i64 = 180 * 24 * 3600;

pub async fn owner(pool: &SqlitePool, token: &str, now: i64) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT d.user_id FROM login_devices d
         JOIN users u ON u.id = d.user_id
         WHERE d.token_hash = ? AND d.last_used_at > ? AND u.deleted_at IS NULL",
    )
    .bind(token_hash(token))
    .bind(now.saturating_sub(DEVICE_IDLE_SECS))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| UserId::from_u64(id as u64)))
}

pub async fn remember(
    pool: &SqlitePool,
    user_id: UserId,
    token: &str,
    now: i64,
) -> sqlx::Result<()> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "INSERT INTO login_devices (token_hash, user_id, created_at, last_used_at)
         VALUES (?1, ?2, ?3, ?3)
         ON CONFLICT (token_hash) DO UPDATE SET last_used_at = excluded.last_used_at
         WHERE login_devices.user_id = excluded.user_id",
    )
    .bind(token_hash(token))
    .bind(id)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM login_devices WHERE user_id = ?1 AND token_hash NOT IN (
             SELECT token_hash FROM login_devices WHERE user_id = ?1
             ORDER BY last_used_at DESC, created_at DESC LIMIT ?2
         )",
    )
    .bind(id)
    .bind(DEVICES_PER_USER)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub async fn forget_user(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<u64> {
    let forgotten = sqlx::query("DELETE FROM login_devices WHERE user_id = ?")
        .bind(user_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(forgotten.rows_affected())
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let purged = sqlx::query("DELETE FROM login_devices WHERE last_used_at <= ?")
        .bind(now.saturating_sub(DEVICE_IDLE_SECS))
        .execute(pool)
        .await?;
    Ok(purged.rows_affected())
}
