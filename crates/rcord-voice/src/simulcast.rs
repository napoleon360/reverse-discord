pub use rcord_proto::voice::SimulcastLayer as Layer;
use rcord_proto::voice::StreamQuality;
use std::time::{Duration, Instant};

pub const LOW_KBPS: u32 = 300;
pub const MID_KBPS: u32 = 2_500;
pub const HIGH_KBPS: u32 = 6_000;
pub const HYSTERESIS_PERCENT: u32 = 15;
pub const UP_HOLD: Duration = Duration::from_secs(3);
pub const DOWN_HOLD: Duration = Duration::from_millis(500);
pub const BACKOFF_MAX: u32 = 8;
pub const BACKOFF_RELAX: Duration = Duration::from_secs(30);
pub const CONGESTED_LOSS_PERMILLE: u32 = 100;
pub const HEALTHY_LOSS_PERMILLE: u32 = 20;
pub const QUEUE_DELAY_MS: u32 = 150;
pub const AUTO_CEILING_KBPS: u32 = 20_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerSet(u8);

impl LayerSet {
    pub const EMPTY: LayerSet = LayerSet(0);

    pub fn with(self, layer: Layer) -> Self {
        LayerSet(self.0 | (1 << layer.index()))
    }

    pub fn contains(self, layer: Layer) -> bool {
        self.0 & (1 << layer.index()) != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn layers(self) -> impl Iterator<Item = Layer> {
        Layer::ALL
            .into_iter()
            .filter(move |layer| self.contains(*layer))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerPlan {
    pub kbps: [u32; 3],
    pub thresholds: [u32; 3],
}

impl LayerPlan {
    pub const DEFAULT: LayerPlan = LayerPlan {
        kbps: [LOW_KBPS, MID_KBPS, HIGH_KBPS],
        thresholds: [0, 1_200, 4_000],
    };

    pub const fn of(profile: Option<StreamQuality>) -> LayerPlan {
        match profile {
            Some(StreamQuality::Hd720) => LayerPlan {
                kbps: [LOW_KBPS, MID_KBPS, MID_KBPS],
                thresholds: [0, 1_200, 4_000],
            },
            Some(StreamQuality::Hd720p60) => LayerPlan {
                kbps: [500, 4_000, 4_000],
                thresholds: [0, 2_000, 6_000],
            },
            Some(StreamQuality::Hd1080p60) => LayerPlan {
                kbps: [500, 3_000, 8_000],
                thresholds: [0, 1_500, 5_400],
            },
            Some(StreamQuality::Qhd1440p60) => LayerPlan {
                kbps: [500, 3_000, 12_000],
                thresholds: [0, 1_500, 8_000],
            },
            Some(StreamQuality::Qhd1440) => LayerPlan {
                kbps: [400, 2_500, 8_000],
                thresholds: [0, 1_200, 5_400],
            },
            Some(StreamQuality::Uhd2160) => LayerPlan {
                kbps: [600, 3_000, 14_000],
                thresholds: [0, 1_500, 9_500],
            },
            Some(StreamQuality::Uhd2160p60) => LayerPlan {
                kbps: [800, 4_500, 20_000],
                thresholds: [0, 2_200, 13_500],
            },
            Some(
                StreamQuality::Auto
                | StreamQuality::Hd1080
                | StreamQuality::High
                | StreamQuality::Medium
                | StreamQuality::DataSaver,
            )
            | None => LayerPlan::DEFAULT,
        }
    }

    pub fn layer_kbps(&self, layer: Layer) -> u32 {
        self.kbps[layer.index()]
    }
}

impl Default for LayerPlan {
    fn default() -> Self {
        LayerPlan::DEFAULT
    }
}

fn scaled(threshold: u32, percent: u32) -> u64 {
    u64::from(threshold) * u64::from(percent) / 100
}

pub fn select_layer(estimated_kbps: u32, current: Option<Layer>, plan: &LayerPlan) -> Layer {
    let estimate = u64::from(estimated_kbps);
    let mut chosen = Layer::Low;
    for layer in [Layer::Mid, Layer::High] {
        let threshold = plan.thresholds[layer.index()];
        let needed = match current {
            Some(current) if current >= layer => scaled(threshold, 100 - HYSTERESIS_PERCENT),
            Some(_) => scaled(threshold, 100 + HYSTERESIS_PERCENT),
            None => u64::from(threshold),
        };
        if estimate < needed {
            break;
        }
        chosen = layer;
    }
    chosen
}

pub fn requested_layer(quality: StreamQuality) -> Option<Layer> {
    match quality {
        StreamQuality::Auto => None,
        StreamQuality::DataSaver => Some(Layer::Low),
        StreamQuality::Medium | StreamQuality::Hd720 | StreamQuality::Hd720p60 => Some(Layer::Mid),
        StreamQuality::High
        | StreamQuality::Hd1080
        | StreamQuality::Hd1080p60
        | StreamQuality::Qhd1440
        | StreamQuality::Qhd1440p60
        | StreamQuality::Uhd2160
        | StreamQuality::Uhd2160p60 => Some(Layer::High),
    }
}

pub fn quality_ceiling_kbps(quality: StreamQuality, plan: &LayerPlan) -> u32 {
    match requested_layer(quality) {
        Some(layer) => plan.layer_kbps(layer),
        None => plan.layer_kbps(Layer::High).max(LOW_KBPS),
    }
}

pub fn water_level(total_kbps: u32, demands: &mut [u32]) -> u32 {
    demands.sort_unstable();
    let mut left = u64::from(total_kbps);
    let mut waiting = u64::try_from(demands.len()).unwrap_or(u64::MAX);
    for demand in demands.iter() {
        let even = left / waiting.max(1);
        if u64::from(*demand) > even {
            return u32::try_from(even).unwrap_or(total_kbps);
        }
        left = left.saturating_sub(u64::from(*demand));
        waiting = waiting.saturating_sub(1);
    }
    total_kbps
}

pub fn budget_ceiling(budget_kbps: Option<u32>, rates: [u32; 3]) -> Layer {
    let Some(budget) = budget_kbps else {
        return Layer::High;
    };
    [Layer::High, Layer::Mid]
        .into_iter()
        .find(|layer| rates[layer.index()] <= budget)
        .unwrap_or(Layer::Low)
}

fn lower(layer: Layer) -> Layer {
    match layer {
        Layer::High => Layer::Mid,
        Layer::Mid | Layer::Low => Layer::Low,
    }
}

fn higher(layer: Layer) -> Layer {
    match layer {
        Layer::Low => Layer::Mid,
        Layer::Mid | Layer::High => Layer::High,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LinkSignals {
    pub estimate_kbps: u32,
    pub loss_permille: u32,
    pub queue_ms: u32,
}

impl LinkSignals {
    pub fn congested(&self) -> bool {
        self.loss_permille >= CONGESTED_LOSS_PERMILLE || self.queue_ms >= QUEUE_DELAY_MS
    }

    pub fn healthy(&self) -> bool {
        self.loss_permille < HEALTHY_LOSS_PERMILLE && self.queue_ms < QUEUE_DELAY_MS / 2
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Streak {
    #[default]
    Neutral,
    Healthy(Instant),
    Congested(Instant),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LayerSelector {
    current: Option<Layer>,
    streak: Streak,
    backoff: u32,
    relaxed_at: Option<Instant>,
}

impl Default for LayerSelector {
    fn default() -> Self {
        Self {
            current: None,
            streak: Streak::Neutral,
            backoff: 1,
            relaxed_at: None,
        }
    }
}

impl LayerSelector {
    pub fn current(&self) -> Option<Layer> {
        self.current
    }

    pub fn backoff(&self) -> u32 {
        self.backoff
    }

    pub fn up_hold(&self) -> Duration {
        UP_HOLD * self.backoff
    }

    pub fn reset(&mut self) {
        self.current = None;
        self.streak = Streak::Neutral;
        self.relaxed_at = None;
    }

    pub fn select(
        &mut self,
        signals: LinkSignals,
        plan: &LayerPlan,
        ceiling: Layer,
        now: Instant,
    ) -> Layer {
        let Some(current) = self.current else {
            let first = select_layer(signals.estimate_kbps, None, plan).min(ceiling);
            self.settle(first, now);
            return first;
        };
        if current > ceiling {
            self.settle(ceiling, now);
            return ceiling;
        }
        self.relax(now);
        if signals.congested() {
            let since = match self.streak {
                Streak::Congested(since) => since,
                _ => {
                    self.streak = Streak::Congested(now);
                    now
                }
            };
            if current > Layer::Low && now.saturating_duration_since(since) >= DOWN_HOLD {
                self.backoff = (self.backoff * 2).min(BACKOFF_MAX);
                self.settle(lower(current), now);
                self.streak = Streak::Congested(now);
                return lower(current);
            }
            return current;
        }
        if !signals.healthy() {
            self.streak = Streak::Neutral;
            return current;
        }
        let since = match self.streak {
            Streak::Healthy(since) => since,
            _ => {
                self.streak = Streak::Healthy(now);
                now
            }
        };
        if current < ceiling && now.saturating_duration_since(since) >= self.up_hold() {
            let next = higher(current);
            self.settle(next, now);
            self.streak = Streak::Healthy(now);
            return next;
        }
        current
    }

    fn settle(&mut self, layer: Layer, now: Instant) {
        self.current = Some(layer);
        self.streak = Streak::Neutral;
        self.relaxed_at = Some(now);
    }

    fn relax(&mut self, now: Instant) {
        let Some(since) = self.relaxed_at else {
            self.relaxed_at = Some(now);
            return;
        };
        if self.backoff > 1 && now.saturating_duration_since(since) >= BACKOFF_RELAX {
            self.backoff /= 2;
            self.relaxed_at = Some(now);
        }
    }

    pub fn wanted(
        &mut self,
        quality: StreamQuality,
        signals: LinkSignals,
        plan: &LayerPlan,
        ceiling: Layer,
        now: Instant,
    ) -> Layer {
        match requested_layer(quality) {
            Some(layer) => layer.min(ceiling),
            None => self.select(signals, plan, ceiling, now),
        }
    }
}

pub fn choose_layer(wanted: Layer, available: LayerSet) -> Option<Layer> {
    available
        .layers()
        .filter(|layer| *layer <= wanted)
        .max()
        .or_else(|| available.layers().min())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: LayerSet = LayerSet(0b111);
    const CLEAN: LinkSignals = LinkSignals {
        estimate_kbps: 1_000,
        loss_permille: 0,
        queue_ms: 0,
    };
    const LOSSY: LinkSignals = LinkSignals {
        estimate_kbps: 900,
        loss_permille: 180,
        queue_ms: 0,
    };

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    #[test]
    fn picks_the_layer_matching_the_estimate() {
        let plan = LayerPlan::DEFAULT;
        assert_eq!(select_layer(0, None, &plan), Layer::Low);
        assert_eq!(select_layer(1_199, None, &plan), Layer::Low);
        assert_eq!(select_layer(1_200, None, &plan), Layer::Mid);
        assert_eq!(select_layer(3_999, None, &plan), Layer::Mid);
        assert_eq!(select_layer(4_000, None, &plan), Layer::High);
        assert_eq!(select_layer(u32::MAX, None, &plan), Layer::High);
        assert_eq!(
            serde_json::to_string(&[Layer::High, Layer::Mid, Layer::Low]).unwrap_or_default(),
            r#"["high","mid","low"]"#
        );
    }

    #[test]
    fn a_fifteen_percent_band_keeps_the_current_layer() {
        let plan = LayerPlan::DEFAULT;
        assert_eq!(select_layer(4_500, Some(Layer::Mid), &plan), Layer::Mid);
        assert_eq!(select_layer(4_599, Some(Layer::Mid), &plan), Layer::Mid);
        assert_eq!(select_layer(4_600, Some(Layer::Mid), &plan), Layer::High);
        assert_eq!(select_layer(3_400, Some(Layer::High), &plan), Layer::High);
        assert_eq!(select_layer(3_399, Some(Layer::High), &plan), Layer::Mid);
        assert_eq!(select_layer(1_019, Some(Layer::Mid), &plan), Layer::Low);
        assert_eq!(select_layer(1_380, Some(Layer::Low), &plan), Layer::Mid);
        assert_eq!(select_layer(900, Some(Layer::High), &plan), Layer::Low);
    }

    #[test]
    fn the_first_layer_follows_the_estimate_then_climbs_one_step_per_healthy_hold() {
        let plan = LayerPlan::DEFAULT;
        let start = Instant::now();
        let mut selector = LayerSelector::default();
        assert_eq!(
            selector.select(CLEAN, &plan, Layer::High, start),
            Layer::Low
        );
        let steps = [
            (100, Layer::Low),
            (3_099, Layer::Low),
            (3_100, Layer::Mid),
            (6_099, Layer::Mid),
            (6_100, Layer::High),
            (16_100, Layer::High),
        ];
        for (offset, layer) in steps {
            assert_eq!(
                selector.select(CLEAN, &plan, Layer::High, start + ms(offset)),
                layer,
                "{offset} ms"
            );
        }
        assert_eq!(selector.backoff(), 1);

        let rich = LinkSignals {
            estimate_kbps: 9_000,
            ..CLEAN
        };
        let mut started_high = LayerSelector::default();
        assert_eq!(
            started_high.select(rich, &plan, Layer::High, start),
            Layer::High
        );
        let mut capped = LayerSelector::default();
        assert_eq!(capped.select(rich, &plan, Layer::Mid, start), Layer::Mid);
    }

    #[test]
    fn the_egress_level_gives_what_light_videos_leave_to_the_heavy_ones() {
        assert_eq!(water_level(1_000, &mut []), 1_000);
        assert_eq!(water_level(1_000, &mut [800, 800]), 500);
        assert_eq!(water_level(1_000, &mut [800, 50, 50, 800]), 450);
        assert_eq!(water_level(1_000, &mut [100, 200, 300]), 1_000);
        assert_eq!(water_level(1_000, &mut [0, 0, 0, 0, 0, 0, 900]), 1_000);
        assert_eq!(water_level(600, &mut [2_000, 2_000, 2_000]), 200);
        assert_eq!(
            water_level(u32::MAX, &mut [u32::MAX, u32::MAX]),
            u32::MAX / 2
        );
    }

    #[test]
    fn congestion_drops_one_layer_after_half_a_second_and_doubles_the_next_climb() {
        let plan = LayerPlan::DEFAULT;
        let start = Instant::now();
        let rich = LinkSignals {
            estimate_kbps: 9_000,
            ..CLEAN
        };
        let mut selector = LayerSelector::default();
        assert_eq!(
            selector.select(rich, &plan, Layer::High, start),
            Layer::High
        );
        let mut at = start + ms(100);
        assert_eq!(selector.select(LOSSY, &plan, Layer::High, at), Layer::High);
        at += ms(499);
        assert_eq!(selector.select(LOSSY, &plan, Layer::High, at), Layer::High);
        at += ms(1);
        assert_eq!(selector.select(LOSSY, &plan, Layer::High, at), Layer::Mid);
        assert_eq!(selector.backoff(), 2);
        at += ms(499);
        assert_eq!(selector.select(LOSSY, &plan, Layer::High, at), Layer::Mid);
        at += ms(1);
        assert_eq!(selector.select(LOSSY, &plan, Layer::High, at), Layer::Low);
        assert_eq!(selector.backoff(), 4);
        at += ms(5_000);
        assert_eq!(selector.select(LOSSY, &plan, Layer::High, at), Layer::Low);
        assert_eq!(selector.backoff(), 4);

        at += ms(100);
        assert_eq!(selector.select(CLEAN, &plan, Layer::High, at), Layer::Low);
        at += ms(11_999);
        assert_eq!(selector.select(CLEAN, &plan, Layer::High, at), Layer::Low);
        at += ms(1);
        assert_eq!(selector.select(CLEAN, &plan, Layer::High, at), Layer::Mid);

        let queued = LinkSignals {
            queue_ms: QUEUE_DELAY_MS,
            ..CLEAN
        };
        assert!(queued.congested());
        let mild = LinkSignals {
            loss_permille: 50,
            ..CLEAN
        };
        assert!(!mild.congested() && !mild.healthy());
        at += ms(100);
        assert_eq!(selector.select(mild, &plan, Layer::High, at), Layer::Mid);
        at += ms(60_000);
        assert_eq!(selector.select(mild, &plan, Layer::High, at), Layer::Mid);
    }

    #[test]
    fn a_flapping_link_never_reaches_the_top_and_backoff_relaxes_after_calm() {
        let plan = LayerPlan::DEFAULT;
        let start = Instant::now();
        let mut selector = LayerSelector::default();
        assert_eq!(
            selector.select(CLEAN, &plan, Layer::High, start),
            Layer::Low
        );
        let mut now = start;
        let mut seen = Vec::new();
        for round in 0..400 {
            now += ms(250);
            let signals = if round % 8 < 4 { CLEAN } else { LOSSY };
            seen.push(selector.select(signals, &plan, Layer::High, now));
        }
        assert!(seen.iter().all(|layer| *layer == Layer::Low), "{seen:?}");

        let mut calm = LayerSelector::default();
        let rich = LinkSignals {
            estimate_kbps: 9_000,
            ..CLEAN
        };
        calm.select(rich, &plan, Layer::High, start);
        let mut at = start;
        for _ in 0..4 {
            at += ms(500);
            calm.select(LOSSY, &plan, Layer::High, at);
        }
        assert_eq!(calm.backoff(), 4);
        at += BACKOFF_RELAX;
        calm.select(LOSSY, &plan, Layer::High, at);
        assert_eq!(calm.backoff(), 2);
        assert_eq!(calm.up_hold(), UP_HOLD * 2);
    }

    #[test]
    fn a_lower_ceiling_applies_at_once_and_bounds_every_climb() {
        let plan = LayerPlan::DEFAULT;
        let start = Instant::now();
        let rich = LinkSignals {
            estimate_kbps: 9_000,
            ..CLEAN
        };
        let mut selector = LayerSelector::default();
        assert_eq!(
            selector.select(rich, &plan, Layer::High, start),
            Layer::High
        );
        assert_eq!(selector.select(rich, &plan, Layer::Low, start), Layer::Low);
        let mut at = start;
        for _ in 0..100 {
            at += ms(500);
            assert!(selector.select(rich, &plan, Layer::Mid, at) <= Layer::Mid);
        }
        assert_eq!(selector.current(), Some(Layer::Mid));
        assert_eq!(budget_ceiling(None, plan.kbps), Layer::High);
        assert_eq!(budget_ceiling(Some(6_000), plan.kbps), Layer::High);
        assert_eq!(budget_ceiling(Some(5_999), plan.kbps), Layer::Mid);
        assert_eq!(budget_ceiling(Some(2_500), plan.kbps), Layer::Mid);
        assert_eq!(budget_ceiling(Some(100), plan.kbps), Layer::Low);
        selector.reset();
        assert_eq!(selector.current(), None);
    }

    #[test]
    fn every_profile_has_its_own_bitrates_and_thresholds() {
        let p1080 = LayerPlan::of(Some(StreamQuality::Hd1080p60));
        let p1440 = LayerPlan::of(Some(StreamQuality::Qhd1440p60));
        let p720 = LayerPlan::of(Some(StreamQuality::Hd720p60));
        let p2160 = LayerPlan::of(Some(StreamQuality::Uhd2160p60));
        assert_eq!(p1080.layer_kbps(Layer::High), 8_000);
        assert_eq!(p1440.layer_kbps(Layer::High), 12_000);
        assert_eq!(p720.layer_kbps(Layer::Mid), 4_000);
        assert_eq!(p2160.layer_kbps(Layer::High), 20_000);
        assert_eq!(
            LayerPlan::of(Some(StreamQuality::Uhd2160)).layer_kbps(Layer::High),
            14_000
        );
        assert_eq!(
            LayerPlan::of(Some(StreamQuality::Qhd1440)).layer_kbps(Layer::High),
            8_000
        );
        assert_eq!(LayerPlan::of(None), LayerPlan::DEFAULT);
        assert_eq!(
            LayerPlan::of(Some(StreamQuality::Hd1080)),
            LayerPlan::DEFAULT
        );
        for choice in StreamQuality::VIEWER_CHOICES {
            assert_eq!(LayerPlan::of(Some(choice)), LayerPlan::DEFAULT);
        }
        for profile in StreamQuality::PROFILES {
            let plan = LayerPlan::of(Some(profile));
            assert!(plan.thresholds[1] < plan.thresholds[2]);
            assert!(plan.kbps[0] <= plan.kbps[1] && plan.kbps[1] <= plan.kbps[2]);
            assert!(plan.thresholds[2] < plan.kbps[2] || plan.kbps[2] == plan.kbps[1]);
            assert!(plan.kbps[2] <= AUTO_CEILING_KBPS);
        }
        assert_eq!(select_layer(6_000, None, &p1080), Layer::High);
        assert_eq!(select_layer(5_000, None, &p1080), Layer::Mid);
        assert_eq!(select_layer(8_000, None, &p1440), Layer::High);
        assert_eq!(select_layer(9_200, Some(Layer::Mid), &p1440), Layer::High);
        assert_eq!(quality_ceiling_kbps(StreamQuality::Auto, &p1440), 12_000);
        assert_eq!(quality_ceiling_kbps(StreamQuality::Medium, &p1440), 3_000);
        assert_eq!(quality_ceiling_kbps(StreamQuality::DataSaver, &p2160), 800);
        assert_eq!(quality_ceiling_kbps(StreamQuality::High, &p2160), 20_000);
        assert_eq!(
            quality_ceiling_kbps(StreamQuality::Auto, &LayerPlan::DEFAULT),
            HIGH_KBPS
        );
    }

    #[test]
    fn manual_choices_take_precedence_but_stay_under_the_instance_ceiling() {
        let plan = LayerPlan::DEFAULT;
        let now = Instant::now();
        let mut selector = LayerSelector::default();
        assert_eq!(
            selector.wanted(StreamQuality::High, LOSSY, &plan, Layer::High, now),
            Layer::High
        );
        assert_eq!(
            selector.wanted(StreamQuality::Medium, CLEAN, &plan, Layer::High, now),
            Layer::Mid
        );
        assert_eq!(
            selector.wanted(StreamQuality::DataSaver, CLEAN, &plan, Layer::High, now),
            Layer::Low
        );
        assert_eq!(
            selector.wanted(StreamQuality::High, CLEAN, &plan, Layer::Mid, now),
            Layer::Mid
        );
        assert_eq!(selector.current(), None);
        for (quality, layer) in [
            (StreamQuality::Hd720p60, Layer::Mid),
            (StreamQuality::Hd1080p60, Layer::High),
            (StreamQuality::Qhd1440p60, Layer::High),
            (StreamQuality::Uhd2160p60, Layer::High),
            (StreamQuality::DataSaver, Layer::Low),
        ] {
            assert_eq!(requested_layer(quality), Some(layer));
        }
        assert_eq!(requested_layer(StreamQuality::Auto), None);

        assert_eq!(choose_layer(Layer::High, ALL), Some(Layer::High));
        assert_eq!(choose_layer(Layer::Mid, ALL), Some(Layer::Mid));
        let two = LayerSet::EMPTY.with(Layer::Low).with(Layer::Mid);
        assert_eq!(choose_layer(Layer::High, two), Some(Layer::Mid));
        let single = LayerSet::EMPTY.with(Layer::High);
        assert_eq!(choose_layer(Layer::Mid, single), Some(Layer::High));
        assert_eq!(choose_layer(Layer::Low, single), Some(Layer::High));
        assert_eq!(choose_layer(Layer::Low, LayerSet::EMPTY), None);
        assert!(LayerSet::EMPTY.is_empty());
        assert_eq!(two.layers().collect::<Vec<_>>(), [Layer::Low, Layer::Mid]);
    }
}
