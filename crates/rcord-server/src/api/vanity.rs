use super::audit::Audit;
use super::guilds::require_permission;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::vanities::{self, Claim};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::vanity::{
    validated_slug, GuildVanity, UpdateVanityRequest, VanityIssue, VANITY_HOARDING,
    VANITY_HOARDING_CODE, VANITY_RESERVED, VANITY_RESERVED_CODE, VANITY_SHAPE, VANITY_TAKEN,
    VANITY_TAKEN_CODE,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 10;
const CHANGE_WINDOW: Duration = Duration::from_secs(600);
const DAY_LIMIT: u32 = 30;
const DAY: Duration = Duration::from_secs(86_400);

pub fn routes() -> Router<AppState> {
    Router::new().route(
        "/guilds/{guild_id}/vanity",
        get(show).put(update).delete(remove),
    )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn refused(code: i32, reason: &str) -> AppError {
    AppError::Refused(ProtoError::new(code, reason))
}

async fn require_manager(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<()> {
    require_permission(state, guild_id, user_id, Permissions::MANAGE_GUILD).await?;
    Ok(())
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("vanity:{user_id}"), CHANGE_LIMIT, CHANGE_WINDOW)
}

async fn record(
    state: &AppState,
    guild_id: GuildId,
    actor: UserId,
    previous: Option<String>,
    slug: Option<&str>,
) {
    Audit::new(guild_id, actor, AuditActionType::VanityUpdate)
        .changes(serde_json::json!({ "previous": previous, "slug": slug }))
        .record(state)
        .await;
}

async fn view(state: &AppState, guild_id: GuildId) -> AppResult<Json<GuildVanity>> {
    Ok(Json(
        vanities::of_guild(&state.db.pool, guild_id, now()).await?,
    ))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildVanity>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    view(&state, guild_id).await
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateVanityRequest>,
) -> AppResult<Json<GuildVanity>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    throttle(&state, user.id)?;
    let slug = validated_slug(&body.slug).map_err(|issue| match issue {
        VanityIssue::Shape => AppError::BadRequest(VANITY_SHAPE.into()),
        VanityIssue::Reserved => refused(VANITY_RESERVED_CODE, VANITY_RESERVED),
    })?;
    state.throttle(&format!("vanity-day:{}", user.id), DAY_LIMIT, DAY)?;
    match vanities::claim(&state.db.pool, guild_id, &slug, now()).await? {
        Claim::Taken => return Err(refused(VANITY_TAKEN_CODE, VANITY_TAKEN)),
        Claim::Hoarding(until) => {
            return Err(refused(
                VANITY_HOARDING_CODE,
                &format!("{VANITY_HOARDING} {until}"),
            ))
        }
        Claim::Kept => {}
        Claim::Claimed { previous } => {
            record(&state, guild_id, user.id, previous, Some(&slug)).await;
        }
    }
    view(&state, guild_id).await
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<GuildVanity>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    throttle(&state, user.id)?;
    if let Some(previous) = vanities::close(&state.db.pool, guild_id, now()).await? {
        record(&state, guild_id, user.id, Some(previous), None).await;
    }
    view(&state, guild_id).await
}
