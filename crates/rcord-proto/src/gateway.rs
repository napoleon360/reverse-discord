use crate::ids::{ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use crate::permissions::Permissions;
use crate::rest::{Channel, Guild, User};
use crate::social::{ChannelOverwrite, OverwriteTarget};
use serde::{Deserialize, Serialize};

pub const GUILD_UPDATE: &str = "GUILD_UPDATE";
pub const GUILD_DELETE: &str = "GUILD_DELETE";
pub const GUILD_MEMBER_ADD: &str = "GUILD_MEMBER_ADD";
pub const GUILD_MEMBER_REMOVE: &str = "GUILD_MEMBER_REMOVE";
pub const GUILD_MEMBER_UPDATE: &str = "GUILD_MEMBER_UPDATE";
pub const GUILD_ROLE_CREATE: &str = "GUILD_ROLE_CREATE";
pub const GUILD_ROLE_UPDATE: &str = "GUILD_ROLE_UPDATE";
pub const GUILD_ROLE_DELETE: &str = "GUILD_ROLE_DELETE";
pub const CHANNEL_UPDATE: &str = "CHANNEL_UPDATE";
pub const CHANNEL_DELETE: &str = "CHANNEL_DELETE";
pub const CHANNEL_OVERWRITE_UPDATE: &str = "CHANNEL_OVERWRITE_UPDATE";
pub const CHANNEL_OVERWRITE_DELETE: &str = "CHANNEL_OVERWRITE_DELETE";
pub const USER_UPDATE: &str = "USER_UPDATE";

pub const CLOSE_HEARTBEAT_TIMEOUT: u16 = 4009;
pub const CLOSE_SESSION_LAGGED: u16 = 4010;
pub const HEARTBEAT_TOLERANCE: u32 = 2;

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
    pub const VOICE_SIGNAL: Self = Self(12);
    pub const VOICE_SPEAKING: Self = Self(13);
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

    pub fn invalid_session(resumable: bool) -> Self {
        Self {
            op: Opcode::INVALID_SESSION,
            d: Some(serde_json::Value::Bool(resumable)),
            s: None,
            t: None,
        }
    }

    pub fn heartbeat(seq: Option<u64>) -> Self {
        Self {
            op: Opcode::HEARTBEAT,
            d: seq.map(serde_json::Value::from),
            s: None,
            t: None,
        }
    }

    pub fn reconnect() -> Self {
        Self {
            op: Opcode::RECONNECT,
            d: None,
            s: None,
            t: None,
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
    #[serde(default)]
    pub self_stream: bool,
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
    #[serde(default)]
    pub guilds: Vec<Guild>,
    #[serde(default)]
    pub channels: Vec<Channel>,
    #[serde(default)]
    pub presences: Vec<PresenceUpdateEvent>,
    #[serde(default)]
    pub voice_states: Vec<VoiceStateEvent>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GuildCreateEvent {
    pub guild: Guild,
    pub channels: Vec<Channel>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceStateEvent {
    pub guild_id: GuildId,
    pub channel_id: Option<ChannelId>,
    pub user_id: UserId,
    #[serde(default)]
    pub self_mute: bool,
    #[serde(default)]
    pub self_deaf: bool,
    #[serde(default)]
    pub self_stream: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum VoiceSignal {
    Offer {
        sdp: String,
    },
    Answer {
        sdp: String,
    },
    Candidate {
        candidate: String,
        #[serde(default)]
        sdp_mid: Option<String>,
        #[serde(default)]
        sdp_mline_index: Option<u32>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSignalRequest {
    pub user_id: UserId,
    #[serde(flatten)]
    pub signal: VoiceSignal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSignalEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub user_id: UserId,
    #[serde(flatten)]
    pub signal: VoiceSignal,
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
    #[serde(default)]
    pub reply_to: Option<MessageId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MessageUpdate {
    pub id: MessageId,
    pub channel_id: ChannelId,
    pub guild_id: Option<GuildId>,
    pub content: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MessageDelete {
    pub id: MessageId,
    pub channel_id: ChannelId,
    pub guild_id: Option<GuildId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresenceUpdateEvent {
    pub user_id: UserId,
    pub guild_id: Option<GuildId>,
    pub status: PresenceStatus,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TypingStartEvent {
    pub channel_id: ChannelId,
    pub guild_id: Option<GuildId>,
    pub user_id: UserId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildDeleteEvent {
    pub id: GuildId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildMemberAddEvent {
    pub guild_id: GuildId,
    pub user: User,
    pub status: PresenceStatus,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildMemberRemoveEvent {
    pub guild_id: GuildId,
    pub user_id: UserId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildMemberUpdateEvent {
    pub guild_id: GuildId,
    pub user_id: UserId,
    pub role_ids: Vec<RoleId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildRoleDeleteEvent {
    pub guild_id: GuildId,
    pub role_id: RoleId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelDeleteEvent {
    pub id: ChannelId,
    pub guild_id: GuildId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelOverwriteUpdateEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub target_id: Snowflake,
    pub target_kind: OverwriteTarget,
    pub allow: Permissions,
    pub deny: Permissions,
}

impl ChannelOverwriteUpdateEvent {
    pub fn new(guild_id: GuildId, overwrite: &ChannelOverwrite) -> Self {
        Self {
            guild_id,
            channel_id: overwrite.channel_id,
            target_id: overwrite.target_id,
            target_kind: overwrite.target_kind,
            allow: overwrite.allow,
            deny: overwrite.deny,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelOverwriteDeleteEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub target_id: Snowflake,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn voice_signals_are_flattened_next_to_the_peer_id() {
        let request: VoiceSignalRequest =
            serde_json::from_value(json!({ "user_id": "5", "kind": "offer", "sdp": "v=0" }))
                .expect("offer request");
        assert_eq!(request.user_id, UserId::from_u64(5));
        assert_eq!(request.signal, VoiceSignal::Offer { sdp: "v=0".into() });

        let candidate: VoiceSignalRequest = serde_json::from_value(json!({
            "user_id": 6,
            "kind": "candidate",
            "candidate": "candidate:1 1 udp 1 192.0.2.1 9 typ host",
            "sdp_mline_index": 0
        }))
        .expect("candidate request");
        assert_eq!(
            candidate.signal,
            VoiceSignal::Candidate {
                candidate: "candidate:1 1 udp 1 192.0.2.1 9 typ host".into(),
                sdp_mid: None,
                sdp_mline_index: Some(0),
            }
        );

        let event = VoiceSignalEvent {
            guild_id: GuildId::from_u64(1),
            channel_id: ChannelId::from_u64(2),
            user_id: UserId::from_u64(3),
            signal: VoiceSignal::Answer { sdp: "v=0".into() },
        };
        assert_eq!(
            serde_json::to_value(&event).expect("answer event"),
            json!({
                "guild_id": "1",
                "channel_id": "2",
                "user_id": "3",
                "kind": "answer",
                "sdp": "v=0"
            })
        );
        assert!(serde_json::from_value::<VoiceSignalRequest>(
            json!({ "user_id": 5, "kind": "restart", "sdp": "v=0" })
        )
        .is_err());
        assert!(serde_json::from_value::<VoiceSignalRequest>(
            json!({ "user_id": "five", "kind": "offer", "sdp": "v=0" })
        )
        .is_err());
    }

    #[test]
    fn consolidation_events_keep_their_wire_shape() {
        let joined = GuildMemberAddEvent {
            guild_id: GuildId::from_u64(1),
            user: User::named(UserId::from_u64(9), "bob"),
            status: PresenceStatus::Online,
        };
        let wire = serde_json::to_value(&joined).expect("member add json");
        assert_eq!(wire["guild_id"], "1");
        assert_eq!(wire["user"]["id"], "9");
        assert_eq!(wire["status"], "online");
        assert_eq!(
            serde_json::to_value(GuildMemberRemoveEvent {
                guild_id: GuildId::from_u64(1),
                user_id: UserId::from_u64(9),
            })
            .expect("member remove json"),
            json!({ "guild_id": "1", "user_id": "9" })
        );
        assert_eq!(
            serde_json::to_value(GuildMemberUpdateEvent {
                guild_id: GuildId::from_u64(1),
                user_id: UserId::from_u64(9),
                role_ids: vec![RoleId::from_u64(4), RoleId::from_u64(5)],
            })
            .expect("member update json"),
            json!({ "guild_id": "1", "user_id": "9", "role_ids": ["4", "5"] })
        );
        assert_eq!(
            serde_json::to_value(GuildDeleteEvent {
                id: GuildId::from_u64(1)
            })
            .expect("guild delete json"),
            json!({ "id": "1" })
        );
        assert_eq!(
            serde_json::to_value(ChannelDeleteEvent {
                id: ChannelId::from_u64(2),
                guild_id: GuildId::from_u64(1),
            })
            .expect("channel delete json"),
            json!({ "id": "2", "guild_id": "1" })
        );
        assert_eq!(
            serde_json::to_value(GuildRoleDeleteEvent {
                guild_id: GuildId::from_u64(1),
                role_id: RoleId::from_u64(4),
            })
            .expect("role delete json"),
            json!({ "guild_id": "1", "role_id": "4" })
        );
        let overwrite = ChannelOverwrite {
            channel_id: ChannelId::from_u64(2),
            target_id: Snowflake::from_u64(1),
            target_kind: OverwriteTarget::Role,
            allow: Permissions::empty(),
            deny: Permissions::SEND_MESSAGES,
        };
        assert_eq!(
            serde_json::to_value(ChannelOverwriteUpdateEvent::new(
                GuildId::from_u64(1),
                &overwrite
            ))
            .expect("overwrite update json"),
            json!({
                "guild_id": "1",
                "channel_id": "2",
                "target_id": "1",
                "target_kind": "role",
                "allow": 0,
                "deny": 2
            })
        );
        assert_eq!(
            serde_json::to_value(ChannelOverwriteDeleteEvent {
                guild_id: GuildId::from_u64(1),
                channel_id: ChannelId::from_u64(2),
                target_id: Snowflake::from_u64(9),
            })
            .expect("overwrite delete json"),
            json!({ "guild_id": "1", "channel_id": "2", "target_id": "9" })
        );
    }

    #[test]
    fn reconnect_frames_carry_no_payload_and_close_codes_are_private_use() {
        let frame = GatewayFrame::reconnect();
        assert_eq!(frame.op, Opcode::RECONNECT);
        assert_eq!(
            serde_json::to_value(&frame).expect("reconnect json"),
            json!({ "op": 7 })
        );
        for code in [CLOSE_HEARTBEAT_TIMEOUT, CLOSE_SESSION_LAGGED] {
            assert!((4000..5000).contains(&code));
        }
        assert_ne!(CLOSE_HEARTBEAT_TIMEOUT, CLOSE_SESSION_LAGGED);
        assert_eq!(HEARTBEAT_TOLERANCE, 2);
    }

    #[test]
    fn ready_accepts_payloads_without_the_optional_snapshots() {
        let ready: ReadyEvent = serde_json::from_value(json!({
            "session_id": "s1",
            "resume_gateway_url": "/gateway",
            "user": { "id": 7, "username": "alice" }
        }))
        .expect("minimal ready");
        assert!(ready.guilds.is_empty());
        assert!(ready.channels.is_empty());
        assert!(ready.presences.is_empty());
        assert!(ready.voice_states.is_empty());
    }
}
