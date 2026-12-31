use super::frame::{Picture, Size};

pub const SCRGB_WHITE_NITS: f32 = 80.0;
pub const SDR_WHITE_MAX_NITS: f32 = 480.0;
const PQ_PEAK_NITS: f64 = 10_000.0;
const PQ_M1: f64 = 2610.0 / 16384.0;
const PQ_M2: f64 = 2523.0 / 4096.0 * 128.0;
const PQ_C1: f64 = 3424.0 / 4096.0;
const PQ_C2: f64 = 2413.0 / 4096.0 * 32.0;
const PQ_C3: f64 = 2392.0 / 4096.0 * 32.0;
const HALF_SUBNORMAL_STEP: f32 = 1.0 / 16_777_216.0;
const HALF_PIXEL_BYTES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HdrDisplay {
    pub sdr_white_nits: f32,
    pub peak_nits: f32,
}

impl HdrDisplay {
    pub fn new(sdr_white_nits: f32, peak_nits: f32) -> HdrDisplay {
        let sdr_white_nits = if sdr_white_nits.is_finite() && sdr_white_nits > 0.0 {
            sdr_white_nits.clamp(SCRGB_WHITE_NITS, SDR_WHITE_MAX_NITS)
        } else {
            SCRGB_WHITE_NITS
        };
        let peak_nits = if peak_nits.is_finite() && peak_nits > sdr_white_nits {
            peak_nits
        } else {
            sdr_white_nits
        };
        HdrDisplay {
            sdr_white_nits,
            peak_nits,
        }
    }
}

pub fn half_to_f32(bits: u16) -> f32 {
    let exponent = u32::from((bits >> 10) & 0x1f);
    let mantissa = u32::from(bits & 0x3ff);
    let magnitude = match exponent {
        0 => mantissa as f32 * HALF_SUBNORMAL_STEP,
        0x1f if mantissa == 0 => f32::INFINITY,
        0x1f => f32::NAN,
        _ => f32::from_bits(((exponent + 112) << 23) | (mantissa << 13)),
    };
    if bits & 0x8000 == 0 {
        magnitude
    } else {
        -magnitude
    }
}

fn nits_to_pq(nits: f64) -> f64 {
    let linear = (nits / PQ_PEAK_NITS).clamp(0.0, 1.0).powf(PQ_M1);
    ((PQ_C1 + PQ_C2 * linear) / (1.0 + PQ_C3 * linear)).powf(PQ_M2)
}

fn pq_to_nits(signal: f64) -> f64 {
    let curve = signal.clamp(0.0, 1.0).powf(1.0 / PQ_M2);
    let linear = ((curve - PQ_C1).max(0.0) / (PQ_C2 - PQ_C3 * curve)).powf(1.0 / PQ_M1);
    linear * PQ_PEAK_NITS
}

fn eetf(nits: f64, display: HdrDisplay) -> f64 {
    let white = f64::from(display.sdr_white_nits);
    let source_max = nits_to_pq(f64::from(display.peak_nits));
    let target_max = nits_to_pq(white);
    if source_max <= target_max || source_max <= 0.0 {
        return nits.min(white);
    }
    let normalized = (nits_to_pq(nits) / source_max).min(1.0);
    let max_lum = target_max / source_max;
    let knee = 1.5 * max_lum - 0.5;
    let mapped = if normalized < knee {
        normalized
    } else {
        let t = (normalized - knee) / (1.0 - knee);
        let t2 = t * t;
        let t3 = t2 * t;
        (2.0 * t3 - 3.0 * t2 + 1.0) * knee
            + (t3 - 2.0 * t2 + t) * (1.0 - knee)
            + (-2.0 * t3 + 3.0 * t2) * max_lum
    };
    pq_to_nits(mapped * source_max).min(white)
}

fn srgb_encode(linear: f64) -> u8 {
    let linear = linear.clamp(0.0, 1.0);
    let encoded = if linear <= 0.003_130_8 {
        12.92 * linear
    } else {
        1.055 * linear.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

pub fn tone_map(value: f32, display: HdrDisplay) -> u8 {
    let nits = f64::from(value) * f64::from(SCRGB_WHITE_NITS);
    if nits.is_nan() || nits <= 0.0 {
        return 0;
    }
    srgb_encode(eetf(nits, display) / f64::from(display.sdr_white_nits))
}

pub struct ToneCurve {
    table: Vec<u8>,
}

impl ToneCurve {
    pub fn new(display: HdrDisplay) -> ToneCurve {
        let table = (0..=u16::MAX)
            .map(|bits| tone_map(half_to_f32(bits), display))
            .collect();
        ToneCurve { table }
    }

    fn channel(&self, low: u8, high: u8) -> u8 {
        self.table
            .get(usize::from(u16::from_le_bytes([low, high])))
            .copied()
            .unwrap_or(0)
    }

    pub fn convert<'a>(
        &self,
        pixels: &[u8],
        size: Size,
        stride: usize,
        out: &'a mut Vec<u8>,
    ) -> Picture<'a> {
        let width = size.width as usize;
        let height = size.height as usize;
        let row_bytes = width * 4;
        out.clear();
        out.resize(row_bytes * height, 0);
        for (row, target) in out.chunks_exact_mut(row_bytes).enumerate() {
            let start = row * stride;
            let Some(source) = pixels.get(start..start + width * HALF_PIXEL_BYTES) else {
                break;
            };
            for (texel, pixel) in source
                .as_chunks::<HALF_PIXEL_BYTES>()
                .0
                .iter()
                .zip(target.as_chunks_mut::<4>().0)
            {
                *pixel = [
                    self.channel(texel[4], texel[5]),
                    self.channel(texel[2], texel[3]),
                    self.channel(texel[0], texel[1]),
                    255,
                ];
            }
        }
        Picture {
            pixels: out,
            size,
            stride: row_bytes,
        }
    }
}
