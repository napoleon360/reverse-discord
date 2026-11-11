use std::collections::VecDeque;

pub const MIN_TARGET_MS: u32 = 20;
pub const MAX_TARGET_MS: u32 = 60;

const MAX_BUFFERED_FRAMES: usize = 50;
const MAX_CONCEALED_GAP: u16 = 5;
const MAX_DEVIATION_MS: f64 = 200.0;
const JITTER_GAIN: f64 = 1.0 / 16.0;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Playout {
    Frame(Vec<u8>),
    Missing,
    Buffering,
}

pub fn seq_precedes(earlier: u16, later: u16) -> bool {
    earlier != later && later.wrapping_sub(earlier) < 0x8000
}

pub struct JitterBuffer {
    pub target_ms: u32,
    frame_ms: u32,
    frames: VecDeque<(u16, Vec<u8>)>,
    next_seq: Option<u16>,
    playing: bool,
    jitter_ms: f64,
    last_arrival: Option<(u16, u64)>,
}

impl Default for JitterBuffer {
    fn default() -> Self {
        Self::new(20)
    }
}

impl JitterBuffer {
    pub fn new(frame_ms: u32) -> Self {
        Self {
            target_ms: MIN_TARGET_MS,
            frame_ms: frame_ms.clamp(1, MAX_TARGET_MS),
            frames: VecDeque::new(),
            next_seq: None,
            playing: false,
            jitter_ms: 0.0,
            last_arrival: None,
        }
    }

    pub fn len(&self) -> usize {
        self.frames.len()
    }

    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    pub fn buffered_ms(&self) -> u32 {
        self.frames.len() as u32 * self.frame_ms
    }

    pub fn jitter_ms(&self) -> f64 {
        self.jitter_ms
    }

    pub fn reset(&mut self) {
        self.frames.clear();
        self.next_seq = None;
        self.playing = false;
        self.jitter_ms = 0.0;
        self.last_arrival = None;
        self.target_ms = MIN_TARGET_MS;
    }

    fn observe_arrival(&mut self, seq: u16, arrival_ms: u64) {
        match self.last_arrival {
            Some((last_seq, last_ms)) if seq_precedes(last_seq, seq) => {
                let expected = u64::from(seq.wrapping_sub(last_seq)) * u64::from(self.frame_ms);
                let actual = arrival_ms.saturating_sub(last_ms);
                let deviation = (actual.abs_diff(expected) as f64).min(MAX_DEVIATION_MS);
                self.jitter_ms += (deviation - self.jitter_ms) * JITTER_GAIN;
                self.last_arrival = Some((seq, arrival_ms));
            }
            Some(_) => {}
            None => self.last_arrival = Some((seq, arrival_ms)),
        }
        let wanted = f64::from(MIN_TARGET_MS) + 2.0 * self.jitter_ms;
        self.target_ms = (wanted.round() as u32).clamp(MIN_TARGET_MS, MAX_TARGET_MS);
    }

    pub fn push(&mut self, seq: u16, payload: Vec<u8>, arrival_ms: u64) -> bool {
        self.observe_arrival(seq, arrival_ms);
        if self.next_seq.is_some_and(|next| seq_precedes(seq, next)) {
            return false;
        }
        let anchor = self
            .frames
            .iter()
            .rposition(|(queued, _)| !seq_precedes(seq, *queued));
        let index = match anchor {
            Some(found) if self.frames[found].0 == seq => return false,
            Some(found) => found + 1,
            None => 0,
        };
        self.frames.insert(index, (seq, payload));
        if self.frames.len() > MAX_BUFFERED_FRAMES {
            if let Some((dropped, _)) = self.frames.pop_front() {
                self.next_seq = Some(dropped.wrapping_add(1));
            }
        }
        true
    }

    pub fn pop(&mut self) -> Playout {
        if !self.playing {
            if self.buffered_ms() < self.target_ms {
                return Playout::Buffering;
            }
            self.playing = true;
        }
        let Some(front_seq) = self.frames.front().map(|(seq, _)| *seq) else {
            self.playing = false;
            return Playout::Buffering;
        };
        let mut expected = self.next_seq.unwrap_or(front_seq);
        if front_seq.wrapping_sub(expected) > MAX_CONCEALED_GAP {
            expected = front_seq;
        }
        self.next_seq = Some(expected.wrapping_add(1));
        if front_seq != expected {
            return Playout::Missing;
        }
        match self.frames.pop_front() {
            Some((_, payload)) => Playout::Frame(payload),
            None => Playout::Buffering,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(tag: u8) -> Vec<u8> {
        vec![tag]
    }

    fn drain(buffer: &mut JitterBuffer, count: usize) -> Vec<Playout> {
        (0..count).map(|_| buffer.pop()).collect()
    }

    #[test]
    fn compares_sequence_numbers_across_the_wrap() {
        assert!(seq_precedes(1, 2));
        assert!(!seq_precedes(2, 1));
        assert!(!seq_precedes(7, 7));
        assert!(seq_precedes(65_535, 0));
        assert!(seq_precedes(65_530, 3));
        assert!(!seq_precedes(3, 65_530));
    }

    #[test]
    fn reorders_frames_and_drops_duplicates() {
        let mut buffer = JitterBuffer::default();
        assert_eq!(buffer.pop(), Playout::Buffering);
        assert!(buffer.push(10, frame(10), 0));
        assert!(buffer.push(12, frame(12), 40));
        assert!(buffer.push(11, frame(11), 45));
        assert!(!buffer.push(12, frame(99), 50));
        assert_eq!(buffer.len(), 3);
        assert_eq!(
            drain(&mut buffer, 4),
            [
                Playout::Frame(frame(10)),
                Playout::Frame(frame(11)),
                Playout::Frame(frame(12)),
                Playout::Buffering,
            ]
        );
        assert!(buffer.is_empty());
        assert!(!buffer.push(11, frame(11), 60));
    }

    #[test]
    fn orders_across_the_sequence_wrap_and_reports_gaps() {
        let mut buffer = JitterBuffer::default();
        assert!(buffer.push(0, frame(2), 40));
        assert!(buffer.push(65_534, frame(0), 0));
        assert!(buffer.push(1, frame(3), 60));
        assert_eq!(
            drain(&mut buffer, 4),
            [
                Playout::Frame(frame(0)),
                Playout::Missing,
                Playout::Frame(frame(2)),
                Playout::Frame(frame(3)),
            ]
        );
        assert!(buffer.push(500, frame(9), 80));
        assert_eq!(buffer.pop(), Playout::Frame(frame(9)));
    }

    #[test]
    fn target_adapts_between_20_and_60_ms() {
        let mut steady = JitterBuffer::default();
        for index in 0..50u16 {
            steady.push(index, frame(0), u64::from(index) * 20);
            steady.pop();
        }
        assert_eq!(steady.target_ms, MIN_TARGET_MS);
        assert!(steady.jitter_ms() < 0.001);

        let mut bursty = JitterBuffer::default();
        let mut arrival = 0u64;
        for index in 0..200u16 {
            arrival += if index % 2 == 0 { 0 } else { 40 };
            bursty.push(index, frame(0), arrival);
            bursty.pop();
        }
        assert_eq!(bursty.target_ms, MAX_TARGET_MS);
        assert!(bursty.buffered_ms() <= MAX_BUFFERED_FRAMES as u32 * 20);

        let mut recovering = bursty;
        for index in 200..500u16 {
            arrival += 20;
            recovering.push(index, frame(0), arrival);
            recovering.pop();
        }
        assert_eq!(recovering.target_ms, MIN_TARGET_MS);
        recovering.reset();
        assert!(recovering.is_empty());
    }

    #[test]
    fn waits_for_the_target_depth_and_caps_the_backlog() {
        let mut buffer = JitterBuffer::new(10);
        assert!(buffer.push(1, frame(1), 0));
        assert_eq!(buffer.pop(), Playout::Buffering);
        assert!(buffer.push(2, frame(2), 10));
        assert_eq!(buffer.pop(), Playout::Frame(frame(1)));

        let mut flooded = JitterBuffer::default();
        for index in 0..60u16 {
            flooded.push(index, frame(index as u8), u64::from(index) * 20);
        }
        assert_eq!(flooded.len(), MAX_BUFFERED_FRAMES);
        assert_eq!(flooded.pop(), Playout::Frame(frame(10)));
    }
}
