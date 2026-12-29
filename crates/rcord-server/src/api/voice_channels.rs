use super::audit::Audit;
use super::channels::announce_permissions_sync;
use super::moderation::require_participation;
use super::roles::require_channel_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use crate::storage::local_fs;
use axum::extract::{Path, State};
use axum::routing::put;
use axum::{Json, Router};
use rcord_db::repos::{channels, roles, temp_voice, users};
use rcord_proto::channel_tools::{
    temp_owner_grants, temp_voice_name, validated_voice_status, UpdateVoiceStatusRequest,
    VoiceChannelStatusEvent, TEMP_VOICE_GRACE_SECS, VOICE_CHANNEL_STATUS_UPDATE,
};
use rcord_proto::gateway::{ChannelDeleteEvent, CHANNEL_DELETE};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::{Channel, ChannelType, CHANNEL_POSITION_MAX, GUILD_CHANNELS_MAX};
use rcord_proto::Permissions;
use std::time::{Duration, Instant};
use tracing::warn;

const STATUS_LIMIT: u32 = 20;
const STATUS_WINDOW: Duration = Duration::from_secs(60);
const SPAWN_LIMIT: u32 = 6;
const SPAWN_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/channels/{channel_id}/voice-status", put(set_status))
}

fn now_secs() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn announce_status(state: &AppState, channel: &Channel, status: &str, user_id: Option<UserId>) {
    let _ = state.events.send(GatewayEvent::channel(
        channel.guild_id,
        channel.id,
        VOICE_CHANNEL_STATUS_UPDATE,
        GatewayEvent::payload(&VoiceChannelStatusEvent {
            guild_id: channel.guild_id,
            channel_id: channel.id,
            status: status.to_string(),
            user_id,
        }),
    ));
}

pub fn may_set_status(granted: Permissions, seated: bool, owner: bool) -> bool {
    granted.grants(Permissions::MANAGE_CHANNELS)
        || owner
        || (seated && granted.grants(Permissions::SPEAK))
}

pub async fn set_status(
    State(state): State<AppState>,
    user: AuthUser,
    Path(channel_id): Path<u64>,
    Json(body): Json<UpdateVoiceStatusRequest>,
) -> AppResult<Json<VoiceChannelStatusEvent>> {
    let channel = channels::get(&state.db.pool, ChannelId::from_u64(channel_id))
        .await?
        .filter(|channel| channel.kind == ChannelType::Voice)
        .ok_or(AppError::NotFound)?;
    let granted =
        require_channel_permission(&state, &channel, user.id, Permissions::empty()).await?;
    let seated = state
        .voice
        .get(user.id)
        .is_some_and(|current| current.channel_id == channel.id);
    if !may_set_status(
        granted,
        seated,
        channel.temp_voice_owner_id == Some(user.id),
    ) {
        return Err(AppError::Forbidden);
    }
    require_participation(&state, channel.guild_id, user.id).await?;
    let status = validated_voice_status(&body.status)
        .map_err(|issue| AppError::BadRequest(issue.reason()))?;
    state.throttle(
        &format!("voice-status:{}", user.id),
        STATUS_LIMIT,
        STATUS_WINDOW,
    )?;
    if !status.is_empty() {
        super::automod::screen(
            &state,
            super::automod::Screening {
                channel: &channel,
                author: user.id,
                granted,
                content: &status,
                mentions: 0,
                posted: false,
                spoiler: false,
                written: None,
            },
        )
        .await?;
    }
    if channels::set_voice_status(&state.db.pool, channel.id, &status).await? {
        announce_status(&state, &channel, &status, Some(user.id));
    }
    Ok(Json(VoiceChannelStatusEvent {
        guild_id: channel.guild_id,
        channel_id: channel.id,
        status,
        user_id: Some(user.id),
    }))
}

async fn member_name(state: &AppState, user_id: UserId) -> AppResult<String> {
    Ok(users::find_by_id(&state.db.pool, user_id)
        .await?
        .map(|user| user.display_name.unwrap_or(user.username))
        .unwrap_or_default())
}

pub(super) async fn spawn_temporary(
    state: &AppState,
    generator: &Channel,
    user_id: UserId,
) -> AppResult<Channel> {
    let pool = &state.db.pool;
    if let Some(existing) = temp_voice::owned_by(pool, generator.guild_id, user_id).await? {
        if let Some(channel) = channels::get(pool, existing.channel_id).await? {
            return Ok(channel);
        }
    }
    state.throttle(&format!("temp-voice:{user_id}"), SPAWN_LIMIT, SPAWN_WINDOW)?;
    if channels::count_in_guild(pool, generator.guild_id).await? >= GUILD_CHANNELS_MAX {
        return Err(AppError::BadRequest(format!(
            "a server holds at most {GUILD_CHANNELS_MAX} channels"
        )));
    }
    let name = temp_voice_name(&member_name(state, user_id).await?);
    let generator_grant =
        roles::channel_permissions(pool, generator.guild_id, generator.id, user_id)
            .await?
            .unwrap_or(Permissions::empty());
    let owner_allow = temp_owner_grants() & generator_grant
        | Permissions::VIEW_CHANNEL
        | Permissions::CONNECT
        | Permissions::MOVE_MEMBERS;
    let channel = Channel {
        user_limit: generator.user_limit,
        voice_encrypted: generator.voice_encrypted,
        nsfw: generator.nsfw,
        ..Channel::new(
            state.next_id().await,
            generator.guild_id,
            name,
            ChannelType::Voice,
            generator.parent_id,
            generator.position.min(CHANNEL_POSITION_MAX),
        )
    };
    temp_voice::create(
        pool,
        &channel,
        generator.id,
        user_id,
        owner_allow,
        now_secs(),
    )
    .await?;
    let created = Channel {
        temp_voice_owner_id: Some(user_id),
        ..channel
    };
    super::channels::announce_creation(state, &created).await;
    announce_permissions_sync(state, &created);
    Audit::new(created.guild_id, user_id, AuditActionType::ChannelCreate)
        .target(created.id)
        .changes(serde_json::json!({ "old": null, "new": &created, "generator_id": generator.id }))
        .record(state)
        .await;
    Ok(created)
}

pub(super) async fn remove_temporary(state: &AppState, channel: &Channel) -> AppResult<bool> {
    let waits = state.voice.expected(channel.id) || state.voice.awaited(channel.id, Instant::now());
    if !channel.is_temporary() || waits {
        return Ok(false);
    }
    let change = Change::of(state, Mark::Room(channel.id));
    let deleted = change.write(channels::delete(&state.db.pool, channel.id));
    let Some(stored) = deleted.await? else {
        return Ok(false);
    };
    voice_state::close_channel(state, channel.id);
    crate::gateway::activities::close_channel(state, channel.id);
    let _ = state.events.send(GatewayEvent::guild(
        channel.guild_id,
        CHANNEL_DELETE,
        GatewayEvent::payload(&ChannelDeleteEvent {
            id: channel.id,
            guild_id: channel.guild_id,
        }),
    ));
    local_fs::remove_all(&state.config.attachment_dir, &stored).await;
    Ok(true)
}

async fn settle(state: &AppState, channel_id: ChannelId, guild_id: GuildId) -> AppResult<()> {
    if state.voice.expected(channel_id) {
        return Ok(());
    }
    let Some(channel) = channels::get(&state.db.pool, channel_id)
        .await?
        .filter(|channel| channel.guild_id == guild_id)
    else {
        return Ok(());
    };
    if channel.is_temporary() {
        remove_temporary(state, &channel).await?;
    } else if !channel.voice_status.is_empty()
        && channels::set_voice_status(&state.db.pool, channel.id, "").await?
    {
        announce_status(state, &channel, "", None);
    }
    Ok(())
}

pub(crate) fn vacated(state: &AppState, emptied: Vec<(ChannelId, GuildId)>) {
    if emptied.is_empty() {
        return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let state = state.clone();
    runtime.spawn(async move {
        for (channel_id, guild_id) in emptied {
            if let Err(error) = settle(&state, channel_id, guild_id).await {
                warn!(%error, %channel_id, "an emptied voice channel could not be settled");
            }
        }
    });
}

pub async fn sweep_stale_statuses(state: &AppState) -> AppResult<usize> {
    let mut cleared = 0;
    for (channel_id, guild_id) in channels::with_voice_status(&state.db.pool).await? {
        if state.voice.expected(channel_id) {
            continue;
        }
        let Some(channel) = channels::get(&state.db.pool, channel_id)
            .await?
            .filter(|channel| channel.guild_id == guild_id && !channel.is_temporary())
        else {
            continue;
        };
        if channels::set_voice_status(&state.db.pool, channel.id, "").await? {
            announce_status(state, &channel, "", None);
            cleared += 1;
        }
    }
    Ok(cleared)
}

pub async fn sweep_temporary(state: &AppState, now: i64) -> AppResult<usize> {
    let mut removed = 0;
    for record in
        temp_voice::created_before(&state.db.pool, now.saturating_sub(TEMP_VOICE_GRACE_SECS))
            .await?
    {
        if state.voice.expected(record.channel_id) {
            continue;
        }
        if let Some(channel) = channels::get(&state.db.pool, record.channel_id).await? {
            if remove_temporary(state, &channel).await? {
                removed += 1;
            }
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_belongs_to_speakers_in_the_room_managers_and_owners() {
        let speaker = Permissions::VIEW_CHANNEL | Permissions::CONNECT | Permissions::SPEAK;
        assert!(may_set_status(speaker, true, false));
        assert!(!may_set_status(speaker, false, false));
        assert!(!may_set_status(
            Permissions::VIEW_CHANNEL | Permissions::CONNECT,
            true,
            false
        ));
        assert!(may_set_status(Permissions::VIEW_CHANNEL, false, true));
        assert!(may_set_status(
            Permissions::VIEW_CHANNEL | Permissions::MANAGE_CHANNELS,
            false,
            false
        ));
    }
}
