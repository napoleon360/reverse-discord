use super::audit::Audit;
use super::emojis::stored_reaction;
use super::guilds::require_permission;
use super::roles::may_delegate_role;
use super::unseen::Unseen;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::automations::{self, Identity, WriteOutcome};
use rcord_db::repos::{applications, channels, messages, roles};
use rcord_proto::application::bot_username;
use rcord_proto::automation::{
    actions_problem, automation_name, cooldown_for, normalized_trigger, Automation,
    AutomationAction, AutomationTrigger, AutomationsUpdateEvent, CreateAutomationRequest,
    UpdateAutomationRequest, AUTOMATION_AUTHOR_NAME, AUTOMATION_COMMAND_TAKEN,
    AUTOMATION_COMMAND_TAKEN_CODE, AUTOMATION_LIMIT, AUTOMATION_LIMIT_CODE,
    AUTOMATION_ROLE_REFUSED, AUTOMATION_ROLE_REFUSED_CODE, GUILD_AUTOMATIONS_UPDATE,
};
use rcord_proto::ids::{AutomationId, ChannelId, GuildId, UserId};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::rest::ChannelType;
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 30;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const UNSEEN_RULE: &str =
    "this automation uses a room that you cannot see: its trigger and its actions stay as they are";
const NAME_RULE: &str = "name must contain between 1 and 100 printable characters";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/guilds/{guild_id}/automations", get(list).post(create))
        .route(
            "/guilds/{guild_id}/automations/{automation_id}",
            get(show).patch(update).delete(remove),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn role_refused() -> AppError {
    AppError::Refused(ProtoError::new(
        AUTOMATION_ROLE_REFUSED_CODE,
        AUTOMATION_ROLE_REFUSED,
    ))
}

fn command_taken() -> AppError {
    AppError::Proto(ProtoError::new(
        AUTOMATION_COMMAND_TAKEN_CODE,
        AUTOMATION_COMMAND_TAKEN,
    ))
}

fn throttle(state: &AppState, actor: UserId) -> AppResult<()> {
    state.throttle(&format!("automation:{actor}"), CHANGE_LIMIT, CHANGE_WINDOW)
}

async fn usable_channel(
    state: &AppState,
    guild_id: GuildId,
    editor: UserId,
    channel_id: ChannelId,
    required: Permissions,
) -> AppResult<()> {
    let channel = channels::get(&state.db.pool, channel_id)
        .await?
        .filter(|channel| channel.guild_id == guild_id && channel.kind == ChannelType::Text)
        .ok_or_else(|| {
            AppError::BadRequest("automations act in text channels of this server".into())
        })?;
    let granted = roles::channel_permissions(&state.db.pool, guild_id, channel.id, editor).await?;
    if granted.is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL | required)) {
        Ok(())
    } else {
        Err(AppError::Forbidden)
    }
}

async fn checked_trigger(
    state: &AppState,
    guild_id: GuildId,
    editor: UserId,
    raw: AutomationTrigger,
) -> AppResult<AutomationTrigger> {
    let trigger = normalized_trigger(raw).map_err(AppError::BadRequest)?;
    match &trigger {
        AutomationTrigger::MemberJoin => Ok(trigger),
        AutomationTrigger::SlashCommand { name, .. } => {
            let bots = applications::guild_commands(&state.db.pool, guild_id).await?;
            if bots.iter().any(|listed| listed.command.name == *name) {
                return Err(command_taken());
            }
            Ok(trigger)
        }
        AutomationTrigger::KeywordMatch { channel_id, .. } => {
            if let Some(channel_id) = channel_id {
                usable_channel(state, guild_id, editor, *channel_id, Permissions::empty()).await?;
            }
            Ok(trigger)
        }
        AutomationTrigger::ReactionAdd {
            channel_id,
            message_id,
            emoji,
            remove_on_unreact,
        } => {
            usable_channel(state, guild_id, editor, *channel_id, Permissions::empty()).await?;
            messages::get(&state.db.pool, *message_id)
                .await?
                .filter(|message| message.channel_id == *channel_id && message.thread_id.is_none())
                .ok_or_else(|| {
                    AppError::BadRequest("message_id must name a message of that channel".into())
                })?;
            Ok(AutomationTrigger::ReactionAdd {
                channel_id: *channel_id,
                message_id: *message_id,
                emoji: stored_reaction(emoji)?,
                remove_on_unreact: *remove_on_unreact,
            })
        }
    }
}

async fn checked_actions(
    state: &AppState,
    guild_id: GuildId,
    editor: UserId,
    trigger: &AutomationTrigger,
    actions: Vec<AutomationAction>,
) -> AppResult<Vec<AutomationAction>> {
    if let Some(problem) = actions_problem(trigger.kind(), &actions) {
        return Err(AppError::BadRequest(problem));
    }
    for action in &actions {
        if let Some(role_id) = action.role_id() {
            let role = roles::get(&state.db.pool, guild_id, role_id)
                .await?
                .ok_or_else(|| {
                    AppError::BadRequest("role_id must name a role of this server".into())
                })?;
            if !may_delegate_role(state, guild_id, editor, &role).await? {
                return Err(role_refused());
            }
        }
        if let Some(channel_id) = action.target_channel() {
            usable_channel(
                state,
                guild_id,
                editor,
                channel_id,
                Permissions::SEND_MESSAGES,
            )
            .await?;
        }
    }
    Ok(actions)
}

fn announce(state: &AppState, guild_id: GuildId) {
    let _ = state.events.send(GatewayEvent::guild(
        guild_id,
        GUILD_AUTOMATIONS_UPDATE,
        GatewayEvent::payload(&AutomationsUpdateEvent { guild_id }),
    ));
}

fn written(outcome: WriteOutcome) -> AppResult<()> {
    match outcome {
        WriteOutcome::Written => Ok(()),
        WriteOutcome::Missing => Err(AppError::NotFound),
        WriteOutcome::LimitReached => Err(AppError::Proto(ProtoError::new(
            AUTOMATION_LIMIT_CODE,
            AUTOMATION_LIMIT,
        ))),
        WriteOutcome::CommandTaken => Err(command_taken()),
    }
}

fn summary(automation: &Automation) -> serde_json::Value {
    serde_json::json!({
        "name": automation.name,
        "trigger": automation.trigger.kind(),
        "enabled": automation.enabled,
        "actions": automation.actions.iter().map(AutomationAction::kind).collect::<Vec<_>>(),
        "cooldown_secs": automation.cooldown_secs,
    })
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
) -> AppResult<Json<Vec<Automation>>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let listed = automations::list(&state.db.pool, guild_id).await?;
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    Ok(Json(
        listed
            .into_iter()
            .map(|automation| unseen.automation(automation))
            .collect(),
    ))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, automation_id)): Path<(u64, u64)>,
) -> AppResult<Json<Automation>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let automation = automations::get(
        &state.db.pool,
        guild_id,
        AutomationId::from_u64(automation_id),
    )
    .await?
    .ok_or(AppError::NotFound)?;
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    Ok(Json(unseen.automation(automation)))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Path(guild_id): Path<u64>,
    Json(body): Json<CreateAutomationRequest>,
) -> AppResult<Json<Automation>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    let name = automation_name(&body.name).ok_or_else(|| AppError::BadRequest(NAME_RULE.into()))?;
    let trigger = checked_trigger(&state, guild_id, user.id, body.trigger).await?;
    let cooldown_secs =
        cooldown_for(trigger.kind(), body.cooldown_secs).map_err(AppError::BadRequest)?;
    let actions = checked_actions(&state, guild_id, user.id, &trigger, body.actions).await?;
    throttle(&state, user.id)?;
    let automation = Automation {
        id: state.next_id().await,
        guild_id,
        name,
        enabled: body.enabled,
        trigger,
        actions,
        cooldown_secs,
        created_by: Some(user.id),
        created_at: now(),
    };
    let identity_id: UserId = state.next_id().await;
    let username = bot_username(AUTOMATION_AUTHOR_NAME, identity_id.as_u64());
    written(
        automations::insert(
            &state.db.pool,
            &automation,
            Identity {
                user_id: identity_id,
                username: &username,
                display_name: AUTOMATION_AUTHOR_NAME,
            },
        )
        .await?,
    )?;
    Audit::new(guild_id, user.id, AuditActionType::AutomationCreate)
        .target(automation.id)
        .changes(summary(&automation))
        .record(&state)
        .await;
    announce(&state, guild_id);
    Ok(Json(automation))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, automation_id)): Path<(u64, u64)>,
    Json(body): Json<UpdateAutomationRequest>,
) -> AppResult<Json<Automation>> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    if body.is_empty() {
        return Err(AppError::BadRequest("nothing to change".into()));
    }
    let current = automations::get(
        &state.db.pool,
        guild_id,
        AutomationId::from_u64(automation_id),
    )
    .await?
    .ok_or(AppError::NotFound)?;
    let mut next = current.clone();
    if let Some(raw) = &body.name {
        next.name = automation_name(raw).ok_or_else(|| AppError::BadRequest(NAME_RULE.into()))?;
    }
    if let Some(enabled) = body.enabled {
        next.enabled = enabled;
    }
    let unseen = Unseen::by(&state, guild_id, user.id).await?;
    let told = unseen.automation(current.clone());
    let held = told != current;
    let as_told = body
        .trigger
        .as_ref()
        .is_none_or(|trigger| *trigger == told.trigger)
        && body
            .actions
            .as_ref()
            .is_none_or(|actions| *actions == told.actions);
    if held && !as_told {
        return Err(AppError::BadRequest(UNSEEN_RULE.into()));
    }
    let reshaped = !held && (body.trigger.is_some() || body.actions.is_some());
    if let Some(trigger) = body.trigger.filter(|_| reshaped) {
        next.trigger = checked_trigger(&state, guild_id, user.id, trigger).await?;
    }
    if reshaped {
        let actions = body.actions.unwrap_or_else(|| current.actions.clone());
        next.actions = checked_actions(&state, guild_id, user.id, &next.trigger, actions).await?;
        next.created_by = Some(user.id);
    }
    let requested = match body.cooldown_secs {
        Some(secs) => Some(secs),
        None if next.trigger.kind() == current.trigger.kind() => Some(current.cooldown_secs),
        None => None,
    };
    next.cooldown_secs =
        cooldown_for(next.trigger.kind(), requested).map_err(AppError::BadRequest)?;
    throttle(&state, user.id)?;
    written(automations::update(&state.db.pool, &next).await?)?;
    Audit::new(guild_id, user.id, AuditActionType::AutomationUpdate)
        .target(next.id)
        .changes(serde_json::json!({
            "old": summary(&current),
            "new": summary(&next),
            "reshaped": reshaped,
        }))
        .record(&state)
        .await;
    announce(&state, guild_id);
    Ok(Json(unseen.automation(next)))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((guild_id, automation_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let guild_id = GuildId::from_u64(guild_id);
    require_permission(&state, guild_id, user.id, Permissions::MANAGE_GUILD).await?;
    throttle(&state, user.id)?;
    let removed = automations::delete(
        &state.db.pool,
        guild_id,
        AutomationId::from_u64(automation_id),
    )
    .await?
    .ok_or(AppError::NotFound)?;
    Audit::new(guild_id, user.id, AuditActionType::AutomationDelete)
        .target(removed.id)
        .changes(summary(&removed))
        .record(&state)
        .await;
    announce(&state, guild_id);
    Ok("ok")
}
