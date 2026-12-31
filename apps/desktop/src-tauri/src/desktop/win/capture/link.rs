use super::frame::{shared_header, HEADER_LEN};
use super::timing::Meters;
use crate::desktop::capture::CaptureReport;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const AUDIO_BACKLOG: usize = 48;
pub const CREDIT_WINDOW: u32 = 2;
pub const SPARES_KEPT: usize = 3;
pub const SHARED_SLOTS: usize = CREDIT_WINDOW as usize + 1;

#[derive(Debug, PartialEq, Eq)]
pub enum Outgoing {
    Audio(Vec<u8>),
    Video(Vec<u8>),
    Shared([u8; HEADER_LEN]),
    Idle,
    Halted,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SlotMemory {
    pub address: usize,
    pub length: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotState {
    Free,
    Writing,
    Pending([u8; HEADER_LEN]),
    InFlight,
}

pub struct Claim {
    pub slot: usize,
    memory: SlotMemory,
}

impl Claim {
    pub fn bytes(&mut self, length: usize) -> &mut [u8] {
        unsafe {
            std::slice::from_raw_parts_mut(
                self.memory.address as *mut u8,
                length.min(self.memory.length),
            )
        }
    }
}

#[derive(Default)]
struct Outbox {
    video: Option<Vec<u8>>,
    spares: Vec<Vec<u8>>,
    audio: VecDeque<Vec<u8>>,
    slots: Vec<(SlotMemory, SlotState)>,
    in_flight: u32,
    dropped_video: u64,
    dropped_audio: u64,
}

impl Outbox {
    fn keep(&mut self, buffer: Vec<u8>) {
        if self.spares.len() < SPARES_KEPT {
            self.spares.push(buffer);
        }
    }

    fn drop_pending_slots(&mut self, except: Option<usize>) {
        let mut dropped = 0;
        for (index, (_, state)) in self.slots.iter_mut().enumerate() {
            if Some(index) != except && matches!(state, SlotState::Pending(_)) {
                *state = SlotState::Free;
                dropped += 1;
            }
        }
        self.dropped_video += dropped;
    }
}

pub struct Link {
    halted: AtomicBool,
    outbox: Mutex<Outbox>,
    signal: Condvar,
    meters: Mutex<Meters>,
    started: Instant,
}

impl Default for Link {
    fn default() -> Link {
        Link::with_slots(Vec::new())
    }
}

impl Link {
    pub fn with_slots(memory: Vec<SlotMemory>) -> Link {
        Link {
            halted: AtomicBool::new(false),
            outbox: Mutex::new(Outbox {
                slots: memory
                    .into_iter()
                    .map(|slot| (slot, SlotState::Free))
                    .collect(),
                ..Outbox::default()
            }),
            signal: Condvar::new(),
            meters: Mutex::new(Meters::default()),
            started: Instant::now(),
        }
    }

    fn outbox(&self) -> MutexGuard<'_, Outbox> {
        self.outbox.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn measure(&self, change: impl FnOnce(&mut Meters)) {
        change(&mut self.meters.lock().unwrap_or_else(PoisonError::into_inner));
    }

    pub fn report(&self) -> CaptureReport {
        let superseded = self.outbox().dropped_video;
        self.meters
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .report(self.started.elapsed(), superseded)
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
        self.outbox().spares.pop().unwrap_or_default()
    }

    pub fn recycle(&self, buffer: Vec<u8>) {
        self.outbox().keep(buffer);
    }

    pub fn offer_video(&self, frame: Vec<u8>) {
        let mut outbox = self.outbox();
        outbox.drop_pending_slots(None);
        if let Some(replaced) = outbox.video.replace(frame) {
            outbox.dropped_video += 1;
            outbox.keep(replaced);
        }
        self.signal.notify_all();
    }

    pub fn claim_slot(&self, length: usize) -> Option<Claim> {
        let mut outbox = self.outbox();
        let pick = |wanted: fn(&SlotState) -> bool, slots: &[(SlotMemory, SlotState)]| {
            slots
                .iter()
                .position(|(memory, state)| memory.length >= length && wanted(state))
        };
        let slot = pick(|state| *state == SlotState::Free, &outbox.slots).or_else(|| {
            pick(
                |state| matches!(state, SlotState::Pending(_)),
                &outbox.slots,
            )
        })?;
        if matches!(outbox.slots[slot].1, SlotState::Pending(_)) {
            outbox.dropped_video += 1;
        }
        outbox.slots[slot].1 = SlotState::Writing;
        Some(Claim {
            slot,
            memory: outbox.slots[slot].0,
        })
    }

    pub fn offer_slot(&self, claim: Claim, header: [u8; HEADER_LEN]) {
        let mut outbox = self.outbox();
        outbox.drop_pending_slots(Some(claim.slot));
        if let Some(replaced) = outbox.video.take() {
            outbox.dropped_video += 1;
            outbox.keep(replaced);
        }
        outbox.slots[claim.slot].1 = SlotState::Pending(shared_header(header, claim.slot));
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

    pub fn acknowledge(&self, slot: Option<usize>) {
        let mut outbox = self.outbox();
        outbox.in_flight = outbox.in_flight.saturating_sub(1);
        if let Some((_, state)) = slot.and_then(|index| outbox.slots.get_mut(index)) {
            if *state == SlotState::InFlight {
                *state = SlotState::Free;
            }
        }
        self.signal.notify_all();
    }

    pub fn dropped(&self) -> (u64, u64) {
        let outbox = self.outbox();
        (outbox.dropped_video, outbox.dropped_audio)
    }

    pub fn shared_slots(&self) -> usize {
        self.outbox().slots.len()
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
            if outbox.in_flight < CREDIT_WINDOW {
                if let Some(frame) = outbox.video.take() {
                    outbox.in_flight += 1;
                    return Outgoing::Video(frame);
                }
                let pending = outbox.slots.iter_mut().find_map(|(_, state)| match *state {
                    SlotState::Pending(header) => {
                        *state = SlotState::InFlight;
                        Some(header)
                    }
                    _ => None,
                });
                if let Some(header) = pending {
                    outbox.in_flight += 1;
                    return Outgoing::Shared(header);
                }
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
