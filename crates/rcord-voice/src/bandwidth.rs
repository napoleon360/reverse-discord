pub const MIN_KBPS: u32 = 64;
pub const MAX_KBPS: u32 = 20_000;
pub const START_KBPS: u32 = 1_000;

const HIGH_DELAY_MS: u32 = 80;
const DELAY_STEP_KBPS: u32 = 200;
const QUEUE_SMOOTHING: f64 = 0.2;
const OVERUSE_QUEUE_MS: f64 = 25.0;
const DRAIN_QUEUE_MS: f64 = 5.0;
const DECREASE_FACTOR: f64 = 0.85;
const DECREASE_HOLD_MS: u64 = 300;
const INCREASE_PER_SECOND: f64 = 1.08;
const INCREASE_INTERVAL_MS: u64 = 100;
const MAX_INCREASE_SPAN_MS: u64 = 1_000;
const RATE_WINDOW_MS: u64 = 500;
const RATE_HEADROOM: f64 = 1.5;
const HEADROOM_MARGIN_KBPS: f64 = 10.0;
const LOSS_FREE_GROWTH: f64 = 1.05;
const HIGH_LOSS: f64 = 0.10;
const LOW_LOSS: f64 = 0.02;
const BASE_WINDOW_MS: u64 = 30_000;
const LOSS_REPORT_INTERVAL_MS: u64 = 1_000;
const LOSS_REPORT_MIN_PACKETS: u32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BandwidthUsage {
    Normal,
    Overuse,
    Underuse,
}

#[derive(Clone, Copy, Debug)]
pub struct PacketFeedback {
    pub send_time_ms: u64,
    pub arrival_time_ms: u64,
    pub size_bytes: u32,
}

pub struct BandwidthEstimator {
    pub last_kbps: u32,
    base_window_start_ms: Option<u64>,
    base_current_ms: Option<i64>,
    base_previous_ms: Option<i64>,
    queue_delay_ms: f64,
    usage: BandwidthUsage,
    window_start_ms: Option<u64>,
    window_bytes: u64,
    received_kbps: Option<u32>,
    last_increase_ms: Option<u64>,
    last_decrease_ms: Option<u64>,
    loss_reported_ms: Option<u64>,
    pending_lost: u32,
    pending_total: u32,
}

impl Default for BandwidthEstimator {
    fn default() -> Self {
        Self::new(START_KBPS)
    }
}

impl BandwidthEstimator {
    pub fn new(start_kbps: u32) -> Self {
        Self {
            last_kbps: start_kbps.clamp(MIN_KBPS, MAX_KBPS),
            base_window_start_ms: None,
            base_current_ms: None,
            base_previous_ms: None,
            queue_delay_ms: 0.0,
            usage: BandwidthUsage::Normal,
            window_start_ms: None,
            window_bytes: 0,
            received_kbps: None,
            last_increase_ms: None,
            last_decrease_ms: None,
            loss_reported_ms: None,
            pending_lost: 0,
            pending_total: 0,
        }
    }

    pub fn estimate_kbps(&self) -> u32 {
        self.last_kbps
    }

    pub fn usage(&self) -> BandwidthUsage {
        self.usage
    }

    pub fn received_kbps(&self) -> Option<u32> {
        self.received_kbps
    }

    pub fn queue_delay_ms(&self) -> f64 {
        self.queue_delay_ms
    }

    fn set_estimate(&mut self, kbps: f64) {
        let bounded = kbps.clamp(f64::from(MIN_KBPS), f64::from(MAX_KBPS));
        self.last_kbps = bounded.round() as u32;
    }

    pub fn observe_delay(&mut self, delay_ms: u32) {
        if delay_ms > HIGH_DELAY_MS {
            self.last_kbps = self.last_kbps.saturating_sub(DELAY_STEP_KBPS).max(MIN_KBPS);
        }
    }

    pub fn observe_loss(&mut self, lost: u32, total: u32) {
        if total == 0 {
            return;
        }
        let fraction = f64::from(lost.min(total)) / f64::from(total);
        let current = f64::from(self.last_kbps);
        if fraction > HIGH_LOSS {
            self.set_estimate(current * (1.0 - 0.5 * fraction));
        } else if fraction < LOW_LOSS && self.usage == BandwidthUsage::Normal {
            self.set_estimate(self.within_headroom(current * LOSS_FREE_GROWTH, current));
        }
    }

    fn within_headroom(&self, target: f64, current: f64) -> f64 {
        match self.received_kbps {
            Some(received) => {
                let ceiling = f64::from(received) * RATE_HEADROOM + HEADROOM_MARGIN_KBPS;
                target.min(ceiling.max(current))
            }
            None => target,
        }
    }

    pub fn report_loss(&mut self, lost: u32, total: u32, now_ms: u64) {
        self.pending_lost = self.pending_lost.saturating_add(lost.min(total));
        self.pending_total = self.pending_total.saturating_add(total);
        let due = self
            .loss_reported_ms
            .is_none_or(|at| now_ms.saturating_sub(at) >= LOSS_REPORT_INTERVAL_MS);
        if due && self.pending_total >= LOSS_REPORT_MIN_PACKETS {
            self.observe_loss(self.pending_lost, self.pending_total);
            self.loss_reported_ms = Some(now_ms);
            self.pending_lost = 0;
            self.pending_total = 0;
        }
    }

    fn base_transit(&mut self, transit: i64, now_ms: u64) -> i64 {
        let start = *self.base_window_start_ms.get_or_insert(now_ms);
        if now_ms.saturating_sub(start) >= BASE_WINDOW_MS {
            self.base_previous_ms = self.base_current_ms.take();
            self.base_window_start_ms = Some(now_ms);
        }
        let current = self
            .base_current_ms
            .map_or(transit, |base| base.min(transit));
        self.base_current_ms = Some(current);
        self.base_previous_ms
            .map_or(current, |previous| previous.min(current))
    }

    fn track_rate(&mut self, feedback: PacketFeedback) {
        let start = *self.window_start_ms.get_or_insert(feedback.arrival_time_ms);
        self.window_bytes += u64::from(feedback.size_bytes);
        let elapsed = feedback.arrival_time_ms.saturating_sub(start);
        if elapsed >= RATE_WINDOW_MS {
            let kbps = self.window_bytes.saturating_mul(8) / elapsed;
            self.received_kbps = Some(kbps.min(u64::from(u32::MAX)) as u32);
            self.window_start_ms = Some(feedback.arrival_time_ms);
            self.window_bytes = 0;
        }
    }

    fn classify(&mut self, feedback: PacketFeedback) -> BandwidthUsage {
        let transit = feedback.arrival_time_ms as i64 - feedback.send_time_ms as i64;
        let base = self.base_transit(transit, feedback.arrival_time_ms);
        let previous = self.queue_delay_ms;
        let sample = (transit - base) as f64;
        self.queue_delay_ms = previous + (sample - previous) * QUEUE_SMOOTHING;
        if self.queue_delay_ms > OVERUSE_QUEUE_MS {
            BandwidthUsage::Overuse
        } else if self.queue_delay_ms > DRAIN_QUEUE_MS && self.queue_delay_ms < previous {
            BandwidthUsage::Underuse
        } else {
            BandwidthUsage::Normal
        }
    }

    pub fn observe_packet(&mut self, feedback: PacketFeedback) -> BandwidthUsage {
        self.track_rate(feedback);
        self.usage = self.classify(feedback);
        let now = feedback.arrival_time_ms;
        match self.usage {
            BandwidthUsage::Overuse => {
                let held = self
                    .last_decrease_ms
                    .is_some_and(|at| now.saturating_sub(at) < DECREASE_HOLD_MS);
                if !held {
                    let basis = self.received_kbps.unwrap_or(self.last_kbps);
                    let target = f64::from(basis.min(self.last_kbps)) * DECREASE_FACTOR;
                    self.set_estimate(target);
                    self.last_decrease_ms = Some(now);
                }
                self.last_increase_ms = Some(now);
            }
            BandwidthUsage::Normal => {
                let since = *self.last_increase_ms.get_or_insert(now);
                let span = now.saturating_sub(since);
                if span >= INCREASE_INTERVAL_MS {
                    let seconds = span.min(MAX_INCREASE_SPAN_MS) as f64 / 1000.0;
                    let current = f64::from(self.last_kbps);
                    let grown = current * INCREASE_PER_SECOND.powf(seconds);
                    let target = self.within_headroom(grown.max(current + 1.0), current);
                    self.set_estimate(target);
                    self.last_increase_ms = Some(now);
                }
            }
            BandwidthUsage::Underuse => {
                self.last_increase_ms = Some(now);
            }
        }
        self.usage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(
        estimator: &mut BandwidthEstimator,
        packets: u64,
        start_ms: u64,
        extra_delay_per_packet_ms: u64,
    ) -> BandwidthUsage {
        let mut usage = BandwidthUsage::Normal;
        for index in 0..packets {
            let send = start_ms + index * 20;
            usage = estimator.observe_packet(PacketFeedback {
                send_time_ms: send,
                arrival_time_ms: send + 30 + index * extra_delay_per_packet_ms,
                size_bytes: 1_250,
            });
        }
        usage
    }

    #[test]
    fn starts_from_bounded_defaults() {
        assert_eq!(BandwidthEstimator::default().estimate_kbps(), START_KBPS);
        assert_eq!(BandwidthEstimator::new(1).estimate_kbps(), MIN_KBPS);
        assert_eq!(BandwidthEstimator::new(u32::MAX).estimate_kbps(), MAX_KBPS);
    }

    #[test]
    fn stable_delay_lets_the_estimate_grow() {
        let mut estimator = BandwidthEstimator::new(300);
        let usage = feed(&mut estimator, 200, 0, 0);
        assert_eq!(usage, BandwidthUsage::Normal);
        assert_eq!(estimator.received_kbps(), Some(500));
        assert!(estimator.estimate_kbps() > 300);
        assert!(estimator.estimate_kbps() <= 760);
        assert!(estimator.queue_delay_ms() < 1.0);
    }

    #[test]
    fn growing_queue_triggers_a_decrease() {
        let mut estimator = BandwidthEstimator::new(2_000);
        feed(&mut estimator, 50, 0, 0);
        let before = estimator.estimate_kbps();
        let usage = feed(&mut estimator, 60, 1_000, 5);
        assert_eq!(usage, BandwidthUsage::Overuse);
        assert_eq!(estimator.usage(), BandwidthUsage::Overuse);
        assert!(estimator.estimate_kbps() < before);
        assert!(estimator.estimate_kbps() >= MIN_KBPS);
    }

    #[test]
    fn loss_and_delay_reports_adjust_the_estimate() {
        let mut estimator = BandwidthEstimator::new(1_000);
        estimator.observe_loss(20, 100);
        assert_eq!(estimator.estimate_kbps(), 900);
        estimator.observe_loss(0, 100);
        assert_eq!(estimator.estimate_kbps(), 945);
        estimator.observe_loss(5, 100);
        estimator.observe_loss(1, 0);
        assert_eq!(estimator.estimate_kbps(), 945);
        estimator.observe_delay(50);
        assert_eq!(estimator.estimate_kbps(), 945);
        estimator.observe_delay(120);
        assert_eq!(estimator.estimate_kbps(), 745);
        for _ in 0..10 {
            estimator.observe_delay(200);
        }
        assert_eq!(estimator.estimate_kbps(), MIN_KBPS);
    }

    #[test]
    fn loss_reports_are_batched_by_packet_count_and_interval() {
        let mut estimator = BandwidthEstimator::new(1_000);
        estimator.report_loss(5, 10, 0);
        assert_eq!(estimator.estimate_kbps(), 1_000);
        estimator.report_loss(5, 10, 10);
        assert_eq!(estimator.estimate_kbps(), 750);
        estimator.report_loss(30, 30, 500);
        assert_eq!(estimator.estimate_kbps(), 750);
        estimator.report_loss(0, 30, LOSS_REPORT_INTERVAL_MS + 10);
        assert_eq!(estimator.estimate_kbps(), 563);
        estimator.report_loss(0, 100, 2 * LOSS_REPORT_INTERVAL_MS + 10);
        assert_eq!(estimator.estimate_kbps(), 591);
        estimator.report_loss(9, 4, 3 * LOSS_REPORT_INTERVAL_MS + 10);
        assert_eq!(estimator.estimate_kbps(), 591);
    }

    #[test]
    fn slow_clock_drift_is_not_mistaken_for_congestion() {
        let mut estimator = BandwidthEstimator::new(2_000);
        let mut lowest = estimator.estimate_kbps();
        for index in 0..30_000u64 {
            let send = index * 20;
            let usage = estimator.observe_packet(PacketFeedback {
                send_time_ms: send,
                arrival_time_ms: send + 30 + send / 10_000,
                size_bytes: 1_250,
            });
            assert_ne!(usage, BandwidthUsage::Overuse, "packet {index}");
            lowest = lowest.min(estimator.estimate_kbps());
        }
        assert_eq!(lowest, 2_000);
        assert!(estimator.queue_delay_ms() < OVERUSE_QUEUE_MS / 2.0);

        let usage = feed(&mut estimator, 60, 600_000, 5);
        assert_eq!(usage, BandwidthUsage::Overuse);
        assert!(estimator.estimate_kbps() < 2_000);
    }
}
