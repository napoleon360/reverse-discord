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
        "SELECT user_id FROM sessions
         WHERE token = ? AND revoked = 0 AND expires_at > datetime('now')",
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
