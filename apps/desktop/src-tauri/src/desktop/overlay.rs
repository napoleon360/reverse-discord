use super::{lock, shortcuts, MAIN_WINDOW};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, Url, WebviewWindow,
    WebviewWindowBuilder,
};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

pub const OVERLAY_WINDOW: &str = "voice-overlay";
pub const OVERLAY_EVENT: &str = "rcord:overlay";
pub const OVERLAY_NOTICE_EVENT: &str = "rcord:overlay-notice";
pub const OVERLAY_ACTION_EVENT: &str = "rcord:overlay-action";
pub const OVERLAY_MAX_PARTICIPANTS: usize = 25;
pub const OVERLAY_NAME_MAX_CHARS: usize = 32;
pub const OVERLAY_ID_MAX_CHARS: usize = 20;
pub const OVERLAY_AVATAR_MAX_BYTES: usize = 2048;
pub const OVERLAY_LABEL_MAX_CHARS: usize = 64;
pub const OVERLAY_NOTICE_TITLE_MAX_CHARS: usize = 64;
pub const OVERLAY_NOTICE_BODY_MAX_CHARS: usize = 160;
pub const OVERLAY_ZONES_MAX: usize = 16;
pub const OVERLAY_WIDTH: f64 = 232.0;
pub const OVERLAY_ROW_HEIGHT: f64 = 32.0;
pub const OVERLAY_ROW_GAP: f64 = 4.0;
pub const OVERLAY_PADDING: f64 = 6.0;
pub const OVERLAY_MARGIN: i32 = 16;
pub const OVERLAY_FIT_MIN_WIDTH: f64 = 120.0;
pub const OVERLAY_FIT_MAX_WIDTH: f64 = 360.0;
pub const OVERLAY_FIT_MIN_HEIGHT: f64 = 24.0;
pub const OVERLAY_FIT_MAX_HEIGHT: f64 = 720.0;
pub const DEFAULT_LOCK_SHORTCUT: &str = "Alt+Backquote";
const HOVER_TICK: Duration = Duration::from_millis(40);
const PREFS_FILE: &str = "voice-overlay.json";
const LOCAL_HOSTS: [&str; 2] = ["localhost", "127.0.0.1"];
const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Meta"];
const COMMANDING: [&str; 3] = ["Ctrl", "Alt", "Meta"];
const RESERVED_KEYS: [&str; 5] = ["Escape", "Tab", "Enter", "Space", "Backspace"];
const ACTIONS: [&str; 2] = ["toggle-mute", "toggle-deafen"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvatarSize {
    #[default]
    Large,
    Small,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameMode {
    #[default]
    Always,
    Speaking,
    Never,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UserMode {
    #[default]
    Always,
    Speaking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayWidgets {
    pub voice: bool,
    pub quick_actions: bool,
    pub notifications: bool,
    pub activity: bool,
    pub video: bool,
    pub streams: bool,
}

impl Default for OverlayWidgets {
    fn default() -> Self {
        Self {
            voice: true,
            quick_actions: true,
            notifications: true,
            activity: true,
            video: false,
            streams: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceWidget {
    pub avatar_size: AvatarSize,
    pub names: NameMode,
    pub users: UserMode,
    pub max_users: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayNotifications {
    pub messages: bool,
    pub welcome: bool,
    pub go_live: bool,
    pub game_activity: bool,
    pub playing: bool,
}

impl Default for OverlayNotifications {
    fn default() -> Self {
        Self {
            messages: true,
            welcome: true,
            go_live: true,
            game_activity: false,
            playing: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayPrefs {
    pub enabled: bool,
    pub locked: bool,
    pub position: Option<(i32, i32)>,
    pub lock_shortcut: Option<String>,
    pub clickable_when_locked: bool,
    pub widgets: OverlayWidgets,
    pub voice: VoiceWidget,
    pub notifications: OverlayNotifications,
}

impl Default for OverlayPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            locked: true,
            position: None,
            lock_shortcut: Some(DEFAULT_LOCK_SHORTCUT.to_owned()),
            clickable_when_locked: true,
            widgets: OverlayWidgets::default(),
            voice: VoiceWidget::default(),
            notifications: OverlayNotifications::default(),
        }
    }
}

impl OverlayPrefs {
    pub fn normalized(mut self) -> Self {
        self.voice.max_users = self.voice.max_users.min(OVERLAY_MAX_PARTICIPANTS as u8);
        if self
            .lock_shortcut
            .as_deref()
            .is_some_and(|spec| lock_shortcut_issue(spec).is_some())
        {
            self.lock_shortcut = None;
        }
        self
    }

    pub fn from_json(text: &str) -> Self {
        serde_json::from_str::<Self>(text)
            .unwrap_or_default()
            .normalized()
    }

    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .map(|text| Self::from_json(&text))
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        std::fs::write(path, text)
    }

    pub fn apply(&mut self, patch: OverlayPrefsPatch) -> Result<(), String> {
        if let Some(spec) = patch.lock_shortcut {
            let spec = spec.trim();
            if spec.is_empty() {
                self.lock_shortcut = None;
            } else if let Some(issue) = lock_shortcut_issue(spec) {
                return Err(issue.to_owned());
            } else {
                self.lock_shortcut = Some(spec.to_owned());
            }
        }
        if let Some(clickable) = patch.clickable_when_locked {
            self.clickable_when_locked = clickable;
        }
        if let Some(widgets) = patch.widgets {
            self.widgets = widgets;
        }
        if let Some(voice) = patch.voice {
            self.voice = voice;
        }
        if let Some(notifications) = patch.notifications {
            self.notifications = notifications;
        }
        *self = std::mem::take(self).normalized();
        Ok(())
    }

    pub fn reset_layout(&mut self) {
        let defaults = Self::default();
        self.position = None;
        self.widgets = defaults.widgets;
        self.voice = defaults.voice;
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct OverlayPrefsPatch {
    pub lock_shortcut: Option<String>,
    pub clickable_when_locked: Option<bool>,
    pub widgets: Option<OverlayWidgets>,
    pub voice: Option<VoiceWidget>,
    pub notifications: Option<OverlayNotifications>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OverlayView {
    #[serde(flatten)]
    pub prefs: OverlayPrefs,
    pub shortcut_problem: Option<String>,
}

pub fn lock_shortcut_issue(spec: &str) -> Option<&'static str> {
    let parts: Vec<&str> = spec.split('+').collect();
    let (key, held) = parts.split_last()?;
    if key.is_empty() || held.iter().any(|part| part.is_empty()) {
        return Some("invalid");
    }
    let mut seen: Vec<&str> = Vec::new();
    for part in held {
        if !MODIFIERS.contains(part) || seen.contains(part) {
            return Some("invalid");
        }
        seen.push(part);
    }
    if MODIFIERS.contains(key) {
        return Some("modifier-only");
    }
    if key.chars().count() > 24 || !key.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Some("invalid");
    }
    let commanded = seen.iter().any(|part| COMMANDING.contains(part));
    if RESERVED_KEYS.contains(key) && !commanded {
        return Some("reserved");
    }
    if !commanded && !bare_key(key) {
        return Some("needs-modifier");
    }
    None
}

fn bare_key(key: &str) -> bool {
    let function = key
        .strip_prefix('F')
        .and_then(|digits| digits.parse::<u8>().ok())
        .is_some_and(|number| (1..=24).contains(&number));
    function || key.starts_with("Numpad") || ["Pause", "ScrollLock", "Insert"].contains(&key)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayParticipant {
    pub id: String,
    pub name: String,
    pub avatar: Option<String>,
    pub speaking: bool,
    pub muted: bool,
    pub deafened: bool,
    pub whispering: bool,
    pub streaming: bool,
    pub video: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayState {
    pub participants: Vec<OverlayParticipant>,
    pub channel: Option<String>,
    pub self_muted: bool,
    pub self_deafened: bool,
    pub activity: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OverlaySnapshot {
    pub locked: bool,
    pub clickable: bool,
    pub shortcut: Option<String>,
    pub widgets: OverlayWidgets,
    pub voice: VoiceWidget,
    pub channel: Option<String>,
    pub self_muted: bool,
    pub self_deafened: bool,
    pub activity: Option<String>,
    pub participants: Vec<OverlayParticipant>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoticeKind {
    Message,
    Welcome,
    GoLive,
    GameActivity,
    Playing,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverlayNotice {
    pub kind: NoticeKind,
    pub title: String,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub avatar: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
pub struct Zone {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Screen {
    fn contains(&self, (x, y): (i32, i32)) -> bool {
        let right = i64::from(self.x) + i64::from(self.width);
        let bottom = i64::from(self.y) + i64::from(self.height);
        x >= self.x && y >= self.y && i64::from(x) < right && i64::from(y) < bottom
    }
}

pub fn avatar_allowed(url: &str) -> bool {
    if url.len() > OVERLAY_AVATAR_MAX_BYTES {
        return false;
    }
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    match parsed.scheme() {
        "https" => parsed.host_str().is_some(),
        "http" => parsed
            .host_str()
            .is_some_and(|host| LOCAL_HOSTS.contains(&host)),
        _ => false,
    }
}

fn clipped(text: &str, limit: usize) -> String {
    text.trim()
        .chars()
        .filter(|character| !character.is_control())
        .take(limit)
        .collect()
}

fn label(text: Option<String>, limit: usize) -> Option<String> {
    text.map(|text| clipped(&text, limit))
        .filter(|text| !text.is_empty())
}

pub fn sanitize(participants: Vec<OverlayParticipant>) -> Vec<OverlayParticipant> {
    let mut kept: Vec<OverlayParticipant> = Vec::new();
    for participant in participants {
        let id = clipped(&participant.id, OVERLAY_ID_MAX_CHARS);
        if id.is_empty()
            || !id.chars().all(|character| character.is_ascii_digit())
            || kept.iter().any(|known| known.id == id)
        {
            continue;
        }
        let name = clipped(&participant.name, OVERLAY_NAME_MAX_CHARS);
        kept.push(OverlayParticipant {
            name: if name.is_empty() { "?".into() } else { name },
            avatar: participant.avatar.filter(|avatar| avatar_allowed(avatar)),
            speaking: participant.speaking && !participant.muted,
            id,
            ..participant
        });
        if kept.len() == OVERLAY_MAX_PARTICIPANTS {
            break;
        }
    }
    kept
}

pub fn sanitize_state(state: OverlayState) -> OverlayState {
    OverlayState {
        participants: sanitize(state.participants),
        channel: label(state.channel, OVERLAY_LABEL_MAX_CHARS),
        activity: label(state.activity, OVERLAY_LABEL_MAX_CHARS),
        ..state
    }
}

pub fn notice_allowed(prefs: &OverlayPrefs, kind: NoticeKind) -> bool {
    let wanted = match kind {
        NoticeKind::Message => prefs.notifications.messages,
        NoticeKind::Welcome => prefs.notifications.welcome,
        NoticeKind::GoLive => prefs.notifications.go_live,
        NoticeKind::GameActivity => prefs.notifications.game_activity,
        NoticeKind::Playing => prefs.notifications.playing,
    };
    prefs.enabled && prefs.widgets.notifications && wanted
}

pub fn sanitize_notice(notice: OverlayNotice) -> Option<OverlayNotice> {
    let title = clipped(&notice.title, OVERLAY_NOTICE_TITLE_MAX_CHARS);
    if title.is_empty() {
        return None;
    }
    Some(OverlayNotice {
        title,
        body: clipped(&notice.body, OVERLAY_NOTICE_BODY_MAX_CHARS),
        avatar: notice.avatar.filter(|avatar| avatar_allowed(avatar)),
        kind: notice.kind,
    })
}

pub fn sanitize_zones(zones: Vec<Zone>) -> Vec<Zone> {
    zones
        .into_iter()
        .filter(|zone| {
            [zone.x, zone.y, zone.width, zone.height]
                .iter()
                .all(|value| value.is_finite() && *value >= 0.0)
                && zone.width > 0.0
                && zone.height > 0.0
                && zone.x + zone.width <= OVERLAY_FIT_MAX_WIDTH
                && zone.y + zone.height <= OVERLAY_FIT_MAX_HEIGHT
        })
        .take(OVERLAY_ZONES_MAX)
        .collect()
}

pub fn zone_hit(point: (i32, i32), origin: (i32, i32), scale: f64, zones: &[Zone]) -> bool {
    let x = f64::from(point.0 - origin.0) / scale;
    let y = f64::from(point.1 - origin.1) / scale;
    zones.iter().any(|zone| {
        x >= zone.x && x < zone.x + zone.width && y >= zone.y && y < zone.y + zone.height
    })
}

pub fn fit_size(width: f64, height: f64) -> (f64, f64) {
    let width = if width.is_finite() {
        width
    } else {
        OVERLAY_WIDTH
    };
    let height = if height.is_finite() {
        height
    } else {
        overlay_height(1)
    };
    (
        width
            .clamp(OVERLAY_FIT_MIN_WIDTH, OVERLAY_FIT_MAX_WIDTH)
            .ceil(),
        height
            .clamp(OVERLAY_FIT_MIN_HEIGHT, OVERLAY_FIT_MAX_HEIGHT)
            .ceil(),
    )
}

pub fn shows(prefs: &OverlayPrefs, participants: &[OverlayParticipant]) -> bool {
    prefs.enabled && !participants.is_empty()
}

pub fn overlay_height(count: usize) -> f64 {
    let rows = count.clamp(1, OVERLAY_MAX_PARTICIPANTS) as f64;
    OVERLAY_PADDING * 2.0 + rows * OVERLAY_ROW_HEIGHT + (rows - 1.0) * OVERLAY_ROW_GAP
}

pub fn placement(
    saved: Option<(i32, i32)>,
    screens: &[Screen],
    primary: Option<Screen>,
) -> (i32, i32) {
    if let Some(position) =
        saved.filter(|position| screens.iter().any(|screen| screen.contains(*position)))
    {
        return position;
    }
    let origin = primary.or_else(|| screens.first().copied());
    origin.map_or((OVERLAY_MARGIN, OVERLAY_MARGIN), |screen| {
        (
            screen.x.saturating_add(OVERLAY_MARGIN),
            screen.y.saturating_add(OVERLAY_MARGIN),
        )
    })
}

pub fn overlay_ex_style(current: u32, locked: bool) -> u32 {
    let passive = WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0;
    let base = (current & !WS_EX_APPWINDOW.0) | WS_EX_TOOLWINDOW.0;
    if locked {
        base | passive
    } else {
        base & !passive
    }
}

pub fn passthrough_style(current: u32, passthrough: bool) -> u32 {
    if passthrough {
        current | WS_EX_TRANSPARENT.0
    } else {
        current & !WS_EX_TRANSPARENT.0
    }
}

struct Inner {
    prefs: OverlayPrefs,
    state: OverlayState,
    path: Option<PathBuf>,
    placed: bool,
    fitted: Option<(f64, f64)>,
    zones: Arc<Mutex<Vec<Zone>>>,
    hover: Option<Arc<AtomicBool>>,
    shortcut_problem: Option<String>,
}

pub struct Overlay(Mutex<Inner>);

impl Overlay {
    pub fn load(app: &AppHandle) -> Self {
        let path = app
            .path()
            .app_config_dir()
            .ok()
            .map(|dir| dir.join(PREFS_FILE));
        let prefs = path.as_deref().map(OverlayPrefs::load).unwrap_or_default();
        Self(Mutex::new(Inner {
            prefs,
            state: OverlayState::default(),
            path,
            placed: false,
            fitted: None,
            zones: Arc::new(Mutex::new(Vec::new())),
            hover: None,
            shortcut_problem: None,
        }))
    }

    fn snapshot(&self) -> OverlaySnapshot {
        let inner = lock(&self.0);
        OverlaySnapshot {
            locked: inner.prefs.locked,
            clickable: inner.prefs.clickable_when_locked,
            shortcut: inner.prefs.lock_shortcut.clone(),
            widgets: inner.prefs.widgets,
            voice: inner.prefs.voice,
            channel: inner.state.channel.clone(),
            self_muted: inner.state.self_muted,
            self_deafened: inner.state.self_deafened,
            activity: inner.state.activity.clone(),
            participants: inner.state.participants.clone(),
        }
    }

    fn view(&self) -> OverlayView {
        let inner = lock(&self.0);
        OverlayView {
            prefs: inner.prefs.clone(),
            shortcut_problem: inner.shortcut_problem.clone(),
        }
    }

    fn persist(&self) -> Result<OverlayView, String> {
        {
            let inner = lock(&self.0);
            if let Some(path) = inner.path.as_deref() {
                inner.prefs.save(path).map_err(|error| error.to_string())?;
            }
        }
        Ok(self.view())
    }
}

fn screens_of(window: &WebviewWindow) -> (Vec<Screen>, Option<Screen>) {
    let describe = |monitor: &tauri::Monitor| Screen {
        x: monitor.position().x,
        y: monitor.position().y,
        width: monitor.size().width,
        height: monitor.size().height,
    };
    let screens = window
        .available_monitors()
        .map(|monitors| monitors.iter().map(describe).collect())
        .unwrap_or_default();
    let primary = window
        .primary_monitor()
        .ok()
        .flatten()
        .map(|monitor| describe(&monitor));
    (screens, primary)
}

fn open_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
        return Ok(window);
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == OVERLAY_WINDOW)
        .cloned()
        .ok_or("the voice overlay window is missing from tauri.conf.json")?;
    WebviewWindowBuilder::from_config(app, &config)
        .and_then(|builder| {
            builder
                .on_navigation(super::links::navigation)
                .on_new_window(|_, _| NewWindowResponse::Deny)
                .build()
        })
        .map_err(|error| error.to_string())
}

fn restyle(hwnd: HWND, locked: bool, visible: bool) {
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let wanted = overlay_ex_style(current, locked);
        if wanted != current {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as isize);
        }
        if visible {
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW,
            );
        } else {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

fn pass_through(hwnd: HWND, passthrough: bool) {
    unsafe {
        let current = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        let wanted = passthrough_style(current, passthrough);
        if wanted != current {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, wanted as isize);
        }
    }
}

fn cursor_over(hwnd: HWND, scale: f64, zones: &[Zone]) -> bool {
    let mut point = POINT::default();
    let mut rect = RECT::default();
    let read =
        unsafe { GetCursorPos(&mut point).is_ok() && GetWindowRect(hwnd, &mut rect).is_ok() };
    read && zone_hit((point.x, point.y), (rect.left, rect.top), scale, zones)
}

fn spawn_hover(hwnd: HWND, scale: f64, zones: Arc<Mutex<Vec<Zone>>>) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let raw = hwnd.0 as isize;
    std::thread::spawn(move || {
        let hwnd = HWND(raw as *mut core::ffi::c_void);
        while !flag.load(Ordering::Acquire) {
            let over = cursor_over(hwnd, scale, &lock(&zones));
            if !flag.load(Ordering::Acquire) {
                pass_through(hwnd, !over);
            }
            std::thread::sleep(HOVER_TICK);
        }
    });
    stop
}

fn stop_hover(inner: &mut Inner) {
    if let Some(flag) = inner.hover.take() {
        flag.store(true, Ordering::Release);
    }
}

fn sync_hover(overlay: &Overlay, window: &WebviewWindow, hwnd: HWND) {
    let mut inner = lock(&overlay.0);
    let wanted =
        inner.prefs.locked && inner.prefs.clickable_when_locked && !lock(&inner.zones).is_empty();
    if wanted && inner.hover.is_none() {
        let scale = window.scale_factor().unwrap_or(1.0).max(0.5);
        inner.hover = Some(spawn_hover(hwnd, scale, Arc::clone(&inner.zones)));
    } else if !wanted {
        stop_hover(&mut inner);
    }
}

fn close_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
        let _ = window.destroy();
    }
}

fn apply(app: &AppHandle, overlay: &Overlay) -> Result<(), String> {
    let (prefs, count, visible, placed, fitted) = {
        let inner = lock(&overlay.0);
        (
            inner.prefs.clone(),
            inner.state.participants.len(),
            shows(&inner.prefs, &inner.state.participants),
            inner.placed,
            inner.fitted,
        )
    };
    if !prefs.enabled {
        {
            let mut inner = lock(&overlay.0);
            inner.placed = false;
            inner.fitted = None;
            stop_hover(&mut inner);
        }
        close_window(app);
        return Ok(());
    }
    if !visible {
        stop_hover(&mut lock(&overlay.0));
        if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
            if let Ok(hwnd) = window.hwnd() {
                restyle(hwnd, prefs.locked, false);
            }
        }
        return Ok(());
    }
    let window = open_window(app)?;
    let (width, height) = fitted.unwrap_or((OVERLAY_WIDTH, overlay_height(count)));
    let _ = window.set_size(LogicalSize::new(width, height));
    if !placed {
        let (screens, primary) = screens_of(&window);
        let (x, y) = placement(prefs.position, &screens, primary);
        let _ = window.set_position(PhysicalPosition::new(x, y));
        lock(&overlay.0).placed = true;
    }
    if let Ok(hwnd) = window.hwnd() {
        restyle(hwnd, prefs.locked, true);
        sync_hover(overlay, &window, hwnd);
    }
    let _ = app.emit_to(OVERLAY_WINDOW, OVERLAY_EVENT, overlay.snapshot());
    Ok(())
}

fn refresh_shortcut(app: &AppHandle, overlay: &Overlay, on_main_thread: bool) {
    let spec = {
        let inner = lock(&overlay.0);
        inner
            .prefs
            .enabled
            .then(|| inner.prefs.lock_shortcut.clone())
            .flatten()
    };
    let problem = if on_main_thread {
        shortcuts::overlay_lock_now(app, spec.as_deref())
    } else {
        shortcuts::plan_overlay_lock(app, spec)
    };
    lock(&overlay.0).shortcut_problem = problem;
}

pub fn start(app: &AppHandle) {
    if let Some(overlay) = app.try_state::<Overlay>() {
        refresh_shortcut(app, &overlay, true);
    }
}

pub fn toggle_lock(app: &AppHandle) {
    let Some(overlay) = app.try_state::<Overlay>() else {
        return;
    };
    {
        let mut inner = lock(&overlay.0);
        if !inner.prefs.enabled {
            return;
        }
        inner.prefs.locked = !inner.prefs.locked;
    }
    let _ = overlay.persist();
    let _ = apply(app, &overlay);
}

pub fn moved(app: &AppHandle, position: PhysicalPosition<i32>) {
    if let Some(overlay) = app.try_state::<Overlay>() {
        let mut inner = lock(&overlay.0);
        if inner.placed {
            inner.prefs.position = Some((position.x, position.y));
        }
    }
}

#[tauri::command]
pub fn overlay_settings(overlay: State<'_, Overlay>) -> OverlayView {
    overlay.view()
}

#[tauri::command]
pub fn overlay_snapshot(overlay: State<'_, Overlay>) -> OverlaySnapshot {
    overlay.snapshot()
}

#[tauri::command]
pub async fn set_overlay_enabled(
    app: AppHandle,
    overlay: State<'_, Overlay>,
    enabled: bool,
) -> Result<OverlayView, String> {
    lock(&overlay.0).prefs.enabled = enabled;
    refresh_shortcut(&app, &overlay, false);
    let saved = overlay.persist();
    apply(&app, &overlay)?;
    saved
}

#[tauri::command]
pub async fn set_overlay_locked(
    app: AppHandle,
    overlay: State<'_, Overlay>,
    locked: bool,
) -> Result<OverlayView, String> {
    lock(&overlay.0).prefs.locked = locked;
    let saved = overlay.persist();
    apply(&app, &overlay)?;
    saved
}

#[tauri::command]
pub async fn set_overlay_prefs(
    app: AppHandle,
    overlay: State<'_, Overlay>,
    patch: OverlayPrefsPatch,
) -> Result<OverlayView, String> {
    let shortcut = patch.lock_shortcut.is_some();
    lock(&overlay.0).prefs.apply(patch)?;
    if shortcut {
        refresh_shortcut(&app, &overlay, false);
    }
    let saved = overlay.persist();
    apply(&app, &overlay)?;
    saved
}

#[tauri::command]
pub async fn reset_overlay_layout(
    app: AppHandle,
    overlay: State<'_, Overlay>,
) -> Result<OverlayView, String> {
    {
        let mut inner = lock(&overlay.0);
        inner.prefs.reset_layout();
        inner.placed = false;
        inner.fitted = None;
    }
    let saved = overlay.persist();
    apply(&app, &overlay)?;
    saved
}

#[tauri::command]
pub async fn update_overlay_state(
    app: AppHandle,
    overlay: State<'_, Overlay>,
    state: OverlayState,
) -> Result<(), String> {
    let cleaned = sanitize_state(state);
    {
        let mut inner = lock(&overlay.0);
        if inner.state == cleaned && (cleaned.participants.is_empty() || inner.placed) {
            return Ok(());
        }
        inner.state = cleaned;
    }
    apply(&app, &overlay)
}

#[tauri::command]
pub fn overlay_notify(app: AppHandle, overlay: State<'_, Overlay>, notice: OverlayNotice) -> bool {
    let shown = {
        let inner = lock(&overlay.0);
        notice_allowed(&inner.prefs, notice.kind) && !inner.state.participants.is_empty()
    };
    match sanitize_notice(notice).filter(|_| shown) {
        Some(clean) => app
            .emit_to(OVERLAY_WINDOW, OVERLAY_NOTICE_EVENT, clean)
            .is_ok(),
        None => false,
    }
}

#[tauri::command]
pub fn overlay_fit(app: AppHandle, overlay: State<'_, Overlay>, width: f64, height: f64) {
    let size = fit_size(width, height);
    {
        let mut inner = lock(&overlay.0);
        if inner.fitted == Some(size) {
            return;
        }
        inner.fitted = Some(size);
    }
    if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
        let _ = window.set_size(LogicalSize::new(size.0, size.1));
    }
}

#[tauri::command]
pub fn overlay_hit_zones(app: AppHandle, overlay: State<'_, Overlay>, zones: Vec<Zone>) {
    let cleaned = sanitize_zones(zones);
    {
        let inner = lock(&overlay.0);
        *lock(&inner.zones) = cleaned;
    }
    if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
        if let Ok(hwnd) = window.hwnd() {
            sync_hover(&overlay, &window, hwnd);
        }
    }
}

#[tauri::command]
pub fn overlay_action(app: AppHandle, action: String) -> Result<(), String> {
    if !ACTIONS.contains(&action.as_str()) {
        return Err(format!("unknown overlay action {action}"));
    }
    app.emit_to(MAIN_WINDOW, OVERLAY_ACTION_EVENT, action)
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = include_str!("../../tauri.conf.json");

    fn person(id: &str, name: &str) -> OverlayParticipant {
        OverlayParticipant {
            id: id.into(),
            name: name.into(),
            ..OverlayParticipant::default()
        }
    }

    #[test]
    fn preferences_default_to_off_and_locked_and_survive_a_round_trip() {
        let defaults = OverlayPrefs::default();
        assert!(!defaults.enabled);
        assert!(defaults.locked);
        assert_eq!(defaults.position, None);
        assert_eq!(
            defaults.lock_shortcut.as_deref(),
            Some(DEFAULT_LOCK_SHORTCUT)
        );
        assert!(defaults.clickable_when_locked);
        assert!(
            defaults.widgets.voice && defaults.widgets.quick_actions && defaults.widgets.streams
        );
        assert!(!defaults.widgets.video);
        assert_eq!(defaults.voice.avatar_size, AvatarSize::Large);
        assert_eq!(defaults.voice.names, NameMode::Always);
        assert_eq!(defaults.voice.users, UserMode::Always);
        assert_eq!(defaults.voice.max_users, 0);
        assert!(defaults.notifications.messages && !defaults.notifications.game_activity);
        assert_eq!(OverlayPrefs::from_json("not json"), defaults);
        assert_eq!(OverlayPrefs::from_json("{}"), defaults);
        assert_eq!(
            OverlayPrefs::from_json(
                r#"{ "enabled": true, "locked": false, "position": [-1900, 40] }"#
            ),
            OverlayPrefs {
                enabled: true,
                locked: false,
                position: Some((-1900, 40)),
                ..defaults.clone()
            },
            "a J24 file keeps its three fields and gains the new defaults"
        );
        let chosen = OverlayPrefs {
            enabled: true,
            locked: false,
            position: Some((-1900, 40)),
            lock_shortcut: None,
            clickable_when_locked: false,
            widgets: OverlayWidgets {
                video: true,
                activity: false,
                ..OverlayWidgets::default()
            },
            voice: VoiceWidget {
                avatar_size: AvatarSize::Small,
                names: NameMode::Speaking,
                users: UserMode::Speaking,
                max_users: 6,
            },
            notifications: OverlayNotifications {
                welcome: false,
                ..OverlayNotifications::default()
            },
        };
        let text = serde_json::to_string(&chosen).expect("prefs json");
        assert!(text.contains("\"avatar_size\":\"small\"") && text.contains("\"go_live\":true"));
        assert_eq!(OverlayPrefs::from_json(&text), chosen);
        assert_eq!(
            OverlayPrefs::from_json(
                r#"{ "voice": { "max_users": 200 }, "lock_shortcut": "Shift" }"#
            ),
            OverlayPrefs {
                voice: VoiceWidget {
                    max_users: 25,
                    ..VoiceWidget::default()
                },
                lock_shortcut: None,
                ..defaults.clone()
            }
        );

        let file = std::env::temp_dir().join(format!(
            "rcord-overlay-{}-{}.json",
            std::process::id(),
            line!()
        ));
        assert_eq!(OverlayPrefs::load(&file), defaults);
        chosen.save(&file).expect("prefs saved");
        assert_eq!(OverlayPrefs::load(&file), chosen);
        std::fs::write(&file, "{ broken").expect("corrupted prefs");
        assert_eq!(OverlayPrefs::load(&file), defaults);
        std::fs::remove_file(&file).expect("prefs removed");
    }

    #[test]
    fn the_lock_shortcut_refuses_a_lone_modifier_and_bare_typing_keys() {
        for (spec, issue) in [
            ("Shift", Some("modifier-only")),
            ("Ctrl+Shift", Some("modifier-only")),
            ("Shift+Backquote", Some("needs-modifier")),
            ("A", Some("needs-modifier")),
            ("Escape", Some("reserved")),
            ("", Some("invalid")),
            ("Ctrl+Ctrl+A", Some("invalid")),
            ("Hyper+A", Some("invalid")),
            ("Ctrl+", Some("invalid")),
            ("Alt+Backquote", None),
            ("Ctrl+Shift+O", None),
            ("F9", None),
            ("Shift+F10", None),
            ("Numpad5", None),
            ("Ctrl+Escape", None),
        ] {
            assert_eq!(lock_shortcut_issue(spec), issue, "{spec}");
        }
        assert_eq!(lock_shortcut_issue(DEFAULT_LOCK_SHORTCUT), None);
    }

    #[test]
    fn a_patch_changes_only_what_it_names_and_refuses_a_bad_shortcut() {
        let mut prefs = OverlayPrefs::default();
        prefs
            .apply(OverlayPrefsPatch {
                clickable_when_locked: Some(false),
                voice: Some(VoiceWidget {
                    max_users: 90,
                    names: NameMode::Never,
                    ..VoiceWidget::default()
                }),
                ..OverlayPrefsPatch::default()
            })
            .expect("patch");
        assert!(!prefs.clickable_when_locked);
        assert_eq!(prefs.voice.max_users, 25);
        assert_eq!(prefs.voice.names, NameMode::Never);
        assert_eq!(prefs.lock_shortcut.as_deref(), Some(DEFAULT_LOCK_SHORTCUT));
        assert_eq!(
            prefs.apply(OverlayPrefsPatch {
                lock_shortcut: Some("Shift".into()),
                ..OverlayPrefsPatch::default()
            }),
            Err("modifier-only".into())
        );
        assert_eq!(prefs.lock_shortcut.as_deref(), Some(DEFAULT_LOCK_SHORTCUT));
        prefs
            .apply(OverlayPrefsPatch {
                lock_shortcut: Some("  ".into()),
                ..OverlayPrefsPatch::default()
            })
            .expect("cleared");
        assert_eq!(prefs.lock_shortcut, None);
        prefs.position = Some((5, 5));
        prefs.widgets.voice = false;
        prefs.notifications.messages = false;
        prefs.reset_layout();
        assert_eq!(prefs.position, None);
        assert!(prefs.widgets.voice);
        assert!(
            !prefs.notifications.messages,
            "resetting the layout keeps the notification choices"
        );
        let patch: OverlayPrefsPatch =
            serde_json::from_str(r#"{ "widgets": { "video": true } }"#).expect("patch json");
        assert_eq!(
            patch.widgets,
            Some(OverlayWidgets {
                video: true,
                ..OverlayWidgets::default()
            })
        );
    }

    #[test]
    fn participants_are_bounded_deduplicated_and_cleaned() {
        let mut listed: Vec<OverlayParticipant> = (1..=40)
            .map(|index| person(&index.to_string(), &format!("membre {index}")))
            .collect();
        listed.insert(0, person("1", "doublon"));
        listed.insert(0, person("x9", "pas un identifiant"));
        listed.insert(0, person("", "vide"));
        let kept = sanitize(listed);
        assert_eq!(kept.len(), OVERLAY_MAX_PARTICIPANTS);
        assert_eq!(kept[0].id, "1");
        assert_eq!(kept[0].name, "doublon");
        assert_eq!(kept[1].id, "2");

        let long = "n".repeat(80);
        let cleaned = sanitize(vec![
            OverlayParticipant {
                speaking: true,
                muted: true,
                avatar: Some("javascript:alert(1)".into()),
                ..person("5", &format!("  {long}\u{7}  "))
            },
            OverlayParticipant {
                speaking: true,
                avatar: Some("https://pi.example/api/v1/avatars/7.png".into()),
                whispering: true,
                streaming: true,
                video: true,
                ..person("7", "   ")
            },
        ]);
        assert_eq!(cleaned[0].name.chars().count(), OVERLAY_NAME_MAX_CHARS);
        assert!(!cleaned[0].speaking);
        assert_eq!(cleaned[0].avatar, None);
        assert_eq!(cleaned[1].name, "?");
        assert!(
            cleaned[1].speaking
                && cleaned[1].whispering
                && cleaned[1].streaming
                && cleaned[1].video
        );
        assert_eq!(
            cleaned[1].avatar.as_deref(),
            Some("https://pi.example/api/v1/avatars/7.png")
        );
        let state = sanitize_state(OverlayState {
            participants: vec![person("3", "carol")],
            channel: Some(format!("  Salon\u{1b} {}", "x".repeat(90))),
            activity: Some("   ".into()),
            self_muted: true,
            self_deafened: false,
        });
        assert_eq!(
            state.channel.as_deref().map(|text| text.chars().count()),
            Some(OVERLAY_LABEL_MAX_CHARS)
        );
        assert!(state
            .channel
            .as_deref()
            .is_some_and(|text| text.starts_with("Salon ")));
        assert_eq!(state.activity, None);
        assert!(state.self_muted);
    }

    #[test]
    fn notices_follow_each_switch_and_are_bounded() {
        let mut prefs = OverlayPrefs {
            enabled: true,
            ..OverlayPrefs::default()
        };
        assert!(notice_allowed(&prefs, NoticeKind::Message));
        assert!(notice_allowed(&prefs, NoticeKind::Welcome));
        assert!(notice_allowed(&prefs, NoticeKind::GoLive));
        assert!(!notice_allowed(&prefs, NoticeKind::GameActivity));
        assert!(notice_allowed(&prefs, NoticeKind::Playing));
        prefs.notifications.go_live = false;
        assert!(!notice_allowed(&prefs, NoticeKind::GoLive));
        prefs.widgets.notifications = false;
        assert!(!notice_allowed(&prefs, NoticeKind::Message));
        prefs.widgets.notifications = true;
        prefs.enabled = false;
        assert!(!notice_allowed(&prefs, NoticeKind::Message));
        let clean = sanitize_notice(OverlayNotice {
            kind: NoticeKind::Message,
            title: format!("alice{}", "a".repeat(100)),
            body: format!("salut\u{0}{}", "b".repeat(400)),
            avatar: Some("file:///C:/secret.png".into()),
        })
        .expect("notice");
        assert_eq!(clean.title.chars().count(), OVERLAY_NOTICE_TITLE_MAX_CHARS);
        assert_eq!(clean.body.chars().count(), OVERLAY_NOTICE_BODY_MAX_CHARS);
        assert!(!clean.body.contains('\u{0}'));
        assert_eq!(clean.avatar, None);
        assert_eq!(
            sanitize_notice(OverlayNotice {
                kind: NoticeKind::Welcome,
                title: " \u{7} ".into(),
                body: String::new(),
                avatar: None,
            }),
            None
        );
        let parsed: OverlayNotice =
            serde_json::from_str(r#"{ "kind": "go_live", "title": "Bob est en direct" }"#)
                .expect("notice json");
        assert_eq!(parsed.kind, NoticeKind::GoLive);
    }

    #[test]
    fn clickable_zones_are_bounded_and_hit_in_physical_pixels() {
        let zones = sanitize_zones(vec![
            Zone {
                x: 10.0,
                y: 8.0,
                width: 28.0,
                height: 28.0,
            },
            Zone {
                x: f64::NAN,
                y: 0.0,
                width: 10.0,
                height: 10.0,
            },
            Zone {
                x: 0.0,
                y: 0.0,
                width: 0.0,
                height: 10.0,
            },
            Zone {
                x: 350.0,
                y: 0.0,
                width: 40.0,
                height: 10.0,
            },
            Zone {
                x: -1.0,
                y: 0.0,
                width: 4.0,
                height: 4.0,
            },
        ]);
        assert_eq!(zones.len(), 1);
        assert!(zone_hit((100 + 15, 200 + 10), (100, 200), 1.0, &zones));
        assert!(!zone_hit((100 + 5, 200 + 10), (100, 200), 1.0, &zones));
        assert!(zone_hit((100 + 30, 200 + 20), (100, 200), 1.5, &zones));
        assert!(!zone_hit((100 + 60, 200 + 20), (100, 200), 1.5, &zones));
        let many = sanitize_zones(vec![
            Zone {
                x: 1.0,
                y: 1.0,
                width: 1.0,
                height: 1.0
            };
            40
        ]);
        assert_eq!(many.len(), OVERLAY_ZONES_MAX);
        let locked = overlay_ex_style(0x0000_0008, true);
        assert_eq!(passthrough_style(locked, false) & WS_EX_TRANSPARENT.0, 0);
        assert_eq!(
            passthrough_style(locked, false) & WS_EX_NOACTIVATE.0,
            WS_EX_NOACTIVATE.0
        );
        assert_eq!(
            passthrough_style(passthrough_style(locked, false), true),
            locked
        );
    }

    #[test]
    fn the_window_fits_its_content_inside_bounds() {
        assert_eq!(fit_size(232.0, 116.0), (232.0, 116.0));
        assert_eq!(fit_size(231.2, 115.1), (232.0, 116.0));
        assert_eq!(
            fit_size(10.0, 5.0),
            (OVERLAY_FIT_MIN_WIDTH, OVERLAY_FIT_MIN_HEIGHT)
        );
        assert_eq!(
            fit_size(4000.0, 9000.0),
            (OVERLAY_FIT_MAX_WIDTH, OVERLAY_FIT_MAX_HEIGHT)
        );
        assert_eq!(
            fit_size(f64::NAN, f64::INFINITY),
            (OVERLAY_WIDTH, overlay_height(1))
        );
    }

    #[test]
    fn avatars_load_over_tls_or_from_this_machine_only() {
        assert!(avatar_allowed(
            "https://pi.tailnet.ts.net/api/v1/avatars/1.gif"
        ));
        assert!(avatar_allowed("http://127.0.0.1:8080/api/v1/avatars/1.png"));
        assert!(avatar_allowed("http://localhost:8080/api/v1/avatars/1.png"));
        assert!(!avatar_allowed("http://192.168.1.20/api/v1/avatars/1.png"));
        assert!(!avatar_allowed("file:///C:/Windows/win.ini"));
        assert!(!avatar_allowed("data:image/png;base64,AAAA"));
        assert!(!avatar_allowed("avatars/1.png"));
        assert!(!avatar_allowed(&format!(
            "https://pi.example/{}",
            "a".repeat(OVERLAY_AVATAR_MAX_BYTES)
        )));
    }

    #[test]
    fn the_overlay_shows_only_when_enabled_during_a_call() {
        let off = OverlayPrefs::default();
        let on = OverlayPrefs {
            enabled: true,
            ..off.clone()
        };
        let call = [person("1", "alice")];
        assert!(!shows(&off, &call));
        assert!(!shows(&on, &[]));
        assert!(shows(&on, &call));
        assert_eq!(overlay_height(0), overlay_height(1));
        assert_eq!(overlay_height(1), 44.0);
        assert_eq!(overlay_height(3), 116.0);
        assert_eq!(overlay_height(40), overlay_height(OVERLAY_MAX_PARTICIPANTS));
    }

    #[test]
    fn a_saved_position_is_kept_only_on_a_connected_screen() {
        let primary = Screen {
            x: 0,
            y: 0,
            width: 1920,
            height: 1080,
        };
        let left = Screen {
            x: -1280,
            y: 0,
            width: 1280,
            height: 1024,
        };
        let screens = [primary, left];
        assert_eq!(placement(None, &screens, Some(primary)), (16, 16));
        assert_eq!(
            placement(Some((-1200, 300)), &screens, Some(primary)),
            (-1200, 300)
        );
        assert_eq!(
            placement(Some((5000, 10)), &screens, Some(primary)),
            (16, 16)
        );
        assert_eq!(
            placement(Some((1920, 10)), &screens, Some(primary)),
            (16, 16)
        );
        assert_eq!(placement(Some((10, 10)), &[left], None), (-1264, 16));
        assert_eq!(placement(Some((10, 10)), &[], None), (16, 16));
    }

    #[test]
    fn locking_makes_the_window_click_through_and_never_activated() {
        let created = WS_EX_APPWINDOW.0 | 0x0000_0100 | 0x0000_0008;
        let locked = overlay_ex_style(created, true);
        assert_eq!(locked & WS_EX_TRANSPARENT.0, WS_EX_TRANSPARENT.0);
        assert_eq!(locked & WS_EX_NOACTIVATE.0, WS_EX_NOACTIVATE.0);
        assert_eq!(locked & WS_EX_LAYERED.0, WS_EX_LAYERED.0);
        assert_eq!(locked & WS_EX_TOOLWINDOW.0, WS_EX_TOOLWINDOW.0);
        assert_eq!(locked & WS_EX_APPWINDOW.0, 0);
        assert_eq!(locked & 0x0000_0108, 0x0000_0108);
        let unlocked = overlay_ex_style(locked, false);
        assert_eq!(
            unlocked & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_LAYERED.0),
            0
        );
        assert_eq!(unlocked & WS_EX_TOOLWINDOW.0, WS_EX_TOOLWINDOW.0);
        assert_eq!(overlay_ex_style(locked, true), locked);
    }

    #[test]
    fn the_overlay_window_is_declared_borderless_transparent_and_on_top() {
        let config: serde_json::Value = serde_json::from_str(CONFIG).expect("tauri.conf.json");
        let windows = config["app"]["windows"].as_array().expect("windows");
        let overlay = windows
            .iter()
            .find(|window| window["label"] == OVERLAY_WINDOW)
            .expect("voice overlay window");
        assert_eq!(overlay["create"], false);
        assert_eq!(overlay["url"], "overlay.html");
        for (key, wanted) in [
            ("decorations", false),
            ("transparent", true),
            ("alwaysOnTop", true),
            ("skipTaskbar", true),
            ("resizable", false),
            ("focus", false),
            ("shadow", false),
            ("visible", false),
            ("maximizable", false),
            ("minimizable", false),
        ] {
            assert_eq!(overlay[key], wanted, "{key}");
        }
        assert_eq!(overlay["width"], OVERLAY_WIDTH);
        let capability: serde_json::Value =
            serde_json::from_str(include_str!("../../capabilities/overlay.json"))
                .expect("overlay capability");
        assert_eq!(capability["windows"], serde_json::json!([OVERLAY_WINDOW]));
        let main: serde_json::Value =
            serde_json::from_str(include_str!("../../capabilities/default.json"))
                .expect("main capability");
        assert!(!main["windows"]
            .as_array()
            .expect("main windows")
            .iter()
            .any(|window| window == OVERLAY_WINDOW));
    }
}
