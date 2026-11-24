use rcord_proto::ids::{SessionId, UserId};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

#[derive(Clone, Copy, Debug)]
pub struct NewSession<'a> {
    pub id: SessionId,
    pub token: &'a str,
    pub user_id: UserId,
    pub user_agent: Option<&'a str>,
    pub ip_addr: Option<&'a str>,
    pub created_at: i64,
    pub expires_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Authenticated {
    pub session_id: SessionId,
    pub user_id: UserId,
    pub last_seen_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActiveSession {
    pub id: SessionId,
    pub user_agent: Option<String>,
    pub ip_addr: Option<String>,
    pub created_at: i64,
    pub last_seen_at: i64,
    pub expires_at: i64,
}

type ActiveRow = (i64, Option<String>, Option<String>, i64, i64, i64);

pub fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub async fn insert(pool: &SqlitePool, session: &NewSession<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO sessions
             (id, token_hash, user_id, user_agent, ip_addr, created_at, last_seen_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(session.id.as_u64() as i64)
    .bind(token_hash(session.token))
    .bind(session.user_id.as_u64() as i64)
    .bind(session.user_agent)
    .bind(session.ip_addr)
    .bind(session.created_at)
    .bind(session.created_at)
    .bind(session.expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn authenticate(pool: &SqlitePool, token: &str) -> sqlx::Result<Option<Authenticated>> {
    let row = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT s.id, s.user_id, s.last_seen_at FROM sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ? AND s.revoked = 0
           AND s.expires_at > CAST(strftime('%s', 'now') AS INTEGER)
           AND u.is_disabled = 0 AND u.deleted_at IS NULL",
    )
    .bind(token_hash(token))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id, user_id, last_seen_at)| Authenticated {
        session_id: SessionId::from_u64(id as u64),
        user_id: UserId::from_u64(user_id as u64),
        last_seen_at,
    }))
}

pub async fn user_id_for_token(pool: &SqlitePool, token: &str) -> sqlx::Result<Option<UserId>> {
    Ok(authenticate(pool, token)
        .await?
        .map(|authenticated| authenticated.user_id))
}

pub async fn touch(
    pool: &SqlitePool,
    session_id: SessionId,
    now: i64,
    stale_before: i64,
) -> sqlx::Result<bool> {
    let touched =
        sqlx::query("UPDATE sessions SET last_seen_at = ? WHERE id = ? AND last_seen_at < ?")
            .bind(now)
            .bind(session_id.as_u64() as i64)
            .bind(stale_before)
            .execute(pool)
            .await?;
    Ok(touched.rows_affected() > 0)
}

pub async fn active(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ActiveSession>> {
    let rows = sqlx::query_as::<_, ActiveRow>(
        "SELECT id, user_agent, ip_addr, created_at, last_seen_at, expires_at FROM sessions
         WHERE user_id = ? AND revoked = 0
           AND expires_at > CAST(strftime('%s', 'now') AS INTEGER)
         ORDER BY last_seen_at DESC, id DESC",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(id, user_agent, ip_addr, created_at, last_seen_at, expires_at)| ActiveSession {
                id: SessionId::from_u64(id as u64),
                user_agent,
                ip_addr,
                created_at,
                last_seen_at,
                expires_at,
            },
        )
        .collect())
}

pub async fn revoke(pool: &SqlitePool, token: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE sessions SET revoked = 1 WHERE token_hash = ?")
        .bind(token_hash(token))
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn revoke_by_id(
    pool: &SqlitePool,
    user_id: UserId,
    session_id: SessionId,
) -> sqlx::Result<bool> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE id = ? AND user_id = ? AND revoked = 0
           AND expires_at > CAST(strftime('%s', 'now') AS INTEGER)",
    )
    .bind(session_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(revoked.rows_affected() > 0)
}

pub async fn revoke_others(pool: &SqlitePool, user_id: UserId, kept: &str) -> sqlx::Result<u64> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE user_id = ? AND token_hash <> ? AND revoked = 0
           AND expires_at > CAST(strftime('%s', 'now') AS INTEGER)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(token_hash(kept))
    .execute(pool)
    .await?;
    Ok(revoked.rows_affected())
}

pub async fn revoke_all(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<u64> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE user_id = ? AND revoked = 0
           AND expires_at > CAST(strftime('%s', 'now') AS INTEGER)",
    )
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(revoked.rows_affected())
}

pub async fn purge_expired(pool: &SqlitePool) -> sqlx::Result<u64> {
    let purged = sqlx::query(
        "DELETE FROM sessions
         WHERE revoked = 1 OR expires_at <= CAST(strftime('%s', 'now') AS INTEGER)",
    )
    .execute(pool)
    .await?;
    Ok(purged.rows_affected())
}

pub async fn known_address(
    pool: &SqlitePool,
    user_id: UserId,
    ip_addr: &str,
) -> sqlx::Result<bool> {
    let found = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sessions WHERE user_id = ? AND ip_addr = ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(ip_addr)
    .fetch_one(pool)
    .await?;
    Ok(found > 0)
}
