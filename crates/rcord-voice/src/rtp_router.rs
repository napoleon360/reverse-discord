use std::collections::HashMap;
use std::net::SocketAddr;

/// Forwards RTP by SSRC. Destination lists are cloned; the payload is borrowed.
pub struct RtpRouter {
    /// ssrc -> other participant addresses in the same room
    destinations: HashMap<u32, Vec<SocketAddr>>,
}

impl RtpRouter {
    pub fn new() -> Self {
        Self {
            destinations: HashMap::new(),
        }
    }

    pub fn set_destinations(&mut self, ssrc: u32, dests: Vec<SocketAddr>) {
        self.destinations.insert(ssrc, dests);
    }

    /// Returns payload slice + destinations. No allocation of the packet body.
    pub fn route<'a>(
        &self,
        packet: &'a [u8],
        _from: SocketAddr,
    ) -> Option<(&'a [u8], &[SocketAddr])> {
        if packet.len() < 12 {
            return None;
        }
        let ssrc = u32::from_be_bytes([packet[8], packet[9], packet[10], packet[11]]);
        self.destinations
            .get(&ssrc)
            .map(|dests| (packet, dests.as_slice()))
    }
}

impl Default for RtpRouter {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_short_packets() {
        let r = RtpRouter::new();
        assert!(r.route(&[0; 8], "127.0.0.1:1".parse().unwrap()).is_none());
    }
}
