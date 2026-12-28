use super::guilds::require_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::{roles, safety};
use rcord_proto::channel_tools::{RoleChannelPreview, RolePreview};
use rcord_proto::ids::{ChannelId, GuildId, RoleId};
use rcord_proto::Permissions;
use std::time::Duration;

const PREVIEW_LIMIT: u32 = 60;
const PREVIEW_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/guilds/{guild_id}/roles/{role_id}/preview", get(preview))
}

pub async fn preview(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, role_id)): Path<(u64, u64)>,
) -> AppResult<Json<RolePreview>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    state.throttle(
        &format!("role-preview:{}", user.id),
        PREVIEW_LIMIT,
        PREVIEW_WINDOW,
    )?;
    let found = roles::role_preview(&state.db.pool, guild_id, RoleId::from_u64(role_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let rooms: Vec<ChannelId> = found.channels.iter().map(|(id, _)| *id).collect();
    let shut = safety::shut_rooms(&state.db.pool, user.id, &rooms).await?;
    Ok(Json(RolePreview {
        guild_id,
        role_id: found.role.id,
        role_name: found.role.name,
        permissions: found.base,
        channels: found
            .channels
            .into_iter()
            .filter(|(channel_id, _)| !shut.contains(channel_id))
            .map(|(channel_id, permissions)| RoleChannelPreview {
                channel_id,
                permissions,
            })
            .collect(),
    }))
}
