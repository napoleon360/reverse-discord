use super::dms::{deliver_with, writable_channel};
use super::messages::{
    now_secs, post_with, validated_attachments, validated_content, ReplyRule, FOREIGN_ATTACHMENT,
};
use super::roles::channel_access;
use super::uploads::present;
use crate::auth::{AuthUser, Caller};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use crate::storage::local_fs;
use crate::storage::signed_url::UrlScope;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{stream, StreamExt};
use rcord_db::repos::scheduled::{
    self, CancelOutcome, Changes, CreateOutcome, Failed, NewScheduled, StoredScheduled,
    UpdateOutcome,
};
use rcord_db::repos::{attachments, dms, instance, messages};
use rcord_proto::automod::AUTOMOD_BLOCKED_CODE;
use rcord_proto::e2ee::{E2EE_KEY_CODE, E2EE_PLAINTEXT_REFUSED_CODE};
use rcord_proto::forum::FORUM_DIRECT_MESSAGE;
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, UserId};
use rcord_proto::moderation::TIMED_OUT_CODE;
use rcord_proto::rest::{strip_silent_prefix, CreateMessageRequest};
use rcord_proto::scheduled::{
    send_window, CreateScheduledMessageRequest, ScheduledFailure, ScheduledMessage,
    ScheduledMessageDeleteEvent, ScheduledMessageId, ScheduledStatus,
    UpdateScheduledMessageRequest, SCHEDULED_HISTORY_KEEP_SECS, SCHEDULED_LATE_GRACE_SECS,
    SCHEDULED_LIMIT, SCHEDULED_LIMIT_CODE, SCHEDULED_MESSAGES_CEILING,
    SCHEDULED_MESSAGES_DEFAULT_MAX, SCHEDULED_MESSAGE_CREATE, SCHEDULED_MESSAGE_DELETE,
    SCHEDULED_MESSAGE_UPDATE, SCHEDULED_SECRET, SCHEDULED_SECRET_CODE, SCHEDULED_SETTLED,
    SCHEDULED_SETTLED_CODE, SCHEDULED_WINDOW, SCHEDULED_WINDOW_CODE,
};
use rcord_proto::screening::SCREENING_REQUIRED_CODE;
use rcord_proto::social::CreateDmMessageRequest;
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;
use tracing::warn;

pub const MAX_VAR: &str = "RCORD_SCHEDULED_MESSAGES_MAX";
const CHANGE_LIMIT: u32 = 30;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const BATCH: i64 = 100;
const AUTHORS_AT_ONCE: usize = 8;
const STALE_SENDING_SECS: i64 = 120;
const FAILED_KEEP_SECS: i64 = 30 * 86_400;
const NO_TEXT_CHANNEL: &str = "this channel does not take messages";
const ONE_TARGET: &str = "exactly one of channel_id and dm_id is required";
const NOTHING_TO_CHANGE: &str = "content, attachment_ids, silent or send_at is required";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/scheduled-messages", get(list).post(create))
        .route(
            "/scheduled-messages/{scheduled_id}",
            get(show).patch(update).delete(remove),
        )
        .route("/scheduled-messages/{scheduled_id}/send", post(send_now))
}

pub fn parse_max(raw: &str) -> anyhow::Result<u32> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Ok(SCHEDULED_MESSAGES_DEFAULT_MAX);
    }
    let max = raw
        .parse::<u32>()
        .map_err(|_| anyhow::anyhow!("{MAX_VAR} must be a whole number"))?;
    anyhow::ensure!(
        (1..=SCHEDULED_MESSAGES_CEILING).contains(&max),
        "{MAX_VAR} must be between 1 and {SCHEDULED_MESSAGES_CEILING}"
    );
    Ok(max)
}

pub fn max_from_env() -> anyhow::Result<u32> {
    parse_max(&std::env::var(MAX_VAR).unwrap_or_default())
}

fn now() -> i64 {
    now_secs()
}

fn unprefixed(raw: &str) -> (&str, bool) {
    match strip_silent_prefix(raw) {
        Some(rest) => (rest, true),
        None => (raw, false),
    }
}

fn refusal(code: i32, message: &str) -> AppError {
    AppError::Proto(ProtoError::new(code, message))
}

fn present_scheduled(state: &AppState, stored: &StoredScheduled) -> ScheduledMessage {
    ScheduledMessage {
        id: stored.id,
        guild_id: stored.guild_id,
        channel_id: stored.channel_id,
        dm_id: stored.dm_id,
        content: stored.content.clone(),
        attachments: stored
            .attachments
            .iter()
            .map(|file| present(state, UrlScope::Private, file))
            .collect(),
        reply_to: stored.reply_to,
        mention_replied_user: stored.mention_replied,
        silent: stored.silent,
        send_at: stored.send_at,
        status: stored.status,
        failure: stored.failure,
        message_id: stored.message_id,
        created_at: stored.created_at,
        updated_at: stored.updated_at,
    }
}

fn announce<T: serde::Serialize>(state: &AppState, user_id: UserId, event: &str, data: &T) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        event,
        GatewayEvent::payload(data),
    ));
}

fn announce_change(state: &AppState, stored: &StoredScheduled) -> ScheduledMessage {
    let shown = present_scheduled(state, stored);
    announce(state, stored.author_id, SCHEDULED_MESSAGE_UPDATE, &shown);
    shown
}

async fn forget_files(state: &AppState, names: &[String]) {
    if !names.is_empty() {
        local_fs::remove_all(&state.config.attachment_dir, names).await;
    }
}

struct Target {
    guild_id: Option<GuildId>,
    channel_id: Option<ChannelId>,
    dm_id: Option<ChannelId>,
}

async fn checked_target(
    state: &AppState,
    user_id: UserId,
    channel_id: Option<ChannelId>,
    dm_id: Option<ChannelId>,
    reply_to: Option<MessageId>,
    with_files: bool,
) -> AppResult<Target> {
    match (channel_id, dm_id) {
        (Some(channel_id), None) => {
            let access = channel_access(state, channel_id.as_u64(), user_id).await?;
            if access.channel.kind.holds_posts() {
                return Err(AppError::BadRequest(FORUM_DIRECT_MESSAGE.into()));
            }
            if !access.channel.kind.has_text_chat() {
                return Err(AppError::BadRequest(NO_TEXT_CHANNEL.into()));
            }
            access.require(Permissions::SEND_MESSAGES)?;
            if with_files {
                access.require(Permissions::ATTACH_FILES)?;
            }
            if let Some(reply_to) = reply_to {
                messages::get(&state.db.pool, reply_to)
                    .await?
                    .filter(|target| {
                        target.channel_id == access.channel.id && target.thread_id.is_none()
                    })
                    .ok_or_else(|| {
                        AppError::BadRequest(
                            "reply_to must reference a message of the same channel".into(),
                        )
                    })?;
            }
            Ok(Target {
                guild_id: Some(access.channel.guild_id),
                channel_id: Some(access.channel.id),
                dm_id: None,
            })
        }
        (None, Some(dm_id)) => {
            let channel = writable_channel(state, dm_id.as_u64(), user_id).await?;
            if channel.is_encrypted {
                return Err(refusal(SCHEDULED_SECRET_CODE, SCHEDULED_SECRET));
            }
            if let Some(reply_to) = reply_to {
                dms::get_message(&state.db.pool, reply_to)
                    .await?
                    .filter(|target| target.dm_id == channel.id && target.group_event.is_none())
                    .ok_or_else(|| {
                        AppError::BadRequest(
                            "reply_to must reference a message of the same conversation".into(),
                        )
                    })?;
            }
            Ok(Target {
                guild_id: None,
                channel_id: None,
                dm_id: Some(channel.id),
            })
        }
        _ => Err(AppError::BadRequest(ONE_TARGET.into())),
    }
}

fn checked_time(send_at: i64, at: i64) -> AppResult<()> {
    if send_window(send_at, at) {
        Ok(())
    } else {
        Err(refusal(SCHEDULED_WINDOW_CODE, SCHEDULED_WINDOW))
    }
}

fn throttle(state: &AppState, user_id: UserId) -> AppResult<()> {
    state.throttle(&format!("scheduled:{user_id}"), CHANGE_LIMIT, CHANGE_WINDOW)
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<ScheduledMessage>>> {
    let stored = scheduled::list(&state.db.pool, user.id).await?;
    Ok(Json(
        stored
            .iter()
            .map(|entry| present_scheduled(&state, entry))
            .collect(),
    ))
}

pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(scheduled_id): Path<u64>,
) -> AppResult<Json<ScheduledMessage>> {
    let stored = scheduled::get(
        &state.db.pool,
        user.id,
        ScheduledMessageId::from_u64(scheduled_id),
    )
    .await?
    .ok_or(AppError::NotFound)?;
    Ok(Json(present_scheduled(&state, &stored)))
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateScheduledMessageRequest>,
) -> AppResult<Json<ScheduledMessage>> {
    throttle(&state, user.id)?;
    let at = now();
    checked_time(body.send_at, at)?;
    let attachment_ids = validated_attachments(&body.attachment_ids)?;
    let (raw, prefixed) = unprefixed(&body.content);
    let content = validated_content(raw, attachment_ids.len())?;
    let target = checked_target(
        &state,
        user.id,
        body.channel_id,
        body.dm_id,
        body.reply_to,
        !attachment_ids.is_empty(),
    )
    .await?;
    let id = state.next_id().await;
    let draft = NewScheduled {
        id,
        author_id: user.id,
        guild_id: target.guild_id,
        channel_id: target.channel_id,
        dm_id: target.dm_id,
        content: &content,
        attachment_ids: &attachment_ids,
        reply_to: body.reply_to,
        mention_replied: body.mention_replied_user,
        silent: body.silent || prefixed,
        send_at: body.send_at,
        now: at,
    };
    let created = match scheduled::create(
        &state.db.pool,
        &draft,
        i64::from(state.scheduled_messages_max),
    )
    .await?
    {
        CreateOutcome::Created(created) => created,
        CreateOutcome::Full => return Err(refusal(SCHEDULED_LIMIT_CODE, SCHEDULED_LIMIT)),
        CreateOutcome::ForeignAttachment => {
            return Err(AppError::BadRequest(FOREIGN_ATTACHMENT.into()))
        }
    };
    let shown = present_scheduled(&state, &created);
    announce(&state, user.id, SCHEDULED_MESSAGE_CREATE, &shown);
    Ok(Json(shown))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(scheduled_id): Path<u64>,
    Json(body): Json<UpdateScheduledMessageRequest>,
) -> AppResult<Json<ScheduledMessage>> {
    if body.is_empty() {
        return Err(AppError::BadRequest(NOTHING_TO_CHANGE.into()));
    }
    throttle(&state, user.id)?;
    let at = now();
    if let Some(send_at) = body.send_at {
        checked_time(send_at, at)?;
    }
    let id = ScheduledMessageId::from_u64(scheduled_id);
    let current = scheduled::get(&state.db.pool, user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    if current.status != ScheduledStatus::Pending {
        return Err(refusal(SCHEDULED_SETTLED_CODE, SCHEDULED_SETTLED));
    }
    let attachment_ids = match &body.attachment_ids {
        Some(requested) => validated_attachments(requested)?,
        None => current.attachment_ids(),
    };
    let (raw, prefixed) = unprefixed(body.content.as_deref().unwrap_or(&current.content));
    let content = validated_content(raw, attachment_ids.len())?;
    checked_target(
        &state,
        user.id,
        current.channel_id,
        current.dm_id,
        None,
        !attachment_ids.is_empty(),
    )
    .await?;
    let changes = Changes {
        content: body.content.as_ref().map(|_| content.as_str()),
        attachment_ids: body
            .attachment_ids
            .as_ref()
            .map(|_| attachment_ids.as_slice()),
        silent: if prefixed { Some(true) } else { body.silent },
        send_at: body.send_at,
        now: at,
    };
    match scheduled::update(&state.db.pool, user.id, id, &changes).await? {
        UpdateOutcome::Updated { scheduled, removed } => {
            forget_files(&state, &removed).await;
            Ok(Json(announce_change(&state, &scheduled)))
        }
        UpdateOutcome::Missing => Err(AppError::NotFound),
        UpdateOutcome::Settled => Err(refusal(SCHEDULED_SETTLED_CODE, SCHEDULED_SETTLED)),
        UpdateOutcome::ForeignAttachment => Err(AppError::BadRequest(FOREIGN_ATTACHMENT.into())),
    }
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(scheduled_id): Path<u64>,
) -> AppResult<Response> {
    throttle(&state, user.id)?;
    let id = ScheduledMessageId::from_u64(scheduled_id);
    match scheduled::cancel(&state.db.pool, user.id, id, now()).await? {
        CancelOutcome::Canceled { scheduled, removed } => {
            forget_files(&state, &removed).await;
            Ok(Json(announce_change(&state, &scheduled)).into_response())
        }
        CancelOutcome::Removed(gone) => {
            announce(
                &state,
                user.id,
                SCHEDULED_MESSAGE_DELETE,
                &ScheduledMessageDeleteEvent { id: gone.id },
            );
            Ok(StatusCode::NO_CONTENT.into_response())
        }
        CancelOutcome::Missing => Err(AppError::NotFound),
        CancelOutcome::Settled => Err(refusal(SCHEDULED_SETTLED_CODE, SCHEDULED_SETTLED)),
    }
}

pub async fn send_now(
    State(state): State<AppState>,
    user: AuthUser,
    Path(scheduled_id): Path<u64>,
) -> AppResult<Json<ScheduledMessage>> {
    throttle(&state, user.id)?;
    let at = now();
    let id = ScheduledMessageId::from_u64(scheduled_id);
    let claimed = match scheduled::claim_one(&state.db.pool, user.id, id, at).await? {
        Ok(claimed) => claimed,
        Err(true) => return Err(refusal(SCHEDULED_SETTLED_CODE, SCHEDULED_SETTLED)),
        Err(false) => return Err(AppError::NotFound),
    };
    let settled = dispatch(&state, claimed, at, false).await?;
    Ok(Json(present_scheduled(&state, &settled)))
}

enum Outcome {
    Retry(u64),
    Failed(ScheduledFailure),
}

fn classify(error: AppError, direct: bool) -> Outcome {
    let refused = if direct {
        ScheduledFailure::DmRefused
    } else {
        ScheduledFailure::Permission
    };
    match error {
        AppError::Slowmode(wait) => Outcome::Retry(wait.max(1)),
        AppError::NotFound => Outcome::Failed(ScheduledFailure::Unavailable),
        AppError::Forbidden | AppError::Unauthorized => Outcome::Failed(refused),
        AppError::TimedOut(_) => Outcome::Failed(ScheduledFailure::TimedOut),
        AppError::Refused(problem) | AppError::Proto(problem) => {
            Outcome::Failed(match problem.code {
                SCREENING_REQUIRED_CODE => ScheduledFailure::Screening,
                AUTOMOD_BLOCKED_CODE | rcord_proto::automod::AUTOMOD_AI_HELD_CODE => {
                    ScheduledFailure::Automod
                }
                TIMED_OUT_CODE => ScheduledFailure::TimedOut,
                E2EE_PLAINTEXT_REFUSED_CODE | E2EE_KEY_CODE | SCHEDULED_SECRET_CODE => {
                    ScheduledFailure::Secret
                }
                rcord_proto::automod::NEWCOMER_HOLD_CODE | rcord_proto::error::FORBIDDEN_CODE => {
                    refused
                }
                rcord_proto::application::BOT_DM_BLOCKED_CODE => ScheduledFailure::DmRefused,
                _ => ScheduledFailure::Invalid,
            })
        }
        AppError::BadRequest(_)
        | AppError::PayloadTooLarge
        | AppError::StorageFull(_)
        | AppError::TooManyRequests => Outcome::Failed(ScheduledFailure::Invalid),
        other => {
            warn!(error = %other, "a scheduled message could not be sent");
            Outcome::Failed(ScheduledFailure::Internal)
        }
    }
}

async fn kept_reply(
    state: &AppState,
    reply_to: Option<MessageId>,
    channel_id: Option<ChannelId>,
    dm_id: Option<ChannelId>,
) -> AppResult<Option<MessageId>> {
    let Some(reply_to) = reply_to else {
        return Ok(None);
    };
    let pool = &state.db.pool;
    let kept = match (channel_id, dm_id) {
        (Some(channel_id), _) => {
            messages::get(pool, reply_to)
                .await?
                .is_some_and(|target| target.channel_id == channel_id && target.thread_id.is_none())
                || messages::removed_in(pool, reply_to, channel_id, None).await?
        }
        (None, Some(dm_id)) => {
            dms::get_message(pool, reply_to)
                .await?
                .is_some_and(|target| target.dm_id == dm_id)
                || dms::removed_in(pool, reply_to, dm_id).await?
        }
        (None, None) => false,
    };
    Ok(kept.then_some(reply_to))
}

async fn author_active(state: &AppState, author_id: UserId) -> AppResult<bool> {
    Ok(instance::account(&state.db.pool, author_id)
        .await?
        .is_some_and(|flags| !flags.is_disabled && !flags.deleted))
}

async fn send(
    state: &AppState,
    row: &StoredScheduled,
    attachment_ids: Vec<AttachmentId>,
) -> Result<MessageId, Outcome> {
    if !author_active(state, row.author_id)
        .await
        .map_err(|error| classify(error, row.dm_id.is_some()))?
    {
        return Err(Outcome::Failed(ScheduledFailure::Suspended));
    }
    let reply_to = kept_reply(state, row.reply_to, row.channel_id, row.dm_id)
        .await
        .map_err(|error| classify(error, row.dm_id.is_some()))?;
    match (row.channel_id, row.dm_id) {
        (Some(channel_id), _) => {
            let access = channel_access(state, channel_id.as_u64(), row.author_id)
                .await
                .map_err(|error| classify(error, false))?;
            if access.channel.kind.holds_posts() || !access.channel.kind.has_text_chat() {
                return Err(Outcome::Failed(ScheduledFailure::Unavailable));
            }
            let body = CreateMessageRequest {
                content: row.content.clone(),
                attachment_ids,
                reply_to,
                mention_replied_user: row.mention_replied,
                silent: row.silent,
                ..CreateMessageRequest::default()
            };
            post_with(
                state,
                row.author_id,
                access,
                body,
                None,
                None,
                ReplyRule::KeepRemoved,
            )
            .await
            .map(|message| message.id)
            .map_err(|error| classify(error, false))
        }
        (None, Some(dm_id)) => {
            let channel = dms::get(&state.db.pool, dm_id)
                .await
                .map_err(|error| classify(error.into(), true))?
                .ok_or(Outcome::Failed(ScheduledFailure::Unavailable))?;
            if channel.is_encrypted {
                return Err(Outcome::Failed(ScheduledFailure::Secret));
            }
            let body = CreateDmMessageRequest {
                content: row.content.clone(),
                attachment_ids,
                reply_to,
                mention_replied_user: row.mention_replied,
                silent: row.silent,
                ..CreateDmMessageRequest::default()
            };
            let caller = Caller {
                id: row.author_id,
                application_id: None,
            };
            deliver_with(
                state,
                &caller,
                dm_id.as_u64(),
                body,
                None,
                ReplyRule::KeepRemoved,
            )
            .await
            .map(|message| message.id)
            .map_err(|error| classify(error, true))
        }
        (None, None) => Err(Outcome::Failed(ScheduledFailure::Unavailable)),
    }
}

async fn settle_failure(
    state: &AppState,
    row: &StoredScheduled,
    released: &[AttachmentId],
    failure: ScheduledFailure,
    at: i64,
) -> AppResult<StoredScheduled> {
    let pool = &state.db.pool;
    let freed = attachments::discard_unsent(pool, row.author_id, released).await?;
    forget_files(state, &freed).await;
    match scheduled::settle_failed(pool, row.id, failure, at).await? {
        Some(Failed { scheduled, removed }) => {
            forget_files(state, &removed).await;
            announce_change(state, &scheduled);
            Ok(scheduled)
        }
        None => scheduled::get(pool, row.author_id, row.id)
            .await?
            .ok_or(AppError::NotFound),
    }
}

async fn dispatch(
    state: &AppState,
    row: StoredScheduled,
    at: i64,
    deadline_bound: bool,
) -> AppResult<StoredScheduled> {
    let pool = &state.db.pool;
    let released = scheduled::release_for_send(pool, row.id).await?;
    match send(state, &row, released.clone()).await {
        Ok(message_id) => {
            let sent = scheduled::settle_sent(pool, row.id, message_id, now())
                .await?
                .ok_or(AppError::NotFound)?;
            announce_change(state, &sent);
            Ok(sent)
        }
        Err(Outcome::Retry(wait)) => {
            let seconds = i64::try_from(wait).unwrap_or(i64::MAX);
            let retry_at = if deadline_bound {
                Some(at.saturating_add(seconds))
            } else {
                row.retry_at
            };
            let within = !deadline_bound
                || retry_at.is_some_and(|retry| {
                    retry <= row.send_at.saturating_add(SCHEDULED_LATE_GRACE_SECS)
                });
            if within && scheduled::reserve_again(pool, row.id, row.author_id, &released).await? {
                let postponed = scheduled::postpone(pool, row.id, retry_at, at)
                    .await?
                    .ok_or(AppError::NotFound)?;
                announce_change(state, &postponed);
                if deadline_bound {
                    return Ok(postponed);
                }
                return Err(AppError::Slowmode(wait));
            }
            settle_failure(state, &row, &released, ScheduledFailure::Slowmode, at).await
        }
        Err(Outcome::Failed(failure)) => settle_failure(state, &row, &released, failure, at).await,
    }
}

async fn announce_failures(state: &AppState, failed: Vec<Failed>) -> usize {
    let count = failed.len();
    for Failed { scheduled, removed } in failed {
        forget_files(state, &removed).await;
        announce_change(state, &scheduled);
    }
    count
}

fn by_author(claimed: Vec<StoredScheduled>) -> Vec<Vec<StoredScheduled>> {
    let mut queues: Vec<Vec<StoredScheduled>> = Vec::new();
    for row in claimed {
        match queues.iter_mut().find(|queue| {
            queue
                .first()
                .is_some_and(|first| first.author_id == row.author_id)
        }) {
            Some(queue) => queue.push(row),
            None => queues.push(vec![row]),
        }
    }
    queues
}

pub async fn fire_due(state: &AppState, at: i64) -> anyhow::Result<usize> {
    let pool = &state.db.pool;
    let mut handled = 0;
    let stale = scheduled::fail_interrupted(pool, at - STALE_SENDING_SECS, at, BATCH).await?;
    handled += announce_failures(state, stale).await;
    loop {
        let missed = scheduled::fail_missed(pool, at, BATCH).await?;
        let batch = missed.len();
        handled += announce_failures(state, missed).await;
        if (batch as i64) < BATCH {
            break;
        }
    }
    loop {
        let claimed = scheduled::claim_due(pool, at, BATCH).await?;
        let batch = claimed.len();
        stream::iter(by_author(claimed))
            .for_each_concurrent(AUTHORS_AT_ONCE, |rows| async move {
                for row in rows {
                    let id = row.id;
                    if let Err(error) = dispatch(state, row, at, true).await {
                        warn!(%error, scheduled = %id, "a scheduled message could not be settled");
                    }
                }
            })
            .await;
        handled += batch;
        if (batch as i64) < BATCH {
            break;
        }
    }
    Ok(handled)
}

pub async fn recover(state: &AppState, at: i64) -> anyhow::Result<usize> {
    let mut handled = 0;
    loop {
        let interrupted =
            scheduled::fail_interrupted(&state.db.pool, at.saturating_add(1), at, BATCH).await?;
        let batch = interrupted.len();
        handled += announce_failures(state, interrupted).await;
        if (batch as i64) < BATCH {
            return Ok(handled);
        }
    }
}

pub async fn purge(state: &AppState, at: i64) -> anyhow::Result<u64> {
    Ok(scheduled::purge_settled(
        &state.db.pool,
        at - SCHEDULED_HISTORY_KEEP_SECS,
        at - FAILED_KEEP_SECS,
    )
    .await?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_reads_from_the_environment_and_stays_bounded() {
        assert_eq!(
            parse_max("").expect("default"),
            SCHEDULED_MESSAGES_DEFAULT_MAX
        );
        assert_eq!(parse_max(" 40 ").expect("forty"), 40);
        assert!(parse_max("0").is_err());
        assert!(parse_max("101").is_err());
        assert!(parse_max("beaucoup").is_err());
    }

    #[test]
    fn refusals_become_clear_failure_reasons() {
        let reason = |error: AppError, direct: bool| match classify(error, direct) {
            Outcome::Failed(failure) => Some(failure),
            Outcome::Retry(_) => None,
        };
        assert_eq!(
            reason(AppError::NotFound, false),
            Some(ScheduledFailure::Unavailable)
        );
        assert_eq!(
            reason(AppError::Forbidden, false),
            Some(ScheduledFailure::Permission)
        );
        assert_eq!(
            reason(AppError::Forbidden, true),
            Some(ScheduledFailure::DmRefused)
        );
        assert_eq!(
            reason(AppError::TimedOut(9), false),
            Some(ScheduledFailure::TimedOut)
        );
        assert_eq!(
            reason(
                AppError::Refused(ProtoError::new(SCREENING_REQUIRED_CODE, "screening")),
                false
            ),
            Some(ScheduledFailure::Screening)
        );
        assert_eq!(
            reason(
                AppError::Proto(ProtoError::new(AUTOMOD_BLOCKED_CODE, "blocked")),
                false
            ),
            Some(ScheduledFailure::Automod)
        );
        assert_eq!(
            reason(AppError::BadRequest("x".into()), false),
            Some(ScheduledFailure::Invalid)
        );
        assert!(matches!(
            classify(AppError::Slowmode(7), false),
            Outcome::Retry(7)
        ));
    }
}
