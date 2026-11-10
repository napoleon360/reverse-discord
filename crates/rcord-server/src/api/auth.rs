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

pub async fn register(
    State(state): State<AppState>,
    Json(body): Json<RegisterRequest>,
) -> AppResult<Json<SessionResponse>> {
    if body.username.len() < 2 || body.password.len() < 8 {
        return Err(AppError::BadRequest(
            "username >= 2 chars and password >= 8 chars".into(),
        ));
    }
    let id = state.next_id().await;
    let hash = hash_password(&body.password)?;
    users::insert(&state.db.pool, id, &body.username, &hash).await?;
    issue_session(&state, id, &body.username).await
}

pub async fn login(
    State(state): State<AppState>,
    Json(body): Json<LoginRequest>,
) -> AppResult<Json<SessionResponse>> {
    let (user, hash) = users::find_by_username(&state.db.pool, &body.username)
        .await?
        .ok_or(AppError::Unauthorized)?;
    if !verify_password(&body.password, &hash) {
        return Err(AppError::Unauthorized);
    }
    issue_session(&state, user.id, &user.username).await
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
