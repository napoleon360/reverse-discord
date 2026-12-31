mod detect;
mod session;
#[cfg(test)]
mod tests;

#[cfg(windows)]
pub use self::detect::{admits, clean_executable};
use self::detect::{
    media_from, publishable, running_game, same_report, sanitize_games, GameTracker,
};
pub use self::detect::{ActivityReport, MediaFilter, RawMedia, RegisteredGame, WatcherConfig};
use self::session::{GameSession, SessionSignal};
use super::lock;
use super::platform::{self, MediaSource};
use serde::Serialize;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningApp {
    pub name: String,
    pub executable: String,
    pub path: Option<String>,
}

pub const ACTIVITY_EVENT: &str = "rcord:activity";
pub const SESSION_EVENT: &str = "rcord:game-session";
pub const SCAN_EVERY: Duration = Duration::from_secs(5);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

#[derive(Default)]
struct Inner {
    report: ActivityReport,
    commands: Option<Sender<WatcherConfig>>,
}

#[derive(Default)]
pub struct ActivityWatcher(Mutex<Inner>);

struct Scanner {
    tracker: GameTracker,
    session: GameSession,
    media: Box<dyn MediaSource>,
}

impl Scanner {
    fn new() -> Self {
        Self {
            tracker: GameTracker::default(),
            session: GameSession::default(),
            media: platform::shell().media(),
        }
    }

    fn scan(&mut self, config: &WatcherConfig) -> (ActivityReport, Option<SessionSignal>) {
        let now = now_ms();
        let found = if config.scans_processes() {
            running_game(&platform::shell().process_names(), &config.registered).cloned()
        } else {
            None
        };
        let game = self.tracker.observe(found.as_ref(), now);
        let signal = self.session.observe(
            config.game_session,
            game.as_ref().map(|seen| seen.name.as_str()),
        );
        let media = if config.reads_media() {
            self.media
                .read(config.filter)
                .and_then(|raw| media_from(&raw, now))
        } else {
            None
        };
        let shown_game = game.filter(|_| config.games);
        let activities = publishable(shown_game.as_ref(), media.as_ref(), config, now);
        let report = ActivityReport {
            game: shown_game,
            media,
            session: self.session.current().map(str::to_string),
            activities,
        };
        (report, signal)
    }

    fn rest(&mut self) -> Option<SessionSignal> {
        self.tracker.observe(None, 0);
        self.session.observe(false, None)
    }
}

fn publish(app: &AppHandle, report: ActivityReport) {
    let watcher = app.state::<ActivityWatcher>();
    let changed = {
        let mut inner = lock(&watcher.0);
        let changed = !same_report(&inner.report, &report);
        if changed {
            inner.report = report.clone();
        }
        changed
    };
    if changed {
        let _ = app.emit(ACTIVITY_EVENT, report);
    }
}

fn announce(app: &AppHandle, signal: Option<SessionSignal>) {
    if let Some(signal) = signal {
        let _ = app.emit(SESSION_EVENT, signal);
    }
}

fn watch(app: AppHandle, commands: Receiver<WatcherConfig>, mut config: WatcherConfig) {
    let mut scanner = Scanner::new();
    loop {
        if config.idle() {
            announce(&app, scanner.rest());
            publish(&app, ActivityReport::default());
            match commands.recv() {
                Ok(next) => config = next,
                Err(_) => return,
            }
            continue;
        }
        let (report, signal) = scanner.scan(&config);
        announce(&app, signal);
        publish(&app, report);
        match commands.recv_timeout(SCAN_EVERY) {
            Ok(next) => config = next,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        while let Ok(next) = commands.try_recv() {
            config = next;
        }
    }
}

impl ActivityWatcher {
    fn configure(&self, app: &AppHandle, config: WatcherConfig) -> ActivityReport {
        let mut inner = lock(&self.0);
        let delivered = inner
            .commands
            .as_ref()
            .is_some_and(|commands| commands.send(config.clone()).is_ok());
        if !delivered && !config.idle() {
            let (commands, receiver) = mpsc::channel();
            let handle = app.clone();
            let spawned = std::thread::Builder::new()
                .name("rcord-activity".into())
                .spawn(move || watch(handle, receiver, config));
            inner.commands = spawned.ok().map(|_| commands);
        }
        inner.report.clone()
    }
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn set_activity_watcher_config(
    app: AppHandle,
    watcher: State<'_, ActivityWatcher>,
    enabled_games: bool,
    enabled_media: bool,
    registered_games: Vec<RegisteredGame>,
    media_filter: MediaFilter,
    game_session: bool,
    share_activity: bool,
    invisible: bool,
) -> ActivityReport {
    watcher.configure(
        &app,
        WatcherConfig {
            games: enabled_games,
            media: enabled_media,
            registered: sanitize_games(registered_games),
            filter: media_filter,
            game_session,
            share: share_activity,
            invisible,
        },
    )
}

#[tauri::command]
pub fn activity_report(watcher: State<'_, ActivityWatcher>) -> ActivityReport {
    lock(&watcher.0).report.clone()
}

#[tauri::command]
pub async fn list_running_apps() -> Vec<RunningApp> {
    tauri::async_runtime::spawn_blocking(|| platform::shell().running_apps())
        .await
        .unwrap_or_default()
}
