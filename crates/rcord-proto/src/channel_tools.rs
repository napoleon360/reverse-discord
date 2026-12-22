use crate::ids::{ChannelId, GuildId, MessageId, RoleId, Snowflake, UserId};
use crate::Permissions;
use serde::{Deserialize, Serialize};

pub type FollowId = Snowflake;

pub const VOICE_STATUS_MAX_CHARS: usize = 64;
pub const VOICE_CHANNEL_STATUS_UPDATE: &str = "VOICE_CHANNEL_STATUS_UPDATE";
pub const USER_GUILD_SETTINGS_UPDATE: &str = "USER_GUILD_SETTINGS_UPDATE";
pub const MESSAGE_CROSSPOSTED: &str = "MESSAGE_CROSSPOSTED";
pub const TEMP_VOICE_PREFIX: &str = "Vocal de ";
pub const TEMP_VOICE_NAME_MAX_CHARS: usize = 64;
pub const TEMP_VOICE_GRACE_SECS: i64 = 30;
pub const FOLLOWS_PER_CHANNEL_MAX: usize = 50;
pub const FOLLOWS_PER_GUILD_MAX: usize = 25;
pub const FOLLOW_AUTHOR_MAX_CHARS: usize = 80;
pub const ANNOUNCEMENT_ONLY_CODE: i32 = 40080;
pub const ANNOUNCEMENT_ONLY: &str = "only announcement channels can be followed or published";
pub const ALREADY_PUBLISHED_CODE: i32 = 40081;
pub const ALREADY_PUBLISHED: &str = "this message has already been published";
pub const FOLLOW_LIMIT_CODE: i32 = 40082;
pub const FOLLOW_LIMIT: &str = "too many followed announcement channels";
pub const TEMP_OWNER_FIELDS: &str =
    "the owner of a temporary voice channel may only change its name and user limit";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateVoiceStatusRequest {
    #[serde(default)]
    pub status: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceChannelStatusEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<UserId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoiceStatusIssue {
    TooLong,
    LineBreak,
    Unprintable,
    Invisible,
}

impl VoiceStatusIssue {
    pub fn reason(self) -> String {
        match self {
            Self::TooLong => {
                format!("status must contain at most {VOICE_STATUS_MAX_CHARS} characters")
            }
            Self::LineBreak => "status must fit on a single line".to_string(),
            Self::Unprintable => {
                "status cannot contain control or text direction characters".to_string()
            }
            Self::Invisible => "status must contain at least one visible character".to_string(),
        }
    }
}

pub fn validated_voice_status(raw: &str) -> Result<String, VoiceStatusIssue> {
    let status = raw.trim();
    if status
        .chars()
        .any(|c| matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}'))
    {
        return Err(VoiceStatusIssue::LineBreak);
    }
    if status
        .chars()
        .any(|c| c.is_control() || crate::marketplace::direction_mark(c))
    {
        return Err(VoiceStatusIssue::Unprintable);
    }
    if !status.is_empty()
        && status.chars().all(|c| {
            c.is_whitespace() || c == '\u{2800}' || crate::canonical::is_format_character(c)
        })
    {
        return Err(VoiceStatusIssue::Invisible);
    }
    if status.chars().count() > VOICE_STATUS_MAX_CHARS {
        return Err(VoiceStatusIssue::TooLong);
    }
    Ok(status.to_string())
}

pub fn temp_voice_name(member_name: &str) -> String {
    let cleaned: String = member_name
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    let shown = if cleaned.is_empty() {
        "membre".to_string()
    } else {
        cleaned
    };
    let room = TEMP_VOICE_NAME_MAX_CHARS - TEMP_VOICE_PREFIX.chars().count();
    let clipped: String = shown.chars().take(room).collect();
    format!("{TEMP_VOICE_PREFIX}{clipped}")
}

pub fn temp_owner_grants() -> Permissions {
    Permissions::VIEW_CHANNEL
        | Permissions::CONNECT
        | Permissions::SPEAK
        | Permissions::STREAM
        | Permissions::MOVE_MEMBERS
        | Permissions::PRIORITY_SPEAKER
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildChannelPrefs {
    pub guild_id: GuildId,
    pub hide_muted_channels: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateGuildChannelPrefsRequest {
    pub hide_muted_channels: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoleChannelPreview {
    pub channel_id: ChannelId,
    pub permissions: Permissions,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RolePreview {
    pub guild_id: GuildId,
    pub role_id: RoleId,
    pub role_name: String,
    pub permissions: Permissions,
    pub channels: Vec<RoleChannelPreview>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowChannelRequest {
    pub target_channel_id: ChannelId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelFollow {
    pub id: FollowId,
    pub source_guild_id: GuildId,
    pub source_guild_name: String,
    pub source_channel_id: ChannelId,
    pub source_channel_name: String,
    pub target_guild_id: GuildId,
    pub target_channel_id: ChannelId,
    pub target_channel_name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_by: Option<UserId>,
    pub created_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowTarget {
    pub guild_id: GuildId,
    pub guild_name: String,
    pub channel_id: ChannelId,
    pub channel_name: String,
    #[serde(default)]
    pub followed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrosspostResult {
    pub message_id: MessageId,
    pub delivered: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageCrosspostedEvent {
    pub guild_id: GuildId,
    pub channel_id: ChannelId,
    pub message_id: MessageId,
}

pub fn follow_author(guild_name: &str, channel_name: &str) -> String {
    let label = format!("{guild_name} #{channel_name}");
    label.chars().take(FOLLOW_AUTHOR_MAX_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voice_status_is_trimmed_bounded_and_single_line() {
        assert_eq!(
            validated_voice_status("  En ranked  "),
            Ok("En ranked".to_string())
        );
        assert_eq!(validated_voice_status(""), Ok(String::new()));
        assert_eq!(
            validated_voice_status(&"é".repeat(VOICE_STATUS_MAX_CHARS)).map(|s| s.chars().count()),
            Ok(VOICE_STATUS_MAX_CHARS)
        );
        assert_eq!(
            validated_voice_status(&"a".repeat(VOICE_STATUS_MAX_CHARS + 1)),
            Err(VoiceStatusIssue::TooLong)
        );
        assert_eq!(
            validated_voice_status("Chill\nmusique"),
            Err(VoiceStatusIssue::LineBreak)
        );
        assert!(VoiceStatusIssue::TooLong.reason().contains("64"));
    }

    #[test]
    fn voice_status_refuses_control_and_direction_characters_but_keeps_emoji() {
        for hidden in [
            "Chill\u{0}",
            "En\tgame",
            "Mu\u{85}sique",
            "\u{202E}emag nE",
            "Chill\u{2067}",
            "Chill\u{200F}",
            "Chill\u{7F}",
        ] {
            assert_eq!(
                validated_voice_status(hidden),
                Err(VoiceStatusIssue::Unprintable),
                "{hidden:?}"
            );
        }
        for kept in [
            "🎮 En game",
            "❤\u{FE0F} Chill",
            "👨\u{200D}👩\u{200D}👧 Famille",
        ] {
            assert_eq!(validated_voice_status(kept), Ok(kept.to_string()));
        }
        assert!(VoiceStatusIssue::Unprintable.reason().contains("control"));
    }

    #[test]
    fn voice_status_keeps_one_visible_line() {
        for split in ["En\u{2028}game", "Chill\u{2029}musique"] {
            assert_eq!(
                validated_voice_status(split),
                Err(VoiceStatusIssue::LineBreak),
                "{split:?}"
            );
        }
        for blank in [
            "\u{200B}",
            " \u{2060}\u{200B} ",
            "\u{3164}",
            "\u{FE0F}",
            "\u{FEFF}",
            "\u{2800} \u{2800}",
            "\u{2065}",
            "\u{FFF0}\u{FFFB}",
            "\u{E0080}\u{E01F0}",
        ] {
            assert_eq!(
                validated_voice_status(blank),
                Err(VoiceStatusIssue::Invisible),
                "{blank:?}"
            );
        }
        assert_eq!(validated_voice_status("   "), Ok(String::new()));
        assert_eq!(
            validated_voice_status("\u{200B}Chill"),
            Ok("\u{200B}Chill".to_string())
        );
        assert_eq!(
            validated_voice_status("\u{2800}\u{28FF}"),
            Ok("\u{2800}\u{28FF}".to_string())
        );
        assert!(VoiceStatusIssue::Invisible.reason().contains("visible"));
    }

    #[test]
    fn temporary_channels_are_named_after_their_owner_within_bounds() {
        assert_eq!(temp_voice_name("Alice"), "Vocal de Alice");
        assert_eq!(temp_voice_name("  \u{7}  "), "Vocal de membre");
        let long = temp_voice_name(&"x".repeat(200));
        assert_eq!(long.chars().count(), TEMP_VOICE_NAME_MAX_CHARS);
        assert!(long.starts_with(TEMP_VOICE_PREFIX));
        assert!(temp_owner_grants().contains(Permissions::MOVE_MEMBERS | Permissions::CONNECT));
        assert!(!temp_owner_grants().contains(Permissions::MANAGE_CHANNELS));
        assert!(!temp_owner_grants()
            .intersects(Permissions::MUTE_MEMBERS | Permissions::DEAFEN_MEMBERS));
    }

    #[test]
    fn previews_serialize_masks_as_numbers() {
        let preview = RolePreview {
            guild_id: GuildId::from_u64(1),
            role_id: RoleId::from_u64(1),
            role_name: "@everyone".into(),
            permissions: Permissions::VIEW_CHANNEL,
            channels: vec![
                RoleChannelPreview {
                    channel_id: ChannelId::from_u64(2),
                    permissions: Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES,
                },
                RoleChannelPreview {
                    channel_id: ChannelId::from_u64(3),
                    permissions: Permissions::empty(),
                },
            ],
        };
        let encoded = serde_json::to_value(&preview).expect("json");
        assert_eq!(encoded["channels"][0]["permissions"], 3);
    }

    #[test]
    fn relayed_authors_name_the_source_and_stay_short() {
        assert_eq!(follow_author("Rcord HQ", "annonces"), "Rcord HQ #annonces");
        assert_eq!(
            follow_author(&"g".repeat(100), "annonces").chars().count(),
            FOLLOW_AUTHOR_MAX_CHARS
        );
    }
}
