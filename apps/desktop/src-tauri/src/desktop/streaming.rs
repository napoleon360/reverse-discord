use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

const STREAMING_APPS: [&str; 8] = [
    "obs64.exe",
    "obs32.exe",
    "obs.exe",
    "streamlabs obs.exe",
    "streamlabs desktop.exe",
    "xsplit.core.exe",
    "twitch studio.exe",
    "prism live studio.exe",
];

pub fn is_streaming_app(executable: &str) -> bool {
    let lowered = executable.trim().to_lowercase();
    STREAMING_APPS.contains(&lowered.as_str())
}

fn entry_name(entry: &PROCESSENTRY32W) -> String {
    let length = entry
        .szExeFile
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(entry.szExeFile.len());
    String::from_utf16_lossy(&entry.szExeFile[..length])
}

fn any_process(matches: impl Fn(&str) -> bool) -> bool {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return false;
    };
    let mut entry = PROCESSENTRY32W {
        dwSize: u32::try_from(std::mem::size_of::<PROCESSENTRY32W>()).unwrap_or(u32::MAX),
        ..Default::default()
    };
    let mut found = false;
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        if matches(&entry_name(&entry)) {
            found = true;
            break;
        }
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    unsafe {
        let _ = CloseHandle(snapshot);
    }
    found
}

pub fn running_streaming_app() -> bool {
    any_process(is_streaming_app)
}

#[tauri::command]
pub async fn streaming_app_running() -> bool {
    tauri::async_runtime::spawn_blocking(running_streaming_app)
        .await
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn broadcasting_software_is_recognised_by_its_executable() {
        assert!(is_streaming_app("obs64.exe"));
        assert!(is_streaming_app("OBS64.EXE"));
        assert!(is_streaming_app(" Streamlabs Desktop.exe "));
        assert!(!is_streaming_app("obs64.exe.bak"));
        assert!(!is_streaming_app("rcord.exe"));
        assert!(!is_streaming_app("chrome.exe"));
    }

    #[test]
    fn the_process_snapshot_sees_the_running_test() {
        let own = std::env::current_exe()
            .ok()
            .and_then(|path| {
                path.file_name()
                    .map(|name| name.to_string_lossy().to_lowercase())
            })
            .unwrap_or_default();
        assert!(!own.is_empty());
        assert!(any_process(|name| name.to_lowercase() == own));
        assert!(!any_process(|name| name == "no-such-process-rcord.exe"));
    }
}
