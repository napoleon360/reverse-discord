use super::capture::{sample_ring, RingReader, RingWriter};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

pub struct PlaybackWriter {
    writer: RingWriter,
    underruns: Arc<AtomicU64>,
}

pub struct PlaybackReader {
    reader: RingReader,
    underruns: Arc<AtomicU64>,
    primed: bool,
    prime_samples: usize,
}

pub fn playback_ring(capacity: usize, prime_samples: usize) -> (PlaybackWriter, PlaybackReader) {
    let (writer, reader) = sample_ring(capacity);
    let underruns = Arc::new(AtomicU64::new(0));
    let prime_samples = prime_samples.min(writer.capacity());
    (
        PlaybackWriter {
            writer,
            underruns: underruns.clone(),
        },
        PlaybackReader {
            reader,
            underruns,
            primed: false,
            prime_samples,
        },
    )
}

impl PlaybackWriter {
    pub fn queue(&mut self, samples: &[f32]) -> usize {
        self.writer.push(samples)
    }

    pub fn free(&self) -> usize {
        self.writer.free()
    }

    pub fn overflowed_samples(&self) -> u64 {
        self.writer.dropped_samples()
    }

    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }
}

impl PlaybackReader {
    pub fn buffered(&self) -> usize {
        self.reader.available()
    }

    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }

    pub fn fill(&mut self, out: &mut [f32]) -> usize {
        if !self.primed {
            if self.reader.available() < self.prime_samples {
                out.fill(0.0);
                return 0;
            }
            self.primed = true;
        }
        let filled = self.reader.pop(out);
        if filled < out.len() {
            out[filled..].fill(0.0);
            self.underruns.fetch_add(1, Ordering::Relaxed);
            self.primed = false;
        }
        filled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plays_queued_samples_in_order() {
        let (mut writer, mut reader) = playback_ring(16, 0);
        assert_eq!(writer.queue(&[0.1, 0.2, 0.3, 0.4]), 4);
        assert_eq!(reader.buffered(), 4);
        let mut out = [9.0f32; 4];
        assert_eq!(reader.fill(&mut out), 4);
        assert_eq!(out, [0.1, 0.2, 0.3, 0.4]);
        assert_eq!(reader.underruns(), 0);
    }

    #[test]
    fn pads_with_silence_and_counts_underruns() {
        let (mut writer, mut reader) = playback_ring(16, 0);
        writer.queue(&[0.5, 0.5]);
        let mut out = [9.0f32; 4];
        assert_eq!(reader.fill(&mut out), 2);
        assert_eq!(out, [0.5, 0.5, 0.0, 0.0]);
        assert_eq!(reader.underruns(), 1);
        assert_eq!(writer.underruns(), 1);
    }

    #[test]
    fn waits_for_the_priming_depth_before_playing() {
        let (mut writer, mut reader) = playback_ring(16, 4);
        writer.queue(&[0.5, 0.5]);
        let mut out = [9.0f32; 2];
        assert_eq!(reader.fill(&mut out), 0);
        assert_eq!(out, [0.0, 0.0]);
        assert_eq!(reader.underruns(), 0);
        writer.queue(&[0.25, 0.25]);
        assert_eq!(reader.fill(&mut out), 2);
        assert_eq!(out, [0.5, 0.5]);
        assert_eq!(reader.fill(&mut out), 2);
        assert_eq!(out, [0.25, 0.25]);
    }

    #[test]
    fn reports_overflow_when_the_ring_is_full() {
        let (mut writer, reader) = playback_ring(4, 0);
        assert_eq!(writer.queue(&[0.1; 6]), 4);
        assert_eq!(writer.free(), 0);
        assert_eq!(writer.overflowed_samples(), 2);
        assert_eq!(reader.buffered(), 4);
    }
}
