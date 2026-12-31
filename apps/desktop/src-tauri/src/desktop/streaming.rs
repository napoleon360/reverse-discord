use super::platform;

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

pub fn running_streaming_app() -> bool {
    platform::shell().any_process(&is_streaming_app)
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
}
