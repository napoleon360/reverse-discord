use super::guilds::{require_member, require_permission, validated_name};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::channels;
use rcord_proto::ids::GuildId;
use rcord_proto::rest::{Channel, ChannelType, CreateChannelRequest};
use rcord_proto::Permissions;

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<Channel>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(channels::list_guild(&state.db.pool, guild_id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateChannelRequest>,
) -> AppResult<Json<Channel>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_CHANNELS).await?;
    let name = validated_name(&body.name)?;
    if let Some(parent_id) = body.parent_id {
        let parent = channels::get(&state.db.pool, parent_id).await?;
        let is_category_of_guild = parent.is_some_and(|parent| {
            parent.guild_id == guild_id && parent.kind == ChannelType::Category
        });
        if !is_category_of_guild {
            return Err(AppError::BadRequest(
                "parent_id must reference a category of the same guild".into(),
            ));
        }
    }
    let ch = Channel {
        id: state.next_id().await,
        guild_id,
        name,
        kind: body.kind,
        parent_id: body.parent_id,
        position: 0,
    };
    channels::insert(&state.db.pool, &ch).await?;
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        "CHANNEL_CREATE",
        serde_json::to_value(&ch).unwrap_or_default(),
    ));
    Ok(Json(ch))
}
