use super::guilds::{announce_membership, require_member};
use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::{channels, guilds, invites};
use rcord_proto::ids::GuildId;
use rcord_proto::rest::{CreateInviteRequest, Invite};
use std::time::Duration;

const CODE_CHARS: usize = 16;
const MAX_USES_LIMIT: i64 = 10_000;
const MAX_TTL_SECS: i64 = 30 * 24 * 3600;
const CREATE_LIMIT: u32 = 20;
const CREATE_WINDOW: Duration = Duration::from_secs(600);
const JOIN_ATTEMPTS: u32 = 20;
const JOIN_WINDOW: Duration = Duration::from_secs(60);

fn invite_options(body: &[u8]) -> AppResult<CreateInviteRequest> {
    let options = if body.is_empty() {
        CreateInviteRequest {
            max_uses: None,
            ttl_secs: None,
        }
    } else {
        serde_json::from_slice::<CreateInviteRequest>(body)
            .map_err(|_| AppError::BadRequest("invalid invite options".into()))?
    };
    let uses_ok = options
        .max_uses
        .is_none_or(|uses| (1..=MAX_USES_LIMIT).contains(&uses));
    let ttl_ok = options
        .ttl_secs
        .is_none_or(|ttl| (1..=MAX_TTL_SECS).contains(&ttl));
    if uses_ok && ttl_ok {
        Ok(options)
    } else {
        Err(AppError::BadRequest(
            "max_uses must be 1 to 10000 and ttl_secs 1 to 2592000".into(),
        ))
    }
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    body: Bytes,
) -> AppResult<Json<Invite>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let options = invite_options(&body)?;
    state.throttle(&format!("invite:{}", user.id), CREATE_LIMIT, CREATE_WINDOW)?;
    let code = generate_token()[..CODE_CHARS].to_string();
    invites::insert_with_limits(
        &state.db.pool,
        &code,
        guild_id,
        user.id,
        options.max_uses,
        options.ttl_secs,
    )
    .await?;
    Ok(Json(Invite { code, guild_id }))
}

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
) -> AppResult<Json<Invite>> {
    state.throttle(&format!("join:{}", user.id), JOIN_ATTEMPTS, JOIN_WINDOW)?;
    let invite = invites::redeem(&state.db.pool, &code, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    if let Some(guild) = guilds::get(&state.db.pool, invite.guild_id).await? {
        let listed = channels::list_guild(&state.db.pool, guild.id).await?;
        announce_membership(&state, user.id, &guild, listed);
    }
    Ok(Json(invite))
}
