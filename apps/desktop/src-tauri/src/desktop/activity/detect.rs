use rcord_proto::presence::{
    validated_activity, ActivityKind, UserActivity, ACTIVITY_TEXT_MAX_CHARS,
};
use serde::{Deserialize, Serialize};

pub const REGISTERED_GAMES_MAX: usize = 50;
pub const TIMING_TOLERANCE_MS: i64 = 2_500;
const FILETIME_UNIX_OFFSET: i64 = 116_444_736_000_000_000;
const TICKS_PER_MS: i64 = 10_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegisteredGame {
    pub name: String,
    pub executable: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaFilter {
    #[default]
    Spotify,
    All,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WatcherConfig {
    pub games: bool,
    pub media: bool,
    pub registered: Vec<RegisteredGame>,
    pub filter: MediaFilter,
    pub game_session: bool,
    pub share: bool,
    pub invisible: bool,
}

impl WatcherConfig {
    pub fn scans_processes(&self) -> bool {
        (self.games || self.game_session) && !self.registered.is_empty()
    }

    pub fn reads_media(&self) -> bool {
        self.media
    }

    pub fn idle(&self) -> bool {
        !self.scans_processes() && !self.reads_media()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSeen {
    pub name: String,
    pub executable: String,
    pub started_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawMedia {
    pub source: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub video: bool,
    pub start_ticks: i64,
    pub end_ticks: i64,
    pub position_ticks: i64,
    pub updated_filetime: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaSeen {
    pub app: String,
    pub icon: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub playing: bool,
    pub video: bool,
    pub started_at: Option<i64>,
    pub ends_at: Option<i64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityReport {
    pub game: Option<GameSeen>,
    pub media: Option<MediaSeen>,
    pub session: Option<String>,
    pub activities: Vec<UserActivity>,
}

pub fn clean_executable(raw: &str) -> Option<String> {
    let name = raw
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .trim()
        .to_lowercase();
    let valid = name.len() <= 80
        && name.ends_with(".exe")
        && name.len() > 4
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '(' | ')' | '-'));
    valid.then_some(name)
}

fn clean_text(raw: &str) -> Option<String> {
    let kept: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .chars()
        .take(ACTIVITY_TEXT_MAX_CHARS)
        .collect();
    let trimmed = kept.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_string())
}

pub fn sanitize_games(games: Vec<RegisteredGame>) -> Vec<RegisteredGame> {
    let mut kept: Vec<RegisteredGame> = Vec::new();
    for game in games {
        let (Some(name), Some(executable)) =
            (clean_text(&game.name), clean_executable(&game.executable))
        else {
            continue;
        };
        if kept.len() < REGISTERED_GAMES_MAX
            && !kept.iter().any(|known| known.executable == executable)
        {
            kept.push(RegisteredGame { name, executable });
        }
    }
    kept
}

pub fn running_game<'a>(
    processes: &[String],
    registered: &'a [RegisteredGame],
) -> Option<&'a RegisteredGame> {
    registered.iter().find(|game| {
        processes
            .iter()
            .any(|process| process.trim().eq_ignore_ascii_case(&game.executable))
    })
}

#[derive(Default)]
pub struct GameTracker {
    current: Option<GameSeen>,
}

impl GameTracker {
    pub fn observe(&mut self, found: Option<&RegisteredGame>, now_ms: i64) -> Option<GameSeen> {
        self.current = match (found, self.current.take()) {
            (Some(game), Some(seen)) if seen.executable == game.executable => Some(GameSeen {
                name: game.name.clone(),
                ..seen
            }),
            (Some(game), _) => Some(GameSeen {
                name: game.name.clone(),
                executable: game.executable.clone(),
                started_at: now_ms,
            }),
            (None, _) => None,
        };
        self.current.clone()
    }
}

pub fn media_app(source: &str) -> (String, &'static str) {
    let lowered = source.to_lowercase();
    let known: [(&str, &str, &str); 12] = [
        ("spotify", "Spotify", "spotify"),
        ("applemusic", "Apple Music", "music"),
        ("zunemusic", "Lecteur multimédia", "music"),
        ("deezer", "Deezer", "music"),
        ("tidal", "TIDAL", "music"),
        ("youtube music", "YouTube Music", "music"),
        ("vlc", "VLC", "video"),
        ("chrome", "Google Chrome", "browser"),
        ("msedge", "Microsoft Edge", "browser"),
        ("firefox", "Firefox", "browser"),
        ("308046b0af4a39cb", "Firefox", "browser"),
        ("opera", "Opera", "browser"),
    ];
    for (needle, name, icon) in known {
        if lowered.contains(needle) {
            return (name.to_string(), icon);
        }
    }
    let base = source
        .rsplit(['\\', '/', '!'])
        .next()
        .unwrap_or(source)
        .trim_end_matches(".exe")
        .trim_end_matches(".EXE");
    let name = clean_text(base).unwrap_or_else(|| "Lecteur multimédia".to_string());
    (name, "music")
}

#[cfg(any(test, windows))]
pub fn admits(filter: MediaFilter, source: &str) -> bool {
    match filter {
        MediaFilter::All => true,
        MediaFilter::Spotify => source.to_lowercase().contains("spotify"),
    }
}

pub fn filetime_to_unix_ms(filetime: i64) -> i64 {
    filetime.saturating_sub(FILETIME_UNIX_OFFSET) / TICKS_PER_MS
}

pub fn media_from(raw: &RawMedia, now_ms: i64) -> Option<MediaSeen> {
    let title = clean_text(&raw.title)?;
    let (app, icon) = media_app(&raw.source);
    let duration_ms = raw.end_ticks.saturating_sub(raw.start_ticks) / TICKS_PER_MS;
    let position_ms = raw.position_ticks.saturating_sub(raw.start_ticks).max(0) / TICKS_PER_MS;
    let updated_ms = filetime_to_unix_ms(raw.updated_filetime);
    let timeline = raw.updated_filetime > FILETIME_UNIX_OFFSET && updated_ms <= now_ms;
    let started_at = (raw.playing && timeline).then(|| updated_ms - position_ms);
    let ends_at = started_at
        .filter(|_| duration_ms > 0)
        .map(|start| start + duration_ms);
    Some(MediaSeen {
        app,
        icon: if raw.video && icon == "music" {
            "video"
        } else {
            icon
        }
        .to_string(),
        title,
        artist: clean_text(&raw.artist),
        album: clean_text(&raw.album),
        playing: raw.playing,
        video: raw.video,
        started_at,
        ends_at,
    })
}

fn accepted(activity: UserActivity, now_ms: i64) -> Option<UserActivity> {
    validated_activity(&activity, now_ms).ok().or_else(|| {
        let untimed = UserActivity {
            started_at: None,
            ends_at: None,
            ..activity
        };
        validated_activity(&untimed, now_ms).ok()
    })
}

pub fn publishable(
    game: Option<&GameSeen>,
    media: Option<&MediaSeen>,
    config: &WatcherConfig,
    now_ms: i64,
) -> Vec<UserActivity> {
    if !config.share || config.invisible {
        return Vec::new();
    }
    let mut activities = Vec::new();
    if let Some(game) = game.filter(|_| config.games) {
        activities.push(UserActivity {
            started_at: Some(game.started_at),
            app_icon_hint: Some("game".into()),
            ..UserActivity::named(ActivityKind::Playing, game.name.clone())
        });
    }
    if let Some(media) = media.filter(|media| media.playing && config.media) {
        let kind = if media.video {
            ActivityKind::Watching
        } else {
            ActivityKind::Listening
        };
        activities.push(UserActivity {
            details: Some(media.title.clone()),
            state: media.artist.clone(),
            started_at: media.started_at,
            ends_at: media.ends_at.filter(|_| media.started_at.is_some()),
            app_icon_hint: Some(media.icon.clone()),
            ..UserActivity::named(kind, media.app.clone())
        });
    }
    activities
        .into_iter()
        .filter_map(|activity| accepted(activity, now_ms))
        .collect()
}

fn close(left: Option<i64>, right: Option<i64>) -> bool {
    match (left, right) {
        (Some(a), Some(b)) => (a - b).abs() <= TIMING_TOLERANCE_MS,
        (None, None) => true,
        _ => false,
    }
}

fn same_activity(left: &UserActivity, right: &UserActivity) -> bool {
    left.kind == right.kind
        && left.name == right.name
        && left.details == right.details
        && left.state == right.state
        && left.app_icon_hint == right.app_icon_hint
        && close(left.started_at, right.started_at)
        && close(left.ends_at, right.ends_at)
}

fn same_media(left: Option<&MediaSeen>, right: Option<&MediaSeen>) -> bool {
    match (left, right) {
        (Some(a), Some(b)) => {
            a.app == b.app
                && a.title == b.title
                && a.artist == b.artist
                && a.album == b.album
                && a.playing == b.playing
                && a.video == b.video
                && close(a.started_at, b.started_at)
                && close(a.ends_at, b.ends_at)
        }
        (None, None) => true,
        _ => false,
    }
}

pub fn same_report(left: &ActivityReport, right: &ActivityReport) -> bool {
    left.game == right.game
        && left.session == right.session
        && same_media(left.media.as_ref(), right.media.as_ref())
        && left.activities.len() == right.activities.len()
        && left
            .activities
            .iter()
            .zip(&right.activities)
            .all(|(a, b)| same_activity(a, b))
}
