use crate::ids::{ChannelId, UserId};
use serde::{Deserialize, Serialize};

pub const CALL_RINGING: &str = "CALL_RINGING";
pub const CALL_UPDATE: &str = "CALL_UPDATE";
pub const CALL_ENDED: &str = "CALL_ENDED";
pub const CALL_RING_TIMEOUT_SECS: u64 = 45;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallParticipant {
    pub user_id: UserId,
    #[serde(default)]
    pub self_mute: bool,
    #[serde(default)]
    pub self_deaf: bool,
    #[serde(default)]
    pub self_stream: bool,
    #[serde(default)]
    pub self_video: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub allow_voice_replay: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub allow_stream_clips: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmCall {
    pub dm_id: ChannelId,
    pub caller_id: UserId,
    #[serde(default)]
    pub ringing: Vec<UserId>,
    #[serde(default)]
    pub participants: Vec<CallParticipant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallEndReason {
    Left,
    Unanswered,
    Declined,
    Blocked,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CallEndedEvent {
    pub dm_id: ChannelId,
    pub reason: CallEndReason,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn call_payloads_have_stable_json_shapes() {
        let call = DmCall {
            dm_id: ChannelId::from_u64(40),
            caller_id: UserId::from_u64(1),
            ringing: vec![UserId::from_u64(2)],
            participants: vec![CallParticipant {
                user_id: UserId::from_u64(1),
                self_mute: false,
                self_deaf: false,
                self_stream: true,
                self_video: true,
                allow_voice_replay: false,
                allow_stream_clips: false,
            }],
        };
        assert_eq!(
            serde_json::to_value(&call).expect("call json"),
            json!({
                "dm_id": "40",
                "caller_id": "1",
                "ringing": ["2"],
                "participants": [{
                    "user_id": "1",
                    "self_mute": false,
                    "self_deaf": false,
                    "self_stream": true,
                    "self_video": true
                }]
            })
        );
        let sparse: DmCall = serde_json::from_value(json!({ "dm_id": "40", "caller_id": "1" }))
            .expect("call without lists");
        assert!(sparse.ringing.is_empty() && sparse.participants.is_empty());
        let ended = CallEndedEvent {
            dm_id: ChannelId::from_u64(40),
            reason: CallEndReason::Unanswered,
        };
        assert_eq!(
            serde_json::to_value(ended).expect("ended json"),
            json!({ "dm_id": "40", "reason": "unanswered" })
        );
        for (reason, wire) in [
            (CallEndReason::Left, "left"),
            (CallEndReason::Declined, "declined"),
            (CallEndReason::Blocked, "blocked"),
        ] {
            assert_eq!(serde_json::to_value(reason).expect("reason"), json!(wire));
        }
        assert_eq!(CALL_RING_TIMEOUT_SECS, 45);
    }
}
