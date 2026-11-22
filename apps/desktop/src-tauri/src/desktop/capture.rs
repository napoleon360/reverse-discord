mod audio;
mod frame;
mod gdi;
mod link;
mod server;
mod sources;
#[cfg(test)]
mod tests;

use self::audio::{AudioFormat, AudioScope};
use self::frame::{encode_video, fit, Size};
use self::gdi::{grab_screen, Canvas, WindowGrabber, WindowShot};
use self::link::Link;
use self::sources::{CaptureSources, Source};
use super::lock;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};

pub const MAX_FPS: u32 = 60;
const MIN_FPS: u32 = 1;
const HIDDEN_RETRY: Duration = Duration::from_millis(250);
const PLACEHOLDER_EVERY: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub bounds: Size,
    pub fps: u32,
}

impl Target {
    pub fn new(width: u32, height: u32, fps: u32) -> Target {
        Target {
            bounds: Size {
                width: width.clamp(frame::MIN_SIDE, frame::MAX_SIDE),
                height: height.clamp(frame::MIN_SIDE, frame::MAX_SIDE),
            },
            fps: fps.clamp(MIN_FPS, MAX_FPS),
        }
    }

    fn period(&self) -> Duration {
        Duration::from_secs_f64(1.0 / f64::from(self.fps))
    }
}

#[derive(Clone, Debug)]
pub struct CaptureRequest {
    pub source_kind: String,
    pub source_id: String,
    pub target: Target,
    pub capture_audio: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct CaptureTicket {
    pub port: u16,
    pub token: String,
    pub path: &'static str,
    pub source_kind: &'static str,
    pub source_id: String,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub audio: Option<AudioFormat>,
}

pub struct Session {
    link: Arc<Link>,
    target: Arc<Mutex<Target>>,
    workers: Vec<JoinHandle<()>>,
    ticket: CaptureTicket,
}

fn source_size(source: &Source) -> Size {
    match source {
        Source::Screen { area } => Size {
            width: gdi::width_of(area),
            height: gdi::height_of(area),
        },
        Source::Window { hwnd, .. } => {
            let (width, height) = sources::window_extent(*hwnd);
            Size { width, height }
        }
    }
}

fn audio_scope(source: &Source) -> AudioScope {
    match source {
        Source::Window { process, .. } => AudioScope::Process(*process),
        Source::Screen { .. } => AudioScope::AllButProcess(sources::own_process()),
    }
}

fn stamp(epoch: Instant) -> u64 {
    epoch.elapsed().as_micros() as u64
}

fn film(source: Source, target: Arc<Mutex<Target>>, link: Arc<Link>, epoch: Instant) {
    sources::per_monitor_dpi();
    let mut canvas: Option<Canvas> = None;
    let mut shown: Option<Instant> = None;
    let mut window = match &source {
        Source::Window { hwnd, .. } => Some(WindowGrabber::new(*hwnd)),
        Source::Screen { .. } => None,
    };
    while !link.halted() {
        let started = Instant::now();
        let wanted = *lock(&target);
        let size = fit(source_size(&source), wanted.bounds);
        if canvas.as_ref().map(Canvas::size) != Some(size) {
            canvas = match Canvas::new(size) {
                Ok(fresh) => Some(fresh),
                Err(error) => {
                    tracing::warn!("capture surface unavailable: {error}");
                    break;
                }
            };
        }
        let Some(surface) = canvas.as_ref() else {
            break;
        };
        let shot = match (&source, window.as_mut()) {
            (Source::Screen { area }, _) => grab_screen(area, surface).map(|_| WindowShot::Taken),
            (Source::Window { .. }, Some(grabber)) => grabber.grab(surface),
            (Source::Window { .. }, None) => Ok(WindowShot::Gone),
        };
        let send = |surface: &Canvas| {
            let mut buffer = link.take_spare();
            encode_video(
                surface.pixels(),
                surface.size(),
                surface.stride(),
                stamp(epoch),
                &mut buffer,
            );
            link.offer_video(buffer);
        };
        let pause = match shot {
            Ok(WindowShot::Taken) => {
                send(surface);
                shown = Some(Instant::now());
                wanted.period().saturating_sub(started.elapsed())
            }
            Ok(WindowShot::Hidden) => {
                if let Source::Window { hwnd, .. } = &source {
                    if shown.is_none_or(|at| at.elapsed() >= PLACEHOLDER_EVERY) {
                        gdi::paint_icon(surface, *hwnd);
                        send(surface);
                        shown = Some(Instant::now());
                    }
                }
                HIDDEN_RETRY
            }
            Ok(WindowShot::Gone) => break,
            Err(error) => {
                tracing::warn!("capture failed: {error}");
                HIDDEN_RETRY
            }
        };
        if !link.sleep(pause) {
            break;
        }
    }
    link.halt();
}

impl Session {
    pub fn start(request: CaptureRequest) -> Result<Session, String> {
        let source = sources::resolve(&request.source_kind, &request.source_id)?;
        let size = fit(source_size(&source), request.target.bounds);
        let link = Arc::new(Link::default());
        let target = Arc::new(Mutex::new(request.target));
        let epoch = Instant::now();
        let endpoint = server::bind()?;
        let mut session = Session {
            link: Arc::clone(&link),
            target: Arc::clone(&target),
            workers: Vec::new(),
            ticket: CaptureTicket {
                port: endpoint.port,
                token: endpoint.token.clone(),
                path: server::CAPTURE_PATH,
                source_kind: source.kind(),
                source_id: request.source_id.clone(),
                width: size.width,
                height: size.height,
                fps: request.target.fps,
                audio: None,
            },
        };
        if request.capture_audio {
            let (worker, format) = audio::spawn(audio_scope(&source), Arc::clone(&link), epoch)?;
            session.workers.push(worker);
            session.ticket.audio = format;
        }
        let filmed = Arc::clone(&link);
        let video = std::thread::Builder::new()
            .name("rcord-capture-video".into())
            .spawn(move || film(source, target, filmed, epoch))
            .map_err(|error| error.to_string())?;
        session.workers.push(video);
        session.workers.push(server::serve(endpoint, link)?);
        Ok(session)
    }

    pub fn ticket(&self) -> &CaptureTicket {
        &self.ticket
    }

    pub fn running(&self) -> bool {
        !self.link.halted()
    }

    pub fn retarget(&self, target: Target) {
        *lock(&self.target) = target;
    }

    fn shutdown(&mut self) {
        self.link.halt();
        if self.workers.is_empty() {
            return;
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        let (video, audio) = self.link.dropped();
        tracing::info!(
            "native capture stopped ({video} video frames and {audio} audio packets superseded)"
        );
    }

    pub fn stop(mut self) {
        self.shutdown();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Default)]
pub struct NativeCapture(Mutex<Option<Session>>);

impl NativeCapture {
    fn take(&self) -> Option<Session> {
        lock(&self.0).take()
    }
}

pub fn stop_on_close(app: &AppHandle) {
    if let Some(session) = app.state::<NativeCapture>().take() {
        tauri::async_runtime::spawn_blocking(move || session.stop());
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
    blocking(sources::list).await?
}

#[tauri::command]
pub async fn start_native_capture(
    capture: State<'_, NativeCapture>,
    source_kind: String,
    source_id: String,
    width: u32,
    height: u32,
    fps: u32,
    capture_audio: bool,
) -> Result<CaptureTicket, String> {
    if let Some(previous) = capture.take() {
        blocking(move || previous.stop()).await?;
    }
    let request = CaptureRequest {
        source_kind,
        source_id,
        target: Target::new(width, height, fps),
        capture_audio,
    };
    let session = blocking(move || Session::start(request)).await??;
    let ticket = session.ticket().clone();
    *lock(&capture.0) = Some(session);
    Ok(ticket)
}

#[tauri::command]
pub fn configure_native_capture(
    capture: State<'_, NativeCapture>,
    width: u32,
    height: u32,
    fps: u32,
) -> bool {
    match lock(&capture.0).as_ref() {
        Some(session) if session.running() => {
            session.retarget(Target::new(width, height, fps));
            true
        }
        _ => false,
    }
}

#[tauri::command]
pub async fn stop_native_capture(capture: State<'_, NativeCapture>) -> Result<bool, String> {
    match capture.take() {
        Some(session) => {
            blocking(move || session.stop()).await?;
            Ok(true)
        }
        None => Ok(false),
    }
}
