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
    pub access_expires_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Authenticated {
    pub session_id: SessionId,
    pub user_id: UserId,
    pub last_seen_at: i64,
    pub sudo_until: Option<i64>,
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

#[derive(Clone, Copy, Debug)]
pub struct Rotation<'a> {
    pub presented: &'a str,
    pub access_token: &'a str,
    pub refresh_token: &'a str,
    pub now: i64,
    pub access_expires_at: i64,
    pub refresh_expires_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefreshOutcome {
    Rotated {
        session_id: SessionId,
        user_id: UserId,
    },
    Replayed {
        session_id: SessionId,
        user_id: UserId,
        revoked: bool,
    },
    Refused,
}

type ActiveRow = (i64, Option<String>, Option<String>, i64, i64, i64);

pub fn token_hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

pub async fn insert(pool: &SqlitePool, session: &NewSession<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO sessions
             (id, token_hash, user_id, user_agent, ip_addr, created_at, last_seen_at, expires_at,
              access_expires_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(session.id.as_u64() as i64)
    .bind(token_hash(session.token))
    .bind(session.user_id.as_u64() as i64)
    .bind(session.user_agent)
    .bind(session.ip_addr)
    .bind(session.created_at)
    .bind(session.created_at)
    .bind(session.expires_at)
    .bind(session.access_expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn insert_refresh(
    pool: &SqlitePool,
    token: &str,
    session_id: SessionId,
    user_id: UserId,
    now: i64,
    expires_at: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO session_refresh_tokens (token_hash, session_id, user_id, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(token_hash(token))
    .bind(session_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .bind(expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn refresh_owner(pool: &SqlitePool, token: &str) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT user_id FROM session_refresh_tokens WHERE token_hash = ?",
    )
    .bind(token_hash(token))
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(user,)| UserId::from_u64(user as u64)))
}

pub async fn rotate(pool: &SqlitePool, rotation: &Rotation<'_>) -> sqlx::Result<RefreshOutcome> {
    let mut tx = super::begin_immediate(pool).await?;
    let presented = token_hash(rotation.presented);
    let Some((session, user, consumed_at, expires_at)) =
        sqlx::query_as::<_, (i64, i64, Option<i64>, i64)>(
            "SELECT session_id, user_id, consumed_at, expires_at FROM session_refresh_tokens
             WHERE token_hash = ?",
        )
        .bind(&presented)
        .fetch_optional(&mut *tx)
        .await?
    else {
        return Ok(RefreshOutcome::Refused);
    };
    let session_id = SessionId::from_u64(session as u64);
    let user_id = UserId::from_u64(user as u64);
    if consumed_at.is_some() {
        let revoked = sqlx::query("UPDATE sessions SET revoked = 1 WHERE id = ? AND revoked = 0")
            .bind(session)
            .execute(&mut *tx)
            .await?
            .rows_affected()
            > 0;
        sqlx::query(
            "UPDATE session_refresh_tokens SET consumed_at = COALESCE(consumed_at, ?)
             WHERE session_id = ?",
        )
        .bind(rotation.now)
        .bind(session)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(RefreshOutcome::Replayed {
            session_id,
            user_id,
            revoked,
        });
    }
    if expires_at <= rotation.now {
        return Ok(RefreshOutcome::Refused);
    }
    let usable = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.id = ? AND s.revoked = 0 AND s.expires_at > ?
           AND u.is_disabled = 0 AND u.deleted_at IS NULL",
    )
    .bind(session)
    .bind(rotation.now)
    .fetch_one(&mut *tx)
    .await?
        > 0;
    if !usable {
        return Ok(RefreshOutcome::Refused);
    }
    let claimed = sqlx::query(
        "UPDATE session_refresh_tokens SET consumed_at = ? WHERE token_hash = ? AND consumed_at IS NULL",
    )
    .bind(rotation.now)
    .bind(&presented)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if claimed != 1 {
        return Ok(RefreshOutcome::Refused);
    }
    sqlx::query(
        "UPDATE sessions SET token_hash = ?, access_expires_at = ?, expires_at = ?, last_seen_at = ?
         WHERE id = ?",
    )
    .bind(token_hash(rotation.access_token))
    .bind(rotation.access_expires_at)
    .bind(rotation.refresh_expires_at)
    .bind(rotation.now)
    .bind(session)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO session_refresh_tokens (token_hash, session_id, user_id, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(token_hash(rotation.refresh_token))
    .bind(session)
    .bind(user)
    .bind(rotation.now)
    .bind(rotation.refresh_expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(RefreshOutcome::Rotated {
        session_id,
        user_id,
    })
}

pub async fn authenticate(pool: &SqlitePool, token: &str) -> sqlx::Result<Option<Authenticated>> {
    let row = sqlx::query_as::<_, (i64, i64, i64, Option<i64>)>(
        "SELECT s.id, s.user_id, s.last_seen_at, s.sudo_until FROM sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.token_hash = ? AND s.revoked = 0
           AND s.expires_at > CAST(strftime('%s', 'now') AS INTEGER)
           AND (s.access_expires_at IS NULL
                OR s.access_expires_at > CAST(strftime('%s', 'now') AS INTEGER))
           AND u.is_disabled = 0 AND u.deleted_at IS NULL",
    )
    .bind(token_hash(token))
    .fetch_optional(pool)
    .await?;
    Ok(
        row.map(|(id, user_id, last_seen_at, sudo_until)| Authenticated {
            session_id: SessionId::from_u64(id as u64),
            user_id: UserId::from_u64(user_id as u64),
            last_seen_at,
            sudo_until,
        }),
    )
}

pub async fn alive(
    pool: &SqlitePool,
    session_id: SessionId,
    user_id: UserId,
) -> sqlx::Result<bool> {
    let found = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM sessions s JOIN users u ON u.id = s.user_id
         WHERE s.id = ? AND s.user_id = ? AND s.revoked = 0
           AND s.expires_at > CAST(strftime('%s', 'now') AS INTEGER)
           AND u.is_disabled = 0 AND u.deleted_at IS NULL",
    )
    .bind(session_id.as_u64() as i64)
    .bind(user_id.as_u64() as i64)
    .fetch_one(pool)
    .await?;
    Ok(found > 0)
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

pub async fn grant_sudo(pool: &SqlitePool, session_id: SessionId, until: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE sessions SET sudo_until = ? WHERE id = ? AND revoked = 0")
        .bind(until)
        .bind(session_id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn sudo_until(pool: &SqlitePool, session_id: SessionId) -> sqlx::Result<Option<i64>> {
    Ok(sqlx::query_scalar::<_, Option<i64>>(
        "SELECT sudo_until FROM sessions WHERE id = ? AND revoked = 0",
    )
    .bind(session_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?
    .flatten())
}

pub async fn enforce_cap(
    pool: &SqlitePool,
    user_id: UserId,
    kept: usize,
    now: i64,
) -> sqlx::Result<Vec<SessionId>> {
    let revoked = sqlx::query_scalar::<_, i64>(
        "UPDATE sessions SET revoked = 1 WHERE id IN (
             SELECT id FROM sessions WHERE user_id = ? AND revoked = 0 AND expires_at > ?
             ORDER BY created_at DESC, id DESC LIMIT -1 OFFSET ?)
         RETURNING id",
    )
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .bind(i64::try_from(kept).unwrap_or(i64::MAX))
    .fetch_all(pool)
    .await?;
    Ok(revoked
        .into_iter()
        .map(|id| SessionId::from_u64(id as u64))
        .collect())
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

pub async fn revoke_others_than(
    pool: &SqlitePool,
    user_id: UserId,
    kept: SessionId,
) -> sqlx::Result<u64> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE user_id = ? AND id <> ? AND revoked = 0
           AND expires_at > CAST(strftime('%s', 'now') AS INTEGER)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(kept.as_u64() as i64)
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
