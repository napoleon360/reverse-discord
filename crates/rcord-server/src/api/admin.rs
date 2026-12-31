use super::account::announce_revocation;
use super::auth::{hash_blocking, password_rules};
use super::guilds::dissolve;
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::gateway::voice_rights::Cut;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::gateway::{presence, voice_state};
use crate::maintenance;
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use rcord_db::repos::applications::{self, ApplicationRecord};
use rcord_db::repos::safety::{self, Standing};
use rcord_db::repos::{devices, instance, moderation, security, security_log, sessions, users};
use rcord_proto::admin::{
    AdminGuild, AdminOverview, AdminPasswordReset, AdminUser, AdminUserPatch, AdminUserQuery,
    BackupReport, CreateInstanceInviteRequest, InstanceInvite, InstanceSettings,
    InstanceSettingsPatch, PrivacyNotice, PrivacyPolicyUpdate, PurgeReport, RevokedSessions,
    GUILDS_PER_USER_CEILING, MAX_FILE_BYTES_CEILING, MAX_FILE_BYTES_FLOOR,
    PENDING_UPLOAD_RETENTION_MAX_HOURS, PRIVACY_POLICY_MAX_CHARS, RETENTION_MAX_DAYS,
};
use rcord_proto::hardening::{
    SecurityLogEntry, REGISTRATION_LOCKED, REGISTRATION_LOCKED_CODE, SECURITY_LOG_LISTED,
};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::moderation::{Report, ReportQuery};
use rcord_proto::ProtoError;
use std::time::Duration;

const INVITE_CODE_CHARS: usize = 20;
const INVITE_MAX_USES: i64 = 10_000;
const INVITE_MAX_TTL_SECS: i64 = 90 * 24 * 3600;
const ADMIN_LIMIT: u32 = 120;
const ADMIN_WINDOW: Duration = Duration::from_secs(60);
const MAINTENANCE_LIMIT: u32 = 6;
const MAINTENANCE_WINDOW: Duration = Duration::from_secs(60);

pub struct InstanceAdmin {
    pub id: UserId,
    pub session: AuthUser,
}

impl InstanceAdmin {
    pub fn require_sudo(&self) -> AppResult<()> {
        crate::hardening::require_sudo(&self.session)
    }
}

impl FromRequestParts<AppState> for InstanceAdmin {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let user = AuthUser::from_request_parts(parts, state).await?;
        let standing = crate::hardening::admin_standing(state, user.id).await?;
        if let Some(refusal) = standing.refusal() {
            return Err(refusal);
        }
        let reading = matches!(
            parts.method,
            axum::http::Method::GET | axum::http::Method::HEAD
        );
        if !reading {
            crate::hardening::require_sudo(&user)?;
        }
        Ok(Self {
            id: user.id,
            session: user,
        })
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/admin/overview", get(overview))
        .route("/admin/settings", get(settings).patch(update_settings))
        .route("/admin/privacy", put(update_privacy))
        .route("/instance/privacy", get(privacy))
        .route("/admin/invites", get(invites).post(create_invite))
        .route("/admin/invites/{code}", delete(revoke_invite))
        .route("/admin/users", get(list_users))
        .route("/admin/users/{user_id}", patch(update_user))
        .route(
            "/admin/users/{user_id}/revoke-sessions",
            post(revoke_sessions),
        )
        .route("/admin/users/{user_id}/password", post(reset_password))
        .route("/admin/guilds", get(list_guilds))
        .route("/admin/guilds/{guild_id}", delete(delete_guild))
        .route("/admin/reports", get(reports))
        .route("/admin/backup", post(backup))
        .route("/admin/purge", post(purge))
        .route("/admin/security-log", get(security_log_entries))
}

pub async fn security_log_entries(
    State(state): State<AppState>,
    _admin: InstanceAdmin,
) -> AppResult<Json<Vec<SecurityLogEntry>>> {
    Ok(Json(
        security_log::recent(&state.db.pool, SECURITY_LOG_LISTED).await?,
    ))
}

fn registration_locked() -> AppError {
    AppError::Refused(ProtoError::new(
        REGISTRATION_LOCKED_CODE,
        REGISTRATION_LOCKED,
    ))
}

pub fn effective_settings(state: &AppState, mut settings: InstanceSettings) -> InstanceSettings {
    settings.registration_mode = state
        .security
        .effective_registration(settings.registration_mode);
    settings
}

pub(super) fn throttle(state: &AppState, admin: &InstanceAdmin) -> AppResult<()> {
    state.throttle(&format!("admin:{}", admin.id), ADMIN_LIMIT, ADMIN_WINDOW)
}

fn throttle_maintenance(state: &AppState, admin: &InstanceAdmin) -> AppResult<()> {
    state.throttle(
        &format!("admin-maintenance:{}", admin.id),
        MAINTENANCE_LIMIT,
        MAINTENANCE_WINDOW,
    )
}

pub async fn overview(
    State(state): State<AppState>,
    _admin: InstanceAdmin,
) -> AppResult<Json<AdminOverview>> {
    let counts = instance::counts(&state.db.pool).await?;
    let settings = instance::settings(&state.db.pool).await?;
    Ok(Json(AdminOverview {
        users: counts.users,
        disabled_users: counts.disabled_users,
        deleted_users: counts.deleted_users,
        admins: counts.admins,
        guilds: counts.guilds,
        channels: counts.channels,
        messages: counts.messages,
        attachments: counts.attachments,
        attachment_bytes: counts.attachment_bytes,
        database_bytes: counts.database_bytes,
        files_on_disk_bytes: maintenance::files_on_disk(&state.config).await,
        memory_rss_bytes: maintenance::process_memory(),
        uptime_secs: state.started_at.elapsed().as_secs(),
        online_users: presence::visible_count(),
        voice_sessions: state.voice.session_count(),
        open_reports: moderation::open_reports(&state.db.pool).await?,
        registration_mode: state
            .security
            .effective_registration(settings.registration_mode),
        version: env!("CARGO_PKG_VERSION").to_string(),
        registration_locked: state.security.registration_mode.is_some(),
        admin_allowlist: state.security.admin_allowlist.is_some(),
    }))
}

pub async fn settings(
    State(state): State<AppState>,
    _admin: InstanceAdmin,
) -> AppResult<Json<InstanceSettings>> {
    Ok(Json(effective_settings(
        &state,
        instance::settings(&state.db.pool).await?,
    )))
}

pub fn merged_settings(
    current: InstanceSettings,
    patch: InstanceSettingsPatch,
) -> AppResult<InstanceSettings> {
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "at least one setting is required".into(),
        ));
    }
    let next = InstanceSettings {
        registration_mode: patch.registration_mode.unwrap_or(current.registration_mode),
        default_storage_quota_bytes: patch
            .default_storage_quota_bytes
            .unwrap_or(current.default_storage_quota_bytes),
        max_file_bytes: patch.max_file_bytes.unwrap_or(current.max_file_bytes),
        max_guilds_per_user: patch
            .max_guilds_per_user
            .unwrap_or(current.max_guilds_per_user),
        pending_upload_retention_hours: patch
            .pending_upload_retention_hours
            .unwrap_or(current.pending_upload_retention_hours),
        message_retention_days: patch
            .message_retention_days
            .unwrap_or(current.message_retention_days),
        attachment_retention_days: patch
            .attachment_retention_days
            .unwrap_or(current.attachment_retention_days),
        audit_log_retention_days: patch
            .audit_log_retention_days
            .unwrap_or(current.audit_log_retention_days),
        instance_storage_quota_bytes: patch
            .instance_storage_quota_bytes
            .unwrap_or(current.instance_storage_quota_bytes),
        link_previews_enabled: patch
            .link_previews_enabled
            .unwrap_or(current.link_previews_enabled),
    };
    if !(MAX_FILE_BYTES_FLOOR..=MAX_FILE_BYTES_CEILING).contains(&next.max_file_bytes) {
        return Err(AppError::BadRequest(format!(
            "max_file_bytes must be between {MAX_FILE_BYTES_FLOOR} and {MAX_FILE_BYTES_CEILING}"
        )));
    }
    for (name, quota) in [
        (
            "default_storage_quota_bytes",
            next.default_storage_quota_bytes,
        ),
        (
            "instance_storage_quota_bytes",
            next.instance_storage_quota_bytes,
        ),
    ] {
        if quota.is_some_and(|quota| quota < 0) {
            return Err(AppError::BadRequest(format!(
                "{name} must be positive or null"
            )));
        }
    }
    if next
        .max_guilds_per_user
        .is_some_and(|limit| !(0..=GUILDS_PER_USER_CEILING).contains(&limit))
    {
        return Err(AppError::BadRequest(format!(
            "max_guilds_per_user must be between 0 and {GUILDS_PER_USER_CEILING}, or null"
        )));
    }
    if !(1..=PENDING_UPLOAD_RETENTION_MAX_HOURS).contains(&next.pending_upload_retention_hours) {
        return Err(AppError::BadRequest(format!(
            "pending_upload_retention_hours must be between 1 and {PENDING_UPLOAD_RETENTION_MAX_HOURS}"
        )));
    }
    for (name, days) in [
        ("message_retention_days", next.message_retention_days),
        ("attachment_retention_days", next.attachment_retention_days),
        ("audit_log_retention_days", next.audit_log_retention_days),
    ] {
        if days.is_some_and(|days| !(1..=RETENTION_MAX_DAYS).contains(&days)) {
            return Err(AppError::BadRequest(format!(
                "{name} must be between 1 and {RETENTION_MAX_DAYS}, or null"
            )));
        }
    }
    Ok(next)
}

pub async fn privacy(State(state): State<AppState>) -> AppResult<Json<PrivacyNotice>> {
    Ok(Json(instance::privacy_notice(&state.db.pool).await?))
}

pub async fn update_privacy(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Json(update): Json<PrivacyPolicyUpdate>,
) -> AppResult<Json<PrivacyNotice>> {
    admin.require_sudo()?;
    throttle(&state, &admin)?;
    let policy = update.policy.trim();
    if policy.chars().count() > PRIVACY_POLICY_MAX_CHARS {
        return Err(AppError::BadRequest(format!(
            "policy cannot exceed {PRIVACY_POLICY_MAX_CHARS} characters"
        )));
    }
    let now = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    instance::save_privacy_policy(&state.db.pool, policy, now).await?;
    Ok(Json(instance::privacy_notice(&state.db.pool).await?))
}

pub async fn update_settings(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Json(patch): Json<InstanceSettingsPatch>,
) -> AppResult<Json<InstanceSettings>> {
    admin.require_sudo()?;
    if patch.registration_mode.is_some() && state.security.registration_mode.is_some() {
        return Err(registration_locked());
    }
    throttle(&state, &admin)?;
    let current = instance::settings(&state.db.pool).await?;
    let next = merged_settings(current, patch)?;
    instance::save_settings(&state.db.pool, &next).await?;
    Ok(Json(effective_settings(
        &state,
        instance::settings(&state.db.pool).await?,
    )))
}

pub async fn invites(
    State(state): State<AppState>,
    _admin: InstanceAdmin,
) -> AppResult<Json<Vec<InstanceInvite>>> {
    Ok(Json(instance::invites(&state.db.pool).await?))
}

fn invite_options(body: &[u8]) -> AppResult<CreateInstanceInviteRequest> {
    let options = if body.iter().all(u8::is_ascii_whitespace) {
        CreateInstanceInviteRequest::default()
    } else {
        serde_json::from_slice::<CreateInstanceInviteRequest>(body)
            .map_err(|_| AppError::BadRequest("invalid invite options".into()))?
    };
    let uses_ok = options
        .max_uses
        .is_none_or(|uses| (1..=INVITE_MAX_USES).contains(&uses));
    let ttl_ok = options
        .ttl_secs
        .is_none_or(|ttl| (1..=INVITE_MAX_TTL_SECS).contains(&ttl));
    if uses_ok && ttl_ok {
        Ok(options)
    } else {
        Err(AppError::BadRequest(format!(
            "max_uses must be 1 to {INVITE_MAX_USES} and ttl_secs 1 to {INVITE_MAX_TTL_SECS}"
        )))
    }
}

pub async fn create_invite(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    body: Bytes,
) -> AppResult<Json<InstanceInvite>> {
    let options = invite_options(&body)?;
    throttle(&state, &admin)?;
    let code = generate_token()[..INVITE_CODE_CHARS].to_string();
    let expires_at = options
        .ttl_secs
        .map(|ttl| AppState::now_secs() as i64 + ttl);
    Ok(Json(
        instance::create_invite(
            &state.db.pool,
            &code,
            Some(admin.id),
            options.max_uses,
            expires_at,
        )
        .await?,
    ))
}

pub async fn revoke_invite(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(code): Path<String>,
) -> AppResult<&'static str> {
    throttle(&state, &admin)?;
    if instance::revoke_invite(&state.db.pool, &code).await? {
        Ok("ok")
    } else {
        Err(AppError::NotFound)
    }
}

pub async fn list_users(
    State(state): State<AppState>,
    _admin: InstanceAdmin,
    Query(query): Query<AdminUserQuery>,
) -> AppResult<Json<Vec<AdminUser>>> {
    Ok(Json(
        instance::admin_users(
            &state.db.pool,
            query.query.as_deref(),
            query.bounded_limit(),
            query.bounded_offset(),
        )
        .await?,
    ))
}

async fn cut_off(
    state: &AppState,
    user_id: UserId,
    applications: &[ApplicationRecord],
) -> AppResult<u64> {
    let revoked = Change::of(state, Mark::Person(user_id))
        .write(sessions::revoke_all(&state.db.pool, user_id))
        .await;
    state.events.close_links();
    voice_state::leave(state, user_id);
    crate::gateway::activities::forget(state, user_id);
    state.activity_apps.forget_user(user_id);
    announce_revocation(state, user_id, Cut::Everything);
    for owned in applications {
        state.interactions.forget_application(owned.id);
        super::activity_apps::retire(state, owned.id).await;
        state.bot_voice.revoke(owned.bot_user_id);
        voice_state::leave(state, owned.bot_user_id);
        announce_revocation(state, owned.bot_user_id, Cut::Everything);
    }
    Ok(revoked?)
}

pub async fn update_user(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(user_id): Path<u64>,
    Json(patch): Json<AdminUserPatch>,
) -> AppResult<Json<AdminUser>> {
    let target = UserId::from_u64(user_id);
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "is_disabled or storage_quota_bytes is required".into(),
        ));
    }
    admin.require_sudo()?;
    crate::system::refuse_system(&state, target).await?;
    if target == admin.id && patch.is_disabled == Some(true) {
        return Err(AppError::BadRequest(
            "an administrator cannot disable their own account".into(),
        ));
    }
    if patch
        .storage_quota_bytes
        .flatten()
        .is_some_and(|quota| quota < 0)
    {
        return Err(AppError::BadRequest(
            "storage_quota_bytes must be positive or null".into(),
        ));
    }
    throttle(&state, &admin)?;
    let owned = applications::list_for_owner(&state.db.pool, target).await?;
    let clients = super::personal_apps::clients_of(&state, target).await?;
    let before = instance::admin_user(&state.db.pool, target).await?;
    let updated = Change::of(&state, Mark::Person(target))
        .write(instance::update_admin_user(&state.db.pool, target, &patch))
        .await?
        .ok_or(AppError::NotFound)?;
    if patch.is_disabled == Some(true) {
        super::personal_apps::clients_left(&state, &clients);
        cut_off(&state, target, &owned).await?;
        rcord_db::repos::family::cancel_code(&state.db.pool, target).await?;
        let ended = rcord_db::repos::family::end_all(&state.db.pool, target).await?;
        super::family::farewell(&state, &ended).await?;
    }
    for notice in moderation_notices(before.as_ref(), &updated) {
        crate::system::notify(&state, target, notice);
    }
    Ok(Json(updated))
}

fn moderation_notices(before: Option<&AdminUser>, after: &AdminUser) -> Vec<crate::system::Notice> {
    let mut notices = Vec::new();
    let Some(before) = before else {
        return notices;
    };
    if before.is_disabled != after.is_disabled {
        notices.push(if after.is_disabled {
            crate::system::Notice::Suspended
        } else {
            crate::system::Notice::Restored
        });
    }
    if before.storage_quota_bytes != after.storage_quota_bytes {
        notices.push(crate::system::Notice::QuotaChanged {
            quota_bytes: after.storage_quota_bytes,
        });
    }
    notices
}

pub async fn revoke_sessions(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(user_id): Path<u64>,
) -> AppResult<Json<RevokedSessions>> {
    let target = UserId::from_u64(user_id);
    admin.require_sudo()?;
    crate::system::refuse_system(&state, target).await?;
    throttle(&state, &admin)?;
    users::find_by_id(&state.db.pool, target)
        .await?
        .ok_or(AppError::NotFound)?;
    let owned = applications::list_for_owner(&state.db.pool, target).await?;
    let revoked_sessions = cut_off(&state, target, &owned).await?;
    Ok(Json(RevokedSessions {
        revoked_sessions,
        device_token: None,
    }))
}

pub async fn reset_password(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(user_id): Path<u64>,
    Json(body): Json<AdminPasswordReset>,
) -> AppResult<Json<RevokedSessions>> {
    let target = UserId::from_u64(user_id);
    admin.require_sudo()?;
    crate::system::refuse_system(&state, target).await?;
    let profile = users::find_by_id(&state.db.pool, target)
        .await?
        .ok_or(AppError::NotFound)?;
    password_rules(&body.new_password, &profile.username)?;
    throttle(&state, &admin)?;
    let owned = applications::list_for_owner(&state.db.pool, target).await?;
    let hash = hash_blocking(body.new_password).await?;
    let ended = Change::of(&state, Mark::Person(target))
        .write(users::replace_password(&state.db.pool, target, &hash, None))
        .await?
        .ok_or(AppError::NotFound)?;
    let cut = cut_off(&state, target, &owned).await;
    security::disable(&state.db.pool, target).await?;
    devices::forget_user(&state.db.pool, target).await?;
    let revoked_sessions = ended + cut?;
    crate::system::notify(&state, target, crate::system::Notice::PasswordReset);
    Ok(Json(RevokedSessions {
        revoked_sessions,
        device_token: None,
    }))
}

pub async fn list_guilds(
    State(state): State<AppState>,
    _admin: InstanceAdmin,
) -> AppResult<Json<Vec<AdminGuild>>> {
    Ok(Json(instance::admin_guilds(&state.db.pool).await?))
}

pub async fn delete_guild(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(guild_id): Path<u64>,
) -> AppResult<&'static str> {
    admin.require_sudo()?;
    throttle(&state, &admin)?;
    dissolve(&state, GuildId::from_u64(guild_id)).await?;
    Ok("ok")
}

pub async fn reports(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Query(query): Query<ReportQuery>,
) -> AppResult<Json<Vec<Report>>> {
    let pool = &state.db.pool;
    let mut listed = moderation::reports(pool, None, query.status).await?;
    if safety::standing(pool, admin.id).await? != Standing::Cleared {
        let rooms: Vec<ChannelId> = listed
            .iter()
            .filter_map(|report| report.channel_id)
            .collect();
        let adult = safety::adult_among(pool, &rooms).await?;
        super::moderation::withhold(&mut listed, false, |channel_id| adult.contains(&channel_id));
    }
    Ok(Json(listed))
}

pub async fn backup(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<BackupReport>> {
    throttle_maintenance(&state, &admin)?;
    Ok(Json(
        maintenance::backup(&state.db.pool, &state.config).await?,
    ))
}

pub async fn purge(
    State(state): State<AppState>,
    admin: InstanceAdmin,
) -> AppResult<Json<PurgeReport>> {
    admin.require_sudo()?;
    throttle_maintenance(&state, &admin)?;
    Ok(Json(maintenance::purge_and_announce(&state).await?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::admin::RegistrationMode;

    #[test]
    fn settings_patches_are_merged_and_bounded() {
        let current = InstanceSettings::default();
        let merged = merged_settings(
            current,
            InstanceSettingsPatch {
                registration_mode: Some(RegistrationMode::Closed),
                max_guilds_per_user: Some(Some(3)),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("merged");
        assert_eq!(merged.registration_mode, RegistrationMode::Closed);
        assert_eq!(merged.max_guilds_per_user, Some(3));
        assert_eq!(merged.max_file_bytes, current.max_file_bytes);
        let cleared = merged_settings(
            merged,
            InstanceSettingsPatch {
                max_guilds_per_user: Some(None),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("cleared");
        assert_eq!(cleared.max_guilds_per_user, None);
        assert_eq!(current.max_guilds_per_user, Some(200));
        let largest = merged_settings(
            current,
            InstanceSettingsPatch {
                max_file_bytes: Some(500 * 1024 * 1024),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("500 MiB files");
        assert_eq!(largest.max_file_bytes, 524_288_000);
        assert!(merged_settings(
            current,
            InstanceSettingsPatch {
                max_file_bytes: Some(500 * 1024 * 1024 + 1),
                ..InstanceSettingsPatch::default()
            },
        )
        .is_err());
        assert_eq!(current.message_retention_days, None);
        assert_eq!(current.attachment_retention_days, None);
        assert_eq!(current.audit_log_retention_days, None);
        let retained = merged_settings(
            current,
            InstanceSettingsPatch {
                message_retention_days: Some(Some(365)),
                attachment_retention_days: Some(Some(1)),
                audit_log_retention_days: Some(Some(RETENTION_MAX_DAYS)),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("retention");
        assert_eq!(retained.message_retention_days, Some(365));
        assert_eq!(retained.attachment_retention_days, Some(1));
        assert_eq!(retained.audit_log_retention_days, Some(RETENTION_MAX_DAYS));
        let unlimited = merged_settings(
            retained,
            InstanceSettingsPatch {
                message_retention_days: Some(None),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("unlimited");
        assert_eq!(unlimited.message_retention_days, None);
        assert_eq!(unlimited.attachment_retention_days, Some(1));
        assert_eq!(current.instance_storage_quota_bytes, None);
        let capped = merged_settings(
            current,
            InstanceSettingsPatch {
                instance_storage_quota_bytes: Some(Some(64 * 1024 * 1024 * 1024)),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("instance quota");
        assert_eq!(
            capped.instance_storage_quota_bytes,
            Some(64 * 1024 * 1024 * 1024)
        );
        assert_eq!(capped.default_storage_quota_bytes, None);
        let uncapped = merged_settings(
            capped,
            InstanceSettingsPatch {
                instance_storage_quota_bytes: Some(None),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("instance quota lifted");
        assert_eq!(uncapped.instance_storage_quota_bytes, None);
        assert!(current.link_previews_enabled);
        let silenced = merged_settings(
            current,
            InstanceSettingsPatch {
                link_previews_enabled: Some(false),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("link previews turned off");
        assert!(!silenced.link_previews_enabled);
        let untouched = merged_settings(
            silenced,
            InstanceSettingsPatch {
                max_file_bytes: Some(MAX_FILE_BYTES_FLOOR),
                ..InstanceSettingsPatch::default()
            },
        )
        .expect("another setting");
        assert!(!untouched.link_previews_enabled);
        for refused in [
            InstanceSettingsPatch {
                message_retention_days: Some(Some(0)),
                ..InstanceSettingsPatch::default()
            },
            InstanceSettingsPatch {
                attachment_retention_days: Some(Some(-3)),
                ..InstanceSettingsPatch::default()
            },
            InstanceSettingsPatch {
                audit_log_retention_days: Some(Some(RETENTION_MAX_DAYS + 1)),
                ..InstanceSettingsPatch::default()
            },
            InstanceSettingsPatch::default(),
            InstanceSettingsPatch {
                max_file_bytes: Some(MAX_FILE_BYTES_CEILING + 1),
                ..InstanceSettingsPatch::default()
            },
            InstanceSettingsPatch {
                max_file_bytes: Some(10),
                ..InstanceSettingsPatch::default()
            },
            InstanceSettingsPatch {
                default_storage_quota_bytes: Some(Some(-1)),
                ..InstanceSettingsPatch::default()
            },
            InstanceSettingsPatch {
                instance_storage_quota_bytes: Some(Some(-1)),
                ..InstanceSettingsPatch::default()
            },
            InstanceSettingsPatch {
                pending_upload_retention_hours: Some(0),
                ..InstanceSettingsPatch::default()
            },
            InstanceSettingsPatch {
                max_guilds_per_user: Some(Some(-2)),
                ..InstanceSettingsPatch::default()
            },
        ] {
            assert!(matches!(
                merged_settings(current, refused),
                Err(AppError::BadRequest(_))
            ));
        }
    }

    #[test]
    fn instance_invite_options_are_bounded() {
        assert_eq!(
            invite_options(b"").expect("empty"),
            CreateInstanceInviteRequest::default()
        );
        let limited = invite_options(br#"{"max_uses":3,"ttl_secs":600}"#).expect("limited");
        assert_eq!(limited.max_uses, Some(3));
        assert!(invite_options(br#"{"max_uses":0}"#).is_err());
        assert!(invite_options(br#"{"ttl_secs":99999999}"#).is_err());
        assert!(invite_options(b"nope").is_err());
    }
}
