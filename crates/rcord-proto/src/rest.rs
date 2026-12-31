use crate::embed::{is_false, Embed};
use crate::ids::{AttachmentId, ChannelId, GuildId, MessageId, RoleId, ThreadId, UserId};
use crate::patch::nullable;
use crate::permissions::Permissions;
use crate::poll::{CreatePollRequest, Poll};
use crate::role_style::RoleStyle;
use crate::social::ReactionSummary;
use crate::thread::Thread;
use serde::{Deserialize, Serialize};

pub const EVERYONE_ROLE_NAME: &str = "@everyone";
pub const CHANNEL_POSITION_MAX: i32 = 10_000;
pub const CHANNEL_REORDER_MAX: usize = 200;
pub const CHANNEL_TOPIC_MAX_CHARS: usize = 1024;
pub const CHANNEL_SLOWMODE_MAX_SECS: u32 = 21_600;
pub const CHANNEL_USER_LIMIT_MAX: u32 = 99;
pub const SLOWMODE_CODE: i32 = 40031;
pub const SLOWMODE_MESSAGE: &str = "slowmode is active in this channel";
pub const DELETIONS_PACED_CODE: i32 = 40192;
pub const DELETIONS_PACED: &str =
    "too many channels, roles or webhooks deleted in a row in this server";
pub const VOICE_CHANNEL_FULL_CODE: i32 = 40032;
pub const VOICE_CHANNEL_FULL: &str = "voice channel is full";
pub const HISTORY_DEFAULT_LIMIT: u32 = 50;
pub const HISTORY_MAX_LIMIT: u32 = 100;
pub const MAX_ATTACHMENTS_PER_MESSAGE: usize = 10;
pub const VOICE_MESSAGE_MAX_DURATION_MS: u32 = 20 * 60 * 1000;
pub const VOICE_WAVEFORM_MAX_BYTES: usize = 256;
pub const SILENT_PREFIX: &str = "@silent";
pub const EPHEMERAL_TTL_CHOICES: [u64; 3] = [300, 3_600, 86_400];

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub invite_code: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub protected: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totp_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionResponse {
    pub token: String,
    pub user: User,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_expires_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct User {
    pub id: UserId,
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub custom_status: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bot: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub system: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub official: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cosmetics: Option<crate::full_profile::UserCosmetics>,
}

impl User {
    pub fn named(id: UserId, username: impl Into<String>) -> Self {
        Self {
            id,
            username: username.into(),
            display_name: None,
            avatar_url: None,
            banner_url: None,
            bio: None,
            custom_status: None,
            cosmetics: None,
            bot: false,
            system: false,
            official: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateGuildRequest {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<crate::discovery::GuildTemplate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guild {
    pub id: GuildId,
    pub name: String,
    pub owner_id: UserId,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub banner_url: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub summaries_enabled: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub summaries_adult_rooms: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateGuildRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub icon_url: Option<Option<String>>,
}

impl UpdateGuildRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.icon_url.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferOwnershipRequest {
    pub user_id: UserId,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GuildMember {
    pub guild_id: GuildId,
    pub user_id: UserId,
    pub username: String,
    pub nick: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ChannelType {
    Text,
    Voice,
    Category,
    Forum,
    Stage,
    Media,
}

impl ChannelType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Voice => "voice",
            Self::Category => "category",
            Self::Forum => "forum",
            Self::Stage => "stage",
            Self::Media => "media",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "text" => Some(Self::Text),
            "voice" => Some(Self::Voice),
            "category" => Some(Self::Category),
            "forum" => Some(Self::Forum),
            "stage" => Some(Self::Stage),
            "media" => Some(Self::Media),
            _ => None,
        }
    }

    pub const fn holds_messages(self) -> bool {
        matches!(self, Self::Text | Self::Forum | Self::Media)
    }

    pub const fn holds_posts(self) -> bool {
        matches!(self, Self::Forum | Self::Media)
    }

    pub const fn takes_spoiler_default(self) -> bool {
        matches!(self, Self::Text | Self::Forum | Self::Media)
    }

    pub const fn is_voice(self) -> bool {
        matches!(self, Self::Voice | Self::Stage)
    }

    pub const fn has_text_chat(self) -> bool {
        matches!(
            self,
            Self::Text | Self::Forum | Self::Media | Self::Voice | Self::Stage
        )
    }
}

pub const GUILD_CHANNELS_MAX: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: ChannelId,
    pub guild_id: GuildId,
    pub name: String,
    pub kind: ChannelType,
    pub parent_id: Option<ChannelId>,
    pub position: i32,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub slowmode_secs: u32,
    #[serde(default)]
    pub user_limit: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub voice_status: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_temp_voice_generator: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temp_voice_owner_id: Option<UserId>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_announcement: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub default_spoiler: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub summaries_disabled: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub voice_encrypted: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub nsfw: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub public_web: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub permission_overwrites: Vec<crate::social::PermissionOverwrite>,
}

impl Channel {
    pub fn new(
        id: ChannelId,
        guild_id: GuildId,
        name: impl Into<String>,
        kind: ChannelType,
        parent_id: Option<ChannelId>,
        position: i32,
    ) -> Self {
        Self {
            id,
            guild_id,
            name: name.into(),
            kind,
            parent_id,
            position,
            topic: String::new(),
            slowmode_secs: 0,
            user_limit: 0,
            voice_status: String::new(),
            is_temp_voice_generator: false,
            temp_voice_owner_id: None,
            is_announcement: false,
            default_spoiler: false,
            summaries_disabled: false,
            voice_encrypted: false,
            nsfw: false,
            public_web: false,
            permission_overwrites: Vec::new(),
        }
    }

    pub fn is_temporary(&self) -> bool {
        self.temp_voice_owner_id.is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlowmodeNotice {
    pub code: i32,
    pub message: String,
    pub retry_after: u64,
}

impl SlowmodeNotice {
    pub fn new(retry_after: u64) -> Self {
        Self {
            code: SLOWMODE_CODE,
            message: SLOWMODE_MESSAGE.to_string(),
            retry_after,
        }
    }

    pub fn deletions(retry_after: u64) -> Self {
        Self {
            code: DELETIONS_PACED_CODE,
            message: DELETIONS_PACED.to_string(),
            retry_after,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildAck {
    pub guild_id: GuildId,
    pub read_states: Vec<crate::social::ReadState>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateChannelRequest {
    pub name: String,
    pub kind: ChannelType,
    #[serde(default)]
    pub parent_id: Option<ChannelId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateChannelRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<i32>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_id: Option<Option<ChannelId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slowmode_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_limit: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_temp_voice_generator: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_announcement: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_spoiler: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summaries_disabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub voice_encrypted: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nsfw: Option<bool>,
}

impl UpdateChannelRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none()
            && self.position.is_none()
            && self.parent_id.is_none()
            && self.topic.is_none()
            && self.slowmode_secs.is_none()
            && self.user_limit.is_none()
            && self.is_temp_voice_generator.is_none()
            && self.is_announcement.is_none()
            && self.default_spoiler.is_none()
            && self.summaries_disabled.is_none()
            && self.voice_encrypted.is_none()
            && self.nsfw.is_none()
    }

    pub fn only_owner_fields(&self) -> bool {
        self.position.is_none()
            && self.parent_id.is_none()
            && self.topic.is_none()
            && self.slowmode_secs.is_none()
            && self.is_temp_voice_generator.is_none()
            && self.is_announcement.is_none()
            && self.default_spoiler.is_none()
            && self.summaries_disabled.is_none()
            && self.voice_encrypted.is_none()
            && self.nsfw.is_none()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelPlacement {
    pub id: ChannelId,
    pub position: i32,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub parent_id: Option<Option<ChannelId>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateMessageRequest {
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub reply_to: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<AttachmentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<CreatePollRequest>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub silent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub embeds: Vec<crate::interaction::RichEmbed>,
    #[serde(default, skip_serializing_if = "crate::layout::Components::is_empty")]
    pub components: crate::layout::Components,
    #[serde(
        default,
        deserialize_with = "crate::layout::any_flags",
        skip_serializing_if = "crate::layout::no_flags"
    )]
    pub flags: u32,
    #[serde(skip)]
    pub interaction: Option<crate::interaction::MessageInteraction>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub mention_replied_user: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub public_web: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sticker_ids: Vec<crate::chat::StickerId>,
    #[serde(skip)]
    pub forwarded: Option<crate::chat::ForwardedMessage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::interaction::AttachmentRef>,
    #[serde(skip)]
    pub files: Vec<crate::interaction::MessageFile>,
}

impl CreateMessageRequest {
    pub fn carries_app_parts(&self) -> bool {
        !self.embeds.is_empty()
            || !self.components.is_empty()
            || crate::layout::is_laid_out(self.flags)
    }
}

pub fn strip_silent_prefix(content: &str) -> Option<&str> {
    let trimmed = content.trim_start();
    let head = trimmed.get(..SILENT_PREFIX.len())?;
    if !head.eq_ignore_ascii_case(SILENT_PREFIX) {
        return None;
    }
    let rest = &trimmed[SILENT_PREFIX.len()..];
    match rest.chars().next() {
        None => Some(rest),
        Some(next) if next.is_whitespace() => Some(rest.trim_start()),
        Some(_) => None,
    }
}

pub fn is_ephemeral_ttl(ttl_secs: u64) -> bool {
    EPHEMERAL_TTL_CHOICES.contains(&ttl_secs)
}

pub fn ephemeral_expiry(now_secs: i64, ttl_secs: Option<u64>) -> Option<i64> {
    ttl_secs
        .filter(|ttl| is_ephemeral_ttl(*ttl))
        .and_then(|ttl| i64::try_from(ttl).ok())
        .map(|ttl| now_secs.saturating_add(ttl))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EditMessageRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub suppress_embeds: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embeds: Option<Vec<crate::interaction::RichEmbed>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub components: Option<crate::layout::Components>,
    #[serde(
        default,
        deserialize_with = "crate::layout::named_flags",
        skip_serializing_if = "Option::is_none"
    )]
    pub flags: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<crate::interaction::AttachmentRef>>,
    #[serde(skip)]
    pub files: Vec<crate::interaction::MessageFile>,
}

impl EditMessageRequest {
    pub fn is_empty(&self) -> bool {
        self.content.is_none()
            && self.suppress_embeds.is_none()
            && self.embeds.is_none()
            && self.components.is_none()
            && !self.asks_layout()
            && self.attachments.is_none()
            && self.files.is_empty()
    }

    pub fn asks_layout(&self) -> bool {
        self.flags.is_some_and(crate::layout::is_laid_out)
    }

    pub fn touches_app_parts(&self) -> bool {
        self.embeds.is_some()
            || self.components.is_some()
            || self.asks_layout()
            || self.attachments.is_some()
            || !self.files.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: MessageId,
    pub channel_id: ChannelId,
    pub author_id: UserId,
    pub content: String,
    pub edited: bool,
    #[serde(default)]
    pub reply_to: Option<MessageId>,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default)]
    pub reactions: Vec<ReactionSummary>,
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
    #[serde(default, skip_serializing_if = "is_false")]
    pub embeds_suppressed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread_id: Option<ThreadId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<Thread>,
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
    pub crossposted: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub spoiler: bool,
    #[serde(default, skip_serializing_if = "crate::layout::no_flags")]
    pub flags: u32,
}

impl Message {
    pub fn dress(&mut self, app: Option<crate::interaction::AppMessage>) {
        self.flags = app
            .as_ref()
            .map_or(0, crate::interaction::AppMessage::flags);
        self.app = app.map(Box::new);
    }

    pub fn plain(
        id: MessageId,
        channel_id: ChannelId,
        author_id: UserId,
        content: impl Into<String>,
    ) -> Self {
        Self {
            id,
            channel_id,
            author_id,
            content: content.into(),
            edited: false,
            reply_to: None,
            pinned: false,
            reactions: Vec::new(),
            attachments: Vec::new(),
            mentions: Vec::new(),
            mention_roles: Vec::new(),
            mention_everyone: false,
            poll: None,
            embeds: Vec::new(),
            embeds_suppressed: false,
            thread_id: None,
            thread: None,
            silent: false,
            expires_at: None,
            automod: None,
            author_bot: false,
            app: None,
            stickers: Vec::new(),
            forwarded: None,
            crossposted: false,
            spoiler: false,
            flags: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Attachment {
    pub id: AttachmentId,
    #[serde(default)]
    pub message_id: Option<MessageId>,
    pub filename: String,
    pub content_type: Option<String>,
    pub size_bytes: i64,
    #[serde(default)]
    pub width: Option<u32>,
    #[serde(default)]
    pub height: Option<u32>,
    pub url: String,
    #[serde(default)]
    pub thumb_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waveform: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub spoiler: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub sensitive: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub encrypted: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub animated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

pub const SPOILER_PREFIX: &str = "SPOILER_";

pub fn spoiler_filename(filename: &str) -> bool {
    filename
        .get(..SPOILER_PREFIX.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(SPOILER_PREFIX))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateUploadRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spoiler: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensitive: Option<bool>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MarkSensitiveRequest {
    pub sensitive: bool,
}

fn default_history_limit() -> u32 {
    HISTORY_DEFAULT_LIMIT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AroundMessagesQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub around: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<MessageId>,
    #[serde(default = "default_history_limit")]
    pub limit: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HistoryWindow {
    Latest,
    Before(MessageId),
    After(MessageId),
    Around(MessageId),
}

impl AroundMessagesQuery {
    pub fn window(&self) -> Option<HistoryWindow> {
        match (self.around, self.before, self.after) {
            (None, None, None) => Some(HistoryWindow::Latest),
            (Some(id), None, None) => Some(HistoryWindow::Around(id)),
            (None, Some(id), None) => Some(HistoryWindow::Before(id)),
            (None, None, Some(id)) => Some(HistoryWindow::After(id)),
            _ => None,
        }
    }

    pub fn bounded_limit(&self) -> i64 {
        i64::from(self.limit.clamp(1, HISTORY_MAX_LIMIT))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateInviteRequest {
    pub max_uses: Option<i64>,
    pub ttl_secs: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invite {
    pub code: String,
    pub guild_id: GuildId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteInfo {
    pub code: String,
    pub guild_id: GuildId,
    pub inviter_id: UserId,
    pub max_uses: Option<i64>,
    pub uses: i64,
    pub expires_at: Option<i64>,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildCounts {
    pub member_count: i64,
    pub online_count: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberActivities {
    pub activities: Vec<crate::presence::UserActivity>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InvitePreview {
    pub code: String,
    pub guild_id: GuildId,
    pub guild_name: String,
    pub guild_icon_url: Option<String>,
    pub guild_banner_url: Option<String>,
    pub member_count: i64,
    pub online_count: i64,
    pub inviter_name: Option<String>,
    pub expires_at: Option<i64>,
    pub max_uses: Option<i64>,
    pub uses: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub paused: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub applications: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InviteAcceptance {
    pub code: String,
    pub guild_id: GuildId,
    pub guild: Guild,
    pub joined: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub id: RoleId,
    pub guild_id: GuildId,
    pub name: String,
    pub permissions: Permissions,
    pub position: i32,
    #[serde(default)]
    pub color: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_secondary: Option<u32>,
    #[serde(default, skip_serializing_if = "RoleStyle::is_solid")]
    pub style: RoleStyle,
    #[serde(default)]
    pub hoist: bool,
    #[serde(default = "mentionable_by_default")]
    pub mentionable: bool,
}

pub fn mentionable_by_default() -> bool {
    true
}

impl Role {
    pub const fn everyone_id(guild_id: GuildId) -> RoleId {
        guild_id
    }

    pub fn everyone(guild_id: GuildId) -> Self {
        Self {
            id: Self::everyone_id(guild_id),
            guild_id,
            name: EVERYONE_ROLE_NAME.to_string(),
            permissions: Permissions::everyone_default(),
            position: 0,
            color: 0,
            color_secondary: None,
            style: RoleStyle::Solid,
            hoist: false,
            mentionable: true,
        }
    }

    pub fn is_everyone(&self) -> bool {
        self.id == Self::everyone_id(self.guild_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn guilds_and_channels_carry_string_identifiers() {
        let guild = Guild {
            id: GuildId::from_u64(10),
            name: "HQ".into(),
            owner_id: UserId::from_u64(7),
            icon_url: None,
            banner_url: None,
            summaries_enabled: false,
            summaries_adult_rooms: false,
        };
        assert_eq!(
            serde_json::to_value(&guild).expect("guild json"),
            json!({ "id": "10", "name": "HQ", "owner_id": "7", "icon_url": null, "banner_url": null })
        );
        let legacy: Guild =
            serde_json::from_value(json!({ "id": 10, "name": "HQ", "owner_id": 7 }))
                .expect("guild without icon and with numeric identifiers");
        assert_eq!(legacy, guild);

        let channel = Channel {
            topic: "Annonces de la semaine".into(),
            slowmode_secs: 30,
            ..Channel::new(
                ChannelId::from_u64(30),
                guild.id,
                "general",
                ChannelType::Text,
                Some(ChannelId::from_u64(29)),
                2,
            )
        };
        assert_eq!(
            serde_json::to_value(&channel).expect("channel json"),
            json!({
                "id": "30",
                "guild_id": "10",
                "name": "general",
                "kind": "text",
                "parent_id": "29",
                "position": 2,
                "topic": "Annonces de la semaine",
                "slowmode_secs": 30,
                "user_limit": 0
            })
        );
        let legacy: Channel = serde_json::from_value(json!({
            "id": "30",
            "guild_id": "10",
            "name": "general",
            "kind": "text",
            "parent_id": "29",
            "position": 2
        }))
        .expect("channel of an older server");
        assert_eq!(legacy.topic, "");
        assert_eq!((legacy.slowmode_secs, legacy.user_limit), (0, 0));
        let notice = SlowmodeNotice::new(12);
        assert_eq!(
            serde_json::to_value(&notice).expect("slowmode json"),
            json!({ "code": SLOWMODE_CODE, "message": SLOWMODE_MESSAGE, "retry_after": 12 })
        );
        for kind in [
            ChannelType::Text,
            ChannelType::Voice,
            ChannelType::Category,
            ChannelType::Forum,
            ChannelType::Stage,
            ChannelType::Media,
        ] {
            assert_eq!(ChannelType::parse(kind.as_str()), Some(kind));
        }
        assert!(ChannelType::Media.holds_posts() && ChannelType::Forum.holds_posts());
        assert!(!ChannelType::Text.holds_posts() && ChannelType::Media.holds_messages());
        assert!(
            ChannelType::Media.takes_spoiler_default()
                && !ChannelType::Voice.takes_spoiler_default()
        );
        assert_eq!(ChannelType::parse("announcement"), None);
        assert!(ChannelType::Forum.holds_messages() && ChannelType::Text.holds_messages());
        assert!(!ChannelType::Voice.holds_messages() && !ChannelType::Category.holds_messages());
        assert!(!ChannelType::Stage.holds_messages());
        assert!(ChannelType::Voice.has_text_chat() && ChannelType::Stage.has_text_chat());
        assert!(!ChannelType::Category.has_text_chat());
        let plain = Channel::new(
            ChannelId::from_u64(5),
            GuildId::from_u64(1),
            "vocal",
            ChannelType::Voice,
            None,
            0,
        );
        let encoded = serde_json::to_value(&plain).expect("json");
        assert!(encoded.get("voice_status").is_none() && encoded.get("is_announcement").is_none());
        assert!(encoded.get("default_spoiler").is_none());
        assert!(!plain.is_temporary());
        assert!(ChannelType::Stage.is_voice() && ChannelType::Voice.is_voice());
        assert!(!ChannelType::Text.is_voice() && !ChannelType::Forum.is_voice());
    }

    #[test]
    fn guild_and_channel_patches_distinguish_absent_fields_from_cleared_ones() {
        let rename: UpdateGuildRequest =
            serde_json::from_value(json!({ "name": "Annexe" })).expect("guild rename");
        assert_eq!(rename.name.as_deref(), Some("Annexe"));
        assert_eq!(rename.icon_url, None);
        assert!(!rename.is_empty());
        let cleared: UpdateGuildRequest =
            serde_json::from_value(json!({ "icon_url": null })).expect("icon removal");
        assert_eq!(cleared.icon_url, Some(None));
        assert!(serde_json::from_value::<UpdateGuildRequest>(json!({}))
            .expect("empty patch")
            .is_empty());

        let moved: UpdateChannelRequest =
            serde_json::from_value(json!({ "parent_id": "12", "position": 3 }))
                .expect("channel move");
        assert_eq!(moved.parent_id, Some(Some(ChannelId::from_u64(12))));
        assert_eq!(moved.position, Some(3));
        assert_eq!(moved.name, None);
        let detached: UpdateChannelRequest =
            serde_json::from_value(json!({ "parent_id": null })).expect("channel detach");
        assert_eq!(detached.parent_id, Some(None));
        assert!(serde_json::from_value::<UpdateChannelRequest>(json!({}))
            .expect("empty patch")
            .is_empty());
        assert_eq!(
            serde_json::to_value(&detached).expect("patch json"),
            json!({ "parent_id": null })
        );
        let settings: UpdateChannelRequest =
            serde_json::from_value(json!({ "topic": "", "slowmode_secs": 10, "user_limit": 5 }))
                .expect("channel settings");
        assert_eq!(settings.topic.as_deref(), Some(""));
        assert_eq!(settings.slowmode_secs, Some(10));
        assert_eq!(settings.user_limit, Some(5));
        assert!(!settings.is_empty());

        let placements: Vec<ChannelPlacement> = serde_json::from_value(json!([
            { "id": "5", "position": 0 },
            { "id": 6, "position": 1, "parent_id": null },
            { "id": "7", "position": 2, "parent_id": "5" }
        ]))
        .expect("placements");
        assert_eq!(placements[0].parent_id, None);
        assert_eq!(placements[1].parent_id, Some(None));
        assert_eq!(placements[2].parent_id, Some(Some(ChannelId::from_u64(5))));
    }

    #[test]
    fn messages_expose_attachments_and_resolved_mentions() {
        let legacy: Message = serde_json::from_value(json!({
            "id": "5",
            "channel_id": "2",
            "author_id": "7",
            "content": "salut",
            "edited": false
        }))
        .expect("message without the enriched fields");
        assert_eq!(
            legacy,
            Message::plain(
                MessageId::from_u64(5),
                ChannelId::from_u64(2),
                UserId::from_u64(7),
                "salut"
            )
        );

        let attachment = Attachment {
            id: AttachmentId::from_u64(9),
            message_id: Some(MessageId::from_u64(5)),
            filename: "photo.png".into(),
            content_type: Some("image/png".into()),
            size_bytes: 1_024,
            width: Some(640),
            height: Some(480),
            url: "/api/v1/attachments/9/download?exp=10&sig=ab".into(),
            thumb_url: Some("/api/v1/attachments/9/download?thumb=1&exp=10&sig=cd".into()),
            duration_ms: None,
            waveform: None,
            spoiler: false,
            sensitive: false,
            encrypted: false,
            animated: false,
            description: None,
        };
        assert!(spoiler_filename("SPOILER_photo.png"));
        assert!(spoiler_filename("spoiler_photo.png"));
        assert!(!spoiler_filename("photo_SPOILER.png"));
        assert!(!spoiler_filename("SPOIL"));
        assert!(!spoiler_filename("é"));
        let veiled = Attachment {
            spoiler: true,
            ..attachment.clone()
        };
        assert_eq!(
            serde_json::to_value(&veiled).expect("veiled")["spoiler"],
            true
        );
        assert!(serde_json::to_value(&attachment)
            .expect("plain")
            .get("spoiler")
            .is_none());
        let rich = Message {
            attachments: vec![attachment],
            mentions: vec![User::named(UserId::from_u64(8), "bob")],
            mention_roles: vec![RoleId::from_u64(30)],
            mention_everyone: true,
            ..legacy
        };
        let wire = serde_json::to_value(&rich).expect("message json");
        assert_eq!(wire["attachments"][0]["id"], "9");
        assert_eq!(wire["attachments"][0]["message_id"], "5");
        assert_eq!(wire["attachments"][0]["width"], 640);
        assert_eq!(wire["mentions"][0]["id"], "8");
        assert_eq!(wire["mention_roles"], json!(["30"]));
        assert_eq!(wire["mention_everyone"], true);
        assert_eq!(
            serde_json::from_value::<Message>(wire).expect("round trip"),
            rich
        );

        let pending: Attachment = serde_json::from_value(json!({
            "id": "9",
            "filename": "notes.txt",
            "content_type": null,
            "size_bytes": 3,
            "url": "/api/v1/attachments/9/download?exp=10&sig=ab"
        }))
        .expect("pending attachment");
        assert_eq!(pending.message_id, None);
        assert_eq!(pending.thumb_url, None);
        assert_eq!(pending.width, None);
    }

    #[test]
    fn message_requests_accept_attachments_without_content() {
        let bare: CreateMessageRequest =
            serde_json::from_value(json!({ "content": "bonjour" })).expect("plain request");
        assert_eq!(bare.reply_to, None);
        assert!(bare.attachment_ids.is_empty());
        assert_eq!(
            serde_json::to_value(&bare).expect("request json"),
            json!({ "content": "bonjour", "reply_to": null })
        );
        let files: CreateMessageRequest =
            serde_json::from_value(json!({ "attachment_ids": ["4", 5], "reply_to": "3" }))
                .expect("attachment request");
        assert_eq!(files.content, "");
        assert_eq!(files.reply_to, Some(MessageId::from_u64(3)));
        assert_eq!(
            files.attachment_ids,
            [AttachmentId::from_u64(4), AttachmentId::from_u64(5)]
        );
    }

    #[test]
    fn history_queries_name_at_most_one_anchor() {
        let latest: AroundMessagesQuery = serde_json::from_value(json!({})).expect("empty query");
        assert_eq!(latest.limit, HISTORY_DEFAULT_LIMIT);
        assert_eq!(latest.window(), Some(HistoryWindow::Latest));
        let around: AroundMessagesQuery =
            serde_json::from_value(json!({ "around": "12", "limit": 500 })).expect("around query");
        assert_eq!(
            around.window(),
            Some(HistoryWindow::Around(MessageId::from_u64(12)))
        );
        assert_eq!(around.bounded_limit(), i64::from(HISTORY_MAX_LIMIT));
        let before: AroundMessagesQuery =
            serde_json::from_value(json!({ "before": 12, "limit": 0 })).expect("before query");
        assert_eq!(
            before.window(),
            Some(HistoryWindow::Before(MessageId::from_u64(12)))
        );
        assert_eq!(before.bounded_limit(), 1);
        let after: AroundMessagesQuery =
            serde_json::from_value(json!({ "after": "12" })).expect("after query");
        assert_eq!(
            after.window(),
            Some(HistoryWindow::After(MessageId::from_u64(12)))
        );
        let ambiguous: AroundMessagesQuery =
            serde_json::from_value(json!({ "around": "12", "before": "13" }))
                .expect("ambiguous query");
        assert_eq!(ambiguous.window(), None);
    }

    #[test]
    fn the_everyone_role_shares_the_identifier_of_its_guild() {
        let guild_id = GuildId::from_u64(77);
        let everyone = Role::everyone(guild_id);
        assert!(everyone.is_everyone());
        assert_eq!(everyone.id, guild_id);
        assert_eq!(everyone.name, EVERYONE_ROLE_NAME);
        assert_eq!(everyone.permissions, Permissions::everyone_default());
        assert_eq!(everyone.position, 0);
        let moderators = Role {
            id: RoleId::from_u64(78),
            ..everyone.clone()
        };
        assert!(!moderators.is_everyone());
        assert_eq!(
            serde_json::to_value(&everyone).expect("role json")["id"],
            json!("77")
        );
    }

    #[test]
    fn silent_prefixes_and_disappearing_delays_are_recognised() {
        assert_eq!(strip_silent_prefix("@silent chut"), Some("chut"));
        assert_eq!(strip_silent_prefix("  @SILENT   chut  "), Some("chut  "));
        assert_eq!(strip_silent_prefix("@silent"), Some(""));
        assert_eq!(strip_silent_prefix("@silent\nligne"), Some("ligne"));
        assert_eq!(strip_silent_prefix("@silently"), None);
        assert_eq!(strip_silent_prefix("bonjour @silent"), None);
        assert_eq!(strip_silent_prefix("@sil"), None);
        assert_eq!(strip_silent_prefix("@siléncieux"), None);
        assert!(EPHEMERAL_TTL_CHOICES
            .iter()
            .all(|ttl| is_ephemeral_ttl(*ttl)));
        assert!(!is_ephemeral_ttl(0));
        assert!(!is_ephemeral_ttl(60));
        assert_eq!(ephemeral_expiry(1_000, Some(300)), Some(1_300));
        assert_eq!(ephemeral_expiry(1_000, Some(86_400)), Some(87_400));
        assert_eq!(ephemeral_expiry(1_000, Some(42)), None);
        assert_eq!(ephemeral_expiry(1_000, None), None);
        let request: CreateMessageRequest =
            serde_json::from_value(json!({ "content": "x", "silent": true, "ttl_secs": 3600 }))
                .expect("request");
        assert!(request.silent);
        assert_eq!(request.ttl_secs, Some(3_600));
        let plain: CreateMessageRequest =
            serde_json::from_value(json!({ "content": "x" })).expect("plain");
        assert!(!plain.silent);
        assert_eq!(plain.ttl_secs, None);
        let quiet = Message {
            silent: true,
            expires_at: Some(1_300),
            ..Message::plain(
                MessageId::from_u64(5),
                ChannelId::from_u64(2),
                UserId::from_u64(7),
                "chut",
            )
        };
        let wire = serde_json::to_value(&quiet).expect("message");
        assert_eq!(wire["silent"], json!(true));
        assert_eq!(wire["expires_at"], json!(1_300));
        let loud = serde_json::to_value(Message::plain(
            MessageId::from_u64(5),
            ChannelId::from_u64(2),
            UserId::from_u64(7),
            "salut",
        ))
        .expect("loud");
        assert!(loud.get("silent").is_none());
        assert!(loud.get("expires_at").is_none());
    }
}
