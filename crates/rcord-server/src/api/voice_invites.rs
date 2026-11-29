use super::moderation::require_participation;
use super::roles::require_channel_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state;
use crate::state::AppState;
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use rcord_db::repos::{channels, friends, guilds, roles, users};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::stage::StageRole;
use rcord_proto::voice_pro::{
    StreamRequestBody, StreamRequestEvent, VoiceInviteEvent, VoiceInviteRequest,
    STREAM_REQUEST_ALREADY_LIVE, STREAM_REQUEST_NOT_IN_VOICE, STREAM_REQUEST_REFUSED,
    STREAM_REQUEST_REFUSED_CODE, VOICE_INVITE_CREATE, VOICE_INVITE_NOT_IN_VOICE,
    VOICE_INVITE_REFUSED, VOICE_INVITE_REFUSED_CODE, VOICE_INVITE_TTL_SECS, VOICE_STREAM_REQUEST,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const SENDER_LIMIT: u32 = 10;
const SENDER_WINDOW: Duration = Duration::from_secs(60);
const PAIR_LIMIT: u32 = 1;
const PAIR_WINDOW: Duration = Duration::from_secs(30);
const STREAM_SENDER_LIMIT: u32 = 6;
const STREAM_SENDER_WINDOW: Duration = Duration::from_secs(60);
const STREAM_PAIR_LIMIT: u32 = 1;
const STREAM_PAIR_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/voice/invite", post(invite))
        .route("/voice/stream-request", post(ask_to_stream))
}

fn stream_refused() -> AppError {
    AppError::Refused(ProtoError::new(
        STREAM_REQUEST_REFUSED_CODE,
        STREAM_REQUEST_REFUSED,
    ))
}

async fn may_be_asked(state: &AppState, sender: UserId, target: UserId) -> AppResult<bool> {
    let pool = &state.db.pool;
    if state.system_account.get() == Some(&target) {
        return Ok(false);
    }
    let Some(profile) = users::find_by_id(pool, target).await? else {
        return Ok(false);
    };
    if profile.bot || profile.system {
        return Ok(false);
    }
    Ok(!friends::blocked_between(pool, sender, target).await?)
}

pub async fn ask_to_stream(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<StreamRequestBody>,
) -> AppResult<Json<StreamRequestEvent>> {
    let target = body.user_id;
    if target == user.id {
        return Err(AppError::BadRequest(
            "you cannot ask yourself to stream".into(),
        ));
    }
    let current = state
        .voice
        .get(user.id)
        .ok_or_else(|| AppError::BadRequest(STREAM_REQUEST_NOT_IN_VOICE.into()))?;
    let seat = state
        .voice
        .get(target)
        .filter(|seat| seat.channel_id == current.channel_id)
        .ok_or_else(|| AppError::BadRequest(STREAM_REQUEST_NOT_IN_VOICE.into()))?;
    if seat.self_stream {
        return Err(AppError::BadRequest(STREAM_REQUEST_ALREADY_LIVE.into()));
    }
    if let Some(guild_id) = current.guild_id {
        require_participation(&state, guild_id, user.id).await?;
    }
    let listener = seat.stage_role == Some(StageRole::Listener);
    if listener
        || !may_be_asked(&state, user.id, target).await?
        || !voice_state::may_stream(&state, current.guild_id, current.channel_id, target).await?
    {
        return Err(stream_refused());
    }
    state.throttle(
        &format!("stream-request:{}", user.id),
        STREAM_SENDER_LIMIT,
        STREAM_SENDER_WINDOW,
    )?;
    state.throttle(
        &format!("stream-request:{}:{target}", user.id),
        STREAM_PAIR_LIMIT,
        STREAM_PAIR_WINDOW,
    )?;
    let from = users::find_by_id(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let event = StreamRequestEvent {
        id: state.next_id().await,
        from,
        guild_id: current.guild_id,
        channel_id: current.channel_id,
        created_at: i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX),
    };
    let _ = state.events.send(GatewayEvent::user(
        target,
        VOICE_STREAM_REQUEST,
        GatewayEvent::payload(&event),
    ));
    Ok(Json(event))
}

fn refused() -> AppError {
    AppError::Refused(ProtoError::new(
        VOICE_INVITE_REFUSED_CODE,
        VOICE_INVITE_REFUSED,
    ))
}

async fn reachable(
    state: &AppState,
    channel: &Channel,
    guild_id: GuildId,
    sender: UserId,
    target: UserId,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    if target == sender || state.system_account.get() == Some(&target) {
        return Ok(false);
    }
    let Some(profile) = users::find_by_id(pool, target).await? else {
        return Ok(false);
    };
    if profile.bot || profile.system {
        return Ok(false);
    }
    if friends::blocked_between(pool, sender, target).await? {
        return Ok(false);
    }
    let granted = roles::channel_permissions(pool, guild_id, channel.id, target).await?;
    Ok(granted
        .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL | Permissions::CONNECT)))
}

pub async fn invite(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<VoiceInviteRequest>,
) -> AppResult<Json<VoiceInviteEvent>> {
    state.throttle(
        &format!("voice-invite:{}", user.id),
        SENDER_LIMIT,
        SENDER_WINDOW,
    )?;
    let current = state
        .voice
        .get(user.id)
        .ok_or_else(|| AppError::BadRequest(VOICE_INVITE_NOT_IN_VOICE.into()))?;
    let guild_id = current
        .guild_id
        .ok_or_else(|| AppError::BadRequest(VOICE_INVITE_NOT_IN_VOICE.into()))?;
    let channel = channels::get(&state.db.pool, current.channel_id)
        .await?
        .filter(|channel| matches!(channel.kind, ChannelType::Voice | ChannelType::Stage))
        .ok_or_else(|| AppError::BadRequest(VOICE_INVITE_NOT_IN_VOICE.into()))?;
    require_channel_permission(&state, &channel, user.id, Permissions::CONNECT).await?;
    require_participation(&state, guild_id, user.id).await?;
    let target = body.user_id;
    if !reachable(&state, &channel, guild_id, user.id, target).await? {
        return Err(refused());
    }
    if state
        .voice
        .get(target)
        .is_some_and(|seat| seat.channel_id == channel.id)
    {
        return Err(AppError::BadRequest(
            "this member is already in your voice channel".into(),
        ));
    }
    state.throttle(
        &format!("voice-invite:{}:{target}", user.id),
        PAIR_LIMIT,
        PAIR_WINDOW,
    )?;
    let from = users::find_by_id(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::Unauthorized)?;
    let guild_name = guilds::get(&state.db.pool, guild_id)
        .await?
        .map(|guild| guild.name)
        .unwrap_or_default();
    let created_at = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    let event = VoiceInviteEvent {
        id: state.next_id().await,
        from,
        guild_id,
        guild_name,
        channel_id: channel.id,
        channel_name: channel.name.clone(),
        created_at,
        expires_at: created_at.saturating_add(VOICE_INVITE_TTL_SECS),
    };
    let _ = state.events.send(GatewayEvent::user(
        target,
        VOICE_INVITE_CREATE,
        GatewayEvent::payload(&event),
    ));
    Ok(Json(event))
}
