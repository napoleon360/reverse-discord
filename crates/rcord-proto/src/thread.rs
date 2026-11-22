use crate::ids::{ChannelId, GuildId, MessageId, ThreadId, UserId};
use serde::{Deserialize, Serialize};

pub const THREAD_CREATE: &str = "THREAD_CREATE";
pub const THREAD_UPDATE: &str = "THREAD_UPDATE";
pub const THREAD_NAME_MAX_CHARS: usize = 100;
pub const THREADS_PER_CHANNEL_MAX: i64 = 1000;
pub const THREAD_LIST_MAX: i64 = 100;
pub const THREAD_ARCHIVED_CODE: i32 = 40033;
pub const THREAD_ARCHIVED: &str = "thread is archived";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Thread {
    pub id: ThreadId,
    pub guild_id: GuildId,
    pub parent_channel_id: ChannelId,
    #[serde(default)]
    pub starter_message_id: Option<MessageId>,
    pub creator_id: UserId,
    pub name: String,
    #[serde(default)]
    pub archived: bool,
    #[serde(default)]
    pub message_count: u32,
    #[serde(default)]
    pub last_message_id: Option<MessageId>,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateThreadRequest {
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateThreadRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
}

impl UpdateThreadRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.archived.is_none()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ThreadsQuery {
    #[serde(default)]
    pub archived: Option<bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn threads_carry_string_identifiers_and_optional_counters() {
        let thread = Thread {
            id: ThreadId::from_u64(90),
            guild_id: GuildId::from_u64(1),
            parent_channel_id: ChannelId::from_u64(20),
            starter_message_id: Some(MessageId::from_u64(55)),
            creator_id: UserId::from_u64(7),
            name: "Sortie du week-end".into(),
            archived: false,
            message_count: 3,
            last_message_id: Some(MessageId::from_u64(99)),
            created_at: 1_800_000_000,
        };
        assert_eq!(
            serde_json::to_value(&thread).expect("thread json"),
            json!({
                "id": "90",
                "guild_id": "1",
                "parent_channel_id": "20",
                "starter_message_id": "55",
                "creator_id": "7",
                "name": "Sortie du week-end",
                "archived": false,
                "message_count": 3,
                "last_message_id": "99",
                "created_at": 1_800_000_000
            })
        );
        let bare: Thread = serde_json::from_value(json!({
            "id": "90",
            "guild_id": "1",
            "parent_channel_id": "20",
            "creator_id": "7",
            "name": "Sans message",
            "created_at": 5
        }))
        .expect("thread without counters");
        assert_eq!(bare.starter_message_id, None);
        assert_eq!(bare.message_count, 0);
        assert!(!bare.archived);
    }

    #[test]
    fn thread_updates_tell_absent_fields_from_given_ones() {
        let empty: UpdateThreadRequest = serde_json::from_value(json!({})).expect("empty update");
        assert!(empty.is_empty());
        let archived: UpdateThreadRequest =
            serde_json::from_value(json!({ "archived": true })).expect("archive");
        assert_eq!(archived.archived, Some(true));
        assert_eq!(archived.name, None);
        assert!(!archived.is_empty());
        assert_eq!(
            serde_json::to_value(&archived).expect("update json"),
            json!({ "archived": true })
        );
        let query: ThreadsQuery = serde_json::from_value(json!({})).expect("query");
        assert_eq!(query.archived, None);
    }
}
