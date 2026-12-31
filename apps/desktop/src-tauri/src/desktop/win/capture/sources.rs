use super::gdi::{height_of, screen_thumbnail, visible_bounds, width_of, window_thumbnail};
use super::programs::{plain_class, Programs};
use crate::desktop::capture::{CaptureSources, ScreenSource, WindowSource};
use crate::desktop::lock;
use std::ffi::c_void;
use std::sync::Mutex;
use windows::core::BOOL;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::HiDpi::{
    SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetWindow, GetWindowLongW, GetWindowPlacement,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WINDOWPLACEMENT, WS_EX_APPWINDOW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW,
};

pub const MONITORINFOF_PRIMARY: u32 = 1;
const TITLE_LIMIT: usize = 512;
const UNTITLED: &str = "untitled";
static OFFERED: Mutex<Vec<Offer>> = Mutex::new(Vec::new());
const SHELL_CLASSES: [&str; 10] = [
    "Progman",
    "WorkerW",
    "Shell_TrayWnd",
    "Shell_SecondaryTrayWnd",
    "Windows.UI.Core.CoreWindow",
    "ApplicationManager_ImmersiveShellWindow",
    "NotifyIconOverflowWindow",
    "XamlExplorerHostIslandWindow",
    "TopLevelWindowForOverflowXamlIsland",
    "ForegroundStaging",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer {
    pub window: usize,
    pub process: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WindowFacts {
    pub visible: bool,
    pub cloaked: bool,
    pub minimized: bool,
    pub tool_window: bool,
    pub app_window: bool,
    pub no_activate: bool,
    pub owned: bool,
    pub title: String,
    pub class_name: String,
    pub width: u32,
    pub height: u32,
    pub process_id: u32,
}

pub fn shareable(facts: &WindowFacts, own_process: u32) -> bool {
    let promoted = facts.app_window;
    facts.visible
        && !facts.cloaked
        && !facts.title.trim().is_empty()
        && facts.width > 0
        && facts.height > 0
        && facts.process_id != 0
        && facts.process_id != own_process
        && (!facts.tool_window || promoted)
        && (!facts.owned || promoted)
        && (!facts.no_activate || promoted)
        && !SHELL_CLASSES.contains(&facts.class_name.as_str())
}

#[derive(Clone, Debug)]
pub struct Monitor {
    pub device: String,
    pub area: RECT,
    pub primary: bool,
}

pub fn per_monitor_dpi() {
    unsafe {
        let _ = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

unsafe extern "system" fn collect_monitor(
    monitor: HMONITOR,
    _: HDC,
    _: *mut RECT,
    list: LPARAM,
) -> BOOL {
    let monitors = unsafe { &mut *(list.0 as *mut Vec<HMONITOR>) };
    monitors.push(monitor);
    BOOL(1)
}

unsafe extern "system" fn collect_window(hwnd: HWND, list: LPARAM) -> BOOL {
    let windows = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    windows.push(hwnd);
    BOOL(1)
}

fn wide_text(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

pub fn monitors() -> Vec<Monitor> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            None,
            None,
            Some(collect_monitor),
            LPARAM(&mut handles as *mut Vec<HMONITOR> as isize),
        );
    }
    let mut found: Vec<Monitor> = handles
        .into_iter()
        .filter_map(|handle| {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
            let read = unsafe {
                GetMonitorInfoW(
                    handle,
                    (&mut info as *mut MONITORINFOEXW).cast::<MONITORINFO>(),
                )
            };
            read.as_bool().then(|| Monitor {
                device: wide_text(&info.szDevice),
                area: info.monitorInfo.rcMonitor,
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
            })
        })
        .filter(|monitor| width_of(&monitor.area) > 0 && height_of(&monitor.area) > 0)
        .collect();
    found.sort_by_key(|monitor| (!monitor.primary, monitor.area.left, monitor.area.top));
    found
}

pub fn screen_name(index: usize, width: u32, height: u32) -> String {
    format!("Écran {} ({width}×{height})", index + 1)
}

pub fn top_level_windows() -> Vec<HWND> {
    let mut handles: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect_window),
            LPARAM(&mut handles as *mut Vec<HWND> as isize),
        );
    }
    handles
}

pub fn own_process() -> u32 {
    unsafe { GetCurrentProcessId() }
}

pub fn process_of(hwnd: HWND) -> u32 {
    let mut process = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut process));
    }
    process
}

fn window_title(hwnd: HWND) -> String {
    let length = unsafe { GetWindowTextLengthW(hwnd) };
    if length <= 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; (length as usize + 1).min(TITLE_LIMIT)];
    let copied = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

fn class_name(hwnd: HWND) -> String {
    let mut buffer = [0u16; 256];
    let copied = unsafe { GetClassNameW(hwnd, &mut buffer) };
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    let read = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut value as *mut u32).cast::<c_void>(),
            std::mem::size_of::<u32>() as u32,
        )
    };
    read.is_ok() && value != 0
}

fn restored_size(hwnd: HWND) -> (u32, u32) {
    let mut placement = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    if unsafe { GetWindowPlacement(hwnd, &mut placement) }.is_ok() {
        (
            width_of(&placement.rcNormalPosition),
            height_of(&placement.rcNormalPosition),
        )
    } else {
        (0, 0)
    }
}

pub fn window_extent(hwnd: HWND) -> (u32, u32) {
    if unsafe { IsIconic(hwnd).as_bool() } {
        restored_size(hwnd)
    } else {
        visible_bounds(hwnd)
            .map(|bounds| (width_of(&bounds), height_of(&bounds)))
            .unwrap_or((0, 0))
    }
}

pub fn facts_of(hwnd: HWND) -> WindowFacts {
    let extended = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) } as u32;
    let minimized = unsafe { IsIconic(hwnd).as_bool() };
    let (width, height) = window_extent(hwnd);
    let owned = unsafe { GetWindow(hwnd, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
    WindowFacts {
        visible: unsafe { IsWindowVisible(hwnd).as_bool() },
        cloaked: cloaked(hwnd),
        minimized,
        tool_window: extended & WS_EX_TOOLWINDOW.0 != 0,
        app_window: extended & WS_EX_APPWINDOW.0 != 0,
        no_activate: extended & WS_EX_NOACTIVATE.0 != 0,
        owned,
        title: window_title(hwnd),
        class_name: class_name(hwnd),
        width,
        height,
        process_id: process_of(hwnd),
    }
}

pub fn executable_name(process: u32) -> String {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process) else {
            return String::new();
        };
        let mut buffer = [0u16; 1024];
        let mut length = buffer.len() as u32;
        let read = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
        );
        let _ = CloseHandle(handle);
        if read.is_err() {
            return String::new();
        }
        let path = String::from_utf16_lossy(&buffer[..length as usize]);
        path.rsplit(['\\', '/'])
            .next()
            .unwrap_or_default()
            .to_string()
    }
}

pub fn window_id(hwnd: HWND) -> String {
    (hwnd.0 as usize).to_string()
}

pub fn shareable_windows() -> Vec<(HWND, WindowFacts)> {
    let own = own_process();
    let programs = Programs::now();
    top_level_windows()
        .into_iter()
        .map(|hwnd| (hwnd, facts_of(hwnd)))
        .filter(|(_, facts)| shareable(facts, own) && !programs.descends(facts.process_id, own))
        .collect()
}

pub fn list() -> Result<CaptureSources, String> {
    per_monitor_dpi();
    let screens = monitors()
        .into_iter()
        .enumerate()
        .map(|(index, monitor)| {
            let width = width_of(&monitor.area);
            let height = height_of(&monitor.area);
            ScreenSource {
                id: monitor.device.clone(),
                name: screen_name(index, width, height),
                width,
                height,
                primary: monitor.primary,
                thumbnail_data_url: screen_thumbnail(&monitor.area).ok(),
            }
        })
        .collect();
    let offered = shareable_windows();
    *lock(&OFFERED) = offered
        .iter()
        .map(|(hwnd, facts)| Offer {
            window: hwnd.0 as usize,
            process: facts.process_id,
        })
        .collect();
    let windows = offered
        .into_iter()
        .map(|(hwnd, facts)| WindowSource {
            id: window_id(hwnd),
            title: facts.title.trim().to_string(),
            app_name: executable_name(facts.process_id),
            width: facts.width,
            height: facts.height,
            minimized: facts.minimized,
            thumbnail_data_url: window_thumbnail(hwnd).ok(),
        })
        .collect();
    Ok(CaptureSources { screens, windows })
}

#[derive(Clone, Debug)]
pub enum Source {
    Screen { area: RECT },
    Window { hwnd: HWND, process: u32 },
}

unsafe impl Send for Source {}

impl Source {
    pub fn kind(&self) -> &'static str {
        match self {
            Source::Screen { .. } => "screen",
            Source::Window { .. } => "window",
        }
    }
}

fn classes_within(hwnd: HWND) -> Vec<String> {
    let mut handles = vec![hwnd];
    unsafe {
        let _ = EnumChildWindows(
            Some(hwnd),
            Some(collect_window),
            LPARAM(&mut handles as *mut Vec<HWND> as isize),
        );
    }
    handles.into_iter().map(class_name).collect()
}

pub fn isolated(source: &Source, programs: &Programs) -> bool {
    match source {
        Source::Screen { .. } => false,
        Source::Window { hwnd, process } => {
            programs.apart(*process, own_process())
                && classes_within(*hwnd)
                    .iter()
                    .all(|class_name| plain_class(class_name))
        }
    }
}

pub fn recognized(offers: &[Offer], window: usize, mut facts: WindowFacts) -> Option<WindowFacts> {
    if let Some(offer) = offers.iter().find(|offer| offer.window == window) {
        if offer.process != facts.process_id {
            return None;
        }
        if facts.title.trim().is_empty() {
            facts.title = UNTITLED.into();
        }
    }
    Some(facts)
}

pub fn refusal(id: &str, facts: &WindowFacts, related: bool, own_process: u32) -> Option<String> {
    if related {
        return Some("rcord cannot share its own window".into());
    }
    (!shareable(facts, own_process)).then(|| format!("window {id} cannot be shared"))
}

pub fn resolve(kind: &str, id: &str) -> Result<Source, String> {
    per_monitor_dpi();
    match kind {
        "screen" => monitors()
            .into_iter()
            .find(|monitor| monitor.device == id)
            .map(|monitor| Source::Screen { area: monitor.area })
            .ok_or_else(|| format!("unknown screen {id}")),
        "window" => {
            let raw: usize = id.parse().map_err(|_| format!("invalid window id {id}"))?;
            let hwnd = HWND(raw as *mut c_void);
            if raw == 0 || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
                return Err(format!("window {id} is gone"));
            }
            let own = own_process();
            let facts = recognized(&lock(&OFFERED), raw, facts_of(hwnd))
                .ok_or_else(|| format!("window {id} is gone"))?;
            let related = Programs::now().descends(facts.process_id, own);
            match refusal(id, &facts, related, own) {
                Some(reason) => Err(reason),
                None => Ok(Source::Window {
                    hwnd,
                    process: facts.process_id,
                }),
            }
        }
        other => Err(format!("unknown source kind {other}")),
    }
}
