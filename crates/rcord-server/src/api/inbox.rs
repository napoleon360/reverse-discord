use super::dms::hydrate as hydrate_dm;
use super::messages::hydrate;
use crate::auth::AuthUser;
use crate::error::AppResult;
use crate::state::AppState;
use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Json, Router};
use rcord_db::repos::inbox::{self, ChannelMention, DmMention};
use rcord_db::repos::{close_friends, roles};
use rcord_proto::bookmark::SavedItem;
use rcord_proto::ids::{ChannelId, GuildId, MessageId, UserId};
use rcord_proto::inbox::{InboxMention, MentionsPage, MentionsQuery};
use rcord_proto::rest::Message;
use rcord_proto::social::DmMessage;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

const READ_LIMIT: u32 = 30;
const READ_WINDOW: Duration = Duration::from_secs(60);

pub fn routes() -> Router<AppState> {
    Router::new().route("/users/@me/mentions", get(mentions))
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
    let (channel_hits, dm_hits) = tokio::try_join!(
        inbox::channel_mentions(pool, user.id, query.before, limit as i64),
        inbox::dm_mentions(pool, user.id, query.before, limit as i64)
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
