use crate::bandwidth::START_KBPS;
use crate::rtp_router::RtpRouter;
use crate::signaling::{SessionKey, TokenValidator};
use crate::simulcast::{
    budget_ceiling, choose_layer, quality_ceiling_kbps, requested_layer, water_level, Layer,
    LayerPlan, LayerSelector, LayerSet, LinkSignals,
};
use crate::stats::{RoomStats, StreamStats};
use crate::twcc::Downlink;
use rcord_proto::bot_voice::BOT_VOICE_PACKET_MAX_BYTES;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::voice::{
    is_sealed_frame, SfuCodecNotice, SfuCodecs, SfuCommand, SfuLimits, SfuParticipantStatus,
    SfuPublication, SfuPublishStatus, SfuReply, SfuRoomStatus, SfuSession, SfuSubscription,
    SfuWatchStatus, StreamQuality, TrackKind, VideoCodec, VideoSource, SFU_MID_MAX_BYTES,
    SFU_PUBLICATIONS_MAX, SFU_SDP_MAX_BYTES, SFU_SESSIONS_LISTED_MAX, SFU_SUBSCRIPTIONS_MAX,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};
use str0m::bwe::{Bitrate, BweKind};
use str0m::change::SdpOffer;
use str0m::format::{Codec, PayloadParams};
use str0m::media::{
    Direction, Frequency, KeyframeRequestKind, MediaData, MediaKind, MediaTime, Mid, Rid,
};
use str0m::net::{Protocol, Receive};
use str0m::stats::PeerStats;
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tracing::{debug, info};

pub const MAX_PARTICIPANTS_PER_ROOM: usize = SFU_SUBSCRIPTIONS_MAX;
pub const CONNECT_DEADLINE: Duration = Duration::from_secs(30);
pub const DISCONNECT_GRACE: Duration = Duration::from_secs(10);
pub const FEED_TIMEOUT: Duration = Duration::from_secs(2);
pub const KEYFRAME_INTERVAL: Duration = Duration::from_millis(500);
pub const INJECTOR_IDLE: Duration = Duration::from_secs(60);
pub const INJECTOR_FRAMES_PER_SECOND: u32 = 60;
pub const RATE_WINDOW: Duration = Duration::from_secs(1);
pub const CAP_TOLERANCE_PERCENT: u64 = 120;
pub const CAP_WINDOWS: u8 = 2;
pub const FIR_AFTER: u8 = 3;
pub const KEYFRAME_BURST: u32 = 8;
pub const KEYFRAME_REFILL: Duration = Duration::from_secs(5);
pub const CODEC_UPGRADE_SPACING: Duration = Duration::from_secs(30);
const CODEC_SPACING_DOUBLINGS_MAX: u32 = 4;

const OPUS_CLOCK_RATE: u32 = 48_000;
const OPUS_FRAME_TICKS: u64 = 960;
const VIDEO_FRAME_TICKS: u64 = 3_000;
const STATS_INTERVAL: Duration = Duration::from_secs(1);
const APPETITES_KEPT: usize = 1_024;
const IDLE_WAKE: Duration = Duration::from_millis(250);
const SETTLE_ROUNDS: usize = 4;
const INJECTOR_RESYNC: Duration = Duration::from_millis(60);
const INJECTOR_WINDOW: Duration = Duration::from_secs(1);

pub type Slot = u32;

type Origin = (Slot, usize);

struct Outbound {
    mid: Mid,
    user_id: UserId,
    source: Option<VideoSource>,
    track: TrackKind,
    quality: StreamQuality,
    origin: Option<Origin>,
    offset: i64,
    last_out: Option<u64>,
    layer: Option<Layer>,
    target: Option<Layer>,
    selector: LayerSelector,
    publisher: Option<Slot>,
    ceiling_kbps: u32,
    frames: u64,
    codec: Option<VideoCodec>,
    relayed_at: Option<Instant>,
    counted: bool,
}

pub fn video_codec(codec: Codec) -> Option<VideoCodec> {
    match codec {
        Codec::Av1 => Some(VideoCodec::Av1),
        Codec::Vp9 => Some(VideoCodec::Vp9),
        Codec::H265 => Some(VideoCodec::H265),
        Codec::H264 => Some(VideoCodec::H264),
        Codec::Vp8 => Some(VideoCodec::Vp8),
        _ => None,
    }
}

pub fn agreed_codec<'a>(
    publisher: &SfuCodecs,
    viewers: impl Iterator<Item = &'a SfuCodecs> + Clone,
) -> VideoCodec {
    VideoCodec::PREFERENCE
        .into_iter()
        .find(|codec| {
            publisher.sends(*codec) && viewers.clone().all(|viewer| viewer.receives(*codec))
        })
        .unwrap_or(VideoCodec::Vp8)
}

fn preference_rank(codec: VideoCodec) -> usize {
    VideoCodec::PREFERENCE
        .iter()
        .position(|known| *known == codec)
        .unwrap_or(VideoCodec::PREFERENCE.len())
}

fn subscribed_track(subscription: &SfuSubscription) -> TrackKind {
    match subscription.source {
        Some(_) => subscription.track,
        None => TrackKind::Video,
    }
}

impl Outbound {
    fn new(mid: Mid, subscription: &SfuSubscription) -> Self {
        Self {
            mid,
            user_id: subscription.user_id,
            source: subscription.source,
            track: subscribed_track(subscription),
            quality: subscription.quality,
            origin: None,
            offset: 0,
            last_out: None,
            layer: None,
            target: None,
            selector: LayerSelector::default(),
            publisher: None,
            ceiling_kbps: quality_ceiling_kbps(subscription.quality, &LayerPlan::DEFAULT),
            frames: 0,
            codec: None,
            relayed_at: None,
            counted: false,
        }
    }

    fn relayed(&self, now: Instant) -> bool {
        self.relayed_at
            .is_some_and(|at| now.saturating_duration_since(at) <= FEED_TIMEOUT)
    }

    fn budget_ceiling(&self, budget_kbps: Option<u32>, rates: [u32; 3]) -> Layer {
        match budget_kbps {
            Some(_) if !self.counted => Layer::Low,
            budget => budget_ceiling(budget, rates),
        }
    }

    fn is_video(&self) -> bool {
        self.source.is_some() && self.track.is_video()
    }

    fn watches(&self, user_id: UserId, source: VideoSource) -> bool {
        self.user_id == user_id && self.source == Some(source) && self.track.is_video()
    }

    fn hears_screen(&self, user_id: UserId) -> bool {
        self.user_id == user_id
            && self.source == Some(VideoSource::Screen)
            && self.track == TrackKind::Audio
    }

    fn same_feed(&self, subscription: &SfuSubscription) -> bool {
        self.user_id == subscription.user_id
            && self.source == subscription.source
            && self.track == subscribed_track(subscription)
    }

    fn rebase(&mut self, origin: Origin, ticks: u64, step: u64) -> u64 {
        if self.origin != Some(origin) {
            self.offset = match self.last_out {
                Some(last) => {
                    let target = i128::from(last.saturating_add(step));
                    i64::try_from(target - i128::from(ticks)).unwrap_or(0)
                }
                None => 0,
            };
            self.origin = Some(origin);
        }
        let out = ticks.saturating_add_signed(self.offset);
        self.last_out = Some(out);
        out
    }
}

#[derive(Clone, Copy, Default)]
struct Feed {
    rid: Option<Rid>,
    seen_at: Option<Instant>,
    paused: bool,
    asked_at: Option<Instant>,
    unanswered: u8,
    window_start: Option<Instant>,
    window_bytes: u64,
    kbps: Option<u32>,
    over: u8,
    capped: bool,
}

impl Feed {
    fn count(&mut self, bytes: usize, now: Instant, cap_kbps: Option<u32>) {
        let start = *self.window_start.get_or_insert(now);
        self.window_bytes = self
            .window_bytes
            .saturating_add(u64::try_from(bytes).unwrap_or(u64::MAX));
        let elapsed = now.saturating_duration_since(start);
        if elapsed < RATE_WINDOW {
            return;
        }
        let millis = u64::try_from(elapsed.as_millis())
            .unwrap_or(u64::MAX)
            .max(1);
        let kbps = self.window_bytes.saturating_mul(8) / millis;
        let kbps = u32::try_from(kbps).unwrap_or(u32::MAX);
        self.kbps = Some(kbps);
        self.window_start = Some(now);
        self.window_bytes = 0;
        let over = cap_kbps
            .is_some_and(|cap| u64::from(kbps) * 100 > u64::from(cap) * CAP_TOLERANCE_PERCENT);
        self.over = if over { self.over.saturating_add(1) } else { 0 };
        self.capped = self.over >= CAP_WINDOWS;
    }

    fn sent_kbps(&self, now: Instant) -> u32 {
        let Some(start) = self.window_start else {
            return 0;
        };
        let elapsed = now.saturating_duration_since(start);
        let millis = u64::try_from(elapsed.max(RATE_WINDOW).as_millis())
            .unwrap_or(u64::MAX)
            .max(1);
        let open = u32::try_from(self.window_bytes.saturating_mul(8) / millis).unwrap_or(u32::MAX);
        match self.kbps {
            Some(closed) if elapsed < RATE_WINDOW => closed.max(open),
            _ => open,
        }
    }
}

struct Publication {
    mid: Mid,
    source: VideoSource,
    track: TrackKind,
    profile: Option<StreamQuality>,
    feeds: [Feed; 3],
    codec: Option<VideoCodec>,
    agreed: Option<VideoCodec>,
    upgraded_at: Option<Instant>,
    upgrades_undone: u32,
}

impl Publication {
    fn new(mid: Mid, declared: &SfuPublication) -> Self {
        Self {
            mid,
            source: declared.source,
            track: declared.track,
            profile: declared.profile.filter(|quality| quality.is_profile()),
            feeds: [Feed::default(); 3],
            codec: None,
            agreed: None,
            upgraded_at: None,
            upgrades_undone: 0,
        }
    }

    fn rates(&self) -> [u32; 3] {
        let plan = self.plan();
        let mut rates = plan.kbps;
        for layer in Layer::ALL {
            if let Some(kbps) = self.feeds[layer.index()].kbps {
                rates[layer.index()] = kbps.max(1);
            }
        }
        rates
    }

    fn spacing(&self) -> Duration {
        let doublings = self.upgrades_undone.saturating_sub(1);
        CODEC_UPGRADE_SPACING * (1 << doublings.min(CODEC_SPACING_DOUBLINGS_MAX))
    }

    fn plan(&self) -> LayerPlan {
        LayerPlan::of(self.profile)
    }

    fn carries_video(&self, source: VideoSource) -> bool {
        self.source == source && self.track.is_video()
    }

    fn carries_screen_audio(&self) -> bool {
        self.source == VideoSource::Screen && self.track == TrackKind::Audio
    }

    fn observe(
        &mut self,
        data: &MediaData,
        now: Instant,
        cap_kbps: Option<u32>,
    ) -> Option<VideoCodec> {
        let feed = &mut self.feeds[Layer::from_rid(data.rid.as_deref()).index()];
        feed.rid = data.rid;
        feed.seen_at = Some(now);
        feed.paused = false;
        if data.is_keyframe() {
            feed.unanswered = 0;
        }
        if !self.track.is_video() {
            return None;
        }
        feed.count(data.data.len(), now, cap_kbps);
        let codec = video_codec(data.params.spec().codec);
        let changed = codec.is_some() && self.codec.is_some() && codec != self.codec;
        if codec.is_some() {
            self.codec = codec;
        }
        if changed {
            codec
        } else {
            None
        }
    }

    fn live(&self, now: Instant) -> LayerSet {
        Layer::ALL
            .into_iter()
            .filter(|layer| {
                let feed = &self.feeds[layer.index()];
                !feed.paused
                    && feed
                        .seen_at
                        .is_some_and(|at| now.saturating_duration_since(at) <= FEED_TIMEOUT)
            })
            .fold(LayerSet::EMPTY, LayerSet::with)
    }

    fn available(&self, now: Instant) -> LayerSet {
        let live = self.live(now);
        let lowest = live.layers().min();
        live.layers()
            .filter(|layer| !self.feeds[layer.index()].capped || Some(*layer) == lowest)
            .fold(LayerSet::EMPTY, LayerSet::with)
    }

    fn capped(&self) -> Vec<Layer> {
        Layer::ALL
            .into_iter()
            .filter(|layer| self.feeds[layer.index()].capped)
            .collect()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MediaFlags {
    pub mute: bool,
    pub deaf: bool,
    pub stream: bool,
    pub video: bool,
    pub whisper_targets: Vec<UserId>,
    pub silenced: bool,
}

impl MediaFlags {
    fn allows(&self, source: VideoSource) -> bool {
        match source {
            VideoSource::Screen => self.stream,
            VideoSource::Camera => self.video,
        }
    }

    fn reaches(&self, listener: UserId) -> bool {
        self.whisper_targets.is_empty() || self.whisper_targets.contains(&listener)
    }
}

struct Appetite {
    left: u32,
    refilled_at: Instant,
    asked_at: Option<Instant>,
}

impl Appetite {
    fn new(now: Instant) -> Self {
        Self {
            left: KEYFRAME_BURST,
            refilled_at: now,
            asked_at: None,
        }
    }

    fn refill(&mut self, now: Instant) {
        while self.left < KEYFRAME_BURST
            && now.saturating_duration_since(self.refilled_at) >= KEYFRAME_REFILL
        {
            self.left += 1;
            self.refilled_at += KEYFRAME_REFILL;
        }
        if self.left >= KEYFRAME_BURST {
            self.refilled_at = now;
        }
    }

    fn admit(&mut self, now: Instant) -> bool {
        let asked_just_now = self
            .asked_at
            .is_some_and(|at| now.saturating_duration_since(at) < KEYFRAME_INTERVAL);
        if asked_just_now {
            return true;
        }
        self.refill(now);
        if self.left == 0 {
            return false;
        }
        self.left -= 1;
        self.asked_at = Some(now);
        true
    }
}

#[derive(Default)]
struct Appetites(HashMap<(UserId, UserId, usize), Appetite>);

impl Appetites {
    fn admit(
        &mut self,
        viewer: UserId,
        publisher: UserId,
        source: VideoSource,
        now: Instant,
    ) -> bool {
        if self.0.len() >= APPETITES_KEPT {
            self.0.retain(|_, appetite| {
                appetite.refill(now);
                appetite.left < KEYFRAME_BURST
            });
        }
        self.0
            .entry((viewer, publisher, source.index()))
            .or_insert_with(|| Appetite::new(now))
            .admit(now)
    }
}

struct Participant {
    user_id: UserId,
    channel_id: ChannelId,
    route_key: u32,
    session: SessionKey,
    rtc: Rtc,
    encrypted: bool,
    flags: MediaFlags,
    outbound: Vec<Outbound>,
    timelines: Vec<(Mid, u64)>,
    publications: Vec<Publication>,
    uplink: StreamStats,
    last_seq: Option<u16>,
    downlink: Downlink,
    signals: LinkSignals,
    min_rtt_ms: Option<u32>,
    codecs: SfuCodecs,
    announced: bool,
    budget_kbps: Option<u32>,
    bandwidth_plan: (u32, u32),
    frames_in: u64,
    frames_out: u64,
    frames_dropped: u64,
    video_frames_in: u64,
    video_frames_out: u64,
    screen_audio_frames_in: u64,
    screen_audio_frames_out: u64,
    keyframe_requests: u64,
    nacks: Vec<(Mid, Option<Rid>, u64)>,
    reported_out: u64,
    rtt_ms: Option<u32>,
    created_at: Instant,
    connected: bool,
    disconnected_at: Option<Instant>,
    next_timeout: Instant,
}

impl Participant {
    fn status(&self, now: Instant) -> SfuParticipantStatus {
        SfuParticipantStatus {
            user_id: self.user_id,
            channel_id: self.channel_id,
            connected: self.connected,
            mute: self.flags.mute,
            deaf: self.flags.deaf,
            frames_in: self.frames_in,
            frames_out: self.frames_out,
            frames_dropped: self.frames_dropped,
            downlink_kbps: self.downlink.estimate_kbps(),
            rtt_ms: self.rtt_ms,
            twcc_kbps: self.downlink.congestion_kbps(),
            stream: self.flags.stream,
            video: self.flags.video,
            video_frames_in: self.video_frames_in,
            video_frames_out: self.video_frames_out,
            keyframe_requests: self.keyframe_requests,
            nacks: self.nacks.iter().map(|(_, _, count)| *count).sum(),
            publishing: self
                .publications
                .iter()
                .map(|publication| {
                    let video = publication.track.is_video();
                    SfuPublishStatus {
                        source: publication.source,
                        layers: if video {
                            publication.available(now).layers().collect()
                        } else {
                            Vec::new()
                        },
                        track: publication.track,
                        profile: publication.profile,
                        codec: publication.codec,
                        layer_kbps: if video {
                            publication.rates().to_vec()
                        } else {
                            Vec::new()
                        },
                        audience: Vec::new(),
                        capped: if video {
                            publication.capped()
                        } else {
                            Vec::new()
                        },
                    }
                })
                .collect(),
            watching: self
                .outbound
                .iter()
                .filter_map(|outbound| {
                    Some(SfuWatchStatus {
                        user_id: outbound.user_id,
                        source: outbound.source?,
                        quality: outbound.quality,
                        layer: outbound.layer,
                        target: outbound.target,
                        frames: outbound.frames,
                        track: outbound.track,
                        codec: outbound.codec,
                    })
                })
                .collect(),
            screen_audio_frames_in: self.screen_audio_frames_in,
            screen_audio_frames_out: self.screen_audio_frames_out,
            injected: false,
            loss_permille: self.connected.then_some(self.signals.loss_permille),
            budget_kbps: self.budget_kbps,
        }
    }

    fn subscribe(&mut self, subscriptions: &[SfuSubscription]) {
        let mut next = Vec::with_capacity(subscriptions.len());
        for subscription in subscriptions {
            if subscription.user_id == self.user_id
                || subscription.mid.is_empty()
                || subscription.mid.len() > SFU_MID_MAX_BYTES
            {
                continue;
            }
            let kind = match (subscription.source, subscribed_track(subscription)) {
                (None, _) => MediaKind::Audio,
                (Some(_), TrackKind::Video) => MediaKind::Video,
                (Some(VideoSource::Screen), TrackKind::Audio) => MediaKind::Audio,
                (Some(VideoSource::Camera), TrackKind::Audio) => continue,
            };
            let mid = Mid::from(subscription.mid.as_str());
            let sendable = self.rtc.media(mid).is_some_and(|media| {
                media.kind() == kind
                    && matches!(media.direction(), Direction::SendOnly | Direction::SendRecv)
            });
            let duplicate = next
                .iter()
                .any(|known: &Outbound| known.mid == mid || known.same_feed(subscription));
            if !sendable || duplicate {
                continue;
            }
            match self.outbound.iter().position(|known| known.mid == mid) {
                Some(position) => {
                    let mut kept = self.outbound.swap_remove(position);
                    if !kept.same_feed(subscription) {
                        kept.origin = None;
                        kept.layer = None;
                        kept.target = None;
                        kept.publisher = None;
                        kept.frames = 0;
                        kept.codec = None;
                        kept.relayed_at = None;
                        kept.counted = false;
                        kept.selector.reset();
                    }
                    if kept.quality != subscription.quality {
                        kept.selector.reset();
                    }
                    kept.user_id = subscription.user_id;
                    kept.source = subscription.source;
                    kept.track = subscribed_track(subscription);
                    kept.quality = subscription.quality;
                    next.push(kept);
                }
                None => {
                    let mut created = Outbound::new(mid, subscription);
                    created.last_out = self
                        .timelines
                        .iter()
                        .find(|(known, _)| *known == mid)
                        .map(|(_, last)| *last);
                    next.push(created);
                }
            }
        }
        for dropped in &self.outbound {
            let Some(last) = dropped.last_out else {
                continue;
            };
            match self
                .timelines
                .iter_mut()
                .find(|(known, _)| *known == dropped.mid)
            {
                Some(entry) => entry.1 = last,
                None => self.timelines.push((dropped.mid, last)),
            }
        }
        self.outbound = next;
        self.plan_bandwidth();
    }

    fn publish(&mut self, publications: &[SfuPublication]) {
        let mut next: Vec<Publication> = Vec::with_capacity(SFU_PUBLICATIONS_MAX);
        for publication in publications.iter().take(SFU_PUBLICATIONS_MAX) {
            if publication.mid.is_empty()
                || publication.mid.len() > SFU_MID_MAX_BYTES
                || !publication.is_valid_track()
            {
                continue;
            }
            let mid = Mid::from(publication.mid.as_str());
            let kind = if publication.track.is_video() {
                MediaKind::Video
            } else {
                MediaKind::Audio
            };
            let receivable = self.rtc.media(mid).is_some_and(|media| {
                media.kind() == kind
                    && matches!(media.direction(), Direction::RecvOnly | Direction::SendRecv)
            });
            let duplicate = next.iter().any(|known| {
                known.mid == mid
                    || (known.source == publication.source && known.track == publication.track)
            });
            if !receivable || duplicate {
                continue;
            }
            let previous = self.publications.iter().position(|known| {
                known.mid == mid
                    && known.source == publication.source
                    && known.track == publication.track
            });
            match previous {
                Some(position) => {
                    let mut kept = self.publications.swap_remove(position);
                    kept.profile = publication.profile.filter(|quality| quality.is_profile());
                    next.push(kept);
                }
                None => next.push(Publication::new(mid, publication)),
            }
        }
        self.publications = next;
    }

    fn plan_bandwidth(&mut self) {
        let desired = self
            .outbound
            .iter()
            .filter(|outbound| outbound.is_video())
            .map(|outbound| outbound.ceiling_kbps)
            .fold(0u32, u32::saturating_add);
        let plan = (0, desired);
        if plan != self.bandwidth_plan {
            self.bandwidth_plan = plan;
            self.rtc.bwe().set_bitrate(
                Bitrate::kbps(u64::from(plan.0)),
                Bitrate::kbps(u64::from(plan.1)),
            );
        }
    }

    fn observe_uplink(&mut self, data: &MediaData, now_ms: u64) -> crate::stats::SequenceStep {
        let seq = data.seq_range.end().as_u16();
        let timestamp = data.time.rebase(Frequency::FORTY_EIGHT_KHZ).numer() as u32;
        let step = self
            .uplink
            .observe(self.last_seq, seq, timestamp, now_ms, OPUS_CLOCK_RATE);
        if matches!(
            step,
            crate::stats::SequenceStep::First
                | crate::stats::SequenceStep::Advance { .. }
                | crate::stats::SequenceStep::Restart
        ) {
            self.last_seq = Some(seq);
        }
        step
    }

    fn on_peer_stats(&mut self, stats: &PeerStats, now_ms: u64) {
        self.rtt_ms = stats
            .rtt
            .map(|rtt| u32::try_from(rtt.as_millis()).unwrap_or(u32::MAX));
        let sent = self.frames_out.saturating_add(self.video_frames_out);
        let total = sent.saturating_sub(self.reported_out);
        self.reported_out = sent;
        let total = u32::try_from(total).unwrap_or(u32::MAX);
        let fraction = f64::from(stats.egress_loss_fraction.unwrap_or(0.0).clamp(0.0, 1.0));
        let lost = (fraction * f64::from(total)).round() as u32;
        self.downlink
            .on_receiver_report(lost, total, self.rtt_ms, now_ms);
        if let Some(rtt) = self.rtt_ms {
            self.min_rtt_ms = Some(self.min_rtt_ms.map_or(rtt, |known| known.min(rtt)));
        }
        self.signals = LinkSignals {
            estimate_kbps: self.downlink.estimate_kbps(),
            loss_permille: (fraction * 1000.0).round() as u32,
            queue_ms: match (self.rtt_ms, self.min_rtt_ms) {
                (Some(rtt), Some(floor)) => rtt.saturating_sub(floor),
                _ => 0,
            },
        };
    }
}

struct Injector {
    slot: Slot,
    user_id: UserId,
    channel_id: ChannelId,
    mute: bool,
    recipients: Vec<Slot>,
    ticks: u64,
    last_frame: Option<Instant>,
    window_start: Instant,
    window_frames: u32,
    frames_in: u64,
    frames_out: u64,
    frames_dropped: u64,
    touched: Instant,
}

impl Injector {
    fn admit(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.window_start) >= INJECTOR_WINDOW {
            self.window_start = now;
            self.window_frames = 0;
        }
        if self.window_frames >= INJECTOR_FRAMES_PER_SECOND {
            return false;
        }
        self.window_frames += 1;
        true
    }

    fn stamp(&mut self, now: Instant) -> u64 {
        let step = match self.last_frame {
            Some(last) => {
                let gap = now.saturating_duration_since(last);
                if gap > INJECTOR_RESYNC {
                    let frames = u64::try_from(gap.as_millis() / 20).unwrap_or(1).max(1);
                    frames.saturating_mul(OPUS_FRAME_TICKS)
                } else {
                    OPUS_FRAME_TICKS
                }
            }
            None => 0,
        };
        self.last_frame = Some(now);
        self.ticks = self.ticks.wrapping_add(step);
        self.ticks
    }

    fn status(&self) -> SfuParticipantStatus {
        SfuParticipantStatus {
            user_id: self.user_id,
            channel_id: self.channel_id,
            connected: true,
            mute: self.mute,
            deaf: true,
            frames_in: self.frames_in,
            frames_out: self.frames_out,
            frames_dropped: self.frames_dropped,
            downlink_kbps: 0,
            rtt_ms: None,
            twcc_kbps: None,
            stream: false,
            video: false,
            video_frames_in: 0,
            video_frames_out: 0,
            keyframe_requests: 0,
            nacks: 0,
            publishing: Vec::new(),
            watching: Vec::new(),
            screen_audio_frames_in: 0,
            screen_audio_frames_out: 0,
            injected: true,
            loss_permille: None,
            budget_kbps: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EngineLoad {
    pub participants: usize,
    pub rooms: usize,
    pub audio_routes: usize,
    pub screen_routes: usize,
    pub camera_routes: usize,
    pub screen_audio_routes: usize,
    pub idle: bool,
}

pub struct OfferArgs {
    pub user_id: UserId,
    pub channel_id: ChannelId,
    pub token: Option<String>,
    pub session: Option<String>,
    pub sdp: String,
    pub subscriptions: Vec<SfuSubscription>,
    pub publications: Vec<SfuPublication>,
    pub flags: MediaFlags,
    pub codecs: Option<SfuCodecs>,
    pub encrypted: bool,
}

pub struct Engine {
    validator: TokenValidator,
    candidate: SocketAddr,
    epoch: Instant,
    clock: Instant,
    next_slot: Slot,
    participants: HashMap<Slot, Participant>,
    by_user: HashMap<UserId, Slot>,
    by_addr: HashMap<SocketAddr, Slot>,
    router: RtpRouter<Slot>,
    video_routes: [RtpRouter<Slot>; 2],
    screen_audio_routes: RtpRouter<Slot>,
    rooms: HashMap<ChannelId, RoomStats>,
    pending: Vec<(Slot, MediaData)>,
    forwarding: Vec<(Slot, MediaData)>,
    keyframe_relays: Vec<(Slot, Mid)>,
    appetites: Appetites,
    scratch: Vec<Slot>,
    due: Vec<Slot>,
    injectors: HashMap<u64, Injector>,
    injector_of: HashMap<(UserId, ChannelId), u64>,
    next_feed: u64,
    limits: SfuLimits,
    codec_notices: Vec<SfuCodecNotice>,
    budget_at: Option<Instant>,
}

fn error(reason: &str) -> SfuReply {
    SfuReply::Error {
        reason: reason.to_owned(),
    }
}

fn is_stun(datagram: &[u8]) -> bool {
    datagram.first().is_some_and(|first| *first < 4)
}

impl Engine {
    pub fn new(secret: impl Into<String>, candidate: SocketAddr) -> Self {
        let now = Instant::now();
        Self {
            validator: TokenValidator::new(secret),
            candidate,
            epoch: now,
            clock: now,
            next_slot: 1,
            participants: HashMap::new(),
            by_user: HashMap::new(),
            by_addr: HashMap::new(),
            router: RtpRouter::new(),
            video_routes: [RtpRouter::new(), RtpRouter::new()],
            screen_audio_routes: RtpRouter::new(),
            rooms: HashMap::new(),
            pending: Vec::new(),
            forwarding: Vec::new(),
            keyframe_relays: Vec::new(),
            appetites: Appetites::default(),
            scratch: Vec::new(),
            due: Vec::new(),
            injectors: HashMap::new(),
            injector_of: HashMap::new(),
            next_feed: 1,
            limits: SfuLimits::default(),
            codec_notices: Vec::new(),
            budget_at: None,
        }
    }

    pub fn set_limits(&mut self, limits: SfuLimits) {
        self.limits = SfuLimits {
            layer_kbps: limits.layer_kbps.filter(|kbps| *kbps > 0),
            egress_kbps: limits.egress_kbps.filter(|kbps| *kbps > 0),
        };
        if self.limits.egress_kbps.is_none() {
            self.forget_budget();
        }
        let channels: Vec<ChannelId> = self.rooms.keys().copied().collect();
        for channel_id in channels {
            self.recompute(channel_id);
        }
    }

    pub fn limits(&self) -> SfuLimits {
        self.limits
    }

    pub fn take_codec_notices(&mut self) -> Vec<SfuCodecNotice> {
        std::mem::take(&mut self.codec_notices)
    }

    pub fn inspect(&self, user_id: UserId, channel_id: ChannelId) -> Option<SfuParticipantStatus> {
        let slot = self.by_user.get(&user_id)?;
        let participant = self.participants.get(slot)?;
        if participant.channel_id != channel_id {
            return None;
        }
        let mut status = participant.status(self.clock);
        self.fill_audience(&mut status);
        Some(status)
    }

    fn fill_audience(&self, status: &mut SfuParticipantStatus) {
        for publishing in status
            .publishing
            .iter_mut()
            .filter(|publishing| publishing.track.is_video())
        {
            let mut audience = vec![0u32; 3];
            for viewer in self.participants.values() {
                for outbound in viewer
                    .outbound
                    .iter()
                    .filter(|outbound| outbound.watches(status.user_id, publishing.source))
                {
                    if let Some(layer) = outbound.layer {
                        audience[layer.index()] = audience[layer.index()].saturating_add(1);
                    }
                }
            }
            publishing.audience = audience;
        }
    }

    pub fn candidate(&self) -> SocketAddr {
        self.candidate
    }

    pub fn participant_count(&self) -> usize {
        self.participants.len()
    }

    pub fn room_size(&self, channel_id: ChannelId) -> usize {
        self.participants
            .values()
            .filter(|participant| participant.channel_id == channel_id)
            .count()
            + self.injectors_in(channel_id)
    }

    fn injectors_in(&self, channel_id: ChannelId) -> usize {
        self.injectors
            .values()
            .filter(|injector| injector.channel_id == channel_id)
            .count()
    }

    pub fn injector_count(&self) -> usize {
        self.injectors.len()
    }

    pub fn open_feed(
        &mut self,
        user_id: UserId,
        channel_id: ChannelId,
        mute: bool,
        now: Instant,
    ) -> Result<u64, &'static str> {
        self.advance_clock(now);
        let previous = self.injector_of.get(&(user_id, channel_id)).copied();
        let staying = previous
            .and_then(|feed| self.injectors.get(&feed))
            .is_some_and(|injector| injector.channel_id == channel_id);
        if self.room_size(channel_id) - usize::from(staying) >= MAX_PARTICIPANTS_PER_ROOM {
            return Err("room_full");
        }
        if let Some(feed) = previous {
            self.close_feed(feed);
        }
        if let Some(slot) = self.by_user.get(&user_id).copied() {
            self.remove(slot);
        }
        let slot = self.next_slot;
        self.next_slot = self.next_slot.wrapping_add(1).max(1);
        let feed = self.next_feed;
        self.next_feed = self.next_feed.wrapping_add(1).max(1);
        self.injectors.insert(
            feed,
            Injector {
                slot,
                user_id,
                channel_id,
                mute,
                recipients: Vec::new(),
                ticks: 0,
                last_frame: None,
                window_start: now,
                window_frames: 0,
                frames_in: 0,
                frames_out: 0,
                frames_dropped: 0,
                touched: now,
            },
        );
        self.injector_of.insert((user_id, channel_id), feed);
        self.rooms.entry(channel_id).or_default();
        self.recompute(channel_id);
        info!(user = %user_id, channel = %channel_id, "bot audio feed opened");
        Ok(feed)
    }

    pub fn close_feed(&mut self, feed: u64) -> bool {
        let Some(injector) = self.injectors.remove(&feed) else {
            return false;
        };
        let key = (injector.user_id, injector.channel_id);
        if self.injector_of.get(&key) == Some(&feed) {
            self.injector_of.remove(&key);
        }
        let channel_id = injector.channel_id;
        if self.room_size(channel_id) == 0 {
            self.rooms.remove(&channel_id);
        }
        debug!(user = %injector.user_id, channel = %channel_id, "bot audio feed closed");
        true
    }

    pub fn inject(
        &mut self,
        feed: u64,
        payload: &[u8],
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> bool {
        self.advance_clock(now);
        let Some(injector) = self.injectors.get_mut(&feed) else {
            return false;
        };
        injector.touched = now;
        if payload.is_empty() || payload.len() > BOT_VOICE_PACKET_MAX_BYTES || !injector.admit(now)
        {
            injector.frames_dropped += 1;
            return false;
        }
        injector.frames_in += 1;
        if injector.mute {
            return false;
        }
        let ticks = injector.stamp(now);
        let (slot, user_id, channel_id) = (injector.slot, injector.user_id, injector.channel_id);
        self.scratch.clear();
        self.scratch.extend_from_slice(&injector.recipients);
        let data: Arc<[u8]> = Arc::from(payload);
        let mut forwarded = 0u64;
        for index in 0..self.scratch.len() {
            let recipient = self.scratch[index];
            let Some(participant) = self.participants.get_mut(&recipient) else {
                continue;
            };
            if !participant.connected || participant.channel_id != channel_id {
                continue;
            }
            let Some(outbound) = participant
                .outbound
                .iter_mut()
                .find(|outbound| outbound.user_id == user_id && outbound.source.is_none())
            else {
                continue;
            };
            let mid = outbound.mid;
            let time = MediaTime::new(
                outbound.rebase((slot, 0), ticks, OPUS_FRAME_TICKS),
                Frequency::FORTY_EIGHT_KHZ,
            );
            let Some(writer) = participant.rtc.writer(mid) else {
                continue;
            };
            let Some(pt) = writer
                .payload_params()
                .find(|params| params.spec().codec == Codec::Opus)
                .map(PayloadParams::pt)
            else {
                continue;
            };
            if writer.write(pt, now, time, data.clone()).is_err() {
                continue;
            }
            participant.frames_out += 1;
            forwarded += 1;
            self.settle(recipient, now, out);
        }
        if let Some(injector) = self.injectors.get_mut(&feed) {
            injector.frames_out += forwarded;
        }
        if let Some(room) = self.rooms.get_mut(&channel_id) {
            room.packets_forwarded += forwarded;
        }
        self.flush(now, out);
        forwarded > 0
    }

    pub fn room_stats(&self, channel_id: ChannelId) -> Option<&RoomStats> {
        self.rooms.get(&channel_id)
    }

    pub fn routes(&self) -> usize {
        self.router.len()
    }

    pub fn video_routes(&self, source: VideoSource) -> usize {
        self.video_routes[source.index()].len()
    }

    pub fn screen_audio_routes(&self) -> usize {
        self.screen_audio_routes.len()
    }

    pub fn status(&self) -> Vec<SfuParticipantStatus> {
        let mut listed: Vec<SfuParticipantStatus> = self
            .participants
            .values()
            .map(|participant| participant.status(self.clock))
            .chain(self.injectors.values().map(Injector::status))
            .collect();
        for status in &mut listed {
            self.fill_audience(status);
        }
        listed.sort_unstable_by_key(|status| status.user_id);
        listed
    }

    pub fn sessions(&self) -> Vec<SfuSession> {
        let mut open: Vec<(Slot, &Participant)> = self
            .participants
            .iter()
            .map(|(slot, participant)| (*slot, participant))
            .collect();
        open.sort_unstable_by_key(|(slot, _)| *slot);
        open.into_iter()
            .take(SFU_SESSIONS_LISTED_MAX)
            .map(|(_, participant)| SfuSession {
                user_id: participant.user_id,
                channel_id: participant.channel_id,
                session: participant.session.as_str().to_owned(),
            })
            .collect()
    }

    pub fn rooms_status(&self) -> Vec<SfuRoomStatus> {
        let mut channels: Vec<ChannelId> = self.rooms.keys().copied().collect();
        channels.sort_unstable();
        channels
            .into_iter()
            .filter_map(|channel_id| {
                let stats = self.room_stats(channel_id)?;
                Some(SfuRoomStatus {
                    channel_id,
                    participants: self.room_size(channel_id),
                    packets_forwarded: stats.packets_forwarded,
                    packets_dropped: stats.packets_dropped,
                    packets_lost: stats.packets_lost,
                })
            })
            .collect()
    }

    pub fn load(&self) -> EngineLoad {
        EngineLoad {
            participants: self.participant_count(),
            rooms: self.rooms.len(),
            audio_routes: self.routes(),
            screen_routes: self.video_routes(VideoSource::Screen),
            camera_routes: self.video_routes(VideoSource::Camera),
            screen_audio_routes: self.screen_audio_routes(),
            idle: self.router.is_empty()
                && self.video_routes.iter().all(RtpRouter::is_empty)
                && self.screen_audio_routes.is_empty(),
        }
    }

    fn millis(&self, now: Instant) -> u64 {
        u64::try_from(now.saturating_duration_since(self.epoch).as_millis()).unwrap_or(u64::MAX)
    }

    fn advance_clock(&mut self, now: Instant) {
        self.clock = self.clock.max(now);
    }

    pub fn execute(
        &mut self,
        command: SfuCommand,
        now: Instant,
        wall_ms: u64,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> SfuReply {
        self.advance_clock(now);
        match command {
            SfuCommand::Offer {
                user_id,
                channel_id,
                token,
                session,
                sdp,
                subscriptions,
                publications,
                mute,
                deaf,
                stream,
                video,
                whisper_targets,
                silenced,
                codecs,
                encrypted,
            } => self.offer(
                OfferArgs {
                    user_id,
                    channel_id,
                    token,
                    session,
                    sdp,
                    subscriptions,
                    publications,
                    flags: MediaFlags {
                        mute,
                        deaf,
                        stream,
                        video,
                        whisper_targets,
                        silenced,
                    },
                    codecs,
                    encrypted,
                },
                now,
                wall_ms,
                out,
            ),
            SfuCommand::Subscribe {
                user_id,
                channel_id,
                session,
                subscriptions,
            } => {
                if subscriptions.len() > SFU_SUBSCRIPTIONS_MAX {
                    return error("too_many_subscriptions");
                }
                SfuReply::Done {
                    applied: self.resubscribe(
                        user_id,
                        channel_id,
                        &session,
                        &subscriptions,
                        now,
                        out,
                    ),
                }
            }
            SfuCommand::State {
                user_id,
                channel_id,
                mute,
                deaf,
                stream,
                video,
                whisper_targets,
                silenced,
            } => SfuReply::Done {
                applied: self.set_state(
                    user_id,
                    channel_id,
                    MediaFlags {
                        mute,
                        deaf,
                        stream,
                        video,
                        whisper_targets,
                        silenced,
                    },
                ),
            },
            SfuCommand::Disconnect {
                user_id,
                channel_id,
                session,
            } => SfuReply::Done {
                applied: match session {
                    Some(session) => self.close_session(user_id, channel_id, &session),
                    None => self.disconnect(user_id, channel_id),
                },
            },
            SfuCommand::Status => SfuReply::Status {
                participants: self.status(),
                rooms: self.rooms_status(),
            },
            SfuCommand::Sessions => SfuReply::Sessions {
                sessions: self.sessions(),
            },
            SfuCommand::Inspect {
                user_id,
                channel_id,
            } => SfuReply::Participant {
                status: self.inspect(user_id, channel_id).map(Box::new),
            },
            SfuCommand::Codecs => {
                let channels: Vec<ChannelId> = self.rooms.keys().copied().collect();
                for channel_id in channels {
                    self.agree_codecs(channel_id, now);
                }
                SfuReply::Codecs {
                    notices: self.take_codec_notices(),
                    limits: self.limits,
                }
            }
        }
    }

    pub fn offer(
        &mut self,
        args: OfferArgs,
        now: Instant,
        wall_ms: u64,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> SfuReply {
        if args.sdp.is_empty() || args.sdp.len() > SFU_SDP_MAX_BYTES {
            return error("invalid_sdp");
        }
        if args.subscriptions.len() > SFU_SUBSCRIPTIONS_MAX {
            return error("too_many_subscriptions");
        }
        if args.publications.len() > SFU_PUBLICATIONS_MAX {
            return error("too_many_publications");
        }
        if args
            .codecs
            .as_ref()
            .is_some_and(|codecs| !codecs.is_valid())
        {
            return error("too_many_codecs");
        }
        let Ok(offer) = SdpOffer::from_sdp_string(&args.sdp) else {
            return error("invalid_sdp");
        };
        match (args.token.as_deref(), args.session.as_deref()) {
            (_, Some(session)) => self.renegotiate(&args, session, offer, now, out),
            (Some(token), None) => self.open(&args, token, offer, now, wall_ms, out),
            (None, None) => error("missing_credentials"),
        }
    }

    fn open(
        &mut self,
        args: &OfferArgs,
        token: &str,
        offer: SdpOffer,
        now: Instant,
        wall_ms: u64,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> SfuReply {
        let wall_secs = wall_ms / 1000;
        let Some(claims) = self.validator.verify(token, wall_secs) else {
            return error("invalid_token");
        };
        if claims.user_id != args.user_id || claims.channel_id != args.channel_id {
            return error("token_mismatch");
        }
        if self.validator.is_spent(token, wall_secs) {
            return error("token_already_used");
        }
        let previous = self.by_user.get(&args.user_id).copied();
        let occupancy = self
            .participants
            .iter()
            .filter(|(slot, participant)| {
                participant.channel_id == args.channel_id && Some(**slot) != previous
            })
            .count()
            + self.injectors_in(args.channel_id);
        if occupancy >= MAX_PARTICIPANTS_PER_ROOM {
            return error("room_full");
        }
        let conflict = self.participants.values().any(|participant| {
            participant.route_key == claims.ssrc && participant.user_id != args.user_id
        });
        if conflict {
            return error("ssrc_conflict");
        }
        let mut rtc = Rtc::builder()
            .set_ice_lite(true)
            .clear_codecs()
            .enable_opus(true, false)
            .enable_av1(true)
            .enable_vp9(true)
            .enable_h265(true)
            .enable_h264(true)
            .enable_vp8(true)
            .enable_bwe(Some(Bitrate::kbps(u64::from(START_KBPS))))
            .set_reordering_size_audio(0)
            .set_stats_interval(Some(STATS_INTERVAL))
            .build(now);
        let Ok(candidate) = Candidate::host(self.candidate, "udp") else {
            return error("invalid_candidate");
        };
        rtc.add_local_candidate(candidate);
        let Ok(answer) = rtc.sdp_api().accept_offer(offer) else {
            return error("offer_rejected");
        };
        if self.validator.admit(token, wall_secs).is_none() {
            return error("token_already_used");
        }
        if let Some(previous) = previous {
            self.remove(previous);
        }
        let session = self.validator.issue_session_key(token, wall_ms);
        let slot = self.next_slot;
        self.next_slot = self.next_slot.wrapping_add(1).max(1);
        let mut participant = Participant {
            user_id: args.user_id,
            channel_id: args.channel_id,
            route_key: claims.ssrc,
            session: session.clone(),
            rtc,
            encrypted: args.encrypted,
            flags: args.flags.clone(),
            outbound: Vec::new(),
            timelines: Vec::new(),
            publications: Vec::new(),
            uplink: StreamStats::default(),
            last_seq: None,
            downlink: Downlink::default(),
            signals: LinkSignals {
                estimate_kbps: START_KBPS,
                ..LinkSignals::default()
            },
            min_rtt_ms: None,
            codecs: args.codecs.clone().unwrap_or_else(SfuCodecs::legacy),
            announced: args.codecs.is_some(),
            budget_kbps: None,
            bandwidth_plan: (0, 0),
            frames_in: 0,
            frames_out: 0,
            frames_dropped: 0,
            video_frames_in: 0,
            video_frames_out: 0,
            screen_audio_frames_in: 0,
            screen_audio_frames_out: 0,
            keyframe_requests: 0,
            nacks: Vec::new(),
            reported_out: 0,
            rtt_ms: None,
            created_at: now,
            connected: false,
            disconnected_at: None,
            next_timeout: now,
        };
        participant.subscribe(&args.subscriptions);
        participant.publish(&args.publications);
        self.participants.insert(slot, participant);
        self.by_user.insert(args.user_id, slot);
        self.rooms.entry(args.channel_id).or_default();
        self.recompute(args.channel_id);
        self.settle(slot, now, out);
        self.greet_viewer(slot, now, out);
        self.flush(now, out);
        info!(user = %args.user_id, channel = %args.channel_id, "voice participant opened a WebRTC session");
        SfuReply::Answer {
            session: session.as_str().to_owned(),
            sdp: answer.to_sdp_string(),
        }
    }

    fn renegotiate(
        &mut self,
        args: &OfferArgs,
        session: &str,
        offer: SdpOffer,
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> SfuReply {
        let Some(slot) = self.by_user.get(&args.user_id).copied() else {
            return error("unknown_session");
        };
        let Some(participant) = self.participants.get_mut(&slot) else {
            return error("unknown_session");
        };
        if participant.channel_id != args.channel_id || !participant.session.matches(Some(session))
        {
            return error("invalid_session");
        }
        let Ok(answer) = participant.rtc.sdp_api().accept_offer(offer) else {
            return error("offer_rejected");
        };
        participant.subscribe(&args.subscriptions);
        participant.publish(&args.publications);
        participant.encrypted = args.encrypted;
        participant.flags = args.flags.clone();
        if let (Some(codecs), false) = (&args.codecs, participant.announced) {
            participant.codecs = codecs.clone();
            participant.announced = true;
        }
        let reply = SfuReply::Answer {
            session: participant.session.as_str().to_owned(),
            sdp: answer.to_sdp_string(),
        };
        self.recompute(args.channel_id);
        self.settle(slot, now, out);
        self.greet_viewer(slot, now, out);
        self.flush(now, out);
        reply
    }

    pub fn resubscribe(
        &mut self,
        user_id: UserId,
        channel_id: ChannelId,
        session: &str,
        subscriptions: &[SfuSubscription],
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> bool {
        let Some(slot) = self.by_user.get(&user_id).copied() else {
            return false;
        };
        let Some(participant) = self.participants.get_mut(&slot) else {
            return false;
        };
        if participant.channel_id != channel_id || !participant.session.matches(Some(session)) {
            return false;
        }
        participant.subscribe(subscriptions);
        self.recompute(channel_id);
        self.settle(slot, now, out);
        self.greet_viewer(slot, now, out);
        self.flush(now, out);
        true
    }

    fn feeds_of(&self, user_id: UserId) -> Vec<u64> {
        let mut feeds: Vec<u64> = self
            .injector_of
            .iter()
            .filter(|((owner, _), _)| *owner == user_id)
            .map(|(_, feed)| *feed)
            .collect();
        feeds.sort_unstable();
        feeds
    }

    pub fn set_state(&mut self, user_id: UserId, channel_id: ChannelId, flags: MediaFlags) -> bool {
        if let Some(feed) = self.injector_of.get(&(user_id, channel_id)).copied() {
            let Some(injector) = self.injectors.get_mut(&feed) else {
                return false;
            };
            injector.mute = flags.mute;
            self.recompute(channel_id);
            return true;
        }
        if !self.feeds_of(user_id).is_empty() {
            return false;
        }
        let Some(slot) = self.by_user.get(&user_id).copied() else {
            return false;
        };
        let Some(participant) = self.participants.get_mut(&slot) else {
            return false;
        };
        if participant.channel_id != channel_id {
            return false;
        }
        participant.flags = flags;
        self.recompute(channel_id);
        true
    }

    pub fn disconnect(&mut self, user_id: UserId, channel_id: Option<ChannelId>) -> bool {
        let feeds = self.feeds_of(user_id);
        if !feeds.is_empty() {
            let mut closed = false;
            for feed in feeds {
                let matches = self.injectors.get(&feed).is_some_and(|injector| {
                    channel_id.is_none_or(|channel| injector.channel_id == channel)
                });
                if matches {
                    closed |= self.close_feed(feed);
                }
            }
            return closed;
        }
        let Some(slot) = self.by_user.get(&user_id).copied() else {
            return false;
        };
        let matches = self.participants.get(&slot).is_some_and(|participant| {
            channel_id.is_none_or(|channel| participant.channel_id == channel)
        });
        matches && self.remove(slot)
    }

    fn close_session(
        &mut self,
        user_id: UserId,
        channel_id: Option<ChannelId>,
        session: &str,
    ) -> bool {
        let Some(slot) = self.by_user.get(&user_id).copied() else {
            return false;
        };
        let matches = self.participants.get(&slot).is_some_and(|participant| {
            channel_id.is_none_or(|channel| participant.channel_id == channel)
                && participant.session.matches(Some(session))
        });
        matches && self.remove(slot)
    }

    fn remove(&mut self, slot: Slot) -> bool {
        let Some(mut participant) = self.participants.remove(&slot) else {
            return false;
        };
        participant.rtc.disconnect();
        if self.by_user.get(&participant.user_id) == Some(&slot) {
            self.by_user.remove(&participant.user_id);
        }
        self.by_addr.retain(|_, known| *known != slot);
        let key = participant.route_key;
        for routes in std::iter::once(&mut self.router)
            .chain(self.video_routes.iter_mut())
            .chain(std::iter::once(&mut self.screen_audio_routes))
        {
            if routes.source_of(key) == Some(slot) {
                routes.remove_ssrc(key);
            }
        }
        let channel_id = participant.channel_id;
        if self.room_size(channel_id) == 0 {
            self.rooms.remove(&channel_id);
        } else {
            self.recompute(channel_id);
        }
        debug!(user = %participant.user_id, channel = %channel_id, "voice participant closed");
        true
    }

    fn recompute(&mut self, channel_id: ChannelId) {
        let members: Vec<(Slot, u32, MediaFlags)> = self
            .participants
            .iter()
            .filter(|(_, participant)| participant.channel_id == channel_id)
            .map(|(slot, participant)| (*slot, participant.route_key, participant.flags.clone()))
            .collect();
        for (slot, key, flags) in &members {
            if flags.mute {
                self.router.remove_ssrc(*key);
                continue;
            }
            let mut recipients: Vec<Slot> = members
                .iter()
                .filter(|(other, _, other_flags)| other != slot && !other_flags.deaf)
                .filter(|(other, _, _)| {
                    self.participants
                        .get(other)
                        .is_some_and(|listener| flags.reaches(listener.user_id))
                })
                .map(|(other, _, _)| *other)
                .collect();
            recipients.sort_unstable();
            self.router.set_route(*key, *slot, recipients);
        }
        for source in VideoSource::ALL {
            for (slot, key, flags) in &members {
                let Some(publisher) = self.participants.get(slot) else {
                    continue;
                };
                let user_id = publisher.user_id;
                let live = flags.allows(source)
                    && publisher
                        .publications
                        .iter()
                        .any(|publication| publication.carries_video(source));
                let mut recipients: Vec<Slot> = if live {
                    members
                        .iter()
                        .filter(|(other, _, _)| other != slot)
                        .filter(|(other, _, _)| {
                            self.participants.get(other).is_some_and(|viewer| {
                                viewer
                                    .outbound
                                    .iter()
                                    .any(|outbound| outbound.watches(user_id, source))
                            })
                        })
                        .map(|(other, _, _)| *other)
                        .collect()
                } else {
                    Vec::new()
                };
                let routes = &mut self.video_routes[source.index()];
                if recipients.is_empty() {
                    routes.remove_ssrc(*key);
                } else {
                    recipients.sort_unstable();
                    routes.set_route(*key, *slot, recipients);
                }
            }
        }
        for (slot, key, flags) in &members {
            let Some(publisher) = self.participants.get(slot) else {
                continue;
            };
            let user_id = publisher.user_id;
            let live = flags.stream
                && publisher
                    .publications
                    .iter()
                    .any(Publication::carries_screen_audio);
            let mut recipients: Vec<Slot> = if live {
                members
                    .iter()
                    .filter(|(other, _, other_flags)| other != slot && !other_flags.deaf)
                    .filter(|(other, _, _)| {
                        self.participants.get(other).is_some_and(|viewer| {
                            let hears = viewer
                                .outbound
                                .iter()
                                .any(|outbound| outbound.hears_screen(user_id));
                            let watches = viewer
                                .outbound
                                .iter()
                                .any(|outbound| outbound.watches(user_id, VideoSource::Screen));
                            hears && watches
                        })
                    })
                    .map(|(other, _, _)| *other)
                    .collect()
            } else {
                Vec::new()
            };
            if recipients.is_empty() {
                self.screen_audio_routes.remove_ssrc(*key);
            } else {
                recipients.sort_unstable();
                self.screen_audio_routes.set_route(*key, *slot, recipients);
            }
        }
        let mut listeners: Vec<Slot> = members
            .iter()
            .filter(|(_, _, flags)| !flags.deaf)
            .map(|(slot, _, _)| *slot)
            .collect();
        listeners.sort_unstable();
        for injector in self
            .injectors
            .values_mut()
            .filter(|injector| injector.channel_id == channel_id)
        {
            injector.recipients = if injector.mute {
                Vec::new()
            } else {
                listeners.clone()
            };
        }
        self.agree_codecs(channel_id, self.clock);
        self.share_budget();
        let plans: Vec<(UserId, VideoSource, LayerPlan)> = members
            .iter()
            .filter_map(|(slot, _, _)| self.participants.get(slot))
            .flat_map(|publisher| {
                publisher
                    .publications
                    .iter()
                    .filter(|publication| publication.track.is_video())
                    .map(|publication| (publisher.user_id, publication.source, publication.plan()))
            })
            .collect();
        for (slot, _, _) in &members {
            let Some(viewer) = self.participants.get_mut(slot) else {
                continue;
            };
            for outbound in viewer
                .outbound
                .iter_mut()
                .filter(|outbound| outbound.is_video())
            {
                let plan = plans
                    .iter()
                    .find(|(user_id, source, _)| {
                        *user_id == outbound.user_id && Some(*source) == outbound.source
                    })
                    .map_or(LayerPlan::DEFAULT, |(_, _, plan)| *plan);
                outbound.ceiling_kbps = quality_ceiling_kbps(outbound.quality, &plan);
            }
            viewer.plan_bandwidth();
        }
    }

    fn agree_codecs(&mut self, channel_id: ChannelId, now: Instant) {
        let mut decisions: Vec<(Slot, usize, VideoCodec)> = Vec::new();
        for (slot, publisher) in self.participants.iter().filter(|(_, participant)| {
            participant.channel_id == channel_id && participant.announced
        }) {
            for (index, publication) in publisher.publications.iter().enumerate() {
                if !publication.track.is_video() {
                    continue;
                }
                let viewers = self.participants.values().filter(|viewer| {
                    viewer.channel_id == channel_id
                        && viewer.connected
                        && viewer
                            .outbound
                            .iter()
                            .any(|outbound| outbound.watches(publisher.user_id, publication.source))
                });
                let codec = agreed_codec(&publisher.codecs, viewers.map(|viewer| &viewer.codecs));
                let upgrade = publication
                    .agreed
                    .is_some_and(|current| preference_rank(codec) < preference_rank(current));
                let spaced = publication
                    .upgraded_at
                    .is_none_or(|at| now.saturating_duration_since(at) >= publication.spacing());
                if publication.agreed != Some(codec) && (!upgrade || spaced) {
                    decisions.push((*slot, index, codec));
                }
            }
        }
        for (slot, index, codec) in decisions {
            let Some(publisher) = self.participants.get_mut(&slot) else {
                continue;
            };
            let user_id = publisher.user_id;
            let Some(publication) = publisher.publications.get_mut(index) else {
                continue;
            };
            if publication
                .agreed
                .is_some_and(|current| preference_rank(codec) < preference_rank(current))
            {
                publication.upgraded_at = Some(now);
            } else if publication.upgraded_at.is_some() {
                publication.upgrades_undone = publication.upgrades_undone.saturating_add(1);
            }
            publication.agreed = Some(codec);
            let source = publication.source;
            self.codec_notices
                .retain(|notice| !(notice.user_id == user_id && notice.source == source));
            self.codec_notices.push(SfuCodecNotice {
                user_id,
                channel_id,
                source,
                codec,
            });
        }
    }

    fn forget_budget(&mut self) {
        self.budget_at = None;
        for participant in self.participants.values_mut() {
            participant.budget_kbps = None;
            for outbound in &mut participant.outbound {
                outbound.counted = false;
            }
        }
    }

    fn share_budget(&mut self) {
        let Some(total) = self.limits.egress_kbps else {
            return;
        };
        let now = self.clock;
        self.budget_at = Some(now);
        for outbound in self
            .participants
            .values_mut()
            .flat_map(|participant| participant.outbound.iter_mut())
        {
            outbound.counted = outbound.relayed(now);
        }
        let participants = &self.participants;
        let by_user = &self.by_user;
        let mut demands: Vec<u32> = participants
            .values()
            .flat_map(|viewer| {
                viewer.outbound.iter().filter_map(move |outbound| {
                    let source = outbound
                        .source
                        .filter(|_| outbound.is_video() && outbound.counted)?;
                    let publisher = participants.get(by_user.get(&outbound.user_id)?)?;
                    if publisher.channel_id != viewer.channel_id || !publisher.flags.allows(source)
                    {
                        return None;
                    }
                    let publication = publisher
                        .publications
                        .iter()
                        .find(|publication| publication.carries_video(source))?;
                    let layer = choose_layer(
                        requested_layer(outbound.quality).unwrap_or(Layer::High),
                        publication.available(now),
                    )?;
                    Some(publication.feeds[layer.index()].sent_kbps(now))
                })
            })
            .collect();
        let budget = water_level(total, &mut demands);
        for participant in self.participants.values_mut() {
            participant.budget_kbps = Some(budget);
        }
    }

    fn refresh_budget(&mut self, now: Instant) {
        if self.limits.egress_kbps.is_some()
            && self
                .budget_at
                .is_none_or(|at| now.saturating_duration_since(at) >= RATE_WINDOW)
        {
            self.share_budget();
        }
    }

    pub fn receive(
        &mut self,
        now: Instant,
        source: SocketAddr,
        datagram: &[u8],
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> bool {
        self.advance_clock(now);
        let Ok(contents) = datagram.try_into() else {
            return false;
        };
        let input = Input::Receive(
            now,
            Receive {
                proto: Protocol::Udp,
                source,
                destination: self.candidate,
                contents,
            },
        );
        let cached = self.by_addr.get(&source).copied().filter(|slot| {
            self.participants
                .get(slot)
                .is_some_and(|participant| participant.rtc.accepts(&input))
        });
        let slot = match cached {
            Some(slot) => slot,
            None => {
                self.by_addr.remove(&source);
                let found = self
                    .participants
                    .iter()
                    .find(|(_, participant)| participant.rtc.accepts(&input))
                    .map(|(slot, _)| *slot);
                let Some(slot) = found else {
                    return false;
                };
                if !is_stun(datagram) {
                    self.by_addr.insert(source, slot);
                }
                slot
            }
        };
        let Some(participant) = self.participants.get_mut(&slot) else {
            return false;
        };
        if participant.rtc.handle_input(input).is_err() {
            self.remove(slot);
            return true;
        }
        self.settle(slot, now, out);
        self.flush(now, out);
        true
    }

    pub fn tick(&mut self, now: Instant, out: &mut dyn FnMut(SocketAddr, &[u8])) -> usize {
        self.advance_clock(now);
        self.due.clear();
        self.due.extend(
            self.participants
                .iter()
                .filter(|(_, participant)| participant.next_timeout <= now)
                .map(|(slot, _)| *slot),
        );
        for index in 0..self.due.len() {
            let slot = self.due[index];
            let failed = match self.participants.get_mut(&slot) {
                Some(participant) => participant.rtc.handle_input(Input::Timeout(now)).is_err(),
                None => continue,
            };
            if failed {
                self.remove(slot);
                continue;
            }
            self.settle(slot, now, out);
        }
        self.flush(now, out);
        self.refresh_budget(now);
        self.prune(now)
    }

    pub fn prune(&mut self, now: Instant) -> usize {
        self.due.clear();
        self.due.extend(
            self.participants
                .iter()
                .filter(|(_, participant)| {
                    !participant.rtc.is_alive()
                        || (!participant.connected
                            && now.saturating_duration_since(participant.created_at)
                                > CONNECT_DEADLINE)
                        || participant
                            .disconnected_at
                            .is_some_and(|at| now.saturating_duration_since(at) > DISCONNECT_GRACE)
                })
                .map(|(slot, _)| *slot),
        );
        let mut removed = 0;
        for index in 0..self.due.len() {
            let slot = self.due[index];
            removed += usize::from(self.remove(slot));
        }
        let idle: Vec<u64> = self
            .injectors
            .iter()
            .filter(|(_, injector)| now.saturating_duration_since(injector.touched) > INJECTOR_IDLE)
            .map(|(feed, _)| *feed)
            .collect();
        for feed in idle {
            removed += usize::from(self.close_feed(feed));
        }
        removed
    }

    pub fn next_deadline(&self, now: Instant) -> Instant {
        self.participants
            .values()
            .map(|participant| participant.next_timeout)
            .fold(now + IDLE_WAKE, Instant::min)
    }

    fn settle(&mut self, slot: Slot, now: Instant, out: &mut dyn FnMut(SocketAddr, &[u8])) {
        for _ in 0..SETTLE_ROUNDS {
            let Some(deadline) = self.drain(slot, now, out) else {
                return;
            };
            if deadline > now {
                return;
            }
            let failed = match self.participants.get_mut(&slot) {
                Some(participant) => participant.rtc.handle_input(Input::Timeout(now)).is_err(),
                None => return,
            };
            if failed {
                self.remove(slot);
                return;
            }
        }
        let _ = self.drain(slot, now, out);
    }

    fn drain(
        &mut self,
        slot: Slot,
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> Option<Instant> {
        loop {
            let participant = self.participants.get_mut(&slot)?;
            match participant.rtc.poll_output() {
                Ok(Output::Timeout(at)) => {
                    participant.next_timeout = at;
                    return Some(at);
                }
                Ok(Output::Transmit(transmit)) => out(transmit.destination, &transmit.contents),
                Ok(Output::Event(event)) => self.on_event(slot, event, now),
                Err(_) => {
                    self.remove(slot);
                    return None;
                }
            }
        }
    }

    fn on_event(&mut self, slot: Slot, event: Event, now: Instant) {
        let now_ms = self.millis(now);
        let Some(participant) = self.participants.get_mut(&slot) else {
            return;
        };
        match event {
            Event::Connected => {
                participant.connected = true;
                participant.disconnected_at = None;
                info!(user = %participant.user_id, "voice participant connected over DTLS-SRTP");
                let channel_id = participant.channel_id;
                self.agree_codecs(channel_id, now);
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                participant.disconnected_at.get_or_insert(now);
            }
            Event::IceConnectionStateChange(_) => participant.disconnected_at = None,
            Event::MediaData(data) => {
                let channel_id = participant.channel_id;
                if participant.encrypted && !is_sealed_frame(&data.data) {
                    if !data.data.is_empty() {
                        participant.frames_dropped += 1;
                        if let Some(room) = self.rooms.get_mut(&channel_id) {
                            room.packets_dropped += 1;
                        }
                    }
                    return;
                }
                let published = participant
                    .publications
                    .iter_mut()
                    .find(|publication| publication.mid == data.mid);
                if let Some(publication) = published {
                    let switched = publication.observe(&data, now, self.limits.layer_kbps);
                    let (source, track) = (publication.source, publication.track);
                    let allowed = participant.flags.allows(source)
                        && (track.is_video() || !participant.flags.silenced);
                    let user_id = participant.user_id;
                    if switched.is_some() {
                        self.restart_viewers(user_id, source);
                    }
                    let Some(participant) = self.participants.get_mut(&slot) else {
                        return;
                    };
                    if track.is_video() {
                        participant.video_frames_in += 1;
                    } else {
                        participant.screen_audio_frames_in += 1;
                    }
                    if allowed {
                        self.pending.push((slot, data));
                    } else if let Some(room) = self.rooms.get_mut(&channel_id) {
                        room.packets_dropped += 1;
                    }
                    return;
                }
                let audio = participant
                    .rtc
                    .media(data.mid)
                    .is_some_and(|media| media.kind() == MediaKind::Audio);
                if !audio {
                    if let Some(room) = self.rooms.get_mut(&channel_id) {
                        room.packets_dropped += 1;
                    }
                    return;
                }
                participant.frames_in += 1;
                let step = participant.observe_uplink(&data, now_ms);
                let muted = participant.flags.mute;
                if muted {
                    participant.frames_dropped += 1;
                }
                if let Some(room) = self.rooms.get_mut(&channel_id) {
                    room.record_step(step);
                    if muted {
                        room.packets_dropped += 1;
                    }
                }
                if !muted {
                    self.pending.push((slot, data));
                }
            }
            Event::StreamPaused(paused) => {
                let layer = Layer::from_rid(paused.rid.as_deref());
                if let Some(publication) = participant
                    .publications
                    .iter_mut()
                    .find(|publication| publication.mid == paused.mid)
                {
                    publication.feeds[layer.index()].paused = paused.paused;
                }
            }
            Event::KeyframeRequest(request) => self.keyframe_relays.push((slot, request.mid)),
            Event::EgressBitrateEstimate(BweKind::Twcc {
                estimate,
                can_probe,
            }) => {
                let kbps = u32::try_from(estimate.as_u64() / 1000).unwrap_or(u32::MAX);
                participant
                    .downlink
                    .on_congestion_estimate(can_probe.then_some(kbps));
                participant.signals.estimate_kbps = participant.downlink.estimate_kbps();
            }
            Event::PeerStats(stats) => participant.on_peer_stats(&stats, now_ms),
            Event::MediaEgressStats(stats) => {
                match participant
                    .nacks
                    .iter_mut()
                    .find(|(mid, rid, _)| *mid == stats.mid && *rid == stats.rid)
                {
                    Some(entry) => entry.2 = stats.nacks,
                    None => participant.nacks.push((stats.mid, stats.rid, stats.nacks)),
                }
            }
            Event::Closed => {
                participant.rtc.disconnect();
            }
            _ => {}
        }
    }

    fn flush(&mut self, now: Instant, out: &mut dyn FnMut(SocketAddr, &[u8])) {
        loop {
            if !self.pending.is_empty() {
                std::mem::swap(&mut self.pending, &mut self.forwarding);
                let mut batch = std::mem::take(&mut self.forwarding);
                for (source, data) in batch.drain(..) {
                    self.forward(source, &data, now, out);
                }
                self.forwarding = batch;
                continue;
            }
            match self.keyframe_relays.pop() {
                Some((viewer, mid)) => self.relay_keyframe(viewer, mid, now, out),
                None => return,
            }
        }
    }

    fn restart_viewers(&mut self, user_id: UserId, source: VideoSource) {
        for viewer in self.participants.values_mut() {
            for outbound in viewer
                .outbound
                .iter_mut()
                .filter(|outbound| outbound.watches(user_id, source))
            {
                outbound.layer = None;
                outbound.codec = None;
            }
        }
    }

    fn greet_viewer(&mut self, viewer: Slot, now: Instant, out: &mut dyn FnMut(SocketAddr, &[u8])) {
        let Some(participant) = self.participants.get(&viewer) else {
            return;
        };
        let viewer_id = participant.user_id;
        let waiting: Vec<(usize, UserId, VideoSource)> = participant
            .outbound
            .iter()
            .enumerate()
            .filter(|(_, outbound)| outbound.layer.is_none() && outbound.is_video())
            .filter_map(|(position, outbound)| Some((position, outbound.user_id, outbound.source?)))
            .collect();
        for (position, user_id, source) in waiting {
            let Some(publisher) = self.by_user.get(&user_id).copied() else {
                continue;
            };
            let found = self.participants.get(&publisher).and_then(|participant| {
                participant
                    .publications
                    .iter()
                    .enumerate()
                    .find(|(_, publication)| publication.carries_video(source))
                    .map(|(index, publication)| {
                        (
                            index,
                            publication.available(now),
                            publication.plan(),
                            publication.rates(),
                        )
                    })
            });
            let Some((index, available, plan, rates)) = found else {
                continue;
            };
            let Some(participant) = self.participants.get_mut(&viewer) else {
                return;
            };
            let signals = participant.signals;
            let budget = participant.budget_kbps;
            let Some(outbound) = participant.outbound.get_mut(position) else {
                continue;
            };
            let ceiling = outbound.budget_ceiling(budget, rates);
            let wanted = outbound
                .selector
                .wanted(outbound.quality, signals, &plan, ceiling, now);
            let target = choose_layer(wanted, available)
                .filter(|_| self.appetites.admit(viewer_id, user_id, source, now));
            if let Some(target) = target {
                self.ask_keyframes(publisher, index, LayerSet::EMPTY.with(target), now, out);
            }
        }
    }

    fn relay_keyframe(
        &mut self,
        viewer: Slot,
        mid: Mid,
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) {
        let Some(participant) = self.participants.get(&viewer) else {
            return;
        };
        let viewer_id = participant.user_id;
        let Some((user_id, source, layer)) = participant.outbound.iter().find_map(|outbound| {
            let source = outbound
                .source
                .filter(|_| outbound.mid == mid && outbound.track.is_video())?;
            Some((
                outbound.user_id,
                source,
                outbound.layer.or(outbound.target)?,
            ))
        }) else {
            return;
        };
        let Some(publisher) = self.by_user.get(&user_id).copied() else {
            return;
        };
        let index = self.participants.get(&publisher).and_then(|participant| {
            participant
                .publications
                .iter()
                .position(|publication| publication.carries_video(source))
        });
        if let Some(index) = index.filter(|_| self.appetites.admit(viewer_id, user_id, source, now))
        {
            self.ask_keyframes(publisher, index, LayerSet::EMPTY.with(layer), now, out);
        }
    }

    fn ask_keyframes(
        &mut self,
        slot: Slot,
        index: usize,
        layers: LayerSet,
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) {
        let Some(participant) = self.participants.get_mut(&slot) else {
            return;
        };
        let Some(publication) = participant.publications.get_mut(index) else {
            return;
        };
        let mid = publication.mid;
        let mut asked = 0u64;
        for layer in layers.layers() {
            let feed = &mut publication.feeds[layer.index()];
            let recent = feed
                .asked_at
                .is_some_and(|at| now.saturating_duration_since(at) < KEYFRAME_INTERVAL);
            if recent || feed.seen_at.is_none() {
                continue;
            }
            let Some(mut writer) = participant.rtc.writer(mid) else {
                continue;
            };
            let kind = if feed.unanswered >= FIR_AFTER {
                KeyframeRequestKind::Fir
            } else {
                KeyframeRequestKind::Pli
            };
            if writer.request_keyframe(feed.rid, kind).is_ok() {
                feed.asked_at = Some(now);
                feed.unanswered = feed.unanswered.saturating_add(1);
                asked += 1;
            }
        }
        if asked > 0 {
            participant.keyframe_requests += asked;
            self.settle(slot, now, out);
        }
    }

    fn forward(
        &mut self,
        source: Slot,
        data: &MediaData,
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) {
        let Some(sender) = self.participants.get(&source) else {
            return;
        };
        let published = sender
            .publications
            .iter()
            .enumerate()
            .find(|(_, publication)| publication.mid == data.mid)
            .map(|(index, publication)| (index, publication.track));
        match published {
            Some((index, TrackKind::Video)) => self.forward_video(source, index, data, now, out),
            Some((_, TrackKind::Audio)) => self.forward_screen_audio(source, data, now, out),
            None => self.forward_audio(source, data, now, out),
        }
    }

    fn forward_screen_audio(
        &mut self,
        source: Slot,
        data: &MediaData,
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) {
        let Some(sender) = self.participants.get(&source) else {
            return;
        };
        let (key, user_id, channel_id) = (sender.route_key, sender.user_id, sender.channel_id);
        self.scratch.clear();
        match self.screen_audio_routes.recipients(key, source) {
            Some(recipients) => self.scratch.extend_from_slice(recipients),
            None => {
                if let Some(room) = self.rooms.get_mut(&channel_id) {
                    room.packets_dropped += 1;
                }
                return;
            }
        }
        let ticks = data.time.rebase(Frequency::FORTY_EIGHT_KHZ).numer();
        let mut forwarded = 0u64;
        for index in 0..self.scratch.len() {
            let recipient = self.scratch[index];
            let Some(participant) = self.participants.get_mut(&recipient) else {
                continue;
            };
            if !participant.connected {
                continue;
            }
            let Some(outbound) = participant
                .outbound
                .iter_mut()
                .find(|outbound| outbound.hears_screen(user_id))
            else {
                continue;
            };
            let mid = outbound.mid;
            let time = MediaTime::new(
                outbound.rebase((source, 0), ticks, OPUS_FRAME_TICKS),
                Frequency::FORTY_EIGHT_KHZ,
            );
            let Some(writer) = participant.rtc.writer(mid) else {
                continue;
            };
            let Some(pt) = writer.match_params(data.params) else {
                continue;
            };
            if writer
                .write(pt, data.network_time, time, data.data.clone())
                .is_err()
            {
                continue;
            }
            outbound.frames += 1;
            participant.screen_audio_frames_out += 1;
            forwarded += 1;
            self.settle(recipient, now, out);
        }
        if let Some(room) = self.rooms.get_mut(&channel_id) {
            room.packets_forwarded += forwarded;
        }
    }

    fn forward_audio(
        &mut self,
        source: Slot,
        data: &MediaData,
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) {
        let Some(sender) = self.participants.get(&source) else {
            return;
        };
        let (key, user_id, channel_id) = (sender.route_key, sender.user_id, sender.channel_id);
        self.scratch.clear();
        match self.router.recipients(key, source) {
            Some(recipients) => self.scratch.extend_from_slice(recipients),
            None => {
                if let Some(room) = self.rooms.get_mut(&channel_id) {
                    room.packets_dropped += 1;
                }
                return;
            }
        }
        let ticks = data.time.rebase(Frequency::FORTY_EIGHT_KHZ).numer();
        let mut forwarded = 0u64;
        for index in 0..self.scratch.len() {
            let recipient = self.scratch[index];
            let Some(participant) = self.participants.get_mut(&recipient) else {
                continue;
            };
            if !participant.connected {
                continue;
            }
            let Some(outbound) = participant
                .outbound
                .iter_mut()
                .find(|outbound| outbound.user_id == user_id && outbound.source.is_none())
            else {
                continue;
            };
            let mid = outbound.mid;
            let time = MediaTime::new(
                outbound.rebase((source, 0), ticks, OPUS_FRAME_TICKS),
                Frequency::FORTY_EIGHT_KHZ,
            );
            let Some(writer) = participant.rtc.writer(mid) else {
                continue;
            };
            let Some(pt) = writer.match_params(data.params) else {
                continue;
            };
            if writer
                .write(pt, data.network_time, time, data.data.clone())
                .is_err()
            {
                continue;
            }
            participant.frames_out += 1;
            forwarded += 1;
            self.settle(recipient, now, out);
        }
        if let Some(room) = self.rooms.get_mut(&channel_id) {
            room.packets_forwarded += forwarded;
        }
    }

    fn forward_video(
        &mut self,
        source: Slot,
        index: usize,
        data: &MediaData,
        now: Instant,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) {
        let Some(sender) = self.participants.get(&source) else {
            return;
        };
        let (key, user_id, channel_id) = (sender.route_key, sender.user_id, sender.channel_id);
        let Some(publication) = sender.publications.get(index) else {
            return;
        };
        let video_source = publication.source;
        let available = publication.available(now);
        let plan = publication.plan();
        let rates = publication.rates();
        let codec = publication.codec;
        self.scratch.clear();
        match self.video_routes[video_source.index()].recipients(key, source) {
            Some(recipients) => self.scratch.extend_from_slice(recipients),
            None => return,
        }
        let layer = Layer::from_rid(data.rid.as_deref());
        let keyframe = data.is_keyframe();
        let ticks = data.time.rebase(Frequency::NINETY_KHZ).numer();
        let mut wanted = LayerSet::EMPTY;
        let mut forwarded = 0u64;
        for position in 0..self.scratch.len() {
            let recipient = self.scratch[position];
            let Some(participant) = self.participants.get_mut(&recipient) else {
                continue;
            };
            if !participant.connected {
                continue;
            }
            let signals = participant.signals;
            let budget = participant.budget_kbps;
            let Some(outbound) = participant
                .outbound
                .iter_mut()
                .find(|outbound| outbound.watches(user_id, video_source))
            else {
                continue;
            };
            let ceiling = outbound.budget_ceiling(budget, rates);
            if outbound.publisher != Some(source) {
                outbound.publisher = Some(source);
                outbound.layer = None;
                outbound.target = None;
            }
            let requested =
                outbound
                    .selector
                    .wanted(outbound.quality, signals, &plan, ceiling, now);
            outbound.target = choose_layer(requested, available);
            let Some(target) = outbound.target else {
                continue;
            };
            if outbound.layer != Some(target) {
                if layer == target && keyframe {
                    outbound.layer = Some(target);
                } else if self
                    .appetites
                    .admit(participant.user_id, user_id, video_source, now)
                {
                    wanted = wanted.with(target);
                }
            }
            if outbound.layer != Some(layer) {
                continue;
            }
            let mid = outbound.mid;
            let time = MediaTime::new(
                outbound.rebase((source, layer.index()), ticks, VIDEO_FRAME_TICKS),
                Frequency::NINETY_KHZ,
            );
            let Some(writer) = participant.rtc.writer(mid) else {
                continue;
            };
            let Some(pt) = writer.match_params(data.params) else {
                continue;
            };
            if writer
                .write(pt, data.network_time, time, data.data.clone())
                .is_err()
            {
                continue;
            }
            outbound.frames += 1;
            outbound.codec = codec;
            outbound.relayed_at = Some(now);
            if !outbound.counted {
                self.budget_at = None;
            }
            participant.video_frames_out += 1;
            forwarded += 1;
            self.settle(recipient, now, out);
        }
        if let Some(room) = self.rooms.get_mut(&channel_id) {
            room.packets_forwarded += forwarded;
        }
        if !wanted.is_empty() {
            self.ask_keyframes(source, index, wanted, now, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::{Harness, SfuClient};
    use crate::simulcast::LOW_KBPS;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";
    const WALL_MS: u64 = 1_700_000_000_000;
    const LOBBY: ChannelId = ChannelId::from_u64(5);
    const STAGE: ChannelId = ChannelId::from_u64(6);
    const FRAME: [u8; 80] = [0x42; 80];
    const STEP_SLACK: Duration = Duration::from_millis(5);
    const SIMULCAST: [&str; 3] = ["low", "mid", "high"];
    const SHARING: MediaFlags = MediaFlags {
        mute: false,
        deaf: false,
        stream: true,
        video: false,
        whisper_targets: Vec::new(),
        silenced: false,
    };
    const FILMING: MediaFlags = MediaFlags {
        mute: false,
        deaf: false,
        stream: false,
        video: true,
        whisper_targets: Vec::new(),
        silenced: false,
    };

    fn user(id: u64) -> UserId {
        UserId::from_u64(id)
    }

    fn room(size: u64) -> Harness {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        for id in 1..=size {
            harness.join(user(id), LOBBY).expect("joins");
        }
        for index in 0..harness.len() {
            harness.renegotiate(index).expect("subscribes to everyone");
        }
        assert!(harness.connect(Duration::from_secs(10)));
        harness
    }

    fn received(harness: &Harness, from: u64) -> Vec<u64> {
        (0..harness.len())
            .map(|index| harness.client(index).frames_from(user(from)))
            .collect()
    }

    fn watched(harness: &Harness, from: u64, source: VideoSource) -> Vec<u64> {
        (0..harness.len())
            .map(|index| harness.client(index).video_frames_from(user(from), source))
            .collect()
    }

    fn state(harness: &mut Harness, id: u64, mute: bool, deaf: bool) -> SfuReply {
        harness.execute(SfuCommand::State {
            user_id: user(id),
            channel_id: LOBBY,
            mute,
            deaf,
            stream: false,
            video: false,
            whisper_targets: Vec::new(),
            silenced: false,
        })
    }

    fn whispering(targets: &[u64]) -> MediaFlags {
        MediaFlags {
            whisper_targets: targets.iter().copied().map(user).collect(),
            ..MediaFlags::default()
        }
    }

    fn keyframe(tag: u8) -> Vec<u8> {
        let mut frame = vec![0x10, tag];
        frame.extend_from_slice(&[0x9d, 0x01, 0x2a]);
        frame.resize(400, tag);
        frame
    }

    fn delta(tag: u8) -> Vec<u8> {
        let mut frame = vec![0x11, tag];
        frame.resize(120, tag);
        frame
    }

    fn layers(frames: &[Vec<u8>; 3]) -> [(Option<&str>, &[u8]); 3] {
        [
            (Some(SIMULCAST[0]), frames[0].as_slice()),
            (Some(SIMULCAST[1]), frames[1].as_slice()),
            (Some(SIMULCAST[2]), frames[2].as_slice()),
        ]
    }

    fn keyframes() -> [Vec<u8>; 3] {
        [keyframe(b'L'), keyframe(b'M'), keyframe(b'H')]
    }

    fn deltas() -> [Vec<u8>; 3] {
        [delta(b'L'), delta(b'M'), delta(b'H')]
    }

    fn last_tag(harness: &Harness, viewer: usize, from: u64, source: VideoSource) -> Option<u8> {
        harness
            .client(viewer)
            .last_video_from(user(from), source)
            .and_then(|frame| frame.get(1).copied())
    }

    fn watch_status(harness: &Harness, viewer: u64) -> Vec<SfuWatchStatus> {
        harness
            .engine
            .status()
            .into_iter()
            .find(|status| status.user_id == user(viewer))
            .map(|status| status.watching)
            .unwrap_or_default()
    }

    #[test]
    fn an_injected_bot_feed_reaches_listeners_through_their_own_sessions() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        let bot = user(90);
        let feed = harness.open_feed(bot, LOBBY, false).expect("feed");
        for id in 1..=3 {
            harness.join(user(id), LOBBY).expect("joins");
        }
        for index in 0..harness.len() {
            harness.renegotiate(index).expect("subscribes to everyone");
        }
        assert!(harness.connect(Duration::from_secs(10)));
        assert_eq!(harness.engine.room_size(LOBBY), 4);
        let opus = [0xF8, 0xFF, 0xFE, 0x11, 0x22];
        assert!(harness.inject(feed, &opus));
        assert_eq!(received(&harness, 90), [1, 1, 1]);
        for index in 0..3 {
            assert_eq!(
                harness.client(index).last_payload_from(bot),
                Some(opus.as_slice())
            );
        }
        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1), [0, 1, 1]);
        assert!(matches!(
            state(&mut harness, 2, false, true),
            SfuReply::Done { applied: true }
        ));
        assert!(harness.inject(feed, &opus));
        assert_eq!(received(&harness, 90), [2, 1, 2]);
        assert!(matches!(
            state(&mut harness, 90, true, false),
            SfuReply::Done { applied: true }
        ));
        assert!(!harness.inject(feed, &opus));
        assert_eq!(received(&harness, 90), [2, 1, 2]);
        assert!(matches!(
            state(&mut harness, 90, false, false),
            SfuReply::Done { applied: true }
        ));
        harness.advance(Duration::from_secs(1));
        assert!(harness.inject(feed, &opus));
        let timeline = harness.client(0).timeline_of(bot);
        let ticks: Vec<u64> = timeline.iter().map(|(_, time)| *time).collect();
        assert_eq!(ticks.len(), 3);
        assert_eq!(ticks[1].wrapping_sub(ticks[0]), OPUS_FRAME_TICKS);
        assert!(ticks[2].wrapping_sub(ticks[1]) >= OPUS_FRAME_TICKS * 50);
        assert!(!harness.inject(feed, &[0x42; BOT_VOICE_PACKET_MAX_BYTES + 1]));
        let status = harness.engine.status();
        let listed = status
            .iter()
            .find(|entry| entry.user_id == bot)
            .expect("bot status");
        assert!(listed.injected);
        assert_eq!(listed.frames_in, 4);
        assert_eq!(listed.frames_dropped, 1);
        assert!(listed.frames_out >= 5);
        assert!(matches!(
            harness.execute(SfuCommand::Disconnect {
                user_id: bot,
                channel_id: Some(LOBBY),
                session: None,
            }),
            SfuReply::Done { applied: true }
        ));
        assert_eq!(harness.engine.injector_count(), 0);
        assert!(!harness.inject(feed, &opus));
        assert!(harness.engine.status().iter().all(|entry| !entry.injected));
        assert_eq!(harness.engine.room_size(LOBBY), 3);
    }

    #[test]
    fn bot_feeds_are_rate_limited_replaced_and_pruned_when_idle() {
        let start = Instant::now();
        let mut engine = Engine::new(SECRET, SocketAddr::from(([10, 0, 0, 254], 50_000)));
        let bot = user(91);
        let first = engine.open_feed(bot, LOBBY, false, start).expect("feed");
        let mut sink = |_: SocketAddr, _: &[u8]| {};
        for _ in 0..=INJECTOR_FRAMES_PER_SECOND {
            engine.inject(first, &[0xF8, 1], start, &mut sink);
        }
        let status = engine.status();
        assert_eq!(status[0].frames_in, u64::from(INJECTOR_FRAMES_PER_SECOND));
        assert_eq!(status[0].frames_dropped, 1);
        let second = engine.open_feed(bot, LOBBY, true, start).expect("feed");
        assert_ne!(first, second);
        assert_eq!(engine.injector_count(), 1);
        assert!(!engine.close_feed(first));
        assert!(!engine.set_state(bot, ChannelId::from_u64(6), MediaFlags::default()));
        assert!(engine.set_state(bot, LOBBY, MediaFlags::default()));
        let elsewhere = ChannelId::from_u64(6);
        let parallel = engine
            .open_feed(bot, elsewhere, false, start)
            .expect("a second guild feed");
        assert_ne!(parallel, second);
        assert_eq!(engine.injector_count(), 2);
        assert!(engine.set_state(bot, elsewhere, MediaFlags::default()));
        assert!(engine.disconnect(bot, Some(elsewhere)));
        assert_eq!(engine.injector_count(), 1);
        assert!(!engine.close_feed(parallel));
        assert!(engine.set_state(bot, LOBBY, MediaFlags::default()));
        assert_eq!(engine.prune(start + INJECTOR_IDLE / 2), 0);
        assert_eq!(engine.prune(start + INJECTOR_IDLE + STEP_SLACK), 1);
        assert_eq!(engine.injector_count(), 0);
        assert!(engine.room_stats(LOBBY).is_none());
        for index in 0..MAX_PARTICIPANTS_PER_ROOM as u64 {
            engine
                .open_feed(user(200 + index), LOBBY, false, start)
                .expect("room has space");
        }
        assert_eq!(
            engine.open_feed(user(999), LOBBY, false, start),
            Err("room_full")
        );
    }

    #[test]
    fn decrypted_frames_reach_every_other_participant_of_the_room() {
        let mut harness = room(3);
        assert_eq!(harness.engine.participant_count(), 3);
        assert_eq!(harness.engine.routes(), 3);
        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1), [0, 1, 1]);
        for index in 1..3 {
            assert_eq!(
                harness.client(index).last_payload_from(user(1)),
                Some(FRAME.as_slice())
            );
        }
        assert!(harness.speak(2, b"from the third participant"));
        assert_eq!(received(&harness, 3), [1, 1, 0]);
        assert_eq!(
            harness.client(0).last_payload_from(user(3)),
            Some(b"from the third participant".as_slice())
        );
        let stats = harness.engine.room_stats(LOBBY).expect("room stats");
        assert_eq!(stats.packets_forwarded, 4);
        assert_eq!(stats.packets_dropped, 0);
        let status = harness.engine.status();
        assert_eq!(status.len(), 3);
        assert!(status.iter().all(|participant| participant.connected));
        assert_eq!(status[0].frames_in, 1);
        assert_eq!(status[0].frames_out, 1);
    }

    #[test]
    fn muted_senders_and_deafened_listeners_are_left_out_of_the_routes() {
        let mut harness = room(3);
        assert_eq!(
            state(&mut harness, 1, true, false),
            SfuReply::Done { applied: true }
        );
        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1), [0, 0, 0]);
        let stats = harness.engine.room_stats(LOBBY).expect("room stats");
        assert_eq!(stats.packets_dropped, 1);

        assert_eq!(
            state(&mut harness, 2, false, true),
            SfuReply::Done { applied: true }
        );
        assert!(harness.speak(2, &FRAME));
        assert_eq!(received(&harness, 3), [1, 0, 0]);
        assert!(harness.speak(1, &FRAME));
        assert_eq!(received(&harness, 2), [1, 0, 1]);

        state(&mut harness, 1, false, false);
        state(&mut harness, 2, false, false);
        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1), [0, 1, 1]);
        let other_channel = harness.execute(SfuCommand::State {
            user_id: user(1),
            channel_id: STAGE,
            mute: true,
            deaf: true,
            stream: false,
            video: false,
            whisper_targets: Vec::new(),
            silenced: false,
        });
        assert_eq!(other_channel, SfuReply::Done { applied: false });
        assert_eq!(
            state(&mut harness, 9, true, true),
            SfuReply::Done { applied: false }
        );
    }

    #[test]
    fn a_whisper_reaches_only_its_targets_across_renegotiations_and_departures() {
        let mut harness = room(3);
        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1), [0, 1, 1]);

        assert_eq!(
            harness.set_flags(0, whispering(&[2])),
            SfuReply::Done { applied: true }
        );
        for _ in 0..5 {
            assert!(harness.speak(0, &FRAME));
        }
        assert_eq!(received(&harness, 1), [0, 6, 1]);
        assert!(harness.speak(2, &FRAME));
        assert_eq!(received(&harness, 3), [1, 1, 0]);

        harness
            .renegotiate(0)
            .expect("renegotiates while whispering");
        for _ in 0..3 {
            assert!(harness.speak(0, &FRAME));
        }
        assert_eq!(received(&harness, 1), [0, 9, 1]);

        assert_eq!(
            harness.set_flags(0, whispering(&[2, 3])),
            SfuReply::Done { applied: true }
        );
        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1), [0, 10, 2]);

        harness.set_flags(0, whispering(&[2]));
        let dropped = harness.execute(SfuCommand::Disconnect {
            user_id: user(2),
            channel_id: Some(LOBBY),
            session: None,
        });
        assert_eq!(dropped, SfuReply::Done { applied: true });
        for _ in 0..4 {
            harness.speak(0, &FRAME);
        }
        assert_eq!(received(&harness, 1)[2], 2);

        assert_eq!(
            harness.set_flags(0, MediaFlags::default()),
            SfuReply::Done { applied: true }
        );
        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1)[2], 3);
    }

    #[test]
    fn closing_one_session_spares_the_session_that_replaced_it() {
        let mut harness = room(2);
        let first = harness.session(1).expect("first session").to_owned();
        let closing = |channel_id, session: &str| SfuCommand::Disconnect {
            user_id: user(2),
            channel_id: Some(channel_id),
            session: Some(session.to_owned()),
        };
        let again = harness.join(user(2), LOBBY).expect("second session");
        let second = harness.session(again).expect("second session").to_owned();
        assert_ne!(first, second);
        for spared in [
            closing(LOBBY, &first),
            closing(STAGE, &second),
            closing(LOBBY, ""),
        ] {
            assert_eq!(harness.execute(spared), SfuReply::Done { applied: false });
            assert_eq!(harness.engine.room_size(LOBBY), 2);
        }
        assert_eq!(
            harness.execute(closing(LOBBY, &second)),
            SfuReply::Done { applied: true }
        );
        assert_eq!(harness.engine.room_size(LOBBY), 1);
    }

    #[test]
    fn the_open_sessions_are_listed_with_their_owner_their_room_and_their_key() {
        let mut harness = room(2);
        let staged = harness.join(user(3), STAGE).expect("joins the other room");
        let listed = |harness: &mut Harness| match harness.execute(SfuCommand::Sessions) {
            SfuReply::Sessions { sessions } => sessions,
            other => panic!("expected the open sessions, got {other:?}"),
        };
        let open = |harness: &Harness, index: usize, id: u64, channel_id| SfuSession {
            user_id: user(id),
            channel_id,
            session: harness.session(index).expect("a session").to_owned(),
        };
        let first = open(&harness, 0, 1, LOBBY);
        let second = open(&harness, 1, 2, LOBBY);
        let third = open(&harness, staged, 3, STAGE);
        assert_eq!(
            listed(&mut harness),
            [first.clone(), second.clone(), third.clone()]
        );
        let again = harness.join(user(1), LOBBY).expect("a new session");
        let replaced = open(&harness, again, 1, LOBBY);
        assert_ne!(first.session, replaced.session);
        assert_eq!(
            harness.execute(SfuCommand::Disconnect {
                user_id: user(2),
                channel_id: Some(LOBBY),
                session: Some(second.session),
            }),
            SfuReply::Done { applied: true }
        );
        assert_eq!(listed(&mut harness), [third, replaced]);
    }

    #[test]
    fn a_disconnected_participant_no_longer_hears_or_is_heard() {
        let mut harness = room(3);
        let wrong_channel = harness.execute(SfuCommand::Disconnect {
            user_id: user(2),
            channel_id: Some(STAGE),
            session: None,
        });
        assert_eq!(wrong_channel, SfuReply::Done { applied: false });
        let dropped = harness.execute(SfuCommand::Disconnect {
            user_id: user(2),
            channel_id: Some(LOBBY),
            session: None,
        });
        assert_eq!(dropped, SfuReply::Done { applied: true });
        assert_eq!(harness.engine.participant_count(), 2);
        assert_eq!(harness.engine.routes(), 2);
        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1), [0, 0, 1]);
        harness.speak(1, &FRAME);
        assert_eq!(received(&harness, 2), [0, 0, 0]);
        let again = harness.execute(SfuCommand::Disconnect {
            user_id: user(2),
            channel_id: None,
            session: None,
        });
        assert_eq!(again, SfuReply::Done { applied: false });
        assert!(matches!(
            harness.execute(SfuCommand::Status),
            SfuReply::Status { participants, rooms } if participants.len() == 2
                && rooms.len() == 1
                && rooms[0].participants == 2
        ));
    }

    #[test]
    fn offers_require_a_valid_matching_unused_token_or_the_session_key() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        let first = harness.add(user(1), LOBBY);
        let mut forged = harness.token(user(1), LOBBY, 7);
        let last = forged.pop().unwrap_or('0');
        forged.push(if last == '0' { '1' } else { '0' });
        let refused = harness.offer_with(first, Some(forged), None, &[]);
        assert_eq!(refused, error("invalid_token"));
        let foreign = harness.token(user(2), LOBBY, 7);
        assert_eq!(
            harness.offer_with(first, Some(foreign), None, &[]),
            error("token_mismatch")
        );
        let elsewhere = harness.token(user(1), STAGE, 7);
        assert_eq!(
            harness.offer_with(first, Some(elsewhere), None, &[]),
            error("token_mismatch")
        );
        assert_eq!(
            harness.offer_with(first, None, None, &[]),
            error("missing_credentials")
        );
        let token = harness.token(user(1), LOBBY, 7);
        assert!(matches!(
            harness.offer_with(first, Some(token.clone()), None, &[]),
            SfuReply::Answer { .. }
        ));
        let replay = harness.add(user(1), LOBBY);
        assert_eq!(
            harness.offer_with(replay, Some(token), None, &[]),
            error("token_already_used")
        );
        let clash = harness.add(user(3), LOBBY);
        let clashing = harness.token(user(3), LOBBY, 7);
        assert_eq!(
            harness.offer_with(clash, Some(clashing), None, &[]),
            error("ssrc_conflict")
        );
        let session = harness.session(first).map(str::to_owned);
        let wrong = Some("0".repeat(crate::signaling::SESSION_KEY_BYTES * 2));
        assert_eq!(
            harness.offer_with(first, None, wrong, &[user(5)]),
            error("invalid_session")
        );
        assert!(matches!(
            harness.offer_with(first, None, session, &[user(5)]),
            SfuReply::Answer { .. }
        ));
        let invalid_sdp = harness.execute(SfuCommand::Offer {
            user_id: user(1),
            channel_id: LOBBY,
            token: None,
            session: harness.session(first).map(str::to_owned),
            sdp: "not an sdp".into(),
            subscriptions: Vec::new(),
            publications: Vec::new(),
            mute: false,
            deaf: false,
            stream: false,
            video: false,
            whisper_targets: Vec::new(),
            silenced: false,
            codecs: None,
            encrypted: false,
        });
        assert_eq!(invalid_sdp, error("invalid_sdp"));
        let crowded = harness.execute(SfuCommand::Offer {
            user_id: user(1),
            channel_id: LOBBY,
            token: None,
            session: harness.session(first).map(str::to_owned),
            sdp: "v=0".into(),
            subscriptions: Vec::new(),
            publications: vec![
                SfuPublication::video("1", VideoSource::Screen, None);
                SFU_PUBLICATIONS_MAX + 1
            ],
            mute: false,
            deaf: false,
            stream: true,
            video: true,
            whisper_targets: Vec::new(),
            silenced: false,
            codecs: None,
            encrypted: false,
        });
        assert_eq!(crowded, error("too_many_publications"));
        let unknown = harness.execute(SfuCommand::Offer {
            user_id: user(9),
            channel_id: LOBBY,
            token: None,
            session: Some("00".into()),
            sdp: "v=0".into(),
            subscriptions: Vec::new(),
            publications: Vec::new(),
            mute: false,
            deaf: false,
            stream: false,
            video: false,
            whisper_targets: Vec::new(),
            silenced: false,
            codecs: None,
            encrypted: false,
        });
        assert!(matches!(unknown, SfuReply::Error { .. }));
        assert_eq!(harness.engine.participant_count(), 1);
    }

    #[test]
    fn renegotiation_subscribes_to_a_newcomer() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        let alice = harness.join(user(1), LOBBY).expect("alice joins alone");
        let bob = harness.join(user(2), LOBBY).expect("bob joins after alice");
        assert!(harness.connect(Duration::from_secs(10)));
        assert!(harness.speak(bob, &FRAME));
        assert_eq!(harness.client(alice).frames_from(user(2)), 0);
        assert!(harness.speak(alice, &FRAME));
        assert_eq!(harness.client(bob).frames_from(user(1)), 1);

        harness.renegotiate(alice).expect("alice subscribes to bob");
        harness.advance(Duration::from_millis(100));
        assert!(harness.speak(bob, &FRAME));
        assert_eq!(harness.client(alice).frames_from(user(2)), 1);
        assert_eq!(
            harness.client(alice).last_payload_from(user(2)),
            Some(FRAME.as_slice())
        );
    }

    #[test]
    fn a_mid_reassigned_to_a_newcomer_keeps_a_continuous_timeline() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        let alice = harness.join(user(1), LOBBY).expect("alice joins");
        let bob = harness.join(user(2), LOBBY).expect("bob joins");
        harness.renegotiate(alice).expect("alice subscribes to bob");
        assert!(harness.connect(Duration::from_secs(10)));
        for _ in 0..3 {
            assert!(harness.speak(bob, &FRAME));
        }
        assert_eq!(harness.client(alice).frames_from(user(2)), 3);

        assert_eq!(harness.leave(bob), SfuReply::Done { applied: true });
        let carol = harness.join(user(3), LOBBY).expect("carol joins");
        assert!(harness.connect(Duration::from_secs(10)));
        let stale = harness.execute(SfuCommand::Subscribe {
            user_id: user(1),
            channel_id: LOBBY,
            session: "0".repeat(crate::signaling::SESSION_KEY_BYTES * 2),
            subscriptions: Vec::new(),
        });
        assert_eq!(stale, SfuReply::Done { applied: false });
        assert_eq!(
            harness.reassign(alice, user(2), user(3)),
            SfuReply::Done { applied: true }
        );
        for _ in 0..2 {
            assert!(harness.speak(carol, b"carol on a recycled mid"));
        }
        assert_eq!(harness.client(alice).frames_from(user(3)), 2);
        let timeline = harness.client(alice).timeline_of(user(3));
        let sources: Vec<u64> = timeline.iter().map(|(source, _)| source.as_u64()).collect();
        assert_eq!(sources, [2, 2, 2, 3, 3]);
        for pair in timeline.windows(2) {
            assert_eq!(pair[1].1.wrapping_sub(pair[0].1), OPUS_FRAME_TICKS);
        }
    }

    #[test]
    fn a_new_token_for_the_same_user_replaces_the_previous_session() {
        let mut harness = room(2);
        let rejoined = harness.join(user(1), LOBBY).expect("rejoins");
        harness.renegotiate(rejoined).expect("subscribes");
        assert!(harness.connect(Duration::from_secs(10)));
        assert_eq!(harness.engine.participant_count(), 2);
        harness.speak(0, &FRAME);
        assert_eq!(harness.client(1).frames_from(user(1)), 0);
        assert!(harness.speak(rejoined, &FRAME));
        assert_eq!(harness.client(1).frames_from(user(1)), 1);
        assert!(harness.speak(1, &FRAME));
        assert_eq!(harness.client(rejoined).frames_from(user(2)), 1);
    }

    #[test]
    fn sessions_that_never_connect_are_pruned() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        let index = harness.add(user(1), LOBBY);
        let token = harness.token(user(1), LOBBY, 3);
        let reply = harness.offer_with(index, Some(token), None, &[]);
        assert!(matches!(reply, SfuReply::Answer { .. }));
        assert_eq!(harness.engine.participant_count(), 1);
        assert!(!harness.client(index).connected());
        let now = harness.now();
        assert_eq!(harness.engine.prune(now + Duration::from_secs(1)), 0);
        assert_eq!(
            harness
                .engine
                .prune(now + CONNECT_DEADLINE + Duration::from_secs(1)),
            1
        );
        assert_eq!(harness.engine.participant_count(), 0);
        assert!(harness.engine.room_stats(LOBBY).is_none());
    }

    #[test]
    fn rebasing_keeps_the_outgoing_timeline_continuous_across_sources() {
        let mut outbound = Outbound::new(Mid::from("1"), &SfuSubscription::audio("1", user(1)));
        assert_eq!(outbound.rebase((1, 0), 10_000, OPUS_FRAME_TICKS), 10_000);
        assert_eq!(outbound.rebase((1, 0), 10_960, OPUS_FRAME_TICKS), 10_960);
        assert_eq!(outbound.rebase((2, 0), 500, OPUS_FRAME_TICKS), 11_920);
        assert_eq!(outbound.rebase((2, 0), 1_460, OPUS_FRAME_TICKS), 12_880);
        assert_eq!(outbound.rebase((1, 0), 90_000, OPUS_FRAME_TICKS), 13_840);
        assert_eq!(outbound.rebase((1, 0), 90_960, OPUS_FRAME_TICKS), 14_800);
        let mut video = Outbound::new(
            Mid::from("2"),
            &SfuSubscription::video("2", user(1), VideoSource::Screen, StreamQuality::Hd1080),
        );
        assert_eq!(video.rebase((1, 2), 6_000, VIDEO_FRAME_TICKS), 6_000);
        assert_eq!(video.rebase((1, 1), 777, VIDEO_FRAME_TICKS), 9_000);
        assert_eq!(video.rebase((1, 1), 3_777, VIDEO_FRAME_TICKS), 12_000);
    }

    #[test]
    fn a_screen_share_reaches_only_the_viewers_who_watch_it() {
        let mut harness = room(3);
        assert_eq!(
            harness.set_flags(0, SHARING),
            SfuReply::Done { applied: true }
        );
        harness
            .publish(0, VideoSource::Screen, &[])
            .expect("alice publishes her screen");
        assert_eq!(harness.engine.video_routes(VideoSource::Screen), 0);
        assert_eq!(
            harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'K'))]),
            1
        );
        assert_eq!(watched(&harness, 1, VideoSource::Screen), [0, 0, 0]);

        assert_eq!(
            harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        assert_eq!(harness.engine.video_routes(VideoSource::Screen), 1);
        assert!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, None)
                >= 1
        );
        harness.show(0, VideoSource::Screen, &[(None, &delta(b'D'))]);
        assert_eq!(watched(&harness, 1, VideoSource::Screen), [0, 0, 0]);
        harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'K'))]);
        harness.show(0, VideoSource::Screen, &[(None, &delta(b'D'))]);
        assert_eq!(watched(&harness, 1, VideoSource::Screen), [0, 2, 0]);
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'D'));
        assert_eq!(
            harness
                .client(1)
                .last_video_from(user(1), VideoSource::Screen),
            Some(delta(b'D').as_slice())
        );
        let timeline = harness
            .client(1)
            .video_timeline_of(user(1), VideoSource::Screen);
        assert_eq!(timeline.len(), 2);
        assert_eq!(timeline[1].wrapping_sub(timeline[0]), VIDEO_FRAME_TICKS);

        assert!(harness.speak(0, &FRAME));
        assert_eq!(received(&harness, 1), [0, 1, 1]);

        assert_eq!(
            harness.unwatch(1, user(1), VideoSource::Screen),
            SfuReply::Done { applied: true }
        );
        assert_eq!(harness.engine.video_routes(VideoSource::Screen), 0);
        harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'K'))]);
        assert_eq!(watched(&harness, 1, VideoSource::Screen), [0, 2, 0]);
        let status = harness.engine.status();
        assert_eq!(status[0].video_frames_in, 5);
        assert_eq!(status[1].video_frames_out, 2);
        assert_eq!(status[2].video_frames_out, 0);
        assert_eq!(status[0].publishing.len(), 1);
        assert_eq!(status[0].publishing[0].layers, [Layer::High]);
    }

    #[test]
    fn a_video_mid_reused_for_another_source_keeps_a_continuous_timeline() {
        let mut harness = room(2);
        let both = MediaFlags {
            stream: true,
            video: true,
            ..MediaFlags::default()
        };
        assert_eq!(harness.set_flags(0, both), SfuReply::Done { applied: true });
        harness
            .publish(0, VideoSource::Screen, &[])
            .expect("alice publishes her screen");
        harness
            .publish(0, VideoSource::Camera, &[])
            .expect("alice publishes her camera");
        for _ in 0..5 {
            harness.show(0, VideoSource::Camera, &[(None, &delta(b'c'))]);
        }
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        for _ in 0..2 {
            harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'S'))]);
        }
        assert_eq!(
            harness.unwatch(1, user(1), VideoSource::Screen),
            SfuReply::Done { applied: true }
        );
        assert_eq!(
            harness.watch(1, user(1), VideoSource::Camera, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        for _ in 0..2 {
            harness.show(0, VideoSource::Camera, &[(None, &keyframe(b'C'))]);
        }
        let screen = harness
            .client(1)
            .video_timeline_of(user(1), VideoSource::Screen);
        let camera = harness
            .client(1)
            .video_timeline_of(user(1), VideoSource::Camera);
        assert_eq!(screen.len(), 2);
        assert_eq!(camera.len(), 2);
        assert_eq!(camera[0].wrapping_sub(screen[1]), VIDEO_FRAME_TICKS);
        assert_eq!(camera[1].wrapping_sub(camera[0]), VIDEO_FRAME_TICKS);
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Camera), Some(b'C'));
    }

    #[test]
    fn video_is_dropped_unless_the_server_allows_the_source() {
        let mut harness = room(2);
        harness
            .publish(0, VideoSource::Camera, &[])
            .expect("alice publishes her camera");
        assert_eq!(
            harness.watch(1, user(1), VideoSource::Camera, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        assert_eq!(harness.engine.video_routes(VideoSource::Camera), 0);
        harness.show(0, VideoSource::Camera, &[(None, &keyframe(b'C'))]);
        assert_eq!(watched(&harness, 1, VideoSource::Camera), [0, 0]);
        assert_eq!(
            harness.set_flags(0, SHARING),
            SfuReply::Done { applied: true }
        );
        harness.show(0, VideoSource::Camera, &[(None, &keyframe(b'C'))]);
        assert_eq!(watched(&harness, 1, VideoSource::Camera), [0, 0]);

        assert_eq!(
            harness.set_flags(0, FILMING),
            SfuReply::Done { applied: true }
        );
        assert_eq!(harness.engine.video_routes(VideoSource::Camera), 1);
        harness.show(0, VideoSource::Camera, &[(None, &keyframe(b'C'))]);
        assert_eq!(watched(&harness, 1, VideoSource::Camera), [0, 1]);
        assert_eq!(
            harness.set_flags(0, MediaFlags::default()),
            SfuReply::Done { applied: true }
        );
        assert_eq!(harness.engine.video_routes(VideoSource::Camera), 0);
        harness.show(0, VideoSource::Camera, &[(None, &keyframe(b'C'))]);
        assert_eq!(watched(&harness, 1, VideoSource::Camera), [0, 1]);
        let stats = harness.engine.room_stats(LOBBY).expect("room stats");
        assert_eq!(stats.packets_dropped, 3);
    }

    #[test]
    fn simultaneous_screen_shares_are_routed_to_their_own_viewers() {
        let mut harness = room(4);
        for publisher in [0, 1] {
            harness.set_flags(publisher, SHARING);
            harness
                .publish(publisher, VideoSource::Screen, &[])
                .expect("publishes a screen");
        }
        assert_eq!(
            harness.watch(2, user(1), VideoSource::Screen, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        assert_eq!(
            harness.watch(2, user(2), VideoSource::Screen, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        assert_eq!(
            harness.watch(3, user(2), VideoSource::Screen, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        assert_eq!(
            harness.watch(0, user(2), VideoSource::Screen, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        assert_eq!(harness.engine.video_routes(VideoSource::Screen), 2);
        for _ in 0..2 {
            harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'A'))]);
            harness.show(1, VideoSource::Screen, &[(None, &keyframe(b'B'))]);
        }
        assert_eq!(watched(&harness, 1, VideoSource::Screen), [0, 0, 2, 0]);
        assert_eq!(watched(&harness, 2, VideoSource::Screen), [2, 0, 2, 2]);
        assert_eq!(last_tag(&harness, 2, 1, VideoSource::Screen), Some(b'A'));
        assert_eq!(last_tag(&harness, 2, 2, VideoSource::Screen), Some(b'B'));
        assert_eq!(last_tag(&harness, 3, 2, VideoSource::Screen), Some(b'B'));

        assert_eq!(
            harness.unwatch(2, user(2), VideoSource::Screen),
            SfuReply::Done { applied: true }
        );
        harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'A'))]);
        harness.show(1, VideoSource::Screen, &[(None, &keyframe(b'B'))]);
        assert_eq!(watched(&harness, 1, VideoSource::Screen), [0, 0, 3, 0]);
        assert_eq!(watched(&harness, 2, VideoSource::Screen), [3, 0, 2, 3]);
        let carol = watch_status(&harness, 3);
        assert_eq!(carol.len(), 1);
        assert_eq!(carol[0].user_id, user(1));
        assert_eq!(carol[0].frames, 3);
    }

    #[test]
    fn simulcast_layers_follow_the_requested_quality_with_keyframe_requests() {
        let mut harness = room(3);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        assert_eq!(
            harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Hd1080),
            SfuReply::Done { applied: true }
        );
        assert!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, Some("high"))
                >= 1
        );
        assert_eq!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, Some("mid")),
            0
        );
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        assert_eq!(
            last_tag(&harness, 1, 1, VideoSource::Screen),
            Some(b'H'),
            "{:?}",
            harness.engine.status()
        );
        harness.show(0, VideoSource::Screen, &layers(&deltas()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
        assert_eq!(watched(&harness, 1, VideoSource::Screen), [0, 2, 0]);

        assert_eq!(
            harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Hd720),
            SfuReply::Done { applied: true }
        );
        harness.show(0, VideoSource::Screen, &layers(&deltas()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
        assert!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, Some("mid"))
                >= 1
        );
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'M'));
        harness.show(0, VideoSource::Screen, &layers(&deltas()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'M'));
        let timeline = harness
            .client(1)
            .video_timeline_of(user(1), VideoSource::Screen);
        for pair in timeline.windows(2) {
            assert_eq!(pair[1].wrapping_sub(pair[0]), VIDEO_FRAME_TICKS);
        }

        assert_eq!(
            harness.watch(2, user(1), VideoSource::Screen, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        let expected = crate::simulcast::select_layer(
            harness
                .engine
                .status()
                .iter()
                .find(|status| status.user_id == user(3))
                .map(|status| status.downlink_kbps)
                .unwrap_or_default(),
            None,
            &LayerPlan::DEFAULT,
        );
        let tag = match expected {
            Layer::Low => b'L',
            Layer::Mid => b'M',
            Layer::High => b'H',
        };
        assert_eq!(last_tag(&harness, 2, 1, VideoSource::Screen), Some(tag));
        let carol = watch_status(&harness, 3);
        assert_eq!(carol[0].layer, Some(expected));
        assert_eq!(carol[0].quality, StreamQuality::Auto);
        let bob = watch_status(&harness, 2);
        assert_eq!(bob[0].layer, Some(Layer::Mid));
        assert_eq!(bob[0].target, Some(Layer::Mid));
        let publishing = &harness.engine.status()[0].publishing;
        assert_eq!(publishing[0].layers, [Layer::Low, Layer::Mid, Layer::High]);
    }

    #[test]
    fn an_automatic_viewer_follows_its_downlink_estimate() {
        let mut harness = room(2);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Hd1080);
        for round in 0..90 {
            let frames = if round % 15 == 0 {
                keyframes()
            } else {
                deltas()
            };
            harness.show(0, VideoSource::Screen, &layers(&frames));
        }
        assert_eq!(watch_status(&harness, 2)[0].layer, Some(Layer::High));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));

        assert_eq!(
            harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto),
            SfuReply::Done { applied: true }
        );
        for round in 0..30 {
            let frames = if round % 10 == 0 {
                keyframes()
            } else {
                deltas()
            };
            harness.show(0, VideoSource::Screen, &layers(&frames));
        }
        let before = harness.engine.status()[1].downlink_kbps;
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        let status = harness.engine.status();
        let after = status[1].downlink_kbps;
        assert!(status[1].twcc_kbps.is_some(), "{status:?}");
        let expected = [
            crate::simulcast::select_layer(before, None, &LayerPlan::DEFAULT),
            crate::simulcast::select_layer(after, None, &LayerPlan::DEFAULT),
        ];
        let layer = status[1].watching[0].layer.expect("a layer is forwarded");
        assert!(
            expected.contains(&layer),
            "{layer:?} for {before} then {after} kbit/s"
        );
        assert!(after < 4_000, "{after} kbit/s");
        assert_ne!(layer, Layer::High);
        let tag = match layer {
            Layer::Low => b'L',
            Layer::Mid => b'M',
            Layer::High => b'H',
        };
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(tag));
        assert!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, Some("high"))
                >= 1
        );
    }

    #[test]
    fn video_lost_towards_a_viewer_is_recovered_by_nack_retransmission() {
        let mut harness = room(2);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &[])
            .expect("alice publishes her screen");
        harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'K'))]);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'K'))]);
        let before = harness
            .client(1)
            .video_frames_from(user(1), VideoSource::Screen);
        assert_eq!(before, 1);
        assert_eq!(harness.engine.status()[1].nacks, 0);
        let mut frame = delta(b'N');
        frame.resize(3_000, b'N');
        harness.drop_once_towards(1, 0);
        harness.show(0, VideoSource::Screen, &[(None, &frame)]);
        for _ in 0..4 {
            harness.show(0, VideoSource::Screen, &[(None, &delta(b'D'))]);
        }
        for _ in 0..30 {
            harness.advance(Duration::from_millis(50));
        }
        let status = harness.engine.status();
        assert_eq!(
            harness
                .client(1)
                .video_frames_from(user(1), VideoSource::Screen),
            before + 5
        );
        assert!(status[1].nacks >= 1, "{status:?}");
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'D'));
        assert!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, None)
                <= 2
        );
    }

    fn sealed(body: &[u8]) -> Vec<u8> {
        let mut frame = body.to_vec();
        frame.extend([0x80; 16]);
        frame.push(0x80 | 19);
        frame.extend(rcord_proto::voice::FRAME_MARKER);
        frame
    }

    #[test]
    fn an_encrypted_call_relays_marked_frames_only_and_counts_the_others() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        harness.encrypt();
        for id in 1..=2 {
            harness.join(user(id), LOBBY).expect("joins");
        }
        for index in 0..harness.len() {
            harness.renegotiate(index).expect("subscribes to everyone");
        }
        assert!(harness.connect(Duration::from_secs(10)));
        for _ in 0..10 {
            harness.speak(0, &FRAME);
        }
        assert_eq!(harness.client(1).frames_from(user(1)), 0);
        let status = |harness: &Harness| {
            harness
                .engine
                .status()
                .into_iter()
                .find(|status| status.user_id == user(1))
                .expect("alice")
        };
        assert_eq!(status(&harness).frames_in, 0);
        assert_eq!(status(&harness).frames_dropped, 10);
        for _ in 0..10 {
            harness.speak(0, &sealed(&FRAME));
        }
        assert_eq!(harness.client(1).frames_from(user(1)), 10);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::High);
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), None);
        let covered = keyframes().map(|frame| sealed(&frame));
        for _ in 0..40 {
            harness.show(0, VideoSource::Screen, &layers(&covered));
        }
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
    }

    #[test]
    fn a_viewer_who_never_stops_asking_gets_a_bounded_number_of_keyframes() {
        let asked_in_a_minute = |insists: bool| {
            let mut harness = room(3);
            harness.set_flags(0, SHARING);
            harness
                .publish(0, VideoSource::Screen, &SIMULCAST)
                .expect("alice publishes three layers");
            harness.show(0, VideoSource::Screen, &layers(&keyframes()));
            for viewer in 1..3 {
                harness.watch(viewer, user(1), VideoSource::Screen, StreamQuality::High);
            }
            harness.show(0, VideoSource::Screen, &layers(&keyframes()));
            harness.advance(KEYFRAME_INTERVAL * 2);
            let before = harness.engine.status()[0].keyframe_requests;
            for _ in 0..600 {
                harness.show(0, VideoSource::Screen, &layers(&deltas()));
                if insists {
                    harness.ask_keyframe(2, user(1), VideoSource::Screen);
                }
                harness.advance(Duration::from_millis(67));
            }
            assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
            harness.engine.status()[0].keyframe_requests - before
        };
        assert_eq!(asked_in_a_minute(false), 0);
        let asked = asked_in_a_minute(true);
        assert!((8..=22).contains(&asked), "{asked}");
    }

    #[test]
    fn viewer_keyframe_requests_are_relayed_to_the_publisher_and_throttled() {
        let mut harness = room(2);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Hd720);
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'M'));
        harness.advance(KEYFRAME_INTERVAL * 2);
        let before = harness
            .client(0)
            .keyframe_requests(VideoSource::Screen, Some("mid"));
        let relayed_before = harness.engine.status()[0].keyframe_requests;
        assert!(harness.ask_keyframe(1, user(1), VideoSource::Screen));
        harness.advance(Duration::from_millis(50));
        let after = harness
            .client(0)
            .keyframe_requests(VideoSource::Screen, Some("mid"));
        assert_eq!(after, before + 1);
        assert_eq!(
            harness.engine.status()[0].keyframe_requests,
            relayed_before + 1
        );
        assert!(harness.ask_keyframe(1, user(1), VideoSource::Screen));
        harness.advance(Duration::from_millis(50));
        assert_eq!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, Some("mid")),
            after
        );
        assert_eq!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, Some("high")),
            0
        );
    }

    #[test]
    fn a_server_mute_silences_screen_audio_while_a_self_mute_does_not() {
        let mut harness = room(2);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &[])
            .expect("alice shares her screen");
        harness
            .publish_screen_audio(0)
            .expect("alice shares the sound of her screen");
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.hear_screen(1, user(1));
        assert!(harness.play_screen_audio(0, &FRAME));
        assert_eq!(harness.client(1).screen_audio_from(user(1)), 1);

        harness.set_flags(
            0,
            MediaFlags {
                mute: true,
                silenced: true,
                ..SHARING
            },
        );
        harness.play_screen_audio(0, &FRAME);
        assert_eq!(
            harness.client(1).screen_audio_from(user(1)),
            1,
            "a server mute reaches the screen sound too"
        );

        harness.set_flags(
            0,
            MediaFlags {
                mute: true,
                ..SHARING
            },
        );
        harness.play_screen_audio(0, &FRAME);
        assert_eq!(
            harness.client(1).screen_audio_from(user(1)),
            2,
            "muting oneself keeps the screen sound"
        );
    }

    #[test]
    fn screen_audio_reaches_only_listeners_who_also_watch_the_screen() {
        let mut harness = room(4);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &[])
            .expect("alice shares her screen");
        harness
            .publish_screen_audio(0)
            .expect("alice shares the sound of her screen");
        assert_eq!(harness.engine.screen_audio_routes(), 0);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        assert_eq!(
            harness.hear_screen(1, user(1)),
            SfuReply::Done { applied: true }
        );
        harness.hear_screen(2, user(1));
        harness.watch(3, user(1), VideoSource::Screen, StreamQuality::Hd1080p60);
        assert_eq!(harness.engine.screen_audio_routes(), 1);
        let heard = |harness: &Harness| -> Vec<u64> {
            (0..harness.len())
                .map(|index| harness.client(index).screen_audio_from(user(1)))
                .collect()
        };
        for _ in 0..5 {
            assert!(harness.play_screen_audio(0, &FRAME));
        }
        assert_eq!(heard(&harness), [0, 5, 0, 0]);
        assert_eq!(received(&harness, 1), [0, 0, 0, 0]);

        harness.speak(0, &FRAME);
        assert_eq!(received(&harness, 1), [0, 1, 1, 1]);
        assert_eq!(heard(&harness), [0, 5, 0, 0]);

        harness.set_flags(
            1,
            MediaFlags {
                deaf: true,
                ..MediaFlags::default()
            },
        );
        assert_eq!(harness.engine.screen_audio_routes(), 0);
        harness.play_screen_audio(0, &FRAME);
        assert_eq!(heard(&harness), [0, 5, 0, 0]);
        harness.set_flags(1, MediaFlags::default());
        harness.play_screen_audio(0, &FRAME);
        assert_eq!(heard(&harness), [0, 6, 0, 0]);

        harness.set_flags(0, MediaFlags::default());
        assert_eq!(harness.engine.screen_audio_routes(), 0);
        harness.play_screen_audio(0, &FRAME);
        assert_eq!(heard(&harness), [0, 6, 0, 0]);
        harness.set_flags(0, SHARING);

        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.play_screen_audio(0, &FRAME);
        assert_eq!(heard(&harness), [0, 7, 1, 0]);

        assert_eq!(
            harness.unwatch(1, user(1), VideoSource::Screen),
            SfuReply::Done { applied: true }
        );
        harness.play_screen_audio(0, &FRAME);
        assert_eq!(heard(&harness), [0, 7, 2, 0]);
        assert_eq!(
            harness.unhear_screen(2, user(1)),
            SfuReply::Done { applied: true }
        );
        assert_eq!(harness.engine.screen_audio_routes(), 0);
        harness.play_screen_audio(0, &FRAME);
        assert_eq!(heard(&harness), [0, 7, 2, 0]);

        let status = harness.engine.status();
        assert_eq!(status[0].screen_audio_frames_in, 11);
        assert_eq!(status[1].screen_audio_frames_out, 7);
        assert_eq!(status[2].screen_audio_frames_out, 2);
        assert!(status[0]
            .publishing
            .iter()
            .any(|published| published.track == TrackKind::Audio && published.layers.is_empty()));
        assert_eq!(status[0].video_frames_in, 0);
        assert_eq!(harness.engine.load().screen_audio_routes, 0);
    }

    #[test]
    fn published_profiles_set_the_viewer_ceiling_and_thresholds() {
        let mut harness = room(2);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        let slot = harness.engine.by_user[&user(1)];
        let publication = &mut harness
            .engine
            .participants
            .get_mut(&slot)
            .expect("alice")
            .publications[0];
        publication.profile = Some(StreamQuality::Qhd1440p60);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        let viewer = harness.engine.by_user[&user(2)];
        let ceiling = harness.engine.participants[&viewer]
            .outbound
            .iter()
            .find(|outbound| outbound.is_video())
            .map(|outbound| outbound.ceiling_kbps);
        assert_eq!(ceiling, Some(12_000));
        assert_eq!(
            harness.engine.participants[&viewer].bandwidth_plan,
            (0, 12_000)
        );
        let status = harness.engine.status();
        assert_eq!(
            status[0].publishing[0].profile,
            Some(StreamQuality::Qhd1440p60)
        );
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Hd720p60);
        let ceiling = harness.engine.participants[&viewer]
            .outbound
            .iter()
            .find(|outbound| outbound.is_video())
            .map(|outbound| outbound.ceiling_kbps);
        assert_eq!(ceiling, Some(3_000));
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'M'));
    }

    #[test]
    fn a_viewer_keeps_watching_a_publisher_who_comes_back_with_a_new_session() {
        let mut harness = room(2);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &[])
            .expect("alice shares her screen");
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.show(0, VideoSource::Screen, &[(None, &keyframe(b'A'))]);
        harness.show(0, VideoSource::Screen, &[(None, &delta(b'a'))]);
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'a'));
        assert_eq!(harness.leave(0), SfuReply::Done { applied: true });
        assert_eq!(harness.engine.video_routes(VideoSource::Screen), 0);
        assert_eq!(watch_status(&harness, 2).len(), 1);

        let back = harness.join(user(1), LOBBY).expect("alice comes back");
        harness.renegotiate(back).expect("alice subscribes again");
        assert!(harness.connect(Duration::from_secs(10)));
        harness.set_flags(back, SHARING);
        harness
            .publish(back, VideoSource::Screen, &[])
            .expect("alice shares again");
        assert_eq!(harness.engine.video_routes(VideoSource::Screen), 1);
        harness.show(back, VideoSource::Screen, &[(None, &delta(b'x'))]);
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'a'));
        assert!(
            harness
                .client(back)
                .keyframe_requests(VideoSource::Screen, None)
                >= 1
        );
        harness.show(back, VideoSource::Screen, &[(None, &keyframe(b'B'))]);
        harness.show(back, VideoSource::Screen, &[(None, &delta(b'b'))]);
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'b'));
        let timeline = harness
            .client(1)
            .video_timeline_of(user(1), VideoSource::Screen);
        for pair in timeline.windows(2) {
            assert_eq!(pair[1].wrapping_sub(pair[0]), VIDEO_FRAME_TICKS);
        }
    }

    fn sized(frame: Vec<u8>, size: usize) -> Vec<u8> {
        let tag = frame.get(1).copied().unwrap_or(b'?');
        let mut frame = frame;
        frame.resize(size, tag);
        frame
    }

    fn heavy(key: bool) -> [Vec<u8>; 3] {
        let make = if key { keyframe } else { delta };
        [
            sized(make(b'L'), 200),
            sized(make(b'M'), 1_000),
            sized(make(b'H'), 3_200),
        ]
    }

    fn av1_keyframe(tag: u8) -> Vec<u8> {
        let mut frame = vec![0x0A, 0x01, 0x00, 0x32, 0x40];
        frame.extend(std::iter::repeat_n(tag, 0x40));
        frame
    }

    fn av1_delta(tag: u8) -> Vec<u8> {
        let mut frame = vec![0x32, 0x20];
        frame.extend(std::iter::repeat_n(tag, 0x20));
        frame
    }

    fn tail_tag(harness: &Harness, viewer: usize, from: u64, source: VideoSource) -> Option<u8> {
        harness
            .client(viewer)
            .last_video_from(user(from), source)
            .and_then(|frame| frame.last().copied())
    }

    fn publishing_of(harness: &Harness, id: u64) -> SfuPublishStatus {
        harness
            .engine
            .status()
            .into_iter()
            .find(|status| status.user_id == user(id))
            .and_then(|status| status.publishing.into_iter().next())
            .expect("a publication")
    }

    fn all_codecs() -> SfuCodecs {
        SfuCodecs {
            send: VideoCodec::PREFERENCE.to_vec(),
            receive: VideoCodec::PREFERENCE.to_vec(),
        }
    }

    #[test]
    fn a_clean_viewer_climbs_to_high_while_a_lossy_viewer_stays_on_the_low_layer() {
        let mut harness = room(3);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        harness.degrade_towards(2, 3);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::Auto);
        let mut bob_path = Vec::new();
        let mut carol_path = Vec::new();
        for round in 0..420u32 {
            let frames = if round % 15 == 0 {
                keyframes()
            } else {
                deltas()
            };
            harness.show(0, VideoSource::Screen, &layers(&frames));
            if round % 10 == 0 {
                bob_path.push(watch_status(&harness, 2)[0].layer);
                carol_path.push(watch_status(&harness, 3)[0].layer);
            }
        }
        assert_eq!(
            watch_status(&harness, 2)[0].layer,
            Some(Layer::High),
            "{bob_path:?}"
        );
        assert_eq!(
            watch_status(&harness, 3)[0].layer,
            Some(Layer::Low),
            "{carol_path:?}"
        );
        assert!(bob_path.contains(&Some(Layer::Mid)), "{bob_path:?}");
        let first_high = bob_path
            .iter()
            .position(|layer| *layer == Some(Layer::High))
            .expect("bob reaches the high layer");
        assert!(
            bob_path[first_high..]
                .iter()
                .all(|layer| *layer == Some(Layer::High)),
            "{bob_path:?}"
        );
        assert!(
            carol_path.iter().all(|layer| *layer != Some(Layer::High)),
            "{carol_path:?}"
        );
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
        assert_eq!(last_tag(&harness, 2, 1, VideoSource::Screen), Some(b'L'));
        let status = harness.engine.status();
        assert!(
            status[2].loss_permille.unwrap_or_default() >= crate::simulcast::HEALTHY_LOSS_PERMILLE,
            "{status:?}"
        );
        assert!(status[1].loss_permille.unwrap_or(1_000) < crate::simulcast::HEALTHY_LOSS_PERMILLE);
        assert!(
            harness
                .client(0)
                .keyframe_requests(VideoSource::Screen, Some("high"))
                >= 1
        );
        assert_eq!(publishing_of(&harness, 1).audience, [1, 0, 1]);
        let timeline = harness
            .client(1)
            .video_timeline_of(user(1), VideoSource::Screen);
        for pair in timeline.windows(2) {
            assert_eq!(pair[1].wrapping_sub(pair[0]), VIDEO_FRAME_TICKS);
        }
        let inspected = harness
            .engine
            .inspect(user(2), LOBBY)
            .expect("bob is in the lobby");
        assert_eq!(inspected.watching[0].codec, Some(VideoCodec::Vp8));
        assert!(harness.engine.inspect(user(2), STAGE).is_none());
        assert!(harness.engine.inspect(user(9), LOBBY).is_none());
    }

    #[test]
    fn a_manual_choice_wins_over_the_link_and_data_saver_keeps_the_low_layer() {
        let mut harness = room(3);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        harness.degrade_towards(2, 3);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::DataSaver);
        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::High);
        for round in 0..120u32 {
            let frames = if round % 15 == 0 {
                keyframes()
            } else {
                deltas()
            };
            harness.show(0, VideoSource::Screen, &layers(&frames));
        }
        assert_eq!(watch_status(&harness, 2)[0].layer, Some(Layer::Low));
        assert_eq!(watch_status(&harness, 3)[0].layer, Some(Layer::High));
        assert_eq!(watch_status(&harness, 3)[0].quality, StreamQuality::High);
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'L'));
        assert_eq!(last_tag(&harness, 2, 1, VideoSource::Screen), Some(b'H'));
        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::Medium);
        for round in 0..30u32 {
            let frames = if round % 15 == 0 {
                keyframes()
            } else {
                deltas()
            };
            harness.show(0, VideoSource::Screen, &layers(&frames));
        }
        assert_eq!(watch_status(&harness, 3)[0].layer, Some(Layer::Mid));
        assert_eq!(last_tag(&harness, 2, 1, VideoSource::Screen), Some(b'M'));
        harness.set_flags(0, MediaFlags::default());
        harness.advance(Duration::from_secs(1));
        let before = harness
            .client(1)
            .video_frames_from(user(1), VideoSource::Screen);
        for _ in 0..20 {
            harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        }
        assert_eq!(
            harness
                .client(1)
                .video_frames_from(user(1), VideoSource::Screen),
            before,
            "a stream without the STREAM flag is never relayed, whatever the viewer chose"
        );
    }

    #[test]
    fn unanswered_keyframe_requests_escalate_from_pli_to_fir() {
        let mut harness = room(2);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.show(0, VideoSource::Screen, &layers(&deltas()));
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::High);
        for _ in 0..200 {
            harness.show(0, VideoSource::Screen, &layers(&deltas()));
            if harness.client(0).full_intra_requests(VideoSource::Screen) > 0 {
                break;
            }
        }
        let plis = harness
            .client(0)
            .keyframe_requests(VideoSource::Screen, Some("high"));
        assert!(plis > u64::from(FIR_AFTER), "{plis}");
        assert!(harness.client(0).full_intra_requests(VideoSource::Screen) >= 1);
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), None);
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
        let firs = harness.client(0).full_intra_requests(VideoSource::Screen);
        harness.advance(KEYFRAME_INTERVAL * 2);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Medium);
        harness.show(0, VideoSource::Screen, &layers(&deltas()));
        assert_eq!(
            harness.client(0).full_intra_requests(VideoSource::Screen),
            firs,
            "a fresh switch starts again with a PLI"
        );
    }

    #[test]
    fn instance_caps_bound_each_layer_and_share_the_egress_budget() {
        let mut harness = room(3);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.show(0, VideoSource::Screen, &layers(&heavy(true)));
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::High);
        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::High);
        for round in 0..60u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        assert_eq!(watch_status(&harness, 2)[0].layer, Some(Layer::High));
        let rates = publishing_of(&harness, 1).layer_kbps;
        assert!(rates[2] > 500 && rates[1] < 500, "{rates:?}");

        harness.engine.set_limits(SfuLimits {
            layer_kbps: None,
            egress_kbps: Some(1_000),
        });
        for round in 0..20u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 5 == 0)));
        }
        let status = harness.engine.status();
        assert_eq!(status[1].budget_kbps, Some(500));
        assert_eq!(watch_status(&harness, 2)[0].layer, Some(Layer::Mid));
        assert_eq!(watch_status(&harness, 3)[0].layer, Some(Layer::Mid));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'M'));

        harness.engine.set_limits(SfuLimits {
            layer_kbps: Some(500),
            egress_kbps: None,
        });
        for round in 0..80u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 5 == 0)));
        }
        assert_eq!(publishing_of(&harness, 1).capped, [Layer::High]);
        assert_eq!(publishing_of(&harness, 1).layers, [Layer::Low, Layer::Mid]);
        assert_eq!(watch_status(&harness, 2)[0].layer, Some(Layer::Mid));
        assert_eq!(harness.engine.status()[1].budget_kbps, None);
        assert_eq!(
            harness.execute(SfuCommand::Codecs),
            SfuReply::Codecs {
                notices: Vec::new(),
                limits: SfuLimits {
                    layer_kbps: Some(500),
                    egress_kbps: None,
                },
            }
        );
        harness.engine.set_limits(SfuLimits {
            layer_kbps: Some(0),
            egress_kbps: Some(0),
        });
        assert_eq!(harness.engine.limits(), SfuLimits::default());
    }

    #[test]
    fn the_publisher_learns_the_best_codec_every_viewer_decodes_and_viewers_follow_on_a_keyframe() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        harness
            .join_with(user(1), LOBBY, Some(all_codecs()))
            .expect("alice joins");
        harness
            .join_with(
                user(2),
                LOBBY,
                Some(SfuCodecs {
                    send: vec![VideoCodec::Vp8],
                    receive: vec![VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::Vp8],
                }),
            )
            .expect("bob joins");
        harness.join(user(3), LOBBY).expect("carol joins");
        for index in 0..harness.len() {
            harness.renegotiate(index).expect("subscribes to everyone");
        }
        assert!(harness.connect(Duration::from_secs(10)));
        assert_eq!(harness.client(0).send_codec(), VideoCodec::Av1);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes");
        let notice = |codec| SfuCodecNotice {
            user_id: user(1),
            channel_id: LOBBY,
            source: VideoSource::Screen,
            codec,
        };
        assert_eq!(
            harness.engine.take_codec_notices(),
            [notice(VideoCodec::Av1)]
        );
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::High);
        assert!(harness.engine.take_codec_notices().is_empty());
        let av1 = |key: bool| {
            let make = if key { av1_keyframe } else { av1_delta };
            [make(b'L'), make(b'M'), make(b'H')]
        };
        harness.show(0, VideoSource::Screen, &layers(&av1(true)));
        harness.show(0, VideoSource::Screen, &layers(&av1(false)));
        assert_eq!(tail_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
        assert_eq!(watch_status(&harness, 2)[0].codec, Some(VideoCodec::Av1));
        assert_eq!(publishing_of(&harness, 1).codec, Some(VideoCodec::Av1));
        harness.client_mut(1).announce(SfuCodecs {
            send: vec![VideoCodec::Vp8],
            receive: vec![VideoCodec::Vp8],
        });
        harness.set_flags(1, SHARING);
        harness
            .publish(1, VideoSource::Camera, &SIMULCAST)
            .expect("bob offers again with a narrower list");
        assert!(
            harness
                .engine
                .take_codec_notices()
                .iter()
                .all(|notice| notice.user_id != user(1)),
            "a codec list is fixed for the whole session, so a viewer cannot make the stream flap"
        );

        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::High);
        assert_eq!(
            harness.engine.take_codec_notices(),
            [notice(VideoCodec::Vp8)]
        );
        harness.show(0, VideoSource::Screen, &layers(&av1(false)));
        assert_eq!(
            harness
                .client(2)
                .video_frames_from(user(1), VideoSource::Screen),
            0,
            "carol cannot decode AV1 and gets nothing until the publisher switches"
        );
        harness.set_send_codec(0, VideoCodec::Vp8);
        harness.show(0, VideoSource::Screen, &layers(&deltas()));
        assert_eq!(watch_status(&harness, 2)[0].layer, None);
        harness.show(0, VideoSource::Screen, &layers(&keyframes()));
        harness.show(0, VideoSource::Screen, &layers(&deltas()));
        assert_eq!(last_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
        assert_eq!(last_tag(&harness, 2, 1, VideoSource::Screen), Some(b'H'));
        assert_eq!(watch_status(&harness, 2)[0].codec, Some(VideoCodec::Vp8));
        assert_eq!(watch_status(&harness, 3)[0].codec, Some(VideoCodec::Vp8));

        harness.unwatch(2, user(1), VideoSource::Screen);
        assert_eq!(
            harness.engine.take_codec_notices(),
            [notice(VideoCodec::Av1)]
        );
        assert_eq!(
            agreed_codec(
                &SfuCodecs {
                    send: vec![VideoCodec::H265, VideoCodec::H264],
                    receive: Vec::new(),
                },
                [SfuCodecs {
                    send: Vec::new(),
                    receive: vec![VideoCodec::H264],
                }]
                .iter(),
            ),
            VideoCodec::H264
        );
        assert_eq!(
            agreed_codec(&SfuCodecs::default(), std::iter::empty()),
            VideoCodec::Vp8
        );
    }

    #[test]
    fn a_viewer_toggling_its_watch_cannot_make_the_stream_codec_alternate_faster_than_the_spacing()
    {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        harness
            .join_with(user(1), LOBBY, Some(all_codecs()))
            .expect("alice joins");
        harness
            .join_with(
                user(2),
                LOBBY,
                Some(SfuCodecs {
                    send: vec![VideoCodec::Vp8],
                    receive: vec![VideoCodec::Vp8],
                }),
            )
            .expect("bob joins");
        for index in 0..harness.len() {
            harness.renegotiate(index).expect("subscribes to everyone");
        }
        assert!(harness.connect(Duration::from_secs(10)));
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes");
        let notice = |codec| SfuCodecNotice {
            user_id: user(1),
            channel_id: LOBBY,
            source: VideoSource::Screen,
            codec,
        };
        assert_eq!(
            harness.engine.take_codec_notices(),
            [notice(VideoCodec::Av1)]
        );
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        assert_eq!(
            harness.engine.take_codec_notices(),
            [notice(VideoCodec::Vp8)]
        );
        harness.unwatch(1, user(1), VideoSource::Screen);
        assert_eq!(
            harness.engine.take_codec_notices(),
            [notice(VideoCodec::Av1)],
            "the first departure brings the best codec back at once"
        );
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        assert_eq!(
            harness.engine.take_codec_notices(),
            [notice(VideoCodec::Vp8)],
            "a viewer who cannot decode the stream is always served at once"
        );
        harness.unwatch(1, user(1), VideoSource::Screen);
        assert!(
            harness.engine.take_codec_notices().is_empty(),
            "a second upgrade waits for the spacing"
        );
        assert_eq!(
            harness.execute(SfuCommand::Codecs),
            SfuReply::Codecs {
                notices: Vec::new(),
                limits: SfuLimits::default(),
            }
        );
        for _ in 0..CODEC_UPGRADE_SPACING.as_secs() {
            harness.advance(Duration::from_secs(1));
        }
        assert_eq!(
            harness.execute(SfuCommand::Codecs),
            SfuReply::Codecs {
                notices: vec![notice(VideoCodec::Av1)],
                limits: SfuLimits::default(),
            }
        );
    }

    #[test]
    fn an_offer_that_never_connects_weighs_on_no_codec_and_a_toggling_viewer_less_and_less() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        harness
            .join_with(user(1), LOBBY, Some(all_codecs()))
            .expect("alice joins");
        let narrow = SfuCodecs {
            send: vec![VideoCodec::Vp8],
            receive: vec![VideoCodec::Vp8],
        };
        harness
            .join_with(user(2), LOBBY, Some(narrow.clone()))
            .expect("bob joins");
        for index in 0..harness.len() {
            harness.renegotiate(index).expect("subscribes to everyone");
        }
        assert!(harness.connect(Duration::from_secs(10)));
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes");
        let codecs = |harness: &mut Harness| -> Vec<VideoCodec> {
            harness.execute(SfuCommand::Codecs);
            let agreed = harness
                .engine
                .participants
                .values()
                .flat_map(|publisher| &publisher.publications)
                .filter(|publication| publication.track.is_video())
                .filter_map(|publication| publication.agreed);
            agreed.collect()
        };
        assert_eq!(codecs(&mut harness), [VideoCodec::Av1]);
        let nowhere = SocketAddr::from(([10, 0, 9, 3], 40_000));
        let mut silent = SfuClient::with_codecs(user(3), nowhere, harness.now(), narrow.clone());
        silent.watch(user(1), VideoSource::Screen, StreamQuality::High);
        let (sdp, subscriptions) = silent.offer(&[user(1)]).expect("an offer");
        let token = harness.token(user(3), LOBBY, 10_003);
        let reply = harness.execute(SfuCommand::Offer {
            user_id: user(3),
            channel_id: LOBBY,
            token: Some(token),
            session: None,
            sdp,
            subscriptions,
            publications: Vec::new(),
            mute: false,
            deaf: false,
            stream: false,
            video: false,
            whisper_targets: Vec::new(),
            silenced: false,
            codecs: Some(narrow),
            encrypted: false,
        });
        assert!(matches!(reply, SfuReply::Answer { .. }), "{reply:?}");
        assert_eq!(harness.engine.participants.len(), 3);
        assert_eq!(
            codecs(&mut harness),
            [VideoCodec::Av1],
            "carol offers and never answers"
        );

        let mut raised: Vec<u64> = Vec::new();
        let mut current = VideoCodec::Av1;
        for second in 0..600u64 {
            if current == VideoCodec::Av1 {
                harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
                assert_eq!(codecs(&mut harness), [VideoCodec::Vp8], "served at once");
                harness.unwatch(1, user(1), VideoSource::Screen);
            }
            current = codecs(&mut harness)[0];
            if current == VideoCodec::Av1 {
                raised.push(second);
            }
            harness.advance(Duration::from_secs(1));
        }
        let gaps: Vec<u64> = raised.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert_eq!(gaps, [30, 60, 120, 240], "{raised:?}");
    }

    #[test]
    fn coordinated_viewers_and_reconnections_raise_the_codec_at_most_once_per_spacing() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        harness
            .join_with(user(1), LOBBY, Some(all_codecs()))
            .expect("alice joins");
        let only = |receive: Vec<VideoCodec>| SfuCodecs {
            send: vec![VideoCodec::Vp8],
            receive,
        };
        harness
            .join_with(
                user(2),
                LOBBY,
                Some(only(vec![VideoCodec::Vp9, VideoCodec::Vp8])),
            )
            .expect("bob joins");
        harness
            .join_with(
                user(3),
                LOBBY,
                Some(only(vec![VideoCodec::H264, VideoCodec::Vp8])),
            )
            .expect("carol joins");
        harness
            .join_with(user(4), LOBBY, Some(only(vec![VideoCodec::Vp8])))
            .expect("dave joins");
        for index in 0..harness.len() {
            harness.renegotiate(index).expect("subscribes to everyone");
        }
        assert!(harness.connect(Duration::from_secs(10)));
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes");
        let first: Vec<VideoCodec> = harness
            .engine
            .take_codec_notices()
            .iter()
            .map(|notice| notice.codec)
            .collect();
        assert_eq!(first, [VideoCodec::Av1]);
        let mut current = VideoCodec::Av1;
        let mut upgrades = 0usize;
        let mut changes = 0usize;
        let mut viewers = [1usize, 2, 3];
        for round in 0..24usize {
            let index = viewers[round % 3];
            if round % 2 == 0 {
                harness.watch(index, user(1), VideoSource::Screen, StreamQuality::Auto);
            } else {
                harness.unwatch(index, user(1), VideoSource::Screen);
            }
            if round % 8 == 7 {
                harness.leave(viewers[2]);
                viewers[2] = harness
                    .join_with(user(4), LOBBY, Some(only(vec![VideoCodec::Vp8])))
                    .expect("dave comes back with a new session");
                harness.watch(
                    viewers[2],
                    user(1),
                    VideoSource::Screen,
                    StreamQuality::High,
                );
            }
            for notice in harness.engine.take_codec_notices() {
                assert_eq!(notice.user_id, user(1));
                if preference_rank(notice.codec) < preference_rank(current) {
                    upgrades += 1;
                }
                current = notice.codec;
                changes += 1;
            }
            harness.advance(Duration::from_secs(1));
        }
        assert!(changes > 0, "the viewers did move the codec");
        assert!(
            upgrades <= 1,
            "{upgrades} upgrades within less than {CODEC_UPGRADE_SPACING:?}"
        );
        assert!(
            changes <= 2 * (VideoCodec::PREFERENCE.len() - 1) + 1,
            "{changes} codec changes: each one costs the streamer a renegotiation"
        );
    }

    #[test]
    fn subscriptions_to_videos_nobody_publishes_leave_the_egress_share_alone() {
        let mut harness = room(3);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        for absent in 7..=9 {
            harness.watch(2, user(absent), VideoSource::Camera, StreamQuality::High);
        }
        harness.watch(2, user(1), VideoSource::Camera, StreamQuality::High);
        harness.engine.set_limits(SfuLimits {
            layer_kbps: None,
            egress_kbps: Some(1_000),
        });
        for round in 0..40u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        let high = publishing_of(&harness, 1).layer_kbps[2];
        assert!(high > 500 && high < 1_000, "{high}");
        let status = harness.engine.status();
        assert_eq!(status[1].budget_kbps, Some(1_000));
        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::Auto);
        assert_eq!(
            harness.engine.status()[1].budget_kbps,
            Some(1_000),
            "a subscription takes a share once the relay sends it something"
        );
        for round in 0..20u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        let status = harness.engine.status();
        assert_eq!(status[1].budget_kbps, Some(500));
        assert_eq!(status[2].budget_kbps, Some(500));
    }

    fn stream_rounds(harness: &mut Harness, count: u32, carol: Option<bool>) {
        for round in 0..count {
            let key = round % 15 == 0;
            harness.show(0, VideoSource::Screen, &layers(&heavy(key)));
            match carol {
                Some(true) => {
                    harness.show(2, VideoSource::Screen, &layers(&heavy(key)));
                    harness.show(2, VideoSource::Camera, &layers(&heavy(key)));
                }
                Some(false) => {
                    let trickle = heavy(key);
                    harness.show(2, VideoSource::Screen, &layers(&trickle)[..1]);
                    harness.show(2, VideoSource::Camera, &layers(&trickle)[..1]);
                }
                None => {}
            }
        }
    }

    #[test]
    fn videos_barely_sent_leave_the_egress_level_alone() {
        let mut harness = room(4);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness
            .publish(2, VideoSource::Screen, &SIMULCAST)
            .expect("carol declares a screen");
        harness
            .publish(2, VideoSource::Camera, &SIMULCAST)
            .expect("carol declares a camera");
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.watch(1, user(3), VideoSource::Camera, StreamQuality::High);
        harness.watch(3, user(3), VideoSource::Screen, StreamQuality::High);
        harness.watch(3, user(3), VideoSource::Camera, StreamQuality::High);
        harness.engine.set_limits(SfuLimits {
            layer_kbps: None,
            egress_kbps: Some(600),
        });
        let level = |harness: &Harness| harness.engine.status()[1].budget_kbps;
        stream_rounds(&mut harness, 40, None);
        assert_eq!(level(&harness), Some(600));

        let live = MediaFlags {
            stream: true,
            video: true,
            ..MediaFlags::default()
        };
        harness.set_flags(2, live.clone());
        stream_rounds(&mut harness, 40, None);
        assert_eq!(
            level(&harness),
            Some(600),
            "videos switched on but never sent take nothing from the level"
        );

        stream_rounds(&mut harness, 40, Some(false));
        assert_eq!(
            level(&harness),
            Some(600),
            "a trickle on the low layer only takes what it sends"
        );

        stream_rounds(&mut harness, 40, Some(true));
        assert!(
            level(&harness).is_some_and(|kbps| kbps < 600),
            "videos really sent share the level: {:?}",
            level(&harness)
        );

        harness.set_flags(2, MediaFlags::default());
        assert_eq!(
            level(&harness),
            Some(600),
            "a video switched off gives its share back at once"
        );
    }

    fn egress_level(harness: &Harness) -> Option<u32> {
        harness
            .engine
            .status()
            .first()
            .and_then(|status| status.budget_kbps)
    }

    fn sharing_room(size: u64) -> Harness {
        let mut harness = room(size);
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness
    }

    fn capped_room(size: u64, egress_kbps: u32) -> Harness {
        let mut harness = sharing_room(size);
        harness.engine.set_limits(SfuLimits {
            layer_kbps: None,
            egress_kbps: Some(egress_kbps),
        });
        harness
    }

    fn offer_without_connecting(harness: &mut Harness, id: u8) {
        let local = SocketAddr::from(([10, 0, 9, id], 40_000));
        let mut ghost = SfuClient::new(user(u64::from(id)), local, harness.now());
        ghost.watch(user(1), VideoSource::Screen, StreamQuality::High);
        let (sdp, subscriptions) = ghost.offer(&[user(1)]).expect("an offer");
        let token = harness.token(user(u64::from(id)), LOBBY, 100 + u32::from(id));
        let reply = harness.execute(SfuCommand::Offer {
            user_id: user(u64::from(id)),
            channel_id: LOBBY,
            token: Some(token),
            session: None,
            sdp,
            subscriptions,
            publications: Vec::new(),
            mute: false,
            deaf: false,
            stream: false,
            video: false,
            whisper_targets: Vec::new(),
            silenced: false,
            codecs: None,
            encrypted: false,
        });
        assert!(matches!(reply, SfuReply::Answer { .. }), "{reply:?}");
    }

    #[test]
    fn viewers_who_never_connect_take_nothing_from_the_egress_level() {
        let mut harness = capped_room(2, 1_000);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        for round in 0..40u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        assert_eq!(egress_level(&harness), Some(1_000));
        for id in 10..14u8 {
            offer_without_connecting(&mut harness, id);
        }
        for round in 0..40u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        assert_eq!(harness.engine.status().len(), 6);
        assert_eq!(
            egress_level(&harness),
            Some(1_000),
            "an offer that never connects is relayed nothing, so it takes nothing"
        );
    }

    #[test]
    fn a_stream_without_keyframes_is_relayed_nothing_and_takes_nothing_from_the_egress_level() {
        let mut harness = capped_room(3, 600);
        harness.set_flags(2, SHARING);
        harness
            .publish(2, VideoSource::Screen, &SIMULCAST)
            .expect("carol publishes three layers");
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.watch(1, user(3), VideoSource::Screen, StreamQuality::High);
        for round in 0..60u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
            harness.show(2, VideoSource::Screen, &layers(&heavy(false)));
        }
        assert!(
            publishing_of(&harness, 3).layer_kbps[2] > 300,
            "carol really sends"
        );
        assert_eq!(
            harness
                .client(1)
                .video_frames_from(user(3), VideoSource::Screen),
            0
        );
        assert_eq!(
            egress_level(&harness),
            Some(600),
            "a video its viewers never receive takes nothing"
        );
    }

    #[test]
    fn a_video_not_measured_yet_takes_only_what_it_has_sent() {
        let mut harness = capped_room(4, 1_000);
        harness
            .publish(2, VideoSource::Screen, &SIMULCAST)
            .expect("carol declares a screen");
        harness
            .publish(2, VideoSource::Camera, &SIMULCAST)
            .expect("carol declares a camera");
        harness.set_flags(
            2,
            MediaFlags {
                stream: true,
                video: true,
                ..MediaFlags::default()
            },
        );
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.watch(1, user(3), VideoSource::Camera, StreamQuality::High);
        harness.watch(3, user(3), VideoSource::Screen, StreamQuality::High);
        harness.watch(3, user(3), VideoSource::Camera, StreamQuality::High);
        for round in 0..40u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        assert_eq!(egress_level(&harness), Some(1_000));
        harness.show(2, VideoSource::Screen, &layers(&keyframes()));
        harness.show(2, VideoSource::Camera, &layers(&keyframes()));
        for round in 0..36u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        assert!(
            harness
                .client(3)
                .video_frames_from(user(3), VideoSource::Screen)
                > 0
        );
        assert_eq!(
            egress_level(&harness),
            Some(1_000),
            "one frame on each layer asks for what it carried, not for the nominal rate of the layer"
        );
    }

    #[test]
    fn a_feed_asks_only_for_what_its_windows_really_carried() {
        let start = Instant::now();
        let at = |millis: u64| start + Duration::from_millis(millis);
        let mut feed = Feed::default();
        assert_eq!(feed.sent_kbps(start), 0);
        feed.count(1_000, start, None);
        assert_eq!(feed.kbps, None);
        assert_eq!(
            feed.sent_kbps(at(500)),
            8,
            "a first window counts its bytes over a whole window, never the nominal rate"
        );
        assert_eq!(feed.sent_kbps(at(2_000)), 4);
        for step in 1..=10u64 {
            feed.count(12_500, at(100 * step), None);
        }
        assert_eq!(feed.kbps, Some(1_008));
        assert_eq!(feed.sent_kbps(at(1_500)), 1_008);
        feed.count(450, at(1_200), None);
        assert_eq!(
            feed.sent_kbps(at(2_800)),
            2,
            "a burst stops weighing once the window after it has lasted longer than a window"
        );
    }

    #[test]
    fn a_new_viewer_starts_low_until_the_egress_level_counts_it() {
        let mut harness = capped_room(3, 1_000);
        for round in 0..40u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::High);
        for round in 0..40u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        assert_eq!(egress_level(&harness), Some(1_000));
        assert_eq!(watch_status(&harness, 2)[0].layer, Some(Layer::High));
        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::High);
        harness.show(0, VideoSource::Screen, &layers(&heavy(true)));
        let first = last_tag(&harness, 2, 1, VideoSource::Screen);
        assert!(
            first.is_some_and(|tag| tag != b'H'),
            "{first:?}: a viewer the level does not count yet is never sent more than the low layer"
        );
        assert_eq!(
            egress_level(&harness),
            Some(500),
            "the first frame relayed to a new viewer makes the next tick count it"
        );
        for round in 1..40u32 {
            harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
        }
        assert_eq!(egress_level(&harness), Some(500));
        assert_eq!(watch_status(&harness, 3)[0].layer, Some(Layer::Mid));
    }

    #[test]
    fn a_data_saver_viewer_asks_for_the_measured_rate_of_the_low_layer_it_is_sent() {
        let mut harness = capped_room(3, 1_000);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::DataSaver);
        harness.watch(2, user(1), VideoSource::Screen, StreamQuality::Auto);
        let frames = |key: bool| {
            let make = if key { keyframe } else { delta };
            [
                sized(make(b'L'), 1_600),
                sized(make(b'M'), 1_000),
                sized(make(b'H'), 3_200),
            ]
        };
        for round in 0..60u32 {
            harness.show(0, VideoSource::Screen, &layers(&frames(round % 15 == 0)));
        }
        let rates = publishing_of(&harness, 1).layer_kbps;
        assert!(
            rates[0] > LOW_KBPS + 50 && rates[0] + 300 < rates[2],
            "{rates:?}"
        );
        let level = egress_level(&harness);
        assert!(
            level.is_some_and(|kbps| kbps > 540 && kbps < 660),
            "{level:?} for {rates:?}: the data saver viewer counts the low layer it is sent, neither the nominal {LOW_KBPS} kbit/s nor the high layer"
        );
    }

    const ON_HIGH: (Option<Layer>, Option<Layer>) = (Some(Layer::High), Some(Layer::High));
    const CLIMB_DEADLINE: Duration = Duration::from_secs(12);
    const SETTLED: Duration = Duration::from_secs(10);

    fn bob_receives(harness: &Harness) -> (Option<Layer>, Option<Layer>) {
        let watch = &watch_status(harness, 2)[0];
        (watch.layer, watch.target)
    }

    fn shares_nothing(harness: &Harness) -> bool {
        harness.engine.budget_at.is_none()
            && harness.engine.participants.values().all(|participant| {
                participant.budget_kbps.is_none()
                    && participant
                        .outbound
                        .iter()
                        .all(|outbound| !outbound.counted)
            })
    }

    fn bob_settles_on_high(harness: &mut Harness, mut others: impl FnMut(&mut Harness, bool)) {
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        let started = harness.now();
        let mut reached = None;
        for round in 0u32.. {
            let key = round % 15 == 0;
            harness.show(0, VideoSource::Screen, &layers(&heavy(key)));
            others(harness, key);
            let elapsed = harness.now().saturating_duration_since(started);
            match reached {
                None if bob_receives(harness) == ON_HIGH => reached = Some(elapsed),
                None => assert!(
                    elapsed < CLIMB_DEADLINE,
                    "bob never climbs to high: {:?}",
                    bob_receives(harness)
                ),
                Some(at) if elapsed >= at + SETTLED => return,
                Some(_) => {}
            }
        }
    }

    fn bob_stays_on_high(
        harness: &mut Harness,
        rounds: u32,
        mut others: impl FnMut(&mut Harness, bool),
    ) {
        let before = harness
            .client(1)
            .video_frames_from(user(1), VideoSource::Screen);
        for round in 0..rounds {
            let key = round % 15 == 0;
            harness.show(0, VideoSource::Screen, &layers(&heavy(key)));
            others(harness, key);
            assert_eq!(bob_receives(harness), ON_HIGH, "round {round} of {rounds}");
        }
        let received = harness
            .client(1)
            .video_frames_from(user(1), VideoSource::Screen)
            - before;
        assert!(
            received >= u64::from(rounds) * 9 / 10,
            "{received} images received out of {rounds}"
        );
        assert_eq!(last_tag(harness, 1, 1, VideoSource::Screen), Some(b'H'));
    }

    #[test]
    fn an_absent_empty_or_zero_egress_cap_computes_no_level_and_counts_no_subscription() {
        let mut harness = capped_room(3, 1_000);
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::High);
        for value in [None, Some(""), Some("  "), Some("0")] {
            harness.engine.set_limits(SfuLimits {
                layer_kbps: None,
                egress_kbps: Some(1_000),
            });
            for round in 0..40u32 {
                harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
            }
            assert_eq!(egress_level(&harness), Some(1_000));
            assert!(!shares_nothing(&harness));

            let limits = crate::sfu::parse_limits(None, value).expect("no cap is a valid choice");
            harness.engine.set_limits(limits);
            assert!(
                shares_nothing(&harness),
                "{value:?}: the last level is dropped"
            );
            harness.watch(2, user(1), VideoSource::Screen, StreamQuality::High);
            assert!(
                shares_nothing(&harness),
                "{value:?}: a change of the room computes nothing"
            );
            let before = watched(&harness, 1, VideoSource::Screen)[2];
            harness.show(0, VideoSource::Screen, &layers(&heavy(true)));
            assert_eq!(watched(&harness, 1, VideoSource::Screen)[2], before + 1);
            assert_eq!(
                last_tag(&harness, 2, 1, VideoSource::Screen),
                Some(b'H'),
                "{value:?}: a new viewer gets the layer it asks for from the first image"
            );
            for round in 1..40u32 {
                harness.show(0, VideoSource::Screen, &layers(&heavy(round % 15 == 0)));
                assert!(shares_nothing(&harness), "{value:?}: round {round}");
            }
            for viewer in [2, 3] {
                assert_eq!(watch_status(&harness, viewer)[0].layer, Some(Layer::High));
            }
            harness.unwatch(2, user(1), VideoSource::Screen);
        }
    }

    #[test]
    fn without_an_egress_cap_a_viewer_gets_its_layer_back_as_soon_as_a_long_pause_ends() {
        for quality in [StreamQuality::Auto, StreamQuality::High] {
            let mut harness = sharing_room(2);
            bob_settles_on_high(&mut harness, |_, _| {});
            harness.watch(1, user(1), VideoSource::Screen, quality);
            bob_stays_on_high(&mut harness, 30, |_, _| {});
            let before = watch_status(&harness, 2)[0].frames;
            let paused = harness.now();
            for _ in 0..30 {
                harness.advance(Duration::from_millis(100));
            }
            assert!(harness.now().saturating_duration_since(paused) > FEED_TIMEOUT);
            assert_eq!(watch_status(&harness, 2)[0].frames, before);
            assert!(publishing_of(&harness, 1).layers.is_empty());

            harness.show(0, VideoSource::Screen, &layers(&heavy(true)));
            assert_eq!(
                bob_receives(&harness),
                ON_HIGH,
                "{quality:?}: the first image after the pause brings the layer back"
            );
            bob_stays_on_high(&mut harness, 120, |_, _| {});
            assert!(shares_nothing(&harness));
        }
    }

    #[test]
    fn without_an_egress_cap_the_layer_of_a_viewer_ignores_what_other_members_share_and_watch() {
        for channel in [LOBBY, STAGE] {
            let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
            for (id, place) in [
                (1, LOBBY),
                (2, LOBBY),
                (3, channel),
                (4, channel),
                (5, channel),
            ] {
                harness.join(user(id), place).expect("joins");
            }
            for index in 0..harness.len() {
                harness.renegotiate(index).expect("subscribes to everyone");
            }
            assert!(harness.connect(Duration::from_secs(10)));
            for index in [0usize, 2, 3, 4] {
                harness.set_flags(index, SHARING);
                harness
                    .publish(index, VideoSource::Screen, &SIMULCAST)
                    .expect("a screen in three layers");
            }
            let others = |harness: &mut Harness, key: bool| {
                for index in 2..5 {
                    harness.show(index, VideoSource::Screen, &layers(&heavy(key)));
                }
            };
            bob_settles_on_high(&mut harness, others);
            for (viewer, watched) in [(2, 4), (2, 5), (3, 3), (3, 5), (4, 3), (4, 4)] {
                harness.watch(
                    viewer,
                    user(watched),
                    VideoSource::Screen,
                    StreamQuality::High,
                );
            }
            bob_stays_on_high(&mut harness, 120, others);
            for viewer in 3..=5 {
                let watching = watch_status(&harness, viewer);
                assert_eq!(watching.len(), 2);
                assert!(
                    watching.iter().all(|watch| watch.frames > 0),
                    "{watching:?}"
                );
            }
            assert!(shares_nothing(&harness));
        }
    }

    #[test]
    fn without_an_egress_cap_the_layer_of_a_viewer_ignores_the_offers_of_absent_members() {
        let mut harness = sharing_room(2);
        bob_settles_on_high(&mut harness, |_, _| {});
        for id in 10..18u8 {
            offer_without_connecting(&mut harness, id);
        }
        bob_stays_on_high(&mut harness, 200, |_, _| {});
        let absent: Vec<SfuParticipantStatus> = harness
            .engine
            .status()
            .into_iter()
            .filter(|status| !status.connected)
            .collect();
        assert_eq!(absent.len(), 8);
        assert!(absent
            .iter()
            .all(|status| status.watching.len() == 1 && status.watching[0].frames == 0));
        assert!(shares_nothing(&harness));
    }

    #[test]
    fn without_an_egress_cap_the_layer_of_a_viewer_ignores_the_other_streams_of_the_room() {
        let mut harness = sharing_room(5);
        harness.set_flags(2, SHARING);
        harness
            .publish(2, VideoSource::Screen, &SIMULCAST)
            .expect("carol publishes three layers");
        let carol = |shown: usize| {
            move |harness: &mut Harness, key: bool| {
                let [low, mid, _] = heavy(key);
                let [_, _, high] = heavy(false);
                let frames = [low, mid, high];
                harness.show(2, VideoSource::Screen, &layers(&frames)[..shown]);
            }
        };
        bob_settles_on_high(&mut harness, carol(2));
        for viewer in [3, 4] {
            harness.watch(viewer, user(3), VideoSource::Screen, StreamQuality::High);
        }
        bob_stays_on_high(&mut harness, 30, carol(2));
        bob_stays_on_high(&mut harness, 200, carol(3));
        for viewer in [4, 5] {
            let watch = &watch_status(&harness, viewer)[0];
            assert!(watch.frames > 0, "{watch:?}");
            assert_eq!(watch.target, Some(Layer::High));
            assert_ne!(watch.layer, Some(Layer::High), "{watch:?}");
        }
        assert!(shares_nothing(&harness));
    }

    #[test]
    fn without_an_egress_cap_the_layer_of_a_viewer_ignores_the_links_of_the_other_viewers() {
        let mut harness = sharing_room(4);
        bob_settles_on_high(&mut harness, |_, _| {});
        for (viewer, quality) in [(2, StreamQuality::Auto), (3, StreamQuality::High)] {
            harness.degrade_towards(viewer, 2);
            harness.watch(viewer, user(1), VideoSource::Screen, quality);
        }
        let mut worst = 0;
        bob_stays_on_high(&mut harness, 300, |harness, _| {
            for status in &harness.engine.status()[2..] {
                worst = worst.max(status.loss_permille.unwrap_or_default());
            }
        });
        assert!(
            worst >= crate::simulcast::CONGESTED_LOSS_PERMILLE,
            "{worst}"
        );
        assert_eq!(watch_status(&harness, 3)[0].layer, Some(Layer::Low));
        assert_eq!(watch_status(&harness, 4)[0].layer, Some(Layer::High));
        assert!(
            harness.engine.status()[1]
                .loss_permille
                .is_some_and(|loss| loss < crate::simulcast::HEALTHY_LOSS_PERMILLE),
            "the link of bob is clean"
        );
        assert!(shares_nothing(&harness));
    }

    fn h264(key: bool) -> [Vec<u8>; 3] {
        [(b'L', 200), (b'M', 1_000), (b'H', 3_200)].map(|(tag, size)| {
            let mut frame = Vec::new();
            if key {
                frame.extend_from_slice(&[0, 0, 0, 1, 0x67, 0x42, 0xe0, 0x1f, 0x11]);
                frame.extend_from_slice(&[0, 0, 0, 1, 0x68, 0xce, 0x11, 0x22]);
                frame.extend_from_slice(&[0, 0, 0, 1, 0x65]);
            } else {
                frame.extend_from_slice(&[0, 0, 0, 1, 0x41]);
            }
            frame.resize(size, tag);
            frame
        })
    }

    #[test]
    fn without_an_egress_cap_the_layer_of_a_viewer_ignores_the_codecs_of_the_other_viewers() {
        const SWEEP_ROUNDS: u32 = 450;
        const UPGRADES_APART: Duration = Duration::from_secs(30);
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        let both = SfuCodecs {
            send: vec![VideoCodec::H264, VideoCodec::Vp8],
            receive: vec![VideoCodec::H264, VideoCodec::Vp8],
        };
        let only_vp8 = SfuCodecs {
            send: vec![VideoCodec::Vp8],
            receive: vec![VideoCodec::Vp8],
        };
        for (id, codecs) in [(1, both.clone()), (2, both), (3, only_vp8)] {
            harness
                .join_with(user(id), LOBBY, Some(codecs))
                .expect("joins");
        }
        for index in 0..harness.len() {
            harness.renegotiate(index).expect("subscribes to everyone");
        }
        assert!(harness.connect(Duration::from_secs(10)));
        harness.set_flags(0, SHARING);
        harness
            .publish(0, VideoSource::Screen, &SIMULCAST)
            .expect("alice publishes three layers");
        harness.watch(1, user(1), VideoSource::Screen, StreamQuality::Auto);
        harness.engine.take_codec_notices();

        let mut current = VideoCodec::H264;
        let mut reached = None;
        let mut upgrades: Vec<Instant> = Vec::new();
        let mut changes = 0usize;
        let mut received = 0u64;
        let mut round = 0u32;
        while reached.is_none_or(|at| round < at + 1_300) {
            if let Some(at) = reached {
                let phase = (round - at) % 60;
                if phase == 0 {
                    harness.watch(2, user(1), VideoSource::Screen, StreamQuality::Auto);
                } else if phase == 30 {
                    harness.unwatch(2, user(1), VideoSource::Screen);
                }
            }
            if round.is_multiple_of(SWEEP_ROUNDS) {
                let swept = harness.execute(SfuCommand::Codecs);
                assert!(matches!(&swept, SfuReply::Codecs { .. }), "{swept:?}");
                if let SfuReply::Codecs { notices, .. } = swept {
                    harness.engine.codec_notices.extend(notices);
                }
            }
            let mut key = round.is_multiple_of(15);
            for notice in harness.engine.take_codec_notices() {
                assert_eq!(notice.user_id, user(1));
                assert_ne!(notice.codec, current);
                if notice.codec == VideoCodec::H264 {
                    upgrades.push(harness.now());
                }
                current = notice.codec;
                harness.set_send_codec(0, current);
                changes += 1;
                key = true;
            }
            let frames = if current == VideoCodec::H264 {
                h264(key)
            } else {
                heavy(key)
            };
            harness.show(0, VideoSource::Screen, &layers(&frames));
            match reached {
                Some(at) => assert_eq!(
                    bob_receives(&harness),
                    ON_HIGH,
                    "round {} after {changes} codec changes",
                    round - at
                ),
                None if bob_receives(&harness) == ON_HIGH => {
                    reached = Some(round + 1);
                    received = harness
                        .client(1)
                        .video_frames_from(user(1), VideoSource::Screen);
                }
                None => assert!(round < 400, "bob never climbs to high"),
            }
            round += 1;
        }
        let received = harness
            .client(1)
            .video_frames_from(user(1), VideoSource::Screen)
            - received;
        assert!(received >= 1_300 * 9 / 10, "{received} images received");
        assert_eq!(tail_tag(&harness, 1, 1, VideoSource::Screen), Some(b'H'));
        assert!(shares_nothing(&harness));
        assert!(changes >= 4, "{changes}: the stream really changed codec");
        assert!(upgrades.len() >= 2, "{upgrades:?}");
        for pair in upgrades.windows(2) {
            assert!(
                pair[1].saturating_duration_since(pair[0]) >= UPGRADES_APART,
                "{upgrades:?}"
            );
        }
    }

    #[test]
    fn an_offer_with_too_many_codecs_is_refused() {
        let mut harness = Harness::new(SECRET, Instant::now(), WALL_MS);
        let mut sink = |_: SocketAddr, _: &[u8]| {};
        let reply = harness.engine.offer(
            OfferArgs {
                user_id: user(1),
                channel_id: LOBBY,
                token: Some(harness.token(user(1), LOBBY, 1)),
                session: None,
                sdp: "v=0".into(),
                subscriptions: Vec::new(),
                publications: Vec::new(),
                flags: MediaFlags::default(),
                codecs: Some(SfuCodecs {
                    send: vec![VideoCodec::Vp8; rcord_proto::voice::VIDEO_CODECS_MAX + 1],
                    receive: Vec::new(),
                }),
                encrypted: false,
            },
            harness.now(),
            WALL_MS,
            &mut sink,
        );
        assert_eq!(reply, error("too_many_codecs"));
    }
}
