use crate::auth::{generate_token, AuthUser};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::{guilds, invites};
use rcord_proto::ids::GuildId;
use rcord_proto::rest::Invite;

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Invite>> {
    let code = generate_token()[..8].to_string();
    let guild_id = GuildId::from_u64(guild_id);
    invites::insert(&state.db.pool, &code, guild_id, user.id).await?;
    Ok(Json(Invite { code, guild_id }))
}

pub async fn join(
    State(state): State<AppState>,
    user: AuthUser,
    Path(code): Path<String>,
) -> AppResult<Json<Invite>> {
    let invite = invites::get(&state.db.pool, &code)
        .await?
        .ok_or(AppError::NotFound)?;
    guilds::add_member(&state.db.pool, invite.guild_id, user.id).await?;
    invites::increment_uses(&state.db.pool, &code).await?;
    Ok(Json(invite))
}
