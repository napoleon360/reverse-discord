use crate::ids::Snowflake;
use serde::{Deserialize, Serialize};

pub const USER_SETTINGS_UPDATE: &str = "USER_SETTINGS_UPDATE";
pub const FONT_SCALES: [u16; 4] = [90, 100, 110, 125];
pub const DEFAULT_FONT_SCALE: u16 = 100;
pub const DEFAULT_PTT_KEY: &str = "Backquote";
pub const DEFAULT_PTT_RELEASE_MS: u16 = 200;
pub const MAX_PTT_RELEASE_MS: u16 = 500;
pub const DEFAULT_VAD_THRESHOLD: f64 = 0.02;
pub const MAX_PTT_KEY_CHARS: usize = 32;
pub const MAX_NOTIFICATION_CHANGES: usize = 100;
pub const MAX_NOTIFICATION_SETTINGS: i64 = 500;
pub const MAX_MUTED_UNTIL: i64 = 32_503_680_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    #[default]
    Dark,
    Light,
    MidnightObsidian,
    AbyssalCyan,
    CrimsonEclipse,
    EmeraldForest,
}

impl Theme {
    pub const ALL: [Theme; 6] = [
        Self::Dark,
        Self::Light,
        Self::MidnightObsidian,
        Self::AbyssalCyan,
        Self::CrimsonEclipse,
        Self::EmeraldForest,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::MidnightObsidian => "midnight_obsidian",
            Self::AbyssalCyan => "abyssal_cyan",
            Self::CrimsonEclipse => "crimson_eclipse",
            Self::EmeraldForest => "emerald_forest",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.as_str() == raw)
    }
}

pub fn is_accent_color(value: u32) -> bool {
    value <= 0x00FF_FFFF
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationLevel {
    All,
    #[default]
    Mentions,
    Nothing,
}

impl NotificationLevel {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Mentions => "mentions",
            Self::Nothing => "nothing",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "all" => Some(Self::All),
            "mentions" => Some(Self::Mentions),
            "nothing" => Some(Self::Nothing),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationScope {
    Global,
    Guild,
    Channel,
}

impl NotificationScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Guild => "guild",
            Self::Channel => "channel",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "global" => Some(Self::Global),
            "guild" => Some(Self::Guild),
            "channel" => Some(Self::Channel),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DmPrivacy {
    Everyone,
    #[default]
    GuildMembers,
    FriendsOnly,
}

impl DmPrivacy {
    pub const ALL: [Self; 3] = [Self::Everyone, Self::GuildMembers, Self::FriendsOnly];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Everyone => "everyone",
            Self::GuildMembers => "guild_members",
            Self::FriendsOnly => "friends_only",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == raw)
    }

    pub const fn admits(self, friend: bool, shares_guild: bool) -> bool {
        match self {
            Self::Everyone => true,
            Self::GuildMembers => friend || shares_guild,
            Self::FriendsOnly => friend,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FriendRequestPrivacy {
    #[default]
    Everyone,
    GuildMembers,
    None,
}

impl FriendRequestPrivacy {
    pub const ALL: [Self; 3] = [Self::Everyone, Self::GuildMembers, Self::None];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Everyone => "everyone",
            Self::GuildMembers => "guild_members",
            Self::None => "none",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == raw)
    }

    pub const fn admits(self, shares_guild: bool) -> bool {
        match self {
            Self::Everyone => true,
            Self::GuildMembers => shares_guild,
            Self::None => false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiPreferences {
    pub theme: Theme,
    pub font_scale: u16,
    pub ptt_enabled: bool,
    pub ptt_key: String,
    pub ptt_release_ms: u16,
    pub vad_threshold: f64,
    #[serde(default)]
    pub accent_color: Option<u32>,
    #[serde(default)]
    pub dm_privacy: DmPrivacy,
    #[serde(default)]
    pub friend_request_privacy: FriendRequestPrivacy,
    #[serde(default = "allowed_by_default")]
    pub dnd_allow_close_friends: bool,
    #[serde(default)]
    pub updated_at: Option<i64>,
}

const fn allowed_by_default() -> bool {
    true
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            theme: Theme::Dark,
            font_scale: DEFAULT_FONT_SCALE,
            ptt_enabled: false,
            ptt_key: DEFAULT_PTT_KEY.to_string(),
            ptt_release_ms: DEFAULT_PTT_RELEASE_MS,
            vad_threshold: DEFAULT_VAD_THRESHOLD,
            accent_color: None,
            dm_privacy: DmPrivacy::default(),
            friend_request_privacy: FriendRequestPrivacy::default(),
            dnd_allow_close_friends: true,
            updated_at: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UiPreferencesPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<Theme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub font_scale: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ptt_enabled: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ptt_key: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ptt_release_ms: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vad_threshold: Option<f64>,
    #[serde(
        default,
        deserialize_with = "crate::patch::nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub accent_color: Option<Option<u32>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_privacy: Option<DmPrivacy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_request_privacy: Option<FriendRequestPrivacy>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dnd_allow_close_friends: Option<bool>,
}

impl UiPreferencesPatch {
    pub fn is_empty(&self) -> bool {
        self.theme.is_none()
            && self.font_scale.is_none()
            && self.ptt_enabled.is_none()
            && self.ptt_key.is_none()
            && self.ptt_release_ms.is_none()
            && self.vad_threshold.is_none()
            && self.accent_color.is_none()
            && self.dm_privacy.is_none()
            && self.friend_request_privacy.is_none()
            && self.dnd_allow_close_friends.is_none()
    }

    pub fn apply_to(&self, current: &UiPreferences) -> UiPreferences {
        UiPreferences {
            theme: self.theme.unwrap_or(current.theme),
            font_scale: self.font_scale.unwrap_or(current.font_scale),
            ptt_enabled: self.ptt_enabled.unwrap_or(current.ptt_enabled),
            ptt_key: self
                .ptt_key
                .clone()
                .unwrap_or_else(|| current.ptt_key.clone()),
            ptt_release_ms: self.ptt_release_ms.unwrap_or(current.ptt_release_ms),
            vad_threshold: self.vad_threshold.unwrap_or(current.vad_threshold),
            accent_color: self.accent_color.unwrap_or(current.accent_color),
            dm_privacy: self.dm_privacy.unwrap_or(current.dm_privacy),
            friend_request_privacy: self
                .friend_request_privacy
                .unwrap_or(current.friend_request_privacy),
            dnd_allow_close_friends: self
                .dnd_allow_close_friends
                .unwrap_or(current.dnd_allow_close_friends),
            updated_at: current.updated_at,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct NotificationTarget {
    pub scope: NotificationScope,
    #[serde(default)]
    pub scope_id: Option<Snowflake>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationSetting {
    pub scope: NotificationScope,
    #[serde(default)]
    pub scope_id: Option<Snowflake>,
    pub level: NotificationLevel,
    #[serde(default)]
    pub muted_until: Option<i64>,
    #[serde(default)]
    pub suppress_everyone: bool,
}

impl NotificationSetting {
    pub fn target(&self) -> NotificationTarget {
        NotificationTarget {
            scope: self.scope,
            scope_id: self.scope_id,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UserSettings {
    #[serde(default)]
    pub ui: UiPreferences,
    #[serde(default)]
    pub notifications: Vec<NotificationSetting>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UserSettingsPatch {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ui: Option<UiPreferencesPatch>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notifications: Vec<NotificationSetting>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reset: Vec<NotificationTarget>,
}

pub fn is_ptt_key(raw: &str) -> bool {
    !raw.is_empty()
        && raw.len() <= MAX_PTT_KEY_CHARS
        && raw.chars().all(|c| c.is_ascii_alphanumeric())
}

pub fn is_font_scale(value: u16) -> bool {
    FONT_SCALES.contains(&value)
}

pub fn is_vad_threshold(value: f64) -> bool {
    value.is_finite() && (0.0..=1.0).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn default_settings_reproduce_the_behaviour_before_preferences() {
        let settings = UserSettings::default();
        assert_eq!(
            serde_json::to_value(&settings).expect("settings"),
            json!({
                "ui": {
                    "theme": "dark",
                    "font_scale": 100,
                    "ptt_enabled": false,
                    "ptt_key": "Backquote",
                    "ptt_release_ms": 200,
                    "vad_threshold": 0.02,
                    "accent_color": null,
                    "dm_privacy": "guild_members",
                    "friend_request_privacy": "everyone",
                    "dnd_allow_close_friends": true,
                    "updated_at": null
                },
                "notifications": []
            })
        );
        assert_eq!(NotificationLevel::default(), NotificationLevel::Mentions);
        let empty: UserSettings = serde_json::from_value(json!({})).expect("empty settings");
        assert_eq!(empty, settings);
    }

    #[test]
    fn privacy_levels_round_trip_and_decide_who_gets_through() {
        for level in DmPrivacy::ALL {
            assert_eq!(DmPrivacy::parse(level.as_str()), Some(level));
            assert_eq!(
                serde_json::to_value(level).expect("dm privacy"),
                json!(level.as_str())
            );
        }
        for level in FriendRequestPrivacy::ALL {
            assert_eq!(FriendRequestPrivacy::parse(level.as_str()), Some(level));
            assert_eq!(
                serde_json::to_value(level).expect("friend privacy"),
                json!(level.as_str())
            );
        }
        assert_eq!(DmPrivacy::parse("nobody"), None);
        assert!(DmPrivacy::Everyone.admits(false, false));
        assert!(DmPrivacy::GuildMembers.admits(false, true));
        assert!(DmPrivacy::GuildMembers.admits(true, false));
        assert!(!DmPrivacy::GuildMembers.admits(false, false));
        assert!(DmPrivacy::FriendsOnly.admits(true, false));
        assert!(!DmPrivacy::FriendsOnly.admits(false, true));
        assert!(FriendRequestPrivacy::Everyone.admits(false));
        assert!(FriendRequestPrivacy::GuildMembers.admits(true));
        assert!(!FriendRequestPrivacy::GuildMembers.admits(false));
        assert!(!FriendRequestPrivacy::None.admits(true));
        let patch: UiPreferencesPatch = serde_json::from_value(json!({
            "dm_privacy": "friends_only",
            "friend_request_privacy": "none"
        }))
        .expect("privacy patch");
        assert!(!patch.is_empty());
        let merged = patch.apply_to(&UiPreferences::default());
        assert_eq!(merged.dm_privacy, DmPrivacy::FriendsOnly);
        assert_eq!(merged.friend_request_privacy, FriendRequestPrivacy::None);
        assert_eq!(merged.theme, Theme::Dark);
        assert!(serde_json::from_value::<UiPreferencesPatch>(json!({
            "dm_privacy": "nobody"
        }))
        .is_err());
    }

    #[test]
    fn close_friends_exception_defaults_on_and_patches_independently() {
        let legacy: UiPreferences = serde_json::from_value(json!({
            "theme": "dark",
            "font_scale": 100,
            "ptt_enabled": false,
            "ptt_key": "Backquote",
            "ptt_release_ms": 200,
            "vad_threshold": 0.02
        }))
        .expect("preferences without the exception");
        assert!(legacy.dnd_allow_close_friends);
        assert!(UiPreferences::default().dnd_allow_close_friends);
        let patch: UiPreferencesPatch =
            serde_json::from_value(json!({ "dnd_allow_close_friends": false })).expect("patch");
        assert!(!patch.is_empty());
        let merged = patch.apply_to(&UiPreferences::default());
        assert!(!merged.dnd_allow_close_friends);
        assert_eq!(merged.theme, Theme::Dark);
        let kept = UiPreferencesPatch {
            theme: Some(Theme::Light),
            ..UiPreferencesPatch::default()
        }
        .apply_to(&merged);
        assert!(!kept.dnd_allow_close_friends);
        assert!(serde_json::from_value::<UiPreferencesPatch>(json!({
            "dnd_allow_close_friends": "yes"
        }))
        .is_err());
    }

    #[test]
    fn crafted_themes_and_accent_colours_round_trip() {
        for theme in Theme::ALL {
            assert_eq!(Theme::parse(theme.as_str()), Some(theme));
            assert_eq!(
                serde_json::to_value(theme).expect("theme"),
                json!(theme.as_str())
            );
        }
        assert_eq!(
            serde_json::from_value::<Theme>(json!("crimson_eclipse")).expect("theme"),
            Theme::CrimsonEclipse
        );
        assert_eq!(Theme::parse("sepia"), None);
        let patch: UiPreferencesPatch =
            serde_json::from_value(json!({ "accent_color": 16_711_935 })).expect("accent");
        assert_eq!(patch.accent_color, Some(Some(0xFF00FF)));
        let cleared: UiPreferencesPatch =
            serde_json::from_value(json!({ "accent_color": null })).expect("cleared");
        assert_eq!(cleared.accent_color, Some(None));
        assert!(!cleared.is_empty());
        let coloured = patch.apply_to(&UiPreferences::default());
        assert_eq!(coloured.accent_color, Some(0xFF00FF));
        assert_eq!(cleared.apply_to(&coloured).accent_color, None);
        assert!(is_accent_color(0xFFFFFF));
        assert!(!is_accent_color(0x1000000));
    }

    #[test]
    fn notification_settings_and_patches_have_stable_json_shapes() {
        let setting: NotificationSetting = serde_json::from_value(json!({
            "scope": "channel",
            "scope_id": "9007199254740993",
            "level": "nothing",
            "muted_until": 1_900_000_000
        }))
        .expect("channel setting");
        assert_eq!(setting.scope, NotificationScope::Channel);
        assert_eq!(
            setting.scope_id.map(|id| id.to_string()).as_deref(),
            Some("9007199254740993")
        );
        assert!(!setting.suppress_everyone);
        assert_eq!(
            serde_json::to_value(&setting).expect("setting")["scope_id"],
            json!("9007199254740993")
        );
        let global: NotificationSetting =
            serde_json::from_value(json!({ "scope": "global", "level": "all" })).expect("global");
        assert_eq!(global.scope_id, None);
        assert_eq!(global.muted_until, None);

        let patch: UserSettingsPatch = serde_json::from_value(json!({
            "ui": { "theme": "light", "font_scale": 125 },
            "reset": [{ "scope": "guild", "scope_id": 42 }]
        }))
        .expect("patch");
        let ui = patch.ui.clone().expect("ui patch");
        assert_eq!(ui.theme, Some(Theme::Light));
        assert_eq!(ui.font_scale, Some(125));
        assert!(!ui.is_empty());
        assert!(patch.notifications.is_empty());
        assert_eq!(patch.reset[0].scope_id, Some(Snowflake::from_u64(42)));
        assert_eq!(
            serde_json::to_value(&patch).expect("patch out"),
            json!({
                "ui": { "theme": "light", "font_scale": 125 },
                "reset": [{ "scope": "guild", "scope_id": "42" }]
            })
        );
        assert!(serde_json::from_value::<UserSettingsPatch>(json!({
            "notifications": [{ "scope": "server", "level": "all" }]
        }))
        .is_err());
        assert!(serde_json::from_value::<UserSettingsPatch>(json!({
            "ui": { "theme": "sepia" }
        }))
        .is_err());
    }

    #[test]
    fn patches_merge_over_the_current_preferences_and_values_are_bounded() {
        let current = UiPreferences {
            updated_at: Some(1_000),
            ..UiPreferences::default()
        };
        let merged = UiPreferencesPatch {
            ptt_enabled: Some(true),
            ptt_key: Some("KeyV".into()),
            ..UiPreferencesPatch::default()
        }
        .apply_to(&current);
        assert!(merged.ptt_enabled);
        assert_eq!(merged.ptt_key, "KeyV");
        assert_eq!(merged.theme, Theme::Dark);
        assert_eq!(merged.updated_at, Some(1_000));
        assert!(UiPreferencesPatch::default().is_empty());
        for scale in FONT_SCALES {
            assert!(is_font_scale(scale));
        }
        assert!(!is_font_scale(105));
        assert!(is_ptt_key("ControlLeft") && is_ptt_key("F13") && is_ptt_key("Numpad0"));
        assert!(!is_ptt_key("") && !is_ptt_key("Key V") && !is_ptt_key(&"K".repeat(33)));
        assert!(is_vad_threshold(0.0) && is_vad_threshold(1.0));
        assert!(!is_vad_threshold(f64::NAN) && !is_vad_threshold(-0.1) && !is_vad_threshold(1.5));
        for level in [
            NotificationLevel::All,
            NotificationLevel::Mentions,
            NotificationLevel::Nothing,
        ] {
            assert_eq!(NotificationLevel::parse(level.as_str()), Some(level));
        }
        for scope in [
            NotificationScope::Global,
            NotificationScope::Guild,
            NotificationScope::Channel,
        ] {
            assert_eq!(NotificationScope::parse(scope.as_str()), Some(scope));
        }
        assert_eq!(Theme::parse("light"), Some(Theme::Light));
        assert_eq!(Theme::parse("sepia"), None);
    }
}
