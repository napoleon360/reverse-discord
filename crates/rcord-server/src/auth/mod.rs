pub mod password;
pub mod session;

use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use rcord_db::repos::sessions;
use rcord_proto::ids::UserId;

#[derive(Clone, Copy)]
pub struct AuthUser {
    pub id: UserId,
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
        let id = sessions::user_id_for_token(&state.db.pool, token)
            .await?
            .ok_or(AppError::Unauthorized)?;
        Ok(AuthUser { id })
    }
}

pub fn generate_token() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn session_expiry(ttl_secs: i64) -> String {
    (chrono::Utc::now() + chrono::Duration::seconds(ttl_secs))
        .format("%Y-%m-%d %H:%M:%S")
        .to_string()
}

#[allow(dead_code)]
pub async fn _touch_session(state: &AppState) -> AppResult<()> {
    let _ = state;
    Ok(())
}
