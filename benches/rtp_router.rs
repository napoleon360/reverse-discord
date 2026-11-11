use criterion::{criterion_group, criterion_main, Criterion};
use rcord_voice::rtp_router::RtpRouter;
use std::hint::black_box;

fn route_miss(c: &mut Criterion) {
    let router: RtpRouter<u32> = RtpRouter::new();
    assert!(router.recipients(0xDEAD_BEEF, 1).is_none());
    c.bench_function("rtp_route_unknown_ssrc", |b| {
        b.iter(|| router.recipients(black_box(0xDEAD_BEEF), black_box(1)))
    });
}

fn route_hit_10_peers(c: &mut Criterion) {
    let mut router = RtpRouter::new();
    for source in 1..=10u32 {
        let recipients = (1..=10u32).filter(|other| *other != source).collect();
        router.set_route(source, source, recipients);
    }
    assert_eq!(router.recipients(1, 1).map(<[u32]>::len), Some(9));
    c.bench_function("route_hit_10_peers", |b| {
        b.iter(|| router.recipients(black_box(1), black_box(1)))
    });
}

criterion_group!(benches, route_miss, route_hit_10_peers);
criterion_main!(benches);
