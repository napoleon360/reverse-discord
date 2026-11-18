use tauri::Url;
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

const APP_HOST: &str = "tauri.localhost";
const EXTERNAL_SCHEMES: [&str; 3] = ["http", "https", "mailto"];
const LOCAL_SCHEMES: [&str; 4] = ["tauri", "about", "blob", "data"];

pub fn inside_app(url: &Url) -> bool {
    if LOCAL_SCHEMES.contains(&url.scheme()) {
        return true;
    }
    matches!(url.scheme(), "http" | "https") && url.host_str() == Some(APP_HOST)
}

pub fn open_external(url: &Url) {
    if !EXTERNAL_SCHEMES.contains(&url.scheme()) {
        return;
    }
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

pub fn navigation(url: &Url) -> bool {
    if inside_app(url) {
        return true;
    }
    open_external(url);
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).expect("url")
    }

    #[test]
    fn only_the_application_pages_stay_in_the_window() {
        assert!(inside_app(&url("http://tauri.localhost/")));
        assert!(inside_app(&url("http://tauri.localhost/index.html?x=1")));
        assert!(inside_app(&url("https://tauri.localhost/")));
        assert!(inside_app(&url("tauri://localhost/")));
        assert!(inside_app(&url("about:blank")));
        assert!(inside_app(&url("blob:http://tauri.localhost/5d1f")));
        assert!(!inside_app(&url("https://example.com/")));
        assert!(!inside_app(&url(
            "http://127.0.0.1:8080/api/v1/attachments/1"
        )));
        assert!(!inside_app(&url("http://tauri.localhost.evil.example/")));
        assert!(!inside_app(&url("file:///C:/Windows/notepad.exe")));
    }
}
