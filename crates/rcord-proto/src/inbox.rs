use crate::bookmark::SavedItem;
use crate::embed::is_false;
use crate::ids::MessageId;
use serde::{Deserialize, Serialize};

pub const MENTIONS_PAGE_DEFAULT: u32 = 25;
pub const MENTIONS_PAGE_MAX: u32 = 50;

fn default_page() -> u32 {
    MENTIONS_PAGE_DEFAULT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MentionsQuery {
    #[serde(default)]
    pub before: Option<MessageId>,
    #[serde(default = "default_page")]
    pub limit: u32,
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
    }
}
