use super::dms::{dm_message, recipient_channel};
use super::messages::{channel_message, now_secs};
use super::roles::channel_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use rcord_db::repos::reminders::{self, InsertOutcome};
use rcord_db::repos::{dms, messages, roles};
use rcord_proto::error::{ProtoError, REMINDER_NOTE_ON_A_SECRET, REMINDER_NOTE_ON_A_SECRET_CODE};
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::reminder::{
    reminder_excerpt, reminder_note, reminder_time_issue, CreateReminderRequest, Reminder,
    ReminderDeleteEvent, ReminderId, ReminderPreview, REMINDERS_ACTIVE_MAX, REMINDER_CREATE,
    REMINDER_DELETE,
};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const CHANGE_LIMIT: u32 = 30;
const CHANGE_WINDOW: Duration = Duration::from_secs(60);
const THREAD_REMINDER: &str = "reminders are not available for thread messages";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/reminders", get(list).post(create))
        .route("/users/@me/reminders/{reminder_id}", delete(remove))
}

fn announce<T: serde::Serialize>(state: &AppState, user_id: UserId, event: &str, data: &T) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        event,
        GatewayEvent::payload(data),
    ));
}

fn preview_of(author_id: UserId, content: &str) -> ReminderPreview {
    ReminderPreview {
        author_id,
        excerpt: reminder_excerpt(content),
    }
}

fn masked_preview(message: &rcord_proto::rest::Message) -> ReminderPreview {
    preview_of(
        message.author_id,
        &crate::push::masked(&message.content, message.spoiler),
    )
}

struct Target {
    guild_id: Option<GuildId>,
    channel_id: Option<ChannelId>,
    dm_id: Option<ChannelId>,
    preview: ReminderPreview,
}

async fn target_of(
    state: &AppState,
    user_id: UserId,
    body: &CreateReminderRequest,
) -> AppResult<Target> {
    match (body.channel_id, body.dm_id) {
        (Some(channel_id), None) => {
            let access = channel_access(state, channel_id.as_u64(), user_id).await?;
            let message = channel_message(state, &access.channel, body.message_id.as_u64()).await?;
            if message.thread_id.is_some() {
                return Err(AppError::BadRequest(THREAD_REMINDER.into()));
            }
            Ok(Target {
                guild_id: Some(access.channel.guild_id),
                channel_id: Some(access.channel.id),
                dm_id: None,
                preview: masked_preview(&message),
            })
        }
        (None, Some(dm_id)) => {
            let channel = recipient_channel(state, dm_id.as_u64(), user_id).await?;
            let message = dm_message(state, &channel, body.message_id.as_u64()).await?;
            Ok(Target {
                guild_id: None,
                channel_id: None,
                dm_id: Some(channel.id),
                preview: preview_of(message.author_id, &message.content),
            })
        }
        _ => Err(AppError::BadRequest(
            "name exactly one of channel_id and dm_id".into(),
        )),
    }
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateReminderRequest>,
) -> AppResult<Json<Reminder>> {
    state.throttle(
        &format!("reminder:{}", user.id),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )?;
    let note =
        reminder_note(body.note.as_deref()).map_err(|issue| AppError::BadRequest(issue.into()))?;
    let now = now_secs();
    if let Some(issue) = reminder_time_issue(now, body.remind_at) {
        return Err(AppError::BadRequest(issue.into()));
    }
    let target = target_of(&state, user.id, &body).await?;
    let draft = Reminder {
        id: state.next_id().await,
        guild_id: target.guild_id,
        channel_id: target.channel_id,
        dm_id: target.dm_id,
        message_id: body.message_id,
        note,
        remind_at: body.remind_at,
        fired: false,
        created_at: now,
        preview: None,
    };
    match reminders::insert(&state.db.pool, user.id, &draft).await? {
        InsertOutcome::Full => Err(AppError::BadRequest(format!(
            "no more than {REMINDERS_ACTIVE_MAX} reminders can be pending"
        ))),
        InsertOutcome::NoteOnASecret => Err(AppError::Proto(ProtoError::new(
            REMINDER_NOTE_ON_A_SECRET_CODE,
            REMINDER_NOTE_ON_A_SECRET,
        ))),
        InsertOutcome::Created(stored) => {
            let reminder = Reminder {
                preview: Some(target.preview),
                ..stored
            };
            announce(&state, user.id, REMINDER_CREATE, &reminder);
            Ok(Json(reminder))
        }
    }
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(reminder_id): Path<u64>,
) -> AppResult<&'static str> {
    state.throttle(
        &format!("reminder:{}", user.id),
        CHANGE_LIMIT,
        CHANGE_WINDOW,
    )?;
    let removed = reminders::delete(&state.db.pool, user.id, ReminderId::from_u64(reminder_id))
        .await?
        .ok_or(AppError::NotFound)?;
    announce(
        &state,
        user.id,
        REMINDER_DELETE,
        &ReminderDeleteEvent {
            id: removed.id,
            message_id: removed.message_id,
        },
    );
    Ok("ok")
}

pub async fn visible(state: &AppState, user_id: UserId) -> AppResult<Vec<Reminder>> {
    let pool = &state.db.pool;
    let stored = reminders::list(pool, user_id).await?;
    if stored.is_empty() {
        return Ok(stored);
    }
    let conversations: HashSet<ChannelId> = dms::conversation_ids(pool, user_id)
        .await?
        .into_iter()
        .collect();
    let mut channels: HashMap<GuildId, Vec<ChannelId>> = HashMap::new();
    let mut allowed: HashSet<MessageId> = HashSet::new();
    let mut in_channels: Vec<MessageId> = Vec::new();
    let mut in_dms: Vec<MessageId> = Vec::new();
    for reminder in &stored {
        let open = match (reminder.guild_id, reminder.channel_id, reminder.dm_id) {
            (Some(guild_id), Some(channel_id), None) => {
                let seen = match channels.entry(guild_id) {
                    Entry::Occupied(known) => known.into_mut(),
                    Entry::Vacant(slot) => slot.insert(
                        roles::visible_channel_ids(pool, guild_id, user_id)
                            .await?
                            .unwrap_or_default(),
                    ),
                };
                let open = seen.contains(&channel_id);
                if open {
                    in_channels.push(reminder.message_id);
                }
                open
            }
            (None, None, Some(dm_id)) => {
                let open = conversations.contains(&dm_id);
                if open {
                    in_dms.push(reminder.message_id);
                }
                open
            }
            _ => false,
        };
        if open {
            allowed.insert(reminder.message_id);
        }
    }
    let mut previews: HashMap<MessageId, ReminderPreview> = HashMap::new();
    for message in messages::by_ids(pool, &in_channels).await? {
        previews.insert(message.id, masked_preview(&message));
    }
    for message in dms::messages_by_ids(pool, &in_dms).await? {
        previews.insert(message.id, preview_of(message.author_id, &message.content));
    }
    Ok(stored
        .into_iter()
        .map(|reminder| {
            let preview = allowed
                .contains(&reminder.message_id)
                .then(|| previews.get(&reminder.message_id).cloned())
                .flatten();
            Reminder {
                preview,
                ..reminder
            }
        })
        .collect())
}

pub async fn list(State(state): State<AppState>, user: AuthUser) -> AppResult<Json<Vec<Reminder>>> {
    Ok(Json(visible(&state, user.id).await?))
}
