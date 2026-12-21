use nnnoiseless::DenoiseState;
use std::cell::RefCell;

pub const FRAME_SIZE: usize = DenoiseState::FRAME_SIZE;
pub const SAMPLE_RATE: u32 = 48_000;
pub const MAX_STATES: usize = 8;
const PCM_SCALE: f32 = 32_768.0;
pub struct Denoiser {
    state: Box<DenoiseState<'static>>,
    input: [f32; FRAME_SIZE],
    output: [f32; FRAME_SIZE],
    scaled: [f32; FRAME_SIZE],
    frames: u64,
}

impl Default for Denoiser {
    fn default() -> Self {
        Self::new()
    }
}

impl Denoiser {
    pub fn new() -> Self {
        Self {
            state: DenoiseState::new(),
            input: [0.0; FRAME_SIZE],
            output: [0.0; FRAME_SIZE],
            scaled: [0.0; FRAME_SIZE],
            frames: 0,
        }
    }

    pub fn input_mut(&mut self) -> &mut [f32; FRAME_SIZE] {
        &mut self.input
    }

    pub fn output(&self) -> &[f32; FRAME_SIZE] {
        &self.output
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    pub fn process(&mut self) -> f32 {
        for (scaled, sample) in self.scaled.iter_mut().zip(self.input.iter()) {
            *scaled = if sample.is_finite() {
                sample.clamp(-1.0, 1.0) * PCM_SCALE
            } else {
                0.0
            };
        }
        let voice = self
            .state
            .process_frame(&mut self.output[..], &self.scaled[..]);
        self.frames += 1;
        if self.frames == 1 {
            self.output.fill(0.0);
        } else {
            for sample in self.output.iter_mut() {
                *sample = (*sample / PCM_SCALE).clamp(-1.0, 1.0);
            }
        }
        if voice.is_finite() {
            voice.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

pub struct Slots {
    entries: Vec<Option<Box<Denoiser>>>,
}

impl Default for Slots {
    fn default() -> Self {
        Self::new()
    }
}

impl Slots {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn create(&mut self) -> u32 {
        if let Some(index) = self.entries.iter().position(Option::is_none) {
            self.entries[index] = Some(Box::new(Denoiser::new()));
            return handle_of(index);
        }
        if self.entries.len() >= MAX_STATES {
            return 0;
        }
        self.entries.push(Some(Box::new(Denoiser::new())));
        handle_of(self.entries.len() - 1)
    }

    pub fn get(&mut self, handle: u32) -> Option<&mut Denoiser> {
        let index = usize::try_from(handle).ok()?.checked_sub(1)?;
        self.entries.get_mut(index)?.as_deref_mut()
    }

    pub fn free(&mut self, handle: u32) -> bool {
        let Some(index) = usize::try_from(handle)
            .ok()
            .and_then(|value| value.checked_sub(1))
        else {
            return false;
        };
        match self.entries.get_mut(index) {
            Some(slot @ Some(_)) => {
                *slot = None;
                true
            }
            _ => false,
        }
    }

    pub fn live(&self) -> usize {
        self.entries.iter().filter(|entry| entry.is_some()).count()
    }
}

fn handle_of(index: usize) -> u32 {
    u32::try_from(index + 1).unwrap_or(0)
}

thread_local! {
    static SLOTS: RefCell<Slots> = const { RefCell::new(Slots::new()) };
}

fn with_slot<T>(handle: u32, fallback: T, act: impl FnOnce(&mut Denoiser) -> T) -> T {
    SLOTS.with(|slots| match slots.borrow_mut().get(handle) {
        Some(denoiser) => act(denoiser),
        None => fallback,
    })
}

#[no_mangle]
pub extern "C" fn rcord_denoise_frame_size() -> u32 {
    FRAME_SIZE as u32
}

#[no_mangle]
pub extern "C" fn rcord_denoise_sample_rate() -> u32 {
    SAMPLE_RATE
}

#[no_mangle]
pub extern "C" fn rcord_denoise_create() -> u32 {
    SLOTS.with(|slots| slots.borrow_mut().create())
}

#[no_mangle]
pub extern "C" fn rcord_denoise_input(handle: u32) -> usize {
    with_slot(handle, 0, |denoiser| denoiser.input.as_mut_ptr() as usize)
}

#[no_mangle]
pub extern "C" fn rcord_denoise_output(handle: u32) -> usize {
    with_slot(handle, 0, |denoiser| denoiser.output.as_ptr() as usize)
}

#[no_mangle]
pub extern "C" fn rcord_denoise_process(handle: u32) -> f32 {
    with_slot(handle, -1.0, Denoiser::process)
}

#[no_mangle]
pub extern "C" fn rcord_denoise_free(handle: u32) -> u32 {
    SLOTS.with(|slots| u32::from(slots.borrow_mut().free(handle)))
}

#[cfg(test)]
mod tests;
