use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_common::time::unix_now_secs;
use rcord_db::repos::close_friends::{self, AddOutcome};
use rcord_db::repos::users;
use rcord_proto::ids::UserId;
use rcord_proto::social::{CloseFriendsUpdateEvent, CLOSE_FRIENDS_MAX, CLOSE_FRIENDS_UPDATE};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 60;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/close-friends", get(list))
        .route(
            "/users/@me/close-friends/{user_id}",
            put(add).delete(remove),
        )
}

pub async fn announce(state: &AppState, user_id: UserId) -> AppResult<Vec<UserId>> {
    let close_friends = close_friends::list(&state.db.pool, user_id).await?;
    let payload = CloseFriendsUpdateEvent {
        close_friends: close_friends.clone(),
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        CLOSE_FRIENDS_UPDATE,
        GatewayEvent::payload(&payload),
    ));
    Ok(close_friends)
}

pub async fn announce_all(state: &AppState, owners: &[UserId]) {
    for owner in owners {
        let _ = announce(state, *owner).await;
    }
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("close-friend-change:{user_id}"),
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
    Ok(Json(close_friends::list(&state.db.pool, user.id).await?))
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
            "you cannot add yourself to your close friends".into(),
        ));
    }
    match close_friends::add(&state.db.pool, user.id, target, unix_now_secs() as i64).await? {
        AddOutcome::Added => Ok(Json(announce(&state, user.id).await?)),
        AddOutcome::AlreadyClose => Ok(Json(close_friends::list(&state.db.pool, user.id).await?)),
        AddOutcome::NotFriend => Err(AppError::BadRequest(
            "only accepted friends can become close friends".into(),
        )),
        AddOutcome::LimitReached => Err(AppError::BadRequest(format!(
            "close friends are limited to {CLOSE_FRIENDS_MAX}"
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
    if close_friends::remove(&state.db.pool, user.id, target).await? {
        Ok(Json(announce(&state, user.id).await?))
    } else {
        Ok(Json(close_friends::list(&state.db.pool, user.id).await?))
    }
}
