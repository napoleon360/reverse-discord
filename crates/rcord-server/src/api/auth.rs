use crate::auth::password::{hash_password, verify_password};
use crate::auth::session::SessionContext;
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::gateway::voice_rights::Cut;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use axum::extract::State;
use axum::http::header::{AUTHORIZATION, COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_db::repos::instance::InviteRegistration;
use rcord_db::repos::{devices, instance, lockouts, sessions, users};
use rcord_proto::admin::RegistrationMode;
use rcord_proto::hardening::{
    password_problem, RefreshRequest, SudoGrant, SudoRequest, INVALID_CREDENTIALS,
    INVALID_CREDENTIALS_CODE, LOGIN_FAILURE_MEMORY_SECS, LOGIN_LOCK_THRESHOLD, MAX_ACTIVE_SESSIONS,
    REFRESH_COOKIE, REFRESH_COOKIE_PATH, REFRESH_REFUSED, REFRESH_REFUSED_CODE, SUDO_WINDOW_SECS,
    WEAK_PASSWORD_CODE,
};
use rcord_proto::ids::{SessionId, UserId};
use rcord_proto::lookalike::{
    mixes_alphabets, NameShape, LOOKALIKE_NAME, LOOKALIKE_NAME_CODE, MIXED_ALPHABETS,
    MIXED_ALPHABETS_CODE,
};
use rcord_proto::rest::{LoginRequest, RegisterRequest, SessionResponse, User};
use rcord_proto::system::{RESERVED_NAME, RESERVED_NAMES, RESERVED_NAME_CODE};
use rcord_proto::ProtoError;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::Semaphore;

const USERNAME_MIN_CHARS: usize = 2;
const USERNAME_MAX_CHARS: usize = 32;
pub const LOGIN_FAILURES: u32 = LOGIN_LOCK_THRESHOLD;
pub const OPEN_REGISTRATIONS_PER_HOUR: i64 = 30;
const REGISTRATION_WINDOW_SECS: i64 = 3_600;
pub const NETWORK_REGISTRATIONS_PER_HOUR: u32 = 10;
const NETWORK_REGISTRATION_WINDOW: Duration = Duration::from_secs(3_600);
const REGISTER_NAME_LIMIT: u32 = 5;
const REGISTER_NAME_WINDOW: Duration = Duration::from_secs(600);
const DEVICE_TOKEN_CHARS: usize = 64;
const TOKEN_CHARS: usize = 64;
pub const HASH_CONCURRENCY: usize = 2;
pub const HASH_QUEUE_MAX: usize = 6;
const HASH_QUEUE_TIMEOUT: Duration = Duration::from_secs(3);
const INVITE_CODE_MAX_CHARS: usize = 64;
const SUDO_CODE_MAX_CHARS: usize = 64;
const UNKNOWN_LOGIN_LIMIT: u32 = 30;
const UNKNOWN_LOGIN_WINDOW: Duration = Duration::from_secs(60);

static DUMMY_HASH: OnceLock<String> = OnceLock::new();
static HASH_SLOTS: Semaphore = Semaphore::const_new(HASH_CONCURRENCY);
static PRIORITY_SLOT: Semaphore = Semaphore::const_new(1);
static HASH_WAITING: AtomicUsize = AtomicUsize::new(0);

pub(super) fn valid_username(username: &str) -> bool {
    (USERNAME_MIN_CHARS..=USERNAME_MAX_CHARS).contains(&username.chars().count())
        && username
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

pub(super) fn password_rules(password: &str, username: &str) -> AppResult<()> {
    match password_problem(password, username) {
        None => Ok(()),
        Some(issue) => Err(AppError::Proto(ProtoError::new(
            WEAK_PASSWORD_CODE,
            issue.message(),
        ))),
    }
}

pub fn invalid_credentials() -> AppError {
    AppError::InvalidCredentials
}

fn refused_credentials() -> AppError {
    AppError::Refused(ProtoError::new(
        INVALID_CREDENTIALS_CODE,
        INVALID_CREDENTIALS,
    ))
}

struct Waiting;

impl Waiting {
    fn enter() -> Option<Self> {
        if HASH_WAITING.fetch_add(1, Ordering::AcqRel) < HASH_QUEUE_MAX {
            Some(Self)
        } else {
            HASH_WAITING.fetch_sub(1, Ordering::AcqRel);
            None
        }
    }
}

impl Drop for Waiting {
    fn drop(&mut self) {
        HASH_WAITING.fetch_sub(1, Ordering::AcqRel);
    }
}

async fn run_hashing<T, F>(job: F, priority: bool) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let permit = match HASH_SLOTS.try_acquire() {
        Ok(permit) => permit,
        Err(_) if priority => tokio::time::timeout(HASH_QUEUE_TIMEOUT, PRIORITY_SLOT.acquire())
            .await
            .ok()
            .and_then(Result::ok)
            .ok_or(AppError::Busy)?,
        Err(_) => {
            let waiting = Waiting::enter().ok_or(AppError::Busy)?;
            let permit = tokio::time::timeout(HASH_QUEUE_TIMEOUT, HASH_SLOTS.acquire())
                .await
                .ok()
                .and_then(Result::ok)
                .ok_or(AppError::Busy)?;
            drop(waiting);
            permit
        }
    };
    let output = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        job()
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(output)
}

pub(super) async fn hash_blocking(password: String) -> AppResult<String> {
    Ok(run_hashing(move || hash_password(&password), false).await??)
}

pub(super) async fn verify_blocking(password: String, hash: String) -> AppResult<bool> {
    run_hashing(move || verify_password(&password, &hash), false).await
}

async fn verify_priority(password: String, hash: String) -> AppResult<bool> {
    run_hashing(move || verify_password(&password, &hash), true).await
}

struct Attempt {
    lockout: lockouts::Lockout,
    claimed: bool,
}

async fn reserve_attempt(pool: &sqlx::SqlitePool, key: &str, now: i64) -> AppResult<Attempt> {
    let lockout = lockouts::reserve(pool, key, now, LOGIN_FAILURE_MEMORY_SECS).await?;
    if lockout.failures <= LOGIN_LOCK_THRESHOLD {
        return Ok(Attempt {
            lockout,
            claimed: false,
        });
    }
    let hold_until = now.saturating_add(rcord_proto::hardening::lockout_secs(lockout.failures));
    if lockouts::claim(pool, key, now, hold_until).await? {
        return Ok(Attempt {
            lockout,
            claimed: true,
        });
    }
    lockouts::release(pool, key, None).await?;
    let lock = lockouts::status(pool, key, now, LOGIN_FAILURE_MEMORY_SECS).await?;
    Err(AppError::Locked(lock.retry_after(now).unwrap_or(1)))
}

async fn undo_attempt(
    pool: &sqlx::SqlitePool,
    key: &str,
    attempt: &Attempt,
    now: i64,
) -> AppResult<()> {
    lockouts::release(pool, key, attempt.claimed.then_some(now)).await?;
    Ok(())
}

pub(super) async fn verify_current_password(
    state: &AppState,
    user_id: UserId,
    password: String,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    let now = AppState::now_secs() as i64;
    let key = sudo_key(user_id);
    let lock = lockouts::status(pool, &key, now, LOGIN_FAILURE_MEMORY_SECS).await?;
    if let Some(wait) = lock.retry_after(now) {
        return Err(AppError::Locked(wait));
    }
    let attempt = reserve_attempt(pool, &key, now).await?;
    let hash = users::password_hash(pool, user_id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let checked = match verify_priority(password, hash).await {
        Ok(checked) => checked,
        Err(error) => {
            undo_attempt(pool, &key, &attempt, now).await?;
            return Err(error);
        }
    };
    if checked {
        lockouts::clear(pool, &key).await?;
        return Ok(true);
    }
    let settled = lockouts::settle(pool, &key, attempt.lockout, now).await?;
    if settled.failures == LOGIN_LOCK_THRESHOLD {
        crate::system::notify(
            state,
            user_id,
            crate::system::Notice::LoginLocked {
                failures: settled.failures,
                address: None,
                agent: None,
            },
        );
    }
    Ok(false)
}

async fn dummy_hash() -> AppResult<String> {
    if let Some(hash) = DUMMY_HASH.get() {
        return Ok(hash.clone());
    }
    let hash = hash_blocking("rcord-placeholder-password".to_string()).await?;
    Ok(DUMMY_HASH.get_or_init(|| hash).clone())
}

pub async fn register(
    State(state): State<AppState>,
    context: SessionContext,
    Json(body): Json<RegisterRequest>,
) -> AppResult<(HeaderMap, Json<SessionResponse>)> {
    if !valid_username(&body.username) {
        return Err(AppError::BadRequest(
            "username: 2 to 32 letters, digits, '_', '-' or '.'".into(),
        ));
    }
    fresh_name(&body.username)?;
    password_rules(&body.password, &body.username)?;
    state.throttle(
        &format!("register:{}", body.username.to_lowercase()),
        REGISTER_NAME_LIMIT,
        REGISTER_NAME_WINDOW,
    )?;
    let settings = instance::settings(&state.db.pool).await?;
    let mode = state
        .security
        .effective_registration(settings.registration_mode);
    let invite_code = match mode {
        RegistrationMode::Open => {
            let recent = users::created_within(&state.db.pool, REGISTRATION_WINDOW_SECS).await?;
            if recent >= OPEN_REGISTRATIONS_PER_HOUR {
                return Err(AppError::TooManyRequests);
            }
            None
        }
        RegistrationMode::Closed => return Err(AppError::Forbidden),
        RegistrationMode::InviteOnly => {
            let code = body
                .invite_code
                .as_deref()
                .map(str::trim)
                .filter(|code| !code.is_empty() && code.len() <= INVITE_CODE_MAX_CHARS)
                .ok_or(AppError::Forbidden)?
                .to_string();
            if !instance::invite_usable(&state.db.pool, &code, AppState::now_secs() as i64).await? {
                return Err(AppError::Forbidden);
            }
            Some(code)
        }
    };
    if users::canonical_taken(&state.db.pool, &body.username).await? {
        return Err(taken_username());
    }
    if users::name_twin(&state.db.pool, &body.username, users::Bearer::Newcomer).await? {
        return Err(lookalike_username());
    }
    if let Some(network) = context
        .public_network()
        .filter(|_| mode == RegistrationMode::Open)
    {
        state.throttle(
            &format!("register-network:{network}"),
            NETWORK_REGISTRATIONS_PER_HOUR,
            NETWORK_REGISTRATION_WINDOW,
        )?;
    }
    let id = state.next_id().await;
    let hash = hash_blocking(body.password).await?;
    let stored = match invite_code {
        Some(code) => {
            instance::register_with_invite(
                &state.db.pool,
                &code,
                id,
                &body.username,
                &hash,
                AppState::now_secs() as i64,
            )
            .await
        }
        None => users::register(&state.db.pool, id, &body.username, &hash)
            .await
            .map(|registered| {
                if registered {
                    InviteRegistration::Registered
                } else {
                    InviteRegistration::Twin
                }
            }),
    };
    match stored {
        Ok(InviteRegistration::Registered) => {}
        Ok(InviteRegistration::Refused) => return Err(AppError::Forbidden),
        Ok(InviteRegistration::Twin) => return Err(lookalike_username()),
        Err(sqlx::Error::Database(error)) if error.is_unique_violation() => {
            return Err(taken_username())
        }
        Err(error) => return Err(error.into()),
    }
    if body.protected {
        rcord_db::repos::safety::protect_new_account(&state.db.pool, id).await?;
    }
    let device_token = generate_token();
    devices::remember(
        &state.db.pool,
        id,
        &device_token,
        AppState::now_secs() as i64,
    )
    .await?;
    issue_session(
        &state,
        User::named(id, body.username),
        &context,
        Some(device_token),
    )
    .await
    .map(|(_, issued)| issued)
}

fn presented_device(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|token| {
        token.len() == DEVICE_TOKEN_CHARS && token.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

pub(super) async fn renew_devices(state: &AppState, user_id: UserId) -> AppResult<String> {
    devices::forget_user(&state.db.pool, user_id).await?;
    let token = generate_token();
    devices::remember(&state.db.pool, user_id, &token, AppState::now_secs() as i64).await?;
    Ok(token)
}

pub(super) fn fresh_name(name: &str) -> AppResult<()> {
    crate::system::refuse_reserved(name)?;
    if NameShape::of(name).is_blank() {
        return Err(AppError::BadRequest(
            "username: at least one visible character".into(),
        ));
    }
    if mixes_alphabets(name) {
        return Err(AppError::Proto(ProtoError::new(
            MIXED_ALPHABETS_CODE,
            MIXED_ALPHABETS,
        )));
    }
    let shape = NameShape::of(name);
    if RESERVED_NAMES
        .iter()
        .any(|reserved| shape.resembles(&NameShape::of(reserved)))
    {
        return Err(AppError::Proto(ProtoError::new(
            RESERVED_NAME_CODE,
            RESERVED_NAME,
        )));
    }
    Ok(())
}

pub(super) fn lookalike_username() -> AppError {
    AppError::Proto(ProtoError::new(LOOKALIKE_NAME_CODE, LOOKALIKE_NAME))
}

fn taken_username() -> AppError {
    AppError::BadRequest("username already taken".into())
}

pub fn untrusted_login_key(username: &str) -> String {
    format!(
        "login:name:{}",
        rcord_proto::canonical::canonical_username(username)
    )
}

pub fn account_login_key(user_id: UserId) -> String {
    format!("login:{user_id}")
}

pub fn device_login_key(token: &str) -> String {
    format!("login-device:{}", sessions::token_hash(token))
}

pub async fn login(
    State(state): State<AppState>,
    context: SessionContext,
    Json(body): Json<LoginRequest>,
) -> AppResult<(HeaderMap, Json<SessionResponse>)> {
    if !valid_username(&body.username) {
        return Err(invalid_credentials());
    }
    let pool = &state.db.pool;
    let now = AppState::now_secs() as i64;
    let found = users::find_by_username(pool, &body.username).await?;
    if found.as_ref().is_some_and(|(user, _)| user.system) {
        return Err(crate::system::locked());
    }
    let device = presented_device(body.device_token.as_deref());
    let trusted = match (device, &found) {
        (Some(token), Some((user, _))) => devices::owner(pool, token, now).await? == Some(user.id),
        _ => false,
    };
    let key = match (device.filter(|_| trusted), &found) {
        (Some(token), _) => device_login_key(token),
        (None, Some((user, _))) => account_login_key(user.id),
        (None, None) => untrusted_login_key(&body.username),
    };
    let lock = lockouts::status(pool, &key, now, LOGIN_FAILURE_MEMORY_SECS).await?;
    if let Some(wait) = lock.retry_after(now) {
        return Err(AppError::Locked(wait));
    }
    if found.is_none()
        && !state.rate_limiter.allow(
            "login-unknown-names",
            UNKNOWN_LOGIN_LIMIT,
            UNKNOWN_LOGIN_WINDOW,
        )
    {
        return Err(AppError::Busy);
    }
    let attempt = reserve_attempt(pool, &key, now).await?;
    let (user, hash) = match found {
        Some((user, hash)) => (Some(user), hash),
        None => (None, dummy_hash().await?),
    };
    let checked = if trusted {
        verify_priority(body.password, hash).await
    } else {
        verify_blocking(body.password, hash).await
    };
    let valid = match checked {
        Ok(valid) => valid,
        Err(error) => {
            undo_attempt(pool, &key, &attempt, now).await?;
            return Err(error);
        }
    };
    let Some(user) = user.filter(|_| valid) else {
        let known = users::find_by_username(pool, &body.username)
            .await?
            .map(|(known, _)| known.id);
        count_failure(&state, &key, attempt.lockout, now, known, &context).await?;
        return Err(invalid_credentials());
    };
    if rcord_db::repos::applications::is_bot(pool, user.id).await? {
        undo_attempt(pool, &key, &attempt, now).await?;
        return Err(invalid_credentials());
    }
    if let Err(refusal) =
        super::security::require_second_factor(&state, user.id, body.totp_code.as_deref()).await
    {
        if matches!(refusal, AppError::MfaInvalid) {
            count_failure(&state, &key, attempt.lockout, now, Some(user.id), &context).await?;
        } else {
            undo_attempt(pool, &key, &attempt, now).await?;
        }
        return Err(refusal);
    }
    let usable = instance::account(pool, user.id)
        .await?
        .is_some_and(|flags| !flags.is_disabled && !flags.deleted);
    if !usable {
        undo_attempt(pool, &key, &attempt, now).await?;
        return Err(AppError::Forbidden);
    }
    lockouts::clear(pool, &key).await?;
    let device_token = match device.filter(|_| trusted) {
        Some(token) => token.to_string(),
        None => generate_token(),
    };
    let known_address = match context.ip_addr.as_deref() {
        Some(address) => sessions::known_address(pool, user.id, address).await?,
        None => true,
    };
    devices::remember(pool, user.id, &device_token, now).await?;
    let user_id = user.id;
    let (session_id, issued) = issue_session(&state, user, &context, Some(device_token)).await?;
    if !trusted || !known_address {
        crate::system::notify(
            &state,
            user_id,
            crate::system::Notice::NewLogin {
                address: context.ip_addr.clone(),
                agent: context.user_agent.clone(),
                new_device: !trusted,
                session_id: Some(session_id),
            },
        );
    }
    Ok(issued)
}

pub(super) async fn passwordless_session(
    state: &AppState,
    user_id: UserId,
    context: &SessionContext,
    presented: Option<&str>,
    announce: bool,
) -> AppResult<(SessionId, (HeaderMap, Json<SessionResponse>))> {
    let pool = &state.db.pool;
    let now = AppState::now_secs() as i64;
    let user = users::find_by_id(pool, user_id)
        .await?
        .ok_or_else(invalid_credentials)?;
    if user.system {
        return Err(crate::system::locked());
    }
    if rcord_db::repos::applications::is_bot(pool, user.id).await? {
        return Err(invalid_credentials());
    }
    let usable = instance::account(pool, user.id)
        .await?
        .is_some_and(|flags| !flags.is_disabled && !flags.deleted);
    if !usable {
        return Err(AppError::Forbidden);
    }
    let device = presented_device(presented);
    let trusted = match device {
        Some(token) => devices::owner(pool, token, now).await? == Some(user.id),
        None => false,
    };
    let device_token = match device.filter(|_| trusted) {
        Some(token) => token.to_string(),
        None => generate_token(),
    };
    let known_address = match context.ip_addr.as_deref() {
        Some(address) => sessions::known_address(pool, user.id, address).await?,
        None => true,
    };
    devices::remember(pool, user.id, &device_token, now).await?;
    let (session_id, issued) = issue_session(state, user, context, Some(device_token)).await?;
    if announce && (!trusted || !known_address) {
        crate::system::notify(
            state,
            user_id,
            crate::system::Notice::NewLogin {
                address: context.ip_addr.clone(),
                agent: context.user_agent.clone(),
                new_device: !trusted,
                session_id: Some(session_id),
            },
        );
    }
    Ok((session_id, issued))
}

async fn count_failure(
    state: &AppState,
    key: &str,
    reserved: lockouts::Lockout,
    now: i64,
    owner: Option<UserId>,
    context: &SessionContext,
) -> AppResult<()> {
    let after = lockouts::settle(&state.db.pool, key, reserved, now).await?;
    if let Some(owner) = owner.filter(|_| after.failures == LOGIN_LOCK_THRESHOLD) {
        crate::system::notify(
            state,
            owner,
            crate::system::Notice::LoginLocked {
                failures: after.failures,
                address: context.ip_addr.clone(),
                agent: context.user_agent.clone(),
            },
        );
    }
    Ok(())
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    user: AuthUser,
) -> AppResult<(HeaderMap, &'static str)> {
    if let Some(token) = bearer(&headers) {
        Change::of(&state, Mark::Person(user.id))
            .write(sessions::revoke(&state.db.pool, token))
            .await?;
    }
    super::account::announce_revocation(&state, user.id, Cut::Session(user.session_id));
    rcord_db::repos::push::forget_session(&state.db.pool, user.session_id).await?;
    Ok((cleared_cookies(true, Some(user.id)), "ok"))
}

fn account_cookie(owner: UserId) -> String {
    format!("{REFRESH_COOKIE}_{owner}")
}

fn append_cookie(headers: &mut HeaderMap, name: &str, token: &str, max_age: i64) {
    let cookie = format!(
        "{name}={token}; Path={REFRESH_COOKIE_PATH}; HttpOnly; SameSite=Strict; Max-Age={}",
        max_age.max(0)
    );
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        headers.append(SET_COOKIE, value);
    }
}

fn refresh_cookie(token: &str, max_age: i64, owner: UserId) -> HeaderMap {
    let mut headers = HeaderMap::new();
    append_cookie(&mut headers, REFRESH_COOKIE, token, max_age);
    append_cookie(&mut headers, &account_cookie(owner), token, max_age);
    headers
}

fn cleared_cookies(general: bool, owner: Option<UserId>) -> HeaderMap {
    let mut headers = HeaderMap::new();
    if general {
        append_cookie(&mut headers, REFRESH_COOKIE, "", 0);
    }
    if let Some(owner) = owner {
        append_cookie(&mut headers, &account_cookie(owner), "", 0);
    }
    headers
}

fn named_cookie(headers: &HeaderMap, wanted: &str) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, _)| *name == wanted)
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

pub fn cookie_token(headers: &HeaderMap) -> Option<String> {
    named_cookie(headers, REFRESH_COOKIE)
}

fn well_formed(token: &str) -> bool {
    token.len() == TOKEN_CHARS && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub(super) async fn issue_session(
    state: &AppState,
    user: User,
    context: &SessionContext,
    device_token: Option<String>,
) -> AppResult<(SessionId, (HeaderMap, Json<SessionResponse>))> {
    let user = users::with_own_status(&state.db.pool, user).await?;
    let token = generate_token();
    let refresh_token = generate_token();
    let now = AppState::now_secs() as i64;
    let id = state.next_id().await;
    let expires_at = now.saturating_add(state.config.session_ttl_secs);
    let access_expires_at = state
        .security
        .access_expiry(now, state.config.session_ttl_secs);
    sessions::insert(
        &state.db.pool,
        &sessions::NewSession {
            id,
            token: &token,
            user_id: user.id,
            user_agent: context.user_agent.as_deref(),
            ip_addr: context.ip_addr.as_deref(),
            created_at: now,
            expires_at,
            access_expires_at: Some(access_expires_at),
        },
    )
    .await?;
    sessions::insert_refresh(&state.db.pool, &refresh_token, id, user.id, now, expires_at).await?;
    let capped = Change::of(state, Mark::Person(user.id))
        .write(sessions::enforce_cap(
            &state.db.pool,
            user.id,
            MAX_ACTIVE_SESSIONS,
            now,
        ))
        .await?;
    for session in capped {
        super::account::announce_revocation(state, user.id, Cut::Session(session));
    }
    Ok((
        id,
        (
            refresh_cookie(&refresh_token, expires_at - now, user.id),
            Json(SessionResponse {
                token,
                user,
                device_token,
                refresh_token: Some(refresh_token),
                expires_at: Some(access_expires_at),
                refresh_expires_at: Some(expires_at),
            }),
        ),
    ))
}

fn refresh_refused() -> AppError {
    AppError::Refused(ProtoError::new(REFRESH_REFUSED_CODE, REFRESH_REFUSED))
}

pub async fn refresh(
    State(state): State<AppState>,
    context: SessionContext,
    headers: HeaderMap,
    Json(body): Json<RefreshRequest>,
) -> Response {
    let requested = body.user_id;
    match renewed(&state, &context, &headers, body).await {
        Ok(renewed) => renewed.into_response(),
        Err(AppError::Refused(refusal)) if refusal.code == REFRESH_REFUSED_CODE => (
            cleared_cookies(requested.is_none(), requested),
            AppError::Refused(refusal),
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

async fn renewed(
    state: &AppState,
    context: &SessionContext,
    headers: &HeaderMap,
    body: RefreshRequest,
) -> AppResult<(HeaderMap, Json<SessionResponse>)> {
    let requested = body.user_id;
    let presented = body
        .refresh_token
        .map(|token| token.trim().to_string())
        .filter(|token| !token.is_empty())
        .or_else(|| requested.and_then(|owner| named_cookie(headers, &account_cookie(owner))))
        .or_else(|| cookie_token(headers));
    let Some(presented) = presented.filter(|token| well_formed(token)) else {
        return Err(refresh_refused());
    };
    if let Some(owner) = requested {
        if sessions::refresh_owner(&state.db.pool, &presented).await? != Some(owner) {
            return Err(refresh_refused());
        }
    }
    let now = AppState::now_secs() as i64;
    let access_token = generate_token();
    let refresh_token = generate_token();
    let refresh_expires_at = now.saturating_add(state.config.session_ttl_secs);
    let access_expires_at = state
        .security
        .access_expiry(now, state.config.session_ttl_secs);
    let outcome = sessions::rotate(
        &state.db.pool,
        &sessions::Rotation {
            presented: &presented,
            access_token: &access_token,
            refresh_token: &refresh_token,
            now,
            access_expires_at,
            refresh_expires_at,
        },
    )
    .await?;
    match outcome {
        sessions::RefreshOutcome::Rotated { user_id, .. } => {
            let user = users::find_by_id(&state.db.pool, user_id)
                .await?
                .ok_or_else(refresh_refused)?;
            let user = users::with_own_status(&state.db.pool, user).await?;
            Ok((
                refresh_cookie(&refresh_token, refresh_expires_at - now, user_id),
                Json(SessionResponse {
                    token: access_token,
                    user,
                    device_token: None,
                    refresh_token: Some(refresh_token),
                    expires_at: Some(access_expires_at),
                    refresh_expires_at: Some(refresh_expires_at),
                }),
            ))
        }
        sessions::RefreshOutcome::Replayed {
            session_id,
            user_id,
            revoked,
        } => {
            if revoked {
                theft_detected(state, user_id, session_id, context);
            }
            Err(refresh_refused())
        }
        sessions::RefreshOutcome::Refused => Err(refresh_refused()),
    }
}

fn theft_detected(state: &AppState, user_id: UserId, session: SessionId, context: &SessionContext) {
    tracing::warn!(%user_id, "a consumed refresh token was replayed: the session family is revoked");
    crate::gateway::voice_state::leave(state, user_id);
    super::account::announce_revocation(state, user_id, Cut::Session(session));
    crate::system::notify(
        state,
        user_id,
        crate::system::Notice::RefreshReplayed {
            address: context.ip_addr.clone(),
            agent: context.user_agent.clone(),
        },
    );
}

pub fn sudo_key(user_id: UserId) -> String {
    format!("sudo:{user_id}")
}

pub async fn sudo_status(user: AuthUser) -> Json<SudoGrant> {
    Json(SudoGrant {
        sudo_until: crate::hardening::sudo_active(&user)
            .then_some(user.sudo_until)
            .flatten(),
    })
}

pub async fn sudo(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<SudoRequest>,
) -> AppResult<Json<SudoGrant>> {
    let pool = &state.db.pool;
    let now = AppState::now_secs() as i64;
    let key = sudo_key(user.id);
    let lock = lockouts::status(pool, &key, now, LOGIN_FAILURE_MEMORY_SECS).await?;
    if let Some(wait) = lock.retry_after(now) {
        return Err(AppError::Locked(wait));
    }
    let password = body.password.filter(|password| !password.is_empty());
    let code = body
        .totp_code
        .map(|code| code.trim().to_string())
        .filter(|code| !code.is_empty() && code.chars().count() <= SUDO_CODE_MAX_CHARS);
    let confirmed = match (password, code) {
        (Some(password), _) => verify_current_password(&state, user.id, password).await?,
        (None, Some(code)) => {
            let attempt = reserve_attempt(pool, &key, now).await?;
            let confirmed =
                match super::security::confirm_second_factor(&state, user.id, &code).await {
                    Ok(confirmed) => confirmed,
                    Err(error) => {
                        undo_attempt(pool, &key, &attempt, now).await?;
                        return Err(error);
                    }
                };
            if confirmed {
                lockouts::clear(pool, &key).await?;
            } else {
                lockouts::settle(pool, &key, attempt.lockout, now).await?;
            }
            confirmed
        }
        (None, None) => {
            return Err(AppError::BadRequest(
                "password or totp_code is required".into(),
            ))
        }
    };
    if !confirmed {
        return Err(refused_credentials());
    }
    let until = now.saturating_add(SUDO_WINDOW_SECS);
    sessions::grant_sudo(pool, user.session_id, until).await?;
    Ok(Json(SudoGrant {
        sudo_until: Some(until),
    }))
}

pub(super) async fn confirm_fresh(
    state: &AppState,
    user: &AuthUser,
    password: &str,
) -> AppResult<()> {
    if password.is_empty() {
        return crate::hardening::require_sudo(user);
    }
    if verify_current_password(state, user.id, password.to_string()).await? {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_cookies_are_scoped_strict_and_http_only() {
        let owner = UserId::from_u64(42);
        let headers = refresh_cookie(&"a".repeat(64), 3_600, owner);
        let cookies: Vec<&str> = headers
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        assert_eq!(cookies.len(), 2);
        assert!(cookies[0].starts_with("rcord_refresh="));
        assert!(cookies[1].starts_with("rcord_refresh_42="));
        for cookie in &cookies {
            assert!(cookie.contains("Path=/api/v1/auth"));
            assert!(cookie.contains("HttpOnly"));
            assert!(cookie.contains("SameSite=Strict"));
            assert!(cookie.contains("Max-Age=3600"));
        }
        let cleared = cleared_cookies(true, Some(owner));
        let cleared: Vec<&str> = cleared
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        assert_eq!(cleared.len(), 2);
        assert!(cleared.iter().all(|value| value.contains("Max-Age=0")));
        let only_slot = cleared_cookies(false, Some(owner));
        assert_eq!(only_slot.get_all(SET_COOKIE).iter().count(), 1);
        assert!(only_slot
            .get(SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("rcord_refresh_42=;")));
        let mut sent = HeaderMap::new();
        sent.insert(
            COOKIE,
            HeaderValue::from_static(
                "theme=dark; rcord_refresh=abc ; rcord_refresh_42=def; other=1",
            ),
        );
        assert_eq!(cookie_token(&sent), Some("abc".into()));
        assert_eq!(
            named_cookie(&sent, &account_cookie(owner)),
            Some("def".into())
        );
        assert_eq!(named_cookie(&sent, "rcord_refresh_7"), None);
        assert_eq!(cookie_token(&HeaderMap::new()), None);
        assert!(well_formed(&"0f".repeat(32)));
        assert!(!well_formed("abc"));
    }

    #[test]
    fn passwords_follow_the_shared_policy() {
        assert!(password_rules("correct horse battery", "alice").is_ok());
        assert!(matches!(
            password_rules("trop court", "alice"),
            Err(AppError::Proto(error)) if error.code == WEAK_PASSWORD_CODE
        ));
        assert!(password_rules("alicealicealice", "aliceALICEalice").is_err());
    }
}
