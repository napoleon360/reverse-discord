use super::begin_immediate;
use rand::RngCore;
use rcord_proto::ids::UserId;
use rcord_proto::voice::constant_time_eq;
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

pub const BACKUP_SALT_BYTES: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TotpState {
    pub secret: Option<String>,
    pub enabled: bool,
    pub last_step: i64,
}

pub fn legacy_backup_code_hash(normalized: &str) -> String {
    hex::encode(Sha256::digest(normalized.as_bytes()))
}

pub fn salted_backup_code_hash(salt: &[u8], normalized: &str) -> String {
    let mut digest = Sha256::new();
    digest.update(salt);
    digest.update(normalized.as_bytes());
    hex::encode(digest.finalize())
}

fn stored_hash_matches(salt: Option<&str>, stored: &str, normalized: &str) -> bool {
    let candidate = match salt {
        Some(salt) => match hex::decode(salt) {
            Ok(salt) if salt.len() == BACKUP_SALT_BYTES => {
                salted_backup_code_hash(&salt, normalized)
            }
            _ => return false,
        },
        None => legacy_backup_code_hash(normalized),
    };
    constant_time_eq(candidate.as_bytes(), stored.as_bytes())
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
    store_backup_codes(&mut tx, id, backup_codes).await?;
    tx.commit().await?;
    Ok(true)
}

async fn store_backup_codes(
    tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
    id: i64,
    backup_codes: &[String],
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM user_backup_codes WHERE user_id = ?")
        .bind(id)
        .execute(&mut **tx)
        .await?;
    for code in backup_codes {
        let mut salt = [0u8; BACKUP_SALT_BYTES];
        rand::thread_rng().fill_bytes(&mut salt);
        sqlx::query("INSERT INTO user_backup_codes (user_id, code_hash, salt) VALUES (?, ?, ?)")
            .bind(id)
            .bind(salted_backup_code_hash(&salt, code))
            .bind(hex::encode(salt))
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}

pub async fn has_outdated_backup_codes(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<bool> {
    let (outdated,) = sqlx::query_as::<_, (i64,)>(
        "SELECT EXISTS (
             SELECT 1 FROM user_backup_codes WHERE user_id = ? AND used = 0 AND salt IS NULL
         )",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(outdated != 0)
}

pub async fn replace_backup_codes(
    pool: &SqlitePool,
    user_id: UserId,
    backup_codes: &[String],
) -> sqlx::Result<bool> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let (enabled,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM users WHERE id = ? AND totp_enabled = 1 AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if enabled == 0 {
        tx.rollback().await?;
        return Ok(false);
    }
    store_backup_codes(&mut tx, id, backup_codes).await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn stored_secrets(pool: &SqlitePool) -> sqlx::Result<Vec<(UserId, String)>> {
    let rows = sqlx::query_as::<_, (i64, String)>(
        "SELECT id, totp_secret FROM users WHERE totp_secret IS NOT NULL ORDER BY id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(id, secret)| (UserId::from_u64(id as u64), secret))
        .collect())
}

pub async fn replace_secret(
    pool: &SqlitePool,
    user_id: UserId,
    current: &str,
    replacement: &str,
) -> sqlx::Result<bool> {
    let replaced = sqlx::query("UPDATE users SET totp_secret = ? WHERE id = ? AND totp_secret = ?")
        .bind(replacement)
        .bind(user_id.as_u64() as i64)
        .bind(current)
        .execute(pool)
        .await?;
    Ok(replaced.rows_affected() > 0)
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
    let id = user_id.as_u64() as i64;
    let candidates = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT code_hash, salt FROM user_backup_codes
         WHERE user_id = ? AND used = 0
           AND EXISTS (SELECT 1 FROM users WHERE id = ? AND totp_enabled = 1)",
    )
    .bind(id)
    .bind(id)
    .fetch_all(pool)
    .await?;
    let mut matched = None;
    for (stored, salt) in &candidates {
        if stored_hash_matches(salt.as_deref(), stored, normalized) {
            matched = Some(stored.clone());
        }
    }
    let Some(stored) = matched else {
        return Ok(false);
    };
    let consumed = sqlx::query(
        "UPDATE user_backup_codes SET used = 1
         WHERE user_id = ? AND code_hash = ? AND used = 0
           AND EXISTS (SELECT 1 FROM users WHERE id = ? AND totp_enabled = 1)",
    )
    .bind(id)
    .bind(stored)
    .bind(id)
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
