use crate::identity::{
    ActiveTag, BadgeLayout, CustomDecoration, DisplayNameStyle, DisplayNameStyleRequest,
    EntranceSound, EntranceSoundChoice,
};
use crate::ids::{GuildId, Snowflake, UserId};
use crate::patch::nullable;
use crate::preferences::is_accent_color;
use crate::presence::ActivityKind;
use serde::{Deserialize, Serialize};

pub const PRONOUNS_MAX_CHARS: usize = 40;
pub const SHOWCASE_GAMES_MAX: usize = 5;
pub const SHOWCASE_GAME_MAX_CHARS: usize = 64;
pub const FRIEND_NICKNAME_MAX_CHARS: usize = 32;
pub const RECENT_ACTIVITIES_MAX: usize = 10;
pub const LONG_TIME_MEMBER_SECS: i64 = 365 * 86_400;
pub const SENIORITY_TIER_DAYS: [i64; 4] = [91, 182, 365, 730];
pub const ACTIVITY_TIER_HOURS: [i64; 4] = [1, 10, 50, 200];
pub const WIN_TIERS: [i64; 4] = [1, 10, 50, 200];
pub const PIONEER_WINDOW_SECS: i64 = 90 * 86_400;
pub const AVATAR_DECORATIONS: [&str; 26] = [
    "aurora",
    "ember",
    "frost",
    "neon",
    "sakura",
    "gold",
    "stellar",
    "ocean",
    "wings",
    "ivy",
    "nebula",
    "crest",
    "dragon",
    "seraph",
    "amethyst",
    "blaze",
    "storm",
    "bloom",
    "kitsune",
    "arcade",
    "orbit",
    "laurel",
    "pixel",
    "crystal",
    "cat",
    "constellation",
];
pub const PROFILE_EFFECTS: [&str; 12] = [
    "borealis",
    "starfall",
    "embers",
    "crystals",
    "spectral",
    "golden_mist",
    "petals",
    "bubbles",
    "fireflies",
    "drizzle",
    "confetti",
    "retro_grid",
];
pub const NAMEPLATES: [&str; 12] = [
    "dusk", "lagoon", "forest", "ember", "aurora", "sakura", "cosmos", "slate", "circuit", "koi",
    "peaks", "meadow",
];
pub const FRIEND_NICKNAME_UPDATE: &str = "FRIEND_NICKNAME_UPDATE";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileTheme {
    #[serde(deserialize_with = "theme_color")]
    pub primary: u32,
    #[serde(deserialize_with = "theme_color")]
    pub accent: u32,
}

impl ProfileTheme {
    pub fn is_valid(self) -> bool {
        is_accent_color(self.primary) && is_accent_color(self.accent)
    }
}

pub fn parse_hex_color(raw: &str) -> Option<u32> {
    let digits = raw.strip_prefix('#')?;
    if digits.len() != 6 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(digits, 16).ok()
}

struct ThemeColorVisitor;

impl serde::de::Visitor<'_> for ThemeColorVisitor {
    type Value = u32;

    fn expecting(&self, formatter: &mut std::fmt::Formatter) -> std::fmt::Result {
        formatter.write_str("a color written #RRGGBB or an integer from 0 to 16777215")
    }

    fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<u32, E> {
        u32::try_from(value).map_err(|_| E::custom("theme colors must be between 0 and 16777215"))
    }

    fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<u32, E> {
        u64::try_from(value)
            .map_err(|_| E::custom("theme colors must be between 0 and 16777215"))
            .and_then(|value| self.visit_u64(value))
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<u32, E> {
        parse_hex_color(value).ok_or_else(|| E::custom("theme colors must be written #RRGGBB"))
    }
}

fn theme_color<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    deserializer.deserialize_any(ThemeColorVisitor)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserCosmetics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<ProfileTheme>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub avatar_decoration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_effect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nameplate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_frame: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name_style: Option<DisplayNameStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_decoration: Option<CustomDecoration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<ActiveTag>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileBadge {
    System,
    Official,
    Bot,
    ActiveDeveloper,
    LongTimeMember,
    Founder,
    InstanceAdmin,
    GuildModerator,
    GuildSupporter,
    Pioneer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BadgeTier {
    Bronze,
    Silver,
    Gold,
    Platinum,
}

impl BadgeTier {
    const ALL: [BadgeTier; 4] = [
        BadgeTier::Bronze,
        BadgeTier::Silver,
        BadgeTier::Gold,
        BadgeTier::Platinum,
    ];

    pub fn reached(value: i64, thresholds: [i64; 4]) -> Option<BadgeTier> {
        thresholds
            .iter()
            .zip(Self::ALL)
            .rev()
            .find(|(threshold, _)| value >= **threshold)
            .map(|(_, tier)| tier)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RankedBadgeKind {
    Seniority,
    VoiceHours,
    StreamHours,
    GameHours,
    GameWins,
}

impl RankedBadgeKind {
    pub const fn is_activity(self) -> bool {
        !matches!(self, RankedBadgeKind::Seniority)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RankedBadge {
    pub kind: RankedBadgeKind,
    pub tier: BadgeTier,
    pub value: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActivityTotals {
    pub voice_secs: i64,
    pub stream_secs: i64,
    pub game_secs: i64,
    pub wins: i64,
}

pub fn ranked_badges(age_secs: i64, totals: ActivityTotals) -> Vec<RankedBadge> {
    let days = age_secs.max(0) / 86_400;
    let hours = |secs: i64| secs.max(0) / 3_600;
    [
        (RankedBadgeKind::Seniority, days, SENIORITY_TIER_DAYS),
        (
            RankedBadgeKind::VoiceHours,
            hours(totals.voice_secs),
            ACTIVITY_TIER_HOURS,
        ),
        (
            RankedBadgeKind::StreamHours,
            hours(totals.stream_secs),
            ACTIVITY_TIER_HOURS,
        ),
        (
            RankedBadgeKind::GameHours,
            hours(totals.game_secs),
            ACTIVITY_TIER_HOURS,
        ),
        (RankedBadgeKind::GameWins, totals.wins.max(0), WIN_TIERS),
    ]
    .into_iter()
    .filter_map(|(kind, value, thresholds)| {
        BadgeTier::reached(value, thresholds).map(|tier| RankedBadge { kind, tier, value })
    })
    .collect()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentActivity {
    pub kind: ActivityKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    pub started_at: i64,
    pub ended_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileDetails {
    #[serde(default)]
    pub pronouns: Option<String>,
    #[serde(default)]
    pub theme: Option<ProfileTheme>,
    #[serde(default)]
    pub avatar_decoration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_effect: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nameplate: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_frame: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name_style: Option<DisplayNameStyle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_decoration: Option<CustomDecoration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<ActiveTag>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_layout: Option<BadgeLayout>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entrance_sound: Option<EntranceSound>,
    #[serde(default)]
    pub showcase_games: Vec<String>,
    #[serde(default)]
    pub connections: Vec<crate::connections::PublicConnection>,
    #[serde(default)]
    pub badges: Vec<ProfileBadge>,
    #[serde(default)]
    pub ranked_badges: Vec<RankedBadge>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_activity_badges: Option<bool>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_joined_at: Option<i64>,
    #[serde(default)]
    pub recent_activities: Vec<RecentActivity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_nickname: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProfileDetailsRequest {
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub pronouns: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub theme: Option<Option<ProfileTheme>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub avatar_decoration: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub profile_effect: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub nameplate: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub profile_frame: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub display_name_style: Option<Option<DisplayNameStyleRequest>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub custom_decoration_id: Option<Option<Snowflake>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub active_tag_guild_id: Option<Option<GuildId>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge_layout: Option<BadgeLayout>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub entrance_sound: Option<Option<EntranceSoundChoice>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub showcase_games: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hide_activity_badges: Option<bool>,
}

impl UpdateProfileDetailsRequest {
    pub fn is_empty(&self) -> bool {
        self.pronouns.is_none()
            && self.theme.is_none()
            && self.avatar_decoration.is_none()
            && self.profile_effect.is_none()
            && self.nameplate.is_none()
            && self.profile_frame.is_none()
            && self.display_name_style.is_none()
            && self.custom_decoration_id.is_none()
            && self.active_tag_guild_id.is_none()
            && self.badge_layout.is_none()
            && self.entrance_sound.is_none()
            && self.showcase_games.is_none()
            && self.hide_activity_badges.is_none()
    }

    pub fn touches_cosmetics(&self) -> bool {
        self.theme.is_some()
            || self.avatar_decoration.is_some()
            || self.profile_effect.is_some()
            || self.nameplate.is_some()
            || self.profile_frame.is_some()
            || self.display_name_style.is_some()
            || self.custom_decoration_id.is_some()
            || self.active_tag_guild_id.is_some()
            || self.badge_layout.is_some()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileQuery {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendNicknameRequest {
    #[serde(default)]
    pub nickname: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendNickname {
    pub user_id: UserId,
    pub nickname: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileIssue {
    Pronouns,
    Games,
    TooManyGames,
    Theme,
    Decoration,
    Effect,
    Nameplate,
    Nickname,
}

impl ProfileIssue {
    pub fn message(self) -> String {
        match self {
            Self::Pronouns => {
                format!("pronouns must contain at most {PRONOUNS_MAX_CHARS} printable characters")
            }
            Self::Games => format!(
                "each showcase game must contain 1 to {SHOWCASE_GAME_MAX_CHARS} printable characters"
            ),
            Self::TooManyGames => format!("a profile shows at most {SHOWCASE_GAMES_MAX} games"),
            Self::Theme => "theme colors must be between 0 and 16777215".into(),
            Self::Decoration => format!(
                "avatar_decoration must be one of {}",
                AVATAR_DECORATIONS.join(", ")
            ),
            Self::Effect => format!("profile_effect must be one of {}", PROFILE_EFFECTS.join(", ")),
            Self::Nameplate => format!("nameplate must be one of {}", NAMEPLATES.join(", ")),
            Self::Nickname => format!(
                "nickname must contain at most {FRIEND_NICKNAME_MAX_CHARS} printable characters"
            ),
        }
    }
}

fn single_line(text: &str, max_chars: usize) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > max_chars
        || trimmed.chars().any(char::is_control)
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn optional_line(
    raw: Option<&str>,
    max_chars: usize,
    issue: ProfileIssue,
) -> Result<Option<String>, ProfileIssue> {
    let text = raw.map(str::trim).unwrap_or_default();
    if text.is_empty() {
        return Ok(None);
    }
    single_line(text, max_chars).map(Some).ok_or(issue)
}

pub fn validated_pronouns(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    optional_line(raw, PRONOUNS_MAX_CHARS, ProfileIssue::Pronouns)
}

pub fn validated_nickname(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    optional_line(raw, FRIEND_NICKNAME_MAX_CHARS, ProfileIssue::Nickname)
}

pub fn validated_games(raw: &[String]) -> Result<Vec<String>, ProfileIssue> {
    let mut games: Vec<String> = Vec::new();
    for entry in raw {
        if entry.trim().is_empty() {
            continue;
        }
        let game = single_line(entry, SHOWCASE_GAME_MAX_CHARS).ok_or(ProfileIssue::Games)?;
        if !games
            .iter()
            .any(|known| known.to_lowercase() == game.to_lowercase())
        {
            games.push(game);
        }
    }
    if games.len() > SHOWCASE_GAMES_MAX {
        return Err(ProfileIssue::TooManyGames);
    }
    Ok(games)
}

fn catalogued(
    raw: Option<&str>,
    catalogue: &[&str],
    issue: ProfileIssue,
) -> Result<Option<String>, ProfileIssue> {
    let Some(id) = raw.map(str::trim).filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    catalogue
        .iter()
        .find(|known| **known == id)
        .map(|known| Some((*known).to_string()))
        .ok_or(issue)
}

pub fn validated_decoration(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    catalogued(raw, &AVATAR_DECORATIONS, ProfileIssue::Decoration)
}

pub fn validated_effect(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    catalogued(raw, &PROFILE_EFFECTS, ProfileIssue::Effect)
}

pub fn validated_nameplate(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    catalogued(raw, &NAMEPLATES, ProfileIssue::Nameplate)
}

pub fn known_decoration(raw: Option<String>) -> Option<String> {
    raw.filter(|id| AVATAR_DECORATIONS.contains(&id.as_str()))
}

pub fn known_effect(raw: Option<String>) -> Option<String> {
    raw.filter(|id| PROFILE_EFFECTS.contains(&id.as_str()))
}

pub fn known_nameplate(raw: Option<String>) -> Option<String> {
    raw.filter(|id| NAMEPLATES.contains(&id.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn badges_serialize_in_snake_case() {
        assert_eq!(
            serde_json::to_value(ProfileBadge::LongTimeMember).expect("badge"),
            serde_json::json!("long_time_member")
        );
    }

    #[test]
    fn games_are_trimmed_deduplicated_and_bounded() {
        let raw: Vec<String> = ["  Hades ", "", "hades", "Celeste", "Outer Wilds"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            validated_games(&raw),
            Ok(vec!["Hades".into(), "Celeste".into(), "Outer Wilds".into()])
        );
        let six: Vec<String> = (0..6).map(|index| format!("Jeu {index}")).collect();
        assert_eq!(validated_games(&six), Err(ProfileIssue::TooManyGames));
        assert_eq!(
            validated_games(&["a".repeat(SHOWCASE_GAME_MAX_CHARS + 1)]),
            Err(ProfileIssue::Games)
        );
        assert_eq!(
            validated_games(&["deux\nlignes".to_string()]),
            Err(ProfileIssue::Games)
        );
    }

    #[test]
    fn short_texts_and_decorations_are_validated() {
        assert_eq!(
            validated_pronouns(Some(" iel/ellui ")),
            Ok(Some("iel/ellui".into()))
        );
        assert_eq!(validated_pronouns(Some("")), Ok(None));
        assert_eq!(
            validated_pronouns(Some(&"x".repeat(PRONOUNS_MAX_CHARS + 1))),
            Err(ProfileIssue::Pronouns)
        );
        assert_eq!(validated_nickname(Some("Bibou")), Ok(Some("Bibou".into())));
        assert_eq!(
            validated_nickname(Some("a\u{7}")),
            Err(ProfileIssue::Nickname)
        );
        assert_eq!(validated_decoration(Some("neon")), Ok(Some("neon".into())));
        assert_eq!(validated_decoration(None), Ok(None));
        assert_eq!(
            validated_decoration(Some("rainbow")),
            Err(ProfileIssue::Decoration)
        );
        assert!(ProfileTheme {
            primary: 0x5865F2,
            accent: 0xEB459E
        }
        .is_valid());
        assert!(!ProfileTheme {
            primary: 0x0100_0000,
            accent: 0
        }
        .is_valid());
    }

    #[test]
    fn cosmetics_come_only_from_the_server_catalogues() {
        assert_eq!(AVATAR_DECORATIONS.len(), 26);
        assert_eq!(PROFILE_EFFECTS.len(), 12);
        assert_eq!(NAMEPLATES.len(), 12);
        for kept in [
            "aurora", "ember", "frost", "neon", "sakura", "gold", "stellar", "ocean", "wings",
            "ivy", "nebula", "crest", "dragon", "seraph", "amethyst", "blaze", "storm", "bloom",
            "kitsune", "arcade",
        ] {
            assert_eq!(known_decoration(Some(kept.into())), Some(kept.into()));
        }
        assert_eq!(
            &AVATAR_DECORATIONS[..20],
            &[
                "aurora", "ember", "frost", "neon", "sakura", "gold", "stellar", "ocean", "wings",
                "ivy", "nebula", "crest", "dragon", "seraph", "amethyst", "blaze", "storm",
                "bloom", "kitsune", "arcade",
            ]
        );
        assert_eq!(
            &PROFILE_EFFECTS[..9],
            &[
                "borealis",
                "starfall",
                "embers",
                "crystals",
                "spectral",
                "golden_mist",
                "petals",
                "bubbles",
                "fireflies",
            ]
        );
        for kept in [
            "borealis",
            "starfall",
            "embers",
            "crystals",
            "spectral",
            "golden_mist",
        ] {
            assert_eq!(known_effect(Some(kept.into())), Some(kept.into()));
        }
        for kept in [
            "dusk", "lagoon", "forest", "ember", "aurora", "sakura", "cosmos", "slate",
        ] {
            assert_eq!(known_nameplate(Some(kept.into())), Some(kept.into()));
        }
        for id in AVATAR_DECORATIONS
            .iter()
            .chain(PROFILE_EFFECTS.iter())
            .chain(NAMEPLATES.iter())
        {
            assert!(
                id.bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte == b'_'),
                "{id}"
            );
        }
        assert_eq!(
            validated_effect(Some(" starfall ")),
            Ok(Some("starfall".into()))
        );
        assert_eq!(
            validated_nameplate(Some("cosmos")),
            Ok(Some("cosmos".into()))
        );
        assert_eq!(validated_nameplate(Some("")), Ok(None));
        for hostile in [
            "https://example.org/plate.png",
            "//evil.test/a.svg",
            "../../etc/passwd",
            "data:image/svg+xml,<svg/>",
            "COSMOS",
        ] {
            assert_eq!(validated_effect(Some(hostile)), Err(ProfileIssue::Effect));
            assert_eq!(
                validated_nameplate(Some(hostile)),
                Err(ProfileIssue::Nameplate)
            );
            assert_eq!(
                validated_decoration(Some(hostile)),
                Err(ProfileIssue::Decoration)
            );
        }
        assert_eq!(known_nameplate(Some("ghost".into())), None);
        assert_eq!(known_effect(Some("embers".into())), Some("embers".into()));
    }

    #[test]
    fn theme_colors_read_hex_or_integers_and_nothing_else() {
        assert_eq!(parse_hex_color("#5865F2"), Some(0x5865F2));
        assert_eq!(parse_hex_color("#5865f2"), Some(0x5865F2));
        for bad in [
            "5865F2",
            "#5865F",
            "#5865F2AA",
            "#GG0000",
            "url(#a)",
            "#+12345",
        ] {
            assert_eq!(parse_hex_color(bad), None, "{bad}");
        }
        let theme: ProfileTheme =
            serde_json::from_str(r##"{"primary":"#000000","accent":16777215}"##).expect("theme");
        assert_eq!(
            theme,
            ProfileTheme {
                primary: 0,
                accent: 0xFF_FF_FF
            }
        );
        for bad in [
            r##"{"primary":"https://example.org/x.png","accent":0}"##,
            r##"{"primary":4294967296,"accent":0}"##,
            r##"{"primary":-1,"accent":0}"##,
            r##"{"primary":"#FFF","accent":0}"##,
        ] {
            assert!(serde_json::from_str::<ProfileTheme>(bad).is_err(), "{bad}");
        }
        let wide: ProfileTheme =
            serde_json::from_str(r##"{"primary":16777216,"accent":0}"##).expect("read");
        assert!(!wide.is_valid());
        let patch: UpdateProfileDetailsRequest =
            serde_json::from_str(r#"{"profile_effect":null,"nameplate":"dusk"}"#).expect("patch");
        assert!(patch.touches_cosmetics());
        assert_eq!(patch.profile_effect, Some(None));
        let quiet: UpdateProfileDetailsRequest =
            serde_json::from_str(r#"{"pronouns":"il"}"#).expect("quiet");
        assert!(!quiet.touches_cosmetics());
        let worn: UpdateProfileDetailsRequest = serde_json::from_str(
            r#"{"active_tag_guild_id":null,"entrance_sound":{"builtin":"chime"},"display_name_style":null}"#,
        )
        .expect("worn");
        assert_eq!(worn.active_tag_guild_id, Some(None));
        assert_eq!(worn.display_name_style, Some(None));
        assert!(worn.entrance_sound.is_some());
        assert!(worn.touches_cosmetics());
        let sound_only: UpdateProfileDetailsRequest =
            serde_json::from_str(r#"{"entrance_sound":null}"#).expect("sound");
        assert!(!sound_only.is_empty());
        assert!(!sound_only.touches_cosmetics());
    }

    #[test]
    fn update_requests_tell_cleared_fields_from_untouched_ones() {
        let parsed: UpdateProfileDetailsRequest =
            serde_json::from_str(r#"{"pronouns":null,"showcase_games":["Hades"]}"#)
                .expect("request");
        assert_eq!(parsed.pronouns, Some(None));
        assert_eq!(parsed.theme, None);
        assert_eq!(parsed.showcase_games, Some(vec!["Hades".to_string()]));
        assert!(!parsed.is_empty());
        assert!(UpdateProfileDetailsRequest::default().is_empty());
    }

    #[test]
    fn tiers_climb_from_bronze_to_platinum_at_their_thresholds() {
        assert_eq!(BadgeTier::reached(0, ACTIVITY_TIER_HOURS), None);
        assert_eq!(
            BadgeTier::reached(1, ACTIVITY_TIER_HOURS),
            Some(BadgeTier::Bronze)
        );
        assert_eq!(
            BadgeTier::reached(49, ACTIVITY_TIER_HOURS),
            Some(BadgeTier::Silver)
        );
        assert_eq!(
            BadgeTier::reached(50, ACTIVITY_TIER_HOURS),
            Some(BadgeTier::Gold)
        );
        assert_eq!(
            BadgeTier::reached(10_000, ACTIVITY_TIER_HOURS),
            Some(BadgeTier::Platinum)
        );
        assert_eq!(
            serde_json::to_value(RankedBadge {
                kind: RankedBadgeKind::StreamHours,
                tier: BadgeTier::Platinum,
                value: 200,
            })
            .expect("badge"),
            serde_json::json!({ "kind": "stream_hours", "tier": "platinum", "value": 200 })
        );
    }

    #[test]
    fn ranked_badges_count_whole_hours_days_and_wins() {
        let totals = ActivityTotals {
            voice_secs: 3_599,
            stream_secs: 3_600,
            game_secs: 36_000,
            wins: 50,
        };
        let badges = ranked_badges(90 * 86_400, totals);
        assert_eq!(
            badges,
            vec![
                RankedBadge {
                    kind: RankedBadgeKind::StreamHours,
                    tier: BadgeTier::Bronze,
                    value: 1,
                },
                RankedBadge {
                    kind: RankedBadgeKind::GameHours,
                    tier: BadgeTier::Silver,
                    value: 10,
                },
                RankedBadge {
                    kind: RankedBadgeKind::GameWins,
                    tier: BadgeTier::Gold,
                    value: 50,
                },
            ]
        );
        let elder = ranked_badges(730 * 86_400, ActivityTotals::default());
        assert_eq!(elder.len(), 1);
        assert_eq!(elder[0].tier, BadgeTier::Platinum);
        assert!(!elder[0].kind.is_activity());
        assert!(ranked_badges(-5, ActivityTotals::default()).is_empty());
        let parsed: UpdateProfileDetailsRequest =
            serde_json::from_value(serde_json::json!({ "hide_activity_badges": true }))
                .expect("request");
        assert_eq!(parsed.hide_activity_badges, Some(true));
        assert!(!parsed.is_empty());
    }
}
