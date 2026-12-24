use crate::api::moderation::{check_restriction, restriction_in};
use crate::api::{dms, stage as stage_api};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_state::{
    self, ClaimId, Evicted, Expulsion, Joined, Occupation, Patience, Relocated, Renewal,
    SeatRights, Settled, VoiceState,
};
use crate::gateway::{bot_voice, presence};
use crate::state::AppState;
use futures_util::{stream, StreamExt};
use rcord_common::time::unix_now_ms;
use rcord_db::repos::{applications, channels, roles, sessions, stage, voice};
use rcord_proto::bot_voice::{
    BOT_VOICE_CROWDED, BOT_VOICE_CROWDED_CODE, BOT_VOICE_REFUSED, BOT_VOICE_REFUSED_CODE,
};
use rcord_proto::ids::{ChannelId, GuildId, SessionId, UserId, RCORD_EPOCH_MS};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::stage::StageRole;
use rcord_proto::voice::{
    VoiceMode, VoiceRight, VoiceRightsEvent, VoiceRightsStatus, VoiceTarget, VOICE_RIGHTS_UPDATE,
};
use rcord_proto::{Permissions, ProtoError};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};
use tokio::sync::{Mutex as Turnstile, Semaphore};

const TURNS: usize = 2;
const TURN_LIMIT: Duration = Duration::from_secs(5);
const READ_LIMIT: Duration = Duration::from_secs(5);
const DOOR_PAUSES: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_millis(100),
    Duration::from_millis(300),
];
const ONE_ATTEMPT: [Duration; 1] = [Duration::ZERO];
const REREADS: usize = 16;
const REREADS_LIMIT: Duration = Duration::from_secs(2);
const RENEWAL_READINGS: usize = 2;
const WASTE_LIMIT: Duration = Duration::from_secs(10);
const CHASE_FIRST: Duration = Duration::from_millis(250);
const CHASE_SLOWEST: Duration = Duration::from_secs(10);
const CHASE_ROUND: Duration = Duration::from_secs(2);
const PATIENCE: Duration = Duration::from_secs(90);
const PATIENCE_FAILURES: u32 = 3;
const SPACINGS: u32 = 9;
const RETURN_WINDOW: Duration = Duration::from_secs(30);
const RETURNS_AT_ONCE: usize = 8;
const RETURN_PAUSE: Duration = Duration::from_millis(200);
const CUTS_KEPT: Duration = Duration::from_secs(3_600);
const CUTS_PER_PERSON: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Door {
    Entry,
    Renewal,
}

impl Door {
    fn pauses(self) -> &'static [Duration] {
        match self {
            Self::Entry => &DOOR_PAUSES,
            Self::Renewal => &ONE_ATTEMPT,
        }
    }

    fn readings(self) -> usize {
        match self {
            Self::Entry => REREADS,
            Self::Renewal => RENEWAL_READINGS,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Place {
    pub guild_id: Option<GuildId>,
    pub channel_id: ChannelId,
    pub session: Option<SessionId>,
    pub bot: bool,
}

impl Place {
    pub fn of(seat: &VoiceState) -> Self {
        Self {
            guild_id: seat.guild_id,
            channel_id: seat.channel_id,
            session: seat.session,
            bot: seat.bot,
        }
    }

    pub fn at(target: VoiceTarget, session: Option<SessionId>, bot: bool) -> Self {
        Self {
            guild_id: target.guild_id(),
            channel_id: target.channel_id(),
            session,
            bot,
        }
    }
}

pub enum Reading {
    Granted(Box<SeatRights>),
    Refused(AppError),
    Unreadable,
}

pub enum Standing {
    Kept(VoiceState),
    Behind,
    Ended(AppError),
    Unread,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pulse {
    Alive,
    Revoked,
    Unreadable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    Session(SessionId),
    Others(SessionId),
    Everything,
}

#[derive(Clone, Copy)]
struct Fence {
    cut: Cut,
    below: SessionId,
    raised: Instant,
}

impl Fence {
    fn holds_back(&self, session: SessionId) -> bool {
        match self.cut {
            Cut::Session(revoked) => session == revoked,
            Cut::Others(spared) => session != spared && session < self.below,
            Cut::Everything => session < self.below,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub read: usize,
    pub ended: usize,
    pub unread: usize,
}

#[derive(Clone, Copy, Default)]
struct Outage {
    since: Option<Instant>,
    failures: u32,
    failed_at: Option<Instant>,
    told: bool,
}

pub struct RightsDesk {
    patience: Duration,
    outage: Mutex<Outage>,
    doors: Arc<Semaphore>,
    renewals: Arc<Semaphore>,
    passes: Mutex<HashMap<GuildId, Weak<Turnstile<()>>>>,
    fences: Mutex<HashMap<UserId, Vec<Fence>>>,
    chasing: AtomicBool,
    landed: AtomicU64,
}

impl Default for RightsDesk {
    fn default() -> Self {
        Self::patient(PATIENCE)
    }
}

impl RightsDesk {
    pub fn patient(patience: Duration) -> Self {
        Self {
            patience,
            outage: Mutex::default(),
            doors: Arc::new(Semaphore::new(TURNS)),
            renewals: Arc::new(Semaphore::new(TURNS)),
            passes: Mutex::default(),
            fences: Mutex::default(),
            chasing: AtomicBool::new(false),
            landed: AtomicU64::new(0),
        }
    }

    pub fn patience(&self) -> Patience {
        Patience {
            limit: self.patience,
            spacing: self.patience / SPACINGS,
            failures: PATIENCE_FAILURES,
        }
    }

    fn passes(&self) -> MutexGuard<'_, HashMap<GuildId, Weak<Turnstile<()>>>> {
        self.passes.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn pass_of(&self, guild_id: GuildId) -> Arc<Turnstile<()>> {
        let mut passes = self.passes();
        passes.retain(|_, pass| pass.strong_count() > 0);
        if let Some(pass) = passes.get(&guild_id).and_then(Weak::upgrade) {
            return pass;
        }
        let pass = Arc::new(Turnstile::new(()));
        passes.insert(guild_id, Arc::downgrade(&pass));
        pass
    }

    fn is_passing(&self, guild_id: GuildId) -> bool {
        self.passes()
            .get(&guild_id)
            .is_some_and(|pass| pass.strong_count() > 0)
    }

    fn outage(&self) -> MutexGuard<'_, Outage> {
        self.outage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn land(&self) {
        self.landed.fetch_add(1, Ordering::Relaxed);
        *self.outage() = Outage::default();
    }

    fn miss(&self, now: Instant) {
        let spacing = self.patience().spacing;
        let mut outage = self.outage();
        outage.since.get_or_insert(now);
        let spaced = outage
            .failed_at
            .is_none_or(|last| now.saturating_duration_since(last) >= spacing);
        if spaced {
            outage.failures = outage.failures.saturating_add(1);
            outage.failed_at = Some(now);
        }
    }

    fn out_of_reach(&self) -> bool {
        self.outage().failures >= PATIENCE_FAILURES
    }

    fn readable(&self) -> bool {
        self.outage().since.is_none()
    }

    pub fn tell_outage_once(&self) -> bool {
        !std::mem::replace(&mut self.outage().told, true)
    }

    fn fences(&self) -> MutexGuard<'_, HashMap<UserId, Vec<Fence>>> {
        self.fences.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn cut(&self, user_id: UserId, cut: Cut) {
        let raised = Instant::now();
        let elapsed = unix_now_ms().saturating_sub(RCORD_EPOCH_MS);
        let below = SessionId::from_u64(elapsed.saturating_add(1) << 22);
        let mut fences = self.fences();
        fences.retain(|_, raised| {
            raised.retain(|fence| fence.raised.elapsed() < CUTS_KEPT);
            !raised.is_empty()
        });
        let own = fences.entry(user_id).or_default();
        match cut {
            Cut::Session(_) => {}
            Cut::Others(spared) => own.retain(|fence| fence.holds_back(spared)),
            Cut::Everything => own.clear(),
        }
        if own.len() >= CUTS_PER_PERSON {
            own.remove(0);
        }
        own.push(Fence { cut, below, raised });
    }

    pub fn is_cut(&self, user_id: UserId, session: SessionId) -> bool {
        self.fences()
            .get(&user_id)
            .is_some_and(|raised| raised.iter().any(|fence| fence.holds_back(session)))
    }

    fn lane(&self, door: Door) -> Arc<Semaphore> {
        match door {
            Door::Entry => Arc::clone(&self.doors),
            Door::Renewal => Arc::clone(&self.renewals),
        }
    }
}

pub fn speech_denied(kind: ChannelType, granted: Permissions) -> bool {
    kind != ChannelType::Stage && !granted.grants(Permissions::SPEAK)
}

fn left_meanwhile() -> AppError {
    AppError::BadRequest("the voice channel was left before the entry was confirmed".into())
}

pub fn bot_refusal() -> AppError {
    AppError::Refused(ProtoError::new(BOT_VOICE_REFUSED_CODE, BOT_VOICE_REFUSED))
}

pub fn bots_crowded() -> AppError {
    AppError::Proto(ProtoError::new(BOT_VOICE_CROWDED_CODE, BOT_VOICE_CROWDED))
}

pub fn shown(error: AppError) -> AppError {
    if error.is_failure() {
        AppError::VoiceRightsUnreadable
    } else {
        error
    }
}

async fn in_turn<T, F>(state: &AppState, door: Door, reading: F) -> AppResult<T>
where
    T: Send + 'static,
    F: Future<Output = AppResult<T>> + Send + 'static,
{
    let lane = state.rights.lane(door);
    let landed = || state.rights.landed.load(Ordering::Relaxed);
    let mut waiting = pin!(lane.acquire_owned());
    let turn = loop {
        let before = landed();
        match tokio::time::timeout(TURN_LIMIT, waiting.as_mut()).await {
            Ok(Ok(turn)) => break turn,
            Err(_) if door == Door::Renewal && landed() != before => {}
            Ok(Err(_)) | Err(_) => return Err(AppError::VoiceRightsUnreadable),
        }
    };
    let reading = tokio::spawn(async move {
        let found = reading.await;
        drop(turn);
        found
    });
    match tokio::time::timeout(READ_LIMIT, reading).await {
        Ok(Ok(found)) => {
            if found.as_ref().err().is_none_or(|error| !error.is_failure()) {
                state.rights.land();
            } else {
                state.rights.miss(Instant::now());
            }
            found
        }
        Ok(Err(_)) | Err(_) => {
            state.rights.miss(Instant::now());
            Err(AppError::VoiceRightsUnreadable)
        }
    }
}

async fn in_guild(
    pool: &SqlitePool,
    user_id: UserId,
    guild_id: GuildId,
    place: Place,
) -> AppResult<SeatRights> {
    let channel = channels::get(pool, place.channel_id)
        .await?
        .filter(|channel| channel.guild_id == guild_id)
        .ok_or(AppError::NotFound)?;
    let granted = roles::channel_permissions(pool, guild_id, channel.id, user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let refusal = || {
        if place.bot {
            bot_refusal()
        } else {
            AppError::Forbidden
        }
    };
    if !granted.contains(Permissions::VIEW_CHANNEL) {
        return Err(refusal());
    }
    let restriction = restriction_in(pool, guild_id, user_id, granted).await?;
    check_restriction(restriction, Permissions::CONNECT)?;
    let required = if place.bot {
        Permissions::CONNECT | Permissions::SPEAK
    } else {
        Permissions::CONNECT
    };
    if !granted.contains(required) {
        return Err(refusal());
    }
    if place.bot && (channel.kind != ChannelType::Voice || channel.is_temp_voice_generator) {
        return Err(bot_refusal());
    }
    if !channel.kind.is_voice() {
        return Err(AppError::BadRequest(
            "channel_id must reference a voice channel".into(),
        ));
    }
    let moderation = voice::moderation(pool, guild_id, user_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let stage = if channel.kind == ChannelType::Stage {
        let speaks = stage_api::moderates_stage(granted)
            || stage::is_speaker(pool, channel.id, user_id).await?;
        Some(if speaks {
            StageRole::Speaker
        } else {
            StageRole::Listener
        })
    } else {
        None
    };
    let limited = channel.user_limit > 0 && !granted.grants(Permissions::MOVE_MEMBERS);
    Ok(SeatRights {
        moderation,
        speak_denied: !place.bot && speech_denied(channel.kind, granted),
        stream: granted.contains(Permissions::STREAM),
        priority: granted.grants(Permissions::PRIORITY_SPEAKER),
        stage,
        limit: usize::try_from(channel.user_limit).ok().filter(|_| limited),
        call: None,
    })
}

async fn gather(
    pool: SqlitePool,
    user_id: UserId,
    place: Place,
    rings: bool,
) -> AppResult<SeatRights> {
    if let Some(session) = place.session {
        if !sessions::alive(&pool, session, user_id).await? {
            return Err(AppError::Unauthorized);
        }
    }
    match place.guild_id {
        Some(guild_id) => in_guild(&pool, user_id, guild_id, place).await,
        None => Ok(SeatRights {
            stream: true,
            call: Some(dms::call_seat(&pool, place.channel_id, user_id, rings).await?),
            ..SeatRights::default()
        }),
    }
}

pub async fn read(state: &AppState, door: Door, user_id: UserId, place: Place) -> Reading {
    let started = Instant::now();
    for pause in door.pauses() {
        if started.elapsed() >= READ_LIMIT {
            break;
        }
        if !pause.is_zero() {
            tokio::time::sleep(*pause).await;
        }
        let reading = gather(state.db.rights.clone(), user_id, place, door == Door::Entry);
        match in_turn(state, door, reading).await {
            Ok(rights) => return Reading::Granted(Box::new(rights)),
            Err(error) if error.is_failure() => {
                tracing::debug!(%error, user = %user_id, "voice rights not read");
                let cut = place
                    .session
                    .is_some_and(|session| state.rights.is_cut(user_id, session));
                if cut {
                    return Reading::Refused(AppError::Unauthorized);
                }
            }
            Err(error) => return Reading::Refused(error),
        }
    }
    Reading::Unreadable
}

pub async fn session(state: &AppState, user_id: UserId, session: SessionId) -> Pulse {
    let pool = state.db.rights.clone();
    let reading = async move { Ok(sessions::alive(&pool, session, user_id).await?) };
    match in_turn(state, Door::Renewal, reading).await {
        Ok(true) => Pulse::Alive,
        Ok(false) => Pulse::Revoked,
        Err(_) if state.rights.is_cut(user_id, session) => Pulse::Revoked,
        Err(_) => Pulse::Unreadable,
    }
}

pub async fn bot(state: &AppState, user_id: UserId, session: SessionId, token: &str) -> Pulse {
    let pool = state.db.rights.clone();
    let token = sessions::token_hash(token);
    let reading = async move { Ok(applications::authenticate(&pool, &token).await?) };
    match in_turn(state, Door::Renewal, reading).await {
        Ok(Some(bot)) if bot.bot_user_id == user_id => Pulse::Alive,
        Ok(_) => Pulse::Revoked,
        Err(_) if state.rights.is_cut(user_id, session) => Pulse::Revoked,
        Err(_) => Pulse::Unreadable,
    }
}

pub async fn channel(
    state: &AppState,
    guild_id: GuildId,
    channel_id: ChannelId,
) -> AppResult<Channel> {
    let pool = state.db.rights.clone();
    let reading = async move { Ok(channels::get(&pool, channel_id).await?) };
    in_turn(state, Door::Entry, reading)
        .await
        .map_err(shown)?
        .filter(|channel| channel.guild_id == guild_id)
        .ok_or(AppError::NotFound)
}

pub async fn ringing(
    state: &AppState,
    user_id: UserId,
    dm_id: ChannelId,
) -> AppResult<Vec<UserId>> {
    let place = Place::at(VoiceTarget::Dm(dm_id), None, false);
    match read(state, Door::Entry, user_id, place).await {
        Reading::Granted(rights) => Ok(rights.call.map(|call| call.ring).unwrap_or_default()),
        Reading::Refused(error) => Err(error),
        Reading::Unreadable => Err(AppError::VoiceRightsUnreadable),
    }
}

pub fn tell(
    state: &AppState,
    user_id: UserId,
    seat: &VoiceState,
    status: VoiceRightsStatus,
    lost: &[VoiceRight],
) {
    if seat.bot {
        return;
    }
    let event = VoiceRightsEvent {
        guild_id: seat.guild_id,
        channel_id: seat.channel_id,
        dm_id: seat.dm_id(),
        status,
        lost: lost.to_vec(),
    };
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        VOICE_RIGHTS_UPDATE,
        GatewayEvent::payload(&event),
    ));
}

fn lost_between(before: &VoiceState, after: &VoiceState) -> Vec<VoiceRight> {
    let mut lost = Vec::new();
    if !before.speak_denied && after.speak_denied {
        lost.push(VoiceRight::Speak);
    }
    if before.broadcasting() && !after.may_stream {
        lost.push(VoiceRight::Stream);
    }
    if before.priority_speaking && !after.may_prioritize {
        lost.push(VoiceRight::Priority);
    }
    if before.stage_role == Some(StageRole::Speaker) && after.stage_listener() {
        lost.push(VoiceRight::Stage);
    }
    lost
}

pub async fn confirm(state: &AppState, door: Door, user_id: UserId, seat: &VoiceState) -> Standing {
    let standing = settle_rights(state, door, user_id, seat).await;
    if matches!(&standing, Standing::Ended(error) if !matches!(error, AppError::BadRequest(_))) {
        tracing::info!(
            seats = 1,
            "voice seats ended: the right to be there was withdrawn"
        );
    }
    standing
}

fn standing_of(state: &AppState, current: VoiceState) -> Standing {
    if state.voice.awaits_a_reading(current.occupation) {
        chase(state);
        Standing::Behind
    } else {
        Standing::Kept(current)
    }
}

fn reduce(state: &AppState, user_id: UserId, before: &VoiceState, after: &VoiceState) {
    voice_state::announce(state, user_id, after);
    voice_state::sync_sfu(state, user_id, after);
    let lost = lost_between(before, after);
    if !lost.is_empty() {
        tell(state, user_id, after, VoiceRightsStatus::Reduced, &lost);
    }
    if before.stage_role != after.stage_role {
        stage_api::announce_later(state, after.channel_id);
    }
}

fn apply(
    state: &AppState,
    (user_id, occupation): (UserId, Occupation),
    (began, last): (u64, bool),
    found: Option<&SeatRights>,
    refusal: AppError,
) -> Result<Standing, AppError> {
    let Some(rights) = found else {
        return match state.voice.expel(user_id, occupation, began, last) {
            Expulsion::Left(previous) => {
                let lost = [VoiceRight::Connect];
                tell(state, user_id, &previous, VoiceRightsStatus::Ended, &lost);
                voice_state::depart(state, user_id, &previous, true);
                Ok(Standing::Ended(refusal))
            }
            Expulsion::Gone => Ok(Standing::Ended(refusal)),
            Expulsion::Stale => Err(refusal),
        };
    };
    match state.voice.renew(user_id, occupation, began, rights, last) {
        Renewal::Kept(current) => Ok(standing_of(state, current)),
        Renewal::Changed(change) => {
            let (before, after) = *change;
            reduce(state, user_id, &before, &after);
            Ok(standing_of(state, after))
        }
        Renewal::Gone => Ok(Standing::Ended(left_meanwhile())),
        Renewal::Stale => Err(refusal),
    }
}

fn seen_by_either(
    latest: Option<Box<SeatRights>>,
    earlier: Option<Box<SeatRights>>,
) -> Option<Box<SeatRights>> {
    match (latest, earlier) {
        (Some(latest), Some(earlier)) => Some(Box::new(latest.or(&earlier))),
        (latest, earlier) => latest.or(earlier),
    }
}

async fn settle_rights(
    state: &AppState,
    door: Door,
    user_id: UserId,
    seat: &VoiceState,
) -> Standing {
    let who = (user_id, seat.occupation);
    let started = Instant::now();
    let mut overtaken: Option<Option<Box<SeatRights>>> = None;
    for attempt in 1..=door.readings() {
        let Some(began) = state.voice.begin_review(user_id, seat.occupation) else {
            return Standing::Ended(left_meanwhile());
        };
        let (found, refusal) = match read(state, door, user_id, Place::of(seat)).await {
            Reading::Granted(rights) => (Some(rights), left_meanwhile()),
            Reading::Refused(error) => (None, error),
            Reading::Unreadable => {
                let spacing = state.rights.patience().spacing;
                state
                    .voice
                    .miss(user_id, seat.occupation, Instant::now(), spacing);
                break;
            }
        };
        let harmless = door == Door::Renewal
            && found
                .as_deref()
                .is_some_and(|rights| !state.voice.takes_away(user_id, seat.occupation, rights));
        let refusal = match apply(state, who, (began, harmless), found.as_deref(), refusal) {
            Ok(standing) => return standing,
            Err(refusal) => refusal,
        };
        let spent = attempt == door.readings() || started.elapsed() >= REREADS_LIMIT;
        match overtaken.take() {
            Some(earlier) if spent => {
                let seen = seen_by_either(found, earlier);
                if let Ok(standing) = apply(state, who, (began, true), seen.as_deref(), refusal) {
                    return standing;
                }
                break;
            }
            _ => overtaken = Some(found),
        }
    }
    state.voice.postpone(user_id, seat.occupation);
    chase(state);
    Standing::Unread
}

pub async fn review_guild(state: &AppState, guild_id: GuildId, mark: u64) -> Tally {
    let pass = state.rights.pass_of(guild_id);
    let _alone = pass.lock().await;
    review(state, state.voice.unread_since(guild_id, mark)).await
}

pub async fn review(state: &AppState, seats: Vec<(UserId, VoiceState)>) -> Tally {
    review_until(state, seats, None).await
}

async fn review_until(
    state: &AppState,
    seats: Vec<(UserId, VoiceState)>,
    until: Option<Instant>,
) -> Tally {
    let wasted = AtomicU64::new(0);
    let limit = u64::try_from(WASTE_LIMIT.as_millis()).unwrap_or(u64::MAX);
    let wasted = &wasted;
    let outcomes: Vec<Standing> = stream::iter(seats)
        .map(|(user_id, seat)| async move {
            if wasted.load(Ordering::Relaxed) >= limit {
                state.voice.postpone(user_id, seat.occupation);
                return Standing::Unread;
            }
            let started = Instant::now();
            if until.is_some_and(|until| started >= until) {
                return Standing::Unread;
            }
            let standing = settle_rights(state, Door::Renewal, user_id, &seat).await;
            if matches!(standing, Standing::Unread) {
                let spent = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                wasted.fetch_add(spent, Ordering::Relaxed);
            }
            standing
        })
        .buffer_unordered(TURNS)
        .collect()
        .await;
    let mut tally = Tally::default();
    for outcome in outcomes {
        match outcome {
            Standing::Kept(_) | Standing::Behind => tally.read += 1,
            Standing::Ended(AppError::BadRequest(_)) => {}
            Standing::Ended(_) => tally.ended += 1,
            Standing::Unread => tally.unread += 1,
        }
    }
    if tally.ended > 0 {
        tracing::info!(
            seats = tally.ended,
            "voice seats ended: the right to be there was withdrawn"
        );
    }
    tally
}

fn suspended(state: &AppState, seats: &Evicted) {
    for (user_id, seat) in seats {
        tell(state, *user_id, seat, VoiceRightsStatus::Suspended, &[]);
        voice_state::depart(state, *user_id, seat, true);
    }
}

pub fn suspend_device(state: &AppState, user_id: UserId, device: SessionId) -> bool {
    let seated = state
        .voice
        .get(user_id)
        .is_some_and(|seat| !seat.bot && seat.held_by(device));
    if seated {
        suspend_person(state, user_id);
    }
    seated
}

pub fn suspend_person(state: &AppState, user_id: UserId) {
    let seats = state.voice.suspend_person(user_id);
    if !seats.is_empty() {
        suspended(state, &seats);
        chase(state);
    }
}

#[derive(Default)]
struct Returns {
    invited: usize,
    ended: usize,
    unread: bool,
}

async fn invite_back(state: &AppState, user_id: UserId, seat: &VoiceState) {
    if !state.voice.invite(user_id, seat.occupation, Instant::now()) {
        return;
    }
    if seat.bot {
        if presence::is_connected(user_id) {
            bot_voice::bring_back(state, user_id, seat).await;
        }
        return;
    }
    tell(state, user_id, seat, VoiceRightsStatus::Ready, &[]);
}

async fn wait_for_late_returns(state: &AppState) {
    let mut readable = true;
    for (user_id, seat) in state.voice.late_returns(Instant::now(), RETURN_WINDOW) {
        if readable {
            let reading = read(state, Door::Renewal, user_id, Place::of(&seat)).await;
            readable = !matches!(reading, Reading::Unreadable);
        }
        state.voice.wait_again(user_id, seat.occupation, readable);
    }
    voice_state::settle_vacated(state);
}

async fn bring_back(state: &AppState) -> Returns {
    let mut returns = Returns::default();
    for group in state.voice.held().chunks(RETURNS_AT_ONCE) {
        let readings = futures_util::future::join_all(
            group
                .iter()
                .map(|(user_id, seat)| read(state, Door::Renewal, *user_id, Place::of(seat))),
        )
        .await;
        for ((user_id, seat), reading) in group.iter().zip(readings) {
            match reading {
                Reading::Granted(_) => {
                    invite_back(state, *user_id, seat).await;
                    returns.invited += 1;
                }
                Reading::Refused(_) => {
                    if state.voice.give_up(*user_id, seat.occupation) {
                        returns.ended += 1;
                    }
                }
                Reading::Unreadable => returns.unread = true,
            }
        }
        voice_state::settle_vacated(state);
        if returns.unread {
            break;
        }
        tokio::time::sleep(RETURN_PAUSE).await;
    }
    returns
}

struct Chase {
    started: Instant,
    pause: Duration,
    told: bool,
    suspended: usize,
    invited: usize,
    ended: usize,
}

impl Chase {
    fn log_return(&mut self, state: &AppState) {
        if self.suspended == 0 || !state.rights.readable() {
            return;
        }
        tracing::info!(
            suspended = self.suspended,
            invited = self.invited,
            ended = self.ended,
            seconds = self.started.elapsed().as_secs(),
            "voice rights can be read again: the suspended places may come back"
        );
        self.suspended = 0;
        self.invited = 0;
        self.ended = 0;
    }

    fn log_outage(&mut self, state: &AppState) {
        if self.told || state.rights.readable() {
            return;
        }
        self.told = true;
        tracing::warn!(
            seats = state.voice.due().len(),
            "voice rights cannot be read: the seats keep what was confirmed and are read again"
        );
    }

    async fn round(&mut self, state: &AppState) {
        let mut due = state.voice.due();
        let waiting = due.len();
        due.retain(|(_, seat)| !seat.guild_id.is_some_and(|id| state.rights.is_passing(id)));
        let until = Instant::now() + CHASE_ROUND;
        let tally = review_until(state, due, Some(until)).await;
        self.log_outage(state);
        let outage = state.rights.out_of_reach();
        let overdue = state
            .voice
            .suspend_overdue(Instant::now(), state.rights.patience(), outage);
        suspended(state, &overdue);
        let untold = state.voice.count_untold();
        let first = self.suspended == 0;
        self.suspended += untold;
        if untold > 0 && first {
            tracing::warn!(
                seats = untold,
                late = state.voice.due().len(),
                seconds = self.started.elapsed().as_secs(),
                "voice suspended: the rights could not be read for too long, the places are kept"
            );
        }
        wait_for_late_returns(state).await;
        let returns = bring_back(state).await;
        self.invited += returns.invited;
        self.ended += returns.ended;
        if !returns.unread {
            self.log_return(state);
        }
        let moved = tally.read + tally.ended + returns.invited + returns.ended > 0;
        let left_aside = waiting > tally.read + tally.ended + tally.unread;
        let slowest = state
            .rights
            .patience()
            .spacing
            .clamp(CHASE_FIRST, CHASE_SLOWEST);
        self.pause = if moved || left_aside {
            CHASE_FIRST
        } else {
            (self.pause * 2).min(slowest)
        };
    }
}

fn chase(state: &AppState) {
    if state.rights.chasing.swap(true, Ordering::AcqRel) {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let mut chase = Chase {
            started: Instant::now(),
            pause: CHASE_FIRST,
            told: false,
            suspended: 0,
            invited: 0,
            ended: 0,
        };
        chase.log_outage(&state);
        let idle = |state: &AppState| state.voice.due().is_empty() && !state.voice.holds_any();
        loop {
            tokio::time::sleep(chase.pause).await;
            if idle(&state) {
                state.rights.chasing.store(false, Ordering::Release);
                if idle(&state) || state.rights.chasing.swap(true, Ordering::AcqRel) {
                    break;
                }
                continue;
            }
            chase.round(&state).await;
        }
        chase.log_return(&state);
        if chase.told {
            tracing::info!(
                seconds = chase.started.elapsed().as_secs(),
                "every voice seat was read again"
            );
        }
    });
}

pub struct Pledge<'a> {
    state: &'a AppState,
    user_id: UserId,
    claim: ClaimId,
    place: Place,
    opened: Instant,
}

impl Drop for Pledge<'_> {
    fn drop(&mut self) {
        self.state.voice.withdraw(self.claim);
        voice_state::settle_vacated(self.state);
    }
}

impl<'a> Pledge<'a> {
    fn new(
        state: &'a AppState,
        user_id: UserId,
        target: VoiceTarget,
        (session, bot): (Option<SessionId>, bool),
        leaving: Option<Occupation>,
    ) -> Self {
        Self {
            state,
            user_id,
            claim: state.voice.claim(user_id, target, bot, session, leaving),
            place: Place::at(target, session, bot),
            opened: Instant::now(),
        }
    }

    async fn read(&self) -> AppResult<(u64, Box<SeatRights>)> {
        for _ in 0..REREADS {
            if self.opened.elapsed() >= WASTE_LIMIT {
                break;
            }
            let began = self
                .state
                .voice
                .begin_claim(self.claim)
                .ok_or_else(left_meanwhile)?;
            match read(self.state, Door::Entry, self.user_id, self.place).await {
                Reading::Granted(rights) => return Ok((began, rights)),
                Reading::Refused(error) => {
                    if self.state.voice.claim_stands(self.claim, began) {
                        return Err(error);
                    }
                }
                Reading::Unreadable => break,
            }
        }
        Err(AppError::VoiceRightsUnreadable)
    }
}

async fn seated_again(
    state: &AppState,
    user_id: UserId,
    channel_id: ChannelId,
    refusal: AppError,
) -> AppError {
    let refused = !refusal.is_failure();
    let seat = state
        .voice
        .seat_in_channel(user_id, channel_id)
        .filter(|_| refused);
    if let Some(seat) = seat {
        confirm(state, Door::Renewal, user_id, &seat).await;
    }
    refusal
}

pub async fn enter(
    state: &AppState,
    user_id: UserId,
    target: VoiceTarget,
    holder: (Option<SessionId>, bool),
    preferred: VoiceMode,
) -> AppResult<Joined> {
    let channel_id = target.channel_id();
    let pledge = Pledge::new(state, user_id, target, holder, None);
    let mut reopened = false;
    for _ in 0..REREADS {
        let (began, rights) = match pledge.read().await {
            Ok(found) => found,
            Err(error) => {
                drop(pledge);
                return Err(seated_again(state, user_id, channel_id, error).await);
            }
        };
        if rights.stage.is_some() && !reopened && !state.voice.kept(channel_id) {
            reopened = true;
            if stage_api::reopen(state, channel_id).await.map_err(shown)? {
                continue;
            }
        }
        let mode = if rights.stage.is_some() {
            VoiceMode::Sfu
        } else {
            preferred
        };
        match state.voice.settle(pledge.claim, began, &rights, mode) {
            Settled::Seated(joined) => return Ok(joined),
            Settled::Full => return Err(AppError::VoiceChannelFull),
            Settled::Crowded => return Err(bots_crowded()),
            Settled::Gone => return Err(left_meanwhile()),
            Settled::Stale => {}
        }
    }
    Err(AppError::VoiceRightsUnreadable)
}

pub async fn admits(
    state: &AppState,
    user_id: UserId,
    seat: &VoiceState,
    target: VoiceTarget,
) -> AppResult<()> {
    let place = Place::at(target, seat.session, seat.bot);
    match read(state, Door::Entry, user_id, place).await {
        Reading::Granted(_) => Ok(()),
        Reading::Refused(_) => Err(AppError::Forbidden),
        Reading::Unreadable => Err(AppError::VoiceRightsUnreadable),
    }
}

pub async fn relocate(
    state: &AppState,
    user_id: UserId,
    seat: &VoiceState,
    target: VoiceTarget,
) -> AppResult<(VoiceState, VoiceState)> {
    let holder = (seat.session, seat.bot);
    let pledge = Pledge::new(state, user_id, target, holder, Some(seat.occupation));
    for _ in 0..REREADS {
        let (began, rights) = match pledge.read().await {
            Ok(found) => found,
            Err(error) if error.is_failure() => return Err(error),
            Err(_) => {
                drop(pledge);
                confirm(state, Door::Renewal, user_id, seat).await;
                return Err(AppError::Forbidden);
            }
        };
        match state.voice.settle_move(pledge.claim, began, &rights) {
            Relocated::Moved(moved) => return Ok(*moved),
            Relocated::Gone => return Err(left_meanwhile()),
            Relocated::Stale => {}
        }
    }
    Err(AppError::VoiceRightsUnreadable)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANNA: UserId = UserId::from_u64(1);
    const BRUNO: UserId = UserId::from_u64(2);

    fn opened_now(sequence: u64) -> SessionId {
        SessionId::from_u64(((unix_now_ms() - RCORD_EPOCH_MS) << 22) | sequence)
    }

    #[test]
    fn only_what_two_overtaken_readings_both_saw_lost_is_taken_away() {
        let silent = SeatRights {
            speak_denied: true,
            stream: true,
            ..SeatRights::default()
        };
        let hidden = SeatRights::default();
        let seen = |latest: &SeatRights, earlier: &SeatRights| {
            seen_by_either(
                Some(Box::new(latest.clone())),
                Some(Box::new(earlier.clone())),
            )
            .map(|rights| (rights.speak_denied, rights.stream))
        };
        assert_eq!(seen(&silent, &hidden), Some((false, true)));
        assert_eq!(seen(&hidden, &silent), Some((false, true)));
        assert_eq!(seen(&silent, &silent), Some((true, true)));
        for (latest, earlier) in [(true, false), (false, true)] {
            let one = seen_by_either(
                latest.then(|| Box::new(silent.clone())),
                earlier.then(|| Box::new(silent.clone())),
            );
            assert!(one.is_some_and(|rights| rights.speak_denied));
        }
        assert!(seen_by_either(None, None).is_none());
    }

    #[test]
    fn a_cut_stops_the_sessions_it_names_and_no_other() {
        let desk = RightsDesk::default();
        let (first, second, third) = (opened_now(1), opened_now(2), opened_now(3));
        desk.cut(ANNA, Cut::Session(first));
        assert!(desk.is_cut(ANNA, first));
        assert!(!desk.is_cut(ANNA, second));
        assert!(!desk.is_cut(BRUNO, first));
        desk.cut(ANNA, Cut::Others(second));
        assert!(desk.is_cut(ANNA, first));
        assert!(!desk.is_cut(ANNA, second));
        assert!(desk.is_cut(ANNA, third));
        desk.cut(ANNA, Cut::Everything);
        assert!(desk.is_cut(ANNA, second));
        std::thread::sleep(Duration::from_millis(3));
        assert!(!desk.is_cut(ANNA, opened_now(4)));
    }

    #[test]
    fn two_devices_that_cut_each_other_at_the_same_moment_are_both_cut() {
        let desk = RightsDesk::default();
        let (first, second) = (opened_now(1), opened_now(2));
        for spared in [first, second] {
            desk.cut(ANNA, Cut::Others(spared));
        }
        assert!(desk.is_cut(ANNA, first));
        assert!(desk.is_cut(ANNA, second));
        for _ in 0..200 {
            desk.cut(ANNA, Cut::Others(first));
        }
        assert!(desk.fences()[&ANNA].len() <= CUTS_PER_PERSON);
    }

    #[test]
    fn the_cuts_of_one_person_stay_bounded_and_keep_the_latest() {
        let desk = RightsDesk::default();
        for id in 0..200 {
            desk.cut(ANNA, Cut::Session(SessionId::from_u64(id)));
        }
        assert_eq!(desk.fences()[&ANNA].len(), CUTS_PER_PERSON);
        assert!(desk.is_cut(ANNA, SessionId::from_u64(199)));
    }
}
