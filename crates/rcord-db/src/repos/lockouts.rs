use rcord_proto::hardening::lockout_secs;
use sqlx::SqlitePool;

pub const KEY_MAX_CHARS: usize = 160;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lockout {
    pub failures: u32,
    pub locked_until: i64,
}

impl Lockout {
    pub const fn retry_after(&self, now: i64) -> Option<i64> {
        if self.locked_until > now {
            Some(self.locked_until - now)
        } else {
            None
        }
    }
}

fn bounded(key: &str) -> String {
    key.chars().take(KEY_MAX_CHARS).collect()
}

pub async fn status(
    pool: &SqlitePool,
    key: &str,
    now: i64,
    memory_secs: i64,
) -> sqlx::Result<Lockout> {
    let row = sqlx::query_as::<_, (i64, i64)>(
        "SELECT failures, locked_until FROM login_lockouts WHERE key = ? AND updated_at > ?",
    )
    .bind(bounded(key))
    .bind(now.saturating_sub(memory_secs))
    .fetch_optional(pool)
    .await?;
    Ok(
        row.map_or_else(Lockout::default, |(failures, locked_until)| Lockout {
            failures: u32::try_from(failures).unwrap_or(u32::MAX),
            locked_until,
        }),
    )
}

pub async fn fail(
    pool: &SqlitePool,
    key: &str,
    now: i64,
    memory_secs: i64,
) -> sqlx::Result<Lockout> {
    let reserved = reserve(pool, key, now, memory_secs).await?;
    settle(pool, key, reserved, now).await
}

pub async fn reserve(
    pool: &SqlitePool,
    key: &str,
    now: i64,
    memory_secs: i64,
) -> sqlx::Result<Lockout> {
    let (failures, locked_until) = sqlx::query_as::<_, (i64, i64)>(
        "INSERT INTO login_lockouts (key, failures, locked_until, updated_at)
         VALUES (?1, 1, 0, ?2)
         ON CONFLICT (key) DO UPDATE SET
             failures = CASE WHEN login_lockouts.updated_at <= ?2 - ?3 THEN 1
                             ELSE login_lockouts.failures + 1 END,
             updated_at = ?2
         RETURNING failures, locked_until",
    )
    .bind(bounded(key))
    .bind(now)
    .bind(memory_secs)
    .fetch_one(pool)
    .await?;
    Ok(Lockout {
        failures: u32::try_from(failures).unwrap_or(u32::MAX),
        locked_until,
    })
}

pub async fn settle(
    pool: &SqlitePool,
    key: &str,
    reserved: Lockout,
    now: i64,
) -> sqlx::Result<Lockout> {
    let locked_until = match lockout_secs(reserved.failures) {
        0 => reserved.locked_until,
        secs => {
            let until = now.saturating_add(secs);
            sqlx::query(
                "UPDATE login_lockouts SET locked_until = MAX(locked_until, ?) WHERE key = ?",
            )
            .bind(until)
            .bind(bounded(key))
            .execute(pool)
            .await?;
            until.max(reserved.locked_until)
        }
    };
    Ok(Lockout {
        failures: reserved.failures,
        locked_until,
    })
}

pub async fn claim(pool: &SqlitePool, key: &str, now: i64, hold_until: i64) -> sqlx::Result<bool> {
    let claimed = sqlx::query(
        "UPDATE login_lockouts SET locked_until = ?1
         WHERE key = ?2 AND locked_until > 0 AND locked_until <= ?3",
    )
    .bind(hold_until)
    .bind(bounded(key))
    .bind(now)
    .execute(pool)
    .await?;
    Ok(claimed.rows_affected() == 1)
}

pub async fn release(pool: &SqlitePool, key: &str, unhold_at: Option<i64>) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE login_lockouts
         SET failures = MAX(failures - 1, 0),
             locked_until = CASE WHEN ?2 IS NULL THEN locked_until ELSE MIN(locked_until, ?2) END
         WHERE key = ?1",
    )
    .bind(bounded(key))
    .bind(unhold_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn clear(pool: &SqlitePool, key: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM login_lockouts WHERE key = ?")
        .bind(bounded(key))
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn purge(pool: &SqlitePool, updated_before: i64) -> sqlx::Result<u64> {
    let purged =
        sqlx::query("DELETE FROM login_lockouts WHERE updated_at < ? AND locked_until < ?")
            .bind(updated_before)
            .bind(updated_before)
            .execute(pool)
            .await?;
    Ok(purged.rows_affected())
}
