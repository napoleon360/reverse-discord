mod model;

pub use self::model::*;

use super::lock;
use super::platform::{self, CaptureSession};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

#[derive(Default)]
pub struct NativeCapture {
    session: Mutex<Option<Box<dyn CaptureSession>>>,
    last: Mutex<Option<CaptureReport>>,
}

impl NativeCapture {
    fn take(&self) -> Option<Box<dyn CaptureSession>> {
        lock(&self.session).take()
    }

    fn remember(&self, report: CaptureReport) {
        *lock(&self.last) = Some(report);
    }

    fn report(&self) -> Option<CaptureReport> {
        lock(&self.session)
            .as_ref()
            .map(|session| session.report())
            .or_else(|| lock(&self.last).clone())
    }
}

pub fn stop_on_close(app: &AppHandle) {
    if let Some(session) = app.state::<NativeCapture>().take() {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let report = session.stop();
            handle.state::<NativeCapture>().remember(report);
        });
    }
}

async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn list_capture_sources() -> Result<CaptureSources, String> {
    blocking(|| platform::capture().sources()).await?
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn start_native_capture(
    app: AppHandle,
    capture: State<'_, NativeCapture>,
    source_kind: String,
    source_id: String,
    width: u32,
    height: u32,
    fps: u32,
    capture_audio: bool,
    legacy_capture: Option<bool>,
) -> Result<CaptureTicket, String> {
    if let Some(previous) = capture.take() {
        let report = blocking(move || previous.stop()).await?;
        capture.remember(report);
    }
    let handle = app.clone();
    let engine = blocking(move || platform::capture().engine(&handle)).await?;
    let request = CaptureRequest {
        source_kind,
        source_id,
        target: Target::new(width, height, fps),
        capture_audio,
        backend: if legacy_capture == Some(true) {
            Backend::Gdi
        } else {
            Backend::Automatic
        },
        engine,
    };
    let session = blocking(move || platform::capture().start(app, request)).await??;
    let ticket = session.ticket();
    *lock(&capture.session) = Some(session);
    Ok(ticket)
}

#[tauri::command]
pub fn configure_native_capture(
    capture: State<'_, NativeCapture>,
    width: u32,
    height: u32,
    fps: u32,
) -> bool {
    match lock(&capture.session).as_ref() {
        Some(session) if session.running() => {
            session.retarget(Target::new(width, height, fps));
            true
        }
        _ => false,
    }
}

#[tauri::command]
pub fn native_capture_stats(capture: State<'_, NativeCapture>) -> Option<CaptureReport> {
    capture.report()
}

#[tauri::command]
pub async fn stop_native_capture(capture: State<'_, NativeCapture>) -> Result<bool, String> {
    match capture.take() {
        Some(session) => {
            let report = blocking(move || session.stop()).await?;
            capture.remember(report);
            Ok(true)
        }
        None => Ok(false),
    }
}
