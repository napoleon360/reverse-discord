use criterion::{criterion_group, criterion_main, Criterion};
use rcord_proto::voice::StreamQuality;
use rcord_voice::rtp_router::RtpRouter;
use rcord_voice::simulcast::{
    budget_ceiling, choose_layer, Layer, LayerPlan, LayerSelector, LayerSet, LinkSignals,
};
use std::hint::black_box;
use std::time::{Duration, Instant};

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

fn simulcast_three_layers_8_viewers(c: &mut Criterion) {
    let mut router = RtpRouter::new();
    router.set_route(7, 0u32, (1..=8u32).collect());
    let offered = LayerSet::EMPTY
        .with(Layer::Low)
        .with(Layer::Mid)
        .with(Layer::High);
    let plan = LayerPlan::of(Some(StreamQuality::Uhd2160p60));
    let qualities = [
        StreamQuality::Auto,
        StreamQuality::Auto,
        StreamQuality::High,
        StreamQuality::Medium,
        StreamQuality::DataSaver,
        StreamQuality::Auto,
        StreamQuality::Auto,
        StreamQuality::Auto,
    ];
    let signals: [LinkSignals; 8] = std::array::from_fn(|index| {
        let index = u32::try_from(index).unwrap_or(0);
        LinkSignals {
            estimate_kbps: 1_000 + index * 2_500,
            loss_permille: (index % 3) * 60,
            queue_ms: (index % 4) * 50,
        }
    });
    let budgets = [
        None,
        Some(30_000),
        Some(2_000),
        None,
        None,
        Some(8_000),
        None,
        None,
    ];
    let mut selectors = [LayerSelector::default(); 8];
    let start = Instant::now();
    let mut tick = 0u64;
    assert_eq!(router.recipients(7, 0).map(<[u32]>::len), Some(8));
    c.bench_function("simulcast_three_layers_8_viewers", |b| {
        b.iter(|| {
            tick += 1;
            let now = start + Duration::from_millis(tick * 16);
            let mut forwarded = [0u32; 3];
            if let Some(recipients) = router.recipients(black_box(7), black_box(0)) {
                for recipient in recipients {
                    let index = (*recipient - 1) as usize;
                    let ceiling = budget_ceiling(budgets[index], plan.kbps);
                    let wanted = selectors[index].wanted(
                        qualities[index],
                        signals[index],
                        &plan,
                        ceiling,
                        now,
                    );
                    if let Some(layer) = choose_layer(wanted, black_box(offered)) {
                        forwarded[layer.index()] += 1;
                    }
                }
            }
            forwarded
        })
    });
}

criterion_group!(
    benches,
    route_miss,
    route_hit_10_peers,
    simulcast_three_layers_8_viewers
);
criterion_main!(benches);
