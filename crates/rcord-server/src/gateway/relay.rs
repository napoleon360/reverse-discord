use crate::error::AppError;
use crate::gateway::voice_rights;
use crate::gateway::voice_round::Line;
use crate::gateway::voice_state::rounds::Pulse;
use crate::gateway::voice_state::VoiceState;
use crate::gateway::voice_verdict::{Place, Want};
use crate::state::AppState;
use axum::body::Bytes;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::sessions;
use rcord_proto::bot_voice::opus_packet_duration_us;
use rcord_proto::ids::{ChannelId, SessionId, UserId};
use rcord_proto::relay::{
    RelayClientMessage, RelayDemand, RelayKind, RelayServerMessage, RelayStream, RelayUplink,
    RELAY_AUDIO_MAX_BYTES, RELAY_BYTES_PER_SECOND, RELAY_CONTROL_MAX_BYTES, RELAY_HELLO_TIMEOUT_MS,
    RELAY_MESSAGE_MAX_BYTES, RELAY_UNREACHABLE_MAX, RELAY_VIDEO_MAX_BYTES, RELAY_WATCH_MAX,
};
use rcord_proto::voice::{is_sealed_frame, VideoSource};
use rcord_proto::VOICE_RIGHTS_UNREADABLE;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tracing::debug;

const OUTBOUND_QUEUE: usize = 256;
const CONTROL_QUEUE: usize = 32;
const CONTROL_LIMIT: u32 = 40;
const CONTROL_WINDOW: Duration = Duration::from_secs(10);
const AUDIO_PACKETS_PER_SECOND: u32 = 100;
const PICTURES_PER_SECOND: u32 = 300;
const AUDIO_BURST_US: f64 = 2_000_000.0;
const AUDIO_REFILL_PER_SECOND: f64 = 1.25;
const SEALED_PACKET_US: u32 = 20_000;
const REFRESH_INTERVAL: Duration = Duration::from_millis(500);
const PING_INTERVAL: Duration = Duration::from_secs(15);
const KEYFRAME_SPACING: Duration = Duration::from_secs(1);
const BUDGET_WINDOW: Duration = Duration::from_secs(1);

#[derive(Clone, Debug)]
pub enum Outbound {
    Control(RelayServerMessage),
    Media(Bytes),
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MemberFlags {
    pub muted: bool,
    pub screen: bool,
    pub camera: bool,
    pub silenced: bool,
}

impl MemberFlags {
    pub fn of(state: &VoiceState) -> Self {
        Self {
            muted: state.silenced(),
            screen: state.self_stream,
            camera: state.self_video,
            silenced: state.server_mute,
        }
    }

    fn publishes(&self, source: VideoSource) -> bool {
        match source {
            VideoSource::Screen => self.screen,
            VideoSource::Camera => self.camera,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Sender<'a> {
    pub user_id: UserId,
    pub connection: u64,
    pub flags: MemberFlags,
    pub whisper: &'a [UserId],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RelayLink {
    pub channel_id: ChannelId,
    pub connection: u64,
    pub session: SessionId,
}

struct Member {
    connection: u64,
    session: Option<SessionId>,
    outbound: mpsc::Sender<Outbound>,
    control: mpsc::Sender<Outbound>,
    listens: bool,
    webrtc: bool,
    unreachable: HashSet<UserId>,
    watching: HashSet<RelayStream>,
    flags: MemberFlags,
    whisper: Arc<[UserId]>,
    demand: RelayDemand,
    stalled: HashSet<RelayStream>,
    keyframes: HashMap<VideoSource, Instant>,
}

impl Member {
    fn send(&self, message: RelayServerMessage) {
        let _ = self.control.try_send(Outbound::Control(message));
    }

    fn reaches(&self, listener: UserId) -> bool {
        self.whisper.is_empty() || self.whisper.contains(&listener)
    }

    fn whisper_to(&mut self, targets: &[UserId]) {
        if *self.whisper != *targets {
            self.whisper = Arc::from(targets);
        }
    }
}

#[derive(Default)]
struct Room {
    members: HashMap<UserId, Member>,
    present: Vec<UserId>,
    relay_only: Vec<UserId>,
}

fn needs_relay(sender: UserId, from: &Member, receiver: UserId, to: &Member) -> bool {
    !from.webrtc
        || !to.webrtc
        || from.unreachable.contains(&receiver)
        || to.unreachable.contains(&sender)
}

impl Room {
    fn flows_of(&self, sender: UserId, from: &Member) -> RelayDemand {
        let audio = self.members.iter().any(|(receiver, to)| {
            *receiver != sender
                && to.listens
                && from.reaches(*receiver)
                && needs_relay(sender, from, *receiver, to)
        });
        let watched = |source: VideoSource| {
            from.flags.publishes(source)
                && self.members.iter().any(|(receiver, to)| {
                    *receiver != sender
                        && to.watching.contains(&RelayStream {
                            user_id: sender,
                            source,
                        })
                })
        };
        RelayDemand {
            audio,
            screen: watched(VideoSource::Screen),
            camera: watched(VideoSource::Camera),
            keyframe: Vec::new(),
        }
    }

    fn announce(&mut self) {
        let mut present: Vec<UserId> = self.members.keys().copied().collect();
        present.sort();
        let mut relay_only: Vec<UserId> = self
            .members
            .iter()
            .filter(|(_, member)| !member.webrtc)
            .map(|(user_id, _)| *user_id)
            .collect();
        relay_only.sort();
        if present != self.present || relay_only != self.relay_only {
            self.present = present;
            self.relay_only = relay_only;
            for member in self.members.values() {
                member.send(RelayServerMessage::Peers {
                    present: self.present.clone(),
                    relay_only: self.relay_only.clone(),
                });
            }
        }
        let flows: Vec<(UserId, RelayDemand)> = self
            .members
            .iter()
            .map(|(user_id, member)| (*user_id, self.flows_of(*user_id, member)))
            .collect();
        for (user_id, mut next) in flows {
            let Some(member) = self.members.get_mut(&user_id) else {
                continue;
            };
            if next.same_flows(&member.demand) {
                continue;
            }
            for source in VideoSource::ALL {
                let kind = RelayKind::of_source(source);
                if next.wants(kind) && !member.demand.wants(kind) {
                    next.keyframe.push(source);
                    member.keyframes.insert(source, Instant::now());
                }
            }
            member.demand = RelayDemand {
                keyframe: Vec::new(),
                ..next.clone()
            };
            member.send(RelayServerMessage::Demand(next));
        }
    }

    fn expel(&mut self, user_id: UserId) {
        self.members.remove(&user_id);
        for member in self.members.values_mut() {
            member.unreachable.remove(&user_id);
            let lingering: Vec<RelayStream> = member
                .watching
                .iter()
                .filter(|stream| stream.user_id == user_id)
                .copied()
                .collect();
            member.stalled.extend(lingering);
        }
        self.announce();
    }

    fn ask_keyframe(&mut self, sender: UserId, source: VideoSource) {
        let Some(member) = self.members.get_mut(&sender) else {
            return;
        };
        if !member.demand.wants(RelayKind::of_source(source)) {
            return;
        }
        let now = Instant::now();
        let recent = member
            .keyframes
            .get(&source)
            .is_some_and(|asked| now.duration_since(*asked) < KEYFRAME_SPACING);
        if recent {
            return;
        }
        member.keyframes.insert(source, now);
        member.send(RelayServerMessage::Demand(RelayDemand {
            keyframe: vec![source],
            ..member.demand.clone()
        }));
    }
}

#[derive(Default)]
pub struct RelayHub {
    rooms: Mutex<HashMap<ChannelId, Room>>,
    connections: AtomicU64,
}

impl RelayHub {
    fn rooms(&self) -> MutexGuard<'_, HashMap<ChannelId, Room>> {
        self.rooms.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn join(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        queues: (mpsc::Sender<Outbound>, mpsc::Sender<Outbound>),
        flags: MemberFlags,
        whisper: Arc<[UserId]>,
    ) -> u64 {
        self.seat(channel_id, user_id, queues, flags, whisper, true)
    }

    pub fn join_speaker(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        outbound: mpsc::Sender<Outbound>,
        flags: MemberFlags,
    ) -> u64 {
        let queues = (outbound.clone(), outbound);
        self.seat(channel_id, user_id, queues, flags, Arc::from([]), false)
    }

    fn seat(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        (outbound, control): (mpsc::Sender<Outbound>, mpsc::Sender<Outbound>),
        flags: MemberFlags,
        whisper: Arc<[UserId]>,
        listens: bool,
    ) -> u64 {
        let connection = self.connections.fetch_add(1, Ordering::Relaxed) + 1;
        let mut rooms = self.rooms();
        let room = rooms.entry(channel_id).or_default();
        let replaced = room.members.insert(
            user_id,
            Member {
                connection,
                session: None,
                outbound,
                control,
                listens,
                webrtc: listens,
                unreachable: HashSet::new(),
                watching: HashSet::new(),
                flags,
                whisper,
                demand: RelayDemand::default(),
                stalled: HashSet::new(),
                keyframes: HashMap::new(),
            },
        );
        if let Some(previous) = replaced {
            let _ = previous.outbound.try_send(Outbound::Close);
        }
        room.present.clear();
        room.announce();
        connection
    }

    pub fn leave(&self, channel_id: ChannelId, user_id: UserId, connection: u64) {
        let mut rooms = self.rooms();
        let Some(room) = rooms.get_mut(&channel_id) else {
            return;
        };
        if room
            .members
            .get(&user_id)
            .is_none_or(|member| member.connection != connection)
        {
            return;
        }
        room.expel(user_id);
        if room.members.is_empty() {
            rooms.remove(&channel_id);
        }
    }

    pub fn identify(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        connection: u64,
        session: SessionId,
    ) -> bool {
        self.with_member(channel_id, user_id, connection, |member| {
            member.session = Some(session);
            false
        })
    }

    pub fn links_of(&self, user_id: UserId) -> Vec<RelayLink> {
        self.rooms()
            .iter()
            .filter_map(|(channel_id, room)| {
                let member = room.members.get(&user_id)?;
                Some(RelayLink {
                    channel_id: *channel_id,
                    connection: member.connection,
                    session: member.session?,
                })
            })
            .collect()
    }

    pub fn release(&self, user_id: UserId, seated: impl Fn(ChannelId) -> bool) {
        self.rooms().retain(|channel_id, room| {
            if room.members.contains_key(&user_id) && !seated(*channel_id) {
                room.expel(user_id);
            }
            !room.members.is_empty()
        });
    }

    fn with_member(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        connection: u64,
        change: impl FnOnce(&mut Member) -> bool,
    ) -> bool {
        let mut rooms = self.rooms();
        let Some(room) = rooms.get_mut(&channel_id) else {
            return false;
        };
        let changed = match room.members.get_mut(&user_id) {
            Some(member) if member.connection == connection => change(member),
            _ => return false,
        };
        if changed {
            room.announce();
        }
        true
    }

    pub fn set_status(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        connection: u64,
        webrtc: bool,
        unreachable: Vec<UserId>,
    ) -> bool {
        self.with_member(channel_id, user_id, connection, |member| {
            let unreachable: HashSet<UserId> = unreachable
                .into_iter()
                .filter(|peer| *peer != user_id)
                .take(RELAY_UNREACHABLE_MAX)
                .collect();
            let changed = member.webrtc != webrtc || member.unreachable != unreachable;
            member.webrtc = webrtc;
            member.unreachable = unreachable;
            changed
        })
    }

    pub fn set_watch(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        connection: u64,
        streams: Vec<RelayStream>,
    ) -> bool {
        self.with_member(channel_id, user_id, connection, |member| {
            let wanted: HashSet<RelayStream> = streams
                .into_iter()
                .filter(|stream| stream.user_id != user_id)
                .take(RELAY_WATCH_MAX)
                .collect();
            let changed = member.watching != wanted;
            member.stalled.retain(|stream| wanted.contains(stream));
            for added in wanted.difference(&member.watching) {
                member.stalled.insert(*added);
            }
            member.watching = wanted;
            changed
        })
    }

    pub fn refresh(
        &self,
        channel_id: ChannelId,
        user_id: UserId,
        connection: u64,
        flags: MemberFlags,
        whisper: &[UserId],
    ) -> bool {
        self.with_member(channel_id, user_id, connection, |member| {
            let changed = member.flags != flags || *member.whisper != *whisper;
            member.flags = flags;
            member.whisper_to(whisper);
            changed
        })
    }

    pub fn request_keyframe(&self, channel_id: ChannelId, viewer: UserId, stream: RelayStream) {
        let mut rooms = self.rooms();
        let Some(room) = rooms.get_mut(&channel_id) else {
            return;
        };
        let watches = room
            .members
            .get(&viewer)
            .is_some_and(|member| member.watching.contains(&stream));
        if watches {
            if let Some(member) = room.members.get_mut(&viewer) {
                member.stalled.insert(stream);
            }
            room.ask_keyframe(stream.user_id, stream.source);
        }
    }

    pub fn route(
        &self,
        channel_id: ChannelId,
        from: Sender<'_>,
        frame: &RelayUplink<'_>,
        deafened: impl Fn(UserId) -> bool,
    ) -> usize {
        let Sender {
            user_id: sender,
            connection,
            flags,
            whisper,
        } = from;
        let mut rooms = self.rooms();
        let Some(room) = rooms.get_mut(&channel_id) else {
            return 0;
        };
        let (webrtc, unreachable, changed) = match room.members.get_mut(&sender) {
            Some(member) if member.connection == connection => {
                let changed = member.flags != flags || *member.whisper != *whisper;
                member.flags = flags;
                member.whisper_to(whisper);
                (member.webrtc, member.unreachable.clone(), changed)
            }
            _ => return 0,
        };
        if changed {
            room.announce();
        }
        let media = Bytes::from(frame.downlink(sender));
        let mut delivered = 0;
        if frame.kind == RelayKind::ScreenAudio {
            if !flags.publishes(VideoSource::Screen) || flags.silenced {
                return 0;
            }
            let stream = RelayStream {
                user_id: sender,
                source: VideoSource::Screen,
            };
            for (receiver, member) in &room.members {
                if *receiver == sender
                    || !member.listens
                    || !member.watching.contains(&stream)
                    || deafened(*receiver)
                {
                    continue;
                }
                if member
                    .outbound
                    .try_send(Outbound::Media(media.clone()))
                    .is_ok()
                {
                    delivered += 1;
                }
            }
            return delivered;
        }
        let Some(source) = frame.kind.source() else {
            if flags.muted {
                return 0;
            }
            for (receiver, member) in &room.members {
                let needed = !webrtc
                    || !member.webrtc
                    || unreachable.contains(receiver)
                    || member.unreachable.contains(&sender);
                let whispered_out = !whisper.is_empty() && !whisper.contains(receiver);
                if *receiver == sender
                    || !member.listens
                    || !needed
                    || whispered_out
                    || deafened(*receiver)
                {
                    continue;
                }
                if member
                    .outbound
                    .try_send(Outbound::Media(media.clone()))
                    .is_ok()
                {
                    delivered += 1;
                }
            }
            return delivered;
        };
        if !flags.publishes(source) {
            return 0;
        }
        let stream = RelayStream {
            user_id: sender,
            source,
        };
        let mut starved = false;
        for (receiver, member) in room.members.iter_mut() {
            if *receiver == sender || !member.watching.contains(&stream) {
                continue;
            }
            if member.stalled.contains(&stream) {
                if frame.is_keyframe() {
                    member.stalled.remove(&stream);
                } else {
                    starved = true;
                    continue;
                }
            }
            if member
                .outbound
                .try_send(Outbound::Media(media.clone()))
                .is_ok()
            {
                delivered += 1;
            } else {
                member.stalled.insert(stream);
                starved = true;
            }
        }
        if starved {
            room.ask_keyframe(sender, source);
        }
        delivered
    }

    pub fn member_count(&self, channel_id: ChannelId) -> usize {
        self.rooms()
            .get(&channel_id)
            .map_or(0, |room| room.members.len())
    }

    pub fn relayed_listeners(&self, channel_id: ChannelId, sender: UserId) -> usize {
        let rooms = self.rooms();
        let Some(room) = rooms.get(&channel_id) else {
            return 0;
        };
        let Some(from) = room.members.get(&sender) else {
            return 0;
        };
        room.members
            .iter()
            .filter(|(receiver, to)| {
                **receiver != sender && to.listens && needs_relay(sender, from, **receiver, to)
            })
            .count()
    }
}

struct ByteBudget {
    started: Instant,
    spent: usize,
}

impl ByteBudget {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            spent: 0,
        }
    }

    fn admit(&mut self, bytes: usize) -> bool {
        let now = Instant::now();
        if now.duration_since(self.started) >= BUDGET_WINDOW {
            self.started = now;
            self.spent = 0;
        }
        if self.spent + bytes > RELAY_BYTES_PER_SECOND {
            return false;
        }
        self.spent += bytes;
        true
    }
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    headers: axum::http::HeaderMap,
    client: Option<axum::Extension<crate::middleware::client_ip::ClientIp>>,
    State(state): State<AppState>,
) -> Response {
    if !crate::middleware::security_headers::websocket_origin_allowed(&state.http, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let network = super::admission::network_of(client.as_deref());
    match state.ws_lobby.enter(network) {
        Some(ticket) => ws
            .max_message_size(RELAY_MESSAGE_MAX_BYTES)
            .max_frame_size(RELAY_MESSAGE_MAX_BYTES)
            .on_upgrade(move |socket| async move {
                handle(socket, state, ticket).await;
            }),
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn refuse(socket: &mut WebSocket, message: &str) {
    let error = RelayServerMessage::Error {
        message: message.to_string(),
    };
    if let Ok(text) = serde_json::to_string(&error) {
        let _ = socket.send(Message::Text(text.into())).await;
    }
    let _ = socket.send(Message::Close(None)).await;
}

struct Greeting {
    user_id: UserId,
    session: SessionId,
    webrtc: bool,
    unreachable: Vec<UserId>,
}

struct AudioBudget {
    packets: super::admission::FrameBucket,
    tokens_us: f64,
    refilled: Instant,
}

impl AudioBudget {
    fn new(now: Instant) -> Self {
        Self {
            packets: super::admission::FrameBucket::new(
                AUDIO_PACKETS_PER_SECOND,
                Duration::from_secs(1),
            ),
            tokens_us: AUDIO_BURST_US,
            refilled: now,
        }
    }

    fn admit(&mut self, duration: Option<u32>, now: Instant) -> bool {
        let Some(duration) = duration else {
            return false;
        };
        let elapsed = now.saturating_duration_since(self.refilled).as_secs_f64();
        self.refilled = now;
        self.tokens_us =
            (self.tokens_us + elapsed * 1_000_000.0 * AUDIO_REFILL_PER_SECOND).min(AUDIO_BURST_US);
        let duration = f64::from(duration);
        if self.tokens_us < duration || !self.packets.take(now) {
            return false;
        }
        self.tokens_us -= duration;
        true
    }
}

fn audio_span(payload: &[u8], sealed: bool) -> Option<u32> {
    if sealed {
        is_sealed_frame(payload).then_some(SEALED_PACKET_US)
    } else {
        opus_packet_duration_us(payload)
    }
}

async fn greeted(
    socket: &mut WebSocket,
    state: &AppState,
) -> Option<Result<Greeting, &'static str>> {
    let first = tokio::time::timeout(Duration::from_millis(RELAY_HELLO_TIMEOUT_MS), socket.recv())
        .await
        .ok()??
        .ok()?;
    let Message::Text(text) = first else {
        return None;
    };
    if text.len() > RELAY_CONTROL_MAX_BYTES {
        return None;
    }
    let RelayClientMessage::Hello {
        token,
        webrtc,
        unreachable,
    } = serde_json::from_str(&text).ok()?
    else {
        return None;
    };
    let session = match sessions::authenticate(&state.db.pool, &token).await {
        Ok(Some(session)) => session,
        Ok(None) => return Some(Err("unauthorized")),
        Err(_) => return Some(Err(VOICE_RIGHTS_UNREADABLE)),
    };
    crate::auth::record_activity(state, session.session_id, session.last_seen_at).await;
    Some(Ok(Greeting {
        user_id: session.user_id,
        session: session.session_id,
        webrtc: webrtc.unwrap_or(true),
        unreachable,
    }))
}

fn control(
    state: &AppState,
    channel_id: ChannelId,
    user_id: UserId,
    connection: u64,
    text: &str,
) -> bool {
    if text.len() > RELAY_CONTROL_MAX_BYTES {
        return false;
    }
    match serde_json::from_str::<RelayClientMessage>(text) {
        Ok(RelayClientMessage::Status {
            webrtc,
            unreachable,
        }) => state
            .relay
            .set_status(channel_id, user_id, connection, webrtc, unreachable),
        Ok(RelayClientMessage::Watch { streams }) => state
            .relay
            .set_watch(channel_id, user_id, connection, streams),
        Ok(RelayClientMessage::Keyframe {
            user_id: sender,
            source,
        }) => {
            state.relay.request_keyframe(
                channel_id,
                user_id,
                RelayStream {
                    user_id: sender,
                    source,
                },
            );
            true
        }
        Ok(RelayClientMessage::Hello { .. }) => true,
        Err(_) => false,
    }
}

async fn handle(mut socket: WebSocket, state: AppState, ticket: super::admission::LobbyTicket) {
    let greeting = match greeted(&mut socket, &state).await {
        Some(Ok(greeting)) => greeting,
        refused => {
            let reason = refused.and_then(Result::err).unwrap_or("unauthorized");
            refuse(&mut socket, reason).await;
            return;
        }
    };
    let Ok(_permit) = state.relay_connections.clone().try_acquire_owned() else {
        refuse(&mut socket, super::admission::SERVER_FULL_REASON).await;
        return;
    };
    drop(ticket);
    let user_id = greeting.user_id;
    let Some(current) = state.voice.get(user_id) else {
        refuse(&mut socket, "not in a voice channel").await;
        return;
    };
    let relay_session = greeting.session;
    if current.session.is_some() && !current.held_by(relay_session) {
        refuse(&mut socket, "another device holds this voice seat").await;
        return;
    }
    let sealed = current.encrypted;
    let channel_id = current.channel_id;
    let (outbound, mut queue) = mpsc::channel(OUTBOUND_QUEUE);
    let (control_queue, mut controls) = mpsc::channel(CONTROL_QUEUE);
    let connection = state.relay.join(
        channel_id,
        user_id,
        (outbound, control_queue),
        MemberFlags::of(&current),
        state.voice.whisper_of(user_id),
    );
    state
        .relay
        .identify(channel_id, user_id, connection, relay_session);
    let place = Place {
        session: Some(relay_session),
        ..Place::of(&current)
    };
    let mut line = Line::open(&state, Want::Session(user_id, relay_session));
    let refusal = match voice_rights::read(&state, user_id, place).await {
        Ok(_) if state.voice.sits_in(user_id, channel_id) => None,
        Err(error) if error.is_failure() || matches!(error, AppError::TooManyRequests) => {
            Some(VOICE_RIGHTS_UNREADABLE)
        }
        Ok(_) | Err(_) => Some("forbidden"),
    };
    if let Some(reason) = refusal {
        state.relay.leave(channel_id, user_id, connection);
        refuse(&mut socket, reason).await;
        return;
    }
    if !greeting.webrtc || !greeting.unreachable.is_empty() {
        state.relay.set_status(
            channel_id,
            user_id,
            connection,
            greeting.webrtc,
            greeting.unreachable,
        );
    }
    let (mut sink, mut stream) = socket.split();
    let ready = RelayServerMessage::Ready {
        user_id,
        channel_id,
        audio_max_bytes: RELAY_AUDIO_MAX_BYTES,
        video_max_bytes: RELAY_VIDEO_MAX_BYTES,
    };
    let greeting = serde_json::to_string(&ready).unwrap_or_default();
    if sink.send(Message::Text(greeting.into())).await.is_err() {
        state.relay.leave(channel_id, user_id, connection);
        return;
    }
    let mut refresh = tokio::time::interval(REFRESH_INTERVAL);
    let mut ping = tokio::time::interval(PING_INTERVAL);
    let mut budget = ByteBudget::new();
    let started = Instant::now();
    let mut voice_budget = AudioBudget::new(started);
    let mut screen_budget = AudioBudget::new(started);
    let mut pictures = super::admission::FrameBucket::new(PICTURES_PER_SECOND, BUDGET_WINDOW);
    let mut control_budget = super::admission::FrameBucket::new(CONTROL_LIMIT, CONTROL_WINDOW);
    loop {
        tokio::select! {
            queued = controls.recv() => {
                let sent = match queued {
                    Some(Outbound::Control(message)) => match serde_json::to_string(&message) {
                        Ok(text) => sink.send(Message::Text(text.into())).await,
                        Err(_) => Ok(()),
                    },
                    Some(Outbound::Media(bytes)) => sink.send(Message::Binary(bytes)).await,
                    Some(Outbound::Close) | None => break,
                };
                if sent.is_err() {
                    break;
                }
            }
            queued = queue.recv() => {
                let sent = match queued {
                    Some(Outbound::Control(message)) => match serde_json::to_string(&message) {
                        Ok(text) => sink.send(Message::Text(text.into())).await,
                        Err(_) => Ok(()),
                    },
                    Some(Outbound::Media(bytes)) => sink.send(Message::Binary(bytes)).await,
                    Some(Outbound::Close) | None => break,
                };
                if sent.is_err() {
                    break;
                }
            }
            received = stream.next() => {
                match received {
                    Some(Ok(Message::Binary(bytes))) => {
                        let Some((now, whisper)) = state.voice.with_whisper(user_id).filter(|(now, _)| now.channel_id == channel_id && now.encrypted == sealed) else {
                            break;
                        };
                        if !budget.admit(bytes.len()) {
                            continue;
                        }
                        let Some(frame) = RelayUplink::parse(&bytes) else {
                            continue;
                        };
                        let span = audio_span(frame.payload, sealed);
                        let audible = match frame.kind {
                            RelayKind::Audio => voice_budget.admit(span, Instant::now()),
                            RelayKind::ScreenAudio => screen_budget.admit(span, Instant::now()),
                            RelayKind::Screen | RelayKind::Camera => {
                                pictures.take(Instant::now())
                                    && (!sealed || is_sealed_frame(frame.payload))
                            }
                        };
                        if audible {
                            state.relay.route(
                                channel_id,
                                Sender {
                                    user_id,
                                    connection,
                                    flags: MemberFlags::of(&now),
                                    whisper: &whisper,
                                },
                                &frame,
                                |listener| state.voice.get(listener).is_some_and(|heard| heard.deafened()),
                            );
                        }
                    }
                    Some(Ok(Message::Text(text))) => {
                        if !control_budget.take(Instant::now()) {
                            debug!(%user_id, "relay control messages arrive too fast, closing");
                            break;
                        }
                        if !control(&state, channel_id, user_id, connection, &text) {
                            debug!(%user_id, "relay control message ignored");
                        }
                    }
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(_)) => {}
                }
            }
            _ = refresh.tick() => {
                match state.voice.with_whisper(user_id) {
                    Some((now, whisper)) if now.channel_id == channel_id && now.encrypted == sealed => {
                        if !state.relay.refresh(channel_id, user_id, connection, MemberFlags::of(&now), &whisper) {
                            break;
                        }
                    }
                    _ => break,
                }
            }
            _ = ping.tick() => {
                if sink.send(Message::Ping(Bytes::new())).await.is_err() {
                    break;
                }
            }
            pulse = line.turned() => {
                if pulse == Pulse::Revoked {
                    break;
                }
            }
        }
    }
    state.relay.leave(channel_id, user_id, connection);
    let _ = sink.send(Message::Close(None)).await;
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::relay::{RelayDownlink, RELAY_FLAG_KEYFRAME};

    const ROOM: ChannelId = ChannelId::from_u64(500);
    const ALICE: UserId = UserId::from_u64(1);
    const BOB: UserId = UserId::from_u64(2);
    const CAROL: UserId = UserId::from_u64(3);

    struct Seat {
        connection: u64,
        queue: mpsc::Receiver<Outbound>,
    }

    fn seat(hub: &RelayHub, user: UserId, flags: MemberFlags) -> Seat {
        let (outbound, queue) = mpsc::channel(8);
        let connection = hub.join(
            ROOM,
            user,
            (outbound.clone(), outbound),
            flags,
            Arc::from(Vec::new()),
        );
        Seat { connection, queue }
    }

    fn drain(seat: &mut Seat) -> (Vec<RelayServerMessage>, Vec<Bytes>) {
        let mut controls = Vec::new();
        let mut media = Vec::new();
        while let Ok(outbound) = seat.queue.try_recv() {
            match outbound {
                Outbound::Control(message) => controls.push(message),
                Outbound::Media(bytes) => media.push(bytes),
                Outbound::Close => {}
            }
        }
        (controls, media)
    }

    fn last_demand(controls: &[RelayServerMessage]) -> Option<RelayDemand> {
        controls.iter().rev().find_map(|message| match message {
            RelayServerMessage::Demand(demand) => Some(demand.clone()),
            _ => None,
        })
    }

    fn last_peers(controls: &[RelayServerMessage]) -> Option<(Vec<UserId>, Vec<UserId>)> {
        controls.iter().rev().find_map(|message| match message {
            RelayServerMessage::Peers {
                present,
                relay_only,
            } => Some((present.clone(), relay_only.clone())),
            _ => None,
        })
    }

    fn audio(stamp: u64) -> Vec<u8> {
        RelayUplink {
            kind: RelayKind::Audio,
            flags: 0,
            timestamp_us: stamp,
            payload: &[1, 2, 3],
        }
        .encode()
    }

    fn video(kind: RelayKind, key: bool, stamp: u64) -> Vec<u8> {
        RelayUplink {
            kind,
            flags: if key { RELAY_FLAG_KEYFRAME } else { 0 },
            timestamp_us: stamp,
            payload: &[4, 5, 6, 7],
        }
        .encode()
    }

    fn send(hub: &RelayHub, user: UserId, seat: &Seat, flags: MemberFlags, bytes: &[u8]) -> usize {
        whisper(hub, user, seat, flags, &[], bytes)
    }

    fn whisper(
        hub: &RelayHub,
        user: UserId,
        seat: &Seat,
        flags: MemberFlags,
        targets: &[UserId],
        bytes: &[u8],
    ) -> usize {
        let frame = RelayUplink::parse(bytes).expect("frame");
        let from = Sender {
            user_id: user,
            connection: seat.connection,
            flags,
            whisper: targets,
        };
        hub.route(ROOM, from, &frame, |_| false)
    }

    #[test]
    fn a_speaker_seat_is_heard_by_everyone_and_never_hears_the_room() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let mut alice = seat(&hub, ALICE, quiet);
        let mut bob = seat(&hub, BOB, quiet);
        let (outbound, queue) = mpsc::channel(8);
        let connection = hub.join_speaker(ROOM, CAROL, outbound, quiet);
        let mut bot = Seat { connection, queue };
        let (controls, _) = drain(&mut alice);
        assert_eq!(
            last_peers(&controls),
            Some((vec![ALICE, BOB, CAROL], vec![CAROL]))
        );
        assert_ne!(
            last_demand(&controls).map(|demand| demand.audio),
            Some(true)
        );
        assert_eq!(hub.relayed_listeners(ROOM, CAROL), 2);
        assert_eq!(send(&hub, CAROL, &bot, quiet, &audio(5)), 2);
        assert_eq!(drain(&mut alice).1.len(), 1);
        assert_eq!(drain(&mut bob).1.len(), 1);
        assert!(hub.set_status(ROOM, BOB, bob.connection, false, Vec::new()));
        assert_eq!(send(&hub, BOB, &bob, quiet, &audio(6)), 1);
        assert_eq!(drain(&mut alice).1.len(), 1);
        assert!(drain(&mut bot).1.is_empty());
        assert!(hub.set_status(ROOM, CAROL, bot.connection, true, Vec::new()));
        assert_eq!(hub.relayed_listeners(ROOM, CAROL), 1);
        assert_eq!(send(&hub, CAROL, &bot, quiet, &audio(7)), 1);
        assert!(drain(&mut alice).1.is_empty());
        assert_eq!(drain(&mut bob).1.len(), 1);
        let muted = MemberFlags {
            muted: true,
            ..quiet
        };
        assert_eq!(send(&hub, CAROL, &bot, muted, &audio(8)), 0);
    }

    #[test]
    fn audio_flows_only_where_webrtc_does_not() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let mut alice = seat(&hub, ALICE, quiet);
        let mut bob = seat(&hub, BOB, quiet);
        let mut carol = seat(&hub, CAROL, quiet);
        let (controls, _) = drain(&mut alice);
        assert_eq!(
            last_peers(&controls),
            Some((vec![ALICE, BOB, CAROL], Vec::new()))
        );
        assert_eq!(last_demand(&controls), None);
        assert_eq!(send(&hub, ALICE, &alice, quiet, &audio(1)), 0);
        assert!(drain(&mut bob).1.is_empty());

        assert!(hub.set_status(ROOM, BOB, bob.connection, false, Vec::new()));
        let (controls, _) = drain(&mut alice);
        assert_eq!(
            last_peers(&controls),
            Some((vec![ALICE, BOB, CAROL], vec![BOB]))
        );
        assert_eq!(
            last_demand(&controls).map(|demand| demand.audio),
            Some(true)
        );
        let (controls, _) = drain(&mut bob);
        assert_eq!(
            last_demand(&controls).map(|demand| demand.audio),
            Some(true)
        );

        assert_eq!(send(&hub, ALICE, &alice, quiet, &audio(2)), 1);
        let (_, media) = drain(&mut bob);
        assert_eq!(media.len(), 1);
        let heard = RelayDownlink::parse(&media[0]).expect("downlink");
        assert_eq!(heard.sender, ALICE);
        assert_eq!(heard.kind, RelayKind::Audio);
        assert_eq!(heard.timestamp_us, 2);
        assert_eq!(heard.payload, &[1, 2, 3]);
        assert!(drain(&mut carol).1.is_empty());

        assert_eq!(send(&hub, BOB, &bob, quiet, &audio(3)), 2);
        assert_eq!(drain(&mut alice).1.len(), 1);
        assert_eq!(drain(&mut carol).1.len(), 1);

        assert!(hub.set_status(ROOM, BOB, bob.connection, true, Vec::new()));
        let (controls, _) = drain(&mut alice);
        assert_eq!(
            last_demand(&controls).map(|demand| demand.audio),
            Some(false)
        );
        assert_eq!(send(&hub, BOB, &bob, quiet, &audio(4)), 0);
    }

    #[test]
    fn whispered_audio_is_relayed_to_the_targets_only() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let mut alice = seat(&hub, ALICE, quiet);
        let mut bob = seat(&hub, BOB, quiet);
        let mut carol = seat(&hub, CAROL, quiet);
        assert!(hub.set_status(ROOM, BOB, bob.connection, false, Vec::new()));
        assert!(hub.set_status(ROOM, CAROL, carol.connection, false, Vec::new()));
        drain(&mut bob);
        drain(&mut carol);
        assert_eq!(send(&hub, ALICE, &alice, quiet, &audio(1)), 2);
        assert_eq!(drain(&mut bob).1.len(), 1);
        assert_eq!(drain(&mut carol).1.len(), 1);

        for stamp in 2..6 {
            assert_eq!(
                whisper(&hub, ALICE, &alice, quiet, &[BOB], &audio(stamp)),
                1
            );
        }
        assert_eq!(drain(&mut bob).1.len(), 4);
        assert!(drain(&mut carol).1.is_empty());

        assert!(hub.set_status(ROOM, BOB, bob.connection, true, Vec::new()));
        let (controls, _) = drain(&mut alice);
        assert_eq!(
            last_demand(&controls).map(|demand| demand.audio),
            Some(false)
        );
        assert!(hub.refresh(ROOM, ALICE, alice.connection, quiet, &[BOB]));
        assert_eq!(whisper(&hub, ALICE, &alice, quiet, &[BOB], &audio(7)), 0);
        assert!(drain(&mut carol).1.is_empty());

        assert!(hub.refresh(ROOM, ALICE, alice.connection, quiet, &[]));
        let (controls, _) = drain(&mut alice);
        assert_eq!(
            last_demand(&controls).map(|demand| demand.audio),
            Some(true)
        );
        assert_eq!(send(&hub, ALICE, &alice, quiet, &audio(8)), 1);
        assert_eq!(drain(&mut carol).1.len(), 1);
    }

    #[test]
    fn unreachable_pairs_are_bridged_in_both_directions() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let alice = seat(&hub, ALICE, quiet);
        let mut bob = seat(&hub, BOB, quiet);
        let mut carol = seat(&hub, CAROL, quiet);
        assert!(hub.set_status(ROOM, ALICE, alice.connection, true, vec![CAROL, ALICE]));
        assert_eq!(send(&hub, ALICE, &alice, quiet, &audio(1)), 1);
        assert!(drain(&mut bob).1.is_empty());
        assert_eq!(drain(&mut carol).1.len(), 1);
        assert_eq!(send(&hub, CAROL, &carol, quiet, &audio(2)), 1);
        assert_eq!(send(&hub, BOB, &bob, quiet, &audio(3)), 0);
    }

    #[test]
    fn server_mute_and_deafened_listeners_are_respected() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let alice = seat(&hub, ALICE, quiet);
        let mut bob = seat(&hub, BOB, quiet);
        let mut carol = seat(&hub, CAROL, quiet);
        assert!(hub.set_status(ROOM, ALICE, alice.connection, false, Vec::new()));
        let first = audio(1);
        let frame = RelayUplink::parse(&first).expect("frame");
        let from = Sender {
            user_id: ALICE,
            connection: alice.connection,
            flags: quiet,
            whisper: &[],
        };
        let delivered = hub.route(ROOM, from, &frame, |listener| listener == CAROL);
        assert_eq!(delivered, 1);
        assert_eq!(drain(&mut bob).1.len(), 1);
        assert!(drain(&mut carol).1.is_empty());
        let muted = MemberFlags {
            muted: true,
            ..quiet
        };
        assert_eq!(send(&hub, ALICE, &alice, muted, &audio(2)), 0);
        assert_eq!(send(&hub, ALICE, &alice, quiet, &audio(3)), 2);
    }

    #[test]
    fn video_goes_to_watchers_starting_on_a_keyframe() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let sharing = MemberFlags {
            screen: true,
            ..quiet
        };
        let mut alice = seat(&hub, ALICE, sharing);
        let mut bob = seat(&hub, BOB, quiet);
        let mut carol = seat(&hub, CAROL, quiet);
        drain(&mut alice);
        let screen = RelayStream {
            user_id: ALICE,
            source: VideoSource::Screen,
        };
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Screen, true, 1)
            ),
            0
        );
        assert!(hub.set_watch(ROOM, BOB, bob.connection, vec![screen]));
        let (controls, _) = drain(&mut alice);
        let demand = last_demand(&controls).expect("demand");
        assert!(demand.screen && !demand.camera && !demand.audio);
        assert_eq!(demand.keyframe, vec![VideoSource::Screen]);

        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Screen, false, 2)
            ),
            0
        );
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Screen, true, 3)
            ),
            1
        );
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Screen, false, 4)
            ),
            1
        );
        let (_, media) = drain(&mut bob);
        assert_eq!(media.len(), 2);
        let first = RelayDownlink::parse(&media[0]).expect("downlink");
        assert_eq!(first.kind, RelayKind::Screen);
        assert_eq!(first.flags & RELAY_FLAG_KEYFRAME, RELAY_FLAG_KEYFRAME);
        assert!(drain(&mut carol).1.is_empty());

        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                quiet,
                &video(RelayKind::Screen, true, 5)
            ),
            0
        );
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Camera, true, 6)
            ),
            0
        );
        assert!(hub.set_watch(ROOM, BOB, bob.connection, Vec::new()));
        let (controls, _) = drain(&mut alice);
        assert_eq!(
            last_demand(&controls).map(|demand| demand.screen),
            Some(false)
        );
    }

    #[test]
    fn a_slow_watcher_waits_for_the_next_keyframe() {
        let hub = RelayHub::default();
        let sharing = MemberFlags {
            camera: true,
            ..MemberFlags::default()
        };
        let mut alice = seat(&hub, ALICE, sharing);
        let mut bob = seat(&hub, BOB, MemberFlags::default());
        let camera = RelayStream {
            user_id: ALICE,
            source: VideoSource::Camera,
        };
        assert!(hub.set_watch(ROOM, BOB, bob.connection, vec![camera]));
        drain(&mut alice);
        drain(&mut bob);
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Camera, true, 1)
            ),
            1
        );
        for stamp in 2..9 {
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Camera, false, stamp),
            );
        }
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Camera, false, 9)
            ),
            0
        );
        let (_, media) = drain(&mut bob);
        assert_eq!(media.len(), 8);
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Camera, false, 10)
            ),
            0
        );
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Camera, true, 11)
            ),
            1
        );
        hub.request_keyframe(ROOM, BOB, camera);
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Camera, false, 12)
            ),
            0
        );
    }

    #[test]
    fn leaving_and_replacing_a_seat_updates_the_room() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let mut alice = seat(&hub, ALICE, quiet);
        let mut bob = seat(&hub, BOB, quiet);
        assert!(hub.set_status(ROOM, BOB, bob.connection, false, Vec::new()));
        drain(&mut alice);
        let mut again = seat(&hub, BOB, quiet);
        assert!(
            matches!(bob.queue.try_recv(), Ok(Outbound::Close)) || {
                let mut closed = false;
                while let Ok(outbound) = bob.queue.try_recv() {
                    closed |= matches!(outbound, Outbound::Close);
                }
                closed
            }
        );
        assert!(!hub.set_status(ROOM, BOB, bob.connection, false, Vec::new()));
        hub.leave(ROOM, BOB, bob.connection);
        assert_eq!(hub.member_count(ROOM), 2);
        let (controls, _) = drain(&mut alice);
        assert_eq!(last_peers(&controls), Some((vec![ALICE, BOB], Vec::new())));
        hub.leave(ROOM, BOB, again.connection);
        assert_eq!(hub.member_count(ROOM), 1);
        let (controls, _) = drain(&mut alice);
        assert_eq!(last_peers(&controls), Some((vec![ALICE], Vec::new())));
        drain(&mut again);
        hub.leave(ROOM, ALICE, alice.connection);
        assert_eq!(hub.member_count(ROOM), 0);
    }

    #[test]
    fn a_link_is_released_only_where_its_account_no_longer_sits() {
        const ELSEWHERE: ChannelId = ChannelId::from_u64(77);
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let session = SessionId::from_u64(5);
        let mut alice = seat(&hub, ALICE, quiet);
        let mut bob = seat(&hub, BOB, quiet);
        let (outbound, mut second) = mpsc::channel(8);
        let elsewhere = hub.join(
            ELSEWHERE,
            BOB,
            (outbound.clone(), outbound),
            quiet,
            Arc::from(Vec::new()),
        );
        assert!(
            hub.links_of(BOB).is_empty(),
            "an unnamed link is not listed"
        );
        hub.identify(ROOM, BOB, bob.connection, session);
        hub.identify(ROOM, BOB, bob.connection + 100, SessionId::from_u64(6));
        assert_eq!(
            hub.links_of(BOB),
            [RelayLink {
                channel_id: ROOM,
                connection: bob.connection,
                session,
            }]
        );
        drain(&mut alice);
        hub.release(BOB, |channel_id| channel_id == ROOM);
        assert_eq!(hub.member_count(ROOM), 2);
        assert_eq!(hub.member_count(ELSEWHERE), 0);
        assert!(std::iter::from_fn(|| second.try_recv().ok()).count() > 0);
        assert!(second.is_closed());
        assert!(!hub.set_status(ELSEWHERE, BOB, elsewhere, false, Vec::new()));
        hub.release(BOB, |_| false);
        assert_eq!(hub.member_count(ROOM), 1);
        drain(&mut bob);
        assert!(bob.queue.is_closed());
        let (controls, _) = drain(&mut alice);
        assert_eq!(last_peers(&controls), Some((vec![ALICE], Vec::new())));
        hub.release(ALICE, |_| true);
        assert_eq!(hub.member_count(ROOM), 1);
    }

    fn screen_audio(stamp: u64) -> Vec<u8> {
        RelayUplink {
            kind: RelayKind::ScreenAudio,
            flags: 0,
            timestamp_us: stamp,
            payload: &[7; 240],
        }
        .encode()
    }

    #[test]
    fn screen_audio_reaches_only_the_watchers_of_the_screen() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let sharing = MemberFlags {
            screen: true,
            ..quiet
        };
        let mut alice = seat(&hub, ALICE, sharing);
        let mut bob = seat(&hub, BOB, quiet);
        let mut carol = seat(&hub, CAROL, quiet);
        let screen = RelayStream {
            user_id: ALICE,
            source: VideoSource::Screen,
        };
        let camera = RelayStream {
            user_id: ALICE,
            source: VideoSource::Camera,
        };
        assert_eq!(send(&hub, ALICE, &alice, sharing, &screen_audio(1)), 0);
        assert!(hub.set_watch(ROOM, BOB, bob.connection, vec![screen]));
        assert!(hub.set_watch(ROOM, CAROL, carol.connection, vec![camera]));
        let (controls, _) = drain(&mut alice);
        assert!(last_demand(&controls).is_some_and(|demand| demand.screen && !demand.audio));
        drain(&mut bob);
        drain(&mut carol);

        assert_eq!(send(&hub, ALICE, &alice, sharing, &screen_audio(2)), 1);
        assert_eq!(send(&hub, ALICE, &alice, sharing, &screen_audio(3)), 1);
        let (_, media) = drain(&mut bob);
        assert_eq!(media.len(), 2);
        let heard = RelayDownlink::parse(&media[0]).expect("downlink");
        assert_eq!(heard.kind, RelayKind::ScreenAudio);
        assert_eq!(heard.sender, ALICE);
        assert_eq!(heard.payload.len(), 240);
        assert!(drain(&mut carol).1.is_empty());
        assert_eq!(send(&hub, ALICE, &alice, sharing, &audio(4)), 0);

        let frame = screen_audio(5);
        let parsed = RelayUplink::parse(&frame).expect("frame");
        assert_eq!(
            hub.route(
                ROOM,
                Sender {
                    user_id: ALICE,
                    connection: alice.connection,
                    flags: sharing,
                    whisper: &[],
                },
                &parsed,
                |listener| listener == BOB
            ),
            0
        );
        assert_eq!(send(&hub, ALICE, &alice, quiet, &screen_audio(6)), 0);
        let muted = MemberFlags {
            muted: true,
            ..sharing
        };
        assert_eq!(send(&hub, ALICE, &alice, muted, &screen_audio(7)), 1);
        assert_eq!(send(&hub, BOB, &bob, sharing, &screen_audio(8)), 0);
        assert!(hub.set_watch(ROOM, BOB, bob.connection, Vec::new()));
        assert_eq!(send(&hub, ALICE, &alice, sharing, &screen_audio(9)), 0);
    }

    #[test]
    fn watchers_keep_their_stream_while_the_publisher_comes_back() {
        let hub = RelayHub::default();
        let quiet = MemberFlags::default();
        let sharing = MemberFlags {
            screen: true,
            ..quiet
        };
        let mut alice = seat(&hub, ALICE, sharing);
        let mut bob = seat(&hub, BOB, quiet);
        let screen = RelayStream {
            user_id: ALICE,
            source: VideoSource::Screen,
        };
        assert!(hub.set_watch(ROOM, BOB, bob.connection, vec![screen]));
        assert_eq!(
            send(
                &hub,
                ALICE,
                &alice,
                sharing,
                &video(RelayKind::Screen, true, 1)
            ),
            1
        );
        hub.leave(ROOM, ALICE, alice.connection);
        drain(&mut alice);
        drain(&mut bob);
        assert_eq!(hub.member_count(ROOM), 1);

        let mut back = seat(&hub, ALICE, sharing);
        let (controls, _) = drain(&mut back);
        let demand = last_demand(&controls).expect("the watcher is still there");
        assert!(demand.screen);
        assert_eq!(demand.keyframe, vec![VideoSource::Screen]);
        assert_eq!(
            send(
                &hub,
                ALICE,
                &back,
                sharing,
                &video(RelayKind::Screen, false, 2)
            ),
            0
        );
        assert_eq!(send(&hub, ALICE, &back, sharing, &screen_audio(3)), 1);
        assert_eq!(
            send(
                &hub,
                ALICE,
                &back,
                sharing,
                &video(RelayKind::Screen, true, 4)
            ),
            1
        );
        assert_eq!(
            send(
                &hub,
                ALICE,
                &back,
                sharing,
                &video(RelayKind::Screen, false, 5)
            ),
            1
        );
        let (_, media) = drain(&mut bob);
        let kinds: Vec<RelayKind> = media
            .iter()
            .filter_map(|bytes| RelayDownlink::parse(bytes).map(|frame| frame.kind))
            .collect();
        assert_eq!(
            kinds,
            [RelayKind::ScreenAudio, RelayKind::Screen, RelayKind::Screen]
        );
    }

    #[test]
    fn the_byte_budget_refuses_bursts_within_a_window() {
        let mut budget = ByteBudget::new();
        assert!(budget.admit(RELAY_BYTES_PER_SECOND));
        assert!(!budget.admit(1));
        budget.started = Instant::now() - BUDGET_WINDOW;
        assert!(budget.admit(1));
    }

    #[test]
    fn sealed_audio_is_counted_by_the_packet_and_a_clear_packet_is_worth_nothing_in_a_sealed_call()
    {
        let clear = [0xF8, 0x01, 0x23, 0x45, 0x67, 0x89, 0xAB, 0xCD, 0xEF];
        let mut sealed = vec![0x5A; 20];
        sealed.extend([0x80; 8]);
        sealed.extend([0x80 | 19, 0xE2, 0xEE]);
        assert_eq!(audio_span(&clear, false), Some(20_000));
        assert_eq!(audio_span(&clear, true), None);
        assert_eq!(audio_span(&sealed, true), Some(SEALED_PACKET_US));
        let start = Instant::now();
        let mut budget = AudioBudget::new(start);
        assert!(!budget.admit(None, start));
        let seconds = 20;
        let heard = (0..seconds * 50)
            .filter(|packet| {
                budget.admit(
                    Some(SEALED_PACKET_US),
                    start + Duration::from_millis(packet * 20),
                )
            })
            .count();
        assert_eq!(heard, 1_000, "an ordinary voice is never cut");
        let mut flooded = AudioBudget::new(start);
        let passed = (0..seconds * 1_000)
            .filter(|packet| {
                flooded.admit(
                    Some(SEALED_PACKET_US),
                    start + Duration::from_millis(*packet),
                )
            })
            .count();
        assert!(passed < 1_400, "{passed} packets of a flood were relayed");
    }
}
