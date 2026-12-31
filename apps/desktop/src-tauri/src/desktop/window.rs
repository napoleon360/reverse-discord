use super::platform;
use super::{tray, MAIN_WINDOW};
use tauri::{AppHandle, Manager, WebviewWindow};

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN_WINDOW)
}

pub fn reveal(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    platform::shell().economize(&window, false);
    let _ = window.unminimize();
    let _ = window.show();
    platform::shell().foreground(&window);
    platform::shell().focus_page(&window);
}

pub fn conceal(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    let _ = window.hide();
    platform::shell().economize(&window, !tray::in_voice(app));
}

pub fn refresh(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    if window.is_visible().is_ok_and(|visible| !visible) {
        platform::shell().economize(&window, !tray::in_voice(app));
    }
}
