use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    High,
    Mid,
    Low,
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
}
