use crate::full_profile::{parse_hex_color, ProfileBadge, RankedBadgeKind};
use crate::ids::{GuildId, Snowflake};
use crate::soundboard::{builtin_sound, SoundId};
use serde::{Deserialize, Serialize};

pub const TAG_TEXT_MIN: usize = 2;
pub const TAG_TEXT_MAX: usize = 4;
pub const TAG_BADGES: [&str; 20] = [
    "shield", "flame", "bolt", "star", "gamepad", "crown", "leaf", "code", "heart", "moon", "sun",
    "diamond", "anchor", "rocket", "music", "paw", "flower", "wave", "mountain", "hexagon",
];
pub const PROFILE_FRAMES: [&str; 6] = [
    "gilded",
    "double",
    "ornate",
    "neon_line",
    "dotted",
    "engraved",
];
pub const DECORATION_MAX_BYTES: usize = 512 * 1024;
pub const DECORATION_MAX_SIDE: u32 = 512;
pub const DECORATION_MAX_FRAMES: usize = 64;
pub const DECORATION_NAME_MAX_CHARS: usize = 32;
pub const DECORATIONS_MAX: usize = 64;
pub const ENTRANCE_SOUND_COOLDOWN_SECS: u64 = 30;
pub const ENTRANCE_SOUND_VOLUME: f64 = 0.5;
pub const LOCKED_BADGES: [&str; 5] = [
    "system",
    "official",
    "bot",
    "instance_admin",
    "guild_moderator",
];
pub const PERSONAL_BADGES: [&str; 10] = [
    "active_developer",
    "long_time_member",
    "founder",
    "pioneer",
    "seniority",
    "voice_hours",
    "stream_hours",
    "game_hours",
    "game_wins",
    "guild_supporter",
];

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildTag {
    pub text: String,
    pub badge: String,
    pub color: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildTagRequest {
    pub text: String,
    pub badge: String,
    pub color: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveTag {
    pub guild_id: GuildId,
    pub text: String,
    pub badge: String,
    pub color: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WearableTag {
    pub guild_id: GuildId,
    pub guild_name: String,
    pub tag: GuildTag,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagGuild {
    pub id: GuildId,
    pub name: String,
    #[serde(default)]
    pub icon_url: Option<String>,
    pub member_count: i64,
    pub member: bool,
    pub joinable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TagCard {
    pub text: String,
    pub badge: String,
    pub color: u32,
    pub private: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild: Option<TagGuild>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GuildTagEvent {
    pub guild_id: GuildId,
    pub tag: Option<GuildTag>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameFont {
    Default,
    Mono,
    Serif,
    Condensed,
    Rounded,
}

impl NameFont {
    pub const ALL: [Self; 5] = [
        Self::Default,
        Self::Mono,
        Self::Serif,
        Self::Condensed,
        Self::Rounded,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Mono => "mono",
            Self::Serif => "serif",
            Self::Condensed => "condensed",
            Self::Rounded => "rounded",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|font| font.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayNameStyle {
    pub font: NameFont,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gradient: Option<u32>,
}

impl DisplayNameStyle {
    pub fn is_plain(self) -> bool {
        self.font == NameFont::Default && self.color.is_none() && self.gradient.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayNameStyleRequest {
    pub font: String,
    #[serde(default)]
    pub color: Option<String>,
    #[serde(default)]
    pub gradient: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomDecoration {
    pub id: Snowflake,
    pub url: String,
    pub still_url: String,
    pub animated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecorationAsset {
    pub id: Snowflake,
    pub name: String,
    pub url: String,
    pub still_url: String,
    pub animated: bool,
    pub width: u32,
    pub height: u32,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct BadgeLayout {
    #[serde(default)]
    pub order: Vec<String>,
    #[serde(default)]
    pub hidden: Vec<String>,
}

impl BadgeLayout {
    pub fn is_empty(&self) -> bool {
        self.order.is_empty() && self.hidden.is_empty()
    }

    pub fn hides(&self, key: &str) -> bool {
        self.hidden.iter().any(|hidden| hidden == key)
    }

    pub fn rank(&self, key: &str) -> usize {
        self.order
            .iter()
            .position(|known| known == key)
            .unwrap_or(self.order.len())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntranceSoundChoice {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_id: Option<SoundId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EntranceSound {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_id: Option<SoundId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppIcon {
    Classic,
    Aurora,
    Ember,
    Forest,
    Night,
    Petal,
}

impl AppIcon {
    pub const ALL: [Self; 6] = [
        Self::Classic,
        Self::Aurora,
        Self::Ember,
        Self::Forest,
        Self::Night,
        Self::Petal,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Aurora => "aurora",
            Self::Ember => "ember",
            Self::Forest => "forest",
            Self::Night => "night",
            Self::Petal => "petal",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|icon| icon.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TypingIndicator {
    Dots,
    Wave,
    Bar,
    Keyboard,
}

impl TypingIndicator {
    pub const ALL: [Self; 4] = [Self::Dots, Self::Wave, Self::Bar, Self::Keyboard];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Dots => "dots",
            Self::Wave => "wave",
            Self::Bar => "bar",
            Self::Keyboard => "keyboard",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.as_str() == raw)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdentityIssue {
    TagText,
    TagBadge,
    Color,
    Frame,
    NameFont,
    NameGradient,
    BadgeKey,
    BadgeRepeated,
    EntranceSound,
    DecorationName,
}

impl IdentityIssue {
    pub fn message(self) -> String {
        match self {
            Self::TagText => format!(
                "tag text must contain {TAG_TEXT_MIN} to {TAG_TEXT_MAX} ASCII letters or digits"
            ),
            Self::TagBadge => format!("badge must be one of {}", TAG_BADGES.join(", ")),
            Self::Color => "colors must be written #RRGGBB".into(),
            Self::Frame => format!("profile_frame must be one of {}", PROFILE_FRAMES.join(", ")),
            Self::NameFont => format!(
                "font must be one of {}",
                NameFont::ALL.map(NameFont::as_str).join(", ")
            ),
            Self::NameGradient => "a gradient needs a first color".into(),
            Self::BadgeKey => format!(
                "badge keys must be among {}; system, official, bot, instance_admin and guild_moderator can be neither moved nor hidden",
                PERSONAL_BADGES.join(", ")
            ),
            Self::BadgeRepeated => "each badge key may appear only once".into(),
            Self::EntranceSound => {
                "entrance_sound must name either a built-in sound or a sound of one of your servers"
                    .into()
            }
            Self::DecorationName => format!(
                "decoration names must contain 1 to {DECORATION_NAME_MAX_CHARS} printable characters"
            ),
        }
    }
}

pub fn validated_tag_text(raw: &str) -> Result<String, IdentityIssue> {
    let text = raw.trim();
    let length = text.len();
    if !(TAG_TEXT_MIN..=TAG_TEXT_MAX).contains(&length)
        || !text.bytes().all(|byte| byte.is_ascii_alphanumeric())
    {
        return Err(IdentityIssue::TagText);
    }
    Ok(text.to_string())
}

pub fn validated_tag_badge(raw: &str) -> Result<String, IdentityIssue> {
    TAG_BADGES
        .iter()
        .find(|known| **known == raw)
        .map(|known| (*known).to_string())
        .ok_or(IdentityIssue::TagBadge)
}

pub fn validated_color(raw: &str) -> Result<u32, IdentityIssue> {
    parse_hex_color(raw).ok_or(IdentityIssue::Color)
}

pub fn validated_tag(request: &GuildTagRequest) -> Result<GuildTag, IdentityIssue> {
    Ok(GuildTag {
        text: validated_tag_text(&request.text)?,
        badge: validated_tag_badge(&request.badge)?,
        color: validated_color(&request.color)?,
    })
}

pub fn known_tag_badge(raw: Option<String>) -> Option<String> {
    raw.filter(|badge| TAG_BADGES.contains(&badge.as_str()))
}

pub fn stored_tag(
    text: Option<String>,
    badge: Option<String>,
    color: Option<i64>,
) -> Option<GuildTag> {
    let text = text.filter(|text| validated_tag_text(text).is_ok())?;
    let badge = known_tag_badge(badge)?;
    let color = color
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| *value <= 0x00FF_FFFF)?;
    Some(GuildTag { text, badge, color })
}

pub fn validated_frame(raw: Option<&str>) -> Result<Option<String>, IdentityIssue> {
    let Some(id) = raw.map(str::trim).filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    PROFILE_FRAMES
        .iter()
        .find(|known| **known == id)
        .map(|known| Some((*known).to_string()))
        .ok_or(IdentityIssue::Frame)
}

pub fn known_frame(raw: Option<String>) -> Option<String> {
    raw.filter(|id| PROFILE_FRAMES.contains(&id.as_str()))
}

pub fn validated_name_style(
    request: &DisplayNameStyleRequest,
) -> Result<Option<DisplayNameStyle>, IdentityIssue> {
    let font = NameFont::parse(request.font.trim()).ok_or(IdentityIssue::NameFont)?;
    let color = request.color.as_deref().map(validated_color).transpose()?;
    let gradient = request
        .gradient
        .as_deref()
        .map(validated_color)
        .transpose()?;
    if gradient.is_some() && color.is_none() {
        return Err(IdentityIssue::NameGradient);
    }
    let style = DisplayNameStyle {
        font,
        color,
        gradient,
    };
    Ok((!style.is_plain()).then_some(style))
}

pub fn stored_name_style(
    font: Option<String>,
    color: Option<i64>,
    gradient: Option<i64>,
) -> Option<DisplayNameStyle> {
    let font = font.as_deref().and_then(NameFont::parse)?;
    let color_of = |raw: Option<i64>| {
        raw.and_then(|value| u32::try_from(value).ok())
            .filter(|value| *value <= 0x00FF_FFFF)
    };
    let color = color_of(color);
    let gradient = color.and(color_of(gradient));
    let style = DisplayNameStyle {
        font,
        color,
        gradient,
    };
    (!style.is_plain()).then_some(style)
}

pub fn badge_key(badge: ProfileBadge) -> &'static str {
    match badge {
        ProfileBadge::System => "system",
        ProfileBadge::Official => "official",
        ProfileBadge::Bot => "bot",
        ProfileBadge::ActiveDeveloper => "active_developer",
        ProfileBadge::LongTimeMember => "long_time_member",
        ProfileBadge::Founder => "founder",
        ProfileBadge::InstanceAdmin => "instance_admin",
        ProfileBadge::GuildModerator => "guild_moderator",
        ProfileBadge::GuildSupporter => "guild_supporter",
        ProfileBadge::Pioneer => "pioneer",
    }
}

pub fn ranked_key(kind: RankedBadgeKind) -> &'static str {
    match kind {
        RankedBadgeKind::Seniority => "seniority",
        RankedBadgeKind::VoiceHours => "voice_hours",
        RankedBadgeKind::StreamHours => "stream_hours",
        RankedBadgeKind::GameHours => "game_hours",
        RankedBadgeKind::GameWins => "game_wins",
    }
}

pub fn is_locked_badge(key: &str) -> bool {
    LOCKED_BADGES.contains(&key)
}

fn personal_keys(raw: &[String]) -> Result<Vec<String>, IdentityIssue> {
    let mut keys: Vec<String> = Vec::with_capacity(raw.len());
    for entry in raw {
        let key = entry.trim();
        if !PERSONAL_BADGES.contains(&key) {
            return Err(IdentityIssue::BadgeKey);
        }
        if keys.iter().any(|known| known == key) {
            return Err(IdentityIssue::BadgeRepeated);
        }
        keys.push(key.to_string());
    }
    Ok(keys)
}

pub fn validated_badge_layout(raw: &BadgeLayout) -> Result<BadgeLayout, IdentityIssue> {
    Ok(BadgeLayout {
        order: personal_keys(&raw.order)?,
        hidden: personal_keys(&raw.hidden)?,
    })
}

pub fn stored_badge_layout(raw: Option<&str>) -> BadgeLayout {
    raw.and_then(|json| serde_json::from_str::<BadgeLayout>(json).ok())
        .and_then(|layout| validated_badge_layout(&layout).ok())
        .unwrap_or_default()
}

pub fn arranged_badges(badges: &mut Vec<ProfileBadge>, layout: &BadgeLayout, own: bool) {
    if !own {
        badges.retain(|badge| {
            let key = badge_key(*badge);
            is_locked_badge(key) || !layout.hides(key)
        });
    }
    if layout.order.is_empty() {
        return;
    }
    badges.sort_by_key(|badge| {
        let key = badge_key(*badge);
        if is_locked_badge(key) {
            0
        } else {
            1 + layout.rank(key)
        }
    });
}

pub fn arranged_ranked(
    ranked: &mut Vec<crate::full_profile::RankedBadge>,
    layout: &BadgeLayout,
    own: bool,
) {
    if !own {
        ranked.retain(|badge| !layout.hides(ranked_key(badge.kind)));
    }
    ranked.sort_by_key(|badge| layout.rank(ranked_key(badge.kind)));
}

pub fn validated_entrance_shape(
    choice: &EntranceSoundChoice,
) -> Result<EntranceSoundChoice, IdentityIssue> {
    match (choice.builtin.as_deref(), choice.sound_id) {
        (Some(key), None) => builtin_sound(key.trim())
            .map(|sound| EntranceSoundChoice {
                builtin: Some(sound.key.to_string()),
                sound_id: None,
            })
            .ok_or(IdentityIssue::EntranceSound),
        (None, Some(sound_id)) => Ok(EntranceSoundChoice {
            builtin: None,
            sound_id: Some(sound_id),
        }),
        _ => Err(IdentityIssue::EntranceSound),
    }
}

pub fn validated_decoration_name(raw: &str) -> Result<String, IdentityIssue> {
    let name = raw.trim();
    if name.is_empty()
        || name.chars().count() > DECORATION_NAME_MAX_CHARS
        || name.chars().any(char::is_control)
    {
        return Err(IdentityIssue::DecorationName);
    }
    Ok(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::full_profile::{BadgeTier, RankedBadge};
    use serde_json::json;

    #[test]
    fn tag_text_is_two_to_four_plain_ascii_letters_or_digits() {
        assert_eq!(validated_tag_text(" RC "), Ok("RC".into()));
        assert_eq!(validated_tag_text("Ab12"), Ok("Ab12".into()));
        for bad in [
            "A",
            "ABCDE",
            "A B",
            "AB\u{200B}",
            "\u{202E}AB",
            "ÉCOL",
            "АВС",
            "AB!",
            "",
            "A\tB",
        ] {
            assert_eq!(
                validated_tag_text(bad),
                Err(IdentityIssue::TagText),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn tags_take_their_badge_from_the_list_and_a_strict_hex_color() {
        let tag = validated_tag(&GuildTagRequest {
            text: "RCD".into(),
            badge: "shield".into(),
            color: "#5865F2".into(),
        })
        .expect("tag");
        assert_eq!(tag.color, 0x5865F2);
        for (badge, color, issue) in [
            ("skull", "#000000", IdentityIssue::TagBadge),
            ("../shield", "#000000", IdentityIssue::TagBadge),
            ("shield", "5865F2", IdentityIssue::Color),
            ("shield", "#5865F", IdentityIssue::Color),
            ("shield", "red", IdentityIssue::Color),
            ("shield", "#5865F2;x", IdentityIssue::Color),
        ] {
            assert_eq!(
                validated_tag(&GuildTagRequest {
                    text: "RCD".into(),
                    badge: badge.into(),
                    color: color.into(),
                }),
                Err(issue)
            );
        }
        assert_eq!(TAG_BADGES.len(), 20);
        assert!(stored_tag(Some("RC".into()), Some("bolt".into()), Some(1)).is_some());
        assert!(stored_tag(Some("R C".into()), Some("bolt".into()), Some(1)).is_none());
        assert!(stored_tag(Some("RC".into()), Some("ghost".into()), Some(1)).is_none());
        assert!(stored_tag(Some("RC".into()), Some("bolt".into()), Some(1 << 24)).is_none());
    }

    #[test]
    fn name_styles_need_a_known_font_and_a_first_color_before_a_gradient() {
        let style = validated_name_style(&DisplayNameStyleRequest {
            font: "serif".into(),
            color: Some("#FFFFFF".into()),
            gradient: Some("#FFFF00".into()),
        })
        .expect("style")
        .expect("not plain");
        assert_eq!(style.font, NameFont::Serif);
        assert_eq!(style.gradient, Some(0xFFFF00));
        assert_eq!(
            validated_name_style(&DisplayNameStyleRequest {
                font: "default".into(),
                color: None,
                gradient: None,
            }),
            Ok(None)
        );
        assert_eq!(
            validated_name_style(&DisplayNameStyleRequest {
                font: "comic".into(),
                color: None,
                gradient: None,
            }),
            Err(IdentityIssue::NameFont)
        );
        assert_eq!(
            validated_name_style(&DisplayNameStyleRequest {
                font: "mono".into(),
                color: None,
                gradient: Some("#112233".into()),
            }),
            Err(IdentityIssue::NameGradient)
        );
        assert_eq!(
            validated_name_style(&DisplayNameStyleRequest {
                font: "mono".into(),
                color: Some("url(#x)".into()),
                gradient: None,
            }),
            Err(IdentityIssue::Color)
        );
        assert_eq!(
            stored_name_style(Some("mono".into()), None, Some(5)),
            Some(DisplayNameStyle {
                font: NameFont::Mono,
                color: None,
                gradient: None
            })
        );
        assert_eq!(stored_name_style(Some("wild".into()), Some(1), None), None);
    }

    #[test]
    fn frames_and_icons_come_from_closed_lists() {
        assert_eq!(validated_frame(Some("gilded")), Ok(Some("gilded".into())));
        assert_eq!(validated_frame(Some("")), Ok(None));
        assert_eq!(validated_frame(Some("GILDED")), Err(IdentityIssue::Frame));
        assert_eq!(known_frame(Some("ghost".into())), None);
        assert_eq!(AppIcon::parse("ember"), Some(AppIcon::Ember));
        assert_eq!(AppIcon::parse("../ember"), None);
        assert_eq!(
            TypingIndicator::parse("keyboard"),
            Some(TypingIndicator::Keyboard)
        );
        assert_eq!(AppIcon::ALL.len(), 6);
        assert_eq!(TypingIndicator::ALL.len(), 4);
    }

    #[test]
    fn locked_badges_can_be_neither_moved_nor_hidden() {
        let layout = validated_badge_layout(&BadgeLayout {
            order: vec!["pioneer".into(), "voice_hours".into()],
            hidden: vec!["long_time_member".into()],
        })
        .expect("layout");
        assert_eq!(layout.rank("pioneer"), 0);
        for locked in LOCKED_BADGES {
            assert_eq!(
                validated_badge_layout(&BadgeLayout {
                    order: Vec::new(),
                    hidden: vec![locked.into()],
                }),
                Err(IdentityIssue::BadgeKey)
            );
            assert_eq!(
                validated_badge_layout(&BadgeLayout {
                    order: vec![locked.into()],
                    hidden: Vec::new(),
                }),
                Err(IdentityIssue::BadgeKey)
            );
        }
        assert_eq!(
            validated_badge_layout(&BadgeLayout {
                order: vec!["pioneer".into(), "pioneer".into()],
                hidden: Vec::new(),
            }),
            Err(IdentityIssue::BadgeRepeated)
        );
        let mut badges = vec![
            ProfileBadge::LongTimeMember,
            ProfileBadge::Pioneer,
            ProfileBadge::InstanceAdmin,
        ];
        arranged_badges(&mut badges, &layout, false);
        assert_eq!(
            badges,
            vec![ProfileBadge::InstanceAdmin, ProfileBadge::Pioneer]
        );
        let mut own = vec![ProfileBadge::LongTimeMember, ProfileBadge::Pioneer];
        arranged_badges(&mut own, &layout, true);
        assert_eq!(
            own,
            vec![ProfileBadge::Pioneer, ProfileBadge::LongTimeMember]
        );
        let mut natural = vec![ProfileBadge::Founder, ProfileBadge::GuildModerator];
        arranged_badges(&mut natural, &BadgeLayout::default(), false);
        assert_eq!(
            natural,
            vec![ProfileBadge::Founder, ProfileBadge::GuildModerator]
        );
        let mut ranked = vec![
            RankedBadge {
                kind: RankedBadgeKind::Seniority,
                tier: BadgeTier::Gold,
                value: 400,
            },
            RankedBadge {
                kind: RankedBadgeKind::VoiceHours,
                tier: BadgeTier::Bronze,
                value: 2,
            },
        ];
        arranged_ranked(&mut ranked, &layout, false);
        assert_eq!(ranked[0].kind, RankedBadgeKind::VoiceHours);
        assert_eq!(
            stored_badge_layout(Some("{\"hidden\":[\"system\"]}")),
            BadgeLayout::default()
        );
        for badge in [
            ProfileBadge::System,
            ProfileBadge::Official,
            ProfileBadge::Bot,
            ProfileBadge::ActiveDeveloper,
            ProfileBadge::LongTimeMember,
            ProfileBadge::Founder,
            ProfileBadge::InstanceAdmin,
            ProfileBadge::GuildModerator,
            ProfileBadge::GuildSupporter,
            ProfileBadge::Pioneer,
        ] {
            let key = badge_key(badge);
            assert_eq!(serde_json::to_value(badge).expect("badge"), json!(key));
            assert!(LOCKED_BADGES.contains(&key) ^ PERSONAL_BADGES.contains(&key));
        }
    }

    #[test]
    fn entrance_sounds_name_exactly_one_known_source() {
        assert_eq!(
            validated_entrance_shape(&EntranceSoundChoice {
                builtin: Some("chime".into()),
                sound_id: None,
            })
            .expect("builtin")
            .builtin,
            Some("chime".into())
        );
        for bad in [
            EntranceSoundChoice {
                builtin: Some("ghost".into()),
                sound_id: None,
            },
            EntranceSoundChoice {
                builtin: None,
                sound_id: None,
            },
            EntranceSoundChoice {
                builtin: Some("chime".into()),
                sound_id: Some(Snowflake::from_u64(9)),
            },
        ] {
            assert_eq!(
                validated_entrance_shape(&bad),
                Err(IdentityIssue::EntranceSound)
            );
        }
        let parsed: EntranceSoundChoice =
            serde_json::from_value(json!({ "sound_id": "42" })).expect("choice");
        assert_eq!(parsed.sound_id, Some(Snowflake::from_u64(42)));
    }

    #[test]
    fn decoration_names_are_single_printable_lines() {
        assert_eq!(validated_decoration_name(" Lune "), Ok("Lune".into()));
        assert_eq!(
            validated_decoration_name("a\nb"),
            Err(IdentityIssue::DecorationName)
        );
        assert_eq!(
            validated_decoration_name(&"x".repeat(DECORATION_NAME_MAX_CHARS + 1)),
            Err(IdentityIssue::DecorationName)
        );
    }
}
