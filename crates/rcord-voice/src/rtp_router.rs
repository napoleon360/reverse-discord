use crate::room::Room;
use std::collections::HashMap;
use std::net::SocketAddr;

pub const RTP_HEADER_LEN: usize = 12;
pub const RTP_VERSION: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RtpHeader {
    pub payload_type: u8,
    pub marker: bool,
    pub sequence_number: u16,
    pub timestamp: u32,
    pub ssrc: u32,
}

impl RtpHeader {
    pub fn parse(packet: &[u8]) -> Option<Self> {
        let fixed = packet.first_chunk::<RTP_HEADER_LEN>()?;
        if fixed[0] >> 6 != RTP_VERSION {
            return None;
        }
        let csrc_bytes = usize::from(fixed[0] & 0x0F) * 4;
        if packet.len() < RTP_HEADER_LEN + csrc_bytes {
            return None;
        }
        let payload_type = fixed[1] & 0x7F;
        if matches!(payload_type, 72..=76) {
            return None;
        }
        Some(Self {
            payload_type,
            marker: fixed[1] & 0x80 != 0,
            sequence_number: u16::from_be_bytes([fixed[2], fixed[3]]),
            timestamp: u32::from_be_bytes([fixed[4], fixed[5], fixed[6], fixed[7]]),
            ssrc: u32::from_be_bytes([fixed[8], fixed[9], fixed[10], fixed[11]]),
        })
    }
}

struct Route {
    source: SocketAddr,
    recipients: Vec<SocketAddr>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Routed<'r> {
    pub header: RtpHeader,
    pub recipients: &'r [SocketAddr],
}

#[derive(Default)]
pub struct RtpRouter {
    routes: HashMap<u32, Route>,
}

impl RtpRouter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.routes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.routes.is_empty()
    }

    pub fn set_route(&mut self, ssrc: u32, source: SocketAddr, recipients: Vec<SocketAddr>) {
        self.routes.insert(ssrc, Route { source, recipients });
    }

    pub fn remove_ssrc(&mut self, ssrc: u32) -> bool {
        self.routes.remove(&ssrc).is_some()
    }

    pub fn source_of(&self, ssrc: u32) -> Option<SocketAddr> {
        self.routes.get(&ssrc).map(|route| route.source)
    }

    pub fn register_room_peers(&mut self, room: &Room) {
        for peer in room.peers.values() {
            for ssrc in peer.ssrcs() {
                if peer.mute {
                    self.routes.remove(&ssrc);
                } else {
                    self.set_route(ssrc, peer.addr, room.recipient_addrs_for(peer.addr));
                }
            }
        }
    }

    pub fn recipients(&self, ssrc: u32, from: SocketAddr) -> Option<&[SocketAddr]> {
        let route = self.routes.get(&ssrc)?;
        if route.source != from {
            return None;
        }
        Some(route.recipients.as_slice())
    }

    pub fn route(&self, packet: &[u8], from: SocketAddr) -> Option<Routed<'_>> {
        let header = RtpHeader::parse(packet)?;
        let recipients = self.recipients(header.ssrc, from).unwrap_or_default();
        Some(Routed { header, recipients })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::peer::Peer;
    use rcord_proto::ids::{ChannelId, UserId};

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    fn packet(ssrc: u32) -> [u8; 20] {
        let mut packet = [0u8; 20];
        packet[0] = 0x80;
        packet[1] = 0x80 | 111;
        packet[2..4].copy_from_slice(&513u16.to_be_bytes());
        packet[4..8].copy_from_slice(&96_000u32.to_be_bytes());
        packet[8..12].copy_from_slice(&ssrc.to_be_bytes());
        packet
    }

    #[test]
    fn drops_short_packets() {
        let r = RtpRouter::new();
        assert!(r.route(&[0; 8], "127.0.0.1:1".parse().unwrap()).is_none());
    }

    #[test]
    fn parses_and_validates_the_header() {
        let header = RtpHeader::parse(&packet(0xDEAD_BEEF)).expect("valid header");
        assert_eq!(
            header,
            RtpHeader {
                payload_type: 111,
                marker: true,
                sequence_number: 513,
                timestamp: 96_000,
                ssrc: 0xDEAD_BEEF,
            }
        );

        let mut wrong_version = packet(1);
        wrong_version[0] = 0x40;
        assert!(RtpHeader::parse(&wrong_version).is_none());

        let mut truncated_csrc = packet(1);
        truncated_csrc[0] = 0x83;
        assert!(RtpHeader::parse(&truncated_csrc).is_none());

        let mut rtcp = packet(1);
        rtcp[1] = 200;
        assert!(RtpHeader::parse(&rtcp).is_none());
    }

    fn routed_to(router: &RtpRouter, packet: &[u8], from: SocketAddr) -> Vec<SocketAddr> {
        router
            .route(packet, from)
            .map(|routed| routed.recipients.to_vec())
            .unwrap_or_default()
    }

    #[test]
    fn routes_by_ssrc_and_pins_the_source() {
        let mut router = RtpRouter::new();
        router.set_route(5, addr(9), vec![addr(2)]);
        router.set_route(6, addr(1), vec![addr(2), addr(3)]);
        assert_eq!(router.len(), 2);

        let single = packet(5);
        assert_eq!(routed_to(&router, &single, addr(9)), [addr(2)]);
        let pinned = packet(6);
        let routed = router.route(&pinned, addr(1)).expect("routed");
        assert_eq!(routed.header, RtpHeader::parse(&pinned).expect("header"));
        assert_eq!(routed.header.ssrc, 6);
        assert_eq!(routed.recipients, [addr(2), addr(3)]);
        let spoofed = router.route(&pinned, addr(9)).expect("valid header");
        assert_eq!(spoofed.header.ssrc, 6);
        assert!(spoofed.recipients.is_empty());
        assert!(router.recipients(6, addr(9)).is_none());
        assert_eq!(router.source_of(6), Some(addr(1)));

        let unknown = router.route(&packet(7), addr(1)).expect("valid header");
        assert!(unknown.recipients.is_empty());
        let mut rtcp = packet(6);
        rtcp[1] = 200;
        assert!(router.route(&rtcp, addr(1)).is_none());

        assert!(router.remove_ssrc(6));
        assert!(!router.remove_ssrc(6));
        assert!(routed_to(&router, &pinned, addr(1)).is_empty());
        assert!(router.recipients(6, addr(1)).is_none());
        assert_eq!(router.source_of(6), None);
        assert!(!router.is_empty());
    }

    #[test]
    fn registers_room_peers_without_deaf_recipients_or_muted_senders() {
        let mut room = Room::new(ChannelId::from_u64(1));
        for index in 1..=3u16 {
            let mut peer = Peer::new(UserId::from_u64(u64::from(index)), addr(index));
            peer.ssrc_audio = Some(u32::from(index) * 10);
            room.upsert_peer(peer);
        }
        room.set_mute_deaf(addr(2), true, false);
        room.set_mute_deaf(addr(3), false, true);

        let mut router = RtpRouter::new();
        router.register_room_peers(&room);
        assert_eq!(router.recipients(10, addr(1)), Some([addr(2)].as_slice()));
        assert!(router.recipients(20, addr(2)).is_none());
        let mut from_third = router.recipients(30, addr(3)).expect("routed").to_vec();
        from_third.sort();
        assert_eq!(from_third, [addr(1), addr(2)]);
    }
}
