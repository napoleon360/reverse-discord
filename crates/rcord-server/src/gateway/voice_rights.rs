use crate::api::stage as stage_api;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::gateway::voice_round::{self, Rounds, ASK_LIMIT};
use crate::gateway::voice_state::rounds::{Answer, Topic};
use crate::gateway::voice_state::{
    self, Bar, ClaimId, Evicted, Joined, Occupation, Patience, Relocated, SeatRights, Settled,
    VoiceState,
};
use crate::gateway::voice_verdict::{Place, Refusal, Want};
use crate::state::AppState;
use rcord_common::time::unix_now_ms;
use rcord_proto::bot_voice::{BOT_VOICE_CROWDED, BOT_VOICE_CROWDED_CODE};
use rcord_proto::error::{
    VOICE_ENCRYPTED_FULL, VOICE_ENCRYPTED_FULL_CODE, VOICE_ENCRYPTION_REQUIRED,
    VOICE_ENCRYPTION_REQUIRED_CODE, VOICE_MEMBER_AWAY, VOICE_MEMBER_AWAY_CODE,
};
use rcord_proto::ids::{ChannelId, SessionId, UserId, RCORD_EPOCH_MS};
use rcord_proto::stage::StageRole;
use rcord_proto::voice::{
    VoiceMode, VoiceRight, VoiceRightsEvent, VoiceRightsStatus, VoiceTarget, VOICE_RIGHTS_UPDATE,
};
use rcord_proto::ProtoError;
use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(90);
const PATIENCE_FAILURES: u32 = 3;
const SPACINGS: u32 = 9;
const CUTS_KEPT: Duration = Duration::from_secs(3_600);
const CUTS_PER_PERSON: usize = 64;

pub enum Standing {
    Kept(VoiceState),
    Ended(AppError),
    Unread,
}

pub enum Entry {
    Seated(Joined),
    Generator,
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
    fences: Mutex<HashMap<UserId, Vec<Fence>>>,
    pub rounds: Rounds,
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
            fences: Mutex::default(),
            rounds: Rounds::default(),
        }
    }

    pub fn patience(&self) -> Patience {
        Patience {
            limit: self.patience,
            spacing: self.patience / SPACINGS,
            failures: PATIENCE_FAILURES,
        }
    }

    fn outage(&self) -> MutexGuard<'_, Outage> {
        self.outage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn land(&self) -> bool {
        std::mem::take(&mut *self.outage()).since.is_some()
    }

    pub fn miss(&self, now: Instant) {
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

    pub fn out_of_reach(&self) -> bool {
        self.outage().failures >= PATIENCE_FAILURES
    }

    pub fn readable(&self) -> bool {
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
}

pub fn bots_crowded() -> AppError {
    AppError::Proto(ProtoError::new(BOT_VOICE_CROWDED_CODE, BOT_VOICE_CROWDED))
}

pub fn member_away() -> AppError {
    AppError::Proto(ProtoError::new(VOICE_MEMBER_AWAY_CODE, VOICE_MEMBER_AWAY))
}

fn barred(bar: Bar) -> AppError {
    let (code, message) = match bar {
        Bar::CannotEncrypt => (VOICE_ENCRYPTION_REQUIRED_CODE, VOICE_ENCRYPTION_REQUIRED),
        Bar::GroupFull => (VOICE_ENCRYPTED_FULL_CODE, VOICE_ENCRYPTED_FULL),
    };
    AppError::Proto(ProtoError::new(code, message))
}

pub fn shown(error: AppError) -> AppError {
    if error.is_failure() {
        AppError::VoiceRightsUnreadable
    } else {
        error
    }
}

async fn ask(
    state: &AppState,
    payer: UserId,
    (user_id, place): (UserId, Place),
    claim: Option<ClaimId>,
    until: Instant,
) -> AppResult<(u64, Box<SeatRights>)> {
    let is_cut = || {
        place
            .session
            .is_some_and(|session| state.rights.is_cut(user_id, session))
    };
    if is_cut() {
        return Err(AppError::Unauthorized);
    }
    let topic = Topic::Rights(Want::Seat(user_id, place));
    let answer = voice_round::ask(state, payer, topic, claim, until).await?;
    if is_cut() {
        return Err(AppError::Unauthorized);
    }
    match answer {
        Answer::Granted(began, rights) => Ok((began, rights)),
        Answer::Refused(refusal) => Err(refusal.error()),
        Answer::Stands(_) | Answer::Unreadable => Err(AppError::VoiceRightsUnreadable),
    }
}

pub async fn read(state: &AppState, user_id: UserId, place: Place) -> AppResult<Box<SeatRights>> {
    let until = Instant::now() + ASK_LIMIT;
    let (_, rights) = ask(state, user_id, (user_id, place), None, until).await?;
    Ok(rights)
}

pub async fn ringing(
    state: &AppState,
    user_id: UserId,
    dm_id: ChannelId,
) -> AppResult<Vec<UserId>> {
    let place = Place::at(VoiceTarget::Dm(dm_id), None, false);
    let rights = read(state, user_id, place).await?;
    Ok(rights.call.map(|call| call.ring).unwrap_or_default())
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

pub async fn confirm(
    state: &AppState,
    payer: UserId,
    user_id: UserId,
    seat: &VoiceState,
) -> Standing {
    let cut = seat
        .session
        .is_some_and(|session| state.rights.is_cut(user_id, session));
    if cut {
        return Standing::Ended(AppError::Unauthorized);
    }
    let until = Instant::now() + ASK_LIMIT;
    let topic = Topic::Standing(seat.occupation);
    match voice_round::ask(state, payer, topic, None, until).await {
        Ok(Answer::Stands(current)) => Standing::Kept(current),
        Ok(Answer::Refused(refusal)) => Standing::Ended(refusal.error()),
        Ok(Answer::Granted(..) | Answer::Unreadable) | Err(_) => Standing::Unread,
    }
}

pub(super) fn reduce(state: &AppState, user_id: UserId, before: &VoiceState, after: &VoiceState) {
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

pub(super) fn suspended(state: &AppState, seats: &Evicted) {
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
        voice_round::wake(state);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Holder {
    pub session: Option<SessionId>,
    pub bot: bool,
    pub encrypts: bool,
}

impl From<(Option<SessionId>, bool)> for Holder {
    fn from((session, bot): (Option<SessionId>, bool)) -> Self {
        Self {
            session,
            bot,
            encrypts: false,
        }
    }
}

pub struct Pledge<'a> {
    state: &'a AppState,
    payer: UserId,
    user_id: UserId,
    claim: ClaimId,
    place: Place,
    until: Instant,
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
        (payer, user_id): (UserId, UserId),
        target: VoiceTarget,
        Holder {
            session,
            bot,
            encrypts,
        }: Holder,
        leaving: Option<Occupation>,
    ) -> Self {
        Self {
            state,
            payer,
            user_id,
            claim: state
                .voice
                .claim(user_id, target, bot, session, leaving, encrypts),
            place: Place::at(target, session, bot),
            until: Instant::now() + ASK_LIMIT,
        }
    }

    async fn read(&self) -> AppResult<(u64, Box<SeatRights>)> {
        if Instant::now() >= self.until {
            return Err(AppError::VoiceRightsUnreadable);
        }
        let asked = (self.user_id, self.place);
        ask(self.state, self.payer, asked, Some(self.claim), self.until).await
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
        confirm(state, user_id, user_id, &seat).await;
    }
    refusal
}

pub async fn enter(
    state: &AppState,
    user_id: UserId,
    target: VoiceTarget,
    holder: impl Into<Holder>,
    preferred: VoiceMode,
) -> AppResult<Entry> {
    let channel_id = target.channel_id();
    let pledge = Pledge::new(state, (user_id, user_id), target, holder.into(), None);
    let mut reopened = false;
    loop {
        let (began, rights) = match pledge.read().await {
            Ok(found) => found,
            Err(error) => {
                drop(pledge);
                return Err(seated_again(state, user_id, channel_id, error).await);
            }
        };
        if rights.generator {
            return Ok(Entry::Generator);
        }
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
            Settled::Seated(joined) => {
                voice_round::wake(state);
                return Ok(Entry::Seated(joined));
            }
            Settled::Full => return Err(AppError::VoiceChannelFull),
            Settled::Crowded => return Err(bots_crowded()),
            Settled::Gone => return Err(Refusal::Left.error()),
            Settled::Barred(bar) => return Err(barred(bar)),
            Settled::Stale => {}
        }
    }
}

pub async fn admits(
    state: &AppState,
    payer: UserId,
    user_id: UserId,
    seat: &VoiceState,
    target: VoiceTarget,
) -> AppResult<()> {
    let place = Place::at(target, seat.session, seat.bot);
    let until = Instant::now() + ASK_LIMIT;
    match ask(state, payer, (user_id, place), None, until).await {
        Ok(_) => Ok(()),
        Err(error) if error.is_failure() || matches!(error, AppError::TooManyRequests) => {
            Err(error)
        }
        Err(_) => Err(AppError::Forbidden),
    }
}

pub async fn relocate(
    state: &AppState,
    payer: UserId,
    user_id: UserId,
    seat: &VoiceState,
    target: VoiceTarget,
) -> AppResult<(VoiceState, VoiceState)> {
    let holder = Holder {
        session: seat.session,
        bot: seat.bot,
        encrypts: seat.encrypts,
    };
    let leaving = Some(seat.occupation);
    let pledge = Pledge::new(state, (payer, user_id), target, holder, leaving);
    loop {
        let (began, rights) = match pledge.read().await {
            Ok(found) => found,
            Err(error) if error.is_failure() || matches!(error, AppError::TooManyRequests) => {
                return Err(error);
            }
            Err(_) => {
                drop(pledge);
                confirm(state, payer, user_id, seat).await;
                return Err(AppError::Forbidden);
            }
        };
        match state.voice.settle_move(pledge.claim, began, &rights) {
            Relocated::Moved(moved) => return Ok(*moved),
            Relocated::Gone => return Err(member_away()),
            Relocated::Barred(bar) => return Err(barred(bar)),
            Relocated::Stale => {}
        }
    }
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
