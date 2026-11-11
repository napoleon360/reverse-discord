use crate::engine::Engine;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::voice::{SfuCommand, SfuReply, SfuSubscription, VoiceTokenClaims};
use std::collections::{HashMap, VecDeque};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc};

const OPUS_FRAME_TICKS: u64 = 960;
const PUMP_LIMIT: usize = 100_000;
const STEP: Duration = Duration::from_millis(10);
const FRAME_DURATION: Duration = Duration::from_millis(20);
const FRAME_STEPS: u32 = 4;

struct Planned {
    offer: SdpPendingOffer,
    uplink: Mid,
    receivers: Vec<(Mid, UserId)>,
}

pub struct SfuClient {
    rtc: Rtc,
    user_id: UserId,
    local: SocketAddr,
    uplink: Option<Mid>,
    receivers: Vec<(Mid, UserId)>,
    pending: Option<Planned>,
    received: HashMap<UserId, u64>,
    last_payload: HashMap<UserId, Vec<u8>>,
    arrivals: Vec<(Mid, UserId, u64)>,
    connected: bool,
    next_timeout: Instant,
    rtp_time: u64,
}

impl SfuClient {
    pub fn new(user_id: UserId, local: SocketAddr, now: Instant) -> Self {
        let mut rtc = Rtc::builder()
            .clear_codecs()
            .enable_opus(true, false)
            .set_reordering_size_audio(0)
            .build(now);
        if let Ok(candidate) = Candidate::host(local, "udp") {
            rtc.add_local_candidate(candidate);
        }
        Self {
            rtc,
            user_id,
            local,
            uplink: None,
            receivers: Vec::new(),
            pending: None,
            received: HashMap::new(),
            last_payload: HashMap::new(),
            arrivals: Vec::new(),
            connected: false,
            next_timeout: now,
            rtp_time: 0,
        }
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

    pub fn subscriptions(&self) -> Vec<SfuSubscription> {
        self.receivers
            .iter()
            .map(|(mid, user_id)| SfuSubscription {
                mid: mid.to_string(),
                user_id: *user_id,
            })
            .collect()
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
        let (offer, pending) = api.apply()?;
        let subscriptions = planned
            .iter()
            .map(|(mid, user_id)| SfuSubscription {
                mid: mid.to_string(),
                user_id: *user_id,
            })
            .collect();
        self.pending = Some(Planned {
            offer: pending,
            uplink,
            receivers: planned,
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
        true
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
        guild_id: GuildId::from_u64(1),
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
        }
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

    fn sources(&self, channel_id: ChannelId, except: UserId) -> Vec<UserId> {
        self.members
            .iter()
            .filter(|member| member.channel_id == channel_id && member.client.user_id != except)
            .map(|member| member.client.user_id)
            .collect()
    }

    pub fn add(&mut self, user_id: UserId, channel_id: ChannelId) -> usize {
        let index = self.members.len();
        let octet = u8::try_from(index % 250).unwrap_or(0);
        let local = SocketAddr::from(([10, 0, 1, octet], 40_000));
        self.members.push(Member {
            client: SfuClient::new(user_id, local, self.now),
            channel_id,
            session: None,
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

    pub fn offer_with(
        &mut self,
        index: usize,
        token: Option<String>,
        session: Option<String>,
        sources: &[UserId],
    ) -> SfuReply {
        let channel_id = self.members[index].channel_id;
        let user_id = self.members[index].client.user_id;
        let Some((sdp, subscriptions)) = self.members[index].client.offer(sources) else {
            return SfuReply::Error {
                reason: "no_offer".into(),
            };
        };
        let reply = self.execute(SfuCommand::Offer {
            user_id,
            channel_id,
            token,
            session,
            sdp,
            subscriptions,
            mute: false,
            deaf: false,
        });
        if let SfuReply::Answer { session, sdp } = &reply {
            if self.members[index].client.accept(sdp) {
                self.members[index].session = Some(session.clone());
            }
        }
        reply
    }

    pub fn join(&mut self, user_id: UserId, channel_id: ChannelId) -> Result<usize, String> {
        let index = self.add(user_id, channel_id);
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

    pub fn reassign(&mut self, index: usize, from: UserId, to: UserId) -> SfuReply {
        let member = &mut self.members[index];
        if !member.client.reassign(from, to) {
            return SfuReply::Error {
                reason: "unknown_subscription".into(),
            };
        }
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
        };
        member.channel_id = ChannelId::from_u64(0);
        self.execute(command)
    }

    pub fn pump(&mut self) {
        let candidate = self.engine.candidate();
        for _ in 0..PUMP_LIMIT {
            let mut moved = false;
            for member in &mut self.members {
                let local = member.client.local;
                let queue = &mut self.queue;
                member.client.drain(&mut |destination, payload| {
                    queue.push_back((local, destination, payload.to_vec()))
                });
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
}
