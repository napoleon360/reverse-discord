use super::begin_immediate;
use rcord_proto::account::MAX_PASSKEYS;
use rcord_proto::ids::{SessionId, UserId};
use rcord_proto::security::ExportedPasskey;
use sqlx::SqlitePool;

pub const REGISTER: &str = "register";
pub const LOGIN: &str = "login";
pub const SUDO: &str = "sudo";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredPasskey {
    pub id: i64,
    pub user_id: UserId,
    pub credential_id: Vec<u8>,
    pub public_key_cbor: Vec<u8>,
    pub algorithm: i64,
    pub sign_count: i64,
    pub transports: Vec<String>,
    pub label: String,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewPasskey<'a> {
    pub id: i64,
    pub user_id: UserId,
    pub credential_id: &'a [u8],
    pub public_key_cbor: &'a [u8],
    pub algorithm: i64,
    pub sign_count: i64,
    pub transports: &'a [String],
    pub label: &'a str,
    pub now: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Registration {
    Stored,
    Limit,
    Duplicate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Challenge {
    pub user_id: Option<UserId>,
    pub session_id: Option<SessionId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterUpdate {
    Updated,
    Cloned,
    Missing,
}

type PasskeyRow = (
    i64,
    i64,
    Vec<u8>,
    Vec<u8>,
    i64,
    i64,
    String,
    String,
    i64,
    Option<i64>,
);

const COLUMNS: &str = "id, user_id, credential_id, public_key_cbor, algorithm, sign_count,
                       transports, label, created_at, last_used_at";

fn transports_of(raw: &str) -> Vec<String> {
    raw.split(',')
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

fn map(row: PasskeyRow) -> StoredPasskey {
    let (
        id,
        user,
        credential_id,
        public_key_cbor,
        algorithm,
        sign_count,
        transports,
        label,
        created_at,
        last_used_at,
    ) = row;
    StoredPasskey {
        id,
        user_id: UserId::from_u64(user as u64),
        credential_id,
        public_key_cbor,
        algorithm,
        sign_count,
        transports: transports_of(&transports),
        label,
        created_at,
        last_used_at,
    }
}

pub async fn list(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<StoredPasskey>> {
    let rows = sqlx::query_as::<_, PasskeyRow>(&format!(
        "SELECT {COLUMNS} FROM user_passkeys WHERE user_id = ? ORDER BY created_at, id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map).collect())
}

pub async fn count(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM user_passkeys WHERE user_id = ?")
        .bind(user_id.as_u64() as i64)
        .fetch_one(pool)
        .await
}

pub async fn by_credential(
    pool: &SqlitePool,
    credential_id: &[u8],
) -> sqlx::Result<Option<StoredPasskey>> {
    let row = sqlx::query_as::<_, PasskeyRow>(&format!(
        "SELECT {COLUMNS} FROM user_passkeys WHERE credential_id = ?"
    ))
    .bind(credential_id)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(map))
}

pub async fn insert(pool: &SqlitePool, passkey: NewPasskey<'_>) -> sqlx::Result<Registration> {
    let user = passkey.user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let held = sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM user_passkeys WHERE user_id = ?")
        .bind(user)
        .fetch_one(&mut *tx)
        .await?;
    if held >= MAX_PASSKEYS {
        tx.rollback().await?;
        return Ok(Registration::Limit);
    }
    let duplicate =
        sqlx::query_scalar::<_, i64>("SELECT 1 FROM user_passkeys WHERE credential_id = ? LIMIT 1")
            .bind(passkey.credential_id)
            .fetch_optional(&mut *tx)
            .await?
            .is_some();
    if duplicate {
        tx.rollback().await?;
        return Ok(Registration::Duplicate);
    }
    sqlx::query(
        "INSERT INTO user_passkeys
             (id, user_id, credential_id, public_key_cbor, algorithm, sign_count, transports,
              label, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(passkey.id)
    .bind(user)
    .bind(passkey.credential_id)
    .bind(passkey.public_key_cbor)
    .bind(passkey.algorithm)
    .bind(passkey.sign_count)
    .bind(passkey.transports.join(","))
    .bind(passkey.label)
    .bind(passkey.now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Registration::Stored)
}

pub async fn remove(pool: &SqlitePool, user_id: UserId, id: i64) -> sqlx::Result<Option<String>> {
    sqlx::query_scalar::<_, String>(
        "DELETE FROM user_passkeys WHERE id = ? AND user_id = ? RETURNING label",
    )
    .bind(id)
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await
}

pub async fn record_use(
    pool: &SqlitePool,
    id: i64,
    new_count: i64,
    now: i64,
) -> sqlx::Result<CounterUpdate> {
    let mut tx = begin_immediate(pool).await?;
    let stored = sqlx::query_scalar::<_, i64>("SELECT sign_count FROM user_passkeys WHERE id = ?")
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    let Some(stored) = stored else {
        tx.rollback().await?;
        return Ok(CounterUpdate::Missing);
    };
    if stored > 0 && new_count <= stored {
        tx.rollback().await?;
        return Ok(CounterUpdate::Cloned);
    }
    sqlx::query("UPDATE user_passkeys SET sign_count = ?, last_used_at = ? WHERE id = ?")
        .bind(new_count)
        .bind(now)
        .bind(id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(CounterUpdate::Updated)
}

pub async fn exported(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<ExportedPasskey>> {
    Ok(list(pool, user_id)
        .await?
        .into_iter()
        .map(|passkey| ExportedPasskey {
            label: passkey.label,
            algorithm: passkey.algorithm,
            transports: passkey.transports,
            created_at: passkey.created_at,
            last_used_at: passkey.last_used_at,
        })
        .collect())
}

pub async fn open_challenge(
    pool: &SqlitePool,
    challenge_hash: &str,
    purpose: &str,
    owner: Challenge,
    now: i64,
    expires_at: i64,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO webauthn_challenges
             (challenge_hash, purpose, user_id, session_id, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(challenge_hash)
    .bind(purpose)
    .bind(owner.user_id.map(|id| id.as_u64() as i64))
    .bind(owner.session_id.map(|id| id.as_u64() as i64))
    .bind(now)
    .bind(expires_at)
    .execute(pool)
    .await?;
    Ok(())
}

pub async fn take_challenge(
    pool: &SqlitePool,
    challenge_hash: &str,
    purpose: &str,
    now: i64,
) -> sqlx::Result<Option<Challenge>> {
    let row = sqlx::query_as::<_, (Option<i64>, Option<i64>)>(
        "DELETE FROM webauthn_challenges
         WHERE challenge_hash = ? AND purpose = ? AND expires_at > ?
         RETURNING user_id, session_id",
    )
    .bind(challenge_hash)
    .bind(purpose)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(user, session)| Challenge {
        user_id: user.map(|id| UserId::from_u64(id as u64)),
        session_id: session.map(|id| SessionId::from_u64(id as u64)),
    }))
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let purged = sqlx::query("DELETE FROM webauthn_challenges WHERE expires_at <= ?")
        .bind(now)
        .execute(pool)
        .await?;
    Ok(purged.rows_affected())
}
