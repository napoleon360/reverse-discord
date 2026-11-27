use crate::ids::{ChannelId, GuildId, UserId};
use serde::{Deserialize, Serialize};

pub const STAGE_STATE_UPDATE: &str = "STAGE_STATE_UPDATE";
pub const STAGE_TOPIC_MAX_CHARS: usize = 120;
pub const STAGE_LISTENER_CODE: i32 = 40070;
pub const STAGE_LISTENER: &str = "listeners cannot speak or publish media on a stage";
pub const STAGE_REQUESTS_MAX: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageRole {
    Speaker,
    Listener,
}

impl StageRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Speaker => "speaker",
            Self::Listener => "listener",
        }
    }

    pub const fn is_listener(self) -> bool {
        matches!(self, Self::Listener)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageRequest {
    pub user_id: UserId,
    pub requested_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StageState {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub topic: String,
    pub speakers: Vec<UserId>,
    pub listeners: Vec<UserId>,
    pub requests: Vec<StageRequest>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateStageRequest {
    pub topic: String,
}

pub fn validated_stage_topic(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect();
    let trimmed = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    (trimmed.chars().count() <= STAGE_TOPIC_MAX_CHARS).then_some(trimmed)
}

pub fn ordered_requests(mut requests: Vec<StageRequest>) -> Vec<StageRequest> {
    requests.sort_by_key(|request| (request.requested_at, request.user_id));
    requests.truncate(STAGE_REQUESTS_MAX);
    requests
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn topics_are_trimmed_and_bounded() {
        assert_eq!(
            validated_stage_topic("  Questions\u{0007}  du   jour "),
            Some("Questions du jour".into())
        );
        assert_eq!(validated_stage_topic(""), Some(String::new()));
        assert_eq!(
            validated_stage_topic(&"a".repeat(STAGE_TOPIC_MAX_CHARS)),
            Some("a".repeat(STAGE_TOPIC_MAX_CHARS))
        );
        assert!(validated_stage_topic(&"a".repeat(STAGE_TOPIC_MAX_CHARS + 1)).is_none());
    }

    #[test]
    fn roles_and_requests_are_read_from_the_state() {
        let state = StageState {
            guild_id: GuildId::from_u64(1),
            channel_id: ChannelId::from_u64(2),
            topic: "Sujet".into(),
            speakers: vec![UserId::from_u64(3)],
            listeners: vec![UserId::from_u64(4), UserId::from_u64(5)],
            requests: ordered_requests(vec![
                StageRequest {
                    user_id: UserId::from_u64(5),
                    requested_at: 20,
                },
                StageRequest {
                    user_id: UserId::from_u64(4),
                    requested_at: 10,
                },
            ]),
        };
        assert_eq!(state.requests[0].user_id, UserId::from_u64(4));
        assert_eq!(state.requests[1].user_id, UserId::from_u64(5));
        assert!(StageRole::Listener.is_listener() && !StageRole::Speaker.is_listener());
        assert_eq!(StageRole::Speaker.as_str(), "speaker");
        let json = serde_json::to_value(&state).expect("stage json");
        assert_eq!(json["speakers"][0], "3");
        assert_eq!(json["requests"][0]["requested_at"], 10);
        assert_eq!(
            serde_json::to_value(StageRole::Listener).expect("role"),
            "listener"
        );
        assert!(serde_json::from_str::<UpdateStageRequest>(r#"{"topic":"a","x":1}"#).is_err());
    }
}
