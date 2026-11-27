use super::begin_immediate;
use rcord_proto::ids::{SessionId, Snowflake, UserId};
use rcord_proto::push::PUSH_SUBSCRIPTIONS_PER_USER;
use sqlx::SqlitePool;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VapidKeys {
    pub private_key: Vec<u8>,
    pub public_key: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredSubscription {
    pub id: Snowflake,
    pub user_id: UserId,
    pub endpoint: String,
    pub p256dh: Vec<u8>,
    pub auth: Vec<u8>,
}

pub struct NewSubscription<'a> {
    pub id: Snowflake,
    pub user_id: UserId,
    pub session_id: SessionId,
    pub endpoint: &'a str,
    pub p256dh: &'a [u8],
    pub auth: &'a [u8],
    pub now: i64,
}

type SubscriptionRow = (i64, i64, String, Vec<u8>, Vec<u8>);

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

fn map_subscription(row: SubscriptionRow) -> StoredSubscription {
    let (id, user_id, endpoint, p256dh, auth) = row;
    StoredSubscription {
        id: snowflake(id),
        user_id: snowflake(user_id),
        endpoint,
        p256dh,
        auth,
    }
}

pub async fn vapid_keys(pool: &SqlitePool) -> sqlx::Result<Option<VapidKeys>> {
    let row = sqlx::query_as::<_, (Vec<u8>, Vec<u8>)>(
        "SELECT private_key, public_key FROM instance_vapid_keys WHERE id = 1",
    )
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(private_key, public_key)| VapidKeys {
        private_key,
        public_key,
    }))
}

pub async fn store_vapid_keys(
    pool: &SqlitePool,
    keys: &VapidKeys,
    now: i64,
) -> sqlx::Result<VapidKeys> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "INSERT OR IGNORE INTO instance_vapid_keys (id, private_key, public_key, created_at)
         VALUES (1, ?, ?, ?)",
    )
    .bind(&keys.private_key)
    .bind(&keys.public_key)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    let (private_key, public_key) = sqlx::query_as::<_, (Vec<u8>, Vec<u8>)>(
        "SELECT private_key, public_key FROM instance_vapid_keys WHERE id = 1",
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(VapidKeys {
        private_key,
        public_key,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscribeOutcome {
    Stored { subscriptions: usize },
    Taken,
}

pub async fn subscribe(
    pool: &SqlitePool,
    draft: &NewSubscription<'_>,
) -> sqlx::Result<SubscribeOutcome> {
    let mut tx = begin_immediate(pool).await?;
    let owner: Option<i64> =
        sqlx::query_scalar("SELECT user_id FROM push_subscriptions WHERE endpoint = ?")
            .bind(draft.endpoint)
            .fetch_optional(&mut *tx)
            .await?;
    if owner.is_some_and(|owner| owner != draft.user_id.as_u64() as i64) {
        tx.rollback().await?;
        return Ok(SubscribeOutcome::Taken);
    }
    sqlx::query(
        "INSERT INTO push_subscriptions
             (id, user_id, session_id, endpoint, p256dh, auth, created_at, failures)
         VALUES (?, ?, ?, ?, ?, ?, ?, 0)
         ON CONFLICT (endpoint) DO UPDATE SET
             session_id = excluded.session_id,
             p256dh = excluded.p256dh,
             auth = excluded.auth,
             failures = 0",
    )
    .bind(draft.id.as_u64() as i64)
    .bind(draft.user_id.as_u64() as i64)
    .bind(draft.session_id.as_u64() as i64)
    .bind(draft.endpoint)
    .bind(draft.p256dh)
    .bind(draft.auth)
    .bind(draft.now)
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "DELETE FROM push_subscriptions
         WHERE user_id = ? AND id NOT IN (
             SELECT id FROM push_subscriptions WHERE user_id = ?
             ORDER BY created_at DESC, id DESC LIMIT ?
         )",
    )
    .bind(draft.user_id.as_u64() as i64)
    .bind(draft.user_id.as_u64() as i64)
    .bind(PUSH_SUBSCRIPTIONS_PER_USER as i64)
    .execute(&mut *tx)
    .await?;
    let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM push_subscriptions WHERE user_id = ?")
        .bind(draft.user_id.as_u64() as i64)
        .fetch_one(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(SubscribeOutcome::Stored {
        subscriptions: usize::try_from(held).unwrap_or(0),
    })
}

pub async fn unsubscribe(pool: &SqlitePool, user_id: UserId, endpoint: &str) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM push_subscriptions WHERE user_id = ? AND endpoint = ?")
        .bind(user_id.as_u64() as i64)
        .bind(endpoint)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(removed > 0)
}

pub async fn count_for(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<usize> {
    let held: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM push_subscriptions WHERE user_id = ?")
        .bind(user_id.as_u64() as i64)
        .fetch_one(pool)
        .await?;
    Ok(usize::try_from(held).unwrap_or(0))
}

pub async fn subscribers_in_guild(
    pool: &SqlitePool,
    guild_id: rcord_proto::ids::GuildId,
) -> sqlx::Result<Vec<UserId>> {
    let rows: Vec<i64> = sqlx::query_scalar(
        "SELECT DISTINCT p.user_id FROM push_subscriptions p
         JOIN guild_members m ON m.user_id = p.user_id
         WHERE m.guild_id = ?
         ORDER BY p.user_id",
    )
    .bind(guild_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(snowflake).collect())
}

pub async fn live_for(
    pool: &SqlitePool,
    user_id: UserId,
    now: i64,
) -> sqlx::Result<Vec<StoredSubscription>> {
    let rows = sqlx::query_as::<_, SubscriptionRow>(
        "SELECT p.id, p.user_id, p.endpoint, p.p256dh, p.auth
         FROM push_subscriptions p
         JOIN sessions s ON s.id = p.session_id AND s.user_id = p.user_id
         JOIN users u ON u.id = p.user_id
         WHERE p.user_id = ? AND s.revoked = 0 AND s.expires_at > ?
           AND u.is_disabled = 0 AND u.deleted_at IS NULL
         ORDER BY p.created_at DESC",
    )
    .bind(user_id.as_u64() as i64)
    .bind(now)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(map_subscription).collect())
}

pub async fn delivered(pool: &SqlitePool, id: Snowflake, now: i64) -> sqlx::Result<()> {
    sqlx::query("UPDATE push_subscriptions SET last_sent_at = ?, failures = 0 WHERE id = ?")
        .bind(now)
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn failed(pool: &SqlitePool, id: Snowflake, drop_after: u32) -> sqlx::Result<bool> {
    let failures: Option<i64> = sqlx::query_scalar(
        "UPDATE push_subscriptions SET failures = failures + 1 WHERE id = ? RETURNING failures",
    )
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    if failures.is_some_and(|count| count >= i64::from(drop_after)) {
        return remove(pool, id).await;
    }
    Ok(false)
}

pub async fn remove(pool: &SqlitePool, id: Snowflake) -> sqlx::Result<bool> {
    let removed = sqlx::query("DELETE FROM push_subscriptions WHERE id = ?")
        .bind(id.as_u64() as i64)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(removed > 0)
}

pub async fn forget_session(pool: &SqlitePool, session_id: SessionId) -> sqlx::Result<u64> {
    Ok(
        sqlx::query("DELETE FROM push_subscriptions WHERE session_id = ?")
            .bind(session_id.as_u64() as i64)
            .execute(pool)
            .await?
            .rows_affected(),
    )
}

pub async fn purge_dead(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    Ok(sqlx::query(
        "DELETE FROM push_subscriptions WHERE session_id IN (
             SELECT id FROM sessions WHERE revoked = 1 OR expires_at <= ?
         )",
    )
    .bind(now)
    .execute(pool)
    .await?
    .rows_affected())
}
