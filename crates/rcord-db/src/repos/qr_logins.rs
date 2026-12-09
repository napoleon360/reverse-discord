use super::begin_immediate;
use rcord_proto::ids::{SessionId, UserId};
use sqlx::SqlitePool;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QrState {
    Pending,
    Scanned,
    Approved,
    Cancelled,
    Consumed,
}

impl QrState {
    fn parse(raw: &str) -> Self {
        match raw {
            "scanned" => Self::Scanned,
            "approved" => Self::Approved,
            "cancelled" => Self::Cancelled,
            "consumed" => Self::Consumed,
            _ => Self::Pending,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewQrLogin<'a> {
    pub id: i64,
    pub qr_hash: &'a str,
    pub poll_hash: &'a str,
    pub requester_ip: Option<&'a str>,
    pub requester_agent: Option<&'a str>,
    pub now: i64,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScannedQr {
    pub id: i64,
    pub requester_ip: Option<String>,
    pub requester_agent: Option<String>,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimedQr {
    pub requester_ip: Option<String>,
    pub requester_agent: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Polled {
    pub state: QrState,
    pub expires_at: i64,
    pub session_id: Option<SessionId>,
}

pub async fn insert(pool: &SqlitePool, login: NewQrLogin<'_>) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO qr_logins
             (id, qr_hash, poll_hash, state, requester_ip, requester_agent, created_at, expires_at)
         VALUES (?, ?, ?, 'pending', ?, ?, ?, ?)",
    )
    .bind(login.id)
    .bind(login.qr_hash)
    .bind(login.poll_hash)
    .bind(login.requester_ip)
    .bind(login.requester_agent)
    .bind(login.now)
    .bind(login.expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn scan(
    pool: &SqlitePool,
    qr_hash: &str,
    scanner: UserId,
    now: i64,
) -> sqlx::Result<Option<ScannedQr>> {
    let row = sqlx::query_as::<_, (i64, Option<String>, Option<String>, i64)>(
        "UPDATE qr_logins SET state = 'scanned', scanner_id = ?1
         WHERE qr_hash = ?2 AND expires_at > ?3
           AND (state = 'pending' OR (state = 'scanned' AND scanner_id = ?1))
         RETURNING id, requester_ip, requester_agent, expires_at",
    )
    .bind(scanner.as_u64() as i64)
    .bind(qr_hash)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(
        |(id, requester_ip, requester_agent, expires_at)| ScannedQr {
            id,
            requester_ip,
            requester_agent,
            expires_at,
        },
    ))
}

pub async fn claim(
    pool: &SqlitePool,
    id: i64,
    scanner: UserId,
    now: i64,
    delivery_until: i64,
) -> sqlx::Result<Option<ClaimedQr>> {
    let row = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "UPDATE qr_logins SET state = 'approved', expires_at = ?4
         WHERE id = ?1 AND scanner_id = ?2 AND state = 'scanned' AND expires_at > ?3
         RETURNING requester_ip, requester_agent",
    )
    .bind(id)
    .bind(scanner.as_u64() as i64)
    .bind(now)
    .bind(delivery_until)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(requester_ip, requester_agent)| ClaimedQr {
        requester_ip,
        requester_agent,
    }))
}

pub async fn attach_session(pool: &SqlitePool, id: i64, session_id: SessionId) -> sqlx::Result<()> {
    sqlx::query("UPDATE qr_logins SET session_id = ? WHERE id = ? AND state = 'approved'")
        .bind(session_id.as_u64() as i64)
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn abandon(pool: &SqlitePool, id: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE qr_logins SET state = 'cancelled' WHERE id = ?")
        .bind(id)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn cancel_by_scanner(
    pool: &SqlitePool,
    id: i64,
    scanner: UserId,
    now: i64,
) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE qr_logins SET state = 'cancelled'
         WHERE id = ? AND scanner_id = ? AND state = 'scanned' AND expires_at > ?",
    )
    .bind(id)
    .bind(scanner.as_u64() as i64)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(changed.rows_affected() == 1)
}

pub async fn cancel_by_requester(
    pool: &SqlitePool,
    id: i64,
    poll_hash: &str,
    now: i64,
) -> sqlx::Result<bool> {
    let changed = sqlx::query(
        "UPDATE qr_logins SET state = 'cancelled'
         WHERE id = ? AND poll_hash = ? AND state IN ('pending', 'scanned') AND expires_at > ?",
    )
    .bind(id)
    .bind(poll_hash)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(changed.rows_affected() == 1)
}

pub async fn poll(
    pool: &SqlitePool,
    id: i64,
    poll_hash: &str,
    now: i64,
) -> sqlx::Result<Option<Polled>> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, (String, i64, Option<i64>)>(
        "SELECT state, expires_at, session_id FROM qr_logins WHERE id = ? AND poll_hash = ?",
    )
    .bind(id)
    .bind(poll_hash)
    .fetch_optional(&mut *tx)
    .await?;
    let Some((state, expires_at, session)) = row else {
        tx.rollback().await?;
        return Ok(None);
    };
    let state = QrState::parse(&state);
    let session_id = session.map(|raw| SessionId::from_u64(raw as u64));
    if state == QrState::Approved && expires_at > now && session_id.is_some() {
        sqlx::query("UPDATE qr_logins SET state = 'consumed' WHERE id = ?")
            .bind(id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        return Ok(Some(Polled {
            state,
            expires_at,
            session_id,
        }));
    }
    tx.rollback().await?;
    Ok(Some(Polled {
        state,
        expires_at,
        session_id: None,
    }))
}

pub async fn revoke_undelivered(pool: &SqlitePool, id: i64) -> sqlx::Result<u64> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE revoked = 0 AND id = (SELECT session_id FROM qr_logins WHERE id = ?)",
    )
    .bind(id)
    .execute(pool)
    .await?;
    Ok(revoked.rows_affected())
}

pub async fn revoke_expired(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE revoked = 0
           AND id IN (SELECT session_id FROM qr_logins
                      WHERE state = 'approved' AND expires_at <= ? AND session_id IS NOT NULL)",
    )
    .bind(now)
    .execute(pool)
    .await?;
    Ok(revoked.rows_affected())
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let purged = sqlx::query(
        "DELETE FROM qr_logins
         WHERE expires_at <= ?
           AND NOT (state = 'approved' AND session_id IN (SELECT id FROM sessions WHERE revoked = 0))",
    )
    .bind(now)
    .execute(pool)
    .await?;
    Ok(purged.rows_affected())
}
