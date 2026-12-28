use super::dms::recipient_channel;
use super::roles::channel_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::reactions::Board;
use rcord_db::repos::{chat, guilds, read_states, roles};
use rcord_proto::gateway::MESSAGE_ACK;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::rest::GuildAck;
use rcord_proto::social::{AckRequest, ReadState};
use std::collections::HashSet;
use std::time::Duration;

const ACK_LIMIT: u32 = 60;
const ACK_WINDOW: Duration = Duration::from_secs(10);

pub(crate) async fn snapshot(state: &AppState, user_id: UserId) -> sqlx::Result<Vec<ReadState>> {
    let pool = &state.db.pool;
    let mut listed: Vec<ChannelId> = Vec::new();
    let mut waiting: HashSet<ChannelId> = HashSet::new();
    for guild in guilds::list_for_user(pool, user_id).await? {
        let rooms = roles::room_sights(pool, guild.id, user_id).await?;
        for room in rooms.into_iter().flatten().filter(|room| room.listed) {
            listed.push(room.channel_id);
            if !room.read {
                waiting.insert(room.channel_id);
            }
        }
    }
    let mut states = read_states::channels(pool, user_id, &listed).await?;
    for state in &mut states {
        if waiting.contains(&state.channel_id) {
            state.mention_count = 0;
        }
    }
    states.extend(read_states::dms(pool, user_id).await?);
    Ok(states)
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("ack:{user_id}"), ACK_LIMIT, ACK_WINDOW)
}

pub(crate) fn announce(state: &AppState, user_id: UserId, acknowledged: &ReadState) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        MESSAGE_ACK,
        GatewayEvent::payload(acknowledged),
    ));
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/read-states", get(list))
        .route("/channels/{channel_id}/ack", post(ack_channel))
        .route("/guilds/{guild_id}/ack", post(ack_guild))
        .route("/dms/{dm_id}/ack", post(ack_dm))
        .route(
            "/channels/{channel_id}/messages/{message_id}/unread",
            post(unread_channel),
        )
        .route("/dms/{dm_id}/messages/{message_id}/unread", post(unread_dm))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<ReadState>>> {
    Ok(Json(snapshot(&state, user.id).await?))
}

pub async fn ack_channel(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    body: Option<Json<AckRequest>>,
) -> AppResult<Json<ReadState>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    if !access.channel.kind.has_text_chat() {
        return Err(AppError::BadRequest(
            "only text channels keep a read state".into(),
        ));
    }
    throttle(&state, user.id)?;
    let requested = body.and_then(|Json(request)| request.message_id);
    let pool = &state.db.pool;
    read_states::ack_channel(pool, user.id, access.channel.id, requested).await?;
    let acknowledged = read_states::channel(pool, user.id, access.channel.id)
        .await?
        .ok_or(AppError::NotFound)?;
    announce(&state, user.id, &acknowledged);
    super::guide::progressed(&state, access.channel.guild_id, user.id);
    Ok(Json(acknowledged))
}

pub async fn ack_guild(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildAck>> {
    let guild_id = GuildId::from_u64(guild_id);
    let pool = &state.db.pool;
    let visible = roles::listed_channel_ids(pool, guild_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    throttle(&state, user.id)?;
    let changed = read_states::ack_channels(pool, user.id, &visible).await?;
    let acknowledged = read_states::channels(pool, user.id, &visible).await?;
    for state_of in acknowledged
        .iter()
        .filter(|entry| changed.contains(&entry.channel_id))
    {
        announce(&state, user.id, state_of);
    }
    super::guide::progressed(&state, guild_id, user.id);
    Ok(Json(GuildAck {
        guild_id,
        read_states: acknowledged,
    }))
}

pub async fn unread_channel(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<ReadState>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    if !access.channel.kind.has_text_chat() {
        return Err(AppError::BadRequest(
            "only text channels keep a read state".into(),
        ));
    }
    let message = super::messages::channel_message(&state, &access.channel, message_id).await?;
    if message.thread_id.is_some() {
        return Err(AppError::BadRequest(
            "messages of a thread cannot be marked unread".into(),
        ));
    }
    throttle(&state, user.id)?;
    let pool = &state.db.pool;
    let previous =
        chat::previous_message(pool, Board::Channel, access.channel.id, message.id).await?;
    read_states::ack_channel(
        pool,
        user.id,
        access.channel.id,
        Some(MessageId::from_u64(previous as u64)),
    )
    .await?;
    let mut rewound = read_states::channel(pool, user.id, access.channel.id)
        .await?
        .ok_or(AppError::NotFound)?;
    rewound.manual = true;
    announce(&state, user.id, &rewound);
    Ok(Json(rewound))
}

pub async fn unread_dm(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<ReadState>> {
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let message = super::dms::dm_message(&state, &channel, message_id).await?;
    throttle(&state, user.id)?;
    let pool = &state.db.pool;
    let previous = chat::previous_message(pool, Board::Dm, channel.id, message.id).await?;
    read_states::ack_dm(
        pool,
        user.id,
        channel.id,
        Some(MessageId::from_u64(previous as u64)),
    )
    .await?;
    let mut rewound = read_states::dm(pool, user.id, channel.id)
        .await?
        .ok_or(AppError::NotFound)?;
    rewound.manual = true;
    announce(&state, user.id, &rewound);
    Ok(Json(rewound))
}

pub async fn ack_dm(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
    body: Option<Json<AckRequest>>,
) -> AppResult<Json<ReadState>> {
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    throttle(&state, user.id)?;
    let requested = body.and_then(|Json(request)| request.message_id);
    let pool = &state.db.pool;
    read_states::ack_dm(pool, user.id, channel.id, requested).await?;
    let acknowledged = read_states::dm(pool, user.id, channel.id)
        .await?
        .ok_or(AppError::NotFound)?;
    announce(&state, user.id, &acknowledged);
    Ok(Json(acknowledged))
}
