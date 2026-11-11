use crate::gateway::PresenceStatus;
use crate::ids::{ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use crate::patch::nullable;
use crate::permissions::Permissions;
use crate::rest::{Message, User};
use serde::{Deserialize, Serialize};

pub const REACTION_ADD: &str = "REACTION_ADD";
pub const REACTION_REMOVE: &str = "REACTION_REMOVE";
pub const DM_MESSAGE_CREATE: &str = "DM_MESSAGE_CREATE";
pub const FRIEND_UPDATE: &str = "FRIEND_UPDATE";
pub const VOICE_SPEAKING: &str = "VOICE_SPEAKING";
pub const CHANNEL_PINS_UPDATE: &str = "CHANNEL_PINS_UPDATE";

pub const BIO_MAX_CHARS: usize = 190;
pub const CUSTOM_STATUS_MAX_CHARS: usize = 128;
pub const DISPLAY_NAME_MAX_CHARS: usize = 32;
pub const PROFILE_URL_MAX_CHARS: usize = 512;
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateDmMessageRequest {
    pub content: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DmMessageCreateEvent {
    pub channel: DmChannel,
    pub message: DmMessage,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReactionSummary {
    pub emoji: String,
    pub count: u32,
    #[serde(default)]
    pub me: bool,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSpeakingRequest {
    pub speaking: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceSpeakingEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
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
            guild_id: GuildId::from_u64(1),
            channel_id: ChannelId::from_u64(2),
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
