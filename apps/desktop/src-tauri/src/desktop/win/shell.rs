use super::{activity, processes, startup};
use crate::desktop::activity::{MediaFilter, RawMedia, RunningApp};
use crate::desktop::platform::{MediaSource, ShellBackend};
use tauri::{Url, WebviewWindow};
use webview2_com::take_pwstr;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    GetAvailableCoreWebView2BrowserVersionString, ICoreWebView2_19,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
};
use windows::core::{w, HSTRING, PCWSTR, PWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, SetForegroundWindow, ASFW_ANY, SW_SHOWNORMAL,
};
use windows_core::Interface;

pub struct Shell;

struct Media {
    reader: activity::MediaReader,
    _apartment: activity::Apartment,
}

impl MediaSource for Media {
    fn read(&mut self, filter: MediaFilter) -> Option<RawMedia> {
        self.reader.read(filter).ok().flatten()
    }
}

impl ShellBackend for Shell {
    fn launched(&self) {
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
    }

    fn engine_version(&self) -> Option<String> {
        let mut version = PWSTR::null();
        unsafe { GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut version) }
            .ok()?;
        (!version.is_null()).then(|| take_pwstr(version))
    }

    fn economize(&self, window: &WebviewWindow, low: bool) {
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

    fn foreground(&self, window: &WebviewWindow) {
        if let Ok(handle) = window.hwnd() {
            unsafe {
                let _ = SetForegroundWindow(handle);
            }
        }
    }

    fn focus_page(&self, window: &WebviewWindow) {
        let _ = window.with_webview(|webview| unsafe {
            let _ = webview
                .controller()
                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        });
    }

    fn open(&self, url: &Url) {
        let target = HSTRING::from(url.as_str());
        unsafe {
            let _ = ShellExecuteW(
                None,
                w!("open"),
                &target,
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    fn any_process(&self, matches: &dyn Fn(&str) -> bool) -> bool {
        processes::any_process(matches)
    }

    fn process_names(&self) -> Vec<String> {
        activity::process_names()
    }

    fn running_apps(&self) -> Vec<RunningApp> {
        activity::running_apps()
    }

    fn media(&self) -> Box<dyn MediaSource> {
        let apartment = activity::Apartment::enter();
        Box::new(Media {
            reader: activity::MediaReader::new(),
            _apartment: apartment,
        })
    }

    fn repair_autostart(&self, name: &str) {
        startup::repair(name);
    }

    fn enable_autostart(&self, name: &str) -> Result<(), String> {
        startup::enable(name)
    }
}
