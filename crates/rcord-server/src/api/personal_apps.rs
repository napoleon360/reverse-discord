use super::dms as dm_api;
use super::guide::settings_changed;
use super::interactions::{Pending, PendingKind};
use super::roles::{channel_access, ChannelAccess};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use rcord_common::time::unix_now_secs;
use rcord_db::repos::applications::{self, ApplicationRecord};
use rcord_db::repos::user_apps::{self, Installation};
use rcord_db::repos::{
    dms, friends, guilds, ignores, message_requests, moderation, official_bot, roles, users,
};
use rcord_proto::application::{
    ApplicationCommand, AvailableCommand, IntegrationType, InteractionContext,
};
use rcord_proto::automod::{AUTOMOD_BLOCKED_CODE, NEWCOMER_HOLD_CODE};
use rcord_proto::ids::{ApplicationId, ChannelId, GuildId, InteractionId, UserId};
use rcord_proto::interaction::{
    AppMessage, InteractionMessage, MessageInteraction, RichEmbed, ATTACHMENT_SCHEME,
};
use rcord_proto::layout::{cited_files, is_laid_out, reworded, Block, LayoutComponent};
use rcord_proto::oauth::{OAUTH_ACCOUNT_CHANGED, OAUTH_ACCOUNT_CHANGED_CODE};
use rcord_proto::personal_apps::{
    AnswerRefusal, InstallForSelfRequest, InteractionRefused, PersonalApplication,
    INTERACTION_REFUSED, PERSONAL_ANSWER_REFUSED, PERSONAL_ANSWER_REFUSED_CODE, PERSONAL_APPS_FULL,
    PERSONAL_APPS_FULL_CODE, PERSONAL_CONTROLS, PERSONAL_CONTROLS_CODE, PERSONAL_INSTALL_REFUSED,
    PERSONAL_INSTALL_REFUSED_CODE, USER_APPLICATIONS_UPDATE,
};
use rcord_proto::rest::{spoiler_filename, Attachment, Message, User};
use rcord_proto::screening::SCREENING_REQUIRED_CODE;
use rcord_proto::social::DmChannel;
use rcord_proto::{Permissions, ProtoError};
use std::collections::HashSet;
use std::time::Duration;

const INSTALL_LIMIT: u32 = 20;
const INSTALL_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/applications", get(list).post(install))
        .route(
            "/users/@me/applications/{application_id}",
            delete(uninstall),
        )
}

fn refused(code: i32, message: &str) -> AppError {
    AppError::Refused(ProtoError::new(code, message))
}

pub(super) fn install_refused() -> AppError {
    refused(PERSONAL_INSTALL_REFUSED_CODE, PERSONAL_INSTALL_REFUSED)
}

pub(super) fn controls_reserved() -> AppError {
    refused(PERSONAL_CONTROLS_CODE, PERSONAL_CONTROLS)
}

fn not_delivered() -> AppError {
    refused(PERSONAL_ANSWER_REFUSED_CODE, PERSONAL_ANSWER_REFUSED)
}

fn now() -> i64 {
    i64::try_from(unix_now_secs()).unwrap_or(i64::MAX)
}

pub(crate) fn tell(state: &AppState, people: &[UserId]) {
    let payload = GatewayEvent::payload(&serde_json::json!({}));
    for outbound in GatewayEvent::users(people, USER_APPLICATIONS_UPDATE, &payload) {
        let _ = state.events.send(outbound);
    }
}

pub(crate) fn withdrawn(state: &AppState, application_id: ApplicationId, people: &[UserId]) {
    for user_id in people {
        state.interactions.forget_personal(*user_id, application_id);
    }
    tell(state, people);
}

pub(crate) async fn clients_of(
    state: &AppState,
    owner_id: UserId,
) -> AppResult<Vec<(ApplicationId, UserId)>> {
    Ok(user_apps::installers_of_owner(&state.db.pool, owner_id).await?)
}

pub(crate) fn clients_left(state: &AppState, clients: &[(ApplicationId, UserId)]) {
    for (application_id, user_id) in clients {
        withdrawn(state, *application_id, &[*user_id]);
    }
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<PersonalApplication>>> {
    Ok(Json(user_apps::list(&state.db.pool, user.id).await?))
}

pub(super) async fn install_for_self(
    state: &AppState,
    user_id: UserId,
    body: &InstallForSelfRequest,
) -> AppResult<()> {
    if body.account_id != user_id {
        return Err(refused(OAUTH_ACCOUNT_CHANGED_CODE, OAUTH_ACCOUNT_CHANGED));
    }
    state.throttle(
        &format!("personal-install:{user_id}"),
        INSTALL_LIMIT,
        INSTALL_WINDOW,
    )?;
    let outcome = user_apps::install(
        &state.db.pool,
        user_id,
        body.application_id,
        &body.shown,
        now(),
    )
    .await?;
    match outcome {
        Installation::Installed => {
            tell(state, &[user_id]);
            Ok(())
        }
        Installation::AlreadyThere => Ok(()),
        Installation::ReadAgain => Err(settings_changed()),
        Installation::NotOffered => Err(install_refused()),
        Installation::Full => Err(refused(PERSONAL_APPS_FULL_CODE, PERSONAL_APPS_FULL)),
        Installation::Unknown => Err(AppError::NotFound),
    }
}

pub async fn install(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<InstallForSelfRequest>,
) -> AppResult<Json<Vec<PersonalApplication>>> {
    install_for_self(&state, user.id, &body).await?;
    Ok(Json(user_apps::list(&state.db.pool, user.id).await?))
}

pub async fn uninstall(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<Json<Vec<PersonalApplication>>> {
    let application_id = ApplicationId::from_u64(application_id);
    if user_apps::remove(&state.db.pool, user.id, application_id).await? {
        withdrawn(&state, application_id, &[user.id]);
    }
    Ok(Json(user_apps::list(&state.db.pool, user.id).await?))
}

fn conversation_refused() -> AppError {
    super::applications::bot_peer_refused()
}

pub(super) async fn admit_conversation(
    state: &AppState,
    channel: &DmChannel,
    user_id: UserId,
) -> AppResult<()> {
    dm_api::refuse_secret(channel)?;
    if channel.saved_notes || channel.recipients.iter().any(|person| person.bot) {
        return Err(conversation_refused());
    }
    if !channel.recipients.iter().any(|person| person.id == user_id) {
        return Err(AppError::NotFound);
    }
    let waiting = message_requests::holders(&state.db.pool, channel.id).await?;
    if waiting.is_empty() {
        Ok(())
    } else {
        Err(super::message_requests::limit_reached())
    }
}

pub(super) async fn conversation_of(
    state: &AppState,
    channel_id: ChannelId,
    user_id: UserId,
) -> AppResult<DmChannel> {
    let channel = dm_api::interactive_channel(state, channel_id.as_u64(), user_id).await?;
    admit_conversation(state, &channel, user_id).await?;
    Ok(channel)
}

pub(super) fn offered_here(command: &ApplicationCommand, seated: bool) -> bool {
    seated && command.is_offered_to(IntegrationType::GuildInstall)
}

async fn welcome_in(
    state: &AppState,
    guild_id: GuildId,
    channel_id: ChannelId,
    bot_user_id: UserId,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    if moderation::is_banned(pool, guild_id, bot_user_id).await? {
        return Ok(false);
    }
    if !guilds::is_member(pool, guild_id, bot_user_id).await? {
        return Ok(true);
    }
    Ok(
        roles::channel_permissions(pool, guild_id, channel_id, bot_user_id)
            .await?
            .is_some_and(|granted| granted.contains(Permissions::VIEW_CHANNEL)),
    )
}

pub(super) async fn require_usable(
    state: &AppState,
    viewer: UserId,
    command: &ApplicationCommand,
    context: InteractionContext,
) -> AppResult<()> {
    let usable = command.guild_id.is_none()
        && command.is_offered_to(IntegrationType::UserInstall)
        && command.runs_in(context)
        && user_apps::is_installed(&state.db.pool, viewer, command.application_id).await?;
    if usable {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

pub(super) async fn require_welcome(
    state: &AppState,
    access: &ChannelAccess,
    bot_user_id: UserId,
) -> AppResult<()> {
    let channel = &access.channel;
    if welcome_in(state, channel.guild_id, channel.id, bot_user_id).await? {
        Ok(())
    } else {
        Err(AppError::Refused(ProtoError::new(
            rcord_proto::interaction::APP_CHANNEL_REFUSED_CODE,
            rcord_proto::interaction::APP_CHANNEL_REFUSED,
        )))
    }
}

pub(super) async fn still_standing(
    state: &AppState,
    id: InteractionId,
    pending: &Pending,
) -> AppResult<()> {
    match standing(state, pending).await {
        Ok(()) => Ok(()),
        Err(error) if error.is_failure() => Err(error),
        Err(_) => {
            state.interactions.finish(id);
            Err(AppError::NotFound)
        }
    }
}

async fn standing(state: &AppState, pending: &Pending) -> AppResult<()> {
    if !user_apps::is_installed(&state.db.pool, pending.user_id, pending.application_id).await? {
        return Err(AppError::NotFound);
    }
    if pending.guild_id.is_none() {
        return conversation_of(state, pending.channel_id, pending.user_id)
            .await
            .map(|_| ());
    }
    let access = channel_access(state, pending.channel_id.as_u64(), pending.user_id).await?;
    access.require(Permissions::VIEW_CHANNEL)?;
    require_welcome(state, &access, pending.bot_user_id).await
}

pub(super) async fn require_installed(state: &AppState, app: Option<&AppMessage>) -> AppResult<()> {
    let carried = app.and_then(|app| Some((app.launched_by()?, app.application_id?)));
    let Some((launcher, application_id)) = carried else {
        return Err(AppError::NotFound);
    };
    if user_apps::is_installed(&state.db.pool, launcher, application_id).await? {
        Ok(())
    } else {
        Err(AppError::NotFound)
    }
}

pub(super) async fn who_hears(
    state: &AppState,
    people: Vec<UserId>,
    launcher: UserId,
    bot_user_id: UserId,
) -> AppResult<Vec<UserId>> {
    let pool = &state.db.pool;
    let mut deaf: HashSet<UserId> = ignores::deaf_among(pool, &people, launcher).await?;
    deaf.extend(ignores::deaf_among(pool, &people, bot_user_id).await?);
    for speaker in [launcher, bot_user_id] {
        deaf.extend(friends::blocking_among(pool, &people, speaker).await?);
    }
    Ok(people
        .into_iter()
        .filter(|person| !deaf.contains(person))
        .collect())
}

pub(super) fn public_identity(user: User) -> User {
    User {
        banner_url: None,
        bio: None,
        custom_status: None,
        cosmetics: None,
        ..user
    }
}

pub(super) async fn identity_of(state: &AppState, user_id: UserId) -> AppResult<User> {
    users::find_by_id(&state.db.pool, user_id)
        .await?
        .map(public_identity)
        .ok_or(AppError::NotFound)
}

pub(super) fn only_the_text(message: &Message) -> Message {
    Message {
        edited: message.edited,
        author_bot: message.author_bot,
        ..Message::plain(
            message.id,
            message.channel_id,
            message.author_id,
            message.content.clone(),
        )
    }
}

fn file_as_sent(file: &Attachment, hidden: &[String]) -> Attachment {
    Attachment {
        url: String::new(),
        thumb_url: None,
        sensitive: false,
        spoiler: spoiler_filename(&file.filename) || hidden.contains(&file.filename),
        ..file.clone()
    }
}

fn named_again(embeds: &mut [RichEmbed], files: &[Attachment]) {
    for url in embeds.iter_mut().flat_map(RichEmbed::media_urls_mut) {
        if let Some(file) = files.iter().find(|file| file.url == *url) {
            *url = format!("{ATTACHMENT_SCHEME}{}", file.filename);
        }
    }
}

pub(super) fn as_the_app_wrote_it(message: &Message) -> Message {
    let mut app = message.app.as_deref().cloned().unwrap_or_default();
    named_again(&mut app.embeds, &message.attachments);
    let hidden = cited_files(&app.layout, true);
    reworded(&mut app.layout, super::emojis::as_shortcodes);
    Message {
        flags: app.flags(),
        content: super::emojis::as_shortcodes(&message.content),
        attachments: message
            .attachments
            .iter()
            .map(|file| file_as_sent(file, &hidden))
            .collect(),
        app: Some(Box::new(AppMessage {
            ephemeral: false,
            ..app
        })),
        ..only_the_text(message)
    }
}

pub(super) struct Sent {
    content: String,
    app: AppMessage,
}

impl Sent {
    pub(super) fn of(
        pending: &Pending,
        id: InteractionId,
        data: &InteractionMessage,
        deferred: bool,
    ) -> Self {
        let written = super::layouts::as_sent(data);
        Self {
            content: super::layouts::shown(Some(&written), data.content.trim().to_string()),
            app: AppMessage {
                application_id: Some(pending.application_id),
                interaction: Some(MessageInteraction {
                    id,
                    name: pending.name.clone(),
                    user_id: pending.user_id,
                    deferred,
                    context_menu: pending.kind == PendingKind::ContextMenu,
                    personal: true,
                    control: pending.control,
                }),
                ..written
            },
        }
    }

    pub(super) fn over(self, kept: u32) -> Self {
        if !is_laid_out(kept) || self.app.flags() != 0 {
            return self;
        }
        let rows = self.app.components;
        let app = AppMessage {
            components: Vec::new(),
            layout: rows
                .into_iter()
                .map(|row| LayoutComponent::Block(Block::ActionRow(row)))
                .collect(),
            ..self.app
        };
        Self {
            content: super::layouts::shown(Some(&app), self.content),
            app,
        }
    }

    pub(super) fn receipt(self, posted: &Message) -> Message {
        Message {
            content: self.content,
            flags: self.app.flags(),
            app: Some(Box::new(self.app)),
            ..as_the_app_wrote_it(posted)
        }
    }
}

pub(super) async fn may_show(state: &AppState, pending: &Pending) -> AppResult<bool> {
    if pending.guild_id.is_none() {
        return Ok(true);
    }
    let access = channel_access(state, pending.channel_id.as_u64(), pending.user_id).await?;
    Ok(access
        .granted
        .contains(Permissions::VIEW_CHANNEL | Permissions::USE_EXTERNAL_APPS))
}

pub(super) async fn shown_access(state: &AppState, pending: &Pending) -> AppResult<ChannelAccess> {
    let access = channel_access(state, pending.channel_id.as_u64(), pending.user_id).await?;
    access.require(Permissions::VIEW_CHANNEL)?;
    access.require(Permissions::USE_EXTERNAL_APPS)?;
    Ok(access)
}

fn reason_of(error: &AppError) -> (AnswerRefusal, Option<String>) {
    match error {
        AppError::Proto(problem) if problem.code == AUTOMOD_BLOCKED_CODE => {
            (AnswerRefusal::Automod, Some(problem.message.clone()))
        }
        AppError::Refused(problem)
            if [SCREENING_REQUIRED_CODE, NEWCOMER_HOLD_CODE].contains(&problem.code) =>
        {
            (AnswerRefusal::Participation, None)
        }
        AppError::TimedOut(_) => (AnswerRefusal::TimedOut, None),
        AppError::Slowmode(_) | AppError::TooManyRequests => (AnswerRefusal::Slowmode, None),
        AppError::Forbidden => (AnswerRefusal::Permissions, None),
        _ => (AnswerRefusal::Other, None),
    }
}

pub(super) fn turned_down(
    state: &AppState,
    id: InteractionId,
    pending: &Pending,
    reason: AnswerRefusal,
    detail: Option<String>,
) -> AppError {
    let _ = state.events.send(GatewayEvent::user(
        pending.user_id,
        INTERACTION_REFUSED,
        GatewayEvent::payload(&InteractionRefused {
            interaction_id: id,
            application_id: pending.application_id,
            channel_id: pending.channel_id,
            reason,
            detail,
        }),
    ));
    not_delivered()
}

pub(super) fn withheld(
    state: &AppState,
    id: InteractionId,
    pending: &Pending,
    error: AppError,
) -> AppError {
    if error.is_failure() {
        return error;
    }
    let (reason, detail) = reason_of(&error);
    turned_down(state, id, pending, reason, detail)
}

pub(super) async fn guild_commands(
    state: &AppState,
    guild_id: GuildId,
    viewer: UserId,
    granted: Permissions,
) -> AppResult<Vec<AvailableCommand>> {
    let pool = &state.db.pool;
    let personal = user_apps::commands(pool, viewer).await?;
    if personal.is_empty() {
        return Ok(Vec::new());
    }
    let seated: HashSet<UserId> = user_apps::seated_bots(pool, guild_id)
        .await?
        .into_iter()
        .collect();
    let banned: HashSet<UserId> = user_apps::banned_bots(pool, guild_id)
        .await?
        .into_iter()
        .collect();
    Ok(personal
        .into_iter()
        .filter(|entry| !banned.contains(&entry.bot_user_id))
        .filter(|entry| {
            !offered_here(
                &entry.available.command,
                seated.contains(&entry.bot_user_id),
            )
        })
        .map(|entry| entry.available)
        .filter(|available| available.command.runs_in(InteractionContext::Guild))
        .filter(|available| available.command.usable_with(granted))
        .collect())
}

pub(super) async fn conversation_commands(
    state: &AppState,
    channel: &DmChannel,
    viewer: UserId,
) -> AppResult<Vec<AvailableCommand>> {
    match admit_conversation(state, channel, viewer).await {
        Ok(()) => {}
        Err(error) if error.is_failure() => return Err(error),
        Err(_) => return Ok(Vec::new()),
    }
    Ok(user_apps::commands(&state.db.pool, viewer)
        .await?
        .into_iter()
        .map(|entry| entry.available)
        .filter(|available| {
            available
                .command
                .runs_in(InteractionContext::PrivateChannel)
        })
        .collect())
}

pub(super) async fn in_official_conversation(
    state: &AppState,
    channel_id: ChannelId,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    let Some(official) = official_bot::designated(pool).await? else {
        return Ok(false);
    };
    Ok(dms::is_recipient(pool, channel_id, official.bot_user_id).await?)
}

pub(super) async fn application_of(
    state: &AppState,
    command: &ApplicationCommand,
) -> AppResult<ApplicationRecord> {
    applications::get(&state.db.pool, command.application_id)
        .await?
        .ok_or(AppError::NotFound)
}
