use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::Json;
use rcord_db::repos::{channels, guilds};
use rcord_proto::gateway::GuildCreateEvent;
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::rest::{Channel, ChannelType, CreateGuildRequest, Guild, User};
use rcord_proto::Permissions;

const NAME_MAX_CHARS: usize = 64;

pub(super) fn validated_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    if (1..=NAME_MAX_CHARS).contains(&name.chars().count()) {
        Ok(name.to_string())
    } else {
        Err(AppError::BadRequest(format!(
            "name must contain between 1 and {NAME_MAX_CHARS} characters"
        )))
    }
}

pub(super) async fn require_member(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
) -> AppResult<()> {
    if guilds::is_member(&state.db.pool, guild_id, user_id).await? {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

pub(super) async fn require_permission(
    state: &AppState,
    guild_id: GuildId,
    user_id: UserId,
    required: Permissions,
) -> AppResult<()> {
    require_member(state, guild_id, user_id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    if granted.grants(required) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

pub async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Guild>>> {
    Ok(Json(guilds::list_for_user(&state.db.pool, user.id).await?))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateGuildRequest>,
) -> AppResult<Json<Guild>> {
    let name = validated_name(&body.name)?;
    let guild = Guild {
        id: state.next_id().await,
        name,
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
    announce_membership(&state, user.id, &guild, vec![general, voice]);
    Ok(Json(guild))
}

pub(super) fn announce_membership(
    state: &AppState,
    user_id: UserId,
    guild: &Guild,
    channels: Vec<Channel>,
) {
    let payload = GuildCreateEvent {
        guild: guild.clone(),
        channels,
    };
    let _ = state.events.send(GatewayEvent::joined(
        user_id,
        guild.id,
        "GUILD_CREATE",
        serde_json::to_value(&payload).unwrap_or_default(),
    ));
}

pub async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Guild>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    let guild = guilds::get(&state.db.pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(guild))
}

pub async fn members(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<User>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(guilds::list_members(&state.db.pool, guild_id).await?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_rejected(raw: &str) -> bool {
        matches!(validated_name(raw), Err(AppError::BadRequest(_)))
    }

    #[test]
    fn names_are_trimmed_and_limited_to_64_characters() {
        assert_eq!(validated_name("  général \n").unwrap(), "général");
        assert_eq!(validated_name(&"é".repeat(64)).unwrap(), "é".repeat(64));
        assert!(is_rejected(""));
        assert!(is_rejected(" \t "));
        assert!(is_rejected(&"é".repeat(65)));
    }
}
