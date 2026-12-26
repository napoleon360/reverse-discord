use rcord_proto::ids::UserId;
use sqlx::SqlitePool;

pub async fn all(pool: &SqlitePool) -> sqlx::Result<Vec<(UserId, i64)>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT user_id, left_at FROM voice_departures ORDER BY user_id",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(user_id, left_at)| (UserId::from_u64(user_id as u64), left_at))
        .collect())
}

pub async fn store(pool: &SqlitePool, departures: &[(UserId, Option<i64>)]) -> sqlx::Result<()> {
    let mut tx = super::begin_immediate(pool).await?;
    for (user_id, left_at) in departures {
        let user_id = user_id.as_u64() as i64;
        match left_at {
            Some(left_at) => {
                sqlx::query(
                    "INSERT INTO voice_departures (user_id, left_at)
                     SELECT id, ?2 FROM users WHERE id = ?1 AND deleted_at IS NULL
                     ON CONFLICT (user_id) DO UPDATE SET left_at = excluded.left_at",
                )
                .bind(user_id)
                .bind(left_at)
                .execute(&mut *tx)
                .await?
            }
            None => {
                sqlx::query("DELETE FROM voice_departures WHERE user_id = ?1")
                    .bind(user_id)
                    .execute(&mut *tx)
                    .await?
            }
        };
    }
    tx.commit().await
}
