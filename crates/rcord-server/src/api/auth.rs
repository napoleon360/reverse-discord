use crate::auth::password::{hash_password, verify_password};
use crate::auth::{generate_token, session_expiry, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::State;
use axum::http::header::AUTHORIZATION;
use axum::http::HeaderMap;
use axum::Json;
use rcord_db::repos::{sessions, users};
use rcord_proto::rest::{LoginRequest, RegisterRequest, SessionResponse};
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

async fn hash_blocking(password: String) -> AppResult<String> {
    Ok(run_hashing(move || hash_password(&password)).await??)
}

async fn verify_blocking(password: String, hash: String) -> AppResult<bool> {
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
    Json(body): Json<RegisterRequest>,
) -> AppResult<Json<SessionResponse>> {
    if !valid_username(&body.username) || !valid_password(&body.password) {
        return Err(AppError::BadRequest(
            "username: 2 to 32 letters, digits, '_', '-' or '.'; password: 8 to 128 characters"
                .into(),
        ));
    }
    if users::find_by_username(&state.db.pool, &body.username)
        .await?
        .is_some()
    {
        return Err(AppError::BadRequest("username already taken".into()));
    }
    let id = state.next_id().await;
    let hash = hash_blocking(body.password).await?;
    users::insert(&state.db.pool, id, &body.username, &hash).await?;
    issue_session(&state, id, &body.username).await
}

pub async fn login(
    State(state): State<AppState>,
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
        Some(user) if valid => issue_session(&state, user.id, &user.username).await,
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
    user_id: rcord_proto::ids::UserId,
    username: &str,
) -> AppResult<Json<SessionResponse>> {
    let token = generate_token();
    let expires = session_expiry(state.config.session_ttl_secs);
    sessions::insert(&state.db.pool, &token, user_id, &expires).await?;
    Ok(Json(SessionResponse {
        token,
        user: rcord_proto::rest::User {
            id: user_id,
            username: username.to_string(),
            display_name: None,
            avatar_url: None,
        },
    }))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
}
