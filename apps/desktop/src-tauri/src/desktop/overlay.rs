use super::lock;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::webview::NewWindowResponse;
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, Url, WebviewWindow,
    WebviewWindowBuilder,
};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE,
    WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

pub const OVERLAY_WINDOW: &str = "voice-overlay";
pub const OVERLAY_EVENT: &str = "rcord:overlay";
pub const OVERLAY_MAX_PARTICIPANTS: usize = 12;
pub const OVERLAY_NAME_MAX_CHARS: usize = 32;
pub const OVERLAY_ID_MAX_CHARS: usize = 20;
pub const OVERLAY_AVATAR_MAX_BYTES: usize = 2048;
pub const OVERLAY_WIDTH: f64 = 232.0;
pub const OVERLAY_ROW_HEIGHT: f64 = 32.0;
pub const OVERLAY_ROW_GAP: f64 = 4.0;
pub const OVERLAY_PADDING: f64 = 6.0;
pub const OVERLAY_MARGIN: i32 = 16;
const PREFS_FILE: &str = "voice-overlay.json";
const LOCAL_HOSTS: [&str; 2] = ["localhost", "127.0.0.1"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OverlayPrefs {
    pub enabled: bool,
    pub locked: bool,
    pub position: Option<(i32, i32)>,
}

impl Default for OverlayPrefs {
    fn default() -> Self {
        Self {
            enabled: false,
            locked: true,
            position: None,
        }
    }
}

impl OverlayPrefs {
    pub fn from_json(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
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
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct OverlaySnapshot {
    pub locked: bool,
    pub participants: Vec<OverlayParticipant>,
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

struct Inner {
    prefs: OverlayPrefs,
    participants: Vec<OverlayParticipant>,
    path: Option<PathBuf>,
    placed: bool,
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
            participants: Vec::new(),
            path,
            placed: false,
        }))
    }

    fn snapshot(&self) -> OverlaySnapshot {
        let inner = lock(&self.0);
        OverlaySnapshot {
            locked: inner.prefs.locked,
            participants: inner.participants.clone(),
        }
    }

    fn persist(&self) -> Result<OverlayPrefs, String> {
        let inner = lock(&self.0);
        if let Some(path) = inner.path.as_deref() {
            inner.prefs.save(path).map_err(|error| error.to_string())?;
        }
        Ok(inner.prefs)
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

fn close_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
        let _ = window.destroy();
    }
}

fn apply(app: &AppHandle, overlay: &Overlay) -> Result<(), String> {
    let (prefs, participants, placed) = {
        let inner = lock(&overlay.0);
        (inner.prefs, inner.participants.clone(), inner.placed)
    };
    if !prefs.enabled {
        lock(&overlay.0).placed = false;
        close_window(app);
        return Ok(());
    }
    let visible = shows(&prefs, &participants);
    if !visible {
        if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
            if let Ok(hwnd) = window.hwnd() {
                restyle(hwnd, prefs.locked, false);
            }
        }
        return Ok(());
    }
    let window = open_window(app)?;
    let _ = window.set_size(LogicalSize::new(
        OVERLAY_WIDTH,
        overlay_height(participants.len()),
    ));
    if !placed {
        let (screens, primary) = screens_of(&window);
        let (x, y) = placement(prefs.position, &screens, primary);
        let _ = window.set_position(PhysicalPosition::new(x, y));
        lock(&overlay.0).placed = true;
    }
    if let Ok(hwnd) = window.hwnd() {
        restyle(hwnd, prefs.locked, true);
    }
    let _ = app.emit_to(OVERLAY_WINDOW, OVERLAY_EVENT, overlay.snapshot());
    Ok(())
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
pub fn overlay_settings(overlay: State<'_, Overlay>) -> OverlayPrefs {
    lock(&overlay.0).prefs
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
) -> Result<OverlayPrefs, String> {
    lock(&overlay.0).prefs.enabled = enabled;
    let saved = overlay.persist();
    apply(&app, &overlay)?;
    saved
}

#[tauri::command]
pub async fn set_overlay_locked(
    app: AppHandle,
    overlay: State<'_, Overlay>,
    locked: bool,
) -> Result<OverlayPrefs, String> {
    lock(&overlay.0).prefs.locked = locked;
    let saved = overlay.persist();
    apply(&app, &overlay)?;
    saved
}

#[tauri::command]
pub async fn update_overlay_state(
    app: AppHandle,
    overlay: State<'_, Overlay>,
    participants: Vec<OverlayParticipant>,
) -> Result<(), String> {
    let cleaned = sanitize(participants);
    {
        let mut inner = lock(&overlay.0);
        if inner.participants == cleaned && (cleaned.is_empty() || inner.placed) {
            return Ok(());
        }
        inner.participants = cleaned;
    }
    apply(&app, &overlay)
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
        assert_eq!(OverlayPrefs::from_json("not json"), defaults);
        assert_eq!(OverlayPrefs::from_json("{}"), defaults);
        assert_eq!(
            OverlayPrefs::from_json(r#"{ "enabled": true }"#),
            OverlayPrefs {
                enabled: true,
                ..defaults
            }
        );
        let chosen = OverlayPrefs {
            enabled: true,
            locked: false,
            position: Some((-1900, 40)),
        };
        let text = serde_json::to_string(&chosen).expect("prefs json");
        assert_eq!(OverlayPrefs::from_json(&text), chosen);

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
    fn participants_are_bounded_deduplicated_and_cleaned() {
        let mut listed: Vec<OverlayParticipant> = (1..=20)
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
                ..person("7", "   ")
            },
        ]);
        assert_eq!(cleaned[0].name.chars().count(), OVERLAY_NAME_MAX_CHARS);
        assert!(!cleaned[0].speaking);
        assert_eq!(cleaned[0].avatar, None);
        assert_eq!(cleaned[1].name, "?");
        assert!(cleaned[1].speaking && cleaned[1].whispering);
        assert_eq!(
            cleaned[1].avatar.as_deref(),
            Some("https://pi.example/api/v1/avatars/7.png")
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
            ..off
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
