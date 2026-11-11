use super::roles::require_channel_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::{presence, voice_state};
use crate::metrics;
use crate::state::AppState;
use axum::extract::State;
use axum::Json;
use rand::RngCore;
use rcord_common::time::unix_now_secs;
use rcord_db::repos::channels;
use rcord_proto::rest::ChannelType;
use rcord_proto::voice::{VoiceJoinRequest, VoiceServerUpdate, VoiceTokenClaims};
use rcord_proto::Permissions;
use std::time::Duration;

const JOIN_LIMIT: u32 = 20;
const JOIN_WINDOW: Duration = Duration::from_secs(60);

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<VoiceJoinRequest>,
) -> AppResult<Json<VoiceServerUpdate>> {
    let channel = channels::get(&state.db.pool, body.channel_id)
        .await?
        .filter(|channel| channel.guild_id == body.guild_id)
        .ok_or(AppError::NotFound)?;
    require_channel_permission(&state, &channel, user.id, Permissions::CONNECT).await?;
    if channel.kind != ChannelType::Voice {
        return Err(AppError::BadRequest(
            "channel_id must reference a voice channel".into(),
        ));
    }
    state.throttle(&format!("voice:{}", user.id), JOIN_LIMIT, JOIN_WINDOW)?;
    metrics::voice_join_total();
    let ssrc = rand::thread_rng().next_u32().max(1);
    let secret = &state.config.voice_token_secret;
    let (endpoint, token) = if secret.is_empty() {
        (None, None)
    } else {
        let claims = VoiceTokenClaims {
            user_id: user.id,
            guild_id: channel.guild_id,
            channel_id: channel.id,
            exp: unix_now_secs().saturating_add(state.config.voice_token_ttl_secs),
            ssrc,
        };
        let endpoint = format!(
            "{}:{}",
            state.config.public_host, state.config.voice_public_port
        );
        (Some(endpoint), Some(claims.encode_signed(secret)))
    };
    let joined = state.voice.join(user.id, channel.guild_id, channel.id);
    if let Some(previous) = joined
        .previous
        .filter(|previous| previous.guild_id != channel.guild_id)
    {
        let _ = state
            .events
            .send(voice_state::left_event(user.id, previous.guild_id));
    }
    if let Some(current) = state.voice.get(user.id) {
        let _ = state
            .events
            .send(voice_state::joined_event(user.id, current));
    }
    let participants = joined
        .participants
        .into_iter()
        .filter(|peer| presence::is_connected(*peer))
        .collect();
    Ok(Json(VoiceServerUpdate {
        guild_id: channel.guild_id,
        channel_id: channel.id,
        endpoint,
        token,
        ssrc,
        participants,
        ice_servers: state.config.stun_servers.clone(),
    }))
}

pub async fn leave(State(state): State<AppState>, user: AuthUser) -> AppResult<&'static str> {
    voice_state::leave(&state, user.id);
    Ok("ok")
}
