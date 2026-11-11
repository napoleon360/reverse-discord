use crate::peer::Peer;
use crate::stats::RoomStats;
use rcord_proto::ids::{ChannelId, UserId};
use std::collections::HashMap;
use std::net::SocketAddr;

pub struct Room {
    pub channel_id: ChannelId,
    pub peers: HashMap<SocketAddr, Peer>,
    pub stats: RoomStats,
}

impl Room {
    pub fn new(channel_id: ChannelId) -> Self {
        Self {
            channel_id,
            peers: HashMap::new(),
            stats: RoomStats::default(),
        }
    }

    pub fn upsert_peer(&mut self, mut peer: Peer) -> bool {
        let previous = self.peers.remove(&peer.addr);
        if let Some(known) = previous
            .as_ref()
            .filter(|known| known.user_id == peer.user_id)
        {
            peer.mute = known.mute;
            peer.deaf = known.deaf;
        }
        self.peers.insert(peer.addr, peer);
        previous.is_none()
    }

    pub fn remove_peer(&mut self, addr: SocketAddr) -> Option<Peer> {
        self.peers.remove(&addr)
    }

    pub fn set_mute_deaf(&mut self, addr: SocketAddr, mute: bool, deaf: bool) -> bool {
        match self.peers.get_mut(&addr) {
            Some(peer) => {
                peer.mute = mute;
                peer.deaf = deaf;
                true
            }
            None => false,
        }
    }

    pub fn recipient_addrs_for(&self, sender: SocketAddr) -> Vec<SocketAddr> {
        self.peers
            .values()
            .filter(|peer| peer.addr != sender && !peer.deaf)
            .map(|peer| peer.addr)
            .collect()
    }

    pub fn addr_of_user(&self, user_id: UserId) -> Option<SocketAddr> {
        self.peers
            .values()
            .find(|peer| peer.user_id == user_id)
            .map(|peer| peer.addr)
    }

    pub fn is_empty(&self) -> bool {
        self.peers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    fn peer(user: u64, port: u16) -> Peer {
        Peer::new(UserId::from_u64(user), addr(port))
    }

    #[test]
    fn manages_participants() {
        let mut room = Room::new(ChannelId::from_u64(9));
        assert!(room.is_empty());
        assert!(room.upsert_peer(peer(1, 4001)));
        assert!(room.upsert_peer(peer(2, 4002)));
        assert!(room.upsert_peer(peer(3, 4003)));
        assert_eq!(room.addr_of_user(UserId::from_u64(2)), Some(addr(4002)));

        let mut recipients = room.recipient_addrs_for(addr(4001));
        recipients.sort();
        assert_eq!(recipients, [addr(4002), addr(4003)]);

        assert!(room.set_mute_deaf(addr(4002), true, true));
        assert!(!room.set_mute_deaf(addr(4999), true, true));
        assert_eq!(room.recipient_addrs_for(addr(4001)), [addr(4003)]);

        assert!(!room.upsert_peer(peer(2, 4002)));
        assert!(room.peers[&addr(4002)].deaf);
        assert!(!room.upsert_peer(peer(7, 4002)));
        assert!(!room.peers[&addr(4002)].deaf);

        assert!(room.remove_peer(addr(4003)).is_some());
        assert!(room.remove_peer(addr(4003)).is_none());
        assert_eq!(room.peers.len(), 2);
    }
}
