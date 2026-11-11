pub const MAX_DROPOUT: u16 = 3000;
pub const MAX_MISORDER: u16 = 100;
const LATE_FLOOR: u16 = u16::MAX - MAX_MISORDER + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SequenceStep {
    First,
    Advance { lost: u16 },
    Duplicate,
    Late,
    Restart,
}

pub fn sequence_step(previous: Option<u16>, current: u16) -> SequenceStep {
    let Some(previous) = previous else {
        return SequenceStep::First;
    };
    match current.wrapping_sub(previous) {
        0 => SequenceStep::Duplicate,
        delta @ 1..=MAX_DROPOUT => SequenceStep::Advance { lost: delta - 1 },
        LATE_FLOOR..=u16::MAX => SequenceStep::Late,
        _ => SequenceStep::Restart,
    }
}

pub fn arrival_rtp_units(arrival_ms: u64, clock_rate: u32) -> u32 {
    (arrival_ms.wrapping_mul(u64::from(clock_rate)) / 1000) as u32
}

pub fn jitter_update(jitter: f64, previous_transit: u32, transit: u32) -> f64 {
    let deviation = (transit.wrapping_sub(previous_transit) as i32).unsigned_abs();
    jitter + (f64::from(deviation) - jitter) / 16.0
}

#[derive(Default, Clone, Debug)]
pub struct StreamStats {
    pub packets_received: u64,
    pub packets_lost: u64,
    pub packets_duplicated: u64,
    pub packets_reordered: u64,
    pub jitter: f64,
    last_transit: Option<u32>,
}

impl StreamStats {
    pub fn observe(
        &mut self,
        previous_seq: Option<u16>,
        seq: u16,
        rtp_timestamp: u32,
        arrival_ms: u64,
        clock_rate: u32,
    ) -> SequenceStep {
        let step = sequence_step(previous_seq, seq);
        match step {
            SequenceStep::Duplicate => {
                self.packets_duplicated += 1;
                return step;
            }
            SequenceStep::Late => {
                self.packets_reordered += 1;
                self.packets_received += 1;
                self.packets_lost = self.packets_lost.saturating_sub(1);
                return step;
            }
            SequenceStep::Advance { lost } => self.packets_lost += u64::from(lost),
            SequenceStep::Restart => self.last_transit = None,
            SequenceStep::First => {}
        }
        self.packets_received += 1;
        let transit = arrival_rtp_units(arrival_ms, clock_rate).wrapping_sub(rtp_timestamp);
        if let Some(previous) = self.last_transit {
            self.jitter = jitter_update(self.jitter, previous, transit);
        }
        self.last_transit = Some(transit);
        step
    }

    pub fn loss_ratio(&self) -> f64 {
        let expected = self.packets_received + self.packets_lost;
        if expected == 0 {
            0.0
        } else {
            self.packets_lost as f64 / expected as f64
        }
    }

    pub fn jitter_ms(&self, clock_rate: u32) -> f64 {
        if clock_rate == 0 {
            0.0
        } else {
            self.jitter * 1000.0 / f64::from(clock_rate)
        }
    }
}

#[derive(Default, Clone, Debug)]
pub struct RoomStats {
    pub packets_forwarded: u64,
    pub packets_dropped: u64,
    pub packets_lost: u64,
}

impl RoomStats {
    pub fn record_step(&mut self, step: SequenceStep) {
        match step {
            SequenceStep::Advance { lost } => self.packets_lost += u64::from(lost),
            SequenceStep::Late => self.packets_lost = self.packets_lost.saturating_sub(1),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_sequence_steps() {
        assert_eq!(sequence_step(None, 7), SequenceStep::First);
        assert_eq!(sequence_step(Some(7), 8), SequenceStep::Advance { lost: 0 });
        assert_eq!(
            sequence_step(Some(7), 11),
            SequenceStep::Advance { lost: 3 }
        );
        assert_eq!(sequence_step(Some(7), 7), SequenceStep::Duplicate);
        assert_eq!(sequence_step(Some(7), 5), SequenceStep::Late);
        assert_eq!(
            sequence_step(Some(u16::MAX), 1),
            SequenceStep::Advance { lost: 1 }
        );
        assert_eq!(sequence_step(Some(2), u16::MAX), SequenceStep::Late);
        assert_eq!(sequence_step(Some(10), 20_000), SequenceStep::Restart);
    }

    #[test]
    fn counts_loss_from_sequence_gaps_and_recovers_reordered_packets() {
        let mut stats = StreamStats::default();
        let mut last = None;
        for (index, seq) in [100u16, 101, 104, 103, 104, 105].into_iter().enumerate() {
            let step = stats.observe(last, seq, index as u32 * 960, index as u64 * 20, 48_000);
            if matches!(step, SequenceStep::First | SequenceStep::Advance { .. }) {
                last = Some(seq);
            }
        }
        assert_eq!(stats.packets_received, 5);
        assert_eq!(stats.packets_lost, 1);
        assert_eq!(stats.packets_reordered, 1);
        assert_eq!(stats.packets_duplicated, 1);
        assert!((stats.loss_ratio() - 1.0 / 6.0).abs() < 1e-9);
    }

    #[test]
    fn jitter_follows_rfc_3550() {
        let mut stats = StreamStats::default();
        stats.observe(None, 1, 0, 1_000, 48_000);
        stats.observe(Some(1), 2, 960, 1_020, 48_000);
        assert_eq!(stats.jitter, 0.0);
        stats.observe(Some(2), 3, 1_920, 1_050, 48_000);
        assert!((stats.jitter - 30.0).abs() < 1e-9);
        assert!((stats.jitter_ms(48_000) - 0.625).abs() < 1e-9);
        assert_eq!(jitter_update(16.0, 100, 100), 15.0);
    }

    #[test]
    fn room_stats_aggregate_loss() {
        let mut room = RoomStats::default();
        room.record_step(SequenceStep::Advance { lost: 4 });
        room.record_step(SequenceStep::Late);
        room.record_step(SequenceStep::Duplicate);
        assert_eq!(room.packets_lost, 3);
    }
}
