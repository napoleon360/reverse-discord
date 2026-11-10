//! Adaptive jitter buffer, 20–60 ms, start at the minimum.
pub struct JitterBuffer {
    pub target_ms: u32,
}

impl Default for JitterBuffer {
    fn default() -> Self {
        Self { target_ms: 20 }
    }
}
