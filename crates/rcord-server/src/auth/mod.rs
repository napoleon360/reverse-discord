pub mod code;
pub mod oauth;
pub mod password;
pub mod session;
pub mod totp;
pub mod vault;

use crate::error::AppError;
use crate::state::AppState;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use rcord_db::repos::{applications, sessions};
use rcord_proto::application::{bot_token_of, BOT_REST_LIMIT, BOT_REST_WINDOW_SECS};
use rcord_proto::ids::{ApplicationId, SessionId, UserId};
use std::time::Duration;

pub const ACTIVITY_INTERVAL_SECS: i64 = 60;

#[derive(Clone, Copy)]
pub struct AuthUser {
    pub id: UserId,
    pub session_id: SessionId,
    pub sudo_until: Option<i64>,
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(AppError::Unauthorized)?;
        let token = header
            .strip_prefix("Bearer ")
            .ok_or(AppError::Unauthorized)?;
        if let Some(refusal) = oauth::refusal(state, token).await? {
            return Err(refusal);
        }
        let session = sessions::authenticate(&state.db.pool, token)
            .await?
            .ok_or(AppError::Unauthorized)?;
        record_activity(state, session.session_id, session.last_seen_at).await;
        Ok(AuthUser {
            id: session.user_id,
            session_id: session.session_id,
            sudo_until: session.sudo_until,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Caller {
    pub id: UserId,
    pub application_id: Option<ApplicationId>,
}

impl Caller {
    pub const fn is_bot(&self) -> bool {
        self.application_id.is_some()
    }
}

pub fn bot_rest_key(bot_user_id: UserId) -> String {
    format!("bot-rest:{bot_user_id}")
}

pub fn throttle_bot(state: &AppState, bot_user_id: UserId) -> Result<(), AppError> {
    state.throttle(
        &bot_rest_key(bot_user_id),
        BOT_REST_LIMIT,
        Duration::from_secs(BOT_REST_WINDOW_SECS),
    )
}

pub async fn authenticate_bot(
    state: &AppState,
    token: &str,
) -> Result<Option<applications::BotAuth>, AppError> {
    Ok(applications::authenticate(&state.db.pool, &sessions::token_hash(token)).await?)
}

impl FromRequestParts<AppState> for Caller {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let header = parts
            .headers
            .get(axum::http::header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .ok_or(AppError::Unauthorized)?;
        if let Some(token) = bot_token_of(header) {
            let bot = authenticate_bot(state, token)
                .await?
                .ok_or(AppError::Unauthorized)?;
            throttle_bot(state, bot.bot_user_id)?;
            return Ok(Caller {
                id: bot.bot_user_id,
                application_id: Some(bot.application_id),
            });
        }
        let human = AuthUser::from_request_parts(parts, state).await?;
        Ok(Caller {
            id: human.id,
            application_id: None,
        })
    }
}

pub async fn record_activity(state: &AppState, session_id: SessionId, last_seen_at: i64) {
    let now = AppState::now_secs() as i64;
    let stale_before = now - ACTIVITY_INTERVAL_SECS;
    if last_seen_at >= stale_before {
        return;
    }
    if let Err(error) = sessions::touch(&state.db.pool, session_id, now, stale_before).await {
        tracing::debug!(%error, "session activity not recorded");
    }
}

pub fn generate_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}
