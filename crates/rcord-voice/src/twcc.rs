use crate::bandwidth::{BandwidthEstimator, MAX_KBPS, MIN_KBPS};

#[cfg(test)]
mod feedback;

#[derive(Default)]
pub struct Downlink {
    #[cfg(test)]
    history: feedback::SendHistory,
    estimator: BandwidthEstimator,
    #[cfg(test)]
    reference: Option<feedback::ReferencePoint>,
    congestion_kbps: Option<u32>,
}

impl Downlink {
    pub fn estimate_kbps(&self) -> u32 {
        self.congestion_kbps
            .unwrap_or_else(|| self.estimator.estimate_kbps())
    }

    pub fn congestion_kbps(&self) -> Option<u32> {
        self.congestion_kbps
    }

    pub fn on_congestion_estimate(&mut self, kbps: Option<u32>) {
        self.congestion_kbps = kbps.map(|kbps| kbps.clamp(MIN_KBPS, MAX_KBPS));
    }

    pub fn on_receiver_report(&mut self, lost: u32, total: u32, rtt_ms: Option<u32>, now_ms: u64) {
        self.estimator.report_loss(lost, total, now_ms);
        if let Some(rtt_ms) = rtt_ms {
            self.estimator.observe_delay(rtt_ms / 2);
        }
    }
}
