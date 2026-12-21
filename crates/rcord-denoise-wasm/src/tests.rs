use super::*;
use sha2::{Digest, Sha256};

const MODULE: &[u8] = include_bytes!("../../../apps/desktop/ui/src/lib/audio/rcord-denoise.wasm");
const DIGEST: &str =
    include_str!("../../../apps/desktop/ui/src/lib/audio/rcord-denoise.wasm.sha256");

fn noise(length: usize, amplitude: f32, seed: &mut u64) -> Vec<f32> {
    (0..length)
        .map(|_| {
            *seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            let unit = ((*seed >> 33) as f32) / (u32::MAX >> 1) as f32;
            (unit * 2.0 - 1.0) * amplitude
        })
        .collect()
}

fn run(denoiser: &mut Denoiser, signal: &[f32]) -> Vec<f32> {
    let mut output = Vec::with_capacity(signal.len());
    for frame in signal.as_chunks::<FRAME_SIZE>().0 {
        denoiser.input_mut().copy_from_slice(frame);
        denoiser.process();
        output.extend_from_slice(denoiser.output());
    }
    output
}

fn rms(samples: &[f32]) -> f32 {
    (samples.iter().map(|value| value * value).sum::<f32>() / samples.len() as f32).sqrt()
}

#[test]
fn frames_hold_480_samples_at_48_khz_and_the_first_one_is_silent() {
    assert_eq!(FRAME_SIZE, 480);
    assert_eq!(rcord_denoise_frame_size(), 480);
    assert_eq!(rcord_denoise_sample_rate(), 48_000);
    let mut denoiser = Denoiser::new();
    let mut seed = 7;
    let loud = noise(FRAME_SIZE * 3, 0.8, &mut seed);
    denoiser.input_mut().copy_from_slice(&loud[..FRAME_SIZE]);
    let voice = denoiser.process();
    assert!((0.0..=1.0).contains(&voice));
    assert!(denoiser.output().iter().all(|sample| *sample == 0.0));
    denoiser
        .input_mut()
        .copy_from_slice(&loud[FRAME_SIZE..FRAME_SIZE * 2]);
    denoiser.process();
    assert!(denoiser
        .output()
        .iter()
        .all(|sample| (-1.0..=1.0).contains(sample)));
    assert_eq!(denoiser.frames(), 2);
}

#[test]
fn broken_samples_are_clamped_instead_of_poisoning_the_state() {
    let mut denoiser = Denoiser::new();
    for round in 0..4 {
        let frame = denoiser.input_mut();
        for (index, sample) in frame.iter_mut().enumerate() {
            *sample = match index % 4 {
                0 => f32::NAN,
                1 => f32::INFINITY,
                2 => 40.0,
                _ => -40.0 * round as f32,
            };
        }
        let voice = denoiser.process();
        assert!(voice.is_finite() && (0.0..=1.0).contains(&voice));
        assert!(denoiser.output().iter().all(|sample| sample.is_finite()));
    }
}

#[test]
fn steady_coloured_hiss_loses_more_than_twelve_decibels() {
    let mut denoiser = Denoiser::new();
    let mut seed = 11;
    let mut smoothed = 0.0;
    let hiss: Vec<f32> = noise(48_000 * 2, 0.2, &mut seed)
        .into_iter()
        .map(|sample| {
            smoothed = 0.9 * smoothed + 0.1 * sample;
            smoothed
        })
        .collect();
    let cleaned = run(&mut denoiser, &hiss);
    let ratio = rms(&cleaned[48_000..]) / rms(&hiss[48_000..]);
    assert!(20.0 * ratio.log10() < -12.0, "{ratio}");
}

#[test]
fn states_are_handed_out_as_bounded_handles_and_released() {
    let mut slots = Slots::new();
    let handles: Vec<u32> = (0..MAX_STATES).map(|_| slots.create()).collect();
    assert_eq!(handles, (1..=MAX_STATES as u32).collect::<Vec<_>>());
    assert_eq!(slots.create(), 0);
    assert_eq!(slots.live(), MAX_STATES);
    assert!(slots.get(0).is_none());
    assert!(slots.get(MAX_STATES as u32 + 1).is_none());
    assert!(slots.free(3));
    assert!(!slots.free(3));
    assert!(!slots.free(0));
    assert!(slots.get(3).is_none());
    assert_eq!(slots.create(), 3);
    assert_eq!(slots.live(), MAX_STATES);
}

#[test]
fn exported_functions_refuse_unknown_handles() {
    assert_eq!(rcord_denoise_process(999), -1.0);
    assert_eq!(rcord_denoise_input(999), 0);
    assert_eq!(rcord_denoise_output(999), 0);
    assert_eq!(rcord_denoise_free(999), 0);
    let handle = rcord_denoise_create();
    assert_ne!(handle, 0);
    assert_ne!(rcord_denoise_input(handle), 0);
    assert_ne!(rcord_denoise_output(handle), rcord_denoise_input(handle));
    assert!((0.0..=1.0).contains(&rcord_denoise_process(handle)));
    assert_eq!(rcord_denoise_free(handle), 1);
    assert_eq!(rcord_denoise_process(handle), -1.0);
}

#[test]
fn the_committed_module_matches_its_recorded_fingerprint() {
    let recorded = DIGEST.split_whitespace().next().expect("recorded digest");
    assert_eq!(recorded.len(), 64);
    let computed: String = Sha256::digest(MODULE)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(computed, recorded);
    assert_eq!(&MODULE[..4], b"\0asm");
    for name in [
        "rcord_denoise_create",
        "rcord_denoise_input",
        "rcord_denoise_output",
        "rcord_denoise_process",
        "rcord_denoise_free",
    ] {
        assert!(
            MODULE
                .windows(name.len())
                .any(|window| window == name.as_bytes()),
            "{name}"
        );
    }
}
