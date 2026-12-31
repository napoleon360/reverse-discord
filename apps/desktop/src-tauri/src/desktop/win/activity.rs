use crate::desktop::activity::{admits, clean_executable, MediaFilter, RawMedia, RunningApp};
use std::collections::{BTreeMap, HashMap};
use windows::core::{BOOL, PWSTR};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession, GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus,
};
use windows::Media::MediaPlaybackType;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindow, GetWindowLongW, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
};

const SHELL_PROCESSES: [&str; 10] = [
    "explorer.exe",
    "applicationframehost.exe",
    "textinputhost.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "systemsettings.exe",
    "lockapp.exe",
    "msedgewebview2.exe",
    "rcord.exe",
];

fn entry_name(entry: &PROCESSENTRY32W) -> String {
    let length = entry
        .szExeFile
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(entry.szExeFile.len());
    String::from_utf16_lossy(&entry.szExeFile[..length])
}

pub fn processes() -> HashMap<u32, String> {
    let mut found = HashMap::new();
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return found;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(u32::MAX),
        ..Default::default()
    };
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        found.insert(entry.th32ProcessID, entry_name(&entry));
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snapshot);
    }
    found
}

pub fn process_names() -> Vec<String> {
    processes().into_values().collect()
}

fn image_path(pid: u32) -> Option<String> {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
    let mut buffer = vec![0u16; 1024];
    let mut length = u32::try_from(buffer.len()).unwrap_or(0);
    let read = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    };
    unsafe {
        let _ = CloseHandle(handle);
    }
    read.ok()?;
    let length = usize::try_from(length).ok()?.min(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..length]))
}

struct Windows {
    titles: BTreeMap<u32, String>,
}

unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
    let windows = unsafe { &mut *(data.0 as *mut Windows) };
    let visible = unsafe { IsWindowVisible(window) }.as_bool();
    let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
    let style = unsafe { GetWindowLongW(window, GWL_EXSTYLE) } as u32;
    if !visible || owned || style & WS_EX_TOOLWINDOW.0 != 0 {
        return BOOL(1);
    }
    let length = unsafe { GetWindowTextLengthW(window) };
    if length <= 0 {
        return BOOL(1);
    }
    let mut buffer = vec![0u16; usize::try_from(length).unwrap_or(0) + 1];
    let copied = unsafe { GetWindowTextW(window, &mut buffer) };
    let title = String::from_utf16_lossy(&buffer[..usize::try_from(copied).unwrap_or(0)]);
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(window, Some(&mut pid));
    }
    if pid != 0 && !title.trim().is_empty() {
        windows.titles.entry(pid).or_insert(title);
    }
    BOOL(1)
}

pub fn running_apps() -> Vec<RunningApp> {
    let mut windows = Windows {
        titles: BTreeMap::new(),
    };
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut windows as *mut Windows as isize));
    }
    let names = processes();
    let own = unsafe { GetCurrentProcessId() };
    let mut apps: Vec<RunningApp> = Vec::new();
    for (pid, title) in windows.titles {
        if pid == own {
            continue;
        }
        let Some(executable) = names.get(&pid).and_then(|name| clean_executable(name)) else {
            continue;
        };
        if SHELL_PROCESSES.contains(&executable.as_str())
            || apps.iter().any(|known| known.executable == executable)
        {
            continue;
        }
        apps.push(RunningApp {
            name: title.trim().chars().take(64).collect(),
            path: image_path(pid),
            executable,
        });
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    apps
}

pub struct Apartment {
    entered: bool,
}

impl Apartment {
    pub fn enter() -> Self {
        let entered = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        Apartment { entered }
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.entered {
            unsafe { CoUninitialize() };
        }
    }
}

fn raw_media(
    session: &GlobalSystemMediaTransportControlsSession,
) -> windows::core::Result<RawMedia> {
    let source = session.SourceAppUserModelId()?.to_string();
    let playback = session.GetPlaybackInfo()?;
    let playing = playback.PlaybackStatus()?
        == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let video = playback
        .PlaybackType()
        .and_then(|kind| kind.Value())
        .is_ok_and(|kind| kind == MediaPlaybackType::Video);
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let timeline = session.GetTimelineProperties()?;
    Ok(RawMedia {
        source,
        title: properties.Title()?.to_string(),
        artist: properties.Artist()?.to_string(),
        album: properties.AlbumTitle()?.to_string(),
        playing,
        video,
        start_ticks: timeline.StartTime()?.Duration,
        end_ticks: timeline.EndTime()?.Duration,
        position_ticks: timeline.Position()?.Duration,
        updated_filetime: timeline.LastUpdatedTime()?.UniversalTime,
    })
}

pub struct MediaReader {
    manager: Option<GlobalSystemMediaTransportControlsSessionManager>,
}

impl MediaReader {
    pub fn new() -> Self {
        Self { manager: None }
    }

    fn manager(
        &mut self,
    ) -> windows::core::Result<GlobalSystemMediaTransportControlsSessionManager> {
        if let Some(manager) = &self.manager {
            return Ok(manager.clone());
        }
        let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()?.join()?;
        self.manager = Some(manager.clone());
        Ok(manager)
    }

    pub fn read(&mut self, filter: MediaFilter) -> windows::core::Result<Option<RawMedia>> {
        let manager = match self.manager() {
            Ok(manager) => manager,
            Err(error) => {
                self.manager = None;
                return Err(error);
            }
        };
        let mut candidates: Vec<GlobalSystemMediaTransportControlsSession> = Vec::new();
        if let Ok(current) = manager.GetCurrentSession() {
            candidates.push(current);
        }
        for session in manager.GetSessions()? {
            if !candidates.contains(&session) {
                candidates.push(session);
            }
        }
        let mut paused: Option<RawMedia> = None;
        for session in candidates {
            let Ok(raw) = raw_media(&session) else {
                continue;
            };
            if !admits(filter, &raw.source) {
                continue;
            }
            if raw.playing {
                return Ok(Some(raw));
            }
            paused.get_or_insert(raw);
        }
        Ok(paused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_process_snapshot_and_window_list_run_without_opening_games() {
        let own = std::env::current_exe()
            .ok()
            .and_then(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_lowercase())
            })
            .unwrap_or_default();
        assert!(process_names()
            .iter()
            .any(|name| name.to_lowercase() == own));
        for app in running_apps() {
            assert!(app.executable.ends_with(".exe"), "{app:?}");
            assert!(!app.name.trim().is_empty());
            assert!(app.executable != "explorer.exe");
        }
    }

    #[test]
    fn the_system_media_session_manager_answers_on_a_worker_thread() {
        let outcome = std::thread::spawn(|| {
            let _apartment = Apartment::enter();
            let mut reader = MediaReader::new();
            let first = reader.read(MediaFilter::All).map(|media| media.is_some());
            let again = reader
                .read(MediaFilter::Spotify)
                .map(|media| media.is_some());
            (first, again)
        })
        .join()
        .expect("media thread");
        assert!(outcome.0.is_ok(), "{:?}", outcome.0);
        assert!(outcome.1.is_ok(), "{:?}", outcome.1);
    }
}
