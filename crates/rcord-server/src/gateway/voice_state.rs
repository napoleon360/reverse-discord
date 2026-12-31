use crate::gateway::calls;
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::presence;
use crate::gateway::voice_rights;
use crate::gateway::voice_round;
use crate::gateway::voice_verdict::Sight;
use crate::gateway::watch::{self, Change, WatchRefusal, WatchSession};
use crate::state::AppState;
use places::Places;
use rcord_common::time::unix_now_ms;
use rcord_db::repos::voice::Moderation;
use rcord_proto::bot_voice::{BOT_VOICE_PER_CHANNEL, BOT_VOICE_PER_INSTANCE};
use rcord_proto::calls::{CallParticipant, DmCall};
use rcord_proto::gateway::{
    GatewayFrame, VoiceModeEvent, VoiceStateEvent, VoiceWhisperEvent, VOICE_MODE_UPDATE,
    VOICE_STATE_UPDATE, VOICE_WHISPER_UPDATE,
};
use rcord_proto::ids::{ChannelId, GuildId, SessionId, UserId};
use rcord_proto::sharding::Shard;
use rcord_proto::social::{VoiceSpeakingEvent, VOICE_SPEAKING};
use rcord_proto::stage::StageRole;
use rcord_proto::voice::{
    constant_time_eq, SfuCommand, VoiceAgreementsEvent, VoiceMode, VoiceRight, VoiceRightsStatus,
    VoiceTarget, VOICE_AGREEMENTS, WHISPER_TARGETS_MAX,
};
use rcord_proto::watch::{WatchCommand, WatchState};
use rounds::{Ask, AskId, Line, LineId, Mark, Review};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::future::Future;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::Notify;
use tokio::time::MissedTickBehavior;

pub mod ledger;
pub mod rounds;

const ORPHAN_GRACE: Duration = Duration::from_secs(60);
const TICKETS_KEPT: usize = 1_000;
const ORPHAN_SWEEP: Duration = Duration::from_secs(30);
const RELAY_SESSIONS_KEPT: usize = 8;
const INVITATIONS: u32 = 2;
const RESTART_GRACE: Duration = Duration::from_secs(300);

tokio::task_local! {
    static RETURNING: ();
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Occupation(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceState {
    pub occupation: Occupation,
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    pub self_mute: bool,
    pub self_deaf: bool,
    pub self_stream: bool,
    pub self_video: bool,
    pub server_mute: bool,
    pub server_deaf: bool,
    pub joined_at: Instant,
    pub occupied_since: u64,
    pub priority_speaking: bool,
    pub allow_voice_replay: bool,
    pub allow_stream_clips: bool,
    pub stage_role: Option<StageRole>,
    pub request_to_speak_at: Option<u64>,
    pub bot: bool,
    pub speak_denied: bool,
    pub session: Option<SessionId>,
    pub may_stream: bool,
    pub may_prioritize: bool,
    pub may_present: bool,
    pub encrypts: bool,
    pub encrypted: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SeatRights {
    pub moderation: Moderation,
    pub speak_denied: bool,
    pub stream: bool,
    pub priority: bool,
    pub stage: Option<StageRole>,
    pub limit: Option<usize>,
    pub generator: bool,
    pub encrypted: bool,
    pub call: Option<CallSeat>,
}

impl VoiceState {
    pub fn muted(&self) -> bool {
        self.self_mute || self.server_mute || self.speak_denied || self.stage_listener()
    }

    pub fn silenced(&self) -> bool {
        self.server_mute || self.speak_denied || self.stage_listener()
    }

    pub fn stage_listener(&self) -> bool {
        self.stage_role.is_some_and(StageRole::is_listener)
    }

    pub fn on_stage(&self) -> bool {
        self.stage_role.is_some()
    }

    pub fn deafened(&self) -> bool {
        self.self_deaf || self.server_deaf
    }

    pub fn broadcasting(&self) -> bool {
        self.self_stream || self.self_video
    }

    pub fn target(&self) -> VoiceTarget {
        match self.guild_id {
            Some(guild_id) => VoiceTarget::Guild {
                guild_id,
                channel_id: self.channel_id,
            },
            None => VoiceTarget::Dm(self.channel_id),
        }
    }

    pub fn dm_id(&self) -> Option<ChannelId> {
        self.guild_id.is_none().then_some(self.channel_id)
    }

    pub fn held_by(&self, session: SessionId) -> bool {
        self.session == Some(session)
    }

    pub fn in_guild(&self, guild_id: GuildId) -> bool {
        self.guild_id == Some(guild_id)
    }

    fn confirm(&mut self, rights: &SeatRights) {
        self.server_mute = rights.moderation.server_mute;
        self.server_deaf = rights.moderation.server_deaf;
        self.speak_denied = rights.speak_denied;
        self.may_stream = rights.stream;
        self.may_prioritize = rights.priority;
        self.may_present = rights.stage == Some(StageRole::Speaker);
        if self.stage_role == Some(StageRole::Speaker) && !self.may_present {
            self.stage_role = Some(StageRole::Listener);
            self.request_to_speak_at = None;
        }
        self.trim();
    }

    fn trim(&mut self) {
        let shows = self.may_stream && !self.stage_listener();
        self.self_stream &= shows;
        self.self_video &= shows;
        self.priority_speaking &= self.may_prioritize && !self.silenced();
    }

    fn looks_like(&self, other: &VoiceState) -> bool {
        let shown = |state: &VoiceState| VoiceState {
            may_stream: false,
            may_prioritize: false,
            may_present: false,
            ..*state
        };
        shown(self) == shown(other)
    }

    pub fn reaches_audience_of(&self, target: VoiceTarget) -> bool {
        match (self.guild_id, target) {
            (
                Some(guild_id),
                VoiceTarget::Guild {
                    guild_id: other, ..
                },
            ) => guild_id == other,
            (None, VoiceTarget::Dm(dm_id)) => self.channel_id == dm_id,
            _ => false,
        }
    }

    pub fn flags(&self) -> VoiceFlags {
        VoiceFlags {
            self_mute: self.self_mute,
            self_deaf: self.self_deaf,
            self_stream: self.self_stream,
            self_video: self.self_video,
        }
    }

    pub fn event(&self, user_id: UserId) -> VoiceStateEvent {
        VoiceStateEvent {
            guild_id: self.guild_id,
            channel_id: Some(self.channel_id),
            dm_id: self.dm_id(),
            user_id,
            self_mute: self.self_mute,
            self_deaf: self.self_deaf,
            self_stream: self.self_stream,
            self_video: self.self_video,
            server_mute: self.server_mute,
            server_deaf: self.server_deaf,
            occupied_since: Some(self.occupied_since),
            priority_speaking: self.priority_speaking,
            allow_voice_replay: self.allow_voice_replay,
            allow_stream_clips: self.allow_stream_clips,
            stage_role: self.stage_role,
            request_to_speak_at: self.request_to_speak_at,
            bot: self.bot,
            suppress: self.speak_denied,
            encrypted: self.encrypted,
        }
    }

    pub fn departure(&self, user_id: UserId) -> VoiceStateEvent {
        absence(self.guild_id, self.dm_id(), user_id, self.bot)
    }

    fn participant(&self, user_id: UserId) -> CallParticipant {
        CallParticipant {
            user_id,
            self_mute: self.self_mute,
            self_deaf: self.self_deaf,
            self_stream: self.self_stream,
            self_video: self.self_video,
            allow_voice_replay: self.allow_voice_replay,
            allow_stream_clips: self.allow_stream_clips,
        }
    }
}

pub fn absence(
    guild_id: Option<GuildId>,
    dm_id: Option<ChannelId>,
    user_id: UserId,
    bot: bool,
) -> VoiceStateEvent {
    VoiceStateEvent {
        guild_id,
        channel_id: None,
        dm_id,
        user_id,
        self_mute: false,
        self_deaf: false,
        self_stream: false,
        self_video: false,
        server_mute: false,
        server_deaf: false,
        occupied_since: None,
        priority_speaking: false,
        allow_voice_replay: false,
        allow_stream_clips: false,
        stage_role: None,
        request_to_speak_at: None,
        bot,
        suppress: false,
        encrypted: false,
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VoiceFlags {
    pub self_mute: bool,
    pub self_deaf: bool,
    pub self_stream: bool,
    pub self_video: bool,
}

impl VoiceFlags {
    pub fn enables_video_over(&self, current: &VoiceFlags) -> bool {
        (self.self_stream && !current.self_stream) || (self.self_video && !current.self_video)
    }

    pub fn without_video(self) -> Self {
        Self {
            self_stream: false,
            self_video: false,
            ..self
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct CallSeat {
    pub recipients: Vec<UserId>,
    pub group: bool,
    pub ring: Vec<UserId>,
}

pub struct Joined {
    pub previous: Option<VoiceState>,
    pub participants: Vec<UserId>,
    pub mode: VoiceMode,
    pub ring: Option<u64>,
    pub encrypted: bool,
}

pub type Evicted = Vec<(UserId, VoiceState)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClaimId(u64);

#[derive(Clone, Copy)]
struct Claim {
    seat: Seat,
    target: VoiceTarget,
    session: Option<SessionId>,
    leaving: Option<Occupation>,
    returning: bool,
    encrypts: bool,
    floor: u64,
}

#[derive(Clone, Copy)]
struct Held {
    state: VoiceState,
    invited: Option<Instant>,
    queued: bool,
    unanswered: u32,
    told: bool,
}

pub struct Released {
    pub user_id: UserId,
    pub state: VoiceState,
    pub settles_call: bool,
    pub withdrawn: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Patience {
    pub limit: Duration,
    pub spacing: Duration,
    pub failures: u32,
}

pub enum Settled {
    Seated(Joined),
    Stale,
    Gone,
    Full,
    Crowded,
    Barred(Bar),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    CannotEncrypt,
    GroupFull,
}

pub enum Relocated {
    Moved(Box<(VoiceState, VoiceState)>),
    Stale,
    Gone,
    Barred(Bar),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceSample {
    pub user_id: UserId,
    pub joined_at: Instant,
    pub streaming: bool,
}

pub struct LapsedWhisper {
    pub user_id: UserId,
    pub scope: VoiceState,
    pub targets: Arc<[UserId]>,
}

pub struct WhisperChange {
    pub scope: VoiceState,
    pub previous: Arc<[UserId]>,
    pub current: Arc<[UserId]>,
}

impl WhisperChange {
    pub fn changed(&self) -> bool {
        self.previous != self.current
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum WhisperRefusal {
    NotInChannel,
    ToSelf,
    TooMany,
    Absent(UserId),
    Unavailable,
}

impl WhisperRefusal {
    pub fn reason(&self) -> String {
        match self {
            Self::NotInChannel => "join this voice channel before whispering".into(),
            Self::ToSelf => "whisper_targets cannot name yourself".into(),
            Self::TooMany => format!("at most {WHISPER_TARGETS_MAX} whisper targets are accepted"),
            Self::Absent(user_id) => format!("{user_id} is not in this voice channel"),
            Self::Unavailable => "the SFU could not narrow the voice route".into(),
        }
    }
}

pub enum Declined {
    Idle,
    Updated(DmCall),
    Ended(Evicted),
}

pub enum Expired {
    Stale,
    Silenced(DmCall),
    Ended(Evicted),
}

struct Call {
    caller: UserId,
    ringing: Vec<UserId>,
    answered: bool,
    epoch: u64,
    counted: HashSet<UserId>,
}

struct Room {
    recipients: Arc<[UserId]>,
    group: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Seat {
    user_id: UserId,
    guild_id: Option<GuildId>,
}

impl Seat {
    const fn person(user_id: UserId) -> Self {
        Self {
            user_id,
            guild_id: None,
        }
    }

    const fn of(user_id: UserId, bot: bool, guild_id: Option<GuildId>) -> Self {
        Self {
            user_id,
            guild_id: if bot { guild_id } else { None },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Cut,
    Over,
    Withdrawn,
    CallOver,
}

mod places {
    use super::ledger::Ledger;
    use super::{Held, Room, Seat, VoiceState, ORPHAN_GRACE, TICKETS_KEPT};
    use rcord_proto::ids::{ChannelId, SessionId, UserId};
    use rcord_proto::voice::VoiceTarget;
    use std::collections::HashMap;
    use std::ops::Deref;
    use std::time::Instant;

    type Ended = Vec<(Seat, VoiceState)>;

    pub(super) struct Ticket {
        pub place: VoiceState,
        pub answered: bool,
        pub at: Instant,
        pub until: Option<Instant>,
    }

    impl Ticket {
        fn holds(&self) -> bool {
            self.until.is_none_or(|until| Instant::now() < until)
        }
    }

    #[derive(Default)]
    pub(super) struct Places {
        seated: HashMap<Seat, VoiceState>,
        held: HashMap<Seat, Held>,
        tickets: HashMap<UserId, Option<Ticket>>,
        pub ledger: Ledger,
        pub returns_until: Option<Instant>,
    }

    impl Deref for Places {
        type Target = HashMap<Seat, VoiceState>;

        fn deref(&self) -> &Self::Target {
            &self.seated
        }
    }

    impl Places {
        pub fn get_mut(&mut self, seat: &Seat) -> Option<&mut VoiceState> {
            self.ledger.touch();
            self.seated.get_mut(seat)
        }

        pub fn align_bots(&mut self, channel_id: ChannelId, encrypted: bool) {
            let held = self.held.values_mut().map(|held| &mut held.state);
            for state in self.seated.values_mut().chain(held) {
                if state.bot && state.channel_id == channel_id {
                    state.encrypted = encrypted;
                }
            }
        }

        pub fn held(&self) -> &HashMap<Seat, Held> {
            &self.held
        }

        pub fn held_mut(&mut self) -> impl Iterator<Item = (&Seat, &mut Held)> {
            self.held.iter_mut()
        }

        pub fn ticket(&self, user_id: UserId) -> Option<&Ticket> {
            self.tickets
                .get(&user_id)?
                .as_ref()
                .filter(|ticket| ticket.holds())
        }

        pub fn tickets(&self) -> impl Iterator<Item = (UserId, &Ticket)> {
            self.tickets.iter().filter_map(|(user_id, ticket)| {
                let ticket = ticket.as_ref().filter(|ticket| ticket.holds())?;
                Some((*user_id, ticket))
            })
        }

        pub fn people(&self) -> impl Iterator<Item = (UserId, &VoiceState)> {
            let held = self.held.iter().map(|(seat, held)| (seat, &held.state));
            self.seated
                .iter()
                .chain(held)
                .filter(|(_, place)| !place.bot)
                .map(|(seat, place)| (seat.user_id, place))
        }

        pub fn known(&self) -> impl Iterator<Item = UserId> + '_ {
            self.tickets.keys().copied()
        }

        pub fn held_of(&mut self, seat: Seat) -> Option<&mut Held> {
            self.held.get_mut(&seat)
        }

        pub fn awaited(&self, channel_id: ChannelId, now: Instant) -> bool {
            self.tickets().any(|(_, ticket)| {
                ticket.place.channel_id == channel_id
                    && now.saturating_duration_since(ticket.at) < ORPHAN_GRACE
            })
        }

        pub fn way_back(&self, user_id: UserId, device: SessionId) -> Option<VoiceTarget> {
            let person = Seat::person(user_id);
            let place = self
                .seated
                .get(&person)
                .or_else(|| self.held.get(&person).map(|held| &held.state))
                .or_else(|| self.ticket(user_id).map(|ticket| &ticket.place));
            place
                .filter(|place| place.held_by(device))
                .map(VoiceState::target)
        }

        fn spend(&mut self, user_id: UserId) -> Option<VoiceState> {
            self.ledger.touch();
            let spent = if self.ledger.recalled() {
                self.tickets.remove(&user_id)
            } else {
                self.tickets.insert(user_id, None)
            };
            spent.flatten().map(|ticket| ticket.place)
        }

        pub fn knows(&self, user_id: UserId) -> bool {
            self.tickets.contains_key(&user_id)
        }

        pub fn ask_in(
            &mut self,
            user_id: UserId,
            target: VoiceTarget,
            rooms: &HashMap<ChannelId, Room>,
        ) {
            let left = self.spend(user_id);
            let elsewhere = left.iter().filter(|place| place.target() != target);
            self.close_calls(elsewhere, rooms);
        }

        pub fn close(&mut self, user_id: UserId, rooms: &HashMap<ChannelId, Room>) {
            let left = self.spend(user_id);
            self.close_calls(left.iter(), rooms);
        }

        pub fn know(&mut self, user_id: UserId) {
            if !self.ledger.recalled() && !self.knows(user_id) {
                self.spend(user_id);
            }
        }

        pub fn turn_down(
            &mut self,
            user_id: UserId,
            dm_id: ChannelId,
            rooms: &HashMap<ChannelId, Room>,
        ) {
            self.know(user_id);
            let torn = self.tear(|member, place| member == user_id && place.dm_id() == Some(dm_id));
            self.close_calls(torn.iter(), rooms);
        }

        fn tear(&mut self, gone: impl Fn(UserId, &VoiceState) -> bool) -> Vec<VoiceState> {
            self.ledger.touch();
            self.tickets
                .iter_mut()
                .filter_map(|(user_id, ticket)| {
                    ticket.take_if(|ticket| gone(*user_id, &ticket.place))
                })
                .map(|ticket| ticket.place)
                .collect()
        }

        pub fn tear_the_late(&mut self) {
            self.ledger.touch();
            for ticket in self.tickets.values_mut() {
                ticket.take_if(|ticket| !ticket.holds());
            }
            if self.ledger.recalled() {
                self.tickets.retain(|_, ticket| ticket.is_some());
            }
        }

        pub fn recall(
            &mut self,
            returning: Vec<(UserId, VoiceState, bool)>,
            over: &[VoiceState],
            rooms: &HashMap<ChannelId, Room>,
        ) {
            let until = self.returns_until;
            for (user_id, place, answered) in returning {
                let ticket = Ticket {
                    place,
                    answered,
                    at: Instant::now(),
                    until,
                };
                self.tickets.insert(user_id, Some(ticket));
            }
            self.close_calls(over.iter(), rooms);
            self.tear_the_oldest();
            self.tear_the_late();
        }

        pub fn kept(&self, channel_id: ChannelId) -> bool {
            let held = self.held.values().map(|held| &held.state);
            let mut places = self.seated.values().chain(held);
            places.any(|place| place.channel_id == channel_id)
        }

        fn close_calls<'a>(
            &mut self,
            left: impl Iterator<Item = &'a VoiceState>,
            rooms: &HashMap<ChannelId, Room>,
        ) {
            for dm_id in left.filter_map(VoiceState::dm_id) {
                if !self.kept(dm_id) {
                    self.tear(|_, place| place.dm_id() == Some(dm_id));
                    let called = rooms.get(&dm_id).into_iter();
                    for user_id in called.flat_map(|room| room.recipients.iter()) {
                        self.know(*user_id);
                    }
                }
            }
        }

        pub fn sit(
            &mut self,
            seat: Seat,
            place: VoiceState,
            rooms: &HashMap<ChannelId, Room>,
        ) -> (Option<VoiceState>, Option<VoiceState>) {
            let target = place.target();
            let left = self.spend(seat.user_id);
            let held = self.held.remove(&seat).map(|held| held.state);
            let seated = self.seated.insert(seat, place);
            let elsewhere = left.iter().filter(|place| place.target() != target);
            self.close_calls(seated.iter().chain(&held).chain(elsewhere), rooms);
            (seated, held)
        }

        pub fn hold(&mut self, seat: Seat) -> Option<VoiceState> {
            let state = self.seated.remove(&seat)?;
            let held = Held {
                state,
                invited: None,
                queued: false,
                unanswered: 0,
                told: false,
            };
            self.held.insert(seat, held);
            Some(state)
        }

        pub fn end(
            &mut self,
            cut: bool,
            answered: impl Fn(ChannelId) -> bool,
            rooms: &HashMap<ChannelId, Room>,
            gone: impl Fn(UserId, &VoiceState) -> bool,
        ) -> (Ended, Ended) {
            self.ledger.touch();
            let torn = if cut { Vec::new() } else { self.tear(&gone) };
            let mut seated: Ended = self
                .seated
                .extract_if(|seat, place| gone(seat.user_id, place))
                .collect();
            let mut held: Ended = self
                .held
                .extract_if(|seat, held| gone(seat.user_id, &held.state))
                .map(|(seat, held)| (seat, held.state))
                .collect();
            seated.sort_unstable_by_key(|(seat, _)| *seat);
            held.sort_unstable_by_key(|(seat, _)| *seat);
            let ended = seated.iter().chain(&held);
            if !cut {
                self.close_calls(ended.map(|(_, place)| place).chain(&torn), rooms);
                return (seated, held);
            }
            for (seat, place) in ended.filter(|(_, place)| place.session.is_some()) {
                let ticket = Ticket {
                    place: *place,
                    answered: answered(place.channel_id),
                    at: Instant::now(),
                    until: None,
                };
                self.tickets.insert(seat.user_id, Some(ticket));
            }
            self.tear_the_oldest();
            (seated, held)
        }

        fn tear_the_oldest(&mut self) {
            let kept = self.tickets.iter();
            let mut kept: Vec<(Instant, UserId)> = kept
                .filter_map(|(user_id, ticket)| Some((ticket.as_ref()?.at, *user_id)))
                .collect();
            let excess = kept.len().saturating_sub(TICKETS_KEPT);
            if excess > 0 {
                kept.sort_unstable();
                for (_, user_id) in kept.into_iter().take(excess) {
                    self.spend(user_id);
                }
            }
        }
    }
}

#[derive(Default)]
struct Table {
    states: Places,
    modes: HashMap<ChannelId, VoiceMode>,
    calls: HashMap<ChannelId, Call>,
    rooms: HashMap<ChannelId, Room>,
    whispers: HashMap<UserId, Arc<[UserId]>>,
    lapsed: Vec<LapsedWhisper>,
    watches: HashMap<ChannelId, WatchSession>,
    watch_changes: Vec<(ChannelId, Option<GuildId>)>,
    vacated: Vec<(ChannelId, GuildId)>,
    epochs: u64,
    occupations: u64,
    relayed: HashMap<Occupation, VecDeque<String>>,
    claims: HashMap<ClaimId, Claim>,
    reviews: HashMap<Occupation, Review>,
    asks: BTreeMap<AskId, Ask>,
    lines: BTreeMap<LineId, Line>,
    sights: HashMap<Sight, Review>,
    unseen: bool,
    released: Vec<Released>,
    clock: u64,
}

pub struct WatchOutcome {
    pub scope: VoiceState,
    pub changed: bool,
    pub state: Option<WatchState>,
    pub members: Vec<UserId>,
}

impl Table {
    fn seat_of(&self, user_id: UserId) -> Option<Seat> {
        let person = Seat::person(user_id);
        if self.states.contains_key(&person) {
            return Some(person);
        }
        self.states
            .keys()
            .filter(|seat| seat.user_id == user_id)
            .min()
            .copied()
    }

    fn seat_at(&self, user_id: UserId, channel_id: ChannelId) -> Option<Seat> {
        let person = Seat::person(user_id);
        if let Some(state) = self.states.get(&person) {
            return (state.channel_id == channel_id).then_some(person);
        }
        self.states
            .iter()
            .find(|(seat, state)| seat.user_id == user_id && state.channel_id == channel_id)
            .map(|(seat, _)| *seat)
    }

    fn seat_in(&self, user_id: UserId, guild_id: GuildId) -> Option<Seat> {
        let person = Seat::person(user_id);
        if let Some(state) = self.states.get(&person) {
            return state.in_guild(guild_id).then_some(person);
        }
        let seat = Seat {
            user_id,
            guild_id: Some(guild_id),
        };
        self.states.contains_key(&seat).then_some(seat)
    }

    fn state_of(&self, user_id: UserId) -> Option<&VoiceState> {
        self.seat_of(user_id)
            .and_then(|seat| self.states.get(&seat))
    }

    fn state_at_mut(&mut self, user_id: UserId, channel_id: ChannelId) -> Option<&mut VoiceState> {
        let seat = self.seat_at(user_id, channel_id)?;
        self.states.get_mut(&seat)
    }

    fn occupied(&self, channel_id: ChannelId) -> bool {
        self.states
            .values()
            .any(|state| state.channel_id == channel_id)
    }

    fn held_in(&self, channel_id: ChannelId) -> usize {
        self.states
            .held()
            .values()
            .filter(|held| held.state.channel_id == channel_id)
            .count()
    }

    fn kept(&self, channel_id: ChannelId) -> bool {
        self.states.kept(channel_id)
    }

    fn full_for(&self, user_id: UserId, channel_id: ChannelId, limit: usize) -> bool {
        let seated =
            self.seat_at(user_id, channel_id).is_some()
                || self.states.held().iter().any(|(seat, held)| {
                    seat.user_id == user_id && held.state.channel_id == channel_id
                });
        let present = self
            .states
            .values()
            .filter(|state| state.channel_id == channel_id)
            .count();
        !seated && present + self.held_in(channel_id) >= limit
    }

    fn encryption_of(&self, channel_id: ChannelId, wanted: bool) -> bool {
        let held = self.states.held().values().map(|held| &held.state);
        self.states
            .values()
            .chain(held)
            .find(|state| !state.bot && state.channel_id == channel_id)
            .map_or(wanted, |state| state.encrypted)
    }

    fn bar(&self, seat: Seat, bot: bool, channel_id: ChannelId, encrypts: bool) -> Option<Bar> {
        if bot {
            return None;
        }
        if !encrypts {
            return Some(Bar::CannotEncrypt);
        }
        let held = self
            .states
            .held()
            .iter()
            .map(|(seat, held)| (seat, &held.state));
        let others: HashSet<UserId> = self
            .states
            .iter()
            .chain(held)
            .filter(|(other, state)| {
                **other != seat && !state.bot && state.channel_id == channel_id
            })
            .map(|(other, _)| other.user_id)
            .collect();
        (others.len() >= rcord_mls::GROUP_MEMBERS_MAX).then_some(Bar::GroupFull)
    }

    fn bots_crowd(&self, seat: Seat, channel_id: ChannelId, cap: usize) -> bool {
        let others = || {
            self.states
                .iter()
                .chain(
                    self.states
                        .held()
                        .iter()
                        .map(|(other, held)| (other, &held.state)),
                )
                .filter(|(other, state)| **other != seat && state.bot)
        };
        others()
            .filter(|(_, state)| state.channel_id == channel_id)
            .count()
            >= BOT_VOICE_PER_CHANNEL
            || others().count() >= cap
    }

    fn occupied_since(&self, channel_id: ChannelId, now: u64) -> u64 {
        self.states
            .values()
            .chain(self.states.held().values().map(|held| &held.state))
            .filter(|state| state.channel_id == channel_id)
            .map(|state| state.occupied_since)
            .min()
            .unwrap_or(now)
    }

    fn cut_from(&self, user_id: UserId, dm_id: ChannelId) -> bool {
        self.states
            .ticket(user_id)
            .is_some_and(|ticket| ticket.place.dm_id() == Some(dm_id))
    }

    fn end(&mut self, end: End, gone: impl Fn(UserId, &VoiceState) -> bool) -> Evicted {
        let calls = &self.calls;
        let answered = |dm_id| calls.get(&dm_id).is_some_and(|call| call.answered);
        let (seated, held) = self
            .states
            .end(end == End::Cut, answered, &self.rooms, gone);
        for (seat, state) in &seated {
            self.lapse(seat.user_id, *state);
            self.forget_if_empty(state);
        }
        for (seat, state) in held {
            self.release(seat.user_id, state, end);
        }
        seated
            .into_iter()
            .map(|(seat, state)| (seat.user_id, state))
            .collect()
    }

    fn evict(&mut self, end: End, gone: impl Fn(UserId, VoiceTarget) -> bool) -> Evicted {
        self.claims
            .retain(|_, claim| !gone(claim.seat.user_id, claim.target));
        self.end(end, |member, place| gone(member, place.target()))
    }

    fn end_occupation(
        &mut self,
        end: End,
        user_id: UserId,
        occupation: Occupation,
    ) -> Option<VoiceState> {
        self.end(end, |member, place| {
            member == user_id && place.occupation == occupation
        })
        .pop()
        .map(|(_, state)| state)
    }

    fn release(&mut self, user_id: UserId, state: VoiceState, end: End) {
        self.forget_if_empty(&state);
        self.released.push(Released {
            user_id,
            state,
            settles_call: end != End::CallOver,
            withdrawn: end == End::Withdrawn,
        });
    }

    fn hold(&mut self, seat: Seat) -> Option<VoiceState> {
        let state = self.states.hold(seat)?;
        self.lapse(seat.user_id, state);
        self.defer(state.occupation);
        Some(state)
    }

    fn next_occupation(&mut self) -> Occupation {
        self.occupations += 1;
        Occupation(self.occupations)
    }

    fn tick(&mut self) -> u64 {
        self.clock += 1;
        self.clock
    }

    fn defer(&mut self, occupation: Occupation) -> &mut Review {
        let at = self.tick();
        let review = self.reviews.entry(occupation).or_default();
        review.request(at);
        review
    }

    fn tried(&self, occupation: Occupation) -> u64 {
        self.reviews
            .get(&occupation)
            .map_or(0, |review| review.tried)
    }

    fn by_last_attempt(&self, wanted: impl Fn(&Review) -> bool) -> Vec<(UserId, VoiceState)> {
        let mut listed: Vec<(Seat, VoiceState)> = self
            .states
            .iter()
            .filter(|(_, state)| {
                wanted(
                    &self
                        .reviews
                        .get(&state.occupation)
                        .cloned()
                        .unwrap_or_default(),
                )
            })
            .map(|(seat, state)| (*seat, *state))
            .collect();
        listed.sort_unstable_by_key(|(seat, state)| (self.tried(state.occupation), *seat));
        listed
            .into_iter()
            .map(|(seat, state)| (seat.user_id, state))
            .collect()
    }

    fn keep_recipients(&mut self, dm_id: ChannelId, recipients: &[UserId]) {
        if let Some(room) = self.rooms.get_mut(&dm_id) {
            room.recipients = room
                .recipients
                .iter()
                .copied()
                .filter(|known| recipients.contains(known))
                .collect();
        }
        if let Some(call) = self.calls.get_mut(&dm_id) {
            call.ringing.retain(|rung| recipients.contains(rung));
        }
    }

    fn occupied_by(&self, user_id: UserId, occupation: Occupation) -> Option<&VoiceState> {
        self.states
            .iter()
            .find(|(seat, state)| seat.user_id == user_id && state.occupation == occupation)
            .map(|(_, state)| state)
    }

    fn lapse(&mut self, user_id: UserId, scope: VoiceState) {
        if self.occupied_by(user_id, scope.occupation).is_none() {
            self.relayed.remove(&scope.occupation);
        }
        if let Some(targets) = self.whispers.remove(&user_id) {
            self.lapsed.push(LapsedWhisper {
                user_id,
                scope,
                targets,
            });
        }
        self.pass_watch(user_id, scope);
    }

    fn pass_watch(&mut self, user_id: UserId, scope: VoiceState) {
        let channel_id = scope.channel_id;
        let hosting = self
            .watches
            .get(&channel_id)
            .is_some_and(|session| session.state.host_id == user_id);
        let still_here = self.seat_at(user_id, channel_id).is_some();
        if !hosting || still_here {
            return;
        }
        let heir = self
            .states
            .iter()
            .filter(|(_, state)| state.channel_id == channel_id)
            .min_by_key(|(member, state)| (state.joined_at, **member))
            .map(|(member, _)| member.user_id);
        let Some(heir) = heir else {
            return;
        };
        if let Some(session) = self.watches.get_mut(&channel_id) {
            if session.reassign(heir, unix_now_ms()) == Change::Updated {
                self.watch_changes.push((channel_id, scope.guild_id));
            }
        }
    }

    fn forget_if_empty(&mut self, left: &VoiceState) {
        let channel_id = left.channel_id;
        if self.kept(channel_id) {
            return;
        }
        self.modes.remove(&channel_id);
        self.calls.remove(&channel_id);
        self.watches.remove(&channel_id);
        let emptied = left.guild_id.map(|guild_id| (channel_id, guild_id));
        if let Some(emptied) = emptied.filter(|emptied| !self.vacated.contains(emptied)) {
            self.vacated.push(emptied);
        }
    }

    fn members(&self, channel_id: ChannelId) -> Evicted {
        let mut listed: Evicted = self
            .states
            .iter()
            .filter(|(_, state)| state.channel_id == channel_id)
            .map(|(seat, state)| (seat.user_id, *state))
            .collect();
        listed.sort_unstable_by_key(|(user_id, _)| *user_id);
        listed
    }

    fn next_epoch(&mut self) -> u64 {
        self.epochs += 1;
        self.epochs
    }

    fn call(&self, dm_id: ChannelId) -> Option<DmCall> {
        let call = self.calls.get(&dm_id)?;
        Some(DmCall {
            dm_id,
            caller_id: call.caller,
            ringing: call.ringing.clone(),
            participants: self
                .members(dm_id)
                .into_iter()
                .map(|(user_id, state)| state.participant(user_id))
                .collect(),
        })
    }

    fn unanswered(&self, dm_id: ChannelId) -> bool {
        self.calls.get(&dm_id).is_some_and(|call| !call.answered)
            && self.members(dm_id).len() + self.held_in(dm_id) <= 1
    }

    fn end_call(&mut self, dm_id: ChannelId) -> Evicted {
        self.end(End::CallOver, |_, place| place.dm_id() == Some(dm_id))
    }

    fn seat(
        &mut self,
        dm_id: ChannelId,
        user_id: UserId,
        seat: CallSeat,
        resumes: bool,
    ) -> Option<u64> {
        self.rooms.insert(
            dm_id,
            Room {
                recipients: seat.recipients.into(),
                group: seat.group,
            },
        );
        self.states.ledger.touch();
        if let Some(call) = self.calls.get_mut(&dm_id) {
            call.ringing.retain(|rung| *rung != user_id);
            if call.caller != user_id {
                call.answered = true;
            }
            return None;
        }
        let present: Vec<UserId> = self
            .members(dm_id)
            .into_iter()
            .map(|(member, _)| member)
            .collect();
        let epoch = self.next_epoch();
        let ringing: Vec<UserId> = seat
            .ring
            .into_iter()
            .filter(|rung| !present.contains(rung) && (!resumes || self.cut_from(*rung, dm_id)))
            .collect();
        let silent = resumes && ringing.is_empty();
        self.calls.insert(
            dm_id,
            Call {
                caller: user_id,
                ringing,
                answered: resumes,
                epoch,
                counted: HashSet::new(),
            },
        );
        (!silent).then_some(epoch)
    }

    fn hears(&self, dm_id: ChannelId, user_id: UserId) -> bool {
        self.rooms
            .get(&dm_id)
            .is_some_and(|room| room.recipients.contains(&user_id))
    }
}

pub struct VoiceRegistry {
    table: Mutex<Table>,
    bot_cap: AtomicUsize,
    bell: Notify,
}

impl Default for VoiceRegistry {
    fn default() -> Self {
        let mut table = Table::default();
        table.states.returns_until = Some(Instant::now() + RESTART_GRACE);
        Self {
            table: Mutex::new(table),
            bot_cap: AtomicUsize::new(BOT_VOICE_PER_INSTANCE),
            bell: Notify::new(),
        }
    }
}

impl VoiceRegistry {
    fn table(&self) -> MutexGuard<'_, Table> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn call_the_reader(&self) {
        self.bell.notify_one();
    }

    pub async fn reader_called(&self) {
        self.bell.notified().await;
    }

    pub fn set_bot_cap(&self, cap: usize) {
        self.bot_cap.store(cap.max(1), Ordering::Relaxed);
    }

    pub fn bot_cap(&self) -> usize {
        self.bot_cap.load(Ordering::Relaxed)
    }

    pub fn bot_seats(&self) -> usize {
        self.table()
            .states
            .values()
            .filter(|state| state.bot)
            .count()
    }

    pub fn claim(
        &self,
        user_id: UserId,
        target: VoiceTarget,
        bot: bool,
        session: Option<SessionId>,
        leaving: Option<Occupation>,
        encrypts: bool,
    ) -> ClaimId {
        let mut table = self.table();
        let claim = ClaimId(table.tick());
        table.claims.insert(
            claim,
            Claim {
                seat: Seat::of(user_id, bot, target.guild_id()),
                target,
                session,
                leaving,
                returning: RETURNING.try_with(|()| ()).is_ok(),
                encrypts,
                floor: 0,
            },
        );
        claim
    }

    pub fn withdraw(&self, claim: ClaimId) {
        let mut table = self.table();
        let Some(withdrawn) = table.claims.remove(&claim) else {
            return;
        };
        let channel_id = withdrawn.target.channel_id();
        if let Some(guild_id) = withdrawn.target.guild_id() {
            if !table.kept(channel_id) {
                table.vacated.push((channel_id, guild_id));
            }
        }
    }

    pub fn settle(
        &self,
        claim: ClaimId,
        began: u64,
        rights: &SeatRights,
        preferred: VoiceMode,
    ) -> Settled {
        let cap = self.bot_cap();
        let mut guard = self.table();
        let table = &mut *guard;
        let Some(held) = table.claims.get(&claim).copied() else {
            return Settled::Gone;
        };
        if held.floor > began {
            return Settled::Stale;
        }
        let slot = held.seat;
        let user_id = slot.user_id;
        let target = held.target;
        let channel_id = target.channel_id();
        let bot = slot.guild_id.is_some();
        let astray = held.returning
            && held
                .session
                .and_then(|device| table.states.way_back(user_id, device))
                != Some(target);
        if astray {
            return Settled::Gone;
        }
        let full = rights
            .limit
            .is_some_and(|limit| table.full_for(user_id, channel_id, limit));
        if full {
            return Settled::Full;
        }
        if bot && table.bots_crowd(slot, channel_id, cap) {
            return Settled::Crowded;
        }
        let encrypted = table.encryption_of(channel_id, rights.encrypted);
        let bar = encrypted
            .then(|| table.bar(slot, bot, channel_id, held.encrypts))
            .flatten();
        if let Some(bar) = bar {
            return Settled::Barred(bar);
        }
        let mut participants: Vec<UserId> = table
            .states
            .iter()
            .filter(|(other, state)| other.user_id != user_id && state.channel_id == channel_id)
            .map(|(other, _)| other.user_id)
            .collect();
        participants.sort_unstable();
        if !table.kept(channel_id) {
            table.modes.insert(channel_id, preferred);
        }
        let mode = *table.modes.entry(channel_id).or_insert(preferred);
        let occupied_since = table.occupied_since(channel_id, unix_now_ms());
        let prolonged = table
            .states
            .get(&slot)
            .filter(|seated| seated.channel_id == channel_id && seated.session == held.session)
            .map(|seated| seated.occupation);
        let read_since = prolonged
            .and_then(|occupation| table.reviews.get(&occupation))
            .is_some_and(|review| review.read > began);
        if read_since {
            return Settled::Stale;
        }
        table.claims.remove(&claim);
        let occupation = prolonged.unwrap_or_else(|| table.next_occupation());
        let mut arrived = VoiceState {
            occupation,
            guild_id: target.guild_id(),
            channel_id,
            self_mute: false,
            self_deaf: false,
            self_stream: false,
            self_video: false,
            server_mute: false,
            server_deaf: false,
            joined_at: Instant::now(),
            occupied_since,
            priority_speaking: false,
            allow_voice_replay: false,
            allow_stream_clips: false,
            stage_role: rights.stage,
            request_to_speak_at: None,
            bot,
            speak_denied: false,
            session: held.session,
            may_stream: false,
            may_prioritize: false,
            may_present: false,
            encrypts: held.encrypts,
            encrypted,
        };
        if arrived.stage_listener() {
            let back = table.states.held().get(&slot).map(|held| held.state);
            arrived.request_to_speak_at = back
                .filter(|state| state.channel_id == channel_id)
                .and_then(|state| state.request_to_speak_at);
        }
        arrived.confirm(rights);
        let resumes = held.returning
            && table
                .states
                .ticket(user_id)
                .is_some_and(|ticket| ticket.answered && ticket.place.target() == target);
        let (previous, kept) = table.states.sit(slot, arrived, &table.rooms);
        table.states.align_bots(channel_id, encrypted);
        if let Some(kept) = kept.filter(|state| state.channel_id != channel_id) {
            table.release(user_id, kept, End::Over);
        }
        if let Some(previous) = previous {
            table.lapse(user_id, previous);
            table.forget_if_empty(&previous);
        }
        let review =
            Review::confirmed(began, held.floor).still_asked(table.reviews.get(&occupation));
        table.reviews.insert(occupation, review);
        let ring = match (target, &rights.call) {
            (VoiceTarget::Dm(dm_id), Some(seat)) => {
                table.seat(dm_id, user_id, seat.clone(), resumes)
            }
            _ => None,
        };
        Settled::Seated(Joined {
            previous,
            participants,
            mode,
            ring,
            encrypted,
        })
    }

    pub fn settle_move(&self, claim: ClaimId, began: u64, rights: &SeatRights) -> Relocated {
        let mut guard = self.table();
        let table = &mut *guard;
        let Some(held) = table.claims.get(&claim).copied() else {
            return Relocated::Gone;
        };
        if held.floor > began {
            return Relocated::Stale;
        }
        let still_there = held.leaving.is_some()
            && table.states.get(&held.seat).map(|state| state.occupation) == held.leaving;
        if !still_there {
            return Relocated::Gone;
        }
        let Some(leaving) = table.states.get(&held.seat).copied() else {
            return Relocated::Gone;
        };
        let channel_id = held.target.channel_id();
        let bar = table
            .encryption_of(channel_id, rights.encrypted)
            .then(|| table.bar(held.seat, leaving.bot, channel_id, leaving.encrypts))
            .flatten();
        if let Some(bar) = bar {
            return Relocated::Barred(bar);
        }
        table.claims.remove(&claim);
        let Some((before, moved)) =
            Self::move_seat(table, held.seat, held.target.channel_id(), rights)
        else {
            return Relocated::Gone;
        };
        if moved.occupation != before.occupation {
            table
                .reviews
                .insert(moved.occupation, Review::confirmed(began, held.floor));
        }
        Relocated::Moved(Box::new((before, moved)))
    }

    pub fn suspend_overdue(&self, now: Instant, patience: Patience, outage: bool) -> Evicted {
        let mut table = self.table();
        let mut overdue: Vec<Seat> = table
            .states
            .iter()
            .filter(|(_, state)| {
                table
                    .reviews
                    .get(&state.occupation)
                    .is_some_and(|review| review.overdue(now, patience, outage))
            })
            .map(|(seat, _)| *seat)
            .collect();
        overdue.sort_unstable();
        overdue
            .into_iter()
            .filter_map(|seat| Some((seat.user_id, table.hold(seat)?)))
            .collect()
    }

    pub fn suspend_person(&self, user_id: UserId) -> Evicted {
        let mut table = self.table();
        table
            .claims
            .retain(|_, claim| claim.seat.user_id != user_id);
        let mut seats: Vec<Seat> = table
            .states
            .keys()
            .filter(|seat| seat.user_id == user_id)
            .copied()
            .collect();
        seats.sort_unstable();
        seats
            .into_iter()
            .filter_map(|seat| Some((user_id, table.hold(seat)?)))
            .collect()
    }

    pub fn held(&self) -> Evicted {
        let table = self.table();
        let mut listed: Vec<(Seat, VoiceState)> = table
            .states
            .held()
            .iter()
            .filter(|(_, held)| held.invited.is_none())
            .map(|(seat, held)| (*seat, held.state))
            .collect();
        listed.sort_unstable_by_key(|(seat, _)| *seat);
        listed
            .into_iter()
            .map(|(seat, state)| (seat.user_id, state))
            .collect()
    }

    pub fn holds_any(&self) -> bool {
        !self.table().states.held().is_empty()
    }

    pub fn held_for(&self, user_id: UserId, device: SessionId, guild: Option<GuildId>) -> bool {
        self.table().states.held().iter().any(|(seat, held)| {
            seat.user_id == user_id
                && (held.state.held_by(device) || held.state.bot && held.state.guild_id == guild)
        })
    }

    pub fn count_untold(&self) -> usize {
        self.table()
            .states
            .held_mut()
            .map(|(_, held)| usize::from(!std::mem::replace(&mut held.told, true)))
            .sum()
    }

    pub fn give_up_revoked(&self, user_id: UserId, cut: impl Fn(SessionId) -> bool) {
        let mut table = self.table();
        if !table.states.contains_key(&Seat::person(user_id)) {
            table.end(End::Over, |member, place| {
                member == user_id && place.session.is_some_and(&cut)
            });
        }
    }

    pub fn take_released(&self) -> Vec<Released> {
        std::mem::take(&mut self.table().released)
    }

    pub fn kept(&self, channel_id: ChannelId) -> bool {
        self.table().kept(channel_id)
    }

    pub fn due(&self) -> Vec<(UserId, VoiceState)> {
        self.table().by_last_attempt(|review| review.due)
    }

    pub fn awaited(&self, channel_id: ChannelId, now: Instant) -> bool {
        self.table().states.awaited(channel_id, now)
    }

    pub fn expected_in(&self, user_id: UserId, guild_id: GuildId) -> Option<VoiceState> {
        let table = self.table();
        let held = table.states.held().iter();
        held.filter(|(seat, _)| seat.user_id == user_id)
            .map(|(_, held)| held.state)
            .chain(table.states.ticket(user_id).map(|ticket| ticket.place))
            .find(|place| place.in_guild(guild_id))
    }

    pub fn expected(&self, channel_id: ChannelId) -> bool {
        let table = self.table();
        table.kept(channel_id)
            || table
                .claims
                .values()
                .any(|claim| claim.target.channel_id() == channel_id)
    }

    pub fn is_full(&self, user_id: UserId, channel_id: ChannelId, limit: usize) -> bool {
        self.table().full_for(user_id, channel_id, limit)
    }

    pub fn time_sample(&self) -> Vec<VoiceSample> {
        let table = self.table();
        let mut humans: HashMap<ChannelId, usize> = HashMap::new();
        for state in table.states.values().filter(|state| !state.bot) {
            *humans.entry(state.channel_id).or_default() += 1;
        }
        let mut sample: Vec<VoiceSample> = table
            .states
            .iter()
            .filter(|(_, state)| !state.bot)
            .filter(|(_, state)| humans.get(&state.channel_id).copied().unwrap_or(0) >= 2)
            .filter(|(_, state)| !state.self_deaf && !state.server_deaf)
            .map(|(seat, state)| VoiceSample {
                user_id: seat.user_id,
                joined_at: state.joined_at,
                streaming: state.self_stream,
            })
            .collect();
        sample.sort_by_key(|entry| entry.user_id);
        sample.dedup_by_key(|entry| entry.user_id);
        sample
    }

    pub fn guild_seats(&self) -> Vec<crate::insights::Seated> {
        self.table()
            .states
            .iter()
            .filter(|(_, state)| !state.bot)
            .filter_map(|(seat, state)| {
                Some(crate::insights::Seated {
                    user_id: seat.user_id,
                    guild_id: state.guild_id?,
                    channel_id: state.channel_id,
                    for_secs: i64::try_from(state.joined_at.elapsed().as_secs())
                        .unwrap_or(i64::MAX),
                })
            })
            .collect()
    }

    pub fn occupancy(&self, channel_id: ChannelId) -> usize {
        self.table()
            .states
            .values()
            .filter(|state| state.channel_id == channel_id)
            .count()
    }

    pub fn mode_of(&self, channel_id: ChannelId) -> Option<VoiceMode> {
        self.table().modes.get(&channel_id).copied()
    }

    pub fn set_mode(&self, channel_id: ChannelId, mode: VoiceMode) -> bool {
        let mut table = self.table();
        if !table.occupied(channel_id) {
            return false;
        }
        table.modes.insert(channel_id, mode) != Some(mode)
    }

    pub fn orphans(
        &self,
        now: Instant,
        grace: Duration,
        connected: impl Fn(UserId) -> bool,
    ) -> Vec<UserId> {
        self.table()
            .states
            .iter()
            .filter(|(_, state)| now.saturating_duration_since(state.joined_at) >= grace)
            .map(|(seat, _)| seat.user_id)
            .filter(|user_id| !connected(*user_id))
            .collect::<std::collections::BTreeSet<UserId>>()
            .into_iter()
            .collect()
    }

    pub fn idle_bots(&self, now: Instant, grace: Duration) -> Vec<(UserId, GuildId)> {
        let mut idle: Vec<(UserId, GuildId)> = self
            .table()
            .states
            .iter()
            .filter(|(_, state)| state.bot)
            .filter(|(_, state)| now.saturating_duration_since(state.joined_at) >= grace)
            .filter_map(|(seat, state)| Some((seat.user_id, state.guild_id?)))
            .collect();
        idle.sort_unstable();
        idle
    }

    pub fn ask_in(&self, user_id: UserId, target: VoiceTarget) {
        let mut guard = self.table();
        let table = &mut *guard;
        table.states.ask_in(user_id, target, &table.rooms);
    }

    pub fn turn_away(&self, user_id: UserId) {
        let mut guard = self.table();
        let table = &mut *guard;
        table.states.close(user_id, &table.rooms);
    }

    pub fn ask_back(&self, user_id: UserId, device: SessionId) -> Option<VoiceTarget> {
        self.table().states.way_back(user_id, device)
    }

    pub fn leave(&self, user_id: UserId) -> Option<VoiceState> {
        self.leave_all(user_id).into_iter().next()
    }

    pub fn leave_all(&self, user_id: UserId) -> Vec<VoiceState> {
        self.quit(user_id, End::Over, |_| true)
    }

    pub fn cut_off(&self, user_id: UserId) -> Vec<VoiceState> {
        self.quit(user_id, End::Cut, |_| true)
    }

    pub fn leave_shard(&self, user_id: UserId, shard: Shard) -> Vec<VoiceState> {
        self.quit(user_id, End::Over, |target| in_shard(target, shard))
    }

    pub fn cut_off_shard(&self, user_id: UserId, shard: Shard) -> Vec<VoiceState> {
        self.quit(user_id, End::Cut, |target| in_shard(target, shard))
    }

    fn quit(
        &self,
        user_id: UserId,
        end: End,
        left: impl Fn(VoiceTarget) -> bool,
    ) -> Vec<VoiceState> {
        let mut table = self.table();
        if end != End::Cut {
            table.states.know(user_id);
        }
        table
            .evict(end, |member, target| member == user_id && left(target))
            .into_iter()
            .map(|(_, state)| state)
            .collect()
    }

    pub fn leave_occupation(&self, user_id: UserId, occupation: Occupation) -> Option<VoiceState> {
        self.table().end_occupation(End::Over, user_id, occupation)
    }

    pub fn leave_seat(&self, user_id: UserId, guild_id: GuildId) -> Option<VoiceState> {
        self.quit(user_id, End::Over, |target| {
            target.guild_id() == Some(guild_id)
        })
        .pop()
    }

    pub fn leave_call(&self, user_id: UserId, dm_id: ChannelId) -> Option<VoiceState> {
        self.quit(user_id, End::Over, |target| {
            target == VoiceTarget::Dm(dm_id)
        })
        .pop()
    }

    pub fn leave_channel(&self, channel_id: ChannelId) -> Evicted {
        self.table()
            .evict(End::Over, |_, target| target.channel_id() == channel_id)
    }

    pub fn leave_guild(&self, guild_id: GuildId) -> Evicted {
        self.table()
            .evict(End::Over, |_, target| target.guild_id() == Some(guild_id))
    }

    pub fn update(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        flags: VoiceFlags,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let state = table.state_at_mut(user_id, channel_id)?;
        if state.channel_id != channel_id || state.flags() == flags {
            return None;
        }
        state.self_mute = flags.self_mute;
        state.self_deaf = flags.self_deaf;
        state.allow_stream_clips &= flags.self_stream || !state.self_stream;
        state.self_stream = flags.self_stream;
        state.self_video = flags.self_video;
        state.trim();
        Some(*state)
    }

    pub fn set_stage_role(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        role: StageRole,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let state = table.state_at_mut(user_id, channel_id)?;
        if state.channel_id != channel_id || state.stage_role.is_none() {
            return None;
        }
        if role == StageRole::Speaker && !state.may_present {
            return None;
        }
        if state.stage_role == Some(role) && state.request_to_speak_at.is_none() {
            return None;
        }
        state.stage_role = Some(role);
        state.request_to_speak_at = None;
        state.trim();
        Some(*state)
    }

    pub fn send_to_audience(&self, user_id: UserId, channel_id: ChannelId) -> Option<VoiceState> {
        let mut table = self.table();
        self.mark_in(&mut table, Mark::Member(user_id, channel_id));
        let state = table.state_at_mut(user_id, channel_id)?;
        let role = state.stage_role?;
        state.may_present = false;
        if role.is_listener() && state.request_to_speak_at.is_none() {
            return None;
        }
        state.stage_role = Some(StageRole::Listener);
        state.request_to_speak_at = None;
        state.trim();
        Some(*state)
    }

    pub fn raise_hand(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        at: Option<u64>,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let state = table.state_at_mut(user_id, channel_id)?;
        if state.channel_id != channel_id || !state.stage_listener() {
            return None;
        }
        let next = at.map(|moment| state.request_to_speak_at.unwrap_or(moment));
        if state.request_to_speak_at == next {
            return None;
        }
        state.request_to_speak_at = next;
        Some(*state)
    }

    pub fn stage_roster(&self, channel_id: ChannelId) -> Vec<(UserId, VoiceState)> {
        let table = self.table();
        let mut roster: Vec<(UserId, VoiceState)> = table
            .states
            .iter()
            .filter(|(_, state)| state.channel_id == channel_id && state.on_stage())
            .map(|(seat, state)| (seat.user_id, *state))
            .collect();
        roster.sort_by_key(|(user_id, state)| (state.joined_at, *user_id));
        roster
    }

    pub fn moderate(
        &self,
        user_id: UserId,
        guild_id: GuildId,
        moderation: Moderation,
    ) -> Option<(VoiceState, bool)> {
        let mut table = self.table();
        self.mark_in(&mut table, Mark::MemberOf(user_id, guild_id));
        let seat = table.seat_in(user_id, guild_id)?;
        let state = table.states.get_mut(&seat)?;
        let before = *state;
        state.server_mute = moderation.server_mute;
        state.server_deaf = moderation.server_deaf;
        state.trim();
        Some((*state, !before.looks_like(state)))
    }

    pub fn set_replay(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        allowed: bool,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let state = table.state_at_mut(user_id, channel_id)?;
        if state.channel_id != channel_id || state.allow_voice_replay == allowed {
            return None;
        }
        state.allow_voice_replay = allowed;
        Some(*state)
    }

    pub fn set_stream_clips(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        allowed: bool,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let state = table.state_at_mut(user_id, channel_id)?;
        if state.channel_id != channel_id || state.allow_stream_clips == allowed {
            return None;
        }
        state.allow_stream_clips = allowed;
        Some(*state)
    }

    pub fn set_priority(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        speaking: bool,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let state = table.state_at_mut(user_id, channel_id)?;
        let allowed = !speaking || (state.may_prioritize && !state.silenced());
        if state.channel_id != channel_id || state.priority_speaking == speaking || !allowed {
            return None;
        }
        state.priority_speaking = speaking;
        Some(*state)
    }

    fn move_seat(
        table: &mut Table,
        seat: Seat,
        channel_id: ChannelId,
        rights: &SeatRights,
    ) -> Option<(VoiceState, VoiceState)> {
        let user_id = seat.user_id;
        let previous = *table.states.get(&seat)?;
        if previous.channel_id == channel_id {
            return Some((previous, previous));
        }
        let inherited = table
            .modes
            .get(&previous.channel_id)
            .copied()
            .unwrap_or_default();
        if !table.occupied(channel_id) {
            table.modes.insert(channel_id, inherited);
        }
        let encrypted = table.encryption_of(channel_id, rights.encrypted);
        let occupied_since = table.occupied_since(channel_id, unix_now_ms());
        let occupation = table.next_occupation();
        let state = table.states.get_mut(&seat)?;
        state.encrypted = encrypted;
        state.occupation = occupation;
        state.channel_id = channel_id;
        state.joined_at = Instant::now();
        state.occupied_since = occupied_since;
        state.self_stream = false;
        state.self_video = false;
        state.priority_speaking = false;
        state.allow_voice_replay = false;
        state.allow_stream_clips = false;
        state.stage_role = rights.stage;
        state.request_to_speak_at = None;
        state.confirm(rights);
        let current = *state;
        table.states.align_bots(channel_id, encrypted);
        table.lapse(user_id, previous);
        table.forget_if_empty(&previous);
        Some((previous, current))
    }

    pub fn set_whisper(
        &self,
        user_id: UserId,
        channel_id: ChannelId,
        targets: &[UserId],
    ) -> Result<WhisperChange, WhisperRefusal> {
        let mut table = self.table();
        let scope = table
            .states
            .get(&Seat::person(user_id))
            .copied()
            .filter(|state| state.channel_id == channel_id)
            .ok_or(WhisperRefusal::NotInChannel)?;
        let mut wanted: Vec<UserId> = targets.to_vec();
        wanted.sort_unstable();
        wanted.dedup();
        if wanted.contains(&user_id) {
            return Err(WhisperRefusal::ToSelf);
        }
        if wanted.len() > WHISPER_TARGETS_MAX {
            return Err(WhisperRefusal::TooMany);
        }
        if let Some(absent) = wanted
            .iter()
            .copied()
            .find(|target| table.seat_at(*target, channel_id).is_none())
        {
            return Err(WhisperRefusal::Absent(absent));
        }
        let current: Arc<[UserId]> = wanted.into();
        let previous = if current.is_empty() {
            table.whispers.remove(&user_id)
        } else {
            table.whispers.insert(user_id, current.clone())
        };
        Ok(WhisperChange {
            scope,
            previous: previous.unwrap_or_else(|| Arc::from(Vec::new())),
            current,
        })
    }

    pub fn restore_whisper(&self, user_id: UserId, channel_id: ChannelId, targets: Arc<[UserId]>) {
        let mut table = self.table();
        let seated = table.seat_at(user_id, channel_id).is_some();
        if !seated {
            return;
        }
        if targets.is_empty() {
            table.whispers.remove(&user_id);
        } else {
            table.whispers.insert(user_id, targets);
        }
    }

    pub fn whisper_of(&self, user_id: UserId) -> Arc<[UserId]> {
        self.table()
            .whispers
            .get(&user_id)
            .cloned()
            .unwrap_or_else(|| Arc::from(Vec::new()))
    }

    pub fn with_whisper(&self, user_id: UserId) -> Option<(VoiceState, Arc<[UserId]>)> {
        let table = self.table();
        let state = *table.state_of(user_id)?;
        let targets = table
            .whispers
            .get(&user_id)
            .cloned()
            .unwrap_or_else(|| Arc::from(Vec::new()));
        Some((state, targets))
    }

    pub fn whispers_towards(&self, user_id: UserId) -> Vec<(UserId, VoiceState)> {
        let table = self.table();
        let Some(channel_id) = table.state_of(user_id).map(|state| state.channel_id) else {
            return Vec::new();
        };
        let mut listed: Vec<(UserId, VoiceState)> = table
            .whispers
            .iter()
            .filter(|(_, targets)| targets.contains(&user_id))
            .filter_map(|(whisperer, _)| {
                table
                    .state_of(*whisperer)
                    .filter(|state| state.channel_id == channel_id)
                    .map(|state| (*whisperer, *state))
            })
            .collect();
        listed.sort_unstable_by_key(|(whisperer, _)| *whisperer);
        listed
    }

    pub fn take_lapsed(&self) -> Vec<LapsedWhisper> {
        std::mem::take(&mut self.table().lapsed)
    }

    pub fn participants(&self) -> Vec<(UserId, Instant)> {
        self.table()
            .states
            .iter()
            .map(|(seat, state)| (seat.user_id, state.joined_at))
            .collect()
    }

    pub fn get(&self, user_id: UserId) -> Option<VoiceState> {
        self.table().state_of(user_id).copied()
    }

    pub fn seat_in_channel(&self, user_id: UserId, channel_id: ChannelId) -> Option<VoiceState> {
        let table = self.table();
        let seat = table.seat_at(user_id, channel_id)?;
        table.states.get(&seat).copied()
    }

    pub fn get_in(&self, user_id: UserId, guild_id: GuildId) -> Option<VoiceState> {
        let table = self.table();
        let seat = table.seat_in(user_id, guild_id)?;
        table.states.get(&seat).copied()
    }

    pub fn seats(&self) -> Vec<(UserId, VoiceState)> {
        self.table().by_last_attempt(|_| true)
    }

    pub fn sits_in(&self, user_id: UserId, channel_id: ChannelId) -> bool {
        self.table().seat_at(user_id, channel_id).is_some()
    }

    pub fn occupying(&self, user_id: UserId, occupation: Occupation) -> Option<VoiceState> {
        self.table().occupied_by(user_id, occupation).copied()
    }

    pub fn adopt_relay_session(
        &self,
        user_id: UserId,
        occupation: Occupation,
        session: &str,
    ) -> Option<VoiceState> {
        let mut table = self.table();
        let current = *table.occupied_by(user_id, occupation)?;
        let kept = table.relayed.entry(occupation).or_default();
        if !kept.iter().any(|known| known == session) {
            if kept.len() >= RELAY_SESSIONS_KEPT {
                kept.pop_front();
            }
            kept.push_back(session.to_owned());
        }
        Some(current)
    }

    pub fn holds_relay_session(&self, occupation: Occupation, session: &str) -> bool {
        self.table().relayed.get(&occupation).is_some_and(|kept| {
            kept.iter()
                .any(|known| constant_time_eq(known.as_bytes(), session.as_bytes()))
        })
    }

    pub fn relay_sessions(&self) -> HashSet<String> {
        self.table()
            .relayed
            .values()
            .flat_map(|kept| kept.iter().cloned())
            .collect()
    }

    pub fn mls_roster(&self, channel_id: ChannelId) -> Evicted {
        let mut listed = self.table().members(channel_id);
        listed.retain(|(_, state)| !state.bot && !state.on_stage());
        listed
    }

    pub fn members_of(&self, channel_id: ChannelId) -> Vec<UserId> {
        self.table()
            .members(channel_id)
            .into_iter()
            .map(|(member, _)| member)
            .collect()
    }

    pub fn agreements_in(&self, channel_id: ChannelId) -> (Vec<UserId>, Vec<UserId>) {
        let present = self.table().members(channel_id);
        let agreeing = |consents: fn(&VoiceState) -> bool| {
            present
                .iter()
                .filter(|(_, state)| consents(state))
                .map(|(member, _)| *member)
                .collect()
        };
        (
            agreeing(|state| state.allow_voice_replay),
            agreeing(|state| state.allow_stream_clips),
        )
    }

    pub fn watch_of(&self, channel_id: ChannelId) -> Option<WatchState> {
        self.table()
            .watches
            .get(&channel_id)
            .map(|session| session.state.clone())
    }

    pub fn take_vacated(&self) -> Vec<(ChannelId, GuildId)> {
        std::mem::take(&mut self.table().vacated)
    }

    pub fn take_watch_changes(&self) -> Vec<(ChannelId, Option<GuildId>)> {
        std::mem::take(&mut self.table().watch_changes)
    }

    pub fn command_watch(
        &self,
        user_id: UserId,
        command: &WatchCommand,
        now_ms: u64,
    ) -> Result<WatchOutcome, WatchRefusal> {
        let mut table = self.table();
        let scope = *table
            .states
            .get(&Seat::person(user_id))
            .ok_or(WatchRefusal::NotInVoice)?;
        let channel_id = scope.channel_id;
        let members: Vec<UserId> = table
            .members(channel_id)
            .into_iter()
            .map(|(member, _)| member)
            .collect();
        let created = !table.watches.contains_key(&channel_id);
        if created {
            let WatchCommand::Start { shared_control, .. } = command else {
                return Err(WatchRefusal::NoSession);
            };
            table.watches.insert(
                channel_id,
                WatchSession::new(channel_id, scope.guild_id, user_id, *shared_control, now_ms),
            );
        }
        let applied = match table.watches.get_mut(&channel_id) {
            Some(session) => session
                .apply(user_id, command, now_ms, &members)
                .map(|change| (change, session.state.clone())),
            None => Err(WatchRefusal::NoSession),
        };
        let (change, state) = match applied {
            Ok(applied) => applied,
            Err(refusal) => {
                if created {
                    table.watches.remove(&channel_id);
                }
                return Err(refusal);
            }
        };
        let state = if change == Change::Stopped {
            table.watches.remove(&channel_id);
            None
        } else {
            Some(state)
        };
        Ok(WatchOutcome {
            scope,
            changed: created || change != Change::Unchanged,
            state,
            members,
        })
    }

    pub fn session_count(&self) -> usize {
        self.table().states.len()
    }

    pub fn in_guild(&self, guild_id: GuildId) -> Vec<(UserId, VoiceState)> {
        let mut listed: Vec<(UserId, VoiceState)> = self
            .table()
            .states
            .iter()
            .filter(|(_, state)| state.in_guild(guild_id))
            .map(|(seat, state)| (seat.user_id, *state))
            .collect();
        listed.sort_unstable_by_key(|(user_id, _)| *user_id);
        listed
    }

    pub fn snapshot(&self, guild_ids: &[GuildId]) -> Vec<VoiceStateEvent> {
        self.visible_to(guild_ids, None)
    }

    pub fn visible_to(
        &self,
        guild_ids: &[GuildId],
        viewer: Option<UserId>,
    ) -> Vec<VoiceStateEvent> {
        let table = self.table();
        let mut listed: Vec<VoiceStateEvent> = table
            .states
            .iter()
            .filter(|(_, state)| match state.guild_id {
                Some(guild_id) => guild_ids.contains(&guild_id),
                None => viewer.is_some_and(|viewer| table.hears(state.channel_id, viewer)),
            })
            .map(|(seat, state)| state.event(seat.user_id))
            .collect();
        listed.sort_unstable_by_key(|entry| entry.user_id);
        listed
    }

    pub fn recipients(&self, dm_id: ChannelId) -> Arc<[UserId]> {
        self.table()
            .rooms
            .get(&dm_id)
            .map_or_else(|| Arc::from(Vec::new()), |room| room.recipients.clone())
    }

    pub fn call(&self, dm_id: ChannelId) -> Option<DmCall> {
        self.table().call(dm_id)
    }

    pub fn first_entry(&self, dm_id: ChannelId, user_id: UserId) -> bool {
        self.table()
            .calls
            .get_mut(&dm_id)
            .is_some_and(|call| call.counted.insert(user_id))
    }

    pub fn reseat(&self, dm_id: ChannelId, recipients: &[UserId]) -> bool {
        let mut guard = self.table();
        let table = &mut *guard;
        self.mark_in(table, Mark::Room(dm_id));
        let Some(room) = table.rooms.get_mut(&dm_id) else {
            return false;
        };
        room.recipients = recipients.into();
        match table.calls.get_mut(&dm_id) {
            Some(call) => {
                call.ringing.retain(|rung| recipients.contains(rung));
                true
            }
            None => false,
        }
    }

    pub fn calls_for(&self, user_id: UserId) -> Vec<DmCall> {
        let table = self.table();
        let mut listed: Vec<DmCall> = table
            .calls
            .keys()
            .filter(|dm_id| table.hears(**dm_id, user_id))
            .filter_map(|dm_id| table.call(*dm_id))
            .collect();
        listed.sort_unstable_by_key(|call| call.dm_id);
        listed
    }

    pub fn ring(&self, dm_id: ChannelId, user_id: UserId, ring: Vec<UserId>) -> Option<u64> {
        let mut table = self.table();
        let inside = table
            .states
            .get(&Seat::person(user_id))
            .is_some_and(|state| state.dm_id() == Some(dm_id));
        if !inside || !table.calls.contains_key(&dm_id) {
            return None;
        }
        let present: Vec<UserId> = table
            .members(dm_id)
            .into_iter()
            .map(|(member, _)| member)
            .collect();
        let epoch = table.next_epoch();
        let call = table.calls.get_mut(&dm_id)?;
        call.caller = user_id;
        call.ringing = ring
            .into_iter()
            .filter(|rung| !present.contains(rung))
            .collect();
        call.answered = false;
        call.epoch = epoch;
        Some(epoch)
    }

    pub fn decline(&self, dm_id: ChannelId, user_id: UserId) -> Declined {
        let mut guard = self.table();
        let table = &mut *guard;
        table.states.turn_down(user_id, dm_id, &table.rooms);
        let Some(call) = table.calls.get_mut(&dm_id) else {
            return Declined::Idle;
        };
        call.ringing.retain(|rung| *rung != user_id);
        let silent = call.ringing.is_empty();
        if silent && table.unanswered(dm_id) {
            return Declined::Ended(table.end_call(dm_id));
        }
        table.call(dm_id).map_or(Declined::Idle, Declined::Updated)
    }

    pub fn expire(&self, dm_id: ChannelId, epoch: u64) -> Expired {
        let mut table = self.table();
        if !table
            .calls
            .get(&dm_id)
            .is_some_and(|call| call.epoch == epoch)
        {
            return Expired::Stale;
        }
        if table.unanswered(dm_id) {
            return Expired::Ended(table.end_call(dm_id));
        }
        let Some(call) = table
            .calls
            .get_mut(&dm_id)
            .filter(|call| !call.ringing.is_empty())
        else {
            return Expired::Stale;
        };
        call.ringing.clear();
        table.call(dm_id).map_or(Expired::Stale, Expired::Silenced)
    }

    pub fn sever(&self, left: UserId, right: UserId) -> Vec<(ChannelId, Evicted)> {
        let mut table = self.table();
        self.mark_in(&mut table, Mark::Calls(left, right));
        let mut doomed: Vec<ChannelId> = table
            .calls
            .keys()
            .filter(|dm_id| {
                table.rooms.get(dm_id).is_some_and(|room| {
                    !room.group
                        && room.recipients.contains(&left)
                        && room.recipients.contains(&right)
                })
            })
            .copied()
            .collect();
        doomed.sort_unstable();
        doomed
            .into_iter()
            .map(|dm_id| (dm_id, table.end_call(dm_id)))
            .collect()
    }
}

pub async fn coming_back<T>(entry: impl Future<Output = T>) -> T {
    RETURNING.scope((), entry).await
}

pub fn deliveries(
    recipients: &[UserId],
    scope: &VoiceState,
    name: &str,
    payload: serde_json::Value,
) -> Vec<GatewayEvent> {
    match scope.guild_id {
        Some(guild_id) => vec![GatewayEvent::guild(guild_id, name, payload)],
        None => GatewayEvent::users(recipients, name, &payload),
    }
}

pub fn publish(state: &AppState, scope: &VoiceState, name: &str, payload: serde_json::Value) {
    let recipients = match scope.dm_id() {
        Some(dm_id) => state.voice.recipients(dm_id),
        None => Arc::from(Vec::new()),
    };
    for event in deliveries(&recipients, scope, name, payload) {
        let _ = state.events.send(event);
    }
}

pub fn publish_in_channel(
    state: &AppState,
    scope: &VoiceState,
    name: &str,
    payload: serde_json::Value,
) {
    match scope.guild_id {
        Some(guild_id) => {
            let _ = state.events.send(GatewayEvent::channel(
                guild_id,
                scope.channel_id,
                name,
                payload,
            ));
        }
        None => publish(state, scope, name, payload),
    }
}

pub fn whisper_event(
    scope: &VoiceState,
    user_id: UserId,
    targets: Vec<UserId>,
) -> VoiceWhisperEvent {
    VoiceWhisperEvent {
        guild_id: scope.guild_id,
        channel_id: scope.channel_id,
        dm_id: scope.dm_id(),
        user_id,
        targets,
    }
}

fn tell_whisper(state: &AppState, recipient: UserId, event: &VoiceWhisperEvent) {
    let _ = state.events.send(GatewayEvent::user(
        recipient,
        VOICE_WHISPER_UPDATE,
        GatewayEvent::payload(event),
    ));
}

pub fn announce_whisper(
    state: &AppState,
    user_id: UserId,
    scope: &VoiceState,
    previous: &[UserId],
    current: &[UserId],
) {
    tell_whisper(
        state,
        user_id,
        &whisper_event(scope, user_id, current.to_vec()),
    );
    for target in current {
        tell_whisper(
            state,
            *target,
            &whisper_event(scope, user_id, vec![*target]),
        );
    }
    for target in previous.iter().filter(|target| !current.contains(target)) {
        tell_whisper(state, *target, &whisper_event(scope, user_id, Vec::new()));
    }
}

pub fn settle_whispers(state: &AppState) {
    for lapsed in state.voice.take_lapsed() {
        announce_whisper(state, lapsed.user_id, &lapsed.scope, &lapsed.targets, &[]);
    }
}

pub fn greet_whispers(state: &AppState, user_id: UserId) {
    for (whisperer, scope) in state.voice.whispers_towards(user_id) {
        tell_whisper(
            state,
            user_id,
            &whisper_event(&scope, whisperer, vec![user_id]),
        );
    }
}

pub fn quiet_speaker(state: &AppState, user_id: UserId, scope: &VoiceState) {
    let event = VoiceSpeakingEvent {
        guild_id: scope.guild_id,
        channel_id: scope.channel_id,
        dm_id: scope.dm_id(),
        user_id,
        speaking: false,
    };
    publish_in_channel(state, scope, VOICE_SPEAKING, GatewayEvent::payload(&event));
}

pub async fn apply_whisper(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    targets: &[UserId],
) -> Result<WhisperChange, WhisperRefusal> {
    let change = state.voice.set_whisper(user_id, channel_id, targets)?;
    if !change.changed() {
        return Ok(change);
    }
    settle_whispers(state);
    if state.voice.mode_of(channel_id) == Some(VoiceMode::Sfu) {
        if let Some(latest) = state.voice.get(user_id) {
            let narrowed = state.sfu.request(&sfu_state(state, user_id, &latest)).await;
            if narrowed.is_err() && !change.current.is_empty() {
                state
                    .voice
                    .restore_whisper(user_id, channel_id, change.previous.clone());
                return Err(WhisperRefusal::Unavailable);
            }
        }
    }
    quiet_speaker(state, user_id, &change.scope);
    announce_whisper(
        state,
        user_id,
        &change.scope,
        &change.previous,
        &change.current,
    );
    Ok(change)
}

pub(crate) fn settle_vacated(state: &AppState) {
    for released in state.voice.take_released() {
        let lost: &[VoiceRight] = if released.withdrawn {
            &[VoiceRight::Connect]
        } else {
            &[]
        };
        voice_rights::tell(
            state,
            released.user_id,
            &released.state,
            VoiceRightsStatus::Ended,
            lost,
        );
        if let Some(dm_id) = released.state.dm_id().filter(|_| released.settles_call) {
            calls::settle(state, dm_id);
        }
    }
    crate::api::voice_channels::vacated(state, state.voice.take_vacated());
}

pub fn announce_state(state: &AppState, user_id: UserId, current: &VoiceState) {
    settle_whispers(state);
    watch::settle(state);
    crate::gateway::activities::settle_voice(state);
    settle_vacated(state);
    state.voice_mls.between_batches(|announced| {
        let Some(seat) = state.voice.occupying(user_id, current.occupation) else {
            return;
        };
        if !seat.bot {
            announced.insert(user_id, seat.occupation);
        }
        show(state, user_id, &seat);
    });
}

fn show(state: &AppState, user_id: UserId, seat: &VoiceState) {
    publish(
        state,
        seat,
        VOICE_STATE_UPDATE,
        GatewayEvent::payload(&seat.event(user_id)),
    );
}

pub fn announce(state: &AppState, user_id: UserId, current: &VoiceState) {
    announce_state(state, user_id, current);
    if let Some(dm_id) = current.dm_id() {
        calls::refresh(state, dm_id);
    }
}

pub fn announce_departure(state: &AppState, user_id: UserId, previous: &VoiceState) {
    settle_whispers(state);
    watch::settle(state);
    crate::gateway::activities::settle_voice(state);
    settle_vacated(state);
    state.voice_mls.between_batches(|announced| {
        publish(
            state,
            previous,
            VOICE_STATE_UPDATE,
            GatewayEvent::payload(&previous.departure(user_id)),
        );
        let latest = announced.get(&user_id).filter(|_| !previous.bot);
        let Some(latest) = latest else {
            return;
        };
        match state.voice.occupying(user_id, *latest) {
            Some(seat) => show(state, user_id, &seat),
            None => {
                announced.remove(&user_id);
            }
        }
    });
}

pub fn left_for_its_own_seat(
    state: &AppState,
    user_id: UserId,
    device: SessionId,
    frame: &GatewayFrame,
) -> bool {
    let departure = frame.t.as_deref() == Some(VOICE_STATE_UPDATE)
        && frame.d.as_ref().is_some_and(|update| {
            update["channel_id"].is_null() && update["user_id"] == user_id.to_string()
        });
    let guild = frame
        .d
        .as_ref()
        .and_then(|update| update["guild_id"].as_str()?.parse().ok());
    departure
        && (state
            .voice
            .get(user_id)
            .is_some_and(|current| current.held_by(device))
            || state.voice.held_for(user_id, device, guild))
}

pub fn mode_event(scope: &VoiceState, mode: VoiceMode) -> VoiceModeEvent {
    VoiceModeEvent {
        guild_id: scope.guild_id,
        channel_id: scope.channel_id,
        dm_id: scope.dm_id(),
        mode,
    }
}

pub fn moved(
    state: &AppState,
    user_id: UserId,
    previous: &VoiceState,
    target: VoiceTarget,
    device: Option<SessionId>,
) {
    if let Some(prolonged) = state.voice.occupying(user_id, previous.occupation) {
        sync_sfu(state, user_id, &prolonged);
        return;
    }
    end_occupation(state, user_id, previous);
    if previous.session != device || !previous.reaches_audience_of(target) {
        announce_departure(state, user_id, previous);
    }
    if previous.channel_id == target.channel_id() {
        return;
    }
    if let Some(dm_id) = previous.dm_id() {
        calls::settle(state, dm_id);
    }
}

fn sfu_state(state: &AppState, user_id: UserId, current: &VoiceState) -> SfuCommand {
    SfuCommand::State {
        user_id,
        channel_id: current.channel_id,
        mute: current.muted(),
        deaf: current.deafened(),
        stream: current.self_stream,
        video: current.self_video,
        whisper_targets: state.voice.whisper_of(user_id).to_vec(),
        silenced: current.server_mute,
    }
}

pub fn drop_revoked(state: &AppState, user_id: UserId) -> bool {
    voice_round::mark(state, Mark::Person(user_id));
    state
        .voice
        .give_up_revoked(user_id, |session| state.rights.is_cut(user_id, session));
    settle_vacated(state);
    let mut freed = false;
    if let Some(seat) = state.voice.get(user_id) {
        let revoked = seat
            .session
            .is_some_and(|session| state.rights.is_cut(user_id, session));
        freed = revoked && vacate(state, user_id, &seat);
    }
    for link in state.relay.links_of(user_id) {
        if state.rights.is_cut(user_id, link.session) {
            state.relay.leave(link.channel_id, user_id, link.connection);
        }
    }
    freed
}

pub fn sync_sfu(state: &AppState, user_id: UserId, current: &VoiceState) {
    if state.voice.mode_of(current.channel_id) == Some(VoiceMode::Sfu) {
        state.sfu.notify(sfu_state(state, user_id, current));
    }
}

pub fn apply_flags(state: &AppState, user_id: UserId, channel_id: ChannelId, flags: VoiceFlags) {
    if let Some(updated) = state.voice.update(user_id, channel_id, flags) {
        announce(state, user_id, &updated);
        sync_sfu(state, user_id, &updated);
    }
}

pub fn drop_sfu_session(state: &AppState, user_id: UserId, channel_id: ChannelId) {
    end_sfu_session(state, user_id, channel_id, None);
}

pub fn refuse_sfu_session(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    session: String,
) {
    end_sfu_session(state, user_id, channel_id, Some(session));
}

fn end_sfu_session(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    session: Option<String>,
) {
    state.sfu.notify(SfuCommand::Disconnect {
        user_id,
        channel_id: Some(channel_id),
        session,
    });
    if state.voice.mode_of(channel_id) == Some(VoiceMode::Sfu) {
        let state = state.clone();
        tokio::spawn(async move {
            crate::api::voice::flush_codec_notices(&state, None).await;
        });
    }
}

pub fn end_occupation(state: &AppState, user_id: UserId, previous: &VoiceState) {
    if previous.bot {
        return;
    }
    drop_sfu_session(state, user_id, previous.channel_id);
    state.relay.release(user_id, |channel_id| {
        state.voice.sits_in(user_id, channel_id)
    });
}

pub(crate) fn depart(state: &AppState, user_id: UserId, previous: &VoiceState, announce: bool) {
    end_occupation(state, user_id, previous);
    if announce {
        announce_departure(state, user_id, previous);
    } else {
        settle_whispers(state);
        watch::settle(state);
        crate::gateway::activities::settle_voice(state);
        settle_vacated(state);
        state.voice_mls.between_batches(|announced| {
            if announced.get(&user_id) == Some(&previous.occupation) {
                announced.remove(&user_id);
            }
        });
    }
    if announce && previous.on_stage() {
        crate::api::stage::announce_later(state, previous.channel_id);
    }
    if let Some(dm_id) = previous.dm_id() {
        calls::settle(state, dm_id);
    }
}

pub fn dismiss(state: &AppState, evicted: &Evicted) {
    for (user_id, previous) in evicted {
        end_occupation(state, *user_id, previous);
        announce_departure(state, *user_id, previous);
    }
}

pub fn leave(state: &AppState, user_id: UserId) -> bool {
    let left = state.voice.leave_all(user_id);
    all_left(state, user_id, &left)
}

pub fn cut_off(state: &AppState, user_id: UserId) -> bool {
    let left = state.voice.cut_off(user_id);
    all_left(state, user_id, &left)
}

pub fn leave_shard(state: &AppState, user_id: UserId, shard: Shard) -> bool {
    let left = state.voice.leave_shard(user_id, shard);
    all_left(state, user_id, &left)
}

pub fn cut_off_shard(state: &AppState, user_id: UserId, shard: Shard) -> bool {
    let left = state.voice.cut_off_shard(user_id, shard);
    all_left(state, user_id, &left)
}

fn in_shard(target: VoiceTarget, shard: Shard) -> bool {
    target
        .guild_id()
        .is_some_and(|guild_id| shard.covers(guild_id))
}

fn all_left(state: &AppState, user_id: UserId, left: &[VoiceState]) -> bool {
    settle_vacated(state);
    for previous in left {
        depart(state, user_id, previous, true);
    }
    !left.is_empty()
}

pub fn leave_guild_member(state: &AppState, guild_id: GuildId, user_id: UserId) -> bool {
    let left = state.voice.leave_seat(user_id, guild_id);
    all_left(state, user_id, left.as_slice())
}

pub fn leave_call(state: &AppState, dm_id: ChannelId, user_id: UserId) -> bool {
    let left = state.voice.leave_call(user_id, dm_id);
    all_left(state, user_id, left.as_slice())
}

pub fn vacate(state: &AppState, user_id: UserId, seat: &VoiceState) -> bool {
    match state.voice.leave_occupation(user_id, seat.occupation) {
        Some(previous) => {
            depart(state, user_id, &previous, true);
            true
        }
        None => false,
    }
}

pub fn close_channel(state: &AppState, channel_id: ChannelId) -> usize {
    let evicted = state.voice.leave_channel(channel_id);
    settle_vacated(state);
    for (user_id, previous) in &evicted {
        depart(state, *user_id, previous, true);
    }
    evicted.len()
}

pub fn close_guild(state: &AppState, guild_id: GuildId) -> usize {
    let evicted = state.voice.leave_guild(guild_id);
    settle_vacated(state);
    for (user_id, previous) in &evicted {
        depart(state, *user_id, previous, false);
    }
    evicted.len()
}

pub fn fall_back_to_peers(state: &AppState, current: &VoiceState) -> bool {
    if !state.voice.set_mode(current.channel_id, VoiceMode::P2p) {
        return false;
    }
    publish_in_channel(
        state,
        current,
        VOICE_MODE_UPDATE,
        GatewayEvent::payload(&mode_event(current, VoiceMode::P2p)),
    );
    true
}

fn announce_consent(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    changed: Option<VoiceState>,
    repeats: bool,
) {
    let told = changed.or_else(|| {
        repeats
            .then(|| state.voice.seat_in_channel(user_id, channel_id))
            .flatten()
    });
    if let Some(current) = told {
        announce(state, user_id, &current);
    }
}

pub fn apply_replay(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    allowed: bool,
    repeats: bool,
) {
    let changed = state.voice.set_replay(user_id, channel_id, allowed);
    announce_consent(state, user_id, channel_id, changed, repeats);
}

pub fn apply_stream_clips(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    allowed: bool,
    repeats: bool,
) {
    let changed = state.voice.set_stream_clips(user_id, channel_id, allowed);
    announce_consent(state, user_id, channel_id, changed, repeats);
}

pub fn tell_agreements(state: &AppState, user_id: UserId, seat: &VoiceState, nonce: String) {
    let (voice_replay, stream_clips) = state.voice.agreements_in(seat.channel_id);
    let event = VoiceAgreementsEvent {
        guild_id: seat.guild_id,
        channel_id: seat.channel_id,
        dm_id: seat.dm_id(),
        nonce,
        voice_replay,
        stream_clips,
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        VOICE_AGREEMENTS,
        GatewayEvent::payload(&event),
    ));
}

pub fn apply_priority(state: &AppState, user_id: UserId, channel_id: ChannelId, speaking: bool) {
    if let Some(updated) = state.voice.set_priority(user_id, channel_id, speaking) {
        announce(state, user_id, &updated);
    }
}

pub async fn sweep_orphans(state: AppState) {
    let mut timer = tokio::time::interval(ORPHAN_SWEEP);
    timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        timer.tick().await;
        let orphaned = state
            .voice
            .orphans(Instant::now(), ORPHAN_GRACE, presence::is_connected);
        for user_id in orphaned {
            cut_off(&state, user_id);
        }
        voice_round::sweep(&state);
        let now = Instant::now();
        let silent = state.voice.idle_bots(
            now,
            Duration::from_secs(rcord_proto::bot_voice::BOT_VOICE_TICKET_TTL_SECS),
        );
        for (bot_user_id, guild_id) in silent {
            let unreached = !state.bots.reaches(bot_user_id, Some(guild_id));
            if unreached || !state.bot_voice.is_expected(bot_user_id, guild_id, now) {
                leave_guild_member(&state, guild_id, bot_user_id);
            }
        }
    }
}

#[cfg(test)]
mod chance;

#[cfg(test)]
pub(crate) use chance::Dice;

#[cfg(test)]
mod tests {
    use super::rounds::{Conclusion, Key, Round};
    use super::*;
    use crate::gateway::dispatcher::Scope;
    use crate::gateway::voice_verdict::{speech_denied, Place, Refusal, Verdict, Want};
    use rcord_db::repos::voice_places::KeptPlace;
    use rcord_proto::Permissions;

    const GUILD: GuildId = GuildId::from_u64(1);
    const LOBBY: ChannelId = ChannelId::from_u64(10);
    const STAGE: ChannelId = ChannelId::from_u64(11);
    const DIRECT: ChannelId = ChannelId::from_u64(40);
    const GROUP: ChannelId = ChannelId::from_u64(41);
    const FREE: Moderation = Moderation {
        server_mute: false,
        server_deaf: false,
    };

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    struct Admission {
        moderation: Moderation,
        stage_role: Option<StageRole>,
        bot: bool,
        speak_denied: bool,
        session: Option<SessionId>,
    }

    impl From<Moderation> for Admission {
        fn from(moderation: Moderation) -> Self {
            Self {
                moderation,
                ..Self::default()
            }
        }
    }

    impl Admission {
        fn rights(&self) -> SeatRights {
            SeatRights {
                moderation: self.moderation,
                speak_denied: self.speak_denied,
                stream: true,
                priority: true,
                stage: self.stage_role,
                ..SeatRights::default()
            }
        }
    }

    impl VoiceRegistry {
        fn join(
            &self,
            user_id: UserId,
            target: VoiceTarget,
            admission: Admission,
            preferred: VoiceMode,
            call: Option<CallSeat>,
            limit: Option<usize>,
        ) -> Option<Joined> {
            self.ask_in(user_id, target);
            self.is_let_in(user_id, target, admission, preferred, call, limit)
        }

        fn is_let_in(
            &self,
            user_id: UserId,
            target: VoiceTarget,
            admission: Admission,
            preferred: VoiceMode,
            call: Option<CallSeat>,
            limit: Option<usize>,
        ) -> Option<Joined> {
            let claim = self.claim(
                user_id,
                target,
                admission.bot,
                admission.session,
                None,
                false,
            );
            let began = self.begin_claim(claim)?;
            let rights = SeatRights {
                call,
                limit,
                ..admission.rights()
            };
            let settled = self.settle(claim, began, &rights, preferred);
            self.withdraw(claim);
            match settled {
                Settled::Seated(joined) => Some(joined),
                _ => None,
            }
        }

        fn move_to(
            &self,
            user_id: UserId,
            channel_id: ChannelId,
        ) -> Option<(VoiceState, VoiceState)> {
            let current = self.get(user_id)?;
            let target = VoiceTarget::Guild {
                guild_id: current.guild_id?,
                channel_id,
            };
            let claim = self.claim(
                user_id,
                target,
                current.bot,
                current.session,
                Some(current.occupation),
                current.encrypts,
            );
            let began = self.begin_claim(claim)?;
            let rights = SeatRights {
                moderation: Moderation {
                    server_mute: current.server_mute,
                    server_deaf: current.server_deaf,
                },
                speak_denied: current.speak_denied,
                stream: true,
                priority: true,
                ..SeatRights::default()
            };
            match self.settle_move(claim, began, &rights) {
                Relocated::Moved(moved) => Some(*moved),
                _ => None,
            }
        }

        fn confirmed(&self, user_id: UserId, rights: &SeatRights) -> Renewal {
            let occupation = self.get(user_id).expect("a seat").occupation;
            let began = self.begin_review(user_id, occupation).expect("a seat");
            self.renew(user_id, occupation, began, rights, false)
        }

        fn begin_claim(&self, claim: ClaimId) -> Option<u64> {
            let mut table = self.table();
            table.claims.contains_key(&claim).then(|| table.tick())
        }

        fn place_of(&self, user_id: UserId, occupation: Occupation) -> Option<Place> {
            let table = self.table();
            let held = table.states.held().iter();
            let held = held.map(|(seat, held)| (seat, &held.state));
            let mut places = table.states.iter().chain(held);
            places
                .find(|(seat, state)| seat.user_id == user_id && state.occupation == occupation)
                .map(|(_, state)| Place::of(state))
        }

        fn begin_review(&self, user_id: UserId, occupation: Occupation) -> Option<u64> {
            let place = self.place_of(user_id, occupation)?;
            let subject = (Key::Place(occupation), Want::Seat(user_id, place));
            Some(self.begin_slice(vec![subject]).began)
        }

        fn read_at(
            &self,
            (user_id, occupation): (UserId, Occupation),
            began: u64,
            now: Instant,
            verdict: Verdict,
        ) -> Option<Conclusion> {
            let place = self.place_of(user_id, occupation)?;
            let round = Round {
                began,
                subjects: vec![(Key::Place(occupation), Want::Seat(user_id, place))],
            };
            Some(self.conclude_round(round, vec![verdict], now, PATIENT))
        }

        fn overtaken(&self, occupation: Occupation, began: u64) -> bool {
            let table = self.table();
            let review = table.reviews.get(&occupation);
            review.is_some_and(|review| review.floor > began || review.read > began)
        }

        fn renew(
            &self,
            user_id: UserId,
            occupation: Occupation,
            began: u64,
            rights: &SeatRights,
            twice: bool,
        ) -> Renewal {
            let before = self.occupying(user_id, occupation).expect("a seat");
            let stale = self.overtaken(occupation, began);
            for _ in 0..=usize::from(twice) {
                let verdict = Verdict::Granted(Box::new(rights.clone()));
                let read = self.read_at((user_id, occupation), began, Instant::now(), verdict);
                assert!(read.is_some_and(|read| read.ended.is_empty()));
            }
            let after = self.occupying(user_id, occupation).expect("a seat");
            if stale && !twice {
                assert_eq!(before, after, "one overtaken reading changed a seat");
                Renewal::Stale
            } else if before.looks_like(&after) {
                Renewal::Kept
            } else {
                Renewal::Changed
            }
        }

        fn expel(
            &self,
            user_id: UserId,
            occupation: Occupation,
            began: u64,
            twice: bool,
        ) -> Expulsion {
            for _ in 0..=usize::from(twice) {
                let verdict = Verdict::Refused(Refusal::Forbidden);
                self.read_at((user_id, occupation), began, Instant::now(), verdict);
            }
            if self.occupying(user_id, occupation).is_none() {
                Expulsion::Left
            } else {
                Expulsion::Stale
            }
        }

        fn miss(&self, user_id: UserId, occupation: Occupation, now: Instant) {
            let began = self.begin_review(user_id, occupation).expect("a place");
            self.read_at((user_id, occupation), began, now, Verdict::Unreadable);
        }

        fn awaits_a_reading(&self, occupation: Occupation) -> bool {
            let table = self.table();
            let review = table.reviews.get(&occupation);
            review.is_some_and(|review| review.due)
        }

        fn doubt_guild(&self, guild_id: GuildId) -> u64 {
            self.mark(Mark::Guild(guild_id))
        }

        fn doubt_person(&self, user_id: UserId) {
            self.mark(Mark::Person(user_id));
        }

        fn invite(&self, user_id: UserId, occupation: Occupation, now: Instant) -> bool {
            let mut table = self.table();
            let mut held = table.states.held_mut();
            let found = held
                .find(|(seat, held)| seat.user_id == user_id && held.state.occupation == occupation)
                .map(|(_, held)| {
                    held.queued = false;
                    held.invited = Some(now);
                });
            found.is_some()
        }

        fn wait_again(&self, user_id: UserId, occupation: Occupation, readable: bool) {
            let invited =
                |held: &Held| held.state.occupation == occupation && held.invited.is_some();
            if !self.table().states.held().values().any(invited) {
                self.invite(user_id, occupation, Instant::now());
            }
            let began = self.begin_review(user_id, occupation).expect("a place");
            let verdict = if readable {
                Verdict::Granted(Box::default())
            } else {
                Verdict::Unreadable
            };
            let late = Instant::now() + rounds::RETURN_WINDOW;
            self.read_at((user_id, occupation), began, late, verdict);
        }

        fn give_up(&self, user_id: UserId, occupation: Occupation) -> bool {
            let began = self.begin_review(user_id, occupation).expect("a place");
            let refused = Verdict::Refused(Refusal::Forbidden);
            self.read_at((user_id, occupation), began, Instant::now(), refused)
                .is_some_and(|read| read.withdrawn == 1)
        }
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Renewal {
        Kept,
        Changed,
        Stale,
    }

    #[derive(Debug, PartialEq, Eq)]
    enum Expulsion {
        Left,
        Stale,
    }

    fn user(id: u64) -> UserId {
        UserId::from_u64(id)
    }

    fn room(channel_id: ChannelId) -> VoiceTarget {
        VoiceTarget::Guild {
            guild_id: GUILD,
            channel_id,
        }
    }

    fn flags(self_mute: bool, self_deaf: bool, self_stream: bool) -> VoiceFlags {
        VoiceFlags {
            self_mute,
            self_deaf,
            self_stream,
            self_video: false,
        }
    }

    fn join(registry: &VoiceRegistry, id: u64, channel_id: ChannelId) -> Joined {
        registry
            .join(
                user(id),
                room(channel_id),
                FREE.into(),
                VoiceMode::Sfu,
                None,
                None,
            )
            .expect("unlimited channel")
    }

    fn seat(members: &[u64], caller: u64) -> CallSeat {
        CallSeat {
            recipients: members.iter().map(|id| user(*id)).collect(),
            group: members.len() > 2,
            ring: members
                .iter()
                .filter(|id| **id != caller)
                .map(|id| user(*id))
                .collect(),
        }
    }

    fn call_in(registry: &VoiceRegistry, id: u64, dm_id: ChannelId, members: &[u64]) -> Joined {
        registry
            .join(
                user(id),
                VoiceTarget::Dm(dm_id),
                FREE.into(),
                VoiceMode::Sfu,
                Some(seat(members, id)),
                None,
            )
            .expect("private call")
    }

    fn ids(evicted: &Evicted) -> Vec<UserId> {
        evicted.iter().map(|(user_id, _)| *user_id).collect()
    }

    #[test]
    fn join_lists_the_peers_already_in_the_channel() {
        let registry = VoiceRegistry::default();
        let first = join(&registry, 3, LOBBY);
        assert!(first.previous.is_none());
        assert!(first.participants.is_empty());
        assert!(first.ring.is_none());
        join(&registry, 2, LOBBY);
        join(&registry, 9, STAGE);
        let third = join(&registry, 1, LOBBY);
        assert_eq!(third.participants, [user(2), user(3)]);

        let rejoined = join(&registry, 3, LOBBY);
        assert_eq!(rejoined.previous.map(|state| state.channel_id), Some(LOBBY));
        assert_eq!(rejoined.participants, [user(1), user(2)]);

        let moved = join(&registry, 2, STAGE);
        assert_eq!(moved.previous.map(|state| state.channel_id), Some(LOBBY));
        assert_eq!(moved.participants, [user(9)]);
    }

    #[test]
    fn a_relay_session_belongs_to_one_occupation_and_ends_with_it() {
        let registry = VoiceRegistry::default();
        let seat = |id: u64| registry.get(user(id)).expect("a seat").occupation;
        join(&registry, 1, LOBBY);
        join(&registry, 2, LOBBY);
        let first = seat(1);
        assert_ne!(first, seat(2));
        assert!(registry
            .adopt_relay_session(user(1), first, "one")
            .is_some());
        assert!(registry
            .adopt_relay_session(user(1), first, "one")
            .is_some());
        assert!(registry
            .adopt_relay_session(user(2), first, "stolen")
            .is_none());
        assert!(registry.holds_relay_session(first, "one"));
        assert!(!registry.holds_relay_session(first, "on"));
        assert!(!registry.holds_relay_session(seat(2), "one"));

        join(&registry, 1, LOBBY);
        assert_eq!(seat(1), first, "the same device in the same room");
        assert!(registry.holds_relay_session(first, "one"));

        let other_device = Admission {
            session: Some(SessionId::from_u64(77)),
            ..FREE.into()
        };
        registry
            .join(
                user(1),
                room(LOBBY),
                other_device,
                VoiceMode::Sfu,
                None,
                None,
            )
            .expect("the other device enters");
        let second = seat(1);
        assert_ne!(first, second);
        assert!(registry.occupying(user(1), first).is_none());
        assert!(!registry.holds_relay_session(first, "one"));
        assert!(!registry.holds_relay_session(second, "one"));
        assert!(registry
            .adopt_relay_session(user(1), first, "late")
            .is_none());
        assert!(registry.relay_sessions().is_empty());

        assert!(registry
            .adopt_relay_session(user(1), second, "two")
            .is_some());
        registry.move_to(user(1), STAGE).expect("a move");
        assert_ne!(seat(1), second);
        assert!(registry.relay_sessions().is_empty());
        assert!(registry.leave_occupation(user(1), second).is_none());
        let third = seat(1);
        assert!(registry
            .adopt_relay_session(user(1), third, "three")
            .is_some());
        assert_eq!(
            registry.relay_sessions(),
            HashSet::from(["three".to_owned()])
        );
        assert!(registry.leave_occupation(user(1), third).is_some());
        assert!(registry.relay_sessions().is_empty());
        assert!(!registry.sits_in(user(1), STAGE));
        assert!(registry.sits_in(user(2), LOBBY));
    }

    #[test]
    fn every_eviction_forgets_the_relay_sessions_of_the_seats_it_ends() {
        let registry = VoiceRegistry::default();
        for (id, channel_id) in [(1, LOBBY), (2, STAGE)] {
            join(&registry, id, channel_id);
            let seat = registry.get(user(id)).expect("a seat").occupation;
            registry
                .adopt_relay_session(user(id), seat, &format!("key-{id}"))
                .expect("adopted");
        }
        assert_eq!(registry.relay_sessions().len(), 2);
        registry.leave_channel(LOBBY);
        assert_eq!(
            registry.relay_sessions(),
            HashSet::from(["key-2".to_owned()])
        );
        registry.leave_guild(GUILD);
        assert!(registry.relay_sessions().is_empty());
    }

    #[test]
    fn an_occupation_keeps_only_its_latest_relay_sessions() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let seat = registry.get(user(1)).expect("a seat").occupation;
        for index in 0..=RELAY_SESSIONS_KEPT {
            registry
                .adopt_relay_session(user(1), seat, &index.to_string())
                .expect("adopted");
        }
        assert_eq!(registry.relay_sessions().len(), RELAY_SESSIONS_KEPT);
        assert!(!registry.holds_relay_session(seat, "0"));
        assert!(registry.holds_relay_session(seat, &RELAY_SESSIONS_KEPT.to_string()));
    }

    #[test]
    fn the_occupancy_start_lasts_while_the_channel_stays_occupied() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let opened = registry.get(user(1)).expect("first state").occupied_since;
        assert!(opened > 0);
        assert_eq!(
            registry
                .get(user(1))
                .expect("first state")
                .event(user(1))
                .occupied_since,
            Some(opened)
        );
        std::thread::sleep(Duration::from_millis(3));
        join(&registry, 2, LOBBY);
        assert_eq!(
            registry.get(user(2)).expect("second state").occupied_since,
            opened
        );
        registry.leave(user(1));
        join(&registry, 3, LOBBY);
        assert_eq!(
            registry.get(user(3)).expect("third state").occupied_since,
            opened
        );
        join(&registry, 2, LOBBY);
        assert_eq!(
            registry
                .get(user(2))
                .expect("rejoined state")
                .occupied_since,
            opened
        );

        join(&registry, 9, STAGE);
        let stage = registry.get(user(9)).expect("stage state").occupied_since;
        assert!(stage > opened);
        let (_, moved) = registry.move_to(user(2), STAGE).expect("moved state");
        assert_eq!(moved.occupied_since, stage);
        assert_eq!(moved.departure(user(2)).occupied_since, None);

        registry.leave(user(3));
        std::thread::sleep(Duration::from_millis(3));
        join(&registry, 4, LOBBY);
        assert!(
            registry
                .get(user(4))
                .expect("reopened state")
                .occupied_since
                > opened
        );
    }

    #[test]
    fn a_limited_channel_refuses_newcomers_once_it_is_full() {
        let registry = VoiceRegistry::default();
        let limited = |id: u64, capacity: Option<usize>| {
            registry.join(
                user(id),
                room(LOBBY),
                FREE.into(),
                VoiceMode::Sfu,
                None,
                capacity,
            )
        };
        assert!(limited(1, Some(2)).is_some());
        assert!(limited(2, Some(2)).is_some());
        assert_eq!(registry.occupancy(LOBBY), 2);
        assert!(registry.is_full(user(3), LOBBY, 2));
        assert!(limited(3, Some(2)).is_none(), "the channel is full");
        assert!(registry.get(user(3)).is_none());
        assert!(
            limited(2, Some(2)).is_some(),
            "a member already seated rejoins freely"
        );
        assert!(!registry.is_full(user(2), LOBBY, 2));
        assert!(
            limited(4, None).is_some(),
            "members who may move others ignore the limit"
        );
        assert_eq!(registry.occupancy(LOBBY), 3);
        registry.leave(user(1));
        registry.leave(user(4));
        assert!(limited(3, Some(2)).is_some());
        assert_eq!(registry.occupancy(STAGE), 0);
    }

    #[test]
    fn the_mode_of_a_channel_is_frozen_while_it_is_occupied() {
        let registry = VoiceRegistry::default();
        let first = registry
            .join(
                user(1),
                room(LOBBY),
                FREE.into(),
                VoiceMode::Sfu,
                None,
                None,
            )
            .expect("unlimited channel");
        assert_eq!(first.mode, VoiceMode::Sfu);
        let second = registry
            .join(
                user(2),
                room(LOBBY),
                FREE.into(),
                VoiceMode::P2p,
                None,
                None,
            )
            .expect("unlimited channel");
        assert_eq!(second.mode, VoiceMode::Sfu);
        assert!(registry.set_mode(LOBBY, VoiceMode::P2p));
        assert!(!registry.set_mode(LOBBY, VoiceMode::P2p));
        assert!(!registry.set_mode(STAGE, VoiceMode::P2p));
        let third = registry
            .join(
                user(3),
                room(LOBBY),
                FREE.into(),
                VoiceMode::Sfu,
                None,
                None,
            )
            .expect("unlimited channel");
        assert_eq!(third.mode, VoiceMode::P2p);
        for id in 1..=3 {
            registry.leave(user(id));
        }
        assert_eq!(registry.mode_of(LOBBY), None);
        let fresh = registry
            .join(
                user(4),
                room(LOBBY),
                FREE.into(),
                VoiceMode::Sfu,
                None,
                None,
            )
            .expect("unlimited channel");
        assert_eq!(fresh.mode, VoiceMode::Sfu);
        let elsewhere = registry
            .join(
                user(4),
                room(STAGE),
                FREE.into(),
                VoiceMode::P2p,
                None,
                None,
            )
            .expect("unlimited channel");
        assert_eq!(elsewhere.mode, VoiceMode::P2p);
        assert_eq!(registry.mode_of(LOBBY), None);
    }

    #[test]
    fn moderation_flags_are_kept_and_moves_inherit_the_mode() {
        let registry = VoiceRegistry::default();
        let muted = Moderation {
            server_mute: true,
            server_deaf: false,
        };
        let joined = registry
            .join(
                user(1),
                room(LOBBY),
                muted.into(),
                VoiceMode::Sfu,
                None,
                None,
            )
            .expect("unlimited channel");
        assert!(joined.previous.is_none());
        let state = registry.get(user(1)).expect("state");
        assert!(state.server_mute && state.muted() && !state.deafened());
        let event = state.event(user(1));
        assert!(event.server_mute && !event.server_deaf);

        let deafened = Moderation {
            server_mute: true,
            server_deaf: true,
        };
        let (updated, changed) = registry
            .moderate(user(1), GUILD, deafened)
            .expect("connected");
        assert!(changed && updated.deafened());
        let (_, again) = registry
            .moderate(user(1), GUILD, deafened)
            .expect("connected");
        assert!(!again);
        assert!(registry
            .moderate(user(1), GuildId::from_u64(2), deafened)
            .is_none());
        assert!(registry.moderate(user(9), GUILD, deafened).is_none());

        let (before, after) = registry.move_to(user(1), STAGE).expect("moved");
        assert_eq!(before.channel_id, LOBBY);
        assert_eq!(after.channel_id, STAGE);
        assert!(after.server_mute && after.server_deaf);
        assert_eq!(registry.mode_of(STAGE), Some(VoiceMode::Sfu));
        assert_eq!(registry.mode_of(LOBBY), None);
        let (same, unchanged) = registry.move_to(user(1), STAGE).expect("same channel");
        assert_eq!(same, unchanged);
        assert!(registry.move_to(user(9), STAGE).is_none());
        assert_eq!(registry.in_guild(GUILD).len(), 1);
        assert!(registry.in_guild(GuildId::from_u64(2)).is_empty());
    }

    #[test]
    fn update_only_applies_to_the_joined_channel_and_real_changes() {
        let registry = VoiceRegistry::default();
        let mute = flags(true, false, false);
        assert!(registry.update(user(1), LOBBY, mute).is_none());
        join(&registry, 1, LOBBY);
        assert!(registry.update(user(1), STAGE, mute).is_none());
        assert!(registry
            .update(user(1), LOBBY, VoiceFlags::default())
            .is_none());
        let muted = registry.update(user(1), LOBBY, mute).expect("mute applies");
        assert!(muted.self_mute && !muted.self_deaf && !muted.self_stream);
        let live = registry
            .update(user(1), LOBBY, flags(true, false, true))
            .expect("stream flag applies");
        assert!(live.self_stream);
        assert!(registry
            .update(user(1), LOBBY, flags(true, false, true))
            .is_none());
        let muted = registry
            .update(user(1), LOBBY, mute)
            .expect("stream flag clears");
        assert!(!muted.self_stream);
        assert_eq!(registry.get(user(1)), Some(muted));
        assert_eq!(
            registry.leave(user(1)).map(|state| state.self_mute),
            Some(true)
        );
        assert!(registry.leave(user(1)).is_none());
        assert!(registry.get(user(1)).is_none());
    }

    #[test]
    fn whispers_name_present_members_and_lapse_with_their_author() {
        let registry = VoiceRegistry::default();
        for id in 1..=3 {
            join(&registry, id, LOBBY);
        }
        join(&registry, 4, STAGE);
        assert_eq!(
            registry.set_whisper(user(9), LOBBY, &[user(2)]).err(),
            Some(WhisperRefusal::NotInChannel)
        );
        assert_eq!(
            registry.set_whisper(user(1), STAGE, &[user(2)]).err(),
            Some(WhisperRefusal::NotInChannel)
        );
        assert_eq!(
            registry.set_whisper(user(1), LOBBY, &[user(1)]).err(),
            Some(WhisperRefusal::ToSelf)
        );
        assert_eq!(
            registry.set_whisper(user(1), LOBBY, &[user(4)]).err(),
            Some(WhisperRefusal::Absent(user(4)))
        );
        let crowd: Vec<UserId> = (10..=20).map(user).collect();
        assert_eq!(
            registry.set_whisper(user(1), LOBBY, &crowd).err(),
            Some(WhisperRefusal::TooMany)
        );
        assert!(registry.whisper_of(user(1)).is_empty());

        let change = registry
            .set_whisper(user(1), LOBBY, &[user(3), user(2), user(3)])
            .expect("whisper to present members");
        assert!(change.changed());
        assert!(change.previous.is_empty());
        assert_eq!(&*change.current, &[user(2), user(3)]);
        assert_eq!(&*registry.whisper_of(user(1)), &[user(2), user(3)]);
        let again = registry
            .set_whisper(user(1), LOBBY, &[user(2), user(3)])
            .expect("same whisper");
        assert!(!again.changed());
        assert_eq!(
            registry
                .with_whisper(user(1))
                .map(|(state, targets)| (state.channel_id, targets.len())),
            Some((LOBBY, 2))
        );
        assert_eq!(
            registry
                .whispers_towards(user(2))
                .into_iter()
                .map(|(whisperer, _)| whisperer)
                .collect::<Vec<_>>(),
            [user(1)]
        );
        assert!(registry.whispers_towards(user(4)).is_empty());

        assert!(registry.leave(user(2)).is_some());
        assert!(registry.take_lapsed().is_empty());
        assert_eq!(&*registry.whisper_of(user(1)), &[user(2), user(3)]);
        join(&registry, 2, LOBBY);
        assert_eq!(registry.whispers_towards(user(2)).len(), 1);

        assert!(registry.move_to(user(1), STAGE).is_some());
        assert!(registry.whisper_of(user(1)).is_empty());
        let lapsed = registry.take_lapsed();
        assert_eq!(lapsed.len(), 1);
        assert_eq!(lapsed[0].user_id, user(1));
        assert_eq!(lapsed[0].scope.channel_id, LOBBY);
        assert_eq!(&*lapsed[0].targets, &[user(2), user(3)]);
        assert!(registry.take_lapsed().is_empty());

        registry
            .set_whisper(user(1), STAGE, &[user(4)])
            .expect("whisper in the new channel");
        join(&registry, 1, STAGE);
        assert_eq!(registry.take_lapsed().len(), 1);
        registry
            .set_whisper(user(1), STAGE, &[user(4)])
            .expect("whisper after rejoining");
        let cleared = registry
            .set_whisper(user(1), STAGE, &[])
            .expect("back to everyone");
        assert!(cleared.changed() && cleared.current.is_empty());
        assert!(registry.take_lapsed().is_empty());
        registry
            .set_whisper(user(1), STAGE, &[user(4)])
            .expect("whisper once more");
        assert_eq!(registry.leave_channel(STAGE).len(), 2);
        assert_eq!(registry.take_lapsed().len(), 1);
    }

    #[test]
    fn video_flags_are_tracked_and_reset_by_a_move() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let camera = VoiceFlags {
            self_video: true,
            ..VoiceFlags::default()
        };
        assert!(camera.enables_video_over(&VoiceFlags::default()));
        assert!(!camera.enables_video_over(&camera));
        assert!(flags(false, false, true).enables_video_over(&camera));
        assert!(!camera
            .without_video()
            .enables_video_over(&VoiceFlags::default()));
        let filming = registry.update(user(1), LOBBY, camera).expect("camera on");
        assert!(filming.self_video && !filming.self_stream && filming.broadcasting());
        assert_eq!(filming.flags(), camera);
        let both = VoiceFlags {
            self_stream: true,
            ..camera
        };
        let live = registry.update(user(1), LOBBY, both).expect("screen on");
        assert!(live.self_stream && live.self_video);
        assert!(registry.snapshot(&[GUILD])[0].self_video);
        let (before, after) = registry.move_to(user(1), STAGE).expect("moved");
        assert!(before.broadcasting());
        assert!(!after.broadcasting());
        assert!(!after.self_stream && !after.self_video);
        let quiet = registry
            .update(user(1), STAGE, flags(true, false, false))
            .expect("mute applies");
        assert!(!quiet.broadcasting());
    }

    #[test]
    fn snapshot_is_limited_to_the_requested_guilds() {
        let registry = VoiceRegistry::default();
        let other_guild = GuildId::from_u64(2);
        join(&registry, 5, LOBBY);
        join(&registry, 4, STAGE);
        registry
            .join(
                user(6),
                VoiceTarget::Guild {
                    guild_id: other_guild,
                    channel_id: ChannelId::from_u64(20),
                },
                FREE.into(),
                VoiceMode::P2p,
                None,
                None,
            )
            .expect("unlimited channel");
        call_in(&registry, 7, DIRECT, &[7, 8]);
        let listed = registry.snapshot(&[GUILD]);
        let users: Vec<u64> = listed.iter().map(|entry| entry.user_id.as_u64()).collect();
        assert_eq!(users, [4, 5]);
        assert_eq!(listed[0].channel_id, Some(STAGE));
        assert!(registry.snapshot(&[]).is_empty());
        let heard = registry.visible_to(&[GUILD], Some(user(8)));
        let users: Vec<u64> = heard.iter().map(|entry| entry.user_id.as_u64()).collect();
        assert_eq!(users, [4, 5, 7]);
        assert_eq!(heard[2].guild_id, None);
        assert_eq!(heard[2].dm_id, Some(DIRECT));
        assert!(registry.visible_to(&[], Some(user(9))).is_empty());
    }

    #[test]
    fn deleted_channels_and_guilds_evict_their_participants() {
        let registry = VoiceRegistry::default();
        let other_guild = GuildId::from_u64(2);
        join(&registry, 3, LOBBY);
        join(&registry, 1, LOBBY);
        join(&registry, 2, STAGE);
        registry
            .join(
                user(4),
                VoiceTarget::Guild {
                    guild_id: other_guild,
                    channel_id: ChannelId::from_u64(20),
                },
                FREE.into(),
                VoiceMode::P2p,
                None,
                None,
            )
            .expect("unlimited channel");
        call_in(&registry, 5, DIRECT, &[5, 6]);

        let evicted = ids(&registry.leave_channel(LOBBY));
        assert_eq!(evicted, [user(1), user(3)]);
        assert!(registry.leave_channel(LOBBY).is_empty());
        assert_eq!(registry.mode_of(LOBBY), None);
        assert!(registry.get(user(1)).is_none());
        assert_eq!(
            registry.get(user(2)).map(|state| state.channel_id),
            Some(STAGE)
        );

        let evicted = registry.leave_guild(GUILD);
        assert_eq!(ids(&evicted), [user(2)]);
        assert!(registry.leave_guild(GUILD).is_empty());
        assert_eq!(
            registry.get(user(4)).and_then(|state| state.guild_id),
            Some(other_guild)
        );
        assert_eq!(registry.leave_guild(other_guild).len(), 1);
        assert_eq!(
            registry.get(user(5)).and_then(|state| state.dm_id()),
            Some(DIRECT)
        );
    }

    #[test]
    fn orphans_are_gatewayless_states_older_than_the_grace_period() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        join(&registry, 2, LOBBY);
        let grace = Duration::from_secs(60);
        let online = |candidate: UserId| candidate == user(1);
        let now = Instant::now();
        assert!(registry.orphans(now, grace, online).is_empty());
        let later = now + grace + Duration::from_secs(1);
        assert_eq!(registry.orphans(later, grace, online), [user(2)]);
        assert!(registry.orphans(later, grace, |_| true).is_empty());
        registry.leave(user(2));
        assert!(registry.orphans(later, grace, online).is_empty());
    }

    #[test]
    fn the_first_participant_starts_a_call_that_rings_the_others() {
        let registry = VoiceRegistry::default();
        let opened = call_in(&registry, 1, GROUP, &[1, 2, 3]);
        let epoch = opened.ring.expect("a new call rings");
        let call = registry.call(GROUP).expect("active call");
        assert_eq!(call.caller_id, user(1));
        assert_eq!(call.ringing, [user(2), user(3)]);
        assert_eq!(call.participants.len(), 1);
        let state = registry.get(user(1)).expect("caller state");
        assert_eq!(state.dm_id(), Some(GROUP));
        assert!(state.guild_id.is_none());
        assert!(registry.ring(GROUP, user(9), vec![user(2)]).is_none());

        let rejoined = call_in(&registry, 1, GROUP, &[1, 2, 3]);
        assert!(rejoined.ring.is_none());
        assert_eq!(registry.call(GROUP).expect("call").ringing.len(), 2);

        let answered = call_in(&registry, 2, GROUP, &[1, 2, 3]);
        assert!(answered.ring.is_none());
        assert_eq!(answered.participants, [user(1)]);
        let call = registry.call(GROUP).expect("call");
        assert_eq!(call.ringing, [user(3)]);
        assert_eq!(call.participants.len(), 2);
        assert!(matches!(registry.expire(GROUP, epoch + 1), Expired::Stale));
        assert!(registry.first_entry(GROUP, user(1)));
        assert!(!registry.first_entry(GROUP, user(1)), "a call counts once");
        assert!(registry.first_entry(GROUP, user(2)));
        assert!(!registry.first_entry(DIRECT, user(1)), "no such call");
        match registry.expire(GROUP, epoch) {
            Expired::Silenced(call) => assert!(call.ringing.is_empty()),
            _ => panic!("an answered call only stops ringing"),
        }
        assert!(matches!(registry.expire(GROUP, epoch), Expired::Stale));
        assert_eq!(registry.calls_for(user(3)).len(), 1);
        assert!(registry.calls_for(user(9)).is_empty());

        registry.leave(user(1));
        assert!(registry.call(GROUP).is_some());
        registry.leave(user(2));
        assert!(registry.call(GROUP).is_none());
        assert_eq!(registry.mode_of(GROUP), None);
        assert_eq!(registry.recipients(GROUP).len(), 3);
    }

    #[test]
    fn unanswered_and_declined_calls_end_and_evict_the_caller() {
        let registry = VoiceRegistry::default();
        let epoch = call_in(&registry, 1, DIRECT, &[1, 2])
            .ring
            .expect("ringing");
        match registry.expire(DIRECT, epoch) {
            Expired::Ended(evicted) => assert_eq!(ids(&evicted), [user(1)]),
            _ => panic!("an unanswered call ends"),
        }
        assert!(registry.get(user(1)).is_none());
        assert!(registry.call(DIRECT).is_none());

        call_in(&registry, 1, DIRECT, &[1, 2]);
        match registry.decline(DIRECT, user(2)) {
            Declined::Ended(evicted) => assert_eq!(ids(&evicted), [user(1)]),
            _ => panic!("a declined direct call ends"),
        }
        assert!(matches!(registry.decline(DIRECT, user(2)), Declined::Idle));

        call_in(&registry, 1, GROUP, &[1, 2, 3]);
        match registry.decline(GROUP, user(2)) {
            Declined::Updated(call) => assert_eq!(call.ringing, [user(3)]),
            _ => panic!("the group keeps ringing the others"),
        }
        assert!(matches!(
            registry.decline(GROUP, user(3)),
            Declined::Ended(_)
        ));

        call_in(&registry, 1, GROUP, &[1, 2, 3]);
        call_in(&registry, 2, GROUP, &[1, 2, 3]);
        assert!(matches!(
            registry.decline(GROUP, user(3)),
            Declined::Updated(_)
        ));
        registry.leave(user(2));
        let epoch = registry
            .ring(GROUP, user(1), vec![user(2), user(3)])
            .expect("ring again");
        assert_eq!(
            registry.call(GROUP).expect("call").ringing,
            [user(2), user(3)]
        );
        assert!(matches!(registry.expire(GROUP, epoch), Expired::Ended(_)));
    }

    #[test]
    fn blocking_severs_only_direct_calls_between_the_two_users() {
        let registry = VoiceRegistry::default();
        call_in(&registry, 1, DIRECT, &[1, 2]);
        call_in(&registry, 2, DIRECT, &[1, 2]);
        call_in(&registry, 3, GROUP, &[1, 2, 3]);
        assert!(registry.sever(user(1), user(3)).is_empty());
        let severed = registry.sever(user(2), user(1));
        assert_eq!(severed.len(), 1);
        assert_eq!(severed[0].0, DIRECT);
        assert_eq!(ids(&severed[0].1), [user(1), user(2)]);
        assert!(registry.call(DIRECT).is_none());
        assert!(registry.call(GROUP).is_some());
    }

    #[test]
    fn events_reach_the_guild_or_the_call_recipients() {
        let state = VoiceState {
            occupation: Occupation(1),
            guild_id: Some(GUILD),
            channel_id: LOBBY,
            self_mute: true,
            self_deaf: false,
            self_stream: true,
            self_video: true,
            server_mute: false,
            server_deaf: true,
            joined_at: Instant::now(),
            occupied_since: 1_700_000_000_000,
            priority_speaking: false,
            allow_voice_replay: false,
            allow_stream_clips: false,
            stage_role: None,
            request_to_speak_at: None,
            bot: false,
            speak_denied: false,
            session: None,
            may_stream: true,
            may_prioritize: true,
            may_present: false,
            encrypts: false,
            encrypted: false,
        };
        let joined = deliveries(
            &[],
            &state,
            VOICE_STATE_UPDATE,
            GatewayEvent::payload(&state.event(user(7))),
        );
        assert_eq!(joined.len(), 1);
        assert_eq!(joined[0].scope, Scope::Guild(GUILD));
        assert_eq!(joined[0].frame.t.as_deref(), Some("VOICE_STATE_UPDATE"));
        let data = joined[0].frame.d.clone().unwrap_or_default();
        assert_eq!(data["channel_id"], "10");
        assert_eq!(data["user_id"], "7");
        assert_eq!(data["self_mute"], true);
        assert_eq!(data["self_stream"], true);
        assert_eq!(data["self_video"], true);
        assert_eq!(data["server_mute"], false);
        assert_eq!(data["server_deaf"], true);
        assert!(data.get("dm_id").is_none());

        let left = serde_json::to_value(state.departure(user(7))).unwrap_or_default();
        assert!(left["channel_id"].is_null());
        assert_eq!(left["guild_id"], "1");

        let mode = serde_json::to_value(mode_event(&state, VoiceMode::P2p)).unwrap_or_default();
        assert_eq!(mode["mode"], "p2p");
        assert_eq!(mode["channel_id"], "10");

        let private = VoiceState {
            guild_id: None,
            channel_id: DIRECT,
            ..state
        };
        let rung = deliveries(
            &[user(7), user(8)],
            &private,
            VOICE_STATE_UPDATE,
            GatewayEvent::payload(&private.event(user(7))),
        );
        let scopes: Vec<Scope> = rung.iter().map(|event| event.scope).collect();
        assert_eq!(scopes, [Scope::User(user(7)), Scope::User(user(8))]);
        let data = rung[0].frame.d.clone().unwrap_or_default();
        assert!(data["guild_id"].is_null());
        assert_eq!(data["dm_id"], "40");
        assert_eq!(data["channel_id"], "40");
        let left = serde_json::to_value(private.departure(user(7))).unwrap_or_default();
        assert_eq!(left["dm_id"], "40");
        assert!(left["channel_id"].is_null());
        assert!(private.reaches_audience_of(VoiceTarget::Dm(DIRECT)));
        assert!(!private.reaches_audience_of(VoiceTarget::Dm(GROUP)));
        assert!(!private.reaches_audience_of(room(LOBBY)));
        assert!(state.reaches_audience_of(room(STAGE)));
        assert!(!state.reaches_audience_of(VoiceTarget::Dm(DIRECT)));
    }

    #[test]
    fn a_member_denied_speak_is_muted_and_flagged_until_allowed_again() {
        let registry = VoiceRegistry::default();
        let denied = Admission {
            moderation: FREE,
            speak_denied: true,
            session: Some(SessionId::from_u64(77)),
            ..Admission::default()
        };
        registry
            .join(user(1), room(LOBBY), denied, VoiceMode::Sfu, None, None)
            .expect("seat");
        let seated = registry.get(user(1)).expect("seated");
        assert!(seated.muted() && seated.silenced() && !seated.self_mute);
        assert_eq!(seated.session, Some(SessionId::from_u64(77)));
        let event = seated.event(user(1));
        assert!(event.suppress);
        assert_eq!(
            serde_json::to_value(&event).unwrap_or_default()["suppress"],
            true
        );
        assert!(!seated.departure(user(1)).suppress);
        assert!(matches!(
            registry.confirmed(user(1), &denied.rights()),
            Renewal::Kept
        ));
        assert_eq!(
            registry.confirmed(user(1), &Admission::from(FREE).rights()),
            Renewal::Changed
        );
        let lifted = registry.get(user(1)).expect("a seat");
        assert!(!lifted.muted());
        assert!(serde_json::to_value(lifted.event(user(1)))
            .unwrap_or_default()
            .get("suppress")
            .is_none());
        assert!(speech_denied(
            rcord_proto::rest::ChannelType::Voice,
            Permissions::VIEW_CHANNEL | Permissions::CONNECT
        ));
        assert!(!speech_denied(
            rcord_proto::rest::ChannelType::Stage,
            Permissions::VIEW_CHANNEL | Permissions::CONNECT
        ));
        assert!(!speech_denied(
            rcord_proto::rest::ChannelType::Voice,
            Permissions::ADMINISTRATOR
        ));
    }

    #[test]
    fn a_claim_holds_the_room_without_a_seat_until_a_reading_begun_after_its_last_doubt() {
        let registry = VoiceRegistry::default();
        let rights = SeatRights::default();
        let claim = registry.claim(user(1), room(LOBBY), false, None, None, false);
        assert!(registry.expected(LOBBY) && registry.get(user(1)).is_none());
        assert!(registry.visible_to(&[GUILD], None).is_empty());
        let early = registry.begin_claim(claim).expect("a claim");
        registry.doubt_guild(GUILD);
        assert!(matches!(
            registry.settle(claim, early, &rights, VoiceMode::Sfu),
            Settled::Stale
        ));
        assert!(registry.get(user(1)).is_none());
        let late = registry.begin_claim(claim).expect("a claim");
        assert!(matches!(
            registry.settle(claim, late, &rights, VoiceMode::Sfu),
            Settled::Seated(_)
        ));
        assert!(registry.get(user(1)).is_some());
        let second = registry.claim(user(2), room(STAGE), false, None, None, false);
        let began = registry.begin_claim(second).expect("a claim");
        registry.leave_all(user(2));
        assert!(matches!(
            registry.settle(second, began, &rights, VoiceMode::Sfu),
            Settled::Gone
        ));
        assert!(!registry.expected(STAGE));
    }

    #[test]
    fn a_reading_asked_while_the_same_seat_is_taken_again_is_still_owed() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let seat = registry.get(user(1)).expect("a seat");
        let again = |asked: bool| {
            let claim = registry.claim(user(1), room(LOBBY), false, seat.session, None, false);
            let began = registry.begin_claim(claim).expect("a claim");
            if asked {
                registry.table().defer(seat.occupation);
            }
            assert!(matches!(
                registry.settle(claim, began, &SeatRights::default(), VoiceMode::Sfu),
                Settled::Seated(_)
            ));
            assert_eq!(
                registry.get(user(1)).expect("a seat").occupation,
                seat.occupation
            );
            registry.due().len()
        };
        assert_eq!(again(false), 0);
        assert_eq!(
            again(true),
            1,
            "a share that waits for this reading must be answered"
        );
        assert_eq!(again(false), 0, "a reading begun later answers it");
    }

    #[test]
    fn a_robot_left_alone_never_keeps_the_setting_of_the_previous_call() {
        let registry = VoiceRegistry::default();
        let enter = |id: u64, bot: bool, encrypts: bool, wanted: bool| {
            let claim = registry.claim(user(id), room(LOBBY), bot, None, None, encrypts);
            let began = registry.begin_claim(claim).expect("a claim");
            let rights = SeatRights {
                encrypted: wanted,
                ..SeatRights::default()
            };
            match registry.settle(claim, began, &rights, VoiceMode::Sfu) {
                Settled::Seated(joined) => Ok(joined.encrypted),
                Settled::Barred(bar) => Err(bar),
                _ => panic!("neither seated nor refused"),
            }
        };
        let robot = || {
            registry
                .table()
                .states
                .iter()
                .find(|(seat, _)| seat.user_id == user(9))
                .map(|(_, state)| state.encrypted)
        };
        assert_eq!(enter(9, true, false, false), Ok(false));
        assert_eq!(enter(1, false, false, true), Err(Bar::CannotEncrypt));
        assert_eq!(robot(), Some(false));
        assert_eq!(enter(1, false, true, true), Ok(true));
        assert_eq!(robot(), Some(true));
        assert_eq!(enter(2, false, true, false), Ok(true));
        registry.leave_all(user(1));
        registry.leave_all(user(2));
        assert_eq!(enter(2, false, false, false), Ok(false));
        assert_eq!(robot(), Some(false));
        assert_eq!(enter(1, false, true, true), Ok(false));
    }

    #[derive(Default)]
    struct Choices(VoiceRegistry);

    impl Choices {
        fn claimed(&self, id: u64, returning: bool) -> (ClaimId, u64) {
            let ask = || {
                self.0
                    .claim(user(id), room(LOBBY), false, Some(COMPUTER), None, true)
            };
            let claim = if returning {
                RETURNING.sync_scope((), ask)
            } else {
                ask()
            };
            (claim, self.0.begin_claim(claim).expect("a claim"))
        }

        fn seated(&self, (claim, began): (ClaimId, u64), read: bool) -> bool {
            let rights = SeatRights {
                encrypted: read,
                ..SeatRights::default()
            };
            match self.0.settle(claim, began, &rights, VoiceMode::Sfu) {
                Settled::Seated(joined) => {
                    assert_eq!(self.state(LOBBY), Some(joined.encrypted));
                    joined.encrypted
                }
                _ => panic!("not seated"),
            }
        }

        fn moved(&self, id: u64, target: ChannelId, read: bool) -> bool {
            let seat = self.0.get(user(id)).expect("a seat");
            let claim = self.0.claim(
                user(id),
                room(target),
                false,
                seat.session,
                Some(seat.occupation),
                seat.encrypts,
            );
            let began = self.0.begin_claim(claim).expect("a claim");
            let rights = SeatRights {
                encrypted: read,
                ..SeatRights::default()
            };
            match self.0.settle_move(claim, began, &rights) {
                Relocated::Moved(moved) => {
                    assert_eq!(self.state(target), Some(moved.1.encrypted));
                    moved.1.encrypted
                }
                _ => panic!("not moved"),
            }
        }

        fn state(&self, channel_id: ChannelId) -> Option<bool> {
            let table = self.0.table();
            let held = table.states.held().values().map(|held| &held.state);
            let mut found = table
                .states
                .values()
                .chain(held)
                .filter(|state| state.channel_id == channel_id)
                .map(|state| state.encrypted);
            let first = found.next()?;
            assert!(found.all(|other| other == first), "one call, two states");
            Some(first)
        }
    }

    #[test]
    fn whoever_enters_takes_the_state_of_the_call_and_not_the_choice_read_on_the_way() {
        for read in [true, false] {
            let entries = Choices::default();
            let (early, late) = (entries.claimed(1, false), entries.claimed(2, false));
            assert_eq!(entries.seated(late, !read), !read);
            assert_eq!(entries.seated(early, read), !read);

            let relieved = Choices::default();
            relieved.seated(relieved.claimed(1, false), read);
            let entering = relieved.claimed(2, false);
            assert_eq!(relieved.seated(entering, !read), read);
            relieved.0.leave_all(user(1));
            assert_eq!(relieved.seated(relieved.claimed(3, false), !read), read);

            let emptied = Choices::default();
            emptied.seated(emptied.claimed(1, false), read);
            let entering = emptied.claimed(2, false);
            emptied.0.leave_all(user(1));
            let back = emptied.claimed(1, false);
            assert_eq!(emptied.seated(entering, !read), !read);
            assert_eq!(emptied.seated(back, read), !read);

            let kept = Choices::default();
            kept.seated(kept.claimed(1, false), read);
            assert_eq!(kept.0.suspend_person(user(1)).len(), 1);
            let back = kept.claimed(1, true);
            assert_eq!(kept.seated(kept.claimed(2, false), !read), read);
            assert_eq!(kept.seated(back, !read), read);

            let given_up = Choices::default();
            given_up.seated(given_up.claimed(1, false), read);
            given_up.0.suspend_person(user(1));
            let entering = given_up.claimed(2, false);
            given_up.0.leave_all(user(1));
            assert_eq!(given_up.seated(entering, !read), !read);

            let before = Choices::default();
            for id in [1, 2] {
                before.seated(before.claimed(id, false), !read);
            }
            let restarted = Choices(restarted(&before.0));
            let (first, second) = (restarted.claimed(1, true), restarted.claimed(2, true));
            assert_eq!(restarted.seated(second, read), read);
            assert_eq!(restarted.seated(first, !read), read);
        }
    }

    #[test]
    fn whoever_is_moved_takes_the_state_of_the_call_reached_and_leaves_the_other_untouched() {
        for read in [true, false] {
            let calls = Choices::default();
            calls.seated(calls.claimed(1, false), read);
            calls.seated(calls.claimed(2, false), read);
            assert_eq!(calls.moved(1, STAGE, !read), !read);
            assert_eq!(calls.state(LOBBY), Some(read));
            assert_eq!(calls.moved(2, STAGE, read), !read);
            assert_eq!(calls.state(LOBBY), None);
            assert_eq!(calls.seated(calls.claimed(3, false), read), read);
            assert_eq!(calls.moved(1, LOBBY, !read), read);
            calls.0.suspend_person(user(2));
            assert_eq!(calls.moved(1, STAGE, read), !read);
            calls.0.leave_all(user(2));
            assert_eq!(calls.moved(3, STAGE, read), !read);
        }
        let incapable = Choices::default();
        incapable.seated(incapable.claimed(1, false), true);
        let plain = incapable
            .0
            .claim(user(2), room(STAGE), false, Some(PHONE), None, false);
        let began = incapable.0.begin_claim(plain).expect("a claim");
        let clear = SeatRights::default();
        assert!(matches!(
            incapable.0.settle(plain, began, &clear, VoiceMode::Sfu),
            Settled::Seated(_)
        ));
        let seat = incapable.0.get(user(2)).expect("a seat");
        let leaving = Some(seat.occupation);
        let claim = incapable
            .0
            .claim(user(2), room(LOBBY), false, seat.session, leaving, true);
        let began = incapable.0.begin_claim(claim).expect("a claim");
        assert!(matches!(
            incapable.0.settle_move(claim, began, &clear),
            Relocated::Barred(Bar::CannotEncrypt)
        ));
        assert_eq!(incapable.state(LOBBY), Some(true));
        assert_eq!(incapable.state(STAGE), Some(false));
    }

    #[test]
    fn a_last_reading_older_than_a_doubt_takes_away_gives_nothing_and_stays_to_be_made_again() {
        let registry = VoiceRegistry::default();
        let everything = SeatRights {
            stream: true,
            priority: true,
            ..SeatRights::default()
        };
        join(&registry, 1, LOBBY);
        let seat = registry.get(user(1)).expect("a seat").occupation;
        let doubted = |rights: &SeatRights| {
            let began = registry.begin_review(user(1), seat).expect("a seat");
            registry.doubt_person(user(1));
            registry.renew(user(1), seat, began, rights, true)
        };
        let began = registry.begin_review(user(1), seat).expect("a seat");
        registry.renew(user(1), seat, began, &SeatRights::default(), false);
        doubted(&everything);
        let kept = registry.get(user(1)).expect("a seat");
        assert!(!kept.may_stream && !kept.may_prioritize, "given too early");
        let began = registry.begin_review(user(1), seat).expect("a seat");
        registry.renew(user(1), seat, began, &everything, false);
        assert!(!registry.awaits_a_reading(seat));
        doubted(&SeatRights {
            speak_denied: true,
            stream: false,
            ..everything
        });
        let reduced = registry.get(user(1)).expect("a seat");
        assert!(reduced.speak_denied && !reduced.may_stream && reduced.may_prioritize);
        assert!(registry.awaits_a_reading(seat));
        let began = registry.begin_review(user(1), seat).expect("a seat");
        registry.doubt_person(user(1));
        assert!(matches!(
            registry.expel(user(1), seat, began, true),
            Expulsion::Left
        ));
    }

    #[test]
    fn a_reading_overtaken_by_a_doubt_or_a_later_reading_neither_gives_nor_ends_a_seat() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        join(&registry, 2, LOBBY);
        let seat = |id| registry.get(user(id)).expect("a seat").occupation;
        let (first, second) = (seat(1), seat(2));
        let refused = SeatRights {
            speak_denied: true,
            ..SeatRights::default()
        };
        let early = registry.begin_review(user(1), first).expect("a seat");
        registry.doubt_guild(GUILD);
        assert_eq!(
            registry.renew(user(1), first, early, &refused, false),
            Renewal::Stale
        );
        assert_eq!(
            registry.expel(user(2), second, early, false),
            Expulsion::Stale
        );
        let slow = registry.begin_review(user(1), first).expect("a seat");
        let fresh = registry.begin_review(user(1), first).expect("a seat");
        assert_eq!(
            registry.renew(user(1), first, fresh, &SeatRights::default(), false),
            Renewal::Kept
        );
        assert_eq!(
            registry.renew(user(1), first, slow, &refused, false),
            Renewal::Stale
        );
        assert_eq!(
            registry.expel(user(1), first, slow, false),
            Expulsion::Stale
        );
        assert!(!registry.get(user(1)).expect("a seat").speak_denied);
        let last = registry.begin_review(user(1), first).expect("a seat");
        assert_eq!(registry.expel(user(1), first, last, false), Expulsion::Left);
    }

    #[test]
    fn a_round_reads_only_what_was_marked_since_it_was_last_read() {
        let registry = VoiceRegistry::default();
        for id in 1..=3 {
            join(&registry, id, LOBBY);
        }
        let begins = || registry.begin_round(Instant::now(), &[]);
        let who = |round: &Round| {
            let mut who: Vec<UserId> = round
                .subjects
                .iter()
                .map(|(_, want)| want.user_id())
                .collect();
            who.sort_unstable();
            who
        };
        let concludes = |round: Round| {
            let verdicts = round.subjects.iter();
            let verdicts = verdicts.map(|_| Verdict::Granted(Box::default())).collect();
            registry.conclude_round(round, verdicts, Instant::now(), PATIENT);
        };
        assert!(who(&begins()).is_empty());
        registry.doubt_guild(GUILD);
        let round = begins();
        assert_eq!(who(&round), [user(1), user(2), user(3)]);
        assert_eq!(who(&begins()).len(), 3, "a reading under way is no answer");
        concludes(round);
        assert!(who(&begins()).is_empty());
        registry.doubt_person(user(2));
        let round = begins();
        assert_eq!(who(&round), [user(2)]);
        registry.doubt_guild(GUILD);
        concludes(round);
        assert_eq!(who(&begins()).len(), 3, "marked during the reading");
        concludes(begins());
        registry.doubt_guild(GuildId::from_u64(77));
        assert!(who(&begins()).is_empty());
        registry.mark_everything();
        assert_eq!(who(&begins()).len(), 3);
    }

    #[test]
    fn a_sanction_decided_during_a_reading_outlives_that_reading() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let seat = registry.get(user(1)).expect("a seat").occupation;
        let began = registry.begin_review(user(1), seat).expect("a seat");
        let sanction = Moderation {
            server_mute: true,
            server_deaf: true,
        };
        registry
            .moderate(user(1), GUILD, sanction)
            .expect("a sanctioned seat");
        registry.renew(user(1), seat, began, &SeatRights::default(), true);
        let kept = registry.get(user(1)).expect("a seat");
        assert!(kept.server_mute && kept.server_deaf);
        assert!(registry.awaits_a_reading(seat));
    }

    #[test]
    fn an_overtaken_reading_puts_a_suspension_off_once_and_no_longer() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let seat = registry.get(user(1)).expect("a seat").occupation;
        let patience = Patience {
            limit: Duration::from_secs(90),
            spacing: Duration::from_secs(10),
            failures: 3,
        };
        let began = registry.begin_review(user(1), seat).expect("a seat");
        registry.doubt_guild(GUILD);
        registry.renew(user(1), seat, began, &SeatRights::default(), true);
        assert!(registry.awaits_a_reading(seat));
        let read = Instant::now();
        for failure in 1..=3 {
            let now = read + patience.spacing * failure;
            registry.miss(user(1), seat, now);
        }
        let early = read + patience.limit - patience.spacing;
        assert!(registry.suspend_overdue(early, patience, false).is_empty());
        let late = read + patience.limit;
        assert_eq!(registry.suspend_overdue(late, patience, false).len(), 1);
    }

    #[test]
    fn an_overtaken_reading_that_sees_a_loss_does_not_put_the_suspension_off() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let seat = registry.get(user(1)).expect("a seat").occupation;
        let patience = Patience {
            limit: Duration::from_secs(90),
            spacing: Duration::from_secs(10),
            failures: 3,
        };
        let read = Instant::now();
        let mute = SeatRights {
            speak_denied: true,
            ..SeatRights::default()
        };
        let began = registry.begin_review(user(1), seat).expect("a seat");
        registry.doubt_guild(GUILD);
        assert_eq!(
            registry.renew(user(1), seat, began, &mute, false),
            Renewal::Stale
        );
        for failure in 1..=3 {
            let now = read + patience.spacing * failure;
            registry.miss(user(1), seat, now);
        }
        let bound = read + patience.limit;
        assert_eq!(registry.suspend_overdue(bound, patience, false).len(), 1);
    }

    #[test]
    fn a_loss_seen_by_only_one_of_two_overtaken_readings_is_not_applied() {
        let all = SeatRights {
            stream: true,
            priority: true,
            stage: Some(StageRole::Speaker),
            ..SeatRights::default()
        };
        let nothing = SeatRights {
            speak_denied: true,
            stage: Some(StageRole::Listener),
            ..SeatRights::default()
        };
        for seen in [all.or(&nothing), nothing.or(&all)] {
            assert!(!seen.speak_denied && seen.stream && seen.priority);
            assert_eq!(seen.stage, Some(StageRole::Speaker));
        }
        let lost = nothing.or(&nothing);
        assert!(lost.speak_denied && !lost.stream && !lost.priority);
        assert_eq!(lost.stage, Some(StageRole::Listener));
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let seat = registry.get(user(1)).expect("a seat");
        assert!(nothing.takes_from(&seat));
        assert!(!all.takes_from(&seat));
    }

    #[test]
    fn the_seats_read_the_longest_ago_come_first_and_a_failed_reading_stays_due() {
        let registry = VoiceRegistry::default();
        for id in 1..=3 {
            join(&registry, id, LOBBY);
        }
        let order = |seats: Vec<(UserId, VoiceState)>| {
            seats.into_iter().map(|(id, _)| id).collect::<Vec<_>>()
        };
        let first = registry.get(user(1)).expect("a seat").occupation;
        let began = registry.begin_review(user(1), first).expect("a seat");
        assert_eq!(order(registry.seats()), [user(2), user(3), user(1)]);
        assert!(registry.due().is_empty());
        registry.table().defer(first);
        assert_eq!(order(registry.due()), [user(1)]);
        let rights = SeatRights::default();
        assert_eq!(
            registry.renew(user(1), first, began, &rights, false),
            Renewal::Kept
        );
        assert_eq!(order(registry.due()), [user(1)], "asked during the reading");
        registry.confirmed(user(1), &rights);
        assert!(registry.due().is_empty());
        registry.doubt_guild(GUILD);
        assert_eq!(registry.due().len(), 3);
    }

    const PATIENT: Patience = Patience {
        limit: Duration::from_secs(90),
        spacing: Duration::from_secs(10),
        failures: 3,
    };

    impl VoiceRegistry {
        fn fails(&self, id: u64, now: Instant) {
            let occupation = self.get(user(id)).expect("a seat").occupation;
            self.miss(user(id), occupation, now);
        }

        fn held_back(&self, now: Instant) -> Vec<UserId> {
            ids(&self.suspend_overdue(now, PATIENT, false))
        }
    }

    #[test]
    fn a_seat_is_suspended_only_after_the_delay_and_three_failures_apart() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        join(&registry, 2, LOBBY);
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        registry.fails(1, after(1));
        assert!(registry.held_back(after(3_600)).is_empty(), "one failure");
        for _ in 0..50 {
            registry.fails(1, after(5));
        }
        assert!(registry.held_back(after(3_600)).is_empty(), "one burst");
        registry.fails(1, after(12));
        registry.fails(1, after(23));
        assert!(registry.held_back(after(80)).is_empty(), "too soon");
        assert!(registry
            .suspend_overdue(after(80), PATIENT, true)
            .is_empty());
        assert_eq!(registry.held_back(after(92)), [user(1)]);
        assert!(registry.get(user(1)).is_none());
        assert_eq!(ids(&registry.held()), [user(1)]);
        assert!(registry.get(user(2)).is_some());
        assert_eq!(registry.count_untold(), 1);
        assert_eq!(registry.count_untold(), 0);
    }

    #[test]
    fn a_successful_reading_starts_the_delay_again() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        for seconds in [1, 12, 23] {
            registry.fails(1, after(seconds));
        }
        assert!(matches!(
            registry.confirmed(user(1), &SeatRights::default()),
            Renewal::Kept | Renewal::Changed
        ));
        assert!(registry.held_back(after(3_600)).is_empty());
        registry.fails(1, after(24));
        assert!(registry.held_back(after(3_600)).is_empty());
    }

    #[test]
    fn a_kept_place_counts_in_the_room_and_goes_with_its_person() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        assert_eq!(ids(&registry.suspend_person(user(1))), [user(1)]);
        assert!(registry.kept(LOBBY));
        assert!(registry.get(user(1)).is_none());
        assert!(registry.take_vacated().is_empty());
        let limited = |id| {
            registry.join(
                user(id),
                room(LOBBY),
                FREE.into(),
                VoiceMode::P2p,
                None,
                Some(1),
            )
        };
        assert!(limited(2).is_none());
        let back = limited(1).expect("the kept place");
        assert_eq!(back.mode, VoiceMode::Sfu);
        assert!(!registry.holds_any());
        assert!(registry.take_released().is_empty());
        registry.suspend_person(user(1));
        assert!(registry.leave(user(1)).is_none());
        assert!(!registry.holds_any());
        assert_eq!(registry.take_released().len(), 1);
        assert_eq!(registry.take_vacated(), [(LOBBY, GUILD)]);
    }

    #[test]
    fn a_return_reads_the_seat_again_when_it_settles() {
        let late = |meanwhile: &dyn Fn(&VoiceRegistry)| {
            let registry = VoiceRegistry::default();
            seated_by(&registry, 1, COMPUTER, room(LOBBY));
            registry.cut_off(user(1));
            assert!(registry.ask_back(user(1), PHONE).is_none());
            let target = registry
                .ask_back(user(1), COMPUTER)
                .expect("the device cut off");
            assert_eq!(target, room(LOBBY));
            let claim = return_claimed(&registry, 1, COMPUTER, target);
            meanwhile(&registry);
            let seated = is_seated(&registry, claim);
            let way_back = registry.ask_back(user(1), COMPUTER);
            let holder = registry.get(user(1)).and_then(|seat| seat.session);
            (seated, way_back, holder)
        };
        assert_eq!(late(&|_| {}), (true, Some(room(LOBBY)), Some(COMPUTER)));
        assert_eq!(
            late(&|registry| seated_by(registry, 1, PHONE, room(LOBBY))),
            (false, None, Some(PHONE))
        );
        assert_eq!(
            late(&|registry| {
                seated_by(registry, 1, PHONE, room(LOBBY));
                registry.leave(user(1));
            }),
            (false, None, None)
        );
        assert_eq!(
            late(&|registry| {
                seated_by(registry, 1, COMPUTER, room(LOBBY));
                registry.move_to(user(1), STAGE).expect("a move");
            }),
            (false, Some(room(STAGE)), Some(COMPUTER))
        );
        assert_eq!(
            late(&|registry| registry.ask_in(user(1), room(LOBBY))),
            (false, None, None)
        );
    }

    #[test]
    fn a_kept_place_is_given_back_only_to_the_device_that_held_it() {
        let suspended = || {
            let registry = VoiceRegistry::default();
            seated_by(&registry, 1, COMPUTER, room(LOBBY));
            registry.suspend_person(user(1));
            registry
        };
        let registry = suspended();
        assert_eq!(way_back(&registry, COMPUTER), Some(room(LOBBY)));
        assert_eq!(way_back(&registry, PHONE), None);
        registry.cut_off(user(1));
        assert_eq!(way_back(&registry, COMPUTER), Some(room(LOBBY)));
        assert_eq!(way_back(&registry, PHONE), None);
        type Ending = fn(&VoiceRegistry);
        let endings: [Ending; 5] = [
            |registry| {
                let (_, kept) = registry.held()[0];
                assert!(registry.give_up(user(1), kept.occupation));
            },
            |registry| assert!(registry.leave(user(1)).is_none()),
            |registry| assert!(registry.leave_seat(user(1), GUILD).is_none()),
            |registry| assert!(registry.leave_channel(LOBBY).is_empty()),
            |registry| assert!(registry.leave_guild(GUILD).is_empty()),
        ];
        for end in endings {
            let registry = suspended();
            end(&registry);
            assert_eq!(way_back(&registry, COMPUTER), None);
        }
    }

    #[test]
    fn declining_a_call_closes_the_way_back_to_that_call_and_takes_no_place_away() {
        let cut_from = |target| {
            let registry = VoiceRegistry::default();
            seated_by(&registry, 1, COMPUTER, target);
            assert_eq!(registry.cut_off(user(1)).len(), 1);
            registry
        };
        let direct = VoiceTarget::Dm(DIRECT);
        let from_the_call = cut_from(direct);
        assert_eq!(way_back(&from_the_call, COMPUTER), Some(direct));
        from_the_call.decline(DIRECT, user(1));
        assert_eq!(way_back(&from_the_call, COMPUTER), None);
        let from_elsewhere = cut_from(room(LOBBY));
        from_elsewhere.decline(DIRECT, user(1));
        assert_eq!(way_back(&from_elsewhere, COMPUTER), Some(room(LOBBY)));
        for (target, declined) in [(direct, None), (room(LOBBY), Some(room(LOBBY)))] {
            let after_a_restart = restarted(&cut_from(target));
            assert_eq!(way_back(&after_a_restart, COMPUTER), Some(target));
            after_a_restart.decline(DIRECT, user(1));
            assert_eq!(way_back(&after_a_restart, COMPUTER), declined);
        }
        for present in [direct, room(LOBBY)] {
            let registry = VoiceRegistry::default();
            seated_by(&registry, 1, COMPUTER, present);
            seated_by(&registry, 2, PHONE, direct);
            registry.decline(DIRECT, user(1));
            assert_eq!(way_back(&registry, COMPUTER), Some(present));
            assert!(registry.get(user(1)).is_some());
        }
    }

    #[test]
    fn an_absent_member_is_expected_in_one_server_until_an_end_is_decided_there() {
        type Absence = fn(&VoiceRegistry);
        let absences: [Absence; 2] = [
            |registry| assert_eq!(ids(&registry.suspend_person(user(1))), [user(1)]),
            |registry| assert_eq!(registry.cut_off(user(1)).len(), 1),
        ];
        for goes in absences {
            let registry = VoiceRegistry::default();
            let expected = |guild_id| {
                let place = registry.expected_in(user(1), guild_id);
                place.map(|place| place.target())
            };
            seated_by(&registry, 1, COMPUTER, room(LOBBY));
            assert_eq!(expected(GUILD), None);
            goes(&registry);
            let elsewhere = GuildId::from_u64(GUILD.as_u64() + 1);
            assert_eq!(expected(elsewhere), None);
            registry.leave_seat(user(1), elsewhere);
            assert_eq!(expected(GUILD), Some(room(LOBBY)));
            registry.leave_seat(user(1), GUILD);
            assert_eq!(expected(GUILD), None);
            assert_eq!(way_back(&registry, COMPUTER), None);
        }
    }

    const COMPUTER: SessionId = SessionId::from_u64(71);
    const PHONE: SessionId = SessionId::from_u64(72);

    fn seated_by(registry: &VoiceRegistry, id: u64, device: SessionId, target: VoiceTarget) {
        let admission = Admission {
            session: Some(device),
            ..Admission::default()
        };
        let call = target.guild_id().is_none().then(|| seat(&[1, 2], id));
        registry
            .join(user(id), target, admission, VoiceMode::P2p, call, None)
            .expect("an entry asked by the person");
    }

    fn way_back(registry: &VoiceRegistry, device: SessionId) -> Option<VoiceTarget> {
        registry.ask_back(user(1), device)
    }

    fn written(registry: &VoiceRegistry, disk: &mut BTreeMap<UserId, KeptPlace>) {
        for (user_id, kept) in registry.take_place_changes() {
            match kept {
                Some(kept) => disk.insert(user_id, kept),
                None => disk.remove(&user_id),
            };
        }
        assert!(registry.take_place_changes().is_empty());
    }

    fn started_on(disk: &BTreeMap<UserId, KeptPlace>) -> VoiceRegistry {
        let registry = VoiceRegistry::default();
        let stored: Vec<(UserId, KeptPlace)> = disk
            .iter()
            .map(|(user_id, kept)| (*user_id, *kept))
            .collect();
        registry.recall_places(&stored);
        registry
    }

    fn restarted(before: &VoiceRegistry) -> VoiceRegistry {
        let mut disk = BTreeMap::new();
        written(before, &mut disk);
        started_on(&disk)
    }

    fn return_claimed(
        registry: &VoiceRegistry,
        id: u64,
        device: SessionId,
        target: VoiceTarget,
    ) -> ClaimId {
        RETURNING.sync_scope((), || {
            registry.claim(user(id), target, false, Some(device), None, false)
        })
    }

    fn is_seated(registry: &VoiceRegistry, claim: ClaimId) -> bool {
        let settled = registry
            .begin_claim(claim)
            .map(|began| registry.settle(claim, began, &SeatRights::default(), VoiceMode::P2p));
        registry.withdraw(claim);
        matches!(settled, Some(Settled::Seated(_)))
    }

    #[test]
    fn only_the_oldest_ways_back_are_forgotten_and_one_account_never_takes_two_of_them() {
        let registry = VoiceRegistry::default();
        let device = |id: u64| SessionId::from_u64(10_000 + id);
        let cut = |id: u64| {
            seated_by(&registry, id, device(id), room(LOBBY));
            assert_eq!(registry.cut_off(user(id)).len(), 1);
        };
        let back = |id: u64| registry.ask_back(user(id), device(id));
        let last = u64::try_from(TICKETS_KEPT).expect("a small number");
        (1..=last).for_each(cut);
        assert!((1..=last).all(|id| back(id) == Some(room(LOBBY))));
        let greedy = last + 1;
        for _ in 0..50 {
            cut(greedy);
        }
        assert_eq!(back(1), None);
        assert!((2..=greedy).all(|id| back(id) == Some(room(LOBBY))));
        let again = restarted(&registry);
        let back = |id: u64| again.ask_back(user(id), device(id));
        assert_eq!(back(1), None, "forgotten, and not by the restart");
        assert!((2..=greedy).all(|id| back(id) == Some(room(LOBBY))));
    }

    #[test]
    fn a_crowd_larger_than_the_places_kept_loses_the_extra_ones_and_nobody_is_let_in_instead() {
        let registry = VoiceRegistry::default();
        let device = |id: u64| SessionId::from_u64(10_000 + id);
        let last = u64::try_from(TICKETS_KEPT).expect("a small number") + 40;
        for id in 1..=last {
            seated_by(&registry, id, device(id), room(LOBBY));
        }
        let mut disk = BTreeMap::new();
        written(&registry, &mut disk);
        assert_eq!(disk.len(), TICKETS_KEPT + 40);
        let again = started_on(&disk);
        let back = (1..=last).filter(|id| again.ask_back(user(*id), device(*id)).is_some());
        assert_eq!(back.count(), TICKETS_KEPT);
        written(&again, &mut disk);
        assert_eq!(disk.len(), TICKETS_KEPT);
    }

    #[test]
    fn a_kept_place_that_ends_never_brings_back_the_device_it_was_taken_from() {
        let taken = || {
            let registry = VoiceRegistry::default();
            seated_by(&registry, 1, PHONE, room(LOBBY));
            seated_by(&registry, 1, COMPUTER, room(LOBBY));
            registry.suspend_person(user(1));
            registry
        };
        let revoked = taken();
        revoked.give_up_revoked(user(1), |device| device == COMPUTER);
        assert!(!revoked.holds_any());
        assert_eq!(way_back(&revoked, PHONE), None);
        assert_eq!(way_back(&revoked, COMPUTER), None);
        let unanswered = taken();
        let (_, kept) = unanswered.held()[0];
        for _ in 0..INVITATIONS {
            unanswered.wait_again(user(1), kept.occupation, true);
        }
        assert!(!unanswered.holds_any());
        assert_eq!(way_back(&unanswered, PHONE), None);
        assert_eq!(way_back(&unanswered, COMPUTER), Some(room(LOBBY)));
    }

    #[test]
    fn an_end_decided_while_the_person_is_out_of_reach_closes_the_way_back() {
        type Ending = fn(&VoiceRegistry);
        let endings: [(Ending, bool); 4] = [
            (|registry| assert!(registry.leave(user(1)).is_none()), false),
            (
                |registry| assert!(registry.leave_seat(user(1), GUILD).is_none()),
                false,
            ),
            (
                |registry| {
                    let elsewhere = GuildId::from_u64(2);
                    assert!(registry.leave_seat(user(1), elsewhere).is_none());
                },
                true,
            ),
            (
                |registry| assert!(registry.cut_off(user(1)).is_empty()),
                true,
            ),
        ];
        for (index, (end, kept)) in endings.into_iter().enumerate() {
            let registry = VoiceRegistry::default();
            seated_by(&registry, 1, COMPUTER, room(LOBBY));
            registry.cut_off(user(1));
            end(&registry);
            let expected = kept.then_some(room(LOBBY));
            assert_eq!(way_back(&registry, COMPUTER), expected, "ending {index}");
        }
    }

    #[test]
    fn a_call_left_from_a_kept_place_is_over_for_the_one_who_was_cut_off() {
        for cut_first in [true, false] {
            let registry = VoiceRegistry::default();
            for id in [1, 2] {
                seated_by(&registry, id, COMPUTER, VoiceTarget::Dm(DIRECT));
            }
            registry.suspend_person(user(2));
            if cut_first {
                registry.cut_off(user(1));
            }
            registry.leave(user(2));
            if !cut_first {
                registry.cut_off(user(1));
            }
            let still_open = (!cut_first).then_some(VoiceTarget::Dm(DIRECT));
            assert_eq!(way_back(&registry, COMPUTER), still_open);
        }
    }

    #[test]
    fn an_entry_asked_by_the_person_overtakes_a_return_of_the_same_device() {
        for anew in [false, true] {
            let late = |wanted: ChannelId, meanwhile: &dyn Fn(&VoiceRegistry)| {
                let mut registry = VoiceRegistry::default();
                seated_by(&registry, 1, COMPUTER, room(LOBBY));
                registry.cut_off(user(1));
                if anew {
                    registry = restarted(&registry);
                }
                let target = registry
                    .ask_back(user(1), COMPUTER)
                    .expect("the device cut off");
                let coming_back = return_claimed(&registry, 1, COMPUTER, target);
                registry.ask_in(user(1), room(wanted));
                let entry =
                    registry.claim(user(1), room(wanted), false, Some(COMPUTER), None, false);
                meanwhile(&registry);
                let place = || {
                    registry
                        .get(user(1))
                        .map(|seat| (seat.channel_id, seat.session))
                };
                is_seated(&registry, coming_back);
                let overtaken = place();
                assert!(is_seated(&registry, entry));
                assert_eq!(place(), Some((wanted, Some(COMPUTER))));
                overtaken
            };
            assert_eq!(late(STAGE, &|_| {}), None);
            assert_eq!(late(LOBBY, &|_| {}), None);
            let seated = late(STAGE, &|registry| {
                seated_by(registry, 1, COMPUTER, room(STAGE));
            });
            assert_eq!(seated, Some((STAGE, Some(COMPUTER))));
            let taken = late(LOBBY, &|registry| {
                seated_by(registry, 1, PHONE, room(LOBBY));
            });
            assert_eq!(taken, Some((LOBBY, Some(PHONE))));
        }
    }

    #[test]
    fn a_place_is_written_until_it_ends_and_five_minutes_after_a_cut() {
        type Ending = fn(&VoiceRegistry);
        let endings: [Ending; 6] = [
            |registry| assert!(registry.leave(user(1)).is_none()),
            |registry| assert!(registry.leave_seat(user(1), GUILD).is_none()),
            |registry| assert!(registry.leave_channel(LOBBY).is_empty()),
            |registry| assert!(registry.leave_guild(GUILD).is_empty()),
            |registry| registry.turn_away(user(1)),
            |registry| registry.ask_in(user(1), room(STAGE)),
        ];
        let lobby = KeptPlace {
            session_id: COMPUTER,
            target: room(LOBBY),
            answered: false,
        };
        for ending in endings {
            let registry = started_on(&BTreeMap::new());
            assert_eq!(registry.places_wait(), None);
            seated_by(&registry, 1, COMPUTER, room(LOBBY));
            assert_eq!(
                registry.places_wait(),
                Some(false),
                "an entry waits for nothing"
            );
            assert_eq!(registry.take_place_changes(), [(user(1), Some(lobby))]);
            registry.cut_off(user(1));
            assert_eq!(registry.places_wait(), None, "a cut changes nothing");
            ending(&registry);
            assert_eq!(
                registry.places_wait(),
                Some(true),
                "an end is written first"
            );
            assert_eq!(registry.take_place_changes(), [(user(1), None)]);
            seated_by(&registry, 1, COMPUTER, room(LOBBY));
            assert!(registry.leave(user(1)).is_some());
            assert_eq!(
                registry.take_place_changes(),
                [],
                "never written, never erased"
            );
            seated_by(&registry, 1, COMPUTER, room(LOBBY));
            assert_eq!(registry.take_place_changes(), [(user(1), Some(lobby))]);
            seated_by(&registry, 1, PHONE, room(LOBBY));
            assert_eq!(registry.places_wait(), Some(true), "another device took it");
            let phone = KeptPlace {
                session_id: PHONE,
                ..lobby
            };
            assert_eq!(registry.take_place_changes(), [(user(1), Some(phone))]);
            registry.cut_off(user(1));
            let table = registry.table();
            let soon = Instant::now() + RESTART_GRACE - Duration::from_secs(5);
            assert_eq!(table.place_changes(soon), []);
            let late = Instant::now() + RESTART_GRACE;
            assert_eq!(table.place_changes(late), [(user(1), None)]);
        }
        let registry = started_on(&BTreeMap::new());
        seated_by(&registry, 1, COMPUTER, room(LOBBY));
        let missed = registry.take_place_changes();
        registry.places_missed(&missed);
        assert_eq!(registry.take_place_changes(), []);
        registry.retry_places();
        assert_eq!(registry.take_place_changes(), missed);
    }

    #[test]
    fn places_read_late_give_nothing_back_to_whoever_has_acted_since() {
        let registry = VoiceRegistry::default();
        let direct = VoiceTarget::Dm(DIRECT);
        let kept = |target| KeptPlace {
            session_id: COMPUTER,
            target,
            answered: true,
        };
        let back = |id: u64| registry.ask_back(user(id), COMPUTER);
        assert_eq!(back(1), None, "nothing is read yet");
        seated_by(&registry, 3, COMPUTER, room(STAGE));
        assert!(registry.leave(user(4)).is_none());
        assert_eq!(registry.places_wait(), Some(true));
        let mut before = registry.take_place_changes();
        before.sort_unstable_by_key(|(user_id, _)| *user_id);
        let stage = KeptPlace {
            answered: false,
            ..kept(room(STAGE))
        };
        assert_eq!(before, [(user(3), Some(stage)), (user(4), None)]);
        registry.recall_places(&[
            (user(1), kept(room(LOBBY))),
            (user(2), kept(direct)),
            (user(3), stage),
            (user(4), kept(direct)),
        ]);
        assert_eq!(back(1), Some(room(LOBBY)));
        assert_eq!(back(2), None, "the call was left by the last one who acted");
        assert_eq!(back(3), Some(room(STAGE)));
        assert_eq!(back(4), None);
        let mut erased = registry.take_place_changes();
        erased.sort_unstable_by_key(|(user_id, _)| *user_id);
        assert_eq!(erased, [(user(2), None), (user(4), None)]);
    }

    #[test]
    fn after_a_restart_only_the_places_written_down_are_given_back_and_not_for_long() {
        let registry = started_on(&BTreeMap::new());
        assert_eq!(way_back(&registry, COMPUTER), None);
        let claim = return_claimed(&registry, 1, COMPUTER, room(STAGE));
        assert!(!is_seated(&registry, claim));
        let seated = VoiceRegistry::default();
        seated_by(&seated, 1, COMPUTER, room(STAGE));
        let mut disk = BTreeMap::new();
        written(&seated, &mut disk);
        let registry = started_on(&disk);
        assert_eq!(way_back(&registry, PHONE), None);
        assert_eq!(way_back(&registry, COMPUTER), Some(room(STAGE)));
        let claim = return_claimed(&registry, 1, COMPUTER, room(STAGE));
        assert!(is_seated(&registry, claim));
        type Ending = fn(&VoiceRegistry);
        let endings: [(Ending, bool); 5] = [
            (|registry| assert!(registry.leave(user(1)).is_none()), true),
            (
                |registry| {
                    seated_by(registry, 1, COMPUTER, room(LOBBY));
                    assert!(registry.leave(user(1)).is_some());
                },
                true,
            ),
            (
                |registry| assert!(registry.leave_seat(user(1), GUILD).is_none()),
                true,
            ),
            (
                |registry| assert!(registry.leave_channel(STAGE).is_empty()),
                true,
            ),
            (
                |registry| assert!(registry.leave_channel(LOBBY).is_empty()),
                false,
            ),
        ];
        for (index, (end, closes)) in endings.into_iter().enumerate() {
            let registry = started_on(&disk);
            let claim = return_claimed(&registry, 1, COMPUTER, room(STAGE));
            end(&registry);
            let expected = (!closes).then_some(room(STAGE));
            assert_eq!(way_back(&registry, COMPUTER), expected, "ending {index}");
            assert_eq!(is_seated(&registry, claim), !closes, "ending {index}");
        }
        let registry = started_on(&disk);
        assert!(registry.cut_off(user(1)).is_empty());
        assert_eq!(way_back(&registry, COMPUTER), Some(room(STAGE)));
        let late = VoiceRegistry::default();
        late.table().states.returns_until = Some(Instant::now());
        let stored: Vec<(UserId, KeptPlace)> = disk.clone().into_iter().collect();
        late.recall_places(&stored);
        assert_eq!(way_back(&late, COMPUTER), None, "five minutes are over");
        written(&late, &mut disk);
        assert!(disk.is_empty());
    }

    #[test]
    fn a_call_nobody_is_back_in_yet_is_over_for_everybody_once_someone_leaves_it() {
        let direct = VoiceTarget::Dm(DIRECT);
        type Ending = fn(&VoiceRegistry);
        let endings: [(Ending, Option<VoiceTarget>); 6] = [
            (|registry| assert!(registry.leave(user(2)).is_none()), None),
            (
                |registry| assert!(registry.leave_call(user(2), DIRECT).is_none()),
                None,
            ),
            (
                |registry| assert!(matches!(registry.decline(DIRECT, user(2)), Declined::Idle)),
                None,
            ),
            (|registry| registry.ask_in(user(2), room(LOBBY)), None),
            (
                |registry| registry.ask_in(user(2), VoiceTarget::Dm(DIRECT)),
                Some(direct),
            ),
            (
                |registry| assert!(registry.leave_seat(user(2), GUILD).is_none()),
                Some(direct),
            ),
        ];
        for anew in [false, true] {
            for (index, (leaves, left)) in endings.into_iter().enumerate() {
                let mut registry = VoiceRegistry::default();
                for id in [1, 2] {
                    seated_by(&registry, id, COMPUTER, direct);
                }
                for id in [1, 2] {
                    registry.cut_off(user(id));
                }
                if anew {
                    registry = restarted(&registry);
                }
                assert_eq!(way_back(&registry, COMPUTER), Some(direct));
                leaves(&registry);
                assert_eq!(way_back(&registry, COMPUTER), left, "{anew}, {index}");
            }
        }
    }

    #[test]
    fn a_call_left_for_another_channel_is_over_for_the_one_who_was_cut_off() {
        for suspended in [false, true] {
            let registry = VoiceRegistry::default();
            for id in [1, 2] {
                seated_by(&registry, id, COMPUTER, VoiceTarget::Dm(DIRECT));
            }
            registry.cut_off(user(1));
            if suspended {
                registry.suspend_person(user(2));
            }
            seated_by(&registry, 2, COMPUTER, room(LOBBY));
            assert!(registry.call(DIRECT).is_none());
            assert_eq!(way_back(&registry, COMPUTER), None);
        }
    }

    #[test]
    fn a_return_never_rings_the_ones_who_hung_up() {
        type Ending = fn(&VoiceRegistry);
        let direct = VoiceTarget::Dm(DIRECT);
        let hangs_up: Ending = |registry| assert!(registry.leave(user(2)).is_some());
        let is_cut_off: Ending = |registry| assert!(!registry.cut_off(user(2)).is_empty());
        for suspended in [false, true] {
            for (other, asked_again, rung) in [
                (Some(hangs_up), false, vec![]),
                (Some(hangs_up), true, vec![user(2)]),
                (Some(is_cut_off), false, vec![user(2)]),
                (None, false, vec![user(2)]),
            ] {
                let registry = VoiceRegistry::default();
                seated_by(&registry, 1, COMPUTER, direct);
                if let Some(ends) = other {
                    seated_by(&registry, 2, COMPUTER, direct);
                    ends(&registry);
                }
                if suspended {
                    registry.suspend_person(user(1));
                }
                registry.cut_off(user(1));
                assert!(registry.call(DIRECT).is_none());
                assert_eq!(way_back(&registry, COMPUTER), Some(direct));
                if asked_again {
                    seated_by(&registry, 1, COMPUTER, direct);
                } else {
                    let admission = Admission {
                        session: Some(COMPUTER),
                        ..Admission::default()
                    };
                    let call = Some(seat(&[1, 2], 1));
                    let mode = VoiceMode::P2p;
                    RETURNING
                        .sync_scope((), || {
                            registry.is_let_in(user(1), direct, admission, mode, call, None)
                        })
                        .expect("the device cut off");
                }
                assert_eq!(registry.call(DIRECT).expect("a call").ringing, rung);
                let taken_up = other.is_some() && !asked_again;
                assert_eq!(registry.table().unanswered(DIRECT), !taken_up);
            }
        }
    }

    #[test]
    fn a_room_left_by_a_cut_is_awaited_until_its_grace_is_over() {
        let registry = VoiceRegistry::default();
        seated_by(&registry, 1, COMPUTER, room(LOBBY));
        registry.cut_off(user(1));
        let now = Instant::now();
        assert!(registry.awaited(LOBBY, now) && !registry.awaited(STAGE, now));
        assert!(!registry.expected(LOBBY));
        assert!(!registry.awaited(LOBBY, now + ORPHAN_GRACE));
        assert_eq!(way_back(&registry, COMPUTER), Some(room(LOBBY)));
        seated_by(&registry, 1, COMPUTER, room(LOBBY));
        registry.leave(user(1));
        assert!(!registry.awaited(LOBBY, now));
    }

    #[test]
    fn a_kept_place_returns_without_its_replay_and_clip_consents() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        assert!(registry.set_replay(user(1), LOBBY, true).is_some());
        let consenting = registry
            .set_stream_clips(user(1), LOBBY, true)
            .expect("a change");
        assert!(consenting.allow_voice_replay && consenting.allow_stream_clips);
        assert!(registry.set_stream_clips(user(1), LOBBY, true).is_none());
        assert!(registry.set_stream_clips(user(1), STAGE, false).is_none());
        registry.suspend_person(user(1));
        assert!(registry.set_stream_clips(user(1), LOBBY, false).is_none());
        join(&registry, 1, LOBBY);
        let back = registry.get(user(1)).expect("a seat");
        assert!(!back.allow_voice_replay && !back.allow_stream_clips);
    }

    #[test]
    fn the_clip_consent_falls_with_the_end_of_the_share_and_only_then() {
        let registry = VoiceRegistry::default();
        join(&registry, 1, LOBBY);
        let set = |flags: VoiceFlags| {
            registry
                .update(user(1), LOBBY, flags)
                .expect("a change")
                .allow_stream_clips
        };
        let quiet = VoiceFlags::default();
        let sharing = VoiceFlags {
            self_stream: true,
            ..quiet
        };
        assert!(registry
            .set_stream_clips(user(1), LOBBY, true)
            .is_some_and(|state| state.allow_stream_clips));
        assert!(set(sharing));
        assert!(set(VoiceFlags {
            self_mute: true,
            ..sharing
        }));
        assert!(!set(quiet));
        assert!(!set(sharing));
    }

    #[test]
    fn a_kept_place_has_no_share_in_the_encrypted_group() {
        let registry = VoiceRegistry::default();
        let sharing = || {
            let mut members: Vec<UserId> = registry
                .mls_roster(LOBBY)
                .into_iter()
                .map(|(user_id, _)| user_id)
                .collect();
            members.sort_unstable();
            members
        };
        join(&registry, 1, LOBBY);
        join(&registry, 2, LOBBY);
        registry.suspend_person(user(1));
        assert_eq!(sharing(), [user(2)]);
        join(&registry, 1, LOBBY);
        assert_eq!(sharing(), [user(1), user(2)]);
    }

    #[test]
    fn a_call_lasts_as_long_as_somebody_keeps_a_place_in_it() {
        let registry = VoiceRegistry::default();
        call_in(&registry, 1, GROUP, &[1, 2, 3]);
        call_in(&registry, 2, GROUP, &[1, 2, 3]);
        registry.suspend_person(user(1));
        registry.leave(user(2));
        assert!(registry.call(GROUP).is_some());
        assert_eq!(registry.mode_of(GROUP), Some(VoiceMode::Sfu));
        assert!(call_in(&registry, 1, GROUP, &[1, 2, 3]).ring.is_none());
        registry.suspend_person(user(1));
        registry.leave(user(1));
        assert!(registry.call(GROUP).is_none());
        assert_eq!(registry.mode_of(GROUP), None);
    }

    #[test]
    fn a_place_is_freed_after_two_invitations_that_nobody_answers_while_it_can_be_read() {
        let registry = VoiceRegistry::default();
        let window = rounds::RETURN_WINDOW;
        join(&registry, 1, LOBBY);
        registry.suspend_person(user(1));
        let start = Instant::now();
        let (_, seat) = registry.held()[0];
        let late = |after: Duration| {
            let table = registry.table();
            let held = table.states.held().iter();
            held.filter(|(_, held)| held.expired(start + after))
                .map(|(seat, _)| seat.user_id)
                .collect::<Vec<_>>()
        };
        let invite = || registry.invite(user(1), seat.occupation, start);
        assert!(late(window * 9).is_empty(), "never invited");
        for readable in [true, false, false, true] {
            assert!(invite());
            assert!(registry.held().is_empty());
            assert!(late(window / 2).is_empty());
            assert_eq!(late(window), [user(1)]);
            registry.wait_again(user(1), seat.occupation, readable);
            assert_eq!(registry.held().len(), 1, "to invite again");
        }
        assert!(invite());
        registry.wait_again(user(1), seat.occupation, true);
        assert!(!registry.holds_any());
        assert_eq!(registry.take_released().len(), 1);
        assert!(!invite());
    }

    #[test]
    fn the_mls_roster_lists_humans_in_arrival_order_without_bots_or_stage_seats() {
        let registry = VoiceRegistry::default();
        let robot = Admission {
            moderation: FREE,
            bot: true,
            ..Admission::default()
        };
        join(&registry, 3, LOBBY);
        registry
            .join(user(70), room(LOBBY), robot, VoiceMode::Sfu, None, None)
            .expect("bot seat");
        join(&registry, 1, LOBBY);
        let listener = Admission {
            moderation: FREE,
            stage_role: Some(StageRole::Listener),
            ..Admission::default()
        };
        registry
            .join(user(5), room(STAGE), listener, VoiceMode::Sfu, None, None)
            .expect("stage seat");
        let mut roster = registry.mls_roster(LOBBY);
        roster.sort_by_key(|(member, seat)| (seat.joined_at, *member));
        let members: Vec<UserId> = roster.iter().map(|(member, _)| *member).collect();
        assert_eq!(members, [user(3), user(1)]);
        assert!(registry.mls_roster(STAGE).is_empty());
    }

    #[test]
    fn the_time_sample_counts_humans_together_with_their_headset_on() {
        let registry = VoiceRegistry::default();
        let robot = Admission {
            moderation: FREE,
            bot: true,
            ..Admission::default()
        };
        registry
            .join(user(70), room(LOBBY), robot, VoiceMode::Sfu, None, None)
            .expect("bot seat");
        join(&registry, 1, LOBBY);
        assert!(registry.time_sample().is_empty());
        join(&registry, 2, LOBBY);
        join(&registry, 3, LOBBY);
        join(&registry, 9, STAGE);
        registry
            .update(user(2), LOBBY, flags(false, false, true))
            .expect("stream starts");
        registry
            .update(user(3), LOBBY, flags(true, true, false))
            .expect("deafened");
        let sample = registry.time_sample();
        let counted: Vec<(UserId, bool)> = sample
            .iter()
            .map(|entry| (entry.user_id, entry.streaming))
            .collect();
        assert_eq!(counted, [(user(1), false), (user(2), true)]);
    }

    #[test]
    fn only_bots_seated_past_the_grace_are_offered_for_release() {
        let registry = VoiceRegistry::default();
        let robot = Admission {
            moderation: FREE,
            bot: true,
            ..Admission::default()
        };
        registry
            .join(user(70), room(LOBBY), robot, VoiceMode::Sfu, None, None)
            .expect("bot seat");
        registry
            .join(
                user(1),
                room(LOBBY),
                FREE.into(),
                VoiceMode::Sfu,
                None,
                None,
            )
            .expect("human seat");
        let now = Instant::now();
        assert!(registry.idle_bots(now, Duration::from_secs(60)).is_empty());
        assert_eq!(
            registry.idle_bots(now + Duration::from_secs(61), Duration::from_secs(60)),
            vec![(user(70), GUILD)],
            "people are never released by this sweep"
        );
    }

    #[test]
    fn a_bot_holds_one_seat_per_guild_and_the_global_cap_counts_every_seat() {
        let registry = VoiceRegistry::default();
        registry.set_bot_cap(2);
        let robot = Admission {
            moderation: FREE,
            bot: true,
            ..Admission::default()
        };
        let other_guild = GuildId::from_u64(2);
        let elsewhere = ChannelId::from_u64(20);
        let far = VoiceTarget::Guild {
            guild_id: other_guild,
            channel_id: elsewhere,
        };
        registry
            .join(user(70), room(LOBBY), robot, VoiceMode::Sfu, None, None)
            .expect("first guild");
        let second = registry
            .join(user(70), far, robot, VoiceMode::Sfu, None, None)
            .expect("second guild");
        assert!(second.previous.is_none(), "the first seat is kept");
        assert_eq!(registry.bot_seats(), 2);
        assert_eq!(
            registry
                .get_in(user(70), GUILD)
                .map(|state| state.channel_id),
            Some(LOBBY)
        );
        assert_eq!(
            registry
                .get_in(user(70), other_guild)
                .map(|state| state.channel_id),
            Some(elsewhere)
        );
        assert_eq!(registry.members_of(LOBBY), vec![user(70)]);
        assert_eq!(registry.members_of(elsewhere), vec![user(70)]);
        assert!(
            registry
                .join(user(71), room(STAGE), robot, VoiceMode::Sfu, None, None)
                .is_none(),
            "the global cap of two seats is reached"
        );
        let moved = registry
            .join(user(70), room(STAGE), robot, VoiceMode::Sfu, None, None)
            .expect("a bot moves inside a guild without a new seat");
        assert_eq!(moved.previous.map(|state| state.channel_id), Some(LOBBY));
        assert_eq!(registry.bot_seats(), 2);
        let left = registry.leave_seat(user(70), other_guild).expect("left");
        assert_eq!(left.channel_id, elsewhere);
        assert!(registry.get_in(user(70), other_guild).is_none());
        assert_eq!(
            registry
                .get_in(user(70), GUILD)
                .map(|state| state.channel_id),
            Some(STAGE)
        );
        assert!(registry
            .join(user(71), far, robot, VoiceMode::Sfu, None, None)
            .is_some());
        assert_eq!(registry.leave_all(user(70)).len(), 1);
        assert_eq!(registry.bot_seats(), 1);
    }

    #[test]
    fn stage_listeners_are_silenced_until_promoted_and_lose_media_on_demotion() {
        let registry = VoiceRegistry::default();
        let listener = Admission {
            moderation: FREE,
            stage_role: Some(StageRole::Listener),
            ..Admission::default()
        };
        registry
            .join(user(1), room(STAGE), listener, VoiceMode::Sfu, None, None)
            .expect("listener seat");
        let seated = registry.get(user(1)).expect("seated");
        assert!(seated.stage_listener() && seated.muted() && seated.on_stage());
        assert!(!seated.self_mute && !seated.server_mute);
        assert!(crate::gateway::relay::MemberFlags::of(&seated).muted);
        let streaming = registry
            .update(user(1), STAGE, flags(false, false, true))
            .expect("flags applied");
        assert!(!streaming.self_stream, "a listener cannot stream");
        assert!(registry.raise_hand(user(1), STAGE, Some(5)).is_some());
        assert!(registry.raise_hand(user(1), STAGE, Some(9)).is_none());
        assert_eq!(
            registry
                .get(user(1))
                .and_then(|state| state.request_to_speak_at),
            Some(5)
        );
        let event = serde_json::to_value(registry.get(user(1)).expect("state").event(user(1)))
            .unwrap_or_default();
        assert_eq!(event["stage_role"], "listener");
        assert_eq!(event["request_to_speak_at"], 5);
        assert!(registry
            .set_stage_role(user(1), STAGE, StageRole::Speaker)
            .is_none());
        let invited = SeatRights {
            stage: Some(StageRole::Speaker),
            ..listener.rights()
        };
        assert!(matches!(
            registry.confirmed(user(1), &invited),
            Renewal::Kept
        ));
        let speaker = registry
            .set_stage_role(user(1), STAGE, StageRole::Speaker)
            .expect("promoted");
        assert!(!speaker.muted() && speaker.request_to_speak_at.is_none());
        assert!(registry.raise_hand(user(1), STAGE, Some(6)).is_none());
        let live = registry
            .update(user(1), STAGE, flags(false, false, true))
            .expect("speaker streams");
        assert!(live.self_stream);
        let demoted = registry
            .set_stage_role(user(1), STAGE, StageRole::Listener)
            .expect("demoted");
        assert!(demoted.muted() && !demoted.self_stream);
        assert!(registry
            .set_stage_role(user(1), STAGE, StageRole::Listener)
            .is_none());
        let roster = registry.stage_roster(STAGE);
        assert_eq!(roster.len(), 1);
        join(&registry, 2, LOBBY);
        assert!(registry
            .set_stage_role(user(2), LOBBY, StageRole::Speaker)
            .is_none());
        assert!(registry.stage_roster(LOBBY).is_empty());
        let moved = registry.move_to(user(1), LOBBY).expect("moved").1;
        assert!(!moved.on_stage() && !moved.muted());
    }

    mod sequences {
        use super::*;

        const PEOPLE: usize = 3;
        const DEVICES: usize = 2;
        const CALLERS: usize = 2;
        const CALL: usize = 3;
        const SEEDS: u64 = 9_000;
        const STEPS: usize = 60;

        #[derive(Clone, Copy, Debug)]
        enum Op {
            Enter(usize, usize, usize),
            ComeBack(usize, usize),
            AskIn(usize, usize, usize),
            AskBack(usize, usize),
            Answer(usize),
            GiveUpAsking(usize),
            Cut(usize),
            Sweep(usize),
            HangUp(usize),
            PutOut(usize, usize),
            LeaveGuild(usize, usize),
            LeaveGroup(usize),
            LoseRights(usize),
            Move(usize, usize),
            Suspend(usize),
            StayUnreadable(usize),
            IgnoreInvitations(usize),
            RefuseKept(usize),
            Revoke(usize, usize),
            DeleteRoom(usize),
            DeleteGuild(usize),
            EndCall,
            Restart,
        }

        struct Dice(u64);

        impl Dice {
            fn below(&mut self, sides: usize) -> usize {
                self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut mixed = self.0;
                mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                let sides = u64::try_from(sides).expect("a small die");
                usize::try_from((mixed ^ (mixed >> 31)) % sides).expect("a small roll")
            }

            fn op(&mut self) -> Op {
                let who = self.below(PEOPLE);
                let device = self.below(DEVICES);
                let room = self.below(if who < CALLERS { CALL + 1 } else { CALL });
                let any = self.below(8);
                match self.below(36) {
                    0..=4 => Op::Enter(who, device, room),
                    5..=8 => Op::ComeBack(who, device),
                    9..=10 => Op::AskIn(who, device, room),
                    11..=13 => Op::AskBack(who, device),
                    14..=16 => Op::Answer(any),
                    17 => Op::GiveUpAsking(any),
                    18..=20 => Op::Cut(who),
                    21 => Op::Sweep(who),
                    22 => Op::HangUp(who),
                    23 => Op::PutOut(who, any % 2),
                    24 => Op::LeaveGuild(who, any % 2),
                    25 => Op::LoseRights(who),
                    26 => Op::Move(who, any % 2),
                    27..=28 => Op::Suspend(who),
                    29 => Op::StayUnreadable(who),
                    30 => Op::IgnoreInvitations(who),
                    31 => Op::RefuseKept(who),
                    32 => Op::Revoke(who, device),
                    33 => Op::LeaveGroup(who),
                    34 => Op::Restart,
                    _ => match any {
                        0..=1 => Op::DeleteRoom(self.below(CALL)),
                        2 => Op::DeleteGuild(self.below(2)),
                        _ => Op::EndCall,
                    },
                }
            }
        }

        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum Last {
            Seated(usize, usize),
            Kept(usize, usize),
            Cut(usize, usize),
            Over,
        }

        struct Asked {
            who: usize,
            device: usize,
            room: usize,
            returning: bool,
            dropped: bool,
        }

        struct Model {
            last: [Last; PEOPLE],
            asked: Vec<Asked>,
        }

        impl Model {
            fn guild(room: usize) -> Option<usize> {
                [Some(0), Some(0), Some(1), None][room]
            }

            fn back(&self, who: usize, device: usize) -> Option<usize> {
                match self.last[who] {
                    Last::Seated(holder, room)
                    | Last::Kept(holder, room)
                    | Last::Cut(holder, room) => (holder == device).then_some(room),
                    Last::Over => None,
                }
            }

            fn becomes(&mut self, who: usize, next: Last) {
                let before = std::mem::replace(&mut self.last[who], next);
                let left = matches!(
                    before,
                    Last::Seated(_, CALL) | Last::Kept(_, CALL) | Last::Cut(_, CALL)
                );
                let is_there =
                    |last: &Last| matches!(last, Last::Seated(_, CALL) | Last::Kept(_, CALL));
                if left && !matches!(next, Last::Cut(..)) && !self.last.iter().any(is_there) {
                    self.over(|_, _, room| room == CALL);
                }
            }

            fn over(&mut self, concerns: impl Fn(usize, usize, usize) -> bool) {
                for who in 0..PEOPLE {
                    if let Last::Seated(device, room)
                    | Last::Kept(device, room)
                    | Last::Cut(device, room) = self.last[who]
                    {
                        if concerns(who, device, room) {
                            self.becomes(who, Last::Over);
                        }
                    }
                }
            }

            fn drop_asked(&mut self, concerns: impl Fn(usize, usize) -> bool) {
                for asked in &mut self.asked {
                    asked.dropped |= concerns(asked.who, asked.room);
                }
            }

            fn wants(&mut self, who: usize, room: usize) {
                match self.last[who] {
                    Last::Cut(_, left) if left == room => self.last[who] = Last::Over,
                    Last::Cut(..) => self.becomes(who, Last::Over),
                    _ => {}
                }
            }

            fn play(&mut self, op: Op) -> Option<bool> {
                match op {
                    Op::Enter(who, device, room) => {
                        self.wants(who, room);
                        self.becomes(who, Last::Seated(device, room));
                        return Some(true);
                    }
                    Op::ComeBack(who, device) => {
                        let back = self.back(who, device);
                        if let Some(room) = back {
                            self.becomes(who, Last::Seated(device, room));
                        }
                        return Some(back.is_some());
                    }
                    Op::AskIn(who, device, room) => {
                        self.wants(who, room);
                        self.asked.push(Asked {
                            who,
                            device,
                            room,
                            returning: false,
                            dropped: false,
                        });
                    }
                    Op::AskBack(who, device) => {
                        let back = self.back(who, device);
                        if let Some(room) = back {
                            self.asked.push(Asked {
                                who,
                                device,
                                room,
                                returning: true,
                                dropped: false,
                            });
                        }
                        return Some(back.is_some());
                    }
                    Op::Answer(index) if !self.asked.is_empty() => {
                        let Asked {
                            who,
                            device,
                            room,
                            returning,
                            dropped,
                        } = self.asked.remove(index % self.asked.len());
                        let open = !returning || self.back(who, device) == Some(room);
                        if open && !dropped {
                            self.becomes(who, Last::Seated(device, room));
                        }
                        return Some(open && !dropped);
                    }
                    Op::GiveUpAsking(index) if !self.asked.is_empty() => {
                        self.asked.remove(index % self.asked.len());
                    }
                    Op::Answer(_) | Op::GiveUpAsking(_) | Op::StayUnreadable(_) => {}
                    Op::Cut(who) => {
                        self.drop_asked(|other, _| other == who);
                        if let Last::Seated(device, room) | Last::Kept(device, room) =
                            self.last[who]
                        {
                            self.becomes(who, Last::Cut(device, room));
                        }
                    }
                    Op::Sweep(who) => {
                        if matches!(self.last[who], Last::Seated(..)) {
                            return self.play(Op::Cut(who));
                        }
                    }
                    Op::HangUp(who) => {
                        self.drop_asked(|other, _| other == who);
                        self.becomes(who, Last::Over);
                    }
                    Op::PutOut(who, guild) | Op::LeaveGuild(who, guild) => {
                        let concerns =
                            |other, room| other == who && Self::guild(room) == Some(guild);
                        self.drop_asked(concerns);
                        self.over(|other, _, room| concerns(other, room));
                    }
                    Op::LeaveGroup(who) => {
                        self.drop_asked(|other, room| other == who && room == CALL);
                        self.over(|other, _, room| other == who && room == CALL);
                    }
                    Op::LoseRights(who) => {
                        if matches!(self.last[who], Last::Seated(..)) {
                            self.becomes(who, Last::Over);
                        }
                    }
                    Op::Move(who, to) => {
                        if let Last::Seated(device, room) = self.last[who] {
                            if Self::guild(room) == Some(0) {
                                self.becomes(who, Last::Seated(device, to));
                            }
                        }
                    }
                    Op::Suspend(who) => {
                        self.drop_asked(|other, _| other == who);
                        if let Last::Seated(device, room) = self.last[who] {
                            self.last[who] = Last::Kept(device, room);
                        }
                    }
                    Op::IgnoreInvitations(who) => {
                        if let Last::Kept(device, room) = self.last[who] {
                            self.becomes(who, Last::Cut(device, room));
                        }
                    }
                    Op::RefuseKept(who) => {
                        if matches!(self.last[who], Last::Kept(..)) {
                            self.becomes(who, Last::Over);
                        }
                    }
                    Op::Revoke(who, revoked) => {
                        self.over(|other, device, _| other == who && device == revoked);
                    }
                    Op::DeleteRoom(gone) => {
                        self.drop_asked(|_, room| room == gone);
                        self.over(|_, _, room| room == gone);
                    }
                    Op::DeleteGuild(guild) => {
                        self.drop_asked(|_, room| Self::guild(room) == Some(guild));
                        self.over(|_, _, room| Self::guild(room) == Some(guild));
                    }
                    Op::EndCall => {
                        let is_there = |last: &Last| {
                            matches!(last, Last::Seated(_, CALL) | Last::Kept(_, CALL))
                        };
                        if self.last.iter().any(is_there) {
                            self.over(|_, _, room| room == CALL);
                        }
                    }
                    Op::Restart => {
                        self.asked.clear();
                        for last in &mut self.last {
                            if let Last::Seated(device, room) | Last::Kept(device, room) = *last {
                                *last = Last::Cut(device, room);
                            }
                        }
                    }
                }
                None
            }
        }

        struct Real {
            registry: VoiceRegistry,
            disk: BTreeMap<UserId, KeptPlace>,
            asked: Vec<(usize, usize, ClaimId)>,
        }

        impl Real {
            const GUILDS: [GuildId; 2] = [GUILD, GuildId::from_u64(2)];

            fn person(who: usize) -> UserId {
                [user(1), user(2), user(3)][who]
            }

            fn target(room_number: usize) -> VoiceTarget {
                let far = VoiceTarget::Guild {
                    guild_id: Self::GUILDS[1],
                    channel_id: ChannelId::from_u64(20),
                };
                [room(LOBBY), room(STAGE), far, VoiceTarget::Dm(DIRECT)][room_number]
            }

            fn seat(&self, who: usize) -> Option<VoiceState> {
                self.registry.get(Self::person(who))
            }

            fn kept(&self, who: usize) -> Option<Occupation> {
                let held = self.registry.held();
                let found = held.iter().find(|(member, _)| *member == Self::person(who));
                found.map(|(_, state)| state.occupation)
            }

            fn back(&self, who: usize, device: usize) -> Option<VoiceTarget> {
                let device = [COMPUTER, PHONE][device];
                self.registry.ask_back(Self::person(who), device)
            }

            fn claim(&self, who: usize, device: usize, target: VoiceTarget) -> ClaimId {
                let device = [COMPUTER, PHONE][device];
                self.registry
                    .claim(Self::person(who), target, false, Some(device), None, false)
            }

            fn answer(&self, who: usize, claim: ClaimId) -> bool {
                let rights = SeatRights {
                    call: Some(seat(&[1, 2], Self::person(who).as_u64())),
                    ..SeatRights::default()
                };
                let settled = self
                    .registry
                    .begin_claim(claim)
                    .map(|began| self.registry.settle(claim, began, &rights, VoiceMode::P2p));
                self.registry.withdraw(claim);
                matches!(settled, Some(Settled::Seated(_)))
            }

            fn play(&mut self, op: Op) -> Option<bool> {
                match op {
                    Op::Enter(who, device, room) => {
                        self.registry.ask_in(Self::person(who), Self::target(room));
                        let claim = self.claim(who, device, Self::target(room));
                        return Some(self.answer(who, claim));
                    }
                    Op::ComeBack(who, device) => {
                        let accepted = self.back(who, device).is_some_and(|target| {
                            let claim =
                                RETURNING.sync_scope((), || self.claim(who, device, target));
                            self.answer(who, claim)
                        });
                        return Some(accepted);
                    }
                    Op::AskIn(who, device, room) => {
                        self.registry.ask_in(Self::person(who), Self::target(room));
                        let claim = self.claim(who, device, Self::target(room));
                        self.asked.push((who, device, claim));
                    }
                    Op::AskBack(who, device) => {
                        let target = self.back(who, device);
                        if let Some(target) = target {
                            let claim =
                                RETURNING.sync_scope((), || self.claim(who, device, target));
                            self.asked.push((who, device, claim));
                        }
                        return Some(target.is_some());
                    }
                    Op::Answer(index) if !self.asked.is_empty() => {
                        let (who, _, claim) = self.asked.remove(index % self.asked.len());
                        return Some(self.answer(who, claim));
                    }
                    Op::GiveUpAsking(index) if !self.asked.is_empty() => {
                        let (_, _, claim) = self.asked.remove(index % self.asked.len());
                        self.registry.withdraw(claim);
                    }
                    Op::Answer(_) | Op::GiveUpAsking(_) => {}
                    Op::Cut(who) => {
                        self.registry.cut_off(Self::person(who));
                    }
                    Op::Sweep(who) => {
                        let later = Instant::now() + ORPHAN_GRACE;
                        let gone = |member| member != Self::person(who);
                        for orphan in self.registry.orphans(later, ORPHAN_GRACE, gone) {
                            self.registry.cut_off(orphan);
                        }
                    }
                    Op::HangUp(who) => {
                        self.registry.leave_all(Self::person(who));
                    }
                    Op::PutOut(who, guild) | Op::LeaveGuild(who, guild) => {
                        self.registry
                            .leave_seat(Self::person(who), Self::GUILDS[guild]);
                    }
                    Op::LeaveGroup(who) => {
                        self.registry.leave_call(Self::person(who), DIRECT);
                    }
                    Op::LoseRights(who) => {
                        if let Some(seat) = self.seat(who) {
                            let member = Self::person(who);
                            let began = self.registry.begin_review(member, seat.occupation);
                            let began = began.expect("a seat to read");
                            self.registry.expel(member, seat.occupation, began, true);
                        }
                    }
                    Op::Move(who, to) => {
                        if self.seat(who).is_some_and(|seat| seat.in_guild(GUILD)) {
                            let to = Self::target(to).channel_id();
                            self.registry.move_to(Self::person(who), to);
                        }
                    }
                    Op::Suspend(who) => {
                        self.registry.suspend_person(Self::person(who));
                    }
                    Op::StayUnreadable(who) => {
                        if let Some(kept) = self.kept(who) {
                            self.registry
                                .invite(Self::person(who), kept, Instant::now());
                            self.registry.wait_again(Self::person(who), kept, false);
                        }
                    }
                    Op::IgnoreInvitations(who) => {
                        for _ in 0..INVITATIONS {
                            if let Some(kept) = self.kept(who) {
                                self.registry
                                    .invite(Self::person(who), kept, Instant::now());
                                self.registry.wait_again(Self::person(who), kept, true);
                            }
                        }
                    }
                    Op::RefuseKept(who) => {
                        if let Some(kept) = self.kept(who) {
                            self.registry.give_up(Self::person(who), kept);
                        }
                    }
                    Op::Revoke(who, device) => {
                        let revoked = [COMPUTER, PHONE][device];
                        self.registry
                            .give_up_revoked(Self::person(who), |held| held == revoked);
                        if let Some(seat) = self.seat(who).filter(|seat| seat.held_by(revoked)) {
                            self.registry
                                .leave_occupation(Self::person(who), seat.occupation);
                        }
                    }
                    Op::DeleteRoom(room) => {
                        self.registry.leave_channel(Self::target(room).channel_id());
                    }
                    Op::DeleteGuild(guild) => {
                        self.registry.leave_guild(Self::GUILDS[guild]);
                    }
                    Op::EndCall => {
                        self.registry.sever(user(1), user(2));
                    }
                    Op::Restart => {
                        self.asked.clear();
                        self.registry = started_on(&self.disk);
                    }
                }
                None
            }
        }

        #[test]
        fn only_a_cut_or_a_restart_brings_a_device_back_whatever_happened_before() {
            let (mut returned, mut late, mut refused, mut revived) = (0, 0, 0, 0);
            for seed in 0..SEEDS {
                let mut dice = Dice(seed);
                let mut model = Model {
                    last: [Last::Over; PEOPLE],
                    asked: Vec::new(),
                };
                let mut real = Real {
                    registry: started_on(&BTreeMap::new()),
                    disk: BTreeMap::new(),
                    asked: Vec::new(),
                };
                let mut started_again = false;
                let mut played = Vec::new();
                for _ in 0..STEPS {
                    let op = dice.op();
                    played.push(op);
                    let answering = match op {
                        Op::Answer(index) if !model.asked.is_empty() => {
                            Some(&model.asked[index % model.asked.len()])
                        }
                        _ => None,
                    };
                    let comes_late = answering.is_some_and(|asked| asked.returning);
                    let before = model.last;
                    let expected = model.play(op);
                    let answer = real.play(op);
                    written(&real.registry, &mut real.disk);
                    started_again |= matches!(op, Op::Restart);
                    let story = || format!("seed {seed}, before {before:?}, played {played:?}");
                    assert_eq!(answer, expected, "accepted or not, {}", story());
                    if let Op::ComeBack(who, ..) = op {
                        let cut = matches!(before[who], Last::Cut(..));
                        returned += usize::from(cut && answer == Some(true));
                        revived += usize::from(started_again && cut && answer == Some(true));
                        refused += usize::from(answer == Some(false));
                    }
                    late += usize::from(comes_late && answer == Some(true));
                    refused += usize::from(comes_late && answer == Some(false));
                    for who in 0..PEOPLE {
                        let seated = real.seat(who).map(|seat| (seat.session, seat.target()));
                        let should = match model.last[who] {
                            Last::Seated(device, room) => {
                                Some((Some([COMPUTER, PHONE][device]), Real::target(room)))
                            }
                            _ => None,
                        };
                        assert_eq!(seated, should, "person {who} seated, {}", story());
                        let kept = matches!(model.last[who], Last::Kept(..));
                        assert_eq!(
                            real.kept(who).is_some(),
                            kept,
                            "person {who} kept, {}",
                            story()
                        );
                        for device in 0..DEVICES {
                            let way_back = real.back(who, device);
                            let should = model.back(who, device).map(Real::target);
                            assert_eq!(
                                way_back,
                                should,
                                "way back of {who} on {device}, {}",
                                story()
                            );
                        }
                    }
                }
            }
            assert!(
                returned > 2_000 && late > 2_000 && refused > 20_000 && revived > 1_000,
                "{returned} {late} {refused} {revived}"
            );
        }
    }
}
