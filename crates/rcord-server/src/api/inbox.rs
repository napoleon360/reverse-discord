use super::dms::hydrate as hydrate_dm;
use super::messages::hydrate;
use super::read_states::{announce, snapshot};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use rcord_db::repos::inbox::{self, ChannelMention, DmMention};
use rcord_db::repos::{close_friends, guilds, preferences, read_states, roles};
use rcord_proto::bookmark::SavedItem;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::inbox::{
    is_pending, InboxAck, InboxAckRequest, InboxMention, InboxPlace, InboxUnread, MentionsPage,
    MentionsQuery, UnreadPage, UnreadQuery, INBOX_UNREAD_MAX,
};
use rcord_proto::preferences::NotificationScope;
use rcord_proto::rest::Message;
use rcord_proto::social::{DmMessage, ReadState};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const READ_LIMIT: u32 = 30;
const READ_WINDOW: Duration = Duration::from_secs(60);
const ACK_LIMIT: u32 = 20;
const ACK_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/users/@me/mentions", get(mentions))
        .route("/users/@me/inbox/unread", get(unread))
        .route("/users/@me/inbox/ack", post(acknowledge))
}

fn place_of(read_state: &ReadState) -> InboxPlace {
    if read_state.guild_id.is_some() {
        InboxPlace::Channel
    } else {
        InboxPlace::Dm
    }
}

fn muted_entry(muted: &HashSet<(NotificationScope, i64)>, read_state: &ReadState) -> bool {
    let id = read_state.channel_id.as_u64() as i64;
    if muted.contains(&(NotificationScope::Global, 0)) {
        return true;
    }
    match read_state.guild_id {
        None => muted.contains(&(NotificationScope::Dm, id)),
        Some(guild_id) => {
            muted.contains(&(NotificationScope::Channel, id))
                || muted.contains(&(NotificationScope::Guild, guild_id.as_u64() as i64))
        }
    }
}

fn unread_page(states: Vec<ReadState>, muted: &HashSet<(NotificationScope, i64)>) -> UnreadPage {
    let mut entries: Vec<InboxUnread> = states
        .into_iter()
        .filter(is_pending)
        .map(|read_state| InboxUnread {
            kind: place_of(&read_state),
            muted: muted_entry(muted, &read_state),
            read_state,
        })
        .collect();
    entries.sort_by_key(|entry| std::cmp::Reverse(entry.read_state.last_message_id));
    let total = u32::try_from(entries.len()).unwrap_or(u32::MAX);
    entries.truncate(INBOX_UNREAD_MAX);
    UnreadPage { entries, total }
}

pub async fn unread(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<UnreadQuery>,
) -> AppResult<Json<UnreadPage>> {
    state.throttle(&format!("inbox:{}", user.id), READ_LIMIT, READ_WINDOW)?;
    let pool = &state.db.pool;
    let states = match query.guild_id {
        Some(guild_id) => {
            let visible = roles::visible_channel_ids(pool, guild_id, user.id)
                .await?
                .ok_or(AppError::NotFound)?;
            read_states::channels(pool, user.id, &visible).await?
        }
        None => snapshot(&state, user.id).await?,
    };
    let now = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    let muted = preferences::muted_scopes(pool, user.id, now).await?;
    Ok(Json(unread_page(states, &muted)))
}

fn chosen(
    visible: Vec<ReadState>,
    request: &InboxAckRequest,
) -> AppResult<(Vec<ChannelId>, Vec<ChannelId>)> {
    if request.all {
        let pending: Vec<&ReadState> = visible.iter().filter(|entry| is_pending(entry)).collect();
        let channels = pending
            .iter()
            .filter(|entry| entry.guild_id.is_some())
            .map(|entry| entry.channel_id)
            .collect();
        let dms = pending
            .iter()
            .filter(|entry| entry.guild_id.is_none())
            .map(|entry| entry.channel_id)
            .collect();
        return Ok((channels, dms));
    }
    let channels: HashSet<ChannelId> = visible
        .iter()
        .filter(|entry| entry.guild_id.is_some())
        .map(|entry| entry.channel_id)
        .collect();
    let dms: HashSet<ChannelId> = visible
        .iter()
        .filter(|entry| entry.guild_id.is_none())
        .map(|entry| entry.channel_id)
        .collect();
    if request.channel_ids.iter().any(|id| !channels.contains(id))
        || request.dm_ids.iter().any(|id| !dms.contains(id))
    {
        return Err(AppError::NotFound);
    }
    let mut channel_ids = request.channel_ids.clone();
    channel_ids.sort_unstable();
    channel_ids.dedup();
    let mut dm_ids = request.dm_ids.clone();
    dm_ids.sort_unstable();
    dm_ids.dedup();
    Ok((channel_ids, dm_ids))
}

pub async fn acknowledge(
    State(state): State<AppState>,
    user: AuthUser,
    Json(request): Json<InboxAckRequest>,
) -> AppResult<Json<InboxAck>> {
    if let Some(issue) = request.issue() {
        return Err(AppError::BadRequest(issue.into()));
    }
    state.throttle(&format!("inbox-ack:{}", user.id), ACK_LIMIT, ACK_WINDOW)?;
    let pool = &state.db.pool;
    let (channel_ids, dm_ids) = chosen(snapshot(&state, user.id).await?, &request)?;
    let changed: HashSet<ChannelId> = read_states::ack_channels(pool, user.id, &channel_ids)
        .await?
        .into_iter()
        .collect();
    let mut acknowledged = read_states::channels(pool, user.id, &channel_ids).await?;
    for entry in acknowledged
        .iter()
        .filter(|entry| changed.contains(&entry.channel_id))
    {
        announce(&state, user.id, entry);
    }
    for dm_id in dm_ids {
        let before = read_states::dm(pool, user.id, dm_id).await?;
        read_states::ack_dm(pool, user.id, dm_id, None).await?;
        if let Some(after) = read_states::dm(pool, user.id, dm_id).await? {
            if before.as_ref() != Some(&after) {
                announce(&state, user.id, &after);
            }
            acknowledged.push(after);
        }
    }
    Ok(Json(InboxAck {
        read_states: acknowledged,
    }))
}

fn floor_of(full: bool, last: Option<MessageId>) -> Option<MessageId> {
    if full {
        last
    } else {
        None
    }
}

fn item_id(mention: &InboxMention) -> MessageId {
    match &mention.item {
        SavedItem::Channel { message, .. } => message.id,
        SavedItem::Dm { message } => message.id,
    }
}

fn page_of(mut merged: Vec<InboxMention>, cutoff: Option<MessageId>, limit: usize) -> MentionsPage {
    merged.sort_by_key(|mention| std::cmp::Reverse(item_id(mention)));
    if let Some(cutoff) = cutoff {
        merged.retain(|mention| item_id(mention) >= cutoff);
    }
    let next_before = if merged.len() > limit {
        merged.truncate(limit);
        merged.last().map(item_id)
    } else {
        cutoff
    };
    MentionsPage {
        mentions: merged,
        next_before,
    }
}

async fn visible_hits(
    state: &AppState,
    user_id: UserId,
    hits: Vec<ChannelMention>,
    cutoff: Option<MessageId>,
) -> AppResult<Vec<ChannelMention>> {
    let mut channels: HashMap<GuildId, Vec<ChannelId>> = HashMap::new();
    let mut kept = Vec::with_capacity(hits.len());
    for hit in hits {
        if cutoff.is_some_and(|cutoff| hit.message.id < cutoff) {
            continue;
        }
        let seen = match channels.entry(hit.guild_id) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(slot) => slot.insert(
                roles::visible_channel_ids(&state.db.pool, hit.guild_id, user_id)
                    .await?
                    .unwrap_or_default(),
            ),
        };
        if seen.contains(&hit.message.channel_id) {
            kept.push(hit);
        }
    }
    Ok(kept)
}

pub async fn mentions(
    State(state): State<AppState>,
    user: AuthUser,
    Query(query): Query<MentionsQuery>,
) -> AppResult<Json<MentionsPage>> {
    state.throttle(&format!("inbox:{}", user.id), READ_LIMIT, READ_WINDOW)?;
    let limit = query.bounded_limit() as usize;
    let pool = &state.db.pool;
    if let Some(guild_id) = query.guild_id {
        if !guilds::is_member(pool, guild_id, user.id).await? {
            return Err(AppError::NotFound);
        }
    }
    let (channel_hits, dm_hits) = tokio::try_join!(
        inbox::channel_mentions_in(pool, user.id, query.guild_id, query.before, limit as i64),
        async {
            if query.guild_id.is_some() {
                Ok(Vec::new())
            } else {
                inbox::dm_mentions(pool, user.id, query.before, limit as i64).await
            }
        }
    )?;
    let cutoff = floor_of(
        channel_hits.len() == limit,
        channel_hits.last().map(|hit| hit.message.id),
    )
    .max(floor_of(
        dm_hits.len() == limit,
        dm_hits.last().map(|hit| hit.message.id),
    ));
    let friends: HashSet<UserId> = close_friends::list(pool, user.id)
        .await?
        .into_iter()
        .collect();
    let channel_hits = visible_hits(&state, user.id, channel_hits, cutoff).await?;
    let dm_hits: Vec<DmMention> = dm_hits
        .into_iter()
        .filter(|hit| cutoff.is_none_or(|cutoff| hit.message.id >= cutoff))
        .collect();
    let mut channel_messages: Vec<Message> =
        channel_hits.iter().map(|hit| hit.message.clone()).collect();
    hydrate(&state, &mut channel_messages, user.id).await?;
    let mut dm_messages: Vec<DmMessage> = dm_hits.iter().map(|hit| hit.message.clone()).collect();
    hydrate_dm(&state, &mut dm_messages, user.id).await?;
    let mut merged: Vec<InboxMention> = channel_hits
        .iter()
        .zip(channel_messages)
        .map(|(hit, message)| InboxMention {
            reason: hit.reason,
            close_friend: friends.contains(&message.author_id),
            item: SavedItem::Channel {
                guild_id: hit.guild_id,
                message,
            },
        })
        .collect();
    merged.extend(
        dm_hits
            .iter()
            .zip(dm_messages)
            .map(|(hit, message)| InboxMention {
                reason: hit.reason,
                close_friend: friends.contains(&message.author_id),
                item: SavedItem::Dm { message },
            }),
    );
    Ok(Json(page_of(merged, cutoff, limit)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::inbox::MentionReason;

    fn mention(id: u64) -> InboxMention {
        InboxMention {
            reason: MentionReason::User,
            close_friend: false,
            item: SavedItem::Dm {
                message: DmMessage::plain(
                    MessageId::from_u64(id),
                    ChannelId::from_u64(4),
                    UserId::from_u64(2),
                    "x",
                ),
            },
        }
    }

    fn ids(page: &MentionsPage) -> Vec<u64> {
        page.mentions
            .iter()
            .map(|mention| item_id(mention).as_u64())
            .collect()
    }

    #[test]
    fn pages_stop_at_the_highest_unexplored_boundary() {
        let full = page_of(
            vec![mention(3), mention(9), mention(5), mention(7)],
            None,
            3,
        );
        assert_eq!(ids(&full), [9, 7, 5]);
        assert_eq!(full.next_before, Some(MessageId::from_u64(5)));
        let bounded = page_of(
            vec![mention(3), mention(9), mention(5), mention(7)],
            Some(MessageId::from_u64(5)),
            3,
        );
        assert_eq!(ids(&bounded), [9, 7, 5]);
        assert_eq!(bounded.next_before, Some(MessageId::from_u64(5)));
        let short = page_of(
            vec![mention(9), mention(8)],
            Some(MessageId::from_u64(6)),
            3,
        );
        assert_eq!(ids(&short), [9, 8]);
        assert_eq!(short.next_before, Some(MessageId::from_u64(6)));
        let last = page_of(vec![mention(2)], None, 3);
        assert_eq!(ids(&last), [2]);
        assert_eq!(last.next_before, None);
        assert_eq!(floor_of(false, Some(MessageId::from_u64(4))), None);
        assert_eq!(
            floor_of(true, Some(MessageId::from_u64(4))),
            Some(MessageId::from_u64(4))
        );
    }
}
