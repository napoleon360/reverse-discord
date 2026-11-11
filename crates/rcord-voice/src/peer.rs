use crate::rtp_router::RtpHeader;
use crate::simulcast::{select_layer, Layer};
use crate::stats::{SequenceStep, StreamStats};
use crate::twcc::Downlink;
use rcord_proto::ids::UserId;
use std::net::SocketAddr;

pub const AUDIO_CLOCK_RATE: u32 = 48_000;

pub struct Peer {
    pub user_id: UserId,
    pub addr: SocketAddr,
    pub ssrc_audio: Option<u32>,
    pub ssrc_video: Option<u32>,
    pub mute: bool,
    pub deaf: bool,
    pub last_seen_ms: u64,
    pub last_seq: Option<u16>,
    pub stats: StreamStats,
    pub downlink: Downlink,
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
            last_seen_ms: 0,
            last_seq: None,
            stats: StreamStats::default(),
            downlink: Downlink::default(),
        }
    }

    pub fn touch(&mut self, now_ms: u64) {
        self.last_seen_ms = self.last_seen_ms.max(now_ms);
    }

    pub fn is_stale(&self, now_ms: u64, timeout_ms: u64) -> bool {
        now_ms.saturating_sub(self.last_seen_ms) > timeout_ms
    }

    pub fn ssrcs(&self) -> impl Iterator<Item = u32> {
        self.ssrc_audio.into_iter().chain(self.ssrc_video)
    }

    pub fn owns_ssrc(&self, ssrc: u32) -> bool {
        self.ssrcs().any(|own| own == ssrc)
    }

    pub fn downlink_kbps(&self) -> u32 {
        self.downlink.estimate_kbps()
    }

    pub fn downlink_layer(&self) -> Layer {
        select_layer(self.downlink_kbps())
    }

    pub fn observe_rtp(&mut self, header: &RtpHeader, now_ms: u64) -> Option<SequenceStep> {
        self.touch(now_ms);
        if self.ssrc_audio != Some(header.ssrc) {
            return None;
        }
        let step = self.stats.observe(
            self.last_seq,
            header.sequence_number,
            header.timestamp,
            now_ms,
            AUDIO_CLOCK_RATE,
        );
        if matches!(
            step,
            SequenceStep::First | SequenceStep::Advance { .. } | SequenceStep::Restart
        ) {
            self.last_seq = Some(header.sequence_number);
        }
        Some(step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(ssrc: u32, sequence_number: u16) -> RtpHeader {
        RtpHeader {
            payload_type: 111,
            marker: false,
            sequence_number,
            timestamp: u32::from(sequence_number) * 960,
            ssrc,
        }
    }

    #[test]
    fn tracks_activity_and_last_sequence() {
        let mut peer = Peer::new(UserId::from_u64(1), "127.0.0.1:4000".parse().unwrap());
        peer.ssrc_audio = Some(11);
        peer.ssrc_video = Some(12);
        assert!(peer.owns_ssrc(11) && peer.owns_ssrc(12) && !peer.owns_ssrc(13));
        assert!(peer.is_stale(40_000, 30_000));

        assert_eq!(
            peer.observe_rtp(&header(11, 5), 40_000),
            Some(SequenceStep::First)
        );
        assert_eq!(
            peer.observe_rtp(&header(11, 8), 40_020),
            Some(SequenceStep::Advance { lost: 2 })
        );
        assert_eq!(
            peer.observe_rtp(&header(11, 6), 40_040),
            Some(SequenceStep::Late)
        );
        assert_eq!(peer.observe_rtp(&header(12, 900), 40_060), None);
        assert_eq!(peer.last_seq, Some(8));
        assert_eq!(peer.last_seen_ms, 40_060);
        assert_eq!(peer.stats.packets_lost, 1);
        assert!(!peer.is_stale(60_000, 30_000));
        peer.touch(10);
        assert_eq!(peer.last_seen_ms, 40_060);
    }

    #[test]
    fn starts_with_its_own_downlink_estimate() {
        let mut peer = Peer::new(UserId::from_u64(1), "127.0.0.1:4000".parse().unwrap());
        assert_eq!(peer.downlink_kbps(), crate::bandwidth::START_KBPS);
        assert_eq!(peer.downlink_layer(), Layer::Low);
        assert_eq!(peer.downlink.stamp(1_000, 172), 0);
        assert_eq!(peer.downlink.stamp(1_020, 172), 1);
    }
}
