use super::begin_immediate;
use rcord_proto::connections::{
    ConnectionMetadata, ConnectionProvider, PublicConnection, UpdateConnectionRequest,
    UserConnection, CONNECTIONS_MAX, DOMAINS_MAX, OAUTH_PENDING_MAX,
};
use rcord_proto::ids::{ConnectionId, UserId};
use sqlx::{Sqlite, SqlitePool, Transaction};

pub const DOMAIN_CHALLENGES_MAX: i64 = 10;
pub const KEPT_CHALLENGE_EXPIRY: i64 = i64::MAX / 2;

const COLUMNS: &str = "id, user_id, provider, external_id, name, profile_url, metadata,
     show_on_profile, show_metadata, show_activity, created_at, refreshed_at,
     access_token, refresh_token, token_expires_at";

type Row = (
    i64,
    i64,
    String,
    String,
    String,
    Option<String>,
    String,
    i64,
    i64,
    i64,
    i64,
    i64,
    Option<String>,
    Option<String>,
    Option<i64>,
);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredConnection {
    pub user_id: UserId,
    pub connection: UserConnection,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub token_expires_at: Option<i64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Tokens<'a> {
    pub access_token: Option<&'a str>,
    pub refresh_token: Option<&'a str>,
    pub expires_at: Option<i64>,
    pub dpop_key: Option<&'a str>,
}

#[derive(Clone, Copy, Debug)]
pub struct NewConnection<'a> {
    pub id: ConnectionId,
    pub user_id: UserId,
    pub provider: ConnectionProvider,
    pub external_id: &'a str,
    pub name: &'a str,
    pub profile_url: Option<&'a str>,
    pub metadata: &'a ConnectionMetadata,
    pub tokens: Tokens<'a>,
    pub session: Option<&'a str>,
    pub now: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Created(ConnectionId),
    Updated(ConnectionId),
    Full,
}

#[derive(Clone, Copy, Debug)]
pub struct NewFlow<'a> {
    pub user_id: UserId,
    pub provider: ConnectionProvider,
    pub state_hash: &'a [u8],
    pub binding_hash: Option<&'a [u8]>,
    pub desktop: bool,
    pub dpop_key: Option<&'a str>,
    pub session: Option<&'a str>,
    pub expires_at: i64,
    pub now: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakenFlow {
    pub user_id: UserId,
    pub provider: ConnectionProvider,
    pub binding_hash: Option<Vec<u8>>,
    pub desktop: bool,
    pub dpop_key: Option<String>,
    pub session: Option<String>,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HeldClaim {
    pub user_id: UserId,
    pub provider: ConnectionProvider,
    pub pending: String,
    pub expires_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProviderSession {
    pub dpop_key: Option<String>,
    pub session: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SealedRow {
    pub id: ConnectionId,
    pub user_id: UserId,
    pub provider: ConnectionProvider,
    pub external_id: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub dpop_key: Option<String>,
}

fn metadata_of(raw: &str) -> ConnectionMetadata {
    serde_json::from_str(raw).unwrap_or_default()
}

fn metadata_text(metadata: &ConnectionMetadata) -> String {
    serde_json::to_string(metadata).unwrap_or_else(|_| "{}".into())
}

fn map_row(row: Row) -> Option<StoredConnection> {
    let (
        id,
        user_id,
        provider,
        external_id,
        name,
        profile_url,
        metadata,
        show_on_profile,
        show_metadata,
        show_activity,
        created_at,
        refreshed_at,
        access_token,
        refresh_token,
        token_expires_at,
    ) = row;
    let provider = ConnectionProvider::parse(&provider)?;
    Some(StoredConnection {
        user_id: UserId::from_u64(user_id as u64),
        connection: UserConnection {
            id: ConnectionId::from_u64(id as u64),
            provider,
            external_id,
            name,
            profile_url,
            verified: true,
            metadata: metadata_of(&metadata),
            show_on_profile: show_on_profile != 0,
            show_metadata: show_metadata != 0,
            show_activity: show_activity != 0 && provider.activity(),
            refreshable: true,
            created_at,
            refreshed_at,
        },
        access_token,
        refresh_token,
        token_expires_at,
    })
}

pub async fn stored(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<StoredConnection>> {
    let rows = sqlx::query_as::<_, Row>(&format!(
        "SELECT {COLUMNS} FROM user_connections WHERE user_id = ? ORDER BY created_at, id"
    ))
    .bind(user_id.as_u64() as i64)
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_row).collect())
}

pub async fn own(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<UserConnection>> {
    Ok(stored(pool, user_id)
        .await?
        .into_iter()
        .map(|stored| stored.connection)
        .collect())
}

pub async fn public(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Vec<PublicConnection>> {
    Ok(stored(pool, user_id)
        .await?
        .into_iter()
        .filter(|stored| stored.connection.show_on_profile)
        .map(|stored| stored.connection.public())
        .collect())
}

pub async fn get(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConnectionId,
) -> sqlx::Result<Option<StoredConnection>> {
    let row = sqlx::query_as::<_, Row>(&format!(
        "SELECT {COLUMNS} FROM user_connections WHERE user_id = ? AND id = ?"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_row))
}

pub async fn save(pool: &SqlitePool, new: NewConnection<'_>) -> sqlx::Result<Saved> {
    let user = new.user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    let existing = sqlx::query_as::<_, (i64,)>(
        "SELECT id FROM user_connections WHERE user_id = ? AND provider = ? AND external_id = ?",
    )
    .bind(user)
    .bind(new.provider.as_str())
    .bind(new.external_id)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some((id,)) = existing {
        sqlx::query(
            "UPDATE user_connections SET name = ?, profile_url = ?, metadata = ?,
                 access_token = ?, refresh_token = ?, token_expires_at = ?, dpop_key = ?,
                 session = ?, refreshed_at = ?
             WHERE id = ?",
        )
        .bind(new.name)
        .bind(new.profile_url)
        .bind(metadata_text(new.metadata))
        .bind(new.tokens.access_token)
        .bind(new.tokens.refresh_token)
        .bind(new.tokens.expires_at)
        .bind(new.tokens.dpop_key)
        .bind(new.session)
        .bind(new.now)
        .bind(id)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        return Ok(Saved::Updated(ConnectionId::from_u64(id as u64)));
    }
    let (total, domains) = sqlx::query_as::<_, (i64, i64)>(
        "SELECT COUNT(*), COALESCE(SUM(provider = 'domain'), 0)
         FROM user_connections WHERE user_id = ?",
    )
    .bind(user)
    .fetch_one(&mut *tx)
    .await?;
    if total >= CONNECTIONS_MAX as i64
        || (new.provider == ConnectionProvider::Domain && domains >= DOMAINS_MAX as i64)
    {
        return Ok(Saved::Full);
    }
    sqlx::query(
        "INSERT INTO user_connections
             (id, user_id, provider, external_id, name, profile_url, metadata,
              access_token, refresh_token, token_expires_at, dpop_key, session,
              created_at, refreshed_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(new.id.as_u64() as i64)
    .bind(user)
    .bind(new.provider.as_str())
    .bind(new.external_id)
    .bind(new.name)
    .bind(new.profile_url)
    .bind(metadata_text(new.metadata))
    .bind(new.tokens.access_token)
    .bind(new.tokens.refresh_token)
    .bind(new.tokens.expires_at)
    .bind(new.tokens.dpop_key)
    .bind(new.session)
    .bind(new.now)
    .bind(new.now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Saved::Created(new.id))
}

pub async fn refreshed(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConnectionId,
    name: &str,
    profile_url: Option<&str>,
    metadata: &ConnectionMetadata,
    now: i64,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE user_connections SET name = ?, profile_url = ?, metadata = ?, refreshed_at = ?
         WHERE user_id = ? AND id = ?",
    )
    .bind(name)
    .bind(profile_url)
    .bind(metadata_text(metadata))
    .bind(now)
    .bind(user_id.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(updated > 0)
}

pub async fn store_tokens(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConnectionId,
    tokens: Tokens<'_>,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE user_connections SET access_token = ?, refresh_token = COALESCE(?, refresh_token),
             token_expires_at = ?, dpop_key = COALESCE(?, dpop_key)
         WHERE user_id = ? AND id = ?",
    )
    .bind(tokens.access_token)
    .bind(tokens.refresh_token)
    .bind(tokens.expires_at)
    .bind(tokens.dpop_key)
    .bind(user_id.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?
    .rows_affected();
    Ok(updated > 0)
}

pub async fn update_preferences(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConnectionId,
    patch: &UpdateConnectionRequest,
) -> sqlx::Result<Option<UserConnection>> {
    sqlx::query(
        "UPDATE user_connections SET
             show_on_profile = COALESCE(?, show_on_profile),
             show_metadata = COALESCE(?, show_metadata),
             show_activity = CASE WHEN provider = 'spotify' THEN COALESCE(?, show_activity) ELSE 0 END
         WHERE user_id = ? AND id = ?",
    )
    .bind(patch.show_on_profile)
    .bind(patch.show_metadata)
    .bind(patch.show_activity)
    .bind(user_id.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .execute(pool)
    .await?;
    Ok(get(pool, user_id, id)
        .await?
        .map(|stored| stored.connection))
}

pub async fn remove(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConnectionId,
) -> sqlx::Result<Option<StoredConnection>> {
    let row = sqlx::query_as::<_, Row>(&format!(
        "DELETE FROM user_connections WHERE user_id = ? AND id = ? RETURNING {COLUMNS}"
    ))
    .bind(user_id.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(map_row))
}

pub async fn activity_sources(pool: &SqlitePool) -> sqlx::Result<Vec<StoredConnection>> {
    let rows = sqlx::query_as::<_, Row>(&format!(
        "SELECT {COLUMNS} FROM user_connections
         WHERE show_activity = 1 AND provider = 'spotify' ORDER BY user_id, id"
    ))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().filter_map(map_row).collect())
}

pub async fn session_of(
    pool: &SqlitePool,
    user_id: UserId,
    id: ConnectionId,
) -> sqlx::Result<ProviderSession> {
    let row = sqlx::query_as::<_, (Option<String>, Option<String>)>(
        "SELECT dpop_key, session FROM user_connections WHERE user_id = ? AND id = ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row
        .map(|(dpop_key, session)| ProviderSession { dpop_key, session })
        .unwrap_or_default())
}

pub async fn sealed_rows(pool: &SqlitePool, prefix: &str) -> sqlx::Result<Vec<SealedRow>> {
    let pattern = format!("{prefix}*");
    let rows = sqlx::query_as::<
        _,
        (
            i64,
            i64,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<String>,
        ),
    >(
        "SELECT id, user_id, provider, external_id, access_token, refresh_token, dpop_key
         FROM user_connections
         WHERE access_token GLOB ?1 OR refresh_token GLOB ?1 OR dpop_key GLOB ?1
         ORDER BY id",
    )
    .bind(pattern)
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(
            |(id, user, provider, external_id, access_token, refresh_token, dpop_key)| {
                ConnectionProvider::parse(&provider).map(|provider| SealedRow {
                    id: ConnectionId::from_u64(id as u64),
                    user_id: UserId::from_u64(user as u64),
                    provider,
                    external_id,
                    access_token,
                    refresh_token,
                    dpop_key,
                })
            },
        )
        .collect())
}

pub async fn reseal(
    pool: &SqlitePool,
    row: &SealedRow,
    access_token: Option<&str>,
    refresh_token: Option<&str>,
    dpop_key: Option<&str>,
) -> sqlx::Result<bool> {
    let updated = sqlx::query(
        "UPDATE user_connections SET access_token = ?, refresh_token = ?, dpop_key = ?
         WHERE id = ? AND user_id = ? AND access_token IS ? AND refresh_token IS ? AND dpop_key IS ?",
    )
    .bind(access_token)
    .bind(refresh_token)
    .bind(dpop_key)
    .bind(row.id.as_u64() as i64)
    .bind(row.user_id.as_u64() as i64)
    .bind(row.access_token.as_deref())
    .bind(row.refresh_token.as_deref())
    .bind(row.dpop_key.as_deref())
    .execute(pool)
    .await?
    .rows_affected();
    Ok(updated > 0)
}

pub async fn open_flow(pool: &SqlitePool, flow: NewFlow<'_>) -> sqlx::Result<bool> {
    let user = flow.user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "DELETE FROM connection_flows
         WHERE expires_at < ?1 OR (user_id = ?2 AND provider = ?3 AND claim_hash IS NULL)",
    )
    .bind(flow.now)
    .bind(user)
    .bind(flow.provider.as_str())
    .execute(&mut *tx)
    .await?;
    let (pending,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM connection_flows WHERE user_id = ?")
            .bind(user)
            .fetch_one(&mut *tx)
            .await?;
    if pending >= OAUTH_PENDING_MAX as i64 {
        return Ok(false);
    }
    sqlx::query(
        "INSERT INTO connection_flows
             (user_id, provider, state_hash, binding_hash, desktop, dpop_key, session,
              expires_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(user)
    .bind(flow.provider.as_str())
    .bind(flow.state_hash)
    .bind(flow.binding_hash)
    .bind(flow.desktop)
    .bind(flow.dpop_key)
    .bind(flow.session)
    .bind(flow.expires_at)
    .bind(flow.now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(true)
}

type FlowRow = (
    i64,
    String,
    Option<Vec<u8>>,
    bool,
    Option<String>,
    Option<String>,
    i64,
);

pub async fn take_flow(pool: &SqlitePool, state_hash: &[u8]) -> sqlx::Result<Option<TakenFlow>> {
    let row = sqlx::query_as::<_, FlowRow>(
        "DELETE FROM connection_flows WHERE state_hash = ? AND claim_hash IS NULL
         RETURNING user_id, provider, binding_hash, desktop, dpop_key, session, expires_at",
    )
    .bind(state_hash)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(
        |(user, provider, binding_hash, desktop, dpop_key, session, expires_at)| {
            ConnectionProvider::parse(&provider).map(|provider| TakenFlow {
                user_id: UserId::from_u64(user as u64),
                provider,
                binding_hash,
                desktop,
                dpop_key,
                session,
                expires_at,
            })
        },
    ))
}

pub async fn hold_claim(
    pool: &SqlitePool,
    user_id: UserId,
    provider: ConnectionProvider,
    claim_hash: &[u8],
    pending: &str,
    expires_at: i64,
    now: i64,
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "DELETE FROM connection_flows
         WHERE expires_at < ?1 OR (user_id = ?2 AND provider = ?3 AND claim_hash IS NOT NULL)",
    )
    .bind(now)
    .bind(user_id.as_u64() as i64)
    .bind(provider.as_str())
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO connection_flows (user_id, provider, claim_hash, pending, expires_at, created_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(user_id.as_u64() as i64)
    .bind(provider.as_str())
    .bind(claim_hash)
    .bind(pending)
    .bind(expires_at)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(())
}

pub async fn take_claim(pool: &SqlitePool, claim_hash: &[u8]) -> sqlx::Result<Option<HeldClaim>> {
    let row = sqlx::query_as::<_, (i64, String, Option<String>, i64)>(
        "DELETE FROM connection_flows WHERE claim_hash = ?
         RETURNING user_id, provider, pending, expires_at",
    )
    .bind(claim_hash)
    .fetch_optional(pool)
    .await?;
    Ok(row.and_then(|(user, provider, pending, expires_at)| {
        let provider = ConnectionProvider::parse(&provider)?;
        Some(HeldClaim {
            user_id: UserId::from_u64(user as u64),
            provider,
            pending: pending?,
            expires_at,
        })
    }))
}

pub async fn challenge(
    pool: &SqlitePool,
    user_id: UserId,
    domain: &str,
    fresh_token: &str,
    expires_at: i64,
    now: i64,
) -> sqlx::Result<Option<(String, i64)>> {
    let user = user_id.as_u64() as i64;
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("DELETE FROM domain_challenges WHERE expires_at < ?")
        .bind(now)
        .execute(&mut *tx)
        .await?;
    let existing = sqlx::query_as::<_, (String, i64)>(
        "SELECT token, expires_at FROM domain_challenges WHERE user_id = ? AND domain = ?",
    )
    .bind(user)
    .bind(domain)
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(found) = existing {
        tx.commit().await?;
        return Ok(Some(found));
    }
    let (pending,) =
        sqlx::query_as::<_, (i64,)>("SELECT COUNT(*) FROM domain_challenges WHERE user_id = ?")
            .bind(user)
            .fetch_one(&mut *tx)
            .await?;
    if pending >= DOMAIN_CHALLENGES_MAX {
        return Ok(None);
    }
    sqlx::query(
        "INSERT INTO domain_challenges (user_id, domain, token, created_at, expires_at)
         VALUES (?, ?, ?, ?, ?)",
    )
    .bind(user)
    .bind(domain)
    .bind(fresh_token)
    .bind(now)
    .bind(expires_at)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some((fresh_token.to_string(), expires_at)))
}

pub async fn challenge_of(
    pool: &SqlitePool,
    user_id: UserId,
    domain: &str,
    now: i64,
) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT token FROM domain_challenges WHERE user_id = ? AND domain = ? AND expires_at >= ?",
    )
    .bind(user_id.as_u64() as i64)
    .bind(domain)
    .bind(now)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(token,)| token))
}

pub async fn drop_challenge(pool: &SqlitePool, user_id: UserId, domain: &str) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM domain_challenges WHERE user_id = ? AND domain = ?")
        .bind(user_id.as_u64() as i64)
        .bind(domain)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn keep_challenge(pool: &SqlitePool, user_id: UserId, domain: &str) -> sqlx::Result<()> {
    sqlx::query("UPDATE domain_challenges SET expires_at = ? WHERE user_id = ? AND domain = ?")
        .bind(KEPT_CHALLENGE_EXPIRY)
        .bind(user_id.as_u64() as i64)
        .bind(domain)
        .execute(pool)
        .await?;
    Ok(())
}

pub async fn holder(pool: &SqlitePool, user_id: UserId) -> sqlx::Result<Option<String>> {
    let row = sqlx::query_as::<_, (String,)>(
        "SELECT username FROM users WHERE id = ? AND deleted_at IS NULL AND is_bot = 0",
    )
    .bind(user_id.as_u64() as i64)
    .fetch_optional(pool)
    .await?;
    Ok(row.map(|(username,)| username))
}

pub async fn purge_expired(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let flows = sqlx::query("DELETE FROM connection_flows WHERE expires_at < ?")
        .bind(now)
        .execute(pool)
        .await?
        .rows_affected();
    let challenges = sqlx::query("DELETE FROM domain_challenges WHERE expires_at < ?")
        .bind(now)
        .execute(pool)
        .await?
        .rows_affected();
    Ok(flows + challenges)
}

pub(crate) async fn erase(
    tx: &mut Transaction<'static, Sqlite>,
    user_id: UserId,
) -> sqlx::Result<()> {
    for statement in [
        "DELETE FROM user_connections WHERE user_id = ?1",
        "DELETE FROM connection_flows WHERE user_id = ?1",
        "DELETE FROM domain_challenges WHERE user_id = ?1",
    ] {
        sqlx::query(statement)
            .bind(user_id.as_u64() as i64)
            .execute(&mut **tx)
            .await?;
    }
    Ok(())
}
