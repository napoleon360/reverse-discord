use super::guilds::require_member;
use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::put;
use axum::{Json, Router};
use rcord_db::repos::channel_prefs;
use rcord_proto::channel_tools::{
    GuildChannelPrefs, UpdateGuildChannelPrefsRequest, USER_GUILD_SETTINGS_UPDATE,
};
use rcord_proto::ids::GuildId;
use std::time::Duration;

const PREFS_LIMIT: u32 = 30;
const PREFS_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/users/@me/guilds/{guild_id}/channel-prefs", put(update))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateGuildChannelPrefsRequest>,
) -> AppResult<Json<GuildChannelPrefs>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    state.throttle(
        &format!("channel-prefs:{}", user.id),
        PREFS_LIMIT,
        PREFS_WINDOW,
    )?;
    let now = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    channel_prefs::set_hide_muted(
        &state.db.pool,
        user.id,
        guild_id,
        body.hide_muted_channels,
        now,
    )
    .await?;
    let prefs = GuildChannelPrefs {
        guild_id,
        hide_muted_channels: body.hide_muted_channels,
    };
    let _ = state.events.send(GatewayEvent::user(
        user.id,
        USER_GUILD_SETTINGS_UPDATE,
        GatewayEvent::payload(&prefs),
    ));
    Ok(Json(prefs))
}
