pub const SAMPLE_RATE: u32 = 48_000;
pub const FRAME_MS: u32 = 20;
pub const RTP_HEADER_LEN: usize = 12;
pub const OPUS_PAYLOAD_TYPE: u8 = 111;
pub const ULAW_PAYLOAD_TYPE: u8 = 112;

const RTP_VERSION: u8 = 2;
const ULAW_BIAS: i32 = 0x84;
const ULAW_CLIP: i32 = 32_635;
const PLC_DECAY: f32 = 0.5;
const PLC_MAX_REPEATS: u32 = 4;
const COMFORT_AMPLITUDE: i32 = 12;

pub const fn samples_per_frame(frame_ms: u32) -> usize {
    (SAMPLE_RATE / 1000 * frame_ms) as usize
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RtpHeader {
    pub payload_type: u8,
    pub marker: bool,
    pub sequence_number: u16,
    pub timestamp: u32,
    pub ssrc: u32,
}

impl RtpHeader {
    pub fn to_bytes(&self) -> [u8; RTP_HEADER_LEN] {
        let mut bytes = [0u8; RTP_HEADER_LEN];
        bytes[0] = RTP_VERSION << 6;
        bytes[1] = (u8::from(self.marker) << 7) | (self.payload_type & 0x7F);
        bytes[2..4].copy_from_slice(&self.sequence_number.to_be_bytes());
        bytes[4..8].copy_from_slice(&self.timestamp.to_be_bytes());
        bytes[8..12].copy_from_slice(&self.ssrc.to_be_bytes());
        bytes
    }

    pub fn parse(packet: &[u8]) -> Option<(Self, &[u8])> {
        let fixed = packet.first_chunk::<RTP_HEADER_LEN>()?;
        if fixed[0] >> 6 != RTP_VERSION {
            return None;
        }
        let has_padding = fixed[0] & 0x20 != 0;
        let has_extension = fixed[0] & 0x10 != 0;
        let mut offset = RTP_HEADER_LEN + usize::from(fixed[0] & 0x0F) * 4;
        if has_extension {
            let extension = packet.get(offset..offset + 4)?;
            let words = usize::from(u16::from_be_bytes([extension[2], extension[3]]));
            offset += 4 + words * 4;
        }
        let mut end = packet.len();
        if has_padding {
            let padding = usize::from(*packet.last()?);
            if padding == 0 || padding > end.saturating_sub(offset) {
                return None;
            }
            end -= padding;
        }
        let payload = packet.get(offset..end)?;
        let header = Self {
            payload_type: fixed[1] & 0x7F,
            marker: fixed[1] & 0x80 != 0,
            sequence_number: u16::from_be_bytes([fixed[2], fixed[3]]),
            timestamp: u32::from_be_bytes([fixed[4], fixed[5], fixed[6], fixed[7]]),
            ssrc: u32::from_be_bytes([fixed[8], fixed[9], fixed[10], fixed[11]]),
        };
        Some((header, payload))
    }
}

#[derive(Clone, Debug)]
pub struct RtpPacketizer {
    ssrc: u32,
    payload_type: u8,
    sequence_number: u16,
    timestamp: u32,
    frame_samples: u32,
    talkspurt_start: bool,
}

impl RtpPacketizer {
    pub fn new(ssrc: u32, payload_type: u8, frame_ms: u32) -> Self {
        Self {
            ssrc,
            payload_type,
            sequence_number: 0,
            timestamp: 0,
            frame_samples: samples_per_frame(frame_ms) as u32,
            talkspurt_start: true,
        }
    }

    pub fn opus(ssrc: u32, frame_ms: u32) -> Self {
        Self::new(ssrc, OPUS_PAYLOAD_TYPE, frame_ms)
    }

    pub fn next_header(&mut self) -> RtpHeader {
        let header = RtpHeader {
            payload_type: self.payload_type,
            marker: self.talkspurt_start,
            sequence_number: self.sequence_number,
            timestamp: self.timestamp,
            ssrc: self.ssrc,
        };
        self.talkspurt_start = false;
        self.sequence_number = self.sequence_number.wrapping_add(1);
        self.timestamp = self.timestamp.wrapping_add(self.frame_samples);
        header
    }

    pub fn packetize(&mut self, payload: &[u8]) -> Vec<u8> {
        let mut packet = Vec::with_capacity(RTP_HEADER_LEN + payload.len());
        packet.extend_from_slice(&self.next_header().to_bytes());
        packet.extend_from_slice(payload);
        packet
    }

    pub fn skip_frame(&mut self) {
        self.timestamp = self.timestamp.wrapping_add(self.frame_samples);
        self.talkspurt_start = true;
    }
}

pub fn ulaw_encode_sample(sample: i16) -> u8 {
    let mut magnitude = i32::from(sample);
    let sign = if magnitude < 0 {
        magnitude = -magnitude;
        0x80
    } else {
        0
    };
    magnitude = magnitude.min(ULAW_CLIP) + ULAW_BIAS;
    let mut exponent = 7;
    let mut mask = 0x4000;
    while exponent > 0 && magnitude & mask == 0 {
        exponent -= 1;
        mask >>= 1;
    }
    let mantissa = (magnitude >> (exponent + 3)) & 0x0F;
    !((sign | (exponent << 4) | mantissa) as u8)
}

pub fn ulaw_decode_sample(byte: u8) -> i16 {
    let value = i32::from(!byte);
    let exponent = (value >> 4) & 0x07;
    let mantissa = value & 0x0F;
    let magnitude = (((mantissa << 3) + ULAW_BIAS) << exponent) - ULAW_BIAS;
    if value & 0x80 != 0 {
        -magnitude as i16
    } else {
        magnitude as i16
    }
}

pub fn ulaw_encode(samples: &[i16]) -> Vec<u8> {
    samples.iter().copied().map(ulaw_encode_sample).collect()
}

pub fn ulaw_decode(bytes: &[u8]) -> Vec<i16> {
    bytes.iter().copied().map(ulaw_decode_sample).collect()
}

pub fn pcm_from_f32(samples: &[f32]) -> Vec<i16> {
    samples
        .iter()
        .map(|sample| (sample.clamp(-1.0, 1.0) * 32_767.0).round() as i16)
        .collect()
}

pub fn pcm_to_f32(samples: &[i16]) -> Vec<f32> {
    samples
        .iter()
        .map(|sample| f32::from(*sample) / 32_768.0)
        .collect()
}

#[derive(Clone, Debug)]
pub struct Concealer {
    frame_samples: usize,
    last_frame: Vec<i16>,
    consecutive_losses: u32,
    noise_state: u32,
}

impl Concealer {
    pub fn new(frame_ms: u32) -> Self {
        Self {
            frame_samples: samples_per_frame(frame_ms),
            last_frame: Vec::new(),
            consecutive_losses: 0,
            noise_state: 0x1234_5678,
        }
    }

    pub fn consecutive_losses(&self) -> u32 {
        self.consecutive_losses
    }

    pub fn accept(&mut self, frame: &[i16]) {
        self.last_frame.clear();
        self.last_frame.extend_from_slice(frame);
        self.consecutive_losses = 0;
    }

    fn comfort_noise(&mut self) -> i32 {
        self.noise_state = self
            .noise_state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        ((self.noise_state >> 16) as i32 % (2 * COMFORT_AMPLITUDE + 1)) - COMFORT_AMPLITUDE
    }

    pub fn conceal(&mut self) -> Vec<i16> {
        self.consecutive_losses = self.consecutive_losses.saturating_add(1);
        let gain = if self.consecutive_losses <= PLC_MAX_REPEATS {
            PLC_DECAY.powi(self.consecutive_losses as i32)
        } else {
            0.0
        };
        let length = if self.last_frame.is_empty() {
            self.frame_samples
        } else {
            self.last_frame.len()
        };
        let mut frame = Vec::with_capacity(length);
        for index in 0..length {
            let repeated = self.last_frame.get(index).copied().unwrap_or(0);
            let faded = (f32::from(repeated) * gain) as i32;
            let sample = faded + self.comfort_noise();
            frame.push(sample.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16);
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_sizes_match_48_khz() {
        assert_eq!(samples_per_frame(10), 480);
        assert_eq!(samples_per_frame(FRAME_MS), 960);
    }

    #[test]
    fn header_round_trips_through_twelve_bytes() {
        let header = RtpHeader {
            payload_type: OPUS_PAYLOAD_TYPE,
            marker: true,
            sequence_number: 65_535,
            timestamp: 0xDEAD_BEEF,
            ssrc: 0x0102_0304,
        };
        let bytes = header.to_bytes();
        assert_eq!(bytes.len(), 12);
        assert_eq!(bytes[0], 0x80);
        assert_eq!(bytes[1], 0x80 | 111);
        let mut packet = bytes.to_vec();
        packet.extend_from_slice(&[9, 8, 7]);
        let (parsed, payload) = RtpHeader::parse(&packet).expect("valid packet");
        assert_eq!(parsed, header);
        assert_eq!(payload, [9, 8, 7]);
    }

    #[test]
    fn parse_rejects_malformed_packets_and_skips_optional_parts() {
        assert!(RtpHeader::parse(&[0x80; 11]).is_none());
        let mut wrong_version = [0u8; 12];
        wrong_version[0] = 0x40;
        assert!(RtpHeader::parse(&wrong_version).is_none());

        let mut packet = vec![0x80 | 0x20 | 0x10 | 0x01, 111, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3];
        packet.extend_from_slice(&[0, 0, 0, 4]);
        packet.extend_from_slice(&[0xBE, 0xDE, 0, 1, 1, 2, 3, 4]);
        packet.extend_from_slice(&[42, 43, 0, 2]);
        let (header, payload) = RtpHeader::parse(&packet).expect("valid packet");
        assert_eq!(header.sequence_number, 1);
        assert_eq!(header.ssrc, 3);
        assert_eq!(payload, [42, 43]);

        let truncated = [0x90, 111, 0, 1, 0, 0, 0, 2, 0, 0, 0, 3, 0xBE];
        assert!(RtpHeader::parse(&truncated).is_none());
    }

    #[test]
    fn packetizer_advances_sequence_and_timestamp() {
        let mut packetizer = RtpPacketizer::opus(77, 20);
        let first = packetizer.packetize(&[1, 2, 3]);
        let second = packetizer.packetize(&[4]);
        let (first_header, first_payload) = RtpHeader::parse(&first).expect("first");
        let (second_header, _) = RtpHeader::parse(&second).expect("second");
        assert_eq!(first.len(), RTP_HEADER_LEN + 3);
        assert_eq!(first_payload, [1, 2, 3]);
        assert!(first_header.marker && !second_header.marker);
        assert_eq!(first_header.ssrc, 77);
        assert_eq!(second_header.sequence_number, 1);
        assert_eq!(second_header.timestamp, 960);

        packetizer.skip_frame();
        let third = packetizer.next_header();
        assert!(third.marker);
        assert_eq!(third.sequence_number, 2);
        assert_eq!(third.timestamp, 2_880);

        let mut ten_ms = RtpPacketizer::new(1, ULAW_PAYLOAD_TYPE, 10);
        ten_ms.next_header();
        assert_eq!(ten_ms.next_header().timestamp, 480);
    }

    #[test]
    fn ulaw_round_trip_stays_within_quantization_error() {
        assert_eq!(ulaw_encode_sample(0), 0xFF);
        assert_eq!(ulaw_decode_sample(0xFF), 0);
        for sample in [
            0i16,
            1,
            -1,
            100,
            -100,
            1_000,
            -1_000,
            12_345,
            -12_345,
            32_767,
            i16::MIN,
        ] {
            let decoded = i32::from(ulaw_decode_sample(ulaw_encode_sample(sample)));
            let original = i32::from(sample);
            let tolerance = (original.abs() + ULAW_BIAS) / 32 + 1;
            assert!(
                (decoded - original).abs() <= tolerance,
                "{sample} -> {decoded}"
            );
            assert!(decoded * original >= 0, "{sample} -> {decoded}");
        }
        let pcm = pcm_from_f32(&[0.0, 0.5, -0.5, 2.0]);
        assert_eq!(pcm, [0, 16_384, -16_384, 32_767]);
        let decoded = ulaw_decode(&ulaw_encode(&pcm));
        assert_eq!(decoded.len(), 4);
        assert!((pcm_to_f32(&decoded)[1] - 0.5).abs() < 0.02);
    }

    #[test]
    fn concealment_fades_out_then_emits_comfort_noise() {
        let mut concealer = Concealer::new(20);
        let warmup = concealer.conceal();
        assert_eq!(warmup.len(), 960);
        assert!(warmup.iter().all(|sample| sample.abs() <= 12));

        concealer.accept(&[8_000; 960]);
        assert_eq!(concealer.consecutive_losses(), 0);
        let first = concealer.conceal();
        let second = concealer.conceal();
        assert_eq!(first.len(), 960);
        assert!(first.iter().all(|sample| (sample - 4_000).abs() <= 12));
        assert!(second.iter().all(|sample| (sample - 2_000).abs() <= 12));
        for _ in 0..3 {
            concealer.conceal();
        }
        assert_eq!(concealer.consecutive_losses(), 5);
        let silent = concealer.conceal();
        assert!(silent.iter().all(|sample| sample.abs() <= 12));
        assert!(silent.iter().any(|sample| *sample != 0));
    }
}
