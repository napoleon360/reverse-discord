use super::platform;
use super::MAIN_WINDOW;
use crate::attenuation::{Attenuator, JOURNAL_FILE, RAMP_TICK};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;
use tauri::{AppHandle, Manager, State, WebviewWindow};

enum Command {
    Update { engaged: bool, amount: f32 },
    Release,
    Shutdown,
}

pub struct Attenuation {
    blocked: Arc<AtomicBool>,
    sender: Mutex<Option<Sender<Command>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

fn run(path: Option<PathBuf>, commands: std::sync::mpsc::Receiver<Command>, blocked: &AtomicBool) {
    let Some(mixer) = platform::audio().mixer() else {
        return;
    };
    let mut attenuator = Attenuator::new(mixer, std::process::id(), path);
    let recovered = attenuator.recover(Instant::now());
    if recovered > 0 {
        tracing::info!(
            recovered,
            "restored application volumes left lowered by a previous run"
        );
    }
    let mut last = Instant::now();
    loop {
        blocked.store(attenuator.blocked(), Ordering::Relaxed);
        let received = match attenuator.next_wait() {
            Some(timeout) => commands.recv_timeout(timeout),
            None => commands.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let now = Instant::now();
        match received {
            Ok(Command::Update { engaged, amount }) => attenuator.update(engaged, amount, now),
            Ok(Command::Release) => {
                attenuator.restore(now);
                last = now;
                continue;
            }
            Ok(Command::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                attenuator.restore(now);
                return;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        let elapsed = now.saturating_duration_since(last).min(RAMP_TICK);
        last = now;
        if let Err(error) = attenuator.tick(now, elapsed) {
            tracing::debug!(%error, "application volume attenuation step failed");
        }
    }
}

impl Attenuation {
    pub fn start(app: &AppHandle) -> Self {
        let path = app
            .path()
            .app_config_dir()
            .ok()
            .map(|dir| dir.join(JOURNAL_FILE));
        let (sender, receiver) = channel();
        let blocked = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&blocked);
        let worker = std::thread::Builder::new()
            .name("rcord-attenuation".to_string())
            .spawn(move || run(path, receiver, &flag))
            .ok();
        Self {
            blocked,
            sender: Mutex::new(worker.as_ref().map(|_| sender)),
            worker: Mutex::new(worker),
        }
    }

    fn send(&self, command: Command) -> bool {
        super::lock(&self.sender)
            .as_ref()
            .is_some_and(|sender| sender.send(command).is_ok())
    }

    pub fn shutdown(&self) {
        self.send(Command::Shutdown);
        super::lock(&self.sender).take();
        if let Some(worker) = super::lock(&self.worker).take() {
            let _ = worker.join();
        }
    }
}

pub fn main_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == MAIN_WINDOW {
        Ok(())
    } else {
        Err("this command is reserved to the main window".to_string())
    }
}

#[tauri::command]
pub fn set_attenuation(
    window: WebviewWindow,
    state: State<'_, Attenuation>,
    engaged: bool,
    amount: u8,
) -> Result<bool, String> {
    main_only(&window)?;
    let sent = state.send(Command::Update {
        engaged,
        amount: f32::from(amount.min(100)) / 100.0,
    });
    Ok(sent && !state.blocked.load(Ordering::Relaxed))
}

#[tauri::command]
pub fn release_attenuation(
    window: WebviewWindow,
    state: State<'_, Attenuation>,
) -> Result<bool, String> {
    main_only(&window)?;
    Ok(state.send(Command::Release))
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct FormFactorEntry {
    pub name: String,
    pub flow: &'static str,
    pub factor: &'static str,
}

#[tauri::command]
pub async fn audio_form_factors(window: WebviewWindow) -> Result<Vec<FormFactorEntry>, String> {
    main_only(&window)?;
    tauri::async_runtime::spawn_blocking(|| platform::audio().form_factors())
        .await
        .map_err(|error| error.to_string())
}
