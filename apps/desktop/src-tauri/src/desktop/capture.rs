mod audio;
mod frame;
mod gdi;
mod hdr;
mod link;
mod programs;
mod server;
mod shared;
mod sources;
#[cfg(test)]
mod tests;
mod timing;
mod wgc;

use self::audio::{AudioFormat, AudioScope};
use self::frame::{fit, frame_len, video_header, Converter, Picture, Size};
use self::gdi::{grab_screen, Canvas, WindowGrabber, WindowShot};
use self::link::{Link, SlotMemory, CREDIT_WINDOW, SHARED_SLOTS};
use self::programs::Programs;
use self::sources::{CaptureSources, Source};
use self::timing::{CaptureReport, Pacer, Waiter, LONGEST_WAIT};
use self::wgc::{Apartment, WgcCapture};
use super::lock;
use crate::audio_issue::{player_of_the_call, AudioIssue};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, State};
use windows::Win32::UI::WindowsAndMessaging::IsHungAppWindow;

pub const MAX_FPS: u32 = 60;
const MIN_FPS: u32 = 1;
const HIDDEN_RETRY: Duration = Duration::from_millis(250);
const PLACEHOLDER_EVERY: Duration = Duration::from_secs(1);
const REPEAT_EVERY: Duration = Duration::from_millis(200);
const SHARED_BOUNDS: Size = Size {
    width: 2560,
    height: 1440,
};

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Automatic,
    Gdi,
}

#[derive(Clone, Debug)]
pub struct CaptureRequest {
    pub source_kind: String,
    pub source_id: String,
    pub target: Target,
    pub capture_audio: bool,
    pub backend: Backend,
    pub engine: Option<u32>,
}

pub struct SharedPlan {
    pub slots: Vec<SlotMemory>,
    pub release: Box<dyn FnOnce() + Send>,
}

pub type Provision = Box<dyn FnOnce(usize, u16) -> Option<SharedPlan> + Send>;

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
    pub credits: u32,
    pub shared_slots: u32,
    pub audio: Option<AudioFormat>,
    pub audio_issue: Option<AudioIssue>,
    pub isolated: bool,
}

pub struct Session {
    link: Arc<Link>,
    target: Arc<Mutex<Target>>,
    workers: Vec<JoinHandle<()>>,
    ticket: CaptureTicket,
    release: Option<Box<dyn FnOnce() + Send>>,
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

fn audio_scope(
    source: &Source,
    engine: Option<u32>,
    programs: &Programs,
    own: u32,
) -> Result<AudioScope, AudioIssue> {
    match source {
        Source::Window { process, .. } if programs.unrelated(*process, own) => {
            Ok(AudioScope::Process(*process))
        }
        Source::Window { .. } => Err(AudioIssue::Inseparable),
        Source::Screen { .. } => player_of_the_call(engine).map(AudioScope::AllButProcess),
    }
}

fn stamp(epoch: Instant) -> u64 {
    epoch.elapsed().as_micros() as u64
}

fn hidden(source: &Source) -> bool {
    match source {
        Source::Window { hwnd, .. } => {
            gdi::minimized(*hwnd) || unsafe { IsHungAppWindow(*hwnd).as_bool() }
        }
        Source::Screen { .. } => false,
    }
}

fn gone(source: &Source) -> bool {
    match source {
        Source::Window { hwnd, process } => {
            !gdi::alive(*hwnd) || sources::process_of(*hwnd) != *process
        }
        Source::Screen { .. } => false,
    }
}

enum Camera {
    Wgc(Box<WgcCapture>),
    Gdi {
        canvas: Option<Canvas>,
        window: Option<WindowGrabber>,
    },
}

impl Camera {
    fn gdi(source: &Source) -> Camera {
        Camera::Gdi {
            canvas: None,
            window: match source {
                Source::Window { hwnd, .. } => Some(WindowGrabber::new(*hwnd)),
                Source::Screen { .. } => None,
            },
        }
    }

    fn open(source: &Source, backend: Backend, period: Duration) -> Camera {
        if backend == Backend::Gdi {
            return Camera::gdi(source);
        }
        match WgcCapture::open(source, period) {
            Ok(capture) => Camera::Wgc(Box::new(capture)),
            Err(error) => {
                tracing::warn!("Windows Graphics Capture unavailable, using GDI: {error}");
                Camera::gdi(source)
            }
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Camera::Wgc(_) => "wgc",
            Camera::Gdi { .. } => "gdi",
        }
    }
}

struct Film {
    source: Source,
    link: Arc<Link>,
    epoch: Instant,
    converter: Converter,
    pacer: Pacer,
    last: Option<Instant>,
    placeholder: Option<Canvas>,
    drained: Duration,
}

impl Film {
    fn emit(&mut self, picture: Picture<'_>, wanted: Target, fresh: bool) {
        let started = Instant::now();
        let size = fit(picture.size, wanted.bounds);
        let stamp = stamp(self.epoch);
        let length = frame_len(size);
        if let Some(mut claim) = self.link.claim_slot(length) {
            self.converter
                .encode_into(picture, size, stamp, claim.bytes(length));
            let converted = started.elapsed();
            self.link.offer_slot(claim, video_header(size, stamp));
            self.account(size, wanted, fresh, converted);
        } else {
            let mut buffer = self.link.take_spare();
            self.converter.encode(picture, size, stamp, &mut buffer);
            let converted = started.elapsed();
            self.link.offer_video(buffer);
            self.account(size, wanted, fresh, converted);
        }
    }

    fn account(&mut self, size: Size, wanted: Target, fresh: bool, converted: Duration) {
        let now = Instant::now();
        let gap = self.last.map(|previous| now.duration_since(previous));
        self.pacer.emitted(now);
        self.last = Some(now);
        self.link.measure(|meters| {
            meters.convert.record(converted);
            if let Some(gap) = gap {
                meters.interval.record(gap);
            }
            meters.width = size.width;
            meters.height = size.height;
            meters.fps = wanted.fps;
            if fresh {
                meters.fresh += 1;
            } else {
                meters.repeated += 1;
            }
        });
    }

    fn stand_in(&mut self, wanted: Target) -> Result<(), String> {
        let Source::Window { hwnd, .. } = &self.source else {
            return Ok(());
        };
        let hwnd = *hwnd;
        if self.last.is_some_and(|at| at.elapsed() < PLACEHOLDER_EVERY) {
            return Ok(());
        }
        let size = fit(source_size(&self.source), wanted.bounds);
        if self.placeholder.as_ref().map(Canvas::size) != Some(size) {
            self.placeholder = Some(Canvas::new(size)?);
        }
        let Some(canvas) = self.placeholder.take() else {
            return Ok(());
        };
        gdi::paint_icon(&canvas, hwnd);
        self.emit(
            Picture {
                pixels: canvas.pixels(),
                size: canvas.size(),
                stride: canvas.stride(),
            },
            wanted,
            false,
        );
        self.placeholder = Some(canvas);
        Ok(())
    }

    fn repeat_due(&self) -> Duration {
        self.last.map_or(Duration::ZERO, |at| {
            REPEAT_EVERY.saturating_sub(at.elapsed())
        })
    }

    fn through_wgc(
        &mut self,
        capture: &mut WgcCapture,
        waiter: &Waiter,
        wanted: Target,
    ) -> Result<(), String> {
        let wait = if !capture.filled() {
            LONGEST_WAIT
        } else if capture.fresh() {
            self.pacer.wait(Instant::now())
        } else {
            self.repeat_due()
        };
        if !wait.is_zero() {
            waiter.wait(wait, Some(capture.signal()));
        }
        let started = Instant::now();
        if capture.drain()? {
            self.drained += started.elapsed();
        }
        let fresh = capture.fresh();
        let due = if fresh {
            self.pacer.ready(Instant::now())
        } else {
            capture.filled() && self.repeat_due().is_zero()
        };
        if !due {
            return Ok(());
        }
        capture.consumed();
        let ((), mapped) = capture.read(|picture| self.emit(picture, wanted, fresh))?;
        let acquired = std::mem::take(&mut self.drained) + mapped;
        self.link.measure(|meters| meters.acquire.record(acquired));
        Ok(())
    }

    fn through_gdi(
        &mut self,
        canvas: &mut Option<Canvas>,
        window: &mut Option<WindowGrabber>,
        waiter: &Waiter,
        wanted: Target,
    ) -> Result<bool, String> {
        let wait = self.pacer.wait(Instant::now());
        if !wait.is_zero() {
            waiter.wait(wait, None);
            return Ok(true);
        }
        let size = fit(source_size(&self.source), wanted.bounds);
        if canvas.as_ref().map(Canvas::size) != Some(size) {
            *canvas = Some(Canvas::new(size)?);
        }
        let Some(surface) = canvas.as_ref() else {
            return Ok(false);
        };
        let started = Instant::now();
        let shot = match (&self.source, window.as_mut()) {
            (Source::Screen { area }, _) => grab_screen(area, surface).map(|_| WindowShot::Taken),
            (Source::Window { .. }, Some(grabber)) => grabber.grab(surface),
            (Source::Window { .. }, None) => Ok(WindowShot::Gone),
        }?;
        match shot {
            WindowShot::Taken => {
                let pixels = surface.pixels();
                let spent = started.elapsed();
                self.link.measure(|meters| meters.acquire.record(spent));
                self.emit(
                    Picture {
                        pixels,
                        size: surface.size(),
                        stride: surface.stride(),
                    },
                    wanted,
                    true,
                );
                Ok(true)
            }
            WindowShot::Hidden => {
                waiter.wait(HIDDEN_RETRY, None);
                Ok(true)
            }
            WindowShot::Gone => Ok(false),
        }
    }
}

fn film(
    source: Source,
    target: Arc<Mutex<Target>>,
    link: Arc<Link>,
    epoch: Instant,
    backend: Backend,
) {
    sources::per_monitor_dpi();
    let _apartment = Apartment::enter();
    let waiter = match Waiter::new() {
        Ok(waiter) => waiter,
        Err(error) => {
            tracing::warn!("capture timer unavailable: {error}");
            link.halt();
            return;
        }
    };
    let first = *lock(&target);
    let mut film = Film {
        pacer: Pacer::new(first.fps),
        source,
        link: Arc::clone(&link),
        epoch,
        converter: Converter::default(),
        last: None,
        placeholder: None,
        drained: Duration::ZERO,
    };
    let mut camera = Camera::open(&film.source, backend, film.pacer.period());
    link.measure(|meters| meters.backend = camera.name());
    while !link.halted() {
        let wanted = *lock(&target);
        let before = film.pacer.period();
        film.pacer.retime(wanted.fps);
        if gone(&film.source) {
            break;
        }
        if hidden(&film.source) {
            if let Err(error) = film.stand_in(wanted) {
                tracing::warn!("capture placeholder failed: {error}");
            }
            waiter.wait(HIDDEN_RETRY, None);
            continue;
        }
        let outcome = match &mut camera {
            Camera::Wgc(capture) => {
                if before != film.pacer.period() {
                    capture.retime(film.pacer.period());
                }
                film.through_wgc(capture, &waiter, wanted).map(|_| true)
            }
            Camera::Gdi { canvas, window } => film.through_gdi(canvas, window, &waiter, wanted),
        };
        match outcome {
            Ok(true) => {}
            Ok(false) => break,
            Err(error) if matches!(camera, Camera::Wgc(_)) => {
                tracing::warn!("Windows Graphics Capture failed, switching to GDI: {error}");
                camera = Camera::gdi(&film.source);
                link.measure(|meters| meters.backend = camera.name());
            }
            Err(error) => {
                tracing::warn!("capture failed: {error}");
                waiter.wait(HIDDEN_RETRY, None);
            }
        }
    }
    drop(camera);
    link.halt();
}

fn shared_length(source: &Source, target: Target) -> usize {
    let bounds = Size {
        width: target.bounds.width.max(SHARED_BOUNDS.width),
        height: target.bounds.height.max(SHARED_BOUNDS.height),
    };
    match source {
        Source::Screen { .. } => frame_len(fit(source_size(source), bounds)),
        Source::Window { .. } => frame_len(bounds),
    }
}

impl Session {
    pub fn start(request: CaptureRequest, provision: Option<Provision>) -> Result<Session, String> {
        let source = sources::resolve(&request.source_kind, &request.source_id)?;
        let programs = Programs::now();
        let size = fit(source_size(&source), request.target.bounds);
        let endpoint = server::bind()?;
        let plan = provision
            .and_then(|provide| provide(shared_length(&source, request.target), endpoint.port));
        let (slots, release) = match plan {
            Some(plan) => (plan.slots, Some(plan.release)),
            None => (Vec::new(), None),
        };
        let link = Arc::new(Link::with_slots(slots));
        let target = Arc::new(Mutex::new(request.target));
        let epoch = Instant::now();
        let mut session = Session {
            link: Arc::clone(&link),
            target: Arc::clone(&target),
            workers: Vec::new(),
            release,
            ticket: CaptureTicket {
                port: endpoint.port,
                token: endpoint.token.clone(),
                path: server::CAPTURE_PATH,
                source_kind: source.kind(),
                source_id: request.source_id.clone(),
                width: size.width,
                height: size.height,
                fps: request.target.fps,
                credits: CREDIT_WINDOW,
                shared_slots: link.shared_slots() as u32,
                audio: None,
                audio_issue: None,
                isolated: sources::isolated(&source, &programs),
            },
        };
        if request.capture_audio {
            let opened =
                match audio_scope(&source, request.engine, &programs, sources::own_process()) {
                    Ok(scope) => {
                        let (worker, opened) = audio::spawn(scope, Arc::clone(&link), epoch)?;
                        session.workers.push(worker);
                        opened
                    }
                    Err(issue) => Err(issue),
                };
            match opened {
                Ok(format) => session.ticket.audio = Some(format),
                Err(issue) => session.ticket.audio_issue = Some(issue),
            }
        }
        let filmed = Arc::clone(&link);
        let backend = request.backend;
        let video = std::thread::Builder::new()
            .name("rcord-capture-video".into())
            .spawn(move || film(source, target, filmed, epoch, backend))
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

    pub fn report(&self) -> CaptureReport {
        self.link.report()
    }

    fn shutdown(&mut self) {
        self.link.halt();
        let joined = !self.workers.is_empty();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        if let Some(release) = self.release.take() {
            release();
        }
        if !joined {
            return;
        }
        let report = self.link.report();
        let (_, audio) = self.link.dropped();
        tracing::info!(
            "native capture stopped: {} at {}x{} through {} shared slots, {} frames sent ({:.1} per second), {} superseded, {} audio packets dropped, acquire {:.2} ms, convert {:.2} ms, send {:.2} ms",
            report.backend,
            report.width,
            report.height,
            self.ticket.shared_slots,
            report.sent,
            report.sent_fps,
            report.superseded,
            audio,
            report.acquire.mean_ms,
            report.convert.mean_ms,
            report.send.mean_ms
        );
    }

    pub fn stop(mut self) -> CaptureReport {
        self.shutdown();
        self.link.report()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[derive(Default)]
pub struct NativeCapture {
    session: Mutex<Option<Session>>,
    last: Mutex<Option<CaptureReport>>,
}

impl NativeCapture {
    fn take(&self) -> Option<Session> {
        lock(&self.session).take()
    }

    fn remember(&self, report: CaptureReport) {
        *lock(&self.last) = Some(report);
    }

    fn report(&self) -> Option<CaptureReport> {
        lock(&self.session)
            .as_ref()
            .map(Session::report)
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
    blocking(sources::list).await?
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
    let engine = blocking(move || shared::engine_process(&handle)).await?;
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
    let provision: Provision =
        Box::new(move |length, tag| shared::provision(&app, SHARED_SLOTS, length, tag));
    let session = blocking(move || Session::start(request, Some(provision))).await??;
    let ticket = session.ticket().clone();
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
