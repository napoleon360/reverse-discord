use crate::embed::is_youtube_video_id;
use crate::ids::{ChannelId, GuildId, UserId};
use serde::{Deserialize, Serialize};

pub const WATCH_STATE_UPDATE: &str = "WATCH_STATE_UPDATE";
pub const WATCH_QUEUE_MAX: usize = 50;
pub const WATCH_QUEUE_PER_USER: usize = 10;
pub const WATCH_DRIFT_TOLERANCE_MS: u64 = 1_500;
pub const WATCH_TITLE_MAX_CHARS: usize = 120;
pub const WATCH_POSITION_MAX_SECS: f64 = 172_800.0;
pub const WATCH_ENDED_SLACK_SECS: f64 = 5.0;
pub const WATCH_URL_MAX_CHARS: usize = 512;
pub const WATCH_NOT_CONTROLLER: &str =
    "only the host controls playback unless shared control is on";
pub const WATCH_NOT_HOST: &str = "only the host can change this setting";
pub const WATCH_NO_SESSION: &str = "no Watch Together session in this voice channel";
pub const WATCH_IN_VOICE: &str = "join a voice channel or a call before using Watch Together";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WatchVideo {
    pub entry_id: u64,
    pub video_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    pub added_by: UserId,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WatchState {
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub host_id: UserId,
    pub shared_control: bool,
    #[serde(default)]
    pub current: Option<WatchVideo>,
    #[serde(default)]
    pub queue: Vec<WatchVideo>,
    pub playing: bool,
    pub position_secs: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_secs: Option<f64>,
    pub updated_at_ms: u64,
    pub revision: u64,
}

impl WatchState {
    pub fn position_at(&self, now_ms: u64) -> f64 {
        let elapsed = if self.playing {
            now_ms.saturating_sub(self.updated_at_ms) as f64 / 1000.0
        } else {
            0.0
        };
        let position = self.position_secs + elapsed;
        match self.duration_secs {
            Some(duration) => position.min(duration),
            None => position,
        }
    }

    pub fn controls(&self, user_id: UserId) -> bool {
        self.shared_control || self.host_id == user_id
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WatchStateEvent {
    pub channel_id: ChannelId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_id: Option<ChannelId>,
    pub state: Option<WatchState>,
    pub server_time_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum WatchCommand {
    Start {
        #[serde(default)]
        url: Option<String>,
        #[serde(default)]
        shared_control: bool,
    },
    Enqueue {
        url: String,
    },
    Remove {
        entry_id: u64,
    },
    Play {
        entry_id: u64,
        position_secs: f64,
        #[serde(default)]
        duration_secs: Option<f64>,
    },
    Pause {
        entry_id: u64,
        position_secs: f64,
    },
    Seek {
        entry_id: u64,
        position_secs: f64,
    },
    Skip {
        entry_id: u64,
    },
    Ended {
        entry_id: u64,
    },
    Title {
        entry_id: u64,
        title: String,
    },
    SetShared {
        shared_control: bool,
    },
    Transfer {
        host_id: UserId,
    },
    Stop,
}

impl WatchCommand {
    pub fn positions(&self) -> impl Iterator<Item = f64> {
        let (position, duration) = match self {
            Self::Play {
                position_secs,
                duration_secs,
                ..
            } => (Some(*position_secs), *duration_secs),
            Self::Pause { position_secs, .. } | Self::Seek { position_secs, .. } => {
                (Some(*position_secs), None)
            }
            _ => (None, None),
        };
        position.into_iter().chain(duration)
    }

    pub fn has_valid_positions(&self) -> bool {
        self.positions().all(valid_position)
    }
}

pub fn valid_position(secs: f64) -> bool {
    secs.is_finite() && (0.0..=WATCH_POSITION_MAX_SECS).contains(&secs)
}

pub fn clean_title(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        return None;
    }
    Some(cleaned.chars().take(WATCH_TITLE_MAX_CHARS).collect())
}

fn strip_scheme(input: &str) -> Option<&str> {
    let lowered = input.get(..8).map(str::to_ascii_lowercase);
    match lowered.as_deref() {
        Some("https://") => input.get(8..),
        _ if input.contains("://") => None,
        _ => Some(input),
    }
}

fn query_value<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(name, _)| *name == key)
        .map(|(_, value)| value)
}

pub fn watch_video_id(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() || trimmed.chars().count() > WATCH_URL_MAX_CHARS {
        return None;
    }
    if is_youtube_video_id(trimmed) {
        return Some(trimmed.to_string());
    }
    let rest = strip_scheme(trimmed)?;
    let (authority, tail) = rest.split_once('/').unwrap_or((rest, ""));
    let host = authority.to_ascii_lowercase();
    let host = host.strip_prefix("www.").unwrap_or(&host);
    let (path, query) = tail.split_once('?').unwrap_or((tail, ""));
    let path = path.split('#').next().unwrap_or_default();
    let query = query.split('#').next().unwrap_or_default();
    let candidate = match host {
        "youtu.be" => path.split('/').next(),
        "youtube.com" | "m.youtube.com" | "music.youtube.com" => {
            let mut segments = path.split('/');
            match segments.next() {
                Some("watch") => query_value(query, "v"),
                Some("shorts" | "embed" | "live" | "v") => segments.next(),
                _ => None,
            }
        }
        "youtube-nocookie.com" => {
            let mut segments = path.split('/');
            match segments.next() {
                Some("embed") => segments.next(),
                _ => None,
            }
        }
        _ => None,
    }?;
    is_youtube_video_id(candidate).then(|| candidate.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(playing: bool, position: f64, updated: u64, duration: Option<f64>) -> WatchState {
        WatchState {
            channel_id: ChannelId::from_u64(1),
            guild_id: Some(GuildId::from_u64(2)),
            dm_id: None,
            host_id: UserId::from_u64(3),
            shared_control: false,
            current: None,
            queue: Vec::new(),
            playing,
            position_secs: position,
            duration_secs: duration,
            updated_at_ms: updated,
            revision: 1,
        }
    }

    #[test]
    fn youtube_links_of_every_known_shape_resolve_to_their_video_id() {
        let id = "dQw4w9WgXcQ";
        for input in [
            "dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://youtube.com/watch?feature=share&v=dQw4w9WgXcQ&t=42",
            "https://m.youtube.com/watch?v=dQw4w9WgXcQ#comments",
            "https://music.youtube.com/watch?v=dQw4w9WgXcQ&list=RD",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            "youtu.be/dQw4w9WgXcQ",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ?start=3",
            "https://www.youtube.com/live/dQw4w9WgXcQ",
            "https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ",
            "  HTTPS://WWW.YOUTUBE.COM/watch?v=dQw4w9WgXcQ  ",
        ] {
            assert_eq!(watch_video_id(input).as_deref(), Some(id), "{input}");
        }
    }

    #[test]
    fn foreign_hosts_plain_http_and_malformed_ids_are_refused() {
        for input in [
            "",
            "http://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://evil.example/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com.evil.example/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=short",
            "https://www.youtube.com/watch?list=dQw4w9WgXcQ",
            "https://www.youtube.com/channel/dQw4w9WgXcQ",
            "javascript:alert(1)",
            "dQw4w9WgXc!",
        ] {
            assert_eq!(watch_video_id(input), None, "{input}");
        }
        let long = format!("https://youtu.be/dQw4w9WgXcQ?{}", "a".repeat(600));
        assert_eq!(watch_video_id(&long), None);
    }

    #[test]
    fn the_real_position_advances_only_while_playing_and_stops_at_the_end() {
        let paused = state(false, 12.5, 1_000, None);
        assert_eq!(paused.position_at(61_000), 12.5);
        let playing = state(true, 12.5, 1_000, None);
        assert_eq!(playing.position_at(3_500), 15.0);
        assert_eq!(playing.position_at(500), 12.5);
        let bounded = state(true, 100.0, 0, Some(120.0));
        assert_eq!(bounded.position_at(60_000), 120.0);
    }

    #[test]
    fn commands_carry_their_action_tag_and_positions_are_bounded() {
        let command: WatchCommand = serde_json::from_value(serde_json::json!({
            "action": "play", "entry_id": 4, "position_secs": 30.25, "duration_secs": 212.0
        }))
        .expect("play command");
        assert!(command.has_valid_positions());
        assert_eq!(command.positions().collect::<Vec<_>>(), vec![30.25, 212.0]);
        let stop: WatchCommand =
            serde_json::from_value(serde_json::json!({ "action": "stop" })).expect("stop");
        assert_eq!(stop, WatchCommand::Stop);
        let start: WatchCommand =
            serde_json::from_value(serde_json::json!({ "action": "start" })).expect("start");
        assert_eq!(
            start,
            WatchCommand::Start {
                url: None,
                shared_control: false
            }
        );
        for bad in [-1.0, f64::NAN, f64::INFINITY, WATCH_POSITION_MAX_SECS + 1.0] {
            let seek = WatchCommand::Seek {
                entry_id: 1,
                position_secs: bad,
            };
            assert!(!seek.has_valid_positions(), "{bad}");
        }
        assert!(
            serde_json::from_value::<WatchCommand>(serde_json::json!({ "action": "rewind" }))
                .is_err()
        );
    }

    #[test]
    fn titles_are_trimmed_flattened_and_bounded() {
        assert_eq!(
            clean_title("  Big \n Buck\tBunny  ").as_deref(),
            Some("Big Buck Bunny")
        );
        assert_eq!(clean_title(" \u{7} \n "), None);
        assert_eq!(
            clean_title(&"x".repeat(500)).map(|title| title.chars().count()),
            Some(WATCH_TITLE_MAX_CHARS)
        );
    }

    #[test]
    fn control_belongs_to_the_host_unless_it_is_shared() {
        let mut session = state(false, 0.0, 0, None);
        assert!(session.controls(UserId::from_u64(3)));
        assert!(!session.controls(UserId::from_u64(9)));
        session.shared_control = true;
        assert!(session.controls(UserId::from_u64(9)));
    }
}
