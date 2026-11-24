use rcord_proto::ids::{ChannelId, UserId};
use sqlx::{Sqlite, SqlitePool, Transaction};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredKey {
    pub user_id: UserId,
    pub public_key_jwk: String,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PublishOutcome {
    Created,
    Replaced,
    Unchanged,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SecretPartner {
    pub dm_id: ChannelId,
    pub user_id: UserId,
}

pub async fn get(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<StoredKey>> {
    let row = sqlx::query_as::<_, (String, i64)>(
        "SELECT public_key_jwk, updated_at FROM user_e2ee_keys WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(public_key_jwk, updated_at)| StoredKey {
        user_id,
        public_key_jwk,
        updated_at,
    }))
}

pub async fn publish(
    pool: &SqlitePool,
    user_id: UserId,
    public_key_jwk: &str,
    now: i64,
) -> sqlx::Result<PublishOutcome> {
    let mut tx = super::begin_immediate(pool).await?;
    let previous = sqlx::query_as::<_, (String,)>(
        "SELECT public_key_jwk FROM user_e2ee_keys WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let outcome = match previous {
        Some((stored,)) if stored == public_key_jwk => {
            tx.rollback().await?;
            return Ok(PublishOutcome::Unchanged);
        }
        Some(_) => PublishOutcome::Replaced,
        None => PublishOutcome::Created,
    };
    sqlx::query(
        "INSERT INTO user_e2ee_keys (user_id, public_key_jwk, updated_at) VALUES (?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET public_key_jwk = excluded.public_key_jwk,
                                             updated_at = excluded.updated_at",
    )
    .bind(user_id.as_u64() as i64)
    .bind(public_key_jwk)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(outcome)
}

pub async fn forget(tx: &mut Transaction<'static, Sqlite>, user_id: UserId) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM user_e2ee_keys WHERE user_id = ?")
        .bind(user_id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
    Ok(())
}

pub async fn secret_partners(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<SecretPartner>> {
    let rows = sqlx::query_as::<_, (i64, i64)>(
        "SELECT d.id, other.user_id
         FROM dm_channels d
         JOIN dm_recipients mine ON mine.dm_id = d.id AND mine.user_id = ?1
         JOIN dm_recipients other ON other.dm_id = d.id AND other.user_id <> ?1
         WHERE d.is_encrypted = 1
         ORDER BY d.id",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(|(dm_id, other)| SecretPartner {
            dm_id: ChannelId::from_u64(dm_id as u64),
            user_id: UserId::from_u64(other as u64),
        })
        .collect())
}
