use super::guilds::{require_member, require_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::{GatewayEvent, Scope};
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::Json;
use rcord_db::repos::{channels, messages};
use rcord_proto::gateway::{GatewayFrame, MessageCreate, MessageDelete, MessageUpdate};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::rest::{Channel, CreateMessageRequest, Message};
use rcord_proto::Permissions;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const CONTENT_MAX_CHARS: usize = 4000;
const SEND_LIMIT: u32 = 20;
const SEND_WINDOW: Duration = Duration::from_secs(10);

#[derive(Deserialize)]
pub struct HistoryQuery {
    pub before: Option<u64>,
    #[serde(default = "default_limit")]
    pub limit: i64,
}

fn default_limit() -> i64 {
    50
}

fn validated_content(raw: &str) -> AppResult<String> {
    let content = raw.trim();
    if (1..=CONTENT_MAX_CHARS).contains(&content.chars().count()) {
        Ok(content.to_string())
    } else {
        Err(AppError::BadRequest(format!(
            "content must contain between 1 and {CONTENT_MAX_CHARS} characters"
        )))
    }
}

async fn member_channel(state: &AppState, channel_id: u64, user_id: UserId) -> AppResult<Channel> {
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .ok_or(AppError::NotFound)?;
    require_member(state, channel.guild_id, user_id).await?;
    Ok(channel)
}

async fn channel_message(
    state: &AppState,
    channel: &Channel,
    message_id: u64,
) -> AppResult<Message> {
    messages::get(&state.db.pool, MessageId::from_u64(message_id))
        .await?
        .filter(|message| message.channel_id == channel.id)
        .ok_or(AppError::NotFound)
}

fn dispatch<T: Serialize>(state: &AppState, guild_id: GuildId, seq: u64, event: &str, payload: T) {
    let frame = GatewayFrame::dispatch(
        seq,
        event,
        serde_json::to_value(payload).unwrap_or_default(),
    );
    let _ = state.events.send(GatewayEvent {
        scope: Scope::Guild(guild_id),
        frame,
    });
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Query(q): Query<HistoryQuery>,
) -> AppResult<Json<Vec<Message>>> {
    let channel = member_channel(&state, channel_id, user.id).await?;
    let before = q.before.map(MessageId::from_u64);
    let mut list =
        messages::list_before(&state.db.pool, channel.id, before, q.limit.clamp(1, 100)).await?;
    list.reverse();
    Ok(Json(list))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<CreateMessageRequest>,
) -> AppResult<Json<Message>> {
    state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
    let channel = member_channel(&state, channel_id, user.id).await?;
    let content = validated_content(&body.content)?;
    if let Some(reply_to) = body.reply_to {
        let target = messages::get(&state.db.pool, reply_to).await?;
        if !target.is_some_and(|target| target.channel_id == channel.id) {
            return Err(AppError::BadRequest(
                "reply_to must reference a message of the same channel".into(),
            ));
        }
    }
    let msg = Message {
        id: state.next_id().await,
        channel_id: channel.id,
        author_id: user.id,
        content,
        edited: false,
        reply_to: body.reply_to,
    };
    messages::insert(&state.db.pool, &msg).await?;
    dispatch(
        &state,
        channel.guild_id,
        msg.id.as_u64(),
        "MESSAGE_CREATE",
        MessageCreate {
            id: msg.id,
            channel_id: msg.channel_id,
            guild_id: Some(channel.guild_id),
            author_id: msg.author_id,
            content: msg.content.clone(),
            reply_to: msg.reply_to,
        },
    );
    Ok(Json(msg))
}

pub async fn edit(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<CreateMessageRequest>,
) -> AppResult<&'static str> {
    let channel = member_channel(&state, channel_id, user.id).await?;
    let msg = channel_message(&state, &channel, message_id).await?;
    if msg.author_id != user.id {
        return Err(AppError::Forbidden);
    }
    let content = validated_content(&body.content)?;
    messages::edit(&state.db.pool, msg.id, &content).await?;
    let seq = state.next_id().await.as_u64();
    dispatch(
        &state,
        channel.guild_id,
        seq,
        "MESSAGE_UPDATE",
        MessageUpdate {
            id: msg.id,
            channel_id: channel.id,
            guild_id: Some(channel.guild_id),
            content,
        },
    );
    Ok("ok")
}

pub async fn delete(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let channel = member_channel(&state, channel_id, user.id).await?;
    let msg = channel_message(&state, &channel, message_id).await?;
    if msg.author_id != user.id {
        require_permission(
            &state,
            channel.guild_id,
            user.id,
            Permissions::MANAGE_MESSAGES,
        )
        .await?;
    }
    messages::soft_delete(&state.db.pool, msg.id).await?;
    let seq = state.next_id().await.as_u64();
    dispatch(
        &state,
        channel.guild_id,
        seq,
        "MESSAGE_DELETE",
        MessageDelete {
            id: msg.id,
            channel_id: channel.id,
            guild_id: Some(channel.guild_id),
        },
    );
    Ok("ok")
}
