use crate::ids::{ChannelId, GuildId};
use serde::{Deserialize, Serialize};

pub const PUBLIC_WEB_OFF_CODE: i32 = 40186;
pub const PUBLIC_WEB_OFF: &str = "public pages are off on this instance or on this server";
pub const PUBLIC_WEB_PRIVATE_CODE: i32 = 40187;
pub const PUBLIC_WEB_PRIVATE: &str =
    "only a text channel that everyone may see, without an age limit, can be public on the web";
pub const PUBLIC_NAME_SHELTERED_CODE: i32 = 40188;
pub const PUBLIC_NAME_SHELTERED: &str = "a protected account always appears as a member";

pub const GUILD_PUBLIC_WEB_UPDATE: &str = "GUILD_PUBLIC_WEB_UPDATE";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicWebObstacle {
    Private,
    AgeLimited,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicWebChannel {
    pub channel_id: ChannelId,
    pub open: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_since: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub obstacle: Option<PublicWebObstacle>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicWebSettings {
    pub guild_id: GuildId,
    pub available: bool,
    pub enabled: bool,
    pub slug: String,
    pub invited: bool,
    pub channels: Vec<PublicWebChannel>,
    pub concealed: u32,
    #[serde(default)]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePublicWebRequest {
    pub enabled: bool,
    #[serde(default)]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePublicChannelRequest {
    pub open: bool,
    #[serde(default)]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicName {
    pub guild_id: GuildId,
    pub shown: bool,
    pub name: String,
    pub sheltered: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdatePublicNameRequest {
    pub shown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicWebEvent {
    pub guild_id: GuildId,
}

pub fn numeric_slug(raw: &str) -> bool {
    !raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slug_of_digits_always_names_a_server_by_its_identifier() {
        assert!(numeric_slug("1234567890"));
        for word in ["", "les-amis", "12a", "-1"] {
            assert!(!numeric_slug(word), "{word}");
        }
    }
}
