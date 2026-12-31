use super::embeds::{self, EmbedTarget, LinkRef};
use super::emojis::{canonical_content, launched_content, stored_reaction, usable_reaction};
use super::guilds::validated_name;
use super::layouts::{self, Asked};
use super::mentions::{self, Naming};
use super::messages::{
    delivery, history_window, now_secs, validated_attachments, validated_content, ReplyRule,
    EMPTY_EDIT, FOREIGN_ATTACHMENT, SEND_LIMIT, SEND_WINDOW, TYPING_LIMIT, TYPING_WINDOW,
};
use super::polls::{cast, throttle_votes, validated_poll, Ballot};
use super::profile_media::{self, ProfileImage};
use super::reactions::{
    burst_allowance, limit_reached, reactors, summary, throttle_pins, throttle_reactions,
    too_many_emojis, too_many_pins,
};
use super::search::{validated_query, OFFSET_MAX, SEARCH_LIMIT, SEARCH_WINDOW};
use super::uploads::{present, present_grouped};
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::calls;
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_rights;
use crate::gateway::voice_round::Change;
use crate::gateway::voice_state::rounds::Mark;
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::signed_url::UrlScope;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, Request, State};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use rcord_db::repos::dms::{AddOutcome as SeatOutcome, NewDmMessage, Posting};
use rcord_db::repos::reactions::{self, AddOutcome, Board, PinOutcome};
use rcord_db::repos::search::{Narrowing, Paging};
use rcord_db::repos::{
    attachments, dms, friends, guilds, mentions as mention_rows, message_requests, official_bot,
    polls, preferences, search, users,
};
use rcord_proto::application::{
    BOT_DM_BLOCKED, BOT_DM_BLOCKED_CODE, BOT_DM_CLOSED, BOT_DM_CLOSED_CODE, BOT_DM_NO_SHARED_GUILD,
    BOT_DM_NO_SHARED_GUILD_CODE, BOT_DM_OPEN_LIMIT, BOT_DM_OPEN_WINDOW_SECS, BOT_DM_SEND_LIMIT,
    BOT_DM_SEND_WINDOW_SECS,
};
use rcord_proto::calls::DmCall;
use rcord_proto::e2ee::{
    validated_payload, EncryptedPayload, E2EE_CIPHERTEXT_OUTSIDE, E2EE_KEY_CODE, E2EE_KEY_MISSING,
    E2EE_PLAINTEXT_REFUSED, E2EE_PLAINTEXT_REFUSED_CODE, E2EE_STALE_KEY,
};
use rcord_proto::gateway::{TypingStartEvent, TYPING_START};
use rcord_proto::ids::{AttachmentId, ChannelId, MessageId, UserId};
use rcord_proto::interaction::{AppMessage, MessageInteraction};
use rcord_proto::poll::{Poll, PollVoteRequest, PollVoteUpdateEvent, POLL_VOTE_UPDATE};
use rcord_proto::rest::{AroundMessagesQuery, Attachment, EditMessageRequest, HistoryWindow};
use rcord_proto::social::{
    CreateDmMessageRequest, CreateDmRequest, DmChannel, DmDeleteEvent, DmMessage,
    DmMessageCreateEvent, DmMessageDeleteEvent, DmMessageUpdateEvent, DmPinsUpdateEvent,
    DmReactionEvent, DmSearchHit, DmSearchQuery, DmSearchResults, OpenDmRequest, ReactionSummary,
    ReactionUsers, RelationshipKind, UpdateDmRequest, DM_DELETE, DM_MESSAGE_CREATE,
    DM_MESSAGE_DELETE, DM_MESSAGE_UPDATE, DM_PINS_UPDATE, DM_REACTION_ADD, DM_REACTION_REMOVE,
    DM_UPDATE, GROUP_DM_MAX_MEMBERS, SEARCH_MAX_LIMIT, SELF_RECIPIENT,
};
use rcord_proto::summaries::{
    first_id_at, snowflake_ms, InactiveGroup, InactiveGroups, InactiveGroupsQuery, LeaveFailure,
    LeaveFailureReason, LeaveGroupsRequest, LeaveGroupsResponse, LeaveQuery,
    INACTIVE_GROUP_DAYS_DEFAULT, INACTIVE_GROUP_DAYS_MAX, INACTIVE_GROUP_DAYS_MIN,
    LEAVE_GROUPS_MAX,
};
use rcord_proto::super_reactions::ReactionQuery;
use rcord_proto::{ProtoError, Snowflake};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::time::Duration;

const GROUP_MAX_RECIPIENTS: usize = GROUP_DM_MAX_MEMBERS - 1;
const GROUP_CHANGE_LIMIT: u32 = 30;
const GROUP_CHANGE_WINDOW: Duration = Duration::from_secs(60);
const GROUP_ICON_LIMIT: u32 = 10;
const GROUP_ICON_WINDOW: Duration = Duration::from_secs(600);
const NOT_A_GROUP: &str = "only group conversations can be managed";
const BULK_LEAVE_LIMIT: u32 = 10;
const BULK_LEAVE_WINDOW: Duration = Duration::from_secs(600);
const INACTIVE_LIMIT: u32 = 30;
const INACTIVE_WINDOW: Duration = Duration::from_secs(60);
const OPEN_LIMIT: u32 = 30;
const OPEN_WINDOW: Duration = Duration::from_secs(600);
const RING_LIMIT: u32 = 10;
const RING_WINDOW: Duration = Duration::from_secs(60);
const DECLINE_LIMIT: u32 = 30;
const DECLINE_WINDOW: Duration = Duration::from_secs(60);

fn distinct_recipients(requested: &[UserId], owner: UserId) -> Vec<UserId> {
    let mut recipients: Vec<UserId> = Vec::with_capacity(requested.len());
    for candidate in requested {
        if *candidate != owner && !recipients.contains(candidate) {
            recipients.push(*candidate);
        }
    }
    recipients
}

pub(super) fn recipient_ids(channel: &DmChannel) -> Vec<UserId> {
    channel.recipients.iter().map(|member| member.id).collect()
}

fn other_recipients(channel: &DmChannel, user_id: UserId) -> Vec<UserId> {
    channel
        .recipients
        .iter()
        .map(|member| member.id)
        .filter(|member| *member != user_id)
        .collect()
}

fn announce<T: serde::Serialize>(state: &AppState, recipients: &[UserId], event: &str, data: &T) {
    let payload = GatewayEvent::payload(data);
    for outbound in GatewayEvent::users(recipients, event, &payload) {
        let _ = state.events.send(outbound);
    }
}

pub(super) async fn recipient_channel(
    state: &AppState,
    dm_id: u64,
    user_id: UserId,
) -> AppResult<DmChannel> {
    recipient_channel_in(&state.db.pool, ChannelId::from_u64(dm_id), user_id).await
}

async fn recipient_channel_in(
    pool: &SqlitePool,
    dm_id: ChannelId,
    user_id: UserId,
) -> AppResult<DmChannel> {
    if !dms::is_recipient(pool, dm_id, user_id).await? {
        return Err(AppError::NotFound);
    }
    dms::get(pool, dm_id).await?.ok_or(AppError::NotFound)
}

pub(super) async fn writable_channel(
    state: &AppState,
    dm_id: u64,
    user_id: UserId,
) -> AppResult<DmChannel> {
    let channel = recipient_channel(state, dm_id, user_id).await?;
    crate::system::refuse_system_dm(&channel)?;
    Ok(channel)
}

pub(super) async fn interactive_channel(
    state: &AppState,
    dm_id: u64,
    user_id: UserId,
) -> AppResult<DmChannel> {
    let channel = writable_channel(state, dm_id, user_id).await?;
    refuse_blocked(state, &channel, user_id).await?;
    super::message_requests::refuse_held(state, channel.id, user_id).await?;
    Ok(channel)
}

pub(super) async fn dm_message(
    state: &AppState,
    channel: &DmChannel,
    message_id: u64,
) -> AppResult<DmMessage> {
    dms::get_message(&state.db.pool, MessageId::from_u64(message_id))
        .await?
        .filter(|message| message.dm_id == channel.id)
        .ok_or(AppError::NotFound)
}

const GROUP_NOTICE_LOCKED: &str =
    "a group notice cannot be edited, deleted, replied to, reacted to, pinned or forwarded";

pub(super) async fn actionable_message(
    state: &AppState,
    channel: &DmChannel,
    message_id: u64,
) -> AppResult<DmMessage> {
    let message = dm_message(state, channel, message_id).await?;
    if message.group_event.is_some() {
        return Err(AppError::BadRequest(GROUP_NOTICE_LOCKED.into()));
    }
    Ok(message)
}

async fn own_message(
    state: &AppState,
    channel: &DmChannel,
    message_id: u64,
    user_id: UserId,
) -> AppResult<DmMessage> {
    let message = actionable_message(state, channel, message_id).await?;
    if message.author_id == user_id {
        Ok(message)
    } else {
        Err(AppError::Forbidden)
    }
}

pub(super) async fn hydrate(
    state: &AppState,
    listed: &mut [DmMessage],
    viewer: UserId,
) -> AppResult<()> {
    hydrate_links(state, listed, viewer).await.map(|_| ())
}

pub(super) async fn hydrate_shared(
    state: &AppState,
    listed: &mut [DmMessage],
    viewer: UserId,
) -> AppResult<()> {
    hydrate_links(state, listed, viewer).await?;
    reactions::attach_dm_shared(&state.db.pool, listed, viewer).await?;
    Ok(())
}

async fn store_message(
    state: &AppState,
    draft: &NewDmMessage<'_>,
    app: Option<&AppMessage>,
) -> AppResult<()> {
    match dms::post_message(&state.db.pool, draft, app).await? {
        Posting::Stored { settled } => {
            super::message_requests::announce_accepted(state, draft.message.author_id, settled)
                .await;
            super::message_requests::announce_held(state, draft.message.dm_id);
            Ok(())
        }
        Posting::ForeignAttachment => Err(AppError::BadRequest(FOREIGN_ATTACHMENT.into())),
        Posting::AwaitingAcceptance => Err(super::message_requests::limit_reached()),
    }
}

async fn hydrate_links(
    state: &AppState,
    listed: &mut [DmMessage],
    viewer: UserId,
) -> AppResult<Vec<LinkRef>> {
    let pool = &state.db.pool;
    reactions::attach_dm(pool, listed, viewer).await?;
    mention_rows::attach_dm(pool, listed).await?;
    polls::attach_dm(pool, listed, viewer).await?;
    rcord_db::repos::notices::attach_cards(pool, listed).await?;
    rcord_db::repos::chat::attach_dm(pool, listed).await?;
    rcord_db::repos::dm_apps::attach(pool, listed).await?;
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let places: HashMap<MessageId, ChannelId> = listed
        .iter()
        .map(|message| (message.id, message.dm_id))
        .collect();
    let mut files = present_grouped(
        state,
        attachments::for_dm_messages(pool, &ids).await?,
        |id| {
            places
                .get(&id)
                .copied()
                .map_or(UrlScope::Private, UrlScope::Dm)
        },
    );
    for message in listed.iter_mut() {
        message.attachments = files.remove(&message.id).unwrap_or_default();
    }
    embeds::attach(state, listed).await
}

pub(super) async fn announce_renamed_notices(state: &AppState, notices: &[(MessageId, ChannelId)]) {
    let pool = &state.db.pool;
    for (message_id, dm_id) in notices {
        let found = match dms::get_message(pool, *message_id).await {
            Ok(found) => found.filter(|message| message.dm_id == *dm_id),
            Err(error) => {
                tracing::warn!(%error, %message_id, "a renamed group notice could not be read back");
                continue;
            }
        };
        let Some(message) = found else {
            continue;
        };
        match dms::recipient_ids(pool, *dm_id).await {
            Ok(recipients) => announce(
                state,
                &recipients,
                DM_MESSAGE_UPDATE,
                &DmMessageUpdateEvent {
                    edited: false,
                    ..DmMessageUpdateEvent::new(&message)
                },
            ),
            Err(error) => {
                tracing::warn!(%error, %dm_id, "a renamed group notice could not be announced");
            }
        }
    }
}

pub(super) async fn announce_embeds(
    state: &AppState,
    dm_id: ChannelId,
    message_id: MessageId,
) -> AppResult<()> {
    let pool = &state.db.pool;
    let found = dms::get_message(pool, message_id)
        .await?
        .filter(|message| message.dm_id == dm_id);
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
    let recipients = dms::recipient_ids(pool, dm_id).await?;
    announce(
        state,
        &recipients,
        DM_MESSAGE_UPDATE,
        &DmMessageUpdateEvent::new(&updated),
    );
    Ok(())
}

async fn blocked_dm(pool: &SqlitePool, channel: &DmChannel, user_id: UserId) -> AppResult<bool> {
    if channel.is_group {
        return Ok(false);
    }
    for other in other_recipients(channel, user_id) {
        if friends::blocked_between(pool, user_id, other).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) async fn refuse_blocked(
    state: &AppState,
    channel: &DmChannel,
    user_id: UserId,
) -> AppResult<()> {
    if blocked_dm(&state.db.pool, channel, user_id).await? {
        return Err(AppError::Forbidden);
    }
    Ok(())
}

pub(super) async fn admit_bot_direct(
    state: &AppState,
    bot_user_id: UserId,
    target_id: UserId,
) -> AppResult<()> {
    let target = users::find_by_id(&state.db.pool, target_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if target.system {
        return Err(crate::system::locked());
    }
    if target.bot || target.id == bot_user_id {
        return Err(super::applications::bot_peer_refused());
    }
    let refused = |code: i32, message: &str| AppError::Refused(ProtoError::new(code, message));
    if !guilds::share_guild(&state.db.pool, bot_user_id, target_id).await? {
        return Err(refused(BOT_DM_NO_SHARED_GUILD_CODE, BOT_DM_NO_SHARED_GUILD));
    }
    if friends::blocked_between(&state.db.pool, bot_user_id, target_id).await? {
        return Err(refused(BOT_DM_BLOCKED_CODE, BOT_DM_BLOCKED));
    }
    let (admitted, _) = preferences::privacy(&state.db.pool, target_id).await?;
    if !admitted.admits(false, true) {
        return Err(refused(BOT_DM_CLOSED_CODE, BOT_DM_CLOSED));
    }
    Ok(())
}

async fn admit_official_direct(
    state: &AppState,
    bot_user_id: UserId,
    target_id: UserId,
    answering: bool,
) -> AppResult<()> {
    let target = users::find_by_id(&state.db.pool, target_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if target.system {
        return Err(crate::system::locked());
    }
    if target.bot || target.id == bot_user_id {
        return Err(super::applications::bot_peer_refused());
    }
    let refused = |code: i32, message: &str| AppError::Refused(ProtoError::new(code, message));
    if friends::blocked_between(&state.db.pool, bot_user_id, target_id).await? {
        return Err(refused(BOT_DM_BLOCKED_CODE, BOT_DM_BLOCKED));
    }
    if !answering {
        let (admitted, _) = preferences::privacy(&state.db.pool, target_id).await?;
        if !admitted.admits(false, true) {
            return Err(refused(BOT_DM_CLOSED_CODE, BOT_DM_CLOSED));
        }
    }
    Ok(())
}

pub(super) async fn admit_direct(
    state: &AppState,
    user_id: UserId,
    target_id: UserId,
) -> AppResult<()> {
    let target = users::find_by_id(&state.db.pool, target_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if target.system {
        return Err(crate::system::locked());
    }
    if target.bot && !target.official {
        return Err(super::applications::bot_peer_refused());
    }
    if friends::blocked_between(&state.db.pool, user_id, target_id).await? {
        return Err(AppError::Forbidden);
    }
    if target.official {
        return Ok(());
    }
    let friend =
        friends::kind(&state.db.pool, user_id, target_id).await? == Some(RelationshipKind::Friend);
    let shares_guild = guilds::share_guild(&state.db.pool, user_id, target_id).await?;
    let (admitted, _) = preferences::privacy(&state.db.pool, target_id).await?;
    if !admitted.admits(friend, shares_guild) {
        return Err(AppError::Forbidden);
    }
    Ok(())
}

async fn open_direct(state: &AppState, user_id: UserId, target_id: UserId) -> AppResult<ChannelId> {
    admit_direct(state, user_id, target_id).await?;
    open_between(state, user_id, target_id).await
}

async fn open_between(state: &AppState, opener: UserId, target_id: UserId) -> AppResult<ChannelId> {
    let new_id = state.next_id().await;
    let dm_id = dms::open_direct(&state.db.pool, new_id, opener, target_id).await?;
    super::message_requests::opened(state, opener, dm_id, dm_id == new_id).await?;
    Ok(dm_id)
}

pub(super) fn plaintext_refused() -> AppError {
    AppError::Proto(ProtoError::new(
        E2EE_PLAINTEXT_REFUSED_CODE,
        E2EE_PLAINTEXT_REFUSED,
    ))
}

pub(super) fn ciphertext_outside() -> AppError {
    AppError::Proto(ProtoError::new(
        E2EE_PLAINTEXT_REFUSED_CODE,
        E2EE_CIPHERTEXT_OUTSIDE,
    ))
}

pub(super) fn refuse_secret(channel: &DmChannel) -> AppResult<()> {
    if channel.is_encrypted {
        Err(plaintext_refused())
    } else {
        Ok(())
    }
}

async fn sealed_by(
    state: &AppState,
    user_id: UserId,
    body: &CreateDmMessageRequest,
) -> AppResult<EncryptedPayload> {
    let sealed = body.encrypted.clone().ok_or_else(plaintext_refused)?;
    if !body.content.is_empty()
        || body.poll.is_some()
        || !body.sticker_ids.is_empty()
        || body.forwarded.is_some()
    {
        return Err(plaintext_refused());
    }
    validated_payload(&sealed).map_err(|issue| AppError::BadRequest(issue.message().into()))?;
    let key = super::e2ee::current_key(state, user_id)
        .await?
        .ok_or_else(|| AppError::Proto(ProtoError::new(E2EE_KEY_CODE, E2EE_KEY_MISSING)))?;
    if key.key_id != sealed.sender_key_id {
        return Err(AppError::Proto(ProtoError::new(
            E2EE_KEY_CODE,
            E2EE_STALE_KEY,
        )));
    }
    let refused = |message: &str| {
        AppError::Proto(ProtoError::new(
            rcord_proto::e2ee_devices::E2EE_DEVICE_CODE,
            message,
        ))
    };
    match sealed.sender_device_id.as_deref() {
        Some(device) => {
            if !rcord_db::repos::e2ee_devices::has_device(&state.db.pool, user_id, device).await? {
                return Err(refused(rcord_proto::e2ee_devices::E2EE_UNKNOWN_DEVICE));
            }
        }
        None => {
            if rcord_db::repos::e2ee_devices::device_list(&state.db.pool, user_id)
                .await?
                .is_some()
            {
                return Err(refused(rcord_proto::e2ee_devices::E2EE_V3_ONLY));
            }
        }
    }
    Ok(sealed)
}

async fn check_reply(
    state: &AppState,
    channel: &DmChannel,
    reply_to: Option<MessageId>,
) -> AppResult<Option<UserId>> {
    check_reply_with(state, channel, reply_to, ReplyRule::Live).await
}

async fn check_reply_with(
    state: &AppState,
    channel: &DmChannel,
    reply_to: Option<MessageId>,
    rule: ReplyRule,
) -> AppResult<Option<UserId>> {
    let Some(reply_to) = reply_to else {
        return Ok(None);
    };
    let target = dms::get_message(&state.db.pool, reply_to)
        .await?
        .filter(|target| target.dm_id == channel.id);
    match target {
        Some(target) if target.group_event.is_some() => {
            Err(AppError::BadRequest(GROUP_NOTICE_LOCKED.into()))
        }
        Some(target) => Ok(Some(target.author_id)),
        None if rule == ReplyRule::KeepRemoved
            && dms::removed_in(&state.db.pool, reply_to, channel.id).await? =>
        {
            Ok(None)
        }
        None => Err(AppError::BadRequest(
            "reply_to must reference a message of the same conversation".into(),
        )),
    }
}

async fn send_sealed(
    state: &AppState,
    user_id: UserId,
    channel: DmChannel,
    body: CreateDmMessageRequest,
) -> AppResult<Json<DmMessage>> {
    let sealed = sealed_by(state, user_id, &body).await?;
    let attachment_ids = validated_attachments(&body.attachment_ids)?;
    let sending = delivery("", body.silent, body.ttl_secs, now_secs())?;
    refuse_blocked(state, &channel, user_id).await?;
    check_reply(state, &channel, body.reply_to).await?;
    let mut message = DmMessage {
        reply_to: body.reply_to,
        silent: sending.silent,
        expires_at: sending.expires_at,
        encrypted: Some(Box::new(sealed)),
        ..DmMessage::plain(state.next_id().await, channel.id, user_id, "")
    };
    let draft = NewDmMessage {
        message: &message,
        attachment_ids: &attachment_ids,
    };
    store_message(state, &draft, None).await?;
    if !attachment_ids.is_empty() {
        let stored = attachments::for_dm_messages(&state.db.pool, &[message.id]).await?;
        message.attachments = present_grouped(state, stored, |_| UrlScope::Dm(channel.id))
            .remove(&message.id)
            .unwrap_or_default();
    }
    let recipients = recipient_ids(&channel);
    crate::push::notify(
        state,
        crate::push::Delivery {
            author_id: user_id,
            launched_by: None,
            message_id: message.id,
            content: String::new(),
            silent: message.silent,
            origin: crate::push::Origin::Dm {
                dm_id: channel.id,
                recipients: recipients.clone(),
                group: channel.is_group,
                encrypted: true,
            },
        },
    );
    announce(
        state,
        &recipients,
        DM_MESSAGE_CREATE,
        &DmMessageCreateEvent {
            channel,
            message: message.clone(),
        },
    );
    Ok(Json(message))
}

async fn open_group(
    state: &AppState,
    user_id: UserId,
    recipients: &[UserId],
    name: Option<&str>,
) -> AppResult<ChannelId> {
    let name = match name.map(str::trim).filter(|name| !name.is_empty()) {
        Some(name) => Some(validated_name(name)?),
        None => None,
    };
    crate::system::refuse_any_system(state, recipients).await?;
    let confirmed = friends::count_friends_among(&state.db.pool, user_id, recipients).await?;
    if confirmed != recipients.len() as i64 {
        return Err(AppError::Forbidden);
    }
    let mut members = Vec::with_capacity(recipients.len() + 1);
    members.push(user_id);
    members.extend_from_slice(recipients);
    let id = state.next_id().await;
    dms::create_group(&state.db.pool, id, name.as_deref(), &members).await?;
    Ok(id)
}

pub(super) async fn deliver_from_automation(
    state: &AppState,
    author: UserId,
    member: UserId,
    content: String,
) -> AppResult<bool> {
    let pool = &state.db.pool;
    if friends::blocked_between(pool, author, member).await? {
        return Ok(false);
    }
    let (admitted, _) = preferences::privacy(pool, member).await?;
    if !admitted.admits(false, true) {
        return Ok(false);
    }
    let dm_id = open_between(state, author, member).await?;
    let message = DmMessage::plain(state.next_id().await, dm_id, author, content);
    let draft = NewDmMessage {
        message: &message,
        attachment_ids: &[],
    };
    match store_message(state, &draft, None).await {
        Err(AppError::Refused(_)) => return Ok(false),
        posted => posted?,
    }
    let channel = dms::get(pool, dm_id).await?.ok_or(AppError::NotFound)?;
    let recipients = recipient_ids(&channel);
    announce(
        state,
        &recipients,
        DM_MESSAGE_CREATE,
        &DmMessageCreateEvent { channel, message },
    );
    Ok(true)
}

pub(super) async fn deliver_to_applicant(
    state: &AppState,
    author: UserId,
    applicant: UserId,
    content: String,
) -> AppResult<()> {
    let pool = &state.db.pool;
    if friends::blocked_between(pool, author, applicant).await? {
        return Ok(());
    }
    let friend = friends::kind(pool, author, applicant).await? == Some(RelationshipKind::Friend);
    let (admitted, _) = preferences::privacy(pool, applicant).await?;
    if !admitted.admits(friend, true) {
        return Ok(());
    }
    let new_id = state.next_id().await;
    let dm_id = dms::open_direct(pool, new_id, author, applicant).await?;
    super::message_requests::opened(state, author, dm_id, dm_id == new_id).await?;
    let shown = dm_id != new_id
        && dms::list_open_for_user(pool, author)
            .await?
            .iter()
            .any(|open| open.id == dm_id);
    let message = DmMessage::plain(state.next_id().await, dm_id, author, content);
    let draft = NewDmMessage {
        message: &message,
        attachment_ids: &[],
    };
    let posted = store_message(state, &draft, None).await;
    if !shown {
        dms::close(pool, author, dm_id).await?;
    }
    match posted {
        Err(AppError::Refused(_)) => return Ok(()),
        posted => posted?,
    }
    let channel = dms::get(pool, dm_id).await?.ok_or(AppError::NotFound)?;
    let told: Vec<UserId> = recipient_ids(&channel)
        .into_iter()
        .filter(|recipient| shown || *recipient != author)
        .collect();
    crate::push::notify(
        state,
        crate::push::Delivery {
            author_id: author,
            launched_by: None,
            message_id: message.id,
            content: message.content.clone(),
            silent: message.silent,
            origin: crate::push::Origin::Dm {
                dm_id: channel.id,
                recipients: recipient_ids(&channel),
                group: channel.is_group,
                encrypted: false,
            },
        },
    );
    announce(
        state,
        &told,
        DM_MESSAGE_CREATE,
        &DmMessageCreateEvent { channel, message },
    );
    Ok(())
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/dms", get(list).post(open))
        .route("/users/@me/channels", post(create_direct))
        .route("/users/@me/inactive-groups", get(inactive_groups))
        .route("/users/@me/groups/leave", post(leave_groups))
        .route("/dms/search", get(search))
        .route("/dms/{dm_id}", get(show).patch(rename))
        .route("/dms/{dm_id}/close", post(close))
        .route(
            "/dms/{dm_id}/icon",
            post(upload_icon)
                .delete(remove_icon)
                .layer(DefaultBodyLimit::max(ProfileImage::GuildIcon.body_limit())),
        )
        .route(
            "/dms/{dm_id}/recipients/{user_id}",
            put(add_recipient).delete(remove_recipient),
        )
        .route(
            "/dms/{dm_id}/messages",
            get(history)
                .post(send)
                .layer(DefaultBodyLimit::max(super::uploads::MAX_REQUEST_BYTES)),
        )
        .route(
            "/dms/{dm_id}/messages/{message_id}",
            patch(edit).delete(remove),
        )
        .route("/dms/{dm_id}/messages/{message_id}/attachments", get(files))
        .route(
            "/dms/{dm_id}/messages/{message_id}/poll/votes",
            put(vote_poll),
        )
        .route(
            "/dms/{dm_id}/messages/{message_id}/reactions/{emoji}",
            put(react).delete(unreact).get(reaction_users),
        )
        .route("/dms/{dm_id}/pins", get(pins))
        .route("/dms/{dm_id}/pins/{message_id}", put(pin).delete(unpin))
        .route("/dms/{dm_id}/typing", post(typing))
        .route("/dms/{dm_id}/call/ring", post(ring_call))
        .route("/dms/{dm_id}/call/decline", post(decline_call))
}

async fn group_channel(state: &AppState, dm_id: u64, user_id: UserId) -> AppResult<DmChannel> {
    let channel = writable_channel(state, dm_id, user_id).await?;
    if channel.is_group {
        Ok(channel)
    } else {
        Err(AppError::BadRequest(NOT_A_GROUP.into()))
    }
}

async fn announce_group(state: &AppState, dm_id: ChannelId) -> AppResult<DmChannel> {
    let channel = dms::get(&state.db.pool, dm_id)
        .await?
        .ok_or(AppError::NotFound)?;
    announce(state, &recipient_ids(&channel), DM_UPDATE, &channel);
    Ok(channel)
}

fn throttle_group(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(
        &format!("dm-group:{user_id}"),
        GROUP_CHANGE_LIMIT,
        GROUP_CHANGE_WINDOW,
    )
}

fn departing(raw: &str, caller: UserId) -> AppResult<UserId> {
    if raw == SELF_RECIPIENT {
        Ok(caller)
    } else {
        Snowflake::parse_decimal(raw).ok_or(AppError::NotFound)
    }
}

pub async fn rename(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
    Json(body): Json<UpdateDmRequest>,
) -> AppResult<Json<DmChannel>> {
    let Some(requested) = body.name else {
        return match body.call_encrypted {
            Some(encrypted) => encrypt_calls(&state, dm_id, user.id, encrypted).await,
            None => Err(AppError::BadRequest(
                "name or call_encrypted is required".into(),
            )),
        };
    };
    if body.call_encrypted.is_some() {
        return Err(AppError::BadRequest(
            "name and call_encrypted change one at a time".into(),
        ));
    }
    let channel = group_channel(&state, dm_id, user.id).await?;
    throttle_group(&state, user.id)?;
    let name = match requested
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    {
        Some(name) => Some(validated_name(name)?),
        None => None,
    };
    if name == channel.name {
        return Ok(Json(channel));
    }
    if !dms::rename(&state.db.pool, channel.id, name.as_deref()).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(announce_group(&state, channel.id).await?))
}

async fn encrypt_calls(
    state: &AppState,
    dm_id: u64,
    user_id: UserId,
    encrypted: bool,
) -> AppResult<Json<DmChannel>> {
    let channel = interactive_channel(state, dm_id, user_id).await?;
    if channel.saved_notes {
        return Err(AppError::BadRequest(
            rcord_proto::social::SAVED_NOTES_NO_CALLS.into(),
        ));
    }
    if channel.is_encrypted {
        return Err(AppError::BadRequest(
            rcord_proto::e2ee::E2EE_NO_CALLS.into(),
        ));
    }
    throttle_group(state, user_id)?;
    if channel.call_encrypted == encrypted {
        return Ok(Json(channel));
    }
    if !dms::encrypt_calls(&state.db.pool, channel.id, encrypted).await? {
        return Err(AppError::NotFound);
    }
    Ok(Json(announce_group(state, channel.id).await?))
}

async fn replace_icon(
    state: &AppState,
    dm_id: ChannelId,
    next: Option<&str>,
) -> AppResult<DmChannel> {
    let previous = dms::replace_icon(&state.db.pool, dm_id, next)
        .await?
        .ok_or(AppError::NotFound)?;
    profile_media::discard(state, previous.as_deref()).await;
    announce_group(state, dm_id).await
}

pub async fn upload_icon(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
    mut multipart: Multipart,
) -> AppResult<Json<DmChannel>> {
    let channel = group_channel(&state, dm_id, user.id).await?;
    state.throttle(
        &format!("dm-icon:{}", user.id),
        GROUP_ICON_LIMIT,
        GROUP_ICON_WINDOW,
    )?;
    let path = profile_media::receive(
        &state,
        &mut multipart,
        ProfileImage::GuildIcon,
        channel.id,
        user.id,
    )
    .await?;
    match replace_icon(&state, channel.id, Some(&path)).await {
        Ok(updated) => Ok(Json(updated)),
        Err(error) => {
            profile_media::discard(&state, Some(&path)).await;
            Err(error)
        }
    }
}

pub async fn remove_icon(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<DmChannel>> {
    let channel = group_channel(&state, dm_id, user.id).await?;
    throttle_group(&state, user.id)?;
    if channel.icon_url.is_none() {
        return Ok(Json(channel));
    }
    Ok(Json(replace_icon(&state, channel.id, None).await?))
}

pub async fn add_recipient(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, target_id)): Path<(u64, u64)>,
) -> AppResult<Json<DmChannel>> {
    let channel = group_channel(&state, dm_id, user.id).await?;
    let target_id = UserId::from_u64(target_id);
    throttle_group(&state, user.id)?;
    let target = users::find_by_id(&state.db.pool, target_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if target.system {
        return Err(crate::system::locked());
    }
    let friend =
        friends::kind(&state.db.pool, user.id, target_id).await? == Some(RelationshipKind::Friend);
    if !friend {
        return Err(AppError::Forbidden);
    }
    let capacity = i64::try_from(GROUP_DM_MAX_MEMBERS).unwrap_or(i64::MAX);
    let seated = Change::of(&state, Mark::Room(channel.id))
        .write(dms::add_recipient(
            &state.db.pool,
            channel.id,
            target_id,
            capacity,
        ))
        .await?;
    match seated {
        SeatOutcome::Added => {
            let updated = announce_group(&state, channel.id).await?;
            calls::resync(&state, updated.id, &recipient_ids(&updated), None);
            state
                .activities
                .reseat(updated.id, &recipient_ids(&updated));
            Ok(Json(updated))
        }
        SeatOutcome::AlreadyPresent => Ok(Json(channel)),
        SeatOutcome::Full => Err(AppError::BadRequest(format!(
            "a group conversation cannot hold more than {GROUP_DM_MAX_MEMBERS} members"
        ))),
        SeatOutcome::NotGroup => Err(AppError::BadRequest(NOT_A_GROUP.into())),
    }
}

async fn departure_notice_name(state: &AppState, user_id: UserId) -> AppResult<String> {
    let user = users::find_by_id(&state.db.pool, user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(user
        .display_name
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(user.username))
}

async fn depart(
    state: &AppState,
    channel: &DmChannel,
    target_id: UserId,
    announced: bool,
) -> AppResult<Option<dms::Departure>> {
    let notice_name = if announced {
        Some(departure_notice_name(state, target_id).await?)
    } else {
        None
    };
    let notice_id = match notice_name {
        Some(_) => Some(state.next_id().await),
        None => None,
    };
    let notice = notice_name
        .as_deref()
        .zip(notice_id)
        .map(|(name, id)| dms::DepartureNotice { id, name });
    let left = Change::of(state, Mark::Room(channel.id))
        .write(dms::leave_group(
            &state.db.pool,
            channel.id,
            target_id,
            notice,
        ))
        .await?;
    let Some(departure) = left else {
        return Ok(None);
    };
    state.access.revoke_dm(channel.id);
    finish_departure(state, channel, target_id, &departure).await?;
    Ok(Some(departure))
}

async fn finish_departure(
    state: &AppState,
    channel: &DmChannel,
    target_id: UserId,
    departure: &dms::Departure,
) -> AppResult<()> {
    let remaining: Vec<UserId> = recipient_ids(channel)
        .into_iter()
        .filter(|member| *member != target_id)
        .collect();
    calls::resync(state, channel.id, &remaining, Some(target_id));
    crate::gateway::whiteboard::evict(state, channel.id, target_id);
    state.activities.reseat(channel.id, &remaining);
    crate::gateway::activities::evict(state, channel.id, target_id);
    announce(
        state,
        &[target_id],
        DM_DELETE,
        &DmDeleteEvent { id: channel.id },
    );
    if departure.emptied {
        local_fs::remove_all(&state.config.attachment_dir, &departure.stored).await;
        profile_media::discard(state, departure.icon_path.as_deref()).await;
        return Ok(());
    }
    let updated = announce_group(state, channel.id).await?;
    if let Some(notice) = &departure.notice {
        announce(
            state,
            &recipient_ids(&updated),
            DM_MESSAGE_CREATE,
            &DmMessageCreateEvent {
                channel: updated.clone(),
                message: notice.clone(),
            },
        );
    }
    Ok(())
}

pub async fn remove_recipient(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, target)): Path<(u64, String)>,
    Query(leave): Query<LeaveQuery>,
) -> AppResult<&'static str> {
    let channel = group_channel(&state, dm_id, user.id).await?;
    let target_id = departing(&target, user.id)?;
    if target_id != user.id && channel.owner_id != Some(user.id) {
        return Err(AppError::Forbidden);
    }
    throttle_group(&state, user.id)?;
    let announced = target_id == user.id && !leave.silent;
    depart(&state, &channel, target_id, announced)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok("ok")
}

pub async fn inactive_groups(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<InactiveGroupsQuery>,
) -> AppResult<Json<InactiveGroups>> {
    let days = query.days.unwrap_or(INACTIVE_GROUP_DAYS_DEFAULT);
    if !(INACTIVE_GROUP_DAYS_MIN..=INACTIVE_GROUP_DAYS_MAX).contains(&days) {
        return Err(AppError::BadRequest(format!(
            "days must be between {INACTIVE_GROUP_DAYS_MIN} and {INACTIVE_GROUP_DAYS_MAX}"
        )));
    }
    state.throttle(
        &format!("inactive-groups:{}", user.id),
        INACTIVE_LIMIT,
        INACTIVE_WINDOW,
    )?;
    let quiet_since = crate::summaries::now_ms() - i64::from(days) * 86_400_000;
    let groups = dms::inactive_groups(&state.db.pool, user.id, first_id_at(quiet_since))
        .await?
        .into_iter()
        .filter(|(group, _)| crate::system::refuse_system_dm(group).is_ok())
        .map(|(group, last_id)| {
            InactiveGroup::from_channel(group, snowflake_ms(Snowflake::from_u64(last_id as u64)))
        })
        .collect();
    let group_count = dms::group_count(&state.db.pool, user.id).await?;
    Ok(Json(InactiveGroups {
        days,
        groups,
        group_count,
    }))
}

async fn leave_one(
    state: &AppState,
    user_id: UserId,
    group_id: ChannelId,
    silent: bool,
) -> Result<(), LeaveFailureReason> {
    let channel = match writable_channel(state, group_id.as_u64(), user_id).await {
        Ok(channel) => channel,
        Err(AppError::NotFound) => return Err(LeaveFailureReason::NotFound),
        Err(_) => return Err(LeaveFailureReason::Failed),
    };
    if !channel.is_group {
        return Err(LeaveFailureReason::NotGroup);
    }
    match depart(state, &channel, user_id, !silent).await {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(LeaveFailureReason::NotFound),
        Err(_) => Err(LeaveFailureReason::Failed),
    }
}

pub async fn leave_groups(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<LeaveGroupsRequest>,
) -> AppResult<Json<LeaveGroupsResponse>> {
    if body.group_ids.is_empty() || body.group_ids.len() > LEAVE_GROUPS_MAX {
        return Err(AppError::BadRequest(format!(
            "between 1 and {LEAVE_GROUPS_MAX} groups can be left at once"
        )));
    }
    state.throttle(
        &format!("dm-group-bulk:{}", user.id),
        BULK_LEAVE_LIMIT,
        BULK_LEAVE_WINDOW,
    )?;
    let mut seen: Vec<ChannelId> = Vec::with_capacity(body.group_ids.len());
    let mut result = LeaveGroupsResponse::default();
    for group_id in body.group_ids {
        if seen.contains(&group_id) {
            continue;
        }
        seen.push(group_id);
        match leave_one(&state, user.id, group_id, body.silent).await {
            Ok(()) => result.left.push(group_id),
            Err(reason) => result.failed.push(LeaveFailure {
                id: group_id,
                reason,
            }),
        }
    }
    Ok(Json(result))
}

pub async fn ring_call(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<DmCall>> {
    let dm_id = ChannelId::from_u64(dm_id);
    super::message_requests::refuse_held(&state, dm_id, user.id)
        .await
        .map_err(voice_rights::shown)?;
    let ring = voice_rights::ringing(&state, user.id, dm_id).await?;
    state.throttle(&format!("call-ring:{}", user.id), RING_LIMIT, RING_WINDOW)?;
    let epoch = state
        .voice
        .ring(dm_id, user.id, ring)
        .ok_or_else(|| AppError::BadRequest("join the call before ringing".into()))?;
    calls::ring(&state, dm_id, epoch)
        .map(Json)
        .ok_or(AppError::NotFound)
}

pub async fn decline_call(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<Option<DmCall>>> {
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    super::message_requests::refuse_held(&state, channel.id, user.id).await?;
    state.throttle(
        &format!("call-decline:{}", user.id),
        DECLINE_LIMIT,
        DECLINE_WINDOW,
    )?;
    Ok(Json(calls::decline(&state, channel.id, user.id)))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<DmChannel>>> {
    Ok(Json(
        dms::list_open_for_user(&state.db.pool, user.id).await?,
    ))
}

pub async fn close(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<&'static str> {
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    if channel.is_group || channel.saved_notes {
        return Err(AppError::BadRequest(
            "only a one-to-one conversation can be closed".into(),
        ));
    }
    state.throttle(&format!("dm-close:{}", user.id), OPEN_LIMIT, OPEN_WINDOW)?;
    dms::close(&state.db.pool, user.id, channel.id).await?;
    announce(
        &state,
        &[user.id],
        DM_DELETE,
        &DmDeleteEvent { id: channel.id },
    );
    Ok("")
}

pub async fn open(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<OpenDmRequest>,
) -> AppResult<Json<DmChannel>> {
    let recipients = distinct_recipients(&body.recipient_ids, user.id);
    if recipients.is_empty() || recipients.len() > GROUP_MAX_RECIPIENTS {
        return Err(AppError::BadRequest(format!(
            "recipient_ids must name between 1 and {GROUP_MAX_RECIPIENTS} other users"
        )));
    }
    state.throttle(&format!("dm-open:{}", user.id), OPEN_LIMIT, OPEN_WINDOW)?;
    let dm_id = match recipients.as_slice() {
        [target_id] => open_direct(&state, user.id, *target_id).await?,
        _ => open_group(&state, user.id, &recipients, body.name.as_deref()).await?,
    };
    dms::reopen(&state.db.pool, user.id, dm_id).await?;
    let channel = dms::get(&state.db.pool, dm_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(channel))
}

pub async fn create_direct(
    State(state): State<AppState>,
    caller: Caller,
    Json(body): Json<CreateDmRequest>,
) -> AppResult<Json<DmChannel>> {
    let target_id = body.recipient_id;
    if target_id == caller.id {
        return Err(AppError::BadRequest(
            "recipient_id must name another user".into(),
        ));
    }
    let dm_id = if caller.is_bot() {
        state.throttle(
            &format!("bot-dm-open:{}", caller.id),
            BOT_DM_OPEN_LIMIT,
            Duration::from_secs(BOT_DM_OPEN_WINDOW_SECS),
        )?;
        admit_bot_direct(&state, caller.id, target_id).await?;
        open_between(&state, caller.id, target_id).await?
    } else {
        state.throttle(&format!("dm-open:{}", caller.id), OPEN_LIMIT, OPEN_WINDOW)?;
        open_direct(&state, caller.id, target_id).await?
    };
    dms::reopen(&state.db.pool, caller.id, dm_id).await?;
    let channel = dms::get(&state.db.pool, dm_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(Json(channel))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<DmChannel>> {
    Ok(Json(recipient_channel(&state, dm_id, user.id).await?))
}

pub async fn history(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
    Query(query): Query<AroundMessagesQuery>,
) -> AppResult<Json<Vec<DmMessage>>> {
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let window = history_window(&query)?;
    if let HistoryWindow::Around(anchor) = window {
        dm_message(&state, &channel, anchor.as_u64()).await?;
    }
    let mut listed =
        dms::history(&state.db.pool, channel.id, window, query.bounded_limit()).await?;
    hydrate(&state, &mut listed, user.id).await?;
    Ok(Json(listed))
}

pub async fn search(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<DmSearchQuery>,
) -> AppResult<Json<DmSearchResults>> {
    let narrowing = Narrowing::of(&query.filters());
    let text = if narrowing.is_empty() || !query.q.trim().is_empty() {
        Some(validated_query(&query.q)?)
    } else {
        None
    };
    if query.offset > OFFSET_MAX {
        return Err(AppError::BadRequest(format!(
            "offset cannot exceed {OFFSET_MAX}"
        )));
    }
    let scope = match query.dm_id {
        Some(dm_id) => vec![recipient_channel(&state, dm_id.as_u64(), user.id).await?.id],
        None => dms::conversation_ids(&state.db.pool, user.id).await?,
    };
    state.throttle(&format!("search:{}", user.id), SEARCH_LIMIT, SEARCH_WINDOW)?;
    let limit = query.limit.clamp(1, SEARCH_MAX_LIMIT);
    let empty = DmSearchResults {
        total: 0,
        offset: query.offset,
        limit,
        hits: Vec::new(),
    };
    let terms = text.map(search::match_expression);
    if matches!(terms, Some(None)) {
        return Ok(Json(empty));
    }
    let paging = Paging {
        sort: query.sort,
        limit: i64::from(limit),
        offset: i64::from(query.offset),
    };
    let terms = terms.flatten();
    let pool = state.db.pool.clone();
    let reader = user.id;
    let reading = async move {
        search::filtered_dm_messages(&pool, terms.as_deref(), reader, &scope, &narrowing, paging)
            .await
    };
    let page = state.searches.run(reader, reading).await?;
    let (mut messages, scores): (Vec<DmMessage>, Vec<f64>) = page.hits.into_iter().unzip();
    hydrate(&state, &mut messages, user.id).await?;
    let hits = messages
        .into_iter()
        .zip(scores)
        .map(|(message, score)| DmSearchHit { message, score })
        .collect();
    Ok(Json(DmSearchResults {
        total: u64::try_from(page.total).unwrap_or_default(),
        hits,
        ..empty
    }))
}

pub async fn vote_poll(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<PollVoteRequest>,
) -> AppResult<Json<Poll>> {
    throttle_votes(&state, user.id)?;
    let channel = interactive_channel(&state, dm_id, user.id).await?;
    refuse_secret(&channel)?;
    let message = dm_message(&state, &channel, message_id).await?;
    let Ballot { poll, event } = cast(&state, message.id, user.id, &body).await?;
    announce(
        &state,
        &recipient_ids(&channel),
        POLL_VOTE_UPDATE,
        &PollVoteUpdateEvent {
            dm_id: Some(channel.id),
            ..event
        },
    );
    Ok(Json(poll))
}

pub async fn send(
    State(state): State<AppState>,
    user: Caller,
    Path(dm_id): Path<u64>,
    request: Request,
) -> AppResult<Response> {
    state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
    let incoming = match super::bot_files::read::<CreateDmMessageRequest>(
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
    match deliver(&state, &user, dm_id, body, None).await {
        Ok(message) => Ok(Json(message).into_response()),
        Err(error) => {
            super::bot_files::forget(&state, user.id, &committed.files).await;
            Err(error)
        }
    }
}

const PLAIN_TEXT_ONLY: &str = "an application sends plain text in a direct message";

async fn admit_bot_sender(
    state: &AppState,
    user: &Caller,
    channel: &DmChannel,
    body: &CreateDmMessageRequest,
    answering: bool,
) -> AppResult<Option<AppMessage>> {
    if channel.is_group || channel.is_encrypted || channel.saved_notes {
        return Err(super::applications::bot_peer_refused());
    }
    let official = official_bot::is_official(&state.db.pool, user.id).await?;
    if !answering {
        state.throttle(
            &format!("bot-dm-send:{}", channel.id),
            BOT_DM_SEND_LIMIT,
            Duration::from_secs(BOT_DM_SEND_WINDOW_SECS),
        )?;
    }
    for other in other_recipients(channel, user.id) {
        if official {
            admit_official_direct(state, user.id, other, answering).await?;
        } else {
            admit_bot_direct(state, user.id, other).await?;
        }
    }
    if !body.sticker_ids.is_empty() || body.poll.is_some() || body.forwarded.is_some() {
        return Err(AppError::BadRequest(PLAIN_TEXT_ONLY.into()));
    }
    let rich = body.carries_app_parts() || !body.attachment_ids.is_empty();
    if !official {
        return if rich {
            Err(AppError::BadRequest(PLAIN_TEXT_ONLY.into()))
        } else {
            Ok(None)
        };
    }
    if !body.carries_app_parts() {
        return Ok(None);
    }
    let application_id = user.application_id.ok_or(AppError::Forbidden)?;
    let asked = Asked {
        content: &body.content,
        embeds: &body.embeds,
        components: &body.components,
        flags: body.flags,
        files: &body.files,
    };
    Ok(Some(AppMessage {
        application_id: Some(application_id),
        ..layouts::parts(state, asked).await?
    }))
}

pub(super) async fn deliver(
    state: &AppState,
    user: &Caller,
    dm_id: u64,
    body: CreateDmMessageRequest,
    interaction: Option<MessageInteraction>,
) -> AppResult<DmMessage> {
    deliver_with(state, user, dm_id, body, interaction, ReplyRule::Live).await
}

pub(super) async fn deliver_with(
    state: &AppState,
    user: &Caller,
    dm_id: u64,
    body: CreateDmMessageRequest,
    interaction: Option<MessageInteraction>,
    rule: ReplyRule,
) -> AppResult<DmMessage> {
    let state = state.clone();
    let channel = writable_channel(&state, dm_id, user.id).await?;
    let mut app = None;
    if user.is_bot() {
        app = admit_bot_sender(&state, user, &channel, &body, interaction.is_some()).await?;
        if let Some(origin) = interaction {
            let application_id = user.application_id.ok_or(AppError::Forbidden)?;
            let parts = app.take().unwrap_or_else(|| AppMessage {
                application_id: Some(application_id),
                ..AppMessage::default()
            });
            app = Some(AppMessage {
                interaction: Some(origin),
                ..parts
            });
        }
    } else if !body.attachments.is_empty() || body.carries_app_parts() {
        return Err(AppError::BadRequest(
            "only an application adds embeds, components or files[n] parts".into(),
        ));
    } else if !channel.is_group {
        for other in other_recipients(&channel, user.id) {
            if rcord_db::repos::applications::is_bot(&state.db.pool, other).await?
                && !official_bot::is_official(&state.db.pool, other).await?
            {
                return Err(super::applications::bot_peer_refused());
            }
        }
    }
    if channel.is_encrypted {
        return send_sealed(&state, user.id, channel, body)
            .await
            .map(|Json(message)| message);
    }
    if body.encrypted.is_some() {
        return Err(ciphertext_outside());
    }
    let attachment_ids = validated_attachments(&body.attachment_ids)?;
    let poll = body.poll.as_ref().map(validated_poll).transpose()?;
    let stickers = super::stickers::usable(&state, user.id, &body.sticker_ids).await?;
    let sending = delivery(&body.content, body.silent, body.ttl_secs, now_secs())?;
    let raw = layouts::raw(app.as_ref(), &sending.content);
    let content = layouts::bounded(
        app.as_ref(),
        &canonical_content(&state, user.id, &raw).await?,
        attachment_ids.len()
            + usize::from(poll.is_some())
            + stickers.len()
            + usize::from(body.forwarded.is_some())
            + usize::from(super::messages::carries_parts(app.as_ref())),
    )?;
    layouts::respell(app.as_mut(), &content);
    refuse_blocked(&state, &channel, user.id).await?;
    let replied = check_reply_with(&state, &channel, body.reply_to, rule).await?;
    let naming = layouts::naming(app.as_ref(), None);
    let mut found = mentions::in_dm(&channel, &content, naming);
    if body.mention_replied_user {
        if let Some(author) = replied.filter(|author| *author != user.id) {
            mentions::add_dm_replied(&channel, &mut found, author);
        }
    }
    let mut message = DmMessage {
        reply_to: body.reply_to,
        mention_everyone: found.mention_everyone(),
        mentions: found.users,
        poll,
        silent: sending.silent,
        expires_at: sending.expires_at,
        ..DmMessage::plain(
            state.next_id().await,
            channel.id,
            user.id,
            layouts::shown(app.as_ref(), found.content),
        )
    };
    let draft = NewDmMessage {
        message: &message,
        attachment_ids: &attachment_ids,
    };
    store_message(&state, &draft, app.as_ref()).await?;
    message.dress(app);
    if !stickers.is_empty() {
        let ids: Vec<_> = stickers.iter().map(|sticker| sticker.id).collect();
        rcord_db::repos::chat::link_stickers(&state.db.pool, message.id, &ids).await?;
        message.stickers = stickers.iter().map(|sticker| sticker.item()).collect();
    }
    if let Some(forwarded) = &body.forwarded {
        rcord_db::repos::chat::insert_forward(&state.db.pool, message.id, forwarded).await?;
        message.forwarded = Some(Box::new(forwarded.clone()));
    }
    let stored = attachments::for_dm_messages(&state.db.pool, &[message.id]).await?;
    message.attachments = present_grouped(&state, stored, |_| UrlScope::Dm(channel.id))
        .remove(&message.id)
        .unwrap_or_default();
    let missing = embeds::attach(&state, std::slice::from_mut(&mut message)).await?;
    let recipients = recipient_ids(&channel);
    crate::push::notify(
        &state,
        crate::push::Delivery {
            author_id: user.id,
            launched_by: None,
            message_id: message.id,
            content: message.content.clone(),
            silent: message.silent,
            origin: crate::push::Origin::Dm {
                dm_id: channel.id,
                recipients: recipients.clone(),
                group: channel.is_group,
                encrypted: false,
            },
        },
    );
    let target = EmbedTarget::Dm {
        dm_id: channel.id,
        message_id: message.id,
    };
    announce(
        &state,
        &recipients,
        DM_MESSAGE_CREATE,
        &DmMessageCreateEvent {
            channel,
            message: message.clone(),
        },
    );
    embeds::schedule(&state, target, user.id, missing);
    Ok(message)
}

pub(super) struct PersonalAnswer {
    pub bot_user_id: UserId,
    pub content: String,
    pub app: AppMessage,
    pub attachment_ids: Vec<AttachmentId>,
}

pub(super) async fn deliver_personal(
    state: &AppState,
    channel: DmChannel,
    launcher: UserId,
    answer: PersonalAnswer,
) -> AppResult<DmMessage> {
    let PersonalAnswer {
        bot_user_id,
        content,
        mut app,
        attachment_ids,
    } = answer;
    let attachment_ids = validated_attachments(&attachment_ids)?;
    let sending = delivery(&content, false, None, now_secs())?;
    let raw = layouts::raw(Some(&app), &sending.content);
    let content = layouts::bounded(
        Some(&app),
        &launched_content(state, launcher, &raw).await?,
        attachment_ids.len() + usize::from(super::messages::carries_parts(Some(&app))),
    )?;
    layouts::respell(Some(&mut app), &content);
    let found = mentions::in_dm(&channel, &content, Naming::Identifiers);
    let recipients = recipient_ids(&channel);
    let mut message = DmMessage {
        mention_everyone: found.mention_everyone(),
        mentions: found.users,
        silent: sending.silent,
        ..DmMessage::plain(
            state.next_id().await,
            channel.id,
            bot_user_id,
            layouts::shown(Some(&app), found.content),
        )
    };
    let draft = NewDmMessage {
        message: &message,
        attachment_ids: &attachment_ids,
    };
    store_message(state, &draft, Some(&app)).await?;
    let deferred = app
        .interaction
        .as_ref()
        .is_some_and(|interaction| interaction.deferred);
    message.dress(Some(app));
    let stored = attachments::for_dm_messages(&state.db.pool, &[message.id]).await?;
    message.attachments = present_grouped(state, stored, |_| UrlScope::Dm(channel.id))
        .remove(&message.id)
        .unwrap_or_default();
    let missing = embeds::attach(state, std::slice::from_mut(&mut message)).await?;
    if !deferred {
        crate::push::notify(
            state,
            crate::push::Delivery {
                author_id: bot_user_id,
                launched_by: Some(launcher),
                message_id: message.id,
                content: message.content.clone(),
                silent: message.silent,
                origin: crate::push::Origin::Dm {
                    dm_id: channel.id,
                    recipients: recipients.clone(),
                    group: channel.is_group,
                    encrypted: false,
                },
            },
        );
    }
    let target = EmbedTarget::Dm {
        dm_id: channel.id,
        message_id: message.id,
    };
    announce(
        state,
        &recipients,
        DM_MESSAGE_CREATE,
        &DmMessageCreateEvent {
            channel,
            message: message.clone(),
        },
    );
    embeds::schedule(state, target, launcher, missing);
    Ok(message)
}

pub async fn edit(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<EditMessageRequest>,
) -> AppResult<Json<DmMessage>> {
    if body.is_empty() {
        return Err(AppError::BadRequest(EMPTY_EDIT.into()));
    }
    let channel = interactive_channel(&state, dm_id, user.id).await?;
    refuse_secret(&channel)?;
    let mut next = own_message(&state, &channel, message_id, user.id).await?;
    let mut changed = false;
    if let Some(raw) = &body.content {
        let stored = attachments::for_dm_messages(&state.db.pool, &[next.id]).await?;
        let polled = polls::get(&state.db.pool, next.id, user.id)
            .await?
            .is_some();
        let attached = stored.get(&next.id).map_or(0, Vec::len) + usize::from(polled);
        let content = validated_content(&canonical_content(&state, user.id, raw).await?, attached)?;
        state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
        let found = mentions::in_dm(&channel, &content, Naming::Names);
        next = DmMessage {
            edited: true,
            mention_everyone: found.mention_everyone(),
            mentions: found.users,
            content: found.content,
            ..next
        };
        dms::edit_message(&state.db.pool, &next).await?;
        changed = true;
    } else {
        state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
    }
    if let Some(suppressed) = body
        .suppress_embeds
        .filter(|wanted| *wanted != next.embeds_suppressed)
    {
        dms::set_message_embeds_suppressed(&state.db.pool, next.id, suppressed).await?;
        next.embeds_suppressed = suppressed;
        changed = true;
    }
    let mut edited = vec![next];
    let missing = hydrate_links(&state, &mut edited, user.id).await?;
    let updated = edited.remove(0);
    if changed {
        announce(
            &state,
            &recipient_ids(&channel),
            DM_MESSAGE_UPDATE,
            &DmMessageUpdateEvent::new(&updated),
        );
        super::message_requests::announce_held(&state, channel.id);
        embeds::schedule(
            &state,
            EmbedTarget::Dm {
                dm_id: channel.id,
                message_id: updated.id,
            },
            user.id,
            missing,
        );
    }
    Ok(Json(updated))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    let channel = writable_channel(&state, dm_id, user.id).await?;
    let message = actionable_message(&state, &channel, message_id).await?;
    let launched = rcord_db::repos::dm_apps::get(&state.db.pool, message.id)
        .await?
        .and_then(|app| app.launched_by());
    if message.author_id != user.id && launched != Some(user.id) {
        return Err(AppError::Forbidden);
    }
    erase(&state, &channel, &message).await?;
    Ok("ok")
}

pub(super) async fn erase(
    state: &AppState,
    channel: &DmChannel,
    message: &DmMessage,
) -> AppResult<()> {
    let stored = dms::soft_delete_message(&state.db.pool, message).await?;
    announce(
        state,
        &recipient_ids(channel),
        DM_MESSAGE_DELETE,
        &DmMessageDeleteEvent {
            id: message.id,
            dm_id: channel.id,
        },
    );
    local_fs::remove_all(&state.config.attachment_dir, &stored).await;
    super::message_requests::announce_held(state, channel.id);
    Ok(())
}

pub(super) async fn rewrite_rich(
    state: &AppState,
    channel: &DmChannel,
    current: DmMessage,
    raw: &str,
    mut app: AppMessage,
    edited: bool,
) -> AppResult<DmMessage> {
    let stored = attachments::for_dm_messages(&state.db.pool, &[current.id]).await?;
    let attached = stored.get(&current.id).map_or(0, Vec::len);
    let filled = super::messages::carries_parts(Some(&app));
    let raw = layouts::raw(Some(&app), raw);
    let spelled = match app.launched_by() {
        Some(launcher) => launched_content(state, launcher, &raw).await?,
        None => canonical_content(state, current.author_id, &raw).await?,
    };
    let content = layouts::bounded(Some(&app), &spelled, attached + usize::from(filled))?;
    layouts::respell(Some(&mut app), &content);
    let naming = layouts::naming(Some(&app), app.launched_by());
    let found = mentions::in_dm(channel, &content, naming);
    let author = current.author_id;
    let next = DmMessage {
        edited: current.edited || edited,
        mention_everyone: found.mention_everyone(),
        mentions: found.users,
        content: layouts::shown(Some(&app), found.content),
        ..current
    };
    if !dms::rewrite_rich_message(&state.db.pool, &next, &app, &[]).await? {
        return Err(AppError::NotFound);
    }
    let mut listed = vec![next];
    let missing = hydrate_links(state, &mut listed, author).await?;
    let updated = listed.remove(0);
    announce(
        state,
        &recipient_ids(channel),
        DM_MESSAGE_UPDATE,
        &DmMessageUpdateEvent::new(&updated),
    );
    embeds::schedule(
        state,
        EmbedTarget::Dm {
            dm_id: channel.id,
            message_id: updated.id,
        },
        author,
        missing,
    );
    Ok(updated)
}

pub async fn files(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
) -> AppResult<Json<Vec<Attachment>>> {
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let message = dm_message(&state, &channel, message_id).await?;
    let mut grouped = attachments::for_dm_messages(&state.db.pool, &[message.id]).await?;
    let stored = grouped.remove(&message.id).unwrap_or_default();
    Ok(Json(
        stored
            .iter()
            .map(|entry| present(&state, UrlScope::Dm(channel.id), entry))
            .collect(),
    ))
}

pub async fn react(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id, emoji)): Path<(u64, u64, String)>,
    Query(query): Query<ReactionQuery>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    stored_reaction(&emoji)?;
    throttle_reactions(&state, user.id)?;
    let channel = interactive_channel(&state, dm_id, user.id).await?;
    let message = actionable_message(&state, &channel, message_id).await?;
    let emoji = usable_reaction(&state, user.id, &emoji).await?;
    let allowance = burst_allowance(&state, false, None, query.burst).await?;
    match reactions::add(
        &state.db.pool,
        Board::Dm,
        message.id,
        user.id,
        &emoji,
        allowance,
    )
    .await?
    {
        AddOutcome::Added => announce(
            &state,
            &recipient_ids(&channel),
            DM_REACTION_ADD,
            &DmReactionEvent {
                dm_id: channel.id,
                message_id: message.id,
                user_id: user.id,
                emoji,
                burst: query.burst,
            },
        ),
        AddOutcome::AlreadyPresent => {}
        AddOutcome::TooManyEmojis => return Err(too_many_emojis()),
        AddOutcome::LimitReached => return Err(limit_reached()),
    }
    summary(&state, Board::Dm, message.id, user.id).await
}

pub async fn unreact(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id, emoji)): Path<(u64, u64, String)>,
    Query(query): Query<ReactionQuery>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    let emoji = stored_reaction(&emoji).map_err(|_| AppError::NotFound)?;
    throttle_reactions(&state, user.id)?;
    let channel = writable_channel(&state, dm_id, user.id).await?;
    let message = dm_message(&state, &channel, message_id).await?;
    if !reactions::remove(
        &state.db.pool,
        Board::Dm,
        message.id,
        user.id,
        &emoji,
        query.burst,
    )
    .await?
    {
        return Err(AppError::NotFound);
    }
    announce(
        &state,
        &recipient_ids(&channel),
        DM_REACTION_REMOVE,
        &DmReactionEvent {
            dm_id: channel.id,
            message_id: message.id,
            user_id: user.id,
            emoji,
            burst: query.burst,
        },
    );
    summary(&state, Board::Dm, message.id, user.id).await
}

pub async fn reaction_users(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id, emoji)): Path<(u64, u64, String)>,
    Query(query): Query<ReactionQuery>,
) -> AppResult<Json<ReactionUsers>> {
    let emoji = stored_reaction(&emoji).map_err(|_| AppError::NotFound)?;
    throttle_reactions(&state, user.id)?;
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let message = dm_message(&state, &channel, message_id).await?;
    reactors(&state, Board::Dm, message.id, user.id, emoji, query.burst).await
}

async fn set_pinned(
    state: &AppState,
    user_id: UserId,
    dm_id: u64,
    message_id: u64,
    pinned: bool,
) -> AppResult<&'static str> {
    let channel = interactive_channel(state, dm_id, user_id).await?;
    throttle_pins(state, user_id)?;
    if pinned {
        actionable_message(state, &channel, message_id).await?;
    }
    let message_id = MessageId::from_u64(message_id);
    let outcome =
        reactions::set_pinned(&state.db.pool, Board::Dm, channel.id, message_id, pinned).await?;
    match outcome {
        PinOutcome::Changed => {
            announce(
                state,
                &recipient_ids(&channel),
                DM_PINS_UPDATE,
                &DmPinsUpdateEvent {
                    dm_id: channel.id,
                    message_id,
                    pinned,
                },
            );
            Ok("ok")
        }
        PinOutcome::Unchanged => Ok("ok"),
        PinOutcome::LimitReached => Err(too_many_pins()),
        PinOutcome::Missing => Err(AppError::NotFound),
    }
}

pub async fn pin(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    set_pinned(&state, user.id, dm_id, message_id, true).await
}

pub async fn unpin(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id)): Path<(u64, u64)>,
) -> AppResult<&'static str> {
    set_pinned(&state, user.id, dm_id, message_id, false).await
}

pub async fn pins(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<Vec<DmMessage>>> {
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let mut pinned = dms::list_pinned(&state.db.pool, channel.id).await?;
    hydrate(&state, &mut pinned, user.id).await?;
    Ok(Json(pinned))
}

pub async fn typing(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<&'static str> {
    let channel = writable_channel(&state, dm_id, user.id).await?;
    if blocked_dm(&state.db.pool, &channel, user.id).await? {
        return Ok("ok");
    }
    state.throttle(&format!("typing:{}", user.id), TYPING_LIMIT, TYPING_WINDOW)?;
    if message_requests::is_held(&state.db.pool, user.id, channel.id).await? {
        return Ok("ok");
    }
    announce(
        &state,
        &other_recipients(&channel, user.id),
        TYPING_START,
        &TypingStartEvent {
            channel_id: channel.id,
            guild_id: None,
            user_id: user.id,
        },
    );
    Ok("ok")
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::rest::User;

    #[test]
    fn recipients_are_deduplicated_and_never_include_the_owner() {
        let owner = UserId::from_u64(1);
        let requested = [
            UserId::from_u64(2),
            owner,
            UserId::from_u64(3),
            UserId::from_u64(2),
        ];
        assert_eq!(
            distinct_recipients(&requested, owner),
            [UserId::from_u64(2), UserId::from_u64(3)]
        );
        assert!(distinct_recipients(&[owner, owner], owner).is_empty());
        assert!(distinct_recipients(&[], owner).is_empty());
    }

    #[test]
    fn events_about_a_conversation_reach_every_recipient_but_typing_skips_its_author() {
        let channel = DmChannel {
            id: ChannelId::from_u64(9),
            is_group: true,
            name: None,
            recipients: vec![
                User::named(UserId::from_u64(1), "alice"),
                User::named(UserId::from_u64(2), "bob"),
                User::named(UserId::from_u64(3), "carol"),
            ],
            owner_id: Some(UserId::from_u64(1)),
            icon_url: None,
            saved_notes: false,
            is_encrypted: false,
            is_system_dm: false,
            call_encrypted: false,
        };
        assert_eq!(
            departing(SELF_RECIPIENT, UserId::from_u64(2)).unwrap(),
            UserId::from_u64(2)
        );
        assert_eq!(
            departing("3", UserId::from_u64(2)).unwrap(),
            UserId::from_u64(3)
        );
        assert!(matches!(
            departing("me", UserId::from_u64(2)),
            Err(AppError::NotFound)
        ));
        assert_eq!(
            recipient_ids(&channel),
            [
                UserId::from_u64(1),
                UserId::from_u64(2),
                UserId::from_u64(3)
            ]
        );
        assert_eq!(
            other_recipients(&channel, UserId::from_u64(2)),
            [UserId::from_u64(1), UserId::from_u64(3)]
        );
    }
}
