pub use rcord_proto::voice::SimulcastLayer as Layer;
use rcord_proto::voice::StreamQuality;

pub const LOW_KBPS: u32 = 300;
pub const MID_KBPS: u32 = 2_500;
pub const HIGH_KBPS: u32 = 6_000;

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

pub fn select_layer(estimated_kbps: u32) -> Layer {
    if estimated_kbps >= 4000 {
        Layer::High
    } else if estimated_kbps >= 1200 {
        Layer::Mid
    } else {
        Layer::Low
    }
}

pub fn wanted_layer(quality: StreamQuality, estimated_kbps: u32) -> Layer {
    match quality {
        StreamQuality::Hd1080 => Layer::High,
        StreamQuality::Hd720 => Layer::Mid,
        StreamQuality::Auto => select_layer(estimated_kbps),
    }
}

pub fn choose_layer(
    quality: StreamQuality,
    estimated_kbps: u32,
    available: LayerSet,
) -> Option<Layer> {
    let wanted = wanted_layer(quality, estimated_kbps);
    available
        .layers()
        .filter(|layer| *layer <= wanted)
        .max()
        .or_else(|| available.layers().min())
}

pub fn layer_kbps(layer: Layer) -> u32 {
    match layer {
        Layer::Low => LOW_KBPS,
        Layer::Mid => MID_KBPS,
        Layer::High => HIGH_KBPS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_layer_matching_the_estimate() {
        assert_eq!(select_layer(0), Layer::Low);
        assert_eq!(select_layer(1_199), Layer::Low);
        assert_eq!(select_layer(1_200), Layer::Mid);
        assert_eq!(select_layer(3_999), Layer::Mid);
        assert_eq!(select_layer(4_000), Layer::High);
        assert_eq!(select_layer(u32::MAX), Layer::High);
        assert_eq!(
            serde_json::to_string(&[Layer::High, Layer::Mid, Layer::Low]).unwrap_or_default(),
            r#"["high","mid","low"]"#
        );
    }

    #[test]
    fn explicit_quality_and_estimates_are_bounded_by_the_layers_on_offer() {
        let all = LayerSet::EMPTY
            .with(Layer::Low)
            .with(Layer::Mid)
            .with(Layer::High);
        assert_eq!(
            choose_layer(StreamQuality::Hd1080, 0, all),
            Some(Layer::High)
        );
        assert_eq!(
            choose_layer(StreamQuality::Hd720, 50_000, all),
            Some(Layer::Mid)
        );
        assert_eq!(
            choose_layer(StreamQuality::Auto, 500, all),
            Some(Layer::Low)
        );
        assert_eq!(
            choose_layer(StreamQuality::Auto, 2_000, all),
            Some(Layer::Mid)
        );
        assert_eq!(
            choose_layer(StreamQuality::Auto, 8_000, all),
            Some(Layer::High)
        );

        let two = LayerSet::EMPTY.with(Layer::Low).with(Layer::Mid);
        assert_eq!(
            choose_layer(StreamQuality::Hd1080, 0, two),
            Some(Layer::Mid)
        );
        assert_eq!(
            choose_layer(StreamQuality::Auto, 8_000, two),
            Some(Layer::Mid)
        );

        let single = LayerSet::EMPTY.with(Layer::High);
        assert_eq!(
            choose_layer(StreamQuality::Hd720, 0, single),
            Some(Layer::High)
        );
        assert_eq!(
            choose_layer(StreamQuality::Auto, 100, single),
            Some(Layer::High)
        );
        assert_eq!(
            choose_layer(StreamQuality::Auto, 100, LayerSet::EMPTY),
            None
        );
        assert!(LayerSet::EMPTY.is_empty());
        assert_eq!(two.layers().collect::<Vec<_>>(), [Layer::Low, Layer::Mid]);
        assert!(layer_kbps(Layer::High) > layer_kbps(Layer::Mid));
        assert!(layer_kbps(Layer::Mid) > layer_kbps(Layer::Low));
    }
}
