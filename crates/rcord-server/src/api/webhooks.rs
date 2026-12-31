use super::app_media;
use super::audit::Audit;
use super::guilds::require_member;
use super::layouts;
use super::messages::post_as_webhook;
use super::roles::require_channel_permission;
use crate::auth::{generate_token, Caller};
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use rcord_db::repos::webhooks::{self, NewWebhook, WebhookRecord};
use rcord_db::repos::{channels, guilds, roles, sessions};
use rcord_proto::ids::{ChannelId, GuildId, UserId, WebhookId};
use rcord_proto::interaction::{embeds_problem, AppMessage};
use rcord_proto::layout::{has_controls, is_laid_out, Components, LAYOUT_CONTROLS_REFUSED};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::Channel;
use rcord_proto::rest::{ChannelType, Message};
use rcord_proto::voice::constant_time_eq;
use rcord_proto::webhook::{
    execute_path, valid_webhook_name, webhook_username, CreateWebhookRequest,
    ExecuteWebhookRequest, Webhook, MAX_WEBHOOKS_PER_GUILD, WEBHOOK_EXECUTE_LIMIT,
    WEBHOOK_EXECUTE_WINDOW_SECS,
};
use rcord_proto::Permissions;
use std::time::Duration;

const CHANGE_LIMIT: u32 = 20;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const NAME_RULE: &str = "webhook names hold 1 to 80 characters";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/webhooks", get(list).post(create))
        .route("/webhooks/{webhook_id}", delete(remove))
        .route("/webhooks/{webhook_id}/{token}", post(execute))
}

pub fn present(record: &WebhookRecord) -> Webhook {
    Webhook {
        id: record.id,
        guild_id: record.guild_id,
        channel_id: record.channel_id,
        name: record.name.clone(),
        avatar_url: record.avatar_hash.clone(),
        created_by: record.created_by,
        created_at: record.created_at,
        token: None,
        url: None,
    }
}

async fn require_manager(state: &AppState, guild_id: GuildId, user_id: UserId) -> AppResult<()> {
    require_member(state, guild_id, user_id).await?;
    let granted = guilds::member_permissions(&state.db.pool, guild_id, user_id).await?;
    let restriction = super::moderation::restriction(state, guild_id, user_id, granted).await?;
    super::moderation::check_restriction(restriction, Permissions::MANAGE_WEBHOOKS)?;
    if granted.grants(Permissions::MANAGE_WEBHOOKS) || granted.grants(Permissions::MANAGE_GUILD) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

async fn require_channel_manager(
    state: &AppState,
    channel: &Channel,
    user_id: UserId,
    posting: bool,
) -> AppResult<()> {
    let granted = require_channel_permission(state, channel, user_id, Permissions::VIEW_CHANNEL)
        .await
        .map_err(|error| match error {
            AppError::Forbidden => AppError::NotFound,
            other => other,
        })?;
    let manages =
        granted.grants(Permissions::MANAGE_WEBHOOKS) || granted.grants(Permissions::MANAGE_GUILD);
    if manages && (!posting || granted.grants(Permissions::SEND_MESSAGES)) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub async fn list(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<Webhook>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    let visible: Vec<ChannelId> = roles::visible_channel_ids(&state.db.pool, guild_id, user.id)
        .await?
        .unwrap_or_default();
    let listed = webhooks::list_for_guild(&state.db.pool, guild_id).await?;
    Ok(Json(
        listed
            .iter()
            .filter(|record| visible.contains(&record.channel_id))
            .map(present)
            .collect(),
    ))
}

pub async fn create(
    State(state): State<AppState>,
    user: Caller,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateWebhookRequest>,
) -> AppResult<Json<Webhook>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_manager(&state, guild_id, user.id).await?;
    state.throttle(
        &format!("webhook-change:{}", user.id),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )?;
    let name =
        valid_webhook_name(&body.name).ok_or_else(|| AppError::BadRequest(NAME_RULE.into()))?;
    crate::system::refuse_reserved(&name)?;
    let channel = channels::get(&state.db.pool, body.channel_id)
        .await?
        .filter(|channel| channel.guild_id == guild_id)
        .ok_or(AppError::NotFound)?;
    require_channel_manager(&state, &channel, user.id, true).await?;
    if channel.kind != ChannelType::Text {
        return Err(AppError::BadRequest(
            "webhooks post in text channels only".into(),
        ));
    }
    let avatar = match body
        .avatar_url
        .as_deref()
        .filter(|raw| !raw.trim().is_empty())
    {
        Some(raw) => Some(app_media::resolve(&state, raw).await?),
        None => None,
    };
    let id: WebhookId = state.next_id().await;
    let token = generate_token();
    let token_hash = sessions::token_hash(&token);
    let username = webhook_username(id);
    let created_at = now();
    let created = webhooks::create(
        &state.db.pool,
        &NewWebhook {
            id,
            guild_id,
            channel_id: channel.id,
            name: &name,
            username: &username,
            avatar_hash: avatar.as_deref(),
            token_hash: &token_hash,
            created_by: user.id,
            created_at,
        },
        i64::try_from(MAX_WEBHOOKS_PER_GUILD).unwrap_or(i64::MAX),
    )
    .await?;
    if !created {
        return Err(AppError::BadRequest(format!(
            "a guild cannot have more than {MAX_WEBHOOKS_PER_GUILD} webhooks"
        )));
    }
    Audit::new(guild_id, user.id, AuditActionType::WebhookCreate)
        .target(id)
        .changes(serde_json::json!({ "name": name, "channel_id": channel.id }))
        .record(&state)
        .await;
    let url = execute_path(id, &token);
    Ok(Json(Webhook {
        token: Some(token),
        url: Some(url),
        ..present(&WebhookRecord {
            id,
            guild_id,
            channel_id: channel.id,
            name,
            avatar_hash: avatar,
            token_hash,
            created_by: Some(user.id),
            created_at,
        })
    }))
}

pub async fn remove(
    State(state): State<AppState>,
    user: Caller,
    Path(webhook_id): Path<u64>,
) -> AppResult<&'static str> {
    let record = webhooks::get(&state.db.pool, WebhookId::from_u64(webhook_id))
        .await?
        .ok_or(AppError::NotFound)?;
    require_manager(&state, record.guild_id, user.id).await?;
    if let Some(channel) = channels::get(&state.db.pool, record.channel_id).await? {
        require_channel_manager(&state, &channel, user.id, false).await?;
    }
    super::deletions::paced(&state, record.guild_id, user.id, async {
        let deleted = webhooks::delete(&state.db.pool, record.id, now()).await?;
        Ok(deleted.then_some(()))
    })
    .await?;
    Audit::new(record.guild_id, user.id, AuditActionType::WebhookDelete)
        .target(record.id)
        .changes(serde_json::json!({ "name": record.name, "channel_id": record.channel_id }))
        .record(&state)
        .await;
    Ok("ok")
}

pub async fn execute(
    State(state): State<AppState>,
    Path((webhook_id, token)): Path<(u64, String)>,
    Json(body): Json<ExecuteWebhookRequest>,
) -> AppResult<Json<Message>> {
    let record = webhooks::get(&state.db.pool, WebhookId::from_u64(webhook_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let presented = sessions::token_hash(&token);
    if !constant_time_eq(presented.as_bytes(), record.token_hash.as_bytes()) {
        return Err(AppError::NotFound);
    }
    state.throttle(
        &format!("webhook:{}", record.id),
        WEBHOOK_EXECUTE_LIMIT,
        Duration::from_secs(WEBHOOK_EXECUTE_WINDOW_SECS),
    )?;
    let channel = channels::get(&state.db.pool, record.channel_id)
        .await?
        .filter(|channel| channel.guild_id == record.guild_id)
        .ok_or(AppError::NotFound)?;
    let laid_out = is_laid_out(body.flags);
    if !laid_out {
        if let Some(problem) = embeds_problem(&body.embeds) {
            return Err(AppError::BadRequest(problem));
        }
    }
    let author_name = match body.username.as_deref() {
        Some(raw) => {
            let name =
                valid_webhook_name(raw).ok_or_else(|| AppError::BadRequest(NAME_RULE.into()))?;
            crate::system::refuse_reserved(&name)?;
            name
        }
        None => record.name.clone(),
    };
    let author_avatar_url = match body
        .avatar_url
        .as_deref()
        .filter(|raw| !raw.trim().is_empty())
    {
        Some(raw) => Some(app_media::resolve(&state, raw).await?),
        None => record.avatar_hash.clone(),
    };
    let ignored = Components::default();
    let parts = layouts::parts(
        &state,
        layouts::Asked {
            content: &body.content,
            embeds: &body.embeds,
            components: if laid_out { &body.components } else { &ignored },
            flags: body.flags,
            files: &[],
        },
    )
    .await?;
    if has_controls(&parts.layout) {
        return Err(layouts::invalid(LAYOUT_CONTROLS_REFUSED));
    }
    let app = AppMessage {
        webhook_id: Some(record.id),
        author_name: Some(author_name),
        author_avatar_url,
        ..parts
    };
    Ok(Json(
        post_as_webhook(&state, &channel, record.id, &body.content, app).await?,
    ))
}
