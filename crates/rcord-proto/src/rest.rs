use crate::ids::{ChannelId, GuildId, MessageId, RoleId, UserId};
use crate::patch::nullable;
use crate::permissions::Permissions;
use crate::social::ReactionSummary;
use serde::{Deserialize, Serialize};

pub const EVERYONE_ROLE_NAME: &str = "@everyone";
pub const CHANNEL_POSITION_MAX: i32 = 10_000;
pub const CHANNEL_REORDER_MAX: usize = 200;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RegisterRequest {
    pub username: String,
    pub password: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SessionResponse {
    pub token: String,
    pub user: User,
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
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateGuildRequest {
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Guild {
    pub id: GuildId,
    pub name: String,
    pub owner_id: UserId,
    #[serde(default)]
    pub icon_url: Option<String>,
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
}

impl ChannelType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Voice => "voice",
            Self::Category => "category",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "text" => Some(Self::Text),
            "voice" => Some(Self::Voice),
            "category" => Some(Self::Category),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Channel {
    pub id: ChannelId,
    pub guild_id: GuildId,
    pub name: String,
    pub kind: ChannelType,
    pub parent_id: Option<ChannelId>,
    pub position: i32,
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
}

impl UpdateChannelRequest {
    pub fn is_empty(&self) -> bool {
        self.name.is_none() && self.position.is_none() && self.parent_id.is_none()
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

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CreateMessageRequest {
    pub content: String,
    #[serde(default)]
    pub reply_to: Option<MessageId>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Attachment {
    pub id: crate::ids::AttachmentId,
    pub message_id: MessageId,
    pub filename: String,
    pub content_type: Option<String>,
    pub size_bytes: i64,
    pub url: String,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Role {
    pub id: RoleId,
    pub guild_id: GuildId,
    pub name: String,
    pub permissions: Permissions,
    pub position: i32,
    #[serde(default)]
    pub color: u32,
    #[serde(default)]
    pub hoist: bool,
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
            hoist: false,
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
        };
        assert_eq!(
            serde_json::to_value(&guild).expect("guild json"),
            json!({ "id": "10", "name": "HQ", "owner_id": "7", "icon_url": null })
        );
        let legacy: Guild =
            serde_json::from_value(json!({ "id": 10, "name": "HQ", "owner_id": 7 }))
                .expect("guild without icon and with numeric identifiers");
        assert_eq!(legacy, guild);

        let channel = Channel {
            id: ChannelId::from_u64(30),
            guild_id: guild.id,
            name: "general".into(),
            kind: ChannelType::Text,
            parent_id: Some(ChannelId::from_u64(29)),
            position: 2,
        };
        assert_eq!(
            serde_json::to_value(&channel).expect("channel json"),
            json!({
                "id": "30",
                "guild_id": "10",
                "name": "general",
                "kind": "text",
                "parent_id": "29",
                "position": 2
            })
        );
        for kind in [ChannelType::Text, ChannelType::Voice, ChannelType::Category] {
            assert_eq!(ChannelType::parse(kind.as_str()), Some(kind));
        }
        assert_eq!(ChannelType::parse("stage"), None);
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
}
