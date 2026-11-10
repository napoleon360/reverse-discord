//! cpal capture with small buffers (WASAPI exclusive / ALSA low-latency) — phase 3.
pub fn target_buffer_frames() -> usize {
    128
}
