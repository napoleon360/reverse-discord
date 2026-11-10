use crate::auth::AuthUser;
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::State;

pub async fn placeholder(
    State(_state): State<AppState>,
    _user: AuthUser,
) -> Result<&'static str, AppError> {
    Err(AppError::BadRequest("attachments ship in V2".into()))
}
