//! TWCC (transport-wide congestion control) estimate (phase 4).

#[derive(Default)]
pub struct BandwidthEstimator {
    pub last_kbps: u32,
}

impl BandwidthEstimator {
    pub fn observe_delay(&mut self, delay_ms: u32) {
        if delay_ms > 80 {
            self.last_kbps = self.last_kbps.saturating_sub(200);
        }
    }
}
