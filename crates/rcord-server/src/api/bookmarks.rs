use super::dms::{dm_message, hydrate as hydrate_dm, recipient_channel};
use super::messages::{channel_message, hydrate};
use super::roles::channel_access;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::routing::{delete, get};
use axum::{Json, Router};
use rcord_common::time::unix_now_ms;
use rcord_db::repos::bookmarks::{self, InsertOutcome, SavedPlace, SavedRecord, SavedTarget};
use rcord_db::repos::{dms, messages, roles};
use rcord_proto::bookmark::{
    Bookmark, BookmarkId, BookmarksQuery, CreateBookmarkRequest, SavedItem, BOOKMARKS_MAX,
    BOOKMARK_CREATE, BOOKMARK_DELETE,
};
use rcord_proto::ids::{AttachmentId, ChannelId, GuildId, MessageId, UserId};
use rcord_proto::rest::{Attachment, Message};
use rcord_proto::social::DmMessage;
use std::collections::hash_map::Entry;
use std::collections::HashMap;
use std::time::Duration;

const SAVE_LIMIT: u32 = 30;
const SAVE_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/bookmarks", get(list).post(create))
        .route("/users/@me/bookmarks/{bookmark_id}", delete(remove))
}

fn announce<T: serde::Serialize>(state: &AppState, user_id: UserId, event: &str, data: &T) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        event,
        GatewayEvent::payload(data),
    ));
}

fn require_file(attachments: &[Attachment], attachment_id: Option<AttachmentId>) -> AppResult<()> {
    match attachment_id {
        Some(wanted) if !attachments.iter().any(|file| file.id == wanted) => Err(
            AppError::BadRequest("attachment_id must name a file of this message".into()),
        ),
        _ => Ok(()),
    }
}

async fn saved_item(
    state: &AppState,
    user_id: UserId,
    body: &CreateBookmarkRequest,
) -> AppResult<(SavedTarget, SavedItem)> {
    match (body.channel_id, body.dm_id) {
        (Some(channel_id), None) => {
            let access = channel_access(state, channel_id.as_u64(), user_id).await?;
            let message = channel_message(state, &access.channel, body.message_id.as_u64()).await?;
            let mut listed = vec![message];
            hydrate(state, &mut listed, user_id).await?;
            let message = listed.remove(0);
            require_file(&message.attachments, body.attachment_id)?;
            Ok((
                SavedTarget::Channel(message.id),
                SavedItem::Channel {
                    guild_id: access.channel.guild_id,
                    message,
                },
            ))
        }
        (None, Some(dm_id)) => {
            let channel = recipient_channel(state, dm_id.as_u64(), user_id).await?;
            let message = dm_message(state, &channel, body.message_id.as_u64()).await?;
            let mut listed = vec![message];
            hydrate_dm(state, &mut listed, user_id).await?;
            let message = listed.remove(0);
            require_file(&message.attachments, body.attachment_id)?;
            Ok((SavedTarget::Dm(message.id), SavedItem::Dm { message }))
        }
        _ => Err(AppError::BadRequest(
            "name exactly one of channel_id and dm_id".into(),
        )),
    }
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CreateBookmarkRequest>,
) -> AppResult<Json<Bookmark>> {
    state.throttle(&format!("bookmark:{}", user.id), SAVE_LIMIT, SAVE_WINDOW)?;
    let (target, item) = saved_item(&state, user.id, &body).await?;
    let outcome = bookmarks::insert(
        &state.db.pool,
        state.next_id().await,
        user.id,
        target,
        body.attachment_id,
        i64::try_from(unix_now_ms()).unwrap_or(i64::MAX),
    )
    .await?;
    let (key, created_at, fresh) = match outcome {
        InsertOutcome::Created(key, created_at) => (key, created_at, true),
        InsertOutcome::Existing(key, created_at) => (key, created_at, false),
        InsertOutcome::Full => {
            return Err(AppError::BadRequest(format!(
                "no more than {BOOKMARKS_MAX} messages and files can be saved"
            )))
        }
    };
    let bookmark = Bookmark {
        id: key.id,
        message_id: key.message_id,
        attachment_id: key.attachment_id,
        created_at,
        item,
    };
    if fresh {
        announce(&state, user.id, BOOKMARK_CREATE, &bookmark);
    }
    Ok(Json(bookmark))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(bookmark_id): Path<u64>,
) -> AppResult<&'static str> {
    state.throttle(&format!("bookmark:{}", user.id), SAVE_LIMIT, SAVE_WINDOW)?;
    let key = bookmarks::delete(&state.db.pool, user.id, BookmarkId::from_u64(bookmark_id))
        .await?
        .ok_or(AppError::NotFound)?;
    announce(&state, user.id, BOOKMARK_DELETE, &key);
    Ok("ok")
}

async fn visible_records(
    state: &AppState,
    user_id: UserId,
    query: BookmarksQuery,
) -> AppResult<Vec<SavedRecord>> {
    let limit = query.bounded_limit() as usize;
    let batch_size = limit * 2;
    let mut cursor = query.before;
    let mut kept: Vec<SavedRecord> = Vec::with_capacity(limit);
    let mut visible: HashMap<GuildId, Vec<ChannelId>> = HashMap::new();
    loop {
        let batch = bookmarks::list(&state.db.pool, user_id, cursor, batch_size as i64).await?;
        let exhausted = batch.len() < batch_size;
        cursor = batch.last().map(|record| record.key.id);
        for record in batch {
            let allowed = match record.place {
                SavedPlace::Channel {
                    guild_id,
                    channel_id,
                } => {
                    let channels = match visible.entry(guild_id) {
                        Entry::Occupied(known) => known.into_mut(),
                        Entry::Vacant(slot) => slot.insert(
                            roles::visible_channel_ids(&state.db.pool, guild_id, user_id)
                                .await?
                                .unwrap_or_default(),
                        ),
                    };
                    channels.contains(&channel_id)
                }
                SavedPlace::Dm { .. } => true,
            };
            if allowed {
                kept.push(record);
                if kept.len() == limit {
                    return Ok(kept);
                }
            }
        }
        if exhausted {
            return Ok(kept);
        }
    }
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<BookmarksQuery>,
) -> AppResult<Json<Vec<Bookmark>>> {
    let records = visible_records(&state, user.id, query).await?;
    let mut channel_ids: Vec<MessageId> = Vec::new();
    let mut dm_ids: Vec<MessageId> = Vec::new();
    for record in &records {
        match record.place {
            SavedPlace::Channel { .. } => channel_ids.push(record.key.message_id),
            SavedPlace::Dm { .. } => dm_ids.push(record.key.message_id),
        }
    }
    channel_ids.sort_unstable();
    channel_ids.dedup();
    dm_ids.sort_unstable();
    dm_ids.dedup();
    let mut in_channels = messages::by_ids(&state.db.pool, &channel_ids).await?;
    hydrate(&state, &mut in_channels, user.id).await?;
    let mut in_dms = dms::messages_by_ids(&state.db.pool, &dm_ids).await?;
    hydrate_dm(&state, &mut in_dms, user.id).await?;
    let in_channels: HashMap<MessageId, Message> = in_channels
        .into_iter()
        .map(|message| (message.id, message))
        .collect();
    let in_dms: HashMap<MessageId, DmMessage> = in_dms
        .into_iter()
        .map(|message| (message.id, message))
        .collect();
    let saved = records
        .into_iter()
        .filter_map(|record| {
            let item = match record.place {
                SavedPlace::Channel { guild_id, .. } => SavedItem::Channel {
                    guild_id,
                    message: in_channels.get(&record.key.message_id)?.clone(),
                },
                SavedPlace::Dm { .. } => SavedItem::Dm {
                    message: in_dms.get(&record.key.message_id)?.clone(),
                },
            };
            Some(Bookmark {
                id: record.key.id,
                message_id: record.key.message_id,
                attachment_id: record.key.attachment_id,
                created_at: record.created_at,
                item,
            })
        })
        .collect();
    Ok(Json(saved))
}
