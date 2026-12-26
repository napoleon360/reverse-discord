use crate::engine::{Engine, MediaFlags};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::voice::{
    SfuCodecs, SfuCommand, SfuPublication, SfuReply, SfuSubscription, StreamQuality, VideoCodec,
    VideoSource, VoiceTokenClaims,
};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{
    Direction, Frequency, KeyframeRequestKind, MediaKind, MediaTime, Mid, Rid, Simulcast,
    SimulcastLayer,
};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};

const OPUS_FRAME_TICKS: u64 = 960;
const VIDEO_FRAME_TICKS: u64 = 3_000;
const PUMP_LIMIT: usize = 100_000;
const STEP: Duration = Duration::from_millis(10);
const FRAME_DURATION: Duration = Duration::from_millis(20);
const VIDEO_FRAME_DURATION: Duration = Duration::from_millis(32);
const FRAME_STEPS: u32 = 4;
const LARGE_MEDIA_BYTES: usize = 900;
const RTCP_KINDS: std::ops::RangeInclusive<u8> = 64..=95;

#[derive(Clone, Debug)]
struct Outlet {
    mid: Mid,
    source: VideoSource,
    time: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Watch {
    user_id: UserId,
    source: VideoSource,
    quality: StreamQuality,
}

impl Watch {
    fn matches(&self, user_id: UserId, source: VideoSource) -> bool {
        self.user_id == user_id && self.source == source
    }
}

#[derive(Clone, Copy, Debug)]
struct VideoSlot {
    mid: Mid,
    watch: Option<Watch>,
}

struct Planned {
    offer: SdpPendingOffer,
    uplink: Mid,
    receivers: Vec<(Mid, UserId)>,
    outlets: Vec<Outlet>,
    slots: Vec<VideoSlot>,
    screen_audio: Option<Mid>,
    ears: Vec<(Mid, Option<UserId>)>,
}

pub struct SfuClient {
    rtc: Rtc,
    user_id: UserId,
    local: SocketAddr,
    uplink: Option<Mid>,
    receivers: Vec<(Mid, UserId)>,
    outlets: Vec<Outlet>,
    wanted_outlets: Vec<(VideoSource, Vec<String>)>,
    slots: Vec<VideoSlot>,
    wanted_watches: Vec<Watch>,
    screen_audio: Option<Mid>,
    wants_screen_audio: bool,
    screen_audio_time: u64,
    ears: Vec<(Mid, Option<UserId>)>,
    wanted_ears: Vec<UserId>,
    screen_audio_received: HashMap<UserId, u64>,
    pending: Option<Planned>,
    received: HashMap<UserId, u64>,
    last_payload: HashMap<UserId, Vec<u8>>,
    arrivals: Vec<(Mid, UserId, u64)>,
    video_received: HashMap<(UserId, VideoSource), u64>,
    video_last: HashMap<(UserId, VideoSource), Vec<u8>>,
    video_arrivals: Vec<(UserId, VideoSource, u64)>,
    keyframe_requests: HashMap<(VideoSource, Option<Rid>), u64>,
    full_requests: HashMap<VideoSource, u64>,
    connected: bool,
    next_timeout: Instant,
    rtp_time: u64,
    codecs: Option<SfuCodecs>,
    send_codec: VideoCodec,
}

fn str0m_codec(codec: VideoCodec) -> Codec {
    match codec {
        VideoCodec::Av1 => Codec::Av1,
        VideoCodec::Vp9 => Codec::Vp9,
        VideoCodec::H265 => Codec::H265,
        VideoCodec::H264 => Codec::H264,
        VideoCodec::Vp8 => Codec::Vp8,
    }
}

impl SfuClient {
    pub fn new(user_id: UserId, local: SocketAddr, now: Instant) -> Self {
        Self::build(user_id, local, now, None)
    }

    pub fn with_codecs(
        user_id: UserId,
        local: SocketAddr,
        now: Instant,
        codecs: SfuCodecs,
    ) -> Self {
        Self::build(user_id, local, now, Some(codecs))
    }

    fn build(user_id: UserId, local: SocketAddr, now: Instant, codecs: Option<SfuCodecs>) -> Self {
        let wanted = |codec: VideoCodec| {
            codecs.as_ref().map_or(codec == VideoCodec::Vp8, |codecs| {
                codecs.sends(codec) || codecs.receives(codec)
            })
        };
        let mut rtc = Rtc::builder()
            .clear_codecs()
            .enable_opus(true, false)
            .enable_av1(wanted(VideoCodec::Av1))
            .enable_vp9(wanted(VideoCodec::Vp9))
            .enable_h265(wanted(VideoCodec::H265))
            .enable_h264(wanted(VideoCodec::H264))
            .enable_vp8(wanted(VideoCodec::Vp8))
            .set_reordering_size_audio(0)
            .build(now);
        let send_codec = codecs
            .as_ref()
            .and_then(|codecs| {
                VideoCodec::PREFERENCE
                    .into_iter()
                    .find(|codec| codecs.sends(*codec))
            })
            .unwrap_or(VideoCodec::Vp8);
        if let Ok(candidate) = Candidate::host(local, "udp") {
            rtc.add_local_candidate(candidate);
        }
        Self {
            rtc,
            user_id,
            local,
            uplink: None,
            receivers: Vec::new(),
            outlets: Vec::new(),
            wanted_outlets: Vec::new(),
            slots: Vec::new(),
            wanted_watches: Vec::new(),
            screen_audio: None,
            wants_screen_audio: false,
            screen_audio_time: 0,
            ears: Vec::new(),
            wanted_ears: Vec::new(),
            screen_audio_received: HashMap::new(),
            pending: None,
            received: HashMap::new(),
            last_payload: HashMap::new(),
            arrivals: Vec::new(),
            video_received: HashMap::new(),
            video_last: HashMap::new(),
            video_arrivals: Vec::new(),
            keyframe_requests: HashMap::new(),
            full_requests: HashMap::new(),
            connected: false,
            next_timeout: now,
            rtp_time: 0,
            codecs,
            send_codec,
        }
    }

    pub fn codecs(&self) -> Option<SfuCodecs> {
        self.codecs.clone()
    }

    pub fn announce(&mut self, codecs: SfuCodecs) {
        self.codecs = Some(codecs);
    }

    pub fn send_codec(&self) -> VideoCodec {
        self.send_codec
    }

    pub fn set_send_codec(&mut self, codec: VideoCodec) {
        self.send_codec = codec;
    }

    pub fn user_id(&self) -> UserId {
        self.user_id
    }

    pub fn local(&self) -> SocketAddr {
        self.local
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    pub fn next_timeout(&self) -> Instant {
        self.next_timeout
    }

    pub fn frames_from(&self, user_id: UserId) -> u64 {
        self.received.get(&user_id).copied().unwrap_or(0)
    }

    pub fn frames_received(&self) -> u64 {
        self.received.values().sum()
    }

    pub fn last_payload_from(&self, user_id: UserId) -> Option<&[u8]> {
        self.last_payload.get(&user_id).map(Vec::as_slice)
    }

    pub fn video_frames_from(&self, user_id: UserId, source: VideoSource) -> u64 {
        self.video_received
            .get(&(user_id, source))
            .copied()
            .unwrap_or(0)
    }

    pub fn video_frames_received(&self) -> u64 {
        self.video_received.values().sum()
    }

    pub fn screen_audio_from(&self, user_id: UserId) -> u64 {
        self.screen_audio_received
            .get(&user_id)
            .copied()
            .unwrap_or(0)
    }

    pub fn last_video_from(&self, user_id: UserId, source: VideoSource) -> Option<&[u8]> {
        self.video_last.get(&(user_id, source)).map(Vec::as_slice)
    }

    pub fn video_timeline_of(&self, user_id: UserId, source: VideoSource) -> Vec<u64> {
        self.video_arrivals
            .iter()
            .filter(|(from, kind, _)| *from == user_id && *kind == source)
            .map(|(_, _, time)| *time)
            .collect()
    }

    pub fn full_intra_requests(&self, source: VideoSource) -> u64 {
        self.full_requests.get(&source).copied().unwrap_or(0)
    }

    pub fn keyframe_requests(&self, source: VideoSource, rid: Option<&str>) -> u64 {
        self.keyframe_requests
            .get(&(source, rid.map(Rid::from)))
            .copied()
            .unwrap_or(0)
    }

    pub fn timeline_of(&self, user_id: UserId) -> Vec<(UserId, u64)> {
        let Some(mid) = self
            .receivers
            .iter()
            .find(|(_, known)| *known == user_id)
            .map(|(mid, _)| *mid)
        else {
            return Vec::new();
        };
        self.arrivals
            .iter()
            .filter(|(arrived_on, _, _)| *arrived_on == mid)
            .map(|(_, source, time)| (*source, *time))
            .collect()
    }

    fn listed(
        receivers: &[(Mid, UserId)],
        slots: &[VideoSlot],
        ears: &[(Mid, Option<UserId>)],
    ) -> Vec<SfuSubscription> {
        let audio = receivers
            .iter()
            .map(|(mid, user_id)| SfuSubscription::audio(mid.to_string(), *user_id));
        let video = slots.iter().filter_map(|slot| {
            let watch = slot.watch?;
            Some(SfuSubscription::video(
                slot.mid.to_string(),
                watch.user_id,
                watch.source,
                watch.quality,
            ))
        });
        let heard = ears.iter().filter_map(|(mid, user_id)| {
            Some(SfuSubscription::screen_audio(mid.to_string(), (*user_id)?))
        });
        audio.chain(video).chain(heard).collect()
    }

    pub fn subscriptions(&self) -> Vec<SfuSubscription> {
        Self::listed(&self.receivers, &self.slots, &self.ears)
    }

    pub fn publications(&self) -> Vec<SfuPublication> {
        let (outlets, screen_audio) = match &self.pending {
            Some(planned) => (&planned.outlets, planned.screen_audio),
            None => (&self.outlets, self.screen_audio),
        };
        outlets
            .iter()
            .map(|outlet| SfuPublication::video(outlet.mid.to_string(), outlet.source, None))
            .chain(screen_audio.map(|mid| SfuPublication::screen_audio(mid.to_string())))
            .collect()
    }

    pub fn publish_screen_audio(&mut self) {
        self.wants_screen_audio = true;
    }

    pub fn hear_screen(&mut self, user_id: UserId) -> bool {
        if self.ears.iter().any(|(_, known)| *known == Some(user_id)) {
            return true;
        }
        if let Some(ear) = self.ears.iter_mut().find(|(_, known)| known.is_none()) {
            ear.1 = Some(user_id);
            return true;
        }
        if !self.wanted_ears.contains(&user_id) {
            self.wanted_ears.push(user_id);
        }
        false
    }

    pub fn unhear_screen(&mut self, user_id: UserId) -> bool {
        self.wanted_ears.retain(|known| *known != user_id);
        match self
            .ears
            .iter_mut()
            .find(|(_, known)| *known == Some(user_id))
        {
            Some(ear) => {
                ear.1 = None;
                true
            }
            None => false,
        }
    }

    pub fn reassign(&mut self, from: UserId, to: UserId) -> bool {
        if self.receivers.iter().any(|(_, known)| *known == to) {
            return false;
        }
        match self.receivers.iter_mut().find(|(_, known)| *known == from) {
            Some(receiver) => {
                receiver.1 = to;
                true
            }
            None => false,
        }
    }

    pub fn publish(&mut self, source: VideoSource, rids: &[&str]) {
        let known = self.outlets.iter().any(|outlet| outlet.source == source)
            || self
                .wanted_outlets
                .iter()
                .any(|(wanted, _)| *wanted == source);
        if !known {
            self.wanted_outlets
                .push((source, rids.iter().map(|rid| (*rid).to_owned()).collect()));
        }
    }

    pub fn watch(&mut self, user_id: UserId, source: VideoSource, quality: StreamQuality) -> bool {
        let watch = Watch {
            user_id,
            source,
            quality,
        };
        if let Some(slot) = self.slots.iter_mut().find(|slot| {
            slot.watch
                .is_some_and(|known| known.matches(user_id, source))
        }) {
            slot.watch = Some(watch);
            return true;
        }
        if let Some(slot) = self.slots.iter_mut().find(|slot| slot.watch.is_none()) {
            slot.watch = Some(watch);
            return true;
        }
        self.wanted_watches
            .retain(|known| !known.matches(user_id, source));
        self.wanted_watches.push(watch);
        false
    }

    pub fn unwatch(&mut self, user_id: UserId, source: VideoSource) -> bool {
        self.wanted_watches
            .retain(|known| !known.matches(user_id, source));
        match self.slots.iter_mut().find(|slot| {
            slot.watch
                .is_some_and(|known| known.matches(user_id, source))
        }) {
            Some(slot) => {
                slot.watch = None;
                true
            }
            None => false,
        }
    }

    pub fn offer(&mut self, sources: &[UserId]) -> Option<(String, Vec<SfuSubscription>)> {
        self.pending = None;
        let mut api = self.rtc.sdp_api();
        let uplink = match self.uplink {
            Some(mid) => mid,
            None => api.add_media(
                MediaKind::Audio,
                Direction::SendOnly,
                Some(self.user_id.as_u64().to_string()),
                None,
                None,
            ),
        };
        let mut planned = Vec::with_capacity(sources.len());
        for (mid, source) in &self.receivers {
            if sources.contains(source) {
                planned.push((*mid, *source));
            } else {
                api.stop_media(*mid);
            }
        }
        for source in sources {
            if *source == self.user_id || planned.iter().any(|(_, known)| known == source) {
                continue;
            }
            let mid = api.add_media(MediaKind::Audio, Direction::RecvOnly, None, None, None);
            planned.push((mid, *source));
        }
        let mut outlets = self.outlets.clone();
        for (source, rids) in &self.wanted_outlets {
            let simulcast = (!rids.is_empty()).then(|| {
                let mut simulcast = Simulcast::new();
                for rid in rids {
                    simulcast.add_send_layer(SimulcastLayer::new(rid));
                }
                simulcast
            });
            let mid = api.add_media(
                MediaKind::Video,
                Direction::SendOnly,
                Some(format!("{}-{source:?}", self.user_id.as_u64())),
                Some(format!("{source:?}")),
                simulcast,
            );
            outlets.push(Outlet {
                mid,
                source: *source,
                time: 0,
            });
        }
        let mut slots = self.slots.clone();
        for watch in &self.wanted_watches {
            let mid = api.add_media(MediaKind::Video, Direction::RecvOnly, None, None, None);
            slots.push(VideoSlot {
                mid,
                watch: Some(*watch),
            });
        }
        let screen_audio = match self.screen_audio {
            Some(mid) => Some(mid),
            None if self.wants_screen_audio => Some(api.add_media(
                MediaKind::Audio,
                Direction::SendOnly,
                Some(format!("{}-screen-audio", self.user_id.as_u64())),
                Some("screen-audio".to_owned()),
                None,
            )),
            None => None,
        };
        let mut ears = self.ears.clone();
        for user_id in &self.wanted_ears {
            let mid = api.add_media(MediaKind::Audio, Direction::RecvOnly, None, None, None);
            ears.push((mid, Some(*user_id)));
        }
        let (offer, pending) = api.apply()?;
        let subscriptions = Self::listed(&planned, &slots, &ears);
        self.pending = Some(Planned {
            offer: pending,
            uplink,
            receivers: planned,
            outlets,
            slots,
            screen_audio,
            ears,
        });
        Some((offer.to_sdp_string(), subscriptions))
    }

    pub fn accept(&mut self, answer: &str) -> bool {
        let (Some(planned), Ok(answer)) = (self.pending.take(), SdpAnswer::from_sdp_string(answer))
        else {
            return false;
        };
        if self
            .rtc
            .sdp_api()
            .accept_answer(planned.offer, answer)
            .is_err()
        {
            return false;
        }
        self.uplink = Some(planned.uplink);
        self.receivers = planned.receivers;
        self.outlets = planned.outlets;
        self.slots = planned.slots;
        self.screen_audio = planned.screen_audio;
        self.ears = planned.ears;
        self.wanted_outlets.clear();
        self.wanted_watches.clear();
        self.wanted_ears.clear();
        true
    }

    pub fn request_keyframe(&mut self, user_id: UserId, source: VideoSource) -> bool {
        let Some(mid) = self
            .slots
            .iter()
            .find(|slot| {
                slot.watch
                    .is_some_and(|watch| watch.matches(user_id, source))
            })
            .map(|slot| slot.mid)
        else {
            return false;
        };
        self.rtc.writer(mid).is_some_and(|mut writer| {
            writer
                .request_keyframe(None, KeyframeRequestKind::Pli)
                .is_ok()
        })
    }

    pub fn send_frame(&mut self, now: Instant, payload: &[u8]) -> bool {
        let Some(mid) = self.uplink else {
            return false;
        };
        let Some(writer) = self.rtc.writer(mid) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        let time = MediaTime::new(self.rtp_time, Frequency::FORTY_EIGHT_KHZ);
        self.rtp_time += OPUS_FRAME_TICKS;
        writer.write(pt, now, time, payload.to_vec()).is_ok()
    }

    pub fn send_screen_audio(&mut self, now: Instant, payload: &[u8]) -> bool {
        let Some(mid) = self.screen_audio else {
            return false;
        };
        let Some(writer) = self.rtc.writer(mid) else {
            return false;
        };
        let Some(pt) = writer.payload_params().next().map(|params| params.pt()) else {
            return false;
        };
        let time = MediaTime::new(self.screen_audio_time, Frequency::FORTY_EIGHT_KHZ);
        self.screen_audio_time += OPUS_FRAME_TICKS;
        writer.write(pt, now, time, payload.to_vec()).is_ok()
    }

    pub fn send_video(
        &mut self,
        now: Instant,
        source: VideoSource,
        layers: &[(Option<&str>, &[u8])],
    ) -> usize {
        let Some(outlet) = self
            .outlets
            .iter_mut()
            .find(|outlet| outlet.source == source)
        else {
            return 0;
        };
        let (mid, time) = (outlet.mid, outlet.time);
        outlet.time += VIDEO_FRAME_TICKS;
        let mut written = 0;
        for (rid, payload) in layers {
            let Some(writer) = self.rtc.writer(mid) else {
                return written;
            };
            let Some(pt) = writer
                .payload_params()
                .find(|params| params.spec().codec == str0m_codec(self.send_codec))
                .map(|params| params.pt())
            else {
                return written;
            };
            let writer = match rid {
                Some(rid) => writer.rid(Rid::from(*rid)),
                None => writer,
            };
            let time = MediaTime::new(time, Frequency::NINETY_KHZ);
            if writer.write(pt, now, time, payload.to_vec()).is_ok() {
                written += 1;
            }
        }
        written
    }

    pub fn handle(&mut self, now: Instant, source: SocketAddr, datagram: &[u8]) -> bool {
        let Ok(contents) = datagram.try_into() else {
            return false;
        };
        let input = Input::Receive(
            now,
            Receive {
                proto: Protocol::Udp,
                source,
                destination: self.local,
                contents,
            },
        );
        self.rtc.accepts(&input) && self.rtc.handle_input(input).is_ok()
    }

    pub fn timeout(&mut self, now: Instant) {
        let _ = self.rtc.handle_input(Input::Timeout(now));
    }

    pub fn drain(&mut self, out: &mut dyn FnMut(SocketAddr, &[u8])) -> Instant {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(at)) => {
                    self.next_timeout = at;
                    return at;
                }
                Ok(Output::Transmit(transmit)) => out(transmit.destination, &transmit.contents),
                Ok(Output::Event(Event::Connected)) => self.connected = true,
                Ok(Output::Event(Event::MediaData(data))) => {
                    let heard = self
                        .ears
                        .iter()
                        .find(|(mid, _)| *mid == data.mid)
                        .and_then(|(_, user_id)| *user_id);
                    if let Some(user_id) = heard {
                        *self.screen_audio_received.entry(user_id).or_insert(0) += 1;
                        continue;
                    }
                    let watched = self
                        .slots
                        .iter()
                        .find(|slot| slot.mid == data.mid)
                        .and_then(|slot| slot.watch);
                    if let Some(watch) = watched {
                        let key = (watch.user_id, watch.source);
                        *self.video_received.entry(key).or_insert(0) += 1;
                        self.video_last.insert(key, data.data.to_vec());
                        let time = data.time.rebase(Frequency::NINETY_KHZ).numer();
                        self.video_arrivals
                            .push((watch.user_id, watch.source, time));
                        continue;
                    }
                    let source = self
                        .receivers
                        .iter()
                        .find(|(mid, _)| *mid == data.mid)
                        .map(|(_, user_id)| *user_id);
                    if let Some(source) = source {
                        *self.received.entry(source).or_insert(0) += 1;
                        self.last_payload.insert(source, data.data.to_vec());
                        let time = data.time.rebase(Frequency::FORTY_EIGHT_KHZ).numer();
                        self.arrivals.push((data.mid, source, time));
                    }
                }
                Ok(Output::Event(Event::KeyframeRequest(request))) => {
                    let source = self
                        .outlets
                        .iter()
                        .find(|outlet| outlet.mid == request.mid)
                        .map(|outlet| outlet.source);
                    if let Some(source) = source {
                        *self
                            .keyframe_requests
                            .entry((source, request.rid))
                            .or_insert(0) += 1;
                        if request.kind == KeyframeRequestKind::Fir {
                            *self.full_requests.entry(source).or_insert(0) += 1;
                        }
                    }
                }
                Ok(Output::Event(_)) => {}
                Err(_) => return self.next_timeout,
            }
        }
    }
}

pub fn voice_token(
    secret: &str,
    user_id: UserId,
    channel_id: ChannelId,
    ssrc: u32,
    exp: u64,
) -> String {
    VoiceTokenClaims {
        user_id,
        guild_id: Some(GuildId::from_u64(1)),
        channel_id,
        exp,
        ssrc,
    }
    .encode_signed(secret)
}

struct Member {
    client: SfuClient,
    channel_id: ChannelId,
    session: Option<String>,
    flags: MediaFlags,
}

pub struct Harness {
    pub engine: Engine,
    secret: String,
    members: Vec<Member>,
    queue: VecDeque<(SocketAddr, SocketAddr, Vec<u8>)>,
    now: Instant,
    wall_ms: u64,
    next_ssrc: u32,
    engine_busy: Duration,
    dropping: Option<(SocketAddr, u32)>,
    lossy: Vec<(SocketAddr, u32, u32)>,
    feeds: Vec<(ChannelId, UserId)>,
    encrypted: bool,
}

impl Harness {
    pub fn new(secret: &str, now: Instant, wall_ms: u64) -> Self {
        let candidate = SocketAddr::from(([10, 0, 0, 254], 50_000));
        Self {
            engine: Engine::new(secret, candidate),
            secret: secret.to_owned(),
            members: Vec::new(),
            queue: VecDeque::new(),
            now,
            wall_ms,
            next_ssrc: 1,
            engine_busy: Duration::ZERO,
            dropping: None,
            lossy: Vec::new(),
            feeds: Vec::new(),
            encrypted: false,
        }
    }

    pub fn encrypt(&mut self) {
        self.encrypted = true;
    }

    pub fn open_feed(
        &mut self,
        user_id: UserId,
        channel_id: ChannelId,
        mute: bool,
    ) -> Result<u64, &'static str> {
        let opened = self.engine.open_feed(user_id, channel_id, mute, self.now);
        if opened.is_ok() {
            self.feeds.retain(|(_, known)| *known != user_id);
            self.feeds.push((channel_id, user_id));
        }
        opened
    }

    pub fn inject(&mut self, feed: u64, payload: &[u8]) -> bool {
        let queue = &mut self.queue;
        let candidate = self.engine.candidate();
        let sent = self
            .engine
            .inject(feed, payload, self.now, &mut |destination, bytes| {
                queue.push_back((candidate, destination, bytes.to_vec()))
            });
        for _ in 0..FRAME_STEPS {
            self.advance(FRAME_DURATION / FRAME_STEPS);
        }
        sent
    }

    pub fn speak_measured(&mut self, index: usize, payload: &[u8]) -> Duration {
        self.engine_busy = Duration::ZERO;
        self.speak(index, payload);
        self.engine_busy
    }

    pub fn now(&self) -> Instant {
        self.now
    }

    pub fn wall_ms(&self) -> u64 {
        self.wall_ms
    }

    pub fn client(&self, index: usize) -> &SfuClient {
        &self.members[index].client
    }

    pub fn client_mut(&mut self, index: usize) -> &mut SfuClient {
        &mut self.members[index].client
    }

    pub fn session(&self, index: usize) -> Option<&str> {
        self.members[index].session.as_deref()
    }

    pub fn len(&self) -> usize {
        self.members.len()
    }

    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    pub fn token(&self, user_id: UserId, channel_id: ChannelId, ssrc: u32) -> String {
        voice_token(
            &self.secret,
            user_id,
            channel_id,
            ssrc,
            self.wall_ms / 1000 + 120,
        )
    }

    pub fn degrade_towards(&mut self, index: usize, every: u32) {
        let local = self.members[index].client.local;
        self.lossy.retain(|(target, _, _)| *target != local);
        if every > 0 {
            self.lossy.push((local, every, 0));
        }
    }

    pub fn drop_once_towards(&mut self, index: usize, skipped: u32) {
        let local = self.members[index].client.local;
        self.dropping = Some((local, skipped));
    }

    fn sources(&self, channel_id: ChannelId, except: UserId) -> Vec<UserId> {
        self.members
            .iter()
            .filter(|member| member.channel_id == channel_id && member.client.user_id != except)
            .map(|member| member.client.user_id)
            .chain(
                self.feeds
                    .iter()
                    .filter(|(channel, user_id)| *channel == channel_id && *user_id != except)
                    .map(|(_, user_id)| *user_id),
            )
            .collect()
    }

    pub fn add(&mut self, user_id: UserId, channel_id: ChannelId) -> usize {
        self.add_with(user_id, channel_id, None)
    }

    pub fn add_with(
        &mut self,
        user_id: UserId,
        channel_id: ChannelId,
        codecs: Option<SfuCodecs>,
    ) -> usize {
        let index = self.members.len();
        let octet = u8::try_from(index % 250).unwrap_or(0);
        let local = SocketAddr::from(([10, 0, 1, octet], 40_000));
        let client = match codecs {
            Some(codecs) => SfuClient::with_codecs(user_id, local, self.now, codecs),
            None => SfuClient::new(user_id, local, self.now),
        };
        self.members.push(Member {
            client,
            channel_id,
            session: None,
            flags: MediaFlags::default(),
        });
        index
    }

    pub fn execute(&mut self, command: SfuCommand) -> SfuReply {
        let queue = &mut self.queue;
        let candidate = self.engine.candidate();
        self.engine.execute(
            command,
            self.now,
            self.wall_ms,
            &mut |destination, payload| queue.push_back((candidate, destination, payload.to_vec())),
        )
    }

    pub fn set_flags(&mut self, index: usize, flags: MediaFlags) -> SfuReply {
        let member = &self.members[index];
        let command = SfuCommand::State {
            user_id: member.client.user_id,
            channel_id: member.channel_id,
            mute: flags.mute,
            deaf: flags.deaf,
            stream: flags.stream,
            video: flags.video,
            whisper_targets: flags.whisper_targets.clone(),
            silenced: flags.silenced,
        };
        self.members[index].flags = flags;
        self.execute(command)
    }

    pub fn offer_with(
        &mut self,
        index: usize,
        token: Option<String>,
        session: Option<String>,
        sources: &[UserId],
    ) -> SfuReply {
        let channel_id = self.members[index].channel_id;
        let user_id = self.members[index].client.user_id;
        let flags = self.members[index].flags.clone();
        let Some((sdp, subscriptions)) = self.members[index].client.offer(sources) else {
            return SfuReply::Error {
                reason: "no_offer".into(),
            };
        };
        let publications = self.members[index].client.publications();
        let reply = self.execute(SfuCommand::Offer {
            user_id,
            channel_id,
            token,
            session,
            sdp,
            subscriptions,
            publications,
            mute: flags.mute,
            deaf: flags.deaf,
            stream: flags.stream,
            video: flags.video,
            whisper_targets: flags.whisper_targets,
            silenced: flags.silenced,
            codecs: self.members[index].client.codecs(),
            encrypted: self.encrypted,
        });
        if let SfuReply::Answer { session, sdp } = &reply {
            if self.members[index].client.accept(sdp) {
                self.members[index].session = Some(session.clone());
            }
        }
        reply
    }

    pub fn join(&mut self, user_id: UserId, channel_id: ChannelId) -> Result<usize, String> {
        self.join_with(user_id, channel_id, None)
    }

    pub fn set_send_codec(&mut self, index: usize, codec: VideoCodec) {
        self.members[index].client.set_send_codec(codec);
    }

    pub fn join_with(
        &mut self,
        user_id: UserId,
        channel_id: ChannelId,
        codecs: Option<SfuCodecs>,
    ) -> Result<usize, String> {
        let index = self.add_with(user_id, channel_id, codecs);
        let ssrc = self.next_ssrc;
        self.next_ssrc += 1;
        let token = self.token(user_id, channel_id, ssrc);
        let sources = self.sources(channel_id, user_id);
        match self.offer_with(index, Some(token), None, &sources) {
            SfuReply::Answer { .. } => Ok(index),
            SfuReply::Error { reason } => Err(reason),
            other => Err(format!("{other:?}")),
        }
    }

    pub fn renegotiate(&mut self, index: usize) -> Result<(), String> {
        let channel_id = self.members[index].channel_id;
        let user_id = self.members[index].client.user_id;
        let sources = self.sources(channel_id, user_id);
        let session = self.members[index].session.clone();
        if self.members[index].client.offer(&sources).is_none() {
            return Ok(());
        }
        match self.offer_with(index, None, session, &sources) {
            SfuReply::Answer { .. } => Ok(()),
            SfuReply::Error { reason } => Err(reason),
            other => Err(format!("{other:?}")),
        }
    }

    pub fn publish(
        &mut self,
        index: usize,
        source: VideoSource,
        rids: &[&str],
    ) -> Result<(), String> {
        self.members[index].client.publish(source, rids);
        self.renegotiate(index)?;
        self.advance(STEP * 5);
        Ok(())
    }

    fn resubscribe(&mut self, index: usize) -> SfuReply {
        let member = &self.members[index];
        let command = SfuCommand::Subscribe {
            user_id: member.client.user_id,
            channel_id: member.channel_id,
            session: member.session.clone().unwrap_or_default(),
            subscriptions: member.client.subscriptions(),
        };
        let reply = self.execute(command);
        self.pump();
        reply
    }

    pub fn watch(
        &mut self,
        index: usize,
        user_id: UserId,
        source: VideoSource,
        quality: StreamQuality,
    ) -> SfuReply {
        if self.members[index].client.watch(user_id, source, quality) {
            return self.resubscribe(index);
        }
        match self.renegotiate(index) {
            Ok(()) => {
                self.advance(STEP * 5);
                SfuReply::Done { applied: true }
            }
            Err(reason) => SfuReply::Error { reason },
        }
    }

    pub fn publish_screen_audio(&mut self, index: usize) -> Result<(), String> {
        self.members[index].client.publish_screen_audio();
        self.renegotiate(index)?;
        self.advance(STEP * 5);
        Ok(())
    }

    pub fn hear_screen(&mut self, index: usize, user_id: UserId) -> SfuReply {
        if self.members[index].client.hear_screen(user_id) {
            return self.resubscribe(index);
        }
        match self.renegotiate(index) {
            Ok(()) => {
                self.advance(STEP * 5);
                SfuReply::Done { applied: true }
            }
            Err(reason) => SfuReply::Error { reason },
        }
    }

    pub fn unhear_screen(&mut self, index: usize, user_id: UserId) -> SfuReply {
        if !self.members[index].client.unhear_screen(user_id) {
            return SfuReply::Done { applied: false };
        }
        self.resubscribe(index)
    }

    pub fn play_screen_audio(&mut self, index: usize, payload: &[u8]) -> bool {
        let now = self.now;
        let sent = self.members[index].client.send_screen_audio(now, payload);
        for _ in 0..FRAME_STEPS {
            self.advance(FRAME_DURATION / FRAME_STEPS);
        }
        sent
    }

    pub fn ask_keyframe(&mut self, index: usize, user_id: UserId, source: VideoSource) -> bool {
        let asked = self.members[index].client.request_keyframe(user_id, source);
        self.advance(STEP);
        asked
    }

    pub fn unwatch(&mut self, index: usize, user_id: UserId, source: VideoSource) -> SfuReply {
        if !self.members[index].client.unwatch(user_id, source) {
            return SfuReply::Done { applied: false };
        }
        self.resubscribe(index)
    }

    pub fn reassign(&mut self, index: usize, from: UserId, to: UserId) -> SfuReply {
        if !self.members[index].client.reassign(from, to) {
            return SfuReply::Error {
                reason: "unknown_subscription".into(),
            };
        }
        let member = &self.members[index];
        let command = SfuCommand::Subscribe {
            user_id: member.client.user_id,
            channel_id: member.channel_id,
            session: member.session.clone().unwrap_or_default(),
            subscriptions: member.client.subscriptions(),
        };
        self.execute(command)
    }

    pub fn leave(&mut self, index: usize) -> SfuReply {
        let member = &mut self.members[index];
        let command = SfuCommand::Disconnect {
            user_id: member.client.user_id,
            channel_id: Some(member.channel_id),
            session: None,
        };
        member.channel_id = ChannelId::from_u64(0);
        self.execute(command)
    }

    fn dropped(&mut self, destination: SocketAddr, datagram: &[u8]) -> bool {
        let media = datagram.len() > LARGE_MEDIA_BYTES
            && datagram.first().is_some_and(|first| first >> 6 == 2)
            && datagram
                .get(1)
                .is_some_and(|kind| !(RTCP_KINDS).contains(&(kind & 0x7F)));
        let rtp = datagram.first().is_some_and(|first| first >> 6 == 2)
            && datagram
                .get(1)
                .is_some_and(|kind| !(RTCP_KINDS).contains(&(kind & 0x7F)));
        if rtp {
            if let Some((_, every, seen)) = self
                .lossy
                .iter_mut()
                .find(|(target, _, _)| *target == destination)
            {
                *seen = seen.wrapping_add(1);
                if *seen % *every == 0 {
                    return true;
                }
            }
        }
        let Some((target, skipped)) = self.dropping.as_mut() else {
            return false;
        };
        if *target != destination || !media {
            return false;
        }
        if *skipped > 0 {
            *skipped -= 1;
            return false;
        }
        self.dropping = None;
        true
    }

    pub fn pump(&mut self) {
        let candidate = self.engine.candidate();
        for _ in 0..PUMP_LIMIT {
            let mut moved = false;
            for member in &mut self.members {
                if member.client.next_timeout <= self.now {
                    member.client.timeout(self.now);
                }
                let local = member.client.local;
                let queue = &mut self.queue;
                member.client.drain(&mut |destination, payload| {
                    queue.push_back((local, destination, payload.to_vec()))
                });
            }
            if self.engine.next_deadline(self.now) <= self.now {
                let queue = &mut self.queue;
                let started = Instant::now();
                self.engine.tick(self.now, &mut |destination, payload| {
                    queue.push_back((candidate, destination, payload.to_vec()))
                });
                self.engine_busy += started.elapsed();
            }
            while let Some((source, destination, payload)) = self.queue.pop_front() {
                moved = true;
                if destination == candidate {
                    let queue = &mut self.queue;
                    let started = Instant::now();
                    self.engine
                        .receive(self.now, source, &payload, &mut |to, bytes| {
                            queue.push_back((candidate, to, bytes.to_vec()))
                        });
                    self.engine_busy += started.elapsed();
                } else if self.dropped(destination, &payload) {
                    continue;
                } else if let Some(member) = self
                    .members
                    .iter_mut()
                    .find(|member| member.client.local == destination)
                {
                    member.client.handle(self.now, source, &payload);
                }
            }
            if !moved {
                return;
            }
        }
    }

    pub fn advance(&mut self, by: Duration) {
        self.now += by;
        self.wall_ms += u64::try_from(by.as_millis()).unwrap_or(u64::MAX);
        for member in &mut self.members {
            if member.client.next_timeout <= self.now {
                member.client.timeout(self.now);
            }
        }
        let queue = &mut self.queue;
        let candidate = self.engine.candidate();
        let started = Instant::now();
        self.engine.tick(self.now, &mut |destination, payload| {
            queue.push_back((candidate, destination, payload.to_vec()))
        });
        self.engine_busy += started.elapsed();
        self.pump();
    }

    pub fn connect(&mut self, within: Duration) -> bool {
        self.pump();
        let deadline = self.now + within;
        while self.now < deadline {
            if self.members.iter().all(|member| member.client.connected) {
                self.advance(STEP * 5);
                return true;
            }
            self.advance(STEP);
        }
        self.members.iter().all(|member| member.client.connected)
    }

    pub fn speak(&mut self, index: usize, payload: &[u8]) -> bool {
        let now = self.now;
        let sent = self.members[index].client.send_frame(now, payload);
        for _ in 0..FRAME_STEPS {
            self.advance(FRAME_DURATION / FRAME_STEPS);
        }
        sent
    }

    pub fn show(
        &mut self,
        index: usize,
        source: VideoSource,
        layers: &[(Option<&str>, &[u8])],
    ) -> usize {
        let now = self.now;
        let sent = self.members[index].client.send_video(now, source, layers);
        for _ in 0..FRAME_STEPS {
            self.advance(VIDEO_FRAME_DURATION / FRAME_STEPS);
        }
        sent
    }
}
