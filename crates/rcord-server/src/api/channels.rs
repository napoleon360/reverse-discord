use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::channels;
use rcord_proto::ids::GuildId;
use rcord_proto::rest::{Channel, CreateChannelRequest};

pub async fn list(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<Channel>>> {
    Ok(Json(
        channels::list_guild(&state.db.pool, GuildId::from_u64(guild_id)).await?,
    ))
}

pub async fn create(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateChannelRequest>,
) -> AppResult<Json<Channel>> {
    let ch = Channel {
        id: state.next_id().await,
        guild_id: GuildId::from_u64(guild_id),
        name: body.name,
        kind: body.kind,
        parent_id: body.parent_id,
        position: 0,
    };
    channels::insert(&state.db.pool, &ch).await?;
    Ok(Json(ch))
}
