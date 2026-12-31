use crate::desktop::lock;
use crate::desktop::overlay::{zone_hit, Zone};
use crate::desktop::platform::WindowOverlayBackend;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::WebviewWindow;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, GetWindowRect, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_SHOWWINDOW, SW_HIDE, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

const HOVER_TICK: Duration = Duration::from_millis(40);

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

pub struct Overlay;

fn window_of(handle: isize) -> HWND {
    HWND(handle as *mut core::ffi::c_void)
}

impl WindowOverlayBackend for Overlay {
    fn available(&self) -> Result<(), String> {
        Ok(())
    }

    fn handle(&self, window: &WebviewWindow) -> Option<isize> {
        window.hwnd().ok().map(|hwnd| hwnd.0 as isize)
    }

    fn restyle(&self, handle: isize, locked: bool, visible: bool) {
        restyle(window_of(handle), locked, visible);
    }

    fn hover(&self, handle: isize, scale: f64, zones: Arc<Mutex<Vec<Zone>>>) -> Arc<AtomicBool> {
        spawn_hover(window_of(handle), scale, zones)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_locked_overlay_lets_clicks_through_except_over_a_zone() {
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
}
