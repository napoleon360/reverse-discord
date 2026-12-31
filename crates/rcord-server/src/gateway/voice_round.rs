use crate::error::{AppError, AppResult};
use crate::gateway::voice_state::rounds::{
    Answer, AskId, Conclusion, Key, LineId, Mark, Pulse, Round, Topic,
};
use crate::gateway::voice_state::ClaimId;
use crate::gateway::voice_verdict::{decide, Sight, Verdict, Want};
use crate::gateway::{activities, bot_voice, voice_rights, voice_state, whiteboard};
use crate::state::AppState;
use rcord_common::time::unix_now_secs;
use rcord_db::repos::voice_rights::{load, Facts, Loaded, Pace, Wanted};
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use rcord_proto::voice::{VoiceRight, VoiceRightsStatus};
use std::collections::VecDeque;
use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::watch;
use tokio::task::AbortHandle;

pub const ASK_LIMIT: Duration = Duration::from_secs(10);
pub const MARK_WAIT: Duration = Duration::from_secs(5);
const ROUND_PAUSE: Duration = Duration::from_millis(25);
const FAILED_PAUSE: Duration = Duration::from_millis(250);
const ROUND_LIMIT: Duration = Duration::from_secs(15);
const LATE_SWEEP: Duration = Duration::from_secs(33);
const SPAN_LIMIT: Duration = Duration::from_secs(1);
const SPAN_KEPT: Duration = Duration::from_secs(600);
const RETURNS_AT_ONCE: usize = 8;
const RETURN_PAUSE: Duration = Duration::from_millis(200);
const FAREWELL: Duration = Duration::from_secs(1);

tokio::task_local! {
    static READING: ();
}

#[derive(Default)]
struct Story {
    since: Option<Instant>,
    suspended: usize,
    invited: usize,
    ended: usize,
}

pub struct Rounds {
    running: AtomicBool,
    ushering: AtomicBool,
    expected: AtomicU64,
    passed: watch::Sender<u64>,
    counted: AtomicU64,
    swept: Mutex<Instant>,
    story: Mutex<Story>,
    reader: Mutex<Option<AbortHandle>>,
    pace: Mutex<Option<Pace>>,
}

impl Default for Rounds {
    fn default() -> Self {
        Self {
            running: AtomicBool::new(false),
            ushering: AtomicBool::new(false),
            expected: AtomicU64::new(0),
            passed: watch::channel(0).0,
            counted: AtomicU64::new(0),
            swept: Mutex::new(Instant::now()),
            story: Mutex::default(),
            reader: Mutex::default(),
            pace: Mutex::default(),
        }
    }
}

fn opened<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Rounds {
    pub fn count(&self) -> u64 {
        self.counted.load(Ordering::Relaxed)
    }

    pub fn keep_pace(&self, pace: Option<Pace>) {
        *opened(&self.pace) = pace;
    }

    pub fn interrupt(&self) -> bool {
        let reader = opened(&self.reader).take();
        reader.is_some_and(|reader| {
            reader.abort();
            true
        })
    }

    fn next(&self, state: &AppState, now: Instant) -> Option<Instant> {
        if self.expected.load(Ordering::Acquire) > *self.passed.borrow() {
            return Some(now);
        }
        if state.voice.is_unwatched() {
            return None;
        }
        let sweep = *opened(&self.swept) + LATE_SWEEP;
        Some(
            state
                .voice
                .next_reading(now)
                .map_or(sweep, |at| at.min(sweep)),
        )
    }
}

pub fn wake(state: &AppState) {
    state.voice.call_the_reader();
    if !state.rights.rounds.running.swap(true, Ordering::AcqRel) {
        tokio::spawn(keep_reading(state.clone()));
    }
}

pub fn look(state: &AppState) {
    state.voice.expect_sights();
    wake(state);
}

pub fn mark(state: &AppState, mark: Mark) -> u64 {
    let at = state.voice.mark(mark);
    wake(state);
    at
}

pub struct Change<'a> {
    state: &'a AppState,
    mark: Mark,
    marked: AtomicU64,
}

struct Marking<'a, 'b>(&'b Change<'a>);

impl Drop for Marking<'_, '_> {
    fn drop(&mut self) {
        let Change {
            state,
            mark: what,
            marked,
        } = self.0;
        marked.store(mark(state, *what), Ordering::Release);
    }
}

impl<'a> Change<'a> {
    pub const fn of(state: &'a AppState, mark: Mark) -> Self {
        Self {
            state,
            mark,
            marked: AtomicU64::new(0),
        }
    }

    pub async fn write<T>(&self, write: impl Future<Output = T>) -> T {
        let _marking = Marking(self);
        write.await
    }

    pub async fn followed(&self) -> bool {
        after(self.state, self.marked.load(Ordering::Acquire)).await
    }
}

pub fn sweep(state: &AppState) -> u64 {
    let at = state.voice.mark_everything();
    *opened(&state.rights.rounds.swept) = Instant::now();
    wake(state);
    at
}

pub async fn after(state: &AppState, marked: u64) -> bool {
    if READING.try_with(|()| ()).is_ok() {
        tracing::error!("the reading of the voice rights cannot wait for itself");
        return false;
    }
    let rounds = &state.rights.rounds;
    let mut passed = rounds.passed.subscribe();
    rounds.expected.fetch_max(marked, Ordering::AcqRel);
    wake(state);
    let done = async { passed.wait_for(|began| *began >= marked).await.is_ok() };
    tokio::time::timeout(MARK_WAIT, done)
        .await
        .unwrap_or_default()
}

struct Asked<'a> {
    state: &'a AppState,
    ask: AskId,
}

impl Drop for Asked<'_> {
    fn drop(&mut self) {
        self.state.voice.withdraw_ask(self.ask);
    }
}

pub async fn ask(
    state: &AppState,
    payer: UserId,
    topic: Topic,
    claim: Option<ClaimId>,
    until: Instant,
) -> AppResult<Answer> {
    if READING.try_with(|()| ()).is_ok() {
        tracing::error!("the reading of the voice rights cannot ask itself a question");
        return Err(AppError::VoiceRightsUnreadable);
    }
    let (ask, answer) = state.voice.ask(payer, topic, claim)?;
    let _asked = Asked { state, ask };
    wake(state);
    Ok(tokio::time::timeout_at(until.into(), answer)
        .await
        .ok()
        .and_then(Result::ok)
        .unwrap_or(Answer::Unreadable))
}

pub struct Line {
    state: AppState,
    id: LineId,
    pulse: watch::Receiver<Pulse>,
    farewell: Option<Instant>,
}

impl Line {
    pub fn open(state: &AppState, want: Want) -> Self {
        let (id, pulse) = state.voice.open_line(want);
        wake(state);
        Self {
            state: state.clone(),
            id,
            pulse,
            farewell: None,
        }
    }

    pub fn ask_again(&self) {
        self.state.voice.request_line(self.id);
        wake(&self.state);
    }

    pub async fn turned(&mut self) -> Pulse {
        loop {
            let farewell = self.farewell;
            let over = async {
                match farewell {
                    Some(at) => tokio::time::sleep_until(at.into()).await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                biased;
                heard = self.pulse.changed() => {
                    if heard.is_err() {
                        return std::future::pending().await;
                    }
                    let pulse = *self.pulse.borrow_and_update();
                    if pulse != Pulse::Unreadable {
                        self.farewell = None;
                        return pulse;
                    }
                    self.farewell = Some(Instant::now() + FAREWELL);
                }
                () = over => {
                    self.farewell = None;
                    return Pulse::Unreadable;
                }
            }
        }
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        self.state.voice.close_line(self.id);
    }
}

async fn keep_reading(state: AppState) {
    let rounds = &state.rights.rounds;
    loop {
        let reader = tokio::spawn(READING.scope((), read_in_rounds(state.clone())));
        *opened(&rounds.reader) = Some(reader.abort_handle());
        match reader.await {
            Ok(()) => {
                rounds.running.store(false, Ordering::Release);
                let idle = rounds.next(&state, Instant::now()).is_none();
                if idle || rounds.running.swap(true, Ordering::AcqRel) {
                    return;
                }
            }
            Err(error) => {
                tracing::error!(
                    panicked = error.is_panic(),
                    "the reading of the voice rights stopped, it starts again"
                );
                tokio::time::sleep(FAILED_PAUSE).await;
            }
        }
    }
}

async fn read_in_rounds(state: AppState) {
    let rounds = &state.rights.rounds;
    let mut suspects = Suspects::default();
    let mut rested = Instant::now();
    loop {
        let now = Instant::now();
        let Some(at) = rounds.next(&state, now) else {
            return;
        };
        let at = at.max(rested);
        if at > now {
            tokio::select! {
                () = tokio::time::sleep_until(at.into()) => {}
                () = state.voice.reader_called() => {}
            }
            continue;
        }
        if opened(&rounds.swept).elapsed() >= LATE_SWEEP {
            state.voice.mark_everything();
            *opened(&rounds.swept) = Instant::now();
        }
        let read = one_round(&state, &mut suspects).await;
        rested = Instant::now() + if read { ROUND_PAUSE } else { FAILED_PAUSE };
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Scope {
    Alone,
    Guild(GuildId),
    Call(ChannelId),
}

type Part = (Scope, UserId);

fn part_of(want: &Want) -> Part {
    let scope = match want {
        Want::Seat(_, place) => place
            .guild_id
            .map_or(Scope::Call(place.channel_id), Scope::Guild),
        Want::Sight(sight) => Scope::Guild(sight.guild_id),
        Want::Session(..) | Want::Bot(..) => Scope::Alone,
    };
    (scope, want.user_id())
}

#[derive(Clone, Copy, Debug)]
struct Span {
    from: Option<Part>,
    to: Option<Part>,
    read: Instant,
}

impl Span {
    fn holds(&self, part: Part) -> bool {
        self.from.is_none_or(|from| part >= from) && self.to.is_none_or(|to| part < to)
    }
}

#[derive(Default)]
struct Suspects {
    spans: VecDeque<Span>,
    failures: u32,
}

enum Failure {
    Everywhere,
    Somewhere,
}

fn failure_of(error: &sqlx::Error) -> Failure {
    let busy = |code: &str| {
        let primary = code.parse::<u32>().map_or(0, |code| code & 0xff);
        [5, 6, 7, 14].contains(&primary)
    };
    match error {
        sqlx::Error::PoolTimedOut | sqlx::Error::PoolClosed | sqlx::Error::WorkerCrashed => {
            Failure::Everywhere
        }
        sqlx::Error::Database(error) if error.code().is_some_and(|code| busy(&code)) => {
            Failure::Everywhere
        }
        _ => Failure::Somewhere,
    }
}

async fn read(state: &AppState, wanted: Wanted) -> Result<Loaded, Failure> {
    let pool = state.db.rights.clone();
    let pace = opened(&state.rights.rounds.pace).clone();
    let mut reading = tokio::spawn(async move { load(&pool, &wanted, pace.as_ref()).await });
    match tokio::time::timeout(ROUND_LIMIT, &mut reading).await {
        Ok(Ok(Ok(loaded))) => Ok(loaded),
        Ok(Ok(Err(error))) => {
            tracing::debug!(%error, "voice rights not read");
            Err(failure_of(&error))
        }
        Ok(Err(_)) => Err(Failure::Somewhere),
        Err(_) => {
            reading.abort();
            Err(Failure::Everywhere)
        }
    }
}

async fn is_sound(state: &AppState) -> bool {
    read(state, Wanted::default())
        .await
        .is_ok_and(|loaded| loaded.broken.is_none())
}

fn wanted_by(subjects: &[(Key, Want)]) -> Wanted {
    let mut wanted = Wanted::default();
    for (_, want) in subjects {
        want.add_to(&mut wanted);
    }
    wanted
}

fn conclude(state: &AppState, round: Round, facts: Option<&Facts>) {
    let now = i64::try_from(unix_now_secs()).unwrap_or(i64::MAX);
    let verdicts = round
        .subjects
        .iter()
        .map(|(_, want)| facts.map_or(Verdict::Unreadable, |facts| decide(facts, want, now)))
        .collect();
    if facts.is_some() {
        follow_boards(state, &round.subjects);
    }
    let patience = state.rights.patience();
    let conclusion = state
        .voice
        .conclude_round(round, verdicts, Instant::now(), patience);
    carry_out(state, conclusion);
}

fn follow_boards(state: &AppState, subjects: &[(Key, Want)]) {
    let drawing: Vec<Sight> = subjects
        .iter()
        .filter_map(|(_, want)| match want {
            Want::Sight(sight) if !sight.connects => Some(*sight),
            _ => None,
        })
        .filter(|sight| state.whiteboards.shows(sight.channel_id, sight.user_id))
        .collect();
    if drawing.is_empty() {
        return;
    }
    let state = state.clone();
    tokio::spawn(async move {
        for sight in drawing {
            let Sight {
                channel_id,
                user_id,
                ..
            } = sight;
            crate::api::whiteboard::follow_rights(&state, channel_id, user_id).await;
        }
    });
}

fn carry_out(state: &AppState, conclusion: Conclusion) {
    let ended = conclusion.ended.len();
    for (user_id, before, after) in &conclusion.changed {
        voice_rights::reduce(state, *user_id, before, after);
    }
    for ending in &conclusion.ended {
        let lost = [VoiceRight::Connect];
        let status = VoiceRightsStatus::Ended;
        voice_rights::tell(state, ending.user_id, &ending.seat, status, &lost);
        voice_state::depart(state, ending.user_id, &ending.seat, true);
    }
    if ended > 0 {
        tracing::info!(
            seats = ended,
            "voice seats ended: the right to be there was withdrawn"
        );
    }
    for sight in &conclusion.astray {
        turn_away(state, sight);
    }
    opened(&state.rights.rounds.story).ended += conclusion.withdrawn;
    voice_state::settle_vacated(state);
    for (reply, answer) in conclusion.replies {
        let _ = reply.send(answer);
    }
}

fn turn_away(state: &AppState, sight: &Sight) {
    if !sight.connects && state.whiteboards.shows(sight.channel_id, sight.user_id) {
        whiteboard::evict(state, sight.channel_id, sight.user_id);
    }
    activities::evict(state, sight.channel_id, sight.user_id);
}

async fn read_and_conclude(state: &AppState, round: Round) -> Result<(), (Failure, Round)> {
    let Loaded { facts, broken } = match read(state, wanted_by(&round.subjects)).await {
        Ok(loaded) => loaded,
        Err(failure) => return Err((failure, round)),
    };
    let Some(error) = broken else {
        conclude(state, round, Some(&facts));
        if state.rights.land() {
            state.voice.forget_delays();
        }
        return Ok(());
    };
    tracing::debug!(%error, "a part of the voice rights not read");
    let now = i64::try_from(unix_now_secs()).unwrap_or(i64::MAX);
    let began = round.began;
    let (unread, known): (Vec<_>, Vec<_>) = round
        .subjects
        .into_iter()
        .partition(|(_, want)| matches!(decide(&facts, want, now), Verdict::Unreadable));
    let known = Round {
        began,
        subjects: known,
    };
    conclude(state, known, Some(&facts));
    if unread.is_empty() {
        return Ok(());
    }
    let unread = Round {
        began,
        subjects: unread,
    };
    Err((failure_of(&error), unread))
}

impl Suspects {
    fn hold(&self, want: &Want) -> bool {
        let part = part_of(want);
        self.spans.iter().any(|span| span.holds(part))
    }

    fn split(&mut self, span: Span, subjects: &[(Key, Want)]) -> bool {
        let mut parts: Vec<Part> = subjects.iter().map(|(_, want)| part_of(want)).collect();
        parts.sort_unstable();
        parts.dedup();
        let middle = (parts.len() > 1).then(|| parts[parts.len() / 2]);
        let read = Instant::now();
        match middle {
            Some(middle) => {
                self.spans.push_back(Span {
                    to: Some(middle),
                    read,
                    ..span
                });
                self.spans.push_back(Span {
                    from: Some(middle),
                    read,
                    ..span
                });
                true
            }
            None => {
                self.spans.push_back(Span { read, ..span });
                false
            }
        }
    }

    async fn read_apart(&mut self, state: &AppState, mut subjects: Vec<(Key, Want)>) -> bool {
        let started = Instant::now();
        self.spans.retain(|span| span.read.elapsed() < SPAN_KEPT);
        let mut left = self.spans.len();
        while left > 0 && !subjects.is_empty() {
            left -= 1;
            let Some(mut span) = self.spans.pop_front() else {
                break;
            };
            let slice: Vec<(Key, Want)> = subjects
                .extract_if(.., |(_, want)| span.holds(part_of(want)))
                .collect();
            if slice.is_empty() {
                self.spans.push_back(span);
                continue;
            }
            span.read = Instant::now();
            match read_and_conclude(state, state.voice.begin_slice(slice)).await {
                Ok(()) => {}
                Err((Failure::Everywhere, round)) => {
                    self.spans.push_back(span);
                    conclude(state, round, None);
                    return false;
                }
                Err((Failure::Somewhere, round)) => {
                    if self.split(span, &round.subjects) {
                        left += 2;
                        subjects.extend(round.subjects);
                    } else {
                        conclude(state, round, None);
                    }
                }
            }
            if started.elapsed() >= SPAN_LIMIT {
                break;
            }
        }
        true
    }

    async fn after_a_failure(&mut self, state: &AppState, failure: Failure, round: Round) -> bool {
        self.failures += 1;
        let local = matches!(failure, Failure::Somewhere) && self.failures > 1;
        if !local || !is_sound(state).await {
            if matches!(failure, Failure::Everywhere) {
                self.failures = 0;
            }
            state.rights.miss(Instant::now());
            conclude(state, round, None);
            return false;
        }
        self.failures = 0;
        let whole = Span {
            from: None,
            to: None,
            read: Instant::now(),
        };
        self.spans.clear();
        self.split(whole, &round.subjects);
        tracing::warn!("a part of the voice rights cannot be read: it is read apart from the rest");
        self.read_apart(state, round.subjects).await
    }
}

async fn one_round(state: &AppState, suspects: &mut Suspects) -> bool {
    let rounds = &state.rights.rounds;
    rounds.counted.fetch_add(1, Ordering::Relaxed);
    state.voice.sights_are_listed();
    let mut sights = state.whiteboards.sights();
    sights.extend(state.activities.sights());
    let mut round = state.voice.begin_round(Instant::now(), &sights);
    let began = round.began;
    let mut read = true;
    if !round.subjects.is_empty() {
        let (apart, clear): (Vec<_>, Vec<_>) = round
            .subjects
            .into_iter()
            .partition(|(_, want)| suspects.hold(want));
        round.subjects = clear;
        if !round.subjects.is_empty() {
            read = match read_and_conclude(state, round).await {
                Ok(()) => {
                    suspects.failures = 0;
                    true
                }
                Err((failure, round)) => suspects.after_a_failure(state, failure, round).await,
            };
        }
        if read && !apart.is_empty() {
            suspects.read_apart(state, apart).await;
        }
    }
    follow_up(state);
    rounds.passed.send_if_modified(|passed| {
        *passed = began.max(*passed);
        true
    });
    read
}

fn follow_up(state: &AppState) {
    let now = Instant::now();
    let patience = state.rights.patience();
    let outage = state.rights.out_of_reach();
    tell_the_outage(state, now);
    let overdue = state.voice.suspend_overdue(now, patience, outage);
    voice_rights::suspended(state, &overdue);
    for sight in state.voice.overlook_late_sights(now, patience, outage) {
        turn_away(state, &sight);
    }
    state.voice.warn_late_lines(now, patience, outage);
    let untold = state.voice.count_untold();
    if untold > 0 {
        let mut story = opened(&state.rights.rounds.story);
        let first = story.suspended == 0;
        story.suspended += untold;
        let since = *story.since.get_or_insert(now);
        drop(story);
        if first {
            tracing::warn!(
                seats = untold,
                late = state.voice.late_seats(),
                seconds = now.saturating_duration_since(since).as_secs(),
                "voice suspended: the rights could not be read for too long, the places are kept"
            );
        }
    }
    invite_back(state);
    tell_the_return(state);
}

fn tell_the_outage(state: &AppState, now: Instant) {
    let late = state.voice.late_seats();
    let mut story = opened(&state.rights.rounds.story);
    if story.since.is_some() || late == 0 || state.rights.readable() {
        return;
    }
    story.since = Some(now);
    drop(story);
    tracing::warn!(
        seats = late,
        "voice rights cannot be read: the seats keep what was confirmed and are read again"
    );
}

fn tell_the_return(state: &AppState) {
    if !state.rights.readable() || state.voice.returns_unread() {
        return;
    }
    let mut story = opened(&state.rights.rounds.story);
    let Some(since) = story.since else {
        return;
    };
    let over = state.voice.late_seats() == 0;
    let told = std::mem::take(&mut *story);
    if !over {
        story.since = Some(since);
    }
    drop(story);
    let seconds = since.elapsed().as_secs();
    if told.suspended > 0 {
        tracing::info!(
            suspended = told.suspended,
            invited = told.invited,
            ended = told.ended,
            seconds,
            "voice rights can be read again: the suspended places may come back"
        );
    }
    if over {
        tracing::info!(seconds, "every voice seat was read again");
    }
}

struct Usher(AppState);

impl Drop for Usher {
    fn drop(&mut self) {
        let ushering = &self.0.rights.rounds.ushering;
        ushering.store(false, Ordering::Release);
    }
}

fn invite_back(state: &AppState) {
    let ushering = &state.rights.rounds.ushering;
    if !state.voice.has_invitations() || ushering.swap(true, Ordering::AcqRel) {
        return;
    }
    let usher = Usher(state.clone());
    tokio::spawn(async move {
        let state = &usher.0;
        loop {
            let invited = state
                .voice
                .next_invitations(Instant::now(), RETURNS_AT_ONCE);
            if invited.is_empty() {
                break;
            }
            opened(&state.rights.rounds.story).invited += invited.len();
            let returns = invited.iter().map(|(user_id, seat)| async move {
                if !seat.bot {
                    voice_rights::tell(state, *user_id, seat, VoiceRightsStatus::Ready, &[]);
                } else if state.bots.reaches(*user_id, seat.guild_id) {
                    bot_voice::bring_back(state, *user_id, seat).await;
                }
            });
            futures_util::future::join_all(returns).await;
            tell_the_return(state);
            tokio::time::sleep(RETURN_PAUSE).await;
        }
        let state = state.clone();
        drop(usher);
        invite_back(&state);
    });
}
