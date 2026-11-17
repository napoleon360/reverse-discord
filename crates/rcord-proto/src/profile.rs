use crate::ids::{GuildId, UserId};
use crate::patch::nullable;
use serde::{Deserialize, Serialize};

pub const GUILD_NICK_MAX_CHARS: usize = 32;
pub const GUILD_BIO_MAX_CHARS: usize = 190;
pub const BANNER_MAX_BYTES: usize = 10 * 1024 * 1024;
pub const BANNER_MAX_WIDTH: u32 = 960;
pub const BANNER_MAX_HEIGHT: u32 = 540;
pub const GUILD_ICON_MAX_EDGE: u32 = 256;
pub const GUILD_MEMBER_PROFILE_UPDATE: &str = "GUILD_MEMBER_PROFILE_UPDATE";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildMemberProfile {
    pub guild_id: GuildId,
    pub user_id: UserId,
    #[serde(default)]
    pub nick: Option<String>,
    #[serde(default)]
    pub avatar_url: Option<String>,
    #[serde(default)]
    pub bio: Option<String>,
    #[serde(default)]
    pub accent_color: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateGuildProfileRequest {
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub nick: Option<Option<String>>,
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
    pub accent_color: Option<Option<u32>>,
}

impl UpdateGuildProfileRequest {
    pub fn is_empty(&self) -> bool {
        self.nick.is_none() && self.bio.is_none() && self.accent_color.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::Snowflake;
    use serde_json::json;

    #[test]
    fn profile_patches_tell_absent_fields_from_cleared_ones() {
        let patch: UpdateGuildProfileRequest =
            serde_json::from_value(json!({ "nick": "Capitaine", "bio": null })).expect("patch");
        assert_eq!(patch.nick, Some(Some("Capitaine".into())));
        assert_eq!(patch.bio, Some(None));
        assert_eq!(patch.accent_color, None);
        assert!(!patch.is_empty());
        assert!(UpdateGuildProfileRequest::default().is_empty());
    }

    #[test]
    fn profiles_serialize_with_string_identifiers() {
        let profile = GuildMemberProfile {
            guild_id: Snowflake::from_u64(3),
            user_id: Snowflake::from_u64(4),
            nick: Some("Capitaine".into()),
            avatar_url: None,
            bio: None,
            accent_color: None,
        };
        let value = serde_json::to_value(&profile).expect("json");
        assert_eq!(value["nick"], json!("Capitaine"));
        assert_eq!(value["guild_id"], json!("3"));
        assert_eq!(value["user_id"], json!("4"));
        assert_eq!(value["accent_color"], json!(null));
    }
}
