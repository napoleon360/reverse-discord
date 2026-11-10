//! Voice activity detection for mute-when-silent (MVP).
pub fn is_speaking(rms: f32) -> bool {
    rms > 0.02
}
