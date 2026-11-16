pub mod password;
pub mod session;
pub mod totp;
pub mod vault;

use crate::error::AppError;
use crate::state::AppState;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use rcord_db::repos::sessions;
use rcord_proto::ids::{SessionId, UserId};

pub const ACTIVITY_INTERVAL_SECS: i64 = 60;

#[derive(Clone, Copy)]
pub struct AuthUser {
    pub id: UserId,
    pub session_id: SessionId,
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
        let session = sessions::authenticate(&state.db.pool, token)
            .await?
            .ok_or(AppError::Unauthorized)?;
        record_activity(state, session.session_id, session.last_seen_at).await;
        Ok(AuthUser {
            id: session.user_id,
            session_id: session.session_id,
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
