use criterion::{criterion_group, criterion_main, Criterion};
use rcord_proto::ids::{ChannelId, UserId};
use rcord_voice::peer::Peer;
use rcord_voice::room::Room;
use rcord_voice::rtp_router::RtpRouter;
use std::hint::black_box;
use std::net::SocketAddr;

const OPUS_PAYLOAD_TYPE: u8 = 111;
const PACKET_LEN: usize = 172;

fn rtp_packet(ssrc: u32) -> [u8; PACKET_LEN] {
    let mut packet = [0u8; PACKET_LEN];
    packet[0] = 0x80;
    packet[1] = OPUS_PAYLOAD_TYPE;
    packet[2..4].copy_from_slice(&1u16.to_be_bytes());
    packet[4..8].copy_from_slice(&960u32.to_be_bytes());
    packet[8..12].copy_from_slice(&ssrc.to_be_bytes());
    packet
}

fn peer_addr(index: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], 50_000 + index))
}

fn route_miss(c: &mut Criterion) {
    let router = RtpRouter::new();
    let packet = rtp_packet(0xDEAD_BEEF);
    let from: SocketAddr = "127.0.0.1:50000".parse().unwrap();
    let recipients = router
        .route(&packet, from)
        .map(|routed| routed.recipients.len());
    assert_eq!(recipients, Some(0));
    c.bench_function("rtp_route_unknown_ssrc", |b| {
        b.iter(|| router.route(black_box(&packet), from))
    });
}

fn route_hit_10_peers(c: &mut Criterion) {
    let mut room = Room::new(ChannelId::from_u64(1));
    for index in 1..=10u16 {
        let mut peer = Peer::new(UserId::from_u64(u64::from(index)), peer_addr(index));
        peer.ssrc_audio = Some(u32::from(index));
        room.upsert_peer(peer);
    }
    let mut router = RtpRouter::new();
    router.register_room_peers(&room);

    let packet = rtp_packet(1);
    let from = peer_addr(1);
    let recipients = router
        .route(&packet, from)
        .map(|routed| routed.recipients.len());
    assert_eq!(recipients, Some(9));

    c.bench_function("route_hit_10_peers", |b| {
        b.iter(|| router.route(black_box(&packet), black_box(from)))
    });
}

criterion_group!(benches, route_miss, route_hit_10_peers);
criterion_main!(benches);
