use crate::activities::games::bots::{BotAnswer, BotRequest, Engines};
use crate::activities::games::{self, GameEffect, GameEngine, Member, Standing, Table};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::state::AppState;
use rcord_proto::activity::{
    clamp_players, valid_settings, valid_state_key, ActivityActionEvent, ActivityActionRequest,
    ActivityChannelEvent, ActivityEnd, ActivityGameState, ActivityParticipant, ActivityPhase,
    ActivityRefusal, ActivityRejectedEvent, ActivityRole, ActivitySession,
    ActivitySessionDeleteEvent, ActivityStatePatchEvent, ActivityStatePatchRequest,
    ActivitySummary, GameError, UpdateActivityRequest, ACTIVITY_ACTION, ACTIVITY_ACTION_LIMIT,
    ACTIVITY_ACTION_WINDOW_MS, ACTIVITY_CHANNEL_UPDATE, ACTIVITY_GAME_STATE, ACTIVITY_GRACE_SECS,
    ACTIVITY_IDLE_SECS, ACTIVITY_PAYLOAD_MAX_BYTES, ACTIVITY_REJECTED,
    ACTIVITY_SESSIONS_PER_CHANNEL, ACTIVITY_SESSIONS_PER_HOST, ACTIVITY_SESSIONS_PER_USER,
    ACTIVITY_SESSION_CREATE, ACTIVITY_SESSION_DELETE, ACTIVITY_SESSION_UPDATE,
    ACTIVITY_SPECTATORS_MAX, ACTIVITY_STATE_KEYS_MAX, ACTIVITY_STATE_MAX_BYTES,
    ACTIVITY_STATE_PATCH,
};
use rcord_proto::ids::{ChannelId, GuildId, Snowflake, UserId};
use rcord_proto::Permissions;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::task::AbortHandle;
use tracing::{debug, warn};

pub const SWEEP_EVERY: Duration = Duration::from_secs(1);
pub const GAME_TICK: Duration = Duration::from_millis(100);
const REJECTION_WINDOW: Duration = Duration::from_secs(1);
const ACTION_WINDOW: Duration = Duration::from_millis(ACTIVITY_ACTION_WINDOW_MS);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub channel_id: ChannelId,
    pub guild_id: Option<GuildId>,
    pub audience: Arc<[UserId]>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Updated {
        session: ActivitySession,
        fresh: Vec<UserId>,
        place: Place,
    },
    Removed {
        session_id: Snowflake,
        user_id: UserId,
        reason: ActivityEnd,
        place: Place,
    },
    Closed {
        session: ActivitySession,
        reason: ActivityEnd,
        place: Place,
    },
    Game {
        deliveries: Vec<(UserId, ActivityGameState)>,
    },
    Concluded(Conclusion),
    Think {
        session_id: Snowflake,
        request: BotRequest,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Conclusion {
    pub session_id: Snowflake,
    pub activity_id: String,
    pub place: Place,
    pub host_id: UserId,
    pub summary: Value,
    pub announce: bool,
    pub standings: Vec<Standing>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rejection {
    pub reason: ActivityRefusal,
    pub error: Option<GameError>,
}

impl From<ActivityRefusal> for Rejection {
    fn from(reason: ActivityRefusal) -> Self {
        Self {
            reason,
            error: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replace {
    No,
    IfHost(UserId),
    Any,
}

#[derive(Clone, Debug)]
pub struct Launch {
    pub session_id: Snowflake,
    pub activity_id: String,
    pub name: String,
    pub place: Place,
    pub host_id: UserId,
    pub max_players: u16,
    pub ceiling: u16,
    pub settings: Value,
    pub voice: bool,
    pub single: bool,
    pub spectators: bool,
    pub replace: Replace,
    pub now_secs: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchRefusal {
    Busy,
    TooMany,
    Invalid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinRefusal {
    Unknown,
    Full,
    TooMany,
    NoSpectators,
    InGame,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateRefusal {
    Unknown,
    NotHost,
    Invalid,
    InGame,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Relayed {
    pub seq: u64,
    pub recipients: Vec<UserId>,
}

struct Seat {
    user_id: UserId,
    role: ActivityRole,
    ready: bool,
    connected: bool,
    joined_at: i64,
    lost_at: Option<Instant>,
    window: Instant,
    hits: u32,
}

impl Seat {
    fn new(user_id: UserId, role: ActivityRole, ready: bool, joined_at: i64) -> Self {
        Self {
            user_id,
            role,
            ready,
            connected: true,
            joined_at,
            lost_at: None,
            window: Instant::now(),
            hits: 0,
        }
    }

    fn admit(&mut self, now: Instant) -> bool {
        if now.saturating_duration_since(self.window) >= ACTION_WINDOW {
            self.window = now;
            self.hits = 0;
        }
        if self.hits >= ACTIVITY_ACTION_LIMIT {
            return false;
        }
        self.hits += 1;
        true
    }
}

struct Game {
    engine: Box<dyn GameEngine>,
    sent: HashMap<UserId, (u64, usize)>,
    revs: HashMap<UserId, u64>,
    thought: Option<(u64, AbortHandle)>,
}

impl Game {
    fn new(engine: Box<dyn GameEngine>) -> Self {
        Self {
            engine,
            sent: HashMap::new(),
            revs: HashMap::new(),
            thought: None,
        }
    }

    fn reap(&mut self) {
        let current = self.engine.thinking();
        if self
            .thought
            .as_ref()
            .is_some_and(|(token, _)| Some(*token) != current)
        {
            if let Some((_, handle)) = self.thought.take() {
                handle.abort();
            }
        }
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        if let Some((_, handle)) = self.thought.take() {
            handle.abort();
        }
    }
}

struct Live {
    session_id: Snowflake,
    activity_id: String,
    name: String,
    place: Place,
    host_id: UserId,
    phase: ActivityPhase,
    seats: Vec<Seat>,
    max_players: u16,
    ceiling: u16,
    settings: Value,
    shared: Map<String, Value>,
    seq: u64,
    created_at: i64,
    voice: bool,
    single: bool,
    spectators: bool,
    touched: Instant,
    game: Option<Game>,
}

impl Live {
    fn table(&self, now: Instant) -> Table {
        Table {
            host_id: self.host_id,
            members: self
                .seats
                .iter()
                .map(|seat| Member {
                    user_id: seat.user_id,
                    player: seat.role == ActivityRole::Player,
                    connected: seat.connected,
                })
                .collect(),
            now,
            wall_ms: games::wall_ms(),
            coin: rand::random(),
        }
    }

    fn game_state(
        &mut self,
        viewers: Option<&[UserId]>,
        full: bool,
        now: Instant,
    ) -> Option<Effect> {
        let recipients = viewers.map_or_else(|| self.recipients(), <[UserId]>::to_vec);
        self.deliver(recipients, full, false, now)
    }

    fn deliver(
        &mut self,
        recipients: Vec<UserId>,
        full: bool,
        delta: bool,
        now: Instant,
    ) -> Option<Effect> {
        let table = self.table(now);
        let session_id = self.session_id;
        let game = self.game.as_mut()?;
        let mut deliveries = Vec::new();
        for user_id in recipients {
            if !table.is_member(user_id) {
                continue;
            }
            let key = game.engine.journal_key_for(user_id);
            let len = game.engine.journal_len_for(user_id);
            let known = game
                .sent
                .get(&user_id)
                .filter(|(sent_key, _)| !full && *sent_key == key)
                .map(|(_, sent_len)| (*sent_len).min(len));
            let from = known.unwrap_or(0);
            game.sent.insert(user_id, (key, len));
            let rev = game.revs.entry(user_id).or_insert(0);
            *rev += 1;
            let state = if delta && known.is_some() {
                game.engine.delta_for(user_id, from, &table)
            } else {
                game.engine.state_for(user_id, from, &table)
            };
            deliveries.push((
                user_id,
                ActivityGameState {
                    session_id,
                    rev: *rev,
                    game: state,
                },
            ));
        }
        Some(Effect::Game { deliveries })
    }

    fn absorb(&mut self, produced: Vec<GameEffect>, now: Instant) -> Vec<Effect> {
        if let Some(game) = self.game.as_mut() {
            game.reap();
        }
        if produced.is_empty() {
            return Vec::new();
        }
        let mut public = false;
        let mut journal = false;
        let mut private: Vec<UserId> = Vec::new();
        let mut echoes: Vec<UserId> = Vec::new();
        let mut changed = false;
        let mut concluded = Vec::new();
        let mut thoughts = Vec::new();
        for effect in produced {
            match effect {
                GameEffect::Public => public = true,
                GameEffect::Journal => journal = true,
                GameEffect::Think(request) => thoughts.push(Effect::Think {
                    session_id: self.session_id,
                    request,
                }),
                GameEffect::Private(user_id) => {
                    if !private.contains(&user_id) {
                        private.push(user_id);
                    }
                }
                GameEffect::Echo(user_id) => {
                    if !echoes.contains(&user_id) {
                        echoes.push(user_id);
                    }
                }
                GameEffect::Phase(phase) => {
                    if self.phase != phase {
                        if phase == ActivityPhase::Lobby {
                            for seat in &mut self.seats {
                                seat.ready = false;
                            }
                        }
                        self.phase = phase;
                        changed = true;
                    }
                }
                GameEffect::Settings(settings) => {
                    self.settings = settings;
                    changed = true;
                }
                GameEffect::Concluded(ending) => {
                    concluded.push(Effect::Concluded(Conclusion {
                        session_id: self.session_id,
                        activity_id: self.activity_id.clone(),
                        place: self.place.clone(),
                        host_id: self.host_id,
                        summary: ending.summary,
                        announce: ending.announce,
                        standings: ending.standings,
                    }));
                }
            }
        }
        self.touched = now;
        let mut effects = Vec::new();
        if changed {
            effects.push(self.bump());
        }
        if public || changed {
            effects.extend(self.game_state(None, false, now));
        } else {
            if journal {
                let others: Vec<UserId> = self
                    .recipients()
                    .into_iter()
                    .filter(|user_id| !private.contains(user_id))
                    .collect();
                effects.extend(self.deliver(others, false, true, now));
            }
            if !private.is_empty() {
                effects.extend(self.game_state(Some(&private), false, now));
            }
            let echoed: Vec<UserId> = echoes
                .into_iter()
                .filter(|user_id| !private.contains(user_id))
                .collect();
            if !echoed.is_empty() {
                effects.extend(self.deliver(echoed, false, true, now));
            }
        }
        effects.extend(concluded);
        effects.extend(thoughts);
        effects
    }

    fn refresh(&mut self, now: Instant) -> Vec<Effect> {
        let table = self.table(now);
        let Some(game) = self.game.as_mut() else {
            return Vec::new();
        };
        let produced = game.engine.roster(&table);
        let mut effects = self.absorb(produced, now);
        if !effects
            .iter()
            .any(|effect| matches!(effect, Effect::Game { .. }))
        {
            effects.extend(self.game_state(None, false, now));
        }
        effects
    }

    fn play(
        &mut self,
        user_id: UserId,
        action: &Value,
        now: Instant,
    ) -> Result<Vec<Effect>, Rejection> {
        if action.get("type").and_then(Value::as_str) == Some("sync") {
            return Ok(self
                .game_state(Some(&[user_id]), true, now)
                .into_iter()
                .collect());
        }
        let table = self.table(now);
        let game = self
            .game
            .as_mut()
            .ok_or(Rejection::from(ActivityRefusal::Game))?;
        let produced = game
            .engine
            .apply(user_id, action, &table)
            .map_err(|error| Rejection {
                reason: ActivityRefusal::Game,
                error: Some(error),
            })?;
        Ok(self.absorb(produced, now))
    }

    fn snapshot(&self) -> ActivitySession {
        ActivitySession {
            session_id: self.session_id,
            activity_id: self.activity_id.clone(),
            name: self.name.clone(),
            channel_id: self.place.channel_id,
            guild_id: self.place.guild_id,
            host_id: self.host_id,
            state: self.phase,
            participants: self
                .seats
                .iter()
                .map(|seat| ActivityParticipant {
                    user_id: seat.user_id,
                    role: seat.role,
                    ready: seat.ready,
                    connected: seat.connected,
                    joined_at: seat.joined_at,
                })
                .collect(),
            max_players: self.max_players,
            settings: self.settings.clone(),
            shared_state: self.shared.clone(),
            seq: self.seq,
            created_at: self.created_at,
        }
    }

    fn seat(&self, user_id: UserId) -> Option<&Seat> {
        self.seats.iter().find(|seat| seat.user_id == user_id)
    }

    fn seat_mut(&mut self, user_id: UserId) -> Option<&mut Seat> {
        self.seats.iter_mut().find(|seat| seat.user_id == user_id)
    }

    fn players(&self) -> usize {
        self.seats
            .iter()
            .filter(|seat| seat.role == ActivityRole::Player)
            .count()
    }

    fn recipients(&self) -> Vec<UserId> {
        self.seats.iter().map(|seat| seat.user_id).collect()
    }

    fn elect(&mut self) -> bool {
        if self.seat(self.host_id).is_some() {
            return false;
        }
        let connected = |role: ActivityRole| {
            self.seats
                .iter()
                .find(|seat| seat.connected && seat.role == role)
                .map(|seat| seat.user_id)
        };
        let heir = connected(ActivityRole::Player)
            .or_else(|| connected(ActivityRole::Spectator))
            .or_else(|| self.seats.first().map(|seat| seat.user_id));
        match heir {
            Some(heir) if heir != self.host_id => {
                self.host_id = heir;
                true
            }
            _ => false,
        }
    }

    fn bump(&mut self) -> Effect {
        self.seq += 1;
        Effect::Updated {
            session: self.snapshot(),
            fresh: Vec::new(),
            place: self.place.clone(),
        }
    }

    fn removal(&self, user_id: UserId, reason: ActivityEnd) -> Effect {
        Effect::Removed {
            session_id: self.session_id,
            user_id,
            reason,
            place: self.place.clone(),
        }
    }

    fn closing(&self, reason: ActivityEnd) -> Effect {
        Effect::Closed {
            session: self.snapshot(),
            reason,
            place: self.place.clone(),
        }
    }

    fn conflicts_with(&self, launch: &Launch) -> bool {
        self.place.channel_id == launch.place.channel_id
            && (self.voice
                || launch.voice
                || ((self.single || launch.single) && self.activity_id == launch.activity_id))
    }
}

pub struct ActivityHub {
    sessions: Mutex<HashMap<Snowflake, Live>>,
    grace: Duration,
    engines: Mutex<Engines>,
}

impl Default for ActivityHub {
    fn default() -> Self {
        Self::with_grace(Duration::from_secs(ACTIVITY_GRACE_SECS))
    }
}

impl ActivityHub {
    pub fn with_grace(grace: Duration) -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
            grace,
            engines: Mutex::new(Engines::default()),
        }
    }

    pub fn grace(&self) -> Duration {
        self.grace
    }

    pub fn set_engines(&self, engines: Engines) {
        *self.engines.lock().unwrap_or_else(PoisonError::into_inner) = engines;
    }

    pub fn engines(&self) -> Engines {
        *self.engines.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sessions(&self) -> MutexGuard<'_, HashMap<Snowflake, Live>> {
        self.sessions.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn launch(&self, launch: Launch) -> Result<Vec<Effect>, LaunchRefusal> {
        if !valid_settings(&launch.settings) {
            return Err(LaunchRefusal::Invalid);
        }
        let engines = self.engines();
        let mut sessions = self.sessions();
        let conflicts: Vec<Snowflake> = sessions
            .values()
            .filter(|live| live.conflicts_with(&launch))
            .map(|live| live.session_id)
            .collect();
        let replaceable = match launch.replace {
            Replace::No => conflicts.is_empty(),
            Replace::Any => true,
            Replace::IfHost(user_id) => conflicts
                .iter()
                .all(|id| sessions.get(id).is_some_and(|live| live.host_id == user_id)),
        };
        if !replaceable {
            return Err(LaunchRefusal::Busy);
        }
        let kept = |live: &&Live| !conflicts.contains(&live.session_id);
        let in_channel = sessions
            .values()
            .filter(kept)
            .filter(|live| live.place.channel_id == launch.place.channel_id)
            .count();
        let hosted = sessions
            .values()
            .filter(kept)
            .filter(|live| live.host_id == launch.host_id)
            .count();
        let seated = sessions
            .values()
            .filter(kept)
            .filter(|live| live.seat(launch.host_id).is_some())
            .count();
        if in_channel >= ACTIVITY_SESSIONS_PER_CHANNEL
            || hosted >= ACTIVITY_SESSIONS_PER_HOST
            || seated >= ACTIVITY_SESSIONS_PER_USER
        {
            return Err(LaunchRefusal::TooMany);
        }
        let mut effects = Vec::new();
        for id in conflicts {
            if let Some(replaced) = sessions.remove(&id) {
                effects.push(replaced.closing(ActivityEnd::Replaced));
            }
        }
        let mut live = Live {
            session_id: launch.session_id,
            activity_id: launch.activity_id,
            name: launch.name,
            place: launch.place,
            host_id: launch.host_id,
            phase: ActivityPhase::Lobby,
            seats: vec![Seat::new(
                launch.host_id,
                ActivityRole::Player,
                false,
                launch.now_secs,
            )],
            max_players: clamp_players(launch.max_players, launch.ceiling),
            ceiling: launch.ceiling,
            settings: launch.settings,
            shared: Map::new(),
            seq: 1,
            created_at: launch.now_secs,
            voice: launch.voice,
            single: launch.single,
            spectators: launch.spectators,
            touched: Instant::now(),
            game: None,
        };
        if let Some(engine) = games::create(&live.activity_id, &live.settings, engines) {
            live.settings = engine.options();
            live.max_players = live.ceiling;
            live.game = Some(Game::new(engine));
        }
        effects.push(Effect::Updated {
            session: live.snapshot(),
            fresh: vec![live.host_id],
            place: live.place.clone(),
        });
        effects.extend(live.game_state(None, true, Instant::now()));
        sessions.insert(live.session_id, live);
        Ok(effects)
    }

    pub fn join(
        &self,
        session_id: Snowflake,
        user_id: UserId,
        role: ActivityRole,
        ready: Option<bool>,
        now_secs: i64,
    ) -> Result<Vec<Effect>, JoinRefusal> {
        let mut sessions = self.sessions();
        let seated_elsewhere = sessions
            .values()
            .filter(|live| live.session_id != session_id && live.seat(user_id).is_some())
            .count();
        let live = sessions.get_mut(&session_id).ok_or(JoinRefusal::Unknown)?;
        if role == ActivityRole::Spectator && !live.spectators {
            return Err(JoinRefusal::NoSpectators);
        }
        let current = live.seat(user_id).map(|seat| seat.role);
        if current.is_none() && seated_elsewhere >= ACTIVITY_SESSIONS_PER_USER {
            return Err(JoinRefusal::TooMany);
        }
        let takes_player_seat =
            role == ActivityRole::Player && current != Some(ActivityRole::Player);
        if takes_player_seat && live.players() >= usize::from(live.max_players) {
            return Err(JoinRefusal::Full);
        }
        let takes_spectator_seat =
            role == ActivityRole::Spectator && current != Some(ActivityRole::Spectator);
        if takes_spectator_seat && live.seats.len() - live.players() >= ACTIVITY_SPECTATORS_MAX {
            return Err(JoinRefusal::Full);
        }
        let holds = live
            .game
            .as_ref()
            .is_some_and(|game| game.engine.holds(user_id));
        if holds && role != ActivityRole::Player {
            return Err(JoinRefusal::InGame);
        }
        let fresh = current.is_none();
        match live.seat_mut(user_id) {
            Some(seat) => {
                let unchanged = seat.role == role
                    && ready.is_none_or(|ready| ready == seat.ready)
                    && seat.connected;
                if unchanged {
                    return Ok(Vec::new());
                }
                seat.role = role;
                seat.ready = ready.unwrap_or(seat.ready && role == ActivityRole::Player);
                seat.connected = true;
                seat.lost_at = None;
            }
            None => live
                .seats
                .push(Seat::new(user_id, role, ready.unwrap_or(false), now_secs)),
        }
        live.touched = Instant::now();
        live.elect();
        live.seq += 1;
        let mut effects = vec![Effect::Updated {
            session: live.snapshot(),
            fresh: if fresh { vec![user_id] } else { Vec::new() },
            place: live.place.clone(),
        }];
        effects.extend(live.refresh(Instant::now()));
        Ok(effects)
    }

    fn drop_seat(
        sessions: &mut HashMap<Snowflake, Live>,
        session_id: Snowflake,
        user_id: UserId,
        reason: ActivityEnd,
        effects: &mut Vec<Effect>,
    ) {
        let Some(live) = sessions.get_mut(&session_id) else {
            return;
        };
        let before = live.seats.len();
        live.seats.retain(|seat| seat.user_id != user_id);
        if live.seats.len() == before {
            return;
        }
        if let Some(game) = live.game.as_mut() {
            game.sent.remove(&user_id);
        }
        effects.push(live.removal(user_id, reason));
        if live.seats.is_empty() {
            let end = if live.host_id == user_id && reason != ActivityEnd::Left {
                ActivityEnd::HostLeft
            } else {
                ActivityEnd::Empty
            };
            effects.push(live.closing(end));
            sessions.remove(&session_id);
            return;
        }
        live.elect();
        effects.push(live.bump());
        effects.extend(live.refresh(Instant::now()));
    }

    fn drop_where(
        &self,
        reason: ActivityEnd,
        matches: impl Fn(&Live, &Seat) -> bool,
    ) -> Vec<Effect> {
        let mut sessions = self.sessions();
        let targets: Vec<(Snowflake, UserId)> = sessions
            .values()
            .flat_map(|live| {
                live.seats
                    .iter()
                    .filter(|seat| matches(live, seat))
                    .map(|seat| (live.session_id, seat.user_id))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut effects = Vec::new();
        for (session_id, user_id) in targets {
            Self::drop_seat(&mut sessions, session_id, user_id, reason, &mut effects);
        }
        effects
    }

    pub fn leave(&self, session_id: Snowflake, user_id: UserId) -> Vec<Effect> {
        let mut sessions = self.sessions();
        let mut effects = Vec::new();
        Self::drop_seat(
            &mut sessions,
            session_id,
            user_id,
            ActivityEnd::Left,
            &mut effects,
        );
        effects
    }

    pub fn evict(&self, channel_id: ChannelId, user_id: UserId) -> Vec<Effect> {
        self.drop_where(ActivityEnd::Removed, |live, seat| {
            live.place.channel_id == channel_id && seat.user_id == user_id
        })
    }

    pub fn evict_guild_member(&self, guild_id: GuildId, user_id: UserId) -> Vec<Effect> {
        self.drop_where(ActivityEnd::Removed, |live, seat| {
            live.place.guild_id == Some(guild_id) && seat.user_id == user_id
        })
    }

    pub fn forget(&self, user_id: UserId) -> Vec<Effect> {
        self.drop_where(ActivityEnd::Removed, |_, seat| seat.user_id == user_id)
    }

    pub fn sever(&self, left: UserId, right: UserId) -> Vec<Effect> {
        self.drop_where(ActivityEnd::Removed, |live, seat| {
            (live.host_id == left && seat.user_id == right)
                || (live.host_id == right && seat.user_id == left)
        })
    }

    pub fn update(
        &self,
        session_id: Snowflake,
        actor: UserId,
        moderator: bool,
        patch: &UpdateActivityRequest,
    ) -> Result<Vec<Effect>, UpdateRefusal> {
        let mut sessions = self.sessions();
        let live = sessions
            .get_mut(&session_id)
            .ok_or(UpdateRefusal::Unknown)?;
        if live.host_id != actor && !moderator {
            return Err(UpdateRefusal::NotHost);
        }
        if patch.is_empty() {
            return Err(UpdateRefusal::Invalid);
        }
        let reshapes =
            patch.settings.is_some() || patch.max_players.is_some() || patch.state.is_some();
        if live.game.is_some() && reshapes {
            return Err(UpdateRefusal::InGame);
        }
        if let Some(settings) = &patch.settings {
            if !valid_settings(settings) {
                return Err(UpdateRefusal::Invalid);
            }
        }
        if let Some(max_players) = patch.max_players {
            let within = (1..=live.ceiling).contains(&max_players)
                && usize::from(max_players) >= live.players();
            if !within {
                return Err(UpdateRefusal::Invalid);
            }
        }
        if let Some(host_id) = patch.host_id {
            if live.seat(host_id).is_none_or(|seat| !seat.connected) {
                return Err(UpdateRefusal::Invalid);
            }
        }
        if let Some(settings) = &patch.settings {
            live.settings = settings.clone();
        }
        if let Some(max_players) = patch.max_players {
            live.max_players = max_players;
        }
        if let Some(phase) = patch.state {
            if phase == ActivityPhase::Lobby && live.phase != ActivityPhase::Lobby {
                for seat in &mut live.seats {
                    seat.ready = false;
                }
            }
            live.phase = phase;
        }
        if let Some(host_id) = patch.host_id {
            live.host_id = host_id;
        }
        live.touched = Instant::now();
        let mut effects = vec![live.bump()];
        effects.extend(live.refresh(Instant::now()));
        Ok(effects)
    }

    fn close_where(&self, reason: ActivityEnd, matches: impl Fn(&Live) -> bool) -> Vec<Effect> {
        let mut sessions = self.sessions();
        let closing: Vec<Snowflake> = sessions
            .values()
            .filter(|live| matches(live))
            .map(|live| live.session_id)
            .collect();
        closing
            .into_iter()
            .filter_map(|id| sessions.remove(&id))
            .map(|live| live.closing(reason))
            .collect()
    }

    pub fn close(&self, session_id: Snowflake, reason: ActivityEnd) -> Vec<Effect> {
        self.close_where(reason, |live| live.session_id == session_id)
    }

    pub fn close_channel(&self, channel_id: ChannelId) -> Vec<Effect> {
        self.close_where(ActivityEnd::ChannelClosed, |live| {
            live.place.channel_id == channel_id
        })
    }

    pub fn close_guild(&self, guild_id: GuildId) -> Vec<Effect> {
        self.close_where(ActivityEnd::ChannelClosed, |live| {
            live.place.guild_id == Some(guild_id)
        })
    }

    pub fn close_activity(&self, activity_id: &str) -> Vec<Effect> {
        self.close_where(ActivityEnd::Revoked, |live| live.activity_id == activity_id)
    }

    pub fn reseat(&self, channel_id: ChannelId, audience: &[UserId]) {
        let audience: Arc<[UserId]> = Arc::from(audience);
        for live in self.sessions().values_mut() {
            if live.place.channel_id == channel_id && live.place.guild_id.is_none() {
                live.place.audience = Arc::clone(&audience);
            }
        }
    }

    fn mark(
        &self,
        now: Instant,
        concerns: impl Fn(&Live, &Seat) -> bool,
        present: impl Fn(&Live, &Seat) -> bool,
    ) -> Vec<Effect> {
        let mut sessions = self.sessions();
        let mut effects = Vec::new();
        for live in sessions.values_mut() {
            let mut changed = false;
            let flips: Vec<(UserId, bool)> = live
                .seats
                .iter()
                .filter(|seat| concerns(live, seat))
                .map(|seat| (seat.user_id, present(live, seat)))
                .filter(|(user_id, here)| {
                    live.seat(*user_id)
                        .is_some_and(|seat| seat.connected != *here)
                })
                .collect();
            for (user_id, here) in flips {
                if let Some(seat) = live.seat_mut(user_id) {
                    seat.connected = here;
                    seat.lost_at = if here { None } else { Some(now) };
                    changed = true;
                }
            }
            if changed {
                live.elect();
                effects.push(live.bump());
                effects.extend(live.refresh(now));
            }
        }
        effects
    }

    pub fn disconnected(&self, user_id: UserId, now: Instant) -> Vec<Effect> {
        self.mark(now, |_, seat| seat.user_id == user_id, |_, _| false)
    }

    pub fn reconnected(&self, user_id: UserId, now: Instant) -> Vec<Effect> {
        self.mark(
            now,
            |live, seat| seat.user_id == user_id && (!live.voice || live.game.is_some()),
            |_, _| true,
        )
    }

    pub fn settle_voice(
        &self,
        now: Instant,
        in_voice: impl Fn(ChannelId, UserId) -> bool,
        online: impl Fn(UserId) -> bool,
    ) -> Vec<Effect> {
        let mut effects = self.drop_where(ActivityEnd::Removed, |live, seat| {
            live.voice
                && live.game.is_none()
                && seat.connected
                && !in_voice(live.place.channel_id, seat.user_id)
                && online(seat.user_id)
        });
        effects.extend(self.mark(
            now,
            |live, _| live.voice && live.game.is_none(),
            |live, seat| in_voice(live.place.channel_id, seat.user_id),
        ));
        effects
    }

    pub fn sweep(&self, now: Instant, idle: Duration) -> Vec<Effect> {
        let grace = self.grace;
        let mut effects = self.close_where(ActivityEnd::Idle, |live| {
            now.saturating_duration_since(live.touched) >= idle
        });
        let mut sessions = self.sessions();
        let expired: Vec<(Snowflake, UserId)> = sessions
            .values()
            .flat_map(|live| {
                live.seats
                    .iter()
                    .filter(|seat| {
                        seat.lost_at
                            .is_some_and(|lost| now.saturating_duration_since(lost) >= grace)
                    })
                    .map(|seat| (live.session_id, seat.user_id))
                    .collect::<Vec<_>>()
            })
            .collect();
        for (session_id, user_id) in expired {
            Self::drop_seat(
                &mut sessions,
                session_id,
                user_id,
                ActivityEnd::Removed,
                &mut effects,
            );
        }
        effects
    }

    fn admitted(
        sessions: &mut HashMap<Snowflake, Live>,
        session_id: Snowflake,
        user_id: UserId,
        bytes: usize,
        now: Instant,
    ) -> Result<&mut Live, ActivityRefusal> {
        let live = sessions
            .get_mut(&session_id)
            .ok_or(ActivityRefusal::UnknownSession)?;
        let seat = live
            .seat_mut(user_id)
            .ok_or(ActivityRefusal::NotParticipant)?;
        if !seat.admit(now) {
            return Err(ActivityRefusal::RateLimited);
        }
        if bytes > ACTIVITY_PAYLOAD_MAX_BYTES {
            return Err(ActivityRefusal::PayloadTooLarge);
        }
        Ok(live)
    }

    pub fn act(
        &self,
        session_id: Snowflake,
        user_id: UserId,
        bytes: usize,
        now: Instant,
    ) -> Result<Relayed, ActivityRefusal> {
        let mut sessions = self.sessions();
        let live = Self::admitted(&mut sessions, session_id, user_id, bytes, now)?;
        if live.game.is_some() {
            return Err(ActivityRefusal::Game);
        }
        if live
            .seat(user_id)
            .is_some_and(|seat| seat.role == ActivityRole::Spectator)
        {
            return Err(ActivityRefusal::Spectator);
        }
        live.seq += 1;
        live.touched = now;
        Ok(Relayed {
            seq: live.seq,
            recipients: live.recipients(),
        })
    }

    pub fn patch_state(
        &self,
        request: &ActivityStatePatchRequest,
        user_id: UserId,
        bytes: usize,
        now: Instant,
    ) -> Result<Relayed, ActivityRefusal> {
        let mut sessions = self.sessions();
        let live = Self::admitted(&mut sessions, request.session_id, user_id, bytes, now)?;
        if live.game.is_some() {
            return Err(ActivityRefusal::Game);
        }
        if live.host_id != user_id {
            return Err(ActivityRefusal::NotHost);
        }
        let keys_valid = request.set.keys().all(|key| valid_state_key(key))
            && request.unset.iter().all(|key| valid_state_key(key));
        if !keys_valid || (request.set.is_empty() && request.unset.is_empty()) {
            return Err(ActivityRefusal::Invalid);
        }
        let mut next = live.shared.clone();
        for key in &request.unset {
            next.remove(key);
        }
        for (key, value) in &request.set {
            next.insert(key.clone(), value.clone());
        }
        let encoded = serde_json::to_vec(&next).map_or(usize::MAX, |encoded| encoded.len());
        if next.len() > ACTIVITY_STATE_KEYS_MAX || encoded > ACTIVITY_STATE_MAX_BYTES {
            return Err(ActivityRefusal::StateFull);
        }
        live.shared = next;
        live.seq += 1;
        live.touched = now;
        Ok(Relayed {
            seq: live.seq,
            recipients: live.recipients(),
        })
    }

    pub fn play(
        &self,
        session_id: Snowflake,
        user_id: UserId,
        action: &Value,
        bytes: usize,
        now: Instant,
    ) -> Option<Result<Vec<Effect>, Rejection>> {
        let mut sessions = self.sessions();
        if sessions
            .get(&session_id)
            .is_none_or(|live| live.game.is_none())
        {
            return None;
        }
        Some(
            Self::admitted(&mut sessions, session_id, user_id, bytes, now)
                .map_err(Rejection::from)
                .and_then(|live| live.play(user_id, action, now)),
        )
    }

    pub fn bot_answer(
        &self,
        session_id: Snowflake,
        token: u64,
        answer: BotAnswer,
        now: Instant,
    ) -> Vec<Effect> {
        let mut sessions = self.sessions();
        let Some(live) = sessions.get_mut(&session_id) else {
            return Vec::new();
        };
        let table = live.table(now);
        let Some(game) = live.game.as_mut() else {
            return Vec::new();
        };
        if game
            .thought
            .as_ref()
            .is_some_and(|(tracked, _)| *tracked == token)
        {
            game.thought = None;
        }
        let produced = game.engine.bot_answer(token, answer, &table);
        live.absorb(produced, now)
    }

    pub fn track_think(&self, session_id: Snowflake, token: u64, handle: AbortHandle) {
        let mut sessions = self.sessions();
        let game = sessions
            .get_mut(&session_id)
            .and_then(|live| live.game.as_mut())
            .filter(|game| game.engine.thinking() == Some(token));
        match game {
            Some(game) => {
                if let Some((_, previous)) = game.thought.replace((token, handle)) {
                    previous.abort();
                }
            }
            None => handle.abort(),
        }
    }

    pub fn import(
        &self,
        session_id: Snowflake,
        user_id: UserId,
        raw: &str,
        now: Instant,
    ) -> Option<Result<Vec<Effect>, GameError>> {
        let mut sessions = self.sessions();
        let live = sessions.get_mut(&session_id)?;
        if live.seat(user_id).is_none() {
            return Some(Err(GameError::NotAPlayer));
        }
        let table = live.table(now);
        let game = live.game.as_mut()?;
        let produced = match game.engine.import(user_id, raw, &table) {
            Ok(produced) => produced,
            Err(error) => return Some(Err(error)),
        };
        Some(Ok(live.absorb(produced, now)))
    }

    pub fn tick_games(&self, now: Instant) -> Vec<Effect> {
        let mut sessions = self.sessions();
        let mut effects = Vec::new();
        for live in sessions.values_mut() {
            if live.game.is_none() {
                continue;
            }
            let table = live.table(now);
            let Some(game) = live.game.as_mut() else {
                continue;
            };
            let produced = game.engine.tick(&table);
            if live.phase == ActivityPhase::Playing {
                live.touched = now;
            }
            effects.extend(live.absorb(produced, now));
        }
        effects
    }

    pub fn game_states_of(&self, user_id: UserId, now: Instant) -> Vec<ActivityGameState> {
        let mut sessions = self.sessions();
        let mut found: Vec<ActivityGameState> = sessions
            .values_mut()
            .filter(|live| live.seat(user_id).is_some())
            .filter_map(|live| live.game_state(Some(&[user_id]), true, now))
            .flat_map(|effect| match effect {
                Effect::Game { deliveries } => deliveries
                    .into_iter()
                    .map(|(_, game)| game)
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect();
        found.sort_by_key(|game| game.session_id);
        found
    }

    pub fn game_summary(&self, session_id: Snowflake, now: Instant) -> Option<Value> {
        let sessions = self.sessions();
        let live = sessions.get(&session_id)?;
        let table = live.table(now);
        live.game.as_ref().map(|game| game.engine.summary(&table))
    }

    pub fn get(&self, session_id: Snowflake) -> Option<ActivitySession> {
        self.sessions().get(&session_id).map(Live::snapshot)
    }

    pub fn spectating(&self, activity_id: &str, channel_id: ChannelId, user_id: UserId) -> bool {
        self.sessions().values().any(|live| {
            live.activity_id == activity_id
                && live.place.channel_id == channel_id
                && live
                    .seat(user_id)
                    .is_some_and(|seat| seat.role == ActivityRole::Spectator)
        })
    }

    pub fn is_voice_bound(&self, session_id: Snowflake) -> bool {
        self.sessions()
            .get(&session_id)
            .is_some_and(|live| live.voice)
    }

    pub fn playing_seats(&self) -> Vec<UserId> {
        let mut players: Vec<UserId> = self
            .sessions()
            .values()
            .filter(|live| live.game.is_some() && live.phase == ActivityPhase::Playing)
            .flat_map(|live| {
                live.seats
                    .iter()
                    .filter(|seat| seat.role == ActivityRole::Player && seat.connected)
                    .map(|seat| seat.user_id)
                    .collect::<Vec<_>>()
            })
            .collect();
        players.sort_unstable();
        players.dedup();
        players
    }

    pub fn sessions_of(&self, user_id: UserId) -> Vec<ActivitySession> {
        let mut found: Vec<ActivitySession> = self
            .sessions()
            .values()
            .filter(|live| live.seat(user_id).is_some())
            .map(Live::snapshot)
            .collect();
        found.sort_by_key(|session| session.session_id);
        found
    }

    pub fn summaries(&self, keep: impl Fn(&ActivitySummary) -> bool) -> Vec<ActivitySummary> {
        let mut found: Vec<ActivitySummary> = self
            .sessions()
            .values()
            .map(|live| live.snapshot().summary())
            .filter(|summary| keep(summary))
            .collect();
        found.sort_by_key(|summary| summary.session_id);
        found
    }

    pub fn channel_summaries(&self, channel_id: ChannelId) -> Vec<ActivitySummary> {
        self.summaries(|summary| summary.channel_id == channel_id)
    }

    pub fn guild_seats(&self, guild_id: GuildId) -> Vec<(ChannelId, bool, UserId)> {
        self.sessions()
            .values()
            .filter(|live| live.place.guild_id == Some(guild_id))
            .flat_map(|live| {
                live.seats
                    .iter()
                    .map(|seat| (live.place.channel_id, live.voice, seat.user_id))
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    pub fn session_count(&self) -> usize {
        self.sessions().len()
    }
}

fn tell(state: &AppState, recipients: &[UserId], event: &str, payload: &Value) {
    for delivery in GatewayEvent::users(recipients, event, payload) {
        let _ = state.events.send(delivery);
    }
}

fn announce_channel(state: &AppState, place: &Place) {
    let event = ActivityChannelEvent {
        channel_id: place.channel_id,
        guild_id: place.guild_id,
        sessions: state.activities.channel_summaries(place.channel_id),
    };
    let payload = GatewayEvent::payload(&event);
    match place.guild_id {
        Some(guild_id) => {
            let _ = state.events.send(GatewayEvent::channel(
                guild_id,
                place.channel_id,
                ACTIVITY_CHANNEL_UPDATE,
                payload,
            ));
        }
        None => tell(state, &place.audience, ACTIVITY_CHANNEL_UPDATE, &payload),
    }
}

pub fn publish(state: &AppState, effects: Vec<Effect>) {
    let mut places: Vec<Place> = Vec::new();
    for effect in effects {
        let place = match effect {
            Effect::Game { deliveries } => {
                for (user_id, game) in deliveries {
                    tell(
                        state,
                        &[user_id],
                        ACTIVITY_GAME_STATE,
                        &GatewayEvent::payload(&game),
                    );
                }
                continue;
            }
            Effect::Concluded(conclusion) => {
                tokio::spawn(crate::api::activities::record_result(
                    state.clone(),
                    conclusion,
                ));
                continue;
            }
            Effect::Think {
                session_id,
                request,
            } => {
                let token = request.token;
                let task = tokio::spawn(games::bots::think(state.clone(), session_id, request));
                state
                    .activities
                    .track_think(session_id, token, task.abort_handle());
                continue;
            }
            Effect::Updated {
                session,
                fresh,
                place,
            } => {
                let payload = GatewayEvent::payload(&session);
                for seat in &session.participants {
                    let event = if fresh.contains(&seat.user_id) {
                        ACTIVITY_SESSION_CREATE
                    } else {
                        ACTIVITY_SESSION_UPDATE
                    };
                    tell(state, &[seat.user_id], event, &payload);
                }
                place
            }
            Effect::Removed {
                session_id,
                user_id,
                reason,
                place,
            } => {
                let event = ActivitySessionDeleteEvent {
                    session_id,
                    channel_id: place.channel_id,
                    guild_id: place.guild_id,
                    reason,
                };
                tell(
                    state,
                    &[user_id],
                    ACTIVITY_SESSION_DELETE,
                    &GatewayEvent::payload(&event),
                );
                place
            }
            Effect::Closed {
                session,
                reason,
                place,
            } => {
                let event = ActivitySessionDeleteEvent {
                    session_id: session.session_id,
                    channel_id: place.channel_id,
                    guild_id: place.guild_id,
                    reason,
                };
                let recipients: Vec<UserId> = session
                    .participants
                    .iter()
                    .map(|seat| seat.user_id)
                    .collect();
                tell(
                    state,
                    &recipients,
                    ACTIVITY_SESSION_DELETE,
                    &GatewayEvent::payload(&event),
                );
                place
            }
        };
        if !places
            .iter()
            .any(|known| known.channel_id == place.channel_id)
        {
            places.push(place);
        }
    }
    for place in &places {
        announce_channel(state, place);
    }
}

fn reject(state: &AppState, user_id: UserId, session_id: Snowflake, rejection: Rejection) {
    if rejection.error.is_none()
        && state
            .throttle(&format!("activity-rejected:{user_id}"), 1, REJECTION_WINDOW)
            .is_err()
    {
        return;
    }
    let event = ActivityRejectedEvent {
        session_id,
        reason: rejection.reason,
        error: rejection.error,
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        ACTIVITY_REJECTED,
        GatewayEvent::payload(&event),
    ));
}

fn encoded_len(value: &Value) -> usize {
    serde_json::to_vec(value).map_or(usize::MAX, |encoded| encoded.len())
}

pub fn relay_action(state: &AppState, user_id: UserId, data: Option<Value>) {
    let Some(request) =
        data.and_then(|value| serde_json::from_value::<ActivityActionRequest>(value).ok())
    else {
        warn!("invalid activity action");
        return;
    };
    let bytes = encoded_len(&request.payload);
    let now = Instant::now();
    if let Some(played) =
        state
            .activities
            .play(request.session_id, user_id, &request.payload, bytes, now)
    {
        match played {
            Ok(effects) => publish(state, effects),
            Err(rejection) => reject(state, user_id, request.session_id, rejection),
        }
        return;
    }
    match state
        .activities
        .act(request.session_id, user_id, bytes, now)
    {
        Ok(relayed) => {
            let event = ActivityActionEvent {
                session_id: request.session_id,
                user_id,
                seq: relayed.seq,
                payload: request.payload,
            };
            tell(
                state,
                &relayed.recipients,
                ACTIVITY_ACTION,
                &GatewayEvent::payload(&event),
            );
        }
        Err(refusal) => reject(state, user_id, request.session_id, refusal.into()),
    }
}

pub fn relay_patch(state: &AppState, user_id: UserId, data: Option<Value>) {
    let Some(request) =
        data.and_then(|value| serde_json::from_value::<ActivityStatePatchRequest>(value).ok())
    else {
        warn!("invalid activity state patch");
        return;
    };
    let bytes = encoded_len(&Value::Object(request.set.clone()))
        + request.unset.iter().map(String::len).sum::<usize>();
    match state
        .activities
        .patch_state(&request, user_id, bytes, Instant::now())
    {
        Ok(relayed) => {
            let event = ActivityStatePatchEvent {
                session_id: request.session_id,
                user_id,
                seq: relayed.seq,
                set: request.set,
                unset: request.unset,
            };
            tell(
                state,
                &relayed.recipients,
                ACTIVITY_STATE_PATCH,
                &GatewayEvent::payload(&event),
            );
        }
        Err(refusal) => reject(state, user_id, request.session_id, refusal.into()),
    }
}

pub fn settle_voice(state: &AppState) {
    if state.activities.session_count() == 0 {
        return;
    }
    let effects = state.activities.settle_voice(
        Instant::now(),
        |channel_id, user_id| state.voice.members_of(channel_id).contains(&user_id),
        presence::is_connected,
    );
    publish(state, effects);
}

pub fn disconnected(state: &AppState, user_id: UserId) {
    let effects = state.activities.disconnected(user_id, Instant::now());
    publish(state, effects);
}

pub fn reconnected(state: &AppState, user_id: UserId) {
    let effects = state.activities.reconnected(user_id, Instant::now());
    publish(state, effects);
}

pub fn resync(state: &AppState, user_id: UserId) {
    for session in state.activities.sessions_of(user_id) {
        let _ = state.events.send(GatewayEvent::user(
            user_id,
            ACTIVITY_SESSION_UPDATE,
            GatewayEvent::payload(&session),
        ));
    }
    for game in state.activities.game_states_of(user_id, Instant::now()) {
        let _ = state.events.send(GatewayEvent::user(
            user_id,
            ACTIVITY_GAME_STATE,
            GatewayEvent::payload(&game),
        ));
    }
}

pub fn evict(state: &AppState, channel_id: ChannelId, user_id: UserId) {
    publish(state, state.activities.evict(channel_id, user_id));
}

pub fn evict_guild_member(state: &AppState, guild_id: GuildId, user_id: UserId) {
    publish(
        state,
        state.activities.evict_guild_member(guild_id, user_id),
    );
}

pub fn forget(state: &AppState, user_id: UserId) {
    publish(state, state.activities.forget(user_id));
}

pub fn sever(state: &AppState, left: UserId, right: UserId) {
    publish(state, state.activities.sever(left, right));
}

pub fn close_channel(state: &AppState, channel_id: ChannelId) {
    publish(state, state.activities.close_channel(channel_id));
}

pub fn close_guild(state: &AppState, guild_id: GuildId) {
    publish(state, state.activities.close_guild(guild_id));
}

pub fn close_activity(state: &AppState, activity_id: &str) {
    publish(state, state.activities.close_activity(activity_id));
}

pub fn sweep(state: &AppState) -> usize {
    if state.activities.session_count() == 0 {
        return 0;
    }
    let effects = state
        .activities
        .sweep(Instant::now(), Duration::from_secs(ACTIVITY_IDLE_SECS));
    let settled = effects.len();
    publish(state, effects);
    settled
}

pub async fn reconcile(state: &AppState, guild_id: GuildId) {
    for (channel_id, voice, user_id) in state.activities.guild_seats(guild_id) {
        let required = if voice {
            Permissions::VIEW_CHANNEL | Permissions::CONNECT
        } else {
            Permissions::VIEW_CHANNEL
        };
        let allowed = rcord_db::repos::roles::channel_permissions(
            &state.db.pool,
            guild_id,
            channel_id,
            user_id,
        )
        .await
        .map(|granted| granted.is_some_and(|granted| granted.contains(required)))
        .unwrap_or(true);
        if !allowed {
            evict(state, channel_id, user_id);
        }
    }
}

pub fn tick_games(state: &AppState) {
    if state.activities.session_count() == 0 {
        return;
    }
    let effects = state.activities.tick_games(Instant::now());
    publish(state, effects);
}

pub async fn run(state: AppState) {
    let mut tick = tokio::time::interval(GAME_TICK);
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut swept = Instant::now();
    loop {
        tick.tick().await;
        tick_games(&state);
        if swept.elapsed() < SWEEP_EVERY {
            continue;
        }
        swept = Instant::now();
        let settled = sweep(&state);
        if settled > 0 {
            debug!(settled, "activity sessions settled");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::activity::WHITEBOARD_ACTIVITY;
    use serde_json::json;

    const HOST: UserId = UserId::from_u64(1);
    const BOB: UserId = UserId::from_u64(2);
    const CAROL: UserId = UserId::from_u64(3);
    const DAVE: UserId = UserId::from_u64(4);
    const ROOM: ChannelId = ChannelId::from_u64(50);
    const GUILD: GuildId = GuildId::from_u64(7);
    const FIRST: Snowflake = Snowflake::from_u64(900);
    const SECOND: Snowflake = Snowflake::from_u64(901);
    const IDLE: Duration = Duration::from_secs(ACTIVITY_IDLE_SECS);

    fn launch(session_id: Snowflake, host_id: UserId) -> Launch {
        Launch {
            session_id,
            activity_id: "app:77".into(),
            name: "Jeu".into(),
            place: Place {
                channel_id: ROOM,
                guild_id: Some(GUILD),
                audience: Arc::from([]),
            },
            host_id,
            max_players: 2,
            ceiling: 4,
            settings: json!({}),
            voice: false,
            single: false,
            spectators: true,
            replace: Replace::No,
            now_secs: 100,
        }
    }

    fn session_of(effects: &[Effect]) -> ActivitySession {
        effects
            .iter()
            .rev()
            .find_map(|effect| match effect {
                Effect::Updated { session, .. } => Some(session.clone()),
                _ => None,
            })
            .expect("an update")
    }

    fn closed(effects: &[Effect]) -> Option<ActivityEnd> {
        effects.iter().find_map(|effect| match effect {
            Effect::Closed { reason, .. } => Some(*reason),
            _ => None,
        })
    }

    fn removed(effects: &[Effect]) -> Vec<UserId> {
        effects
            .iter()
            .filter_map(|effect| match effect {
                Effect::Removed { user_id, .. } => Some(*user_id),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn players_fill_the_seats_and_latecomers_watch() {
        let hub = ActivityHub::default();
        let created = hub.launch(launch(FIRST, HOST)).expect("launch");
        let session = session_of(&created);
        assert_eq!(session.host_id, HOST);
        assert_eq!(session.state, ActivityPhase::Lobby);
        assert_eq!(session.seq, 1);
        assert!(matches!(&created[0], Effect::Updated { fresh, .. } if fresh == &[HOST]));

        let joined = hub
            .join(FIRST, BOB, ActivityRole::Player, None, 101)
            .expect("bob plays");
        assert!(matches!(&joined[0], Effect::Updated { fresh, .. } if fresh == &[BOB]));
        assert_eq!(session_of(&joined).seq, 2);
        assert_eq!(
            hub.join(FIRST, CAROL, ActivityRole::Player, None, 102),
            Err(JoinRefusal::Full)
        );
        let watching = hub
            .join(FIRST, CAROL, ActivityRole::Spectator, None, 102)
            .expect("carol watches");
        let session = session_of(&watching);
        assert_eq!((session.players(), session.spectators()), (2, 1));
        assert_eq!(
            hub.join(FIRST, CAROL, ActivityRole::Player, None, 103),
            Err(JoinRefusal::Full)
        );
        assert!(hub
            .join(FIRST, CAROL, ActivityRole::Spectator, None, 103)
            .expect("same seat")
            .is_empty());
        let stepped_down = hub
            .join(FIRST, BOB, ActivityRole::Spectator, None, 104)
            .expect("bob steps down");
        assert_eq!(session_of(&stepped_down).players(), 1);
        let ready = hub
            .join(FIRST, CAROL, ActivityRole::Player, Some(true), 105)
            .expect("carol takes the seat");
        let session = session_of(&ready);
        assert!(session
            .participants
            .iter()
            .any(|seat| seat.user_id == CAROL && seat.ready && seat.role == ActivityRole::Player));
        assert_eq!(
            hub.join(SECOND, BOB, ActivityRole::Player, None, 106),
            Err(JoinRefusal::Unknown)
        );
        let mut closed_room = launch(SECOND, DAVE);
        closed_room.spectators = false;
        hub.launch(closed_room).expect("second");
        assert_eq!(
            hub.join(SECOND, BOB, ActivityRole::Spectator, None, 107),
            Err(JoinRefusal::NoSpectators)
        );
    }

    #[test]
    fn a_voice_channel_runs_one_activity_until_its_host_or_a_moderator_replaces_it() {
        let hub = ActivityHub::default();
        let mut first = launch(FIRST, HOST);
        first.voice = true;
        hub.launch(first).expect("first");
        let mut second = launch(SECOND, BOB);
        second.voice = true;
        assert_eq!(hub.launch(second.clone()).err(), Some(LaunchRefusal::Busy));
        second.replace = Replace::IfHost(BOB);
        assert_eq!(hub.launch(second.clone()).err(), Some(LaunchRefusal::Busy));
        second.replace = Replace::Any;
        let replaced = hub.launch(second).expect("a moderator replaces");
        assert_eq!(closed(&replaced), Some(ActivityEnd::Replaced));
        assert_eq!(session_of(&replaced).session_id, SECOND);
        assert_eq!(hub.session_count(), 1);
        let mut third = launch(FIRST, BOB);
        third.voice = true;
        third.replace = Replace::IfHost(BOB);
        let own = hub.launch(third).expect("the host replaces their own");
        assert_eq!(closed(&own), Some(ActivityEnd::Replaced));
        assert_eq!(hub.channel_summaries(ROOM).len(), 1);
    }

    #[test]
    fn a_single_activity_is_unique_per_channel_and_launches_are_bounded() {
        let hub = ActivityHub::default();
        let mut board = launch(FIRST, HOST);
        board.activity_id = WHITEBOARD_ACTIVITY.into();
        board.single = true;
        hub.launch(board.clone()).expect("board");
        board.session_id = SECOND;
        board.host_id = BOB;
        assert_eq!(hub.launch(board).err(), Some(LaunchRefusal::Busy));
        hub.launch(launch(SECOND, HOST)).expect("another activity");
        hub.launch(launch(Snowflake::from_u64(902), HOST))
            .expect("third hosted");
        assert_eq!(
            hub.launch(launch(Snowflake::from_u64(903), HOST)).err(),
            Some(LaunchRefusal::TooMany)
        );
        hub.launch(launch(Snowflake::from_u64(903), BOB))
            .expect("fourth in the channel");
        assert_eq!(
            hub.launch(launch(Snowflake::from_u64(904), CAROL)).err(),
            Some(LaunchRefusal::TooMany)
        );
        let mut invalid = launch(Snowflake::from_u64(905), CAROL);
        invalid.settings = json!([1]);
        assert_eq!(hub.launch(invalid).err(), Some(LaunchRefusal::Invalid));
    }

    #[test]
    fn the_host_seat_waits_out_the_grace_then_passes_on() {
        let hub = ActivityHub::with_grace(Duration::from_secs(30));
        hub.launch(launch(FIRST, HOST)).expect("launch");
        hub.join(FIRST, BOB, ActivityRole::Spectator, None, 101)
            .expect("bob");
        hub.join(FIRST, CAROL, ActivityRole::Player, None, 102)
            .expect("carol");
        let start = Instant::now();
        let dropped = hub.disconnected(HOST, start);
        let session = session_of(&dropped);
        assert_eq!(session.host_id, HOST, "a drop is not a departure");
        assert!(session
            .participants
            .iter()
            .any(|seat| seat.user_id == HOST && !seat.connected));
        assert!(hub.sweep(start + Duration::from_secs(29), IDLE).is_empty());
        let back = hub.reconnected(HOST, start + Duration::from_secs(29));
        let session = session_of(&back);
        assert_eq!(session.host_id, HOST);
        assert!(session.participants.iter().all(|seat| seat.connected));
        assert!(hub.sweep(start + Duration::from_secs(120), IDLE).is_empty());

        hub.disconnected(HOST, start + Duration::from_secs(130));
        assert!(hub.sweep(start + Duration::from_secs(159), IDLE).is_empty());
        let expired = hub.sweep(start + Duration::from_secs(160), IDLE);
        assert_eq!(removed(&expired), [HOST]);
        assert_eq!(
            session_of(&expired).host_id,
            CAROL,
            "a connected player comes first"
        );

        let left = hub.leave(FIRST, CAROL);
        assert_eq!(removed(&left), [CAROL]);
        assert_eq!(session_of(&left).host_id, BOB, "a spectator inherits last");
        let last = hub.leave(FIRST, BOB);
        assert_eq!(closed(&last), Some(ActivityEnd::Empty));
        assert_eq!(hub.session_count(), 0);
    }

    #[test]
    fn a_lone_host_keeps_the_session_for_the_grace_period_only() {
        let hub = ActivityHub::default();
        assert_eq!(hub.grace(), Duration::from_secs(30));
        hub.launch(launch(FIRST, HOST)).expect("launch");
        hub.join(FIRST, BOB, ActivityRole::Player, None, 101)
            .expect("bob");
        let start = Instant::now();
        hub.disconnected(BOB, start);
        let dropped = hub.disconnected(HOST, start + Duration::from_secs(10));
        assert_eq!(session_of(&dropped).host_id, HOST, "nobody to hand over to");
        let first = hub.sweep(start + Duration::from_secs(30), IDLE);
        assert_eq!(removed(&first), [BOB]);
        assert_eq!(closed(&first), None);
        assert!(hub.sweep(start + Duration::from_secs(39), IDLE).is_empty());
        let ended = hub.sweep(start + Duration::from_secs(40), IDLE);
        assert_eq!(removed(&ended), [HOST]);
        assert_eq!(closed(&ended), Some(ActivityEnd::HostLeft));
        assert_eq!(hub.session_count(), 0);

        hub.launch(launch(SECOND, HOST)).expect("again");
        let stale = hub.sweep(Instant::now() + IDLE, IDLE);
        assert_eq!(closed(&stale), Some(ActivityEnd::Idle));
    }

    #[test]
    fn actions_are_bounded_per_participant_and_ordered_by_one_counter() {
        let hub = ActivityHub::default();
        hub.launch(launch(FIRST, HOST)).expect("launch");
        hub.join(FIRST, BOB, ActivityRole::Player, None, 101)
            .expect("bob");
        hub.join(FIRST, CAROL, ActivityRole::Spectator, None, 102)
            .expect("carol");
        let start = Instant::now();
        let mut last = 0;
        for _ in 0..ACTIVITY_ACTION_LIMIT {
            let relayed = hub.act(FIRST, BOB, 64, start).expect("within the bucket");
            assert!(relayed.seq > last);
            last = relayed.seq;
            assert_eq!(relayed.recipients, [HOST, BOB, CAROL]);
        }
        assert_eq!(
            hub.act(FIRST, BOB, 64, start + Duration::from_millis(999)),
            Err(ActivityRefusal::RateLimited)
        );
        assert!(
            hub.act(FIRST, HOST, 64, start).is_ok(),
            "one bucket per participant"
        );
        assert!(hub
            .act(FIRST, BOB, 64, start + Duration::from_millis(1_000))
            .is_ok());
        let later = start + Duration::from_secs(5);
        assert!(hub
            .act(FIRST, BOB, ACTIVITY_PAYLOAD_MAX_BYTES, later)
            .is_ok());
        assert_eq!(
            hub.act(FIRST, BOB, ACTIVITY_PAYLOAD_MAX_BYTES + 1, later),
            Err(ActivityRefusal::PayloadTooLarge)
        );
        assert_eq!(
            hub.act(FIRST, CAROL, 8, later),
            Err(ActivityRefusal::Spectator)
        );
        assert_eq!(
            hub.act(FIRST, DAVE, 8, later),
            Err(ActivityRefusal::NotParticipant)
        );
        assert_eq!(
            hub.act(SECOND, BOB, 8, later),
            Err(ActivityRefusal::UnknownSession)
        );
    }

    #[test]
    fn only_the_host_patches_the_shared_state_within_its_bounds() {
        let hub = ActivityHub::default();
        hub.launch(launch(FIRST, HOST)).expect("launch");
        hub.join(FIRST, BOB, ActivityRole::Player, None, 101)
            .expect("bob");
        let now = Instant::now();
        let mut request = ActivityStatePatchRequest {
            session_id: FIRST,
            ..ActivityStatePatchRequest::default()
        };
        request.set.insert("round".into(), json!(1));
        request.set.insert("board".into(), json!([0, 1, 0]));
        assert_eq!(
            hub.patch_state(&request, BOB, 32, now),
            Err(ActivityRefusal::NotHost)
        );
        let relayed = hub.patch_state(&request, HOST, 32, now).expect("patch");
        let session = hub.get(FIRST).expect("session");
        assert_eq!(session.seq, relayed.seq);
        assert_eq!(session.shared_state["round"], json!(1));
        let erase = ActivityStatePatchRequest {
            session_id: FIRST,
            set: Map::new(),
            unset: vec!["board".into()],
        };
        hub.patch_state(&erase, HOST, 8, now).expect("unset");
        assert!(!hub
            .get(FIRST)
            .expect("session")
            .shared_state
            .contains_key("board"));
        let mut hostile = ActivityStatePatchRequest {
            session_id: FIRST,
            ..ActivityStatePatchRequest::default()
        };
        hostile.set.insert("bad key".into(), json!(1));
        assert_eq!(
            hub.patch_state(&hostile, HOST, 8, now),
            Err(ActivityRefusal::Invalid)
        );
        assert_eq!(
            hub.patch_state(
                &ActivityStatePatchRequest {
                    session_id: FIRST,
                    ..ActivityStatePatchRequest::default()
                },
                HOST,
                2,
                now
            ),
            Err(ActivityRefusal::Invalid)
        );
        let mut heavy = ActivityStatePatchRequest {
            session_id: FIRST,
            ..ActivityStatePatchRequest::default()
        };
        let later = now + Duration::from_secs(2);
        for index in 0..5 {
            heavy.set.clear();
            heavy
                .set
                .insert(format!("blob{index}"), json!("x".repeat(15_000)));
            let outcome = hub.patch_state(&heavy, HOST, 15_010, later);
            if index < 4 {
                assert!(outcome.is_ok(), "blob {index}");
            } else {
                assert_eq!(outcome, Err(ActivityRefusal::StateFull));
            }
        }
    }

    #[test]
    fn the_host_or_a_moderator_changes_settings_phase_and_host() {
        let hub = ActivityHub::default();
        hub.launch(launch(FIRST, HOST)).expect("launch");
        hub.join(FIRST, BOB, ActivityRole::Player, Some(true), 101)
            .expect("bob");
        let playing = UpdateActivityRequest {
            state: Some(ActivityPhase::Playing),
            settings: Some(json!({ "rounds": 5 })),
            ..UpdateActivityRequest::default()
        };
        assert_eq!(
            hub.update(FIRST, BOB, false, &playing),
            Err(UpdateRefusal::NotHost)
        );
        let session = session_of(&hub.update(FIRST, HOST, false, &playing).expect("host"));
        assert_eq!(session.state, ActivityPhase::Playing);
        assert_eq!(session.settings["rounds"], 5);
        let lobby = UpdateActivityRequest {
            state: Some(ActivityPhase::Lobby),
            ..UpdateActivityRequest::default()
        };
        let session = session_of(&hub.update(FIRST, BOB, true, &lobby).expect("moderator"));
        assert!(session.participants.iter().all(|seat| !seat.ready));
        for invalid in [
            UpdateActivityRequest::default(),
            UpdateActivityRequest {
                max_players: Some(1),
                ..UpdateActivityRequest::default()
            },
            UpdateActivityRequest {
                max_players: Some(5),
                ..UpdateActivityRequest::default()
            },
            UpdateActivityRequest {
                host_id: Some(DAVE),
                ..UpdateActivityRequest::default()
            },
            UpdateActivityRequest {
                settings: Some(json!("text")),
                ..UpdateActivityRequest::default()
            },
        ] {
            assert_eq!(
                hub.update(FIRST, HOST, false, &invalid),
                Err(UpdateRefusal::Invalid),
                "{invalid:?}"
            );
        }
        let handed = UpdateActivityRequest {
            host_id: Some(BOB),
            max_players: Some(4),
            ..UpdateActivityRequest::default()
        };
        let session = session_of(&hub.update(FIRST, HOST, false, &handed).expect("hand over"));
        assert_eq!((session.host_id, session.max_players), (BOB, 4));
        assert_eq!(
            hub.update(SECOND, HOST, true, &handed),
            Err(UpdateRefusal::Unknown)
        );
    }

    #[test]
    fn evictions_blocks_and_closures_reach_the_right_seats() {
        let hub = ActivityHub::default();
        hub.launch(launch(FIRST, HOST)).expect("launch");
        hub.join(FIRST, BOB, ActivityRole::Player, None, 101)
            .expect("bob");
        hub.join(FIRST, CAROL, ActivityRole::Spectator, None, 102)
            .expect("carol");
        let kicked = hub.evict_guild_member(GUILD, BOB);
        assert_eq!(removed(&kicked), [BOB]);
        assert_eq!(session_of(&kicked).participants.len(), 2);
        assert!(hub
            .evict_guild_member(GuildId::from_u64(8), CAROL)
            .is_empty());
        let blocked = hub.sever(CAROL, HOST);
        assert_eq!(
            removed(&blocked),
            [CAROL],
            "the host stays in their session"
        );
        assert!(hub.sever(BOB, CAROL).is_empty());
        hub.join(FIRST, DAVE, ActivityRole::Player, None, 103)
            .expect("dave");
        let gone = hub.forget(HOST);
        assert_eq!(removed(&gone), [HOST]);
        assert_eq!(session_of(&gone).host_id, DAVE);
        assert_eq!(hub.sessions_of(DAVE).len(), 1);
        assert!(hub.sessions_of(HOST).is_empty());
        let revoked = hub.close_activity("app:77");
        assert_eq!(closed(&revoked), Some(ActivityEnd::Revoked));
        hub.launch(launch(SECOND, HOST)).expect("again");
        assert_eq!(
            closed(&hub.close_channel(ROOM)),
            Some(ActivityEnd::ChannelClosed)
        );
        hub.launch(launch(SECOND, HOST)).expect("again");
        assert_eq!(
            closed(&hub.close_guild(GUILD)),
            Some(ActivityEnd::ChannelClosed)
        );
        assert_eq!(hub.session_count(), 0);
    }

    #[test]
    fn a_voice_session_evicts_who_left_the_channel_and_waits_for_who_dropped() {
        let hub = ActivityHub::with_grace(Duration::from_secs(30));
        let mut voice = launch(FIRST, HOST);
        voice.voice = true;
        hub.launch(voice).expect("launch");
        hub.join(FIRST, BOB, ActivityRole::Player, None, 101)
            .expect("bob");
        hub.join(FIRST, CAROL, ActivityRole::Spectator, None, 102)
            .expect("carol");
        let now = Instant::now();
        assert!(hub.settle_voice(now, |_, _| true, |_| true).is_empty());
        let left = hub.settle_voice(now, |_, user| user != BOB, |_| true);
        assert_eq!(removed(&left), [BOB], "an online member who left voice");
        let dropped = hub.settle_voice(now, |_, user| user != HOST, |user| user != HOST);
        assert!(removed(&dropped).is_empty());
        let session = session_of(&dropped);
        assert_eq!(
            session.host_id, HOST,
            "the host keeps the seat during the grace"
        );
        assert!(session
            .participants
            .iter()
            .any(|seat| seat.user_id == HOST && !seat.connected));
        assert!(
            hub.reconnected(HOST, now).is_empty(),
            "the gateway alone does not bring a voice seat back"
        );
        let back = hub.settle_voice(now + Duration::from_secs(5), |_, _| true, |_| true);
        assert!(session_of(&back)
            .participants
            .iter()
            .all(|seat| seat.connected));
        hub.settle_voice(
            now + Duration::from_secs(6),
            |_, user| user != HOST,
            |user| user != HOST,
        );
        let expired = hub.sweep(now + Duration::from_secs(36), IDLE);
        assert_eq!(removed(&expired), [HOST]);
        assert_eq!(
            session_of(&expired).host_id,
            CAROL,
            "handed over once the grace ends"
        );
        assert!(hub.is_voice_bound(FIRST));
    }

    #[test]
    fn a_host_who_reloads_within_the_grace_keeps_the_host_seat() {
        let hub = ActivityHub::with_grace(Duration::from_secs(30));
        let mut voice = launch(FIRST, HOST);
        voice.voice = true;
        hub.launch(voice).expect("launch");
        hub.join(FIRST, BOB, ActivityRole::Player, None, 101)
            .expect("bob");
        let start = Instant::now();
        let gone = hub.settle_voice(start, |_, user| user != HOST, |user| user != HOST);
        assert_eq!(session_of(&gone).host_id, HOST);
        let claim = UpdateActivityRequest {
            host_id: Some(BOB),
            ..UpdateActivityRequest::default()
        };
        assert_eq!(
            hub.update(FIRST, BOB, false, &claim).err(),
            Some(UpdateRefusal::NotHost),
            "nobody takes the seat while the host may come back"
        );
        assert!(hub.sweep(start + Duration::from_secs(29), IDLE).is_empty());
        let back = hub.settle_voice(start + Duration::from_secs(29), |_, _| true, |_| true);
        let session = session_of(&back);
        assert_eq!(
            session.host_id, HOST,
            "F5 and RESUME give the seat back untouched"
        );
        assert!(session.participants.iter().all(|seat| seat.connected));
        assert!(hub.sweep(start + Duration::from_secs(90), IDLE).is_empty());

        let quit = hub.settle_voice(
            start + Duration::from_secs(91),
            |_, user| user != HOST,
            |_| true,
        );
        assert_eq!(
            removed(&quit),
            [HOST],
            "leaving the channel on purpose is not a drop"
        );
        assert_eq!(session_of(&quit).host_id, BOB);
    }

    fn chess_launch() -> Launch {
        Launch {
            activity_id: rcord_proto::activity::CHESS_ACTIVITY.into(),
            name: "Échecs".into(),
            ceiling: 2,
            settings: json!({ "opening": "host", "rules": { "base_s": 60 } }),
            ..launch(FIRST, HOST)
        }
    }

    fn deliveries(effects: &[Effect]) -> Vec<(UserId, Value)> {
        effects
            .iter()
            .flat_map(|effect| match effect {
                Effect::Game { deliveries } => deliveries
                    .iter()
                    .map(|(user_id, game)| (*user_id, game.game.clone()))
                    .collect::<Vec<_>>(),
                _ => Vec::new(),
            })
            .collect()
    }

    fn play(hub: &ActivityHub, user_id: UserId, action: Value) -> Result<Vec<Effect>, Rejection> {
        let bytes = encoded_len(&action);
        hub.play(FIRST, user_id, &action, bytes, Instant::now())
            .expect("a game session")
    }

    fn seated_game() -> ActivityHub {
        let hub = ActivityHub::default();
        let launched = hub.launch(chess_launch()).expect("launch");
        let first = deliveries(&launched);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].0, HOST);
        assert_eq!(first[0].1["phase"], "lobby");
        assert_eq!(session_of(&launched).settings["rules"]["base_s"], 60);
        assert_eq!(session_of(&launched).max_players, 2);
        hub.join(FIRST, BOB, ActivityRole::Player, None, 101)
            .expect("bob plays");
        let watched = hub
            .join(FIRST, CAROL, ActivityRole::Spectator, None, 102)
            .expect("carol watches");
        let carol: Vec<_> = deliveries(&watched)
            .into_iter()
            .filter(|(user_id, _)| *user_id == CAROL)
            .collect();
        assert_eq!(carol.len(), 1, "a newcomer gets the whole game");
        hub
    }

    #[test]
    fn a_game_session_routes_actions_to_its_engine_and_projects_per_viewer() {
        let hub = seated_game();
        assert!(hub
            .play(
                SECOND,
                HOST,
                &json!({ "type": "start" }),
                20,
                Instant::now()
            )
            .is_none());
        let refused = play(&hub, BOB, json!({ "type": "start" })).expect_err("not host");
        assert_eq!(refused.reason, ActivityRefusal::Game);
        assert_eq!(refused.error, Some(GameError::NotHost));
        let started = play(&hub, HOST, json!({ "type": "start" })).expect("start");
        assert_eq!(session_of(&started).state, ActivityPhase::Playing);
        let seen = deliveries(&started);
        assert_eq!(seen.len(), 3);
        assert!(seen.iter().all(|(_, game)| game["phase"] == "playing"));
        let revs = |effects: &[Effect]| -> Vec<(UserId, u64)> {
            effects
                .iter()
                .flat_map(|effect| match effect {
                    Effect::Game { deliveries } => deliveries
                        .iter()
                        .map(|(user_id, game)| (*user_id, game.rev))
                        .collect::<Vec<_>>(),
                    _ => Vec::new(),
                })
                .collect()
        };
        let before = revs(&started);
        let premove =
            play(&hub, BOB, json!({ "type": "premove", "uci": "e7e5" })).expect("premove");
        let private = deliveries(&premove);
        assert_eq!(private.len(), 1, "a premove reaches its author only");
        assert_eq!(private[0].0, BOB);
        assert_eq!(private[0].1["board"]["premoves"], json!(["e7e5"]));
        let moved = play(&hub, HOST, json!({ "type": "move", "uci": "e2e4" })).expect("e4");
        for (user_id, rev) in revs(&moved) {
            let earlier = before
                .iter()
                .find(|(seen, _)| *seen == user_id)
                .map(|(_, rev)| *rev)
                .expect("seen before");
            let step = if user_id == BOB { 2 } else { 1 };
            assert_eq!(rev, earlier + step, "{user_id} counts only its own states");
        }
        let after = deliveries(&moved);
        assert_eq!(after.len(), 3);
        for (user_id, game) in &after {
            assert_eq!(game["journal"]["from"], 0, "{user_id} had no move yet");
            assert_eq!(game["journal"]["entries"].as_array().map(Vec::len), Some(2));
        }
        let next = play(&hub, HOST, json!({ "type": "move", "uci": "g1f3" })).expect("nf3");
        for (_, game) in deliveries(&next) {
            assert_eq!(game["journal"]["from"], 2, "only the new move travels");
            assert_eq!(game["journal"]["entries"].as_array().map(Vec::len), Some(1));
        }
        let synced = play(&hub, CAROL, json!({ "type": "sync" })).expect("sync");
        let full = deliveries(&synced);
        assert_eq!(full.len(), 1);
        assert_eq!(
            full[0].1["journal"]["entries"].as_array().map(Vec::len),
            Some(3)
        );
        let watcher =
            play(&hub, CAROL, json!({ "type": "move", "uci": "b8c6" })).expect_err("watcher");
        assert_eq!(watcher.error, Some(GameError::NotAPlayer));
        assert!(play(&hub, BOB, json!({ "type": "move", "uci": "e8e1" })).is_err());
        let states = hub.game_states_of(BOB, Instant::now());
        assert_eq!(states.len(), 1);
        assert_eq!(states[0].game["journal"]["from"], 0);
        assert!(states[0].rev > 0);
        assert!(hub.game_states_of(DAVE, Instant::now()).is_empty());
        let summary = hub.game_summary(FIRST, Instant::now()).expect("summary");
        assert_eq!(summary["record"]["sans"], json!(["e4", "e5", "Nf3"]));
    }

    #[test]
    fn a_game_back_in_its_lobby_clears_every_ready_flag() {
        let hub = seated_game();
        let ready = hub
            .join(FIRST, BOB, ActivityRole::Player, Some(true), 103)
            .expect("bob is ready");
        assert!(session_of(&ready)
            .participants
            .iter()
            .any(|seat| seat.user_id == BOB && seat.ready));
        play(&hub, HOST, json!({ "type": "start" })).expect("start");
        play(&hub, BOB, json!({ "type": "resign" })).expect("resign");
        let back = play(&hub, HOST, json!({ "type": "lobby" })).expect("back to the lobby");
        let session = session_of(&back);
        assert_eq!(session.state, ActivityPhase::Lobby);
        assert!(session.participants.iter().all(|seat| !seat.ready));
    }

    #[test]
    fn a_game_session_refuses_relays_patches_reshaping_and_seat_swaps() {
        let hub = seated_game();
        assert_eq!(
            hub.act(FIRST, HOST, 10, Instant::now()),
            Err(ActivityRefusal::Game)
        );
        let patch = ActivityStatePatchRequest {
            session_id: FIRST,
            set: Map::from_iter([("k".to_string(), json!(1))]),
            unset: Vec::new(),
        };
        assert_eq!(
            hub.patch_state(&patch, HOST, 10, Instant::now()),
            Err(ActivityRefusal::Game)
        );
        for body in [
            json!({ "settings": { "rules": { "base_s": 0 } } }),
            json!({ "max_players": 1 }),
            json!({ "state": "finished" }),
        ] {
            let request: UpdateActivityRequest = serde_json::from_value(body).expect("patch");
            assert_eq!(
                hub.update(FIRST, HOST, false, &request),
                Err(UpdateRefusal::InGame)
            );
        }
        play(&hub, HOST, json!({ "type": "start" })).expect("start");
        assert_eq!(
            hub.join(FIRST, BOB, ActivityRole::Spectator, None, 103),
            Err(JoinRefusal::InGame)
        );
        assert_eq!(
            hub.join(FIRST, CAROL, ActivityRole::Player, None, 104),
            Err(JoinRefusal::Full)
        );
        let left = hub.leave(FIRST, BOB);
        assert_eq!(removed(&left), [BOB]);
        assert_eq!(session_of(&left).state, ActivityPhase::Finished);
        let game = deliveries(&left)
            .into_iter()
            .find(|(user_id, _)| *user_id == HOST)
            .expect("host told")
            .1;
        assert_eq!(game["concluded"]["reason"], "abandon");
        let concluded = left.iter().find_map(|effect| match effect {
            Effect::Concluded(conclusion) => Some(conclusion.clone()),
            _ => None,
        });
        let conclusion = concluded.expect("a result to record");
        assert_eq!(conclusion.summary["winner"], json!(HOST));
        assert_eq!(conclusion.host_id, HOST);
    }

    #[test]
    fn the_game_tick_flags_a_silent_clock() {
        let hub = seated_game();
        let start = Instant::now();
        hub.play(FIRST, HOST, &json!({ "type": "start" }), 20, start)
            .expect("game")
            .expect("start");
        hub.play(
            FIRST,
            HOST,
            &json!({ "type": "move", "uci": "e2e4" }),
            20,
            start,
        )
        .expect("game")
        .expect("e4");
        assert!(hub.tick_games(start + Duration::from_secs(10)).is_empty());
        let aborted = hub.tick_games(start + Duration::from_secs(16));
        assert_eq!(session_of(&aborted).state, ActivityPhase::Finished);
        let told = deliveries(&aborted);
        assert_eq!(told.len(), 3);
        assert!(told
            .iter()
            .all(|(_, game)| game["concluded"]["reason"] == "first_move_timeout"));
        assert!(
            !aborted
                .iter()
                .any(|effect| matches!(effect, Effect::Concluded(_))),
            "an aborted game posts no card"
        );
    }
}
