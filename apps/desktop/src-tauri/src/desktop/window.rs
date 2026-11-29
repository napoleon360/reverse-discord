use super::{tray, MAIN_WINDOW};
use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::take_pwstr;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    GetAvailableCoreWebView2BrowserVersionString, ICoreWebView2_19,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::UI::WindowsAndMessaging::SetForegroundWindow;
use windows_core::Interface;

pub fn engine_version() -> Option<String> {
    let mut version = PWSTR::null();
    unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) }.ok()?;
    (!version.is_null()).then(|| take_pwstr(version))
}

fn main_window(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window(MAIN_WINDOW)
}

fn economize(window: &WebviewWindow, low: bool) {
    let _ = window.with_webview(move |webview| {
        let level = if low {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
        } else {
            COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
        };
        unsafe {
            let controller = webview.controller();
            let _ = controller.SetIsVisible(!low);
            if let Ok(core) = controller.CoreWebView2() {
                if let Ok(core) = core.cast::<ICoreWebView2_19>() {
                    let _ = core.SetMemoryUsageTargetLevel(level);
                }
            }
        }
    });
}

pub fn reveal(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    economize(&window, false);
    let _ = window.unminimize();
    let _ = window.show();
    if let Ok(handle) = window.hwnd() {
        unsafe {
            let _ = SetForegroundWindow(handle);
        }
    }
    let _ = window.with_webview(|webview| unsafe {
        let _ = webview
            .controller()
            .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
    });
}

pub fn conceal(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    let _ = window.hide();
    economize(&window, !tray::in_voice(app));
}

pub fn refresh(app: &AppHandle) {
    let Some(window) = main_window(app) else {
        return;
    };
    if window.is_visible().is_ok_and(|visible| !visible) {
        economize(&window, !tray::in_voice(app));
    }
}
