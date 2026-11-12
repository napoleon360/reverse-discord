use rcord_proto::ids::UserId;
use sqlx::SqlitePool;

pub async fn insert(
    pool: &SqlitePool,
    token: &str,
    user_id: UserId,
    expires_at: &str,
) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO sessions (token, user_id, expires_at) VALUES (?, ?, ?)")
        .bind(token)
        .bind(user_id.as_u64() as i64)
        .bind(expires_at)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn user_id_for_token(pool: &SqlitePool, token: &str) -> sqlx::Result<Option<UserId>> {
    let row = sqlx::query_as::<_, (i64,)>(
        "SELECT s.user_id FROM sessions s
         JOIN users u ON u.id = s.user_id
         WHERE s.token = ? AND s.revoked = 0 AND s.expires_at > datetime('now')
           AND u.is_disabled = 0 AND u.deleted_at IS NULL",
    )
    .bind(token)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(id,)| UserId::from_u64(id as u64)))
}

pub async fn revoke(pool: &SqlitePool, token: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE sessions SET revoked = 1 WHERE token = ?")
        .bind(token)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn revoke_others(pool: &SqlitePool, user_id: UserId, kept: &str) -> sqlx::Result<u64> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE user_id = ? AND token <> ? AND revoked = 0 AND expires_at > datetime('now')",
    )
    .bind(user_id.as_u64() as i64)
    .bind(kept)
    .execute(pool)
    .await?;
    Ok(revoked.rows_affected())
}

pub async fn revoke_all(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<u64> {
    let revoked = sqlx::query(
        "UPDATE sessions SET revoked = 1
         WHERE user_id = ? AND revoked = 0 AND expires_at > datetime('now')",
    )
    .bind(user_id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(revoked.rows_affected())
}

pub async fn purge_expired(pool: &SqlitePool) -> sqlx::Result<u64> {
    let purged =
        sqlx::query("DELETE FROM sessions WHERE revoked = 1 OR expires_at <= datetime('now')")
            .execute(pool)
            .await?;
    Ok(purged.rows_affected())
}
