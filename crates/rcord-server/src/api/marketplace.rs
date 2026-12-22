use super::admin::InstanceAdmin;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::middleware::client_ip::ClientIp;
use crate::middleware::hardening::AuditDetail;
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE,
    X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use rcord_db::repos::marketplace::{
    self as repo, CatalogFilter, Decision, ModRecord, NewMod, NewVersion, Publication, Quotas,
    Revocation, VersionRecord,
};
use rcord_db::repos::security_log;
use rcord_proto::hardening::SecurityLogOutcome;
use rcord_proto::ids::{Snowflake, UserId};
use rcord_proto::marketplace::{
    clean_text, valid_sha256, AdminModReport, CatalogPage, CatalogQuery, DecisionRequest,
    FeatureRequest, InstallRequest, MarketplaceStatus, ModClass, ModDetail, ModFile, ModFileKind,
    ModRevokedEvent, ModSound, ModStatus, ModSummary, ModUpdate, MyMod, RatingRequest,
    ReportRequest, ReportStatus, ResolveReportRequest, ReviewEntry, ReviewSource, RevocationCursor,
    RevocationsPage, RevocationsQuery, RevokedMod, SourceFile, SyncReply, SyncRequest,
    ALLOW_JS_VAR, CATALOG_PAGE_MAX, DECISION_REASON_MAX_CHARS, ENABLED_VAR, FEATURED_MAX,
    MARKETPLACE_CLOSED_CODE, MODS_PER_USER_DEFAULT, MODS_PER_USER_VAR, MOD_ARCHIVE_REFUSED_CODE,
    MOD_CONFLICT_CODE, MOD_QUOTA_CODE, MOD_REVOKED, MOD_REVOKED_CODE, MOD_TEXT_CODE,
    PUBLISH_PER_DAY_DEFAULT, PUBLISH_PER_DAY_VAR, RATINGS_PAGE, RELEASE_NOTES_MAX_CHARS,
    REPORT_REASON_MAX_CHARS, REQUIRE_APPROVAL_VAR, REVIEW_MAX_CHARS, SHA256_HEADER,
    SOURCE_TEXT_MAX_BYTES, SUMMARY_MAX_CHARS, SYNC_MODS_MAX,
};
use rcord_proto::ProtoError;
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::Semaphore;

const VALIDATION_SLOTS: usize = 2;
const TEXT_FIELD_MAX_BYTES: usize = 8 * 1024;
const MULTIPART_MARGIN: usize = 64 * 1024;
const PUBLISH_LIMIT: u32 = 5;
const PUBLISH_WINDOW: Duration = Duration::from_secs(3600);
const READ_LIMIT: u32 = 240;
const READ_WINDOW: Duration = Duration::from_secs(60);
const DOWNLOAD_LIMIT: u32 = 60;
const DOWNLOAD_WINDOW: Duration = Duration::from_secs(600);
const FILE_LIMIT: u32 = 240;
const FILE_WINDOW: Duration = Duration::from_secs(600);
const RATING_LIMIT: u32 = 20;
const RATING_WINDOW: Duration = Duration::from_secs(600);
const REPORT_LIMIT: u32 = 10;
const REPORT_WINDOW: Duration = Duration::from_secs(3600);
const SYNC_LIMIT: u32 = 60;
const SYNC_WINDOW: Duration = Duration::from_secs(600);
const REVOCATIONS_LIMIT: u32 = 120;
const REVOCATIONS_WINDOW: Duration = Duration::from_secs(600);
const INSTALL_LIMIT: u32 = 60;
const INSTALL_WINDOW: Duration = Duration::from_secs(600);
const DELETE_LIMIT: u32 = 20;
const DELETE_WINDOW: Duration = Duration::from_secs(3600);
const REVOKED_LISTED: u32 = 500;
const MODS_PER_USER_CEILING: u32 = 500;
const PUBLISH_PER_DAY_CEILING: u32 = 200;
const DAY_SECS: i64 = 86_400;
const STORED_SUFFIX: &str = "_rcordmod";
const DOWNLOAD_EXTENSION: &str = ".rcordmod";
const PART_SUFFIX: &str = ".part";
const FILE_POLICY: &str = "default-src 'none'; sandbox";
const MANIFEST_PATH: &str = "manifest.json";
const TEXT_EXTENSIONS: [&str; 6] = ["css", "js", "mjs", "json", "txt", "md"];

#[derive(Debug)]
pub struct Marketplace {
    pub enabled: bool,
    pub allow_js: bool,
    pub require_approval: bool,
    pub mods_per_user: u32,
    pub publish_per_day: u32,
    validations: Semaphore,
}

impl Default for Marketplace {
    fn default() -> Self {
        Self {
            enabled: true,
            allow_js: true,
            require_approval: false,
            mods_per_user: MODS_PER_USER_DEFAULT,
            publish_per_day: PUBLISH_PER_DAY_DEFAULT,
            validations: Semaphore::new(VALIDATION_SLOTS),
        }
    }
}

fn present(raw: Option<String>) -> Option<String> {
    raw.map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

fn flag(name: &str, raw: Option<String>, default: bool) -> anyhow::Result<bool> {
    match present(raw) {
        None => Ok(default),
        Some(value) => crate::connections::parse_flag(name, &value),
    }
}

fn count(name: &str, raw: Option<String>, default: u32, ceiling: u32) -> anyhow::Result<u32> {
    let Some(value) = present(raw) else {
        return Ok(default);
    };
    let parsed = value
        .parse::<u32>()
        .map_err(|_| anyhow::anyhow!("{name} must be a whole number"))?;
    anyhow::ensure!(
        (1..=ceiling).contains(&parsed),
        "{name} must be between 1 and {ceiling}"
    );
    Ok(parsed)
}

impl Marketplace {
    pub fn parse(read: impl Fn(&str) -> Option<String>) -> anyhow::Result<Self> {
        Ok(Self {
            enabled: flag(ENABLED_VAR, read(ENABLED_VAR), true)?,
            allow_js: flag(ALLOW_JS_VAR, read(ALLOW_JS_VAR), true)?,
            require_approval: flag(REQUIRE_APPROVAL_VAR, read(REQUIRE_APPROVAL_VAR), false)?,
            mods_per_user: count(
                MODS_PER_USER_VAR,
                read(MODS_PER_USER_VAR),
                MODS_PER_USER_DEFAULT,
                MODS_PER_USER_CEILING,
            )?,
            publish_per_day: count(
                PUBLISH_PER_DAY_VAR,
                read(PUBLISH_PER_DAY_VAR),
                PUBLISH_PER_DAY_DEFAULT,
                PUBLISH_PER_DAY_CEILING,
            )?,
            validations: Semaphore::new(VALIDATION_SLOTS),
        })
    }

    pub fn from_env() -> anyhow::Result<Self> {
        Self::parse(|name| std::env::var(name).ok())
    }

    pub fn status(&self) -> MarketplaceStatus {
        MarketplaceStatus {
            enabled: self.enabled,
            allow_js_plugins: self.enabled && self.allow_js,
            require_approval: self.require_approval,
            mods_per_user: self.mods_per_user,
            publish_per_day: self.publish_per_day,
        }
    }

    fn approves(&self, class: ModClass) -> bool {
        class.declarative() && !self.require_approval
    }
}

pub fn routes() -> Router<AppState> {
    let archive_limit = DefaultBodyLimit::max(rcord_mods::ARCHIVE_MAX_BYTES + MULTIPART_MARGIN);
    Router::new()
        .route("/marketplace/status", get(status))
        .route(
            "/marketplace/mods",
            get(catalog).post(publish).layer(archive_limit),
        )
        .route("/marketplace/mine", get(mine))
        .route("/marketplace/sync", post(sync))
        .route("/marketplace/revocations", get(revocations))
        .route("/marketplace/mods/{mod_id}", get(detail).delete(withdraw))
        .route(
            "/marketplace/mods/{mod_id}/versions",
            post(publish_version).layer(archive_limit),
        )
        .route("/marketplace/mods/{mod_id}/download", get(download))
        .route("/marketplace/mods/{mod_id}/files", get(file))
        .route("/marketplace/mods/{mod_id}/ratings", get(ratings))
        .route(
            "/marketplace/mods/{mod_id}/rating",
            put(rate).delete(unrate),
        )
        .route("/marketplace/mods/{mod_id}/report", post(report))
        .route(
            "/marketplace/mods/{mod_id}/install",
            post(install).delete(uninstall),
        )
        .route("/admin/marketplace/queue", get(queue))
        .route("/admin/marketplace/mods", get(admin_mods))
        .route(
            "/admin/marketplace/versions/{version_id}/source",
            get(source),
        )
        .route(
            "/admin/marketplace/versions/{version_id}/approve",
            post(approve),
        )
        .route(
            "/admin/marketplace/versions/{version_id}/reject",
            post(reject),
        )
        .route("/admin/marketplace/mods/{mod_id}/revoke", post(revoke))
        .route("/admin/marketplace/mods/{mod_id}/featured", put(feature))
        .route("/admin/marketplace/reports", get(admin_reports))
        .route(
            "/admin/marketplace/reports/{report_id}/resolve",
            post(resolve),
        )
}

fn store_dir(state: &AppState) -> PathBuf {
    crate::maintenance::marketplace_dir(&state.config)
}

fn stored_name(mod_id: Snowflake, version_id: Snowflake) -> String {
    format!("{}-{}{STORED_SUFFIX}", mod_id.as_u64(), version_id.as_u64())
}

fn plain_stored(name: &str) -> bool {
    name.strip_suffix(STORED_SUFFIX).is_some_and(|stem| {
        !stem.is_empty()
            && stem
                .bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'-')
    })
}

pub async fn prepare(state: &AppState) -> anyhow::Result<()> {
    let dir = store_dir(state);
    local_fs::ensure(&dir).await?;
    local_fs::purge_suffixed(&dir, PART_SUFFIX, Duration::ZERO).await;
    let mut missing = 0usize;
    for name in repo::servable_storage_paths(&state.db.pool).await? {
        if !plain_stored(&name)
            || !tokio::fs::try_exists(dir.join(&name))
                .await
                .unwrap_or(false)
        {
            missing += 1;
        }
    }
    if missing > 0 {
        tracing::warn!(
            missing,
            "marketplace archives listed in the database are missing from the data directory"
        );
    }
    Ok(())
}

pub async fn discard(state: &AppState, names: &[String]) {
    let dir = store_dir(state);
    for name in names.iter().filter(|name| plain_stored(name)) {
        match local_fs::remove(&dir.join(name)).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => tracing::warn!(%error, "marketplace archive could not be removed"),
        }
    }
}

fn closed() -> AppError {
    AppError::Refused(ProtoError::new(
        MARKETPLACE_CLOSED_CODE,
        "the marketplace is disabled on this instance",
    ))
}

fn scripts_closed() -> AppError {
    AppError::Refused(ProtoError::new(
        MARKETPLACE_CLOSED_CODE,
        "JavaScript plugins are disabled on this instance",
    ))
}

fn revoked_error() -> AppError {
    AppError::Refused(ProtoError::new(
        MOD_REVOKED_CODE,
        "this mod was revoked by the instance administration",
    ))
}

fn text_error(field: &str) -> AppError {
    AppError::Proto(ProtoError::new(
        MOD_TEXT_CODE,
        format!("{field} is empty, too long or holds control or direction characters"),
    ))
}

fn conflict(message: &str) -> AppError {
    AppError::Proto(ProtoError::new(MOD_CONFLICT_CODE, message))
}

fn withdrawn_conflict() -> AppError {
    conflict(
        "this mod was withdrawn by its author and its id stays reserved for the administration",
    )
}

fn quota(message: String) -> AppError {
    AppError::Refused(ProtoError::new(MOD_QUOTA_CODE, message))
}

fn archive_error(refusal: &rcord_mods::Refusal) -> AppError {
    let detail: String = refusal.detail.chars().take(200).collect();
    AppError::Proto(ProtoError::new(
        MOD_ARCHIVE_REFUSED_CODE,
        format!("{}: {detail}", refusal.error.code()),
    ))
}

fn open(state: &AppState) -> AppResult<()> {
    if state.marketplace.enabled {
        Ok(())
    } else {
        Err(closed())
    }
}

fn now() -> i64 {
    AppState::now_secs() as i64
}

fn required_text(raw: &str, max: usize, multiline: bool, field: &str) -> AppResult<String> {
    clean_text(raw, max, multiline)
        .filter(|text| !text.is_empty())
        .ok_or_else(|| text_error(field))
}

fn optional_text(raw: &str, max: usize, multiline: bool, field: &str) -> AppResult<String> {
    clean_text(raw, max, multiline).ok_or_else(|| text_error(field))
}

fn public(state: &AppState, record: &ModRecord) -> bool {
    record.summary.status == ModStatus::Approved
        && record.summary.version_id.is_some()
        && !record.summary.withdrawn
        && (record.summary.class != ModClass::Plugin || state.marketplace.allow_js)
}

async fn visible(state: &AppState, user: UserId, raw_id: u64) -> AppResult<ModRecord> {
    let record = repo::get(&state.db.pool, Snowflake::from_u64(raw_id))
        .await?
        .ok_or(AppError::NotFound)?;
    if !record.summary.withdrawn && (record.author_id == user || public(state, &record)) {
        Ok(record)
    } else {
        Err(AppError::NotFound)
    }
}

async fn journal(
    state: &AppState,
    user: UserId,
    client: Option<Extension<ClientIp>>,
    method: &str,
    route: &str,
    status: StatusCode,
    detail: &str,
) {
    let address = client.and_then(|Extension(ClientIp(ip))| ip.map(|ip| ip.to_string()));
    let entry = security_log::NewEntry {
        created_at: now(),
        user_id: Some(user),
        ip_addr: address.as_deref(),
        user_agent: None,
        method,
        route,
        status: status.as_u16(),
        outcome: SecurityLogOutcome::Allowed,
        detail: Some(detail),
    };
    if let Err(error) = security_log::record(&state.db.pool, &entry).await {
        tracing::warn!(%error, "marketplace audit entry not recorded");
    }
}

struct Submission {
    archive: Option<Vec<u8>>,
    summary: String,
    release_notes: String,
}

async fn text_field(field: axum::extract::multipart::Field<'_>) -> AppResult<String> {
    let bytes = field
        .bytes()
        .await
        .map_err(super::uploads::invalid_multipart)?;
    if bytes.len() > TEXT_FIELD_MAX_BYTES {
        return Err(text_error("a text field"));
    }
    String::from_utf8(bytes.to_vec()).map_err(|_| text_error("a text field"))
}

async fn read_submission(mut multipart: Multipart) -> AppResult<Submission> {
    let mut submission = Submission {
        archive: None,
        summary: String::new(),
        release_notes: String::new(),
    };
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(super::uploads::invalid_multipart)?
    {
        match field.name() {
            Some("summary") => submission.summary = text_field(field).await?,
            Some("release_notes") => submission.release_notes = text_field(field).await?,
            Some("archive") => {
                let mut bytes = Vec::new();
                while let Some(chunk) = field
                    .chunk()
                    .await
                    .map_err(super::uploads::invalid_multipart)?
                {
                    if bytes.len() + chunk.len() > rcord_mods::ARCHIVE_MAX_BYTES {
                        return Err(AppError::PayloadTooLarge);
                    }
                    bytes.extend_from_slice(&chunk);
                }
                submission.archive = Some(bytes);
            }
            _ => {}
        }
    }
    Ok(submission)
}

struct Checked {
    verified: rcord_mods::VerifiedMod,
    manifest: String,
    bytes: Vec<u8>,
}

async fn check_archive(state: &AppState, bytes: Vec<u8>) -> AppResult<Checked> {
    let _permit = state
        .marketplace
        .validations
        .acquire()
        .await
        .map_err(|_| AppError::Unavailable)?;
    let outcome = tokio::task::spawn_blocking(move || {
        let verified = rcord_mods::verify_archive(&bytes)?;
        let manifest = rcord_mods::read_member(&bytes, MANIFEST_PATH)?;
        let manifest = String::from_utf8(manifest).map_err(|_| {
            rcord_mods::Refusal::new(rcord_mods::ModError::ManifestInvalid, "UTF-8")
        })?;
        Ok::<_, rcord_mods::Refusal>(Checked {
            verified,
            manifest,
            bytes,
        })
    })
    .await
    .map_err(|error| anyhow::anyhow!("marketplace validation task failed: {error}"))?;
    outcome.map_err(|refusal| archive_error(&refusal))
}

fn sounds_json(verified: &rcord_mods::VerifiedMod) -> String {
    let sounds: Vec<ModSound> = verified
        .sounds
        .iter()
        .map(|sound| ModSound {
            id: sound.id.clone(),
            path: sound.path.clone(),
            duration_ms: (sound.probe.duration * 1000.0).round().max(0.0) as u64,
            container: sound.probe.container.label().to_string(),
        })
        .collect();
    serde_json::to_string(&sounds).unwrap_or_else(|_| "[]".into())
}

async fn write_archive(state: &AppState, name: &str, bytes: &[u8]) -> AppResult<()> {
    let dir = store_dir(state);
    local_fs::ensure(&dir)
        .await
        .map_err(|error| anyhow::anyhow!("marketplace directory: {error}"))?;
    let part = dir.join(format!("{name}{PART_SUFFIX}"));
    local_fs::write_bytes(&part, bytes)
        .await
        .map_err(|error| anyhow::anyhow!("marketplace archive write: {error}"))?;
    tokio::fs::rename(&part, dir.join(name))
        .await
        .map_err(|error| anyhow::anyhow!("marketplace archive rename: {error}"))?;
    Ok(())
}

fn publication_error(outcome: Publication, state: &AppState) -> AppError {
    match outcome {
        Publication::Created => AppError::NotFound,
        Publication::ModQuota => quota(format!(
            "you already publish {} mods, the limit of this instance",
            state.marketplace.mods_per_user
        )),
        Publication::DayQuota => quota(format!(
            "you already sent {} publications in the last 24 hours",
            state.marketplace.publish_per_day
        )),
        Publication::Taken => conflict("this mod id is already published by another account"),
        Publication::NotFound => AppError::NotFound,
        Publication::Revoked => revoked_error(),
        Publication::ClassChanged => conflict("a new version keeps the class of the mod"),
        Publication::NotNewer => {
            conflict("the version must be greater than every version already sent")
        }
        Publication::TooManyVersions => {
            quota("this mod already holds the maximum number of versions".into())
        }
        Publication::Withdrawn => withdrawn_conflict(),
    }
}

async fn submit(
    state: &AppState,
    user: &AuthUser,
    submission: Submission,
    target: Option<Snowflake>,
) -> AppResult<(Snowflake, String)> {
    let release_notes = optional_text(
        &submission.release_notes,
        RELEASE_NOTES_MAX_CHARS,
        true,
        "release_notes",
    )?;
    let summary = optional_text(&submission.summary, SUMMARY_MAX_CHARS, false, "summary")?;
    let bytes = submission
        .archive
        .filter(|bytes| !bytes.is_empty())
        .ok_or_else(|| AppError::BadRequest("archive field is required".into()))?;
    let checked = check_archive(state, bytes).await?;
    let manifest = &checked.verified.manifest;
    let class = ModClass::parse(&manifest.class).ok_or_else(|| {
        archive_error(&rcord_mods::Refusal::new(
            rcord_mods::ModError::ClassUnknown,
            manifest.class.clone(),
        ))
    })?;
    if class == ModClass::Plugin && !state.marketplace.allow_js {
        return Err(scripts_closed());
    }
    let existing = match target {
        Some(mod_id) => {
            let record = repo::get(&state.db.pool, mod_id)
                .await?
                .filter(|record| record.author_id == user.id)
                .ok_or(AppError::NotFound)?;
            if record.summary.withdrawn {
                return Err(withdrawn_conflict());
            }
            if record.summary.manifest_id != manifest.id {
                return Err(conflict("the archive id differs from the id of this mod"));
            }
            Some(record)
        }
        None => match repo::by_manifest(&state.db.pool, &manifest.id).await? {
            Some(record) if record.author_id == user.id && record.summary.withdrawn => {
                return Err(withdrawn_conflict())
            }
            Some(record) if record.author_id == user.id => Some(record),
            Some(_) => {
                return Err(conflict(
                    "this mod id is already published by another account",
                ))
            }
            None => None,
        },
    };
    if existing.is_none() && summary.is_empty() {
        return Err(text_error("summary"));
    }
    let mod_id = match &existing {
        Some(record) => record.summary.id,
        None => state.next_id().await,
    };
    let version_id = state.next_id().await;
    let name = stored_name(mod_id, version_id);
    let approved = state.marketplace.approves(class);
    let sounds = sounds_json(&checked.verified);
    let created_at = now();
    write_archive(state, &name, &checked.bytes).await?;
    let version = NewVersion {
        id: version_id,
        version: &manifest.version,
        name: &manifest.name,
        description: &manifest.description,
        summary: &summary,
        sounds: &sounds,
        manifest: &checked.manifest,
        permissions: &manifest.permissions,
        sha256: &checked.verified.sha256,
        size: i64::try_from(checked.verified.bytes).unwrap_or(i64::MAX),
        storage_path: &name,
        release_notes: &release_notes,
        approved,
        created_at,
    };
    let quotas = Quotas {
        mods_per_user: state.marketplace.mods_per_user,
        publish_per_day: state.marketplace.publish_per_day,
        day_start: created_at - DAY_SECS,
    };
    let outcome = match &existing {
        Some(_) => {
            repo::add_version(&state.db.pool, mod_id, user.id, class, &version, quotas).await
        }
        None => {
            let created = NewMod {
                id: mod_id,
                manifest_id: &manifest.id,
                author_id: user.id,
                name: &manifest.name,
                summary: &summary,
                description: &manifest.description,
                class,
            };
            repo::publish(&state.db.pool, &created, &version, quotas).await
        }
    };
    match outcome {
        Ok(Publication::Created) => {}
        Ok(other) => {
            discard(state, std::slice::from_ref(&name)).await;
            return Err(publication_error(other, state));
        }
        Err(error) => {
            discard(state, std::slice::from_ref(&name)).await;
            return Err(error.into());
        }
    }
    let status = if approved {
        "approved"
    } else {
        "pending_review"
    };
    Ok((
        mod_id,
        format!(
            "mod={} manifest={} class={} version={} status={status}",
            mod_id.as_u64(),
            manifest.id,
            class.as_str(),
            manifest.version
        ),
    ))
}

async fn my_mod(state: &AppState, record: ModRecord) -> AppResult<MyMod> {
    let versions = repo::versions(&state.db.pool, record.summary.id)
        .await?
        .into_iter()
        .map(|version| version.version)
        .collect();
    let open_reports = repo::open_reports(&state.db.pool, record.summary.id).await?;
    Ok(MyMod {
        summary: record.summary,
        versions,
        revoked_reason: record.revoked_reason,
        open_reports,
    })
}

pub async fn status(
    State(state): State<AppState>,
    _user: AuthUser,
) -> AppResult<Json<MarketplaceStatus>> {
    Ok(Json(state.marketplace.status()))
}

pub async fn catalog(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<CatalogQuery>,
) -> AppResult<Json<CatalogPage>> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-read:{}", user.id),
        READ_LIMIT,
        READ_WINDOW,
    )?;
    if query.kind == Some(ModClass::Plugin) && !state.marketplace.allow_js {
        return Err(scripts_closed());
    }
    let filter = CatalogFilter {
        search: query.search(),
        class: query.kind,
        verified_only: query.verified_only,
        sort: query.sort,
        allow_plugins: state.marketplace.allow_js,
        offset: query.bounded_offset(),
        limit: query.bounded_limit(),
    };
    let (mods, total) = repo::catalog(&state.db.pool, &filter).await?;
    let featured = if filter.offset == 0 && filter.search.is_none() {
        repo::featured(&state.db.pool, state.marketplace.allow_js, FEATURED_MAX)
            .await?
            .into_iter()
            .filter(|item| filter.class.is_none_or(|class| item.class == class))
            .filter(|item| !filter.verified_only || item.verified)
            .collect()
    } else {
        Vec::new()
    };
    Ok(Json(CatalogPage {
        mods,
        featured,
        total,
        offset: filter.offset,
        limit: filter.limit.min(CATALOG_PAGE_MAX),
    }))
}

pub async fn publish(
    State(state): State<AppState>,
    user: AuthUser,
    client: Option<Extension<ClientIp>>,
    multipart: Multipart,
) -> AppResult<(StatusCode, Json<MyMod>)> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-publish:{}", user.id),
        PUBLISH_LIMIT,
        PUBLISH_WINDOW,
    )?;
    let submission = read_submission(multipart).await?;
    let (mod_id, detail) = submit(&state, &user, submission, None).await?;
    journal(
        &state,
        user.id,
        client,
        "POST",
        "/api/v1/marketplace/mods",
        StatusCode::CREATED,
        &detail,
    )
    .await;
    let record = repo::get(&state.db.pool, mod_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((StatusCode::CREATED, Json(my_mod(&state, record).await?)))
}

pub async fn publish_version(
    State(state): State<AppState>,
    user: AuthUser,
    client: Option<Extension<ClientIp>>,
    Path(mod_id): Path<u64>,
    multipart: Multipart,
) -> AppResult<(StatusCode, Json<MyMod>)> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-publish:{}", user.id),
        PUBLISH_LIMIT,
        PUBLISH_WINDOW,
    )?;
    let submission = read_submission(multipart).await?;
    let (mod_id, detail) =
        submit(&state, &user, submission, Some(Snowflake::from_u64(mod_id))).await?;
    journal(
        &state,
        user.id,
        client,
        "POST",
        "/api/v1/marketplace/mods/{mod_id}/versions",
        StatusCode::CREATED,
        &detail,
    )
    .await;
    let record = repo::get(&state.db.pool, mod_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((StatusCode::CREATED, Json(my_mod(&state, record).await?)))
}

pub async fn mine(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<MyMod>>> {
    state.throttle(
        &format!("marketplace-read:{}", user.id),
        READ_LIMIT,
        READ_WINDOW,
    )?;
    let mut listed = Vec::new();
    for record in repo::mine(&state.db.pool, user.id).await? {
        listed.push(my_mod(&state, record).await?);
    }
    Ok(Json(listed))
}

pub async fn withdraw(
    State(state): State<AppState>,
    user: AuthUser,
    client: Option<Extension<ClientIp>>,
    Path(mod_id): Path<u64>,
) -> AppResult<StatusCode> {
    state.throttle(
        &format!("marketplace-delete:{}", user.id),
        DELETE_LIMIT,
        DELETE_WINDOW,
    )?;
    let mod_id = Snowflake::from_u64(mod_id);
    let record = repo::get(&state.db.pool, mod_id)
        .await?
        .filter(|record| record.author_id == user.id && !record.summary.withdrawn)
        .ok_or(AppError::NotFound)?;
    if record.summary.status == ModStatus::Revoked {
        return Err(AppError::Refused(ProtoError::new(
            MOD_REVOKED_CODE,
            "a revoked mod stays listed so that its revocation reaches every device",
        )));
    }
    let paths = repo::delete_by_author(&state.db.pool, mod_id, user.id, now())
        .await?
        .ok_or(AppError::NotFound)?;
    discard(&state, &paths).await;
    journal(
        &state,
        user.id,
        client,
        "DELETE",
        "/api/v1/marketplace/mods/{mod_id}",
        StatusCode::NO_CONTENT,
        &format!(
            "mod={} manifest={} withdrawn by its author",
            mod_id.as_u64(),
            record.summary.manifest_id
        ),
    )
    .await;
    Ok(StatusCode::NO_CONTENT)
}

fn shown_version(record: &ModRecord, versions: &[VersionRecord]) -> Option<VersionRecord> {
    record
        .summary
        .version_id
        .and_then(|latest| versions.iter().find(|version| version.version.id == latest))
        .or_else(|| versions.first())
        .cloned()
}

fn file_kind(manifest: &rcord_mods::Manifest, path: &str) -> ModFileKind {
    if path == MANIFEST_PATH {
        ModFileKind::Manifest
    } else if manifest.main.as_deref() == Some(path) {
        ModFileKind::Code
    } else if manifest.styles.iter().any(|style| style == path) {
        ModFileKind::Style
    } else if manifest.preview.as_deref() == Some(path) {
        ModFileKind::Preview
    } else if manifest.sounds.values().any(|sound| sound == path) {
        ModFileKind::Sound
    } else {
        ModFileKind::Asset
    }
}

fn listed_files(manifest_text: &str) -> (Option<rcord_mods::Manifest>, Vec<ModFile>) {
    let Ok(manifest) = rcord_mods::parse_manifest(manifest_text) else {
        return (None, Vec::new());
    };
    let mut files = vec![ModFile {
        path: MANIFEST_PATH.into(),
        size: manifest_text.len() as u64,
        sha256: hex::encode(Sha256::digest(manifest_text.as_bytes())),
        kind: ModFileKind::Manifest,
    }];
    files.extend(manifest.files.iter().map(|file| ModFile {
        path: file.path.clone(),
        size: file.size,
        sha256: file.sha256.clone(),
        kind: file_kind(&manifest, &file.path),
    }));
    (Some(manifest), files)
}

async fn build_detail(state: &AppState, user: UserId, record: ModRecord) -> AppResult<ModDetail> {
    let author = record.author_id == user;
    let versions: Vec<VersionRecord> = repo::versions(&state.db.pool, record.summary.id)
        .await?
        .into_iter()
        .filter(|version| author || version.version.status == ModStatus::Approved)
        .collect();
    let shown = shown_version(&record, &versions);
    let (manifest, files) = shown
        .as_ref()
        .map(|version| listed_files(&version.manifest))
        .unwrap_or((None, Vec::new()));
    let sounds: Vec<ModSound> = shown
        .as_ref()
        .and_then(|version| serde_json::from_str(&version.sounds).ok())
        .unwrap_or_default();
    let pool = &state.db.pool;
    let mod_id = record.summary.id;
    Ok(ModDetail {
        description: record.description.clone(),
        versions: versions
            .into_iter()
            .map(|version| version.version)
            .collect(),
        files,
        sounds,
        styles: manifest
            .as_ref()
            .map(|manifest| manifest.styles.clone())
            .unwrap_or_default(),
        code_path: manifest.as_ref().and_then(|manifest| manifest.main.clone()),
        preview_path: manifest
            .as_ref()
            .and_then(|manifest| manifest.preview.clone()),
        ratings: repo::ratings(pool, mod_id, 0, RATINGS_PAGE).await?,
        my_rating: repo::my_rating(pool, mod_id, user).await?,
        reported: repo::reported_by(pool, mod_id, user).await?,
        installed: repo::installed(pool, mod_id, user).await?,
        revoked_reason: if author { record.revoked_reason } else { None },
        summary: record.summary,
    })
}

pub async fn detail(
    State(state): State<AppState>,
    user: AuthUser,
    Path(mod_id): Path<u64>,
) -> AppResult<Json<ModDetail>> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-read:{}", user.id),
        READ_LIMIT,
        READ_WINDOW,
    )?;
    let record = visible(&state, user.id, mod_id).await?;
    Ok(Json(build_detail(&state, user.id, record).await?))
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionQuery {
    #[serde(default)]
    version: Option<u64>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileQuery {
    #[serde(default)]
    version: Option<u64>,
    path: String,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageQuery {
    #[serde(default)]
    offset: Option<u32>,
}

#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportFilter {
    #[serde(default)]
    status: Option<ReportStatus>,
}

async fn read_stored(state: &AppState, version: &VersionRecord) -> AppResult<Option<Vec<u8>>> {
    if !plain_stored(&version.storage_path) {
        return Err(anyhow::anyhow!("marketplace storage name refused").into());
    }
    let bytes = match local_fs::read_bytes(&store_dir(state).join(&version.storage_path)).await {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(anyhow::anyhow!("marketplace archive read: {error}").into()),
    };
    let digest = hex::encode(Sha256::digest(&bytes));
    if digest != version.version.sha256 {
        tracing::error!(
            version = version.version.id.as_u64(),
            "a stored marketplace archive no longer matches its SHA-256"
        );
        return Err(AppError::Unavailable);
    }
    Ok(Some(bytes))
}

async fn served_version(
    state: &AppState,
    user: UserId,
    raw_id: u64,
    requested: Option<u64>,
) -> AppResult<(ModRecord, VersionRecord)> {
    let found = repo::get(&state.db.pool, Snowflake::from_u64(raw_id))
        .await?
        .ok_or(AppError::NotFound)?;
    if found.summary.status == ModStatus::Revoked
        && (found.summary.version_id.is_some() || found.author_id == user)
    {
        return Err(revoked_error());
    }
    let record = visible(state, user, raw_id).await?;
    if record.summary.class == ModClass::Plugin && !state.marketplace.allow_js {
        return Err(scripts_closed());
    }
    let author = record.author_id == user;
    let version_id = requested
        .map(Snowflake::from_u64)
        .or(record.summary.version_id)
        .ok_or(AppError::NotFound)?;
    let version = repo::version(&state.db.pool, version_id)
        .await?
        .filter(|version| version.mod_id == record.summary.id)
        .filter(|version| author || version.version.status == ModStatus::Approved)
        .ok_or(AppError::NotFound)?;
    if version.version.status == ModStatus::Revoked {
        return Err(revoked_error());
    }
    Ok((record, version))
}

fn attachment(bytes: Vec<u8>, filename: &str) -> Response {
    let mut response = bytes.into_response();
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("private, no-store"));
    headers.insert(
        CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(FILE_POLICY),
    );
    if let Ok(value) = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\"")) {
        headers.insert(CONTENT_DISPOSITION, value);
    }
    response
}

fn safe_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .take(96)
        .collect();
    if cleaned.is_empty() {
        "fichier".into()
    } else {
        cleaned
    }
}

pub async fn download(
    State(state): State<AppState>,
    user: AuthUser,
    Path(mod_id): Path<u64>,
    Query(query): Query<VersionQuery>,
) -> AppResult<Response> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-download:{}", user.id),
        DOWNLOAD_LIMIT,
        DOWNLOAD_WINDOW,
    )?;
    let (record, version) = served_version(&state, user.id, mod_id, query.version).await?;
    let bytes = read_stored(&state, &version)
        .await?
        .ok_or(AppError::NotFound)?;
    let filename = safe_filename(&format!(
        "{}-{}{DOWNLOAD_EXTENSION}",
        record.summary.manifest_id, version.version.version
    ));
    let mut response = attachment(bytes, &filename);
    if let Ok(value) = HeaderValue::from_str(&version.version.sha256) {
        response
            .headers_mut()
            .insert(HeaderName::from_static(SHA256_HEADER), value);
    }
    Ok(response)
}

pub async fn file(
    State(state): State<AppState>,
    user: AuthUser,
    Path(mod_id): Path<u64>,
    Query(query): Query<FileQuery>,
) -> AppResult<Response> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-file:{}", user.id),
        FILE_LIMIT,
        FILE_WINDOW,
    )?;
    if query.path.len() > rcord_mods::PATH_MAX_BYTES {
        return Err(AppError::NotFound);
    }
    let (_, version) = served_version(&state, user.id, mod_id, query.version).await?;
    let (manifest, _) = listed_files(&version.manifest);
    let listed = query.path == MANIFEST_PATH
        || manifest
            .as_ref()
            .is_some_and(|manifest| manifest.files.iter().any(|file| file.path == query.path));
    if !listed {
        return Err(AppError::NotFound);
    }
    let bytes = if query.path == MANIFEST_PATH {
        version.manifest.clone().into_bytes()
    } else {
        let archive = read_stored(&state, &version)
            .await?
            .ok_or(AppError::NotFound)?;
        let path = query.path.clone();
        tokio::task::spawn_blocking(move || rcord_mods::read_member(&archive, &path))
            .await
            .map_err(|error| anyhow::anyhow!("marketplace file task failed: {error}"))?
            .map_err(|_| AppError::NotFound)?
    };
    let name = query.path.rsplit('/').next().unwrap_or(MANIFEST_PATH);
    Ok(attachment(bytes, &safe_filename(name)))
}

pub async fn ratings(
    State(state): State<AppState>,
    user: AuthUser,
    Path(mod_id): Path<u64>,
    Query(query): Query<PageQuery>,
) -> AppResult<Json<Vec<rcord_proto::marketplace::ModRating>>> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-read:{}", user.id),
        READ_LIMIT,
        READ_WINDOW,
    )?;
    let record = visible(&state, user.id, mod_id).await?;
    let offset = query.offset.unwrap_or(0).min(10_000);
    Ok(Json(
        repo::ratings(&state.db.pool, record.summary.id, offset, RATINGS_PAGE).await?,
    ))
}

async fn rateable(state: &AppState, user: UserId, mod_id: u64) -> AppResult<ModRecord> {
    let record = visible(state, user, mod_id).await?;
    if record.author_id == user || !public(state, &record) {
        return Err(AppError::Forbidden);
    }
    Ok(record)
}

pub async fn rate(
    State(state): State<AppState>,
    user: AuthUser,
    Path(mod_id): Path<u64>,
    Json(body): Json<RatingRequest>,
) -> AppResult<Json<ModDetail>> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-rating:{}", user.id),
        RATING_LIMIT,
        RATING_WINDOW,
    )?;
    if !(1..=5).contains(&body.stars) {
        return Err(AppError::BadRequest("stars must be between 1 and 5".into()));
    }
    let review = optional_text(&body.review, REVIEW_MAX_CHARS, true, "review")?;
    let record = rateable(&state, user.id, mod_id).await?;
    if !repo::installed(&state.db.pool, record.summary.id, user.id).await? {
        return Err(AppError::Forbidden);
    }
    repo::rate(
        &state.db.pool,
        record.summary.id,
        user.id,
        body.stars,
        &review,
        now(),
    )
    .await?;
    let record = visible(&state, user.id, mod_id).await?;
    Ok(Json(build_detail(&state, user.id, record).await?))
}

pub async fn unrate(
    State(state): State<AppState>,
    user: AuthUser,
    Path(mod_id): Path<u64>,
) -> AppResult<Json<ModDetail>> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-rating:{}", user.id),
        RATING_LIMIT,
        RATING_WINDOW,
    )?;
    let record = visible(&state, user.id, mod_id).await?;
    repo::unrate(&state.db.pool, record.summary.id, user.id).await?;
    let record = visible(&state, user.id, mod_id).await?;
    Ok(Json(build_detail(&state, user.id, record).await?))
}

pub async fn report(
    State(state): State<AppState>,
    user: AuthUser,
    client: Option<Extension<ClientIp>>,
    Path(mod_id): Path<u64>,
    Json(body): Json<ReportRequest>,
) -> AppResult<StatusCode> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-report:{}", user.id),
        REPORT_LIMIT,
        REPORT_WINDOW,
    )?;
    let reason = required_text(&body.reason, REPORT_REASON_MAX_CHARS, true, "reason")?;
    let record = rateable(&state, user.id, mod_id).await?;
    let report_id = state.next_id().await;
    let fresh = repo::report(
        &state.db.pool,
        report_id,
        record.summary.id,
        user.id,
        &reason,
        now(),
    )
    .await?;
    if fresh {
        journal(
            &state,
            user.id,
            client,
            "POST",
            "/api/v1/marketplace/mods/{mod_id}/report",
            StatusCode::NO_CONTENT,
            &format!(
                "mod={} manifest={} reported",
                record.summary.id.as_u64(),
                record.summary.manifest_id
            ),
        )
        .await;
    }
    Ok(StatusCode::NO_CONTENT)
}

pub async fn install(
    State(state): State<AppState>,
    user: AuthUser,
    Path(mod_id): Path<u64>,
    Json(body): Json<InstallRequest>,
) -> AppResult<StatusCode> {
    open(&state)?;
    state.throttle(
        &format!("marketplace-install:{}", user.id),
        INSTALL_LIMIT,
        INSTALL_WINDOW,
    )?;
    let (record, version) =
        served_version(&state, user.id, mod_id, Some(body.version_id.as_u64())).await?;
    if version.version.status != ModStatus::Approved {
        return Err(AppError::NotFound);
    }
    repo::record_install(
        &state.db.pool,
        record.summary.id,
        user.id,
        version.version.id,
        now(),
    )
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn uninstall(
    State(state): State<AppState>,
    user: AuthUser,
    Path(mod_id): Path<u64>,
) -> AppResult<StatusCode> {
    state.throttle(
        &format!("marketplace-install:{}", user.id),
        INSTALL_LIMIT,
        INSTALL_WINDOW,
    )?;
    repo::forget_install(&state.db.pool, Snowflake::from_u64(mod_id), user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

fn revoked_entry(revocation: Revocation) -> RevokedMod {
    RevokedMod {
        id: revocation.id,
        manifest_id: revocation.manifest_id,
        class: revocation.class,
        name: revocation.name,
        reason: revocation.reason,
        revoked_at: revocation.revoked_at,
        sha256: revocation.sha256,
    }
}

fn revocation_cursor(revoked: &RevokedMod) -> String {
    RevocationCursor {
        at: revoked.revoked_at,
        id: revoked.id,
    }
    .to_string()
}

pub async fn revocations(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<RevocationsQuery>,
) -> AppResult<Json<RevocationsPage>> {
    state.throttle(
        &format!("marketplace-revocations:{}", user.id),
        REVOCATIONS_LIMIT,
        REVOCATIONS_WINDOW,
    )?;
    let asked = query
        .after
        .as_deref()
        .map(|raw| {
            RevocationCursor::parse(raw)
                .ok_or_else(|| AppError::BadRequest("the revocation cursor is unreadable".into()))
        })
        .transpose()?;
    let after = match asked {
        Some(cursor) if repo::holds_revocation(&state.db.pool, user.id, cursor).await? => {
            Some(cursor)
        }
        _ => None,
    };
    let limit = query.bounded_limit();
    let mut revoked: Vec<RevokedMod> =
        repo::revocations_after(&state.db.pool, user.id, after, limit + 1)
            .await?
            .into_iter()
            .map(revoked_entry)
            .collect();
    let more = revoked.len() > limit as usize;
    revoked.truncate(limit as usize);
    let cursor = revoked
        .last()
        .map(revocation_cursor)
        .or_else(|| after.map(|cursor| cursor.to_string()));
    Ok(Json(RevocationsPage {
        revoked,
        cursor,
        more,
    }))
}

pub async fn sync(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SyncRequest>,
) -> AppResult<Json<SyncReply>> {
    state.throttle(
        &format!("marketplace-sync:{}", user.id),
        SYNC_LIMIT,
        SYNC_WINDOW,
    )?;
    if body.mods.len() > SYNC_MODS_MAX || body.mods.iter().any(|entry| !valid_sha256(&entry.sha256))
    {
        return Err(AppError::BadRequest(format!(
            "sync takes at most {SYNC_MODS_MAX} mods with a lowercase SHA-256"
        )));
    }
    let mut revoked: Vec<RevokedMod> = repo::revoked_list(&state.db.pool, user.id, REVOKED_LISTED)
        .await?
        .into_iter()
        .map(revoked_entry)
        .collect();
    let revocations_head = revoked.first().map(revocation_cursor);
    let requested: Vec<Snowflake> = body.mods.iter().map(|entry| entry.id).collect();
    let found = repo::by_ids(&state.db.pool, &requested).await?;
    let unlisted: Vec<Snowflake> = found
        .iter()
        .filter(|record| record.summary.status == ModStatus::Revoked)
        .map(|record| record.summary.id)
        .filter(|mod_id| !revoked.iter().any(|item| item.id == *mod_id))
        .collect();
    revoked.extend(
        repo::revocations_of(&state.db.pool, user.id, &unlisted)
            .await?
            .into_iter()
            .map(revoked_entry),
    );
    let mut updates = Vec::new();
    let mut withdrawn = Vec::new();
    for entry in &body.mods {
        let record = found.iter().find(|record| record.summary.id == entry.id);
        match record {
            Some(record) if record.summary.status == ModStatus::Revoked => {
                if !revoked.iter().any(|item| item.id == entry.id) {
                    withdrawn.push(entry.id);
                }
            }
            Some(record) if state.marketplace.enabled && public(&state, record) => {
                if let (Some(version_id), Some(version), Some(sha256)) = (
                    record.summary.version_id,
                    record.summary.version.clone(),
                    record.summary.sha256.clone(),
                ) {
                    if sha256 != entry.sha256 {
                        updates.push(ModUpdate {
                            id: entry.id,
                            version_id,
                            version,
                            sha256,
                            permissions: record.summary.permissions.clone(),
                        });
                    }
                }
            }
            Some(_) if !state.marketplace.enabled => {}
            _ => withdrawn.push(entry.id),
        }
    }
    let elsewhere = if state.marketplace.enabled {
        repo::installed_by(&state.db.pool, user.id, state.marketplace.allow_js)
            .await?
            .into_iter()
            .filter(|item| !requested.contains(&item.id))
            .collect()
    } else {
        Vec::new()
    };
    Ok(Json(SyncReply {
        revoked,
        updates,
        withdrawn,
        elsewhere,
        revocations_head,
    }))
}

fn throttle_admin(state: &AppState, admin: &InstanceAdmin) -> AppResult<()> {
    admin.require_sudo()?;
    super::admin::throttle(state, admin)
}

pub async fn queue(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<Vec<ReviewEntry>>> {
    throttle_admin(&state, &admin)?;
    Ok(Json(
        repo::pending(&state.db.pool)
            .await?
            .into_iter()
            .map(|(record, version)| ReviewEntry {
                item: record.summary,
                version: version.version,
                description: record.description,
            })
            .collect(),
    ))
}

pub async fn admin_mods(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<Vec<ModSummary>>> {
    throttle_admin(&state, &admin)?;
    Ok(Json(
        repo::published(&state.db.pool)
            .await?
            .into_iter()
            .map(|record| record.summary)
            .collect(),
    ))
}

fn readable(path: &str, bytes: &[u8]) -> Option<String> {
    let extension = rcord_mods::extension_of(path);
    if !TEXT_EXTENSIONS.contains(&extension.as_str()) || bytes.len() > SOURCE_TEXT_MAX_BYTES {
        return None;
    }
    std::str::from_utf8(bytes).ok().map(str::to_string)
}

pub async fn source(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(version_id): Path<u64>,
) -> AppResult<Json<ReviewSource>> {
    throttle_admin(&state, &admin)?;
    let version = repo::version(&state.db.pool, Snowflake::from_u64(version_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let record = repo::get(&state.db.pool, version.mod_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let (manifest, listed) = listed_files(&version.manifest);
    let archive = read_stored(&state, &version).await?;
    let mut files = Vec::with_capacity(listed.len());
    for item in listed
        .into_iter()
        .filter(|item| item.kind != ModFileKind::Manifest)
    {
        let text = match (&archive, &manifest) {
            (Some(bytes), Some(_)) => rcord_mods::read_member(bytes, &item.path)
                .ok()
                .and_then(|content| readable(&item.path, &content)),
            _ => None,
        };
        files.push(SourceFile {
            path: item.path,
            size: item.size,
            sha256: item.sha256,
            kind: item.kind,
            text,
        });
    }
    Ok(Json(ReviewSource {
        item: record.summary,
        manifest: version.manifest.clone(),
        version: version.version,
        files,
    }))
}

fn decision_detail(action: &str, record: &ModRecord, version: &VersionRecord) -> AuditDetail {
    AuditDetail(format!(
        "{action} mod={} manifest={} version={}",
        record.summary.id.as_u64(),
        record.summary.manifest_id,
        version.version.version
    ))
}

async fn decided(state: &AppState, raw_version: u64) -> AppResult<(ModRecord, VersionRecord)> {
    let version = repo::version(&state.db.pool, Snowflake::from_u64(raw_version))
        .await?
        .ok_or(AppError::NotFound)?;
    let record = repo::get(&state.db.pool, version.mod_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((record, version))
}

fn decision_error(decision: Decision) -> AppError {
    match decision {
        Decision::Done(_) | Decision::Missing => AppError::NotFound,
        Decision::NotPending => conflict("this version is not waiting for review"),
        Decision::Revoked => revoked_error(),
    }
}

pub async fn approve(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(version_id): Path<u64>,
    Json(body): Json<DecisionRequest>,
) -> AppResult<(Extension<AuditDetail>, Json<ModSummary>)> {
    throttle_admin(&state, &admin)?;
    let reason = optional_text(&body.reason, DECISION_REASON_MAX_CHARS, true, "reason")?;
    let decision = repo::approve(
        &state.db.pool,
        Snowflake::from_u64(version_id),
        admin.id,
        &reason,
        now(),
    )
    .await?;
    if !matches!(decision, Decision::Done(_)) {
        return Err(decision_error(decision));
    }
    let (record, version) = decided(&state, version_id).await?;
    Ok((
        Extension(decision_detail("approve", &record, &version)),
        Json(record.summary),
    ))
}

pub async fn reject(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(version_id): Path<u64>,
    Json(body): Json<DecisionRequest>,
) -> AppResult<(Extension<AuditDetail>, Json<ModSummary>)> {
    throttle_admin(&state, &admin)?;
    let reason = required_text(&body.reason, DECISION_REASON_MAX_CHARS, true, "reason")?;
    let decision = repo::reject(
        &state.db.pool,
        Snowflake::from_u64(version_id),
        admin.id,
        &reason,
        now(),
    )
    .await?;
    if !matches!(decision, Decision::Done(_)) {
        return Err(decision_error(decision));
    }
    let (record, version) = decided(&state, version_id).await?;
    Ok((
        Extension(decision_detail("reject", &record, &version)),
        Json(record.summary),
    ))
}

pub async fn revoke(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(mod_id): Path<u64>,
    Json(body): Json<DecisionRequest>,
) -> AppResult<(Extension<AuditDetail>, Json<RevokedMod>)> {
    throttle_admin(&state, &admin)?;
    let reason = required_text(&body.reason, DECISION_REASON_MAX_CHARS, true, "reason")?;
    let revocation = repo::revoke(
        &state.db.pool,
        Snowflake::from_u64(mod_id),
        admin.id,
        &reason,
        now(),
    )
    .await?
    .ok_or(AppError::NotFound)?;
    if revocation.fresh {
        let event = ModRevokedEvent {
            id: revocation.id,
            manifest_id: revocation.manifest_id.clone(),
            class: revocation.class,
            name: revocation.name.clone(),
            reason: revocation.reason.clone(),
            revoked_at: revocation.revoked_at,
            sha256: revocation.sha256.clone(),
        };
        let payload = GatewayEvent::payload(&event);
        let dispatched = if revocation.public {
            GatewayEvent::everyone(MOD_REVOKED, payload)
        } else {
            GatewayEvent::user(revocation.author_id, MOD_REVOKED, payload)
        };
        let _ = state.events.send(dispatched);
    }
    let detail = AuditDetail(format!(
        "revoke mod={} manifest={} broadcast={}",
        revocation.id.as_u64(),
        revocation.manifest_id,
        if revocation.public { "all" } else { "author" }
    ));
    Ok((Extension(detail), Json(revoked_entry(revocation))))
}

pub async fn feature(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(mod_id): Path<u64>,
    Json(body): Json<FeatureRequest>,
) -> AppResult<(Extension<AuditDetail>, StatusCode)> {
    throttle_admin(&state, &admin)?;
    let mod_id = Snowflake::from_u64(mod_id);
    if body.featured {
        let featured = repo::featured(&state.db.pool, true, FEATURED_MAX + 1).await?;
        if featured.len() >= FEATURED_MAX as usize && !featured.iter().any(|item| item.id == mod_id)
        {
            return Err(quota(format!(
                "the instance selection holds at most {FEATURED_MAX} mods"
            )));
        }
    }
    if !repo::set_featured(&state.db.pool, mod_id, body.featured).await? {
        return Err(AppError::NotFound);
    }
    Ok((
        Extension(AuditDetail(format!(
            "featured={} mod={}",
            body.featured,
            mod_id.as_u64()
        ))),
        StatusCode::NO_CONTENT,
    ))
}

pub async fn admin_reports(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Query(filter): Query<ReportFilter>,
) -> AppResult<Json<Vec<AdminModReport>>> {
    throttle_admin(&state, &admin)?;
    let listed = repo::reports(&state.db.pool, filter.status).await?;
    let mut ids: Vec<Snowflake> = listed.iter().map(|entry| entry.mod_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let mods = repo::by_ids(&state.db.pool, &ids).await?;
    Ok(Json(
        listed
            .into_iter()
            .filter_map(|entry| {
                mods.iter()
                    .find(|record| record.summary.id == entry.mod_id)
                    .map(|record| AdminModReport {
                        id: entry.id,
                        item: record.summary.clone(),
                        reporter: entry.reporter,
                        reason: entry.reason,
                        status: entry.status,
                        created_at: entry.created_at,
                        resolved_at: entry.resolved_at,
                    })
            })
            .collect(),
    ))
}

pub async fn resolve(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(report_id): Path<u64>,
    Json(body): Json<ResolveReportRequest>,
) -> AppResult<(Extension<AuditDetail>, StatusCode)> {
    throttle_admin(&state, &admin)?;
    if body.status == ReportStatus::Open {
        return Err(AppError::BadRequest(
            "a report is resolved or dismissed".into(),
        ));
    }
    let mod_id = repo::resolve_report(
        &state.db.pool,
        Snowflake::from_u64(report_id),
        body.status,
        admin.id,
        now(),
    )
    .await?
    .ok_or(AppError::NotFound)?;
    Ok((
        Extension(AuditDetail(format!(
            "report={report_id} mod={} status={}",
            mod_id.as_u64(),
            body.status.as_str()
        ))),
        StatusCode::NO_CONTENT,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn reader(values: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let map: HashMap<String, String> = values
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
            .collect();
        move |name| map.get(name).cloned()
    }

    #[test]
    fn the_policy_defaults_to_an_open_marketplace_that_reviews_plugins() {
        let policy = Marketplace::parse(reader(&[])).expect("defaults");
        assert!(policy.enabled && policy.allow_js && !policy.require_approval);
        assert_eq!(policy.mods_per_user, MODS_PER_USER_DEFAULT);
        assert_eq!(policy.publish_per_day, PUBLISH_PER_DAY_DEFAULT);
        assert!(policy.approves(ModClass::Theme));
        assert!(policy.approves(ModClass::Soundpack));
        assert!(!policy.approves(ModClass::Plugin));
        let blank = Marketplace::parse(reader(&[(ENABLED_VAR, "  "), (MODS_PER_USER_VAR, "")]))
            .expect("blank values");
        assert!(blank.enabled);
        assert_eq!(blank.mods_per_user, MODS_PER_USER_DEFAULT);
    }

    #[test]
    fn approval_can_be_required_for_every_class_but_never_lifted_for_plugins() {
        let policy = Marketplace::parse(reader(&[
            (REQUIRE_APPROVAL_VAR, "true"),
            (ALLOW_JS_VAR, "off"),
            (MODS_PER_USER_VAR, "3"),
            (PUBLISH_PER_DAY_VAR, "2"),
        ]))
        .expect("policy");
        assert!(ModClass::ALL.iter().all(|class| !policy.approves(*class)));
        assert!(!policy.allow_js);
        assert!(!policy.status().allow_js_plugins);
        assert_eq!((policy.mods_per_user, policy.publish_per_day), (3, 2));
        let closed = Marketplace::parse(reader(&[(ENABLED_VAR, "false")])).expect("closed");
        assert!(!closed.status().enabled && !closed.status().allow_js_plugins);
    }

    #[test]
    fn invalid_values_stop_the_start_with_the_variable_name() {
        for (name, value) in [
            (ENABLED_VAR, "peut-être"),
            (MODS_PER_USER_VAR, "0"),
            (MODS_PER_USER_VAR, "501"),
            (PUBLISH_PER_DAY_VAR, "beaucoup"),
        ] {
            let error = Marketplace::parse(reader(&[(name, value)])).expect_err(value);
            assert!(error.to_string().contains(name), "{error}");
        }
    }

    #[test]
    fn stored_names_come_from_ids_only() {
        let name = stored_name(Snowflake::from_u64(12), Snowflake::from_u64(34));
        assert_eq!(name, "12-34_rcordmod");
        assert!(plain_stored(&name));
        assert!(crate::storage::local_fs::is_plain_name(&name));
        for refused in [
            "../12-34_rcordmod",
            "12-34.zip",
            "_rcordmod",
            "a-1_rcordmod",
            "12/34_rcordmod",
            "12-34.rcordmod",
            "12-34_rcordmod.part",
        ] {
            assert!(!plain_stored(refused), "{refused}");
        }
        assert_eq!(safe_filename("thème\"; x=.rcordmod"), "thmex.rcordmod");
        assert_eq!(safe_filename("\"\""), "fichier");
    }
}
