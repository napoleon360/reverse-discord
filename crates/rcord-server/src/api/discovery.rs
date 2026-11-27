use super::guilds::{announce_arrival, announce_membership, known_user, require_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::presence;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::{channels, discovery, guilds, moderation};
use rcord_proto::discovery::{
    DiscoverQuery, DiscoverableGuild, GuildDiscovery, UpdateGuildDiscoveryRequest,
    DISCOVERY_NOT_PUBLIC, DISCOVERY_NOT_PUBLIC_CODE, DISCOVER_LISTED,
};
use rcord_proto::ids::GuildId;
use rcord_proto::rest::InviteAcceptance;
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const BROWSE_LIMIT: u32 = 60;
const BROWSE_WINDOW: Duration = Duration::from_secs(60);
const CHANGE_LIMIT: u32 = 20;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const JOIN_LIMIT: u32 = 20;
const JOIN_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/discover", get(browse))
        .route("/guilds/{guild_id}/discovery", get(settings).patch(update))
        .route("/guilds/{guild_id}/discover-join", post(join))
}

fn not_public() -> AppError {
    AppError::Refused(ProtoError::new(
        DISCOVERY_NOT_PUBLIC_CODE,
        DISCOVERY_NOT_PUBLIC,
    ))
}

pub async fn browse(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<DiscoverQuery>,
) -> AppResult<Json<Vec<DiscoverableGuild>>> {
    state.throttle(
        &format!("discover:{}", user.id),
        BROWSE_LIMIT,
        BROWSE_WINDOW,
    )?;
    let category = query
        .category()
        .map_err(|message| AppError::BadRequest(message.into()))?;
    let search = query.search();
    let listed = discovery::listed(
        &state.db.pool,
        user.id,
        category,
        search.as_deref(),
        DISCOVER_LISTED,
    )
    .await?;
    let mut found = Vec::with_capacity(listed.len());
    for entry in listed {
        let members: Vec<_> = guilds::list_members(&state.db.pool, entry.id)
            .await?
            .into_iter()
            .map(|member| member.id)
            .collect();
        found.push(DiscoverableGuild {
            id: entry.id,
            name: entry.name,
            description: entry.description,
            category: entry.category,
            icon_url: entry.icon_url,
            banner_url: entry.banner_url,
            member_count: entry.member_count,
            online_count: presence::online_count(&members),
            joined: entry.joined,
        });
    }
    Ok(Json(found))
}

pub async fn settings(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildDiscovery>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    Ok(Json(
        discovery::settings(&state.db.pool, guild_id)
            .await?
            .ok_or(AppError::NotFound)?,
    ))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(patch): Json<UpdateGuildDiscoveryRequest>,
) -> AppResult<Json<GuildDiscovery>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "is_discoverable, category or description is required".into(),
        ));
    }
    state.throttle(
        &format!("discovery-change:{}", user.id),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )?;
    let current = discovery::settings(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let next = patch
        .apply_to(&current)
        .map_err(|message| AppError::BadRequest(message.into()))?;
    if next.is_discoverable && next.category.is_none() {
        return Err(AppError::BadRequest(
            "choose a category before listing the server in Discover".into(),
        ));
    }
    discovery::save(&state.db.pool, guild_id, &next).await?;
    Ok(Json(next))
}

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<InviteAcceptance>> {
    state.throttle(&format!("join:{}", user.id), JOIN_LIMIT, JOIN_WINDOW)?;
    let guild_id = GuildId::from_u64(guild_id);
    if !discovery::is_listed(&state.db.pool, guild_id).await? {
        return Err(not_public());
    }
    if moderation::is_banned(&state.db.pool, guild_id, user.id).await? {
        return Err(AppError::Forbidden);
    }
    let joined = !guilds::is_member(&state.db.pool, guild_id, user.id).await?;
    if joined {
        guilds::add_member(&state.db.pool, guild_id, user.id).await?;
    }
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let listed = channels::list_guild(&state.db.pool, guild.id).await?;
    announce_membership(&state, user.id, &guild, listed).await?;
    if joined {
        let member = known_user(&state, user.id).await?;
        announce_arrival(&state, guild.id, member);
        super::automation_engine::member_joined(&state, guild.id, user.id);
    }
    Ok(Json(InviteAcceptance {
        code: String::new(),
        guild_id,
        guild,
        joined,
    }))
}
