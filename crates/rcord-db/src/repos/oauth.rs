use super::begin_immediate;
use rcord_proto::ids::{ApplicationId, SessionId, Snowflake, UserId};
use rcord_proto::oauth::{
    AuthorizedApp, ExportedAuthorizedApp, OauthScope, OauthScopes, OAUTH_ACCESS_TTL_SECS,
    OAUTH_CODE_TTL_SECS, OAUTH_GRANTS_MAX, OAUTH_LOGINS_PER_GRANT, OAUTH_REFRESH_TTL_SECS,
};
use rcord_proto::voice::constant_time_eq;
use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{ConnectOptions, Connection, Sqlite, SqliteExecutor, SqlitePool, Transaction};
use std::path::Path;

const USE_INTERVAL_SECS: i64 = 60;

const LIVE_GRANT: &str = "
    JOIN users u ON u.id = g.user_id AND u.is_disabled = 0 AND u.deleted_at IS NULL
    JOIN applications a ON a.id = g.application_id
    JOIN users o ON o.id = a.owner_id AND o.is_disabled = 0 AND o.deleted_at IS NULL
    JOIN users b ON b.id = a.bot_user_id AND b.is_disabled = 0 AND b.deleted_at IS NULL";

const STILL_USED: &str = "
    (EXISTS (SELECT 1 FROM oauth_codes c WHERE c.grant_id = g.id AND c.expires_at > ?1)
     OR EXISTS (SELECT 1 FROM oauth_logins l
                WHERE l.grant_id = g.id AND l.refresh_expires_at > ?1))";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Client {
    pub application_id: ApplicationId,
    pub name: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub verified: bool,
    pub secret_hash: Option<String>,
    pub redirect_uris: Vec<String>,
    pub public_client: bool,
    pub version: i64,
}

type ClientRow = (
    i64,
    String,
    String,
    Option<String>,
    bool,
    Option<String>,
    String,
    bool,
    i64,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saved {
    Done,
    ReadAgain,
    PublicClient,
    Unknown,
}

#[derive(Clone, Copy, Debug)]
pub struct Agreement<'a> {
    pub user_id: UserId,
    pub session_id: SessionId,
    pub application_id: ApplicationId,
    pub scopes: OauthScopes,
    pub redirect_uri: &'a str,
    pub code_challenge: Option<&'a str>,
    pub code_hash: &'a str,
    pub now: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agreed {
    Given(OauthScopes),
    Full,
    SignedOut,
    UnknownClient,
}

#[derive(Clone, Copy, Debug)]
pub struct Issued<'a> {
    pub family_hash: &'a str,
    pub access_hash: &'a str,
    pub refresh_hash: &'a str,
}

#[derive(Clone, Copy, Debug)]
pub struct CodeExchange<'a> {
    pub application_id: ApplicationId,
    pub code_hash: &'a str,
    pub redirect_uri: &'a str,
    pub code_challenge: Option<&'a str>,
    pub issued: Issued<'a>,
    pub now: i64,
}

#[derive(Clone, Copy, Debug)]
pub struct Renewal<'a> {
    pub application_id: ApplicationId,
    pub family_hash: &'a str,
    pub presented_hash: &'a str,
    pub scopes: Option<OauthScopes>,
    pub access_hash: &'a str,
    pub refresh_hash: &'a str,
    pub now: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exchanged {
    Issued {
        user_id: UserId,
        scopes: OauthScopes,
    },
    BeyondTheAgreement,
    Replayed(UserId),
    Refused,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Access {
    pub grant_id: i64,
    pub user_id: UserId,
    pub application_id: ApplicationId,
    pub scopes: OauthScopes,
    pub email: Option<String>,
}

fn raw(id: Snowflake) -> i64 {
    id.as_u64() as i64
}

fn snowflake(raw: i64) -> Snowflake {
    Snowflake::from_u64(raw as u64)
}

fn effective(granted: i64, asked: i64, email: Option<&str>) -> OauthScopes {
    let scopes = OauthScopes::from_bits(granted).within(OauthScopes::from_bits(asked));
    match email {
        Some(_) => scopes,
        None => scopes.without(OauthScopes::default().with(OauthScope::Email)),
    }
}

pub async fn client<'c>(
    executor: impl SqliteExecutor<'c>,
    application_id: ApplicationId,
) -> sqlx::Result<Option<Client>> {
    let row = sqlx::query_as::<_, ClientRow>(
        "SELECT a.id, a.name, a.description, b.avatar_path,
                COALESCE((SELECT d.verified FROM application_discovery d
                          WHERE d.application_id = a.id), 0) = 1,
                a.oauth_client_secret_hash, a.oauth_redirect_uris_json, a.oauth_public_client,
                a.oauth_version
         FROM applications a
         JOIN users o ON o.id = a.owner_id AND o.is_disabled = 0 AND o.deleted_at IS NULL
         JOIN users b ON b.id = a.bot_user_id AND b.is_disabled = 0 AND b.deleted_at IS NULL
         WHERE a.id = ?",
    )
    .bind(raw(application_id))
    .fetch_optional(executor)
    .await?;
    Ok(row.map(
        |(id, name, description, icon_url, verified, secret_hash, uris, public_client, version)| {
            Client {
                application_id: snowflake(id),
                name,
                description,
                icon_url,
                verified,
                secret_hash,
                redirect_uris: serde_json::from_str(&uris).unwrap_or_default(),
                public_client,
                version,
            }
        },
    ))
}

async fn version_of(
    tx: &mut Transaction<'static, Sqlite>,
    application_id: ApplicationId,
) -> sqlx::Result<Option<(i64, bool)>> {
    sqlx::query_as("SELECT oauth_version, oauth_public_client FROM applications WHERE id = ?")
        .bind(raw(application_id))
        .fetch_optional(&mut **tx)
        .await
}

pub async fn save_settings(
    pool: &SqlitePool,
    application_id: ApplicationId,
    redirect_uris: &[String],
    public_client: bool,
    read_version: i64,
) -> sqlx::Result<Saved> {
    let mut tx = begin_immediate(pool).await?;
    let outcome = match version_of(&mut tx, application_id).await? {
        None => Saved::Unknown,
        Some((version, _)) if version != read_version => Saved::ReadAgain,
        Some(_) => Saved::Done,
    };
    if outcome != Saved::Done {
        tx.rollback().await?;
        return Ok(outcome);
    }
    sqlx::query(
        "UPDATE applications SET
             oauth_redirect_uris_json = ?1,
             oauth_public_client = ?2,
             oauth_client_secret_hash = CASE WHEN ?2 THEN NULL ELSE oauth_client_secret_hash END,
             oauth_version = oauth_version + 1
         WHERE id = ?3",
    )
    .bind(serde_json::json!(redirect_uris).to_string())
    .bind(public_client)
    .bind(raw(application_id))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Saved::Done)
}

pub async fn replace_secret(
    pool: &SqlitePool,
    application_id: ApplicationId,
    secret_hash: &str,
    read_version: i64,
) -> sqlx::Result<Saved> {
    let mut tx = begin_immediate(pool).await?;
    let outcome = match version_of(&mut tx, application_id).await? {
        None => Saved::Unknown,
        Some((version, _)) if version != read_version => Saved::ReadAgain,
        Some((_, true)) => Saved::PublicClient,
        Some(_) => Saved::Done,
    };
    if outcome != Saved::Done {
        tx.rollback().await?;
        return Ok(outcome);
    }
    sqlx::query(
        "UPDATE applications SET oauth_client_secret_hash = ?, oauth_version = oauth_version + 1
         WHERE id = ?",
    )
    .bind(secret_hash)
    .bind(raw(application_id))
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Saved::Done)
}

pub async fn verified_email<'c>(
    executor: impl SqliteExecutor<'c>,
    user_id: UserId,
) -> sqlx::Result<Option<String>> {
    Ok(sqlx::query_scalar::<_, Option<String>>(
        "SELECT CASE WHEN email_verified_at IS NOT NULL THEN email END FROM users WHERE id = ?",
    )
    .bind(raw(user_id))
    .fetch_optional(executor)
    .await?
    .flatten())
}

pub async fn has_room(
    pool: &SqlitePool,
    user_id: UserId,
    application_id: ApplicationId,
) -> sqlx::Result<bool> {
    others(pool, user_id, application_id)
        .await
        .map(|count| count < OAUTH_GRANTS_MAX)
}

async fn others<'c>(
    executor: impl SqliteExecutor<'c>,
    user_id: UserId,
    application_id: ApplicationId,
) -> sqlx::Result<i64> {
    sqlx::query_scalar(
        "SELECT COUNT(*) FROM oauth_grants WHERE user_id = ? AND application_id <> ?",
    )
    .bind(raw(user_id))
    .bind(raw(application_id))
    .fetch_one(executor)
    .await
}

pub async fn agree(pool: &SqlitePool, agreement: &Agreement<'_>) -> sqlx::Result<Agreed> {
    let mut tx = begin_immediate(pool).await?;
    let present: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sessions s JOIN users u ON u.id = s.user_id
                        WHERE s.id = ? AND s.user_id = ? AND s.revoked = 0 AND s.expires_at > ?
                          AND u.is_disabled = 0 AND u.deleted_at IS NULL)",
    )
    .bind(raw(agreement.session_id))
    .bind(raw(agreement.user_id))
    .bind(agreement.now)
    .fetch_one(&mut *tx)
    .await?;
    let refused = if !present {
        Some(Agreed::SignedOut)
    } else if client(&mut *tx, agreement.application_id).await?.is_none() {
        Some(Agreed::UnknownClient)
    } else if others(&mut *tx, agreement.user_id, agreement.application_id).await?
        >= OAUTH_GRANTS_MAX
    {
        Some(Agreed::Full)
    } else {
        None
    };
    if let Some(reason) = refused {
        tx.rollback().await?;
        return Ok(reason);
    }
    let mut scopes = agreement.scopes.within(OauthScopes::PERSONAL);
    if super::safety::is_protected(&mut *tx, agreement.user_id).await? {
        scopes = scopes.without(OauthScopes::SHELTERED);
    }
    let email = verified_email(&mut *tx, agreement.user_id).await?;
    let scopes = effective(scopes.bits(), scopes.bits(), email.as_deref());
    let grant_id: i64 = sqlx::query_scalar(
        "INSERT INTO oauth_grants (user_id, application_id, scopes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4)
         ON CONFLICT (user_id, application_id) DO UPDATE SET
             scopes = excluded.scopes, updated_at = excluded.updated_at
         RETURNING id",
    )
    .bind(raw(agreement.user_id))
    .bind(raw(agreement.application_id))
    .bind(scopes.bits())
    .bind(agreement.now)
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query(
        "INSERT INTO oauth_codes
             (code_hash, grant_id, redirect_uri, code_challenge, scopes, expires_at)
         VALUES (?, ?, ?, ?, ?, ?)",
    )
    .bind(agreement.code_hash)
    .bind(grant_id)
    .bind(agreement.redirect_uri)
    .bind(agreement.code_challenge)
    .bind(scopes.bits())
    .bind(agreement.now + OAUTH_CODE_TTL_SECS)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Agreed::Given(scopes))
}

async fn live_grant(
    tx: &mut Transaction<'static, Sqlite>,
    grant_id: i64,
    application_id: ApplicationId,
) -> sqlx::Result<Option<(UserId, i64, Option<String>)>> {
    let row = sqlx::query_as::<_, (i64, i64, Option<String>)>(&format!(
        "SELECT g.user_id, g.scopes,
                CASE WHEN u.email_verified_at IS NOT NULL THEN u.email END
         FROM oauth_grants g {LIVE_GRANT}
         WHERE g.id = ? AND g.application_id = ?"
    ))
    .bind(grant_id)
    .bind(raw(application_id))
    .fetch_optional(&mut **tx)
    .await?;
    Ok(row.map(|(user_id, scopes, email)| (snowflake(user_id), scopes, email)))
}

async fn drop_family(
    tx: &mut Transaction<'static, Sqlite>,
    family_hash: &str,
    grant_id: i64,
    now: i64,
) -> sqlx::Result<()> {
    sqlx::query("DELETE FROM oauth_logins WHERE family_hash = ?")
        .bind(family_hash)
        .execute(&mut **tx)
        .await?;
    sqlx::query(&format!(
        "DELETE FROM oauth_grants AS g WHERE g.id = ?2 AND NOT {STILL_USED}"
    ))
    .bind(now)
    .bind(grant_id)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

async fn replayed_code(
    tx: &mut Transaction<'static, Sqlite>,
    exchange: &CodeExchange<'_>,
) -> sqlx::Result<Exchanged> {
    let known = sqlx::query_as::<_, (String, i64, i64)>(
        "SELECT l.family_hash, l.grant_id, g.user_id FROM oauth_logins l
         JOIN oauth_grants g ON g.id = l.grant_id
         WHERE l.code_hash = ? AND g.application_id = ?",
    )
    .bind(exchange.code_hash)
    .bind(raw(exchange.application_id))
    .fetch_optional(&mut **tx)
    .await?;
    let Some((family_hash, grant_id, user_id)) = known else {
        return Ok(Exchanged::Refused);
    };
    drop_family(tx, &family_hash, grant_id, exchange.now).await?;
    Ok(Exchanged::Replayed(snowflake(user_id)))
}

fn same(left: Option<&str>, right: Option<&str>) -> bool {
    match (left, right) {
        (None, None) => true,
        (Some(left), Some(right)) => constant_time_eq(left.as_bytes(), right.as_bytes()),
        _ => false,
    }
}

async fn redeem(
    tx: &mut Transaction<'static, Sqlite>,
    exchange: &CodeExchange<'_>,
) -> sqlx::Result<Exchanged> {
    let taken = sqlx::query_as::<_, (i64, String, Option<String>, i64, i64)>(
        "DELETE FROM oauth_codes
         WHERE code_hash = ?
           AND grant_id IN (SELECT id FROM oauth_grants WHERE application_id = ?)
         RETURNING grant_id, redirect_uri, code_challenge, scopes, expires_at",
    )
    .bind(exchange.code_hash)
    .bind(raw(exchange.application_id))
    .fetch_optional(&mut **tx)
    .await?;
    let Some((grant_id, redirect_uri, challenge, asked, expires_at)) = taken else {
        return replayed_code(tx, exchange).await;
    };
    let bound = expires_at > exchange.now
        && same(Some(&redirect_uri), Some(exchange.redirect_uri))
        && same(challenge.as_deref(), exchange.code_challenge);
    let Some(app) = client(&mut **tx, exchange.application_id).await? else {
        return Ok(Exchanged::Refused);
    };
    let registered = app
        .redirect_uris
        .iter()
        .any(|known| rcord_proto::oauth::redirect_matches(known, &redirect_uri));
    if !bound || !registered || (app.public_client && challenge.is_none()) {
        return Ok(Exchanged::Refused);
    }
    let Some((user_id, granted, email)) = live_grant(tx, grant_id, exchange.application_id).await?
    else {
        return Ok(Exchanged::Refused);
    };
    sqlx::query(
        "INSERT INTO oauth_logins
             (family_hash, grant_id, code_hash, access_hash, refresh_hash, scopes,
              created_at, renewed_at, access_expires_at, refresh_expires_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9)",
    )
    .bind(exchange.issued.family_hash)
    .bind(grant_id)
    .bind(exchange.code_hash)
    .bind(exchange.issued.access_hash)
    .bind(exchange.issued.refresh_hash)
    .bind(asked)
    .bind(exchange.now)
    .bind(exchange.now + OAUTH_ACCESS_TTL_SECS)
    .bind(exchange.now + OAUTH_REFRESH_TTL_SECS)
    .execute(&mut **tx)
    .await?;
    sqlx::query(
        "DELETE FROM oauth_logins WHERE grant_id = ?1 AND family_hash NOT IN (
             SELECT family_hash FROM oauth_logins WHERE grant_id = ?1
             ORDER BY renewed_at DESC, rowid DESC LIMIT ?2)",
    )
    .bind(grant_id)
    .bind(OAUTH_LOGINS_PER_GRANT)
    .execute(&mut **tx)
    .await?;
    Ok(Exchanged::Issued {
        user_id,
        scopes: effective(granted, asked, email.as_deref()),
    })
}

pub async fn exchange(pool: &SqlitePool, exchange: &CodeExchange<'_>) -> sqlx::Result<Exchanged> {
    let mut tx = begin_immediate(pool).await?;
    let outcome = redeem(&mut tx, exchange).await?;
    tx.commit().await?;
    Ok(outcome)
}

async fn rotate(
    tx: &mut Transaction<'static, Sqlite>,
    renewal: &Renewal<'_>,
) -> sqlx::Result<Exchanged> {
    let known = sqlx::query_as::<_, (i64, String, i64, i64)>(
        "SELECT l.grant_id, l.refresh_hash, l.scopes, l.refresh_expires_at FROM oauth_logins l
         JOIN oauth_grants g ON g.id = l.grant_id
         WHERE l.family_hash = ? AND g.application_id = ?",
    )
    .bind(renewal.family_hash)
    .bind(raw(renewal.application_id))
    .fetch_optional(&mut **tx)
    .await?;
    let Some((grant_id, current, asked, expires_at)) = known else {
        return Ok(Exchanged::Refused);
    };
    let Some((user_id, granted, email)) = live_grant(tx, grant_id, renewal.application_id).await?
    else {
        return Ok(Exchanged::Refused);
    };
    if !constant_time_eq(current.as_bytes(), renewal.presented_hash.as_bytes()) {
        drop_family(tx, renewal.family_hash, grant_id, renewal.now).await?;
        return Ok(Exchanged::Replayed(user_id));
    }
    if expires_at <= renewal.now {
        drop_family(tx, renewal.family_hash, grant_id, renewal.now).await?;
        return Ok(Exchanged::Refused);
    }
    let scopes = effective(granted, asked, email.as_deref());
    let kept = match renewal.scopes {
        Some(wanted) if !scopes.covers(wanted) || wanted.is_empty() => {
            return Ok(Exchanged::BeyondTheAgreement)
        }
        Some(wanted) => wanted.bits(),
        None => asked,
    };
    sqlx::query(
        "UPDATE oauth_logins SET
             access_hash = ?, refresh_hash = ?, scopes = ?, renewed_at = ?,
             access_expires_at = ?, refresh_expires_at = ?
         WHERE family_hash = ?",
    )
    .bind(renewal.access_hash)
    .bind(renewal.refresh_hash)
    .bind(kept)
    .bind(renewal.now)
    .bind(renewal.now + OAUTH_ACCESS_TTL_SECS)
    .bind(renewal.now + OAUTH_REFRESH_TTL_SECS)
    .bind(renewal.family_hash)
    .execute(&mut **tx)
    .await?;
    sqlx::query("UPDATE oauth_grants SET last_used_at = ? WHERE id = ?")
        .bind(renewal.now)
        .bind(grant_id)
        .execute(&mut **tx)
        .await?;
    Ok(Exchanged::Issued {
        user_id,
        scopes: effective(granted, kept, email.as_deref()),
    })
}

pub async fn renew(pool: &SqlitePool, renewal: &Renewal<'_>) -> sqlx::Result<Exchanged> {
    let mut tx = begin_immediate(pool).await?;
    let outcome = rotate(&mut tx, renewal).await?;
    tx.commit().await?;
    Ok(outcome)
}

pub async fn access(
    pool: &SqlitePool,
    access_hash: &str,
    now: i64,
) -> sqlx::Result<Option<Access>> {
    let row =
        sqlx::query_as::<_, (i64, i64, i64, i64, i64, Option<String>, Option<i64>)>(&format!(
            "SELECT g.id, g.user_id, g.application_id, g.scopes, l.scopes,
                CASE WHEN u.email_verified_at IS NOT NULL THEN u.email END, g.last_used_at
         FROM oauth_logins l
         JOIN oauth_grants g ON g.id = l.grant_id {LIVE_GRANT}
         WHERE l.access_hash = ? AND l.access_expires_at > ?"
        ))
        .bind(access_hash)
        .bind(now)
        .fetch_optional(pool)
        .await?;
    let Some((grant_id, user_id, application_id, granted, asked, email, used)) = row else {
        return Ok(None);
    };
    if used.is_none_or(|used| used <= now - USE_INTERVAL_SECS) {
        sqlx::query("UPDATE oauth_grants SET last_used_at = ? WHERE id = ?")
            .bind(now)
            .bind(grant_id)
            .execute(pool)
            .await?;
    }
    Ok(Some(Access {
        grant_id,
        user_id: snowflake(user_id),
        application_id: snowflake(application_id),
        scopes: effective(granted, asked, email.as_deref()),
        email,
    }))
}

pub async fn is_alive(
    pool: &SqlitePool,
    access_hash: &str,
    refresh: Option<(&str, &str)>,
    now: i64,
) -> sqlx::Result<bool> {
    let (family_hash, refresh_hash) = refresh.unzip();
    sqlx::query_scalar(&format!(
        "SELECT EXISTS (
             SELECT 1 FROM oauth_logins l
             JOIN oauth_grants g ON g.id = l.grant_id {LIVE_GRANT}
             WHERE (l.access_hash = ?1 AND l.access_expires_at > ?4)
                OR (l.family_hash = ?2 AND l.refresh_hash = ?3 AND l.refresh_expires_at > ?4))"
    ))
    .bind(access_hash)
    .bind(family_hash)
    .bind(refresh_hash)
    .bind(now)
    .fetch_one(pool)
    .await
}

pub async fn end_login(
    pool: &SqlitePool,
    application_id: ApplicationId,
    access_hash: &str,
    family_hash: Option<&str>,
    now: i64,
) -> sqlx::Result<Option<UserId>> {
    let mut tx = begin_immediate(pool).await?;
    let known = sqlx::query_as::<_, (String, i64, i64)>(
        "SELECT l.family_hash, l.grant_id, g.user_id FROM oauth_logins l
         JOIN oauth_grants g ON g.id = l.grant_id
         WHERE (l.access_hash = ? OR l.family_hash = ?) AND g.application_id = ?",
    )
    .bind(access_hash)
    .bind(family_hash)
    .bind(raw(application_id))
    .fetch_optional(&mut *tx)
    .await?;
    let Some((family_hash, grant_id, user_id)) = known else {
        tx.rollback().await?;
        return Ok(None);
    };
    drop_family(&mut tx, &family_hash, grant_id, now).await?;
    tx.commit().await?;
    Ok(Some(snowflake(user_id)))
}

pub async fn authorized(
    pool: &SqlitePool,
    user_id: UserId,
    now: i64,
) -> sqlx::Result<Vec<AuthorizedApp>> {
    let rows =
        sqlx::query_as::<_, (i64, String, Option<String>, bool, i64, i64, Option<i64>)>(&format!(
            "SELECT g.application_id, a.name, b.avatar_path,
                    COALESCE((SELECT d.verified FROM application_discovery d
                              WHERE d.application_id = a.id), 0) = 1,
                    g.scopes, g.created_at, g.last_used_at
             FROM oauth_grants g {LIVE_GRANT}
             WHERE g.user_id = ?2 AND {STILL_USED}
             ORDER BY g.updated_at DESC, g.id DESC"
        ))
        .bind(now)
        .bind(raw(user_id))
        .fetch_all(pool)
        .await?;
    Ok(rows
        .into_iter()
        .map(
            |(application_id, name, icon_url, verified, scopes, created_at, last_used_at)| {
                AuthorizedApp {
                    application_id: snowflake(application_id),
                    name,
                    icon_url,
                    verified,
                    scopes: OauthScopes::from_bits(scopes).list(),
                    created_at,
                    last_used_at,
                }
            },
        )
        .collect())
}

pub async fn revoke(
    pool: &SqlitePool,
    user_id: UserId,
    application_id: ApplicationId,
) -> sqlx::Result<bool> {
    let revoked = sqlx::query("DELETE FROM oauth_grants WHERE user_id = ? AND application_id = ?")
        .bind(raw(user_id))
        .bind(raw(application_id))
        .execute(pool)
        .await?;
    Ok(revoked.rows_affected() > 0)
}

pub async fn exported(
    pool: &SqlitePool,
    user_id: UserId,
) -> sqlx::Result<Vec<ExportedAuthorizedApp>> {
    let rows = sqlx::query_as::<_, (i64, String, i64, i64, i64, Option<i64>)>(
        "SELECT g.application_id, a.name, g.scopes, g.created_at, g.updated_at, g.last_used_at
         FROM oauth_grants g JOIN applications a ON a.id = g.application_id
         WHERE g.user_id = ? ORDER BY g.id",
    )
    .bind(raw(user_id))
    .fetch_all(pool)
    .await?;
    Ok(rows
        .into_iter()
        .map(
            |(application_id, name, scopes, created_at, updated_at, last_used_at)| {
                ExportedAuthorizedApp {
                    application_id: snowflake(application_id),
                    name,
                    scopes: OauthScopes::from_bits(scopes).list(),
                    created_at,
                    updated_at,
                    last_used_at,
                }
            },
        )
        .collect())
}

pub async fn purge(pool: &SqlitePool, now: i64) -> sqlx::Result<u64> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query("DELETE FROM oauth_codes WHERE expires_at <= ?")
        .bind(now)
        .execute(&mut *tx)
        .await?;
    sqlx::query("DELETE FROM oauth_logins WHERE refresh_expires_at <= ?")
        .bind(now)
        .execute(&mut *tx)
        .await?;
    let ended = sqlx::query(&format!(
        "DELETE FROM oauth_grants AS g WHERE NOT {STILL_USED}"
    ))
    .bind(now)
    .execute(&mut *tx)
    .await?
    .rows_affected();
    tx.commit().await?;
    Ok(ended)
}

pub async fn forget_all_in(database: &Path) -> sqlx::Result<u64> {
    let mut connection = SqliteConnectOptions::new()
        .filename(database)
        .create_if_missing(false)
        .foreign_keys(true)
        .connect()
        .await?;
    let known: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM sqlite_schema WHERE type = 'table' AND name = 'oauth_grants')",
    )
    .fetch_one(&mut connection)
    .await?;
    let mut forgotten = 0;
    if known {
        let mut tx = connection.begin().await?;
        for table in ["oauth_codes", "oauth_logins", "oauth_grants"] {
            forgotten = sqlx::query(&format!("DELETE FROM {table}"))
                .execute(&mut *tx)
                .await?
                .rows_affected();
        }
        tx.commit().await?;
    }
    connection.close().await?;
    Ok(forgotten)
}
