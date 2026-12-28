use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::calls;
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::friends::{self, RequestOutcome};
use rcord_db::repos::{guilds, ignores, preferences, users};
use rcord_proto::gateway::PresenceStatus;
use rcord_proto::ids::UserId;
use rcord_proto::rest::User;
use rcord_proto::social::{
    FriendRequest, FriendUpdateEvent, Relationship, RelationshipKind, FRIEND_UPDATE,
};
use std::time::Duration;

const REQUEST_LIMIT: u32 = 20;
const REQUEST_WINDOW: Duration = Duration::from_secs(600);
const CHANGE_LIMIT: u32 = 60;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);

fn visible_status(user_id: UserId, kind: Option<RelationshipKind>) -> Option<PresenceStatus> {
    (kind == Some(RelationshipKind::Friend)).then(|| presence::visible(user_id))
}

fn notify(state: &AppState, recipient: UserId, other: &User, kind: Option<RelationshipKind>) {
    let payload = FriendUpdateEvent {
        user: other.clone(),
        kind,
        status: visible_status(other.id, kind),
    };
    let _ = state.events.send(GatewayEvent::user(
        recipient,
        FRIEND_UPDATE,
        serde_json::to_value(&payload).unwrap_or_default(),
    ));
    if kind != Some(RelationshipKind::Friend) {
        return;
    }
    let view = presence::view(other.id, presence::Viewer::Friend, presence::now_secs());
    if view.custom_status.is_some() || !view.activities.is_empty() {
        let _ = state.events.send(GatewayEvent::new(
            crate::gateway::dispatcher::Scope::User(recipient),
            presence::update_frame(other.id, None, view),
        ));
    }
}

fn relationship(user: User, kind: RelationshipKind) -> Relationship {
    let status = visible_status(user.id, Some(kind));
    Relationship {
        user,
        kind,
        status,
        nickname: None,
    }
}

async fn befriended(state: &AppState, one: UserId, other: UserId) -> AppResult<bool> {
    let kind = friends::kind(&state.db.pool, one, other).await?;
    Ok(kind == Some(RelationshipKind::Friend))
}

async fn part(state: &AppState, one: UserId, other: UserId) {
    presence::end_friendship(state, one, other).await;
    presence::end_friendship(state, other, one).await;
}

async fn known_user(state: &AppState, user_id: UserId) -> AppResult<User> {
    users::find_by_id(&state.db.pool, user_id)
        .await?
        .ok_or(AppError::NotFound)
}

async fn requested_user(state: &AppState, body: &FriendRequest) -> AppResult<User> {
    let username = body.username.as_deref().map(str::trim).unwrap_or_default();
    let found = match body.user_id {
        Some(user_id) => users::find_by_id(&state.db.pool, user_id).await?,
        None if !username.is_empty() => users::find_by_username(&state.db.pool, username)
            .await?
            .map(|(user, _)| user),
        None => {
            return Err(AppError::BadRequest(
                "username or user_id is required".into(),
            ))
        }
    };
    found.ok_or(AppError::NotFound)
}

fn throttle_changes(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("friend-change:{user_id}"),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/friends", get(list).post(request))
        .route("/friends/{user_id}", put(accept).delete(remove))
        .route("/friends/{user_id}/block", put(block))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<Relationship>>> {
    let listed = friends::list(&state.db.pool, user.id).await?;
    let nicknames: std::collections::HashMap<UserId, String> =
        friends::nicknames(&state.db.pool, user.id)
            .await?
            .into_iter()
            .collect();
    let ignored = ignores::ids(&state.db.pool, user.id).await?;
    Ok(Json(
        listed
            .into_iter()
            .filter(|(other, kind)| {
                *kind != RelationshipKind::PendingIn || !ignored.contains(&other.id)
            })
            .map(|(other, kind)| {
                let nickname = nicknames.get(&other.id).cloned();
                Relationship {
                    nickname,
                    ..relationship(other, kind)
                }
            })
            .collect(),
    ))
}

pub async fn request(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<FriendRequest>,
) -> AppResult<Json<Relationship>> {
    state.throttle(
        &format!("friend-request:{}", user.id),
        REQUEST_LIMIT,
        REQUEST_WINDOW,
    )?;
    let target = requested_user(&state, &body).await?;
    if target.system {
        return Err(crate::system::locked());
    }
    if rcord_db::repos::applications::is_bot(&state.db.pool, target.id).await? {
        return Err(super::applications::bot_peer_refused());
    }
    if target.id == user.id {
        return Err(AppError::BadRequest(
            "you cannot send a friend request to yourself".into(),
        ));
    }
    let me = known_user(&state, user.id).await?;
    if friends::kind(&state.db.pool, user.id, target.id)
        .await?
        .is_none()
    {
        let (_, admitted) = preferences::privacy(&state.db.pool, target.id).await?;
        let shares_guild = guilds::share_guild(&state.db.pool, user.id, target.id).await?;
        if !admitted.admits(shares_guild) {
            return Err(AppError::Forbidden);
        }
    }
    let kind = match friends::request(&state.db.pool, user.id, target.id).await? {
        RequestOutcome::Requested => {
            notify(&state, user.id, &target, Some(RelationshipKind::PendingOut));
            notify(&state, target.id, &me, Some(RelationshipKind::PendingIn));
            RelationshipKind::PendingOut
        }
        RequestOutcome::Accepted => {
            notify(&state, user.id, &target, Some(RelationshipKind::Friend));
            notify(&state, target.id, &me, Some(RelationshipKind::Friend));
            super::message_requests::befriended(&state, user.id, target.id).await?;
            super::family::befriended(&state, user.id, target.id).await;
            RelationshipKind::Friend
        }
        RequestOutcome::AlreadyPending => RelationshipKind::PendingOut,
        RequestOutcome::AlreadyFriends => RelationshipKind::Friend,
        RequestOutcome::BlockedByCaller => {
            return Err(AppError::BadRequest(
                "unblock this user before sending a friend request".into(),
            ))
        }
        RequestOutcome::Refused => return Err(AppError::Forbidden),
        RequestOutcome::LimitReached => {
            return Err(AppError::BadRequest(
                "relationship limit reached for one of the two users".into(),
            ))
        }
    };
    Ok(Json(relationship(target, kind)))
}

pub async fn accept(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target_id): Path<u64>,
) -> AppResult<Json<Relationship>> {
    throttle_changes(&state, user.id)?;
    let target = known_user(&state, UserId::from_u64(target_id)).await?;
    if !friends::accept(&state.db.pool, user.id, target.id).await? {
        return Err(AppError::NotFound);
    }
    let me = known_user(&state, user.id).await?;
    notify(&state, user.id, &target, Some(RelationshipKind::Friend));
    notify(&state, target.id, &me, Some(RelationshipKind::Friend));
    super::message_requests::befriended(&state, user.id, target.id).await?;
    super::family::befriended(&state, user.id, target.id).await;
    Ok(Json(relationship(target, RelationshipKind::Friend)))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target_id): Path<u64>,
) -> AppResult<&'static str> {
    throttle_changes(&state, user.id)?;
    let target = known_user(&state, UserId::from_u64(target_id)).await?;
    let friendly = befriended(&state, user.id, target.id).await?;
    let removal = friends::remove(&state.db.pool, user.id, target.id)
        .await?
        .ok_or(AppError::NotFound)?;
    notify(&state, user.id, &target, None);
    if removal.mirrored {
        let me = known_user(&state, user.id).await?;
        notify(&state, target.id, &me, None);
    }
    if friendly {
        part(&state, user.id, target.id).await;
    }
    super::close_friends::announce_all(&state, &removal.severed).await;
    super::online_alerts::announce_all(&state, &removal.alerts_severed).await;
    Ok("ok")
}

pub async fn block(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target_id): Path<u64>,
) -> AppResult<Json<Relationship>> {
    throttle_changes(&state, user.id)?;
    let target = known_user(&state, UserId::from_u64(target_id)).await?;
    if target.system {
        return Err(crate::system::locked());
    }
    if target.id == user.id {
        return Err(AppError::BadRequest("you cannot block yourself".into()));
    }
    let friendly = befriended(&state, user.id, target.id).await?;
    let shared = rcord_db::repos::dms::direct_ids(&state.db.pool, user.id, target.id).await?;
    let blocking = Change::of(&state, Mark::Calls(user.id, target.id))
        .write(friends::block(&state.db.pool, user.id, target.id))
        .await?;
    calls::sever(&state, user.id, target.id);
    crate::gateway::activities::sever(&state, user.id, target.id);
    for direct in shared {
        for member in [user.id, target.id] {
            crate::gateway::voice_state::leave_call(&state, direct, member);
            crate::gateway::whiteboard::evict(&state, direct, member);
            crate::gateway::activities::evict(&state, direct, member);
        }
    }
    notify(&state, user.id, &target, Some(RelationshipKind::Blocked));
    super::close_friends::announce_all(&state, &blocking.severed).await;
    super::online_alerts::announce_all(&state, &blocking.alerts_severed).await;
    if blocking.mirrored {
        let me = known_user(&state, user.id).await?;
        notify(&state, target.id, &me, None);
    }
    if friendly {
        part(&state, user.id, target.id).await;
    }
    Ok(Json(relationship(target, RelationshipKind::Blocked)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presence_is_only_attached_to_confirmed_friends() {
        let stranger = UserId::from_u64(43_001);
        assert_eq!(visible_status(stranger, None), None);
        assert_eq!(
            visible_status(stranger, Some(RelationshipKind::PendingIn)),
            None
        );
        assert_eq!(
            visible_status(stranger, Some(RelationshipKind::Blocked)),
            None
        );
        assert_eq!(
            visible_status(stranger, Some(RelationshipKind::Friend)),
            Some(PresenceStatus::Offline)
        );
    }
}
