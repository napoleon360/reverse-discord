use super::messages::{erase, hydrate, post, revise_from_app};
use super::moderation::require_participation;
use super::roles::{channel_access, ChannelAccess};
use super::{app_media, messages as message_api};
use crate::auth::{generate_token, throttle_bot, AuthUser};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::state::AppState;
use axum::extract::{DefaultBodyLimit, Path, Request, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{patch as patch_route, post as post_route};
use axum::{Json, Router};
use rcord_common::time::unix_now_ms;
use rcord_db::repos::{applications, channels, guilds, message_apps, messages, roles, users};
use rcord_proto::application::{
    find_option, ApplicationCommand, CommandChoice, CommandOption, CommandOptionType, CommandType,
    APPLICATION_OFFLINE, APPLICATION_OFFLINE_CODE,
};
use rcord_proto::gateway::{
    MessageCreate, MessageDelete, MessageUpdate, MESSAGE_CREATE, MESSAGE_DELETE, MESSAGE_UPDATE,
};
use rcord_proto::ids::{
    ApplicationId, AttachmentId, ChannelId, CommandId, GuildId, InteractionId, MessageId, ModalId,
    UserId,
};
use rcord_proto::interaction::{
    autocomplete_problem, components_problem, embeds_problem, entity_values_problem,
    find_component, modal_problem, modal_values_problem, select_values_problem, AppMessage,
    AutocompleteChoices, Component, InteractionAccepted, InteractionCreate, InteractionData,
    InteractionMessage, InteractionRequest, InteractionResponse, MessageInteraction, ModalCreate,
    ModalSpec, ModalValue, OptionValue, ResolvedData, ResolvedMember, ResolvedOption, TextInput,
    APP_CHANNEL_REFUSED, APP_CHANNEL_REFUSED_CODE, AUTOCOMPLETE_VALUE_MAX_CHARS,
    AUTOCOMPLETE_WAIT_MS, CONTEXT_DEADLINE_MS, EPHEMERAL_FILES, EPHEMERAL_FILES_CODE,
    EPHEMERAL_KEEP_SECS, FOLLOWUPS_MAX, FOLLOWUP_LIMIT, FOLLOWUP_LIMIT_CODE, INTERACTION_ANSWERED,
    INTERACTION_ANSWERED_CODE, INTERACTION_CREATE, INTERACTION_DEADLINE_MS, INTERACTION_DEFERRED,
    INTERACTION_MODAL_CREATE, INTERACTION_TOKEN_TTL_SECS, MODAL_INVALID_CODE, MODAL_TTL_SECS,
    OPTION_STRING_MAX_CHARS,
};
use rcord_proto::rest::{ChannelType, CreateMessageRequest, Message};
use rcord_proto::voice::constant_time_eq;
use rcord_proto::{Permissions, ProtoError, Snowflake};
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

pub const PENDING_MAX: usize = 4_096;
pub const EPHEMERAL_MAX: usize = 4_096;
pub const EPHEMERAL_BYTES_MAX: usize = 32 * 1024 * 1024;
pub const EPHEMERAL_APPLICATION_BYTES_MAX: usize = 4 * 1024 * 1024;
pub const MODALS_MAX: usize = 2_048;
pub const USER_LIVE_MAX: usize = 32;
pub const APPLICATION_LIVE_MAX: usize = 1_024;
const USER_LIMIT: u32 = 10;
const USER_WINDOW: Duration = Duration::from_secs(10);
const AUTOCOMPLETE_LIMIT: u32 = 30;
const ORIGINAL: &str = "@original";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingKind {
    Command,
    ContextMenu,
    Component,
    ModalSubmit,
    Autocomplete,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Original {
    Message { id: MessageId, ephemeral: bool },
    Clicked { id: MessageId },
}

impl Original {
    const fn id(self) -> MessageId {
        match self {
            Self::Message { id, .. } | Self::Clicked { id } => id,
        }
    }
}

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
    pub kind: PendingKind,
    pub opened: Instant,
    pub answered: bool,
    pub original: Option<Original>,
    pub followups: Vec<MessageId>,
    pub reserved: usize,
    pub deadline: Duration,
}

impl Pending {
    fn alive(&self, now: Instant) -> bool {
        let age = now.saturating_duration_since(self.opened);
        if self.answered {
            age < token_ttl()
        } else {
            age <= self.deadline
        }
    }
}

#[derive(Clone, Debug)]
struct Ephemeral {
    message: Message,
    user_id: UserId,
    guild_id: GuildId,
    kept: Instant,
    bytes: usize,
}

#[derive(Clone, Debug)]
pub struct OpenModal {
    pub id: ModalId,
    pub application_id: ApplicationId,
    pub bot_user_id: UserId,
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub user_id: UserId,
    pub name: String,
    pub custom_id: String,
    pub components: Vec<TextInput>,
    pub message_id: Option<MessageId>,
    pub opened: Instant,
}

impl OpenModal {
    fn alive(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.opened) < Duration::from_secs(MODAL_TTL_SECS)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Claim {
    Unknown,
    Expired,
    Answered,
    Unanswered,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opening {
    Opened,
    Full,
    UserCrowded,
    ApplicationCrowded,
}

#[derive(Default)]
pub struct InteractionHub {
    pending: Mutex<HashMap<InteractionId, Pending>>,
    ephemerals: Mutex<HashMap<MessageId, Ephemeral>>,
    modals: Mutex<HashMap<ModalId, OpenModal>>,
    waiters: Mutex<HashMap<InteractionId, oneshot::Sender<Vec<CommandChoice>>>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn deadline() -> Duration {
    Duration::from_millis(INTERACTION_DEADLINE_MS)
}

fn context_deadline() -> Duration {
    Duration::from_millis(CONTEXT_DEADLINE_MS)
}

fn token_ttl() -> Duration {
    Duration::from_secs(INTERACTION_TOKEN_TTL_SECS)
}

struct Finish<'a> {
    hub: &'a InteractionHub,
    id: InteractionId,
}

impl Drop for Finish<'_> {
    fn drop(&mut self) {
        self.hub.finish(self.id);
    }
}

impl InteractionHub {
    pub fn open(&self, id: InteractionId, pending: Pending) -> Opening {
        let mut table = lock(&self.pending);
        let now = pending.opened;
        if table.len() >= PENDING_MAX / 2 {
            table.retain(|_, entry| entry.alive(now));
        }
        if table.len() >= PENDING_MAX {
            return Opening::Full;
        }
        let user_live = table
            .values()
            .filter(|entry| entry.user_id == pending.user_id && entry.alive(now))
            .count();
        if user_live >= USER_LIVE_MAX {
            return Opening::UserCrowded;
        }
        let application_live = table
            .values()
            .filter(|entry| entry.application_id == pending.application_id && entry.alive(now))
            .count();
        if application_live >= APPLICATION_LIVE_MAX {
            return Opening::ApplicationCrowded;
        }
        table.insert(id, pending);
        Opening::Opened
    }

    fn checked<'a>(
        table: &'a mut HashMap<InteractionId, Pending>,
        id: InteractionId,
        token: &str,
    ) -> Result<&'a mut Pending, Claim> {
        let entry = table.get_mut(&id).ok_or(Claim::Unknown)?;
        if !constant_time_eq(entry.token.as_bytes(), token.as_bytes()) {
            return Err(Claim::Unknown);
        }
        Ok(entry)
    }

    pub fn peek(&self, id: InteractionId, token: &str, now: Instant) -> Result<Pending, Claim> {
        let mut table = lock(&self.pending);
        let entry = Self::checked(&mut table, id, token)?;
        if entry.answered {
            return Err(Claim::Answered);
        }
        if now.saturating_duration_since(entry.opened) > entry.deadline {
            return Err(Claim::Expired);
        }
        Ok(entry.clone())
    }

    pub fn claim(&self, id: InteractionId, token: &str, now: Instant) -> Result<Pending, Claim> {
        let mut table = lock(&self.pending);
        let entry = Self::checked(&mut table, id, token)?;
        if entry.answered {
            return Err(Claim::Answered);
        }
        if now.saturating_duration_since(entry.opened) > entry.deadline {
            return Err(Claim::Expired);
        }
        entry.answered = true;
        Ok(entry.clone())
    }

    pub fn answered(&self, id: InteractionId, token: &str, now: Instant) -> Result<Pending, Claim> {
        let mut table = lock(&self.pending);
        let entry = Self::checked(&mut table, id, token)?;
        if !entry.answered {
            return Err(Claim::Unanswered);
        }
        if !entry.alive(now) {
            return Err(Claim::Expired);
        }
        Ok(entry.clone())
    }

    fn set_original(&self, id: InteractionId, original: Original) {
        if let Some(entry) = lock(&self.pending).get_mut(&id) {
            entry.original = Some(original);
        }
    }

    fn reserve_followup(&self, id: InteractionId) -> bool {
        match lock(&self.pending).get_mut(&id) {
            Some(entry) if entry.followups.len() + entry.reserved < FOLLOWUPS_MAX => {
                entry.reserved += 1;
                true
            }
            _ => false,
        }
    }

    fn settle_followup(&self, id: InteractionId, message_id: Option<MessageId>) {
        if let Some(entry) = lock(&self.pending).get_mut(&id) {
            entry.reserved = entry.reserved.saturating_sub(1);
            entry.followups.extend(message_id);
        }
    }

    fn finish(&self, id: InteractionId) {
        lock(&self.pending).remove(&id);
        lock(&self.waiters).remove(&id);
    }

    fn wait(&self, id: InteractionId) -> oneshot::Receiver<Vec<CommandChoice>> {
        let (sender, receiver) = oneshot::channel();
        lock(&self.waiters).insert(id, sender);
        receiver
    }

    fn resolve(&self, id: InteractionId, choices: Vec<CommandChoice>) -> bool {
        lock(&self.waiters)
            .remove(&id)
            .is_some_and(|waiter| waiter.send(choices).is_ok())
    }

    pub fn open_modal(&self, modal: OpenModal) {
        let mut table = lock(&self.modals);
        let now = modal.opened;
        table.retain(|_, entry| entry.alive(now) && entry.user_id != modal.user_id);
        if table.len() >= MODALS_MAX {
            if let Some(oldest) = table
                .iter()
                .min_by_key(|(_, entry)| entry.opened)
                .map(|(id, _)| *id)
            {
                table.remove(&oldest);
            }
        }
        table.insert(modal.id, modal);
    }

    pub fn modal(&self, id: ModalId, user_id: UserId, now: Instant) -> Option<OpenModal> {
        lock(&self.modals)
            .get(&id)
            .filter(|entry| entry.user_id == user_id && entry.alive(now))
            .cloned()
    }

    pub fn take_modal(&self, id: ModalId, user_id: UserId) -> bool {
        let mut table = lock(&self.modals);
        match table.get(&id) {
            Some(entry) if entry.user_id == user_id => table.remove(&id).is_some(),
            _ => false,
        }
    }

    pub fn open_modals(&self) -> usize {
        lock(&self.modals).len()
    }

    pub fn forget_user(&self, user_id: UserId) {
        lock(&self.pending).retain(|_, entry| entry.user_id != user_id);
        lock(&self.ephemerals).retain(|_, entry| entry.user_id != user_id);
        lock(&self.modals).retain(|_, entry| entry.user_id != user_id);
    }

    pub fn forget_application(&self, application_id: ApplicationId) {
        lock(&self.pending).retain(|_, entry| entry.application_id != application_id);
        lock(&self.modals).retain(|_, entry| entry.application_id != application_id);
        lock(&self.ephemerals).retain(|_, entry| {
            entry
                .message
                .app
                .as_ref()
                .and_then(|app| app.application_id)
                != Some(application_id)
        });
    }

    pub fn forget_bot_in_guild(&self, bot_user_id: UserId, guild_id: GuildId) {
        lock(&self.pending)
            .retain(|_, entry| entry.bot_user_id != bot_user_id || entry.guild_id != guild_id);
        lock(&self.modals)
            .retain(|_, entry| entry.bot_user_id != bot_user_id || entry.guild_id != guild_id);
        lock(&self.ephemerals).retain(|_, entry| {
            entry.message.author_id != bot_user_id || entry.guild_id != guild_id
        });
    }

    fn keep(&self, message: Message, user_id: UserId, guild_id: GuildId, now: Instant) {
        let mut table = lock(&self.ephemerals);
        let keep = Duration::from_secs(EPHEMERAL_KEEP_SECS);
        if table.len() >= EPHEMERAL_MAX / 2 {
            table.retain(|_, entry| now.saturating_duration_since(entry.kept) < keep);
        }
        let bytes = serde_json::to_vec(&message).map_or(usize::MAX, |encoded| encoded.len());
        if bytes > EPHEMERAL_APPLICATION_BYTES_MAX {
            return;
        }
        let author = message.author_id;
        loop {
            let total: usize = table.values().map(|entry| entry.bytes).sum();
            let own: usize = table
                .values()
                .filter(|entry| entry.message.author_id == author)
                .map(|entry| entry.bytes)
                .sum();
            let crowded = table.len() >= EPHEMERAL_MAX || total + bytes > EPHEMERAL_BYTES_MAX;
            let greedy = own + bytes > EPHEMERAL_APPLICATION_BYTES_MAX;
            if !crowded && !greedy {
                break;
            }
            let oldest = table
                .iter()
                .filter(|(_, entry)| !greedy || entry.message.author_id == author)
                .min_by_key(|(id, entry)| (entry.kept, id.as_u64()))
                .map(|(id, _)| *id);
            match oldest {
                Some(oldest) => {
                    table.remove(&oldest);
                }
                None => break,
            }
        }
        table.insert(
            message.id,
            Ephemeral {
                message,
                user_id,
                guild_id,
                kept: now,
                bytes,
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

    fn drop_ephemeral(&self, id: MessageId) -> bool {
        lock(&self.ephemerals).remove(&id).is_some()
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/interactions", post_route(create))
        .route(
            "/interactions/{interaction_id}/{token}/callback",
            post_route(callback).layer(DefaultBodyLimit::max(super::uploads::MAX_REQUEST_BYTES)),
        )
        .route(
            "/interactions/{interaction_id}/{token}/followups",
            post_route(followup).layer(DefaultBodyLimit::max(super::uploads::MAX_REQUEST_BYTES)),
        )
        .route(
            "/interactions/{interaction_id}/{token}/messages/{message}",
            patch_route(edit_response)
                .delete(delete_response)
                .layer(DefaultBodyLimit::max(super::uploads::MAX_REQUEST_BYTES)),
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

fn modal_invalid(problem: String) -> AppError {
    AppError::Proto(ProtoError::new(MODAL_INVALID_CODE, &problem))
}

fn snowflake_of(value: &serde_json::Value) -> Option<Snowflake> {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .or_else(|| value.as_u64().map(Snowflake::from_u64))
}

fn chosen(option: &CommandOption, value: &serde_json::Value) -> bool {
    option.choices.is_empty()
        || option
            .choices
            .iter()
            .any(|choice| match (&choice.value, value) {
                (serde_json::Value::Number(left), serde_json::Value::Number(right)) => {
                    left.as_f64() == right.as_f64()
                }
                (left, right) => left == right,
            })
}

fn within_bounds(option: &CommandOption, number: f64) -> bool {
    let min = option
        .min_value
        .as_ref()
        .and_then(serde_json::Number::as_f64);
    let max = option
        .max_value
        .as_ref()
        .and_then(serde_json::Number::as_f64);
    min.is_none_or(|min| number >= min) && max.is_none_or(|max| number <= max)
}

async fn resolve_option(
    state: &AppState,
    guild_id: GuildId,
    viewer: UserId,
    option: &CommandOption,
    value: &serde_json::Value,
) -> AppResult<serde_json::Value> {
    let refused = || AppError::BadRequest(format!("option {} has the wrong type", option.name));
    let resolved = match option.kind {
        CommandOptionType::String => {
            let text = value.as_str().ok_or_else(refused)?.trim();
            let length = text.chars().count();
            let min = option.min_length.map_or(1, usize::from).max(1);
            let max = option
                .max_length
                .map_or(OPTION_STRING_MAX_CHARS, usize::from)
                .min(OPTION_STRING_MAX_CHARS);
            if length < min || length > max {
                return Err(AppError::BadRequest(format!(
                    "option {} holds {min} to {max} characters",
                    option.name
                )));
            }
            serde_json::Value::String(text.to_string())
        }
        CommandOptionType::Integer => {
            let number = value.as_i64().ok_or_else(refused)?;
            if !within_bounds(option, number as f64) {
                return Err(AppError::BadRequest(format!(
                    "option {} is outside its bounds",
                    option.name
                )));
            }
            serde_json::Value::from(number)
        }
        CommandOptionType::Number => {
            let number = value
                .as_f64()
                .filter(|number| number.is_finite())
                .ok_or_else(refused)?;
            if !within_bounds(option, number) {
                return Err(AppError::BadRequest(format!(
                    "option {} is outside its bounds",
                    option.name
                )));
            }
            serde_json::Number::from_f64(number)
                .map(serde_json::Value::Number)
                .ok_or_else(refused)?
        }
        CommandOptionType::Boolean => value
            .as_bool()
            .map(serde_json::Value::from)
            .ok_or_else(refused)?,
        CommandOptionType::User => {
            let user_id = snowflake_of(value).ok_or_else(refused)?;
            if !guilds::is_member(&state.db.pool, guild_id, user_id).await? {
                return Err(AppError::BadRequest(format!(
                    "option {} must name a member of this server",
                    option.name
                )));
            }
            serde_json::Value::String(user_id.to_string())
        }
        CommandOptionType::Role => {
            let role_id = snowflake_of(value).ok_or_else(refused)?;
            if roles::get(&state.db.pool, guild_id, role_id)
                .await?
                .is_none()
            {
                return Err(AppError::BadRequest(format!(
                    "option {} must name a role of this server",
                    option.name
                )));
            }
            serde_json::Value::String(role_id.to_string())
        }
        CommandOptionType::Mentionable => {
            let target = snowflake_of(value).ok_or_else(refused)?;
            let known = guilds::is_member(&state.db.pool, guild_id, target).await?
                || roles::get(&state.db.pool, guild_id, target)
                    .await?
                    .is_some();
            if !known {
                return Err(AppError::BadRequest(format!(
                    "option {} must name a member or a role of this server",
                    option.name
                )));
            }
            serde_json::Value::String(target.to_string())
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
            serde_json::Value::String(channel_id.to_string())
        }
        CommandOptionType::Subcommand | CommandOptionType::SubcommandGroup => {
            return Err(refused());
        }
    };
    if !chosen(option, &resolved) {
        return Err(AppError::BadRequest(format!(
            "option {} only accepts one of its choices",
            option.name
        )));
    }
    Ok(resolved)
}

fn listed_once(label: &str, specs: &[CommandOption], given: &[OptionValue]) -> AppResult<()> {
    for (index, value) in given.iter().enumerate() {
        if find_option(specs, &value.name).is_none() {
            return Err(AppError::BadRequest(format!(
                "unknown option {} for /{label}",
                value.name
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
        if !value.options.is_empty() {
            return Err(AppError::BadRequest(format!(
                "option {} cannot hold options",
                value.name
            )));
        }
    }
    Ok(())
}

async fn resolve_leaves(
    state: &AppState,
    label: &str,
    specs: &[CommandOption],
    guild_id: GuildId,
    viewer: UserId,
    given: &[OptionValue],
) -> AppResult<Vec<ResolvedOption>> {
    listed_once(label, specs, given)?;
    let mut resolved = Vec::new();
    for option in specs {
        match given.iter().find(|value| value.name == option.name) {
            Some(value) => resolved.push(ResolvedOption {
                name: option.name.clone(),
                kind: option.kind,
                value: resolve_option(state, guild_id, viewer, option, &value.value).await?,
                options: Vec::new(),
                focused: false,
            }),
            None if option.required => {
                return Err(AppError::BadRequest(format!(
                    "option {} of /{label} is required",
                    option.name
                )))
            }
            None => {}
        }
    }
    Ok(resolved)
}

struct Branch<'a> {
    label: String,
    path: Vec<&'a CommandOption>,
    specs: &'a [CommandOption],
    given: &'a [OptionValue],
}

fn branch<'a>(command: &'a ApplicationCommand, given: &'a [OptionValue]) -> AppResult<Branch<'a>> {
    let mut label = command.name.clone();
    let mut path = Vec::new();
    let mut specs = command.options.as_slice();
    let mut given = given;
    while specs.iter().any(|option| option.kind.is_subcommand()) {
        let [picked] = given else {
            return Err(AppError::BadRequest(format!(
                "/{label} needs exactly one subcommand"
            )));
        };
        let spec = find_option(specs, &picked.name)
            .filter(|option| option.kind.is_subcommand())
            .ok_or_else(|| {
                AppError::BadRequest(format!("unknown subcommand {} for /{label}", picked.name))
            })?;
        if !picked.value.is_null() {
            return Err(AppError::BadRequest(format!(
                "subcommand {} takes no value",
                picked.name
            )));
        }
        label = format!("{label} {}", spec.name);
        path.push(spec);
        specs = spec.options.as_slice();
        given = picked.options.as_slice();
        if spec.kind == CommandOptionType::Subcommand {
            break;
        }
    }
    Ok(Branch {
        label,
        path,
        specs,
        given,
    })
}

fn nest(path: &[&CommandOption], leaves: Vec<ResolvedOption>) -> Vec<ResolvedOption> {
    path.iter().rev().fold(leaves, |inner, spec| {
        vec![ResolvedOption {
            name: spec.name.clone(),
            kind: spec.kind,
            value: serde_json::Value::Null,
            options: inner,
            focused: false,
        }]
    })
}

async fn resolved_options(
    state: &AppState,
    command: &ApplicationCommand,
    guild_id: GuildId,
    viewer: UserId,
    given: &[OptionValue],
) -> AppResult<Vec<ResolvedOption>> {
    let picked = branch(command, given)?;
    let leaves = resolve_leaves(
        state,
        &picked.label,
        picked.specs,
        guild_id,
        viewer,
        picked.given,
    )
    .await?;
    Ok(nest(&picked.path, leaves))
}

fn partial_value(value: &serde_json::Value) -> serde_json::Value {
    match value {
        serde_json::Value::String(text) => serde_json::Value::String(
            text.chars()
                .filter(|c| !c.is_control())
                .take(AUTOCOMPLETE_VALUE_MAX_CHARS)
                .collect(),
        ),
        serde_json::Value::Number(_) | serde_json::Value::Bool(_) => value.clone(),
        _ => serde_json::Value::Null,
    }
}

fn autocomplete_options(
    command: &ApplicationCommand,
    given: &[OptionValue],
    focused: &str,
) -> AppResult<Vec<ResolvedOption>> {
    let picked = branch(command, given)?;
    listed_once(&picked.label, picked.specs, picked.given)?;
    let target = find_option(picked.specs, focused)
        .filter(|option| option.autocomplete)
        .ok_or_else(|| {
            AppError::BadRequest(format!("option {focused} does not offer autocomplete"))
        })?;
    let leaves = picked
        .specs
        .iter()
        .filter_map(|option| {
            let value = picked
                .given
                .iter()
                .find(|value| value.name == option.name)
                .map(|value| partial_value(&value.value));
            let focused = option.name == target.name;
            (value.is_some() || focused).then(|| ResolvedOption {
                name: option.name.clone(),
                kind: option.kind,
                value: value.unwrap_or_else(|| serde_json::Value::String(String::new())),
                options: Vec::new(),
                focused,
            })
        })
        .collect();
    Ok(nest(&picked.path, leaves))
}

async fn require_bot_access(
    state: &AppState,
    guild_id: GuildId,
    channel_id: ChannelId,
    bot_user_id: UserId,
) -> AppResult<Permissions> {
    if !guilds::is_member(&state.db.pool, guild_id, bot_user_id).await? {
        return Err(AppError::NotFound);
    }
    let granted = roles::channel_permissions(&state.db.pool, guild_id, channel_id, bot_user_id)
        .await?
        .filter(|granted| granted.contains(Permissions::VIEW_CHANNEL))
        .ok_or_else(channel_refused)?;
    if !presence::is_connected(bot_user_id) {
        return Err(offline());
    }
    Ok(granted)
}

struct Target {
    application_id: ApplicationId,
    bot_user_id: UserId,
    name: String,
    message_id: Option<MessageId>,
    kind: PendingKind,
    data: InteractionData,
    message: Option<Message>,
    deadline: Duration,
}

async fn interaction_access(
    state: &AppState,
    channel_id: ChannelId,
    user_id: UserId,
) -> AppResult<ChannelAccess> {
    let access = channel_access(state, channel_id.as_u64(), user_id).await?;
    if !access.channel.kind.holds_messages() || access.channel.kind == ChannelType::Forum {
        return Err(AppError::BadRequest(
            "interactions run in text channels only".into(),
        ));
    }
    access.require(Permissions::SEND_MESSAGES)?;
    require_participation(state, access.channel.guild_id, user_id).await?;
    Ok(access)
}

async fn command_of(
    state: &AppState,
    guild_id: GuildId,
    viewer: UserId,
    command_id: CommandId,
    expected: CommandType,
) -> AppResult<(ApplicationCommand, applications::ApplicationRecord)> {
    let command = applications::command(&state.db.pool, command_id)
        .await?
        .filter(|command| command.guild_id.is_none_or(|scope| scope == guild_id))
        .filter(|command| command.kind == expected)
        .ok_or(AppError::NotFound)?;
    let application = applications::get(&state.db.pool, command.application_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if !guilds::is_member(&state.db.pool, guild_id, application.bot_user_id).await? {
        return Err(AppError::NotFound);
    }
    if command.default_member_permissions.is_some() {
        let granted = guilds::member_permissions(&state.db.pool, guild_id, viewer).await?;
        if !command.usable_with(granted) {
            return Err(AppError::Forbidden);
        }
    }
    Ok((command, application))
}

async fn command_target(
    state: &AppState,
    access: &ChannelAccess,
    viewer: UserId,
    command_id: CommandId,
    options: &[OptionValue],
) -> AppResult<Target> {
    let guild_id = access.channel.guild_id;
    let (command, application) =
        command_of(state, guild_id, viewer, command_id, CommandType::ChatInput).await?;
    let resolved = resolved_options(state, &command, guild_id, viewer, options).await?;
    Ok(Target {
        application_id: application.id,
        bot_user_id: application.bot_user_id,
        name: command.name.clone(),
        message_id: None,
        kind: PendingKind::Command,
        data: InteractionData::Command {
            command_id: command.id,
            name: command.name,
            options: resolved,
        },
        message: None,
        deadline: deadline(),
    })
}

async fn resolved_member(
    state: &AppState,
    channel: &rcord_proto::rest::Channel,
    target_id: UserId,
) -> AppResult<(rcord_proto::rest::User, ResolvedMember)> {
    let detail = super::moderation::member_detail(state, channel.guild_id, target_id).await?;
    let permissions =
        roles::channel_permissions(&state.db.pool, channel.guild_id, channel.id, target_id)
            .await?
            .unwrap_or_else(Permissions::empty);
    Ok((
        detail.user,
        ResolvedMember {
            role_ids: detail.role_ids,
            nick: detail.nick,
            timed_out_until: detail.timed_out_until,
            permissions,
        },
    ))
}

async fn user_command_target(
    state: &AppState,
    access: &ChannelAccess,
    viewer: UserId,
    command_id: CommandId,
    target_id: UserId,
) -> AppResult<Target> {
    let guild_id = access.channel.guild_id;
    let (command, application) =
        command_of(state, guild_id, viewer, command_id, CommandType::User).await?;
    let (user, member) = resolved_member(state, &access.channel, target_id).await?;
    let key = target_id.to_string();
    let mut resolved = ResolvedData::default();
    resolved.users.insert(key.clone(), user);
    resolved.members.insert(key, member);
    Ok(Target {
        application_id: application.id,
        bot_user_id: application.bot_user_id,
        name: command.name.clone(),
        message_id: None,
        kind: PendingKind::ContextMenu,
        data: InteractionData::UserCommand {
            command_id: command.id,
            name: command.name,
            target_id,
            resolved,
        },
        message: None,
        deadline: context_deadline(),
    })
}

async fn message_command_target(
    state: &AppState,
    access: &ChannelAccess,
    viewer: UserId,
    command_id: CommandId,
    target_id: MessageId,
) -> AppResult<Target> {
    let guild_id = access.channel.guild_id;
    let (command, application) =
        command_of(state, guild_id, viewer, command_id, CommandType::Message).await?;
    let found = message_api::channel_message(state, &access.channel, target_id.as_u64()).await?;
    let mut shown = vec![found];
    hydrate(state, &mut shown, viewer).await?;
    let message = shown.remove(0);
    let mut resolved = ResolvedData::default();
    if let Some(author) = users::find_by_id(&state.db.pool, message.author_id).await? {
        resolved.users.insert(author.id.to_string(), author);
    }
    resolved.messages.insert(target_id.to_string(), message);
    Ok(Target {
        application_id: application.id,
        bot_user_id: application.bot_user_id,
        name: command.name.clone(),
        message_id: None,
        kind: PendingKind::ContextMenu,
        data: InteractionData::MessageCommand {
            command_id: command.id,
            name: command.name,
            target_id,
            resolved,
        },
        message: None,
        deadline: context_deadline(),
    })
}

fn clicked<'a>(
    app: &'a AppMessage,
    custom_id: &str,
    values: &[String],
) -> AppResult<&'a Component> {
    let component = find_component(&app.components, custom_id).ok_or(AppError::NotFound)?;
    let problem = match component {
        Component::Button(button) => {
            if button.disabled || button.url.is_some() || !values.is_empty() {
                return Err(AppError::BadRequest("this button cannot be pressed".into()));
            }
            None
        }
        Component::Select(select) => {
            if select.disabled {
                return Err(AppError::BadRequest("this menu is disabled".into()));
            }
            select_values_problem(select, values)
        }
        Component::UserSelect(select)
        | Component::RoleSelect(select)
        | Component::ChannelSelect(select) => {
            if select.disabled {
                return Err(AppError::BadRequest("this menu is disabled".into()));
            }
            entity_values_problem(select, values)
        }
    };
    if let Some(problem) = problem {
        return Err(AppError::BadRequest(problem.into()));
    }
    Ok(component)
}

async fn entities_known(
    state: &AppState,
    guild_id: GuildId,
    viewer: UserId,
    component: &Component,
    values: &[String],
) -> AppResult<()> {
    if matches!(component, Component::Button(_) | Component::Select(_)) {
        return Ok(());
    }
    for value in values {
        let Some(id) = Snowflake::parse_decimal(value) else {
            return Err(AppError::BadRequest("unknown menu value".into()));
        };
        let known = match component {
            Component::UserSelect(_) => guilds::is_member(&state.db.pool, guild_id, id).await?,
            Component::RoleSelect(_) => roles::get(&state.db.pool, guild_id, id).await?.is_some(),
            Component::ChannelSelect(select) => {
                let visible = roles::channel_permissions(&state.db.pool, guild_id, id, viewer)
                    .await?
                    .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL));
                visible
                    && channels::get(&state.db.pool, ChannelId::from(id))
                        .await?
                        .is_some_and(|channel| select.accepts_channel(channel.kind))
            }
            Component::Button(_) | Component::Select(_) => true,
        };
        if !known {
            return Err(AppError::BadRequest(
                "menu values must name members, roles or visible channels of this server".into(),
            ));
        }
    }
    Ok(())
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
    let component = clicked(app, custom_id, &values)?;
    entities_known(state, access.channel.guild_id, viewer, component, &values).await?;
    let kind = component.kind();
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
        kind: PendingKind::Component,
        data: InteractionData::Component {
            custom_id: custom_id.to_string(),
            component_type: kind,
            values,
        },
        message: Some(message),
        deadline: deadline(),
    })
}

fn submitted(modal: &OpenModal, values: &[ModalValue]) -> Vec<ModalValue> {
    modal
        .components
        .iter()
        .map(|input| ModalValue {
            custom_id: input.custom_id.clone(),
            value: values
                .iter()
                .find(|value| value.custom_id == input.custom_id)
                .map(|value| value.value.clone())
                .unwrap_or_default(),
        })
        .collect()
}

fn opening_error(opening: Opening) -> AppError {
    match opening {
        Opening::Opened => AppError::Unavailable,
        Opening::UserCrowded => AppError::TooManyRequests,
        Opening::Full | Opening::ApplicationCrowded => AppError::Unavailable,
    }
}

struct Opened {
    id: InteractionId,
    application_id: ApplicationId,
    waiter: Option<oneshot::Receiver<Vec<CommandChoice>>>,
    deadline: Duration,
}

async fn dispatch(
    state: &AppState,
    user_id: UserId,
    guild_id: GuildId,
    channel_id: ChannelId,
    target: Target,
    modal: Option<ModalId>,
) -> AppResult<Opened> {
    let app_permissions =
        require_bot_access(state, guild_id, channel_id, target.bot_user_id).await?;
    let invoker = users::find_by_id(&state.db.pool, user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let id: InteractionId = state.next_id().await;
    let token = generate_token();
    let opening = state.interactions.open(
        id,
        Pending {
            token: token.clone(),
            application_id: target.application_id,
            bot_user_id: target.bot_user_id,
            guild_id,
            channel_id,
            user_id,
            name: target.name,
            message_id: target.message_id,
            kind: target.kind,
            opened: Instant::now(),
            answered: false,
            original: None,
            followups: Vec::new(),
            reserved: 0,
            deadline: target.deadline,
        },
    );
    if opening != Opening::Opened {
        return Err(opening_error(opening));
    }
    if let Some(modal_id) = modal {
        if !state.interactions.take_modal(modal_id, user_id) {
            state.interactions.finish(id);
            return Err(AppError::NotFound);
        }
    }
    let waiter = (target.kind == PendingKind::Autocomplete).then(|| state.interactions.wait(id));
    let payload = InteractionCreate {
        id,
        token,
        application_id: target.application_id,
        guild_id,
        channel_id,
        user: invoker,
        data: target.data,
        message: target.message.map(Box::new),
        app_permissions,
    };
    let _ = state.events.send(GatewayEvent::user(
        target.bot_user_id,
        INTERACTION_CREATE,
        GatewayEvent::payload(&payload),
    ));
    Ok(Opened {
        id,
        application_id: target.application_id,
        waiter,
        deadline: target.deadline,
    })
}

async fn autocomplete(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    command_id: CommandId,
    given: &[OptionValue],
    focused: &str,
) -> AppResult<AutocompleteChoices> {
    let access = interaction_access(state, channel_id, user_id).await?;
    let guild_id = access.channel.guild_id;
    let (command, application) =
        command_of(state, guild_id, user_id, command_id, CommandType::ChatInput).await?;
    let options = autocomplete_options(&command, given, focused)?;
    let target = Target {
        application_id: application.id,
        bot_user_id: application.bot_user_id,
        name: command.name.clone(),
        message_id: None,
        kind: PendingKind::Autocomplete,
        data: InteractionData::Autocomplete {
            command_id: command.id,
            name: command.name,
            options,
        },
        message: None,
        deadline: deadline(),
    };
    let opened = dispatch(state, user_id, guild_id, access.channel.id, target, None).await?;
    let _finish = Finish {
        hub: &state.interactions,
        id: opened.id,
    };
    let Some(waiter) = opened.waiter else {
        return Ok(AutocompleteChoices::default());
    };
    let answer = tokio::time::timeout(Duration::from_millis(AUTOCOMPLETE_WAIT_MS), waiter).await;
    let choices = match answer {
        Ok(Ok(choices)) => choices,
        _ => Vec::new(),
    };
    Ok(AutocompleteChoices { choices })
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<InteractionRequest>,
) -> AppResult<Response> {
    if let InteractionRequest::Autocomplete {
        channel_id,
        command_id,
        options,
        focused,
    } = &body
    {
        state.throttle(
            &format!("autocomplete:{}", user.id),
            AUTOCOMPLETE_LIMIT,
            USER_WINDOW,
        )?;
        let choices =
            autocomplete(&state, user.id, *channel_id, *command_id, options, focused).await?;
        return Ok(Json(choices).into_response());
    }
    state.throttle(&format!("interaction:{}", user.id), USER_LIMIT, USER_WINDOW)?;
    let mut modal_taken = None;
    let (access, target) = match body {
        InteractionRequest::Command {
            channel_id,
            command_id,
            options,
        } => {
            let access = interaction_access(&state, channel_id, user.id).await?;
            let guild_id = access.channel.guild_id;
            if let Some(rule) =
                super::automation_engine::slash_rule(&state, guild_id, command_id).await?
            {
                let accepted =
                    super::automation_engine::run_slash(&state, &access, user.id, rule, &options)
                        .await?;
                return Ok((StatusCode::ACCEPTED, Json(accepted)).into_response());
            }
            let target = command_target(&state, &access, user.id, command_id, &options).await?;
            (access, target)
        }
        InteractionRequest::Component {
            channel_id,
            message_id,
            custom_id,
            values,
        } => {
            let access = interaction_access(&state, channel_id, user.id).await?;
            let target =
                component_target(&state, &access, user.id, message_id, &custom_id, values).await?;
            (access, target)
        }
        InteractionRequest::UserCommand {
            channel_id,
            command_id,
            target_id,
        } => {
            let access = interaction_access(&state, channel_id, user.id).await?;
            let target =
                user_command_target(&state, &access, user.id, command_id, target_id).await?;
            (access, target)
        }
        InteractionRequest::MessageCommand {
            channel_id,
            command_id,
            target_id,
        } => {
            let access = interaction_access(&state, channel_id, user.id).await?;
            let target =
                message_command_target(&state, &access, user.id, command_id, target_id).await?;
            (access, target)
        }
        InteractionRequest::ModalSubmit { modal_id, values } => {
            let modal = state
                .interactions
                .modal(modal_id, user.id, Instant::now())
                .ok_or(AppError::NotFound)?;
            if let Some(problem) = modal_values_problem(&modal.components, &values) {
                return Err(modal_invalid(problem));
            }
            let access = interaction_access(&state, modal.channel_id, user.id).await?;
            if access.channel.guild_id != modal.guild_id {
                return Err(AppError::NotFound);
            }
            let fields = submitted(&modal, &values);
            modal_taken = Some(modal.id);
            let target = Target {
                application_id: modal.application_id,
                bot_user_id: modal.bot_user_id,
                name: modal.name.clone(),
                message_id: modal.message_id,
                kind: PendingKind::ModalSubmit,
                data: InteractionData::ModalSubmit {
                    custom_id: modal.custom_id.clone(),
                    fields,
                },
                message: None,
                deadline: deadline(),
            };
            (access, target)
        }
        InteractionRequest::Autocomplete { .. } => {
            return Err(AppError::BadRequest("unexpected autocomplete".into()));
        }
    };
    let guild_id = access.channel.guild_id;
    let opened = dispatch(
        &state,
        user.id,
        guild_id,
        access.channel.id,
        target,
        modal_taken,
    )
    .await?;
    Ok((
        StatusCode::ACCEPTED,
        Json(InteractionAccepted {
            id: opened.id,
            application_id: opened.application_id,
            deadline_ms: u64::try_from(opened.deadline.as_millis())
                .unwrap_or(INTERACTION_DEADLINE_MS),
            automation_id: None,
            completed: false,
        }),
    )
        .into_response())
}

fn claim_error(claim: Claim) -> AppError {
    match claim {
        Claim::Unknown | Claim::Expired => AppError::NotFound,
        Claim::Unanswered => AppError::BadRequest(
            "answer the interaction through its callback before editing or following up".into(),
        ),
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
    app_media::resolve_embeds(state, &mut embeds, &data.files).await?;
    Ok(AppMessage {
        embeds,
        components: data.components.clone(),
        ..AppMessage::default()
    })
}

fn ephemeral_text(raw: &str, parts: &AppMessage, deferred: bool) -> AppResult<String> {
    let content = raw.trim();
    let filled = !parts.embeds.is_empty() || !parts.components.is_empty() || deferred;
    if content.chars().count() > 4000 || (content.is_empty() && !filled) {
        return Err(AppError::BadRequest(
            "a reply needs content, an embed or a component".into(),
        ));
    }
    Ok(content.to_string())
}

fn interaction_of(id: InteractionId, pending: &Pending, deferred: bool) -> MessageInteraction {
    MessageInteraction {
        id,
        name: pending.name.clone(),
        user_id: pending.user_id,
        deferred,
        context_menu: pending.kind == PendingKind::ContextMenu,
    }
}

async fn reply_ephemeral(
    state: &AppState,
    pending: &Pending,
    interaction: MessageInteraction,
    data: &InteractionMessage,
) -> AppResult<Message> {
    if !data.files.is_empty() || !data.attachments.is_empty() {
        return Err(ephemeral_files());
    }
    let parts = checked_parts(state, data).await?;
    let content = ephemeral_text(&data.content, &parts, interaction.deferred)?;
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
        attachment_ids: data.files.iter().map(|file| file.id).collect(),
        files: data.files,
        ..CreateMessageRequest::default()
    };
    post(state, pending.bot_user_id, access, body, None, None).await
}

async fn reply(
    state: &AppState,
    id: InteractionId,
    pending: &Pending,
    data: InteractionMessage,
    deferred: bool,
) -> AppResult<Message> {
    let interaction = interaction_of(id, pending, deferred);
    if data.ephemeral {
        reply_ephemeral(state, pending, interaction, &data).await
    } else {
        reply_public(state, pending, interaction, data).await
    }
}

async fn rewrite(
    state: &AppState,
    pending: &Pending,
    message_id: MessageId,
    data: InteractionMessage,
) -> AppResult<Message> {
    let now = Instant::now();
    if let Some((current, owner, guild_id)) = state.interactions.ephemeral(message_id, now) {
        if owner != pending.user_id || current.author_id != pending.bot_user_id {
            return Err(AppError::NotFound);
        }
        if !data.files.is_empty() || !data.attachments.is_empty() {
            return Err(ephemeral_files());
        }
        let parts = checked_parts(state, &data).await?;
        let content = ephemeral_text(&data.content, &parts, false)?;
        let kept = current.app.as_deref().cloned().unwrap_or_default();
        let deferred = kept
            .interaction
            .as_ref()
            .is_some_and(|interaction| interaction.deferred);
        let next = Message {
            content,
            edited: current.edited || !deferred,
            app: Some(Box::new(AppMessage {
                embeds: parts.embeds,
                components: parts.components,
                interaction: kept
                    .interaction
                    .clone()
                    .map(|interaction| MessageInteraction {
                        deferred: false,
                        ..interaction
                    }),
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
    let keep = (!data.attachments.is_empty()).then(|| data.kept.clone());
    let mut files = message_api::kept_files(state, message_id, keep.as_deref()).await?;
    files.extend(data.files.iter().cloned());
    let added: Vec<AttachmentId> = data.files.iter().map(|file| file.id).collect();
    let body = CreateMessageRequest {
        embeds: data.embeds,
        components: data.components,
        files,
        ..CreateMessageRequest::default()
    };
    let parts = message_api::app_parts(state, pending.bot_user_id, &body)
        .await?
        .unwrap_or_default();
    let deferred = kept
        .interaction
        .as_ref()
        .is_some_and(|interaction| interaction.deferred);
    let app = AppMessage {
        embeds: parts.embeds,
        components: parts.components,
        application_id: kept.application_id.or(parts.application_id),
        interaction: kept
            .interaction
            .clone()
            .map(|interaction| MessageInteraction {
                deferred: false,
                ..interaction
            }),
        ..kept
    };
    revise_from_app(
        state,
        &access,
        current,
        &data.content,
        app,
        !deferred,
        message_api::FileEdit { keep, add: added },
    )
    .await
}

fn ephemeral_files() -> AppError {
    AppError::Proto(ProtoError::new(EPHEMERAL_FILES_CODE, EPHEMERAL_FILES))
}

async fn received_message(
    state: &AppState,
    bot_user_id: UserId,
    request: Request,
) -> AppResult<Result<InteractionMessage, Response>> {
    let incoming =
        match super::bot_files::read::<InteractionMessage>(state, Some(bot_user_id), request)
            .await?
        {
            Ok(incoming) => incoming,
            Err(refusal) => return Ok(Err(refusal)),
        };
    let mut data = incoming.body;
    let committed =
        super::bot_files::commit(state, bot_user_id, incoming.files, &data.attachments).await?;
    data.files = committed.files;
    data.kept = committed.kept;
    Ok(Ok(data))
}

async fn received_response(
    state: &AppState,
    bot_user_id: UserId,
    request: Request,
) -> AppResult<Result<InteractionResponse, Response>> {
    let incoming =
        match super::bot_files::read::<InteractionResponse>(state, Some(bot_user_id), request)
            .await?
        {
            Ok(incoming) => incoming,
            Err(refusal) => return Ok(Err(refusal)),
        };
    let mut body = incoming.body;
    match &mut body {
        InteractionResponse::ChannelMessage { data }
        | InteractionResponse::UpdateMessage { data } => {
            let committed =
                super::bot_files::commit(state, bot_user_id, incoming.files, &data.attachments)
                    .await?;
            data.files = committed.files;
            data.kept = committed.kept;
        }
        _ if !incoming.files.is_empty() => {
            super::bot_files::drop_received(&incoming.files).await;
            return Err(AppError::BadRequest(
                "only a message response can carry files".into(),
            ));
        }
        _ => {}
    }
    Ok(Ok(body))
}

fn files_of(body: &InteractionResponse) -> Vec<rcord_proto::interaction::MessageFile> {
    match body {
        InteractionResponse::ChannelMessage { data }
        | InteractionResponse::UpdateMessage { data } => data.files.clone(),
        _ => Vec::new(),
    }
}

async fn remove(state: &AppState, pending: &Pending, message_id: MessageId) -> AppResult<()> {
    let now = Instant::now();
    if let Some((current, owner, guild_id)) = state.interactions.ephemeral(message_id, now) {
        if owner != pending.user_id || current.author_id != pending.bot_user_id {
            return Err(AppError::NotFound);
        }
        state.interactions.drop_ephemeral(message_id);
        let _ = state.events.send(GatewayEvent::user(
            owner,
            MESSAGE_DELETE,
            GatewayEvent::payload(&MessageDelete {
                id: message_id,
                channel_id: current.channel_id,
                guild_id: Some(guild_id),
                thread_id: None,
            }),
        ));
        return Ok(());
    }
    let channel = channels::get(&state.db.pool, pending.channel_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let current = messages::get(&state.db.pool, message_id)
        .await?
        .filter(|message| {
            message.channel_id == pending.channel_id && message.author_id == pending.bot_user_id
        })
        .ok_or(AppError::NotFound)?;
    erase(state, &channel, &current).await
}

async fn show_modal(
    state: &AppState,
    id: InteractionId,
    pending: &Pending,
    data: ModalSpec,
) -> AppResult<ModalCreate> {
    if let Some(problem) = modal_problem(&data) {
        return Err(AppError::BadRequest(problem));
    }
    let application = applications::get(&state.db.pool, pending.application_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let icon = users::find_by_id(&state.db.pool, pending.bot_user_id)
        .await?
        .and_then(|bot| bot.avatar_url);
    let modal_id: ModalId = state.next_id().await;
    let opened = Instant::now();
    state.interactions.open_modal(OpenModal {
        id: modal_id,
        application_id: pending.application_id,
        bot_user_id: pending.bot_user_id,
        guild_id: pending.guild_id,
        channel_id: pending.channel_id,
        user_id: pending.user_id,
        name: pending.name.clone(),
        custom_id: data.custom_id.clone(),
        components: data.components.clone(),
        message_id: pending.message_id,
        opened,
    });
    let shown = ModalCreate {
        id: modal_id,
        interaction_id: id,
        application_id: pending.application_id,
        application_name: application.name,
        application_icon_url: icon,
        guild_id: pending.guild_id,
        channel_id: pending.channel_id,
        custom_id: data.custom_id,
        title: data.title,
        components: data.components,
        expires_at_ms: unix_now_ms().saturating_add(MODAL_TTL_SECS * 1_000),
    };
    let _ = state.events.send(GatewayEvent::user(
        pending.user_id,
        INTERACTION_MODAL_CREATE,
        GatewayEvent::payload(&shown),
    ));
    state.interactions.finish(id);
    Ok(shown)
}

async fn require_bot_member(state: &AppState, pending: &Pending) -> AppResult<()> {
    if guilds::is_member(&state.db.pool, pending.guild_id, pending.bot_user_id).await? {
        channels::get(&state.db.pool, pending.channel_id)
            .await?
            .ok_or(AppError::NotFound)?;
        Ok(())
    } else {
        state
            .interactions
            .forget_bot_in_guild(pending.bot_user_id, pending.guild_id);
        Err(AppError::NotFound)
    }
}

fn clicked_message(pending: &Pending) -> AppResult<MessageId> {
    pending.message_id.ok_or_else(|| {
        AppError::BadRequest(
            "only a component or a modal opened from a message can update it".into(),
        )
    })
}

pub async fn callback(
    State(state): State<AppState>,
    Path((interaction_id, token)): Path<(u64, String)>,
    request: Request,
) -> AppResult<Response> {
    let id = InteractionId::from_u64(interaction_id);
    let peeked = state
        .interactions
        .peek(id, &token, Instant::now())
        .map_err(claim_error)?;
    throttle_bot(&state, peeked.bot_user_id)?;
    let body = match received_response(&state, peeked.bot_user_id, request).await? {
        Ok(body) => body,
        Err(refusal) => return Ok(refusal),
    };
    let files = files_of(&body);
    let answered = answer(&state, id, &token, &peeked, body).await;
    if answered.is_err() {
        super::bot_files::forget(&state, peeked.bot_user_id, &files).await;
    }
    answered
}

async fn answer(
    state: &AppState,
    id: InteractionId,
    token: &str,
    peeked: &Pending,
    body: InteractionResponse,
) -> AppResult<Response> {
    let state = state.clone();
    let now = Instant::now();
    let autocompleting = peeked.kind == PendingKind::Autocomplete;
    match &body {
        InteractionResponse::AutocompleteResult { .. } if !autocompleting => {
            return Err(AppError::BadRequest(
                "only an autocomplete interaction answers with choices".into(),
            ));
        }
        InteractionResponse::AutocompleteResult { .. } => {}
        _ if autocompleting => {
            return Err(AppError::BadRequest(
                "an autocomplete interaction answers with autocomplete_result".into(),
            ));
        }
        InteractionResponse::Modal { .. } if peeked.kind == PendingKind::ModalSubmit => {
            return Err(AppError::BadRequest(
                "a modal submission cannot open another modal".into(),
            ));
        }
        _ => {}
    }
    let pending = state
        .interactions
        .claim(id, token, now)
        .map_err(claim_error)?;
    require_bot_member(&state, &pending).await?;
    let answered = match body {
        InteractionResponse::AutocompleteResult { data } => {
            if let Some(problem) = autocomplete_problem(&data.choices) {
                return Err(AppError::BadRequest(problem));
            }
            state.interactions.resolve(id, data.choices.clone());
            return Ok(Json(data).into_response());
        }
        InteractionResponse::Modal { data } => {
            let shown = show_modal(&state, id, &pending, data).await?;
            return Ok(Json(shown).into_response());
        }
        InteractionResponse::ChannelMessage { data } => {
            let ephemeral = data.ephemeral;
            let message = reply(&state, id, &pending, data, false).await?;
            (
                message,
                Original::Message {
                    id: MessageId::from_u64(0),
                    ephemeral,
                },
            )
        }
        InteractionResponse::DeferredChannelMessage { data } => {
            let placeholder = InteractionMessage {
                ephemeral: data.ephemeral,
                ..InteractionMessage::default()
            };
            let message = reply(&state, id, &pending, placeholder, true).await?;
            (
                message,
                Original::Message {
                    id: MessageId::from_u64(0),
                    ephemeral: data.ephemeral,
                },
            )
        }
        InteractionResponse::UpdateMessage { data } => {
            let target = clicked_message(&pending)?;
            let message = rewrite(&state, &pending, target, data).await?;
            (message, Original::Clicked { id: target })
        }
        InteractionResponse::DeferredUpdateMessage => {
            let target = clicked_message(&pending)?;
            state
                .interactions
                .set_original(id, Original::Clicked { id: target });
            let _ = state.events.send(GatewayEvent::user(
                pending.user_id,
                INTERACTION_DEFERRED,
                serde_json::json!({ "interaction_id": id, "message_id": target }),
            ));
            return Ok(
                Json(serde_json::json!({ "type": "deferred_update_message" })).into_response(),
            );
        }
    };
    let (message, original) = answered;
    let original = match original {
        Original::Message { ephemeral, .. } => Original::Message {
            id: message.id,
            ephemeral,
        },
        clicked => clicked,
    };
    state.interactions.set_original(id, original);
    Ok(Json(message).into_response())
}

async fn resumed(state: &AppState, interaction_id: u64, token: &str) -> AppResult<Pending> {
    let id = InteractionId::from_u64(interaction_id);
    let peeked = state
        .interactions
        .answered(id, token, Instant::now())
        .map_err(claim_error)?;
    throttle_bot(state, peeked.bot_user_id)?;
    require_bot_member(state, &peeked).await?;
    Ok(peeked)
}

pub async fn followup(
    State(state): State<AppState>,
    Path((interaction_id, token)): Path<(u64, String)>,
    request: Request,
) -> AppResult<Response> {
    let pending = resumed(&state, interaction_id, &token).await?;
    let data = match received_message(&state, pending.bot_user_id, request).await? {
        Ok(data) => data,
        Err(refusal) => return Ok(refusal),
    };
    let files = data.files.clone();
    let id = InteractionId::from_u64(interaction_id);
    if !state.interactions.reserve_followup(id) {
        super::bot_files::forget(&state, pending.bot_user_id, &files).await;
        return Err(AppError::Proto(ProtoError::new(
            FOLLOWUP_LIMIT_CODE,
            FOLLOWUP_LIMIT,
        )));
    }
    let posted = reply(&state, id, &pending, data, false).await;
    state
        .interactions
        .settle_followup(id, posted.as_ref().ok().map(|message| message.id));
    match posted {
        Ok(message) => Ok(Json(message).into_response()),
        Err(error) => {
            super::bot_files::forget(&state, pending.bot_user_id, &files).await;
            Err(error)
        }
    }
}

fn addressed(pending: &Pending, reference: &str) -> AppResult<MessageId> {
    if reference == ORIGINAL {
        return pending.original.map(Original::id).ok_or(AppError::NotFound);
    }
    let message_id = Snowflake::parse_decimal(reference).ok_or(AppError::NotFound)?;
    let known = pending.followups.contains(&message_id)
        || pending
            .original
            .is_some_and(|original| original.id() == message_id);
    if known {
        Ok(message_id)
    } else {
        Err(AppError::NotFound)
    }
}

pub async fn edit_response(
    State(state): State<AppState>,
    Path((interaction_id, token, reference)): Path<(u64, String, String)>,
    request: Request,
) -> AppResult<Response> {
    let pending = resumed(&state, interaction_id, &token).await?;
    let message_id = addressed(&pending, &reference)?;
    let data = match received_message(&state, pending.bot_user_id, request).await? {
        Ok(data) => data,
        Err(refusal) => return Ok(refusal),
    };
    let files = data.files.clone();
    match rewrite(&state, &pending, message_id, data).await {
        Ok(message) => Ok(Json(message).into_response()),
        Err(error) => {
            super::bot_files::forget(&state, pending.bot_user_id, &files).await;
            Err(error)
        }
    }
}

pub async fn delete_response(
    State(state): State<AppState>,
    Path((interaction_id, token, reference)): Path<(u64, String, String)>,
) -> AppResult<&'static str> {
    let pending = resumed(&state, interaction_id, &token).await?;
    let message_id = addressed(&pending, &reference)?;
    remove(&state, &pending, message_id).await?;
    Ok("ok")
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
            kind: PendingKind::Command,
            opened,
            answered: false,
            original: None,
            followups: Vec::new(),
            reserved: 0,
            deadline: deadline(),
        }
    }

    fn modal(id: u64, user: u64, opened: Instant) -> OpenModal {
        OpenModal {
            id: ModalId::from_u64(id),
            application_id: ApplicationId::from_u64(1),
            bot_user_id: UserId::from_u64(2),
            guild_id: GuildId::from_u64(3),
            channel_id: ChannelId::from_u64(4),
            user_id: UserId::from_u64(user),
            name: "ticket".into(),
            custom_id: "ticket".into(),
            components: Vec::new(),
            message_id: None,
            opened,
        }
    }

    #[test]
    fn interactions_are_answered_once_within_five_seconds() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        let id = InteractionId::from_u64(9);
        assert_eq!(hub.open(id, pending(start)), Opening::Opened);
        assert_eq!(hub.peek(id, "wrong", start).err(), Some(Claim::Unknown));
        assert_eq!(
            hub.peek(InteractionId::from_u64(10), "secret", start).err(),
            Some(Claim::Unknown)
        );
        assert_eq!(
            hub.answered(id, "secret", start).err(),
            Some(Claim::Unanswered)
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
        assert!(hub
            .answered(id, "secret", start + Duration::from_secs(600))
            .is_ok());
        assert_eq!(
            hub.answered(id, "secret", start + token_ttl()).err(),
            Some(Claim::Expired)
        );
        assert_eq!(
            hub.answered(id, "wrong", start + Duration::from_secs(5))
                .err(),
            Some(Claim::Unknown)
        );
    }

    #[test]
    fn the_registries_stay_bounded_per_user_application_and_instance() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        for index in 0..USER_LIVE_MAX as u64 {
            assert_eq!(
                hub.open(InteractionId::from_u64(index), pending(start)),
                Opening::Opened
            );
        }
        assert_eq!(
            hub.open(InteractionId::from_u64(u64::MAX), pending(start)),
            Opening::UserCrowded
        );
        let later = start + deadline() + Duration::from_secs(1);
        assert_eq!(
            hub.open(InteractionId::from_u64(u64::MAX), pending(later)),
            Opening::Opened
        );
        let crowded = InteractionHub::default();
        for index in 0..APPLICATION_LIVE_MAX as u64 {
            let mut entry = pending(start);
            entry.user_id = UserId::from_u64(1_000 + index);
            assert_eq!(
                crowded.open(InteractionId::from_u64(index), entry),
                Opening::Opened
            );
        }
        let mut stranger = pending(start);
        stranger.user_id = UserId::from_u64(99_999);
        assert_eq!(
            crowded.open(InteractionId::from_u64(u64::MAX), stranger.clone()),
            Opening::ApplicationCrowded
        );
        stranger.application_id = ApplicationId::from_u64(7);
        assert_eq!(
            crowded.open(InteractionId::from_u64(u64::MAX), stranger),
            Opening::Opened
        );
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
    fn ephemeral_answers_are_capped_in_bytes_per_application() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        let bulky = "x".repeat(200_000);
        for index in 0..40u64 {
            let message = Message::plain(
                MessageId::from_u64(index + 1),
                ChannelId::from_u64(4),
                UserId::from_u64(2),
                bulky.clone(),
            );
            hub.keep(message, UserId::from_u64(5), GuildId::from_u64(3), start);
        }
        let own: usize = lock(&hub.ephemerals)
            .values()
            .filter(|entry| entry.message.author_id == UserId::from_u64(2))
            .map(|entry| entry.bytes)
            .sum();
        assert!(own <= EPHEMERAL_APPLICATION_BYTES_MAX, "{own}");
        assert!(hub.ephemeral(MessageId::from_u64(40), start).is_some());
        assert!(hub.ephemeral(MessageId::from_u64(1), start).is_none());
        let neighbour = Message::plain(
            MessageId::from_u64(1_000),
            ChannelId::from_u64(4),
            UserId::from_u64(9),
            "petit",
        );
        hub.keep(neighbour, UserId::from_u64(6), GuildId::from_u64(3), start);
        assert!(hub.ephemeral(MessageId::from_u64(1_000), start).is_some());
        assert!(
            hub.ephemeral(MessageId::from_u64(40), start).is_some(),
            "another application does not evict this one"
        );
    }

    #[test]
    fn follow_ups_are_capped_and_the_original_is_remembered() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        let id = InteractionId::from_u64(40);
        assert_eq!(hub.open(id, pending(start)), Opening::Opened);
        assert!(hub.claim(id, "secret", start).is_ok());
        hub.set_original(
            id,
            Original::Message {
                id: MessageId::from_u64(77),
                ephemeral: false,
            },
        );
        assert!(hub.reserve_followup(id));
        hub.settle_followup(id, None);
        for _ in 0..FOLLOWUPS_MAX {
            assert!(hub.reserve_followup(id));
        }
        assert!(!hub.reserve_followup(id));
        for index in 0..FOLLOWUPS_MAX as u64 {
            hub.settle_followup(id, Some(MessageId::from_u64(100 + index)));
        }
        assert!(!hub.reserve_followup(id));
        let resumed = hub.answered(id, "secret", start).expect("answered");
        assert_eq!(
            addressed(&resumed, ORIGINAL).ok(),
            Some(MessageId::from_u64(77))
        );
        assert_eq!(
            addressed(&resumed, "100").ok(),
            Some(MessageId::from_u64(100))
        );
        assert!(addressed(&resumed, "999").is_err());
        assert!(addressed(&resumed, "abc").is_err());
        hub.finish(id);
        assert_eq!(
            hub.answered(id, "secret", start).err(),
            Some(Claim::Unknown)
        );
    }

    #[test]
    fn modals_are_one_per_user_bounded_and_taken_once_by_their_owner() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        hub.open_modal(modal(1, 5, start));
        hub.open_modal(modal(2, 5, start));
        assert_eq!(hub.open_modals(), 1);
        assert!(hub
            .modal(ModalId::from_u64(1), UserId::from_u64(5), start)
            .is_none());
        assert!(hub
            .modal(ModalId::from_u64(2), UserId::from_u64(6), start)
            .is_none());
        assert!(hub
            .modal(ModalId::from_u64(2), UserId::from_u64(5), start)
            .is_some());
        assert!(hub
            .modal(
                ModalId::from_u64(2),
                UserId::from_u64(5),
                start + Duration::from_secs(MODAL_TTL_SECS)
            )
            .is_none());
        assert!(!hub.take_modal(ModalId::from_u64(2), UserId::from_u64(6)));
        assert!(hub.take_modal(ModalId::from_u64(2), UserId::from_u64(5)));
        assert!(!hub.take_modal(ModalId::from_u64(2), UserId::from_u64(5)));
        let waiting = InteractionId::from_u64(50);
        let receiver = hub.wait(waiting);
        {
            let _finish = Finish {
                hub: &hub,
                id: waiting,
            };
        }
        assert!(lock(&hub.waiters).is_empty());
        drop(receiver);
        for index in 0..=MODALS_MAX as u64 {
            hub.open_modal(modal(100 + index, 10_000 + index, start));
        }
        assert_eq!(hub.open_modals(), MODALS_MAX);
    }

    #[test]
    fn forgetting_users_applications_and_departed_bots_drops_their_entries() {
        let hub = InteractionHub::default();
        let start = Instant::now();
        let gone = UserId::from_u64(5);
        let other = UserId::from_u64(6);
        let mut kept = pending(start);
        kept.user_id = other;
        assert_eq!(
            hub.open(InteractionId::from_u64(1), pending(start)),
            Opening::Opened
        );
        assert_eq!(
            hub.open(InteractionId::from_u64(2), kept.clone()),
            Opening::Opened
        );
        for (index, owner) in [(10, gone), (11, other)] {
            let message = Message::plain(
                MessageId::from_u64(index),
                ChannelId::from_u64(4),
                UserId::from_u64(2),
                "chut",
            );
            hub.keep(message, owner, GuildId::from_u64(3), start);
        }
        hub.open_modal(modal(20, 5, start));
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
        assert_eq!(hub.open_modals(), 0);
        hub.open_modal(modal(21, 6, start));
        hub.forget_bot_in_guild(UserId::from_u64(2), GuildId::from_u64(3));
        assert!(hub
            .peek(InteractionId::from_u64(2), "secret", start)
            .is_err());
        assert!(hub.ephemeral(MessageId::from_u64(11), start).is_none());
        assert_eq!(hub.open_modals(), 0);
        assert_eq!(hub.open(InteractionId::from_u64(3), kept), Opening::Opened);
        hub.forget_application(ApplicationId::from_u64(1));
        assert!(hub
            .peek(InteractionId::from_u64(3), "secret", start)
            .is_err());
    }

    #[test]
    fn subcommands_are_walked_and_autocomplete_marks_the_focused_option() {
        let spec: rcord_proto::application::CommandSpec = serde_json::from_value(serde_json::json!({
            "name": "music",
            "description": "Musique",
            "options": [
                { "name": "queue", "description": "File", "type": "subcommand_group", "options": [
                    { "name": "add", "description": "Ajouter", "type": "subcommand", "options": [
                        { "name": "song", "description": "Titre", "type": "string", "required": true, "autocomplete": true },
                        { "name": "loud", "description": "Fort", "type": "boolean" }
                    ] }
                ] },
                { "name": "stop", "description": "Arrêter", "type": "subcommand" }
            ]
        }))
        .expect("spec");
        let command = ApplicationCommand {
            id: CommandId::from_u64(1),
            application_id: ApplicationId::from_u64(2),
            guild_id: None,
            name: spec.name,
            description: spec.description,
            options: spec.options,
            kind: spec.kind,
            default_member_permissions: spec.default_member_permissions,
        };
        let given: Vec<OptionValue> = serde_json::from_value(serde_json::json!([
            { "name": "queue", "options": [
                { "name": "add", "options": [{ "name": "song", "value": "bea\u{7}tles".repeat(30) }] }
            ] }
        ]))
        .expect("given");
        let tree = autocomplete_options(&command, &given, "song").expect("tree");
        assert_eq!(tree[0].name, "queue");
        assert_eq!(tree[0].options[0].name, "add");
        let leaf = &tree[0].options[0].options[0];
        assert!(leaf.focused);
        assert_eq!(
            leaf.value.as_str().map(|text| text.chars().count()),
            Some(AUTOCOMPLETE_VALUE_MAX_CHARS)
        );
        assert!(autocomplete_options(&command, &given, "loud").is_err());
        let branchless: Vec<OptionValue> =
            serde_json::from_value(serde_json::json!([{ "name": "stop" }, { "name": "queue" }]))
                .expect("two");
        assert!(branch(&command, &branchless).is_err());
        let valued: Vec<OptionValue> =
            serde_json::from_value(serde_json::json!([{ "name": "stop", "value": 3 }]))
                .expect("valued");
        assert!(branch(&command, &valued).is_err());
        let stop: Vec<OptionValue> =
            serde_json::from_value(serde_json::json!([{ "name": "stop" }])).expect("stop");
        let picked = branch(&command, &stop).expect("stop branch");
        assert_eq!(picked.label, "music stop");
        assert!(picked.specs.is_empty());
        assert_eq!(nest(&picked.path, Vec::new())[0].name, "stop");
    }
}
