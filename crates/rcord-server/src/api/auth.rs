use crate::auth::password::{hash_password, verify_password};
use crate::auth::session::SessionContext;
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::State;
use axum::http::header::AUTHORIZATION;
use axum::http::HeaderMap;
use axum::Json;
use rcord_db::repos::{instance, sessions, users};
use rcord_proto::admin::RegistrationMode;
use rcord_proto::rest::{LoginRequest, RegisterRequest, SessionResponse, User};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::sync::Semaphore;

const USERNAME_MIN_CHARS: usize = 2;
const USERNAME_MAX_CHARS: usize = 32;
const PASSWORD_MIN_CHARS: usize = 8;
const PASSWORD_MAX_CHARS: usize = 128;
const LOGIN_ATTEMPTS: u32 = 10;
const LOGIN_WINDOW: Duration = Duration::from_secs(300);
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
    let settings = instance::settings(&state.db.pool).await?;
    let invite_code = match settings.registration_mode {
        RegistrationMode::Open => None,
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
    issue_session(&state, User::named(id, body.username), &context).await
}

pub async fn login(
    State(state): State<AppState>,
    context: SessionContext,
    Json(body): Json<LoginRequest>,
) -> AppResult<Json<SessionResponse>> {
    if !valid_username(&body.username) {
        return Err(AppError::Unauthorized);
    }
    let key = format!("login:{}", body.username.to_lowercase());
    state.throttle(&key, LOGIN_ATTEMPTS, LOGIN_WINDOW)?;
    let found = users::find_by_username(&state.db.pool, &body.username).await?;
    let (user, hash) = match found {
        Some((user, hash)) => (Some(user), hash),
        None => (None, dummy_hash().await?),
    };
    let valid = verify_blocking(body.password, hash).await?;
    match user {
        Some(user) if valid => {
            super::security::require_second_factor(&state, user.id, body.totp_code.as_deref())
                .await?;
            let usable = instance::account(&state.db.pool, user.id)
                .await?
                .is_some_and(|flags| !flags.is_disabled && !flags.deleted);
            if !usable {
                return Err(AppError::Forbidden);
            }
            issue_session(&state, user, &context).await
        }
        _ => Err(AppError::Unauthorized),
    }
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
    Ok(Json(SessionResponse { token, user }))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
}
