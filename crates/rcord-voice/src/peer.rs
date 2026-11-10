use rcord_proto::ids::UserId;
use std::net::SocketAddr;

/// One participant. Phase 3 will wrap a `str0m::Rtc` instance (I/O-free).
pub struct Peer {
    pub user_id: UserId,
    pub addr: SocketAddr,
    pub ssrc_audio: Option<u32>,
    pub ssrc_video: Option<u32>,
    pub mute: bool,
    pub deaf: bool,
}

impl Peer {
    pub fn new(user_id: UserId, addr: SocketAddr) -> Self {
        Self {
            user_id,
            addr,
            ssrc_audio: None,
            ssrc_video: None,
            mute: false,
            deaf: false,
        }
    }
}
