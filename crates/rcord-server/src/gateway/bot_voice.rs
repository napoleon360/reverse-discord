use crate::api::moderation::require_participation;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::gateway::relay::{MemberFlags, Outbound, Sender};
use crate::gateway::voice_state::{self, Admission, Occupation, VoiceFlags, VoiceState};
use crate::sfu_link::SfuFeed;
use crate::state::AppState;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use futures_util::{SinkExt, StreamExt};
use rand::RngCore;
use rcord_db::repos::{channels, roles, sessions, voice as voice_repo};
use rcord_proto::application::bot_token_of;
use rcord_proto::bot_voice::{
    admissible_bot_packet, BotVoiceClientMessage, BotVoiceServerMessage, BotVoiceServerUpdate,
    VoiceStateRefused, BOT_VOICE_ABUSE_DROPS, BOT_VOICE_ABUSE_WINDOW_SECS, BOT_VOICE_BURST,
    BOT_VOICE_BYTES_PER_SECOND, BOT_VOICE_CONTROL_MAX_BYTES, BOT_VOICE_CROWDED,
    BOT_VOICE_CROWDED_CODE, BOT_VOICE_FRAMES_PER_SECOND, BOT_VOICE_FRAME_MS,
    BOT_VOICE_HELLO_TIMEOUT_MS, BOT_VOICE_PACKET_MAX_BYTES, BOT_VOICE_PACKET_US, BOT_VOICE_PATH,
    BOT_VOICE_RECHECK_MS, BOT_VOICE_REFUSED, BOT_VOICE_REFUSED_CODE, BOT_VOICE_SPEAKING_HOLD_MS,
    BOT_VOICE_TICKET_BYTES, BOT_VOICE_TICKET_TTL_SECS, VOICE_SERVER_UPDATE, VOICE_STATE_REFUSED,
};
use rcord_proto::gateway::VoiceStateUpdate;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::moderation::{TIMED_OUT, TIMED_OUT_CODE};
use rcord_proto::relay::{RelayKind, RelayUplink};
use rcord_proto::rest::{ChannelType, VOICE_CHANNEL_FULL, VOICE_CHANNEL_FULL_CODE};
use rcord_proto::social::{VoiceSpeakingEvent, VOICE_SPEAKING};
use rcord_proto::voice::{constant_time_eq, SfuFeedOpen, VoiceMode, VoiceTarget};
use rcord_proto::{Permissions, ProtoError};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;
use tracing::debug;

pub const BOT_VOICE_ENDPOINT: &str = "/api/v1/voice/bot";
const STATE_LIMIT: u32 = 20;
const STATE_WINDOW: Duration = Duration::from_secs(10);
const JOIN_LIMIT: u32 = 20;
const JOIN_WINDOW: Duration = Duration::from_secs(60);
const OUTBOUND_QUEUE: usize = 32;
const TICK: Duration = Duration::from_millis(100);
const FEED_KEEPALIVE: Duration = Duration::from_secs(10);
const FEED_RETRY: Duration = Duration::from_secs(2);
const FEED_OPEN_TIMEOUT: Duration = Duration::from_secs(1);
const RESYNC_GAP: Duration = Duration::from_millis(60);

struct Ticket {
    digest: String,
    channel_id: ChannelId,
    expires: Instant,
}

type BotSeat = (UserId, GuildId);

#[derive(Default)]
pub struct BotVoiceHub {
    tickets: Mutex<HashMap<BotSeat, Ticket>>,
    live: Mutex<HashMap<BotSeat, u64>>,
    next: AtomicU64,
}

pub const BOT_VOICE_MAX_ENV: &str = "RCORD_BOT_VOICE_MAX";
pub const BOT_VOICE_MAX_CEILING: usize = 256;

pub fn parse_cap(raw: &str) -> anyhow::Result<usize> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(rcord_proto::bot_voice::BOT_VOICE_PER_INSTANCE);
    }
    let cap: usize = trimmed
        .parse()
        .map_err(|_| anyhow::anyhow!("{BOT_VOICE_MAX_ENV} must be a whole number"))?;
    anyhow::ensure!(
        (1..=BOT_VOICE_MAX_CEILING).contains(&cap),
        "{BOT_VOICE_MAX_ENV} must be between 1 and {BOT_VOICE_MAX_CEILING}"
    );
    Ok(cap)
}

pub fn cap_from_env() -> anyhow::Result<usize> {
    parse_cap(&std::env::var(BOT_VOICE_MAX_ENV).unwrap_or_default())
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl BotVoiceHub {
    pub fn issue(
        &self,
        bot_user_id: UserId,
        guild_id: GuildId,
        channel_id: ChannelId,
        now: Instant,
    ) -> String {
        let mut bytes = [0u8; BOT_VOICE_TICKET_BYTES];
        rand::thread_rng().fill_bytes(&mut bytes);
        let ticket = hex::encode(bytes);
        lock(&self.tickets).insert(
            (bot_user_id, guild_id),
            Ticket {
                digest: sessions::token_hash(&ticket),
                channel_id,
                expires: now + Duration::from_secs(BOT_VOICE_TICKET_TTL_SECS),
            },
        );
        ticket
    }

    pub fn redeem(
        &self,
        bot_user_id: UserId,
        ticket: &str,
        now: Instant,
    ) -> Option<(GuildId, ChannelId)> {
        let digest = sessions::token_hash(ticket);
        let mut tickets = lock(&self.tickets);
        let found = tickets
            .iter()
            .find(|((owner, _), entry)| {
                *owner == bot_user_id
                    && constant_time_eq(entry.digest.as_bytes(), digest.as_bytes())
            })
            .map(|(seat, _)| *seat);
        let Some(seat) = found else {
            tickets.retain(|(owner, _), _| *owner != bot_user_id);
            return None;
        };
        let entry = tickets.remove(&seat)?;
        (now < entry.expires).then_some((seat.1, entry.channel_id))
    }

    pub fn revoke(&self, bot_user_id: UserId) {
        lock(&self.tickets).retain(|(owner, _), _| *owner != bot_user_id);
        lock(&self.live).retain(|(owner, _), _| *owner != bot_user_id);
    }

    pub fn revoke_seat(&self, bot_user_id: UserId, guild_id: GuildId) {
        lock(&self.tickets).remove(&(bot_user_id, guild_id));
        lock(&self.live).remove(&(bot_user_id, guild_id));
    }

    pub fn attach(&self, bot_user_id: UserId, guild_id: GuildId) -> u64 {
        let connection = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        lock(&self.live).insert((bot_user_id, guild_id), connection);
        connection
    }

    pub fn holds(&self, bot_user_id: UserId, guild_id: GuildId, connection: u64) -> bool {
        lock(&self.live).get(&(bot_user_id, guild_id)) == Some(&connection)
    }

    pub fn is_live(&self, bot_user_id: UserId, guild_id: GuildId) -> bool {
        lock(&self.live).contains_key(&(bot_user_id, guild_id))
    }

    pub fn detach(&self, bot_user_id: UserId, guild_id: GuildId, connection: u64) {
        let mut live = lock(&self.live);
        if live.get(&(bot_user_id, guild_id)) == Some(&connection) {
            live.remove(&(bot_user_id, guild_id));
        }
    }
}

fn refused() -> AppError {
    AppError::Refused(ProtoError::new(BOT_VOICE_REFUSED_CODE, BOT_VOICE_REFUSED))
}

fn crowded() -> AppError {
    AppError::Proto(ProtoError::new(BOT_VOICE_CROWDED_CODE, BOT_VOICE_CROWDED))
}

fn refusal_of(error: AppError) -> (i32, String) {
    match error {
        AppError::Proto(error) | AppError::Refused(error) => (error.code, error.message),
        AppError::VoiceChannelFull => (VOICE_CHANNEL_FULL_CODE, VOICE_CHANNEL_FULL.into()),
        AppError::TimedOut(until) => (TIMED_OUT_CODE, format!("{TIMED_OUT} until {until}")),
        AppError::TooManyRequests => {
            let limited = ProtoError::rate_limited();
            (limited.code, limited.message)
        }
        AppError::NotFound => {
            let missing = ProtoError::not_found();
            (missing.code, missing.message)
        }
        _ => (BOT_VOICE_REFUSED_CODE, BOT_VOICE_REFUSED.into()),
    }
}

fn tell_refusal(
    state: &AppState,
    bot_user_id: UserId,
    guild_id: Option<GuildId>,
    channel_id: Option<ChannelId>,
    error: AppError,
) {
    let (code, message) = refusal_of(error);
    let _ = state.events.send(GatewayEvent::user(
        bot_user_id,
        VOICE_STATE_REFUSED,
        GatewayEvent::payload(&VoiceStateRefused {
            guild_id,
            channel_id,
            code,
            message,
        }),
    ));
}

fn send_ticket(state: &AppState, bot_user_id: UserId, current: &VoiceState) {
    let Some(guild_id) = current.guild_id else {
        return;
    };
    let ticket = state
        .bot_voice
        .issue(bot_user_id, guild_id, current.channel_id, Instant::now());
    let update = BotVoiceServerUpdate {
        guild_id,
        channel_id: current.channel_id,
        endpoint: BOT_VOICE_ENDPOINT.into(),
        ticket,
        expires_in_secs: BOT_VOICE_TICKET_TTL_SECS,
        mode: state.voice.mode_of(current.channel_id).unwrap_or_default(),
        frame_ms: BOT_VOICE_FRAME_MS,
        packet_max_bytes: BOT_VOICE_PACKET_MAX_BYTES,
        frames_per_second: BOT_VOICE_FRAMES_PER_SECOND,
    };
    let _ = state.events.send(GatewayEvent::user(
        bot_user_id,
        VOICE_SERVER_UPDATE,
        GatewayEvent::payload(&update),
    ));
}

pub async fn may_speak(
    state: &AppState,
    guild_id: GuildId,
    channel_id: ChannelId,
    bot_user_id: UserId,
) -> AppResult<Permissions> {
    let granted = roles::channel_permissions(&state.db.pool, guild_id, channel_id, bot_user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    if granted.contains(Permissions::VIEW_CHANNEL | Permissions::CONNECT | Permissions::SPEAK) {
        Ok(granted)
    } else {
        Err(refused())
    }
}

async fn owner_crowded(state: &AppState, bot_user_id: UserId) -> AppResult<bool> {
    let pool = &state.db.pool;
    let Some(application) = rcord_db::repos::applications::by_bot_user(pool, bot_user_id).await?
    else {
        return Ok(false);
    };
    let seated = rcord_db::repos::applications::list_for_owner(pool, application.owner_id)
        .await?
        .into_iter()
        .filter(|other| other.bot_user_id != bot_user_id)
        .filter(|other| state.voice.get(other.bot_user_id).is_some())
        .count();
    Ok(seated >= rcord_proto::bot_voice::BOT_VOICE_PER_OWNER)
}

async fn join(
    state: &AppState,
    bot_user_id: UserId,
    guild_id: Option<GuildId>,
    channel_id: ChannelId,
    flags: VoiceFlags,
) -> AppResult<VoiceState> {
    let guild_id = guild_id.ok_or_else(refused)?;
    let channel = channels::get(&state.db.pool, channel_id)
        .await?
        .filter(|channel| channel.guild_id == guild_id)
        .ok_or(AppError::NotFound)?;
    if channel.kind != ChannelType::Voice || channel.is_temp_voice_generator {
        return Err(refused());
    }
    let granted = may_speak(state, guild_id, channel_id, bot_user_id).await?;
    require_participation(state, guild_id, bot_user_id).await?;
    state.throttle(
        &format!("bot-voice-join:{bot_user_id}"),
        JOIN_LIMIT,
        JOIN_WINDOW,
    )?;
    let capacity = if channel.user_limit > 0 && !granted.grants(Permissions::MOVE_MEMBERS) {
        usize::try_from(channel.user_limit).ok()
    } else {
        None
    };
    if capacity.is_some_and(|limit| state.voice.is_full(bot_user_id, channel_id, limit)) {
        return Err(AppError::VoiceChannelFull);
    }
    if owner_crowded(state, bot_user_id).await? {
        return Err(crowded());
    }
    let preferred = if state.sfu.reachable().await {
        VoiceMode::Sfu
    } else {
        VoiceMode::P2p
    };
    let moderation = voice_repo::moderation(&state.db.pool, guild_id, bot_user_id)
        .await?
        .unwrap_or_default();
    let target = VoiceTarget::Guild {
        guild_id,
        channel_id,
    };
    let joined = state
        .voice
        .join(
            bot_user_id,
            target,
            Admission {
                moderation,
                bot: true,
                ..Admission::default()
            },
            preferred,
            None,
            capacity,
        )
        .ok_or_else(crowded)?;
    if let Some(previous) = joined.previous {
        voice_state::moved(state, bot_user_id, &previous, target, None);
    }
    if let Some(seat) = state
        .voice
        .get_in(bot_user_id, guild_id)
        .filter(|seat| seat.channel_id == channel_id)
    {
        crate::api::voice::confirm_seat(state, bot_user_id, &seat).await?;
    }
    let current = state
        .voice
        .update(bot_user_id, channel_id, flags)
        .or_else(|| state.voice.get_in(bot_user_id, guild_id))
        .ok_or(AppError::NotFound)?;
    voice_state::announce_state(state, bot_user_id, &current);
    Ok(current)
}

pub async fn update(state: &AppState, bot_user_id: UserId, data: Option<serde_json::Value>) {
    let Some(request) =
        data.and_then(|value| serde_json::from_value::<VoiceStateUpdate>(value).ok())
    else {
        tell_refusal(state, bot_user_id, None, None, refused());
        return;
    };
    if state
        .throttle(
            &format!("bot-voice-state:{bot_user_id}"),
            STATE_LIMIT,
            STATE_WINDOW,
        )
        .is_err()
    {
        tell_refusal(
            state,
            bot_user_id,
            request.guild_id,
            request.channel_id,
            AppError::TooManyRequests,
        );
        return;
    }
    if request.dm_id.is_some() {
        tell_refusal(state, bot_user_id, None, request.dm_id, refused());
        return;
    }
    let Some(channel_id) = request.channel_id else {
        match request.guild_id {
            Some(guild_id) => {
                state.bot_voice.revoke_seat(bot_user_id, guild_id);
                voice_state::leave_guild_member(state, guild_id, bot_user_id);
            }
            None => {
                state.bot_voice.revoke(bot_user_id);
                voice_state::leave(state, bot_user_id);
            }
        }
        return;
    };
    let flags = VoiceFlags {
        self_mute: request.self_mute,
        self_deaf: request.self_deaf,
        self_stream: false,
        self_video: false,
    };
    if let Some((guild_id, current)) = request.guild_id.and_then(|guild_id| {
        state
            .voice
            .get_in(bot_user_id, guild_id)
            .filter(|current| current.channel_id == channel_id)
            .map(|current| (guild_id, current))
    }) {
        voice_state::apply_flags(state, bot_user_id, channel_id, flags);
        if !state.bot_voice.is_live(bot_user_id, guild_id) {
            send_ticket(state, bot_user_id, &current);
        }
        return;
    }
    match join(state, bot_user_id, request.guild_id, channel_id, flags).await {
        Ok(current) => send_ticket(state, bot_user_id, &current),
        Err(error) => tell_refusal(
            state,
            bot_user_id,
            request.guild_id,
            Some(channel_id),
            error,
        ),
    }
}

struct Pacer {
    tokens: f64,
    refilled: Instant,
    window_start: Instant,
    bytes: usize,
    drops: u32,
    drops_since: Instant,
}

impl Pacer {
    fn new(now: Instant) -> Self {
        Self {
            tokens: f64::from(BOT_VOICE_BURST),
            refilled: now,
            window_start: now,
            bytes: 0,
            drops: 0,
            drops_since: now,
        }
    }

    fn admit(&mut self, length: usize, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.refilled).as_secs_f64();
        self.refilled = now;
        self.tokens = (self.tokens + elapsed * f64::from(BOT_VOICE_FRAMES_PER_SECOND))
            .min(f64::from(BOT_VOICE_BURST));
        if now.saturating_duration_since(self.window_start) >= Duration::from_secs(1) {
            self.window_start = now;
            self.bytes = 0;
        }
        if self.tokens < 1.0 || self.bytes + length > BOT_VOICE_BYTES_PER_SECOND {
            self.drop(now);
            return false;
        }
        self.tokens -= 1.0;
        self.bytes += length;
        true
    }

    fn drop(&mut self, now: Instant) {
        if now.saturating_duration_since(self.drops_since)
            >= Duration::from_secs(BOT_VOICE_ABUSE_WINDOW_SECS)
        {
            self.drops_since = now;
            self.drops = 0;
        }
        self.drops += 1;
    }

    fn abusive(&self) -> bool {
        self.drops > BOT_VOICE_ABUSE_DROPS
    }
}

struct Clock {
    origin: Instant,
    next_us: u64,
    last: Option<Instant>,
}

impl Clock {
    fn new(now: Instant) -> Self {
        Self {
            origin: now,
            next_us: 0,
            last: None,
        }
    }

    fn stamp(&mut self, now: Instant) -> u64 {
        if self
            .last
            .is_some_and(|last| now.saturating_duration_since(last) > RESYNC_GAP)
        {
            let elapsed = u64::try_from(now.saturating_duration_since(self.origin).as_micros())
                .unwrap_or(u64::MAX);
            self.next_us = self.next_us.max(elapsed);
        }
        self.last = Some(now);
        let stamp = self.next_us;
        self.next_us = self.next_us.saturating_add(u64::from(BOT_VOICE_PACKET_US));
        stamp
    }
}

pub async fn ws_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    client: Option<axum::Extension<crate::middleware::client_ip::ClientIp>>,
    State(state): State<AppState>,
) -> Response {
    if !crate::middleware::security_headers::websocket_origin_allowed(&state.http, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let network = super::admission::network_of(client.as_deref());
    match state.ws_lobby.enter(network) {
        Some(ticket) => ws
            .max_message_size(BOT_VOICE_CONTROL_MAX_BYTES)
            .max_frame_size(BOT_VOICE_CONTROL_MAX_BYTES)
            .on_upgrade(move |socket| async move {
                handle(socket, state, ticket).await;
            }),
        None => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn say(socket: &mut WebSocket, message: &BotVoiceServerMessage) -> bool {
    match serde_json::to_string(message) {
        Ok(text) => socket.send(Message::Text(text.into())).await.is_ok(),
        Err(_) => false,
    }
}

async fn refuse(socket: &mut WebSocket, message: &str) {
    say(
        socket,
        &BotVoiceServerMessage::Error {
            message: message.into(),
        },
    )
    .await;
    let _ = socket.send(Message::Close(None)).await;
}

async fn greeted(socket: &mut WebSocket, state: &AppState) -> Option<(UserId, GuildId, ChannelId)> {
    let first = tokio::time::timeout(
        Duration::from_millis(BOT_VOICE_HELLO_TIMEOUT_MS),
        socket.recv(),
    )
    .await
    .ok()??
    .ok()?;
    let Message::Text(text) = first else {
        return None;
    };
    let BotVoiceClientMessage::Hello { token, ticket } = serde_json::from_str(&text).ok()?;
    let secret = bot_token_of(&token)?;
    let bot = crate::auth::authenticate_bot(state, secret).await.ok()??;
    let (guild_id, channel_id) =
        state
            .bot_voice
            .redeem(bot.bot_user_id, &ticket, Instant::now())?;
    Some((bot.bot_user_id, guild_id, channel_id))
}

fn publish_speaking(state: &AppState, bot_user_id: UserId, current: &VoiceState, speaking: bool) {
    let event = VoiceSpeakingEvent {
        guild_id: current.guild_id,
        channel_id: current.channel_id,
        dm_id: None,
        user_id: bot_user_id,
        speaking,
    };
    voice_state::publish(
        state,
        current,
        VOICE_SPEAKING,
        serde_json::to_value(event).unwrap_or_default(),
    );
}

fn listeners(state: &AppState, channel_id: ChannelId) -> usize {
    state
        .voice
        .members_of(channel_id)
        .into_iter()
        .filter_map(|user_id| state.voice.get(user_id))
        .filter(|heard| !heard.bot && !heard.deafened())
        .count()
}

struct Session {
    bot_user_id: UserId,
    occupation: Occupation,
    channel_id: ChannelId,
    guild_id: GuildId,
    relay: u64,
    feed: Option<SfuFeed>,
    feed_retry: Instant,
    webrtc: bool,
    speaking: bool,
    last_frame: Option<Instant>,
}

impl Session {
    fn seated(&self, state: &AppState) -> bool {
        state
            .voice
            .occupying(self.bot_user_id, self.occupation)
            .is_some()
    }

    async fn route(&mut self, state: &AppState, current: &VoiceState, payload: &[u8], stamp: u64) {
        let sfu = state.voice.mode_of(self.channel_id) == Some(VoiceMode::Sfu);
        if !sfu {
            self.feed = None;
        } else if self.feed.is_none() && Instant::now() >= self.feed_retry {
            let open = SfuFeedOpen {
                user_id: self.bot_user_id,
                channel_id: self.channel_id,
                mute: current.muted(),
            };
            match tokio::time::timeout(FEED_OPEN_TIMEOUT, state.sfu.open_feed(&open)).await {
                Ok(Ok(feed)) => self.feed = Some(feed),
                Ok(Err(error)) => {
                    debug!(%error, bot = %self.bot_user_id, "bot audio feed not opened");
                    self.feed_retry = Instant::now() + FEED_RETRY;
                }
                Err(_) => {
                    debug!(bot = %self.bot_user_id, "bot audio feed timed out");
                    self.feed_retry = Instant::now() + FEED_RETRY;
                }
            }
        }
        if !self.seated(state) {
            self.feed = None;
            return;
        }
        if let Some(feed) = self.feed.as_mut() {
            if !feed.send(payload).await {
                self.feed = None;
                self.feed_retry = Instant::now() + FEED_RETRY;
            }
        }
        let webrtc = self.feed.is_some();
        if webrtc != self.webrtc {
            state.relay.set_status(
                self.channel_id,
                self.bot_user_id,
                self.relay,
                webrtc,
                Vec::new(),
            );
            self.webrtc = webrtc;
        }
        let frame = RelayUplink {
            kind: RelayKind::Audio,
            flags: 0,
            timestamp_us: stamp,
            payload,
        };
        state.relay.route(
            self.channel_id,
            Sender {
                user_id: self.bot_user_id,
                connection: self.relay,
                flags: MemberFlags::of(current),
                whisper: &[],
            },
            &frame,
            |listener| {
                state
                    .voice
                    .get(listener)
                    .is_some_and(|heard| heard.deafened())
            },
        );
    }

    fn hush(&mut self, state: &AppState) {
        if !self.speaking {
            return;
        }
        self.speaking = false;
        if let Some(current) = state
            .voice
            .get_in(self.bot_user_id, self.guild_id)
            .filter(|current| current.channel_id == self.channel_id)
        {
            publish_speaking(state, self.bot_user_id, &current, false);
        }
    }
}

enum Verdict {
    Stay,
    Leave,
    Move(VoiceState),
    Close,
}

async fn verdict(state: &AppState, session: &Session, connection: u64) -> Verdict {
    if !state
        .bot_voice
        .holds(session.bot_user_id, session.guild_id, connection)
    {
        return Verdict::Close;
    }
    match state.voice.get_in(session.bot_user_id, session.guild_id) {
        Some(current) if current.occupation == session.occupation => {}
        Some(moved) if moved.channel_id != session.channel_id => return Verdict::Move(moved),
        Some(_) => return Verdict::Close,
        None => return Verdict::Close,
    }
    if !presence::is_connected(session.bot_user_id) {
        return Verdict::Leave;
    }
    match may_speak(
        state,
        session.guild_id,
        session.channel_id,
        session.bot_user_id,
    )
    .await
    {
        Ok(_) => Verdict::Stay,
        Err(AppError::Sqlx(_)) => Verdict::Stay,
        Err(_) => Verdict::Leave,
    }
}

async fn handle(mut socket: WebSocket, state: AppState, ticket: super::admission::LobbyTicket) {
    let Some((bot_user_id, guild_id, channel_id)) = greeted(&mut socket, &state).await else {
        refuse(&mut socket, "unauthorized").await;
        return;
    };
    let Ok(_permit) = state.bot_voice_connections.clone().try_acquire_owned() else {
        refuse(&mut socket, super::admission::SERVER_FULL_REASON).await;
        return;
    };
    drop(ticket);
    let Some(current) = state
        .voice
        .get_in(bot_user_id, guild_id)
        .filter(|current| current.channel_id == channel_id && current.bot)
    else {
        refuse(&mut socket, "not in a voice channel").await;
        return;
    };
    if may_speak(&state, guild_id, channel_id, bot_user_id)
        .await
        .is_err()
    {
        voice_state::leave_guild_member(&state, guild_id, bot_user_id);
        refuse(&mut socket, "missing permission to speak").await;
        return;
    }
    let connection = state.bot_voice.attach(bot_user_id, guild_id);
    let (outbound, mut queue) = mpsc::channel(OUTBOUND_QUEUE);
    let relay =
        state
            .relay
            .join_speaker(channel_id, bot_user_id, outbound, MemberFlags::of(&current));
    let ready = BotVoiceServerMessage::Ready {
        user_id: bot_user_id,
        channel_id,
        mode: state.voice.mode_of(channel_id).unwrap_or_default(),
        frame_ms: BOT_VOICE_FRAME_MS,
        packet_max_bytes: BOT_VOICE_PACKET_MAX_BYTES,
        frames_per_second: BOT_VOICE_FRAMES_PER_SECOND,
    };
    let now = Instant::now();
    let occupation = current.occupation;
    let mut session = Session {
        bot_user_id,
        occupation,
        channel_id,
        guild_id,
        relay,
        feed: None,
        feed_retry: now,
        webrtc: false,
        speaking: false,
        last_frame: None,
    };
    let mut pacer = Pacer::new(now);
    let mut clock = Clock::new(now);
    let mut audience = None;
    let (mut sink, mut stream) = socket.split();
    let greeting = serde_json::to_string(&ready).unwrap_or_default();
    let mut moved = None;
    if sink.send(Message::Text(greeting.into())).await.is_ok() {
        let mut tick = tokio::time::interval(TICK);
        let mut recheck = tokio::time::interval(Duration::from_millis(BOT_VOICE_RECHECK_MS));
        let mut keepalive = tokio::time::interval(FEED_KEEPALIVE);
        loop {
            tokio::select! {
                queued = queue.recv() => {
                    if matches!(queued, Some(Outbound::Close) | None) {
                        break;
                    }
                }
                received = stream.next() => {
                    match received {
                        Some(Ok(Message::Binary(bytes))) => {
                            let now = Instant::now();
                            let Some(current) = state
                                .voice
                                .get_in(bot_user_id, guild_id)
                                .filter(|current| current.occupation == occupation)
                            else {
                                recheck.reset_immediately();
                                continue;
                            };
                            if !pacer.admit(bytes.len(), now) || !admissible_bot_packet(&bytes) {
                                if !admissible_bot_packet(&bytes) {
                                    pacer.drop(now);
                                }
                                if pacer.abusive() {
                                    let refusal = BotVoiceServerMessage::Error {
                                        message: "too many refused frames".into(),
                                    };
                                    let text = serde_json::to_string(&refusal).unwrap_or_default();
                                    let _ = sink.send(Message::Text(text.into())).await;
                                    break;
                                }
                                continue;
                            }
                            if current.muted() {
                                continue;
                            }
                            let stamp = clock.stamp(now);
                            session.route(&state, &current, &bytes, stamp).await;
                            session.last_frame = Some(now);
                            if !session.speaking {
                                session.speaking = true;
                                publish_speaking(&state, bot_user_id, &current, true);
                            }
                        }
                        Some(Ok(Message::Text(_))) | Some(Ok(Message::Ping(_))) | Some(Ok(Message::Pong(_))) => {}
                        Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    }
                }
                _ = tick.tick() => {
                    if !session.seated(&state) {
                        recheck.reset_immediately();
                    }
                    let hold = Duration::from_millis(BOT_VOICE_SPEAKING_HOLD_MS);
                    if session.speaking && session.last_frame.is_none_or(|last| last.elapsed() > hold) {
                        session.hush(&state);
                    }
                }
                _ = keepalive.tick() => {
                    if let Some(feed) = session.feed.as_mut() {
                        if !feed.keepalive().await {
                            session.feed = None;
                        }
                    }
                }
                _ = recheck.tick() => {
                    match verdict(&state, &session, connection).await {
                        Verdict::Stay => {}
                        Verdict::Close => break,
                        Verdict::Leave => {
                            voice_state::leave_guild_member(&state, guild_id, bot_user_id);
                            break;
                        }
                        Verdict::Move(current) => {
                            moved = Some(current);
                            break;
                        }
                    }
                    let heard = listeners(&state, channel_id);
                    if audience != Some(heard) {
                        audience = Some(heard);
                        let message = BotVoiceServerMessage::Listeners { count: heard };
                        let text = serde_json::to_string(&message).unwrap_or_default();
                        if sink.send(Message::Text(text.into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        }
    }
    session.hush(&state);
    session.feed = None;
    state.relay.leave(channel_id, bot_user_id, relay);
    state.bot_voice.detach(bot_user_id, guild_id, connection);
    let _ = sink.send(Message::Close(None)).await;
    if let Some(current) = moved {
        send_ticket(&state, bot_user_id, &current);
    }
    debug!(bot = %bot_user_id, channel = %channel_id, path = BOT_VOICE_PATH, "bot voice ingest closed");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tickets_are_single_use_bound_to_their_bot_and_expire() {
        let hub = BotVoiceHub::default();
        let start = Instant::now();
        let bot = UserId::from_u64(7);
        let guild = GuildId::from_u64(3);
        let other_guild = GuildId::from_u64(4);
        let channel = ChannelId::from_u64(8);
        let elsewhere = ChannelId::from_u64(9);
        let ticket = hub.issue(bot, guild, channel, start);
        assert_eq!(ticket.len(), BOT_VOICE_TICKET_BYTES * 2);
        assert_eq!(hub.redeem(UserId::from_u64(9), &ticket, start), None);
        assert_eq!(hub.redeem(bot, &ticket, start), Some((guild, channel)));
        assert_eq!(hub.redeem(bot, &ticket, start), None);
        let wrong = hub.issue(bot, guild, channel, start);
        assert_eq!(
            hub.redeem(bot, "0".repeat(wrong.len()).as_str(), start),
            None
        );
        assert_eq!(
            hub.redeem(bot, &wrong, start),
            None,
            "a forged attempt burns every pending ticket of the bot"
        );
        let late = hub.issue(bot, guild, channel, start);
        assert_eq!(
            hub.redeem(
                bot,
                &late,
                start + Duration::from_secs(BOT_VOICE_TICKET_TTL_SECS)
            ),
            None
        );
        let here = hub.issue(bot, guild, channel, start);
        let there = hub.issue(bot, other_guild, elsewhere, start);
        assert_eq!(
            hub.redeem(bot, &there, start),
            Some((other_guild, elsewhere))
        );
        assert_eq!(hub.redeem(bot, &here, start), Some((guild, channel)));
        let first = hub.attach(bot, guild);
        let second = hub.attach(bot, guild);
        let parallel = hub.attach(bot, other_guild);
        assert!(!hub.holds(bot, guild, first));
        assert!(hub.holds(bot, guild, second));
        assert!(hub.holds(bot, other_guild, parallel));
        hub.detach(bot, guild, first);
        assert!(hub.is_live(bot, guild));
        hub.detach(bot, guild, second);
        assert!(!hub.is_live(bot, guild));
        assert!(hub.is_live(bot, other_guild));
        hub.revoke_seat(bot, other_guild);
        assert!(!hub.is_live(bot, other_guild));
        let revoked = hub.issue(bot, guild, channel, start);
        hub.revoke(bot);
        assert_eq!(hub.redeem(bot, &revoked, start), None);
    }

    #[test]
    fn the_global_bot_voice_cap_is_read_and_bounded() {
        assert_eq!(
            parse_cap("").expect("default"),
            rcord_proto::bot_voice::BOT_VOICE_PER_INSTANCE
        );
        assert_eq!(parse_cap(" 2 ").expect("two"), 2);
        assert!(parse_cap("0").is_err());
        assert!(parse_cap("257").is_err());
        assert!(parse_cap("beaucoup").is_err());
    }

    #[test]
    fn the_pacer_allows_a_burst_then_fifty_frames_a_second_and_flags_abuse() {
        let start = Instant::now();
        let mut pacer = Pacer::new(start);
        for _ in 0..BOT_VOICE_BURST {
            assert!(pacer.admit(100, start));
        }
        assert!(!pacer.admit(100, start));
        let later = start + Duration::from_millis(u64::from(BOT_VOICE_FRAME_MS));
        assert!(pacer.admit(100, later));
        assert!(!pacer.admit(100, later));
        assert!(!pacer.abusive());
        let mut flooded = Pacer::new(start);
        for _ in 0..=BOT_VOICE_ABUSE_DROPS + BOT_VOICE_BURST {
            flooded.admit(100, start);
        }
        assert!(flooded.abusive());
        let mut heavy = Pacer::new(start);
        assert!(!heavy.admit(BOT_VOICE_BYTES_PER_SECOND + 1, start));
    }

    #[test]
    fn the_clock_steps_twenty_milliseconds_and_resyncs_after_a_pause() {
        let start = Instant::now();
        let mut clock = Clock::new(start);
        assert_eq!(clock.stamp(start), 0);
        assert_eq!(
            clock.stamp(start + Duration::from_millis(20)),
            u64::from(BOT_VOICE_PACKET_US)
        );
        let resumed = clock.stamp(start + Duration::from_secs(2));
        assert!(resumed >= 2_000_000);
        assert_eq!(
            clock.stamp(start + Duration::from_millis(2_020)),
            resumed + u64::from(BOT_VOICE_PACKET_US)
        );
    }
}
