use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_common::time::unix_now_secs;
use rcord_db::repos::online_alerts::{self, WatchOutcome};
use rcord_db::repos::users;
use rcord_proto::ids::UserId;
use rcord_proto::summaries::{OnlineAlertsUpdateEvent, ONLINE_ALERTS_MAX, ONLINE_ALERTS_UPDATE};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 60;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/online-alerts", get(list))
        .route(
            "/users/@me/online-alerts/{user_id}",
            put(add).delete(remove),
        )
}

pub async fn announce(state: &AppState, user_id: UserId) -> AppResult<Vec<UserId>> {
    let online_alerts = online_alerts::list(&state.db.pool, user_id).await?;
    let payload = OnlineAlertsUpdateEvent {
        online_alerts: online_alerts.clone(),
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        ONLINE_ALERTS_UPDATE,
        GatewayEvent::payload(&payload),
    ));
    Ok(online_alerts)
}

pub async fn announce_all(state: &AppState, owners: &[UserId]) {
    for owner in owners {
        let _ = announce(state, *owner).await;
    }
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("online-alert-change:{user_id}"),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )
}

async fn known_user(state: &AppState, target_id: u64) -> AppResult<UserId> {
    let target = UserId::from_u64(target_id);
    users::find_by_id(&state.db.pool, target)
        .await?
        .map(|user| user.id)
        .ok_or(AppError::NotFound)
}

pub async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<UserId>>> {
    Ok(Json(online_alerts::list(&state.db.pool, user.id).await?))
}

pub async fn add(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target_id): Path<u64>,
) -> AppResult<Json<Vec<UserId>>> {
    throttle(&state, user.id)?;
    let target = known_user(&state, target_id).await?;
    if target == user.id {
        return Err(AppError::BadRequest(
            "you cannot be alerted about your own connection".into(),
        ));
    }
    match online_alerts::add(&state.db.pool, user.id, target, unix_now_secs() as i64).await? {
        WatchOutcome::Added => Ok(Json(announce(&state, user.id).await?)),
        WatchOutcome::AlreadyWatched => {
            Ok(Json(online_alerts::list(&state.db.pool, user.id).await?))
        }
        WatchOutcome::NotFriend => Err(AppError::BadRequest(
            "online alerts are only available for accepted friends".into(),
        )),
        WatchOutcome::LimitReached => Err(AppError::BadRequest(format!(
            "online alerts are limited to {ONLINE_ALERTS_MAX} friends"
        ))),
    }
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target_id): Path<u64>,
) -> AppResult<Json<Vec<UserId>>> {
    throttle(&state, user.id)?;
    let target = known_user(&state, target_id).await?;
    if online_alerts::remove(&state.db.pool, user.id, target).await? {
        Ok(Json(announce(&state, user.id).await?))
    } else {
        Ok(Json(online_alerts::list(&state.db.pool, user.id).await?))
    }
}
