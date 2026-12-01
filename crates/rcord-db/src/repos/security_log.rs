use rcord_proto::hardening::{SecurityLogEntry, SecurityLogOutcome};
use rcord_proto::ids::UserId;
use sqlx::SqlitePool;

pub const KEPT_ENTRIES: i64 = 20_000;
const TEXT_MAX_CHARS: usize = 256;
const TRIM_EVERY: i64 = 256;

#[derive(Clone, Copy, Debug)]
pub struct NewEntry<'a> {
    pub created_at: i64,
    pub user_id: Option<UserId>,
    pub ip_addr: Option<&'a str>,
    pub user_agent: Option<&'a str>,
    pub method: &'a str,
    pub route: &'a str,
    pub status: u16,
    pub outcome: SecurityLogOutcome,
    pub detail: Option<&'a str>,
}

type EntryRow = (
    i64,
    i64,
    Option<i64>,
    Option<String>,
    Option<String>,
    String,
    String,
    i64,
    String,
    Option<String>,
);

fn bounded(text: Option<&str>) -> Option<String> {
    text.map(|value| {
        value
            .chars()
            .filter(|c| !c.is_control())
            .take(TEXT_MAX_CHARS)
            .collect()
    })
}

pub async fn record(pool: &SqlitePool, entry: &NewEntry<'_>) -> sqlx::Result<i64> {
    let id = sqlx::query_scalar::<_, i64>(
        "INSERT INTO admin_security_log
             (created_at, user_id, ip_addr, user_agent, method, route, status, outcome, detail)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         RETURNING id",
    )
    .bind(entry.created_at)
    .bind(entry.user_id.map(|id| id.as_u64() as i64))
    .bind(bounded(entry.ip_addr))
    .bind(bounded(entry.user_agent))
    .bind(bounded(Some(entry.method)))
    .bind(bounded(Some(entry.route)))
    .bind(i64::from(entry.status))
    .bind(entry.outcome.as_str())
    .bind(bounded(entry.detail))
    .fetch_one(pool)
    .await?;
    if id % TRIM_EVERY == 0 {
        trim(pool, KEPT_ENTRIES).await?;
    }
    Ok(id)
}

pub async fn trim(pool: &SqlitePool, kept: i64) -> sqlx::Result<u64> {
    let anonymous = sqlx::query(
        "DELETE FROM admin_security_log
         WHERE user_id IS NULL AND outcome = 'denied'
           AND id NOT IN (SELECT id FROM admin_security_log
                          WHERE user_id IS NULL AND outcome = 'denied'
                          ORDER BY id DESC LIMIT ?)",
    )
    .bind(kept / 4)
    .execute(pool)
    .await?
    .rows_affected();
    let trimmed = sqlx::query(
        "DELETE FROM admin_security_log
         WHERE id NOT IN (SELECT id FROM admin_security_log ORDER BY id DESC LIMIT ?)",
    )
    .bind(kept)
    .execute(pool)
    .await?;
    Ok(anonymous + trimmed.rows_affected())
}

pub async fn purge(pool: &SqlitePool, created_before: i64) -> sqlx::Result<u64> {
    let purged = sqlx::query("DELETE FROM admin_security_log WHERE created_at < ?")
        .bind(created_before)
        .execute(pool)
        .await?;
    Ok(purged.rows_affected() + trim(pool, KEPT_ENTRIES).await?)
}

pub async fn recent(pool: &SqlitePool, limit: i64) -> sqlx::Result<Vec<SecurityLogEntry>> {
    let rows = sqlx::query_as::<_, EntryRow>(
        "SELECT id, created_at, user_id, ip_addr, user_agent, method, route, status, outcome, detail
         FROM admin_security_log ORDER BY id DESC LIMIT ?",
    )
    .bind(limit.clamp(1, 1_000))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(
                id,
                created_at,
                user_id,
                ip_addr,
                user_agent,
                method,
                route,
                status,
                outcome,
                detail,
            )| {
                SecurityLogEntry {
                    id,
                    created_at,
                    user_id: user_id.map(|id| UserId::from_u64(id as u64)),
                    ip_addr,
                    user_agent,
                    method,
                    route,
                    status: u16::try_from(status).unwrap_or_default(),
                    outcome: SecurityLogOutcome::parse(&outcome)
                        .unwrap_or(SecurityLogOutcome::Denied),
                    detail,
                }
            },
        )
        .collect())
}
