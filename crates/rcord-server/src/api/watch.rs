use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::voice_state::VoiceState;
use crate::gateway::watch::{self, WatchRefusal};
use crate::state::AppState;
use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use rcord_common::time::unix_now_ms;
use rcord_proto::ids::UserId;
use rcord_proto::watch::{WatchCommand, WatchStateEvent, WATCH_IN_VOICE};
use std::time::Duration;

const COMMAND_LIMIT: u32 = 40;
const COMMAND_WINDOW: Duration = Duration::from_secs(10);

pub fn routes() -> Router<AppState> {
    Router::new().route("/voice/watch", get(show).post(command))
}

fn refused(refusal: WatchRefusal) -> AppError {
    match refusal {
        WatchRefusal::NotController | WatchRefusal::NotHost => AppError::Forbidden,
        WatchRefusal::NoSession => AppError::NotFound,
        other => AppError::BadRequest(other.message().into()),
    }
}

async fn in_voice(state: &AppState, user_id: UserId) -> AppResult<VoiceState> {
    let current = state
        .voice
        .get(user_id)
        .ok_or_else(|| AppError::BadRequest(WATCH_IN_VOICE.into()))?;
    crate::api::voice::require_call_access(state, &current, user_id).await?;
    Ok(current)
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<WatchStateEvent>> {
    let current = in_voice(&state, user.id).await?;
    Ok(Json(watch::event(
        current.channel_id,
        current.guild_id,
        state.voice.watch_of(current.channel_id),
    )))
}

pub async fn command(
    State(state): State<AppState>,
    user: AuthUser,
    Json(command): Json<WatchCommand>,
) -> AppResult<Json<WatchStateEvent>> {
    state.throttle(&format!("watch:{}", user.id), COMMAND_LIMIT, COMMAND_WINDOW)?;
    in_voice(&state, user.id).await?;
    let outcome = state
        .voice
        .command_watch(user.id, &command, unix_now_ms())
        .map_err(refused)?;
    let payload = watch::event(
        outcome.scope.channel_id,
        outcome.scope.guild_id,
        outcome.state,
    );
    if outcome.changed {
        watch::broadcast(&state, &outcome.members, &payload);
    }
    Ok(Json(payload))
}
