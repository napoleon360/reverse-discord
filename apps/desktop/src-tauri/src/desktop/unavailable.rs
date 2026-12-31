use super::activity::{MediaFilter, RawMedia, RunningApp};
use super::attenuation::FormFactorEntry;
use super::capture::{CaptureRequest, CaptureSources};
use super::overlay::Zone;
use super::platform::{
    CaptureSession, HotkeyBackend, KeyRefusal, MediaSource, PasskeyBackend, ScreenCaptureBackend,
    ShellBackend, SystemAudioBackend, WindowOverlayBackend,
};
use crate::attenuation::SessionManager;
use crate::passkey_bridge::{Creation, Request, UNSUPPORTED};
use crate::vault::{SecureVaultBackend, VaultIssue};
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Url, WebviewWindow};
use tauri_plugin_global_shortcut::Shortcut;

pub const UNAVAILABLE: &str = "Cette fonction n'est pas disponible sur ce système.";
const REFUSAL: KeyRefusal = KeyRefusal {
    held: UNAVAILABLE,
    toggle: UNAVAILABLE,
    custom: UNAVAILABLE,
};

pub struct Capture;
pub struct Audio;
pub struct Hotkeys;
pub struct Overlay;
pub struct Passkeys;
pub struct Shell;
pub struct CredentialVault;
struct NoMedia;

impl ScreenCaptureBackend for Capture {
    fn sources(&self) -> Result<CaptureSources, String> {
        Err(UNAVAILABLE.into())
    }

    fn engine(&self, _: &AppHandle) -> Option<u32> {
        None
    }

    fn start(&self, _: AppHandle, _: CaptureRequest) -> Result<Box<dyn CaptureSession>, String> {
        Err(UNAVAILABLE.into())
    }
}

impl SystemAudioBackend for Audio {
    fn mixer(&self) -> Option<Box<dyn SessionManager>> {
        None
    }

    fn form_factors(&self) -> Vec<FormFactorEntry> {
        Vec::new()
    }
}

impl HotkeyBackend for Hotkeys {
    fn key(&self, _: &str) -> Result<Shortcut, KeyRefusal> {
        Err(REFUSAL)
    }

    fn combo(&self, _: &str) -> Result<Shortcut, KeyRefusal> {
        Err(REFUSAL)
    }

    fn register(&self, _: &AppHandle, _: Shortcut) -> bool {
        false
    }

    fn unregister(&self, _: &AppHandle, _: Shortcut) {}
}

impl WindowOverlayBackend for Overlay {
    fn available(&self) -> Result<(), String> {
        Err(UNAVAILABLE.into())
    }

    fn handle(&self, _: &WebviewWindow) -> Option<isize> {
        None
    }

    fn restyle(&self, _: isize, _: bool, _: bool) {}

    fn hover(&self, _: isize, _: f64, _: Arc<Mutex<Vec<Zone>>>) -> Arc<AtomicBool> {
        Arc::new(AtomicBool::new(true))
    }
}

impl PasskeyBackend for Passkeys {
    fn parent(&self, _: &WebviewWindow) -> Result<isize, String> {
        Err(UNSUPPORTED.into())
    }

    fn register(&self, _: isize, _: Creation) -> Result<Value, String> {
        Err(UNSUPPORTED.into())
    }

    fn authenticate(&self, _: isize, _: Request) -> Result<Value, String> {
        Err(UNSUPPORTED.into())
    }
}

impl MediaSource for NoMedia {
    fn read(&mut self, _: MediaFilter) -> Option<RawMedia> {
        None
    }
}

impl ShellBackend for Shell {
    fn launched(&self) {}

    fn engine_version(&self) -> Option<String> {
        None
    }

    fn economize(&self, _: &WebviewWindow, _: bool) {}

    fn foreground(&self, window: &WebviewWindow) {
        let _ = window.set_focus();
    }

    fn focus_page(&self, _: &WebviewWindow) {}

    fn open(&self, url: &Url) {
        tracing::warn!(
            scheme = url.scheme(),
            "links cannot be opened on this system"
        );
    }

    fn any_process(&self, _: &dyn Fn(&str) -> bool) -> bool {
        false
    }

    fn process_names(&self) -> Vec<String> {
        Vec::new()
    }

    fn running_apps(&self) -> Vec<RunningApp> {
        Vec::new()
    }

    fn media(&self) -> Box<dyn MediaSource> {
        Box::new(NoMedia)
    }

    fn repair_autostart(&self, _: &str) {}

    fn enable_autostart(&self, _: &str) -> Result<(), String> {
        Err(UNAVAILABLE.into())
    }
}

impl SecureVaultBackend for CredentialVault {
    fn ready(&self) -> bool {
        false
    }

    fn read(&self, _: &str) -> Result<Option<Vec<u8>>, VaultIssue> {
        Err(VaultIssue::Unavailable)
    }

    fn write(&self, _: &str, _: &str, _: &[u8]) -> Result<(), VaultIssue> {
        Err(VaultIssue::Unavailable)
    }

    fn erase(&self, _: &str) -> Result<(), VaultIssue> {
        Err(VaultIssue::Unavailable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passkey_ceremony_is_refused_as_unsupported() {
        let creation = Creation {
            rp_id: "example.org".into(),
            rp_name: "rcord".into(),
            user_id: vec![1],
            user_name: "alice".into(),
            display_name: "Alice".into(),
            algorithms: vec![-7],
            exclude: Vec::new(),
            timeout_ms: 1,
            client_data: "{}".into(),
        };
        let request = Request {
            rp_id: "example.org".into(),
            allow: Vec::new(),
            timeout_ms: 1,
            client_data: "{}".into(),
        };
        assert_eq!(Passkeys.register(0, creation), Err(UNSUPPORTED.to_string()));
        assert_eq!(
            Passkeys.authenticate(0, request),
            Err(UNSUPPORTED.to_string())
        );
    }

    #[test]
    fn a_system_without_its_own_code_says_so_and_changes_nothing() {
        assert_eq!(Capture.sources(), Err(UNAVAILABLE.to_string()));
        assert!(Audio.mixer().is_none());
        assert!(Audio.form_factors().is_empty());
        assert_eq!(Hotkeys.key("F13"), Err(REFUSAL));
        assert_eq!(Hotkeys.combo("Ctrl+Shift+KeyM"), Err(REFUSAL));
        assert_eq!(Overlay.available(), Err(UNAVAILABLE.to_string()));
        assert!(!Shell.any_process(&|_| true));
        assert!(Shell.process_names().is_empty());
        assert!(Shell.running_apps().is_empty());
        assert_eq!(
            Shell.enable_autostart("rcord"),
            Err(UNAVAILABLE.to_string())
        );
        assert!(!CredentialVault.ready());
        assert_eq!(
            CredentialVault.read("rcord session x"),
            Err(VaultIssue::Unavailable)
        );
        assert_eq!(
            CredentialVault.write("rcord session x", "1", b"x"),
            Err(VaultIssue::Unavailable)
        );
        assert_eq!(
            CredentialVault.erase("rcord session x"),
            Err(VaultIssue::Unavailable)
        );
    }
}
