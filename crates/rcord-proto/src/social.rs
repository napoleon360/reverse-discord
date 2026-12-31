use crate::e2ee::EncryptedPayload;
use crate::embed::{edited_by_default, is_false, Embed};
use crate::full_profile::ProfileDetails;
use crate::gateway::PresenceStatus;
use crate::ids::{AttachmentId, ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use crate::notices::SystemCard;
use crate::patch::nullable;
use crate::permissions::Permissions;
use crate::poll::{CreatePollRequest, Poll};
use crate::presence::PresenceView;
use crate::rest::{Attachment, Message, User};
use crate::system::SystemNoticeKind;
use serde::{Deserialize, Serialize};

pub const REACTION_ADD: &str = "REACTION_ADD";
pub const REACTION_REMOVE: &str = "REACTION_REMOVE";
pub const DM_MESSAGE_CREATE: &str = "DM_MESSAGE_CREATE";
pub const DM_MESSAGE_UPDATE: &str = "DM_MESSAGE_UPDATE";
pub const DM_MESSAGE_DELETE: &str = "DM_MESSAGE_DELETE";
pub const DM_REACTION_ADD: &str = "DM_REACTION_ADD";
pub const DM_REACTION_REMOVE: &str = "DM_REACTION_REMOVE";
pub const DM_PINS_UPDATE: &str = "DM_PINS_UPDATE";
pub const DM_UPDATE: &str = "DM_UPDATE";
pub const DM_DELETE: &str = "DM_DELETE";
pub const GROUP_DM_MAX_MEMBERS: usize = 10;
pub const USER_NOTE_MAX_CHARS: usize = 256;
pub const SELF_RECIPIENT: &str = "@me";
pub const SEARCH_BOUND_ID_FLOOR: u64 = 100_000_000_000_000;
pub const FRIEND_UPDATE: &str = "FRIEND_UPDATE";
pub const CLOSE_FRIENDS_UPDATE: &str = "CLOSE_FRIENDS_UPDATE";
pub const CLOSE_FRIENDS_MAX: usize = 50;
pub const VOICE_SPEAKING: &str = "VOICE_SPEAKING";
pub const CHANNEL_PINS_UPDATE: &str = "CHANNEL_PINS_UPDATE";
pub const REACTION_USERS_MAX: usize = 100;

pub const BIO_MAX_CHARS: usize = 190;
pub const CUSTOM_STATUS_MAX_CHARS: usize = 128;
pub const DISPLAY_NAME_MAX_CHARS: usize = 32;
pub const ROLE_COLOR_MAX: u32 = 0x00FF_FFFF;
pub const SEARCH_DEFAULT_LIMIT: u32 = 25;
pub const SEARCH_MAX_LIMIT: u32 = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RelationshipKind {
    PendingOut,
    PendingIn,
    Friend,
    Blocked,
}

impl RelationshipKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PendingOut => "pending_out",
            Self::PendingIn => "pending_in",
            Self::Friend => "friend",
            Self::Blocked => "blocked",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pending_out" => Some(Self::PendingOut),
            "pending_in" => Some(Self::PendingIn),
            "friend" => Some(Self::Friend),
            "blocked" => Some(Self::Blocked),
            _ => None,
        }
    }

    pub const fn mirrored(self) -> Option<Self> {
        match self {
            Self::PendingOut => Some(Self::PendingIn),
            Self::PendingIn => Some(Self::PendingOut),
            Self::Friend => Some(Self::Friend),
            Self::Blocked => None,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Relationship {
    pub user: User,
    pub kind: RelationshipKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<PresenceStatus>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nickname: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FriendRequest {
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub user_id: Option<UserId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloseFriendsUpdateEvent {
    pub close_friends: Vec<UserId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct FriendUpdateEvent {
    pub user: User,
    pub kind: Option<RelationshipKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<PresenceStatus>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DmChannel {
    pub id: ChannelId,
    pub is_group: bool,
    pub name: Option<String>,
    pub recipients: Vec<User>,
    #[serde(default)]
    pub owner_id: Option<UserId>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub saved_notes: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_encrypted: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub is_system_dm: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub call_encrypted: bool,
}

pub const SAVED_NOTES_NO_CALLS: &str = "the saved messages channel has no calls";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateDmRequest {
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub name: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_encrypted: Option<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmDeleteEvent {
    pub id: ChannelId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserProfile {
    #[serde(flatten)]
    pub user: User,
    #[serde(default)]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub presence: Option<PresenceView>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<ProfileDetails>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateNoteRequest {
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserNote {
    pub target_id: UserId,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutualGuild {
    pub id: GuildId,
    pub name: String,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mutuals {
    #[serde(default)]
    pub guilds: Vec<MutualGuild>,
    #[serde(default)]
    pub friends: Vec<User>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenDmRequest {
    pub recipient_ids: Vec<UserId>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateDmRequest {
    pub recipient_id: UserId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmMessage {
    pub id: MessageId,
    pub dm_id: ChannelId,
    pub author_id: UserId,
    pub content: String,
    #[serde(default)]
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
    #[serde(default, skip_serializing_if = "is_false")]
    pub silent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted: Option<Box<EncryptedPayload>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_notice_kind: Option<SystemNoticeKind>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_card: Option<Box<SystemCard>>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stickers: Vec<crate::chat::StickerItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forwarded: Option<Box<crate::chat::ForwardedMessage>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<Box<crate::interaction::AppMessage>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_event: Option<crate::summaries::GroupEvent>,
    #[serde(default, skip_serializing_if = "crate::layout::no_flags")]
    pub flags: u32,
}

impl DmMessage {
    pub fn dress(&mut self, app: Option<crate::interaction::AppMessage>) {
        self.flags = app
            .as_ref()
            .map_or(0, crate::interaction::AppMessage::flags);
        self.app = app.map(Box::new);
    }

    pub fn plain(
        id: MessageId,
        dm_id: ChannelId,
        author_id: UserId,
        content: impl Into<String>,
    ) -> Self {
        Self {
            id,
            dm_id,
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
            silent: false,
            expires_at: None,
            encrypted: None,
            system_notice_kind: None,
            system_card: None,
            stickers: Vec::new(),
            forwarded: None,
            app: None,
            group_event: None,
            flags: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateDmMessageRequest {
    #[serde(default)]
    pub content: String,
    #[serde(default, alias = "reply_to_id")]
    pub reply_to: Option<MessageId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachment_ids: Vec<AttachmentId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub poll: Option<CreatePollRequest>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub silent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttl_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encrypted: Option<EncryptedPayload>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub mention_replied_user: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sticker_ids: Vec<crate::chat::StickerId>,
    #[serde(skip)]
    pub forwarded: Option<crate::chat::ForwardedMessage>,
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<crate::interaction::AttachmentRef>,
    #[serde(skip)]
    pub files: Vec<crate::interaction::MessageFile>,
}

impl CreateDmMessageRequest {
    pub fn carries_app_parts(&self) -> bool {
        !self.embeds.is_empty()
            || !self.components.is_empty()
            || !self.files.is_empty()
            || crate::layout::is_laid_out(self.flags)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DmMessageCreateEvent {
    pub channel: DmChannel,
    pub message: DmMessage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmMessageUpdateEvent {
    pub id: MessageId,
    pub dm_id: ChannelId,
    pub content: String,
    #[serde(default)]
    pub mentions: Vec<User>,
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
    #[serde(default, skip_serializing_if = "crate::layout::no_flags")]
    pub flags: u32,
}

impl DmMessageUpdateEvent {
    pub fn new(message: &DmMessage) -> Self {
        Self {
            id: message.id,
            dm_id: message.dm_id,
            content: message.content.clone(),
            mentions: message.mentions.clone(),
            mention_everyone: message.mention_everyone,
            edited: message.edited,
            embeds: message.embeds.clone(),
            embeds_suppressed: message.embeds_suppressed,
            app: message.app.clone(),
            flags: message.flags,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmMessageDeleteEvent {
    pub id: MessageId,
    pub dm_id: ChannelId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmReactionEvent {
    pub dm_id: ChannelId,
    pub message_id: MessageId,
    pub user_id: UserId,
    pub emoji: String,
    #[serde(default)]
    pub burst: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmPinsUpdateEvent {
    pub dm_id: ChannelId,
    pub message_id: MessageId,
    pub pinned: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadState {
    pub channel_id: ChannelId,
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    #[serde(default)]
    pub last_read_message_id: Option<MessageId>,
    #[serde(default)]
    pub last_message_id: Option<MessageId>,
    #[serde(default)]
    pub mention_count: u32,
    #[serde(default)]
    pub unread_count: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub manual: bool,
}

impl ReadState {
    pub fn is_unread(&self) -> bool {
        match (self.last_message_id, self.last_read_message_id) {
            (Some(last), Some(read)) => last > read,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AckRequest {
    #[serde(default)]
    pub message_id: Option<MessageId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionSummary {
    pub emoji: String,
    pub count: u32,
    #[serde(default)]
    pub count_details: ReactionCountDetails,
    #[serde(default)]
    pub me: bool,
    #[serde(default)]
    pub me_burst: bool,
}

impl ReactionSummary {
    pub fn normal(emoji: impl Into<String>, count: u32, me: bool) -> Self {
        Self {
            emoji: emoji.into(),
            count,
            count_details: ReactionCountDetails {
                normal: count,
                burst: 0,
            },
            me,
            me_burst: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionCountDetails {
    #[serde(default)]
    pub normal: u32,
    #[serde(default)]
    pub burst: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionUsers {
    pub emoji: String,
    pub count: u32,
    pub users: Vec<User>,
    #[serde(default)]
    pub burst: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    pub user_id: UserId,
    pub emoji: String,
    #[serde(default)]
    pub burst: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelPinsUpdateEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    pub pinned: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProfileRequest {
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub display_name: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub avatar_url: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub banner_url: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub bio: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub custom_status: Option<Option<String>>,
}

impl UpdateProfileRequest {
    pub fn is_empty(&self) -> bool {
        self.display_name.is_none()
            && self.avatar_url.is_none()
            && self.banner_url.is_none()
            && self.bio.is_none()
            && self.custom_status.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleSpec {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub color_secondary: Option<Option<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<crate::role_style::RoleStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hoist: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<Permissions>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mentionable: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemberRoles {
    pub user_id: UserId,
    pub role_ids: Vec<RoleId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OverwriteTarget {
    Role,
    Member,
}

impl OverwriteTarget {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Role => "role",
            Self::Member => "member",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "role" => Some(Self::Role),
            "member" => Some(Self::Member),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelOverwrite {
    pub channel_id: ChannelId,
    pub target_id: Snowflake,
    pub target_kind: OverwriteTarget,
    pub allow: Permissions,
    pub deny: Permissions,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverwriteSpec {
    pub target_kind: OverwriteTarget,
    #[serde(default = "Permissions::empty")]
    pub allow: Permissions,
    #[serde(default = "Permissions::empty")]
    pub deny: Permissions,
}

pub const OVERWRITE_NOT_HELD_CODE: i32 = 40112;
pub const OVERWRITE_NOT_HELD: &str =
    "you can only allow or deny permissions you hold in this channel, its category or the server";
pub const OVERWRITE_MANAGE_ROLES_CODE: i32 = 40113;
pub const OVERWRITE_MANAGE_ROLES: &str =
    "only administrators can allow or deny manage roles in a channel";
pub const OVERWRITE_ROLE_ABOVE_CODE: i32 = 40114;
pub const OVERWRITE_ROLE_ABOVE: &str = "this role is placed above your highest role";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionOverwriteRequest {
    #[serde(rename = "type")]
    pub kind: u8,
    #[serde(default = "Permissions::empty")]
    pub allow: Permissions,
    #[serde(default = "Permissions::empty")]
    pub deny: Permissions,
}

impl PermissionOverwriteRequest {
    pub fn spec(self) -> Option<OverwriteSpec> {
        let target_kind = match self.kind {
            0 => OverwriteTarget::Role,
            1 => OverwriteTarget::Member,
            _ => return None,
        };
        Some(OverwriteSpec {
            target_kind,
            allow: self.allow,
            deny: self.deny,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionOverwrite {
    pub id: Snowflake,
    #[serde(rename = "type")]
    pub kind: u8,
    pub allow: Permissions,
    pub deny: Permissions,
}

impl From<&ChannelOverwrite> for PermissionOverwrite {
    fn from(overwrite: &ChannelOverwrite) -> Self {
        Self {
            id: overwrite.target_id,
            kind: match overwrite.target_kind {
                OverwriteTarget::Role => 0,
                OverwriteTarget::Member => 1,
            },
            allow: overwrite.allow,
            deny: overwrite.deny,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelPermissions {
    pub channel_id: ChannelId,
    pub permissions: Permissions,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchSort {
    #[default]
    Relevance,
    Date,
}

fn default_search_limit() -> u32 {
    SEARCH_DEFAULT_LIMIT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchHas {
    File,
    Image,
    Link,
    Embed,
}

impl SearchHas {
    pub const ALL: [Self; 4] = [Self::File, Self::Image, Self::Link, Self::Embed];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Image => "image",
            Self::Link => "link",
            Self::Embed => "embed",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|has| has.as_str() == raw)
    }
}

const SEARCH_BOUND_SECONDS_MAX: u64 = 99_999_999_999;

pub fn search_bound_id(raw: Snowflake) -> MessageId {
    let value = raw.as_u64();
    if value >= SEARCH_BOUND_ID_FLOOR {
        return raw;
    }
    let millis = if value <= SEARCH_BOUND_SECONDS_MAX {
        value.saturating_mul(1000)
    } else {
        value
    };
    MessageId::from_u64(millis.saturating_sub(crate::ids::RCORD_EPOCH_MS) << 22)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchFilters {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<UserId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has: Option<SearchHas>,
}

impl SearchFilters {
    pub fn is_empty(&self) -> bool {
        self.author_id.is_none()
            && self.before.is_none()
            && self.after.is_none()
            && self.has.is_none()
    }

    pub fn before_id(&self) -> Option<MessageId> {
        self.before.map(search_bound_id)
    }

    pub fn after_id(&self) -> Option<MessageId> {
        self.after.map(search_bound_id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub sort: SearchSort,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
    #[serde(default)]
    pub offset: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<UserId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has: Option<SearchHas>,
}

impl SearchQuery {
    pub fn filters(&self) -> SearchFilters {
        SearchFilters {
            author_id: self.author_id,
            before: self.before,
            after: self.after,
            has: self.has,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchHit {
    pub message: Message,
    pub score: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SearchResults {
    pub total: u64,
    pub offset: u32,
    pub limit: u32,
    pub hits: Vec<SearchHit>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DmSearchQuery {
    #[serde(default)]
    pub q: String,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    #[serde(default)]
    pub sort: SearchSort,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
    #[serde(default)]
    pub offset: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_id: Option<UserId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<Snowflake>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has: Option<SearchHas>,
}

impl DmSearchQuery {
    pub fn filters(&self) -> SearchFilters {
        SearchFilters {
            author_id: self.author_id,
            before: self.before,
            after: self.after,
            has: self.has,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DmSearchHit {
    pub message: DmMessage,
    pub score: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DmSearchResults {
    pub total: u64,
    pub offset: u32,
    pub limit: u32,
    pub hits: Vec<DmSearchHit>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSpeakingRequest {
    pub speaking: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSpeakingEvent {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub user_id: UserId,
    pub speaking: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn relationship_kinds_round_trip_and_mirror() {
        for kind in [
            RelationshipKind::PendingOut,
            RelationshipKind::PendingIn,
            RelationshipKind::Friend,
            RelationshipKind::Blocked,
        ] {
            assert_eq!(RelationshipKind::parse(kind.as_str()), Some(kind));
            assert_eq!(
                serde_json::to_value(kind).expect("kind json"),
                json!(kind.as_str())
            );
        }
        assert_eq!(RelationshipKind::parse("enemy"), None);
        assert_eq!(
            RelationshipKind::PendingOut.mirrored(),
            Some(RelationshipKind::PendingIn)
        );
        assert_eq!(
            RelationshipKind::PendingIn.mirrored(),
            Some(RelationshipKind::PendingOut)
        );
        assert_eq!(
            RelationshipKind::Friend.mirrored(),
            Some(RelationshipKind::Friend)
        );
        assert_eq!(RelationshipKind::Blocked.mirrored(), None);
    }

    #[test]
    fn profile_updates_distinguish_absent_fields_from_cleared_ones() {
        let update: UpdateProfileRequest =
            serde_json::from_value(json!({ "bio": null, "custom_status": "en pause" }))
                .expect("profile update");
        assert_eq!(update.bio, Some(None));
        assert_eq!(update.custom_status, Some(Some("en pause".into())));
        assert_eq!(update.display_name, None);
        assert_eq!(update.avatar_url, None);
        assert!(!update.is_empty());
        assert_eq!(
            serde_json::to_value(&update).expect("profile json"),
            json!({ "bio": null, "custom_status": "en pause" })
        );
        let empty: UpdateProfileRequest = serde_json::from_value(json!({})).expect("empty update");
        assert!(empty.is_empty());
    }

    #[test]
    fn role_specs_and_overwrites_use_numeric_permission_masks() {
        let spec: RoleSpec = serde_json::from_value(json!({
            "name": "Modération",
            "color": 15_105_570,
            "hoist": true,
            "permissions": Permissions::MANAGE_MESSAGES.bits()
        }))
        .expect("role spec");
        assert_eq!(spec.name.as_deref(), Some("Modération"));
        assert_eq!(spec.color, Some(0x00E6_7E22));
        assert_eq!(spec.hoist, Some(true));
        assert_eq!(spec.position, None);
        assert_eq!(spec.permissions, Some(Permissions::MANAGE_MESSAGES));

        let overwrite: OverwriteSpec =
            serde_json::from_value(json!({ "target_kind": "member", "deny": 2 }))
                .expect("overwrite spec");
        assert_eq!(overwrite.target_kind, OverwriteTarget::Member);
        assert!(overwrite.allow.is_empty());
        assert_eq!(overwrite.deny, Permissions::SEND_MESSAGES);
        assert_eq!(OverwriteTarget::parse("role"), Some(OverwriteTarget::Role));
        assert_eq!(OverwriteTarget::parse("guild"), None);
    }

    #[test]
    fn search_queries_default_to_relevance_and_a_bounded_page() {
        let query: SearchQuery =
            serde_json::from_value(json!({ "q": "rust" })).expect("search query");
        assert_eq!(query.sort, SearchSort::Relevance);
        assert_eq!(query.limit, SEARCH_DEFAULT_LIMIT);
        assert_eq!(query.offset, 0);
        assert_eq!(query.channel_id, None);
        let dated: SearchQuery =
            serde_json::from_value(json!({ "q": "rust", "sort": "date", "channel_id": "7" }))
                .expect("dated query");
        assert_eq!(dated.sort, SearchSort::Date);
        assert_eq!(dated.channel_id, Some(ChannelId::from_u64(7)));
        let numeric: SearchQuery =
            serde_json::from_value(json!({ "q": "rust", "channel_id": 7 })).expect("numeric id");
        assert_eq!(numeric.channel_id, Some(ChannelId::from_u64(7)));
        assert!(query.filters().is_empty());
    }

    #[test]
    fn search_filters_accept_identifiers_and_timestamps_as_bounds() {
        let filtered: SearchQuery = serde_json::from_value(json!({
            "author_id": "7",
            "before": "1800000000",
            "after": "1800000000000",
            "has": "image"
        }))
        .expect("filters without text");
        assert_eq!(filtered.q, "");
        let filters = filtered.filters();
        assert!(!filters.is_empty());
        assert_eq!(filters.author_id, Some(UserId::from_u64(7)));
        assert_eq!(filters.has, Some(SearchHas::Image));
        let expected = (1_800_000_000_000 - crate::ids::RCORD_EPOCH_MS) << 22;
        assert_eq!(filters.before_id(), Some(MessageId::from_u64(expected)));
        assert_eq!(filters.after_id(), Some(MessageId::from_u64(expected)));
        assert_eq!(
            MessageId::from_u64(expected).timestamp_ms(),
            1_800_000_000_000
        );
        let exact = Snowflake::from_u64(SEARCH_BOUND_ID_FLOOR + 5);
        assert_eq!(search_bound_id(exact), exact);
        assert_eq!(
            search_bound_id(Snowflake::from_u64(0)),
            MessageId::from_u64(0)
        );
        for has in SearchHas::ALL {
            assert_eq!(SearchHas::parse(has.as_str()), Some(has));
        }
        assert_eq!(SearchHas::parse("video"), None);
        assert!(serde_json::from_value::<DmSearchQuery>(json!({ "has": "video" })).is_err());
        let direct: DmSearchQuery =
            serde_json::from_value(json!({ "has": "link", "dm_id": "4" })).expect("dm filters");
        assert_eq!(direct.filters().has, Some(SearchHas::Link));
    }

    #[test]
    fn group_conversations_and_profiles_keep_their_wire_shape() {
        let legacy: DmChannel = serde_json::from_value(json!({
            "id": "9",
            "is_group": true,
            "name": null,
            "recipients": []
        }))
        .expect("conversation of an older server");
        assert_eq!(legacy.owner_id, None);
        assert_eq!(legacy.icon_url, None);
        let rename: UpdateDmRequest =
            serde_json::from_value(json!({ "name": null })).expect("cleared name");
        assert_eq!(rename.name, Some(None));
        assert_eq!(
            serde_json::from_value::<UpdateDmRequest>(json!({})).expect("empty"),
            UpdateDmRequest::default()
        );
        let profile = UserProfile {
            user: User::named(UserId::from_u64(8), "bob"),
            note: Some("collègue".into()),
            presence: None,
            details: None,
        };
        let wire = serde_json::to_value(&profile).expect("profile json");
        assert!(wire.get("presence").is_none());
        assert!(wire.get("details").is_none());
        assert_eq!(wire["id"], "8");
        assert_eq!(wire["username"], "bob");
        assert_eq!(wire["note"], "collègue");
        let plain: User = serde_json::from_value(wire).expect("profile read as a user");
        assert_eq!(plain.username, "bob");
        let role: RoleSpec =
            serde_json::from_value(json!({ "mentionable": false })).expect("role spec");
        assert_eq!(role.mentionable, Some(false));
        assert_eq!(
            serde_json::to_value(DmDeleteEvent {
                id: ChannelId::from_u64(9)
            })
            .expect("delete json"),
            json!({ "id": "9" })
        );
    }

    #[test]
    fn direct_messages_carry_the_same_rich_fields_as_channel_messages() {
        let legacy: DmMessage = serde_json::from_value(json!({
            "id": "5",
            "dm_id": "2",
            "author_id": "7",
            "content": "salut"
        }))
        .expect("message without the enriched fields");
        assert_eq!(
            legacy,
            DmMessage::plain(
                MessageId::from_u64(5),
                ChannelId::from_u64(2),
                UserId::from_u64(7),
                "salut"
            )
        );
        let wire = serde_json::to_value(&legacy).expect("message json");
        for field in ["reactions", "attachments", "mentions", "mention_roles"] {
            assert_eq!(wire[field], json!([]), "{field}");
        }
        assert_eq!(wire["reply_to"], json!(null));
        assert_eq!(wire["pinned"], false);
        assert_eq!(wire["mention_everyone"], false);

        let reply: CreateDmMessageRequest =
            serde_json::from_value(json!({ "content": "oui", "reply_to_id": "5" }))
                .expect("reply with the long field name");
        assert_eq!(reply.reply_to, Some(MessageId::from_u64(5)));
        let files: CreateDmMessageRequest =
            serde_json::from_value(json!({ "reply_to": 5, "attachment_ids": ["9"] }))
                .expect("attachment only request");
        assert_eq!(files.content, "");
        assert_eq!(files.reply_to, Some(MessageId::from_u64(5)));
        assert_eq!(files.attachment_ids, [AttachmentId::from_u64(9)]);
    }

    #[test]
    fn read_states_tell_unread_channels_apart() {
        let state = |last: Option<u64>, read: Option<u64>| ReadState {
            channel_id: ChannelId::from_u64(2),
            guild_id: Some(GuildId::from_u64(1)),
            last_read_message_id: read.map(MessageId::from_u64),
            last_message_id: last.map(MessageId::from_u64),
            mention_count: 0,
            unread_count: 0,
            manual: false,
        };
        assert!(!state(None, None).is_unread());
        assert!(!state(None, Some(4)).is_unread());
        assert!(state(Some(5), None).is_unread());
        assert!(state(Some(5), Some(4)).is_unread());
        assert!(!state(Some(5), Some(5)).is_unread());
        assert!(!state(Some(5), Some(6)).is_unread());

        assert_eq!(
            serde_json::to_value(state(Some(5), None)).expect("read state json"),
            json!({
                "channel_id": "2",
                "guild_id": "1",
                "last_read_message_id": null,
                "last_message_id": "5",
                "mention_count": 0,
                "unread_count": 0
            })
        );
        let direct: ReadState =
            serde_json::from_value(json!({ "channel_id": "9", "unread_count": 3 }))
                .expect("direct read state");
        assert_eq!(direct.guild_id, None);
        assert_eq!(direct.unread_count, 3);
        assert_eq!(
            serde_json::from_value::<AckRequest>(json!({})).expect("empty ack"),
            AckRequest::default()
        );
        assert_eq!(
            serde_json::from_value::<AckRequest>(json!({ "message_id": "7" }))
                .expect("targeted ack")
                .message_id,
            Some(MessageId::from_u64(7))
        );
    }

    #[test]
    fn direct_message_events_keep_their_wire_shape() {
        assert_eq!(
            serde_json::to_value(DmMessageDeleteEvent {
                id: MessageId::from_u64(5),
                dm_id: ChannelId::from_u64(2),
            })
            .expect("delete json"),
            json!({ "id": "5", "dm_id": "2" })
        );
        assert_eq!(
            serde_json::to_value(DmReactionEvent {
                dm_id: ChannelId::from_u64(2),
                message_id: MessageId::from_u64(5),
                user_id: UserId::from_u64(7),
                emoji: "👍".into(),
                burst: true,
            })
            .expect("reaction json"),
            json!({ "dm_id": "2", "message_id": "5", "user_id": "7", "emoji": "👍", "burst": true })
        );
        let legacy_dm: DmReactionEvent = serde_json::from_value(
            json!({ "dm_id": "2", "message_id": "5", "user_id": "7", "emoji": "👍" }),
        )
        .expect("reaction of an older server");
        assert!(!legacy_dm.burst);
        assert_eq!(
            serde_json::to_value(DmPinsUpdateEvent {
                dm_id: ChannelId::from_u64(2),
                message_id: MessageId::from_u64(5),
                pinned: true,
            })
            .expect("pins json"),
            json!({ "dm_id": "2", "message_id": "5", "pinned": true })
        );
        let update = DmMessageUpdateEvent {
            id: MessageId::from_u64(5),
            dm_id: ChannelId::from_u64(2),
            content: "corrigé <@8>".into(),
            mentions: vec![User::named(UserId::from_u64(8), "bob")],
            mention_everyone: false,
            edited: true,
            embeds: Vec::new(),
            embeds_suppressed: true,
            app: None,
            flags: 0,
        };
        let wire = serde_json::to_value(&update).expect("update json");
        assert!(wire.get("app").is_none());
        assert_eq!(wire["mentions"][0]["username"], "bob");
        assert_eq!(wire["edited"], true);
        assert_eq!(wire["embeds"], json!([]));
        assert_eq!(wire["embeds_suppressed"], true);
        let legacy: DmMessageUpdateEvent = serde_json::from_value(json!({
            "id": "5",
            "dm_id": "2",
            "content": "corrigé"
        }))
        .expect("update of an older server");
        assert!(legacy.edited);
        assert!(!legacy.embeds_suppressed);
        let untouched = DmMessageUpdateEvent::new(&DmMessage::plain(
            MessageId::from_u64(5),
            ChannelId::from_u64(2),
            UserId::from_u64(7),
            "salut",
        ));
        assert!(!untouched.edited);
        assert!(untouched.embeds.is_empty());
        assert_eq!(
            serde_json::from_value::<DmMessageUpdateEvent>(wire).expect("round trip"),
            update
        );
        let users = ReactionUsers {
            emoji: "🎉".into(),
            count: 1,
            users: vec![User::named(UserId::from_u64(8), "bob")],
            burst: true,
        };
        let listed = serde_json::to_value(&users).expect("reaction users json");
        assert_eq!(listed["users"][0]["id"], "8");
        assert_eq!(listed["burst"], true);
        for event in [
            DM_MESSAGE_CREATE,
            DM_MESSAGE_UPDATE,
            DM_MESSAGE_DELETE,
            DM_REACTION_ADD,
            DM_REACTION_REMOVE,
            DM_PINS_UPDATE,
        ] {
            assert!(event.starts_with("DM_"));
        }
    }

    #[test]
    fn gateway_payloads_keep_their_wire_shape() {
        let reaction = ReactionEvent {
            guild_id: GuildId::from_u64(1),
            channel_id: ChannelId::from_u64(2),
            message_id: MessageId::from_u64(3),
            user_id: UserId::from_u64(4),
            emoji: "👍".into(),
            burst: false,
        };
        assert_eq!(
            serde_json::to_value(&reaction).expect("reaction json"),
            json!({
                "guild_id": "1",
                "channel_id": "2",
                "message_id": "3",
                "user_id": "4",
                "emoji": "👍",
                "burst": false
            })
        );
        let summary = ReactionSummary {
            emoji: "🎉".into(),
            count: 3,
            count_details: ReactionCountDetails {
                normal: 2,
                burst: 1,
            },
            me: false,
            me_burst: true,
        };
        assert_eq!(
            serde_json::to_value(&summary).expect("summary json"),
            json!({
                "emoji": "🎉",
                "count": 3,
                "count_details": { "normal": 2, "burst": 1 },
                "me": false,
                "me_burst": true
            })
        );
        let older: ReactionSummary =
            serde_json::from_value(json!({ "emoji": "👍", "count": 2, "me": true }))
                .expect("summary of an older server");
        assert_eq!(older.count_details, ReactionCountDetails::default());
        assert!(!older.me_burst);
        assert_eq!(
            ReactionSummary::normal("👍", 2, true).count_details.normal,
            2
        );
        let speaking = VoiceSpeakingEvent {
            guild_id: Some(GuildId::from_u64(1)),
            channel_id: ChannelId::from_u64(2),
            dm_id: None,
            user_id: UserId::from_u64(4),
            speaking: true,
        };
        assert_eq!(
            serde_json::to_value(speaking).expect("speaking json"),
            json!({ "guild_id": "1", "channel_id": "2", "user_id": "4", "speaking": true })
        );
        let removed: FriendUpdateEvent = serde_json::from_value(json!({
            "user": { "id": "9", "username": "bob", "display_name": null, "avatar_url": null },
            "kind": null
        }))
        .expect("friend update");
        assert_eq!(removed.kind, None);
        assert_eq!(removed.status, None);
        assert_eq!(removed.user.bio, None);
    }
}
