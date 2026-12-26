use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_common::time::unix_now_secs;
use rcord_db::repos::ignores::{self, IgnoreOutcome};
use rcord_db::repos::users;
use rcord_proto::ids::UserId;
use rcord_proto::ignores::{IgnoredUser, IgnoresUpdateEvent, IGNORES_MAX, USER_IGNORES_UPDATE};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 60;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/ignores", get(list))
        .route("/users/@me/ignores/{target_id}", put(add).delete(remove))
}

async fn announce(state: &AppState, user_id: UserId) -> AppResult<Vec<UserId>> {
    let ignored_user_ids = ignores::ids(&state.db.pool, user_id).await?;
    let payload = IgnoresUpdateEvent {
        ignored_user_ids: ignored_user_ids.clone(),
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        USER_IGNORES_UPDATE,
        GatewayEvent::payload(&payload),
    ));
    Ok(ignored_user_ids)
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("ignore-change:{user_id}"),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<IgnoredUser>>> {
    Ok(Json(ignores::list(&state.db.pool, user.id).await?))
}

pub async fn add(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target_id): Path<u64>,
) -> AppResult<Json<Vec<UserId>>> {
    throttle(&state, user.id)?;
    let target = users::find_by_id(&state.db.pool, UserId::from_u64(target_id))
        .await?
        .ok_or(AppError::NotFound)?;
    if target.system {
        return Err(crate::system::locked());
    }
    if target.id == user.id {
        return Err(AppError::BadRequest("you cannot ignore yourself".into()));
    }
    match ignores::add(&state.db.pool, user.id, target.id, unix_now_secs() as i64).await? {
        IgnoreOutcome::Ignored => Ok(Json(announce(&state, user.id).await?)),
        IgnoreOutcome::AlreadyIgnored => Ok(Json(ignores::ids(&state.db.pool, user.id).await?)),
        IgnoreOutcome::LimitReached => Err(AppError::BadRequest(format!(
            "ignored people are limited to {IGNORES_MAX}"
        ))),
    }
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target_id): Path<u64>,
) -> AppResult<Json<Vec<UserId>>> {
    throttle(&state, user.id)?;
    if ignores::remove(&state.db.pool, user.id, UserId::from_u64(target_id)).await? {
        Ok(Json(announce(&state, user.id).await?))
    } else {
        Ok(Json(ignores::ids(&state.db.pool, user.id).await?))
    }
}
