use super::admin::InstanceAdmin;
use super::guilds::{announce_arrival, announce_membership, known_user, require_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::presence;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use rcord_db::repos::{applications, discovery, guilds, moderation};
use rcord_proto::discovery::{
    ApplicationDiscovery, DiscoverQuery, DiscoverableApplication, DiscoverableGuild,
    DiscoveryVerificationRequest, GuildDiscovery, UpdateApplicationDiscoveryRequest,
    UpdateGuildDiscoveryRequest, DISCOVERY_NOT_PUBLIC, DISCOVERY_NOT_PUBLIC_CODE, DISCOVER_LISTED,
};
use rcord_proto::ids::{ApplicationId, GuildId, UserId};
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
        .route("/applications/discover", get(browse_applications))
        .route(
            "/applications/{application_id}/discovery",
            get(application_settings).patch(update_application),
        )
        .route("/admin/discovery/guilds/{guild_id}", patch(verify_guild))
        .route(
            "/admin/discovery/applications/{application_id}",
            patch(verify_application),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn throttle_browse(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("discover:{user_id}"), BROWSE_LIMIT, BROWSE_WINDOW)
}

fn throttle_change(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("discovery-change:{user_id}"),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )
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
    throttle_browse(&state, user.id)?;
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
            verified: entry.verified,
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
    throttle_change(&state, user.id)?;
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
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let member = known_user(&state, user.id).await?;
    if joined {
        super::raid::require_open(&state, guild_id).await?;
        guilds::add_member(&state.db.pool, guild_id, user.id).await?;
    }
    announce_membership(&state, user.id, &guild).await;
    if joined {
        announce_arrival(&state, guild.id, member).await;
        super::moderation::announce_kept_sanctions(&state, guild.id, user.id).await;
        super::automation_engine::member_joined(&state, guild.id, user.id);
        super::family::witness(
            &state,
            user.id,
            rcord_db::repos::family::Moment::Guild(guild.id),
        )
        .await;
        super::raid::after_join(&state, guild.id, user.id).await;
    }
    Ok(Json(InviteAcceptance {
        code: String::new(),
        guild_id,
        guild,
        joined,
    }))
}

async fn manageable_guilds(state: &AppState, user_id: UserId) -> AppResult<Vec<GuildId>> {
    let pool = &state.db.pool;
    let mut managed = Vec::new();
    for guild in guilds::list_for_user(pool, user_id).await? {
        if guilds::member_permissions(pool, guild.id, user_id)
            .await?
            .grants(Permissions::MANAGE_GUILD)
        {
            managed.push(guild.id);
        }
    }
    Ok(managed)
}

pub async fn browse_applications(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<DiscoverQuery>,
) -> AppResult<Json<Vec<DiscoverableApplication>>> {
    throttle_browse(&state, user.id)?;
    let category = query
        .app_category()
        .map_err(|message| AppError::BadRequest(message.into()))?;
    let search = query.search();
    let pool = &state.db.pool;
    let listed =
        discovery::listed_applications(pool, category, search.as_deref(), DISCOVER_LISTED).await?;
    let managed = if listed.is_empty() {
        Vec::new()
    } else {
        manageable_guilds(&state, user.id).await?
    };
    let mut found = Vec::with_capacity(listed.len());
    for entry in listed {
        let can_install = discovery::missing_from_any(pool, entry.bot_id, &managed).await?;
        found.push(DiscoverableApplication {
            id: entry.id,
            bot_id: entry.bot_id,
            name: entry.name,
            description: entry.description,
            category: entry.category,
            tags: entry.tags,
            icon_url: entry.icon_url,
            banner_url: entry.banner_url,
            guild_count: entry.guild_count,
            command_count: entry.command_count,
            verified: entry.verified,
            can_install,
        });
    }
    Ok(Json(found))
}

async fn owned_application(
    state: &AppState,
    application_id: u64,
    owner: UserId,
) -> AppResult<ApplicationId> {
    let application_id = ApplicationId::from_u64(application_id);
    applications::get(&state.db.pool, application_id)
        .await?
        .filter(|record| record.owner_id == owner)
        .map(|record| record.id)
        .ok_or(AppError::NotFound)
}

pub async fn application_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<Json<ApplicationDiscovery>> {
    let application_id = owned_application(&state, application_id, user.id).await?;
    Ok(Json(
        discovery::application_settings(&state.db.pool, application_id).await?,
    ))
}

pub async fn update_application(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
    Json(patch): Json<UpdateApplicationDiscoveryRequest>,
) -> AppResult<Json<ApplicationDiscovery>> {
    let application_id = owned_application(&state, application_id, user.id).await?;
    if patch.is_empty() {
        return Err(AppError::BadRequest(
            "is_discoverable, category or tags is required".into(),
        ));
    }
    throttle_change(&state, user.id)?;
    let pool = &state.db.pool;
    let current = discovery::application_settings(pool, application_id).await?;
    let next = patch
        .apply_to(&current)
        .map_err(|message| AppError::BadRequest(message.into()))?;
    if next.is_discoverable && next.category.is_none() {
        return Err(AppError::BadRequest(
            "choose a category before listing the application in Discover".into(),
        ));
    }
    discovery::save_application(pool, application_id, &next, now()).await?;
    Ok(Json(next))
}

pub async fn verify_guild(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(guild_id): Path<u64>,
    Json(body): Json<DiscoveryVerificationRequest>,
) -> AppResult<Json<GuildDiscovery>> {
    super::admin::throttle(&state, &admin)?;
    let guild_id = GuildId::from_u64(guild_id);
    let pool = &state.db.pool;
    if !discovery::set_guild_verified(pool, guild_id, body.verified).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(
        discovery::settings(pool, guild_id)
            .await?
            .ok_or(AppError::NotFound)?,
    ))
}

pub async fn verify_application(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(application_id): Path<u64>,
    Json(body): Json<DiscoveryVerificationRequest>,
) -> AppResult<Json<ApplicationDiscovery>> {
    super::admin::throttle(&state, &admin)?;
    let application_id = ApplicationId::from_u64(application_id);
    let pool = &state.db.pool;
    if !discovery::set_application_verified(pool, application_id, body.verified, now()).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(
        discovery::application_settings(pool, application_id).await?,
    ))
}
