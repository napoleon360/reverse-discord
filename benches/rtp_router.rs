use criterion::{criterion_group, criterion_main, Criterion};
use rcord_voice::rtp_router::RtpRouter;
use std::hint::black_box;
use std::net::SocketAddr;

fn route_miss(c: &mut Criterion) {
    let router = RtpRouter::new();
    let packet = [0u8; 64];
    let from: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    c.bench_function("rtp_route_unknown_ssrc", |b| {
        b.iter(|| router.route(black_box(&packet), from))
    });
}

criterion_group!(benches, route_miss);
criterion_main!(benches);
