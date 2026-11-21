use crate::embed::{edited_by_default, is_false, Embed};
use crate::gateway::PresenceStatus;
use crate::ids::{AttachmentId, ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use crate::patch::nullable;
use crate::permissions::Permissions;
use crate::poll::{CreatePollRequest, Poll};
use crate::rest::{Attachment, Message, User};
use serde::{Deserialize, Serialize};

pub const REACTION_ADD: &str = "REACTION_ADD";
pub const REACTION_REMOVE: &str = "REACTION_REMOVE";
pub const DM_MESSAGE_CREATE: &str = "DM_MESSAGE_CREATE";
pub const DM_MESSAGE_UPDATE: &str = "DM_MESSAGE_UPDATE";
pub const DM_MESSAGE_DELETE: &str = "DM_MESSAGE_DELETE";
pub const DM_REACTION_ADD: &str = "DM_REACTION_ADD";
pub const DM_REACTION_REMOVE: &str = "DM_REACTION_REMOVE";
pub const DM_PINS_UPDATE: &str = "DM_PINS_UPDATE";
pub const FRIEND_UPDATE: &str = "FRIEND_UPDATE";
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
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct FriendRequest {
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub user_id: Option<UserId>,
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpenDmRequest {
    pub recipient_ids: Vec<UserId>,
    #[serde(default)]
    pub name: Option<String>,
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
}

impl DmMessage {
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
    pub me: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionUsers {
    pub emoji: String,
    pub count: u32,
    pub users: Vec<User>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub message_id: MessageId,
    pub user_id: UserId,
    pub emoji: String,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hoist: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<Permissions>,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SearchQuery {
    pub q: String,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub sort: SearchSort,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
    #[serde(default)]
    pub offset: u32,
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
    pub q: String,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    #[serde(default)]
    pub sort: SearchSort,
    #[serde(default = "default_search_limit")]
    pub limit: u32,
    #[serde(default)]
    pub offset: u32,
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
            })
            .expect("reaction json"),
            json!({ "dm_id": "2", "message_id": "5", "user_id": "7", "emoji": "👍" })
        );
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
        };
        let wire = serde_json::to_value(&update).expect("update json");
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
        };
        assert_eq!(
            serde_json::to_value(&users).expect("reaction users json")["users"][0]["id"],
            "8"
        );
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
        };
        assert_eq!(
            serde_json::to_value(&reaction).expect("reaction json"),
            json!({
                "guild_id": "1",
                "channel_id": "2",
                "message_id": "3",
                "user_id": "4",
                "emoji": "👍"
            })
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
