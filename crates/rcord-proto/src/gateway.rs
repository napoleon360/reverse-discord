use crate::bookmark::BookmarkKey;
use crate::calls::DmCall;
use crate::embed::{edited_by_default, is_false, Embed};
use crate::emoji::CustomEmoji;
use crate::ids::{ChannelId, GuildId, MessageId, RoleId, Snowflake, ThreadId, UserId};
use crate::permissions::Permissions;
use crate::poll::Poll;
use crate::preferences::UserSettings;
use crate::presence::{CustomStatus, UserActivity};
use crate::reminder::Reminder;
use crate::rest::{Attachment, Channel, Guild, Message, User};
use crate::social::{ChannelOverwrite, OverwriteTarget, ReadState};
use serde::{Deserialize, Serialize};

pub const MESSAGE_CREATE: &str = "MESSAGE_CREATE";
pub const MESSAGE_UPDATE: &str = "MESSAGE_UPDATE";
pub const MESSAGE_DELETE: &str = "MESSAGE_DELETE";
pub const MESSAGE_ACK: &str = "MESSAGE_ACK";
pub const TYPING_START: &str = "TYPING_START";
pub const GUILD_UPDATE: &str = "GUILD_UPDATE";
pub const GUILD_DELETE: &str = "GUILD_DELETE";
pub const GUILD_MEMBER_ADD: &str = "GUILD_MEMBER_ADD";
pub const GUILD_MEMBER_REMOVE: &str = "GUILD_MEMBER_REMOVE";
pub const GUILD_MEMBER_UPDATE: &str = "GUILD_MEMBER_UPDATE";
pub const GUILD_ROLE_CREATE: &str = "GUILD_ROLE_CREATE";
pub const GUILD_ROLE_UPDATE: &str = "GUILD_ROLE_UPDATE";
pub const GUILD_ROLE_DELETE: &str = "GUILD_ROLE_DELETE";
pub const CHANNEL_CREATE: &str = "CHANNEL_CREATE";
pub const CHANNEL_UPDATE: &str = "CHANNEL_UPDATE";
pub const CHANNEL_DELETE: &str = "CHANNEL_DELETE";
pub const CHANNEL_OVERWRITE_UPDATE: &str = "CHANNEL_OVERWRITE_UPDATE";
pub const CHANNEL_OVERWRITE_DELETE: &str = "CHANNEL_OVERWRITE_DELETE";
pub const CHANNEL_PERMISSIONS_SYNC: &str = "CHANNEL_PERMISSIONS_SYNC";
pub const ATTACHMENT_LINKS_CLOSED: &str = "ATTACHMENT_LINKS_CLOSED";
pub const USER_UPDATE: &str = "USER_UPDATE";
pub const VOICE_STATE_UPDATE: &str = "VOICE_STATE_UPDATE";
pub const VOICE_MODE_UPDATE: &str = "VOICE_MODE_UPDATE";
pub const VOICE_WHISPER_UPDATE: &str = "VOICE_WHISPER_UPDATE";

pub const CLOSE_HEARTBEAT_TIMEOUT: u16 = 4009;
pub const CLOSE_SESSION_LAGGED: u16 = 4010;
pub const CLOSE_RATE_LIMITED: u16 = 4008;
pub const CLOSE_RECONNECT_BACKOFF: u16 = 4013;
pub const CLOSE_TOO_MANY_SESSIONS: u16 = 4014;
pub const CLOSE_SHARD_REFUSED: u16 = 4015;
pub const CLOSE_SHARD_REPLACED: u16 = 4016;
pub const CLOSE_SHARD_CONFLICT: u16 = 4017;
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
    pub const WHITEBOARD_OP: Self = Self(14);
    pub const ACTIVITY_ACTION: Self = Self(15);
    pub const ACTIVITY_STATE_PATCH: Self = Self(16);
    pub const VOICE_MLS_KEY_PACKAGE: Self = Self(17);
    pub const VOICE_MLS_COMMIT: Self = Self(18);
    pub const VOICE_MLS_GROUP_INFO: Self = Self(19);
    pub const VOICE_MLS_FAILURE: Self = Self(20);
    pub const VOICE_MLS_WITHDRAW: Self = Self(21);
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intents: Option<crate::application::Intents>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shard: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Resume {
    pub token: String,
    pub session_id: String,
    pub seq: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VoiceStateUpdate {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    #[serde(default)]
    pub self_mute: bool,
    #[serde(default)]
    pub self_deaf: bool,
    #[serde(default)]
    pub self_stream: bool,
    #[serde(default)]
    pub self_video: bool,
    #[serde(default)]
    pub whisper_targets: Option<Vec<UserId>>,
}

pub const PRIORITY_SPEAKER_REFUSED: &str =
    "priority speaking needs the PRIORITY_SPEAKER permission in a guild voice channel and no server mute";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PresenceStatus {
    #[default]
    Online,
    Idle,
    Dnd,
    Offline,
}

impl PresenceStatus {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Online => "online",
            Self::Idle => "idle",
            Self::Dnd => "dnd",
            Self::Offline => "offline",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "online" => Some(Self::Online),
            "idle" => Some(Self::Idle),
            "dnd" => Some(Self::Dnd),
            "offline" => Some(Self::Offline),
            _ => None,
        }
    }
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
    #[serde(default)]
    pub read_states: Vec<ReadState>,
    #[serde(default)]
    pub settings: UserSettings,
    #[serde(default)]
    pub calls: Vec<DmCall>,
    #[serde(default)]
    pub emojis: Vec<CustomEmoji>,
    #[serde(default)]
    pub bookmarks: Vec<BookmarkKey>,
    #[serde(default)]
    pub close_friends: Vec<UserId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub online_alerts: Vec<UserId>,
    #[serde(default)]
    pub reminders: Vec<Reminder>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saved_channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub application: Option<ReadyApplication>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hidden_muted_guilds: Vec<GuildId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screening_pending: Vec<GuildId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignored_user_ids: Vec<UserId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub message_request_ids: Vec<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<crate::safety::SafetySettings>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shard: Option<crate::sharding::Shard>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyApplication {
    pub id: crate::ids::ApplicationId,
    pub intents: crate::application::Intents,
    #[serde(default)]
    pub sessions: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GuildCreateEvent {
    pub guild: Guild,
    pub channels: Vec<Channel>,
    #[serde(default)]
    pub presences: Vec<PresenceUpdateEvent>,
    #[serde(default)]
    pub voice_states: Vec<VoiceStateEvent>,
    #[serde(default)]
    pub emojis: Vec<CustomEmoji>,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub screening_pending: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceStateEvent {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub user_id: UserId,
    #[serde(default)]
    pub self_mute: bool,
    #[serde(default)]
    pub self_deaf: bool,
    #[serde(default)]
    pub self_stream: bool,
    #[serde(default)]
    pub self_video: bool,
    #[serde(default)]
    pub server_mute: bool,
    #[serde(default)]
    pub server_deaf: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occupied_since: Option<u64>,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub priority_speaking: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub allow_voice_replay: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub allow_stream_clips: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage_role: Option<crate::stage::StageRole>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_to_speak_at: Option<u64>,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub bot: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub suppress: bool,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub encrypted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceModeEvent {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub mode: crate::voice::VoiceMode,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceWhisperEvent {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub user_id: UserId,
    #[serde(default)]
    pub targets: Vec<UserId>,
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
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub user_id: UserId,
    #[serde(flatten)]
    pub signal: VoiceSignal,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ReadyUser {
    pub id: UserId,
    pub username: String,
    #[serde(default)]
    pub is_instance_admin: bool,
    #[serde(default)]
    pub status: PresenceStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<CustomStatus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activities: Vec<UserActivity>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bot: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub official: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageCreate {
    pub id: MessageId,
    pub channel_id: ChannelId,
    pub guild_id: Option<GuildId>,
    pub author_id: UserId,
    pub content: String,
    #[serde(default)]
    pub reply_to: Option<MessageId>,
    #[serde(default)]
    pub attachments: Vec<Attachment>,
    #[serde(default)]
    pub mentions: Vec<User>,
    #[serde(default)]
    pub mention_roles: Vec<RoleId>,
    #[serde(default)]
    pub mention_everyone: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<Poll>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub embeds: Vec<Embed>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<ThreadId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub silent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automod: Option<Box<crate::automod::AutomodAlert>>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub author_bot: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<Box<crate::interaction::AppMessage>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stickers: Vec<crate::chat::StickerItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwarded: Option<Box<crate::chat::ForwardedMessage>>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub spoiler: bool,
    #[serde(default, skip_serializing_if = "crate::layout::no_flags")]
    pub flags: u32,
}

impl MessageCreate {
    pub fn new(guild_id: GuildId, message: &Message) -> Self {
        Self {
            id: message.id,
            channel_id: message.channel_id,
            guild_id: Some(guild_id),
            author_id: message.author_id,
            content: message.content.clone(),
            reply_to: message.reply_to,
            attachments: message.attachments.clone(),
            mentions: message.mentions.clone(),
            mention_roles: message.mention_roles.clone(),
            mention_everyone: message.mention_everyone,
            poll: message.poll.clone(),
            embeds: message.embeds.clone(),
            thread_id: message.thread_id,
            silent: message.silent,
            expires_at: message.expires_at,
            automod: message.automod.clone(),
            author_bot: message.author_bot,
            app: message.app.clone(),
            stickers: message.stickers.clone(),
            forwarded: message.forwarded.clone(),
            spoiler: message.spoiler,
            flags: message.flags,
        }
    }

    pub fn into_message(self) -> Message {
        Message {
            id: self.id,
            channel_id: self.channel_id,
            author_id: self.author_id,
            content: self.content,
            edited: false,
            reply_to: self.reply_to,
            pinned: false,
            reactions: Vec::new(),
            attachments: self.attachments,
            mentions: self.mentions,
            mention_roles: self.mention_roles,
            mention_everyone: self.mention_everyone,
            poll: self.poll,
            embeds: self.embeds,
            embeds_suppressed: false,
            thread_id: self.thread_id,
            thread: None,
            silent: self.silent,
            expires_at: self.expires_at,
            automod: self.automod,
            author_bot: self.author_bot,
            app: self.app,
            stickers: self.stickers,
            forwarded: self.forwarded,
            crossposted: false,
            spoiler: self.spoiler,
            flags: self.flags,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageUpdate {
    pub id: MessageId,
    pub channel_id: ChannelId,
    pub guild_id: Option<GuildId>,
    pub content: String,
    #[serde(default)]
    pub mentions: Vec<User>,
    #[serde(default)]
    pub mention_roles: Vec<RoleId>,
    #[serde(default)]
    pub mention_everyone: bool,
    #[serde(default = "edited_by_default")]
    pub edited: bool,
    #[serde(default)]
    pub embeds: Vec<Embed>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub embeds_suppressed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<Box<crate::interaction::AppMessage>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<Attachment>>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub spoiler: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub automod: Option<Box<crate::automod::AutomodAlert>>,
    #[serde(default, skip_serializing_if = "crate::layout::no_flags")]
    pub flags: u32,
}

impl MessageUpdate {
    pub fn new(guild_id: GuildId, message: &Message) -> Self {
        Self {
            id: message.id,
            channel_id: message.channel_id,
            guild_id: Some(guild_id),
            content: message.content.clone(),
            mentions: message.mentions.clone(),
            mention_roles: message.mention_roles.clone(),
            mention_everyone: message.mention_everyone,
            edited: message.edited,
            embeds: message.embeds.clone(),
            embeds_suppressed: message.embeds_suppressed,
            app: message.app.clone(),
            attachments: None,
            spoiler: message.spoiler,
            automod: message.automod.clone(),
            flags: message.flags,
        }
    }

    pub fn with_attachments(mut self, attachments: Vec<Attachment>) -> Self {
        self.attachments = Some(attachments);
        self
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MessageDelete {
    pub id: MessageId,
    pub channel_id: ChannelId,
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<ThreadId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PresenceUpdateEvent {
    pub user_id: UserId,
    pub guild_id: Option<GuildId>,
    pub status: PresenceStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_status: Option<CustomStatus>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub activities: Vec<UserActivity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub communication_disabled_until: Option<i64>,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelPermissionsSyncEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn presence_statuses_round_trip_through_their_stored_names() {
        for status in [
            PresenceStatus::Online,
            PresenceStatus::Idle,
            PresenceStatus::Dnd,
            PresenceStatus::Offline,
        ] {
            assert_eq!(PresenceStatus::parse(status.as_str()), Some(status));
            assert_eq!(
                serde_json::to_value(status).expect("status json"),
                serde_json::json!(status.as_str())
            );
        }
        assert_eq!(PresenceStatus::parse("invisible"), None);
        assert_eq!(PresenceStatus::parse(""), None);
        assert_eq!(PresenceStatus::default(), PresenceStatus::Online);
    }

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
            guild_id: Some(GuildId::from_u64(1)),
            channel_id: ChannelId::from_u64(2),
            dm_id: None,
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
                communication_disabled_until: None,
            })
            .expect("member update json"),
            json!({ "guild_id": "1", "user_id": "9", "role_ids": ["4", "5"] })
        );
        assert_eq!(
            serde_json::to_value(GuildMemberUpdateEvent {
                guild_id: GuildId::from_u64(1),
                user_id: UserId::from_u64(9),
                role_ids: Vec::new(),
                communication_disabled_until: Some(1_900_000_000),
            })
            .expect("timed out member json"),
            json!({
                "guild_id": "1",
                "user_id": "9",
                "role_ids": [],
                "communication_disabled_until": 1_900_000_000
            })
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
        let codes = [
            CLOSE_RATE_LIMITED,
            CLOSE_HEARTBEAT_TIMEOUT,
            CLOSE_SESSION_LAGGED,
            CLOSE_RECONNECT_BACKOFF,
            CLOSE_TOO_MANY_SESSIONS,
            CLOSE_SHARD_REFUSED,
            CLOSE_SHARD_REPLACED,
            CLOSE_SHARD_CONFLICT,
        ];
        for code in codes {
            assert!((4000..5000).contains(&code));
            assert_eq!(codes.iter().filter(|other| **other == code).count(), 1);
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
        assert!(ready.read_states.is_empty());

        let created: GuildCreateEvent = serde_json::from_value(json!({
            "guild": { "id": "1", "name": "HQ", "owner_id": "7" },
            "channels": []
        }))
        .expect("guild create without presences");
        assert!(created.presences.is_empty());
        assert!(created.voice_states.is_empty());

        let legacy_voice: VoiceStateEvent = serde_json::from_value(json!({
            "guild_id": "1",
            "channel_id": "3",
            "user_id": "7",
            "self_mute": true
        }))
        .expect("voice state without moderation flags");
        assert!(legacy_voice.self_mute && !legacy_voice.server_mute && !legacy_voice.server_deaf);
        assert!(!legacy_voice.self_stream && !legacy_voice.self_video);
        let moderated = VoiceStateEvent {
            server_mute: true,
            server_deaf: true,
            self_video: true,
            ..legacy_voice
        };
        let wire = serde_json::to_value(&moderated).expect("voice state json");
        assert_eq!(wire["server_mute"], true);
        assert_eq!(wire["server_deaf"], true);
        assert_eq!(wire["self_video"], true);
        assert_eq!(wire["channel_id"], "3");
        assert!(legacy_voice.occupied_since.is_none());
        assert!(wire.get("occupied_since").is_none());
        let timed = VoiceStateEvent {
            occupied_since: Some(1_700_000_000_000),
            ..moderated.clone()
        };
        let wire = serde_json::to_value(&timed).expect("timed voice state json");
        assert_eq!(wire["occupied_since"], 1_700_000_000_000_u64);
        assert!(wire.get("priority_speaking").is_none());
        let priority = VoiceStateEvent {
            priority_speaking: true,
            ..timed.clone()
        };
        assert_eq!(
            serde_json::to_value(&priority).expect("priority json")["priority_speaking"],
            true
        );
        assert!(serde_json::to_value(&priority)
            .expect("priority json")
            .get("allow_voice_replay")
            .is_none());
        let consenting = VoiceStateEvent {
            allow_voice_replay: true,
            ..priority.clone()
        };
        assert!(serde_json::to_value(&consenting)
            .expect("replay json")
            .get("allow_stream_clips")
            .is_none());
        let clippable = VoiceStateEvent {
            allow_stream_clips: true,
            ..priority.clone()
        };
        let clippable = serde_json::to_value(&clippable).expect("clips json");
        assert_eq!(clippable["allow_stream_clips"], true);
        assert!(clippable.get("allow_voice_replay").is_none());
        assert_eq!(
            serde_json::to_value(&consenting).expect("replay json")["allow_voice_replay"],
            true
        );
        assert!(serde_json::to_value(&consenting)
            .expect("replay json")
            .get("stage_role")
            .is_none());
        let staged = VoiceStateEvent {
            stage_role: Some(crate::stage::StageRole::Listener),
            request_to_speak_at: Some(1_700_000_000_000),
            ..consenting.clone()
        };
        let wire = serde_json::to_value(&staged).expect("stage json");
        assert_eq!(wire["stage_role"], "listener");
        assert_eq!(wire["request_to_speak_at"], 1_700_000_000_000_u64);
        let legacy_consent: VoiceStateEvent = serde_json::from_value(json!({
            "guild_id": "1",
            "channel_id": "3",
            "user_id": "7"
        }))
        .expect("voice state without replay consent");
        assert!(!legacy_consent.allow_voice_replay);
        assert!(!legacy_consent.allow_stream_clips);
        let update: VoiceStateUpdate = serde_json::from_value(json!({
            "guild_id": "1",
            "channel_id": "3",
            "self_stream": true,
            "self_video": true
        }))
        .expect("voice state update with video flags");
        assert!(update.self_stream && update.self_video);
        assert_eq!(update.guild_id, Some(GuildId::from_u64(1)));
        let private: VoiceStateUpdate = serde_json::from_value(json!({
            "dm_id": "8",
            "self_mute": true
        }))
        .expect("voice state update in a private call");
        assert_eq!(private.guild_id, None);
        assert_eq!(private.channel_id, None);
        assert_eq!(private.dm_id, Some(ChannelId::from_u64(8)));
        assert_eq!(private.whisper_targets, None);
        let whisper: VoiceStateUpdate = serde_json::from_value(json!({
            "guild_id": "1",
            "channel_id": "3",
            "whisper_targets": ["9", 10]
        }))
        .expect("voice state update with whisper targets");
        assert_eq!(
            whisper.whisper_targets,
            Some(vec![UserId::from_u64(9), UserId::from_u64(10)])
        );
        let whispered = VoiceWhisperEvent {
            guild_id: Some(GuildId::from_u64(1)),
            channel_id: ChannelId::from_u64(3),
            dm_id: None,
            user_id: UserId::from_u64(7),
            targets: vec![UserId::from_u64(9)],
        };
        assert_eq!(
            serde_json::to_value(&whispered).expect("whisper json"),
            json!({ "guild_id": "1", "channel_id": "3", "user_id": "7", "targets": ["9"] })
        );

        let mode = VoiceModeEvent {
            guild_id: Some(GuildId::from_u64(1)),
            channel_id: ChannelId::from_u64(3),
            dm_id: None,
            mode: crate::voice::VoiceMode::P2p,
        };
        assert_eq!(
            serde_json::to_value(mode).expect("mode json"),
            json!({ "guild_id": "1", "channel_id": "3", "mode": "p2p" })
        );
        let call = VoiceStateEvent {
            guild_id: None,
            dm_id: Some(ChannelId::from_u64(8)),
            channel_id: Some(ChannelId::from_u64(8)),
            ..moderated
        };
        let wire = serde_json::to_value(&call).expect("private voice state json");
        assert!(wire["guild_id"].is_null());
        assert_eq!(wire["dm_id"], "8");
        assert_eq!(wire["channel_id"], "8");
        let ready: ReadyEvent = serde_json::from_value(json!({
            "session_id": "s",
            "resume_gateway_url": "ws://x",
            "user": { "id": "7", "username": "alice" }
        }))
        .expect("ready without calls");
        assert!(ready.calls.is_empty());
    }

    #[test]
    fn message_events_carry_silence_and_expiry() {
        let message = Message {
            silent: true,
            expires_at: Some(9_000),
            ..Message::plain(
                MessageId::from_u64(5),
                ChannelId::from_u64(2),
                UserId::from_u64(7),
                "chut",
            )
        };
        let created = MessageCreate::new(GuildId::from_u64(1), &message);
        let wire = serde_json::to_value(&created).expect("message create json");
        assert_eq!(wire["silent"], true);
        assert_eq!(wire["expires_at"], 9_000);
        assert_eq!(created.into_message(), message);
        let loud = MessageCreate::new(
            GuildId::from_u64(1),
            &Message::plain(
                MessageId::from_u64(6),
                ChannelId::from_u64(2),
                UserId::from_u64(7),
                "salut",
            ),
        );
        let wire = serde_json::to_value(&loud).expect("loud json");
        assert!(wire.get("silent").is_none());
        assert!(wire.get("expires_at").is_none());
    }

    #[test]
    fn message_events_carry_the_whole_message() {
        let message = Message {
            reply_to: Some(MessageId::from_u64(4)),
            mentions: vec![User::named(UserId::from_u64(8), "bob")],
            mention_roles: vec![RoleId::from_u64(30)],
            mention_everyone: true,
            ..Message::plain(
                MessageId::from_u64(5),
                ChannelId::from_u64(2),
                UserId::from_u64(7),
                "salut <@8>",
            )
        };
        let created = MessageCreate::new(GuildId::from_u64(1), &message);
        let wire = serde_json::to_value(&created).expect("message create json");
        assert_eq!(wire["guild_id"], "1");
        assert_eq!(wire["reply_to"], "4");
        assert_eq!(wire["mentions"][0]["id"], "8");
        assert_eq!(wire["mention_roles"], json!(["30"]));
        assert_eq!(wire["mention_everyone"], true);
        assert_eq!(wire["attachments"], json!([]));
        assert_eq!(created.into_message(), message);

        let legacy: MessageCreate = serde_json::from_value(json!({
            "id": "5",
            "channel_id": "2",
            "guild_id": "1",
            "author_id": "7",
            "content": "salut"
        }))
        .expect("message create without the enriched fields");
        assert!(legacy.mentions.is_empty());
        assert!(!legacy.mention_everyone);

        let updated = MessageUpdate::new(GuildId::from_u64(1), &message);
        assert_eq!(updated.content, "salut <@8>");
        assert_eq!(updated.mentions, message.mentions);
        assert!(!updated.edited);
        let wire = serde_json::to_value(&updated).expect("message update json");
        assert_eq!(wire["edited"], false);
        assert!(wire.get("spoiler").is_none());
        let veiled = MessageUpdate::new(
            GuildId::from_u64(1),
            &Message {
                spoiler: true,
                ..message.clone()
            },
        );
        let veiled_wire = serde_json::to_value(&veiled).expect("message update json");
        assert_eq!(veiled_wire["spoiler"], true);
        assert_eq!(
            serde_json::from_value::<MessageUpdate>(veiled_wire).expect("round trip"),
            veiled
        );
        assert_eq!(wire["embeds"], json!([]));
        assert!(wire.get("embeds_suppressed").is_none());
        let embedded = Message {
            edited: true,
            embeds: vec![crate::embed::Embed {
                url: "https://example.org/".into(),
                kind: crate::embed::EmbedKind::Link,
                provider: crate::embed::EmbedProvider::Generic,
                site_name: Some("Example".into()),
                author_name: None,
                title: Some("Un titre".into()),
                description: None,
                theme_color: None,
                video_id: None,
                thumbnail: None,
            }],
            ..message.clone()
        };
        let announced = MessageCreate::new(GuildId::from_u64(1), &embedded);
        let wire = serde_json::to_value(&announced).expect("message create json");
        assert_eq!(wire["embeds"][0]["title"], "Un titre");
        assert_eq!(announced.into_message().embeds, embedded.embeds);
        let refreshed = MessageUpdate::new(GuildId::from_u64(1), &embedded);
        let wire = serde_json::to_value(&refreshed).expect("message update json");
        assert_eq!(wire["edited"], true);
        assert_eq!(wire["embeds"][0]["site_name"], "Example");
        assert_eq!(
            serde_json::from_value::<MessageUpdate>(wire).expect("round trip"),
            refreshed
        );
        let hidden = MessageUpdate::new(
            GuildId::from_u64(1),
            &Message {
                embeds_suppressed: true,
                ..message.clone()
            },
        );
        assert_eq!(
            serde_json::to_value(&hidden).expect("message update json")["embeds_suppressed"],
            true
        );
        let legacy_update: MessageUpdate = serde_json::from_value(json!({
            "id": "5",
            "channel_id": "2",
            "guild_id": "1",
            "content": "corrigé"
        }))
        .expect("message update of an older server");
        assert!(legacy_update.edited);
        assert!(legacy_update.embeds.is_empty());
        assert!(!legacy_update.embeds_suppressed);
        assert_eq!(
            serde_json::to_value(TypingStartEvent {
                channel_id: ChannelId::from_u64(2),
                guild_id: None,
                user_id: UserId::from_u64(7),
            })
            .expect("typing json"),
            json!({ "channel_id": "2", "guild_id": null, "user_id": "7" })
        );
        for event in [
            MESSAGE_CREATE,
            MESSAGE_UPDATE,
            MESSAGE_DELETE,
            MESSAGE_ACK,
            TYPING_START,
        ] {
            assert!(event.chars().all(|c| c.is_ascii_uppercase() || c == '_'));
        }
    }
}
