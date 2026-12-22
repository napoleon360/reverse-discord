use super::begin_immediate;
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::marketplace::{
    CatalogSort, ModAuthor, ModClass, ModRating, ModStatus, ModSummary, ModVersion, ReportStatus,
    RevocationCursor, VERSIONS_PER_MOD_MAX,
};
use rcord_proto::security::{
    ExportedMarketplace, ExportedMod, ExportedModInstall, ExportedModRating, ExportedModReport,
};
use sqlx::{SqliteConnection, SqlitePool};

const SUMMARY_SELECT: &str = "SELECT m.id, m.slug, m.manifest_id, m.name, m.summary, m.class,
        m.author_id, u.username AS author_username, u.display_name AS author_display_name,
        m.latest_version AS version, m.latest_version_id AS version_id,
        v.sha256 AS sha256, v.size AS size, v.permissions AS permissions,
        m.status, m.verified, m.featured, m.installs, m.rating_average, m.rating_count,
        m.created_at, m.updated_at, m.description, m.revoked_reason, m.withdrawn_at
     FROM marketplace_mods m
     JOIN users u ON u.id = m.author_id
     LEFT JOIN marketplace_mod_versions v ON v.id = m.latest_version_id";

const VERSION_SELECT: &str = "SELECT id, mod_id, version, manifest, permissions, sha256, size,
        storage_path, release_notes, summary, sounds, status, review_reason, reviewed_at, created_at
     FROM marketplace_mod_versions";

const PUBLIC: &str =
    "m.status = 'approved' AND m.latest_version_id IS NOT NULL AND m.withdrawn_at IS NULL";

#[derive(sqlx::FromRow)]
struct SummaryRow {
    id: i64,
    slug: String,
    manifest_id: String,
    name: String,
    summary: String,
    class: String,
    author_id: i64,
    author_username: String,
    author_display_name: Option<String>,
    version: Option<String>,
    version_id: Option<i64>,
    sha256: Option<String>,
    size: Option<i64>,
    permissions: Option<String>,
    status: String,
    verified: i64,
    featured: i64,
    installs: i64,
    rating_average: f64,
    rating_count: i64,
    created_at: i64,
    updated_at: i64,
    description: String,
    revoked_reason: Option<String>,
    withdrawn_at: Option<i64>,
}

#[derive(sqlx::FromRow)]
struct VersionRow {
    id: i64,
    mod_id: i64,
    version: String,
    manifest: String,
    permissions: String,
    sha256: String,
    size: i64,
    storage_path: String,
    release_notes: String,
    summary: String,
    sounds: String,
    status: String,
    review_reason: Option<String>,
    reviewed_at: Option<i64>,
    created_at: i64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModRecord {
    pub summary: ModSummary,
    pub author_id: UserId,
    pub description: String,
    pub revoked_reason: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionRecord {
    pub mod_id: Snowflake,
    pub manifest: String,
    pub storage_path: String,
    pub summary: String,
    pub sounds: String,
    pub version: ModVersion,
}

#[derive(Clone, Debug)]
pub struct NewMod<'a> {
    pub id: Snowflake,
    pub manifest_id: &'a str,
    pub author_id: UserId,
    pub name: &'a str,
    pub summary: &'a str,
    pub description: &'a str,
    pub class: ModClass,
}

#[derive(Clone, Debug)]
pub struct NewVersion<'a> {
    pub id: Snowflake,
    pub version: &'a str,
    pub name: &'a str,
    pub description: &'a str,
    pub summary: &'a str,
    pub sounds: &'a str,
    pub manifest: &'a str,
    pub permissions: &'a [String],
    pub sha256: &'a str,
    pub size: i64,
    pub storage_path: &'a str,
    pub release_notes: &'a str,
    pub approved: bool,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quotas {
    pub mods_per_user: u32,
    pub publish_per_day: u32,
    pub day_start: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Publication {
    Created,
    ModQuota,
    DayQuota,
    Taken,
    NotFound,
    Revoked,
    ClassChanged,
    NotNewer,
    TooManyVersions,
    Withdrawn,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revocation {
    pub id: Snowflake,
    pub fresh: bool,
    pub public: bool,
    pub manifest_id: String,
    pub class: ModClass,
    pub name: String,
    pub reason: String,
    pub revoked_at: i64,
    pub sha256: Vec<String>,
    pub author_id: UserId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReportRecord {
    pub id: Snowflake,
    pub mod_id: Snowflake,
    pub reporter: ModAuthor,
    pub reason: String,
    pub status: ReportStatus,
    pub created_at: i64,
    pub resolved_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Done(Snowflake),
    Missing,
    NotPending,
    Revoked,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogFilter {
    pub search: Option<String>,
    pub class: Option<ModClass>,
    pub verified_only: bool,
    pub sort: CatalogSort,
    pub allow_plugins: bool,
    pub offset: u32,
    pub limit: u32,
}

fn id(value: Snowflake) -> i64 {
    value.as_u64() as i64
}

fn snowflake(value: i64) -> Snowflake {
    Snowflake::from_u64(value as u64)
}

fn status_of(raw: &str) -> ModStatus {
    ModStatus::parse(raw).unwrap_or(ModStatus::PendingReview)
}

fn permissions_of(raw: Option<&str>) -> Vec<String> {
    raw.and_then(|text| serde_json::from_str::<Vec<String>>(text).ok())
        .unwrap_or_default()
}

fn like(search: &str) -> String {
    let mut pattern = String::with_capacity(search.len() + 2);
    pattern.push('%');
    for c in search.to_lowercase().chars() {
        if matches!(c, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(c);
    }
    pattern.push('%');
    pattern
}

fn record(row: SummaryRow) -> ModRecord {
    let author_id = snowflake(row.author_id);
    ModRecord {
        author_id,
        description: row.description,
        revoked_reason: row.revoked_reason,
        summary: ModSummary {
            id: snowflake(row.id),
            slug: row.slug,
            manifest_id: row.manifest_id,
            name: row.name,
            summary: row.summary,
            class: ModClass::parse(&row.class).unwrap_or(ModClass::Theme),
            author: ModAuthor {
                id: author_id,
                username: row.author_username,
                display_name: row.author_display_name,
            },
            version: row.version,
            version_id: row.version_id.map(snowflake),
            sha256: row.sha256,
            size: row.size,
            permissions: permissions_of(row.permissions.as_deref()),
            status: status_of(&row.status),
            verified: row.verified != 0,
            featured: row.featured != 0,
            installs: row.installs,
            rating_average: row.rating_average,
            rating_count: row.rating_count,
            created_at: row.created_at,
            updated_at: row.updated_at,
            withdrawn: row.withdrawn_at.is_some(),
        },
    }
}

fn version_record(row: VersionRow) -> VersionRecord {
    VersionRecord {
        mod_id: snowflake(row.mod_id),
        manifest: row.manifest,
        storage_path: row.storage_path,
        summary: row.summary,
        sounds: row.sounds,
        version: ModVersion {
            id: snowflake(row.id),
            version: row.version,
            sha256: row.sha256,
            size: row.size,
            permissions: permissions_of(Some(&row.permissions)),
            release_notes: row.release_notes,
            status: status_of(&row.status),
            review_reason: row.review_reason,
            reviewed_at: row.reviewed_at,
            created_at: row.created_at,
        },
    }
}

pub async fn get(pool: &SqlitePool, mod_id: Snowflake) -> sqlx::Result<Option<ModRecord>> {
    Ok(
        sqlx::query_as::<_, SummaryRow>(&format!("{SUMMARY_SELECT} WHERE m.id = ?"))
            .bind(id(mod_id))
            .fetch_optional(pool)
            .await?
            .map(record),
    )
}

pub async fn by_manifest(pool: &SqlitePool, manifest_id: &str) -> sqlx::Result<Option<ModRecord>> {
    Ok(
        sqlx::query_as::<_, SummaryRow>(&format!("{SUMMARY_SELECT} WHERE m.manifest_id = ?"))
            .bind(manifest_id)
            .fetch_optional(pool)
            .await?
            .map(record),
    )
}

pub async fn catalog(
    pool: &SqlitePool,
    filter: &CatalogFilter,
) -> sqlx::Result<(Vec<ModSummary>, u32)> {
    let order = match filter.sort {
        CatalogSort::Popular => "m.installs DESC, m.rating_count DESC, m.id DESC",
        CatalogSort::Recent => "m.updated_at DESC, m.id DESC",
        CatalogSort::Rating => "m.rating_average DESC, m.rating_count DESC, m.id DESC",
    };
    let conditions = format!(
        "{PUBLIC}
         AND (?1 IS NULL OR m.class = ?1)
         AND (?2 = 0 OR m.verified = 1)
         AND (?3 = 1 OR m.class <> 'plugin')
         AND (?4 IS NULL OR lower(m.name) LIKE ?4 ESCAPE '\\' OR lower(m.summary) LIKE ?4 ESCAPE '\\'
              OR lower(u.username) LIKE ?4 ESCAPE '\\')"
    );
    let class = filter.class.map(ModClass::as_str);
    let pattern = filter.search.as_deref().map(like);
    let rows = sqlx::query_as::<_, SummaryRow>(&format!(
        "{SUMMARY_SELECT} WHERE {conditions} ORDER BY {order} LIMIT ?5 OFFSET ?6"
    ))
    .bind(class)
    .bind(i64::from(filter.verified_only))
    .bind(i64::from(filter.allow_plugins))
    .bind(pattern.as_deref())
    .bind(i64::from(filter.limit))
    .bind(i64::from(filter.offset))
    .fetch_all(pool)
    .await?;
    let total = sqlx::query_scalar::<_, i64>(&format!(
        "SELECT COUNT(*) FROM marketplace_mods m JOIN users u ON u.id = m.author_id WHERE {conditions}"
    ))
    .bind(class)
    .bind(i64::from(filter.verified_only))
    .bind(i64::from(filter.allow_plugins))
    .bind(pattern.as_deref())
    .fetch_one(pool)
    .await?;
    Ok((
        rows.into_iter().map(|row| record(row).summary).collect(),
        u32::try_from(total).unwrap_or(u32::MAX),
    ))
}

pub async fn featured(
    pool: &SqlitePool,
    allow_plugins: bool,
    limit: u32,
) -> sqlx::Result<Vec<ModSummary>> {
    let rows = sqlx::query_as::<_, SummaryRow>(&format!(
        "{SUMMARY_SELECT} WHERE {PUBLIC} AND m.featured = 1 AND (?1 = 1 OR m.class <> 'plugin')
         ORDER BY m.updated_at DESC, m.id DESC LIMIT ?2"
    ))
    .bind(i64::from(allow_plugins))
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(|row| record(row).summary).collect())
}

pub async fn versions(pool: &SqlitePool, mod_id: Snowflake) -> sqlx::Result<Vec<VersionRecord>> {
    Ok(sqlx::query_as::<_, VersionRow>(&format!(
        "{VERSION_SELECT} WHERE mod_id = ? ORDER BY created_at DESC, id DESC"
    ))
    .bind(id(mod_id))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(version_record)
    .collect())
}

pub async fn version(
    pool: &SqlitePool,
    version_id: Snowflake,
) -> sqlx::Result<Option<VersionRecord>> {
    Ok(
        sqlx::query_as::<_, VersionRow>(&format!("{VERSION_SELECT} WHERE id = ?"))
            .bind(id(version_id))
            .fetch_optional(pool)
            .await?
            .map(version_record),
    )
}

async fn day_count(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    author: UserId,
    day_start: i64,
) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM marketplace_mod_versions v
         JOIN marketplace_mods m ON m.id = v.mod_id
         WHERE m.author_id = ? AND v.created_at >= ?",
    )
    .bind(id(author))
    .bind(day_start)
    .fetch_one(&mut **tx)
    .await
}

async fn insert_version(
    tx: &mut sqlx::Transaction<'static, sqlx::Sqlite>,
    mod_id: Snowflake,
    version: &NewVersion<'_>,
) -> sqlx::Result<()> {
    sqlx::query(
        "INSERT INTO marketplace_mod_versions
             (id, mod_id, version, manifest, permissions, sha256, size, storage_path,
              release_notes, summary, sounds, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(id(version.id))
    .bind(id(mod_id))
    .bind(version.version)
    .bind(version.manifest)
    .bind(serde_json::to_string(version.permissions).unwrap_or_else(|_| "[]".into()))
    .bind(version.sha256)
    .bind(version.size)
    .bind(version.storage_path)
    .bind(version.release_notes)
    .bind(version.summary)
    .bind(version.sounds)
    .bind(if version.approved {
        ModStatus::Approved.as_str()
    } else {
        ModStatus::PendingReview.as_str()
    })
    .bind(version.created_at)
    .execute(&mut **tx)
    .await?;
    Ok(())
}

pub async fn publish(
    pool: &SqlitePool,
    created: &NewMod<'_>,
    version: &NewVersion<'_>,
    quotas: Quotas,
) -> sqlx::Result<Publication> {
    let mut tx = begin_immediate(pool).await?;
    let owned =
        sqlx::query_scalar::<_, i64>("SELECT COUNT(*) FROM marketplace_mods WHERE author_id = ?")
            .bind(id(created.author_id))
            .fetch_one(&mut *tx)
            .await?;
    if owned >= i64::from(quotas.mods_per_user) {
        tx.rollback().await?;
        return Ok(Publication::ModQuota);
    }
    if day_count(&mut tx, created.author_id, quotas.day_start).await?
        >= i64::from(quotas.publish_per_day)
    {
        tx.rollback().await?;
        return Ok(Publication::DayQuota);
    }
    let taken = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM marketplace_mods WHERE manifest_id = ?1 OR slug = ?1",
    )
    .bind(created.manifest_id)
    .fetch_one(&mut *tx)
    .await?;
    if taken > 0 {
        tx.rollback().await?;
        return Ok(Publication::Taken);
    }
    let status = if version.approved {
        ModStatus::Approved
    } else {
        ModStatus::PendingReview
    };
    sqlx::query(
        "INSERT INTO marketplace_mods
             (id, slug, manifest_id, author_id, name, summary, description, class,
              latest_version_id, latest_version, status, created_at, updated_at)
         VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?11)",
    )
    .bind(id(created.id))
    .bind(created.manifest_id)
    .bind(id(created.author_id))
    .bind(created.name)
    .bind(created.summary)
    .bind(created.description)
    .bind(created.class.as_str())
    .bind(version.approved.then(|| id(version.id)))
    .bind(version.approved.then_some(version.version))
    .bind(status.as_str())
    .bind(version.created_at)
    .execute(&mut *tx)
    .await?;
    insert_version(&mut tx, created.id, version).await?;
    tx.commit().await?;
    Ok(Publication::Created)
}

pub async fn add_version(
    pool: &SqlitePool,
    mod_id: Snowflake,
    author: UserId,
    class: ModClass,
    version: &NewVersion<'_>,
    quotas: Quotas,
) -> sqlx::Result<Publication> {
    let mut tx = begin_immediate(pool).await?;
    let current = sqlx::query_as::<_, (String, String, Option<i64>)>(
        "SELECT status, class, withdrawn_at FROM marketplace_mods WHERE id = ? AND author_id = ?",
    )
    .bind(id(mod_id))
    .bind(id(author))
    .fetch_optional(&mut *tx)
    .await?;
    let Some((status, stored_class, withdrawn_at)) = current else {
        tx.rollback().await?;
        return Ok(Publication::NotFound);
    };
    let refusal = if status == ModStatus::Revoked.as_str() {
        Some(Publication::Revoked)
    } else if withdrawn_at.is_some() {
        Some(Publication::Withdrawn)
    } else if stored_class != class.as_str() {
        Some(Publication::ClassChanged)
    } else {
        None
    };
    if let Some(refusal) = refusal {
        tx.rollback().await?;
        return Ok(refusal);
    }
    let known: Vec<String> = sqlx::query_scalar::<_, String>(
        "SELECT version FROM marketplace_mod_versions WHERE mod_id = ?",
    )
    .bind(id(mod_id))
    .fetch_all(&mut *tx)
    .await?;
    if known.len() as i64 >= VERSIONS_PER_MOD_MAX {
        tx.rollback().await?;
        return Ok(Publication::TooManyVersions);
    }
    if known
        .iter()
        .any(|existing| !rcord_proto::marketplace::version_newer(version.version, existing))
    {
        tx.rollback().await?;
        return Ok(Publication::NotNewer);
    }
    if day_count(&mut tx, author, quotas.day_start).await? >= i64::from(quotas.publish_per_day) {
        tx.rollback().await?;
        return Ok(Publication::DayQuota);
    }
    insert_version(&mut tx, mod_id, version).await?;
    if version.approved {
        sqlx::query(
            "UPDATE marketplace_mods
             SET latest_version_id = ?, latest_version = ?, status = 'approved', verified = 0,
                 name = ?, summary = COALESCE(NULLIF(?, ''), summary), description = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(id(version.id))
        .bind(version.version)
        .bind(version.name)
        .bind(version.summary)
        .bind(version.description)
        .bind(version.created_at)
        .bind(id(mod_id))
        .execute(&mut *tx)
        .await?;
    } else {
        sqlx::query(
            "UPDATE marketplace_mods
             SET status = CASE WHEN latest_version_id IS NULL THEN 'pending_review' ELSE status END,
                 updated_at = CASE WHEN latest_version_id IS NULL THEN ? ELSE updated_at END
             WHERE id = ?",
        )
        .bind(version.created_at)
        .bind(id(mod_id))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Publication::Created)
}

pub async fn approve(
    pool: &SqlitePool,
    version_id: Snowflake,
    reviewer: UserId,
    reason: &str,
    now: i64,
) -> sqlx::Result<Decision> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, (i64, String, String, String, String, String)>(
        "SELECT v.mod_id, v.status, v.version, v.manifest, v.summary, m.status
         FROM marketplace_mod_versions v JOIN marketplace_mods m ON m.id = v.mod_id
         WHERE v.id = ? AND m.withdrawn_at IS NULL",
    )
    .bind(id(version_id))
    .fetch_optional(&mut *tx)
    .await?;
    let Some((mod_id, status, version, manifest, summary, mod_status)) = row else {
        tx.rollback().await?;
        return Ok(Decision::Missing);
    };
    if mod_status == ModStatus::Revoked.as_str() {
        tx.rollback().await?;
        return Ok(Decision::Revoked);
    }
    if status != ModStatus::PendingReview.as_str() {
        tx.rollback().await?;
        return Ok(Decision::NotPending);
    }
    sqlx::query(
        "UPDATE marketplace_mod_versions
         SET status = 'approved', reviewer_id = ?, review_reason = NULLIF(?, ''), reviewed_at = ?
         WHERE id = ?",
    )
    .bind(id(reviewer))
    .bind(reason)
    .bind(now)
    .bind(id(version_id))
    .execute(&mut *tx)
    .await?;
    let latest = sqlx::query_scalar::<_, Option<String>>(
        "SELECT latest_version FROM marketplace_mods WHERE id = ?",
    )
    .bind(mod_id)
    .fetch_one(&mut *tx)
    .await?;
    let newest = latest
        .as_deref()
        .is_none_or(|current| rcord_proto::marketplace::version_newer(&version, current));
    let manifest: serde_json::Value = serde_json::from_str(&manifest).unwrap_or_default();
    let text = |key: &str| manifest[key].as_str().map(str::to_string);
    if newest {
        sqlx::query(
            "UPDATE marketplace_mods
             SET latest_version_id = ?, latest_version = ?, status = 'approved', verified = 1,
                 name = COALESCE(?, name), description = COALESCE(?, description),
                 summary = COALESCE(NULLIF(?, ''), summary), updated_at = ?
             WHERE id = ?",
        )
        .bind(id(version_id))
        .bind(&version)
        .bind(text("name"))
        .bind(text("description"))
        .bind(&summary)
        .bind(now)
        .bind(mod_id)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Decision::Done(snowflake(mod_id)))
}

pub async fn reject(
    pool: &SqlitePool,
    version_id: Snowflake,
    reviewer: UserId,
    reason: &str,
    now: i64,
) -> sqlx::Result<Decision> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, (i64, String, String)>(
        "SELECT v.mod_id, v.status, m.status FROM marketplace_mod_versions v
         JOIN marketplace_mods m ON m.id = v.mod_id WHERE v.id = ? AND m.withdrawn_at IS NULL",
    )
    .bind(id(version_id))
    .fetch_optional(&mut *tx)
    .await?;
    let Some((mod_id, status, mod_status)) = row else {
        tx.rollback().await?;
        return Ok(Decision::Missing);
    };
    if mod_status == ModStatus::Revoked.as_str() {
        tx.rollback().await?;
        return Ok(Decision::Revoked);
    }
    if status != ModStatus::PendingReview.as_str() {
        tx.rollback().await?;
        return Ok(Decision::NotPending);
    }
    sqlx::query(
        "UPDATE marketplace_mod_versions
         SET status = 'rejected', reviewer_id = ?, review_reason = ?, reviewed_at = ?
         WHERE id = ?",
    )
    .bind(id(reviewer))
    .bind(reason)
    .bind(now)
    .bind(id(version_id))
    .execute(&mut *tx)
    .await?;
    sqlx::query(
        "UPDATE marketplace_mods SET status = 'rejected', updated_at = ?
         WHERE id = ? AND latest_version_id IS NULL",
    )
    .bind(now)
    .bind(mod_id)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Decision::Done(snowflake(mod_id)))
}

pub async fn revoke(
    pool: &SqlitePool,
    mod_id: Snowflake,
    reviewer: UserId,
    reason: &str,
    now: i64,
) -> sqlx::Result<Option<Revocation>> {
    let mut tx = begin_immediate(pool).await?;
    let row = sqlx::query_as::<_, (String, String, String, String, i64, Option<i64>)>(
        "SELECT manifest_id, class, name, status, author_id, latest_version_id
         FROM marketplace_mods WHERE id = ?",
    )
    .bind(id(mod_id))
    .fetch_optional(&mut *tx)
    .await?;
    let Some((manifest_id, class, name, status, author_id, latest)) = row else {
        tx.rollback().await?;
        return Ok(None);
    };
    let fresh = status != ModStatus::Revoked.as_str();
    if fresh {
        let last = sqlx::query_scalar::<_, Option<i64>>(
            "SELECT MAX(COALESCE(revoked_at, updated_at)) FROM marketplace_mods
             WHERE status = 'revoked'",
        )
        .fetch_one(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE marketplace_mods
             SET status = 'revoked', featured = 0, revoked_reason = ?, revoked_at = ?, updated_at = ?
             WHERE id = ?",
        )
        .bind(reason)
        .bind(last.map_or(now, |last| now.max(last.saturating_add(1))))
        .bind(now)
        .bind(id(mod_id))
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE marketplace_mod_versions
             SET status = 'revoked', reviewer_id = COALESCE(reviewer_id, ?), reviewed_at = COALESCE(reviewed_at, ?)
             WHERE mod_id = ?",
        )
        .bind(id(reviewer))
        .bind(now)
        .bind(id(mod_id))
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE marketplace_mod_reports SET status = 'resolved', resolver_id = ?, resolved_at = ?
             WHERE mod_id = ? AND status = 'open'",
        )
        .bind(id(reviewer))
        .bind(now)
        .bind(id(mod_id))
        .execute(&mut *tx)
        .await?;
    }
    let (stored_reason, revoked_at) = sqlx::query_as::<_, (Option<String>, Option<i64>)>(
        "SELECT revoked_reason, revoked_at FROM marketplace_mods WHERE id = ?",
    )
    .bind(id(mod_id))
    .fetch_one(&mut *tx)
    .await?;
    let sha256 = sqlx::query_scalar::<_, String>(
        "SELECT sha256 FROM marketplace_mod_versions WHERE mod_id = ? ORDER BY created_at",
    )
    .bind(id(mod_id))
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Some(Revocation {
        id: mod_id,
        fresh,
        public: latest.is_some(),
        manifest_id,
        class: ModClass::parse(&class).unwrap_or(ModClass::Theme),
        name,
        reason: stored_reason.unwrap_or_default(),
        revoked_at: revoked_at.unwrap_or(now),
        sha256,
        author_id: snowflake(author_id),
    }))
}

pub async fn set_featured(
    pool: &SqlitePool,
    mod_id: Snowflake,
    featured: bool,
) -> sqlx::Result<bool> {
    Ok(sqlx::query(&format!(
        "UPDATE marketplace_mods AS m SET featured = ? WHERE m.id = ? AND {PUBLIC}"
    ))
    .bind(i64::from(featured))
    .bind(id(mod_id))
    .execute(pool)
    .await?
    .rows_affected()
        > 0)
}

pub async fn delete_by_author(
    pool: &SqlitePool,
    mod_id: Snowflake,
    author: UserId,
    now: i64,
) -> sqlx::Result<Option<Vec<String>>> {
    let mut tx = begin_immediate(pool).await?;
    let owned = sqlx::query_scalar::<_, Option<i64>>(
        "SELECT latest_version_id FROM marketplace_mods
         WHERE id = ? AND author_id = ? AND withdrawn_at IS NULL AND status <> 'revoked'",
    )
    .bind(id(mod_id))
    .bind(id(author))
    .fetch_optional(&mut *tx)
    .await?;
    let Some(latest) = owned else {
        tx.rollback().await?;
        return Ok(None);
    };
    let paths = if latest.is_some() {
        sqlx::query(
            "UPDATE marketplace_mods
             SET withdrawn_at = ?, featured = 0, rating_average = 0, rating_count = 0, updated_at = ?
             WHERE id = ?",
        )
        .bind(now)
        .bind(now)
        .bind(id(mod_id))
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM marketplace_mod_ratings WHERE mod_id = ?")
            .bind(id(mod_id))
            .execute(&mut *tx)
            .await?;
        sqlx::query_scalar::<_, String>(
            "SELECT storage_path FROM marketplace_mod_versions WHERE mod_id = ?",
        )
        .bind(id(mod_id))
        .fetch_all(&mut *tx)
        .await?
    } else {
        let paths = sqlx::query_scalar::<_, String>(
            "DELETE FROM marketplace_mod_versions WHERE mod_id = ? RETURNING storage_path",
        )
        .bind(id(mod_id))
        .fetch_all(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM marketplace_mods WHERE id = ?")
            .bind(id(mod_id))
            .execute(&mut *tx)
            .await?;
        paths
    };
    tx.commit().await?;
    Ok(Some(paths))
}

pub async fn erase(
    connection: &mut SqliteConnection,
    user_id: UserId,
    now: i64,
) -> sqlx::Result<Vec<String>> {
    let author = id(user_id);
    let mut paths = sqlx::query_scalar::<_, String>(
        "DELETE FROM marketplace_mod_versions
         WHERE mod_id IN (SELECT id FROM marketplace_mods
                          WHERE author_id = ? AND status <> 'revoked' AND latest_version_id IS NULL)
         RETURNING storage_path",
    )
    .bind(author)
    .fetch_all(&mut *connection)
    .await?;
    paths.extend(
        sqlx::query_scalar::<_, String>(
            "SELECT storage_path FROM marketplace_mod_versions
             WHERE mod_id IN (SELECT id FROM marketplace_mods
                              WHERE author_id = ? AND (status = 'revoked' OR latest_version_id IS NOT NULL))",
        )
        .bind(author)
        .fetch_all(&mut *connection)
        .await?,
    );
    sqlx::query(
        "UPDATE marketplace_mods
         SET withdrawn_at = COALESCE(withdrawn_at, ?), featured = 0, rating_average = 0, rating_count = 0
         WHERE author_id = ? AND status <> 'revoked' AND latest_version_id IS NOT NULL",
    )
    .bind(now)
    .bind(author)
    .execute(&mut *connection)
    .await?;
    for statement in [
        "DELETE FROM marketplace_mod_ratings
         WHERE mod_id IN (SELECT id FROM marketplace_mods
                          WHERE author_id = ?1 AND status <> 'revoked' AND withdrawn_at IS NOT NULL)",
        "DELETE FROM marketplace_mods
         WHERE author_id = ?1 AND status <> 'revoked' AND latest_version_id IS NULL",
        "UPDATE marketplace_mods SET summary = '', description = '' WHERE author_id = ?1",
        "DELETE FROM marketplace_mod_reports WHERE reporter_id = ?1",
        "UPDATE marketplace_mod_reports SET resolver_id = NULL WHERE resolver_id = ?1",
        "UPDATE marketplace_mod_versions SET reviewer_id = NULL WHERE reviewer_id = ?1",
    ] {
        sqlx::query(statement)
            .bind(author)
            .execute(&mut *connection)
            .await?;
    }
    let installed: Vec<i64> = sqlx::query_scalar::<_, i64>(
        "DELETE FROM marketplace_mod_installs WHERE user_id = ? RETURNING mod_id",
    )
    .bind(author)
    .fetch_all(&mut *connection)
    .await?;
    for mod_id in installed {
        sqlx::query("UPDATE marketplace_mods SET installs = MAX(installs - 1, 0) WHERE id = ?")
            .bind(mod_id)
            .execute(&mut *connection)
            .await?;
    }
    let rated: Vec<i64> = sqlx::query_scalar::<_, i64>(
        "DELETE FROM marketplace_mod_ratings WHERE user_id = ? RETURNING mod_id",
    )
    .bind(author)
    .fetch_all(&mut *connection)
    .await?;
    for mod_id in rated {
        refresh_rating(&mut *connection, mod_id).await?;
    }
    Ok(paths)
}

pub async fn servable_storage_paths(pool: &SqlitePool) -> sqlx::Result<Vec<String>> {
    sqlx::query_scalar::<_, String>(
        "SELECT v.storage_path FROM marketplace_mod_versions v
         JOIN marketplace_mods m ON m.id = v.mod_id
         WHERE m.status <> 'revoked' AND m.withdrawn_at IS NULL",
    )
    .fetch_all(pool)
    .await
}

async fn refresh_rating(connection: &mut SqliteConnection, mod_id: i64) -> sqlx::Result<()> {
    sqlx::query(
        "UPDATE marketplace_mods
         SET rating_count = (SELECT COUNT(*) FROM marketplace_mod_ratings r WHERE r.mod_id = ?1),
             rating_average = COALESCE((SELECT ROUND(AVG(stars), 2) FROM marketplace_mod_ratings r WHERE r.mod_id = ?1), 0)
         WHERE id = ?1",
    )
    .bind(mod_id)
    .execute(&mut *connection)
    .await?;
    Ok(())
}

pub async fn rate(
    pool: &SqlitePool,
    mod_id: Snowflake,
    user: UserId,
    stars: u8,
    review: &str,
    now: i64,
) -> sqlx::Result<()> {
    let mut tx = begin_immediate(pool).await?;
    sqlx::query(
        "INSERT INTO marketplace_mod_ratings (mod_id, user_id, stars, review, created_at, updated_at)
         VALUES (?, ?, ?, ?, ?, ?)
         ON CONFLICT (mod_id, user_id) DO UPDATE SET stars = excluded.stars, review = excluded.review,
             updated_at = excluded.updated_at",
    )
    .bind(id(mod_id))
    .bind(id(user))
    .bind(i64::from(stars))
    .bind(review)
    .bind(now)
    .bind(now)
    .execute(&mut *tx)
    .await?;
    refresh_rating(&mut tx, id(mod_id)).await?;
    tx.commit().await?;
    Ok(())
}

pub async fn unrate(pool: &SqlitePool, mod_id: Snowflake, user: UserId) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let removed =
        sqlx::query("DELETE FROM marketplace_mod_ratings WHERE mod_id = ? AND user_id = ?")
            .bind(id(mod_id))
            .bind(id(user))
            .execute(&mut *tx)
            .await?
            .rows_affected()
            > 0;
    refresh_rating(&mut tx, id(mod_id)).await?;
    tx.commit().await?;
    Ok(removed)
}

type RatingRow = (i64, String, Option<String>, i64, String, i64, i64);

fn rating(row: RatingRow) -> ModRating {
    let (user_id, username, display_name, stars, review, created_at, updated_at) = row;
    ModRating {
        user: ModAuthor {
            id: snowflake(user_id),
            username,
            display_name,
        },
        stars: u8::try_from(stars).unwrap_or(1),
        review,
        created_at,
        updated_at,
    }
}

pub async fn ratings(
    pool: &SqlitePool,
    mod_id: Snowflake,
    offset: u32,
    limit: u32,
) -> sqlx::Result<Vec<ModRating>> {
    Ok(sqlx::query_as::<_, RatingRow>(
        "SELECT r.user_id, u.username, u.display_name, r.stars, r.review, r.created_at, r.updated_at
         FROM marketplace_mod_ratings r JOIN users u ON u.id = r.user_id
         WHERE r.mod_id = ? ORDER BY r.updated_at DESC, r.user_id DESC LIMIT ? OFFSET ?",
    )
    .bind(id(mod_id))
    .bind(i64::from(limit))
    .bind(i64::from(offset))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(rating)
    .collect())
}

pub async fn my_rating(
    pool: &SqlitePool,
    mod_id: Snowflake,
    user: UserId,
) -> sqlx::Result<Option<ModRating>> {
    Ok(sqlx::query_as::<_, RatingRow>(
        "SELECT r.user_id, u.username, u.display_name, r.stars, r.review, r.created_at, r.updated_at
         FROM marketplace_mod_ratings r JOIN users u ON u.id = r.user_id
         WHERE r.mod_id = ? AND r.user_id = ?",
    )
    .bind(id(mod_id))
    .bind(id(user))
    .fetch_optional(pool)
    .await?
    .map(rating))
}

pub async fn report(
    pool: &SqlitePool,
    report_id: Snowflake,
    mod_id: Snowflake,
    reporter: UserId,
    reason: &str,
    now: i64,
) -> sqlx::Result<bool> {
    let inserted = sqlx::query(
        "INSERT INTO marketplace_mod_reports (id, mod_id, reporter_id, reason, status, created_at)
         VALUES (?, ?, ?, ?, 'open', ?)
         ON CONFLICT (mod_id, reporter_id) DO UPDATE SET reason = excluded.reason, status = 'open',
             created_at = excluded.created_at, resolver_id = NULL, resolved_at = NULL
         WHERE marketplace_mod_reports.status <> 'open'",
    )
    .bind(id(report_id))
    .bind(id(mod_id))
    .bind(id(reporter))
    .bind(reason)
    .bind(now)
    .execute(pool)
    .await?;
    Ok(inserted.rows_affected() > 0)
}

pub async fn reported_by(pool: &SqlitePool, mod_id: Snowflake, user: UserId) -> sqlx::Result<bool> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM marketplace_mod_reports WHERE mod_id = ? AND reporter_id = ? AND status = 'open'",
    )
    .bind(id(mod_id))
    .bind(id(user))
    .fetch_one(pool)
    .await?
        > 0)
}

pub async fn open_reports(pool: &SqlitePool, mod_id: Snowflake) -> sqlx::Result<i64> {
    sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM marketplace_mod_reports WHERE mod_id = ? AND status = 'open'",
    )
    .bind(id(mod_id))
    .fetch_one(pool)
    .await
}

type ReportRow = (
    i64,
    i64,
    i64,
    String,
    Option<String>,
    String,
    String,
    i64,
    Option<i64>,
);

pub async fn reports(
    pool: &SqlitePool,
    status: Option<ReportStatus>,
) -> sqlx::Result<Vec<ReportRecord>> {
    Ok(sqlx::query_as::<_, ReportRow>(
        "SELECT r.id, r.mod_id, r.reporter_id, u.username, u.display_name, r.reason, r.status,
                r.created_at, r.resolved_at
         FROM marketplace_mod_reports r JOIN users u ON u.id = r.reporter_id
         WHERE (?1 IS NULL OR r.status = ?1)
         ORDER BY r.created_at DESC, r.id DESC LIMIT 200",
    )
    .bind(status.map(ReportStatus::as_str))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(
        |(
            report_id,
            mod_id,
            reporter_id,
            username,
            display_name,
            reason,
            status,
            created_at,
            resolved_at,
        )| ReportRecord {
            id: snowflake(report_id),
            mod_id: snowflake(mod_id),
            reporter: ModAuthor {
                id: snowflake(reporter_id),
                username,
                display_name,
            },
            reason,
            status: ReportStatus::parse(&status).unwrap_or(ReportStatus::Open),
            created_at,
            resolved_at,
        },
    )
    .collect())
}

pub async fn resolve_report(
    pool: &SqlitePool,
    report_id: Snowflake,
    status: ReportStatus,
    resolver: UserId,
    now: i64,
) -> sqlx::Result<Option<Snowflake>> {
    Ok(sqlx::query_scalar::<_, i64>(
        "UPDATE marketplace_mod_reports SET status = ?, resolver_id = ?, resolved_at = ?
         WHERE id = ? AND status = 'open' RETURNING mod_id",
    )
    .bind(status.as_str())
    .bind(id(resolver))
    .bind(now)
    .bind(id(report_id))
    .fetch_optional(pool)
    .await?
    .map(snowflake))
}

pub async fn record_install(
    pool: &SqlitePool,
    mod_id: Snowflake,
    user: UserId,
    version_id: Snowflake,
    now: i64,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let fresh = sqlx::query(
        "INSERT INTO marketplace_mod_installs (mod_id, user_id, version_id, installed_at)
         VALUES (?, ?, ?, ?)
         ON CONFLICT (mod_id, user_id) DO NOTHING",
    )
    .bind(id(mod_id))
    .bind(id(user))
    .bind(id(version_id))
    .bind(now)
    .execute(&mut *tx)
    .await?
    .rows_affected()
        > 0;
    if fresh {
        sqlx::query("UPDATE marketplace_mods SET installs = installs + 1 WHERE id = ?")
            .bind(id(mod_id))
            .execute(&mut *tx)
            .await?;
    } else {
        sqlx::query(
            "UPDATE marketplace_mod_installs SET version_id = ?, installed_at = ? WHERE mod_id = ? AND user_id = ?",
        )
        .bind(id(version_id))
        .bind(now)
        .bind(id(mod_id))
        .bind(id(user))
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    Ok(fresh)
}

pub async fn forget_install(
    pool: &SqlitePool,
    mod_id: Snowflake,
    user: UserId,
) -> sqlx::Result<bool> {
    let mut tx = begin_immediate(pool).await?;
    let removed =
        sqlx::query("DELETE FROM marketplace_mod_installs WHERE mod_id = ? AND user_id = ?")
            .bind(id(mod_id))
            .bind(id(user))
            .execute(&mut *tx)
            .await?
            .rows_affected()
            > 0;
    if removed {
        sqlx::query("UPDATE marketplace_mods SET installs = MAX(installs - 1, 0) WHERE id = ?")
            .bind(id(mod_id))
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(removed)
}

pub async fn installed(pool: &SqlitePool, mod_id: Snowflake, user: UserId) -> sqlx::Result<bool> {
    Ok(sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM marketplace_mod_installs WHERE mod_id = ? AND user_id = ?",
    )
    .bind(id(mod_id))
    .bind(id(user))
    .fetch_one(pool)
    .await?
        > 0)
}

pub async fn installed_by(
    pool: &SqlitePool,
    user: UserId,
    allow_plugins: bool,
) -> sqlx::Result<Vec<ModSummary>> {
    Ok(sqlx::query_as::<_, SummaryRow>(&format!(
        "{SUMMARY_SELECT} JOIN marketplace_mod_installs i ON i.mod_id = m.id AND i.user_id = ?1
         WHERE {PUBLIC} AND (?2 = 1 OR m.class <> 'plugin')
         ORDER BY i.installed_at DESC LIMIT 64"
    ))
    .bind(id(user))
    .bind(i64::from(allow_plugins))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|row| record(row).summary)
    .collect())
}

pub async fn by_ids(pool: &SqlitePool, ids: &[Snowflake]) -> sqlx::Result<Vec<ModRecord>> {
    let list = serde_json::to_string(&ids.iter().map(|value| id(*value)).collect::<Vec<i64>>())
        .unwrap_or_else(|_| "[]".into());
    Ok(sqlx::query_as::<_, SummaryRow>(&format!(
        "{SUMMARY_SELECT} WHERE m.id IN (SELECT value FROM json_each(?))"
    ))
    .bind(list)
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(record)
    .collect())
}

type RevokedRow = (
    i64,
    String,
    String,
    String,
    Option<String>,
    Option<i64>,
    i64,
    i64,
    Option<i64>,
    String,
);

const REVOKED_SELECT: &str = "SELECT m.id, m.manifest_id, m.class, m.name, m.revoked_reason,
        m.revoked_at, m.updated_at, m.author_id, m.latest_version_id,
        (SELECT json_group_array(v.sha256) FROM marketplace_mod_versions v WHERE v.mod_id = m.id)
     FROM marketplace_mods m
     WHERE m.status = 'revoked' AND (m.latest_version_id IS NOT NULL OR m.author_id = ?1)";

fn revocation_of(row: RevokedRow) -> Revocation {
    let (
        mod_id,
        manifest_id,
        class,
        name,
        reason,
        revoked_at,
        updated_at,
        author_id,
        latest,
        hashes,
    ) = row;
    Revocation {
        id: snowflake(mod_id),
        fresh: false,
        public: latest.is_some(),
        manifest_id,
        class: ModClass::parse(&class).unwrap_or(ModClass::Theme),
        name,
        reason: reason.unwrap_or_default(),
        revoked_at: revoked_at.unwrap_or(updated_at),
        sha256: serde_json::from_str(&hashes).unwrap_or_default(),
        author_id: snowflake(author_id),
    }
}

pub async fn revoked_list(
    pool: &SqlitePool,
    viewer: UserId,
    limit: u32,
) -> sqlx::Result<Vec<Revocation>> {
    let rows = sqlx::query_as::<_, RevokedRow>(&format!(
        "{REVOKED_SELECT} ORDER BY COALESCE(m.revoked_at, m.updated_at) DESC, m.id DESC LIMIT ?2"
    ))
    .bind(id(viewer))
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(revocation_of).collect())
}

pub async fn holds_revocation(
    pool: &SqlitePool,
    viewer: UserId,
    cursor: RevocationCursor,
) -> sqlx::Result<bool> {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS (SELECT 1 FROM marketplace_mods m
         WHERE m.id = ?2 AND m.status = 'revoked' AND COALESCE(m.revoked_at, m.updated_at) = ?3
           AND (m.latest_version_id IS NOT NULL OR m.author_id = ?1))",
    )
    .bind(id(viewer))
    .bind(id(cursor.id))
    .bind(cursor.at)
    .fetch_one(pool)
    .await
}

pub async fn revocations_after(
    pool: &SqlitePool,
    viewer: UserId,
    after: Option<RevocationCursor>,
    limit: u32,
) -> sqlx::Result<Vec<Revocation>> {
    let (at, last) = after.map_or((i64::MIN, 0), |cursor| (cursor.at, id(cursor.id)));
    let rows = sqlx::query_as::<_, RevokedRow>(&format!(
        "{REVOKED_SELECT} AND m.id IN (
             SELECT r.id FROM marketplace_mods r
             WHERE r.status = 'revoked' AND (r.latest_version_id IS NOT NULL OR r.author_id = ?1)
               AND (COALESCE(r.revoked_at, r.updated_at), r.id) > (?2, ?3)
             ORDER BY COALESCE(r.revoked_at, r.updated_at), r.id LIMIT ?4)
         ORDER BY COALESCE(m.revoked_at, m.updated_at), m.id"
    ))
    .bind(id(viewer))
    .bind(at)
    .bind(last)
    .bind(i64::from(limit))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(revocation_of).collect())
}

pub async fn revocations_of(
    pool: &SqlitePool,
    viewer: UserId,
    ids: &[Snowflake],
) -> sqlx::Result<Vec<Revocation>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let wanted: Vec<i64> = ids.iter().map(|value| id(*value)).collect();
    let rows = sqlx::query_as::<_, RevokedRow>(&format!(
        "{REVOKED_SELECT} AND m.id IN (SELECT value FROM json_each(?2)) ORDER BY m.id"
    ))
    .bind(id(viewer))
    .bind(serde_json::to_string(&wanted).unwrap_or_else(|_| "[]".into()))
    .fetch_all(pool)
    .await?;
    Ok(rows.into_iter().map(revocation_of).collect())
}

pub async fn pending(pool: &SqlitePool) -> sqlx::Result<Vec<(ModRecord, VersionRecord)>> {
    let versions = sqlx::query_as::<_, VersionRow>(&format!(
        "{VERSION_SELECT} WHERE status = 'pending_review'
         AND mod_id NOT IN (SELECT id FROM marketplace_mods WHERE withdrawn_at IS NOT NULL)
         ORDER BY created_at ASC, id ASC LIMIT 100"
    ))
    .fetch_all(pool)
    .await?;
    let mut entries = Vec::with_capacity(versions.len());
    for row in versions {
        let version = version_record(row);
        if let Some(found) = get(pool, version.mod_id).await? {
            entries.push((found, version));
        }
    }
    Ok(entries)
}

pub async fn published(pool: &SqlitePool) -> sqlx::Result<Vec<ModRecord>> {
    Ok(sqlx::query_as::<_, SummaryRow>(&format!(
        "{SUMMARY_SELECT} WHERE m.status IN ('approved', 'revoked')
         ORDER BY m.status = 'revoked', m.updated_at DESC LIMIT 200"
    ))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(record)
    .collect())
}

pub async fn mine(pool: &SqlitePool, author: UserId) -> sqlx::Result<Vec<ModRecord>> {
    Ok(sqlx::query_as::<_, SummaryRow>(&format!(
        "{SUMMARY_SELECT} WHERE m.author_id = ? AND m.withdrawn_at IS NULL
         ORDER BY m.created_at DESC, m.id DESC"
    ))
    .bind(id(author))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(record)
    .collect())
}

pub async fn exported(pool: &SqlitePool, user: UserId) -> sqlx::Result<ExportedMarketplace> {
    let mods = sqlx::query_as::<_, (i64, String, String, String, String, i64)>(
        "SELECT id, manifest_id, name, class,
                CASE WHEN status = 'approved' AND withdrawn_at IS NOT NULL THEN 'withdrawn' ELSE status END,
                created_at
         FROM marketplace_mods WHERE author_id = ? ORDER BY created_at",
    )
    .bind(id(user))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(
        |(mod_id, manifest_id, name, class, status, created_at)| ExportedMod {
            id: snowflake(mod_id),
            manifest_id,
            name,
            class,
            status,
            created_at,
        },
    )
    .collect();
    let ratings = sqlx::query_as::<_, (i64, i64, String, i64)>(
        "SELECT mod_id, stars, review, updated_at FROM marketplace_mod_ratings WHERE user_id = ? ORDER BY updated_at",
    )
    .bind(id(user))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(mod_id, stars, review, updated_at)| ExportedModRating {
        mod_id: snowflake(mod_id),
        stars: u8::try_from(stars).unwrap_or(1),
        review,
        updated_at,
    })
    .collect();
    let reports = sqlx::query_as::<_, (i64, String, String, i64)>(
        "SELECT mod_id, reason, status, created_at FROM marketplace_mod_reports WHERE reporter_id = ? ORDER BY created_at",
    )
    .bind(id(user))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(mod_id, reason, status, created_at)| ExportedModReport {
        mod_id: snowflake(mod_id),
        reason,
        status,
        created_at,
    })
    .collect();
    let installs = sqlx::query_as::<_, (i64, i64, i64)>(
        "SELECT mod_id, version_id, installed_at FROM marketplace_mod_installs WHERE user_id = ? ORDER BY installed_at",
    )
    .bind(id(user))
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|(mod_id, version_id, installed_at)| ExportedModInstall {
        mod_id: snowflake(mod_id),
        version_id: snowflake(version_id),
        installed_at,
    })
    .collect();
    Ok(ExportedMarketplace {
        mods,
        ratings,
        reports,
        installs,
    })
}
