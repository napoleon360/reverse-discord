use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use rcord_db::repos::dms;
use rcord_proto::social::{DmChannel, DM_UPDATE};
use std::time::Duration;

const ENSURE_LIMIT: u32 = 30;
const ENSURE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/users/@me/saved-channel", post(ensure))
}

pub async fn ensure(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<DmChannel>> {
    state.throttle(
        &format!("saved-channel:{}", user.id),
        ENSURE_LIMIT,
        ENSURE_WINDOW,
    )?;
    let new_id = state.next_id().await;
    let (id, created) = dms::ensure_saved_channel(&state.db.pool, new_id, user.id).await?;
    let channel = dms::get(&state.db.pool, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if created {
        let _ = state.events.send(GatewayEvent::user(
            user.id,
            DM_UPDATE,
            GatewayEvent::payload(&channel),
        ));
    }
    Ok(Json(channel))
}
