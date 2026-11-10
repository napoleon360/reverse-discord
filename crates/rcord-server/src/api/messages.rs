use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::Json;
use rcord_db::repos::messages;
use rcord_proto::gateway::{GatewayFrame, MessageCreate};
use rcord_proto::ids::{ChannelId, MessageId};
use rcord_proto::rest::{CreateMessageRequest, Message};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct HistoryQuery {
    pub before: Option<u64>,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    50
}

pub async fn list(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(channel_id): Path<u64>,
    Query(q): Query<HistoryQuery>,
) -> AppResult<Json<Vec<Message>>> {
    let before = q.before.map(MessageId::from_u64);
    let mut list = messages::list_before(
        &state.db.pool,
        ChannelId::from_u64(channel_id),
        before,
        q.limit.clamp(1, 100),
    )
    .await?;
    list.reverse();
    Ok(Json(list))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<CreateMessageRequest>,
) -> AppResult<Json<Message>> {
    let msg = Message {
        id: state.next_id().await,
        channel_id: ChannelId::from_u64(channel_id),
        author_id: user.id,
        content: body.content,
        edited: false,
    };
    messages::insert(&state.db.pool, &msg).await?;
    let _ = state.events.send(GatewayFrame::dispatch(
        msg.id.as_u64(),
        "MESSAGE_CREATE",
        serde_json::to_value(MessageCreate {
            id: msg.id,
            channel_id: msg.channel_id,
            guild_id: None,
            author_id: msg.author_id,
            content: msg.content.clone(),
        })
        .unwrap_or_default(),
    ));
    Ok(Json(msg))
}

pub async fn edit(
    State(state): State<AppState>,
    _user: AuthUser,
    Path((_channel_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<CreateMessageRequest>,
) -> AppResult<&'static str> {
    messages::edit(
        &state.db.pool,
        MessageId::from_u64(message_id),
        &body.content,
    )
    .await?;
    Ok("ok")
}

pub async fn delete(
    State(state): State<AppState>,
    _user: AuthUser,
    Path((_channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    messages::soft_delete(&state.db.pool, MessageId::from_u64(message_id)).await?;
    Ok("ok")
}
