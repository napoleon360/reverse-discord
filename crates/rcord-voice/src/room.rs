use crate::peer::Peer;
use rcord_proto::ids::ChannelId;
use std::collections::HashMap;
use std::net::SocketAddr;

/// One voice channel. The SFU never decodes Opus / H.264.
pub struct Room {
    pub channel_id: ChannelId,
    pub peers: HashMap<SocketAddr, Peer>,
}

impl Room {
    pub fn new(channel_id: ChannelId) -> Self {
        Self {
            channel_id,
            peers: HashMap::new(),
        }
    }
}
