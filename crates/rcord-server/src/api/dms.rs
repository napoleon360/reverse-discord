use super::embeds::{self, EmbedTarget, LinkRef};
use super::emojis::{canonical_content, stored_reaction, usable_reaction};
use super::guilds::validated_name;
use super::mentions;
use super::messages::{
    history_window, validated_attachments, validated_content, EMPTY_EDIT, FOREIGN_ATTACHMENT,
    SEND_LIMIT, SEND_WINDOW, TYPING_LIMIT, TYPING_WINDOW,
};
use super::polls::{cast, throttle_votes, validated_poll, Ballot};
use super::reactions::{
    reactors, summary, throttle_pins, throttle_reactions, too_many_emojis, too_many_pins,
};
use super::search::{validated_query, OFFSET_MAX, SEARCH_LIMIT, SEARCH_WINDOW};
use super::uploads::{present, present_grouped};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::calls;
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state::CallSeat;
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::signed_url::UrlScope;
use axum::extract::{Path, Query, State};
use axum::routing::{get, patch, post, put};
use axum::{Json, Router};
use rcord_db::repos::dms::NewDmMessage;
use rcord_db::repos::reactions::{self, AddOutcome, Board, PinOutcome};
use rcord_db::repos::{
    attachments, dms, friends, guilds, mentions as mention_rows, polls, search, users,
};
use rcord_proto::calls::DmCall;
use rcord_proto::gateway::{TypingStartEvent, TYPING_START};
use rcord_proto::ids::{ChannelId, MessageId, UserId};
use rcord_proto::poll::{Poll, PollVoteRequest, PollVoteUpdateEvent, POLL_VOTE_UPDATE};
use rcord_proto::rest::{AroundMessagesQuery, Attachment, EditMessageRequest, HistoryWindow};
use rcord_proto::social::{
    CreateDmMessageRequest, DmChannel, DmMessage, DmMessageCreateEvent, DmMessageDeleteEvent,
    DmMessageUpdateEvent, DmPinsUpdateEvent, DmReactionEvent, DmSearchHit, DmSearchQuery,
    DmSearchResults, OpenDmRequest, ReactionSummary, ReactionUsers, RelationshipKind,
    DM_MESSAGE_CREATE, DM_MESSAGE_DELETE, DM_MESSAGE_UPDATE, DM_PINS_UPDATE, DM_REACTION_ADD,
    DM_REACTION_REMOVE, SEARCH_MAX_LIMIT,
};
use std::time::Duration;

const GROUP_MAX_RECIPIENTS: usize = 9;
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

fn recipient_ids(channel: &DmChannel) -> Vec<UserId> {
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
    let dm_id = ChannelId::from_u64(dm_id);
    if !dms::is_recipient(&state.db.pool, dm_id, user_id).await? {
        return Err(AppError::NotFound);
    }
    dms::get(&state.db.pool, dm_id)
        .await?
        .ok_or(AppError::NotFound)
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

async fn own_message(
    state: &AppState,
    channel: &DmChannel,
    message_id: u64,
    user_id: UserId,
) -> AppResult<DmMessage> {
    let message = dm_message(state, channel, message_id).await?;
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

async fn hydrate_links(
    state: &AppState,
    listed: &mut [DmMessage],
    viewer: UserId,
) -> AppResult<Vec<LinkRef>> {
    let pool = &state.db.pool;
    reactions::attach_dm(pool, listed, viewer).await?;
    mention_rows::attach_dm(pool, listed).await?;
    polls::attach_dm(pool, listed, viewer).await?;
    let ids: Vec<MessageId> = listed.iter().map(|message| message.id).collect();
    let mut files = present_grouped(
        state,
        attachments::for_dm_messages(pool, &ids).await?,
        |_| UrlScope::Private,
    );
    for message in listed.iter_mut() {
        message.attachments = files.remove(&message.id).unwrap_or_default();
    }
    embeds::attach(state, listed).await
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

async fn refuse_blocked(state: &AppState, channel: &DmChannel, user_id: UserId) -> AppResult<()> {
    if channel.is_group {
        return Ok(());
    }
    for other in other_recipients(channel, user_id) {
        if friends::blocked_between(&state.db.pool, user_id, other).await? {
            return Err(AppError::Forbidden);
        }
    }
    Ok(())
}

pub(crate) async fn call_channel(
    state: &AppState,
    dm_id: ChannelId,
    user_id: UserId,
) -> AppResult<DmChannel> {
    let channel = recipient_channel(state, dm_id.as_u64(), user_id).await?;
    refuse_blocked(state, &channel, user_id).await?;
    Ok(channel)
}

async fn ringable(
    state: &AppState,
    channel: &DmChannel,
    user_id: UserId,
) -> AppResult<Vec<UserId>> {
    let mut ring = Vec::new();
    for other in other_recipients(channel, user_id) {
        if !friends::blocked_between(&state.db.pool, user_id, other).await? {
            ring.push(other);
        }
    }
    Ok(ring)
}

pub(crate) async fn call_seat(
    state: &AppState,
    dm_id: ChannelId,
    user_id: UserId,
) -> AppResult<CallSeat> {
    let channel = call_channel(state, dm_id, user_id).await?;
    let ring = ringable(state, &channel, user_id).await?;
    Ok(CallSeat {
        recipients: recipient_ids(&channel),
        group: channel.is_group,
        ring,
    })
}

async fn open_direct(state: &AppState, user_id: UserId, target_id: UserId) -> AppResult<ChannelId> {
    users::find_by_id(&state.db.pool, target_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if friends::blocked_between(&state.db.pool, user_id, target_id).await? {
        return Err(AppError::Forbidden);
    }
    let friend =
        friends::kind(&state.db.pool, user_id, target_id).await? == Some(RelationshipKind::Friend);
    if !friend && !guilds::share_guild(&state.db.pool, user_id, target_id).await? {
        return Err(AppError::Forbidden);
    }
    let new_id = state.next_id().await;
    Ok(dms::open_direct(&state.db.pool, new_id, user_id, target_id).await?)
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

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/dms", get(list).post(open))
        .route("/dms/search", get(search))
        .route("/dms/{dm_id}", get(show))
        .route("/dms/{dm_id}/messages", get(history).post(send))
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

pub async fn ring_call(
    State(state): State<AppState>,
    user: AuthUser,
    Path(dm_id): Path<u64>,
) -> AppResult<Json<DmCall>> {
    let dm_id = ChannelId::from_u64(dm_id);
    let channel = call_channel(&state, dm_id, user.id).await?;
    state.throttle(&format!("call-ring:{}", user.id), RING_LIMIT, RING_WINDOW)?;
    let ring = ringable(&state, &channel, user.id).await?;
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
    Ok(Json(dms::list_for_user(&state.db.pool, user.id).await?))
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
    let text = validated_query(&query.q)?;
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
    let Some(terms) = search::match_expression(text) else {
        return Ok(Json(empty));
    };
    let page = search::dm_messages(
        &state.db.pool,
        &terms,
        user.id,
        &scope,
        query.sort,
        i64::from(limit),
        i64::from(query.offset),
    )
    .await?;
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
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    refuse_blocked(&state, &channel, user.id).await?;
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
    user: AuthUser,
    Path(dm_id): Path<u64>,
    Json(body): Json<CreateDmMessageRequest>,
) -> AppResult<Json<DmMessage>> {
    state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let attachment_ids = validated_attachments(&body.attachment_ids)?;
    let poll = body.poll.as_ref().map(validated_poll).transpose()?;
    let content = validated_content(
        &canonical_content(&state, user.id, &body.content).await?,
        attachment_ids.len() + usize::from(poll.is_some()),
    )?;
    refuse_blocked(&state, &channel, user.id).await?;
    if let Some(reply_to) = body.reply_to {
        let target = dms::get_message(&state.db.pool, reply_to).await?;
        if !target.is_some_and(|target| target.dm_id == channel.id) {
            return Err(AppError::BadRequest(
                "reply_to must reference a message of the same conversation".into(),
            ));
        }
    }
    let found = mentions::in_dm(&channel, &content);
    let mut message = DmMessage {
        reply_to: body.reply_to,
        mention_everyone: found.mention_everyone(),
        mentions: found.users,
        poll,
        ..DmMessage::plain(state.next_id().await, channel.id, user.id, found.content)
    };
    let draft = NewDmMessage {
        message: &message,
        attachment_ids: &attachment_ids,
    };
    if !dms::create_message(&state.db.pool, &draft).await? {
        return Err(AppError::BadRequest(FOREIGN_ATTACHMENT.into()));
    }
    let stored = attachments::for_dm_messages(&state.db.pool, &[message.id]).await?;
    message.attachments = present_grouped(&state, stored, |_| UrlScope::Private)
        .remove(&message.id)
        .unwrap_or_default();
    let missing = embeds::attach(&state, std::slice::from_mut(&mut message)).await?;
    let recipients = recipient_ids(&channel);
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
    Ok(Json(message))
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
    let channel = recipient_channel(&state, dm_id, user.id).await?;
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
        let found = mentions::in_dm(&channel, &content);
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
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let message = own_message(&state, &channel, message_id, user.id).await?;
    let stored = dms::soft_delete_message(&state.db.pool, &message).await?;
    announce(
        &state,
        &recipient_ids(&channel),
        DM_MESSAGE_DELETE,
        &DmMessageDeleteEvent {
            id: message.id,
            dm_id: channel.id,
        },
    );
    local_fs::remove_all(&state.config.attachment_dir, &stored).await;
    Ok("ok")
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
            .map(|entry| present(&state, UrlScope::Private, entry))
            .collect(),
    ))
}

pub async fn react(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id, emoji)): Path<(u64, u64, String)>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    stored_reaction(&emoji)?;
    throttle_reactions(&state, user.id)?;
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let message = dm_message(&state, &channel, message_id).await?;
    let emoji = usable_reaction(&state, user.id, &emoji).await?;
    match reactions::add(&state.db.pool, Board::Dm, message.id, user.id, &emoji).await? {
        AddOutcome::Added => announce(
            &state,
            &recipient_ids(&channel),
            DM_REACTION_ADD,
            &DmReactionEvent {
                dm_id: channel.id,
                message_id: message.id,
                user_id: user.id,
                emoji,
            },
        ),
        AddOutcome::AlreadyPresent => {}
        AddOutcome::TooManyEmojis => return Err(too_many_emojis()),
    }
    summary(&state, Board::Dm, message.id, user.id).await
}

pub async fn unreact(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id, emoji)): Path<(u64, u64, String)>,
) -> AppResult<Json<Vec<ReactionSummary>>> {
    let emoji = stored_reaction(&emoji).map_err(|_| AppError::NotFound)?;
    throttle_reactions(&state, user.id)?;
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let message = dm_message(&state, &channel, message_id).await?;
    if !reactions::remove(&state.db.pool, Board::Dm, message.id, user.id, &emoji).await? {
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
        },
    );
    summary(&state, Board::Dm, message.id, user.id).await
}

pub async fn reaction_users(
    State(state): State<AppState>,
    user: AuthUser,
    Path((dm_id, message_id, emoji)): Path<(u64, u64, String)>,
) -> AppResult<Json<ReactionUsers>> {
    let emoji = stored_reaction(&emoji).map_err(|_| AppError::NotFound)?;
    throttle_reactions(&state, user.id)?;
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    let message = dm_message(&state, &channel, message_id).await?;
    reactors(&state, Board::Dm, message.id, emoji).await
}

async fn set_pinned(
    state: &AppState,
    user_id: UserId,
    dm_id: u64,
    message_id: u64,
    pinned: bool,
) -> AppResult<&'static str> {
    let channel = recipient_channel(state, dm_id, user_id).await?;
    throttle_pins(state, user_id)?;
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
    let channel = recipient_channel(&state, dm_id, user.id).await?;
    refuse_blocked(&state, &channel, user.id).await?;
    state.throttle(&format!("typing:{}", user.id), TYPING_LIMIT, TYPING_WINDOW)?;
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
        };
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
