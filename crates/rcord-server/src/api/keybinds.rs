use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::keybinds;
use rcord_proto::voice_pro::{
    validated_keybinds, KeybindSet, UpdateKeybindsRequest, KEYBIND_CONFLICT_CODE,
    USER_KEYBINDS_UPDATE,
};
use rcord_proto::ProtoError;
use std::time::Duration;

const SAVE_LIMIT: u32 = 30;
const SAVE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/users/@me/keybinds", get(show).put(replace))
}

pub async fn show(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<KeybindSet>> {
    Ok(Json(keybinds::get(&state.db.pool, user.id).await?))
}

pub async fn replace(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<UpdateKeybindsRequest>,
) -> AppResult<Json<KeybindSet>> {
    state.throttle(&format!("keybinds:{}", user.id), SAVE_LIMIT, SAVE_WINDOW)?;
    let listed = validated_keybinds(body.keybinds).map_err(|issue| {
        if issue.is_conflict() {
            AppError::Proto(ProtoError::new(KEYBIND_CONFLICT_CODE, issue.reason()))
        } else {
            AppError::BadRequest(issue.reason())
        }
    })?;
    let saved = keybinds::replace(
        &state.db.pool,
        user.id,
        &listed,
        i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX),
    )
    .await?;
    let _ = state.events.send(GatewayEvent::user(
        user.id,
        USER_KEYBINDS_UPDATE,
        GatewayEvent::payload(&saved),
    ));
    Ok(Json(saved))
}
