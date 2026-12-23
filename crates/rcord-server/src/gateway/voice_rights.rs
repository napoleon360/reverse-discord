use crate::api::moderation::{check_restriction, restriction_in};
use crate::api::{dms, stage as stage_api};
use crate::error::{AppError, AppResult};
use crate::gateway::voice_state::{
    self, ClaimId, Expulsion, Joined, Occupation, Relocated, Renewal, SeatRights, Settled,
    VoiceState,
};
use crate::state::AppState;
use futures_util::{stream, StreamExt};
use rcord_common::time::unix_now_ms;
use rcord_db::repos::{channels, roles, sessions, stage, voice};
use rcord_proto::bot_voice::{
    BOT_VOICE_CROWDED, BOT_VOICE_CROWDED_CODE, BOT_VOICE_REFUSED, BOT_VOICE_REFUSED_CODE,
};
use rcord_proto::ids::{ChannelId, GuildId, SessionId, UserId, RCORD_EPOCH_MS};
use rcord_proto::rest::{Channel, ChannelType};
use rcord_proto::stage::StageRole;
use rcord_proto::voice::{VoiceMode, VoiceTarget};
use rcord_proto::{Permissions, ProtoError};
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::future::Future;
use std::pin::pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::Semaphore;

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
const WASTE_LIMIT: Duration = Duration::from_secs(10);
const CHASE_FIRST: Duration = Duration::from_millis(250);
const CHASE_SLOWEST: Duration = Duration::from_secs(10);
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

pub struct RightsDesk {
    doors: Arc<Semaphore>,
    renewals: Arc<Semaphore>,
    fences: Mutex<HashMap<UserId, Vec<Fence>>>,
    chasing: AtomicBool,
    landed: AtomicU64,
}

impl Default for RightsDesk {
    fn default() -> Self {
        Self {
            doors: Arc::new(Semaphore::new(TURNS)),
            renewals: Arc::new(Semaphore::new(TURNS)),
            fences: Mutex::default(),
            chasing: AtomicBool::new(false),
            landed: AtomicU64::new(0),
        }
    }
}

impl RightsDesk {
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
        if !matches!(cut, Cut::Session(_)) {
            own.clear();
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
                state.rights.landed.fetch_add(1, Ordering::Relaxed);
            }
            found
        }
        Ok(Err(_)) | Err(_) => Err(AppError::VoiceRightsUnreadable),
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

pub async fn confirm(state: &AppState, door: Door, user_id: UserId, seat: &VoiceState) -> Standing {
    let occupation = seat.occupation;
    for _ in 0..REREADS {
        let Some(began) = state.voice.begin_review(user_id, occupation) else {
            return Standing::Ended(left_meanwhile());
        };
        match read(state, door, user_id, Place::of(seat)).await {
            Reading::Granted(rights) => {
                match state.voice.renew(user_id, occupation, began, &rights) {
                    Renewal::Kept(current) => return Standing::Kept(current),
                    Renewal::Changed(change) => {
                        let (before, after) = *change;
                        voice_state::announce(state, user_id, &after);
                        voice_state::sync_sfu(state, user_id, &after);
                        if before.stage_role != after.stage_role {
                            stage_api::announce_later(state, after.channel_id);
                        }
                        return Standing::Kept(after);
                    }
                    Renewal::Stale => {}
                    Renewal::Gone => return Standing::Ended(left_meanwhile()),
                }
            }
            Reading::Refused(error) => match state.voice.expel(user_id, occupation, began) {
                Expulsion::Left(previous) => {
                    voice_state::depart(state, user_id, &previous, true);
                    return Standing::Ended(error);
                }
                Expulsion::Gone => return Standing::Ended(error),
                Expulsion::Stale => {}
            },
            Reading::Unreadable => break,
        }
    }
    state.voice.postpone(user_id, occupation);
    chase(state);
    Standing::Unread
}

pub async fn review(state: &AppState, seats: Vec<(UserId, VoiceState)>) -> Tally {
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
            let standing = confirm(state, Door::Renewal, user_id, &seat).await;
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
            Standing::Kept(_) => tally.read += 1,
            Standing::Ended(_) => tally.ended += 1,
            Standing::Unread => tally.unread += 1,
        }
    }
    tally
}

fn chase(state: &AppState) {
    if state.rights.chasing.swap(true, Ordering::AcqRel) {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        let started = Instant::now();
        let mut pause = CHASE_FIRST;
        tracing::warn!(
            seats = state.voice.due().len(),
            "voice rights cannot be read: the seats keep what was confirmed and are read again"
        );
        loop {
            tokio::time::sleep(pause).await;
            let due = state.voice.due();
            if due.is_empty() {
                state.rights.chasing.store(false, Ordering::Release);
                if state.voice.due().is_empty() || state.rights.chasing.swap(true, Ordering::AcqRel)
                {
                    break;
                }
                continue;
            }
            let tally = review(&state, due).await;
            pause = if tally.read + tally.ended > 0 {
                CHASE_FIRST
            } else {
                (pause * 2).min(CHASE_SLOWEST)
            };
        }
        tracing::info!(
            seconds = started.elapsed().as_secs(),
            "every voice seat was read again"
        );
    });
}

pub struct Pledge<'a> {
    state: &'a AppState,
    user_id: UserId,
    claim: ClaimId,
    place: Place,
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
        }
    }

    async fn read(&self) -> AppResult<(u64, Box<SeatRights>)> {
        for _ in 0..REREADS {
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
        if rights.stage.is_some() && !reopened && state.voice.members_of(channel_id).is_empty() {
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
    fn the_cuts_of_one_person_stay_bounded_and_keep_the_latest() {
        let desk = RightsDesk::default();
        for id in 0..200 {
            desk.cut(ANNA, Cut::Session(SessionId::from_u64(id)));
        }
        assert_eq!(desk.fences()[&ANNA].len(), CUTS_PER_PERSON);
        assert!(desk.is_cut(ANNA, SessionId::from_u64(199)));
    }
}
