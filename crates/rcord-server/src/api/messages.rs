use super::app_media;
use super::audit::Audit;
use super::automod;
use super::automod_ai;
use super::embeds::{self, EmbedTarget, LinkRef};
use super::emojis::{canonical_content, launched_content};
use super::layouts::{self, Asked};
use super::mentions::{self, Naming};
use super::moderation::require_participation;
use super::polls::validated_poll;
use super::roles::{channel_access, ChannelAccess};
use super::uploads::present_grouped;
use crate::auth::{AuthUser, Caller};
use crate::automod_ai::Written;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::signed_url::UrlScope;
use axum::extract::{Path, Query, Request, State};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_common::time::{unix_now_ms, unix_now_secs};
use rcord_db::repos::attachments::FileRevision;
use rcord_db::repos::channels::SlowmodeClaim;
use rcord_db::repos::messages::{NewMessage, Rewritten};
use rcord_db::repos::{
    applications, attachments, automod as automod_alerts, channels, chat, forums,
    mentions as mention_rows, message_apps, messages, polls, reactions, threads,
};
use rcord_proto::activity::is_activity_card;
use rcord_proto::application::Intents;
use rcord_proto::forum::FORUM_DIRECT_MESSAGE;
use rcord_proto::gateway::{
    MessageCreate, MessageDelete, MessageUpdate, TypingStartEvent, MESSAGE_CREATE, MESSAGE_DELETE,
    MESSAGE_UPDATE, TYPING_START,
};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, ThreadId, UserId};
use rcord_proto::interaction::{
    AppMessage, MessageFile, APP_ONLY, APP_ONLY_CODE, FILES_LIMIT, FILES_LIMIT_CODE,
};
use rcord_proto::layout::{
    hides_a_part, is_laid_out, screened_parts, written_parts, LAYOUT_CONTENT,
};
use rcord_proto::moderation::AuditActionType;
use rcord_proto::poll::Poll;
use rcord_proto::rest::{
    ephemeral_expiry, is_ephemeral_ttl, strip_silent_prefix, AroundMessagesQuery, Channel,
    CreateMessageRequest, EditMessageRequest, HistoryWindow, MarkSensitiveRequest, Message,
    MAX_ATTACHMENTS_PER_MESSAGE,
};
use rcord_proto::{Permissions, ProtoError};
use std::collections::HashMap;
use std::time::Duration;

pub(super) const CONTENT_MAX_CHARS: usize = 4000;
pub(super) const SEND_LIMIT: u32 = 20;
pub(super) const SEND_WINDOW: Duration = Duration::from_secs(10);
pub(super) const TYPING_LIMIT: u32 = 10;
pub(super) const TYPING_WINDOW: Duration = Duration::from_secs(10);
pub(super) const FOREIGN_ATTACHMENT: &str =
    "attachment_ids must name uploads of yours that are not attached to a message yet";
pub(super) const EMPTY_EDIT: &str = "content or suppress_embeds is required";
const EPHEMERAL_TTL: &str = "ttl_secs must be 300, 3600 or 86400";
const THREAD_EPHEMERAL: &str = "disappearing messages are not available in threads";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Delivery {
    pub content: String,
    pub silent: bool,
    pub expires_at: Option<i64>,
}

pub(super) fn delivery(
    raw: &str,
    silent: bool,
    ttl_secs: Option<u64>,
    now_secs: i64,
) -> AppResult<Delivery> {
    if ttl_secs.is_some_and(|ttl| !is_ephemeral_ttl(ttl)) {
        return Err(AppError::BadRequest(EPHEMERAL_TTL.into()));
    }
    let (content, prefixed) = match strip_silent_prefix(raw) {
        Some(rest) => (rest, true),
        None => (raw, false),
    };
    Ok(Delivery {
        content: content.to_string(),
        silent: silent || prefixed,
        expires_at: ephemeral_expiry(now_secs, ttl_secs),
    })
}

pub fn now_secs() -> i64 {
    i64::try_from(unix_now_secs()).unwrap_or(i64::MAX)
}

pub(super) fn validated_content(raw: &str, attachments: usize) -> AppResult<String> {
    let content = raw.trim();
    let minimum = usize::from(attachments == 0);
    if (minimum..=CONTENT_MAX_CHARS).contains(&content.chars().count()) {
        Ok(content.to_string())
    } else {
        Err(AppError::BadRequest(format!(
            "content must contain between 1 and {CONTENT_MAX_CHARS} characters, or come with an attachment"
        )))
    }
}

fn slowmode_exempt(granted: Permissions) -> bool {
    granted.contains(Permissions::ADMINISTRATOR)
        || granted.intersects(Permissions::MANAGE_CHANNELS | Permissions::MANAGE_MESSAGES)
}

fn slowmode_retry_secs(remaining_ms: i64) -> u64 {
    u64::try_from(remaining_ms.max(1))
        .unwrap_or(1)
        .div_ceil(1000)
}

async fn claim_slowmode(
    state: &AppState,
    channel: &Channel,
    granted: Permissions,
    user_id: UserId,
) -> AppResult<Option<Option<i64>>> {
    if channel.slowmode_secs == 0 || slowmode_exempt(granted) {
        return Ok(None);
    }
    let now_ms = i64::try_from(unix_now_ms()).unwrap_or(i64::MAX);
    let interval_ms = i64::from(channel.slowmode_secs) * 1000;
    let claim =
        channels::claim_slowmode(&state.db.pool, channel.id, user_id, now_ms, interval_ms).await?;
    match claim {
        SlowmodeClaim::Granted { previous } => Ok(Some(previous)),
        SlowmodeClaim::Wait { remaining_ms } => {
            Err(AppError::Slowmode(slowmode_retry_secs(remaining_ms)))
        }
    }
}

pub(super) fn validated_attachments(requested: &[AttachmentId]) -> AppResult<Vec<AttachmentId>> {
    let mut distinct: Vec<AttachmentId> =
        Vec::with_capacity(requested.len().min(MAX_ATTACHMENTS_PER_MESSAGE));
    for id in requested {
        if distinct.contains(id) {
            continue;
        }
        if distinct.len() == MAX_ATTACHMENTS_PER_MESSAGE {
            return Err(AppError::BadRequest(format!(
                "a message cannot hold more than {MAX_ATTACHMENTS_PER_MESSAGE} attachments"
            )));
        }
        distinct.push(*id);
    }
    Ok(distinct)
}

pub(super) fn history_window(query: &AroundMessagesQuery) -> AppResult<HistoryWindow> {
    query.window().ok_or_else(|| {
        AppError::BadRequest("only one of around, before and after can be given".into())
    })
}

pub(super) async fn channel_message(
    state: &AppState,
    channel: &Channel,
    message_id: u64,
) -> AppResult<Message> {
    messages::get(&state.db.pool, MessageId::from_u64(message_id))
        .await?
        .filter(|message| message.channel_id == channel.id)
        .ok_or(AppError::NotFound)
}

pub(super) async fn hydrate(
    state: &AppState,
    listed: &mut [Message],
    viewer: UserId,
) -> AppResult<()> {
    hydrate_links(state, listed, viewer).await.map(|_| ())
}

pub(super) async fn hydrate_shared(
    state: &AppState,
    listed: &mut [Message],
    viewer: UserId,
) -> AppResult<()> {
    hydrate_links(state, listed, viewer).await?;
    reactions::attach_shared(&state.db.pool, listed, viewer).await?;
    Ok(())
}

async fn hydrate_links(
    state: &AppState,
    listed: &mut [Message],
    viewer: UserId,
) -> AppResult<Vec<LinkRef>> {
    let pool = &state.db.pool;
    reactions::attach(pool, listed, viewer).await?;
    mention_rows::attach(pool, listed).await?;
    polls::attach(pool, listed, viewer).await?;
    threads::attach(pool, listed).await?;
    automod_alerts::attach(pool, listed).await?;
    message_apps::attach(pool, listed).await?;
    chat::attach(pool, listed).await?;
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let channel_ids: Vec<ChannelId> = listed.iter().map(|message| message.channel_id).collect();
    let guilds = channels::guilds_of(pool, &channel_ids).await?;
    let scopes: HashMap<MessageId, UrlScope> = listed
        .iter()
        .filter_map(|message| {
            guilds
                .get(&message.channel_id)
                .map(|guild_id| (message.id, UrlScope::Guild(*guild_id)))
        })
        .collect();
    let mut files = present_grouped(state, attachments::for_messages(pool, &ids).await?, |id| {
        scopes.get(&id).copied().unwrap_or(UrlScope::Private)
    });
    for message in listed.iter_mut() {
        message.attachments = files.remove(&message.id).unwrap_or_default();
        app_media::link_attachments(message);
    }
    embeds::attach(state, listed).await
}

fn announce<T: serde::Serialize>(state: &AppState, channel: &Channel, event: &str, payload: &T) {
    let _ = state.events.send(GatewayEvent::channel(
        channel.guild_id,
        channel.id,
        event,
        GatewayEvent::payload(payload),
    ));
}

pub(super) async fn announce_embeds(
    state: &AppState,
    guild_id: GuildId,
    channel_id: ChannelId,
    message_id: MessageId,
) -> AppResult<()> {
    let found = messages::get(&state.db.pool, message_id)
        .await?
        .filter(|message| message.channel_id == channel_id);
    let Some(message) = found else {
        return Ok(());
    };
    let viewer = message.author_id;
    let mut listed = vec![message];
    hydrate(state, &mut listed, viewer).await?;
    let updated = listed.remove(0);
    if updated.embeds.is_empty() {
        return Ok(());
    }
    let _ = state.events.send(GatewayEvent::channel(
        guild_id,
        channel_id,
        MESSAGE_UPDATE,
        GatewayEvent::payload(&MessageUpdate::new(guild_id, &updated)),
    ));
    Ok(())
}

pub async fn list(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
    Query(query): Query<AroundMessagesQuery>,
) -> AppResult<Json<Vec<Message>>> {
    let ChannelAccess { channel, .. } = channel_access(&state, channel_id, user.id).await?;
    let window = history_window(&query)?;
    if let HistoryWindow::Around(anchor) = window {
        let anchored = channel_message(&state, &channel, anchor.as_u64()).await?;
        if anchored.thread_id.is_some() {
            return Err(AppError::NotFound);
        }
    }
    let mut listed =
        messages::history(&state.db.pool, channel.id, window, query.bounded_limit()).await?;
    hydrate(&state, &mut listed, user.id).await?;
    redact_for_bot(&state, &user, &mut listed).await?;
    Ok(Json(listed))
}

pub(super) async fn redact_for_bot(
    state: &AppState,
    caller: &Caller,
    listed: &mut [Message],
) -> AppResult<()> {
    let Some(application_id) = caller.application_id else {
        return Ok(());
    };
    let reads_content = applications::get(&state.db.pool, application_id)
        .await?
        .is_some_and(|record| record.intents.contains(Intents::MESSAGE_CONTENT));
    if reads_content {
        return Ok(());
    }
    for message in listed.iter_mut() {
        let addressed = message.author_id == caller.id
            || message
                .mentions
                .iter()
                .any(|mentioned| mentioned.id == caller.id);
        if addressed {
            continue;
        }
        message.content.clear();
        message.attachments.clear();
        message.embeds.clear();
        if let Some(app) = message.app.as_mut() {
            app.embeds.clear();
            app.layout.clear();
        }
        if let Some(alert) = message.automod.as_mut() {
            alert.matched = None;
            alert.reason = None;
        }
    }
    Ok(())
}

pub async fn show(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<Message>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    let found = channel_message(&state, &access.channel, message_id).await?;
    let mut shown = vec![found];
    hydrate(&state, &mut shown, user.id).await?;
    redact_for_bot(&state, &user, &mut shown).await?;
    Ok(Json(shown.remove(0)))
}

async fn show_on_the_web(state: &AppState, message_id: MessageId) {
    if let Err(error) = rcord_db::repos::public_web::mark(&state.db.pool, message_id).await {
        tracing::warn!(%error, "a message could not be shown on its public page");
    }
}

pub async fn create(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
    request: Request,
) -> AppResult<Response> {
    state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
    let access = channel_access(&state, channel_id, user.id).await?;
    if access.channel.kind.holds_posts() {
        return Err(AppError::BadRequest(FORUM_DIRECT_MESSAGE.into()));
    }
    let incoming = match super::bot_files::read::<CreateMessageRequest>(
        &state,
        user.is_bot().then_some(user.id),
        request,
    )
    .await?
    {
        Ok(incoming) => incoming,
        Err(refusal) => return Ok(refusal),
    };
    let mut body = incoming.body;
    let public = body.public_web && access.channel.public_web && !user.is_bot();
    let committed =
        super::bot_files::commit(&state, user.id, incoming.files, &body.attachments).await?;
    if !committed.kept.is_empty() {
        super::bot_files::forget(&state, user.id, &committed.files).await;
        return Err(AppError::BadRequest(
            "a new message can only reference its own files[n] parts".into(),
        ));
    }
    body.attachment_ids
        .extend(committed.files.iter().map(|file| file.id));
    body.files = committed.files.clone();
    match post(&state, user.id, access, body, None).await {
        Ok(message) => {
            if public {
                show_on_the_web(&state, message.id).await;
            }
            Ok(Json(message).into_response())
        }
        Err(error) => {
            super::bot_files::forget(&state, user.id, &committed.files).await;
            Err(error)
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct FileEdit {
    pub keep: Option<Vec<AttachmentId>>,
    pub add: Vec<AttachmentId>,
}

impl FileEdit {
    fn touches(&self) -> bool {
        self.keep.is_some() || !self.add.is_empty()
    }
}

pub(super) fn files_refused() -> AppError {
    AppError::Proto(ProtoError::new(FILES_LIMIT_CODE, FILES_LIMIT))
}

pub(super) fn is_video(content_type: Option<&str>) -> bool {
    content_type.is_some_and(|kind| kind.starts_with("video/"))
}

pub(super) async fn kept_files(
    state: &AppState,
    message_id: MessageId,
    keep: Option<&[AttachmentId]>,
) -> AppResult<Vec<MessageFile>> {
    let held = attachments::for_messages(&state.db.pool, &[message_id])
        .await?
        .remove(&message_id)
        .unwrap_or_default();
    named_files(held, keep)
}

pub(super) fn named_files(
    held: Vec<attachments::StoredAttachment>,
    keep: Option<&[AttachmentId]>,
) -> AppResult<Vec<MessageFile>> {
    if let Some(keep) = keep {
        if keep
            .iter()
            .any(|id| !held.iter().any(|file| file.id == *id))
        {
            return Err(AppError::BadRequest(
                "attachments[].id must name a file of this message".into(),
            ));
        }
    }
    Ok(held
        .into_iter()
        .filter(|file| keep.is_none_or(|keep| keep.contains(&file.id)))
        .map(|file| MessageFile {
            id: file.id,
            image: file.width.is_some() && !file.encrypted,
            video: !file.encrypted && is_video(file.content_type.as_deref()),
            filename: file.filename,
        })
        .collect())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReplyRule {
    Live,
    KeepRemoved,
}

pub(super) async fn post(
    state: &AppState,
    user_id: UserId,
    access: ChannelAccess,
    body: CreateMessageRequest,
    thread_id: Option<ThreadId>,
) -> AppResult<Message> {
    post_with(
        state,
        user_id,
        access,
        body,
        thread_id,
        None,
        ReplyRule::Live,
    )
    .await
}

pub(super) async fn post_with(
    state: &AppState,
    user_id: UserId,
    access: ChannelAccess,
    body: CreateMessageRequest,
    thread_id: Option<ThreadId>,
    title: Option<&str>,
    rule: ReplyRule,
) -> AppResult<Message> {
    let (message, later) = compose(state, user_id, access, body, thread_id, title, rule).await?;
    if let Some(later) = later {
        later.start(state, &message, None);
    }
    Ok(message)
}

async fn found_mentions(
    state: &AppState,
    access: &ChannelAccess,
    content: &str,
    pinged: Option<UserId>,
    naming: Naming,
) -> AppResult<mentions::Mentions> {
    let mut found =
        mentions::in_channel(state, &access.channel, access.granted, content, naming).await?;
    if let Some(author) = pinged {
        mentions::add_replied(state, access.channel.guild_id, &mut found, author).await?;
    }
    Ok(found)
}

async fn allowed_again(
    state: &AppState,
    channel_id: ChannelId,
    user_id: UserId,
    thread_id: Option<ThreadId>,
    attaches: bool,
) -> AppResult<ChannelAccess> {
    let access = match thread_id {
        Some(thread_id) => {
            super::threads::writable(state, thread_id.as_u64(), user_id)
                .await?
                .access
        }
        None => channel_access(state, channel_id.as_u64(), user_id).await?,
    };
    access.require(Permissions::SEND_MESSAGES)?;
    if attaches {
        access.require(Permissions::ATTACH_FILES)?;
    }
    require_participation(state, access.channel.guild_id, user_id).await?;
    Ok(access)
}

pub(super) async fn compose(
    state: &AppState,
    user_id: UserId,
    access: ChannelAccess,
    body: CreateMessageRequest,
    thread_id: Option<ThreadId>,
    title: Option<&str>,
    rule: ReplyRule,
) -> AppResult<(Message, Option<automod_ai::Later>)> {
    access.require(Permissions::SEND_MESSAGES)?;
    let launcher = body
        .interaction
        .as_ref()
        .filter(|interaction| interaction.personal)
        .map(|interaction| interaction.user_id);
    let speaker = launcher.unwrap_or(user_id);
    require_participation(state, access.channel.guild_id, speaker).await?;
    let mut app = app_parts(state, user_id, &body, 0).await?;
    let attachment_ids = validated_attachments(&body.attachment_ids)?;
    if !attachment_ids.is_empty() {
        access.require(Permissions::ATTACH_FILES)?;
    }
    let poll = body.poll.as_ref().map(validated_poll).transpose()?;
    let stickers = super::stickers::usable(state, speaker, &body.sticker_ids).await?;
    if thread_id.is_some() && body.ttl_secs.is_some() {
        return Err(AppError::BadRequest(THREAD_EPHEMERAL.into()));
    }
    let sending = delivery(&body.content, body.silent, body.ttl_secs, now_secs())?;
    let raw = layouts::raw(app.as_ref(), &sending.content);
    let spelled = match launcher {
        Some(launcher) => launched_content(state, launcher, &raw).await?,
        None => canonical_content(state, user_id, &raw).await?,
    };
    let content = layouts::bounded(
        app.as_ref(),
        &spelled,
        attachment_ids.len()
            + usize::from(poll.is_some())
            + usize::from(carries_parts(app.as_ref()))
            + stickers.len()
            + usize::from(body.forwarded.is_some()),
    )?;
    layouts::respell(app.as_mut(), &content);
    let mut access = access;
    let channel_id = access.channel.id;
    let mut replied = None;
    if let Some(reply_to) = body.reply_to {
        let target = messages::get(&state.db.pool, reply_to)
            .await?
            .filter(|target| target.channel_id == channel_id && target.thread_id == thread_id);
        match target {
            Some(target) => replied = Some(target.author_id),
            None if rule == ReplyRule::KeepRemoved
                && messages::removed_in(&state.db.pool, reply_to, channel_id, thread_id)
                    .await? => {}
            None => {
                return Err(AppError::BadRequest(
                    "reply_to must reference a message of the same channel".into(),
                ))
            }
        }
    }
    let pinged = replied.filter(|author| body.mention_replied_user && *author != speaker);
    let naming = layouts::naming(app.as_ref(), launcher);
    let mut found = found_mentions(state, &access, &content, pinged, naming).await?;
    let titled = title.map(|title| format!("{title}\n{content}"));
    let headed = |text: String| match title.filter(|_| layouts::is_laid(app.as_ref())) {
        Some(title) => format!("{title}\n{text}"),
        None => text,
    };
    let card = title.is_none()
        && poll.is_none()
        && !layouts::is_laid(app.as_ref())
        && is_activity_card(&content);
    let launched = launcher.map(|_| screened_text(&found.content, app.as_ref()));
    let files = attachments::labels(&state.db.pool, user_id, &attachment_ids).await?;
    let screened = automod::screen(
        state,
        automod::Screening {
            channel: &access.channel,
            author: speaker,
            granted: access.granted,
            content: &polled_text(
                forwarded_text(
                    &headed(screened_text(
                        titled.as_deref().unwrap_or(&content),
                        app.as_ref(),
                    )),
                    body.forwarded.as_ref(),
                ),
                poll.as_ref(),
            ),
            mentions: found.counted(naming),
            posted: true,
            spoiler: body
                .forwarded
                .as_ref()
                .is_some_and(|snapshot| snapshot.spoiler),
            written: ((app.is_none() || launcher.is_some()) && !card).then_some(Written {
                title,
                text: launched.as_deref().unwrap_or(&found.content),
                poll: poll.as_ref(),
            }),
            files: &files,
        },
    )
    .await?;
    if screened.waited {
        let attaches = !attachment_ids.is_empty();
        access = allowed_again(state, channel_id, speaker, thread_id, attaches).await?;
        if launcher.is_some() {
            access.require(Permissions::USE_EXTERNAL_APPS)?;
            super::personal_apps::require_installed(state, app.as_ref()).await?;
        }
        found = found_mentions(state, &access, &content, pinged, naming).await?;
    }
    let ChannelAccess {
        channel, granted, ..
    } = access;
    let notified = match thread_id {
        Some(_) => Vec::new(),
        None => mentions::notified(state, &channel, speaker, &found).await?,
    };
    let notified = match launcher {
        Some(launcher) => {
            super::personal_apps::who_hears(state, notified, launcher, user_id).await?
        }
        None => notified,
    };
    let author_bot = app.is_some() || applications::is_bot(&state.db.pool, user_id).await?;
    let mut msg = Message {
        spoiler: channel.default_spoiler,
        reply_to: body.reply_to,
        mention_everyone: found.mention_everyone(),
        mentions: found.users,
        mention_roles: found.role_ids,
        poll,
        thread_id,
        silent: sending.silent,
        expires_at: sending.expires_at,
        author_bot,
        ..Message::plain(
            state.next_id().await,
            channel.id,
            user_id,
            layouts::shown(app.as_ref(), found.content),
        )
    };
    msg.dress(app.clone());
    let draft = NewMessage {
        message: &msg,
        attachment_ids: &attachment_ids,
        notified: &notified,
    };
    let claimed = claim_slowmode(state, &channel, granted, speaker).await?;
    let created = messages::create(&state.db.pool, &draft).await;
    if !matches!(created, Ok(true)) {
        if let Some(previous) = claimed {
            channels::restore_slowmode(&state.db.pool, channel.id, speaker, previous).await?;
        }
    }
    if !created? {
        return Err(AppError::BadRequest(FOREIGN_ATTACHMENT.into()));
    }
    if !author_bot {
        state
            .insights
            .message(channel.guild_id, channel.id, user_id, now_secs());
    }
    if let Some(app) = &app {
        message_apps::insert(&state.db.pool, msg.id, app).await?;
    }
    if !stickers.is_empty() {
        let ids: Vec<_> = stickers.iter().map(|sticker| sticker.id).collect();
        chat::link_stickers(&state.db.pool, msg.id, &ids).await?;
        msg.stickers = stickers.iter().map(|sticker| sticker.item()).collect();
    }
    if let Some(forwarded) = &body.forwarded {
        chat::insert_forward(&state.db.pool, msg.id, forwarded).await?;
        msg.forwarded = Some(Box::new(forwarded.clone()));
    }
    let stored = attachments::for_messages(&state.db.pool, &[msg.id]).await?;
    msg.attachments = present_grouped(state, stored, |_| UrlScope::Guild(channel.guild_id))
        .remove(&msg.id)
        .unwrap_or_default();
    app_media::link_attachments(&mut msg);
    let missing = embeds::attach(state, std::slice::from_mut(&mut msg)).await?;
    announce(
        state,
        &channel,
        MESSAGE_CREATE,
        &MessageCreate::new(channel.guild_id, &msg),
    );
    embeds::schedule(
        state,
        EmbedTarget::Channel {
            guild_id: channel.guild_id,
            channel_id: channel.id,
            message_id: msg.id,
        },
        speaker,
        missing,
    );
    if thread_id.is_none() {
        super::automation_engine::message_posted(state, &channel, &msg);
    }
    if launcher.is_none() {
        super::guide::progressed(state, channel.guild_id, user_id);
    }
    let deferred = msg
        .app
        .as_ref()
        .and_then(|app| app.interaction.as_ref())
        .is_some_and(|interaction| interaction.deferred);
    if !deferred {
        crate::push::notify(
            state,
            crate::push::Delivery {
                author_id: user_id,
                launched_by: launcher,
                message_id: msg.id,
                content: crate::push::masked(&msg.content, msg.spoiler),
                silent: msg.silent,
                origin: crate::push::Origin::Channel {
                    guild_id: channel.guild_id,
                    channel_id: channel.id,
                    channel_name: channel.name.clone(),
                    mentions: msg.mentions.iter().map(|user| user.id).collect(),
                    roles: msg.mention_roles.clone(),
                    everyone: msg.mention_everyone,
                },
            },
        );
    }
    Ok((msg, screened.later))
}

pub(super) fn carries_parts(app: Option<&AppMessage>) -> bool {
    app.is_some_and(|app| {
        !app.embeds.is_empty()
            || !app.components.is_empty()
            || !app.layout.is_empty()
            || app
                .interaction
                .as_ref()
                .is_some_and(|interaction| interaction.deferred)
    })
}

fn screened_text(content: &str, app: Option<&AppMessage>) -> String {
    if let Some(app) = app.filter(|app| app.flags() != 0) {
        return screened_parts(&app.layout);
    }
    let launched = app.is_some_and(|app| app.launched_by().is_some());
    written_text(content, app, launched)
}

pub(super) fn reported_text(content: &str, app: &AppMessage) -> (String, bool) {
    if app.flags() != 0 {
        let text = written_parts(&app.layout).trim_start().to_string();
        return (text, hides_a_part(&app.layout));
    }
    (written_text(content, Some(app), true), false)
}

fn written_text(content: &str, app: Option<&AppMessage>, controls: bool) -> String {
    let mut text = content.to_string();
    for embed in app.map(|app| app.embeds.as_slice()).unwrap_or_default() {
        for part in embed.texts() {
            text.push('\n');
            text.push_str(part);
        }
    }
    if let Some(app) = app.filter(|_| controls) {
        let links = app.embeds.iter().flat_map(|embed| {
            let author = embed.author.as_ref();
            [
                embed.url.as_deref(),
                author.and_then(|author| author.url.as_deref()),
            ]
        });
        let parts = rcord_proto::interaction::component_texts(&app.components);
        for part in links.flatten().chain(parts) {
            text.push('\n');
            text.push_str(part);
        }
    }
    text
}

fn forwarded_text(text: &str, forwarded: Option<&rcord_proto::chat::ForwardedMessage>) -> String {
    match forwarded {
        Some(snapshot) => format!("{text}\n{}\n{}", snapshot.author_name, snapshot.content),
        None => text.to_string(),
    }
}

fn polled_text(mut text: String, poll: Option<&Poll>) -> String {
    let asked = poll.map(|poll| poll.question.as_str());
    let offered = poll.map(|poll| poll.answers.as_slice()).unwrap_or_default();
    for part in asked
        .into_iter()
        .chain(offered.iter().map(|answer| answer.text.as_str()))
    {
        text.push('\n');
        text.push_str(part);
    }
    text
}

fn app_only() -> AppError {
    AppError::Proto(ProtoError::new(APP_ONLY_CODE, APP_ONLY))
}

pub(super) async fn app_parts(
    state: &AppState,
    author: UserId,
    body: &CreateMessageRequest,
    kept: u32,
) -> AppResult<Option<AppMessage>> {
    if !body.carries_app_parts() && body.interaction.is_none() {
        return Ok(None);
    }
    let application = applications::by_bot_user(&state.db.pool, author)
        .await?
        .ok_or_else(app_only)?;
    let asked = Asked {
        content: &body.content,
        embeds: &body.embeds,
        components: &body.components,
        flags: body.flags,
        files: &body.files,
    }
    .over(kept)?;
    if is_laid_out(asked.flags) && (body.poll.is_some() || !body.sticker_ids.is_empty()) {
        return Err(layouts::invalid(LAYOUT_CONTENT));
    }
    Ok(Some(AppMessage {
        application_id: Some(application.id),
        interaction: body.interaction.clone(),
        ..layouts::parts(state, asked).await?
    }))
}

pub(crate) async fn post_as_feed(
    state: &AppState,
    channel: &Channel,
    author: UserId,
    app: AppMessage,
) -> AppResult<Message> {
    post_as_webhook(state, channel, author, "", app).await
}

pub(super) async fn post_as_webhook(
    state: &AppState,
    channel: &Channel,
    author: UserId,
    raw: &str,
    app: AppMessage,
) -> AppResult<Message> {
    let content = layouts::bounded(
        Some(&app),
        &layouts::raw(Some(&app), raw),
        usize::from(carries_parts(Some(&app))),
    )?;
    let naming = layouts::naming(Some(&app), None);
    let found =
        mentions::in_channel(state, channel, Permissions::empty(), &content, naming).await?;
    automod::screen(
        state,
        automod::Screening {
            channel,
            author,
            granted: Permissions::empty(),
            content: &screened_text(&content, Some(&app)),
            mentions: match naming {
                Naming::Names => found.users.len() + found.role_ids.len(),
                Naming::Identifiers => found.counted(naming),
            },
            posted: false,
            spoiler: false,
            written: None,
            files: &[],
        },
    )
    .await?;
    let notified = mentions::notified(state, channel, author, &found).await?;
    let mut msg = Message {
        mention_everyone: found.mention_everyone(),
        mentions: found.users,
        mention_roles: found.role_ids,
        author_bot: true,
        spoiler: channel.default_spoiler,
        ..Message::plain(
            state.next_id().await,
            channel.id,
            author,
            layouts::shown(Some(&app), found.content),
        )
    };
    msg.dress(Some(app.clone()));
    let draft = NewMessage {
        message: &msg,
        attachment_ids: &[],
        notified: &notified,
    };
    if !messages::create(&state.db.pool, &draft).await? {
        return Err(AppError::BadRequest(FOREIGN_ATTACHMENT.into()));
    }
    message_apps::insert(&state.db.pool, msg.id, &app).await?;
    let missing = embeds::attach(state, std::slice::from_mut(&mut msg)).await?;
    announce(
        state,
        channel,
        MESSAGE_CREATE,
        &MessageCreate::new(channel.guild_id, &msg),
    );
    embeds::schedule(
        state,
        EmbedTarget::Channel {
            guild_id: channel.guild_id,
            channel_id: channel.id,
            message_id: msg.id,
        },
        author,
        missing,
    );
    Ok(msg)
}

pub(super) async fn revise_from_app(
    state: &AppState,
    access: &ChannelAccess,
    current: Message,
    raw: &str,
    mut app: AppMessage,
    edited: bool,
    files: FileEdit,
) -> AppResult<Message> {
    let channel = &access.channel;
    access.require(Permissions::SEND_MESSAGES)?;
    if !files.add.is_empty() {
        access.require(Permissions::ATTACH_FILES)?;
    }
    let launcher = app.launched_by();
    let speaker = launcher.unwrap_or(current.author_id);
    require_participation(state, channel.guild_id, speaker).await?;
    let raw = layouts::raw(Some(&app), raw);
    let raw = match launcher {
        Some(launcher) => launched_content(state, launcher, &raw).await?,
        None if layouts::is_laid(Some(&app)) => {
            canonical_content(state, current.author_id, &raw).await?
        }
        None => raw.to_string(),
    };
    let content = layouts::bounded(
        Some(&app),
        &raw,
        usize::from(carries_parts(Some(&app))) + files.add.len(),
    )?;
    layouts::respell(Some(&mut app), &content);
    let naming = layouts::naming(Some(&app), launcher);
    let mut found = mentions::in_channel(state, channel, access.granted, &content, naming).await?;
    let launched = launcher.map(|_| screened_text(&found.content, Some(&app)));
    let labels = attachments::labels(&state.db.pool, current.author_id, &files.add).await?;
    let screened = automod::screen(
        state,
        automod::Screening {
            channel,
            author: speaker,
            granted: access.granted,
            content: &screened_text(&content, Some(&app)),
            mentions: found.counted(naming),
            posted: false,
            spoiler: current.spoiler,
            written: launched.as_deref().map(|text| Written {
                text,
                ..Written::default()
            }),
            files: &labels,
        },
    )
    .await?;
    if screened.waited {
        let attaches = !files.add.is_empty();
        let again = allowed_again(state, channel.id, speaker, None, attaches).await?;
        if launcher.is_some() {
            again.require(Permissions::USE_EXTERNAL_APPS)?;
            super::personal_apps::require_installed(state, Some(&app)).await?;
        }
        found = mentions::in_channel(state, channel, again.granted, &content, naming).await?;
    }
    let files_changed = files.touches() || layouts::is_laid(Some(&app));
    let next = Message {
        edited,
        mention_everyone: found.mention_everyone(),
        mentions: found.users,
        mention_roles: found.role_ids,
        content: layouts::shown(Some(&app), found.content),
        ..current
    };
    let revision = FileRevision {
        kept: files.keep.as_deref(),
        added: &files.add,
        max: MAX_ATTACHMENTS_PER_MESSAGE,
    };
    let removed = match messages::rewrite_from_app(&state.db.pool, &next, &app, revision).await? {
        Rewritten::Done(removed) => removed,
        Rewritten::Gone => return Err(AppError::NotFound),
        Rewritten::Locked => return Err(layouts::locked()),
        Rewritten::ForeignFiles => return Err(files_refused()),
        Rewritten::MissingFiles => return Err(layouts::missing_file()),
    };
    local_fs::remove_all(&state.config.attachment_dir, &removed).await;
    let viewer = next.author_id;
    let mut edited = vec![next];
    hydrate(state, &mut edited, viewer).await?;
    let updated = edited.remove(0);
    let mut update = MessageUpdate::new(channel.guild_id, &updated);
    if files_changed {
        update = update.with_attachments(updated.attachments.clone());
    }
    announce(state, channel, MESSAGE_UPDATE, &update);
    crate::summaries::announce_stale(state, channel.id, &[updated.id]).await;
    if let Some(later) = screened.later {
        later.start(state, &updated, None);
    }
    Ok(updated)
}

async fn pinged_reply(state: &AppState, message: &Message) -> AppResult<Option<UserId>> {
    let Some(reply_to) = message.reply_to else {
        return Ok(None);
    };
    let Some(target) = messages::get(&state.db.pool, reply_to).await? else {
        return Ok(None);
    };
    let pinged = target.author_id != message.author_id
        && chat::mentions_user(&state.db.pool, message.id, target.author_id).await?;
    Ok(pinged.then_some(target.author_id))
}

pub async fn edit(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id)): Path<(u64, u64)>,
    request: Request,
) -> AppResult<Response> {
    let incoming = match super::bot_files::read::<EditMessageRequest>(
        &state,
        user.is_bot().then_some(user.id),
        request,
    )
    .await?
    {
        Ok(incoming) => incoming,
        Err(refusal) => return Ok(refusal),
    };
    let mut body = incoming.body;
    let refs = body.attachments.clone().unwrap_or_default();
    let committed = super::bot_files::commit(&state, user.id, incoming.files, &refs).await?;
    body.files = committed.files.clone();
    let keep = body.attachments.is_some().then(|| committed.kept.clone());
    match revise(&state, &user, channel_id, message_id, body, keep).await {
        Ok(message) => Ok(Json(message).into_response()),
        Err(error) => {
            super::bot_files::forget(&state, user.id, &committed.files).await;
            Err(error)
        }
    }
}

async fn message_carries(state: &AppState, msg: &Message, viewer: UserId) -> AppResult<bool> {
    let polled = polls::get(&state.db.pool, msg.id, viewer).await?.is_some();
    let mut shown = [msg.clone()];
    chat::attach(&state.db.pool, &mut shown).await?;
    Ok(polled || !shown[0].stickers.is_empty())
}

async fn revise(
    state: &AppState,
    user: &Caller,
    channel_id: u64,
    message_id: u64,
    body: EditMessageRequest,
    keep: Option<Vec<AttachmentId>>,
) -> AppResult<Message> {
    let state = state.clone();
    if body.is_empty() {
        return Err(AppError::BadRequest(EMPTY_EDIT.into()));
    }
    let access = channel_access(&state, channel_id, user.id).await?;
    let msg = channel_message(&state, &access.channel, message_id).await?;
    let alert = automod_alerts::is_alert(&state.db.pool, msg.id).await?;
    let own = msg.author_id == user.id && !alert;
    if body.touches_app_parts() {
        if !user.is_bot() {
            return Err(app_only());
        }
        if !own {
            return Err(AppError::Forbidden);
        }
        state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
        let kept = message_apps::get(&state.db.pool, msg.id)
            .await?
            .unwrap_or_default();
        if kept.launched_by().is_some() {
            return Err(AppError::Forbidden);
        }
        let mut files = kept_files(&state, msg.id, keep.as_deref()).await?;
        files.extend(body.files.iter().cloned());
        let asks_layout = body.asks_layout() || kept.flags() != 0;
        if asks_layout {
            let carried = message_carries(&state, &msg, user.id).await?;
            if carried {
                return Err(layouts::invalid(LAYOUT_CONTENT));
            }
        }
        let request = CreateMessageRequest {
            content: body
                .content
                .clone()
                .filter(|_| asks_layout)
                .unwrap_or_default(),
            embeds: match &body.embeds {
                Some(embeds) => embeds.clone(),
                None if asks_layout => Vec::new(),
                None => kept.embeds.clone(),
            },
            components: match &body.components {
                Some(components) => components.clone(),
                None if kept.layout.is_empty() => kept.components.clone().into(),
                None => kept.layout.clone().into(),
            },
            flags: body.flags.unwrap_or_default(),
            files,
            ..CreateMessageRequest::default()
        };
        let parts = app_parts(&state, user.id, &request, kept.flags())
            .await?
            .unwrap_or_default();
        let content = body.content.clone().unwrap_or_else(|| msg.content.clone());
        let app = AppMessage {
            embeds: parts.embeds,
            components: parts.components,
            layout: parts.layout,
            application_id: kept.application_id.or(parts.application_id),
            ..kept
        };
        let files = FileEdit {
            keep,
            add: body.files.iter().map(|file| file.id).collect(),
        };
        return revise_from_app(&state, &access, msg, &content, app, true, files).await;
    }
    if body.content.is_some() && (!own || launched_by(&state, msg.id).await?.is_some()) {
        return Err(AppError::Forbidden);
    }
    if !own {
        access.require(Permissions::MANAGE_MESSAGES)?;
    }
    let mut access = access;
    require_participation(&state, access.channel.guild_id, user.id).await?;
    let mut next = msg;
    let mut changed = false;
    let mut later = None;
    if let Some(raw) = &body.content {
        let written = message_apps::get(&state.db.pool, next.id).await?;
        if layouts::is_laid(written.as_ref()) {
            return Err(layouts::locked());
        }
        let files = attachments::for_messages(&state.db.pool, &[next.id]).await?;
        let polled = polls::get(&state.db.pool, next.id, user.id)
            .await?
            .is_some();
        let attached = files.get(&next.id).map_or(0, Vec::len) + usize::from(polled);
        let content = validated_content(&canonical_content(&state, user.id, raw).await?, attached)?;
        state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
        let pinged = pinged_reply(&state, &next).await?;
        let mut found = found_mentions(&state, &access, &content, pinged, Naming::Names).await?;
        let screened = automod::screen(
            &state,
            automod::Screening {
                channel: &access.channel,
                author: user.id,
                granted: access.granted,
                content: &content,
                mentions: found.users.len()
                    + found.role_ids.len()
                    + usize::from(found.mention_everyone()),
                posted: automod::rewritten(&next.content, &content),
                spoiler: next.spoiler,
                written: (!user.is_bot()).then_some(Written {
                    text: &found.content,
                    ..Written::default()
                }),
                files: &[],
            },
        )
        .await?;
        if screened.waited {
            access =
                allowed_again(&state, access.channel.id, user.id, next.thread_id, false).await?;
            next = channel_message(&state, &access.channel, message_id).await?;
            found = found_mentions(&state, &access, &content, pinged, Naming::Names).await?;
        }
        later = screened.later;
        next = Message {
            edited: true,
            mention_everyone: found.mention_everyone(),
            mentions: found.users,
            mention_roles: found.role_ids,
            content: found.content,
            ..next
        };
        if !messages::edit(&state.db.pool, &next).await? {
            return Err(AppError::NotFound);
        }
        changed = true;
    } else {
        state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
    }
    if let Some(suppressed) = body
        .suppress_embeds
        .filter(|wanted| *wanted != next.embeds_suppressed)
    {
        messages::set_embeds_suppressed(&state.db.pool, next.id, suppressed).await?;
        next.embeds_suppressed = suppressed;
        changed = true;
    }
    let channel = access.channel;
    let mut edited = vec![next];
    let missing = hydrate_links(&state, &mut edited, user.id).await?;
    let mut shown = edited.clone();
    redact_for_bot(&state, user, &mut shown).await?;
    let updated = edited.remove(0);
    if changed {
        announce(
            &state,
            &channel,
            MESSAGE_UPDATE,
            &MessageUpdate::new(channel.guild_id, &updated),
        );
        crate::summaries::announce_stale(&state, channel.id, &[updated.id]).await;
        embeds::schedule(
            &state,
            EmbedTarget::Channel {
                guild_id: channel.guild_id,
                channel_id: channel.id,
                message_id: updated.id,
            },
            user.id,
            missing,
        );
    }
    if let Some(later) = later {
        let post = forums::started_by(&state.db.pool, updated.id).await?;
        later.start(&state, &updated, post);
    }
    Ok(shown.remove(0))
}

pub(super) async fn launched_by(
    state: &AppState,
    message_id: MessageId,
) -> AppResult<Option<UserId>> {
    Ok(message_apps::get(&state.db.pool, message_id)
        .await?
        .and_then(|app| app.launched_by()))
}

pub(super) async fn answerable_for(state: &AppState, message: &Message) -> AppResult<UserId> {
    Ok(launched_by(state, message.id)
        .await?
        .unwrap_or(message.author_id))
}

pub async fn delete(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let access = channel_access(&state, channel_id, user.id).await?;
    let msg = channel_message(&state, &access.channel, message_id).await?;
    let answerable = answerable_for(&state, &msg).await?;
    let mine = msg.author_id == user.id || answerable == user.id;
    let moderated = !mine || automod_alerts::is_alert(&state.db.pool, msg.id).await?;
    if moderated {
        access.require(Permissions::MANAGE_MESSAGES)?;
    }
    let channel = access.channel;
    erase(&state, &channel, &msg).await?;
    if moderated {
        Audit::new(channel.guild_id, user.id, AuditActionType::MessageDelete)
            .target(answerable)
            .changes(serde_json::json!({
                "channel_id": channel.id,
                "message_id": msg.id,
            }))
            .record(&state)
            .await;
    }
    Ok("ok")
}

pub async fn mark_sensitive(
    State(state): State<AppState>,
    user: AuthUser,
    Path((channel_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<MarkSensitiveRequest>,
) -> AppResult<Json<Message>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::MANAGE_MESSAGES)?;
    require_participation(&state, access.channel.guild_id, user.id).await?;
    let channel = access.channel;
    let message = channel_message(&state, &channel, message_id).await?;
    if channel.nsfw && !body.sensitive {
        return Err(AppError::BadRequest(
            "every file of an 18+ channel stays marked as sensitive".into(),
        ));
    }
    let marked = attachments::mark_sensitive(&state.db.pool, message.id, body.sensitive).await?;
    let answerable = answerable_for(&state, &message).await?;
    let mut shown = vec![message];
    hydrate(&state, &mut shown, user.id).await?;
    let updated = shown.remove(0);
    if updated.attachments.is_empty() {
        return Err(AppError::BadRequest(
            "this message carries no file to mark".into(),
        ));
    }
    if marked {
        let update = MessageUpdate::new(channel.guild_id, &updated)
            .with_attachments(updated.attachments.clone());
        announce(&state, &channel, MESSAGE_UPDATE, &update);
        Audit::new(
            channel.guild_id,
            user.id,
            AuditActionType::MessageSensitiveUpdate,
        )
        .target(answerable)
        .changes(serde_json::json!({
            "channel_id": channel.id,
            "message_id": updated.id,
            "sensitive": body.sensitive,
        }))
        .record(&state)
        .await;
    }
    Ok(Json(updated))
}

pub(super) async fn erase(state: &AppState, channel: &Channel, msg: &Message) -> AppResult<()> {
    let stored = messages::soft_delete(&state.db.pool, msg).await?;
    announce(
        state,
        channel,
        MESSAGE_DELETE,
        &MessageDelete {
            id: msg.id,
            channel_id: channel.id,
            guild_id: Some(channel.guild_id),
            thread_id: msg.thread_id,
        },
    );
    crate::summaries::announce_stale(state, channel.id, &[msg.id]).await;
    if let Some(thread_id) = msg.thread_id {
        super::threads::announce_change(state, thread_id).await?;
    }
    local_fs::remove_all(&state.config.attachment_dir, &stored).await;
    Ok(())
}

pub async fn typing(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
) -> AppResult<&'static str> {
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::SEND_MESSAGES)?;
    require_participation(&state, access.channel.guild_id, user.id).await?;
    state.throttle(&format!("typing:{}", user.id), TYPING_LIMIT, TYPING_WINDOW)?;
    announce(
        &state,
        &access.channel,
        TYPING_START,
        &TypingStartEvent {
            channel_id: access.channel.id,
            guild_id: Some(access.channel.guild_id),
            user_id: user.id,
        },
    );
    Ok("ok")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rejected<T>(result: AppResult<T>) -> bool {
        matches!(result, Err(AppError::BadRequest(_)))
    }

    #[test]
    fn content_is_trimmed_and_may_only_be_empty_next_to_an_attachment() {
        assert_eq!(validated_content("  salut \n", 0).unwrap(), "salut");
        assert_eq!(validated_content("   ", 1).unwrap(), "");
        assert_eq!(validated_content("", 3).unwrap(), "");
        assert!(rejected(validated_content("   ", 0)));
        assert!(rejected(validated_content("", 0)));
        let longest = "é".repeat(CONTENT_MAX_CHARS);
        assert_eq!(validated_content(&longest, 0).unwrap(), longest);
        assert!(rejected(validated_content(
            &"é".repeat(CONTENT_MAX_CHARS + 1),
            2
        )));
    }

    #[test]
    fn deliveries_strip_the_silent_prefix_and_bound_their_lifetime() {
        let quiet = delivery("@silent  chut", false, None, 1_000).unwrap();
        assert_eq!(quiet.content, "chut");
        assert!(quiet.silent);
        assert_eq!(quiet.expires_at, None);
        let flagged = delivery("bonjour", true, Some(3_600), 1_000).unwrap();
        assert_eq!(flagged.content, "bonjour");
        assert!(flagged.silent);
        assert_eq!(flagged.expires_at, Some(4_600));
        let loud = delivery("salut @silent", false, Some(86_400), 10).unwrap();
        assert_eq!(loud.content, "salut @silent");
        assert!(!loud.silent);
        assert_eq!(loud.expires_at, Some(86_410));
        assert!(rejected(delivery("x", false, Some(60), 0)));
        assert!(rejected(delivery("x", false, Some(0), 0)));
    }

    #[test]
    fn the_filters_read_the_links_and_the_buttons_of_a_launched_answer() {
        let answer = |personal: bool| -> AppMessage {
            serde_json::from_value(serde_json::json!({
                "embeds": [{
                    "title": "titre",
                    "url": "https://titre.example",
                    "author": { "name": "auteur", "url": "https://auteur.example" },
                }],
                "components": [{ "components": [{
                    "type": "button",
                    "style": "link",
                    "label": "ouvrir",
                    "url": "https://bouton.example",
                }] }],
                "interaction": {
                    "id": "9", "name": "note", "user_id": "7", "personal": personal,
                },
            }))
            .expect("application message")
        };
        let launched = screened_text("texte", Some(&answer(true)));
        for part in [
            "texte",
            "titre",
            "auteur",
            "ouvrir",
            "https://titre.example",
            "https://auteur.example",
            "https://bouton.example",
        ] {
            assert!(launched.lines().any(|line| line == part), "{part}");
        }
        assert_eq!(
            screened_text("texte", Some(&answer(false))),
            "texte\ntitre\nauteur"
        );
        assert_eq!(screened_text("texte", None), "texte");
    }

    #[test]
    fn attachment_lists_are_deduplicated_and_bounded() {
        let id = AttachmentId::from_u64;
        assert!(validated_attachments(&[]).unwrap().is_empty());
        assert_eq!(
            validated_attachments(&[id(3), id(1), id(3), id(2), id(1)]).unwrap(),
            [id(3), id(1), id(2)]
        );
        let full: Vec<AttachmentId> = (1..=MAX_ATTACHMENTS_PER_MESSAGE as u64).map(id).collect();
        assert_eq!(validated_attachments(&full).unwrap().len(), full.len());
        let overflow: Vec<AttachmentId> =
            (0..=MAX_ATTACHMENTS_PER_MESSAGE as u64).map(id).collect();
        assert!(rejected(validated_attachments(&overflow)));
        let repeated: Vec<AttachmentId> = full.iter().cycle().take(200_000).copied().collect();
        assert_eq!(validated_attachments(&repeated).unwrap(), full);
        let flood: Vec<AttachmentId> = (1..=200_000).map(id).collect();
        assert!(rejected(validated_attachments(&flood)));
    }

    #[test]
    fn history_queries_with_two_anchors_are_refused() {
        let query = |around: Option<u64>, before: Option<u64>| AroundMessagesQuery {
            around: around.map(MessageId::from_u64),
            before: before.map(MessageId::from_u64),
            after: None,
            limit: 50,
        };
        assert_eq!(
            history_window(&query(None, None)).unwrap(),
            HistoryWindow::Latest
        );
        assert_eq!(
            history_window(&query(Some(7), None)).unwrap(),
            HistoryWindow::Around(MessageId::from_u64(7))
        );
        assert!(rejected(history_window(&query(Some(7), Some(9)))));
    }
}
