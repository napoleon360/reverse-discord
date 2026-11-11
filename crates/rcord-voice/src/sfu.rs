use crate::peer::Peer;
use crate::room::Room;
use crate::rtp_router::RtpRouter;
use crate::signaling::{self, ControlPacket, ControlReply, SessionKey, TokenValidator};
use crate::twcc::{self, TransportFeedback, TRANSPORT_SEQUENCE_LEN};
use rcord_common::time::unix_now_ms;
use rcord_proto::ids::ChannelId;
use rcord_proto::voice::VoiceTokenClaims;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::SocketAddr;
use std::slice::Iter;
use std::time::Duration;
use tokio::net::UdpSocket;
use tracing::{debug, info, warn};

const MAX_DATAGRAM: usize = 2048;
const RECEIVE_BUFFER: usize = 65_535;
const MAX_PEERS_PER_ROOM: usize = 64;
const PEER_TIMEOUT_MS: u64 = 30_000;
const PRUNE_INTERVAL: Duration = Duration::from_secs(5);

pub enum Outcome<'a> {
    Forward(Forward<'a>),
    Reply(Vec<u8>),
    Consumed,
    Drop,
}

pub struct Forward<'a> {
    packet: &'a mut [u8],
    recipients: Iter<'a, SocketAddr>,
    peers: &'a mut HashMap<SocketAddr, Peer>,
    transport_sequence_at: Option<usize>,
    now_ms: u64,
}

impl Forward<'_> {
    pub fn next_datagram(&mut self) -> Option<(SocketAddr, &[u8])> {
        let recipient = *self.recipients.next()?;
        let size = self.packet.len();
        if let Some(at) = self.transport_sequence_at {
            let field = self.packet.get_mut(at..at + TRANSPORT_SEQUENCE_LEN);
            if let (Some(field), Some(peer)) = (field, self.peers.get_mut(&recipient)) {
                let sequence = peer.downlink.stamp(self.now_ms, size);
                field.copy_from_slice(&sequence.to_be_bytes());
            }
        }
        Some((recipient, &*self.packet))
    }
}

struct Session {
    channel_id: ChannelId,
    key: SessionKey,
}

enum SessionCommand {
    Leave,
    Mute {
        mute: Option<bool>,
        deaf: Option<bool>,
    },
    Ping,
}

pub struct Sfu {
    validator: TokenValidator,
    rooms: HashMap<ChannelId, Room>,
    sessions: HashMap<SocketAddr, Session>,
    router: RtpRouter,
}

fn error(reason: &'static str) -> ControlReply {
    ControlReply::Error { reason }
}

fn reply(reply: Option<ControlReply>) -> Outcome<'static> {
    match reply {
        Some(reply) => Outcome::Reply(signaling::encode_reply(&reply)),
        None => Outcome::Drop,
    }
}

impl Sfu {
    pub fn new(secret: impl Into<String>) -> Self {
        Self {
            validator: TokenValidator::new(secret),
            rooms: HashMap::new(),
            sessions: HashMap::new(),
            router: RtpRouter::new(),
        }
    }

    pub fn room(&self, channel_id: ChannelId) -> Option<&Room> {
        self.rooms.get(&channel_id)
    }

    pub fn peer_count(&self) -> usize {
        self.sessions.len()
    }

    fn peer_at(&self, addr: SocketAddr) -> Option<&Peer> {
        self.sessions
            .get(&addr)
            .and_then(|session| self.rooms.get(&session.channel_id))
            .and_then(|room| room.peers.get(&addr))
    }

    pub fn handle<'a>(
        &'a mut self,
        packet: &'a mut [u8],
        from: SocketAddr,
        now_ms: u64,
    ) -> Outcome<'a> {
        if signaling::is_control(packet) {
            return match signaling::decode_control(packet) {
                Some(control) => self.on_control(control, from, now_ms),
                None => Outcome::Drop,
            };
        }
        if twcc::is_rtcp_feedback(packet) {
            return self.on_feedback(packet, from, now_ms);
        }
        self.on_rtp(packet, from, now_ms)
    }

    fn on_rtp<'a>(
        &'a mut self,
        packet: &'a mut [u8],
        from: SocketAddr,
        now_ms: u64,
    ) -> Outcome<'a> {
        let Some(routed) = self.router.route(packet, from) else {
            return Outcome::Drop;
        };
        let Some(room) = self
            .sessions
            .get(&from)
            .and_then(|session| self.rooms.get_mut(&session.channel_id))
        else {
            return Outcome::Drop;
        };
        let Some(peer) = room.peers.get_mut(&from) else {
            return Outcome::Drop;
        };
        if !peer.owns_ssrc(routed.header.ssrc) {
            room.stats.packets_dropped += 1;
            return Outcome::Drop;
        }
        let step = peer.observe_rtp(&routed.header, now_ms);
        let muted = peer.mute;
        if let Some(step) = step {
            room.stats.record_step(step);
        }
        if muted {
            room.stats.packets_dropped += 1;
            return Outcome::Drop;
        }
        if routed.recipients.is_empty() {
            return Outcome::Drop;
        }
        room.stats.packets_forwarded += routed.recipients.len() as u64;
        Outcome::Forward(Forward {
            transport_sequence_at: twcc::transport_sequence_offset(packet),
            packet,
            recipients: routed.recipients.iter(),
            peers: &mut room.peers,
            now_ms,
        })
    }

    fn on_feedback(&mut self, packet: &[u8], from: SocketAddr, now_ms: u64) -> Outcome<'static> {
        let Some(feedback) = TransportFeedback::parse(packet) else {
            return Outcome::Drop;
        };
        let Some(room) = self
            .sessions
            .get(&from)
            .and_then(|session| self.rooms.get_mut(&session.channel_id))
        else {
            return Outcome::Drop;
        };
        let Some(peer) = room.peers.get_mut(&from) else {
            return Outcome::Drop;
        };
        if !peer.owns_ssrc(feedback.sender_ssrc) {
            room.stats.packets_dropped += 1;
            return Outcome::Drop;
        }
        peer.downlink.on_feedback(&feedback, now_ms);
        Outcome::Consumed
    }

    fn on_control(
        &mut self,
        control: ControlPacket,
        from: SocketAddr,
        now_ms: u64,
    ) -> Outcome<'static> {
        let (presented, command) = match control {
            ControlPacket::Join { token } => return reply(Some(self.join(&token, from, now_ms))),
            ControlPacket::Leave { session } => (session, SessionCommand::Leave),
            ControlPacket::Mute {
                session,
                mute,
                deaf,
            } => (session, SessionCommand::Mute { mute, deaf }),
            ControlPacket::Ping { session } => (session, SessionCommand::Ping),
        };
        let Some(session) = self.sessions.get(&from) else {
            return Outcome::Drop;
        };
        if !session.key.matches(presented.as_deref()) {
            return reply(Some(error("invalid_session")));
        }
        reply(match command {
            SessionCommand::Leave => self.leave(from).then_some(ControlReply::Left),
            SessionCommand::Mute { mute, deaf } => self.set_mute_deaf(from, mute, deaf, now_ms),
            SessionCommand::Ping => self.ping(from, now_ms),
        })
    }

    fn refresh(
        &mut self,
        claims: &VoiceTokenClaims,
        from: SocketAddr,
        now_ms: u64,
    ) -> Option<ControlReply> {
        let session = self
            .sessions
            .get(&from)
            .filter(|session| session.channel_id == claims.channel_id)?;
        let room = self.rooms.get_mut(&claims.channel_id)?;
        let peers = room.peers.len();
        let peer = room.peers.get_mut(&from)?;
        if peer.user_id != claims.user_id || peer.ssrc_audio != Some(claims.ssrc) {
            return None;
        }
        peer.touch(now_ms);
        Some(ControlReply::Joined {
            channel_id: claims.channel_id,
            ssrc: claims.ssrc,
            peers,
            session: session.key.as_str().to_owned(),
        })
    }

    fn join(&mut self, token: &str, from: SocketAddr, now_ms: u64) -> ControlReply {
        let now_secs = now_ms / 1000;
        let Some(claims) = self.validator.verify(token, now_secs) else {
            return error("invalid_token");
        };
        if let Some(reply) = self.refresh(&claims, from, now_ms) {
            return reply;
        }
        let occupancy = self
            .rooms
            .get(&claims.channel_id)
            .map_or(0, |room| room.peers.len());
        if occupancy >= MAX_PEERS_PER_ROOM {
            return error("room_full");
        }
        let occupied = self
            .peer_at(from)
            .is_some_and(|peer| peer.user_id != claims.user_id);
        if occupied {
            return error("address_in_use");
        }
        if self.validator.is_spent(token, now_secs) {
            return error("token_already_used");
        }
        let taken = self
            .rooms
            .values()
            .flat_map(|room| room.peers.values())
            .any(|peer| peer.addr != from && peer.owns_ssrc(claims.ssrc));
        if taken {
            return error("ssrc_conflict");
        }
        if self.validator.admit(token, now_secs).is_none() {
            return error("token_already_used");
        }
        self.leave(from);
        let previous = self
            .rooms
            .get(&claims.channel_id)
            .and_then(|room| room.addr_of_user(claims.user_id));
        if let Some(previous) = previous {
            self.leave(previous);
        }
        let key = self.validator.issue_session_key(token, from, now_ms);
        let session = key.as_str().to_owned();
        let room = self
            .rooms
            .entry(claims.channel_id)
            .or_insert_with(|| Room::new(claims.channel_id));
        let mut peer = Peer::new(claims.user_id, from);
        peer.ssrc_audio = Some(claims.ssrc);
        peer.touch(now_ms);
        room.upsert_peer(peer);
        self.sessions.insert(
            from,
            Session {
                channel_id: claims.channel_id,
                key,
            },
        );
        self.router.register_room_peers(room);
        info!(user = %claims.user_id, channel = %claims.channel_id, %from, "voice peer joined");
        ControlReply::Joined {
            channel_id: claims.channel_id,
            ssrc: claims.ssrc,
            peers: room.peers.len(),
            session,
        }
    }

    pub fn leave(&mut self, addr: SocketAddr) -> bool {
        let Some(session) = self.sessions.remove(&addr) else {
            return false;
        };
        let channel_id = session.channel_id;
        let Some(room) = self.rooms.get_mut(&channel_id) else {
            return false;
        };
        if let Some(peer) = room.remove_peer(addr) {
            for ssrc in peer.ssrcs() {
                self.router.remove_ssrc(ssrc);
            }
        }
        if room.is_empty() {
            self.rooms.remove(&channel_id);
        } else {
            self.router.register_room_peers(room);
        }
        true
    }

    fn set_mute_deaf(
        &mut self,
        from: SocketAddr,
        mute: Option<bool>,
        deaf: Option<bool>,
        now_ms: u64,
    ) -> Option<ControlReply> {
        let room = self
            .sessions
            .get(&from)
            .and_then(|session| self.rooms.get_mut(&session.channel_id))?;
        let peer = room.peers.get_mut(&from)?;
        let mute = mute.unwrap_or(peer.mute);
        let deaf = deaf.unwrap_or(peer.deaf);
        peer.touch(now_ms);
        if !room.set_mute_deaf(from, mute, deaf) {
            return None;
        }
        self.router.register_room_peers(room);
        Some(ControlReply::Muted { mute, deaf })
    }

    fn ping(&mut self, from: SocketAddr, now_ms: u64) -> Option<ControlReply> {
        let peer = self
            .sessions
            .get(&from)
            .and_then(|session| self.rooms.get_mut(&session.channel_id))
            .and_then(|room| room.peers.get_mut(&from))?;
        peer.touch(now_ms);
        Some(ControlReply::Pong {
            now_ms,
            estimate_kbps: peer.downlink_kbps(),
            layer: peer.downlink_layer(),
        })
    }

    pub fn prune(&mut self, now_ms: u64) -> usize {
        let stale: Vec<SocketAddr> = self
            .rooms
            .values()
            .flat_map(|room| room.peers.values())
            .filter(|peer| peer.is_stale(now_ms, PEER_TIMEOUT_MS))
            .map(|peer| peer.addr)
            .collect();
        for addr in &stale {
            self.leave(*addr);
        }
        stale.len()
    }
}

pub async fn run(bind: &str) -> anyhow::Result<()> {
    let socket = UdpSocket::bind(parse_bind(bind)?).await?;
    let secret = rcord_common::config::env_or("RCORD_VOICE_TOKEN_SECRET", "");
    if secret.is_empty() {
        warn!("RCORD_VOICE_TOKEN_SECRET is not set: every voice JOIN is rejected");
    }
    info!(addr = %bind, "SFU UDP bound");
    serve(socket, Sfu::new(secret)).await
}

pub async fn serve(socket: UdpSocket, mut sfu: Sfu) -> anyhow::Result<()> {
    let mut buf = vec![0u8; RECEIVE_BUFFER];
    let mut prune = tokio::time::interval(PRUNE_INTERVAL);

    loop {
        tokio::select! {
            received = socket.recv_from(&mut buf) => {
                let (len, from) = match received {
                    Ok(datagram) => datagram,
                    Err(failure) if failure.kind() == ErrorKind::ConnectionReset => continue,
                    Err(failure) => return Err(failure.into()),
                };
                if len > MAX_DATAGRAM {
                    continue;
                }
                let Some(datagram) = buf.get_mut(..len) else {
                    continue;
                };
                match sfu.handle(datagram, from, unix_now_ms()) {
                    Outcome::Forward(mut forward) => {
                        while let Some((recipient, payload)) = forward.next_datagram() {
                            let _ = socket.send_to(payload, recipient).await;
                        }
                    }
                    Outcome::Reply(reply) => {
                        let _ = socket.send_to(&reply, from).await;
                    }
                    Outcome::Consumed | Outcome::Drop => {}
                }
            }
            _ = prune.tick() => {
                let removed = sfu.prune(unix_now_ms());
                if removed > 0 {
                    debug!(removed, "pruned silent voice peers");
                }
            }
        }
    }
}

pub fn parse_bind(bind: &str) -> anyhow::Result<SocketAddr> {
    Ok(bind.parse()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bandwidth::{MIN_KBPS, START_KBPS};
    use crate::twcc::encode_feedback;
    use rcord_proto::ids::{GuildId, UserId};
    use rcord_proto::voice::TRANSPORT_CC_EXTENSION_ID;
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    const SECRET: &str = "0123456789abcdef0123456789abcdef";
    const NOW_MS: u64 = 1_000_000;
    const CHANNEL: u64 = 5;
    const TRANSPORT_SEQUENCE_AT: usize = 17;
    const INVALID_SESSION: &str = r#"{"op":"ERROR","reason":"invalid_session"}"#;

    thread_local! {
        static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
    }

    struct CountingAllocator;

    unsafe impl GlobalAlloc for CountingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            ALLOCATIONS.with(|count| count.set(count.get() + 1));
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
            unsafe { System.dealloc(pointer, layout) }
        }

        unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            ALLOCATIONS.with(|count| count.set(count.get() + 1));
            unsafe { System.realloc(pointer, layout, new_size) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: CountingAllocator = CountingAllocator;

    fn allocations() -> u64 {
        ALLOCATIONS.with(Cell::get)
    }

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    fn token(user: u64, channel: u64, ssrc: u32) -> String {
        VoiceTokenClaims {
            user_id: UserId::from_u64(user),
            guild_id: GuildId::from_u64(1),
            channel_id: ChannelId::from_u64(channel),
            exp: 10_000,
            ssrc,
        }
        .encode_signed(SECRET)
    }

    fn join_packet(token: &str) -> Vec<u8> {
        format!(r#"{{"op":"JOIN","token":"{token}"}}"#).into_bytes()
    }

    fn control(op: &str, session: &str, fields: &str) -> Vec<u8> {
        format!(r#"{{"op":"{op}","session":"{session}"{fields}}}"#).into_bytes()
    }

    fn rtp(ssrc: u32, seq: u16) -> [u8; 32] {
        let mut packet = [0u8; 32];
        packet[0] = 0x80;
        packet[1] = 111;
        packet[2..4].copy_from_slice(&seq.to_be_bytes());
        packet[4..8].copy_from_slice(&(u32::from(seq) * 960).to_be_bytes());
        packet[8..12].copy_from_slice(&ssrc.to_be_bytes());
        packet
    }

    fn rtp_with_transport_sequence(ssrc: u32, seq: u16, transport_sequence: u16) -> [u8; 40] {
        let mut packet = [0x5Au8; 40];
        packet[..12].copy_from_slice(&rtp(ssrc, seq)[..12]);
        packet[0] = 0x90;
        packet[12..14].copy_from_slice(&[0xBE, 0xDE]);
        packet[14..16].copy_from_slice(&1u16.to_be_bytes());
        packet[16] = (TRANSPORT_CC_EXTENSION_ID << 4) | 1;
        packet[TRANSPORT_SEQUENCE_AT..TRANSPORT_SEQUENCE_AT + 2]
            .copy_from_slice(&transport_sequence.to_be_bytes());
        packet[19] = 0;
        packet
    }

    fn stamped(packet: &[u8], transport_sequence: u16) -> Vec<u8> {
        let mut expected = packet.to_vec();
        expected[TRANSPORT_SEQUENCE_AT..TRANSPORT_SEQUENCE_AT + 2]
            .copy_from_slice(&transport_sequence.to_be_bytes());
        expected
    }

    fn reply_at(sfu: &mut Sfu, packet: &[u8], from: SocketAddr, now_ms: u64) -> String {
        let mut datagram = packet.to_vec();
        match sfu.handle(&mut datagram, from, now_ms) {
            Outcome::Reply(reply) => String::from_utf8(reply).unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn reply_text(sfu: &mut Sfu, packet: &[u8], from: SocketAddr) -> String {
        reply_at(sfu, packet, from, NOW_MS)
    }

    fn field(reply: &str, name: &str) -> serde_json::Value {
        serde_json::from_str::<serde_json::Value>(reply)
            .ok()
            .and_then(|value| value.get(name).cloned())
            .unwrap_or_default()
    }

    fn session_of(reply: &str) -> String {
        field(reply, "session")
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }

    fn relayed(
        sfu: &mut Sfu,
        packet: &[u8],
        from: SocketAddr,
        now_ms: u64,
    ) -> Vec<(SocketAddr, Vec<u8>)> {
        let mut datagram = packet.to_vec();
        let mut sent = Vec::new();
        if let Outcome::Forward(mut forward) = sfu.handle(&mut datagram, from, now_ms) {
            while let Some((recipient, payload)) = forward.next_datagram() {
                sent.push((recipient, payload.to_vec()));
            }
        }
        sent.sort();
        sent
    }

    fn forwarded(sfu: &mut Sfu, packet: &[u8], from: SocketAddr) -> Vec<SocketAddr> {
        relayed(sfu, packet, from, NOW_MS)
            .into_iter()
            .map(|(recipient, payload)| {
                assert_eq!(payload, packet);
                recipient
            })
            .collect()
    }

    fn feedback_consumed(sfu: &mut Sfu, packet: &[u8], from: SocketAddr, now_ms: u64) -> bool {
        let mut datagram = packet.to_vec();
        match sfu.handle(&mut datagram, from, now_ms) {
            Outcome::Consumed => true,
            Outcome::Drop => false,
            _ => panic!("feedback must be consumed or dropped"),
        }
    }

    fn estimate_of(sfu: &Sfu, port: u16) -> u32 {
        sfu.room(ChannelId::from_u64(CHANNEL))
            .and_then(|room| room.peers.get(&addr(port)))
            .map(Peer::downlink_kbps)
            .expect("peer")
    }

    fn sfu_with_three_peers() -> (Sfu, [String; 3]) {
        let mut sfu = Sfu::new(SECRET);
        let keys =
            [(1u64, 4001u16, 11u32), (2, 4002, 22), (3, 4003, 33)].map(|(user, port, ssrc)| {
                let join = join_packet(&token(user, CHANNEL, ssrc));
                let reply = reply_text(&mut sfu, &join, addr(port));
                assert!(reply.contains(r#""op":"JOINED""#), "{reply}");
                session_of(&reply)
            });
        (sfu, keys)
    }

    #[test]
    fn relays_rtp_to_the_other_peers_of_the_room() {
        let (mut sfu, _) = sfu_with_three_peers();
        assert_eq!(sfu.peer_count(), 3);
        assert_eq!(
            forwarded(&mut sfu, &rtp(11, 1), addr(4001)),
            [addr(4002), addr(4003)]
        );
        assert!(forwarded(&mut sfu, &rtp(22, 1), addr(4001)).is_empty());
        assert!(forwarded(&mut sfu, &rtp(11, 2), addr(4999)).is_empty());
        assert!(forwarded(&mut sfu, &[0u8; 32], addr(4001)).is_empty());

        let other_room = join_packet(&token(4, 6, 44));
        assert!(reply_text(&mut sfu, &other_room, addr(4004)).contains("JOINED"));
        assert!(forwarded(&mut sfu, &rtp(44, 1), addr(4004)).is_empty());

        let room = sfu.room(ChannelId::from_u64(CHANNEL)).expect("room");
        assert_eq!(room.stats.packets_forwarded, 2);
        assert_eq!(room.stats.packets_dropped, 1);
        assert_eq!(room.peers[&addr(4001)].last_seq, Some(1));
        assert_eq!(room.peers[&addr(4001)].last_seen_ms, NOW_MS);
    }

    #[test]
    fn mute_deaf_and_leave_update_the_routes() {
        let (mut sfu, keys) = sfu_with_three_peers();
        let deafen = control("MUTE", &keys[1], r#","deaf":true"#);
        let muted = reply_text(&mut sfu, &deafen, addr(4002));
        assert_eq!(muted, r#"{"op":"MUTED","mute":false,"deaf":true}"#);
        assert_eq!(forwarded(&mut sfu, &rtp(11, 1), addr(4001)), [addr(4003)]);
        assert_eq!(
            forwarded(&mut sfu, &rtp(22, 1), addr(4002)),
            [addr(4001), addr(4003)]
        );

        let mute = control("MUTE", &keys[0], r#","mute":true"#);
        reply_text(&mut sfu, &mute, addr(4001));
        assert!(forwarded(&mut sfu, &rtp(11, 2), addr(4001)).is_empty());
        assert_eq!(forwarded(&mut sfu, &rtp(33, 1), addr(4003)), [addr(4001)]);
        let room = sfu.room(ChannelId::from_u64(CHANNEL)).expect("room");
        assert_eq!(room.peers[&addr(4001)].last_seq, Some(2));
        assert_eq!(room.stats.packets_dropped, 1);

        let leave = control("LEAVE", &keys[2], "");
        assert_eq!(reply_text(&mut sfu, &leave, addr(4003)), r#"{"op":"LEFT"}"#);
        assert!(forwarded(&mut sfu, &rtp(33, 2), addr(4003)).is_empty());
        assert_eq!(forwarded(&mut sfu, &rtp(22, 2), addr(4002)), [addr(4001)]);
        assert!(reply_text(&mut sfu, &leave, addr(4003)).is_empty());
        let ping = control("PING", &keys[2], "");
        assert!(reply_text(&mut sfu, &ping, addr(4003)).is_empty());
        let ping = control("PING", &keys[1], "");
        assert!(reply_text(&mut sfu, &ping, addr(4002)).contains("PONG"));
    }

    #[test]
    fn omitted_mute_fields_keep_their_current_value() {
        let (mut sfu, keys) = sfu_with_three_peers();
        let deafen = control("MUTE", &keys[1], r#","deaf":true"#);
        assert_eq!(
            reply_text(&mut sfu, &deafen, addr(4002)),
            r#"{"op":"MUTED","mute":false,"deaf":true}"#
        );
        let mute = control("MUTE", &keys[1], r#","mute":true"#);
        assert_eq!(
            reply_text(&mut sfu, &mute, addr(4002)),
            r#"{"op":"MUTED","mute":true,"deaf":true}"#
        );
        let room = sfu.room(ChannelId::from_u64(CHANNEL)).expect("room");
        assert!(room.peers[&addr(4002)].mute && room.peers[&addr(4002)].deaf);
        assert_eq!(forwarded(&mut sfu, &rtp(11, 1), addr(4001)), [addr(4003)]);
        assert!(forwarded(&mut sfu, &rtp(22, 1), addr(4002)).is_empty());

        let unchanged = control("MUTE", &keys[1], "");
        assert_eq!(
            reply_text(&mut sfu, &unchanged, addr(4002)),
            r#"{"op":"MUTED","mute":true,"deaf":true}"#
        );
        let unmute = control("MUTE", &keys[1], r#","mute":false"#);
        assert_eq!(
            reply_text(&mut sfu, &unmute, addr(4002)),
            r#"{"op":"MUTED","mute":false,"deaf":true}"#
        );
        assert_eq!(forwarded(&mut sfu, &rtp(11, 2), addr(4001)), [addr(4003)]);
        assert_eq!(
            forwarded(&mut sfu, &rtp(22, 2), addr(4002)),
            [addr(4001), addr(4003)]
        );
        let reset = control("MUTE", &keys[1], r#","mute":false,"deaf":false"#);
        assert_eq!(
            reply_text(&mut sfu, &reset, addr(4002)),
            r#"{"op":"MUTED","mute":false,"deaf":false}"#
        );
        assert_eq!(
            forwarded(&mut sfu, &rtp(11, 3), addr(4001)),
            [addr(4002), addr(4003)]
        );
    }

    #[test]
    fn control_packets_require_the_session_key() {
        let (mut sfu, keys) = sfu_with_three_peers();
        assert_eq!(keys[0].len(), signaling::SESSION_KEY_BYTES * 2);
        assert!(keys[0] != keys[1] && keys[1] != keys[2] && keys[0] != keys[2]);
        let later = NOW_MS + 10_000;
        let wrong = "0".repeat(signaling::SESSION_KEY_BYTES * 2);
        let rejected: [Vec<u8>; 10] = [
            br#"{"op":"LEAVE"}"#.to_vec(),
            br#"{"op":"MUTE","mute":true,"deaf":true}"#.to_vec(),
            br#"{"op":"PING"}"#.to_vec(),
            br#"{"op":"PING","session":""}"#.to_vec(),
            control("LEAVE", &wrong, ""),
            control("MUTE", &wrong, r#","mute":true,"deaf":true"#),
            control("PING", &wrong, ""),
            control("LEAVE", &keys[1], ""),
            control("MUTE", &keys[2], r#","mute":true,"deaf":true"#),
            control("PING", &keys[0][1..], ""),
        ];
        for packet in &rejected {
            assert_eq!(
                reply_at(&mut sfu, packet, addr(4001), later),
                INVALID_SESSION
            );
        }
        assert_eq!(sfu.peer_count(), 3);
        let room = sfu.room(ChannelId::from_u64(CHANNEL)).expect("room");
        assert_eq!(room.peers.len(), 3);
        let peer = &room.peers[&addr(4001)];
        assert!(!peer.mute && !peer.deaf);
        assert_eq!(peer.last_seen_ms, NOW_MS);
        assert_eq!(
            forwarded(&mut sfu, &rtp(11, 1), addr(4001)),
            [addr(4002), addr(4003)]
        );
        assert_eq!(
            forwarded(&mut sfu, &rtp(22, 1), addr(4002)),
            [addr(4001), addr(4003)]
        );
        let ping = control("PING", &keys[0], "");
        assert!(reply_at(&mut sfu, &ping, addr(4999), later).is_empty());
        assert!(reply_at(&mut sfu, br#"{"op":"LEAVE"}"#, addr(4999), later).is_empty());

        let pong = reply_at(&mut sfu, &ping, addr(4001), later);
        assert_eq!(field(&pong, "op"), "PONG");
        assert_eq!(field(&pong, "now_ms"), later);
        assert_eq!(field(&pong, "estimate_kbps"), START_KBPS);
        assert_eq!(field(&pong, "layer"), "low");
        let room = sfu.room(ChannelId::from_u64(CHANNEL)).expect("room");
        assert_eq!(room.peers[&addr(4001)].last_seen_ms, later);

        let deafen = control("MUTE", &keys[0], r#","deaf":true"#);
        assert_eq!(
            reply_at(&mut sfu, &deafen, addr(4001), later),
            r#"{"op":"MUTED","mute":false,"deaf":true}"#
        );
        assert_eq!(forwarded(&mut sfu, &rtp(22, 2), addr(4002)), [addr(4003)]);
        let leave = control("LEAVE", &keys[0], "");
        assert_eq!(
            reply_at(&mut sfu, &leave, addr(4001), later),
            r#"{"op":"LEFT"}"#
        );
        assert_eq!(sfu.peer_count(), 2);
        assert!(reply_at(&mut sfu, &leave, addr(4001), later).is_empty());
    }

    #[test]
    fn rejects_invalid_and_replayed_tokens() {
        let mut sfu = Sfu::new(SECRET);
        let bad = reply_text(&mut sfu, &join_packet("deadbeef"), addr(4001));
        assert_eq!(bad, r#"{"op":"ERROR","reason":"invalid_token"}"#);

        let valid = join_packet(&token(1, CHANNEL, 11));
        let joined = reply_text(&mut sfu, &valid, addr(4001));
        assert!(joined.contains("JOINED"));
        let key = session_of(&joined);
        assert_eq!(key.len(), signaling::SESSION_KEY_BYTES * 2);
        let refreshed = reply_text(&mut sfu, &valid, addr(4001));
        assert_eq!(refreshed, joined);
        let replayed = reply_text(&mut sfu, &valid, addr(4009));
        assert_eq!(replayed, r#"{"op":"ERROR","reason":"token_already_used"}"#);

        let clashing = join_packet(&token(2, CHANNEL, 11));
        for _ in 0..2 {
            let clash = reply_text(&mut sfu, &clashing, addr(4002));
            assert_eq!(clash, r#"{"op":"ERROR","reason":"ssrc_conflict"}"#);
            assert_eq!(sfu.peer_count(), 1);
        }
        let leave = control("LEAVE", &key, "");
        assert_eq!(reply_text(&mut sfu, &leave, addr(4001)), r#"{"op":"LEFT"}"#);
        let admitted = reply_text(&mut sfu, &clashing, addr(4002));
        assert!(admitted.contains("JOINED"), "{admitted}");
        assert_ne!(session_of(&admitted), key);
        assert_eq!(sfu.peer_count(), 1);
        let reused = reply_text(&mut sfu, &clashing, addr(4003));
        assert_eq!(reused, r#"{"op":"ERROR","reason":"token_already_used"}"#);
    }

    #[test]
    fn a_join_cannot_take_over_an_address_held_by_another_user() {
        let mut sfu = Sfu::new(SECRET);
        let joined = reply_text(&mut sfu, &join_packet(&token(1, CHANNEL, 11)), addr(4001));
        let key = session_of(&joined);
        let intruder = join_packet(&token(2, CHANNEL, 22));
        for _ in 0..2 {
            let refused = reply_text(&mut sfu, &intruder, addr(4001));
            assert_eq!(refused, r#"{"op":"ERROR","reason":"address_in_use"}"#);
        }
        assert_eq!(sfu.peer_count(), 1);
        let ping = control("PING", &key, "");
        assert!(reply_text(&mut sfu, &ping, addr(4001)).contains("PONG"));
        assert!(forwarded(&mut sfu, &rtp(22, 1), addr(4001)).is_empty());

        let elsewhere = reply_text(&mut sfu, &intruder, addr(4002));
        assert!(elsewhere.contains("JOINED"), "{elsewhere}");
        assert_eq!(sfu.peer_count(), 2);
        assert_eq!(forwarded(&mut sfu, &rtp(11, 1), addr(4001)), [addr(4002)]);
    }

    #[test]
    fn a_muted_peer_keeps_its_ssrc_reserved() {
        let mut sfu = Sfu::new(SECRET);
        let joined = reply_text(&mut sfu, &join_packet(&token(1, CHANNEL, 11)), addr(4001));
        let key = session_of(&joined);
        let mute = control("MUTE", &key, r#","mute":true"#);
        assert!(reply_text(&mut sfu, &mute, addr(4001)).contains("MUTED"));

        let clashing = join_packet(&token(2, CHANNEL, 11));
        let clash = reply_text(&mut sfu, &clashing, addr(4002));
        assert_eq!(clash, r#"{"op":"ERROR","reason":"ssrc_conflict"}"#);
        assert_eq!(sfu.peer_count(), 1);

        let leave = control("LEAVE", &key, "");
        assert_eq!(reply_text(&mut sfu, &leave, addr(4001)), r#"{"op":"LEFT"}"#);
        assert!(reply_text(&mut sfu, &clashing, addr(4002)).contains("JOINED"));
    }

    #[tokio::test]
    async fn the_live_loop_survives_an_oversized_datagram() {
        let socket = UdpSocket::bind("127.0.0.1:0").await.expect("sfu socket");
        let server = socket.local_addr().expect("sfu address");
        let running = tokio::spawn(serve(socket, Sfu::new(SECRET)));
        let client = UdpSocket::bind("127.0.0.1:0").await.expect("client socket");

        client
            .send_to(&vec![b'{'; MAX_DATAGRAM + 1000], server)
            .await
            .expect("oversized datagram");
        client
            .send_to(&join_packet("deadbeef"), server)
            .await
            .expect("join datagram");
        let mut reply = [0u8; 256];
        let received = tokio::time::timeout(Duration::from_secs(5), client.recv_from(&mut reply))
            .await
            .expect("the SFU still answers")
            .expect("reply datagram");
        assert_eq!(
            reply.get(..received.0),
            Some(br#"{"op":"ERROR","reason":"invalid_token"}"#.as_slice())
        );
        assert_eq!(received.1, server);
        assert!(!running.is_finished());
        running.abort();
    }

    #[test]
    fn rejoining_user_replaces_the_previous_address() {
        let (mut sfu, keys) = sfu_with_three_peers();
        let again = join_packet(&token(1, CHANNEL, 55));
        let rejoined = reply_text(&mut sfu, &again, addr(4010));
        assert!(rejoined.contains(r#""peers":3"#));
        assert_eq!(sfu.peer_count(), 3);
        assert!(forwarded(&mut sfu, &rtp(11, 1), addr(4001)).is_empty());
        assert_eq!(
            forwarded(&mut sfu, &rtp(55, 1), addr(4010)),
            [addr(4002), addr(4003)]
        );
        let fresh = session_of(&rejoined);
        assert_ne!(fresh, keys[0]);
        let stale = control("PING", &keys[0], "");
        assert!(reply_text(&mut sfu, &stale, addr(4001)).is_empty());
        assert_eq!(reply_text(&mut sfu, &stale, addr(4010)), INVALID_SESSION);
        let ping = control("PING", &fresh, "");
        assert!(reply_text(&mut sfu, &ping, addr(4010)).contains("PONG"));
    }

    #[test]
    fn prunes_silent_peers() {
        let (mut sfu, keys) = sfu_with_three_peers();
        assert_eq!(sfu.prune(NOW_MS + PEER_TIMEOUT_MS), 0);
        let later = NOW_MS + PEER_TIMEOUT_MS + 1;
        let unauthenticated = reply_at(&mut sfu, br#"{"op":"PING"}"#, addr(4003), later);
        assert_eq!(unauthenticated, INVALID_SESSION);
        let ping = control("PING", &keys[1], "");
        assert!(reply_at(&mut sfu, &ping, addr(4002), later).contains("PONG"));
        assert_eq!(sfu.prune(later), 2);
        assert_eq!(sfu.peer_count(), 1);
        assert_eq!(sfu.prune(later + PEER_TIMEOUT_MS + 1), 1);
        assert!(sfu.room(ChannelId::from_u64(CHANNEL)).is_none());
    }

    #[test]
    fn rewrites_the_transport_sequence_number_per_recipient() {
        let (mut sfu, keys) = sfu_with_three_peers();
        let deafen = control("MUTE", &keys[2], r#","deaf":true"#);
        assert!(reply_text(&mut sfu, &deafen, addr(4003)).contains("MUTED"));

        let first = rtp_with_transport_sequence(11, 1, 0xAAAA);
        assert_eq!(
            relayed(&mut sfu, &first, addr(4001), NOW_MS),
            [(addr(4002), stamped(&first, 0))]
        );
        let second = rtp_with_transport_sequence(11, 2, 0xAAAB);
        assert_eq!(
            relayed(&mut sfu, &second, addr(4001), NOW_MS + 20),
            [(addr(4002), stamped(&second, 1))]
        );
        assert_eq!(forwarded(&mut sfu, &rtp(11, 3), addr(4001)), [addr(4002)]);

        let undeafen = control("MUTE", &keys[2], r#","deaf":false"#);
        assert!(reply_text(&mut sfu, &undeafen, addr(4003)).contains("MUTED"));
        let third = rtp_with_transport_sequence(11, 4, 0xAAAC);
        assert_eq!(
            relayed(&mut sfu, &third, addr(4001), NOW_MS + 60),
            [
                (addr(4002), stamped(&third, 2)),
                (addr(4003), stamped(&third, 0))
            ]
        );
        let reverse = rtp_with_transport_sequence(22, 1, 7);
        assert_eq!(
            relayed(&mut sfu, &reverse, addr(4002), NOW_MS + 80),
            [
                (addr(4001), stamped(&reverse, 0)),
                (addr(4003), stamped(&reverse, 1))
            ]
        );
        assert_ne!(stamped(&third, 2), stamped(&third, 0));
        assert_eq!(stamped(&first, 0xAAAA), first);
    }

    #[test]
    fn transport_feedback_with_growing_delay_lowers_the_receiver_estimate() {
        let (mut sfu, keys) = sfu_with_three_peers();
        let ping = control("PING", &keys[1], "");
        let before = reply_text(&mut sfu, &ping, addr(4002));
        assert_eq!(field(&before, "estimate_kbps"), START_KBPS);
        assert_eq!(field(&before, "layer"), "low");

        for index in 0..120u16 {
            let packet = rtp_with_transport_sequence(11, index, 0);
            let now_ms = NOW_MS + u64::from(index) * 20;
            assert_eq!(
                relayed(&mut sfu, &packet, addr(4001), now_ms),
                [
                    (addr(4002), stamped(&packet, index)),
                    (addr(4003), stamped(&packet, index))
                ]
            );
        }

        let mut deltas = vec![0u8];
        deltas.extend([80u8; 59]);
        deltas.extend([100u8; 60]);
        let feedback = encode_feedback(22, 0, 120, 1_000, &[0x2000 | 120], &deltas);
        let at = NOW_MS + 2_500;
        assert!(!feedback_consumed(&mut sfu, &feedback, addr(4999), at));
        let foreign = encode_feedback(11, 0, 120, 1_000, &[0x2000 | 120], &deltas);
        assert!(!feedback_consumed(&mut sfu, &foreign, addr(4002), at));
        let truncated = &feedback[..feedback.len() - 4];
        assert!(!feedback_consumed(&mut sfu, truncated, addr(4002), at));
        let mut wrong_format = feedback.clone();
        wrong_format[0] = (wrong_format[0] & 0xE0) | 1;
        assert!(!feedback_consumed(&mut sfu, &wrong_format, addr(4002), at));
        for port in [4001, 4002, 4003] {
            assert_eq!(estimate_of(&sfu, port), START_KBPS);
        }
        let room = sfu.room(ChannelId::from_u64(CHANNEL)).expect("room");
        assert_eq!(room.stats.packets_dropped, 1);

        assert!(feedback_consumed(&mut sfu, &feedback, addr(4002), at));
        let lowered = estimate_of(&sfu, 4002);
        assert!(lowered < START_KBPS, "{lowered}");
        assert!(lowered >= MIN_KBPS);
        assert_eq!(estimate_of(&sfu, 4001), START_KBPS);
        assert_eq!(estimate_of(&sfu, 4003), START_KBPS);
        let room = sfu.room(ChannelId::from_u64(CHANNEL)).expect("room");
        assert_eq!(room.peers[&addr(4002)].last_seen_ms, NOW_MS);

        let after = reply_at(&mut sfu, &ping, addr(4002), at + 100);
        assert_eq!(field(&after, "op"), "PONG");
        assert_eq!(field(&after, "estimate_kbps"), lowered);
        assert_eq!(field(&after, "layer"), "low");
    }

    #[test]
    fn transport_feedback_reporting_losses_lowers_the_receiver_estimate() {
        let (mut sfu, _) = sfu_with_three_peers();
        for index in 0..40u16 {
            let packet = rtp_with_transport_sequence(11, index, 0);
            let now_ms = NOW_MS + u64::from(index) * 20;
            assert_eq!(relayed(&mut sfu, &packet, addr(4001), now_ms).len(), 2);
        }
        let mut deltas = vec![0u8];
        deltas.extend([80u8; 19]);
        let at = NOW_MS + 1_000;
        let steady = encode_feedback(22, 0, 20, 1_000, &[0x2000 | 20], &deltas);
        assert!(feedback_consumed(&mut sfu, &steady, addr(4002), at));
        let healthy = estimate_of(&sfu, 4002);
        assert!(healthy >= START_KBPS, "{healthy}");

        let lossy = encode_feedback(33, 0, 40, 1_000, &[0x2000 | 20, 20], &deltas);
        assert!(feedback_consumed(&mut sfu, &lossy, addr(4003), at));
        let lowered = estimate_of(&sfu, 4003);
        assert!(lowered < START_KBPS, "{lowered}");
        assert!(lowered < healthy);
        assert!(lowered >= START_KBPS / 2);

        assert!(feedback_consumed(&mut sfu, &lossy, addr(4003), at + 2_000));
        assert_eq!(estimate_of(&sfu, 4003), lowered);
        assert_eq!(estimate_of(&sfu, 4002), healthy);
    }

    #[test]
    fn forwarding_and_feedback_paths_do_not_allocate() {
        let (mut sfu, _) = sfu_with_three_peers();
        let mut with_extension = rtp_with_transport_sequence(11, 0, 0);
        let mut plain = rtp(11, 0);
        let mut foreign = rtp(22, 0);
        let mut unknown = rtp(99, 0);
        let mut malformed = [0u8; 32];
        let mut deltas = vec![0u8];
        deltas.extend([80u8; 99]);
        let mut feedback = encode_feedback(22, 0, 100, 1_000, &[0x2000 | 100], &deltas);
        let mut truncated = feedback[..feedback.len() - 4].to_vec();
        let mut datagrams = 0usize;
        let mut dropped = 0usize;
        let mut consumed = 0usize;

        let before = allocations();
        for index in 0..200u16 {
            let now_ms = NOW_MS + u64::from(index) * 20;
            with_extension[2..4].copy_from_slice(&(index * 2).to_be_bytes());
            plain[2..4].copy_from_slice(&(index * 2 + 1).to_be_bytes());
            for packet in [&mut with_extension[..], &mut plain[..]] {
                if let Outcome::Forward(mut forward) = sfu.handle(packet, addr(4001), now_ms) {
                    while let Some((_, payload)) = forward.next_datagram() {
                        datagrams += usize::from(!payload.is_empty());
                    }
                }
            }
            for (packet, from) in [
                (&mut foreign[..], addr(4001)),
                (&mut unknown[..], addr(4001)),
                (&mut malformed[..], addr(4001)),
                (&mut plain[..], addr(4999)),
                (&mut truncated[..], addr(4002)),
            ] {
                dropped += usize::from(matches!(sfu.handle(packet, from, now_ms), Outcome::Drop));
            }
        }
        let outcome = sfu.handle(&mut feedback, addr(4002), NOW_MS + 5_000);
        consumed += usize::from(matches!(outcome, Outcome::Consumed));
        let allocated = allocations() - before;

        assert_eq!(allocated, 0);
        assert_eq!(datagrams, 800);
        assert_eq!(dropped, 1_000);
        assert_eq!(consumed, 1);
        assert_ne!(estimate_of(&sfu, 4002), START_KBPS);

        let boxed = Box::new(7u8);
        assert_eq!(*boxed, 7);
        assert_eq!(allocations() - before, 1);
    }
}
