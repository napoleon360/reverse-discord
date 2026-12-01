use sqlx::SqlitePool;

pub const KEY_MAX_CHARS: usize = 160;

fn bounded(key: &str) -> String {
    key.chars().take(KEY_MAX_CHARS).collect()
}

pub async fn hits(pool: &SqlitePool, key: &str, now: i64, period_secs: i64) -> sqlx::Result<u32> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT hits FROM auth_throttle WHERE key = ? AND window_start > ?",
    )
    .bind(bounded(key))
    .bind(now.saturating_sub(period_secs))
    .fetch_optional(pool)
    .await?;
    Ok(row.map_or(0, |(hits,)| u32::try_from(hits).unwrap_or(u32::MAX)))
}

pub async fn record(pool: &SqlitePool, key: &str, now: i64, period_secs: i64) -> sqlx::Result<u32> {
    let (hits,) = sqlx::query_as::<_, (i64,)>(
        "INSERT INTO auth_throttle (key, window_start, hits) VALUES (?1, ?2, 1)
         ON CONFLICT (key) DO UPDATE SET
             hits = CASE WHEN auth_throttle.window_start <= ?2 - ?3 THEN 1
                         ELSE auth_throttle.hits + 1 END,
             window_start = CASE WHEN auth_throttle.window_start <= ?2 - ?3 THEN ?2
                                 ELSE auth_throttle.window_start END
         RETURNING hits",
    )
    .bind(bounded(key))
    .bind(now)
    .bind(period_secs)
    .fetch_one(pool)
    .await?;
    Ok(u32::try_from(hits).unwrap_or(u32::MAX))
}

pub async fn release(pool: &SqlitePool, key: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE auth_throttle SET hits = MAX(hits - 1, 0) WHERE key = ?")
        .bind(bounded(key))
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn clear(pool: &SqlitePool, key: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM auth_throttle WHERE key = ?")
        .bind(bounded(key))
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn purge(pool: &SqlitePool, started_before: i64) -> sqlx::Result<u64> {
    let purged = sqlx::query("DELETE FROM auth_throttle WHERE window_start < ?")
        .bind(started_before)
        .execute(pool)
        .await?;
    Ok(purged.rows_affected())
}
