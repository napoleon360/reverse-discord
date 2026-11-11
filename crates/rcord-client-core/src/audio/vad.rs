pub const DEFAULT_OPEN_THRESHOLD: f32 = 0.02;
pub const DEFAULT_CLOSE_THRESHOLD: f32 = 0.01;
pub const DEFAULT_HANGOVER_FRAMES: u32 = 10;

pub fn rms(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let energy: f64 = samples
        .iter()
        .map(|sample| f64::from(*sample) * f64::from(*sample))
        .sum();
    (energy / samples.len() as f64).sqrt() as f32
}

pub fn rms_i16(samples: &[i16]) -> f32 {
    if samples.is_empty() {
        return 0.0;
    }
    let energy: f64 = samples
        .iter()
        .map(|sample| {
            let normalized = f64::from(*sample) / 32_768.0;
            normalized * normalized
        })
        .sum();
    (energy / samples.len() as f64).sqrt() as f32
}

pub fn is_speaking(rms: f32) -> bool {
    rms > DEFAULT_OPEN_THRESHOLD
}

#[derive(Clone, Debug)]
pub struct VoiceDetector {
    open_threshold: f32,
    close_threshold: f32,
    hangover_frames: u32,
    remaining: u32,
    speaking: bool,
}

impl Default for VoiceDetector {
    fn default() -> Self {
        Self::new(
            DEFAULT_OPEN_THRESHOLD,
            DEFAULT_CLOSE_THRESHOLD,
            DEFAULT_HANGOVER_FRAMES,
        )
    }
}

impl VoiceDetector {
    pub fn new(open_threshold: f32, close_threshold: f32, hangover_frames: u32) -> Self {
        Self {
            open_threshold,
            close_threshold: close_threshold.min(open_threshold),
            hangover_frames,
            remaining: 0,
            speaking: false,
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.speaking
    }

    pub fn update(&mut self, level: f32) -> bool {
        let sustained = self.speaking && level >= self.close_threshold;
        if level >= self.open_threshold || sustained {
            self.speaking = true;
            self.remaining = self.hangover_frames;
        } else if self.speaking {
            if self.remaining == 0 {
                self.speaking = false;
            } else {
                self.remaining -= 1;
            }
        }
        self.speaking
    }

    pub fn process(&mut self, frame: &[f32]) -> bool {
        self.update(rms(frame))
    }

    pub fn reset(&mut self) {
        self.remaining = 0;
        self.speaking = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_rms() {
        assert_eq!(rms(&[]), 0.0);
        assert!((rms(&[0.5; 480]) - 0.5).abs() < 1e-6);
        assert!((rms(&[0.3, -0.3, 0.3, -0.3]) - 0.3).abs() < 1e-6);
        assert_eq!(rms_i16(&[]), 0.0);
        assert!((rms_i16(&[16_384; 960]) - 0.5).abs() < 1e-6);
        assert!(is_speaking(0.05));
        assert!(!is_speaking(0.01));
    }

    #[test]
    fn opens_on_threshold_and_holds_before_closing() {
        let mut detector = VoiceDetector::new(0.02, 0.01, 3);
        assert!(!detector.update(0.015));
        assert!(detector.update(0.03));
        assert!(detector.update(0.015));
        assert!(detector.update(0.0));
        assert!(detector.update(0.0));
        assert!(detector.update(0.0));
        assert!(!detector.update(0.0));
        assert!(!detector.update(0.015));
        assert!(!detector.is_speaking());
    }

    #[test]
    fn speech_during_hangover_keeps_the_gate_open() {
        let mut detector = VoiceDetector::new(0.02, 0.01, 2);
        assert!(detector.process(&[0.1; 480]));
        assert!(detector.process(&[0.0; 480]));
        assert!(detector.process(&[0.1; 480]));
        assert!(detector.process(&[0.0; 480]));
        assert!(detector.process(&[0.0; 480]));
        assert!(!detector.process(&[0.0; 480]));
        detector.update(1.0);
        detector.reset();
        assert!(!detector.is_speaking());
    }
}
