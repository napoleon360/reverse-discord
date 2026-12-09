use super::begin_immediate;
use rcord_proto::ids::UserId;
use sqlx::SqlitePool;

pub const EMAIL_VERIFY: &str = "email_verify";
pub const PASSWORD_RESET: &str = "password_reset";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmailState {
    pub email: Option<String>,
    pub verified_at: Option<i64>,
    pub pending: Option<String>,
    pub username_changed_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Confirmation {
    Confirmed {
        user_id: UserId,
        email: String,
        previous: Option<String>,
    },
    Taken,
    Invalid,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reset {
    pub user_id: UserId,
    pub email: String,
    pub revoked_sessions: u64,
}

pub async fn state(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<EmailState> {
    let row = sqlx::query_as::<_, (Option<String>, Option<i64>, Option<String>, Option<i64>)>(
        "SELECT email, email_verified_at, pending_email, username_changed_at
         FROM users WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row
        .map(
            |(email, verified_at, pending, username_changed_at)| EmailState {
                email,
                verified_at,
                pending,
                username_changed_at,
            },
        )
        .unwrap_or_default())
}

pub async fn taken_by_other(pool: &SqlitePool, email: &str, user_id: UserId) -> sqlx::Result<bool> {
    let found =
        sqlx::query_scalar::<_, i64>("SELECT 1 FROM users WHERE email = ? AND id <> ? LIMIT 1")
            .bind(email)
            .bind(user_id.as_u64() as i64)
            .fetch_optional(pool)
            .await?;
    Ok(found.is_some())
}

pub async fn request_change(
    pool: &SqlitePool,
    user_id: UserId,
    email: &str,
    token_hash: &str,
    now: i64,
    expires_at: i64,
) -> sqlx::Result<bool> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let updated = sqlx::query(
        "UPDATE users SET pending_email = ?
         WHERE id = ? AND deleted_at IS NULL AND is_system = 0 AND is_bot = 0",
    )
    .bind(email)
    .bind(id)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if updated != 1 {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query("DELETE FROM account_tokens WHERE user_id = ? AND purpose = ?")
        .bind(id)
        .bind(EMAIL_VERIFY)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO account_tokens (token_hash, user_id, purpose, email, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(token_hash)
    .bind(id)
    .bind(EMAIL_VERIFY)
    .bind(email)
    .bind(now)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn confirm(pool: &SqlitePool, token_hash: &str, now: i64) -> sqlx::Result<Confirmation> {
    let mut tx = begin_immediate(pool).await?;
    let Some((user, email)) = sqlx::query_as::<_, (i64, String)>(
        "DELETE FROM account_tokens
         WHERE token_hash = ? AND purpose = ? AND expires_at > ?
         RETURNING user_id, email",
    )
    .bind(token_hash)
    .bind(EMAIL_VERIFY)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?
    else {
        tx.rollback().await?;
        return Ok(Confirmation::Invalid);
    };
    let current = sqlx::query_as::<_, (Option<String>, Option<i64>, Option<String>)>(
        "SELECT email, email_verified_at, pending_email FROM users
         WHERE id = ? AND deleted_at IS NULL AND is_disabled = 0",
    )
    .bind(user)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((previous, previous_verified, pending)) = current else {
        tx.commit().await?;
        return Ok(Confirmation::Invalid);
    };
    if pending.as_deref() != Some(email.as_str()) {
        tx.commit().await?;
        return Ok(Confirmation::Invalid);
    }
    let taken =
        sqlx::query_scalar::<_, i64>("SELECT 1 FROM users WHERE email = ? AND id <> ? LIMIT 1")
            .bind(&email)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?
            .is_some();
    if taken {
        sqlx::query("UPDATE users SET pending_email = NULL WHERE id = ?")
            .bind(user)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Confirmation::Taken);
    }
    sqlx::query(
        "UPDATE users SET email = pending_email, email_verified_at = ?, pending_email = NULL
         WHERE id = ?",
    )
    .bind(now)
    .bind(user)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM account_tokens WHERE user_id = ?")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Confirmation::Confirmed {
        user_id: UserId::from_u64(user as u64),
        email,
        previous: previous.filter(|_| previous_verified.is_some()),
    })
}

pub async fn remove(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<String>> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let previous = sqlx::query_as::<_, (Option<String>, Option<i64>)>(
        "SELECT email, email_verified_at FROM users WHERE id = ? AND deleted_at IS NULL",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE users SET email = NULL, email_verified_at = NULL, pending_email = NULL
         WHERE id = ?",
    )
    .bind(id)
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM account_tokens WHERE user_id = ?")
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(previous.and_then(|(email, verified)| email.filter(|_| verified.is_some())))
}

pub async fn reset_owner(pool: &SqlitePool, email: &str) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM users
         WHERE email = ? AND email_verified_at IS NOT NULL AND deleted_at IS NULL
           AND is_disabled = 0 AND is_bot = 0 AND is_system = 0",
    )
    .bind(email)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| UserId::from_u64(id as u64)))
}

pub async fn issue_reset(
    pool: &SqlitePool,
    user_id: UserId,
    email: &str,
    token_hash: &str,
    now: i64,
    expires_at: i64,
) -> sqlx::Result<()> {
    let id = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("DELETE FROM account_tokens WHERE user_id = ? AND purpose = ?")
        .bind(id)
        .bind(PASSWORD_RESET)
        .execute(&mut *tx)
        .await?;
    sqlx::query(
        "INSERT INTO account_tokens (token_hash, user_id, purpose, email, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(token_hash)
    .bind(id)
    .bind(PASSWORD_RESET)
    .bind(email)
    .bind(now)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await
}

pub async fn reset_target(
    pool: &SqlitePool,
    token_hash: &str,
    now: i64,
) -> sqlx::Result<Option<(UserId, String)>> {
    let row = sqlx::query_as::<_, (i64, String)>(
        "SELECT t.user_id, u.username FROM account_tokens t JOIN users u ON u.id = t.user_id
         WHERE t.token_hash = ? AND t.purpose = ? AND t.expires_at > ?
           AND u.deleted_at IS NULL AND u.is_disabled = 0",
    )
    .bind(token_hash)
    .bind(PASSWORD_RESET)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, username)| (UserId::from_u64(id as u64), username)))
}

pub async fn reset_password(
    pool: &SqlitePool,
    token_hash: &str,
    password_hash: &str,
    now: i64,
) -> sqlx::Result<Option<Reset>> {
    let mut tx = begin_immediate(pool).await?;
    let Some((user, email)) = sqlx::query_as::<_, (i64, String)>(
        "DELETE FROM account_tokens
         WHERE token_hash = ? AND purpose = ? AND expires_at > ?
           AND user_id IN (SELECT id FROM users WHERE deleted_at IS NULL AND is_disabled = 0)
         RETURNING user_id, email",
    )
    .bind(token_hash)
    .bind(PASSWORD_RESET)
    .bind(now)
    .fetch_optional(&mut *tx)
    .await?
    else {
        tx.rollback().await?;
        return Ok(None);
    };
    sqlx::query("UPDATE users SET password_hash = ? WHERE id = ?")
        .bind(password_hash)
        .bind(user)
        .execute(&mut *tx)
        .await?;
    let revoked_sessions =
        sqlx::query("UPDATE sessions SET revoked = 1 WHERE user_id = ? AND revoked = 0")
            .bind(user)
            .execute(&mut *tx)
            .await?
            .rows_affected();
    sqlx::query("DELETE FROM login_devices WHERE user_id = ?")
        .bind(user)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM account_tokens WHERE user_id = ? AND purpose = ?")
        .bind(user)
        .bind(PASSWORD_RESET)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(Some(Reset {
        user_id: UserId::from_u64(user as u64),
        email,
        revoked_sessions,
    }))
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let purged = sqlx::query("DELETE FROM account_tokens WHERE expires_at <= ?")
        .bind(now)
        .execute(pool)
        .await?;
    Ok(purged.rows_affected())
}
