use super::begin_immediate;
use rcord_proto::ids::UserId;
use rcord_proto::security::ExportedNote;
use sqlx::SqlitePool;

pub const MAX_NOTES_PER_USER: i64 = 1000;

pub async fn get(
    pool: &SqlitePool,
    owner_id: UserId,
    target_id: UserId,
) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT note FROM user_notes WHERE owner_id = ? AND target_id = ?",
    )
    .bind(owner_id.as_u64() as i64)
    .bind(target_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(note,)| note))
}

pub async fn set(
    pool: &SqlitePool,
    owner_id: UserId,
    target_id: UserId,
    note: Option<&str>,
    now: i64,
) -> sqlx::Result<bool> {
    let owner = owner_id.as_u64() as i64;
    let target = target_id.as_u64() as i64;
    let Some(note) = note else {
        sqlx::query("DELETE FROM user_notes WHERE owner_id = ? AND target_id = ?")
            .bind(owner)
            .bind(target)
            .execute(pool)
            .await?;
        return Ok(true);
    };
    let mut tx = begin_immediate(pool).await?;
    let (others,) = sqlx::query_as::<_, (i64,)>(
        "SELECT COUNT(*) FROM user_notes WHERE owner_id = ? AND target_id <> ?",
    )
    .bind(owner)
    .bind(target)
    .fetch_one(&mut *tx)
    .await?;
    if others >= MAX_NOTES_PER_USER {
        tx.rollback().await?;
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO user_notes (owner_id, target_id, note, updated_at) VALUES (?, ?, ?, ?)
         ON CONFLICT (owner_id, target_id) DO UPDATE SET
             note = excluded.note,
             updated_at = excluded.updated_at",
    )
    .bind(owner)
    .bind(target)
    .bind(note)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

pub async fn exported(pool: &SqlitePool, owner_id: UserId) -> sqlx::Result<Vec<ExportedNote>> {
    let rows = sqlx::query_as::<_, (i64, String, String, i64)>(
        "SELECT n.target_id, u.username, n.note, n.updated_at
         FROM user_notes n JOIN users u ON u.id = n.target_id
         WHERE n.owner_id = ? ORDER BY n.target_id",
    )
    .bind(owner_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(target, username, note, updated_at)| ExportedNote {
            target_id: UserId::from_u64(target as u64),
            username,
            note,
            updated_at,
        })
        .collect())
}
