use super::activity::{MediaFilter, RawMedia, RunningApp};
use super::attenuation::FormFactorEntry;
use super::capture::{CaptureReport, CaptureRequest, CaptureSources, CaptureTicket, Target};
use super::overlay::Zone;
use crate::attenuation::SessionManager;
use crate::passkey_bridge::{Creation, Request};
use crate::vault::SecureVaultBackend;
use serde_json::Value;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Url, WebviewWindow};
use tauri_plugin_global_shortcut::Shortcut;

#[cfg(not(windows))]
use super::unavailable as system;
#[cfg(windows)]
use super::win as system;

pub trait CaptureSession: Send {
    fn ticket(&self) -> CaptureTicket;
    fn running(&self) -> bool;
    fn retarget(&self, target: Target);
    fn report(&self) -> CaptureReport;
    fn stop(self: Box<Self>) -> CaptureReport;
}

pub trait ScreenCaptureBackend: Sync {
    fn sources(&self) -> Result<CaptureSources, String>;
    fn engine(&self, app: &AppHandle) -> Option<u32>;
    fn start(
        &self,
        app: AppHandle,
        request: CaptureRequest,
    ) -> Result<Box<dyn CaptureSession>, String>;
}

pub trait SystemAudioBackend: Sync {
    fn mixer(&self) -> Option<Box<dyn SessionManager>>;
    fn form_factors(&self) -> Vec<FormFactorEntry>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyRefusal {
    pub held: &'static str,
    pub toggle: &'static str,
    pub custom: &'static str,
}

pub trait HotkeyBackend: Sync {
    fn key(&self, name: &str) -> Result<Shortcut, KeyRefusal>;
    fn combo(&self, spec: &str) -> Result<Shortcut, KeyRefusal>;
    fn register(&self, app: &AppHandle, shortcut: Shortcut) -> bool;
    fn unregister(&self, app: &AppHandle, shortcut: Shortcut);
}

pub trait WindowOverlayBackend: Sync {
    fn available(&self) -> Result<(), String>;
    fn handle(&self, window: &WebviewWindow) -> Option<isize>;
    fn restyle(&self, handle: isize, locked: bool, visible: bool);
    fn hover(&self, handle: isize, scale: f64, zones: Arc<Mutex<Vec<Zone>>>) -> Arc<AtomicBool>;
}

pub trait PasskeyBackend: Sync {
    fn parent(&self, window: &WebviewWindow) -> Result<isize, String>;
    fn register(&self, parent: isize, ceremony: Creation) -> Result<Value, String>;
    fn authenticate(&self, parent: isize, ceremony: Request) -> Result<Value, String>;
}

pub trait MediaSource {
    fn read(&mut self, filter: MediaFilter) -> Option<RawMedia>;
}

pub trait ShellBackend: Sync {
    fn launched(&self);
    fn engine_version(&self) -> Option<String>;
    fn economize(&self, window: &WebviewWindow, low: bool);
    fn foreground(&self, window: &WebviewWindow);
    fn focus_page(&self, window: &WebviewWindow);
    fn open(&self, url: &Url);
    fn any_process(&self, matches: &dyn Fn(&str) -> bool) -> bool;
    fn process_names(&self) -> Vec<String>;
    fn running_apps(&self) -> Vec<RunningApp>;
    fn media(&self) -> Box<dyn MediaSource>;
    fn repair_autostart(&self, name: &str);
    fn enable_autostart(&self, name: &str) -> Result<(), String>;
}

pub fn capture() -> &'static dyn ScreenCaptureBackend {
    &system::Capture
}

pub fn audio() -> &'static dyn SystemAudioBackend {
    &system::Audio
}

pub fn hotkeys() -> &'static dyn HotkeyBackend {
    &system::Hotkeys
}

pub fn overlay() -> &'static dyn WindowOverlayBackend {
    &system::Overlay
}

pub fn passkeys() -> &'static dyn PasskeyBackend {
    &system::Passkeys
}

pub fn shell() -> &'static dyn ShellBackend {
    &system::Shell
}

pub fn vault() -> Box<dyn SecureVaultBackend> {
    Box::new(system::CredentialVault)
}
