use crate::ids::{Snowflake, UserId};
use crate::rest::User;
use serde::{Deserialize, Serialize};

pub const USER_SAFETY_UPDATE: &str = "USER_SAFETY_UPDATE";
pub const FAMILY_UPDATE: &str = "FAMILY_UPDATE";

pub const AGE_CONFIRMATION_CODE: i32 = 40169;
pub const AGE_CONFIRMATION: &str =
    "this channel is 18+, confirm your age before reading or writing there";
pub const PROTECTED_ACCOUNT_CODE: i32 = 40170;
pub const PROTECTED_ACCOUNT: &str = "a protected account cannot do this";
pub const PROTECTION_LOCKED_CODE: i32 = 40171;
pub const PROTECTION_LOCKED: &str =
    "a linked parent locked this protection, end the link before turning it off";
pub const FAMILY_CODE_INVALID_CODE: i32 = 40172;
pub const FAMILY_CODE_INVALID: &str = "this code is not valid or has expired";
pub const FAMILY_REFUSED_CODE: i32 = 40173;
pub const FAMILY_REFUSED: &str = "this account cannot hold this family link";

pub const FAMILY_CODE_PREFIX: &str = "rcord-famille:";
pub const FAMILY_CODE_TTL_SECS: i64 = 600;
pub const FAMILY_WINDOW_DAYS: u32 = 7;
pub const FAMILY_REQUEST_TTL_SECS: i64 = 86_400;
pub const FAMILY_PARENTS_MAX: i64 = 3;
pub const FAMILY_YOUTHS_MAX: i64 = 10;
pub const FAMILY_LIST_MAX: i64 = 100;

const FAMILY_CODE_CHARS: usize = 64;

pub fn family_code_of(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let bare = trimmed.strip_prefix(FAMILY_CODE_PREFIX).unwrap_or(trimmed);
    let code: String = bare
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let well_formed =
        code.len() == FAMILY_CODE_CHARS && code.bytes().all(|byte| byte.is_ascii_hexdigit());
    well_formed.then_some(code)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SensitiveMedia {
    Show,
    #[default]
    Flagged,
    Strangers,
    All,
}

impl SensitiveMedia {
    pub const ALL: [Self; 4] = [Self::Show, Self::Flagged, Self::Strangers, Self::All];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Show => "show",
            Self::Flagged => "flagged",
            Self::Strangers => "strangers",
            Self::All => "all",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.as_str() == raw)
    }

    pub const fn sheltered(self, protected: bool) -> Self {
        match self {
            Self::Show if protected => Self::Flagged,
            kept => kept,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafetySettings {
    pub protected: bool,
    pub age_confirmed: bool,
    pub sensitive_media: SensitiveMedia,
    pub locked: bool,
    pub linked_parents: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateSafetyRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub age_confirmed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensitive_media: Option<SensitiveMedia>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FamilySetting {
    Password,
    TwoFactor,
    Email,
    Passkeys,
    Protection,
    Privacy,
}

impl FamilySetting {
    pub const ALL: [Self; 6] = [
        Self::Password,
        Self::TwoFactor,
        Self::Email,
        Self::Passkeys,
        Self::Protection,
        Self::Privacy,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Password => "password",
            Self::TwoFactor => "two_factor",
            Self::Email => "email",
            Self::Passkeys => "passkeys",
            Self::Protection => "protection",
            Self::Privacy => "privacy",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|candidate| candidate.as_str() == raw)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyCode {
    pub code: String,
    pub qr_text: String,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinFamilyRequest {
    pub code: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateFamilyLinkRequest {
    pub locked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FamilyRole {
    Parent,
    Youth,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyLink {
    pub id: Snowflake,
    pub role: FamilyRole,
    pub other: User,
    pub created_at: i64,
    pub accepted_at: Option<i64>,
    pub locked: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyUpdateEvent {
    pub link_id: Snowflake,
    pub ended: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyNewcomer {
    pub name: String,
    pub day: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilySettingChange {
    pub setting: FamilySetting,
    pub day: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FamilyOverview {
    pub link_id: Snowflake,
    pub youth_id: UserId,
    pub accepted_at: i64,
    pub days: u32,
    pub protected: bool,
    pub locked: bool,
    pub new_friends: Vec<FamilyNewcomer>,
    pub new_guilds: Vec<FamilyNewcomer>,
    pub voice_calls: u32,
    pub video_calls: u32,
    pub setting_changes: Vec<FamilySettingChange>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_family_code_is_read_as_typed_scanned_or_grouped() {
        let code = "0123456789abcdef".repeat(4);
        assert_eq!(family_code_of(&code), Some(code.clone()));
        assert_eq!(
            family_code_of(&format!("  {FAMILY_CODE_PREFIX}{code} ")),
            Some(code.clone())
        );
        let grouped = code
            .as_bytes()
            .chunks(8)
            .map(|chunk| String::from_utf8_lossy(chunk).to_uppercase())
            .collect::<Vec<_>>()
            .join("-");
        assert_eq!(family_code_of(&grouped), Some(code.clone()));
        assert_eq!(family_code_of(&code[1..]), None);
        assert_eq!(family_code_of(&code.replace('a', "g")), None);
        assert_eq!(family_code_of(""), None);
    }

    #[test]
    fn a_protected_account_never_shows_flagged_media_directly() {
        assert_eq!(
            SensitiveMedia::Show.sheltered(true),
            SensitiveMedia::Flagged
        );
        assert_eq!(SensitiveMedia::Show.sheltered(false), SensitiveMedia::Show);
        assert_eq!(SensitiveMedia::All.sheltered(true), SensitiveMedia::All);
        for media in SensitiveMedia::ALL {
            assert_eq!(SensitiveMedia::parse(media.as_str()), Some(media));
        }
        for setting in FamilySetting::ALL {
            assert_eq!(FamilySetting::parse(setting.as_str()), Some(setting));
        }
    }

    #[test]
    fn the_shared_view_has_no_field_for_a_message_a_file_a_room_or_a_caller() {
        let view = FamilyOverview {
            link_id: Snowflake::from_u64(1),
            youth_id: UserId::from_u64(2),
            accepted_at: 3,
            days: FAMILY_WINDOW_DAYS,
            protected: true,
            locked: false,
            new_friends: vec![FamilyNewcomer {
                name: "Zoé".into(),
                day: "2027-01-15".into(),
            }],
            new_guilds: Vec::new(),
            voice_calls: 5,
            video_calls: 6,
            setting_changes: vec![FamilySettingChange {
                setting: FamilySetting::Password,
                day: "2027-01-16".into(),
            }],
        };
        let wire = serde_json::to_value(&view).expect("view");
        let fields: Vec<&str> = wire
            .as_object()
            .expect("object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            fields,
            [
                "accepted_at",
                "days",
                "link_id",
                "locked",
                "new_friends",
                "new_guilds",
                "protected",
                "setting_changes",
                "video_calls",
                "voice_calls",
                "youth_id",
            ]
        );
        assert!(wire["voice_calls"].is_number() && wire["video_calls"].is_number());
        assert_eq!(
            wire["new_friends"][0],
            serde_json::json!({ "name": "Zoé", "day": "2027-01-15" })
        );
        assert_eq!(
            wire["setting_changes"][0],
            serde_json::json!({ "setting": "password", "day": "2027-01-16" })
        );
    }
}
