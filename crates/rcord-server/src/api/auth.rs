use crate::auth::password::{hash_password, verify_password};
use crate::auth::session::SessionContext;
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::State;
use axum::http::header::AUTHORIZATION;
use axum::http::HeaderMap;
use axum::Json;
use rcord_db::repos::{devices, instance, sessions, throttle, users};
use rcord_proto::admin::RegistrationMode;
use rcord_proto::rest::{LoginRequest, RegisterRequest, SessionResponse, User};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::Semaphore;

const USERNAME_MIN_CHARS: usize = 2;
const USERNAME_MAX_CHARS: usize = 32;
const PASSWORD_MIN_CHARS: usize = 8;
const PASSWORD_MAX_CHARS: usize = 128;
pub const LOGIN_FAILURES: u32 = 10;
pub const LOGIN_WINDOW_SECS: i64 = 300;
pub const OPEN_REGISTRATIONS_PER_HOUR: i64 = 30;
const REGISTRATION_WINDOW_SECS: i64 = 3_600;
const DEVICE_TOKEN_CHARS: usize = 64;
const HASH_CONCURRENCY: usize = 2;
const HASH_QUEUE_TIMEOUT: Duration = Duration::from_secs(10);
const INVITE_CODE_MAX_CHARS: usize = 64;

static DUMMY_HASH: OnceLock<String> = OnceLock::new();
static HASH_SLOTS: Semaphore = Semaphore::const_new(HASH_CONCURRENCY);

fn valid_username(username: &str) -> bool {
    (USERNAME_MIN_CHARS..=USERNAME_MAX_CHARS).contains(&username.chars().count())
        && username
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

fn valid_password(password: &str) -> bool {
    (PASSWORD_MIN_CHARS..=PASSWORD_MAX_CHARS).contains(&password.chars().count())
}

pub(super) fn password_rules(password: &str) -> AppResult<()> {
    if valid_password(password) {
        Ok(())
    } else {
        Err(AppError::BadRequest("password: 8 to 128 characters".into()))
    }
}

async fn run_hashing<T, F>(job: F) -> AppResult<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let permit = tokio::time::timeout(HASH_QUEUE_TIMEOUT, HASH_SLOTS.acquire())
        .await
        .ok()
        .and_then(Result::ok)
        .ok_or(AppError::Unavailable)?;
    let output = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        job()
    })
    .await
    .map_err(anyhow::Error::from)?;
    Ok(output)
}

pub(super) async fn hash_blocking(password: String) -> AppResult<String> {
    Ok(run_hashing(move || hash_password(&password)).await??)
}

pub(super) async fn verify_blocking(password: String, hash: String) -> AppResult<bool> {
    run_hashing(move || verify_password(&password, &hash)).await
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
) -> AppResult<Json<SessionResponse>> {
    if !valid_username(&body.username) || !valid_password(&body.password) {
        return Err(AppError::BadRequest(
            "username: 2 to 32 letters, digits, '_', '-' or '.'; password: 8 to 128 characters"
                .into(),
        ));
    }
    crate::system::refuse_reserved(&body.username)?;
    let settings = instance::settings(&state.db.pool).await?;
    let invite_code = match settings.registration_mode {
        RegistrationMode::Open => {
            let recent = users::created_within(&state.db.pool, REGISTRATION_WINDOW_SECS).await?;
            if recent >= OPEN_REGISTRATIONS_PER_HOUR {
                return Err(AppError::TooManyRequests);
            }
            None
        }
        RegistrationMode::Closed => return Err(AppError::Forbidden),
        RegistrationMode::InviteOnly => Some(
            body.invite_code
                .as_deref()
                .map(str::trim)
                .filter(|code| !code.is_empty() && code.len() <= INVITE_CODE_MAX_CHARS)
                .ok_or(AppError::Forbidden)?
                .to_string(),
        ),
    };
    if users::find_by_username(&state.db.pool, &body.username)
        .await?
        .is_some()
    {
        return Err(AppError::BadRequest("username already taken".into()));
    }
    let id = state.next_id().await;
    let hash = hash_blocking(body.password).await?;
    match invite_code {
        Some(code) => {
            let registered = instance::register_with_invite(
                &state.db.pool,
                &code,
                id,
                &body.username,
                &hash,
                AppState::now_secs() as i64,
            )
            .await?;
            if !registered {
                return Err(AppError::Forbidden);
            }
        }
        None => users::insert(&state.db.pool, id, &body.username, &hash).await?,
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
}

fn presented_device(raw: Option<&str>) -> Option<&str> {
    raw.map(str::trim).filter(|token| {
        token.len() == DEVICE_TOKEN_CHARS && token.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

pub fn untrusted_login_key(username: &str) -> String {
    format!("login:{}", username.to_lowercase())
}

pub fn device_login_key(token: &str) -> String {
    format!("login-device:{}", sessions::token_hash(token))
}

pub async fn login(
    State(state): State<AppState>,
    context: SessionContext,
    Json(body): Json<LoginRequest>,
) -> AppResult<Json<SessionResponse>> {
    if !valid_username(&body.username) {
        return Err(AppError::Unauthorized);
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
    let key = match device.filter(|_| trusted) {
        Some(token) => device_login_key(token),
        None => untrusted_login_key(&body.username),
    };
    let locked = throttle::hits(pool, &key, now, LOGIN_WINDOW_SECS).await? >= LOGIN_FAILURES;
    let (user, hash) = match found {
        Some((user, hash)) => (Some(user), hash),
        None => (None, dummy_hash().await?),
    };
    let valid = verify_blocking(body.password, hash).await?;
    let Some(user) = user.filter(|_| valid) else {
        throttle::record(pool, &key, now, LOGIN_WINDOW_SECS).await?;
        return Err(if locked {
            AppError::TooManyRequests
        } else {
            AppError::Unauthorized
        });
    };
    if rcord_db::repos::applications::is_bot(pool, user.id).await? {
        return Err(AppError::Unauthorized);
    }
    super::security::require_second_factor(&state, user.id, body.totp_code.as_deref()).await?;
    let usable = instance::account(pool, user.id)
        .await?
        .is_some_and(|flags| !flags.is_disabled && !flags.deleted);
    if !usable {
        return Err(AppError::Forbidden);
    }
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
    let issued = issue_session(&state, user, &context, Some(device_token)).await?;
    if !trusted || !known_address {
        crate::system::notify(
            &state,
            user_id,
            crate::system::Notice::NewLogin {
                address: context.ip_addr.clone(),
                agent: context.user_agent.clone(),
                new_device: !trusted,
            },
        );
    }
    Ok(issued)
}

pub async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
    _user: AuthUser,
) -> AppResult<&'static str> {
    if let Some(token) = bearer(&headers) {
        sessions::revoke(&state.db.pool, token).await?;
    }
    Ok("ok")
}

async fn issue_session(
    state: &AppState,
    user: User,
    context: &SessionContext,
    device_token: Option<String>,
) -> AppResult<Json<SessionResponse>> {
    let token = generate_token();
    let now = AppState::now_secs() as i64;
    let id = state.next_id().await;
    sessions::insert(
        &state.db.pool,
        &sessions::NewSession {
            id,
            token: &token,
            user_id: user.id,
            user_agent: context.user_agent.as_deref(),
            ip_addr: context.ip_addr.as_deref(),
            created_at: now,
            expires_at: now.saturating_add(state.config.session_ttl_secs),
        },
    )
    .await?;
    Ok(Json(SessionResponse {
        token,
        user,
        device_token,
    }))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
}
