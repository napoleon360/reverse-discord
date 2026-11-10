//! WebSocket gateway: opcodes, identify/resume, dispatch events.

use crate::ids::{ChannelId, GuildId, MessageId, UserId};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Opcode(pub u8);

impl Opcode {
    pub const DISPATCH: Self = Self(0);
    pub const HEARTBEAT: Self = Self(1);
    pub const IDENTIFY: Self = Self(2);
    pub const PRESENCE_UPDATE: Self = Self(3);
    pub const VOICE_STATE_UPDATE: Self = Self(4);
    pub const RESUME: Self = Self(6);
    pub const RECONNECT: Self = Self(7);
    pub const INVALID_SESSION: Self = Self(9);
    pub const HELLO: Self = Self(10);
    pub const HEARTBEAT_ACK: Self = Self(11);
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GatewayFrame {
    pub op: Opcode,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub d: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub t: Option<String>,
}

impl GatewayFrame {
    pub fn hello(heartbeat_interval_ms: u64) -> Self {
        Self {
            op: Opcode::HELLO,
            d: Some(serde_json::json!({ "heartbeat_interval": heartbeat_interval_ms })),
            s: None,
            t: None,
        }
    }

    pub fn heartbeat_ack() -> Self {
        Self {
            op: Opcode::HEARTBEAT_ACK,
            d: None,
            s: None,
            t: None,
        }
    }

    pub fn dispatch(seq: u64, event: &str, data: serde_json::Value) -> Self {
        Self {
            op: Opcode::DISPATCH,
            d: Some(data),
            s: Some(seq),
            t: Some(event.to_string()),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Identify {
    pub token: String,
    #[serde(default)]
    pub compress: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Resume {
    pub token: String,
    pub session_id: String,
    pub seq: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceStateUpdate {
    pub guild_id: GuildId,
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub self_mute: bool,
    #[serde(default)]
    pub self_deaf: bool,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PresenceStatus {
    Online,
    Idle,
    Dnd,
    Offline,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadyEvent {
    pub session_id: String,
    pub resume_gateway_url: String,
    pub user: ReadyUser,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadyUser {
    pub id: UserId,
    pub username: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MessageCreate {
    pub id: MessageId,
    pub channel_id: ChannelId,
    pub guild_id: Option<GuildId>,
    pub author_id: UserId,
    pub content: String,
}
