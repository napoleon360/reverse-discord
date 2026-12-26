use crate::ids::{ChannelId, MessageId, UserId};
use crate::rest::User;
use serde::{Deserialize, Serialize};

pub const USER_IGNORES_UPDATE: &str = "USER_IGNORES_UPDATE";
pub const MESSAGE_REQUEST_UPDATE: &str = "MESSAGE_REQUEST_UPDATE";
pub const IGNORES_MAX: usize = 1000;
pub const MESSAGE_REQUEST_LIMIT: u32 = 3;
pub const MESSAGE_REQUEST_EXCERPT_CHARS: usize = 200;
pub const MESSAGE_REQUESTS_MAX: usize = 200;
pub const MESSAGE_REQUEST_LIMIT_CODE: i32 = 40160;
pub const MESSAGE_REQUEST_LIMIT_REACHED: &str =
    "this person has to answer or accept the conversation before it can receive more messages";
pub const MESSAGE_REQUEST_WAITING_CODE: i32 = 40161;
pub const MESSAGE_REQUEST_WAITING: &str =
    "accept the message request before interacting with this conversation";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgnoredUser {
    pub user: User,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct IgnoresUpdateEvent {
    pub ignored_user_ids: Vec<UserId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageRequest {
    pub dm_id: ChannelId,
    pub sender: User,
    pub is_encrypted: bool,
    pub message_count: u32,
    pub last_message_id: MessageId,
    pub excerpt: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MessageRequestStatus {
    Pending,
    Accepted,
    Ignored,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageRequestUpdateEvent {
    pub dm_ids: Vec<ChannelId>,
    pub status: MessageRequestStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<MessageRequest>,
}

pub fn request_excerpt(content: &str) -> String {
    let line = content.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= MESSAGE_REQUEST_EXCERPT_CHARS {
        return line;
    }
    let mut clipped: String = line
        .chars()
        .take(MESSAGE_REQUEST_EXCERPT_CHARS - 1)
        .collect();
    clipped.push('…');
    clipped
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn payloads_have_stable_json_shapes() {
        let ignores = IgnoresUpdateEvent {
            ignored_user_ids: vec![UserId::from_u64(7)],
        };
        assert_eq!(
            serde_json::to_value(&ignores).expect("json"),
            json!({ "ignored_user_ids": ["7"] })
        );
        let update = MessageRequestUpdateEvent {
            dm_ids: vec![ChannelId::from_u64(40)],
            status: MessageRequestStatus::Ignored,
            request: None,
        };
        assert_eq!(
            serde_json::to_value(&update).expect("json"),
            json!({ "dm_ids": ["40"], "status": "ignored" })
        );
    }

    #[test]
    fn excerpts_are_one_short_line() {
        assert_eq!(request_excerpt("  salut\n\nBob  "), "salut Bob");
        let long = request_excerpt(&"é".repeat(400));
        assert_eq!(long.chars().count(), MESSAGE_REQUEST_EXCERPT_CHARS);
        assert!(long.ends_with('…'));
    }
}
