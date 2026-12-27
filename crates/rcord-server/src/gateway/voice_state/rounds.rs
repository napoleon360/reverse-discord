use super::{
    CallSeat, ClaimId, End, Evicted, Held, Occupation, Patience, Seat, SeatRights, StageRole,
    Table, VoiceRegistry, VoiceState, INVITATIONS,
};
use crate::error::AppError;
use crate::gateway::voice_verdict::{Place, Refusal, Sight, Verdict, Want};
use rcord_db::repos::voice::Moderation;
use rcord_proto::ids::{ChannelId, GuildId, UserId};
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, watch};

pub const EXTRAS_PER_ROUND: usize = 300;
pub const ASKS_PER_PERSON: usize = 8;
const ASK_MISSES: u32 = 2;
const RETRY_FIRST: Duration = Duration::from_millis(250);
const RETRY_SLOWEST: Duration = Duration::from_secs(10);
pub(super) const RETURN_WINDOW: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Guild(GuildId),
    Member(UserId, ChannelId),
    MemberOf(UserId, GuildId),
    Person(UserId),
    Room(ChannelId),
    Calls(UserId, UserId),
}

impl Mark {
    fn concerns(self, user_id: UserId, guild: Option<GuildId>, channel: Option<ChannelId>) -> bool {
        let calls = guild.is_none() && channel.is_some();
        match self {
            Self::Guild(guild_id) => guild == Some(guild_id),
            Self::Member(member, channel_id) => member == user_id && channel == Some(channel_id),
            Self::MemberOf(member, guild_id) => member == user_id && guild == Some(guild_id),
            Self::Person(member) => member == user_id,
            Self::Room(channel_id) => channel == Some(channel_id),
            Self::Calls(left, right) => calls && (user_id == left || user_id == right),
        }
    }

    fn concerns_want(self, want: &Want) -> bool {
        let (guild, channel) = match want {
            Want::Seat(_, place) => (place.guild_id, Some(place.channel_id)),
            Want::Sight(sight) => (Some(sight.guild_id), Some(sight.channel_id)),
            Want::Session(..) | Want::Bot(..) => (None, None),
        };
        self.concerns(want.user_id(), guild, channel)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AskId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LineId(u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Place(Occupation),
    Ask(AskId),
    Line(LineId),
    Sight(Sight),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pulse {
    Alive,
    Revoked,
    Unreadable,
}

#[derive(Clone, Debug)]
pub enum Topic {
    Rights(Want),
    Standing(Occupation),
}

#[derive(Clone, Debug)]
pub enum Answer {
    Granted(u64, Box<SeatRights>),
    Stands(VoiceState),
    Refused(Refusal),
    Unreadable,
}

pub struct Round {
    pub began: u64,
    pub subjects: Vec<(Key, Want)>,
}

pub struct Ending {
    pub user_id: UserId,
    pub seat: VoiceState,
    pub refusal: Refusal,
}

#[derive(Default)]
pub struct Conclusion {
    pub replies: Vec<(oneshot::Sender<Answer>, Answer)>,
    pub changed: Vec<(UserId, VoiceState, VoiceState)>,
    pub ended: Vec<Ending>,
    pub withdrawn: usize,
    pub astray: Vec<Sight>,
}

type Found = Result<Box<SeatRights>, Refusal>;

#[derive(Clone)]
pub(super) struct Review {
    pub floor: u64,
    pub read: u64,
    pub tried: u64,
    pub asked: u64,
    pub due: bool,
    pub vouched: Instant,
    pub failures: u32,
    pub failed_at: Option<Instant>,
    earlier: Option<Found>,
    misses: u32,
    retry_at: Option<Instant>,
}

impl Default for Review {
    fn default() -> Self {
        Self {
            floor: 0,
            read: 0,
            tried: 0,
            asked: 0,
            due: false,
            vouched: Instant::now(),
            failures: 0,
            failed_at: None,
            earlier: None,
            misses: 0,
            retry_at: None,
        }
    }
}

enum Judged {
    Outdated,
    Whole(Found),
    Once,
    Twice(Found),
}

impl Review {
    pub fn confirmed(began: u64, floor: u64) -> Self {
        Self {
            floor,
            read: began,
            tried: began,
            ..Self::default()
        }
    }

    pub fn still_asked(mut self, earlier: Option<&Self>) -> Self {
        if let Some(earlier) = earlier.filter(|earlier| earlier.due && earlier.asked > self.read) {
            self.asked = earlier.asked;
            self.due = true;
        }
        self
    }

    fn wanted(at: u64) -> Self {
        Self {
            floor: at,
            asked: at,
            due: true,
            ..Self::default()
        }
    }

    fn raise(&mut self, floor: u64) {
        self.floor = floor;
        self.asked = floor;
        self.due = true;
        self.retry_at = None;
    }

    pub fn request(&mut self, at: u64) {
        self.asked = at;
        self.due = true;
    }

    fn ready(&self, now: Instant) -> bool {
        self.due && self.retry_at.is_none_or(|at| at <= now)
    }

    fn position(&self) -> u64 {
        self.asked.max(self.tried)
    }

    fn miss(&mut self, now: Instant, patience: Patience) {
        let spaced = self
            .failed_at
            .is_none_or(|last| now.saturating_duration_since(last) >= patience.spacing);
        if spaced {
            self.failures = self.failures.saturating_add(1);
            self.failed_at = Some(now);
        }
        let slowest = patience.spacing.clamp(RETRY_FIRST, RETRY_SLOWEST);
        let pause = RETRY_FIRST.saturating_mul(1 << self.misses.min(8));
        self.misses = self.misses.saturating_add(1);
        self.due = true;
        self.retry_at = Some(now + pause.min(slowest));
    }

    pub fn overdue(&self, now: Instant, patience: Patience, outage: bool) -> bool {
        self.due
            && now.saturating_duration_since(self.vouched) >= patience.limit
            && (outage || self.failures >= patience.failures)
    }

    fn vouch(&mut self, now: Instant) {
        self.vouched = now;
        self.failures = 0;
        self.failed_at = None;
    }

    fn judge(&mut self, began: u64, found: Found) -> Judged {
        if self.read > began {
            return Judged::Outdated;
        }
        self.misses = 0;
        self.retry_at = None;
        if self.floor <= began {
            self.read = began;
            self.due = self.asked > began;
            self.earlier = None;
            return Judged::Whole(found);
        }
        match self.earlier.replace(found.clone()) {
            None => Judged::Once,
            Some(earlier) => Judged::Twice(seen_by_either(found, earlier)),
        }
    }

    fn latest_takes_nothing_from(&self, seat: &VoiceState) -> bool {
        match &self.earlier {
            None => true,
            Some(Ok(rights)) => !rights.takes_from(seat),
            Some(Err(_)) => false,
        }
    }
}

fn seen_by_either(latest: Found, earlier: Found) -> Found {
    match (latest, earlier) {
        (Ok(latest), Ok(earlier)) => Ok(Box::new(latest.or(&earlier))),
        (Ok(seen), Err(_)) | (Err(_), Ok(seen)) => Ok(seen),
        (Err(refusal), Err(_)) => Err(refusal),
    }
}

impl SeatRights {
    pub fn or(&self, other: &Self) -> Self {
        let speaks = |rights: &Self| rights.stage == Some(StageRole::Speaker);
        let call = match (&self.call, &other.call) {
            (Some(call), Some(earlier)) => {
                let mut recipients = call.recipients.clone();
                let known = |member: &UserId| call.recipients.contains(member);
                recipients.extend(earlier.recipients.iter().filter(|member| !known(member)));
                Some(CallSeat {
                    recipients,
                    ..call.clone()
                })
            }
            _ => self.call.clone(),
        };
        Self {
            moderation: Moderation {
                server_mute: self.moderation.server_mute && other.moderation.server_mute,
                server_deaf: self.moderation.server_deaf && other.moderation.server_deaf,
            },
            speak_denied: self.speak_denied && other.speak_denied,
            stream: self.stream || other.stream,
            priority: self.priority || other.priority,
            stage: if speaks(other) {
                other.stage
            } else {
                self.stage
            },
            limit: self.limit,
            generator: self.generator,
            encrypted: self.encrypted,
            call,
        }
    }

    pub(super) fn only_taking_from(&self, seat: &VoiceState) -> Self {
        Self {
            moderation: Moderation {
                server_mute: self.moderation.server_mute || seat.server_mute,
                server_deaf: self.moderation.server_deaf || seat.server_deaf,
            },
            speak_denied: self.speak_denied || seat.speak_denied,
            stream: self.stream && seat.may_stream,
            priority: self.priority && seat.may_prioritize,
            stage: self.stage.filter(|_| seat.may_present),
            limit: self.limit,
            generator: self.generator,
            encrypted: self.encrypted,
            call: self.call.clone(),
        }
    }

    pub(super) fn takes_from(&self, seat: &VoiceState) -> bool {
        let mut left = *seat;
        left.confirm(&self.only_taking_from(seat));
        left != *seat
    }
}

pub(super) struct Ask {
    payer: UserId,
    topic: Topic,
    claim: Option<ClaimId>,
    review: Review,
    reply: oneshot::Sender<Answer>,
}

pub(super) struct Line {
    want: Want,
    review: Review,
    pulse: watch::Sender<Pulse>,
}

impl Held {
    pub(super) fn expired(&self, now: Instant) -> bool {
        self.invited
            .is_some_and(|at| now.saturating_duration_since(at) >= RETURN_WINDOW)
    }
}

#[derive(Clone, Copy)]
enum Status {
    Seated(Seat),
    Held(Seat),
    Ticket,
}

struct Reader {
    began: u64,
    now: Instant,
    patience: Patience,
}

impl Table {
    pub(super) fn mark(&mut self, mark: Mark) -> u64 {
        let floor = self.tick();
        let concerned: Vec<Occupation> = self
            .every_place()
            .filter(|(user_id, place, _)| {
                mark.concerns(*user_id, place.guild_id, Some(place.channel_id))
            })
            .map(|(_, place, _)| place.occupation)
            .collect();
        for occupation in concerned {
            self.reviews.entry(occupation).or_default().raise(floor);
        }
        for claim in self.claims.values_mut() {
            let target = claim.target;
            if mark.concerns(
                claim.seat.user_id,
                target.guild_id(),
                Some(target.channel_id()),
            ) {
                claim.floor = floor;
            }
        }
        for ask in self.asks.values_mut() {
            if matches!(&ask.topic, Topic::Rights(want) if mark.concerns_want(want)) {
                ask.review.raise(floor);
            }
        }
        for line in self.lines.values_mut() {
            if mark.concerns_want(&line.want) {
                line.review.raise(floor);
            }
        }
        for (sight, review) in &mut self.sights {
            if mark.concerns_want(&Want::Sight(*sight)) {
                review.raise(floor);
            }
        }
        floor
    }

    fn every_place(&self) -> impl Iterator<Item = (UserId, &VoiceState, bool)> {
        let seated = self
            .states
            .iter()
            .map(|(seat, place)| (seat.user_id, place, true));
        let held = self
            .states
            .held()
            .iter()
            .map(|(seat, held)| (seat.user_id, &held.state, true));
        let tickets = self
            .states
            .tickets()
            .map(|(user_id, ticket)| (user_id, &ticket.place, false));
        seated.chain(held).chain(tickets)
    }

    fn status(&self, user_id: UserId, place: &Place, occupation: Occupation) -> Option<Status> {
        let seat = Seat::of(user_id, place.bot, place.guild_id);
        let here = |state: &VoiceState| state.occupation == occupation;
        if self.states.get(&seat).is_some_and(here) {
            return Some(Status::Seated(seat));
        }
        if self
            .states
            .held()
            .get(&seat)
            .is_some_and(|held| here(&held.state))
        {
            return Some(Status::Held(seat));
        }
        self.states
            .ticket(user_id)
            .is_some_and(|ticket| here(&ticket.place))
            .then_some(Status::Ticket)
    }

    fn forget_old_reviews(&mut self) {
        let known: HashSet<Occupation> = self
            .every_place()
            .map(|(_, place, _)| place.occupation)
            .collect();
        self.reviews
            .retain(|occupation, _| known.contains(occupation));
    }

    fn watch_sights(&mut self, sights: &[Sight]) {
        let known: HashSet<Sight> = sights.iter().copied().collect();
        self.sights.retain(|sight, _| known.contains(sight));
        let born = self.tick();
        for sight in known {
            self.sights
                .entry(sight)
                .or_insert_with(|| Review::wanted(born));
        }
    }

    fn subjects(&self, now: Instant) -> Vec<(Key, Want)> {
        let unread = Review::default();
        let review = |place: &VoiceState| self.reviews.get(&place.occupation).unwrap_or(&unread);
        let expired: HashSet<Occupation> = self
            .states
            .held()
            .values()
            .filter(|held| held.expired(now))
            .map(|held| held.state.occupation)
            .collect();
        let mut subjects = Vec::new();
        let mut extras: Vec<(UserId, u64, Key, Want)> = Vec::new();
        for (user_id, place, first) in self.every_place() {
            let review = review(place);
            if !review.ready(now) && !expired.contains(&place.occupation) {
                continue;
            }
            let key = Key::Place(place.occupation);
            let want = Want::Seat(user_id, Place::of(place));
            if first {
                subjects.push((key, want));
            } else {
                extras.push((user_id, review.position(), key, want));
            }
        }
        for (line_id, line) in &self.lines {
            if line.review.ready(now) {
                subjects.push((Key::Line(*line_id), line.want.clone()));
            }
        }
        for (ask_id, ask) in &self.asks {
            if let (Topic::Rights(want), true) = (&ask.topic, ask.review.ready(now)) {
                let position = ask.review.position();
                extras.push((ask.payer, position, Key::Ask(*ask_id), want.clone()));
            }
        }
        for (sight, review) in &self.sights {
            if review.ready(now) {
                let key = Key::Sight(*sight);
                extras.push((sight.user_id, review.position(), key, Want::Sight(*sight)));
            }
        }
        subjects.extend(in_turn(extras));
        subjects
    }

    fn review_of(&mut self, key: &Key) -> Option<&mut Review> {
        match key {
            Key::Place(occupation) => Some(self.reviews.entry(*occupation).or_default()),
            Key::Ask(ask_id) => self.asks.get_mut(ask_id).map(|ask| &mut ask.review),
            Key::Line(line_id) => self.lines.get_mut(line_id).map(|line| &mut line.review),
            Key::Sight(sight) => self.sights.get_mut(sight),
        }
    }

    fn conclude_place(
        &mut self,
        reader: &Reader,
        (user_id, place, occupation): (UserId, Place, Occupation),
        verdict: Verdict,
        out: &mut Conclusion,
    ) {
        let Some(status) = self.status(user_id, &place, occupation) else {
            return;
        };
        let review = self.reviews.entry(occupation).or_default();
        let Some(found) = found_in(verdict) else {
            review.miss(reader.now, reader.patience);
            if let Status::Held(seat) = status {
                if let Some(held) = self.states.held_of(seat) {
                    if held.expired(reader.now) {
                        held.invited = None;
                        held.unanswered = 0;
                    }
                }
            }
            return;
        };
        let welcome = found.is_ok();
        let judged = review.judge(reader.began, found);
        match (status, judged) {
            (_, Judged::Outdated) => {}
            (Status::Seated(_), Judged::Whole(Err(refusal)) | Judged::Twice(Err(refusal))) => {
                if let Some(seat) = self.end_occupation(End::Over, user_id, occupation) {
                    out.ended.push(Ending {
                        user_id,
                        seat,
                        refusal,
                    });
                }
            }
            (Status::Held(_), Judged::Whole(Err(_)) | Judged::Twice(Err(_))) => {
                self.end_occupation(End::Withdrawn, user_id, occupation);
                out.withdrawn += 1;
            }
            (Status::Ticket, Judged::Whole(Err(_)) | Judged::Twice(Err(_))) => {
                self.states.close(user_id, &self.rooms);
            }
            (Status::Seated(seat), judged) => {
                self.conclude_seat(reader, user_id, seat, judged, out);
            }
            (Status::Held(seat), _) if welcome => self.expect_back(reader.now, user_id, seat),
            (Status::Held(_) | Status::Ticket, _) => {}
        }
    }

    fn conclude_seat(
        &mut self,
        reader: &Reader,
        user_id: UserId,
        seat: Seat,
        judged: Judged,
        out: &mut Conclusion,
    ) {
        let Some(state) = self.states.get_mut(&seat) else {
            return;
        };
        let before = *state;
        let seen = match judged {
            Judged::Whole(Ok(rights)) => {
                state.confirm(&rights);
                Some(rights)
            }
            Judged::Twice(Ok(rights)) => {
                state.confirm(&rights.only_taking_from(&before));
                Some(rights)
            }
            _ => None,
        };
        let after = *state;
        if let Some(review) = self.reviews.get_mut(&after.occupation) {
            if review.latest_takes_nothing_from(&after) {
                review.vouch(reader.now);
            }
        }
        if let (Some(dm_id), Some(call)) = (after.dm_id(), seen.and_then(|rights| rights.call)) {
            self.keep_recipients(dm_id, &call.recipients);
        }
        if !before.looks_like(&after) {
            out.changed.push((user_id, before, after));
        }
    }

    fn expect_back(&mut self, now: Instant, user_id: UserId, seat: Seat) {
        let Some(held) = self.states.held_of(seat) else {
            return;
        };
        if held.expired(now) {
            held.invited = None;
            held.unanswered += 1;
            if held.unanswered >= INVITATIONS {
                let occupation = held.state.occupation;
                self.end_occupation(End::Cut, user_id, occupation);
                return;
            }
        }
        if held.invited.is_none() {
            held.queued = true;
        }
    }

    fn conclude_ask(
        &mut self,
        reader: &Reader,
        ask_id: AskId,
        verdict: Verdict,
        out: &mut Conclusion,
    ) {
        let Some(ask) = self.asks.get_mut(&ask_id) else {
            return;
        };
        let answer = if ask
            .claim
            .is_some_and(|claim| !self.claims.contains_key(&claim))
        {
            Some(Answer::Refused(Refusal::Left))
        } else if let Some(found) = found_in(verdict) {
            match ask.review.judge(reader.began, found) {
                Judged::Whole(Ok(rights)) => Some(Answer::Granted(reader.began, rights)),
                Judged::Whole(Err(refusal)) | Judged::Twice(Err(refusal)) => {
                    Some(Answer::Refused(refusal))
                }
                Judged::Outdated | Judged::Once | Judged::Twice(Ok(_)) => None,
            }
        } else {
            ask.review.miss(reader.now, reader.patience);
            (ask.review.misses >= ASK_MISSES).then_some(Answer::Unreadable)
        };
        if let Some(answer) = answer {
            self.answer(ask_id, answer, out);
        }
    }

    fn answer(&mut self, ask_id: AskId, answer: Answer, out: &mut Conclusion) {
        if let Some(ask) = self.asks.remove(&ask_id) {
            out.replies.push((ask.reply, answer));
        }
    }

    fn conclude_line(&mut self, reader: &Reader, line_id: LineId, verdict: Verdict) {
        let Some(line) = self.lines.get_mut(&line_id) else {
            return;
        };
        let Some(found) = found_in(verdict) else {
            line.review.miss(reader.now, reader.patience);
            return;
        };
        let alive = found.is_ok();
        let pulse = match line.review.judge(reader.began, found) {
            Judged::Outdated => return,
            Judged::Whole(Err(_)) | Judged::Twice(Err(_)) => {
                line.review.due = false;
                Pulse::Revoked
            }
            _ if alive => {
                line.review.vouch(reader.now);
                Pulse::Alive
            }
            _ => return,
        };
        line.beat(pulse);
    }

    fn conclude_sight(
        &mut self,
        reader: &Reader,
        sight: Sight,
        verdict: Verdict,
        out: &mut Conclusion,
    ) {
        let Some(review) = self.sights.get_mut(&sight) else {
            return;
        };
        let gone = if let Some(found) = found_in(verdict) {
            let welcome = found.is_ok();
            let judged = review.judge(reader.began, found);
            if welcome {
                review.vouch(reader.now);
            }
            matches!(judged, Judged::Whole(Err(_)) | Judged::Twice(Err(_)))
        } else {
            review.miss(reader.now, reader.patience);
            false
        };
        if gone {
            self.sights.remove(&sight);
            out.astray.push(sight);
        }
    }

    fn answer_standings(
        &mut self,
        reader: &Reader,
        missed: &HashSet<Occupation>,
        out: &mut Conclusion,
    ) {
        let asked: Vec<(AskId, Occupation, u64)> = self
            .asks
            .iter()
            .filter_map(|(ask_id, ask)| match ask.topic {
                Topic::Standing(occupation) => Some((*ask_id, occupation, ask.review.floor)),
                Topic::Rights(_) => None,
            })
            .collect();
        for (ask_id, occupation, floor) in asked {
            let seated = self
                .states
                .values()
                .find(|state| state.occupation == occupation)
                .copied();
            let Some(state) = seated else {
                let ended = out
                    .ended
                    .iter()
                    .find(|ending| ending.seat.occupation == occupation);
                let refusal = ended.map_or(Refusal::Left, |ending| ending.refusal);
                self.answer(ask_id, Answer::Refused(refusal), out);
                continue;
            };
            let read = self
                .reviews
                .get(&occupation)
                .map_or(0, |review| review.read);
            if read > floor {
                self.answer(ask_id, Answer::Stands(state), out);
            } else if missed.contains(&occupation) && floor < reader.began {
                let Some(ask) = self.asks.get_mut(&ask_id) else {
                    continue;
                };
                ask.review.miss(reader.now, reader.patience);
                if ask.review.misses >= ASK_MISSES {
                    self.answer(ask_id, Answer::Unreadable, out);
                }
            }
        }
    }
}

fn found_in(verdict: Verdict) -> Option<Found> {
    match verdict {
        Verdict::Granted(rights) => Some(Ok(rights)),
        Verdict::Refused(refusal) => Some(Err(refusal)),
        Verdict::Unreadable => None,
    }
}

fn in_turn(mut extras: Vec<(UserId, u64, Key, Want)>) -> Vec<(Key, Want)> {
    extras.sort_unstable_by_key(|(user_id, position, _, _)| (*position, *user_id));
    let mut served: HashMap<UserId, usize> = HashMap::new();
    let mut ranked: Vec<(usize, Key, Want)> = extras
        .into_iter()
        .map(|(user_id, _, key, want)| {
            let rank = served.entry(user_id).or_default();
            *rank += 1;
            (*rank, key, want)
        })
        .collect();
    ranked.sort_by_key(|(rank, _, _)| *rank);
    ranked.truncate(EXTRAS_PER_ROUND);
    ranked
        .into_iter()
        .map(|(_, key, want)| (key, want))
        .collect()
}

impl Line {
    fn beat(&self, pulse: Pulse) {
        self.pulse.send_if_modified(|known| {
            let turned = *known != pulse && *known != Pulse::Revoked;
            if turned {
                *known = pulse;
            }
            turned
        });
    }
}

impl VoiceRegistry {
    pub fn mark(&self, mark: Mark) -> u64 {
        self.mark_in(&mut self.table(), mark)
    }

    pub(super) fn mark_in(&self, table: &mut Table, mark: Mark) -> u64 {
        self.call_the_reader();
        table.mark(mark)
    }

    pub fn is_unwatched(&self) -> bool {
        let table = self.table();
        let places = table.every_place().next().is_none();
        places
            && table.lines.is_empty()
            && table.asks.is_empty()
            && table.sights.is_empty()
            && !table.unseen
    }

    pub fn late_seats(&self) -> usize {
        let table = self.table();
        let late = |place: &&VoiceState| {
            let review = table.reviews.get(&place.occupation);
            review.is_some_and(|review| review.due && review.misses > 0)
        };
        table.states.values().filter(late).count()
    }

    pub fn mark_everything(&self) -> u64 {
        let mut guard = self.table();
        let table = &mut *guard;
        let at = table.tick();
        let places: Vec<Occupation> = table
            .every_place()
            .map(|(_, place, _)| place.occupation)
            .collect();
        for occupation in places {
            table.reviews.entry(occupation).or_default().request(at);
        }
        let lines = table.lines.values_mut().map(|line| &mut line.review);
        for review in lines.chain(table.sights.values_mut()) {
            review.request(at);
        }
        table.unseen = true;
        at
    }

    pub fn expect_sights(&self) {
        self.table().unseen = true;
    }

    pub fn sights_are_listed(&self) {
        self.table().unseen = false;
    }

    pub fn begin_round(&self, now: Instant, sights: &[Sight]) -> Round {
        let mut guard = self.table();
        let table = &mut *guard;
        table.forget_old_reviews();
        table.watch_sights(sights);
        let subjects = table.subjects(now);
        Self::photograph(table, subjects)
    }

    pub fn begin_slice(&self, subjects: Vec<(Key, Want)>) -> Round {
        Self::photograph(&mut self.table(), subjects)
    }

    fn photograph(table: &mut Table, subjects: Vec<(Key, Want)>) -> Round {
        let began = table.tick();
        for (key, _) in &subjects {
            if let Some(review) = table.review_of(key) {
                review.tried = began;
            }
        }
        Round { began, subjects }
    }

    pub fn conclude_round(
        &self,
        round: Round,
        verdicts: Vec<Verdict>,
        now: Instant,
        patience: Patience,
    ) -> Conclusion {
        let reader = Reader {
            began: round.began,
            now,
            patience,
        };
        let mut out = Conclusion::default();
        let mut missed = HashSet::new();
        let mut guard = self.table();
        let table = &mut *guard;
        for ((key, want), verdict) in round.subjects.into_iter().zip(verdicts) {
            match (key, want) {
                (Key::Place(occupation), Want::Seat(user_id, place)) => {
                    if matches!(verdict, Verdict::Unreadable) {
                        missed.insert(occupation);
                    }
                    table.conclude_place(&reader, (user_id, place, occupation), verdict, &mut out);
                }
                (Key::Ask(ask_id), _) => table.conclude_ask(&reader, ask_id, verdict, &mut out),
                (Key::Line(line_id), _) => table.conclude_line(&reader, line_id, verdict),
                (Key::Sight(sight), _) => {
                    table.conclude_sight(&reader, sight, verdict, &mut out);
                }
                (Key::Place(_), _) => {}
            }
        }
        table.answer_standings(&reader, &missed, &mut out);
        out
    }

    pub fn overlook_late_sights(
        &self,
        now: Instant,
        patience: Patience,
        outage: bool,
    ) -> Vec<Sight> {
        let mut table = self.table();
        table
            .sights
            .extract_if(|_, review| review.overdue(now, patience, outage))
            .map(|(sight, _)| sight)
            .collect()
    }

    pub fn warn_late_lines(&self, now: Instant, patience: Patience, outage: bool) {
        let table = self.table();
        for line in table.lines.values() {
            if line.review.overdue(now, patience, outage) {
                line.beat(Pulse::Unreadable);
            }
        }
    }

    pub fn ask(
        &self,
        payer: UserId,
        topic: Topic,
        claim: Option<ClaimId>,
    ) -> Result<(AskId, oneshot::Receiver<Answer>), AppError> {
        let mut guard = self.table();
        let table = &mut *guard;
        let pending = table.asks.values().filter(|ask| ask.payer == payer).count();
        if pending >= ASKS_PER_PERSON {
            return Err(AppError::TooManyRequests);
        }
        let at = table.tick();
        if let Topic::Standing(occupation) = topic {
            let review = table.reviews.entry(occupation).or_default();
            review.request(at);
            review.retry_at = None;
        }
        let (reply, answer) = oneshot::channel();
        let ask = Ask {
            payer,
            topic,
            claim,
            review: Review::wanted(at),
            reply,
        };
        table.asks.insert(AskId(at), ask);
        Ok((AskId(at), answer))
    }

    pub fn withdraw_ask(&self, ask_id: AskId) {
        self.table().asks.remove(&ask_id);
    }

    pub fn open_line(&self, want: Want) -> (LineId, watch::Receiver<Pulse>) {
        let mut table = self.table();
        let at = table.tick();
        let (pulse, heard) = watch::channel(Pulse::Alive);
        let review = Review::wanted(at);
        table.lines.insert(
            LineId(at),
            Line {
                want,
                review,
                pulse,
            },
        );
        (LineId(at), heard)
    }

    pub fn request_line(&self, line_id: LineId) {
        let mut table = self.table();
        let at = table.tick();
        if let Some(line) = table.lines.get_mut(&line_id) {
            line.review.request(at);
            line.review.retry_at = None;
        }
    }

    pub fn close_line(&self, line_id: LineId) {
        self.table().lines.remove(&line_id);
    }

    pub fn asked(&self) -> usize {
        self.table().asks.len()
    }

    pub fn lines(&self) -> usize {
        self.table().lines.len()
    }

    pub fn next_invitations(&self, now: Instant, at_once: usize) -> Evicted {
        let mut table = self.table();
        let mut ready: Vec<Seat> = table
            .states
            .held()
            .iter()
            .filter(|(_, held)| held.queued)
            .map(|(seat, _)| *seat)
            .collect();
        ready.sort_unstable();
        ready.truncate(at_once);
        ready
            .into_iter()
            .filter_map(|seat| {
                let held = table.states.held_of(seat)?;
                held.queued = false;
                held.invited = Some(now);
                Some((seat.user_id, held.state))
            })
            .collect()
    }

    pub fn has_invitations(&self) -> bool {
        self.table().states.held().values().any(|held| held.queued)
    }

    pub fn returns_unread(&self) -> bool {
        self.table()
            .states
            .held()
            .values()
            .any(|held| held.invited.is_none())
    }

    pub fn next_reading(&self, now: Instant) -> Option<Instant> {
        let table = self.table();
        let places = table
            .every_place()
            .filter_map(|(_, place, _)| table.reviews.get(&place.occupation));
        let asks = table
            .asks
            .values()
            .filter(|ask| matches!(ask.topic, Topic::Rights(_)))
            .map(|ask| &ask.review);
        let lines = table.lines.values().map(|line| &line.review);
        let reviews = places.chain(asks).chain(lines).chain(table.sights.values());
        let due = reviews
            .filter(|review| review.due)
            .map(|review| review.retry_at.unwrap_or(now));
        let late = table
            .states
            .held()
            .values()
            .filter_map(|held| Some(held.invited? + RETURN_WINDOW));
        let unseen = table.unseen.then_some(now);
        due.chain(late).chain(unseen).min()
    }

    pub fn forget_delays(&self) {
        let mut guard = self.table();
        let table = &mut *guard;
        let places = table.reviews.values_mut();
        let asks = table.asks.values_mut().map(|ask| &mut ask.review);
        let lines = table.lines.values_mut().map(|line| &mut line.review);
        for review in places
            .chain(asks)
            .chain(lines)
            .chain(table.sights.values_mut())
        {
            review.retry_at = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gateway::voice_rights::RightsDesk;
    use rcord_proto::ids::SessionId;

    const ANNA: UserId = UserId::from_u64(1);
    const GUILD: GuildId = GuildId::from_u64(100);
    const DEVICE: SessionId = SessionId::from_u64(7);

    fn silent() -> SeatRights {
        SeatRights {
            speak_denied: true,
            stream: true,
            ..SeatRights::default()
        }
    }

    #[test]
    fn only_what_two_overtaken_readings_both_saw_lost_is_taken_away() {
        let hidden = SeatRights::default();
        let seen = |latest: &SeatRights, earlier: &SeatRights| {
            seen_by_either(Ok(Box::new(latest.clone())), Ok(Box::new(earlier.clone())))
                .map(|rights| (rights.speak_denied, rights.stream))
        };
        assert_eq!(seen(&silent(), &hidden), Ok((false, true)));
        assert_eq!(seen(&hidden, &silent()), Ok((false, true)));
        assert_eq!(seen(&silent(), &silent()), Ok((true, true)));
        let left = Err::<Box<SeatRights>, _>(Refusal::Unknown);
        for one in [
            seen_by_either(Ok(Box::new(silent())), left.clone()),
            seen_by_either(left.clone(), Ok(Box::new(silent()))),
        ] {
            assert!(one.is_ok_and(|rights| rights.speak_denied));
        }
        let latest = Err(Refusal::Forbidden);
        assert!(matches!(
            seen_by_either(latest, left),
            Err(Refusal::Forbidden)
        ));
    }

    struct Gateway {
        registry: VoiceRegistry,
        heard: watch::Receiver<Pulse>,
        patience: Patience,
        opened: Instant,
    }

    impl Gateway {
        fn open() -> Self {
            let registry = VoiceRegistry::default();
            let (_, heard) = registry.open_line(Want::Session(ANNA, DEVICE));
            let opened = Instant::now();
            Self {
                registry,
                heard,
                patience: RightsDesk::default().patience(),
                opened,
            }
        }

        fn reads(&self, after: Duration, verdict: &Verdict) -> Pulse {
            let now = self.opened + after;
            self.registry.mark_everything();
            self.registry.forget_delays();
            let round = self.registry.begin_round(now, &[]);
            assert_eq!(round.subjects.len(), 1);
            let verdicts = vec![verdict.clone()];
            self.registry
                .conclude_round(round, verdicts, now, self.patience);
            self.registry.warn_late_lines(now, self.patience, false);
            *self.heard.borrow()
        }
    }

    #[test]
    fn a_session_is_let_go_only_after_a_minute_and_a_half_and_three_failed_readings() {
        let missed = Verdict::Unreadable;
        let slow = Gateway::open();
        assert_eq!(slow.patience.limit, Duration::from_secs(90));
        assert_eq!(slow.patience.failures, 3);
        let late = slow.patience.limit * 10;
        let apart = slow.patience.spacing;
        assert_eq!(slow.reads(late, &missed), Pulse::Alive, "one late reading");
        assert_eq!(slow.reads(late + apart, &missed), Pulse::Alive);
        assert_eq!(slow.reads(late + apart * 2, &missed), Pulse::Unreadable);
        let quick = Gateway::open();
        for _ in 0..quick.patience.failures * 2 {
            let soon = quick.patience.limit / 2;
            assert_eq!(quick.reads(soon, &missed), Pulse::Alive, "one burst");
        }
        let limit = quick.patience.limit;
        assert_eq!(quick.reads(limit, &missed), Pulse::Alive, "two misses");
        assert_eq!(quick.reads(limit + apart, &missed), Pulse::Unreadable);
        let granted = Verdict::Granted(Box::default());
        assert_eq!(slow.reads(late + apart * 3, &granted), Pulse::Alive);
        let refused = Verdict::Refused(Refusal::Session);
        assert_eq!(slow.reads(late + apart * 4, &refused), Pulse::Revoked);
        assert_eq!(slow.reads(late + apart * 5, &granted), Pulse::Revoked);
    }

    #[test]
    fn an_outage_shorter_than_a_minute_lets_no_session_go() {
        let gateway = Gateway::open();
        let lost = Duration::from_secs(30);
        let mut now = lost;
        while gateway.reads(now, &Verdict::Unreadable) == Pulse::Alive {
            now += gateway.patience.spacing;
        }
        assert!(now - lost >= Duration::from_secs(60), "{:?}", now - lost);
        assert!(now < gateway.patience.limit + gateway.patience.spacing);
    }

    #[test]
    fn a_session_marked_while_it_is_read_is_closed_after_two_readings_and_not_one() {
        let gateway = Gateway::open();
        let now = Instant::now();
        let refused = || vec![Verdict::Refused(Refusal::Session)];
        for expected in [Pulse::Alive, Pulse::Revoked] {
            let round = gateway.registry.begin_round(now, &[]);
            gateway.registry.mark(Mark::Person(ANNA));
            gateway
                .registry
                .conclude_round(round, refused(), now, gateway.patience);
            assert_eq!(*gateway.heard.borrow(), expected);
        }
    }

    fn seat_of(user_id: UserId) -> Want {
        let place = Place {
            guild_id: Some(GUILD),
            channel_id: ChannelId::from_u64(10),
            session: None,
            bot: false,
        };
        Want::Seat(user_id, place)
    }

    #[test]
    fn a_question_waits_for_its_turn_and_an_account_never_passes_before_another_one() {
        let registry = VoiceRegistry::default();
        let mut answers = Vec::new();
        let mut asks = |id: u64| {
            let user_id = UserId::from_u64(id);
            let asked = registry.ask(user_id, Topic::Rights(seat_of(user_id)), None);
            asked.map(|(ask, answer)| {
                answers.push(answer);
                ask
            })
        };
        for id in 2..=900 {
            asks(id).expect("a first question");
        }
        for _ in 0..ASKS_PER_PERSON {
            asks(1).expect("a question within the limit");
        }
        assert!(matches!(asks(1), Err(AppError::TooManyRequests)));
        let honest = asks(1_000).expect("the last one to come");
        let now = Instant::now();
        let mut served = Vec::new();
        for _ in 0..4 {
            let round = registry.begin_round(now, &[]);
            assert!(round.subjects.len() <= EXTRAS_PER_ROUND);
            served.push(round.subjects.clone());
            let verdicts = vec![Verdict::Refused(Refusal::Forbidden); round.subjects.len()];
            let patience = RightsDesk::default().patience();
            let concluded = registry.conclude_round(round, verdicts, now, patience);
            for (reply, answer) in concluded.replies {
                reply.send(answer).expect("somebody who waits");
            }
        }
        let turn = |wanted: &dyn Fn(&(Key, Want)) -> bool| {
            served.iter().position(|round| round.iter().any(wanted))
        };
        assert_eq!(turn(&|(key, _)| *key == Key::Ask(honest)), Some(3));
        let greedy = |round: &Vec<(Key, Want)>| {
            let own = round.iter().filter(|(_, want)| want.user_id() == ANNA);
            own.count()
        };
        let greedy: Vec<usize> = served.iter().map(greedy).collect();
        assert_eq!(
            greedy,
            [0, 0, 1, ASKS_PER_PERSON - 1],
            "one question with everybody else, the others after everybody"
        );
        assert!(registry.begin_round(now, &[]).subjects.is_empty());
        assert!(answers.iter_mut().all(|answer| answer.try_recv().is_ok()));
    }
}
