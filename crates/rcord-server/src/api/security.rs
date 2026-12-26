use super::account::{announce_revocation, bearer, require_password};
use super::auth::confirm_fresh;
use crate::auth::totp;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::voice_rights::Cut;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rcord_db::repos::security::{self, TotpState};
use rcord_db::repos::{export, sessions, throttle, users};
use rcord_proto::admin::RevokedSessions;
use rcord_proto::ids::{SessionId, UserId};
use rcord_proto::security::{
    SessionInfo, TotpBackupCodes, TotpBackupCodesRequest, TotpDisableRequest, TotpEnableRequest,
    TotpEnabled, TotpSetup, TotpSetupRequest, TotpStatus,
};
use std::time::Duration;

const SESSION_LIMIT: u32 = 30;
const SESSION_WINDOW: Duration = Duration::from_secs(60);
const TOTP_LIMIT: u32 = 10;
const TOTP_WINDOW: Duration = Duration::from_secs(300);
const EXPORT_LIMIT: u32 = 5;
const EXPORT_WINDOW: Duration = Duration::from_secs(600);
const CODE_MAX_CHARS: usize = 64;
pub const SECOND_FACTOR_FAILURES: u32 = 10;
pub const SECOND_FACTOR_WINDOW_SECS: i64 = 900;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/auth/sessions",
            get(list_sessions).delete(revoke_other_sessions),
        )
        .route("/auth/sessions/{session_id}", delete(revoke_session))
        .route("/auth/totp/setup", post(setup_totp))
        .route("/auth/totp/enable", post(enable_totp))
        .route("/auth/totp/disable", post(disable_totp))
        .route("/auth/totp/backup-codes", post(regenerate_backup_codes))
        .route("/users/@me/export", get(export_data))
}

fn already_enabled() -> AppError {
    AppError::BadRequest("two-factor authentication is already enabled".into())
}

fn not_enabled() -> AppError {
    AppError::BadRequest("two-factor authentication is not enabled".into())
}

fn fresh_backup_codes() -> (Vec<String>, Vec<String>) {
    let backup_codes = totp::generate_backup_codes();
    let normalized = backup_codes
        .iter()
        .filter_map(|code| totp::normalize_backup_code(code))
        .collect();
    (backup_codes, normalized)
}

fn opened_secret(state: &AppState, user_id: UserId, totp_state: &TotpState) -> Option<String> {
    let stored = totp_state.secret.as_deref()?;
    let opened = state.totp_vault.open(user_id, stored);
    if opened.is_none() {
        tracing::warn!(%user_id, "the stored TOTP secret cannot be decrypted with the configured keys");
    }
    opened
}

async fn accept_totp_code(
    state: &AppState,
    user_id: UserId,
    totp_state: &TotpState,
    code: &str,
) -> AppResult<bool> {
    let Some(secret) = opened_secret(state, user_id, totp_state) else {
        return Ok(false);
    };
    match totp::verify(&secret, code, AppState::now_secs()) {
        Some(step) => Ok(security::claim_step(&state.db.pool, user_id, step as i64).await?),
        None => Ok(false),
    }
}

async fn totp_of(state: &AppState, user_id: UserId) -> AppResult<TotpState> {
    security::totp_state(&state.db.pool, user_id)
        .await?
        .ok_or(AppError::NotFound)
}

async fn accept_second_factor(
    state: &AppState,
    user_id: UserId,
    totp_state: &TotpState,
    code: &str,
) -> AppResult<bool> {
    let code = code.trim();
    if code.is_empty() || code.chars().count() > CODE_MAX_CHARS {
        return Ok(false);
    }
    if totp::is_totp_code(code) {
        return accept_totp_code(state, user_id, totp_state, code).await;
    }
    match totp::normalize_backup_code(code) {
        Some(normalized) => {
            Ok(security::consume_backup_code(&state.db.pool, user_id, &normalized).await?)
        }
        None => Ok(false),
    }
}

pub fn second_factor_key(user_id: UserId) -> String {
    format!("mfa:{user_id}")
}

async fn second_factor_open(state: &AppState, user_id: UserId, now: i64) -> AppResult<()> {
    let key = second_factor_key(user_id);
    let hits = throttle::record(&state.db.pool, &key, now, SECOND_FACTOR_WINDOW_SECS).await?;
    if hits > SECOND_FACTOR_FAILURES {
        throttle::release(&state.db.pool, &key).await?;
        Err(AppError::TooManyRequests)
    } else {
        Ok(())
    }
}

async fn second_factor_passed(state: &AppState, user_id: UserId) -> AppResult<()> {
    throttle::release(&state.db.pool, &second_factor_key(user_id)).await?;
    Ok(())
}

pub(super) async fn confirm_second_factor(
    state: &AppState,
    user_id: UserId,
    code: &str,
) -> AppResult<bool> {
    let Some(totp_state) = security::totp_state(&state.db.pool, user_id).await? else {
        return Ok(false);
    };
    if !totp_state.enabled {
        return Ok(false);
    }
    let now = AppState::now_secs() as i64;
    second_factor_open(state, user_id, now).await?;
    if accept_second_factor(state, user_id, &totp_state, code).await? {
        second_factor_passed(state, user_id).await?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub(super) async fn require_second_factor(
    state: &AppState,
    user_id: UserId,
    code: Option<&str>,
) -> AppResult<()> {
    let Some(totp_state) = security::totp_state(&state.db.pool, user_id).await? else {
        return Ok(());
    };
    if !totp_state.enabled {
        return Ok(());
    }
    let code = code
        .map(str::trim)
        .filter(|code| !code.is_empty())
        .ok_or(AppError::MfaRequired)?;
    let now = AppState::now_secs() as i64;
    second_factor_open(state, user_id, now).await?;
    if accept_second_factor(state, user_id, &totp_state, code).await? {
        second_factor_passed(state, user_id).await?;
        Ok(())
    } else {
        Err(AppError::MfaInvalid)
    }
}

pub async fn list_sessions(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<SessionInfo>>> {
    Ok(Json(
        export::session_infos(&state.db.pool, user.id, user.session_id).await?,
    ))
}

pub async fn revoke_session(
    State(state): State<AppState>,
    user: AuthUser,
    Path(session_id): Path<u64>,
) -> AppResult<Json<RevokedSessions>> {
    state.throttle(
        &format!("session-revoke:{}", user.id),
        SESSION_LIMIT,
        SESSION_WINDOW,
    )?;
    let session = SessionId::from_u64(session_id);
    let revoked = Change::of(&state, Mark::Person(user.id))
        .write(sessions::revoke_by_id(&state.db.pool, user.id, session))
        .await?;
    if !revoked {
        return Err(AppError::NotFound);
    }
    announce_revocation(&state, user.id, Cut::Session(session));
    Ok(Json(RevokedSessions {
        revoked_sessions: 1,
        device_token: None,
    }))
}

pub async fn revoke_other_sessions(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: AuthUser,
) -> AppResult<Json<RevokedSessions>> {
    state.throttle(
        &format!("session-revoke:{}", user.id),
        SESSION_LIMIT,
        SESSION_WINDOW,
    )?;
    let token = bearer(&headers)?;
    let revoked_sessions = Change::of(&state, Mark::Person(user.id))
        .write(sessions::revoke_others(&state.db.pool, user.id, token))
        .await?;
    if revoked_sessions > 0 {
        announce_revocation(&state, user.id, Cut::Others(user.session_id));
    }
    Ok(Json(RevokedSessions {
        revoked_sessions,
        device_token: None,
    }))
}

pub async fn setup_totp(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<TotpSetupRequest>,
) -> AppResult<Json<TotpSetup>> {
    state.throttle(&format!("totp-setup:{}", user.id), TOTP_LIMIT, TOTP_WINDOW)?;
    if !state.totp_vault.seals() {
        return Err(AppError::Unavailable);
    }
    require_password(&state, user.id, body.password).await?;
    if totp_of(&state, user.id).await?.enabled {
        return Err(already_enabled());
    }
    let profile = users::find_by_id(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let secret = totp::generate_secret();
    let sealed = state.totp_vault.seal(user.id, &secret)?;
    if !security::set_pending_secret(&state.db.pool, user.id, &sealed).await? {
        return Err(already_enabled());
    }
    let uri = totp::provisioning_uri(&secret, &profile.username);
    Ok(Json(TotpSetup { secret, uri }))
}

pub async fn enable_totp(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<TotpEnableRequest>,
) -> AppResult<Json<TotpEnabled>> {
    state.throttle(&format!("totp-enable:{}", user.id), TOTP_LIMIT, TOTP_WINDOW)?;
    if !totp::is_totp_code(&body.code) {
        return Err(AppError::BadRequest("code: 6 digits".into()));
    }
    let token = bearer(&headers)?.to_string();
    let current = totp_of(&state, user.id).await?;
    if current.enabled {
        return Err(already_enabled());
    }
    let secret = opened_secret(&state, user.id, &current)
        .ok_or_else(|| AppError::BadRequest("call POST /auth/totp/setup before enabling".into()))?;
    let step =
        totp::verify(&secret, &body.code, AppState::now_secs()).ok_or(AppError::Forbidden)?;
    let (backup_codes, normalized) = fresh_backup_codes();
    if !security::enable(&state.db.pool, user.id, step as i64, &normalized).await? {
        return Err(already_enabled());
    }
    let revoked_sessions = Change::of(&state, Mark::Person(user.id))
        .write(sessions::revoke_others(&state.db.pool, user.id, &token))
        .await?;
    if revoked_sessions > 0 {
        announce_revocation(&state, user.id, Cut::Others(user.session_id));
    }
    crate::system::notify(&state, user.id, crate::system::Notice::TotpEnabled);
    let device_token = super::auth::renew_devices(&state, user.id).await?;
    Ok(Json(TotpEnabled {
        backup_codes,
        revoked_sessions,
        device_token: Some(device_token),
    }))
}

pub async fn disable_totp(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: AuthUser,
    Json(body): Json<TotpDisableRequest>,
) -> AppResult<Json<TotpStatus>> {
    state.throttle(
        &format!("totp-disable:{}", user.id),
        TOTP_LIMIT,
        TOTP_WINDOW,
    )?;
    let current = totp_of(&state, user.id).await?;
    if !current.enabled {
        return Err(not_enabled());
    }
    confirm_fresh(&state, &user, &body.password).await?;
    let now = AppState::now_secs() as i64;
    second_factor_open(&state, user.id, now).await?;
    if !accept_second_factor(&state, user.id, &current, &body.code).await? {
        return Err(AppError::Forbidden);
    }
    second_factor_passed(&state, user.id).await?;
    security::disable(&state.db.pool, user.id).await?;
    let token = bearer(&headers)?;
    let revoked_sessions = Change::of(&state, Mark::Person(user.id))
        .write(sessions::revoke_others(&state.db.pool, user.id, token))
        .await?;
    if revoked_sessions > 0 {
        announce_revocation(&state, user.id, Cut::Others(user.session_id));
    }
    crate::system::notify(&state, user.id, crate::system::Notice::TotpDisabled);
    let device_token = super::auth::renew_devices(&state, user.id).await?;
    Ok(Json(TotpStatus {
        totp_enabled: false,
        device_token: Some(device_token),
    }))
}

pub async fn regenerate_backup_codes(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<TotpBackupCodesRequest>,
) -> AppResult<Json<TotpBackupCodes>> {
    state.throttle(
        &format!("totp-backup-codes:{}", user.id),
        TOTP_LIMIT,
        TOTP_WINDOW,
    )?;
    let current = totp_of(&state, user.id).await?;
    if !current.enabled {
        return Err(not_enabled());
    }
    if !totp::is_totp_code(&body.code) {
        return Err(AppError::BadRequest(
            "code: the 6 digits shown by the authenticator app".into(),
        ));
    }
    confirm_fresh(&state, &user, &body.password).await?;
    let now = AppState::now_secs() as i64;
    second_factor_open(&state, user.id, now).await?;
    if !accept_totp_code(&state, user.id, &current, &body.code).await? {
        return Err(AppError::Forbidden);
    }
    second_factor_passed(&state, user.id).await?;
    let (backup_codes, normalized) = fresh_backup_codes();
    if !security::replace_backup_codes(&state.db.pool, user.id, &normalized).await? {
        return Err(not_enabled());
    }
    crate::system::notify(
        &state,
        user.id,
        crate::system::Notice::BackupCodesRegenerated,
    );
    Ok(Json(TotpBackupCodes { backup_codes }))
}

pub async fn export_data(State(state): State<AppState>, user: AuthUser) -> AppResult<Response> {
    state.throttle(&format!("export:{}", user.id), EXPORT_LIMIT, EXPORT_WINDOW)?;
    let head = export::head(
        &state.db.pool,
        user.id,
        user.session_id,
        AppState::now_secs() as i64,
    )
    .await?
    .ok_or(AppError::NotFound)?;
    let disposition = format!("attachment; filename=\"rcord-export-{}.json\"", user.id);
    let mut response =
        super::export_stream::body(state.db.pool.clone(), user.id, head).into_response();
    let headers = response.headers_mut();
    headers.insert(
        CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    headers.insert(
        CONTENT_DISPOSITION,
        HeaderValue::from_str(&disposition).map_err(anyhow::Error::from)?,
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    crate::system::notify(&state, user.id, crate::system::Notice::ExportReady);
    Ok(response)
}
