use super::admin::{self, InstanceAdmin};
use super::audit::Audit;
use super::guilds::{require_member, require_permission};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use rcord_db::repos::{guilds, tags, users};
use rcord_proto::gateway::{GUILD_UPDATE, USER_UPDATE};
use rcord_proto::identity::{
    validated_tag, GuildTag, GuildTagRequest, TagCard, TagGuild, WearableTag,
};
use rcord_proto::ids::{GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::Permissions;
use serde_json::json;
use std::time::Duration;

const TAG_EDIT_LIMIT: u32 = 10;
const TAG_EDIT_WINDOW: Duration = Duration::from_secs(600);
const TAG_CARD_LIMIT: u32 = 60;
const TAG_CARD_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/guilds/{guild_id}/tag",
            get(show).put(replace).delete(remove),
        )
        .route("/guilds/{guild_id}/tag-card", get(card))
        .route("/users/@me/tags", get(wearable))
        .route("/admin/guilds/{guild_id}/tag", delete(admin_reset))
}

fn announce_tag(state: &AppState, guild: &rcord_proto::rest::Guild, tag: Option<&GuildTag>) {
    let mut payload = GatewayEvent::payload(guild);
    if let Some(object) = payload.as_object_mut() {
        object.insert("tag".into(), GatewayEvent::payload(&tag));
    }
    let _ = state
        .events
        .send(GatewayEvent::guild(guild.id, GUILD_UPDATE, payload));
}

pub(crate) fn announce_wearers(state: &AppState, wearers: Vec<UserId>, guild_id: Option<GuildId>) {
    if wearers.is_empty() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        for user_id in wearers {
            announce_wearer(&state, user_id, guild_id).await;
        }
    });
}

async fn announce_wearer(state: &AppState, user_id: UserId, guild_id: Option<GuildId>) {
    let found = match users::find_by_id(&state.db.pool, user_id).await {
        Ok(found) => found,
        Err(error) => {
            tracing::warn!(%error, %user_id, "tag wearer not reloaded");
            return;
        }
    };
    let Some(profile) = found else {
        return;
    };
    if let Err(error) = super::users::announce_profile(state, &profile).await {
        tracing::warn!(?error, %user_id, "tag wearer not announced");
        return;
    }
    if let Some(guild_id) = guild_id {
        if let Ok(dressed) = users::with_cosmetics(&state.db.pool, profile).await {
            let _ = state.events.send(GatewayEvent::guild(
                guild_id,
                USER_UPDATE,
                GatewayEvent::payload(&dressed),
            ));
        }
    }
}

pub(crate) fn release_departed(state: &AppState, guild_id: GuildId, user_id: UserId) {
    let state = state.clone();
    tokio::spawn(async move {
        match tags::drop_worn(&state.db.pool, guild_id, user_id).await {
            Ok(true) => announce_wearer(&state, user_id, Some(guild_id)).await,
            Ok(false) => {}
            Err(error) => tracing::warn!(%error, %user_id, "departed tag not released"),
        }
    });
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Option<GuildTag>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_member(&state, guild_id, user.id).await?;
    Ok(Json(tags::get(&state.db.pool, guild_id).await?))
}

pub async fn replace(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<GuildTagRequest>,
) -> AppResult<Json<GuildTag>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let tag = validated_tag(&body).map_err(|issue| AppError::BadRequest(issue.message()))?;
    state.throttle(
        &format!("guild-tag:{guild_id}"),
        TAG_EDIT_LIMIT,
        TAG_EDIT_WINDOW,
    )?;
    let pool = &state.db.pool;
    let previous = tags::get(pool, guild_id).await?;
    if !tags::set(pool, guild_id, &tag).await? {
        return Err(AppError::NotFound);
    }
    Audit::new(guild_id, user.id, AuditActionType::GuildTagUpdate)
        .target(guild_id)
        .changes(json!({ "tag": { "old": previous, "new": tag } }))
        .record(&state)
        .await;
    if let Some(guild) = guilds::get(pool, guild_id).await? {
        announce_tag(&state, &guild, Some(&tag));
    }
    announce_wearers(&state, tags::wearers(pool, guild_id).await?, None);
    Ok(Json(tag))
}

async fn cleared(state: &AppState, guild_id: GuildId, audit: Audit) -> AppResult<&'static str> {
    let pool = &state.db.pool;
    let previous = tags::get(pool, guild_id).await?;
    let wearers = tags::clear(pool, guild_id)
        .await?
        .ok_or(AppError::NotFound)?;
    audit
        .target(guild_id)
        .changes(json!({ "tag": { "old": previous, "new": null } }))
        .record(state)
        .await;
    if let Some(guild) = guilds::get(pool, guild_id).await? {
        announce_tag(state, &guild, None);
    }
    announce_wearers(state, wearers, Some(guild_id));
    Ok("ok")
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    state.throttle(
        &format!("guild-tag:{guild_id}"),
        TAG_EDIT_LIMIT,
        TAG_EDIT_WINDOW,
    )?;
    cleared(
        &state,
        guild_id,
        Audit::new(guild_id, user.id, AuditActionType::GuildTagDelete),
    )
    .await
}

pub async fn admin_reset(
    State(state): State<AppState>,
    admin: InstanceAdmin,
    Path(guild_id): Path<u64>,
) -> AppResult<&'static str> {
    admin.require_sudo()?;
    admin::throttle(&state, &admin)?;
    let guild_id = GuildId::from_u64(guild_id);
    cleared(
        &state,
        guild_id,
        Audit::new(guild_id, admin.id, AuditActionType::GuildTagDelete)
            .reason(Some("instance administration".into())),
    )
    .await
}

pub async fn card(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<TagCard>> {
    state.throttle(
        &format!("tag-card:{}", user.id),
        TAG_CARD_LIMIT,
        TAG_CARD_WINDOW,
    )?;
    let guild_id = GuildId::from_u64(guild_id);
    let standing = tags::standing(&state.db.pool, guild_id, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let open = standing.member || (standing.discoverable && !standing.banned);
    Ok(Json(TagCard {
        text: standing.tag.text,
        badge: standing.tag.badge,
        color: standing.tag.color,
        private: !open,
        guild: open.then_some(TagGuild {
            id: guild_id,
            name: standing.name,
            icon_url: standing.icon_url,
            member_count: standing.member_count,
            member: standing.member,
            joinable: !standing.member,
        }),
    }))
}

pub async fn wearable(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<WearableTag>>> {
    Ok(Json(tags::wearable(&state.db.pool, user.id).await?))
}
