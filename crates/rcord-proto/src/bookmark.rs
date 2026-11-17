use crate::ids::{AttachmentId, ChannelId, GuildId, MessageId, Snowflake};
use crate::rest::Message;
use crate::social::DmMessage;
use serde::{Deserialize, Serialize};

pub type BookmarkId = Snowflake;

pub const BOOKMARK_CREATE: &str = "BOOKMARK_CREATE";
pub const BOOKMARK_DELETE: &str = "BOOKMARK_DELETE";
pub const BOOKMARKS_MAX: usize = 1000;
pub const BOOKMARKS_PAGE_DEFAULT: u32 = 50;
pub const BOOKMARKS_PAGE_MAX: u32 = 100;

fn default_page() -> u32 {
    BOOKMARKS_PAGE_DEFAULT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarkKey {
    pub id: BookmarkId,
    pub message_id: MessageId,
    #[serde(default)]
    pub attachment_id: Option<AttachmentId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum SavedItem {
    Channel { guild_id: GuildId, message: Message },
    Dm { message: DmMessage },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: BookmarkId,
    pub message_id: MessageId,
    #[serde(default)]
    pub attachment_id: Option<AttachmentId>,
    pub created_at: i64,
    #[serde(flatten)]
    pub item: SavedItem,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateBookmarkRequest {
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    pub message_id: MessageId,
    #[serde(default)]
    pub attachment_id: Option<AttachmentId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BookmarksQuery {
    #[serde(default)]
    pub before: Option<BookmarkId>,
    #[serde(default = "default_page")]
    pub limit: u32,
}

impl BookmarksQuery {
    pub fn bounded_limit(&self) -> u32 {
        self.limit.clamp(1, BOOKMARKS_PAGE_MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::UserId;
    use serde_json::json;

    #[test]
    fn bookmarks_flatten_their_saved_item() {
        let bookmark = Bookmark {
            id: BookmarkId::from_u64(70),
            message_id: MessageId::from_u64(9),
            attachment_id: Some(AttachmentId::from_u64(12)),
            created_at: 1_700_000_000_000,
            item: SavedItem::Dm {
                message: DmMessage::plain(
                    MessageId::from_u64(9),
                    ChannelId::from_u64(4),
                    UserId::from_u64(2),
                    "à garder",
                ),
            },
        };
        let value = serde_json::to_value(&bookmark).expect("bookmark");
        assert_eq!(value["kind"], "dm");
        assert_eq!(value["id"], "70");
        assert_eq!(value["attachment_id"], "12");
        assert_eq!(value["message"]["dm_id"], "4");
        let back: Bookmark = serde_json::from_value(value).expect("round trip");
        assert_eq!(back, bookmark);
        let key: BookmarkKey =
            serde_json::from_value(json!({ "id": "70", "message_id": 9 })).expect("key");
        assert_eq!(key.attachment_id, None);
        assert_eq!(key.message_id, MessageId::from_u64(9));
    }

    #[test]
    fn bookmark_queries_are_bounded() {
        let query: BookmarksQuery = serde_json::from_value(json!({})).expect("query");
        assert_eq!(query.before, None);
        assert_eq!(query.bounded_limit(), BOOKMARKS_PAGE_DEFAULT);
        let wide: BookmarksQuery =
            serde_json::from_value(json!({ "before": "5", "limit": 999 })).expect("wide");
        assert_eq!(wide.before, Some(BookmarkId::from_u64(5)));
        assert_eq!(wide.bounded_limit(), BOOKMARKS_PAGE_MAX);
        let request: CreateBookmarkRequest =
            serde_json::from_value(json!({ "channel_id": "3", "message_id": 8 })).expect("save");
        assert_eq!(request.channel_id, Some(ChannelId::from_u64(3)));
        assert_eq!(request.dm_id, None);
        assert_eq!(request.attachment_id, None);
    }
}
