use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::{channels, guilds};
use rcord_proto::ids::GuildId;
use rcord_proto::rest::{Channel, ChannelType, CreateGuildRequest, Guild};

pub async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Guild>>> {
    Ok(Json(guilds::list_for_user(&state.db.pool, user.id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateGuildRequest>,
) -> AppResult<Json<Guild>> {
    if body.name.trim().is_empty() {
        return Err(AppError::BadRequest("name required".into()));
    }
    let guild = Guild {
        id: state.next_id().await,
        name: body.name,
        owner_id: user.id,
    };
    guilds::insert(&state.db.pool, &guild).await?;
    let general = Channel {
        id: state.next_id().await,
        guild_id: guild.id,
        name: "general".into(),
        kind: ChannelType::Text,
        parent_id: None,
        position: 0,
    };
    channels::insert(&state.db.pool, &general).await?;
    let voice = Channel {
        id: state.next_id().await,
        guild_id: guild.id,
        name: "General".into(),
        kind: ChannelType::Voice,
        parent_id: None,
        position: 1,
    };
    channels::insert(&state.db.pool, &voice).await?;
    Ok(Json(guild))
}

pub async fn get(
    State(state): State<AppState>,
    _user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Guild>> {
    let guild = guilds::get(&state.db.pool, GuildId::from_u64(guild_id))
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(guild))
}
