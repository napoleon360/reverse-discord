use super::moderation::require_participation;
use super::roles::require_channel_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use rcord_db::repos::{channels, friends, guilds, roles, users};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::voice_pro::{
    VoiceInviteEvent, VoiceInviteRequest, VOICE_INVITE_CREATE, VOICE_INVITE_NOT_IN_VOICE,
    VOICE_INVITE_REFUSED, VOICE_INVITE_REFUSED_CODE, VOICE_INVITE_TTL_SECS,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const SENDER_LIMIT: u32 = 10;
const SENDER_WINDOW: Duration = Duration::from_secs(60);
const PAIR_LIMIT: u32 = 1;
const PAIR_WINDOW: Duration = Duration::from_secs(30);

pub fn routes() -> Router<AppState> {
    Router::new().route("/voice/invite", post(invite))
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
