use crate::ids::{ChannelId, GuildId, Snowflake, UserId};
use crate::rest::User;
use crate::soundboard::builtin_sound;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const STREAM_PREVIEW_MAX_BYTES: usize = 25 * 1024;
pub const STREAM_PREVIEW_INTERVAL_SECS: u64 = 15;
pub const STREAM_PREVIEW_TTL_SECS: u64 = 60;
pub const STREAM_PREVIEWS_MAX: usize = 512;
pub const STREAM_PREVIEW_NOT_STREAMING_CODE: i32 = 40083;
pub const STREAM_PREVIEW_NOT_STREAMING: &str =
    "share your screen in this voice channel before publishing a preview";
pub const STREAM_PREVIEW_FORMAT: &str = "a stream preview must be a JPEG or WebP image";
pub const VOICE_INVITE_REFUSED_CODE: i32 = 40084;
pub const VOICE_INVITE_REFUSED: &str = "this member cannot be invited to your voice channel";
pub const VOICE_INVITE_NOT_IN_VOICE: &str = "join a server voice channel before inviting someone";
pub const VOICE_INVITE_TTL_SECS: i64 = 120;
pub const VOICE_INVITE_CREATE: &str = "VOICE_INVITE_CREATE";
pub const STREAM_REQUEST_REFUSED_CODE: i32 = 40086;
pub const STREAM_REQUEST_REFUSED: &str = "this member cannot be asked to stream";
pub const STREAM_REQUEST_NOT_IN_VOICE: &str =
    "join the voice channel of this member before asking them to stream";
pub const STREAM_REQUEST_ALREADY_LIVE: &str = "this member is already streaming";
pub const VOICE_STREAM_REQUEST: &str = "VOICE_STREAM_REQUEST";
pub const KEYBIND_CONFLICT_CODE: i32 = 40085;
pub const KEYBIND_CONFLICT: &str = "two enabled keybinds use the same combination";
pub const USER_KEYBINDS_UPDATE: &str = "USER_KEYBINDS_UPDATE";
pub const KEYBINDS_MAX: usize = 50;
pub const KEYBIND_ID_MAX_CHARS: usize = 32;
pub const KEYBIND_COMBO_MAX_CHARS: usize = 48;
pub const KEYBIND_KEY_MAX_CHARS: usize = 24;
pub const MOUSE_KEYS: [&str; 3] = ["Mouse3", "Mouse4", "Mouse5"];

const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Meta"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreviewFormat {
    Jpeg,
    Webp,
}

impl PreviewFormat {
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.len() >= 3 && bytes[..3] == [0xFF, 0xD8, 0xFF] {
            return Some(Self::Jpeg);
        }
        if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(Self::Webp);
        }
        None
    }

    pub fn mime(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Webp => "image/webp",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamPreviewReceipt {
    pub channel_id: ChannelId,
    pub user_id: UserId,
    pub bytes: usize,
    pub captured_at: i64,
    pub next_after_secs: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInviteRequest {
    pub user_id: UserId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceInviteEvent {
    pub id: Snowflake,
    pub from: User,
    pub guild_id: GuildId,
    pub guild_name: String,
    pub channel_id: ChannelId,
    pub channel_name: String,
    pub created_at: i64,
    pub expires_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamRequestBody {
    pub user_id: UserId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamRequestEvent {
    pub id: Snowflake,
    pub from: User,
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    pub created_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum KeybindAction {
    ToggleMute,
    ToggleDeafen,
    PushToTalk,
    TogglePriority,
    Soundboard,
    ToggleCamera,
    SaveClip,
}

fn enabled_by_default() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Keybind {
    pub id: String,
    pub action: KeybindAction,
    pub combo: String,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    #[serde(default)]
    pub global: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeybindSet {
    pub keybinds: Vec<Keybind>,
    #[serde(default)]
    pub updated_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateKeybindsRequest {
    pub keybinds: Vec<Keybind>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeybindIssue {
    TooMany,
    BadId,
    DuplicateId,
    BadCombo,
    ModifierOnly,
    GlobalMouse,
    GlobalNeedsModifier,
    SoundMissing,
    SoundUnexpected,
    BadSound,
    Conflict(String, String),
}

impl KeybindIssue {
    pub fn reason(&self) -> String {
        match self {
            Self::TooMany => format!("at most {KEYBINDS_MAX} keybinds are allowed"),
            Self::BadId => format!(
                "a keybind id must contain 1 to {KEYBIND_ID_MAX_CHARS} letters, digits, - or _"
            ),
            Self::DuplicateId => "keybind ids must be unique".to_string(),
            Self::BadCombo => "this key combination is not valid".to_string(),
            Self::ModifierOnly => "a key combination needs a key besides its modifiers".to_string(),
            Self::GlobalMouse => "mouse buttons only work inside the window".to_string(),
            Self::GlobalNeedsModifier => {
                "a global keybind needs Ctrl, Alt or Win, except on F1 to F24 and the numeric keypad"
                    .to_string()
            }
            Self::SoundMissing => "a soundboard keybind needs a sound".to_string(),
            Self::SoundUnexpected => "only a soundboard keybind can carry a sound".to_string(),
            Self::BadSound => "the sound must be a built-in sound or a server sound id".to_string(),
            Self::Conflict(_, _) => KEYBIND_CONFLICT.to_string(),
        }
    }

    pub fn is_conflict(&self) -> bool {
        matches!(self, Self::Conflict(_, _))
    }
}

fn valid_id(id: &str) -> bool {
    let count = id.chars().count();
    (1..=KEYBIND_ID_MAX_CHARS).contains(&count)
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn valid_key(key: &str) -> bool {
    let mut chars = key.chars();
    match (chars.next(), chars.next()) {
        (Some(only), None) => !only.is_whitespace() && !only.is_control(),
        (Some(first), Some(_)) => {
            first.is_ascii_alphabetic()
                && key.chars().count() <= KEYBIND_KEY_MAX_CHARS
                && key.chars().all(|c| c.is_ascii_alphanumeric())
        }
        _ => false,
    }
}

pub fn is_mouse_key(key: &str) -> bool {
    MOUSE_KEYS.contains(&key)
}

fn bare_global_key(key: &str) -> bool {
    let function = key
        .strip_prefix('F')
        .and_then(|digits| digits.parse::<u8>().ok())
        .is_some_and(|number| (1..=24).contains(&number) && !key[1..].starts_with('0'));
    function || (key.starts_with("Numpad") && key.len() > "Numpad".len())
}

pub fn global_combo_allowed(canonical: &str) -> bool {
    let key = combo_key(canonical);
    let held = &canonical[..canonical.len() - key.len()];
    let commanded = held
        .split('+')
        .any(|part| matches!(part, "Ctrl" | "Alt" | "Meta"));
    commanded || bare_global_key(key)
}

pub fn canonical_combo(raw: &str) -> Result<String, KeybindIssue> {
    if raw.is_empty() || raw.chars().count() > KEYBIND_COMBO_MAX_CHARS {
        return Err(KeybindIssue::BadCombo);
    }
    let mut parts: Vec<&str> = raw.split('+').collect();
    let mut key = parts.pop().unwrap_or_default().to_string();
    if key.is_empty() {
        if parts.last() != Some(&"") {
            return Err(KeybindIssue::BadCombo);
        }
        parts.pop();
        key = "+".to_string();
    }
    let mut held = [false; 4];
    for part in parts {
        let index = MODIFIERS
            .iter()
            .position(|name| *name == part)
            .ok_or(KeybindIssue::BadCombo)?;
        if held[index] {
            return Err(KeybindIssue::BadCombo);
        }
        held[index] = true;
    }
    if MODIFIERS.contains(&key.as_str()) {
        return Err(KeybindIssue::ModifierOnly);
    }
    if !valid_key(&key) {
        return Err(KeybindIssue::BadCombo);
    }
    let key = if key.chars().count() == 1 {
        key.to_uppercase()
    } else {
        key
    };
    let mut out: Vec<String> = MODIFIERS
        .iter()
        .zip(held)
        .filter(|(_, on)| *on)
        .map(|(name, _)| (*name).to_string())
        .collect();
    out.push(key);
    Ok(out.join("+"))
}

fn combo_key(canonical: &str) -> &str {
    if canonical.ends_with("++") || canonical == "+" {
        "+"
    } else {
        canonical.rsplit('+').next().unwrap_or(canonical)
    }
}

fn valid_sound(sound: &str) -> bool {
    builtin_sound(sound).is_some() || Snowflake::parse_decimal(sound).is_some()
}

pub fn validated_keybinds(raw: Vec<Keybind>) -> Result<Vec<Keybind>, KeybindIssue> {
    if raw.len() > KEYBINDS_MAX {
        return Err(KeybindIssue::TooMany);
    }
    let mut ids = HashSet::new();
    let mut claimed: Vec<(String, String)> = Vec::new();
    let mut out = Vec::with_capacity(raw.len());
    for bind in raw {
        if !valid_id(&bind.id) {
            return Err(KeybindIssue::BadId);
        }
        if !ids.insert(bind.id.clone()) {
            return Err(KeybindIssue::DuplicateId);
        }
        let combo = canonical_combo(&bind.combo)?;
        if bind.global && is_mouse_key(combo_key(&combo)) {
            return Err(KeybindIssue::GlobalMouse);
        }
        if bind.global && !global_combo_allowed(&combo) {
            return Err(KeybindIssue::GlobalNeedsModifier);
        }
        let sound = match (bind.action, bind.sound) {
            (KeybindAction::Soundboard, None) => return Err(KeybindIssue::SoundMissing),
            (KeybindAction::Soundboard, Some(sound)) if !valid_sound(&sound) => {
                return Err(KeybindIssue::BadSound)
            }
            (KeybindAction::Soundboard, Some(sound)) => Some(sound),
            (_, Some(_)) => return Err(KeybindIssue::SoundUnexpected),
            (_, None) => None,
        };
        if bind.enabled {
            if let Some((other, _)) = claimed.iter().find(|(_, taken)| *taken == combo) {
                return Err(KeybindIssue::Conflict(other.clone(), bind.id));
            }
            claimed.push((bind.id.clone(), combo.clone()));
        }
        out.push(Keybind {
            id: bind.id,
            action: bind.action,
            combo,
            enabled: bind.enabled,
            global: bind.global,
            sound,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bind(id: &str, action: KeybindAction, combo: &str) -> Keybind {
        Keybind {
            id: id.to_string(),
            action,
            combo: combo.to_string(),
            enabled: true,
            global: false,
            sound: None,
        }
    }

    #[test]
    fn combos_are_put_in_canonical_order() {
        assert_eq!(
            canonical_combo("Shift+Ctrl+m").as_deref(),
            Ok("Ctrl+Shift+M")
        );
        assert_eq!(canonical_combo("Alt+F5").as_deref(), Ok("Alt+F5"));
        assert_eq!(canonical_combo("Ctrl++").as_deref(), Ok("Ctrl++"));
        assert_eq!(canonical_combo("Mouse4").as_deref(), Ok("Mouse4"));
        assert_eq!(canonical_combo("Ctrl+Ctrl+A"), Err(KeybindIssue::BadCombo));
        assert_eq!(
            canonical_combo("Ctrl+Shift"),
            Err(KeybindIssue::ModifierOnly)
        );
        assert_eq!(canonical_combo("Hyper+A"), Err(KeybindIssue::BadCombo));
        assert_eq!(
            canonical_combo("Ctrl+Arrow Up"),
            Err(KeybindIssue::BadCombo)
        );
        assert_eq!(canonical_combo(""), Err(KeybindIssue::BadCombo));
    }

    #[test]
    fn keybind_lists_refuse_conflicts_duplicates_and_bad_sounds() {
        let listed = validated_keybinds(vec![
            bind("a", KeybindAction::ToggleMute, "Shift+Ctrl+m"),
            Keybind {
                enabled: false,
                ..bind("b", KeybindAction::ToggleDeafen, "Ctrl+Shift+M")
            },
        ])
        .expect("disabled duplicates are allowed");
        assert_eq!(listed[0].combo, "Ctrl+Shift+M");
        assert_eq!(
            validated_keybinds(vec![
                bind("a", KeybindAction::ToggleMute, "Ctrl+M"),
                bind("b", KeybindAction::ToggleCamera, "Ctrl+m"),
            ]),
            Err(KeybindIssue::Conflict("a".into(), "b".into()))
        );
        assert_eq!(
            validated_keybinds(vec![
                bind("a", KeybindAction::ToggleMute, "Ctrl+M"),
                bind("a", KeybindAction::ToggleCamera, "Ctrl+K"),
            ]),
            Err(KeybindIssue::DuplicateId)
        );
        assert_eq!(
            validated_keybinds(vec![bind("s", KeybindAction::Soundboard, "Alt+1")]),
            Err(KeybindIssue::SoundMissing)
        );
        assert_eq!(
            validated_keybinds(vec![Keybind {
                sound: Some("nope".into()),
                ..bind("s", KeybindAction::Soundboard, "Alt+1")
            }]),
            Err(KeybindIssue::BadSound)
        );
        assert!(validated_keybinds(vec![Keybind {
            sound: Some("airhorn".into()),
            ..bind("s", KeybindAction::Soundboard, "Alt+1")
        }])
        .is_ok());
        assert_eq!(
            validated_keybinds(vec![Keybind {
                global: true,
                ..bind("m", KeybindAction::PushToTalk, "Mouse5")
            }]),
            Err(KeybindIssue::GlobalMouse)
        );
        assert_eq!(
            validated_keybinds(vec![bind("bad id", KeybindAction::ToggleMute, "F8")]),
            Err(KeybindIssue::BadId)
        );
        let many = (0..=KEYBINDS_MAX)
            .map(|index| bind(&format!("k{index}"), KeybindAction::ToggleMute, "F8"))
            .collect();
        assert_eq!(validated_keybinds(many), Err(KeybindIssue::TooMany));
    }

    #[test]
    fn global_keybinds_need_a_command_modifier_unless_on_function_or_keypad_keys() {
        let global = |combo: &str| {
            validated_keybinds(vec![Keybind {
                global: true,
                ..bind("g", KeybindAction::ToggleMute, combo)
            }])
        };
        for refused in [
            "E", "Shift+E", "Shift+1", "Space", "Pause", "F0", "F25", "F07",
        ] {
            assert!(
                matches!(
                    global(refused),
                    Err(KeybindIssue::GlobalNeedsModifier | KeybindIssue::BadCombo)
                ),
                "{refused} must not become a global keybind"
            );
        }
        assert_eq!(global("E"), Err(KeybindIssue::GlobalNeedsModifier));
        assert_eq!(global("Shift+E"), Err(KeybindIssue::GlobalNeedsModifier));
        for accepted in [
            "Ctrl+E",
            "Alt+Shift+E",
            "Meta+K",
            "F1",
            "F13",
            "F24",
            "Shift+F8",
            "Numpad5",
            "NumpadAdd",
        ] {
            assert!(
                global(accepted).is_ok(),
                "{accepted} is a valid global keybind"
            );
        }
        assert!(validated_keybinds(vec![bind("l", KeybindAction::ToggleMute, "E")]).is_ok());
        assert!(global_combo_allowed("Ctrl+E"));
        assert!(!global_combo_allowed("Shift+E"));
    }

    #[test]
    fn previews_are_recognised_by_their_magic_bytes() {
        assert_eq!(
            PreviewFormat::sniff(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(PreviewFormat::Jpeg)
        );
        assert_eq!(
            PreviewFormat::sniff(b"RIFF\x10\0\0\0WEBPVP8 "),
            Some(PreviewFormat::Webp)
        );
        assert_eq!(PreviewFormat::sniff(b"\x89PNG\r\n\x1a\n"), None);
        assert_eq!(PreviewFormat::Webp.mime(), "image/webp");
    }
}
