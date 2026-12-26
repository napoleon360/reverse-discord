use super::roles::require_channel_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_rights::{self, Standing};
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::gateway::voice_state::{self, VoiceState};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rcord_common::time::{unix_now_ms, unix_now_secs};
use rcord_db::repos::{channels, stage};
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::stage::{
    ordered_requests, validated_stage_topic, StageRequest, StageRole, StageState,
    UpdateStageRequest, STAGE_STATE_UPDATE, STAGE_TOPIC_MAX_CHARS,
};
use rcord_proto::voice::{VoiceRight, VoiceRightsStatus};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const STAGE_LIMIT: u32 = 30;
const STAGE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/channels/{channel_id}/stage", get(show).patch(update))
        .route(
            "/channels/{channel_id}/stage/request-speak",
            post(raise_hand).delete(lower_hand),
        )
        .route(
            "/channels/{channel_id}/stage/speakers/{user_id}",
            post(promote).delete(demote),
        )
        .route(
            "/channels/{channel_id}/stage/requests/{user_id}",
            delete(decline),
        )
}

pub fn moderates_stage(granted: Permissions) -> bool {
    granted.grants(Permissions::MANAGE_CHANNELS) || granted.grants(Permissions::MUTE_MEMBERS)
}

async fn stage_channel(
    state: &AppState,
    channel_id: u64,
    user_id: UserId,
) -> AppResult<(Channel, Permissions)> {
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .filter(|channel| channel.kind == ChannelType::Stage)
        .ok_or(AppError::NotFound)?;
    let granted =
        require_channel_permission(state, &channel, user_id, Permissions::empty()).await?;
    Ok((channel, granted))
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("stage:{user_id}"), STAGE_LIMIT, STAGE_WINDOW)
}

fn seated(state: &AppState, channel: &Channel, user_id: UserId) -> AppResult<VoiceState> {
    state
        .voice
        .get(user_id)
        .filter(|current| current.channel_id == channel.id && current.on_stage())
        .ok_or_else(not_on_stage)
}

fn not_on_stage() -> AppError {
    AppError::BadRequest("this member is not on the stage".into())
}

fn require_moderator(granted: Permissions) -> AppResult<()> {
    if moderates_stage(granted) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

pub(crate) async fn reopen(state: &AppState, channel_id: ChannelId) -> AppResult<bool> {
    let pool = &state.db.pool;
    if !stage::has_speakers(pool, channel_id).await? {
        return Ok(false);
    }
    let cleared = Change::of(state, Mark::Room(channel_id))
        .write(stage::clear_speakers(pool, channel_id))
        .await?;
    Ok(cleared > 0)
}

pub(crate) async fn current(state: &AppState, channel: &Channel) -> AppResult<StageState> {
    let topic = stage::topic(&state.db.pool, channel.id)
        .await?
        .unwrap_or_default();
    let mut speakers = Vec::new();
    let mut listeners = Vec::new();
    let mut requests = Vec::new();
    for (user_id, seat) in state.voice.stage_roster(channel.id) {
        match seat.stage_role {
            Some(StageRole::Speaker) => speakers.push(user_id),
            Some(StageRole::Listener) => listeners.push(user_id),
            None => {}
        }
        if let Some(requested_at) = seat.request_to_speak_at {
            requests.push(StageRequest {
                user_id,
                requested_at,
            });
        }
    }
    Ok(StageState {
        guild_id: channel.guild_id,
        channel_id: channel.id,
        topic,
        speakers,
        listeners,
        requests: ordered_requests(requests),
    })
}

pub(crate) async fn announce(state: &AppState, channel: &Channel) -> AppResult<StageState> {
    let snapshot = current(state, channel).await?;
    let _ = state.events.send(GatewayEvent::channel(
        channel.guild_id,
        channel.id,
        STAGE_STATE_UPDATE,
        GatewayEvent::payload(&snapshot),
    ));
    Ok(snapshot)
}

pub(crate) fn announce_later(state: &AppState, channel_id: ChannelId) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Ok(Some(channel)) = channels::get(&state.db.pool, channel_id).await {
            let _ = announce(&state, &channel).await;
        }
    });
}

fn publish(state: &AppState, user_id: UserId, updated: &VoiceState) {
    voice_state::announce_state(state, user_id, updated);
    voice_state::sync_sfu(state, user_id, updated);
}

async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<StageState>> {
    let (channel, _) = stage_channel(&state, channel_id, user.id).await?;
    Ok(Json(current(&state, &channel).await?))
}

async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<UpdateStageRequest>,
) -> AppResult<Json<StageState>> {
    let (channel, granted) = stage_channel(&state, channel_id, user.id).await?;
    require_moderator(granted)?;
    let topic = validated_stage_topic(&body.topic).ok_or_else(|| {
        AppError::BadRequest(format!(
            "topic must contain at most {STAGE_TOPIC_MAX_CHARS} characters"
        ))
    })?;
    throttle(&state, user.id)?;
    let now = i64::try_from(unix_now_secs()).unwrap_or(i64::MAX);
    stage::set_topic(&state.db.pool, channel.id, &topic, user.id, now).await?;
    Ok(Json(announce(&state, &channel).await?))
}

async fn raise_hand(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<StageState>> {
    let (channel, _) = stage_channel(&state, channel_id, user.id).await?;
    let current = seated(&state, &channel, user.id)?;
    if !current.stage_listener() {
        return Err(AppError::BadRequest(
            "speakers are already on the stage".into(),
        ));
    }
    throttle(&state, user.id)?;
    if let Some(updated) = state
        .voice
        .raise_hand(user.id, channel.id, Some(unix_now_ms()))
    {
        voice_state::announce_state(&state, user.id, &updated);
    }
    Ok(Json(announce(&state, &channel).await?))
}

async fn lower_hand(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
) -> AppResult<Json<StageState>> {
    let (channel, _) = stage_channel(&state, channel_id, user.id).await?;
    seated(&state, &channel, user.id)?;
    throttle(&state, user.id)?;
    if let Some(updated) = state.voice.raise_hand(user.id, channel.id, None) {
        voice_state::announce_state(&state, user.id, &updated);
    }
    Ok(Json(announce(&state, &channel).await?))
}

async fn promote(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, target)): Path<(u64, u64)>,
) -> AppResult<Json<StageState>> {
    let target = UserId::from_u64(target);
    let (channel, granted) = stage_channel(&state, channel_id, user.id).await?;
    require_moderator(granted)?;
    seated(&state, &channel, target)?;
    throttle(&state, user.id)?;
    let now = i64::try_from(unix_now_secs()).unwrap_or(i64::MAX);
    Change::of(&state, Mark::Member(target, channel.id))
        .write(stage::grant_speaker(
            &state.db.pool,
            channel.id,
            target,
            Some(user.id),
            now,
        ))
        .await?;
    let seat = seated(&state, &channel, target)?;
    match voice_rights::confirm(&state, user.id, target, &seat).await {
        Standing::Kept(_) => {}
        Standing::Ended(_) => return Err(not_on_stage()),
        Standing::Unread => return Err(AppError::VoiceRightsUnreadable),
    }
    if let Some(updated) = state
        .voice
        .set_stage_role(target, channel.id, StageRole::Speaker)
    {
        publish(&state, target, &updated);
    }
    Ok(Json(announce(&state, &channel).await?))
}

async fn demote(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, target)): Path<(u64, u64)>,
) -> AppResult<Json<StageState>> {
    let target = UserId::from_u64(target);
    let (channel, granted) = stage_channel(&state, channel_id, user.id).await?;
    if target != user.id {
        require_moderator(granted)?;
    }
    seated(&state, &channel, target)?;
    throttle(&state, user.id)?;
    Change::of(&state, Mark::Member(target, channel.id))
        .write(stage::revoke_speaker(&state.db.pool, channel.id, target))
        .await?;
    if let Some(updated) = state.voice.send_to_audience(target, channel.id) {
        publish(&state, target, &updated);
        if target != user.id {
            let lost = [VoiceRight::Stage];
            voice_rights::tell(&state, target, &updated, VoiceRightsStatus::Reduced, &lost);
        }
    }
    if let Some(seat) = state.voice.seat_in_channel(target, channel.id) {
        voice_rights::confirm(&state, user.id, target, &seat).await;
    }
    Ok(Json(announce(&state, &channel).await?))
}

async fn decline(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, target)): Path<(u64, u64)>,
) -> AppResult<Json<StageState>> {
    let target = UserId::from_u64(target);
    let (channel, granted) = stage_channel(&state, channel_id, user.id).await?;
    require_moderator(granted)?;
    let seat = seated(&state, &channel, target)?;
    if seat.request_to_speak_at.is_none() {
        return Err(AppError::NotFound);
    }
    throttle(&state, user.id)?;
    if let Some(updated) = state.voice.raise_hand(target, channel.id, None) {
        voice_state::announce_state(&state, target, &updated);
    }
    Ok(Json(announce(&state, &channel).await?))
}

pub(crate) fn listener_refusal() -> AppError {
    AppError::Refused(ProtoError::new(
        rcord_proto::stage::STAGE_LISTENER_CODE,
        rcord_proto::stage::STAGE_LISTENER,
    ))
}
