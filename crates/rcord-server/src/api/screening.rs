use super::guilds::{require_member, require_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::screening;
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::screening::{
    validated_screening, GuildScreeningEvent, MemberScreeningEvent, Screening,
    UpdateScreeningRequest, GUILD_SCREENING_UPDATE, MEMBER_SCREENING_UPDATE, SCREENING_REQUIRED,
    SCREENING_REQUIRED_CODE,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const UPDATE_LIMIT: u32 = 10;
const UPDATE_WINDOW: Duration = Duration::from_secs(60);
const ACCEPT_LIMIT: u32 = 10;
const ACCEPT_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/screening", get(show).put(update))
        .route("/guilds/{guild_id}/screening/accept", post(accept))
}

pub fn refusal() -> AppError {
    AppError::Refused(ProtoError::new(SCREENING_REQUIRED_CODE, SCREENING_REQUIRED))
}

pub async fn require_screened(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<()> {
    if screening::is_pending(&state.db.pool, guild_id, user_id).await? {
        Err(refusal())
    } else {
        Ok(())
    }
}

fn view(guild_id: GuildId, stored: screening::StoredScreening, pending: bool) -> Screening {
    Screening {
        guild_id,
        enabled: stored.enabled,
        description: stored.description,
        rules: stored.rules,
        pending,
        updated_at: stored.updated_at,
    }
}

pub(super) fn tell_member(state: &AppState, guild_id: GuildId, user_id: UserId, pending: bool) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        MEMBER_SCREENING_UPDATE,
        GatewayEvent::payload(&MemberScreeningEvent {
            guild_id,
            user_id,
            pending,
        }),
    ));
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Screening>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let stored = screening::get(&state.db.pool, guild_id).await?;
    let pending = screening::is_pending(&state.db.pool, guild_id, user.id).await?;
    Ok(Json(view(guild_id, stored, pending)))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<UpdateScreeningRequest>,
) -> AppResult<Json<Screening>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let cleaned =
        validated_screening(&body).map_err(|issue| AppError::BadRequest(issue.reason()))?;
    state.throttle(
        &format!("screening:{}", user.id),
        UPDATE_LIMIT,
        UPDATE_WINDOW,
    )?;
    let now = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    let saved = screening::save(&state.db.pool, guild_id, &cleaned, now).await?;
    let shown = view(guild_id, saved.screening, false);
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_SCREENING_UPDATE,
        GatewayEvent::payload(&GuildScreeningEvent::from(&shown)),
    ));
    for released in saved.released {
        tell_member(&state, guild_id, released, false);
    }
    Ok(Json(shown))
}

pub async fn accept(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Screening>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    state.throttle(
        &format!("screening-accept:{}", user.id),
        ACCEPT_LIMIT,
        ACCEPT_WINDOW,
    )?;
    if screening::accept(&state.db.pool, guild_id, user.id).await? {
        tell_member(&state, guild_id, user.id, false);
        super::guide::progressed(&state, guild_id, user.id);
    }
    let stored = screening::get(&state.db.pool, guild_id).await?;
    Ok(Json(view(guild_id, stored, false)))
}
