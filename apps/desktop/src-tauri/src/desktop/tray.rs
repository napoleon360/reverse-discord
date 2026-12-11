use super::{lock, window};
use serde::Deserialize;
use std::sync::Mutex;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Wry};

const TRAY_ID: &str = "rcord";
const OPEN: &str = "open";
const MUTE: &str = "mute";
const DEAFEN: &str = "deafen";
const QUIT: &str = "quit";

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct VoiceFlags {
    in_voice: bool,
    muted: bool,
    deafened: bool,
}

pub struct Tray {
    flags: Mutex<VoiceFlags>,
    mute: CheckMenuItem<Wry>,
    deafen: CheckMenuItem<Wry>,
}

impl Tray {
    fn show(&self, flags: VoiceFlags) {
        let _ = self.mute.set_enabled(flags.in_voice);
        let _ = self.mute.set_checked(flags.in_voice && flags.muted);
        let _ = self.deafen.set_enabled(flags.in_voice);
        let _ = self.deafen.set_checked(flags.in_voice && flags.deafened);
    }
}

pub fn in_voice(app: &AppHandle) -> bool {
    app.try_state::<Tray>()
        .is_some_and(|tray| lock(&tray.flags).in_voice)
}

fn restore_checks(app: &AppHandle) {
    if let Some(tray) = app.try_state::<Tray>() {
        let flags = *lock(&tray.flags);
        tray.show(flags);
    }
}

fn on_menu(app: &AppHandle, id: &str) {
    match id {
        OPEN => window::reveal(app),
        MUTE => {
            restore_checks(app);
            let _ = app.emit("rcord:tray", "toggle-mute");
        }
        DEAFEN => {
            restore_checks(app);
            let _ = app.emit("rcord:tray", "toggle-deafen");
        }
        QUIT => app.exit(0),
        _ => {}
    }
}

pub fn set_icon(app: &AppHandle, icon: tauri::image::Image<'static>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_icon(Some(icon));
    }
}

pub fn install(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, OPEN, "Ouvrir rcord", true, None::<&str>)?;
    let mute = CheckMenuItem::with_id(app, MUTE, "Couper le micro", false, false, None::<&str>)?;
    let deafen = CheckMenuItem::with_id(
        app,
        DEAFEN,
        "Mettre en sourdine",
        false,
        false,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, QUIT, "Quitter rcord", true, None::<&str>)?;
    let first = PredefinedMenuItem::separator(app)?;
    let second = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &first, &mute, &deafen, &second, &quit])?;
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip("rcord")
        .on_menu_event(|app, event| on_menu(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                window::reveal(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    app.manage(Tray {
        flags: Mutex::new(VoiceFlags::default()),
        mute,
        deafen,
    });
    Ok(())
}

#[tauri::command]
pub fn tray_state(app: AppHandle, state: VoiceFlags) {
    if let Some(tray) = app.try_state::<Tray>() {
        *lock(&tray.flags) = state;
        tray.show(state);
    }
    if let Some(icon) = app.tray_by_id(TRAY_ID) {
        let tooltip = if state.in_voice {
            "rcord, en appel"
        } else {
            "rcord"
        };
        let _ = icon.set_tooltip(Some(tooltip));
    }
    window::refresh(&app);
}
