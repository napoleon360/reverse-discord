use rcord_proto::ids::{ChannelId, UserId};
use sqlx::{Sqlite, SqlitePool, Transaction};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredKey {
    pub user_id: UserId,
    pub public_key_jwk: String,
    pub updated_at: i64,
    pub signing_key_jwk: Option<String>,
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
    let row = sqlx::query_as::<_, (String, i64, Option<String>)>(
        "SELECT public_key_jwk, updated_at, signing_key_jwk FROM user_e2ee_keys WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(
        row.map(|(public_key_jwk, updated_at, signing_key_jwk)| StoredKey {
            user_id,
            public_key_jwk,
            updated_at,
            signing_key_jwk,
        }),
    )
}

pub fn kept_signing<'a>(
    previous: Option<&'a StoredKey>,
    public_key_jwk: &str,
    signing_key_jwk: Option<&'a str>,
) -> Option<&'a str> {
    signing_key_jwk.or_else(|| {
        previous
            .filter(|stored| stored.public_key_jwk == public_key_jwk)
            .and_then(|stored| stored.signing_key_jwk.as_deref())
    })
}

pub async fn publish(
    pool: &SqlitePool,
    user_id: UserId,
    public_key_jwk: &str,
    signing_key_jwk: Option<&str>,
    now: i64,
) -> sqlx::Result<PublishOutcome> {
    let mut tx = super::begin_immediate(pool).await?;
    let previous = sqlx::query_as::<_, (String, Option<String>)>(
        "SELECT public_key_jwk, signing_key_jwk FROM user_e2ee_keys WHERE user_id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(&mut *tx)
    .await?;
    let stored = previous.map(|(public, signing)| StoredKey {
        user_id,
        public_key_jwk: public,
        updated_at: 0,
        signing_key_jwk: signing,
    });
    let signing =
        kept_signing(stored.as_ref(), public_key_jwk, signing_key_jwk).map(str::to_string);
    let outcome = match &stored {
        Some(known)
            if known.public_key_jwk == public_key_jwk && known.signing_key_jwk == signing =>
        {
            tx.rollback().await?;
            return Ok(PublishOutcome::Unchanged);
        }
        Some(_) => PublishOutcome::Replaced,
        None => PublishOutcome::Created,
    };
    sqlx::query(
        "INSERT INTO user_e2ee_keys (user_id, public_key_jwk, updated_at, signing_key_jwk) VALUES (?, ?, ?, ?)
         ON CONFLICT (user_id) DO UPDATE SET public_key_jwk = excluded.public_key_jwk,
                                             updated_at = excluded.updated_at,
                                             signing_key_jwk = excluded.signing_key_jwk",
    )
    .bind(user_id.as_u64() as i64)
    .bind(public_key_jwk)
    .bind(now)
    .bind(signing.as_deref())
    .execute(&mut *tx)
    .await?;
    sqlx::query("DELETE FROM e2ee_device_lists WHERE user_id = ?")
        .bind(user_id.as_u64() as i64)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(outcome)
}

pub async fn forget(tx: &mut Transaction<'static, Sqlite>, user_id: UserId) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM e2ee_device_lists WHERE user_id = ?")
        .bind(user_id.as_u64() as i64)
        .execute(&mut **tx)
        .await?;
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
