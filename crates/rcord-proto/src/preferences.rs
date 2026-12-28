use crate::ids::{GuildId, Snowflake, UserId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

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
pub const GUILD_FOLDERS_MAX: usize = 250;
pub const GUILD_FOLDER_GUILDS_MAX: usize = 500;
pub const GUILD_FOLDER_NAME_MAX_CHARS: usize = 32;
pub const USER_VOLUMES_MAX: usize = 500;
pub const USER_VOLUME_MAX_PERCENT: u16 = 200;
pub const USER_VOLUME_DEFAULT_PERCENT: u16 = 100;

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
    Dm,
}

impl NotificationScope {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Guild => "guild",
            Self::Channel => "channel",
            Self::Dm => "dm",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "global" => Some(Self::Global),
            "guild" => Some(Self::Guild),
            "channel" => Some(Self::Channel),
            "dm" => Some(Self::Dm),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DmPrivacy {
    Everyone,
    GuildMembers,
    #[default]
    Requests,
    FriendsOnly,
}

impl DmPrivacy {
    pub const ALL: [Self; 4] = [
        Self::Everyone,
        Self::GuildMembers,
        Self::Requests,
        Self::FriendsOnly,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Everyone => "everyone",
            Self::GuildMembers => "guild_members",
            Self::Requests => "requests",
            Self::FriendsOnly => "friends_only",
        }
    }

    pub const fn sheltered(self) -> Self {
        match self {
            Self::FriendsOnly => Self::FriendsOnly,
            Self::Everyone | Self::GuildMembers | Self::Requests => Self::Requests,
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|level| level.as_str() == raw)
    }

    pub const fn admits(self, friend: bool, shares_guild: bool) -> bool {
        match self {
            Self::Everyone => true,
            Self::GuildMembers | Self::Requests => friend || shares_guild,
            Self::FriendsOnly => friend,
        }
    }

    pub const fn holds_strangers(self) -> bool {
        matches!(self, Self::Requests)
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvatarMotion {
    Hover,
    Always,
}

impl AvatarMotion {
    pub const ALL: [Self; 2] = [Self::Hover, Self::Always];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hover => "hover",
            Self::Always => "always",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|motion| motion.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StreamerMode {
    pub enabled: bool,
    pub hide_invites: bool,
    pub hide_personal: bool,
    pub mute_notifications: bool,
    pub mute_sounds: bool,
}

impl StreamerMode {
    pub const fn silences_push(self) -> bool {
        self.enabled && self.mute_notifications
    }

    pub const fn veils_push(self) -> bool {
        self.enabled && self.hide_personal
    }

    pub const fn hushes_push(self) -> bool {
        self.enabled && self.mute_sounds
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
    #[serde(default = "allowed_by_default")]
    pub receive_system_announcements: bool,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub data_saver_mode: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guild_folders: Vec<GuildFolder>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub user_volumes: BTreeMap<UserId, u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_motion: Option<AvatarMotion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_icon: Option<crate::identity::AppIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typing_indicator: Option<crate::identity::TypingIndicator>,
    #[serde(default = "allowed_by_default")]
    pub friend_online_alerts: bool,
    #[serde(default = "allowed_by_default")]
    pub missed_digest: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub streamer_mode: Option<StreamerMode>,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub message_requests_offer: bool,
    #[serde(default)]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VolumeIssue {
    TooManyEntries,
    OutOfRange,
}

impl VolumeIssue {
    pub fn reason(self) -> String {
        match self {
            Self::TooManyEntries => format!("user_volumes holds at most {USER_VOLUMES_MAX} users"),
            Self::OutOfRange => {
                format!("each user volume is a percentage between 0 and {USER_VOLUME_MAX_PERCENT}")
            }
        }
    }
}

pub fn validated_user_volumes(
    volumes: &BTreeMap<UserId, u16>,
) -> Result<BTreeMap<UserId, u16>, VolumeIssue> {
    if volumes
        .values()
        .any(|percent| *percent > USER_VOLUME_MAX_PERCENT)
    {
        return Err(VolumeIssue::OutOfRange);
    }
    let kept: BTreeMap<UserId, u16> = volumes
        .iter()
        .filter(|(_, percent)| **percent != USER_VOLUME_DEFAULT_PERCENT)
        .map(|(user, percent)| (*user, *percent))
        .collect();
    if kept.len() > USER_VOLUMES_MAX {
        return Err(VolumeIssue::TooManyEntries);
    }
    Ok(kept)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildFolder {
    #[serde(default)]
    pub id: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    pub guild_ids: Vec<GuildId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderIssue {
    TooManyEntries,
    TooManyGuilds,
    LooseEntry,
    EmptyFolder,
    DuplicateFolder,
    DuplicateGuild,
    Name,
    Color,
}

impl FolderIssue {
    pub fn reason(self) -> String {
        match self {
            Self::TooManyEntries => {
                format!("guild_folders holds at most {GUILD_FOLDERS_MAX} entries")
            }
            Self::TooManyGuilds => {
                format!("guild_folders names at most {GUILD_FOLDER_GUILDS_MAX} guilds")
            }
            Self::LooseEntry => "an entry without id holds exactly one guild".into(),
            Self::EmptyFolder => "a folder holds at least one guild".into(),
            Self::DuplicateFolder => "folder ids must be unique".into(),
            Self::DuplicateGuild => "a guild belongs to one entry only".into(),
            Self::Name => format!(
                "a folder name holds at most {GUILD_FOLDER_NAME_MAX_CHARS} printable characters"
            ),
            Self::Color => "a folder color is a 24-bit rgb value".into(),
        }
    }
}

pub fn validated_guild_folders(folders: &[GuildFolder]) -> Result<Vec<GuildFolder>, FolderIssue> {
    if folders.len() > GUILD_FOLDERS_MAX {
        return Err(FolderIssue::TooManyEntries);
    }
    let total: usize = folders.iter().map(|folder| folder.guild_ids.len()).sum();
    if total > GUILD_FOLDER_GUILDS_MAX {
        return Err(FolderIssue::TooManyGuilds);
    }
    let mut seen_guilds = HashSet::new();
    let mut seen_folders = HashSet::new();
    let mut kept = Vec::with_capacity(folders.len());
    for folder in folders {
        if !folder.guild_ids.iter().all(|id| seen_guilds.insert(*id)) {
            return Err(FolderIssue::DuplicateGuild);
        }
        let Some(id) = folder.id else {
            if folder.guild_ids.len() != 1 {
                return Err(FolderIssue::LooseEntry);
            }
            kept.push(GuildFolder {
                id: None,
                name: None,
                color: None,
                guild_ids: folder.guild_ids.clone(),
            });
            continue;
        };
        if folder.guild_ids.is_empty() {
            return Err(FolderIssue::EmptyFolder);
        }
        if !seen_folders.insert(id) {
            return Err(FolderIssue::DuplicateFolder);
        }
        if folder.color.is_some_and(|color| !is_accent_color(color)) {
            return Err(FolderIssue::Color);
        }
        let name = match folder.name.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(name)
                if name.chars().count() <= GUILD_FOLDER_NAME_MAX_CHARS
                    && name.chars().all(|c| !c.is_control()) =>
            {
                Some(name.to_string())
            }
            Some(_) => return Err(FolderIssue::Name),
        };
        kept.push(GuildFolder {
            id: Some(id),
            name,
            color: folder.color,
            guild_ids: folder.guild_ids.clone(),
        });
    }
    Ok(kept)
}

pub fn pruned_guild_folders(
    folders: Vec<GuildFolder>,
    member_of: impl Fn(GuildId) -> bool,
) -> Vec<GuildFolder> {
    folders
        .into_iter()
        .filter_map(|mut folder| {
            folder.guild_ids.retain(|id| member_of(*id));
            (!folder.guild_ids.is_empty()).then_some(folder)
        })
        .collect()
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
            receive_system_announcements: true,
            onboarding_completed: false,
            data_saver_mode: false,
            guild_folders: Vec::new(),
            user_volumes: BTreeMap::new(),
            avatar_motion: None,
            app_icon: None,
            typing_indicator: None,
            friend_online_alerts: true,
            missed_digest: true,
            streamer_mode: None,
            message_requests_offer: false,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub receive_system_announcements: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub onboarding_completed: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data_saver_mode: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_folders: Option<Vec<GuildFolder>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_volumes: Option<BTreeMap<UserId, u16>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_motion: Option<AvatarMotion>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app_icon: Option<crate::identity::AppIcon>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub typing_indicator: Option<crate::identity::TypingIndicator>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_online_alerts: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missed_digest: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub streamer_mode: Option<StreamerMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message_requests_offer: Option<bool>,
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
            && self.receive_system_announcements.is_none()
            && self.onboarding_completed.is_none()
            && self.data_saver_mode.is_none()
            && self.guild_folders.is_none()
            && self.user_volumes.is_none()
            && self.avatar_motion.is_none()
            && self.app_icon.is_none()
            && self.typing_indicator.is_none()
            && self.friend_online_alerts.is_none()
            && self.missed_digest.is_none()
            && self.streamer_mode.is_none()
            && self.message_requests_offer.is_none()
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
            receive_system_announcements: self
                .receive_system_announcements
                .unwrap_or(current.receive_system_announcements),
            onboarding_completed: self
                .onboarding_completed
                .unwrap_or(current.onboarding_completed),
            data_saver_mode: self.data_saver_mode.unwrap_or(current.data_saver_mode),
            guild_folders: self
                .guild_folders
                .clone()
                .unwrap_or_else(|| current.guild_folders.clone()),
            user_volumes: self
                .user_volumes
                .clone()
                .unwrap_or_else(|| current.user_volumes.clone()),
            avatar_motion: self.avatar_motion.or(current.avatar_motion),
            app_icon: self.app_icon.or(current.app_icon),
            typing_indicator: self.typing_indicator.or(current.typing_indicator),
            friend_online_alerts: self
                .friend_online_alerts
                .unwrap_or(current.friend_online_alerts),
            missed_digest: self.missed_digest.unwrap_or(current.missed_digest),
            streamer_mode: self.streamer_mode.or(current.streamer_mode),
            message_requests_offer: current.message_requests_offer
                && self.message_requests_offer.unwrap_or(true)
                && self.dm_privacy.is_none(),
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
                    "dm_privacy": "requests",
                    "friend_request_privacy": "everyone",
                    "dnd_allow_close_friends": true,
                    "receive_system_announcements": true,
                    "onboarding_completed": false,
                    "data_saver_mode": false,
                    "friend_online_alerts": true,
                    "missed_digest": true,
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
    fn streamer_mode_is_synced_whole_and_refuses_anything_else() {
        let patch: UiPreferencesPatch = serde_json::from_value(json!({
            "streamer_mode": {
                "enabled": true,
                "hide_invites": true,
                "hide_personal": false,
                "mute_notifications": false,
                "mute_sounds": true
            }
        }))
        .expect("streamer patch");
        assert!(!patch.is_empty());
        let merged = patch.apply_to(&UiPreferences::default());
        let mode = merged.streamer_mode.expect("streamer mode");
        assert!(!mode.silences_push() && !mode.veils_push() && mode.hushes_push());
        let kept = UiPreferencesPatch::default().apply_to(&merged);
        assert_eq!(kept.streamer_mode, Some(mode));
        let off = StreamerMode {
            enabled: false,
            ..mode
        };
        assert!(!off.hushes_push());
        for refused in [
            json!({ "streamer_mode": { "enabled": "oui" } }),
            json!({ "streamer_mode": { "enabled": true } }),
            json!({ "streamer_mode": {
                "enabled": true, "hide_invites": true, "hide_personal": true,
                "mute_notifications": true, "mute_sounds": true, "auto_obs": true
            } }),
            json!({ "streamer_mode": true }),
        ] {
            assert!(
                serde_json::from_value::<UiPreferencesPatch>(refused.clone()).is_err(),
                "{refused}"
            );
        }
        assert!(serde_json::to_value(UiPreferences::default())
            .expect("defaults")
            .get("streamer_mode")
            .is_none());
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
        assert!(DmPrivacy::Requests.admits(false, true));
        assert!(DmPrivacy::Requests.admits(true, false));
        assert!(!DmPrivacy::Requests.admits(false, false));
        assert_eq!(
            DmPrivacy::ALL.map(DmPrivacy::holds_strangers),
            [false, false, true, false]
        );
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
    fn user_volumes_are_keyed_by_string_ids_bounded_and_left_out_when_empty() {
        let fresh = serde_json::to_value(UiPreferences::default()).expect("defaults");
        assert!(fresh.get("user_volumes").is_none());
        let patch: UiPreferencesPatch = serde_json::from_value(serde_json::json!({
            "user_volumes": { "9007199254740993": 150, "42": 100, "7": 0 }
        }))
        .expect("volumes patch");
        let given = patch.user_volumes.clone().expect("volumes");
        let kept = validated_user_volumes(&given).expect("valid volumes");
        assert_eq!(kept.len(), 2);
        assert_eq!(kept.get(&UserId::from_u64(7)), Some(&0));
        let merged = UiPreferencesPatch {
            user_volumes: Some(kept.clone()),
            ..Default::default()
        }
        .apply_to(&UiPreferences::default());
        let wire = serde_json::to_value(&merged).expect("merged");
        assert_eq!(wire["user_volumes"]["9007199254740993"], 150);
        assert_eq!(wire["user_volumes"]["7"], 0);
        let untouched = UiPreferencesPatch {
            theme: Some(Theme::Light),
            ..Default::default()
        }
        .apply_to(&merged);
        assert_eq!(untouched.user_volumes, kept);
        let loud = BTreeMap::from([(UserId::from_u64(1), USER_VOLUME_MAX_PERCENT + 1)]);
        assert_eq!(validated_user_volumes(&loud), Err(VolumeIssue::OutOfRange));
        let crowd: BTreeMap<UserId, u16> = (0..=USER_VOLUMES_MAX as u64)
            .map(|index| (UserId::from_u64(index + 1), 50))
            .collect();
        assert_eq!(
            validated_user_volumes(&crowd),
            Err(VolumeIssue::TooManyEntries)
        );
        assert!(!UiPreferencesPatch {
            user_volumes: Some(BTreeMap::new()),
            ..Default::default()
        }
        .is_empty());
    }

    #[test]
    fn guild_folders_are_validated_pruned_and_left_out_when_empty() {
        let folder = |id: Option<u32>, name: Option<&str>, guilds: &[u64]| GuildFolder {
            id,
            name: name.map(str::to_string),
            color: None,
            guild_ids: guilds.iter().map(|id| GuildId::from_u64(*id)).collect(),
        };
        assert!(serde_json::to_value(UiPreferences::default())
            .expect("defaults")
            .get("guild_folders")
            .is_none());
        let patch: UiPreferencesPatch = serde_json::from_value(json!({
            "guild_folders": [
                { "id": 7, "name": "  Jeux  ", "color": 5_793_266, "guild_ids": ["1", "2"] },
                { "id": null, "guild_ids": ["3"] }
            ]
        }))
        .expect("folders patch");
        assert!(!patch.is_empty());
        let given = patch.guild_folders.clone().expect("folders");
        let kept = validated_guild_folders(&given).expect("valid folders");
        assert_eq!(kept[0].name.as_deref(), Some("Jeux"));
        assert_eq!(kept[0].color, Some(5_793_266));
        assert_eq!(kept[1], folder(None, None, &[3]));
        let merged = UiPreferencesPatch {
            guild_folders: Some(kept.clone()),
            ..UiPreferencesPatch::default()
        }
        .apply_to(&UiPreferences::default());
        assert_eq!(merged.guild_folders, kept);
        assert_eq!(
            serde_json::to_value(&merged).expect("merged")["guild_folders"][0]["guild_ids"],
            json!(["1", "2"])
        );
        let untouched = UiPreferencesPatch {
            theme: Some(Theme::Light),
            ..UiPreferencesPatch::default()
        }
        .apply_to(&merged);
        assert_eq!(untouched.guild_folders, kept);
        for (refused, issue) in [
            (vec![folder(None, None, &[1, 2])], FolderIssue::LooseEntry),
            (vec![folder(Some(1), None, &[])], FolderIssue::EmptyFolder),
            (
                vec![folder(Some(1), None, &[1]), folder(Some(1), None, &[2])],
                FolderIssue::DuplicateFolder,
            ),
            (
                vec![folder(Some(1), None, &[1]), folder(None, None, &[1])],
                FolderIssue::DuplicateGuild,
            ),
            (
                vec![folder(Some(1), Some(&"x".repeat(33)), &[1])],
                FolderIssue::Name,
            ),
            (
                vec![GuildFolder {
                    color: Some(0x0100_0000),
                    ..folder(Some(1), None, &[1])
                }],
                FolderIssue::Color,
            ),
            (
                (0..=GUILD_FOLDERS_MAX as u64)
                    .map(|id| folder(None, None, &[id + 1]))
                    .collect(),
                FolderIssue::TooManyEntries,
            ),
        ] {
            assert_eq!(validated_guild_folders(&refused), Err(issue));
            assert!(!issue.reason().is_empty());
        }
        let pruned = pruned_guild_folders(
            vec![
                folder(Some(4), Some("A"), &[1, 9]),
                folder(None, None, &[9]),
            ],
            |id| id != GuildId::from_u64(9),
        );
        assert_eq!(pruned, vec![folder(Some(4), Some("A"), &[1])]);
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

    #[test]
    fn the_message_requests_offer_only_goes_away() {
        let offered = UiPreferences {
            message_requests_offer: true,
            dm_privacy: DmPrivacy::GuildMembers,
            ..UiPreferences::default()
        };
        let patched = |body: serde_json::Value| {
            serde_json::from_value::<UiPreferencesPatch>(body)
                .expect("patch")
                .apply_to(&offered)
        };
        assert!(patched(json!({ "theme": "light" })).message_requests_offer);
        assert!(!patched(json!({ "message_requests_offer": false })).message_requests_offer);
        assert!(!patched(json!({ "dm_privacy": "requests" })).message_requests_offer);
        let settled = UiPreferences::default();
        let asked: UiPreferencesPatch =
            serde_json::from_value(json!({ "message_requests_offer": true })).expect("patch");
        assert!(!asked.is_empty());
        assert!(!asked.apply_to(&settled).message_requests_offer);
    }
}
