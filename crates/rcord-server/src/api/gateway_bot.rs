use crate::auth::Caller;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::State;
use axum::http::header::CACHE_CONTROL;
use axum::response::IntoResponse;
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::applications;
use rcord_proto::sharding::{recommended_shards, GatewayBot, GATEWAY_PATH};
use std::time::Instant;

pub fn routes() -> Router<AppState> {
    Router::new().route("/gateway/bot", get(show))
}

async fn show(State(state): State<AppState>, caller: Caller) -> AppResult<impl IntoResponse> {
    let application_id = caller.application_id.ok_or(AppError::Forbidden)?;
    let joined = applications::guild_count(&state.db.pool, caller.id).await?;
    let advice = GatewayBot {
        url: GATEWAY_PATH.into(),
        shards: recommended_shards(joined.unsigned_abs(), state.bots.max_shards()),
        session_start_limit: state.bots.start_limit(application_id, Instant::now()),
    };
    Ok(([(CACHE_CONTROL, "no-store")], Json(advice)))
}
