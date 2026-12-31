use super::messages::{channel_message, history_window, hydrate, post, SEND_LIMIT, SEND_WINDOW};
use super::moderation::require_participation;
use super::roles::{channel_access, ChannelAccess};
use crate::auth::Caller;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{get, post as post_route};
use axum::{Json, Router};
use rcord_db::repos::threads::CreateOutcome;
use rcord_db::repos::{forums, messages, threads};
use rcord_proto::forum::{UpdateForumPostRequest, FORUM_POST_LOCKED, FORUM_POST_LOCKED_CODE};
use rcord_proto::ids::{ThreadId, UserId};
use rcord_proto::rest::{
    AroundMessagesQuery, ChannelType, CreateMessageRequest, HistoryWindow, Message,
};
use rcord_proto::thread::{
    CreateThreadRequest, Thread, ThreadsQuery, UpdateThreadRequest, THREADS_PER_CHANNEL_MAX,
    THREAD_ARCHIVED, THREAD_ARCHIVED_CODE, THREAD_CREATE, THREAD_NAME_MAX_CHARS, THREAD_UPDATE,
};
use rcord_proto::{Permissions, ProtoError};
use std::time::Duration;

const CREATE_LIMIT: u32 = 10;
const CREATE_WINDOW: Duration = Duration::from_secs(60);
const CHANGE_LIMIT: u32 = 30;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/channels/{channel_id}/messages/{message_id}/threads",
            post_route(create),
        )
        .route("/channels/{channel_id}/threads", get(list))
        .route("/threads/{thread_id}", get(show).patch(update))
        .route("/threads/{thread_id}/messages", get(history).post(send))
}

pub(super) fn validated_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    let printable = name.chars().all(|c| !c.is_control());
    if (1..=THREAD_NAME_MAX_CHARS).contains(&name.chars().count()) && printable {
        Ok(name.to_string())
    } else {
        Err(AppError::BadRequest(format!(
            "name must contain between 1 and {THREAD_NAME_MAX_CHARS} printable characters"
        )))
    }
}

pub(super) fn announce(state: &AppState, event: &str, thread: &Thread) {
    let _ = state.events.send(GatewayEvent::channel(
        thread.guild_id,
        thread.parent_channel_id,
        event,
        GatewayEvent::payload(thread),
    ));
}

pub(super) async fn announce_change(state: &AppState, thread_id: ThreadId) -> AppResult<()> {
    if forums::post(&state.db.pool, thread_id).await?.is_some() {
        return super::forums::announce_post_change(state, thread_id).await;
    }
    if let Some(thread) = threads::get(&state.db.pool, thread_id).await? {
        announce(state, THREAD_UPDATE, &thread);
    }
    Ok(())
}

async fn thread_access(
    state: &AppState,
    thread_id: u64,
    user_id: UserId,
) -> AppResult<(Thread, ChannelAccess)> {
    let thread = threads::get(&state.db.pool, ThreadId::from_u64(thread_id))
        .await?
        .ok_or(AppError::NotFound)?;
    let access = channel_access(state, thread.parent_channel_id.as_u64(), user_id).await?;
    Ok((thread, access))
}

async fn screen_name(
    state: &AppState,
    access: &ChannelAccess,
    user_id: UserId,
    name: &str,
    posted: bool,
) -> AppResult<()> {
    super::automod::screen(
        state,
        super::automod::Screening {
            channel: &access.channel,
            author: user_id,
            granted: access.granted,
            content: name,
            mentions: 0,
            posted,
            spoiler: false,
            written: None,
            files: &[],
        },
    )
    .await
    .map(|_| ())
}

fn may_manage(thread: &Thread, access: &ChannelAccess, user_id: UserId) -> bool {
    thread.creator_id == user_id || access.granted.grants(Permissions::MANAGE_CHANNELS)
}

pub async fn create(
    State(state): State<AppState>,
    user: Caller,
    Path((channel_id, message_id)): Path<(u64, u64)>,
    Json(body): Json<CreateThreadRequest>,
) -> AppResult<Json<Thread>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    access.require(Permissions::SEND_MESSAGES)?;
    if access.channel.kind != ChannelType::Text {
        return Err(AppError::BadRequest(
            "threads can only be started in text channels".into(),
        ));
    }
    require_participation(&state, access.channel.guild_id, user.id).await?;
    let name = validated_name(&body.name)?;
    let starter = channel_message(&state, &access.channel, message_id).await?;
    if starter.thread_id.is_some() {
        return Err(AppError::BadRequest(
            "a message of a thread cannot start another thread".into(),
        ));
    }
    let apart = super::automod::rewritten(&starter.content, &name);
    screen_name(&state, &access, user.id, &name, apart).await?;
    state.throttle(
        &format!("thread-create:{}", user.id),
        CREATE_LIMIT,
        CREATE_WINDOW,
    )?;
    let thread = Thread {
        id: state.next_id().await,
        guild_id: access.channel.guild_id,
        parent_channel_id: access.channel.id,
        starter_message_id: Some(starter.id),
        creator_id: user.id,
        name,
        archived: false,
        message_count: 0,
        last_message_id: None,
        created_at: i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX),
    };
    match threads::create(&state.db.pool, &thread).await? {
        CreateOutcome::Created => {
            announce(&state, THREAD_CREATE, &thread);
            Ok(Json(thread))
        }
        CreateOutcome::StarterTaken(_) => Err(AppError::BadRequest(
            "this message already has a thread".into(),
        )),
        CreateOutcome::StarterMissing => Err(AppError::NotFound),
        CreateOutcome::LimitReached => Err(AppError::BadRequest(format!(
            "a channel cannot hold more than {THREADS_PER_CHANNEL_MAX} threads"
        ))),
    }
}

pub async fn list(
    State(state): State<AppState>,
    user: Caller,
    Path(channel_id): Path<u64>,
    Query(query): Query<ThreadsQuery>,
) -> AppResult<Json<Vec<Thread>>> {
    let access = channel_access(&state, channel_id, user.id).await?;
    Ok(Json(
        threads::list(&state.db.pool, access.channel.id, query.archived).await?,
    ))
}

pub async fn show(
    State(state): State<AppState>,
    user: Caller,
    Path(thread_id): Path<u64>,
) -> AppResult<Json<Thread>> {
    let (thread, _) = thread_access(&state, thread_id, user.id).await?;
    Ok(Json(thread))
}

pub async fn update(
    State(state): State<AppState>,
    user: Caller,
    Path(thread_id): Path<u64>,
    Json(body): Json<UpdateThreadRequest>,
) -> AppResult<Json<Thread>> {
    if body.is_empty() {
        return Err(AppError::BadRequest("name or archived is required".into()));
    }
    let (thread, access) = thread_access(&state, thread_id, user.id).await?;
    access.participate()?;
    if let Some(post) = forums::post(&state.db.pool, thread.id).await? {
        let request = UpdateForumPostRequest {
            title: body.name,
            archived: body.archived,
            ..UpdateForumPostRequest::default()
        };
        let updated =
            super::forums::apply_post_update(&state, user.id, &access, post, request).await?;
        return Ok(Json(updated.thread));
    }
    if !may_manage(&thread, &access, user.id) {
        return Err(AppError::Forbidden);
    }
    let name = body.name.as_deref().map(validated_name).transpose()?;
    if let Some(name) = name.as_deref().filter(|name| *name != thread.name) {
        screen_name(&state, &access, user.id, name, false).await?;
    }
    state.throttle(
        &format!("thread-change:{}", user.id),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )?;
    let renamed = name.as_ref().is_some_and(|name| *name != thread.name);
    let moved = body
        .archived
        .is_some_and(|archived| archived != thread.archived);
    if !renamed && !moved {
        return Ok(Json(thread));
    }
    if !threads::update(&state.db.pool, thread.id, name.as_deref(), body.archived).await? {
        return Err(AppError::NotFound);
    }
    let updated = threads::get(&state.db.pool, thread.id)
        .await?
        .ok_or(AppError::NotFound)?;
    announce(&state, THREAD_UPDATE, &updated);
    Ok(Json(updated))
}

pub async fn history(
    State(state): State<AppState>,
    user: Caller,
    Path(thread_id): Path<u64>,
    Query(query): Query<AroundMessagesQuery>,
) -> AppResult<Json<Vec<Message>>> {
    let (thread, access) = thread_access(&state, thread_id, user.id).await?;
    let window = history_window(&query)?;
    if let HistoryWindow::Around(anchor) = window {
        let anchored = channel_message(&state, &access.channel, anchor.as_u64()).await?;
        if anchored.thread_id != Some(thread.id) {
            return Err(AppError::NotFound);
        }
    }
    let mut listed =
        messages::thread_history(&state.db.pool, thread.id, window, query.bounded_limit()).await?;
    hydrate(&state, &mut listed, user.id).await?;
    super::messages::redact_for_bot(&state, &user, &mut listed).await?;
    Ok(Json(listed))
}

pub async fn send(
    State(state): State<AppState>,
    user: Caller,
    Path(thread_id): Path<u64>,
    Json(body): Json<CreateMessageRequest>,
) -> AppResult<Json<Message>> {
    state.throttle(&format!("message:{}", user.id), SEND_LIMIT, SEND_WINDOW)?;
    let Writable {
        thread,
        access,
        in_forum,
    } = writable(&state, thread_id, user.id).await?;
    let message = post(&state, user.id, access, body, Some(thread.id)).await?;
    if in_forum {
        let stamp = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
        forums::touch(&state.db.pool, thread.id, stamp).await?;
    }
    announce_change(&state, thread.id).await?;
    Ok(Json(message))
}

pub(super) struct Writable {
    pub thread: Thread,
    pub access: ChannelAccess,
    pub in_forum: bool,
}

pub(super) async fn writable(
    state: &AppState,
    thread_id: u64,
    user_id: UserId,
) -> AppResult<Writable> {
    let (thread, access) = thread_access(state, thread_id, user_id).await?;
    let forum_post = forums::post(&state.db.pool, thread.id).await?;
    match &forum_post {
        Some(post) if post.locked && !access.granted.grants(Permissions::MANAGE_MESSAGES) => {
            return Err(AppError::Proto(ProtoError::new(
                FORUM_POST_LOCKED_CODE,
                FORUM_POST_LOCKED,
            )));
        }
        Some(_) => {}
        None if thread.archived => {
            return Err(AppError::Proto(ProtoError::new(
                THREAD_ARCHIVED_CODE,
                THREAD_ARCHIVED,
            )));
        }
        None => {}
    }
    Ok(Writable {
        in_forum: forum_post.is_some(),
        thread,
        access,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::ids::{ChannelId, GuildId, MessageId};
    use rcord_proto::rest::Channel;

    fn thread(creator: u64) -> Thread {
        Thread {
            id: ThreadId::from_u64(90),
            guild_id: GuildId::from_u64(1),
            parent_channel_id: ChannelId::from_u64(20),
            starter_message_id: Some(MessageId::from_u64(55)),
            creator_id: UserId::from_u64(creator),
            name: "Sortie".into(),
            archived: false,
            message_count: 0,
            last_message_id: None,
            created_at: 5,
        }
    }

    fn access(granted: Permissions) -> ChannelAccess {
        ChannelAccess {
            channel: Channel::new(
                ChannelId::from_u64(20),
                GuildId::from_u64(1),
                "general",
                ChannelType::Text,
                None,
                0,
            ),
            granted,
            restriction: None,
        }
    }

    #[test]
    fn thread_names_are_trimmed_and_bounded() {
        assert_eq!(
            validated_name("  Sortie du week-end ").unwrap(),
            "Sortie du week-end"
        );
        assert_eq!(
            validated_name(&"é".repeat(THREAD_NAME_MAX_CHARS))
                .unwrap()
                .chars()
                .count(),
            THREAD_NAME_MAX_CHARS
        );
        for refused in ["", "   ", "deux\nlignes"] {
            assert!(
                matches!(validated_name(refused), Err(AppError::BadRequest(_))),
                "{refused:?}"
            );
        }
        assert!(matches!(
            validated_name(&"a".repeat(THREAD_NAME_MAX_CHARS + 1)),
            Err(AppError::BadRequest(_))
        ));
    }

    #[test]
    fn a_thread_is_managed_by_its_creator_or_by_channel_managers() {
        let member = Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES;
        assert!(may_manage(&thread(7), &access(member), UserId::from_u64(7)));
        assert!(!may_manage(
            &thread(7),
            &access(member),
            UserId::from_u64(8)
        ));
        assert!(may_manage(
            &thread(7),
            &access(member | Permissions::MANAGE_CHANNELS),
            UserId::from_u64(8)
        ));
        assert!(may_manage(
            &thread(7),
            &access(Permissions::ADMINISTRATOR),
            UserId::from_u64(8)
        ));
    }
}
