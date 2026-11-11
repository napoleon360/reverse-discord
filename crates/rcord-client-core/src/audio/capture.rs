use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

pub fn target_buffer_frames() -> usize {
    128
}

pub struct SampleRing {
    slots: Box<[AtomicU32]>,
    mask: usize,
    write: AtomicUsize,
    read: AtomicUsize,
    dropped: AtomicU64,
}

impl SampleRing {
    fn with_capacity(capacity: usize) -> Self {
        let capacity = capacity.max(2).next_power_of_two();
        Self {
            slots: (0..capacity).map(|_| AtomicU32::new(0)).collect(),
            mask: capacity - 1,
            write: AtomicUsize::new(0),
            read: AtomicUsize::new(0),
            dropped: AtomicU64::new(0),
        }
    }

    fn capacity(&self) -> usize {
        self.slots.len()
    }

    fn len(&self) -> usize {
        let write = self.write.load(Ordering::Acquire);
        let read = self.read.load(Ordering::Acquire);
        write.wrapping_sub(read).min(self.capacity())
    }

    fn push(&self, samples: &[f32]) -> usize {
        let write = self.write.load(Ordering::Relaxed);
        let read = self.read.load(Ordering::Acquire);
        let free = self.capacity() - write.wrapping_sub(read);
        let count = samples.len().min(free);
        for (offset, sample) in samples[..count].iter().enumerate() {
            let slot = write.wrapping_add(offset) & self.mask;
            self.slots[slot].store(sample.to_bits(), Ordering::Relaxed);
        }
        self.write
            .store(write.wrapping_add(count), Ordering::Release);
        let rejected = (samples.len() - count) as u64;
        if rejected > 0 {
            self.dropped.fetch_add(rejected, Ordering::Relaxed);
        }
        count
    }

    fn pop(&self, out: &mut [f32]) -> usize {
        let read = self.read.load(Ordering::Relaxed);
        let write = self.write.load(Ordering::Acquire);
        let count = out.len().min(write.wrapping_sub(read));
        for (offset, sample) in out[..count].iter_mut().enumerate() {
            let slot = read.wrapping_add(offset) & self.mask;
            *sample = f32::from_bits(self.slots[slot].load(Ordering::Relaxed));
        }
        self.read.store(read.wrapping_add(count), Ordering::Release);
        count
    }
}

pub struct RingWriter {
    ring: Arc<SampleRing>,
}

pub struct RingReader {
    ring: Arc<SampleRing>,
}

pub fn sample_ring(capacity: usize) -> (RingWriter, RingReader) {
    let ring = Arc::new(SampleRing::with_capacity(capacity));
    (RingWriter { ring: ring.clone() }, RingReader { ring })
}

impl RingWriter {
    pub fn push(&mut self, samples: &[f32]) -> usize {
        self.ring.push(samples)
    }

    pub fn capacity(&self) -> usize {
        self.ring.capacity()
    }

    pub fn free(&self) -> usize {
        self.ring.capacity() - self.ring.len()
    }

    pub fn dropped_samples(&self) -> u64 {
        self.ring.dropped.load(Ordering::Relaxed)
    }
}

impl RingReader {
    pub fn pop(&mut self, out: &mut [f32]) -> usize {
        self.ring.pop(out)
    }

    pub fn available(&self) -> usize {
        self.ring.len()
    }

    pub fn dropped_samples(&self) -> u64 {
        self.ring.dropped.load(Ordering::Relaxed)
    }
}

pub struct CaptureFrames {
    reader: RingReader,
    frame: Vec<f32>,
}

pub fn capture_ring(frame_samples: usize, capacity_frames: usize) -> (RingWriter, CaptureFrames) {
    let frame_samples = frame_samples.max(1);
    let (writer, reader) = sample_ring(frame_samples * capacity_frames.max(2));
    let frames = CaptureFrames {
        reader,
        frame: vec![0.0; frame_samples],
    };
    (writer, frames)
}

impl CaptureFrames {
    pub fn frame_samples(&self) -> usize {
        self.frame.len()
    }

    pub fn pending_frames(&self) -> usize {
        self.reader.available() / self.frame.len()
    }

    pub fn next_frame(&mut self) -> Option<&[f32]> {
        if self.reader.available() < self.frame.len() {
            return None;
        }
        let filled = self.reader.pop(&mut self.frame);
        (filled == self.frame.len()).then_some(self.frame.as_slice())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_low_latency_default() {
        assert_eq!(target_buffer_frames(), 128);
    }

    #[test]
    fn preserves_order_across_wrap_around() {
        let (mut writer, mut reader) = sample_ring(6);
        assert_eq!(writer.capacity(), 8);
        assert_eq!(writer.push(&[1.0, 2.0, 3.0, 4.0, 5.0]), 5);
        let mut out = [0.0f32; 3];
        assert_eq!(reader.pop(&mut out), 3);
        assert_eq!(out, [1.0, 2.0, 3.0]);
        assert_eq!(writer.push(&[6.0, 7.0, 8.0, 9.0, 10.0]), 5);
        assert_eq!(reader.available(), 7);
        assert_eq!(writer.free(), 1);
        let mut rest = [0.0f32; 16];
        assert_eq!(reader.pop(&mut rest), 7);
        assert_eq!(rest[..7], [4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0]);
        assert_eq!(reader.pop(&mut rest), 0);
    }

    #[test]
    fn drops_and_counts_samples_when_full() {
        let (mut writer, reader) = sample_ring(4);
        assert_eq!(writer.push(&[0.5; 6]), 4);
        assert_eq!(writer.push(&[0.5; 2]), 0);
        assert_eq!(writer.dropped_samples(), 4);
        assert_eq!(reader.dropped_samples(), 4);
        assert_eq!(writer.free(), 0);
    }

    #[test]
    fn assembles_whole_frames() {
        let (mut writer, mut frames) = capture_ring(4, 4);
        assert_eq!(frames.frame_samples(), 4);
        writer.push(&[1.0, 2.0, 3.0]);
        assert!(frames.next_frame().is_none());
        writer.push(&[4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
        assert_eq!(frames.pending_frames(), 2);
        assert_eq!(frames.next_frame(), Some([1.0, 2.0, 3.0, 4.0].as_slice()));
        assert_eq!(frames.next_frame(), Some([5.0, 6.0, 7.0, 8.0].as_slice()));
        assert!(frames.next_frame().is_none());
    }

    #[test]
    fn transfers_every_sample_between_threads() {
        const TOTAL: usize = 100_000;
        let (mut writer, mut reader) = sample_ring(256);
        let producer = std::thread::spawn(move || {
            let mut next = 0usize;
            while next < TOTAL {
                let chunk: Vec<f32> = (next..(next + 64).min(TOTAL)).map(|v| v as f32).collect();
                let mut sent = 0;
                while sent < chunk.len() {
                    sent += writer.push(&chunk[sent..]);
                    std::thread::yield_now();
                }
                next += chunk.len();
            }
        });
        let mut received = 0usize;
        let mut buffer = [0.0f32; 48];
        while received < TOTAL {
            let count = reader.pop(&mut buffer);
            for sample in &buffer[..count] {
                assert_eq!(*sample, received as f32);
                received += 1;
            }
            std::thread::yield_now();
        }
        producer.join().expect("producer thread");
        assert_eq!(reader.available(), 0);
    }
}
