use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, put};
use axum::{Json, Router};
use rcord_db::repos::{dms, message_requests};
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::ignores::{
    MessageRequest, MessageRequestStatus, MessageRequestUpdateEvent, MESSAGE_REQUEST_LIMIT_CODE,
    MESSAGE_REQUEST_LIMIT_REACHED, MESSAGE_REQUEST_UPDATE, MESSAGE_REQUEST_WAITING,
    MESSAGE_REQUEST_WAITING_CODE,
};
use rcord_proto::social::DmChannel;
use rcord_proto::ProtoError;
use std::time::Duration;

const ANSWER_LIMIT: u32 = 60;
const ANSWER_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/message-requests", get(list))
        .route(
            "/users/@me/message-requests/{dm_id}",
            put(accept).delete(dismiss),
        )
}

pub(super) fn limit_reached() -> AppError {
    AppError::Refused(ProtoError::new(
        MESSAGE_REQUEST_LIMIT_CODE,
        MESSAGE_REQUEST_LIMIT_REACHED,
    ))
}

pub(super) async fn refuse_held(
    state: &AppState,
    dm_id: ChannelId,
    user_id: UserId,
) -> AppResult<()> {
    if message_requests::is_held(&state.db.pool, user_id, dm_id).await? {
        return Err(AppError::Refused(ProtoError::new(
            MESSAGE_REQUEST_WAITING_CODE,
            MESSAGE_REQUEST_WAITING,
        )));
    }
    Ok(())
}

fn tell(
    state: &AppState,
    holder: UserId,
    dm_ids: Vec<ChannelId>,
    status: MessageRequestStatus,
    request: Option<MessageRequest>,
) {
    let payload = MessageRequestUpdateEvent {
        dm_ids,
        status,
        request,
    };
    let _ = state.events.send(GatewayEvent::user(
        holder,
        MESSAGE_REQUEST_UPDATE,
        GatewayEvent::payload(&payload),
    ));
}

async fn tell_settled(
    state: &AppState,
    holder: UserId,
    dm_ids: Vec<ChannelId>,
    status: MessageRequestStatus,
) {
    if !dm_ids.is_empty() {
        let _turn = state.request_turn.lock().await;
        tell(state, holder, dm_ids, status, None);
    }
}

pub(super) async fn announce_accepted(state: &AppState, holder: UserId, dm_ids: Vec<ChannelId>) {
    tell_settled(state, holder, dm_ids, MessageRequestStatus::Accepted).await;
}

async fn tell_held(state: &AppState, dm_id: ChannelId) -> sqlx::Result<()> {
    let pool = &state.db.pool;
    let _turn = state.request_turn.lock().await;
    for (holder, status) in message_requests::holders(pool, dm_id).await? {
        let request = message_requests::list(pool, holder)
            .await?
            .into_iter()
            .find(|request| request.dm_id == dm_id);
        tell(state, holder, vec![dm_id], status, request);
    }
    Ok(())
}

pub(crate) fn announce_held(state: &AppState, dm_id: ChannelId) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(error) = tell_held(&state, dm_id).await {
            tracing::warn!(%error, "a message request could not be announced");
        }
    });
}

pub(super) async fn opened(
    state: &AppState,
    opener: UserId,
    dm_id: ChannelId,
    created: bool,
) -> AppResult<()> {
    let settled = message_requests::accept_unwritten(&state.db.pool, opener, dm_id).await?;
    announce_accepted(state, opener, settled).await;
    if created {
        for (holder, status) in message_requests::holders(&state.db.pool, dm_id).await? {
            tell(state, holder, vec![dm_id], status, None);
        }
    }
    Ok(())
}

pub(super) async fn befriended(state: &AppState, left: UserId, right: UserId) -> AppResult<()> {
    for (holder, dm_ids) in message_requests::accept_between(&state.db.pool, left, right).await? {
        announce_accepted(state, holder, dm_ids).await;
    }
    Ok(())
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("message-request:{user_id}"),
        ANSWER_LIMIT,
        ANSWER_WINDOW,
    )
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<MessageRequest>>> {
    Ok(Json(message_requests::list(&state.db.pool, user.id).await?))
}

pub async fn accept(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<DmChannel>> {
    throttle(&state, user.id)?;
    let channel = super::dms::recipient_channel(&state, dm_id, user.id).await?;
    super::dms::refuse_blocked(&state, &channel, user.id).await?;
    let settled = message_requests::accept(&state.db.pool, user.id, channel.id).await?;
    if settled.is_empty() {
        return Err(AppError::NotFound);
    }
    for accepted in &settled {
        dms::reopen(&state.db.pool, user.id, *accepted).await?;
    }
    announce_accepted(&state, user.id, settled).await;
    Ok(Json(channel))
}

pub async fn dismiss(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<&'static str> {
    throttle(&state, user.id)?;
    let channel = super::dms::recipient_channel(&state, dm_id, user.id).await?;
    if !message_requests::is_held(&state.db.pool, user.id, channel.id).await? {
        return Err(AppError::NotFound);
    }
    let dismissed = message_requests::dismiss(&state.db.pool, user.id, channel.id).await?;
    tell_settled(&state, user.id, dismissed, MessageRequestStatus::Ignored).await;
    Ok("ok")
}
