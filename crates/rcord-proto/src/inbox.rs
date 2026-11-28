use crate::bookmark::SavedItem;
use crate::embed::is_false;
use crate::ids::{ChannelId, GuildId, MessageId};
use crate::social::ReadState;
use serde::{Deserialize, Serialize};

pub const MENTIONS_PAGE_DEFAULT: u32 = 25;
pub const MENTIONS_PAGE_MAX: u32 = 50;
pub const INBOX_UNREAD_MAX: usize = 100;
pub const INBOX_ACK_MAX: usize = 100;

fn default_page() -> u32 {
    MENTIONS_PAGE_DEFAULT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionsQuery {
    #[serde(default)]
    pub before: Option<MessageId>,
    #[serde(default = "default_page")]
    pub limit: u32,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
}

impl MentionsQuery {
    pub fn bounded_limit(&self) -> u32 {
        self.limit.clamp(1, MENTIONS_PAGE_MAX)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MentionReason {
    User,
    Role,
    Everyone,
    CloseFriend,
}

impl MentionReason {
    pub const fn code(self) -> i64 {
        match self {
            Self::User => 0,
            Self::Role => 1,
            Self::Everyone => 2,
            Self::CloseFriend => 3,
        }
    }

    pub const fn from_code(code: i64) -> Self {
        match code {
            0 => Self::User,
            1 => Self::Role,
            2 => Self::Everyone,
            _ => Self::CloseFriend,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxMention {
    pub reason: MentionReason,
    #[serde(default, skip_serializing_if = "is_false")]
    pub close_friend: bool,
    #[serde(flatten)]
    pub item: SavedItem,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionsPage {
    pub mentions: Vec<InboxMention>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_before: Option<MessageId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InboxPlace {
    Channel,
    Dm,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxUnread {
    pub kind: InboxPlace,
    #[serde(flatten)]
    pub read_state: ReadState,
    #[serde(default, skip_serializing_if = "is_false")]
    pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadPage {
    pub entries: Vec<InboxUnread>,
    pub total: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnreadQuery {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxAckRequest {
    #[serde(default)]
    pub channel_ids: Vec<ChannelId>,
    #[serde(default)]
    pub dm_ids: Vec<ChannelId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub all: bool,
}

impl InboxAckRequest {
    pub fn issue(&self) -> Option<&'static str> {
        if self.all && !(self.channel_ids.is_empty() && self.dm_ids.is_empty()) {
            return Some("all cannot be combined with channel_ids or dm_ids");
        }
        if !self.all && self.channel_ids.is_empty() && self.dm_ids.is_empty() {
            return Some("name at least one channel or conversation, or set all");
        }
        if self.channel_ids.len() + self.dm_ids.len() > INBOX_ACK_MAX {
            return Some("at most 100 conversations per acknowledgement");
        }
        None
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InboxAck {
    pub read_states: Vec<ReadState>,
}

pub fn is_pending(state: &ReadState) -> bool {
    if state.mention_count > 0 || state.unread_count > 0 {
        return true;
    }
    match (state.last_message_id, state.last_read_message_id) {
        (Some(last), Some(read)) => last > read,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{ChannelId, GuildId, UserId};
    use crate::rest::Message;
    use serde_json::json;

    #[test]
    fn mention_pages_flatten_their_item_and_bound_their_size() {
        let page = MentionsPage {
            mentions: vec![InboxMention {
                reason: MentionReason::Role,
                close_friend: true,
                item: SavedItem::Channel {
                    guild_id: GuildId::from_u64(1),
                    message: Message::plain(
                        MessageId::from_u64(9),
                        ChannelId::from_u64(2),
                        UserId::from_u64(7),
                        "<@&3> réunion",
                    ),
                },
            }],
            next_before: Some(MessageId::from_u64(9)),
        };
        let wire = serde_json::to_value(&page).expect("page");
        assert_eq!(wire["mentions"][0]["reason"], "role");
        assert_eq!(wire["mentions"][0]["close_friend"], true);
        assert_eq!(wire["mentions"][0]["kind"], "channel");
        assert_eq!(wire["mentions"][0]["guild_id"], "1");
        assert_eq!(wire["next_before"], "9");
        let back: MentionsPage = serde_json::from_value(wire).expect("round trip");
        assert_eq!(back, page);
        for reason in [
            MentionReason::User,
            MentionReason::Role,
            MentionReason::Everyone,
            MentionReason::CloseFriend,
        ] {
            assert_eq!(MentionReason::from_code(reason.code()), reason);
        }
        let query: MentionsQuery = serde_json::from_value(json!({})).expect("query");
        assert_eq!(query.bounded_limit(), MENTIONS_PAGE_DEFAULT);
        let wide: MentionsQuery =
            serde_json::from_value(json!({ "before": "4", "limit": 900 })).expect("wide");
        assert_eq!(wide.bounded_limit(), MENTIONS_PAGE_MAX);
        assert_eq!(wide.before, Some(MessageId::from_u64(4)));
        assert_eq!(wide.guild_id, None);
        let scoped: MentionsQuery =
            serde_json::from_value(json!({ "guild_id": "12" })).expect("scoped");
        assert_eq!(scoped.guild_id, Some(GuildId::from_u64(12)));
    }

    fn state(last: Option<u64>, read: Option<u64>, mentions: u32, unread: u32) -> ReadState {
        ReadState {
            channel_id: ChannelId::from_u64(5),
            guild_id: Some(GuildId::from_u64(1)),
            last_read_message_id: read.map(MessageId::from_u64),
            last_message_id: last.map(MessageId::from_u64),
            mention_count: mentions,
            unread_count: unread,
            manual: false,
        }
    }

    #[test]
    fn unread_entries_flatten_their_read_state_and_requests_are_bounded() {
        assert!(!is_pending(&state(None, None, 0, 0)));
        assert!(is_pending(&state(Some(9), None, 0, 0)));
        assert!(is_pending(&state(Some(9), Some(8), 0, 0)));
        assert!(!is_pending(&state(Some(9), Some(9), 0, 0)));
        assert!(is_pending(&state(Some(9), Some(9), 1, 0)));
        assert!(is_pending(&state(Some(9), Some(9), 0, 2)));
        let entry = InboxUnread {
            kind: InboxPlace::Channel,
            read_state: state(Some(9), Some(8), 1, 0),
            muted: true,
        };
        let wire = serde_json::to_value(&entry).expect("entry");
        assert_eq!(wire["kind"], "channel");
        assert_eq!(wire["channel_id"], "5");
        assert_eq!(wire["last_message_id"], "9");
        assert_eq!(wire["muted"], true);
        let back: InboxUnread = serde_json::from_value(wire).expect("round trip");
        assert_eq!(back, entry);
        let loud = serde_json::to_value(InboxUnread {
            muted: false,
            ..entry
        })
        .expect("loud");
        assert!(loud.get("muted").is_none());
        let empty: InboxAckRequest = serde_json::from_value(json!({})).expect("empty");
        assert!(empty.issue().is_some());
        let all: InboxAckRequest = serde_json::from_value(json!({ "all": true })).expect("all");
        assert_eq!(all.issue(), None);
        let mixed: InboxAckRequest =
            serde_json::from_value(json!({ "all": true, "dm_ids": ["3"] })).expect("mixed");
        assert!(mixed.issue().is_some());
        let named: InboxAckRequest =
            serde_json::from_value(json!({ "channel_ids": ["4"] })).expect("named");
        assert_eq!(named.issue(), None);
        let crowded = InboxAckRequest {
            channel_ids: (0..INBOX_ACK_MAX as u64).map(ChannelId::from_u64).collect(),
            dm_ids: vec![ChannelId::from_u64(1)],
            all: false,
        };
        assert!(crowded.issue().is_some());
    }
}
