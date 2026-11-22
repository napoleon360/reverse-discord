use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const AUDIO_BACKLOG: usize = 48;

#[derive(Debug, PartialEq, Eq)]
pub enum Outgoing {
    Audio(Vec<u8>),
    Video(Vec<u8>),
    Idle,
    Halted,
}

#[derive(Default)]
struct Outbox {
    video: Option<Vec<u8>>,
    spare: Option<Vec<u8>>,
    audio: VecDeque<Vec<u8>>,
    dropped_video: u64,
    dropped_audio: u64,
}

#[derive(Default)]
pub struct Link {
    halted: AtomicBool,
    outbox: Mutex<Outbox>,
    signal: Condvar,
}

impl Link {
    fn outbox(&self) -> MutexGuard<'_, Outbox> {
        self.outbox.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn halt(&self) {
        self.halted.store(true, Ordering::SeqCst);
        let _guard = self.outbox();
        self.signal.notify_all();
    }

    pub fn halted(&self) -> bool {
        self.halted.load(Ordering::SeqCst)
    }

    pub fn take_spare(&self) -> Vec<u8> {
        self.outbox().spare.take().unwrap_or_default()
    }

    pub fn offer_video(&self, frame: Vec<u8>) {
        let mut outbox = self.outbox();
        if let Some(replaced) = outbox.video.replace(frame) {
            outbox.dropped_video += 1;
            outbox.spare = Some(replaced);
        }
        self.signal.notify_all();
    }

    pub fn offer_audio(&self, packet: Vec<u8>) {
        let mut outbox = self.outbox();
        while outbox.audio.len() >= AUDIO_BACKLOG {
            outbox.audio.pop_front();
            outbox.dropped_audio += 1;
        }
        outbox.audio.push_back(packet);
        self.signal.notify_all();
    }

    pub fn dropped(&self) -> (u64, u64) {
        let outbox = self.outbox();
        (outbox.dropped_video, outbox.dropped_audio)
    }

    pub fn next(&self, wait: Duration) -> Outgoing {
        let deadline = Instant::now() + wait;
        let mut outbox = self.outbox();
        loop {
            if self.halted() {
                return Outgoing::Halted;
            }
            if let Some(packet) = outbox.audio.pop_front() {
                return Outgoing::Audio(packet);
            }
            if let Some(frame) = outbox.video.take() {
                return Outgoing::Video(frame);
            }
            let now = Instant::now();
            if now >= deadline {
                return Outgoing::Idle;
            }
            outbox = self
                .signal
                .wait_timeout(outbox, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }

    pub fn sleep(&self, duration: Duration) -> bool {
        let deadline = Instant::now() + duration;
        let mut outbox = self.outbox();
        loop {
            if self.halted() {
                return false;
            }
            let now = Instant::now();
            if now >= deadline {
                return true;
            }
            outbox = self
                .signal
                .wait_timeout(outbox, deadline - now)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
    }
}
