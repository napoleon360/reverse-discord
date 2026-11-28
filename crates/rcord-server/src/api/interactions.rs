use super::app_media;
use super::messages::{app_parts, hydrate, post, revise_from_app};
use super::moderation::require_participation;
use super::roles::{channel_access, ChannelAccess};
use crate::auth::{generate_token, throttle_bot, AuthUser};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::post as post_route;
use axum::{Json, Router};
use rcord_db::repos::{applications, channels, guilds, message_apps, messages, roles, users};
use rcord_proto::application::{
    ApplicationCommand, CommandOption, CommandOptionType, APPLICATION_OFFLINE,
    APPLICATION_OFFLINE_CODE,
};
use rcord_proto::gateway::{MessageCreate, MessageUpdate, MESSAGE_CREATE, MESSAGE_UPDATE};
use rcord_proto::ids::{
    ApplicationId, ChannelId, CommandId, GuildId, InteractionId, MessageId, UserId,
};
use rcord_proto::interaction::{
    components_problem, embeds_problem, find_component, select_values_problem, AppMessage,
    Component, ComponentKind, InteractionAccepted, InteractionCreate, InteractionData,
    InteractionMessage, InteractionRequest, InteractionResponse, MessageInteraction, OptionValue,
    ResolvedOption, APP_CHANNEL_REFUSED, APP_CHANNEL_REFUSED_CODE, EPHEMERAL_KEEP_SECS,
    INTERACTION_ANSWERED, INTERACTION_ANSWERED_CODE, INTERACTION_CREATE, INTERACTION_DEADLINE_MS,
    OPTION_STRING_MAX_CHARS,
};
use rcord_proto::rest::{ChannelType, CreateMessageRequest, Message};
use rcord_proto::voice::constant_time_eq;
use rcord_proto::{Permissions, ProtoError, Snowflake};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const PENDING_MAX: usize = 4_096;
pub const EPHEMERAL_MAX: usize = 4_096;
const PENDING_KEEP: Duration = Duration::from_secs(30);
const USER_LIMIT: u32 = 10;
const USER_WINDOW: Duration = Duration::from_secs(10);

#[derive(Clone, Debug)]
pub struct Pending {
    pub token: String,
    pub application_id: ApplicationId,
    pub bot_user_id: UserId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub user_id: UserId,
    pub name: String,
    pub message_id: Option<MessageId>,
    pub opened: Instant,
    pub answered: bool,
}

#[derive(Clone, Debug)]
struct Ephemeral {
    message: Message,
    user_id: UserId,
    guild_id: GuildId,
    kept: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claim {
    Unknown,
    Expired,
    Answered,
}

#[derive(Default)]
pub struct InteractionHub {
    pending: Mutex<HashMap<InteractionId, Pending>>,
    ephemerals: Mutex<HashMap<MessageId, Ephemeral>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn deadline() -> Duration {
    Duration::from_millis(INTERACTION_DEADLINE_MS)
}

impl InteractionHub {
    pub fn open(&self, id: InteractionId, pending: Pending) -> bool {
        let mut table = lock(&self.pending);
        let now = pending.opened;
        if table.len() >= PENDING_MAX / 2 {
            table.retain(|_, entry| now.saturating_duration_since(entry.opened) < PENDING_KEEP);
        }
        if table.len() >= PENDING_MAX {
            return false;
        }
        table.insert(id, pending);
        true
    }

    pub fn peek(&self, id: InteractionId, token: &str, now: Instant) -> Result<Pending, Claim> {
        let table = lock(&self.pending);
        let entry = table.get(&id).ok_or(Claim::Unknown)?;
        if !constant_time_eq(entry.token.as_bytes(), token.as_bytes()) {
            return Err(Claim::Unknown);
        }
        if entry.answered {
            return Err(Claim::Answered);
        }
        if now.saturating_duration_since(entry.opened) > deadline() {
            return Err(Claim::Expired);
        }
        Ok(entry.clone())
    }

    pub fn claim(&self, id: InteractionId, token: &str, now: Instant) -> Result<Pending, Claim> {
        let mut table = lock(&self.pending);
        let entry = table.get_mut(&id).ok_or(Claim::Unknown)?;
        if !constant_time_eq(entry.token.as_bytes(), token.as_bytes()) {
            return Err(Claim::Unknown);
        }
        if entry.answered {
            return Err(Claim::Answered);
        }
        if now.saturating_duration_since(entry.opened) > deadline() {
            return Err(Claim::Expired);
        }
        entry.answered = true;
        Ok(entry.clone())
    }

    pub fn forget_user(&self, user_id: UserId) {
        lock(&self.pending).retain(|_, entry| entry.user_id != user_id);
        lock(&self.ephemerals).retain(|_, entry| entry.user_id != user_id);
    }

    fn keep(&self, message: Message, user_id: UserId, guild_id: GuildId, now: Instant) {
        let mut table = lock(&self.ephemerals);
        let keep = Duration::from_secs(EPHEMERAL_KEEP_SECS);
        if table.len() >= EPHEMERAL_MAX / 2 {
            table.retain(|_, entry| now.saturating_duration_since(entry.kept) < keep);
        }
        if table.len() >= EPHEMERAL_MAX {
            if let Some(oldest) = table
                .iter()
                .min_by_key(|(_, entry)| entry.kept)
                .map(|(id, _)| *id)
            {
                table.remove(&oldest);
            }
        }
        table.insert(
            message.id,
            Ephemeral {
                message,
                user_id,
                guild_id,
                kept: now,
            },
        );
    }

    fn ephemeral(&self, id: MessageId, now: Instant) -> Option<(Message, UserId, GuildId)> {
        let table = lock(&self.ephemerals);
        let keep = Duration::from_secs(EPHEMERAL_KEEP_SECS);
        table
            .get(&id)
            .filter(|entry| now.saturating_duration_since(entry.kept) < keep)
            .map(|entry| (entry.message.clone(), entry.user_id, entry.guild_id))
    }

    fn replace_ephemeral(&self, message: Message) {
        if let Some(entry) = lock(&self.ephemerals).get_mut(&message.id) {
            entry.message = message;
        }
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/interactions", post_route(create))
        .route(
            "/interactions/{interaction_id}/{token}/callback",
            post_route(callback),
        )
}

fn offline() -> AppError {
    AppError::Proto(ProtoError::new(
        APPLICATION_OFFLINE_CODE,
        APPLICATION_OFFLINE,
    ))
}

fn channel_refused() -> AppError {
    AppError::Refused(ProtoError::new(
        APP_CHANNEL_REFUSED_CODE,
        APP_CHANNEL_REFUSED,
    ))
}

fn snowflake_of(value: &serde_json::Value) -> Option<Snowflake> {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .or_else(|| value.as_u64().map(Snowflake::from_u64))
}

async fn resolve_option(
    state: &AppState,
    guild_id: GuildId,
    viewer: UserId,
    option: &CommandOption,
    value: &serde_json::Value,
) -> AppResult<serde_json::Value> {
    let refused = || AppError::BadRequest(format!("option {} has the wrong type", option.name));
    match option.kind {
        CommandOptionType::String => {
            let text = value.as_str().ok_or_else(refused)?.trim();
            if text.is_empty() || text.chars().count() > OPTION_STRING_MAX_CHARS {
                return Err(AppError::BadRequest(format!(
                    "option {} holds 1 to {OPTION_STRING_MAX_CHARS} characters",
                    option.name
                )));
            }
            Ok(serde_json::Value::String(text.to_string()))
        }
        CommandOptionType::Integer => value
            .as_i64()
            .map(serde_json::Value::from)
            .ok_or_else(refused),
        CommandOptionType::Boolean => value
            .as_bool()
            .map(serde_json::Value::from)
            .ok_or_else(refused),
        CommandOptionType::User => {
            let user_id = snowflake_of(value).ok_or_else(refused)?;
            if !guilds::is_member(&state.db.pool, guild_id, user_id).await? {
                return Err(AppError::BadRequest(format!(
                    "option {} must name a member of this server",
                    option.name
                )));
            }
            Ok(serde_json::Value::String(user_id.to_string()))
        }
        CommandOptionType::Channel => {
            let channel_id = snowflake_of(value).ok_or_else(refused)?;
            let visible = roles::channel_permissions(&state.db.pool, guild_id, channel_id, viewer)
                .await?
                .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL));
            if !visible {
                return Err(AppError::BadRequest(format!(
                    "option {} must name a channel of this server you can see",
                    option.name
                )));
            }
            Ok(serde_json::Value::String(channel_id.to_string()))
        }
    }
}

async fn resolved_options(
    state: &AppState,
    command: &ApplicationCommand,
    guild_id: GuildId,
    viewer: UserId,
    given: &[OptionValue],
) -> AppResult<Vec<ResolvedOption>> {
    for (index, value) in given.iter().enumerate() {
        if !command
            .options
            .iter()
            .any(|option| option.name == value.name)
        {
            return Err(AppError::BadRequest(format!(
                "unknown option {} for /{}",
                value.name, command.name
            )));
        }
        if given[..index]
            .iter()
            .any(|earlier| earlier.name == value.name)
        {
            return Err(AppError::BadRequest(format!(
                "option {} given twice",
                value.name
            )));
        }
    }
    let mut resolved = Vec::new();
    for option in &command.options {
        match given.iter().find(|value| value.name == option.name) {
            Some(value) => resolved.push(ResolvedOption {
                name: option.name.clone(),
                kind: option.kind,
                value: resolve_option(state, guild_id, viewer, option, &value.value).await?,
            }),
            None if option.required => {
                return Err(AppError::BadRequest(format!(
                    "option {} of /{} is required",
                    option.name, command.name
                )))
            }
            None => {}
        }
    }
    Ok(resolved)
}

async fn require_bot_access(
    state: &AppState,
    guild_id: GuildId,
    channel_id: ChannelId,
    bot_user_id: UserId,
) -> AppResult<()> {
    if !guilds::is_member(&state.db.pool, guild_id, bot_user_id).await? {
        return Err(AppError::NotFound);
    }
    let visible = roles::channel_permissions(&state.db.pool, guild_id, channel_id, bot_user_id)
        .await?
        .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL));
    if !visible {
        return Err(channel_refused());
    }
    if !presence::is_connected(bot_user_id) {
        return Err(offline());
    }
    Ok(())
}

struct Target {
    application_id: ApplicationId,
    bot_user_id: UserId,
    name: String,
    message_id: Option<MessageId>,
    data: InteractionData,
    message: Option<Message>,
}

async fn command_target(
    state: &AppState,
    access: &ChannelAccess,
    viewer: UserId,
    command_id: CommandId,
    options: &[OptionValue],
) -> AppResult<Target> {
    let guild_id = access.channel.guild_id;
    let command = applications::command(&state.db.pool, command_id)
        .await?
        .filter(|command| command.guild_id.is_none_or(|scope| scope == guild_id))
        .ok_or(AppError::NotFound)?;
    let application = applications::get(&state.db.pool, command.application_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !guilds::is_member(&state.db.pool, guild_id, application.bot_user_id).await? {
        return Err(AppError::NotFound);
    }
    let resolved = resolved_options(state, &command, guild_id, viewer, options).await?;
    Ok(Target {
        application_id: application.id,
        bot_user_id: application.bot_user_id,
        name: command.name.clone(),
        message_id: None,
        data: InteractionData::Command {
            command_id: command.id,
            name: command.name,
            options: resolved,
        },
        message: None,
    })
}

fn clicked(app: &AppMessage, custom_id: &str, values: &[String]) -> AppResult<ComponentKind> {
    let component = find_component(&app.components, custom_id).ok_or(AppError::NotFound)?;
    match component {
        Component::Button(button) => {
            if button.disabled || button.url.is_some() || !values.is_empty() {
                return Err(AppError::BadRequest("this button cannot be pressed".into()));
            }
        }
        Component::Select(select) => {
            if select.disabled {
                return Err(AppError::BadRequest("this menu is disabled".into()));
            }
            if let Some(problem) = select_values_problem(select, values) {
                return Err(AppError::BadRequest(problem.into()));
            }
        }
    }
    Ok(component.kind())
}

async fn component_target(
    state: &AppState,
    access: &ChannelAccess,
    viewer: UserId,
    message_id: MessageId,
    custom_id: &str,
    values: Vec<String>,
) -> AppResult<Target> {
    let now = Instant::now();
    let message = match state.interactions.ephemeral(message_id, now) {
        Some((message, owner, _)) if owner == viewer && message.channel_id == access.channel.id => {
            message
        }
        Some(_) => return Err(AppError::NotFound),
        None => {
            let mut stored = messages::get(&state.db.pool, message_id)
                .await?
                .filter(|message| message.channel_id == access.channel.id)
                .ok_or(AppError::NotFound)?;
            stored.app = message_apps::get(&state.db.pool, message_id)
                .await?
                .map(Box::new);
            stored
        }
    };
    let app = message.app.as_deref().ok_or(AppError::NotFound)?;
    let kind = clicked(app, custom_id, &values)?;
    let name = app
        .interaction
        .as_ref()
        .map_or_else(|| custom_id.to_string(), |origin| origin.name.clone());
    let application = applications::by_bot_user(&state.db.pool, message.author_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if app
        .application_id
        .is_some_and(|owner| owner != application.id)
    {
        return Err(AppError::NotFound);
    }
    let mut shown = vec![message];
    if shown[0].app.as_ref().is_some_and(|app| !app.ephemeral) {
        hydrate(state, &mut shown, viewer).await?;
    }
    let message = shown.remove(0);
    Ok(Target {
        application_id: application.id,
        bot_user_id: application.bot_user_id,
        name,
        message_id: Some(message.id),
        data: InteractionData::Component {
            custom_id: custom_id.to_string(),
            component_type: kind,
            values,
        },
        message: Some(message),
    })
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<InteractionRequest>,
) -> AppResult<(axum::http::StatusCode, Json<InteractionAccepted>)> {
    state.throttle(&format!("interaction:{}", user.id), USER_LIMIT, USER_WINDOW)?;
    let channel_id = match &body {
        InteractionRequest::Command { channel_id, .. }
        | InteractionRequest::Component { channel_id, .. } => *channel_id,
    };
    let access = channel_access(&state, channel_id.as_u64(), user.id).await?;
    if !access.channel.kind.holds_messages() || access.channel.kind == ChannelType::Forum {
        return Err(AppError::BadRequest(
            "interactions run in text channels only".into(),
        ));
    }
    access.require(Permissions::SEND_MESSAGES)?;
    require_participation(&state, access.channel.guild_id, user.id).await?;
    let target = match body {
        InteractionRequest::Command {
            command_id,
            options,
            ..
        } => {
            let guild_id = access.channel.guild_id;
            if let Some(rule) =
                super::automation_engine::slash_rule(&state, guild_id, command_id).await?
            {
                let accepted =
                    super::automation_engine::run_slash(&state, &access, user.id, rule, &options)
                        .await?;
                return Ok((axum::http::StatusCode::ACCEPTED, Json(accepted)));
            }
            command_target(&state, &access, user.id, command_id, &options).await?
        }
        InteractionRequest::Component {
            message_id,
            custom_id,
            values,
            ..
        } => component_target(&state, &access, user.id, message_id, &custom_id, values).await?,
    };
    let guild_id = access.channel.guild_id;
    require_bot_access(&state, guild_id, access.channel.id, target.bot_user_id).await?;
    let invoker = users::find_by_id(&state.db.pool, user.id)
        .await?
        .ok_or(AppError::NotFound)?;
    let id: InteractionId = state.next_id().await;
    let token = generate_token();
    let opened = state.interactions.open(
        id,
        Pending {
            token: token.clone(),
            application_id: target.application_id,
            bot_user_id: target.bot_user_id,
            guild_id,
            channel_id: access.channel.id,
            user_id: user.id,
            name: target.name,
            message_id: target.message_id,
            opened: Instant::now(),
            answered: false,
        },
    );
    if !opened {
        return Err(AppError::Unavailable);
    }
    let payload = InteractionCreate {
        id,
        token,
        application_id: target.application_id,
        guild_id,
        channel_id: access.channel.id,
        user: invoker,
        data: target.data,
        message: target.message.map(Box::new),
    };
    let _ = state.events.send(GatewayEvent::user(
        target.bot_user_id,
        INTERACTION_CREATE,
        GatewayEvent::payload(&payload),
    ));
    Ok((
        axum::http::StatusCode::ACCEPTED,
        Json(InteractionAccepted {
            id,
            application_id: target.application_id,
            deadline_ms: INTERACTION_DEADLINE_MS,
            automation_id: None,
            completed: false,
        }),
    ))
}

fn claim_error(claim: Claim) -> AppError {
    match claim {
        Claim::Unknown | Claim::Expired => AppError::NotFound,
        Claim::Answered => AppError::Proto(ProtoError::new(
            INTERACTION_ANSWERED_CODE,
            INTERACTION_ANSWERED,
        )),
    }
}

async fn checked_parts(state: &AppState, data: &InteractionMessage) -> AppResult<AppMessage> {
    if let Some(problem) =
        embeds_problem(&data.embeds).or_else(|| components_problem(&data.components))
    {
        return Err(AppError::BadRequest(problem));
    }
    let mut embeds = data.embeds.clone();
    app_media::resolve_embeds(state, &mut embeds).await?;
    Ok(AppMessage {
        embeds,
        components: data.components.clone(),
        ..AppMessage::default()
    })
}

fn ephemeral_text(raw: &str, parts: &AppMessage) -> AppResult<String> {
    let content = raw.trim();
    let filled = !parts.embeds.is_empty() || !parts.components.is_empty();
    if content.chars().count() > 4000 || (content.is_empty() && !filled) {
        return Err(AppError::BadRequest(
            "a reply needs content, an embed or a component".into(),
        ));
    }
    Ok(content.to_string())
}

async fn reply_ephemeral(
    state: &AppState,
    pending: &Pending,
    interaction: MessageInteraction,
    data: &InteractionMessage,
) -> AppResult<Message> {
    let parts = checked_parts(state, data).await?;
    let content = ephemeral_text(&data.content, &parts)?;
    let message = Message {
        author_bot: true,
        app: Some(Box::new(AppMessage {
            application_id: Some(pending.application_id),
            interaction: Some(interaction),
            ephemeral: true,
            ..parts
        })),
        ..Message::plain(
            state.next_id().await,
            pending.channel_id,
            pending.bot_user_id,
            content,
        )
    };
    state.interactions.keep(
        message.clone(),
        pending.user_id,
        pending.guild_id,
        Instant::now(),
    );
    let _ = state.events.send(GatewayEvent::user(
        pending.user_id,
        MESSAGE_CREATE,
        GatewayEvent::payload(&MessageCreate::new(pending.guild_id, &message)),
    ));
    Ok(message)
}

async fn reply_public(
    state: &AppState,
    pending: &Pending,
    interaction: MessageInteraction,
    data: InteractionMessage,
) -> AppResult<Message> {
    let access = channel_access(state, pending.channel_id.as_u64(), pending.bot_user_id).await?;
    let body = CreateMessageRequest {
        content: data.content,
        embeds: data.embeds,
        components: data.components,
        interaction: Some(interaction),
        ..CreateMessageRequest::default()
    };
    post(state, pending.bot_user_id, access, body, None, None).await
}

async fn update_target(
    state: &AppState,
    pending: &Pending,
    data: InteractionMessage,
) -> AppResult<Message> {
    let message_id = pending.message_id.ok_or_else(|| {
        AppError::BadRequest("only a component interaction can update its message".into())
    })?;
    let now = Instant::now();
    if let Some((current, owner, guild_id)) = state.interactions.ephemeral(message_id, now) {
        if owner != pending.user_id {
            return Err(AppError::NotFound);
        }
        let parts = checked_parts(state, &data).await?;
        let content = ephemeral_text(&data.content, &parts)?;
        let kept = current.app.as_deref().cloned().unwrap_or_default();
        let next = Message {
            content,
            edited: true,
            app: Some(Box::new(AppMessage {
                embeds: parts.embeds,
                components: parts.components,
                ..kept
            })),
            ..current
        };
        state.interactions.replace_ephemeral(next.clone());
        let _ = state.events.send(GatewayEvent::user(
            owner,
            MESSAGE_UPDATE,
            GatewayEvent::payload(&MessageUpdate::new(guild_id, &next)),
        ));
        return Ok(next);
    }
    let access = channel_access(state, pending.channel_id.as_u64(), pending.bot_user_id).await?;
    let current = messages::get(&state.db.pool, message_id)
        .await?
        .filter(|message| {
            message.channel_id == pending.channel_id && message.author_id == pending.bot_user_id
        })
        .ok_or(AppError::NotFound)?;
    let kept = message_apps::get(&state.db.pool, message_id)
        .await?
        .unwrap_or_default();
    let body = CreateMessageRequest {
        embeds: data.embeds,
        components: data.components,
        ..CreateMessageRequest::default()
    };
    let parts = app_parts(state, pending.bot_user_id, &body)
        .await?
        .unwrap_or_default();
    let app = AppMessage {
        embeds: parts.embeds,
        components: parts.components,
        application_id: kept.application_id.or(parts.application_id),
        ..kept
    };
    revise_from_app(state, &access, current, &data.content, app).await
}

pub async fn callback(
    State(state): State<AppState>,
    Path((interaction_id, token)): Path<(u64, String)>,
    Json(body): Json<InteractionResponse>,
) -> AppResult<Json<Message>> {
    let id = InteractionId::from_u64(interaction_id);
    let now = Instant::now();
    let peeked = state
        .interactions
        .peek(id, &token, now)
        .map_err(claim_error)?;
    throttle_bot(&state, peeked.bot_user_id)?;
    let pending = state
        .interactions
        .claim(id, &token, now)
        .map_err(claim_error)?;
    channels::get(&state.db.pool, pending.channel_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let interaction = MessageInteraction {
        id,
        name: pending.name.clone(),
        user_id: pending.user_id,
    };
    let message = match body {
        InteractionResponse::ChannelMessage { data } if data.ephemeral => {
            reply_ephemeral(&state, &pending, interaction, &data).await?
        }
        InteractionResponse::ChannelMessage { data } => {
            reply_public(&state, &pending, interaction, data).await?
        }
        InteractionResponse::UpdateMessage { data } => {
            update_target(&state, &pending, data).await?
        }
    };
    Ok(Json(message))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pending(opened: Instant) -> Pending {
        Pending {
            token: "secret".into(),
            application_id: ApplicationId::from_u64(1),
            bot_user_id: UserId::from_u64(2),
            guild_id: GuildId::from_u64(3),
            channel_id: ChannelId::from_u64(4),
            user_id: UserId::from_u64(5),
            name: "echo".into(),
            message_id: None,
            opened,
            answered: false,
        }
    }

    #[test]
    fn interactions_are_answered_once_within_five_seconds() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        let id = InteractionId::from_u64(9);
        assert!(hub.open(id, pending(start)));
        assert_eq!(hub.peek(id, "wrong", start).err(), Some(Claim::Unknown));
        assert_eq!(
            hub.peek(InteractionId::from_u64(10), "secret", start).err(),
            Some(Claim::Unknown)
        );
        let late = start + deadline() + Duration::from_millis(1);
        assert_eq!(hub.claim(id, "secret", late).err(), Some(Claim::Expired));
        assert!(hub
            .claim(id, "secret", start + Duration::from_secs(4))
            .is_ok());
        assert_eq!(
            hub.claim(id, "secret", start + Duration::from_secs(4))
                .err(),
            Some(Claim::Answered)
        );
        assert_eq!(lock(&hub.pending).len(), 1);
    }

    #[test]
    fn the_registries_stay_bounded() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        for index in 0..PENDING_MAX as u64 {
            assert!(hub.open(InteractionId::from_u64(index), pending(start)));
        }
        assert!(!hub.open(InteractionId::from_u64(u64::MAX), pending(start)));
        let later = start + PENDING_KEEP + Duration::from_secs(1);
        assert!(hub.open(InteractionId::from_u64(u64::MAX), pending(later)));
        assert_eq!(lock(&hub.pending).len(), 1);
        for index in 0..=EPHEMERAL_MAX as u64 {
            let message = Message::plain(
                MessageId::from_u64(index),
                ChannelId::from_u64(4),
                UserId::from_u64(2),
                "chut",
            );
            hub.keep(message, UserId::from_u64(5), GuildId::from_u64(3), start);
        }
        assert!(lock(&hub.ephemerals).len() <= EPHEMERAL_MAX);
        assert!(hub
            .ephemeral(MessageId::from_u64(EPHEMERAL_MAX as u64), start)
            .is_some());
        assert!(hub
            .ephemeral(
                MessageId::from_u64(EPHEMERAL_MAX as u64),
                start + Duration::from_secs(EPHEMERAL_KEEP_SECS + 1)
            )
            .is_none());
    }

    #[test]
    fn forgetting_a_user_drops_only_its_interactions_and_ephemerals() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        let gone = UserId::from_u64(5);
        let other = UserId::from_u64(6);
        let mut kept = pending(start);
        kept.user_id = other;
        assert!(hub.open(InteractionId::from_u64(1), pending(start)));
        assert!(hub.open(InteractionId::from_u64(2), kept));
        for (index, owner) in [(10, gone), (11, other)] {
            let message = Message::plain(
                MessageId::from_u64(index),
                ChannelId::from_u64(4),
                UserId::from_u64(2),
                "chut",
            );
            hub.keep(message, owner, GuildId::from_u64(3), start);
        }
        hub.forget_user(gone);
        assert_eq!(
            hub.peek(InteractionId::from_u64(1), "secret", start).err(),
            Some(Claim::Unknown)
        );
        assert!(hub
            .peek(InteractionId::from_u64(2), "secret", start)
            .is_ok());
        assert!(hub.ephemeral(MessageId::from_u64(10), start).is_none());
        assert!(hub.ephemeral(MessageId::from_u64(11), start).is_some());
    }
}
