use criterion::{criterion_group, criterion_main, BenchmarkId, Criterion};
use rcord_common::time::unix_now_ms;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_voice::client::Harness;
use std::time::{Duration, Instant};

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const CHANNEL: ChannelId = ChannelId::from_u64(1);
const OPUS_FRAME: [u8; 120] = [0x5A; 120];
const ROOM_SIZES: [usize; 2] = [6, 10];

fn room(size: usize) -> Harness {
    let mut harness = Harness::new(SECRET, Instant::now(), unix_now_ms());
    for index in 0..size {
        let user_id = UserId::from_u64(index as u64 + 1);
        harness.join(user_id, CHANNEL).expect("participant joins");
    }
    for index in 0..size {
        harness.renegotiate(index).expect("participant subscribes");
    }
    assert!(
        harness.connect(Duration::from_secs(15)),
        "ICE-lite and DTLS-SRTP complete"
    );
    assert!(harness.speak(0, &OPUS_FRAME));
    let speaker = UserId::from_u64(1);
    for index in 1..size {
        assert_eq!(harness.client(index).frames_from(speaker), 1);
        assert_eq!(
            harness.client(index).last_payload_from(speaker),
            Some(OPUS_FRAME.as_slice())
        );
    }
    harness
}

fn srtp_audio_frame(c: &mut Criterion) {
    let mut group = c.benchmark_group("srtp_audio_frame");
    for size in ROOM_SIZES {
        let mut harness = room(size);
        group.bench_with_input(BenchmarkId::new("end_to_end", size), &size, |b, _| {
            b.iter(|| harness.speak(0, &OPUS_FRAME))
        });
        let mut harness = room(size);
        group.bench_with_input(BenchmarkId::new("sfu_only", size), &size, |b, _| {
            b.iter_custom(|iterations| {
                let mut busy = Duration::ZERO;
                for _ in 0..iterations {
                    busy += harness.speak_measured(0, &OPUS_FRAME);
                }
                busy
            })
        });
    }
    group.finish();
}

criterion_group!(benches, srtp_audio_frame);
criterion_main!(benches);
