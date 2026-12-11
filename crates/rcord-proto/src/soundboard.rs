use crate::ids::{ChannelId, GuildId, Snowflake, UserId};
use serde::{Deserialize, Serialize};

pub type SoundId = Snowflake;

pub const SOUND_MAX_BYTES: usize = 512 * 1024;
pub const SOUND_MAX_DURATION_MS: u32 = 5_000;
pub const SOUND_NAME_MAX_CHARS: usize = 32;
pub const SOUND_EMOJI_MAX_CHARS: usize = 16;
pub const GUILD_SOUNDS_MAX: usize = 48;
pub const SOUND_VOLUME_DEFAULT: f64 = 1.0;
pub const VOICE_SOUNDBOARD: &str = "VOICE_SOUNDBOARD";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BuiltinSound {
    pub key: &'static str,
    pub name: &'static str,
    pub emoji: &'static str,
    pub duration_ms: u32,
}

pub const BUILTIN_SOUNDS: [BuiltinSound; 6] = [
    BuiltinSound {
        key: "airhorn",
        name: "Klaxon",
        emoji: "📯",
        duration_ms: 1_400,
    },
    BuiltinSound {
        key: "applause",
        name: "Applaudissements",
        emoji: "👏",
        duration_ms: 2_400,
    },
    BuiltinSound {
        key: "drumroll",
        name: "Roulement de tambour",
        emoji: "🥁",
        duration_ms: 2_200,
    },
    BuiltinSound {
        key: "chime",
        name: "Carillon",
        emoji: "🔔",
        duration_ms: 1_600,
    },
    BuiltinSound {
        key: "tada",
        name: "Tada",
        emoji: "🎉",
        duration_ms: 1_300,
    },
    BuiltinSound {
        key: "sad-trombone",
        name: "Trombone triste",
        emoji: "🎺",
        duration_ms: 2_500,
    },
];

pub fn builtin_sound(key: &str) -> Option<&'static BuiltinSound> {
    BUILTIN_SOUNDS.iter().find(|sound| sound.key == key)
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuildSound {
    pub id: SoundId,
    pub guild_id: GuildId,
    pub name: String,
    #[serde(default)]
    pub emoji: Option<String>,
    pub uploader_id: UserId,
    pub content_type: String,
    pub duration_ms: u32,
    pub volume: f64,
    pub created_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SoundboardPlayRequest {
    #[serde(default)]
    pub sound_id: Option<SoundId>,
    #[serde(default)]
    pub builtin: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoiceSoundboardEvent {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub user_id: UserId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sound_id: Option<SoundId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub builtin: Option<String>,
    pub name: String,
    #[serde(default)]
    pub emoji: Option<String>,
    pub duration_ms: u32,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub entrance: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn builtin_sounds_are_six_short_distinct_clips() {
        assert_eq!(BUILTIN_SOUNDS.len(), 6);
        for (index, sound) in BUILTIN_SOUNDS.iter().enumerate() {
            assert!(sound.duration_ms > 0 && sound.duration_ms <= SOUND_MAX_DURATION_MS);
            assert!(!sound.name.is_empty() && sound.name.chars().count() <= SOUND_NAME_MAX_CHARS);
            assert!(BUILTIN_SOUNDS[..index]
                .iter()
                .all(|earlier| earlier.key != sound.key));
            assert_eq!(builtin_sound(sound.key), Some(sound));
        }
        assert_eq!(builtin_sound("vuvuzela"), None);
    }

    #[test]
    fn soundboard_payloads_have_stable_json_shapes() {
        let play: SoundboardPlayRequest =
            serde_json::from_value(json!({ "sound_id": "12" })).expect("play by id");
        assert_eq!(play.sound_id, Some(Snowflake::from_u64(12)));
        assert_eq!(play.builtin, None);
        let builtin: SoundboardPlayRequest =
            serde_json::from_value(json!({ "builtin": "tada" })).expect("play builtin");
        assert_eq!(builtin.builtin.as_deref(), Some("tada"));

        let event = VoiceSoundboardEvent {
            guild_id: Some(Snowflake::from_u64(1)),
            channel_id: Snowflake::from_u64(2),
            dm_id: None,
            user_id: Snowflake::from_u64(3),
            sound_id: None,
            builtin: Some("tada".into()),
            name: "Tada".into(),
            emoji: Some("🎉".into()),
            duration_ms: 1_300,
            entrance: false,
            volume: None,
        };
        assert_eq!(
            serde_json::to_value(&event).expect("event json"),
            json!({
                "guild_id": "1",
                "channel_id": "2",
                "user_id": "3",
                "builtin": "tada",
                "name": "Tada",
                "emoji": "🎉",
                "duration_ms": 1300
            })
        );

        let sound = GuildSound {
            id: Snowflake::from_u64(9),
            guild_id: Snowflake::from_u64(1),
            name: "Bruit".into(),
            emoji: None,
            uploader_id: Snowflake::from_u64(3),
            content_type: "audio/ogg".into(),
            duration_ms: 900,
            volume: 0.5,
            created_at: 1_700_000_000,
        };
        let wire = serde_json::to_value(&sound).expect("sound json");
        assert_eq!(wire["id"], json!("9"));
        assert_eq!(wire["volume"], json!(0.5));
        assert_eq!(
            serde_json::from_value::<GuildSound>(wire).expect("sound round trip"),
            sound
        );
    }
}
