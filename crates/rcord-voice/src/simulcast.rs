pub use rcord_proto::voice::SimulcastLayer as Layer;
use rcord_proto::voice::StreamQuality;
use std::time::{Duration, Instant};

pub const LOW_KBPS: u32 = 300;
pub const MID_KBPS: u32 = 2_500;
pub const HIGH_KBPS: u32 = 6_000;
pub const HYSTERESIS_PERCENT: u32 = 15;
pub const STABILIZATION: Duration = Duration::from_secs(3);
pub const AUTO_CEILING_KBPS: u32 = 12_000;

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
            Some(StreamQuality::Auto | StreamQuality::Hd1080) | None => LayerPlan::DEFAULT,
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
        StreamQuality::Hd720 | StreamQuality::Hd720p60 => Some(Layer::Mid),
        StreamQuality::Hd1080 | StreamQuality::Hd1080p60 | StreamQuality::Qhd1440p60 => {
            Some(Layer::High)
        }
    }
}

pub fn quality_ceiling_kbps(quality: StreamQuality, plan: &LayerPlan) -> u32 {
    match requested_layer(quality) {
        Some(layer) => plan.layer_kbps(layer),
        None => plan.layer_kbps(Layer::High).max(LOW_KBPS),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LayerSelector {
    current: Option<Layer>,
    pending: Option<(Layer, Instant)>,
}

impl LayerSelector {
    pub fn current(&self) -> Option<Layer> {
        self.current
    }

    pub fn reset(&mut self) {
        self.current = None;
        self.pending = None;
    }

    pub fn select(&mut self, estimated_kbps: u32, plan: &LayerPlan, now: Instant) -> Layer {
        let proposed = select_layer(estimated_kbps, self.current, plan);
        let Some(current) = self.current else {
            self.current = Some(proposed);
            self.pending = None;
            return proposed;
        };
        if proposed == current {
            self.pending = None;
            return current;
        }
        match self.pending {
            Some((waiting, since)) if waiting == proposed => {
                if now.saturating_duration_since(since) >= STABILIZATION {
                    self.current = Some(proposed);
                    self.pending = None;
                    proposed
                } else {
                    current
                }
            }
            _ => {
                self.pending = Some((proposed, now));
                current
            }
        }
    }

    pub fn wanted(
        &mut self,
        quality: StreamQuality,
        estimated_kbps: u32,
        plan: &LayerPlan,
        now: Instant,
    ) -> Layer {
        match requested_layer(quality) {
            Some(layer) => layer,
            None => self.select(estimated_kbps, plan, now),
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
        assert_eq!(select_layer(3_500, Some(Layer::High), &plan), Layer::High);
        assert_eq!(select_layer(3_400, Some(Layer::High), &plan), Layer::High);
        assert_eq!(select_layer(3_399, Some(Layer::High), &plan), Layer::Mid);
        assert_eq!(select_layer(1_100, Some(Layer::Mid), &plan), Layer::Mid);
        assert_eq!(select_layer(1_019, Some(Layer::Mid), &plan), Layer::Low);
        assert_eq!(select_layer(1_300, Some(Layer::Low), &plan), Layer::Low);
        assert_eq!(select_layer(1_380, Some(Layer::Low), &plan), Layer::Mid);
        assert_eq!(select_layer(900, Some(Layer::High), &plan), Layer::Low);
    }

    #[test]
    fn a_new_layer_is_taken_only_after_three_stable_seconds() {
        let plan = LayerPlan::DEFAULT;
        let start = Instant::now();
        let mut selector = LayerSelector::default();
        assert_eq!(selector.select(2_000, &plan, start), Layer::Mid);
        assert_eq!(selector.current(), Some(Layer::Mid));
        let mut at = start;
        for _ in 0..30 {
            at += Duration::from_millis(100);
            assert_eq!(selector.select(9_000, &plan, at), Layer::Mid);
        }
        at += Duration::from_millis(100);
        assert_eq!(selector.select(9_000, &plan, at), Layer::High);

        at += Duration::from_millis(500);
        assert_eq!(selector.select(500, &plan, at), Layer::High);
        at += Duration::from_millis(1_000);
        assert_eq!(selector.select(9_000, &plan, at), Layer::High);
        at += Duration::from_millis(1_000);
        assert_eq!(selector.select(500, &plan, at), Layer::High);
        at += Duration::from_millis(2_999);
        assert_eq!(selector.select(500, &plan, at), Layer::High);
        at += Duration::from_millis(1);
        assert_eq!(selector.select(500, &plan, at), Layer::Low);

        let mut flapping = LayerSelector::default();
        let mut now = start;
        assert_eq!(flapping.select(4_200, &plan, now), Layer::High);
        let mut seen = Vec::new();
        for round in 0..100 {
            now += Duration::from_millis(250);
            let estimate = if round % 2 == 0 { 3_000 } else { 4_200 };
            seen.push(flapping.select(estimate, &plan, now));
        }
        assert!(seen.iter().all(|layer| *layer == Layer::High), "{seen:?}");

        selector.reset();
        assert_eq!(selector.current(), None);
        assert_eq!(selector.select(9_000, &plan, at), Layer::High);
    }

    #[test]
    fn sixty_frame_profiles_have_their_own_bitrates_and_thresholds() {
        let p1080 = LayerPlan::of(Some(StreamQuality::Hd1080p60));
        let p1440 = LayerPlan::of(Some(StreamQuality::Qhd1440p60));
        let p720 = LayerPlan::of(Some(StreamQuality::Hd720p60));
        assert_eq!(p1080.layer_kbps(Layer::High), 8_000);
        assert_eq!(p1440.layer_kbps(Layer::High), 12_000);
        assert_eq!(p720.layer_kbps(Layer::Mid), 4_000);
        assert_eq!(LayerPlan::of(None), LayerPlan::DEFAULT);
        assert_eq!(
            LayerPlan::of(Some(StreamQuality::Hd1080)),
            LayerPlan::DEFAULT
        );
        for profile in StreamQuality::PROFILES {
            let plan = LayerPlan::of(Some(profile));
            assert!(plan.thresholds[1] < plan.thresholds[2]);
            assert!(plan.kbps[0] <= plan.kbps[1] && plan.kbps[1] <= plan.kbps[2]);
            assert!(plan.thresholds[2] < plan.kbps[2] || plan.kbps[2] == plan.kbps[1]);
        }
        assert_eq!(select_layer(6_000, None, &p1080), Layer::High);
        assert_eq!(select_layer(5_000, None, &p1080), Layer::Mid);
        assert_eq!(select_layer(6_000, None, &p1440), Layer::Mid);
        assert_eq!(select_layer(8_000, None, &p1440), Layer::High);
        assert_eq!(select_layer(9_000, Some(Layer::Mid), &p1440), Layer::Mid);
        assert_eq!(select_layer(9_200, Some(Layer::Mid), &p1440), Layer::High);
        assert_eq!(quality_ceiling_kbps(StreamQuality::Auto, &p1440), 12_000);
        assert_eq!(quality_ceiling_kbps(StreamQuality::Hd720p60, &p1440), 3_000);
        assert_eq!(
            quality_ceiling_kbps(StreamQuality::Hd1080p60, &p1080),
            8_000
        );
        assert_eq!(
            quality_ceiling_kbps(StreamQuality::Auto, &LayerPlan::DEFAULT),
            HIGH_KBPS
        );
        assert!(AUTO_CEILING_KBPS >= p1440.layer_kbps(Layer::High));
    }

    #[test]
    fn explicit_quality_and_estimates_are_bounded_by_the_layers_on_offer() {
        let plan = LayerPlan::DEFAULT;
        let now = Instant::now();
        let mut selector = LayerSelector::default();
        assert_eq!(
            selector.wanted(StreamQuality::Hd1080, 0, &plan, now),
            Layer::High
        );
        assert_eq!(
            selector.wanted(StreamQuality::Hd720, 50_000, &plan, now),
            Layer::Mid
        );
        assert_eq!(selector.current(), None);
        for (quality, layer) in [
            (StreamQuality::Hd720p60, Layer::Mid),
            (StreamQuality::Hd1080p60, Layer::High),
            (StreamQuality::Qhd1440p60, Layer::High),
        ] {
            assert_eq!(requested_layer(quality), Some(layer));
        }
        assert_eq!(requested_layer(StreamQuality::Auto), None);
        assert_eq!(
            LayerSelector::default().wanted(StreamQuality::Auto, 500, &plan, now),
            Layer::Low
        );
        assert_eq!(
            LayerSelector::default().wanted(StreamQuality::Auto, 2_000, &plan, now),
            Layer::Mid
        );
        assert_eq!(
            LayerSelector::default().wanted(StreamQuality::Auto, 8_000, &plan, now),
            Layer::High
        );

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
        assert!(plan.layer_kbps(Layer::High) > plan.layer_kbps(Layer::Mid));
        assert!(plan.layer_kbps(Layer::Mid) > plan.layer_kbps(Layer::Low));
    }
}
