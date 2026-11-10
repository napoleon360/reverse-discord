//! Choose a video layer (1080p / 720p / 360p) from TWCC bandwidth estimates (V3).

#[derive(Clone, Copy, Debug)]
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
