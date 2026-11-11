use super::vad::rms;
use std::f32::consts::PI;

const MIN_GAIN: f32 = 0.1;
const ATTACK: f32 = 0.5;
const RELEASE: f32 = 0.05;

#[derive(Clone, Debug)]
pub struct HighPass {
    alpha: f32,
    previous_input: f32,
    previous_output: f32,
}

impl HighPass {
    pub fn new(cutoff_hz: f32, sample_rate: f32) -> Self {
        let rc = 1.0 / (2.0 * PI * cutoff_hz.max(1.0));
        let dt = 1.0 / sample_rate.max(1.0);
        Self {
            alpha: rc / (rc + dt),
            previous_input: 0.0,
            previous_output: 0.0,
        }
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        for sample in samples {
            let output = self.alpha * (self.previous_output + *sample - self.previous_input);
            self.previous_input = *sample;
            self.previous_output = output;
            *sample = output;
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Compressor {
    pub threshold: f32,
    pub ratio: f32,
}

impl Default for Compressor {
    fn default() -> Self {
        Self {
            threshold: 0.5,
            ratio: 4.0,
        }
    }
}

impl Compressor {
    pub fn apply(&self, sample: f32) -> f32 {
        let magnitude = sample.abs();
        if magnitude <= self.threshold {
            return sample;
        }
        let compressed = self.threshold + (magnitude - self.threshold) / self.ratio.max(1.0);
        compressed.min(1.0).copysign(sample)
    }

    pub fn process(&self, samples: &mut [f32]) {
        for sample in samples {
            *sample = self.apply(*sample);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Agc {
    target_rms: f32,
    max_gain: f32,
    noise_floor: f32,
    gain: f32,
}

impl Default for Agc {
    fn default() -> Self {
        Self::new(0.1, 8.0)
    }
}

impl Agc {
    pub fn new(target_rms: f32, max_gain: f32) -> Self {
        Self {
            target_rms,
            max_gain: max_gain.max(MIN_GAIN),
            noise_floor: 0.003,
            gain: 1.0,
        }
    }

    pub fn gain(&self) -> f32 {
        self.gain
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        let level = rms(samples);
        if level > self.noise_floor {
            let desired = (self.target_rms / level).clamp(MIN_GAIN, self.max_gain);
            let rate = if desired < self.gain { ATTACK } else { RELEASE };
            self.gain += (desired - self.gain) * rate;
        }
        for sample in samples {
            *sample *= self.gain;
        }
    }
}

#[derive(Clone, Debug)]
pub struct Denoiser {
    high_pass: HighPass,
    agc: Agc,
    compressor: Compressor,
}

impl Denoiser {
    pub fn new(sample_rate: f32) -> Self {
        Self {
            high_pass: HighPass::new(100.0, sample_rate),
            agc: Agc::default(),
            compressor: Compressor::default(),
        }
    }

    pub fn gain(&self) -> f32 {
        self.agc.gain()
    }

    pub fn process(&mut self, samples: &mut [f32]) {
        self.high_pass.process(samples);
        self.agc.process(samples);
        self.compressor.process(samples);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(frequency: f32, amplitude: f32, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|index| amplitude * (2.0 * PI * frequency * index as f32 / 48_000.0).sin())
            .collect()
    }

    #[test]
    fn high_pass_removes_dc_and_keeps_speech_band() {
        let mut filter = HighPass::new(100.0, 48_000.0);
        let mut constant = vec![0.5f32; 4_800];
        filter.process(&mut constant);
        assert!(constant[4_799].abs() < 1e-3);

        let mut filter = HighPass::new(100.0, 48_000.0);
        let input = sine(1_000.0, 0.5, 4_800);
        let mut output = input.clone();
        filter.process(&mut output);
        let ratio = rms(&output[480..]) / rms(&input[480..]);
        assert!(ratio > 0.95 && ratio < 1.02, "{ratio}");
    }

    #[test]
    fn compressor_only_reduces_peaks() {
        let compressor = Compressor::default();
        assert_eq!(compressor.apply(0.25), 0.25);
        assert_eq!(compressor.apply(-0.5), -0.5);
        assert!((compressor.apply(0.9) - 0.6).abs() < 1e-6);
        assert!((compressor.apply(-0.9) + 0.6).abs() < 1e-6);
        assert!(compressor.apply(10.0) <= 1.0);
        let mut frame = [0.1, 0.9, -0.9];
        compressor.process(&mut frame);
        assert!((frame[1] - 0.6).abs() < 1e-6 && (frame[2] + 0.6).abs() < 1e-6);
    }

    #[test]
    fn agc_raises_quiet_speech_and_lowers_loud_speech() {
        let mut agc = Agc::new(0.1, 8.0);
        let mut last = Vec::new();
        for _ in 0..200 {
            last = sine(440.0, 0.02, 960);
            agc.process(&mut last);
        }
        assert!(agc.gain() > 6.5 && agc.gain() <= 8.0, "{}", agc.gain());
        assert!(rms(&last) > 0.09);

        let mut agc = Agc::new(0.1, 8.0);
        for _ in 0..20 {
            let mut frame = sine(440.0, 0.9, 960);
            agc.process(&mut frame);
        }
        assert!(agc.gain() < 0.25, "{}", agc.gain());

        let mut agc = Agc::default();
        let mut silence = [0.0001f32; 960];
        agc.process(&mut silence);
        assert_eq!(agc.gain(), 1.0);
    }

    #[test]
    fn denoiser_keeps_output_bounded() {
        let mut denoiser = Denoiser::new(48_000.0);
        for _ in 0..50 {
            let mut frame = sine(300.0, 1.0, 960);
            denoiser.process(&mut frame);
            assert!(frame.iter().all(|sample| sample.abs() <= 1.0));
        }
        assert!(denoiser.gain() < 1.0);
    }
}
