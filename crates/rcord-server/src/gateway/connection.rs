use crate::discretion::Discretion;
use crate::error::AppResult;
use crate::gateway::admission::{self, AccountTicket, FrameBucket, LobbyTicket};
use crate::gateway::bots::{self, Admission, SessionSlot};
use crate::gateway::dispatcher::{Audience, GatewayEvent};
use crate::gateway::voice_rights::{self, Standing};
use crate::gateway::voice_round::Line;
use crate::gateway::voice_sight::VoiceSight;
use crate::gateway::voice_state::rounds::Pulse;
use crate::gateway::voice_verdict::Want;
use crate::gateway::{activities, activity_log, presence, resume, voice_state, whiteboard};
use crate::state::AppState;
use axum::extract::ws::{CloseFrame, Message, WebSocket};
use futures_util::stream::SplitSink;
use futures_util::{SinkExt, StreamExt};
use rcord_db::repos::applications::BotAuth;
use rcord_db::repos::{channels, friends, guilds, preferences, sessions, users};
use rcord_proto::application::{
    bot_token_of, Intents, BOT_GATEWAY_FRAME_LIMIT, BOT_GATEWAY_FRAME_WINDOW_SECS,
    BOT_STABLE_SESSION_SECS,
};
use rcord_proto::gateway::{
    GatewayFrame, Identify, Opcode, PresenceStatus, ReadyApplication, ReadyEvent, ReadyUser,
    Resume, VoiceSignal, VoiceSignalEvent, VoiceSignalRequest, VoiceStateUpdate,
    CLOSE_HEARTBEAT_TIMEOUT, CLOSE_RATE_LIMITED, CLOSE_RECONNECT_BACKOFF, CLOSE_SESSION_LAGGED,
    CLOSE_TOO_MANY_SESSIONS, HEARTBEAT_TOLERANCE,
};
use rcord_proto::ids::{ApplicationId, ChannelId, GuildId, SessionId, UserId};
use rcord_proto::moderation::SESSIONS_REVOKED;
use rcord_proto::presence::{CustomStatus, StatusUpdateRequest};
use rcord_proto::rest::{Channel, Guild};
use rcord_proto::social::{VoiceSpeakingEvent, VoiceSpeakingRequest, VOICE_SPEAKING};
use rcord_proto::voice::VOICE_RIGHTS_UPDATE;
use std::collections::HashSet;
use std::time::Duration;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{broadcast, mpsc, OwnedSemaphorePermit};
use tokio::time::Instant;
use tracing::{debug, warn};

const HUMAN_FRAME_LIMIT: u32 = 1_200;
const HUMAN_FRAME_WINDOW: Duration = Duration::from_secs(10);
const LOBBY_FRAME_LIMIT: u32 = 8;
const FLOOD_REASON: &str = "too many gateway frames, slow down";
const SWEEP_INTERVAL: Duration = Duration::from_secs(15);
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
const PARTING_LIMIT: Duration = Duration::from_secs(2);
const HEARTBEAT_TIMEOUT_REASON: &str = "heartbeat timeout";
const STREAM_INTERRUPTED_REASON: &str = "event stream interrupted, resume or identify again";
const PRESENCE_LIMIT: u32 = 5;
const PRESENCE_WINDOW: Duration = Duration::from_secs(10);
const ACTIVITY_LIMIT: u32 = crate::api::status::ACTIVITY_LIMIT;
const ACTIVITY_WINDOW: Duration = crate::api::status::ACTIVITY_WINDOW;
const CATCH_UP_ROUNDS: u32 = 3;
const VOICE_STATE_LIMIT: u32 = 30;
const VOICE_STATE_WINDOW: Duration = Duration::from_secs(10);
const SIGNAL_LIMIT: u32 = 600;
const SIGNAL_WINDOW: Duration = Duration::from_secs(10);
const SPEAKING_LIMIT: u32 = 60;
const SPEAKING_WINDOW: Duration = Duration::from_secs(10);
const MAX_SDP_BYTES: usize = 32 * 1024;
const MAX_CANDIDATE_BYTES: usize = 2 * 1024;
const MAX_MID_BYTES: usize = 64;

const BOT_FLOOD_REASON: &str = "too many gateway frames for a bot session";
const BOT_CROWDED_REASON: &str = "this bot already holds its maximum number of gateway sessions";

type Sink = SplitSink<WebSocket, Message>;

struct BotSession {
    application_id: ApplicationId,
    since: std::time::Instant,
    slot: SessionSlot,
}

#[derive(Clone, Copy)]
struct BotFilter {
    application_id: ApplicationId,
    bot_user_id: UserId,
    requested: Intents,
}

struct Admitted {
    _permit: OwnedSemaphorePermit,
    _account: Option<AccountTicket>,
}

struct Session {
    id: String,
    user_id: UserId,
    seat: SessionId,
    epoch: u64,
    inbox: mpsc::Receiver<GatewayFrame>,
    bot: Option<BotSession>,
    line: Line,
    _admitted: Admitted,
}

struct Principal {
    user_id: UserId,
    seat: SessionId,
    bot: Option<BotAuth>,
}

enum Refusal {
    Unauthorized,
    Unreadable,
    Backoff(Duration),
    Crowded,
    AccountFull,
    ServerFull,
}

struct Snapshot {
    guilds: Vec<Guild>,
    channels: Vec<Channel>,
    members: Vec<(GuildId, UserId)>,
}

enum ResumeError {
    Unauthorized,
    Unreadable,
    Expired,
    Crowded,
    Full(Refusal),
}

enum Flow {
    Continue,
    Authenticated,
    Reject,
    Disconnect,
    Close(u16, String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Closing {
    Peer,
    Rejected,
    HeartbeatTimeout,
    StreamInterrupted,
    Refused(u16, String),
}

fn text(frame: &GatewayFrame) -> Message {
    Message::Text(serde_json::to_string(frame).unwrap_or_default().into())
}

fn close_message(code: u16, reason: &str) -> Message {
    Message::Close(Some(CloseFrame {
        code,
        reason: reason.to_string().into(),
    }))
}

fn backoff_reason(wait: Duration) -> String {
    format!(
        "reconnecting too fast, retry_after={}",
        wait.as_secs()
            .saturating_add(u64::from(wait.subsec_nanos() > 0))
    )
}

fn heartbeat_window(interval_ms: u64) -> Duration {
    Duration::from_millis(interval_ms.saturating_mul(u64::from(HEARTBEAT_TOLERANCE)))
}

fn farewell(closing: Closing) -> Vec<Message> {
    match closing {
        Closing::Refused(code, reason) => vec![close_message(code, &reason)],
        Closing::Peer => Vec::new(),
        Closing::Rejected => vec![text(&GatewayFrame::invalid_session(false))],
        Closing::HeartbeatTimeout => vec![close_message(
            CLOSE_HEARTBEAT_TIMEOUT,
            HEARTBEAT_TIMEOUT_REASON,
        )],
        Closing::StreamInterrupted => vec![
            text(&GatewayFrame::reconnect()),
            close_message(CLOSE_SESSION_LAGGED, STREAM_INTERRUPTED_REASON),
        ],
    }
}

async fn deliver(sink: &mut Sink, message: Message) -> bool {
    matches!(
        tokio::time::timeout(SEND_TIMEOUT, sink.send(message)).await,
        Ok(Ok(()))
    )
}

fn admit(state: &AppState, user_id: UserId, bot: bool) -> Result<Admitted, Refusal> {
    let account = if bot {
        None
    } else {
        Some(
            state
                .ws_accounts
                .hold(user_id, admission::HUMAN_GATEWAY_SOCKETS_MAX)
                .ok_or(Refusal::AccountFull)?,
        )
    };
    let permit = state
        .ws_connections
        .clone()
        .try_acquire_owned()
        .map_err(|_| Refusal::ServerFull)?;
    Ok(Admitted {
        _permit: permit,
        _account: account,
    })
}

fn unreadable() -> Flow {
    Flow::Close(
        admission::CLOSE_TRY_AGAIN_LATER,
        admission::UNREADABLE_REASON.into(),
    )
}

fn refusal_flow(refusal: Refusal) -> Flow {
    match refusal {
        Refusal::Unauthorized => Flow::Reject,
        Refusal::Unreadable => unreadable(),
        Refusal::Backoff(wait) => Flow::Close(CLOSE_RECONNECT_BACKOFF, backoff_reason(wait)),
        Refusal::Crowded => Flow::Close(CLOSE_TOO_MANY_SESSIONS, BOT_CROWDED_REASON.into()),
        Refusal::AccountFull => Flow::Close(
            CLOSE_TOO_MANY_SESSIONS,
            admission::ACCOUNT_FULL_REASON.into(),
        ),
        Refusal::ServerFull => Flow::Close(
            admission::CLOSE_TRY_AGAIN_LATER,
            admission::SERVER_FULL_REASON.into(),
        ),
    }
}

async fn resolve(state: &AppState, token: &str) -> AppResult<Option<Principal>> {
    if let Some(secret) = bot_token_of(token) {
        let Some(bot) = crate::auth::authenticate_bot(state, secret).await? else {
            return Ok(None);
        };
        return Ok(Some(Principal {
            user_id: bot.bot_user_id,
            seat: state.next_id().await,
            bot: Some(bot),
        }));
    }
    let Some(session) = sessions::authenticate(&state.db.pool, token).await? else {
        return Ok(None);
    };
    crate::auth::record_activity(state, session.session_id, session.last_seen_at).await;
    Ok(Some(Principal {
        user_id: session.user_id,
        seat: session.session_id,
        bot: None,
    }))
}

fn open_line(state: &AppState, user_id: UserId, seat: SessionId, token: &str) -> Line {
    let want = match bot_token_of(token) {
        Some(secret) => Want::Bot(user_id, sessions::token_hash(secret)),
        None => Want::Session(user_id, seat),
    };
    Line::open(state, want)
}

fn is_cut(state: &AppState, session: &Option<Session>) -> bool {
    session
        .as_ref()
        .is_some_and(|active| state.rights.is_cut(active.user_id, active.seat))
}

fn closed_by(state: &AppState, session: &Option<Session>, pulse: Pulse) -> Option<Closing> {
    match pulse {
        Pulse::Alive => None,
        Pulse::Revoked => {
            if let Some(active) = session {
                resume::close(&active.id);
            }
            Some(Closing::Rejected)
        }
        Pulse::Unreadable => {
            if state.rights.tell_outage_once() {
                warn!("gateway sessions could not be read for too long, they are closed until the database answers");
            }
            Some(Closing::Refused(
                admission::CLOSE_TRY_AGAIN_LATER,
                admission::UNREADABLE_REASON.into(),
            ))
        }
    }
}

async fn chosen_status(state: &AppState, user_id: UserId) -> PresenceStatus {
    users::presence_status(&state.db.pool, user_id)
        .await
        .unwrap_or_default()
}

async fn stored_custom(state: &AppState, user_id: UserId) -> Option<CustomStatus> {
    users::custom_status(&state.db.pool, user_id)
        .await
        .ok()
        .flatten()
}

async fn shelter(state: &AppState, user_id: UserId) {
    let protected = rcord_db::repos::safety::is_protected(&state.db.pool, user_id)
        .await
        .unwrap_or(true);
    presence::shelter(user_id, protected);
}

async fn announce(state: &AppState, user_id: UserId, seat: SessionId) {
    shelter(state, user_id).await;
    let chosen = chosen_status(state, user_id).await;
    let custom = stored_custom(state, user_id).await;
    if presence::connect(user_id, seat, chosen, custom).is_some() {
        presence::broadcast(state, user_id).await;
        crate::online_alerts::arrived(state, user_id);
    }
}

async fn catch_up(
    state: &AppState,
    audience: &mut Audience,
    discretion: &mut Option<Discretion>,
) -> Option<broadcast::Receiver<GatewayEvent>> {
    let mut round = 1;
    loop {
        let events = state.events.subscribe();
        audience.invalidate(&state.db.pool).await;
        let discreet = match discretion {
            Some(discretion) => discretion.reload(&state.db.pool).await,
            None => true,
        };
        if round == CATCH_UP_ROUNDS || !state.events.overran(&events) {
            return discreet.then_some(events);
        }
        round += 1;
    }
}

async fn pump(
    state: AppState,
    session_id: String,
    (user_id, device): (UserId, SessionId),
    (mut audience, mut sight): (Audience, VoiceSight),
    mut events: broadcast::Receiver<GatewayEvent>,
    filter: Option<BotFilter>,
    mut discretion: Option<Discretion>,
) {
    let mut sweep = tokio::time::interval(SWEEP_INTERVAL);
    'session: loop {
        let frames = tokio::select! {
            _ = sweep.tick() => {
                if !resume::sweep(&session_id) {
                    break;
                }
                if let Some(discretion) = &mut discretion {
                    discretion.retry(&state.db.pool).await;
                }
                sight.catch_up(&state, &mut audience).await
            }
            event = events.recv() => {
                let event = match event {
                    Ok(event) => event,
                    Err(RecvError::Lagged(skipped)) => {
                        warn!(skipped, "gateway session fell behind the event stream, it resumes from a fresh snapshot");
                        crate::metrics::gateway_session_lagged();
                        let Some(level) = catch_up(&state, &mut audience, &mut discretion).await
                        else {
                            break;
                        };
                        events = level;
                        sight.restart(&state, &mut audience).await;
                        resume::interrupt(&session_id);
                        continue;
                    }
                    Err(RecvError::Closed) => break,
                };
                if event.fanout.is_some() {
                    Vec::from_iter(audience.presence_frame(&event))
                } else {
                    sight.frames(&state, &mut audience, event).await
                }
            }
        };
        for mut frame in frames {
            if voice_state::left_for_its_own_seat(&state, user_id, device, &frame) {
                continue;
            }
            if let Some(discretion) = &mut discretion {
                if !discretion.admits(&state.db.pool, &mut frame).await {
                    continue;
                }
            }
            if let Some(filter) = filter {
                let intents = state.bots.intents(filter.application_id) & filter.requested;
                if !bots::deliverable(&mut frame, intents, filter.bot_user_id) {
                    continue;
                }
            }
            if resume::record(&session_id, frame).is_none() {
                break 'session;
            }
        }
    }
    resume::close(&session_id);
    debug!("gateway session released");
}

async fn load_snapshot(state: &AppState, user_id: UserId) -> Option<Snapshot> {
    let guild_list = guilds::list_for_user(&state.db.pool, user_id).await.ok()?;
    let mut channel_list = Vec::new();
    let mut members = Vec::new();
    for guild in &guild_list {
        let listed = channels::list_guild(&state.db.pool, guild.id).await.ok()?;
        let listed = crate::api::channels::visible_to(state, guild.id, user_id, listed)
            .await
            .ok()?;
        channel_list.extend(listed);
        let joined = guilds::list_members(&state.db.pool, guild.id).await.ok()?;
        members.extend(joined.into_iter().map(|member| (guild.id, member.id)));
    }
    Some(Snapshot {
        guilds: guild_list,
        channels: channel_list,
        members,
    })
}

async fn identify(
    state: &AppState,
    data: Option<serde_json::Value>,
) -> Result<(Session, Option<PresenceStatus>), Refusal> {
    let identify = data
        .and_then(|value| serde_json::from_value::<Identify>(value).ok())
        .ok_or(Refusal::Unauthorized)?;
    let principal = resolve(state, &identify.token)
        .await
        .map_err(|_| Refusal::Unreadable)?
        .ok_or(Refusal::Unauthorized)?;
    let (user_id, seat) = (principal.user_id, principal.seat);
    let admitted = admit(state, user_id, principal.bot.is_some())?;
    let requested = identify.intents.unwrap_or_else(Intents::all);
    let bot = match principal.bot {
        Some(auth) => {
            match state
                .bots
                .admit(auth.application_id, auth.intents, std::time::Instant::now())
            {
                Admission::Admitted(slot) => Some(BotSession {
                    application_id: auth.application_id,
                    since: std::time::Instant::now(),
                    slot,
                }),
                Admission::Backoff(wait) => return Err(Refusal::Backoff(wait)),
                Admission::Crowded => return Err(Refusal::Crowded),
            }
        }
        None => None,
    };
    let user = users::find_by_id(&state.db.pool, user_id)
        .await
        .map_err(|_| Refusal::Unreadable)?
        .ok_or(Refusal::Unauthorized)?;
    let snapshot = load_snapshot(state, user_id)
        .await
        .ok_or(Refusal::Unreadable)?;
    let session_id = uuid::Uuid::new_v4().to_string();
    let events = state.events.subscribe();
    let discretion = match bot {
        Some(_) => None,
        None => Some(
            Discretion::load(&state.db.pool, user_id)
                .await
                .map_err(|_| Refusal::Unreadable)?,
        ),
    };
    let link = resume::open(&session_id, user_id);
    let chosen = chosen_status(state, user_id).await;
    let custom = stored_custom(state, user_id).await;
    shelter(state, user_id).await;
    let announced = presence::connect(user_id, seat, chosen, custom);
    let application = bot.as_ref().map(|active| ReadyApplication {
        id: active.application_id,
        intents: state.bots.intents(active.application_id) & requested,
        sessions: u32::try_from(active.slot.rank()).unwrap_or(u32::MAX),
    });
    let (ready, guild_ids) = ready_event(
        state,
        user,
        &session_id,
        snapshot,
        application,
        discretion.as_ref(),
    )
    .await;
    let sight = VoiceSight::new(user_id, &guild_ids, &ready.voice_states);
    if bot.is_none() {
        crate::changelog::spawn_changelog_check(state, user_id);
    }
    resume::record(
        &session_id,
        GatewayFrame::dispatch(0, "READY", serde_json::to_value(ready).unwrap_or_default()),
    );
    let filter = bot.as_ref().map(|active| BotFilter {
        application_id: active.application_id,
        bot_user_id: user_id,
        requested,
    });
    tokio::spawn(pump(
        state.clone(),
        session_id.clone(),
        (user_id, seat),
        (Audience::new(user_id, guild_ids), sight),
        events,
        filter,
        discretion,
    ));
    let line = open_line(state, user_id, seat, &identify.token);
    let session = Session {
        id: session_id,
        user_id,
        seat,
        epoch: link.epoch,
        inbox: link.inbox,
        bot,
        line,
        _admitted: admitted,
    };
    Ok((session, announced))
}

async fn ready_event(
    state: &AppState,
    user: rcord_proto::rest::User,
    session_id: &str,
    snapshot: Snapshot,
    application: Option<ReadyApplication>,
    discretion: Option<&Discretion>,
) -> (ReadyEvent, Vec<GuildId>) {
    let user_id = user.id;
    let guild_ids: Vec<GuildId> = snapshot.guilds.iter().map(|guild| guild.id).collect();
    let friend_ids = friends::friend_ids(&state.db.pool, user_id)
        .await
        .unwrap_or_default();
    let friend_set: HashSet<UserId> = friend_ids.iter().copied().collect();
    let now = presence::now_secs();
    let own = presence::view(user_id, presence::Viewer::Owner, now);
    let mut presences = presence::snapshot(user_id, &snapshot.members, &friend_set, now);
    presences.extend(presence::friend_snapshot(&friend_ids, now));
    let mut calls = state.voice.calls_for(user_id);
    if let Some(discretion) = discretion {
        discretion.quiet_presences(&mut presences);
        calls = discretion.quiet_calls(calls);
    }
    let read_states = crate::api::read_states::snapshot(state, user_id)
        .await
        .unwrap_or_default();
    let is_instance_admin = crate::hardening::listed_admin(state, user_id)
        .await
        .unwrap_or(false);
    let settings = preferences::settings(&state.db.pool, user_id)
        .await
        .unwrap_or_default();
    let emojis = rcord_db::repos::emojis::list_for_user(&state.db.pool, user_id)
        .await
        .unwrap_or_default();
    let bookmarks = rcord_db::repos::bookmarks::keys(&state.db.pool, user_id)
        .await
        .unwrap_or_default();
    let online_alerts = if application.is_some() {
        Vec::new()
    } else {
        rcord_db::repos::online_alerts::list(&state.db.pool, user_id)
            .await
            .unwrap_or_default()
    };
    let close_friends = rcord_db::repos::close_friends::list(&state.db.pool, user_id)
        .await
        .unwrap_or_default();
    let reminders = crate::api::reminders::visible(state, user_id)
        .await
        .unwrap_or_default();
    let saved_channel_id = rcord_db::repos::dms::saved_channel_id(&state.db.pool, user_id)
        .await
        .ok()
        .flatten();
    let hidden_muted_guilds =
        rcord_db::repos::channel_prefs::hidden_guilds(&state.db.pool, user_id)
            .await
            .unwrap_or_default();
    let screening_pending = rcord_db::repos::screening::pending_guilds(&state.db.pool, user_id)
        .await
        .unwrap_or_default();
    let safety = match discretion {
        Some(_) => rcord_db::repos::safety::settings(&state.db.pool, user_id)
            .await
            .ok(),
        None => None,
    };
    let visible: HashSet<ChannelId> = snapshot.channels.iter().map(|room| room.id).collect();
    let mut voice_states = state.voice.visible_to(&guild_ids, Some(user_id));
    voice_states.retain(|seat| {
        seat.guild_id.is_none()
            || seat.user_id == user_id
            || seat.channel_id.is_some_and(|room| visible.contains(&room))
    });
    let ready = ReadyEvent {
        session_id: session_id.to_string(),
        resume_gateway_url: "/gateway".into(),
        user: ReadyUser {
            id: user.id,
            username: user.username,
            is_instance_admin,
            status: presence::visible(user_id),
            custom_status: own.custom_status,
            activities: own.activities,
            bot: application.is_some(),
            official: user.official,
        },
        presences,
        voice_states,
        guilds: snapshot.guilds,
        channels: snapshot.channels,
        read_states,
        settings,
        calls,
        emojis,
        bookmarks,
        close_friends,
        reminders,
        saved_channel_id,
        application,
        hidden_muted_guilds,
        screening_pending,
        online_alerts,
        ignored_user_ids: discretion
            .map(Discretion::ignored_user_ids)
            .unwrap_or_default(),
        message_request_ids: discretion.map(Discretion::held_dm_ids).unwrap_or_default(),
        safety,
    };
    (ready, guild_ids)
}

async fn fresh_ready(state: &AppState, active: &Session) -> Option<GatewayFrame> {
    let user = users::find_by_id(&state.db.pool, active.user_id)
        .await
        .ok()
        .flatten()?;
    let snapshot = load_snapshot(state, active.user_id).await?;
    let application = active.bot.as_ref().map(|bot| ReadyApplication {
        id: bot.application_id,
        intents: state.bots.intents(bot.application_id),
        sessions: u32::try_from(state.bots.open_sessions(bot.application_id)).unwrap_or(u32::MAX),
    });
    let discretion = match active.bot {
        Some(_) => None,
        None => Some(
            Discretion::load(&state.db.pool, active.user_id)
                .await
                .ok()?,
        ),
    };
    let (ready, _) = ready_event(
        state,
        user,
        &active.id,
        snapshot,
        application,
        discretion.as_ref(),
    )
    .await;
    Some(GatewayFrame::dispatch(
        0,
        "READY",
        serde_json::to_value(ready).unwrap_or_default(),
    ))
}

async fn resume_session(
    state: &AppState,
    data: Option<serde_json::Value>,
) -> Result<(Session, Vec<GatewayFrame>, bool), ResumeError> {
    let request = data
        .and_then(|value| serde_json::from_value::<Resume>(value).ok())
        .ok_or(ResumeError::Unauthorized)?;
    let principal = resolve(state, &request.token)
        .await
        .map_err(|_| ResumeError::Unreadable)?
        .ok_or(ResumeError::Unauthorized)?;
    let (user_id, seat) = (principal.user_id, principal.seat);
    let admitted = admit(state, user_id, principal.bot.is_some()).map_err(ResumeError::Full)?;
    let bot = match principal.bot {
        Some(auth) => {
            let slot = state
                .bots
                .occupy(auth.application_id)
                .ok_or(ResumeError::Crowded)?;
            Some(BotSession {
                application_id: auth.application_id,
                since: std::time::Instant::now(),
                slot,
            })
        }
        None => None,
    };
    let link =
        resume::attach(&request.session_id, user_id, request.seq).ok_or(ResumeError::Expired)?;
    let line = open_line(state, user_id, seat, &request.token);
    let session = Session {
        id: request.session_id,
        user_id,
        seat,
        epoch: link.epoch,
        inbox: link.inbox,
        bot,
        line,
        _admitted: admitted,
    };
    Ok((session, link.missed, link.fresh))
}

fn presence_bucket(user_id: UserId, request: &StatusUpdateRequest) -> (String, u32, Duration) {
    if request.only_activities() {
        (
            format!("activity:{user_id}"),
            ACTIVITY_LIMIT,
            ACTIVITY_WINDOW,
        )
    } else {
        (
            format!("presence:{user_id}"),
            PRESENCE_LIMIT,
            PRESENCE_WINDOW,
        )
    }
}

async fn update_presence(
    state: &AppState,
    user_id: UserId,
    seat: SessionId,
    data: Option<serde_json::Value>,
) {
    let Some(request) = data
        .and_then(|value| serde_json::from_value::<StatusUpdateRequest>(value).ok())
        .filter(|request| !request.is_empty())
    else {
        warn!("invalid presence update");
        return;
    };
    let (key, limit, window) = presence_bucket(user_id, &request);
    if state.throttle(&key, limit, window).is_err() {
        return;
    }
    if let Err(error) = crate::api::status::apply(state, user_id, seat, request).await {
        warn!(%error, "presence update refused");
    }
}

async fn update_voice_state(
    state: &AppState,
    user_id: UserId,
    device: SessionId,
    data: Option<serde_json::Value>,
) {
    let Some(request) =
        data.and_then(|value| serde_json::from_value::<VoiceStateUpdate>(value).ok())
    else {
        warn!("invalid voice state update");
        return;
    };
    let key = format!("voice-state:{user_id}");
    if state
        .throttle(&key, VOICE_STATE_LIMIT, VOICE_STATE_WINDOW)
        .is_err()
    {
        return;
    }
    let seat = state.voice.get(user_id);
    if seat.as_ref().is_some_and(|seat| !seat.held_by(device)) {
        return;
    }
    let Some(channel_id) = request.channel_id.or(request.dm_id) else {
        voice_state::leave(state, user_id);
        return;
    };
    let Some(current) = seat.filter(|current| current.channel_id == channel_id) else {
        return;
    };
    let shown = current.flags();
    let wanted = voice_state::VoiceFlags {
        self_mute: request.self_mute,
        self_deaf: request.self_deaf,
        self_stream: request.self_stream,
        self_video: request.self_video,
    };
    if wanted.enables_video_over(&shown) {
        let already = voice_state::VoiceFlags {
            self_stream: wanted.self_stream && shown.self_stream,
            self_video: wanted.self_video && shown.self_video,
            ..wanted
        };
        let cut = state.voice.update(user_id, channel_id, already);
        if let Some(updated) = &cut {
            voice_state::sync_sfu(state, user_id, updated);
        }
        let confirmed = voice_rights::confirm(state, user_id, user_id, &current).await;
        let allowed = matches!(confirmed, Standing::Kept(seat) if seat.may_stream);
        if let Some(seat) = state.voice.occupying(user_id, current.occupation) {
            let granted = voice_state::VoiceFlags {
                self_stream: wanted.self_stream && allowed || already.self_stream,
                self_video: wanted.self_video && allowed || already.self_video,
                ..seat.flags()
            };
            if cut.is_some() && seat.flags() == granted {
                voice_state::announce(state, user_id, &seat);
            }
            voice_state::apply_flags(state, user_id, channel_id, granted);
        }
    } else {
        voice_state::apply_flags(state, user_id, channel_id, wanted);
    }
    if let Some(targets) = request.whisper_targets.as_deref() {
        if let Err(refusal) = voice_state::apply_whisper(state, user_id, channel_id, targets).await
        {
            debug!(%user_id, reason = refusal.reason(), "whisper refused");
        }
    }
}

fn signal_within_limits(signal: &VoiceSignal) -> bool {
    match signal {
        VoiceSignal::Offer { sdp } | VoiceSignal::Answer { sdp } => {
            !sdp.is_empty() && sdp.len() <= MAX_SDP_BYTES
        }
        VoiceSignal::Candidate {
            candidate, sdp_mid, ..
        } => {
            candidate.len() <= MAX_CANDIDATE_BYTES
                && sdp_mid
                    .as_ref()
                    .is_none_or(|mid| mid.len() <= MAX_MID_BYTES)
        }
    }
}

fn relay_voice_signal(
    state: &AppState,
    user_id: UserId,
    device: SessionId,
    data: Option<serde_json::Value>,
) {
    let Some(request) =
        data.and_then(|value| serde_json::from_value::<VoiceSignalRequest>(value).ok())
    else {
        warn!("invalid voice signal");
        return;
    };
    if request.user_id == user_id || !signal_within_limits(&request.signal) {
        return;
    }
    let (Some(own), Some(peer)) = (state.voice.get(user_id), state.voice.get(request.user_id))
    else {
        return;
    };
    if own.channel_id != peer.channel_id || own.on_stage() || !own.held_by(device) {
        return;
    }
    let key = format!("signal:{user_id}");
    if state.throttle(&key, SIGNAL_LIMIT, SIGNAL_WINDOW).is_err() {
        return;
    }
    let event = VoiceSignalEvent {
        guild_id: own.guild_id,
        channel_id: own.channel_id,
        dm_id: own.dm_id(),
        user_id,
        signal: request.signal,
    };
    let _ = state.events.send(GatewayEvent::user(
        request.user_id,
        "VOICE_SIGNAL",
        serde_json::to_value(&event).unwrap_or_default(),
    ));
}

fn relay_voice_speaking(state: &AppState, user_id: UserId, data: Option<serde_json::Value>) {
    let Some(request) =
        data.and_then(|value| serde_json::from_value::<VoiceSpeakingRequest>(value).ok())
    else {
        warn!("invalid voice speaking update");
        return;
    };
    let Some((own, whisper)) = state.voice.with_whisper(user_id) else {
        return;
    };
    if request.speaking && own.muted() {
        return;
    }
    let key = format!("speaking:{user_id}");
    if state
        .throttle(&key, SPEAKING_LIMIT, SPEAKING_WINDOW)
        .is_err()
    {
        return;
    }
    let event = VoiceSpeakingEvent {
        guild_id: own.guild_id,
        channel_id: own.channel_id,
        dm_id: own.dm_id(),
        user_id,
        speaking: request.speaking,
    };
    let payload = serde_json::to_value(event).unwrap_or_default();
    if whisper.is_empty() {
        voice_state::publish_in_channel(state, &own, VOICE_SPEAKING, payload);
        return;
    }
    let present: Vec<UserId> = whisper
        .iter()
        .copied()
        .filter(|target| {
            state
                .voice
                .get(*target)
                .is_some_and(|heard| heard.channel_id == own.channel_id)
        })
        .collect();
    for delivery in GatewayEvent::users(&present, VOICE_SPEAKING, &payload) {
        let _ = state.events.send(delivery);
    }
}

async fn on_frame(
    state: &AppState,
    sink: &mut Sink,
    session: &mut Option<Session>,
    frame: GatewayFrame,
) -> Flow {
    let authenticated = session.as_ref().map(|active| active.user_id);
    let bot = session.as_ref().is_some_and(|active| active.bot.is_some());
    let human_only = [
        Opcode::VOICE_STATE_UPDATE,
        Opcode::VOICE_SIGNAL,
        Opcode::VOICE_SPEAKING,
        Opcode::WHITEBOARD_OP,
        Opcode::ACTIVITY_ACTION,
        Opcode::ACTIVITY_STATE_PATCH,
        Opcode::VOICE_MLS_KEY_PACKAGE,
        Opcode::VOICE_MLS_COMMIT,
        Opcode::VOICE_MLS_GROUP_INFO,
        Opcode::VOICE_MLS_FAILURE,
        Opcode::VOICE_MLS_WITHDRAW,
    ];
    if bot && frame.op == Opcode::VOICE_STATE_UPDATE {
        if let Some(user_id) = authenticated {
            super::bot_voice::update(state, user_id, frame.d).await;
        }
        return Flow::Continue;
    }
    if bot && human_only.contains(&frame.op) {
        return Flow::Continue;
    }
    match (frame.op, authenticated) {
        (Opcode::HEARTBEAT, _) => {
            if deliver(sink, text(&GatewayFrame::heartbeat_ack())).await {
                Flow::Continue
            } else {
                Flow::Disconnect
            }
        }
        (Opcode::IDENTIFY, None) => match identify(state, frame.d).await {
            Ok((identified, announced)) => {
                if announced.is_some() {
                    presence::broadcast(state, identified.user_id).await;
                    crate::online_alerts::arrived(state, identified.user_id);
                }
                if identified.bot.is_none() {
                    activities::reconnected(state, identified.user_id);
                }
                *session = Some(identified);
                Flow::Authenticated
            }
            Err(refusal) => refusal_flow(refusal),
        },
        (Opcode::RESUME, None) => match resume_session(state, frame.d).await {
            Ok((resumed, missed, fresh)) => {
                let session_id = resumed.id.clone();
                let user_id = resumed.user_id;
                let bot_session = resumed.bot.is_some();
                announce(state, resumed.user_id, resumed.seat).await;
                if fresh {
                    let Some(ready) = fresh_ready(state, &resumed).await else {
                        resume::close(&session_id);
                        return unreadable();
                    };
                    if !deliver(sink, text(&ready)).await {
                        return Flow::Disconnect;
                    }
                }
                *session = Some(resumed);
                for replayed in &missed {
                    if replayed.t.as_deref() == Some(SESSIONS_REVOKED) {
                        continue;
                    }
                    if !deliver(sink, text(replayed)).await {
                        return Flow::Disconnect;
                    }
                    crate::metrics::message_dispatched();
                }
                resume::record(
                    &session_id,
                    GatewayFrame::dispatch(0, "RESUMED", serde_json::json!({})),
                );
                if !bot_session {
                    activities::reconnected(state, user_id);
                    activities::resync(state, user_id);
                }
                Flow::Authenticated
            }
            Err(ResumeError::Expired) => {
                if deliver(sink, text(&GatewayFrame::invalid_session(false))).await {
                    Flow::Continue
                } else {
                    Flow::Disconnect
                }
            }
            Err(ResumeError::Unauthorized) => Flow::Reject,
            Err(ResumeError::Unreadable) => unreadable(),
            Err(ResumeError::Crowded) => {
                Flow::Close(CLOSE_TOO_MANY_SESSIONS, BOT_CROWDED_REASON.into())
            }
            Err(ResumeError::Full(refusal)) => refusal_flow(refusal),
        },
        (Opcode::PRESENCE_UPDATE, Some(user_id)) => {
            let seat = session.as_ref().map(|active| active.seat);
            if let Some(seat) = seat {
                update_presence(state, user_id, seat, frame.d).await;
            }
            Flow::Continue
        }
        (Opcode::VOICE_STATE_UPDATE, Some(user_id)) => {
            if let Some(device) = session.as_ref().map(|active| active.seat) {
                update_voice_state(state, user_id, device, frame.d).await;
            }
            Flow::Continue
        }
        (Opcode::VOICE_SIGNAL, Some(user_id)) => {
            if let Some(device) = session.as_ref().map(|active| active.seat) {
                relay_voice_signal(state, user_id, device, frame.d);
            }
            Flow::Continue
        }
        (Opcode::VOICE_SPEAKING, Some(user_id)) => {
            relay_voice_speaking(state, user_id, frame.d);
            Flow::Continue
        }
        (Opcode::WHITEBOARD_OP, Some(user_id)) => {
            whiteboard::relay(state, user_id, frame.d);
            Flow::Continue
        }
        (Opcode::ACTIVITY_ACTION, Some(user_id)) => {
            activities::relay_action(state, user_id, frame.d);
            Flow::Continue
        }
        (Opcode::ACTIVITY_STATE_PATCH, Some(user_id)) => {
            activities::relay_patch(state, user_id, frame.d);
            Flow::Continue
        }
        (Opcode::VOICE_MLS_KEY_PACKAGE, Some(user_id)) => {
            if let Some(active) = session.as_ref() {
                let sender = super::voice_mls::Sender {
                    user_id,
                    device: active.seat,
                    connection: &active.id,
                };
                super::voice_mls::key_package(state, sender, frame.d);
            }
            Flow::Continue
        }
        (Opcode::VOICE_MLS_COMMIT, Some(user_id)) => {
            if let Some(active) = session.as_ref() {
                let sender = super::voice_mls::Sender {
                    user_id,
                    device: active.seat,
                    connection: &active.id,
                };
                super::voice_mls::commit(state, sender, frame.d);
            }
            Flow::Continue
        }
        (Opcode::VOICE_MLS_GROUP_INFO, Some(user_id)) => {
            if let Some(active) = session.as_ref() {
                let sender = super::voice_mls::Sender {
                    user_id,
                    device: active.seat,
                    connection: &active.id,
                };
                super::voice_mls::group_info(state, sender, frame.d);
            }
            Flow::Continue
        }
        (Opcode::VOICE_MLS_FAILURE, Some(user_id)) => {
            if let Some(active) = session.as_ref() {
                let sender = super::voice_mls::Sender {
                    user_id,
                    device: active.seat,
                    connection: &active.id,
                };
                super::voice_mls::failure(state, sender, frame.d);
            }
            Flow::Continue
        }
        (Opcode::VOICE_MLS_WITHDRAW, Some(user_id)) => {
            if let Some(active) = session.as_ref() {
                let sender = super::voice_mls::Sender {
                    user_id,
                    device: active.seat,
                    connection: &active.id,
                };
                super::voice_mls::withdraw(state, sender);
            }
            Flow::Continue
        }
        _ => Flow::Continue,
    }
}

async fn part_from_voice(state: &AppState, sink: &mut Sink, active: &mut Session) {
    if !voice_rights::suspend_device(state, active.user_id, active.seat) {
        return;
    }
    let parting = async {
        while let Some(frame) = active.inbox.recv().await {
            if frame.t.as_deref() == Some(SESSIONS_REVOKED) {
                continue;
            }
            let told = frame.t.as_deref() == Some(VOICE_RIGHTS_UPDATE);
            if !deliver(sink, text(&frame)).await || told {
                break;
            }
        }
    };
    if tokio::time::timeout(PARTING_LIMIT, parting).await.is_err() {
        debug!("a suspended place could not be told before the gateway closed");
    }
}

enum Heard {
    Frame(Option<GatewayFrame>),
    Turned(Pulse),
}

async fn next_heard(session: &mut Option<Session>) -> Heard {
    match session {
        Some(active) => tokio::select! {
            biased;
            pulse = active.line.turned() => Heard::Turned(pulse),
            frame = active.inbox.recv() => Heard::Frame(frame),
        },
        None => std::future::pending().await,
    }
}

pub async fn handle(socket: WebSocket, state: AppState, ticket: LobbyTicket) {
    let (mut sink, mut stream) = socket.split();
    let hello = GatewayFrame::hello(state.config.gateway_heartbeat_ms);
    if !deliver(&mut sink, text(&hello)).await {
        return;
    }

    let mut lobby = Some(ticket);
    let mut bucket = FrameBucket::new(LOBBY_FRAME_LIMIT, admission::IDENTIFY_DEADLINE);
    let mut invalid_frames: u32 = 0;
    let mut session: Option<Session> = None;
    let deadline = tokio::time::sleep(admission::IDENTIFY_DEADLINE);
    tokio::pin!(deadline);
    let silence = heartbeat_window(state.config.gateway_heartbeat_ms);
    let pulse = tokio::time::sleep(silence);
    tokio::pin!(pulse);

    let closing = loop {
        tokio::select! {
            _ = &mut deadline, if session.is_none() => break Closing::Rejected,
            _ = &mut pulse => break Closing::HeartbeatTimeout,
            incoming = stream.next() => {
                let Some(Ok(msg)) = incoming else { break Closing::Peer };
                if !bucket.take(std::time::Instant::now()) {
                    break Closing::Refused(CLOSE_RATE_LIMITED, FLOOD_REASON.into());
                }
                let Message::Text(payload) = msg else { continue };
                let Ok(frame) = serde_json::from_str::<GatewayFrame>(&payload) else {
                    invalid_frames = invalid_frames.saturating_add(1);
                    if invalid_frames == 1 {
                        warn!("invalid gateway frame");
                    } else {
                        debug!(invalid_frames, "invalid gateway frame");
                    }
                    continue;
                };
                if frame.op == Opcode::HEARTBEAT {
                    pulse.as_mut().reset(Instant::now() + silence);
                }
                let flooded = session.as_ref().is_some_and(|active| {
                    active.bot.is_some()
                        && !state.rate_limiter.allow(
                            &format!("bot-gateway:{}", active.id),
                            BOT_GATEWAY_FRAME_LIMIT,
                            Duration::from_secs(BOT_GATEWAY_FRAME_WINDOW_SECS),
                        )
                });
                if flooded {
                    break Closing::Refused(CLOSE_RATE_LIMITED, BOT_FLOOD_REASON.into());
                }
                match on_frame(&state, &mut sink, &mut session, frame).await {
                    Flow::Continue => {}
                    Flow::Authenticated => {
                        drop(lobby.take());
                        bucket = FrameBucket::new(HUMAN_FRAME_LIMIT, HUMAN_FRAME_WINDOW);
                    }
                    Flow::Reject => break Closing::Rejected,
                    Flow::Disconnect => break Closing::Peer,
                    Flow::Close(code, reason) => break Closing::Refused(code, reason),
                }
            }
            heard = next_heard(&mut session) => {
                let outbound = match heard {
                    Heard::Frame(outbound) => outbound,
                    Heard::Turned(pulse) => match closed_by(&state, &session, pulse) {
                        Some(closing) => break closing,
                        None => continue,
                    },
                };
                let Some(frame) = outbound else { break Closing::StreamInterrupted };
                if frame.t.as_deref() == Some(SESSIONS_REVOKED) {
                    if is_cut(&state, &session) {
                        break closed_by(&state, &session, Pulse::Revoked).unwrap_or(Closing::Rejected);
                    }
                    if let Some(active) = &session {
                        active.line.ask_again();
                    }
                    continue;
                }
                if !deliver(&mut sink, text(&frame)).await {
                    break Closing::Peer;
                }
                crate::metrics::message_dispatched();
            }
        }
    };

    let unread =
        matches!(&closing, Closing::Refused(_, reason) if reason == admission::UNREADABLE_REASON);
    if closing == Closing::HeartbeatTimeout {
        crate::metrics::gateway_heartbeat_timeout();
    }
    if let Some(active) = session.as_mut().filter(|_| unread) {
        part_from_voice(&state, &mut sink, active).await;
    }
    for message in farewell(closing) {
        if !deliver(&mut sink, message).await {
            break;
        }
    }

    if let Some(active) = session {
        if let Some(bot) = &active.bot {
            if bot.since.elapsed() >= Duration::from_secs(BOT_STABLE_SESSION_SECS) {
                state.bots.settle(bot.application_id);
            }
        }
        resume::detach(&active.id, active.epoch);
        let departure = presence::disconnect(active.user_id, active.seat);
        if departure == presence::Departure::Offline {
            crate::online_alerts::departed(&state, active.user_id);
        }
        if departure != presence::Departure::Quiet {
            presence::broadcast(&state, active.user_id).await;
        }
        if !presence::seat_connected(active.user_id, active.seat) {
            let ended = activity_log::close_seat(active.user_id, active.seat, presence::now_secs());
            activity_log::persist(&state, active.user_id, ended).await;
        }
        if !presence::is_connected(active.user_id) {
            activities::disconnected(&state, active.user_id);
            if unread {
                voice_rights::suspend_person(&state, active.user_id);
            } else {
                voice_state::cut_off(&state, active.user_id);
            }
            whiteboard::forget(&state, active.user_id);
        }
    }
    debug!("gateway connection closed");
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::sync::broadcast::error::TryRecvError;

    fn close_code(message: &Message) -> Option<u16> {
        match message {
            Message::Close(Some(frame)) => Some(frame.code),
            _ => None,
        }
    }

    fn opcode(message: &Message) -> Option<u64> {
        match message {
            Message::Text(payload) => serde_json::from_str::<serde_json::Value>(payload.as_str())
                .ok()
                .and_then(|frame| frame["op"].as_u64()),
            _ => None,
        }
    }

    #[test]
    fn connections_are_closed_after_two_silent_heartbeat_intervals() {
        assert_eq!(heartbeat_window(45_000), Duration::from_secs(90));
        assert_eq!(heartbeat_window(150), Duration::from_millis(300));
        assert_eq!(heartbeat_window(u64::MAX), Duration::from_millis(u64::MAX));
    }

    #[test]
    fn each_closing_reason_has_its_own_farewell() {
        assert!(farewell(Closing::Peer).is_empty());

        let rejected = farewell(Closing::Rejected);
        assert_eq!(rejected.len(), 1);
        assert_eq!(opcode(&rejected[0]), Some(9));

        let silent = farewell(Closing::HeartbeatTimeout);
        assert_eq!(silent.len(), 1);
        assert_eq!(close_code(&silent[0]), Some(CLOSE_HEARTBEAT_TIMEOUT));

        let refused = farewell(Closing::Refused(
            CLOSE_RECONNECT_BACKOFF,
            backoff_reason(Duration::from_millis(1_500)),
        ));
        assert_eq!(refused.len(), 1);
        assert_eq!(close_code(&refused[0]), Some(CLOSE_RECONNECT_BACKOFF));
        match &refused[0] {
            Message::Close(Some(frame)) => {
                assert_eq!(
                    frame.reason.as_str(),
                    "reconnecting too fast, retry_after=2"
                );
            }
            other => panic!("expected a close frame, got {other:?}"),
        }

        let lagged = farewell(Closing::StreamInterrupted);
        assert_eq!(lagged.len(), 2);
        assert_eq!(opcode(&lagged[0]), Some(7));
        assert_eq!(close_code(&lagged[1]), Some(CLOSE_SESSION_LAGGED));
        match &lagged[1] {
            Message::Close(Some(frame)) => {
                assert_eq!(frame.reason.as_str(), STREAM_INTERRUPTED_REASON);
            }
            other => panic!("expected a close frame, got {other:?}"),
        }
    }

    #[test]
    fn oversized_or_empty_signals_are_refused() {
        let offer = |sdp: String| VoiceSignal::Offer { sdp };
        assert!(signal_within_limits(&offer("v=0".into())));
        assert!(!signal_within_limits(&offer(String::new())));
        assert!(signal_within_limits(&offer("a".repeat(MAX_SDP_BYTES))));
        assert!(!signal_within_limits(&offer("a".repeat(MAX_SDP_BYTES + 1))));
        assert!(!signal_within_limits(&VoiceSignal::Answer {
            sdp: String::new()
        }));

        let candidate = |candidate: String, sdp_mid: Option<String>| VoiceSignal::Candidate {
            candidate,
            sdp_mid,
            sdp_mline_index: Some(0),
        };
        assert!(signal_within_limits(&candidate(String::new(), None)));
        assert!(signal_within_limits(&candidate(
            "candidate:1 1 udp 1 192.0.2.1 9 typ host".into(),
            Some("0".into())
        )));
        assert!(!signal_within_limits(&candidate(
            "c".repeat(MAX_CANDIDATE_BYTES + 1),
            None
        )));
        assert!(!signal_within_limits(&candidate(
            String::new(),
            Some("m".repeat(MAX_MID_BYTES + 1))
        )));
    }

    async fn narrow_state(buffer: usize) -> AppState {
        let config = crate::config::Config {
            http_bind: std::net::SocketAddr::from(([127, 0, 0, 1], 0)),
            database_url: "sqlite::memory:".into(),
            attachment_dir: std::env::temp_dir(),
            data_dir: std::env::temp_dir(),
            public_host: "127.0.0.1".into(),
            voice_public_port: 50_000,
            session_ttl_secs: 3_600,
            max_ws_connections: 32,
            voice_token_secret: String::new(),
            voice_token_ttl_secs: 120,
            voice_control_addr: None,
            stun_servers: Vec::new(),
            gateway_heartbeat_ms: crate::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
            gateway_event_buffer: buffer,
            attachment_url_secret: crate::config::random_secret(),
            attachment_url_ttl_secs: crate::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
        };
        let db = rcord_db::Db::connect(&config.database_url)
            .await
            .expect("a database in memory");
        AppState::new(db, config)
    }

    #[tokio::test]
    async fn a_session_that_fell_behind_is_level_with_the_stream_before_it_is_cut() {
        let state = narrow_state(8).await;
        let viewer = UserId::from_u64(7);
        let flood = |count: usize| {
            for index in 0..count {
                let _ = state.events.send(GatewayEvent::user(
                    viewer,
                    "FLOOD",
                    serde_json::json!({ "index": index }),
                ));
            }
        };
        let mut late = state.events.subscribe();
        flood(8);
        assert!(!state.events.overran(&late));
        flood(1);
        assert!(state.events.overran(&late));
        assert!(matches!(late.try_recv(), Err(TryRecvError::Lagged(1))));

        let mut audience = Audience::new(viewer, Vec::new());
        let mut discretion = Some(
            Discretion::load(&state.db.pool, viewer)
                .await
                .expect("an empty list"),
        );
        let (events, ()) = tokio::join!(catch_up(&state, &mut audience, &mut discretion), async {
            flood(200)
        });
        let mut events = events.expect("the lists were read again");
        assert!(matches!(events.try_recv(), Err(TryRecvError::Empty)));
        flood(1);
        assert!(events.try_recv().is_ok());
    }

    #[tokio::test]
    async fn a_session_that_missed_events_ends_when_its_lists_cannot_be_read_again() {
        for readable in [true, false] {
            let state = narrow_state(8).await;
            let viewer = UserId::from_u64(if readable { 63_101 } else { 63_102 });
            let session_id = format!("late-session-{readable}");
            let mut link = resume::open(&session_id, viewer);
            let discretion = Discretion::load(&state.db.pool, viewer)
                .await
                .expect("an empty list");
            let events = state.events.subscribe();
            for index in 0..20 {
                let _ = state.events.send(GatewayEvent::user(
                    viewer,
                    "FLOOD",
                    serde_json::json!({ "index": index }),
                ));
            }
            if !readable {
                state.db.pool.close().await;
            }
            let pumping = tokio::spawn(pump(
                state.clone(),
                session_id.clone(),
                (viewer, SessionId::from_u64(1)),
                (
                    Audience::new(viewer, Vec::new()),
                    VoiceSight::new(viewer, &[], &[]),
                ),
                events,
                None,
                Some(discretion),
            ));
            let shown = tokio::time::timeout(Duration::from_secs(5), link.inbox.recv()).await;
            assert!(matches!(shown, Ok(None)), "{readable}");
            let resumed = resume::attach(&session_id, viewer, 0);
            assert_eq!(resumed.is_some_and(|link| link.fresh), readable);
            pumping.abort();
            resume::close(&session_id);
        }
    }
}
