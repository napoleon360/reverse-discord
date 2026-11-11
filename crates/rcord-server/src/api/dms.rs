use super::guilds::validated_name;
use super::messages::{validated_content, HistoryQuery, SEND_LIMIT, SEND_WINDOW};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::{dms, friends, guilds, users};
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::social::{
    CreateDmMessageRequest, DmChannel, DmMessage, DmMessageCreateEvent, OpenDmRequest,
    RelationshipKind, DM_MESSAGE_CREATE,
};
use std::time::Duration;

const GROUP_MAX_RECIPIENTS: usize = 9;
const OPEN_LIMIT: u32 = 30;
const OPEN_WINDOW: Duration = Duration::from_secs(600);

fn distinct_recipients(requested: &[UserId], owner: UserId) -> Vec<UserId> {
    let mut recipients: Vec<UserId> = Vec::with_capacity(requested.len());
    for candidate in requested {
        if *candidate != owner && !recipients.contains(candidate) {
            recipients.push(*candidate);
        }
    }
    recipients
}

async fn recipient_channel(state: &AppState, dm_id: u64, user_id: UserId) -> AppResult<DmChannel> {
    let dm_id = ChannelId::from_u64(dm_id);
    if !dms::is_recipient(&state.db.pool, dm_id, user_id).await? {
        return Err(AppError::NotFound);
    }
    dms::get(&state.db.pool, dm_id)
        .await?
        .ok_or(AppError::NotFound)
}

async fn open_direct(state: &AppState, user_id: UserId, target_id: UserId) -> AppResult<ChannelId> {
    users::find_by_id(&state.db.pool, target_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if friends::blocked_between(&state.db.pool, user_id, target_id).await? {
        return Err(AppError::Forbidden);
    }
    let friend =
        friends::kind(&state.db.pool, user_id, target_id).await? == Some(RelationshipKind::Friend);
    if !friend && !guilds::share_guild(&state.db.pool, user_id, target_id).await? {
        return Err(AppError::Forbidden);
    }
    let new_id = state.next_id().await;
    Ok(dms::open_direct(&state.db.pool, new_id, user_id, target_id).await?)
}

async fn open_group(
    state: &AppState,
    user_id: UserId,
    recipients: &[UserId],
    name: Option<&str>,
) -> AppResult<ChannelId> {
    let name = match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => Some(validated_name(name)?),
        None => None,
    };
    let confirmed = friends::count_friends_among(&state.db.pool, user_id, recipients).await?;
    if confirmed != recipients.len() as i64 {
        return Err(AppError::Forbidden);
    }
    let mut members = Vec::with_capacity(recipients.len() + 1);
    members.push(user_id);
    members.extend_from_slice(recipients);
    let id = state.next_id().await;
    dms::create_group(&state.db.pool, id, name.as_deref(), &members).await?;
    Ok(id)
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/dms", get(list).post(open))
        .route("/dms/{dm_id}", get(show))
        .route("/dms/{dm_id}/messages", get(history).post(send))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<DmChannel>>> {
    Ok(Json(dms::list_for_user(&state.db.pool, user.id).await?))
}

pub async fn open(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<OpenDmRequest>,
) -> AppResult<Json<DmChannel>> {
    let recipients = distinct_recipients(&body.recipient_ids, user.id);
    if recipients.is_empty() || recipients.len() > GROUP_MAX_RECIPIENTS {
        return Err(AppError::BadRequest(format!(
            "recipient_ids must name between 1 and {GROUP_MAX_RECIPIENTS} other users"
        )));
    }
    state.throttle(&format!("dm-open:{}", user.id), OPEN_LIMIT, OPEN_WINDOW)?;
    let dm_id = match recipients.as_slice() {
        [target_id] => open_direct(&state, user.id, *target_id).await?,
        _ => open_group(&state, user.id, &recipients, body.name.as_deref()).await?,
    };
    let channel = dms::get(&state.db.pool, dm_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(channel))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<DmChannel>> {
    Ok(Json(recipient_channel(&state, dm_id, user.id).await?))
}

pub async fn history(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
    Query(query): Query<HistoryQuery>,
) -> AppResult<Json<Vec<DmMessage>>> {
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let before = query.before.map(MessageId::from_u64);
    let mut listed = dms::list_before(
        &state.db.pool,
        channel.id,
        before,
        query.limit.clamp(1, 100),
    )
    .await?;
    listed.reverse();
    Ok(Json(listed))
}

pub async fn send(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
    Json(body): Json<CreateDmMessageRequest>,
) -> AppResult<Json<DmMessage>> {
    state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let content = validated_content(&body.content)?;
    if !channel.is_group {
        for other in channel
            .recipients
            .iter()
            .filter(|other| other.id != user.id)
        {
            if friends::blocked_between(&state.db.pool, user.id, other.id).await? {
                return Err(AppError::Forbidden);
            }
        }
    }
    let message = DmMessage {
        id: state.next_id().await,
        dm_id: channel.id,
        author_id: user.id,
        content,
        edited: false,
    };
    dms::insert_message(&state.db.pool, &message).await?;
    let recipients: Vec<UserId> = channel.recipients.iter().map(|member| member.id).collect();
    let payload = serde_json::to_value(DmMessageCreateEvent {
        channel,
        message: message.clone(),
    })
    .unwrap_or_default();
    for event in GatewayEvent::users(&recipients, DM_MESSAGE_CREATE, &payload) {
        let _ = state.events.send(event);
    }
    Ok(Json(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recipients_are_deduplicated_and_never_include_the_owner() {
        let owner = UserId::from_u64(1);
        let requested = [
            UserId::from_u64(2),
            owner,
            UserId::from_u64(3),
            UserId::from_u64(2),
        ];
        assert_eq!(
            distinct_recipients(&requested, owner),
            [UserId::from_u64(2), UserId::from_u64(3)]
        );
        assert!(distinct_recipients(&[owner, owner], owner).is_empty());
        assert!(distinct_recipients(&[], owner).is_empty());
    }
}
