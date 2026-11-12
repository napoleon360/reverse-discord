use super::begin_immediate;
use rcord_proto::ids::UserId;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TotpState {
    pub secret: Option<String>,
    pub enabled: bool,
    pub last_step: i64,
}

pub fn backup_code_hash(normalized: &str) -> String {
    hex::encode(Sha256::digest(normalized.as_bytes()))
}

pub async fn totp_state(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<TotpState>> {
    let row = sqlx::query_as::<_, (Option<String>, i64, i64)>(
        "SELECT totp_secret, totp_enabled, totp_last_step FROM users
         WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(secret, enabled, last_step)| TotpState {
        secret,
        enabled: enabled != 0,
        last_step,
    }))
}

pub async fn set_pending_secret(
    pool: &SqlitePool,
    user_id: UserId,
    secret: &str,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE users SET totp_secret = ?, totp_last_step = 0
         WHERE id = ? AND totp_enabled = 0 AND deleted_at IS NULL",
    )
    .bind(secret)
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(updated.rows_affected() > 0)
}

pub async fn enable(
    pool: &SqlitePool,
    user_id: UserId,
    step: i64,
    backup_codes: &[String],
) -> sqlx::Result<bool> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let enabled = sqlx::query(
        "UPDATE users SET totp_enabled = 1, totp_last_step = ?
         WHERE id = ? AND totp_enabled = 0 AND totp_secret IS NOT NULL AND deleted_at IS NULL",
    )
    .bind(step)
    .bind(id)
    .execute(&mut *tx)
    .await?;
    if enabled.rows_affected() == 0 {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query("DELETE FROM user_backup_codes WHERE user_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    for code in backup_codes {
        sqlx::query("INSERT INTO user_backup_codes (user_id, code_hash) VALUES (?, ?)")
            .bind(id)
            .bind(backup_code_hash(code))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(true)
}

pub async fn claim_step(pool: &SqlitePool, user_id: UserId, step: i64) -> sqlx::Result<bool> {
    let claimed = sqlx::query(
        "UPDATE users SET totp_last_step = ?
         WHERE id = ? AND totp_enabled = 1 AND totp_last_step < ?",
    )
    .bind(step)
    .bind(user_id.as_u64() as i64)
    .bind(step)
    .execute(pool)
    .await?;
    Ok(claimed.rows_affected() > 0)
}

pub async fn consume_backup_code(
    pool: &SqlitePool,
    user_id: UserId,
    normalized: &str,
) -> sqlx::Result<bool> {
    let consumed = sqlx::query(
        "UPDATE user_backup_codes SET used = 1
         WHERE user_id = ? AND code_hash = ? AND used = 0
           AND EXISTS (SELECT 1 FROM users WHERE id = ? AND totp_enabled = 1)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(backup_code_hash(normalized))
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(consumed.rows_affected() > 0)
}

pub async fn disable(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<bool> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let disabled = sqlx::query(
        "UPDATE users SET totp_enabled = 0, totp_secret = NULL, totp_last_step = 0
         WHERE id = ? AND (totp_enabled = 1 OR totp_secret IS NOT NULL)",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM user_backup_codes WHERE user_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(disabled.rows_affected() > 0)
}
