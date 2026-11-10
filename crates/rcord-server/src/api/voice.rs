use crate::auth::{generate_token, AuthUser};
use crate::error::AppResult;
use crate::metrics;
use crate::state::AppState;
use axum::extract::State;
use axum::Json;
use rcord_proto::voice::{VoiceJoinRequest, VoiceServerUpdate};

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<VoiceJoinRequest>,
) -> AppResult<Json<VoiceServerUpdate>> {
    let _ = user;
    metrics::voice_join_total();
    let token = generate_token();
    Ok(Json(VoiceServerUpdate {
        guild_id: body.guild_id,
        channel_id: body.channel_id,
        endpoint: format!(
            "{}:{}",
            state.config.public_host, state.config.voice_public_port
        ),
        token,
    }))
}
