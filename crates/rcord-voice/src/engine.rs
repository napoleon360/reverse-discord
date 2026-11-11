use crate::rtp_router::RtpRouter;
use crate::signaling::{SessionKey, TokenValidator};
use crate::stats::{RoomStats, StreamStats};
use crate::twcc::Downlink;
use rcord_proto::ids::{ChannelId, UserId};
use rcord_proto::voice::{
    SfuCommand, SfuParticipantStatus, SfuReply, SfuSubscription, SFU_MID_MAX_BYTES,
    SFU_SDP_MAX_BYTES, SFU_SUBSCRIPTIONS_MAX,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use str0m::change::SdpOffer;
use str0m::media::{Direction, Frequency, MediaData, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::stats::PeerStats;
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc};
use tracing::{debug, info};

pub const MAX_PARTICIPANTS_PER_ROOM: usize = SFU_SUBSCRIPTIONS_MAX;
pub const CONNECT_DEADLINE: Duration = Duration::from_secs(30);
pub const DISCONNECT_GRACE: Duration = Duration::from_secs(10);

const OPUS_CLOCK_RATE: u32 = 48_000;
const OPUS_FRAME_TICKS: u64 = 960;
const STATS_INTERVAL: Duration = Duration::from_secs(1);
const IDLE_WAKE: Duration = Duration::from_millis(250);
const SETTLE_ROUNDS: usize = 4;

pub type Slot = u32;

struct Outbound {
    mid: Mid,
    user_id: UserId,
    source: Option<Slot>,
    offset: i64,
    last_out: Option<u64>,
}

impl Outbound {
    fn new(mid: Mid, user_id: UserId) -> Self {
        Self {
            mid,
            user_id,
            source: None,
            offset: 0,
            last_out: None,
        }
    }

    fn rebase(&mut self, source: Slot, ticks: u64) -> u64 {
        if self.source != Some(source) {
            self.offset = match self.last_out {
                Some(last) => {
                    let target = i128::from(last.saturating_add(OPUS_FRAME_TICKS));
                    i64::try_from(target - i128::from(ticks)).unwrap_or(0)
                }
                None => 0,
            };
            self.source = Some(source);
        }
        let out = ticks.saturating_add_signed(self.offset);
        self.last_out = Some(out);
        out
    }
}

struct Participant {
    user_id: UserId,
    channel_id: ChannelId,
    route_key: u32,
    session: SessionKey,
    rtc: Rtc,
    mute: bool,
    deaf: bool,
    outbound: Vec<Outbound>,
    uplink: StreamStats,
    last_seq: Option<u16>,
    downlink: Downlink,
    frames_in: u64,
    frames_out: u64,
    frames_dropped: u64,
    reported_out: u64,
    rtt_ms: Option<u32>,
    created_at: Instant,
    connected: bool,
    disconnected_at: Option<Instant>,
    next_timeout: Instant,
}

impl Participant {
    fn status(&self) -> SfuParticipantStatus {
        SfuParticipantStatus {
            user_id: self.user_id,
            channel_id: self.channel_id,
            connected: self.connected,
            mute: self.mute,
            deaf: self.deaf,
            frames_in: self.frames_in,
            frames_out: self.frames_out,
            frames_dropped: self.frames_dropped,
            downlink_kbps: self.downlink.estimate_kbps(),
            rtt_ms: self.rtt_ms,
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
            let mid = Mid::from(subscription.mid.as_str());
            let sendable = self.rtc.media(mid).is_some_and(|media| {
                media.kind() == MediaKind::Audio
                    && matches!(media.direction(), Direction::SendOnly | Direction::SendRecv)
            });
            let duplicate = next
                .iter()
                .any(|known: &Outbound| known.mid == mid || known.user_id == subscription.user_id);
            if !sendable || duplicate {
                continue;
            }
            let previous = self.outbound.iter().position(|known| known.mid == mid);
            match previous {
                Some(position) => {
                    let mut kept = self.outbound.swap_remove(position);
                    kept.user_id = subscription.user_id;
                    next.push(kept);
                }
                None => next.push(Outbound::new(mid, subscription.user_id)),
            }
        }
        self.outbound = next;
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
        let total = self.frames_out.saturating_sub(self.reported_out);
        self.reported_out = self.frames_out;
        let total = u32::try_from(total).unwrap_or(u32::MAX);
        let fraction = f64::from(stats.egress_loss_fraction.unwrap_or(0.0).clamp(0.0, 1.0));
        let lost = (fraction * f64::from(total)).round() as u32;
        self.downlink
            .on_receiver_report(lost, total, self.rtt_ms, now_ms);
    }
}

pub struct OfferArgs {
    pub user_id: UserId,
    pub channel_id: ChannelId,
    pub token: Option<String>,
    pub session: Option<String>,
    pub sdp: String,
    pub subscriptions: Vec<SfuSubscription>,
    pub mute: bool,
    pub deaf: bool,
}

pub struct Engine {
    validator: TokenValidator,
    candidate: SocketAddr,
    epoch: Instant,
    next_slot: Slot,
    participants: HashMap<Slot, Participant>,
    by_user: HashMap<UserId, Slot>,
    by_addr: HashMap<SocketAddr, Slot>,
    router: RtpRouter<Slot>,
    rooms: HashMap<ChannelId, RoomStats>,
    pending: Vec<(Slot, MediaData)>,
    forwarding: Vec<(Slot, MediaData)>,
    scratch: Vec<Slot>,
    due: Vec<Slot>,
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
        Self {
            validator: TokenValidator::new(secret),
            candidate,
            epoch: Instant::now(),
            next_slot: 1,
            participants: HashMap::new(),
            by_user: HashMap::new(),
            by_addr: HashMap::new(),
            router: RtpRouter::new(),
            rooms: HashMap::new(),
            pending: Vec::new(),
            forwarding: Vec::new(),
            scratch: Vec::new(),
            due: Vec::new(),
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
    }

    pub fn room_stats(&self, channel_id: ChannelId) -> Option<&RoomStats> {
        self.rooms.get(&channel_id)
    }

    pub fn routes(&self) -> usize {
        self.router.len()
    }

    pub fn status(&self) -> Vec<SfuParticipantStatus> {
        let mut listed: Vec<SfuParticipantStatus> = self
            .participants
            .values()
            .map(Participant::status)
            .collect();
        listed.sort_unstable_by_key(|status| status.user_id);
        listed
    }

    fn millis(&self, now: Instant) -> u64 {
        u64::try_from(now.saturating_duration_since(self.epoch).as_millis()).unwrap_or(u64::MAX)
    }

    pub fn execute(
        &mut self,
        command: SfuCommand,
        now: Instant,
        wall_ms: u64,
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> SfuReply {
        match command {
            SfuCommand::Offer {
                user_id,
                channel_id,
                token,
                session,
                sdp,
                subscriptions,
                mute,
                deaf,
            } => self.offer(
                OfferArgs {
                    user_id,
                    channel_id,
                    token,
                    session,
                    sdp,
                    subscriptions,
                    mute,
                    deaf,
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
                    applied: self.resubscribe(user_id, channel_id, &session, &subscriptions),
                }
            }
            SfuCommand::State {
                user_id,
                channel_id,
                mute,
                deaf,
            } => SfuReply::Done {
                applied: self.set_state(user_id, channel_id, mute, deaf),
            },
            SfuCommand::Disconnect {
                user_id,
                channel_id,
            } => SfuReply::Done {
                applied: self.disconnect(user_id, channel_id),
            },
            SfuCommand::Status => SfuReply::Status {
                participants: self.status(),
            },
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
            .count();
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
            mute: args.mute,
            deaf: args.deaf,
            outbound: Vec::new(),
            uplink: StreamStats::default(),
            last_seq: None,
            downlink: Downlink::default(),
            frames_in: 0,
            frames_out: 0,
            frames_dropped: 0,
            reported_out: 0,
            rtt_ms: None,
            created_at: now,
            connected: false,
            disconnected_at: None,
            next_timeout: now,
        };
        participant.subscribe(&args.subscriptions);
        self.participants.insert(slot, participant);
        self.by_user.insert(args.user_id, slot);
        self.rooms.entry(args.channel_id).or_default();
        self.recompute(args.channel_id);
        self.settle(slot, now, out);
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
        participant.mute = args.mute;
        participant.deaf = args.deaf;
        let reply = SfuReply::Answer {
            session: participant.session.as_str().to_owned(),
            sdp: answer.to_sdp_string(),
        };
        self.recompute(args.channel_id);
        self.settle(slot, now, out);
        self.flush(now, out);
        reply
    }

    pub fn resubscribe(
        &mut self,
        user_id: UserId,
        channel_id: ChannelId,
        session: &str,
        subscriptions: &[SfuSubscription],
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
        true
    }

    pub fn set_state(
        &mut self,
        user_id: UserId,
        channel_id: ChannelId,
        mute: bool,
        deaf: bool,
    ) -> bool {
        let Some(slot) = self.by_user.get(&user_id).copied() else {
            return false;
        };
        let Some(participant) = self.participants.get_mut(&slot) else {
            return false;
        };
        if participant.channel_id != channel_id {
            return false;
        }
        participant.mute = mute;
        participant.deaf = deaf;
        self.recompute(channel_id);
        true
    }

    pub fn disconnect(&mut self, user_id: UserId, channel_id: Option<ChannelId>) -> bool {
        let Some(slot) = self.by_user.get(&user_id).copied() else {
            return false;
        };
        let matches = self.participants.get(&slot).is_some_and(|participant| {
            channel_id.is_none_or(|channel| participant.channel_id == channel)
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
        self.router.remove_ssrc(participant.route_key);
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
        let members: Vec<(Slot, u32, bool, bool)> = self
            .participants
            .iter()
            .filter(|(_, participant)| participant.channel_id == channel_id)
            .map(|(slot, participant)| {
                (
                    *slot,
                    participant.route_key,
                    participant.mute,
                    participant.deaf,
                )
            })
            .collect();
        for (slot, key, mute, _) in &members {
            if *mute {
                self.router.remove_ssrc(*key);
                continue;
            }
            let mut recipients: Vec<Slot> = members
                .iter()
                .filter(|(other, _, _, deaf)| other != slot && !deaf)
                .map(|(other, _, _, _)| *other)
                .collect();
            recipients.sort_unstable();
            self.router.set_route(*key, *slot, recipients);
        }
    }

    pub fn receive(
        &mut self,
        now: Instant,
        source: SocketAddr,
        datagram: &[u8],
        out: &mut dyn FnMut(SocketAddr, &[u8]),
    ) -> bool {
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
            }
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => {
                participant.disconnected_at.get_or_insert(now);
            }
            Event::IceConnectionStateChange(_) => participant.disconnected_at = None,
            Event::MediaData(data) => {
                participant.frames_in += 1;
                let step = participant.observe_uplink(&data, now_ms);
                let muted = participant.mute;
                if muted {
                    participant.frames_dropped += 1;
                }
                let channel_id = participant.channel_id;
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
            Event::PeerStats(stats) => participant.on_peer_stats(&stats, now_ms),
            Event::Closed => {
                participant.rtc.disconnect();
            }
            _ => {}
        }
    }

    fn flush(&mut self, now: Instant, out: &mut dyn FnMut(SocketAddr, &[u8])) {
        while !self.pending.is_empty() {
            std::mem::swap(&mut self.pending, &mut self.forwarding);
            let mut batch = std::mem::take(&mut self.forwarding);
            for (source, data) in batch.drain(..) {
                self.forward(source, &data, now, out);
            }
            self.forwarding = batch;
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
                .find(|outbound| outbound.user_id == user_id)
            else {
                continue;
            };
            let mid = outbound.mid;
            let time = MediaTime::new(outbound.rebase(source, ticks), Frequency::FORTY_EIGHT_KHZ);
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::Harness;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";
    const WALL_MS: u64 = 1_700_000_000_000;
    const LOBBY: ChannelId = ChannelId::from_u64(5);
    const STAGE: ChannelId = ChannelId::from_u64(6);
    const FRAME: [u8; 80] = [0x42; 80];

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

    fn state(harness: &mut Harness, id: u64, mute: bool, deaf: bool) -> SfuReply {
        harness.execute(SfuCommand::State {
            user_id: user(id),
            channel_id: LOBBY,
            mute,
            deaf,
        })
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
        });
        assert_eq!(other_channel, SfuReply::Done { applied: false });
        assert_eq!(
            state(&mut harness, 9, true, true),
            SfuReply::Done { applied: false }
        );
    }

    #[test]
    fn a_disconnected_participant_no_longer_hears_or_is_heard() {
        let mut harness = room(3);
        let wrong_channel = harness.execute(SfuCommand::Disconnect {
            user_id: user(2),
            channel_id: Some(STAGE),
        });
        assert_eq!(wrong_channel, SfuReply::Done { applied: false });
        let dropped = harness.execute(SfuCommand::Disconnect {
            user_id: user(2),
            channel_id: Some(LOBBY),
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
        });
        assert_eq!(again, SfuReply::Done { applied: false });
        assert!(matches!(
            harness.execute(SfuCommand::Status),
            SfuReply::Status { participants } if participants.len() == 2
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
            mute: false,
            deaf: false,
        });
        assert_eq!(invalid_sdp, error("invalid_sdp"));
        let unknown = harness.execute(SfuCommand::Offer {
            user_id: user(9),
            channel_id: LOBBY,
            token: None,
            session: Some("00".into()),
            sdp: "v=0".into(),
            subscriptions: Vec::new(),
            mute: false,
            deaf: false,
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
        let mut outbound = Outbound::new(Mid::from("1"), user(1));
        assert_eq!(outbound.rebase(1, 10_000), 10_000);
        assert_eq!(outbound.rebase(1, 10_960), 10_960);
        assert_eq!(outbound.rebase(2, 500), 11_920);
        assert_eq!(outbound.rebase(2, 1_460), 12_880);
        assert_eq!(outbound.rebase(1, 90_000), 13_840);
        assert_eq!(outbound.rebase(1, 90_960), 14_800);
    }
}
