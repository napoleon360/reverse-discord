use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::activity_log;
use crate::gateway::presence::{self, ActivityOutcome, Viewer};
use crate::state::AppState;
use axum::extract::State;
use axum::routing::put;
use axum::{Json, Router};
use rcord_common::time::unix_now_ms;
use rcord_db::repos::users;
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::ids::{SessionId, UserId};
use rcord_proto::presence::{
    validated_activities, validated_custom_status, PresenceIssue, PresenceView, StatusUpdateRequest,
};
use std::time::Duration;

pub const STATUS_LIMIT: u32 = 10;
pub const STATUS_WINDOW: Duration = Duration::from_secs(60);
pub const ACTIVITY_LIMIT: u32 = 12;
pub const ACTIVITY_WINDOW: Duration = Duration::from_secs(10);

pub fn routes() -> Router<AppState> {
    Router::new().route("/users/@me/status", put(update))
}

fn refused(issue: PresenceIssue) -> AppError {
    AppError::BadRequest(issue.message())
}

pub fn throttle_key(user_id: UserId, request: &StatusUpdateRequest) -> (String, u32, Duration) {
    if request.only_activities() {
        (
            format!("activity:{user_id}"),
            ACTIVITY_LIMIT,
            ACTIVITY_WINDOW,
        )
    } else {
        (format!("status:{user_id}"), STATUS_LIMIT, STATUS_WINDOW)
    }
}

async fn own_view(state: &AppState, user_id: UserId, now: i64) -> AppResult<PresenceView> {
    if presence::is_connected(user_id) {
        return Ok(presence::view(user_id, Viewer::Owner, now));
    }
    let pool = &state.db.pool;
    let stored = users::custom_status(pool, user_id).await?;
    Ok(PresenceView {
        status: users::presence_status(pool, user_id).await?,
        custom_status: rcord_proto::presence::CustomStatus::shown_at(stored.as_ref(), now),
        activities: Vec::new(),
    })
}

pub async fn apply(
    state: &AppState,
    user_id: UserId,
    seat: SessionId,
    request: StatusUpdateRequest,
) -> AppResult<PresenceView> {
    let now = presence::now_secs();
    let now_ms = i64::try_from(unix_now_ms()).unwrap_or(i64::MAX);
    let custom = request
        .custom_status
        .as_ref()
        .map(|raw| validated_custom_status(raw.as_ref(), now))
        .transpose()
        .map_err(refused)?;
    let activities = request
        .activities
        .as_deref()
        .map(|list| validated_activities(list, now_ms))
        .transpose()
        .map_err(refused)?;
    if activities.is_some() && !presence::seat_connected(user_id, seat) {
        return Err(AppError::BadRequest(
            "activities can only be shared while this session is connected to the gateway".into(),
        ));
    }
    let pool = &state.db.pool;
    let mut changed = false;
    if let Some(status) = request.status {
        let before = presence::visible(user_id);
        users::set_presence_status(pool, user_id, status).await?;
        let switched = presence::set_status(user_id, status);
        changed |= switched;
        if switched && status == PresenceStatus::Offline {
            crate::online_alerts::departed(state, user_id);
        } else if switched && before == PresenceStatus::Offline {
            crate::online_alerts::arrived(state, user_id);
        }
        if status == PresenceStatus::Offline {
            activity_log::persist(state, user_id, activity_log::close_user(user_id, now)).await;
        }
    }
    if let Some(custom) = custom {
        let before = users::custom_status(pool, user_id).await?;
        if !users::set_custom_status(pool, user_id, custom.as_ref()).await? {
            return Err(AppError::NotFound);
        }
        changed |= presence::set_custom(user_id, custom.clone());
        let text_before = before.and_then(|kept| kept.text);
        let text_after = custom.and_then(|kept| kept.text);
        if text_before != text_after {
            if let Some(user) = users::find_by_id(pool, user_id).await? {
                super::users::announce_profile(state, &user).await?;
            }
        }
    }
    if let Some(list) = activities {
        let outcome =
            presence::set_activities(user_id, seat, list.clone(), request.activities_in_guilds);
        changed |= outcome == ActivityOutcome::Changed;
        if matches!(outcome, ActivityOutcome::Changed | ActivityOutcome::Hidden) {
            let shown = if outcome == ActivityOutcome::Hidden {
                &[][..]
            } else {
                &list[..]
            };
            let ended =
                activity_log::observe(user_id, seat, shown, request.activities_in_guilds, now);
            activity_log::persist(state, user_id, ended).await;
        }
    }
    if changed {
        presence::broadcast(state, user_id).await;
    }
    own_view(state, user_id, now).await
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<StatusUpdateRequest>,
) -> AppResult<Json<PresenceView>> {
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "give status, custom_status or activities".into(),
        ));
    }
    let (key, limit, window) = throttle_key(user.id, &body);
    state.throttle(&key, limit, window)?;
    Ok(Json(apply(&state, user.id, user.session_id, body).await?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::presence::{ActivityKind, UserActivity};

    #[test]
    fn activity_only_updates_get_their_own_bucket() {
        let user = UserId::from_u64(5);
        let activities = StatusUpdateRequest {
            activities: Some(vec![UserActivity::named(ActivityKind::Playing, "Hades")]),
            ..StatusUpdateRequest::default()
        };
        let (key, limit, window) = throttle_key(user, &activities);
        assert_eq!(key, "activity:5");
        assert_eq!((limit, window), (ACTIVITY_LIMIT, ACTIVITY_WINDOW));
        let mixed = StatusUpdateRequest {
            status: Some(PresenceStatus::Dnd),
            ..activities
        };
        assert_eq!(throttle_key(user, &mixed).0, "status:5");
        assert_eq!(
            throttle_key(user, &StatusUpdateRequest::default()).0,
            "status:5"
        );
    }
}
