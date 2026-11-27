use rcord_proto::ids::UserId;
use rcord_proto::voice_pro::{Keybind, KeybindSet};
use sqlx::SqlitePool;

pub async fn get(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<KeybindSet> {
    let row = sqlx::query_as::<_, (String, i64)>(
        "SELECT payload, updated_at FROM user_keybinds WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(match row {
        Some((payload, updated_at)) => KeybindSet {
            keybinds: serde_json::from_str::<Vec<Keybind>>(&payload).unwrap_or_default(),
            updated_at: Some(updated_at),
        },
        None => KeybindSet::default(),
    })
}

pub async fn replace(
    pool: &SqlitePool,
    user_id: UserId,
    keybinds: &[Keybind],
    now: i64,
) -> sqlx::Result<KeybindSet> {
    let payload =
        serde_json::to_string(keybinds).map_err(|error| sqlx::Error::Encode(error.into()))?;
    sqlx::query(
        "INSERT INTO user_keybinds (user_id, payload, updated_at) VALUES (?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET
             payload = excluded.payload,
             updated_at = MAX(excluded.updated_at, user_keybinds.updated_at + 1)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(payload)
    .bind(now)
    .execute(pool)
    .await?;
    get(pool, user_id).await
}
