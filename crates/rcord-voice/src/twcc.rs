use crate::bandwidth::{BandwidthEstimator, PacketFeedback, MAX_KBPS, MIN_KBPS};
pub const RTP_HEADER_LEN: usize = 12;
pub const RTP_VERSION: u8 = 2;
use rcord_proto::voice::TRANSPORT_CC_EXTENSION_ID;

pub const RTCP_FEEDBACK_PACKET_TYPE: u8 = 205;
pub const TRANSPORT_CC_FORMAT: u8 = 15;
pub const SEND_HISTORY_CAPACITY: usize = 1024;
pub const MAX_FEEDBACK_STATUSES: usize = SEND_HISTORY_CAPACITY;
pub const TRANSPORT_SEQUENCE_LEN: usize = 2;

const RTP_EXTENSION_BIT: u8 = 0x10;
const RTP_CSRC_MASK: u8 = 0x0F;
const ONE_BYTE_EXTENSION_PROFILE: u16 = 0xBEDE;
const EXTENSION_PREAMBLE_LEN: usize = 4;
const EXTENSION_ID_RESERVED: u8 = 15;
const RTCP_PADDING_BIT: u8 = 0x20;
const RTCP_FORMAT_MASK: u8 = 0x1F;
const FEEDBACK_HEADER_LEN: usize = 20;
const FEEDBACK_LENGTH_AT: usize = 2;
const FEEDBACK_SENDER_SSRC_AT: usize = 4;
const FEEDBACK_BASE_SEQUENCE_AT: usize = 12;
const FEEDBACK_STATUS_COUNT_AT: usize = 14;
const FEEDBACK_REFERENCE_TIME_AT: usize = 16;
const CHUNK_LEN: usize = 2;
const CHUNK_VECTOR_BIT: u16 = 0x8000;
const CHUNK_TWO_BIT_SYMBOLS: u16 = 0x4000;
const CHUNK_RUN_LENGTH_MASK: u16 = 0x1FFF;
const CHUNK_SYMBOLS_MASK: u16 = 0x3FFF;
const ONE_BIT_SYMBOL_COUNT: u16 = 14;
const TWO_BIT_SYMBOL_COUNT: u16 = 7;
const SYMBOL_NOT_RECEIVED: u8 = 0;
const SYMBOL_SMALL_DELTA: u8 = 1;
const SYMBOL_LARGE_DELTA: u8 = 2;
const REFERENCE_TIME_MASK: u32 = 0x00FF_FFFF;
const REFERENCE_UNIT_MS: i64 = 64;
const TICKS_PER_MS: i64 = 4;

fn be_u16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*bytes.get(at..)?.first_chunk::<2>()?))
}

fn be_u32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(*bytes.get(at..)?.first_chunk::<4>()?))
}

pub fn is_rtcp_feedback(packet: &[u8]) -> bool {
    matches!(packet, [first, RTCP_FEEDBACK_PACKET_TYPE, ..] if first >> 6 == RTP_VERSION)
}

pub fn transport_sequence_offset(packet: &[u8]) -> Option<usize> {
    let first = *packet.first()?;
    if first >> 6 != RTP_VERSION || first & RTP_EXTENSION_BIT == 0 {
        return None;
    }
    let preamble_at = RTP_HEADER_LEN + usize::from(first & RTP_CSRC_MASK) * 4;
    if be_u16(packet, preamble_at)? != ONE_BYTE_EXTENSION_PROFILE {
        return None;
    }
    let body_at = preamble_at + EXTENSION_PREAMBLE_LEN;
    let body_len = usize::from(be_u16(packet, preamble_at + 2)?) * 4;
    let body = packet.get(body_at..body_at + body_len)?;
    let mut cursor = 0;
    while let Some(&lead) = body.get(cursor) {
        if lead == 0 {
            cursor += 1;
            continue;
        }
        let id = lead >> 4;
        if id == EXTENSION_ID_RESERVED {
            return None;
        }
        let value_at = cursor + 1;
        let value_len = usize::from(lead & 0x0F) + 1;
        body.get(value_at..value_at + value_len)?;
        if id == TRANSPORT_CC_EXTENSION_ID && value_len == TRANSPORT_SEQUENCE_LEN {
            return Some(body_at + value_at);
        }
        cursor = value_at + value_len;
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SlotState {
    Free,
    Pending,
    Lost,
}

#[derive(Clone, Copy)]
struct Slot {
    send_time_ms: u64,
    sequence_number: u16,
    size_bytes: u16,
    state: SlotState,
}

const FREE_SLOT: Slot = Slot {
    send_time_ms: 0,
    sequence_number: 0,
    size_bytes: 0,
    state: SlotState::Free,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SentPacket {
    pub send_time_ms: u64,
    pub size_bytes: u32,
    pub reported_lost: bool,
}

pub struct SendHistory {
    next_sequence: u16,
    slots: Box<[Slot]>,
}

impl Default for SendHistory {
    fn default() -> Self {
        Self {
            next_sequence: 0,
            slots: vec![FREE_SLOT; SEND_HISTORY_CAPACITY].into_boxed_slice(),
        }
    }
}

impl SendHistory {
    fn slot_index(sequence_number: u16) -> usize {
        usize::from(sequence_number) % SEND_HISTORY_CAPACITY
    }

    fn live_slot(&mut self, sequence_number: u16) -> Option<&mut Slot> {
        self.slots
            .get_mut(Self::slot_index(sequence_number))
            .filter(|slot| slot.state != SlotState::Free && slot.sequence_number == sequence_number)
    }

    pub fn record(&mut self, send_time_ms: u64, size_bytes: usize) -> u16 {
        let sequence_number = self.next_sequence;
        self.next_sequence = sequence_number.wrapping_add(1);
        if let Some(slot) = self.slots.get_mut(Self::slot_index(sequence_number)) {
            *slot = Slot {
                send_time_ms,
                sequence_number,
                size_bytes: u16::try_from(size_bytes).unwrap_or(u16::MAX),
                state: SlotState::Pending,
            };
        }
        sequence_number
    }

    pub fn acknowledge(&mut self, sequence_number: u16) -> Option<SentPacket> {
        let slot = self.live_slot(sequence_number)?;
        let sent = SentPacket {
            send_time_ms: slot.send_time_ms,
            size_bytes: u32::from(slot.size_bytes),
            reported_lost: slot.state == SlotState::Lost,
        };
        slot.state = SlotState::Free;
        Some(sent)
    }

    pub fn mark_lost(&mut self, sequence_number: u16) -> bool {
        match self.live_slot(sequence_number) {
            Some(slot) if slot.state == SlotState::Pending => {
                slot.state = SlotState::Lost;
                true
            }
            _ => false,
        }
    }
}

#[derive(Clone, Copy)]
enum Chunk {
    Run { symbol: u8, length: u16 },
    OneBit(u16),
    TwoBit(u16),
}

const EMPTY_CHUNK: Chunk = Chunk::Run {
    symbol: SYMBOL_NOT_RECEIVED,
    length: 0,
};

fn delta_len(symbol: u8) -> Option<usize> {
    match symbol {
        SYMBOL_NOT_RECEIVED => Some(0),
        SYMBOL_SMALL_DELTA => Some(1),
        SYMBOL_LARGE_DELTA => Some(2),
        _ => None,
    }
}

impl Chunk {
    fn decode(raw: [u8; CHUNK_LEN]) -> Self {
        let raw = u16::from_be_bytes(raw);
        if raw & CHUNK_VECTOR_BIT == 0 {
            Chunk::Run {
                symbol: ((raw >> 13) & 0x03) as u8,
                length: raw & CHUNK_RUN_LENGTH_MASK,
            }
        } else if raw & CHUNK_TWO_BIT_SYMBOLS == 0 {
            Chunk::OneBit(raw & CHUNK_SYMBOLS_MASK)
        } else {
            Chunk::TwoBit(raw & CHUNK_SYMBOLS_MASK)
        }
    }

    fn capacity(self) -> u16 {
        match self {
            Chunk::Run { length, .. } => length,
            Chunk::OneBit(_) => ONE_BIT_SYMBOL_COUNT,
            Chunk::TwoBit(_) => TWO_BIT_SYMBOL_COUNT,
        }
    }

    fn symbol(self, index: u16) -> Option<u8> {
        match self {
            Chunk::Run { symbol, length } => (index < length).then_some(symbol),
            Chunk::OneBit(bits) => {
                let shift = (ONE_BIT_SYMBOL_COUNT - 1).checked_sub(index)?;
                Some(((bits >> shift) & 0x01) as u8)
            }
            Chunk::TwoBit(bits) => {
                let shift = (TWO_BIT_SYMBOL_COUNT - 1).checked_sub(index)? * 2;
                Some(((bits >> shift) & 0x03) as u8)
            }
        }
    }

    fn delta_bytes(self, covered: u16) -> Option<usize> {
        match self {
            Chunk::Run { symbol, .. } => Some(delta_len(symbol)? * usize::from(covered)),
            _ => (0..covered).try_fold(0usize, |total, index| {
                Some(total + delta_len(self.symbol(index)?)?)
            }),
        }
    }
}

fn take_chunk(chunks: &mut &[u8]) -> Option<Chunk> {
    let (raw, rest) = chunks.split_first_chunk::<CHUNK_LEN>()?;
    *chunks = rest;
    Some(Chunk::decode(*raw))
}

fn measure(body: &[u8], status_count: u16) -> Option<(usize, usize)> {
    let mut remaining = status_count;
    let mut chunk_bytes = 0usize;
    let mut delta_bytes = 0usize;
    let mut chunks = body;
    while remaining > 0 {
        let chunk = take_chunk(&mut chunks)?;
        let covered = chunk.capacity().min(remaining);
        chunk_bytes += CHUNK_LEN;
        delta_bytes += chunk.delta_bytes(covered)?;
        remaining -= covered;
    }
    Some((chunk_bytes, delta_bytes))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PacketReport {
    pub sequence_number: u16,
    pub arrival_ticks: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TransportFeedback<'a> {
    pub sender_ssrc: u32,
    pub base_sequence: u16,
    pub status_count: u16,
    pub reference_time: u32,
    chunks: &'a [u8],
    deltas: &'a [u8],
}

impl<'a> TransportFeedback<'a> {
    pub fn parse(packet: &'a [u8]) -> Option<Self> {
        let first = *packet.first()?;
        if !is_rtcp_feedback(packet) || first & RTCP_FORMAT_MASK != TRANSPORT_CC_FORMAT {
            return None;
        }
        let declared_len = (usize::from(be_u16(packet, FEEDBACK_LENGTH_AT)?) + 1) * 4;
        let sender_ssrc = be_u32(packet, FEEDBACK_SENDER_SSRC_AT)?;
        let base_sequence = be_u16(packet, FEEDBACK_BASE_SEQUENCE_AT)?;
        let status_count = be_u16(packet, FEEDBACK_STATUS_COUNT_AT)?;
        let reference_time = be_u32(packet, FEEDBACK_REFERENCE_TIME_AT)? >> 8;
        if status_count == 0 || usize::from(status_count) > MAX_FEEDBACK_STATUSES {
            return None;
        }
        let mut body = packet.get(FEEDBACK_HEADER_LEN..declared_len)?;
        if first & RTCP_PADDING_BIT != 0 {
            let padding = usize::from(*body.last()?);
            if padding == 0 {
                return None;
            }
            body = body.get(..body.len().checked_sub(padding)?)?;
        }
        let (chunk_bytes, delta_bytes) = measure(body, status_count)?;
        let (chunks, rest) = body.split_at_checked(chunk_bytes)?;
        let deltas = rest.get(..delta_bytes)?;
        Some(Self {
            sender_ssrc,
            base_sequence,
            status_count,
            reference_time,
            chunks,
            deltas,
        })
    }

    pub fn reports(&self) -> Reports<'a> {
        Reports {
            chunks: self.chunks,
            deltas: self.deltas,
            chunk: EMPTY_CHUNK,
            position: 0,
            sequence_number: self.base_sequence,
            remaining: self.status_count,
            ticks: 0,
        }
    }
}

pub struct Reports<'a> {
    chunks: &'a [u8],
    deltas: &'a [u8],
    chunk: Chunk,
    position: u16,
    sequence_number: u16,
    remaining: u16,
    ticks: i64,
}

impl Reports<'_> {
    fn take_delta(&mut self, symbol: u8) -> Option<i64> {
        if symbol == SYMBOL_SMALL_DELTA {
            let (delta, rest) = self.deltas.split_first()?;
            self.deltas = rest;
            Some(i64::from(*delta))
        } else {
            let (delta, rest) = self.deltas.split_first_chunk::<2>()?;
            self.deltas = rest;
            Some(i64::from(i16::from_be_bytes(*delta)))
        }
    }
}

impl Iterator for Reports<'_> {
    type Item = PacketReport;

    fn next(&mut self) -> Option<PacketReport> {
        if self.remaining == 0 {
            return None;
        }
        while self.position >= self.chunk.capacity() {
            self.chunk = take_chunk(&mut self.chunks)?;
            self.position = 0;
        }
        let symbol = self.chunk.symbol(self.position)?;
        let arrival_ticks = match symbol {
            SYMBOL_NOT_RECEIVED => None,
            SYMBOL_SMALL_DELTA | SYMBOL_LARGE_DELTA => {
                self.ticks += self.take_delta(symbol)?;
                Some(self.ticks)
            }
            _ => return None,
        };
        let sequence_number = self.sequence_number;
        self.sequence_number = sequence_number.wrapping_add(1);
        self.position += 1;
        self.remaining -= 1;
        Some(PacketReport {
            sequence_number,
            arrival_ticks,
        })
    }
}

#[derive(Clone, Copy)]
struct ReferencePoint {
    reference_time: u32,
    local_ms: i64,
}

#[derive(Default)]
pub struct Downlink {
    history: SendHistory,
    estimator: BandwidthEstimator,
    reference: Option<ReferencePoint>,
    congestion_kbps: Option<u32>,
}

impl Downlink {
    pub fn stamp(&mut self, now_ms: u64, size_bytes: usize) -> u16 {
        self.history.record(now_ms, size_bytes)
    }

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

    fn reference_ms(&mut self, reference_time: u32, now_ms: u64) -> i64 {
        let local_ms = match self.reference {
            None => i64::try_from(now_ms).unwrap_or(i64::MAX),
            Some(point) => {
                let forward =
                    reference_time.wrapping_sub(point.reference_time) & REFERENCE_TIME_MASK;
                let step = if forward > REFERENCE_TIME_MASK / 2 {
                    i64::from(forward) - i64::from(REFERENCE_TIME_MASK) - 1
                } else {
                    i64::from(forward)
                };
                point.local_ms.saturating_add(step * REFERENCE_UNIT_MS)
            }
        };
        self.reference = Some(ReferencePoint {
            reference_time,
            local_ms,
        });
        local_ms
    }

    pub fn on_receiver_report(&mut self, lost: u32, total: u32, rtt_ms: Option<u32>, now_ms: u64) {
        self.estimator.report_loss(lost, total, now_ms);
        if let Some(rtt_ms) = rtt_ms {
            self.estimator.observe_delay(rtt_ms / 2);
        }
    }

    pub fn on_feedback(&mut self, feedback: &TransportFeedback<'_>, now_ms: u64) {
        let reference_ms = self.reference_ms(feedback.reference_time, now_ms);
        let mut lost = 0u32;
        let mut total = 0u32;
        for report in feedback.reports() {
            let Some(ticks) = report.arrival_ticks else {
                if self.history.mark_lost(report.sequence_number) {
                    lost += 1;
                    total += 1;
                }
                continue;
            };
            let Some(sent) = self.history.acknowledge(report.sequence_number) else {
                continue;
            };
            if !sent.reported_lost {
                total += 1;
            }
            let arrival_ms =
                reference_ms.saturating_add((ticks + TICKS_PER_MS / 2).div_euclid(TICKS_PER_MS));
            self.estimator.observe_packet(PacketFeedback {
                send_time_ms: sent.send_time_ms,
                arrival_time_ms: u64::try_from(arrival_ms).unwrap_or(0),
                size_bytes: sent.size_bytes,
            });
        }
        self.estimator.report_loss(lost, total, now_ms);
    }
}

#[cfg(test)]
pub(crate) fn encode_feedback(
    sender_ssrc: u32,
    base_sequence: u16,
    status_count: u16,
    reference_time: u32,
    chunks: &[u16],
    deltas: &[u8],
) -> Vec<u8> {
    let mut packet = vec![0x80 | TRANSPORT_CC_FORMAT, RTCP_FEEDBACK_PACKET_TYPE, 0, 0];
    packet.extend_from_slice(&sender_ssrc.to_be_bytes());
    packet.extend_from_slice(&0u32.to_be_bytes());
    packet.extend_from_slice(&base_sequence.to_be_bytes());
    packet.extend_from_slice(&status_count.to_be_bytes());
    packet.extend_from_slice(&reference_time.to_be_bytes()[1..]);
    packet.push(0);
    for chunk in chunks {
        packet.extend_from_slice(&chunk.to_be_bytes());
    }
    packet.extend_from_slice(deltas);
    let padding = (4 - packet.len() % 4) % 4;
    if padding > 0 {
        packet[0] |= RTCP_PADDING_BIT;
        packet.resize(packet.len() + padding - 1, 0);
        packet.push(padding as u8);
    }
    let words = (packet.len() / 4 - 1) as u16;
    packet[2..4].copy_from_slice(&words.to_be_bytes());
    packet
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bandwidth::{BandwidthUsage, START_KBPS};

    const HAND_BUILT: [u8; 40] = [
        0x8F, 0xCD, 0x00, 0x09, 0x00, 0x00, 0x00, 0x16, 0x00, 0x00, 0x00, 0x0B, 0x00, 0x64, 0x00,
        0x10, 0x00, 0x01, 0x02, 0x07, 0x20, 0x03, 0x00, 0x02, 0xD8, 0x90, 0xAC, 0x00, 0x04, 0x08,
        0x0C, 0x28, 0x03, 0xE8, 0xFF, 0xF8, 0xFF, 0x01, 0x02, 0x03,
    ];

    fn extension_packet(csrc_count: u8, extension: &[u8]) -> Vec<u8> {
        assert_eq!(extension.len() % 4, 0);
        let mut packet = vec![0x90 | csrc_count, 111, 0, 1, 0, 0, 3, 192, 0, 0, 0, 11];
        packet.resize(packet.len() + usize::from(csrc_count) * 4, 0xCC);
        packet.extend_from_slice(&ONE_BYTE_EXTENSION_PROFILE.to_be_bytes());
        packet.extend_from_slice(&((extension.len() / 4) as u16).to_be_bytes());
        packet.extend_from_slice(extension);
        packet.extend_from_slice(&[0xAA; 20]);
        packet
    }

    fn transport_element() -> u8 {
        (TRANSPORT_CC_EXTENSION_ID << 4) | 1
    }

    fn reports(packet: &[u8]) -> Vec<(u16, Option<i64>)> {
        TransportFeedback::parse(packet)
            .expect("well-formed feedback")
            .reports()
            .map(|report| (report.sequence_number, report.arrival_ticks))
            .collect()
    }

    #[test]
    fn demultiplexes_rtcp_feedback_from_rtp_and_control() {
        assert!(is_rtcp_feedback(&HAND_BUILT));
        assert!(is_rtcp_feedback(&[0x81, 205]));
        assert!(!is_rtcp_feedback(&[0x80, 111, 0, 1]));
        assert!(!is_rtcp_feedback(&[0x80, 200]));
        assert!(!is_rtcp_feedback(&[0x4F, 205]));
        assert!(!is_rtcp_feedback(b"{\"op\":\"PING\"}"));
        assert!(!is_rtcp_feedback(&[0x8F]));
        assert!(!is_rtcp_feedback(&[]));
    }

    #[test]
    fn locates_the_transport_sequence_extension() {
        let element = transport_element();
        let plain = extension_packet(0, &[element, 0x12, 0x34, 0]);
        assert_eq!(transport_sequence_offset(&plain), Some(17));
        assert_eq!(plain[17..19], [0x12, 0x34]);

        let with_csrc = extension_packet(2, &[element, 0x12, 0x34, 0]);
        assert_eq!(transport_sequence_offset(&with_csrc), Some(25));

        let after_others = extension_packet(
            0,
            &[0x10, 0x7F, 0, 0x52, 1, 2, 3, element, 0xAB, 0xCD, 0, 0],
        );
        assert_eq!(transport_sequence_offset(&after_others), Some(24));
        assert_eq!(after_others[24..26], [0xAB, 0xCD]);

        let absent = extension_packet(0, &[0x10, 0x7F, 0, 0]);
        assert_eq!(transport_sequence_offset(&absent), None);
        let wrong_length = extension_packet(0, &[(TRANSPORT_CC_EXTENSION_ID << 4) | 2, 1, 2, 3]);
        assert_eq!(transport_sequence_offset(&wrong_length), None);
        let after_reserved = extension_packet(0, &[0xF0, element, 0x12, 0x34]);
        assert_eq!(transport_sequence_offset(&after_reserved), None);
        let overflowing = extension_packet(0, &[0x10, 0, 0, element]);
        assert_eq!(transport_sequence_offset(&overflowing), None);

        let mut no_extension_bit = plain.clone();
        no_extension_bit[0] = 0x80;
        assert_eq!(transport_sequence_offset(&no_extension_bit), None);
        let mut two_byte_profile = plain.clone();
        two_byte_profile[12..14].copy_from_slice(&[0x10, 0x00]);
        assert_eq!(transport_sequence_offset(&two_byte_profile), None);
        let mut wrong_version = plain.clone();
        wrong_version[0] = 0x50;
        assert_eq!(transport_sequence_offset(&wrong_version), None);
        for len in 0..20 {
            assert_eq!(transport_sequence_offset(&plain[..len]), None, "{len}");
        }
        assert_eq!(transport_sequence_offset(&plain[..20]), Some(17));
    }

    #[test]
    fn parses_run_length_and_status_vector_chunks_with_small_and_large_deltas() {
        let feedback = TransportFeedback::parse(&HAND_BUILT).expect("well-formed feedback");
        assert_eq!(feedback.sender_ssrc, 22);
        assert_eq!(feedback.base_sequence, 100);
        assert_eq!(feedback.status_count, 16);
        assert_eq!(feedback.reference_time, 0x0102);
        assert_eq!(
            reports(&HAND_BUILT),
            [
                (100, Some(4)),
                (101, Some(12)),
                (102, Some(24)),
                (103, None),
                (104, None),
                (105, Some(64)),
                (106, Some(1_064)),
                (107, None),
                (108, Some(1_056)),
                (109, Some(1_311)),
                (110, None),
                (111, None),
                (112, Some(1_312)),
                (113, None),
                (114, Some(1_314)),
                (115, Some(1_317)),
            ]
        );
        let rebuilt = encode_feedback(
            22,
            100,
            16,
            0x0102,
            &[0x2003, 0x0002, 0xD890, 0xAC00],
            &HAND_BUILT[28..],
        );
        assert_eq!(reports(&rebuilt), reports(&HAND_BUILT));
    }

    #[test]
    fn sequence_numbers_wrap_and_padding_is_skipped() {
        let packet = encode_feedback(1, 65_534, 4, 0, &[0x2004], &[1, 1, 1, 1]);
        assert_eq!(
            reports(&packet),
            [
                (65_534, Some(1)),
                (65_535, Some(2)),
                (0, Some(3)),
                (1, Some(4))
            ]
        );
        let padded = encode_feedback(1, 7, 3, 0, &[0x2003], &[8, 8, 8]);
        assert_eq!(padded.len(), 28);
        assert_eq!(padded[0] & RTCP_PADDING_BIT, RTCP_PADDING_BIT);
        assert_eq!(
            reports(&padded),
            [(7, Some(8)), (8, Some(16)), (9, Some(24))]
        );
        let mut trailing = HAND_BUILT.to_vec();
        trailing.extend_from_slice(&[0x80, 201, 0, 0]);
        assert_eq!(reports(&trailing), reports(&HAND_BUILT));
    }

    #[test]
    fn rejects_truncated_and_malformed_feedback() {
        for len in 0..HAND_BUILT.len() {
            assert!(
                TransportFeedback::parse(&HAND_BUILT[..len]).is_none(),
                "{len}"
            );
        }
        for (len, words) in [(36usize, 8u8), (32, 7), (28, 6), (24, 5), (20, 4)] {
            let mut shortened = HAND_BUILT[..len].to_vec();
            shortened[3] = words;
            assert!(TransportFeedback::parse(&shortened).is_none(), "{len}");
        }
        let mut overlong = HAND_BUILT;
        overlong[3] = 0x0A;
        assert!(TransportFeedback::parse(&overlong).is_none());
        let mut tiny_length = HAND_BUILT;
        tiny_length[3] = 0x00;
        assert!(TransportFeedback::parse(&tiny_length).is_none());

        let mut wrong_format = HAND_BUILT;
        wrong_format[0] = 0x81;
        assert!(TransportFeedback::parse(&wrong_format).is_none());
        let mut wrong_type = HAND_BUILT;
        wrong_type[1] = 206;
        assert!(TransportFeedback::parse(&wrong_type).is_none());
        let mut wrong_version = HAND_BUILT;
        wrong_version[0] = 0x4F;
        assert!(TransportFeedback::parse(&wrong_version).is_none());
        let mut no_status = HAND_BUILT;
        no_status[14..16].copy_from_slice(&[0, 0]);
        assert!(TransportFeedback::parse(&no_status).is_none());
        let mut uncovered_statuses = HAND_BUILT;
        uncovered_statuses[14..16].copy_from_slice(&[0x00, 0x1D]);
        assert!(TransportFeedback::parse(&uncovered_statuses).is_none());

        let limit = MAX_FEEDBACK_STATUSES as u16;
        let at_limit = encode_feedback(1, 0, limit, 0, &[limit], &[]);
        let feedback = TransportFeedback::parse(&at_limit).expect("feedback at the limit");
        assert_eq!(feedback.reports().count(), MAX_FEEDBACK_STATUSES);
        let over_limit = encode_feedback(1, 0, limit + 1, 0, &[limit + 1], &[]);
        assert!(TransportFeedback::parse(&over_limit).is_none());

        assert!(TransportFeedback::parse(&encode_feedback(1, 0, 4, 0, &[0x6004], &[])).is_none());
        assert!(TransportFeedback::parse(&encode_feedback(1, 0, 2, 0, &[0xF000], &[])).is_none());
        assert!(
            TransportFeedback::parse(&encode_feedback(1, 0, 4, 0, &[0x2004], &[1, 2, 3])).is_none()
        );
        assert!(
            TransportFeedback::parse(&encode_feedback(1, 0, 4, 0, &[0x0000, 0x0000], &[]))
                .is_none()
        );

        let mut zero_padding = encode_feedback(1, 7, 3, 0, &[0x2003], &[8, 8, 8]);
        zero_padding[27] = 0;
        assert!(TransportFeedback::parse(&zero_padding).is_none());
        let mut huge_padding = encode_feedback(1, 7, 3, 0, &[0x2003], &[8, 8, 8]);
        huge_padding[27] = 200;
        assert!(TransportFeedback::parse(&huge_padding).is_none());
    }

    #[test]
    fn send_history_matches_wrapping_sequence_numbers_once() {
        let mut history = SendHistory::default();
        assert_eq!(history.record(1_000, 172), 0);
        assert_eq!(history.record(1_020, 90_000), 1);
        assert_eq!(history.record(1_040, 60), 2);
        assert_eq!(
            history.acknowledge(0),
            Some(SentPacket {
                send_time_ms: 1_000,
                size_bytes: 172,
                reported_lost: false,
            })
        );
        assert_eq!(history.acknowledge(0), None);
        assert_eq!(
            history.acknowledge(1).map(|sent| sent.size_bytes),
            Some(65_535)
        );
        assert!(history.mark_lost(2));
        assert!(!history.mark_lost(2));
        assert_eq!(
            history.acknowledge(2),
            Some(SentPacket {
                send_time_ms: 1_040,
                size_bytes: 60,
                reported_lost: true,
            })
        );
        assert!(!history.mark_lost(2));
        assert!(!history.mark_lost(9));
        assert_eq!(history.acknowledge(9), None);

        for expected in 3..=u16::MAX {
            assert_eq!(history.record(u64::from(expected), 100), expected);
        }
        assert_eq!(history.record(70_000, 100), 0);
        assert_eq!(history.record(70_001, 100), 1);
        assert_eq!(
            history.acknowledge(0).map(|sent| sent.send_time_ms),
            Some(70_000)
        );
        assert_eq!(history.acknowledge(1_024), None);
        let oldest = u16::MAX - (SEND_HISTORY_CAPACITY as u16 - 3);
        assert_eq!(history.acknowledge(oldest - 1), None);
        assert_eq!(
            history.acknowledge(oldest).map(|sent| sent.send_time_ms),
            Some(u64::from(oldest))
        );
    }

    #[test]
    fn feedback_feeds_the_estimator_with_matched_packets() {
        let mut downlink = Downlink::default();
        for index in 0..30u64 {
            assert_eq!(downlink.stamp(10_000 + index * 20, 1_250), index as u16);
        }
        assert_eq!(downlink.estimate_kbps(), START_KBPS);

        let deltas = [80u8; 30];
        let received = encode_feedback(9, 0, 30, 500, &[0x2000 | 30], &deltas);
        let feedback = TransportFeedback::parse(&received).expect("feedback");
        downlink.on_feedback(&feedback, 11_000);
        assert_eq!(downlink.estimator.received_kbps(), Some(520));
        assert!(downlink.estimator.queue_delay_ms() < 1.0);
        let grown = downlink.estimate_kbps();
        assert!(grown > START_KBPS);

        downlink.on_feedback(&feedback, 11_100);
        assert_eq!(downlink.estimate_kbps(), grown);

        let unknown = encode_feedback(9, 5_000, 30, 520, &[0x2000 | 30], &deltas);
        let feedback = TransportFeedback::parse(&unknown).expect("feedback");
        downlink.on_feedback(&feedback, 12_500);
        assert_eq!(downlink.estimate_kbps(), grown);
    }

    #[test]
    fn receiver_reports_feed_the_downlink_estimate() {
        let mut healthy = Downlink::default();
        healthy.on_receiver_report(0, 50, Some(20), 1_000);
        assert!(healthy.estimate_kbps() > START_KBPS);

        let mut lossy = Downlink::default();
        lossy.on_receiver_report(10, 50, None, 1_000);
        let lowered = lossy.estimate_kbps();
        assert!(lowered < START_KBPS, "{lowered}");
        lossy.on_receiver_report(0, 10, None, 1_100);
        assert_eq!(lossy.estimate_kbps(), lowered);

        let mut delayed = Downlink::default();
        delayed.on_receiver_report(0, 5, Some(400), 1_000);
        assert!(delayed.estimate_kbps() < START_KBPS);
    }

    #[test]
    fn the_congestion_controller_estimate_takes_precedence_while_it_lasts() {
        let mut downlink = Downlink::default();
        assert_eq!(downlink.congestion_kbps(), None);
        downlink.on_congestion_estimate(Some(4_500));
        assert_eq!(downlink.estimate_kbps(), 4_500);
        assert_eq!(downlink.estimator.estimate_kbps(), START_KBPS);
        downlink.on_receiver_report(10, 50, None, 1_000);
        assert_eq!(downlink.estimate_kbps(), 4_500);
        assert!(downlink.estimator.estimate_kbps() < START_KBPS);
        downlink.on_congestion_estimate(Some(u32::MAX));
        assert_eq!(downlink.estimate_kbps(), crate::bandwidth::MAX_KBPS);
        downlink.on_congestion_estimate(Some(1));
        assert_eq!(downlink.estimate_kbps(), crate::bandwidth::MIN_KBPS);
        downlink.on_congestion_estimate(None);
        assert_eq!(downlink.estimate_kbps(), downlink.estimator.estimate_kbps());
    }

    #[test]
    fn reference_time_is_unwrapped_across_the_24_bit_boundary() {
        let mut downlink = Downlink::default();
        assert_eq!(downlink.reference_ms(0x00FF_FFFE, 50_000), 50_000);
        assert_eq!(downlink.reference_ms(0x00FF_FFFF, 60_000), 50_064);
        assert_eq!(downlink.reference_ms(0x0000_0001, 70_000), 50_192);
        assert_eq!(downlink.reference_ms(0x00FF_FFFF, 80_000), 50_064);
        assert_eq!(downlink.reference_ms(0x0000_0011, 90_000), 51_216);
    }

    #[test]
    fn reported_losses_are_counted_once_and_late_arrivals_still_feed_the_delay_model() {
        let mut downlink = Downlink::default();
        for index in 0..40u64 {
            downlink.stamp(index * 20, 200);
        }
        let half_lost = encode_feedback(9, 0, 40, 0, &[0x2000 | 20, 20], &[80u8; 20]);
        let feedback = TransportFeedback::parse(&half_lost).expect("feedback");
        downlink.on_feedback(&feedback, 1_000);
        let reduced = downlink.estimate_kbps();
        assert!(reduced < START_KBPS);
        assert!(reduced > START_KBPS / 2);

        downlink.on_feedback(&feedback, 3_000);
        assert_eq!(downlink.estimate_kbps(), reduced);

        let late = encode_feedback(9, 20, 20, 20, &[0x2000 | 20], &[80u8; 20]);
        let feedback = TransportFeedback::parse(&late).expect("feedback");
        downlink.on_feedback(&feedback, 5_000);
        assert_eq!(downlink.estimator.usage(), BandwidthUsage::Overuse);
        assert!(downlink.estimate_kbps() < reduced);
        assert_eq!(downlink.history.acknowledge(20), None);
        assert!(!downlink.history.mark_lost(39));
    }
}
