use super::rounds::{Answer, AskId, Mark, Round, Topic};
use super::*;
use crate::gateway::voice_verdict::{Place, Refusal, Verdict, Want};
use tokio::sync::oneshot;

const PEOPLE: usize = 5;
const GUILDS: usize = 2;
const ROOMS: usize = 4;
const SEEDS: u64 = 6_000;
const STEPS: usize = 220;
const DEVICE: SessionId = SessionId::from_u64(700);
const MARK_BEFORE_THE_WRITE: bool = false;

pub(crate) struct Dice(pub u64);

impl Dice {
    pub(crate) fn below(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        let sides = u64::try_from(sides).expect("a small die");
        usize::try_from((mixed ^ (mixed >> 31)) % sides).expect("a small roll")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Right {
    connect: bool,
    speak: bool,
}

type Rights = [[Right; ROOMS]; PEOPLE];

#[derive(Clone, Copy, Debug)]
struct Image {
    began: u64,
    at: u64,
    seen: Rights,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Lost {
    Connect,
    Speak,
}

#[derive(Clone, Copy, Debug)]
struct Loss {
    who: usize,
    room: usize,
    what: Lost,
    marked: u64,
    rounds: u32,
}

struct Entry {
    who: usize,
    room: usize,
    claim: ClaimId,
    ask: AskId,
    answer: oneshot::Receiver<Answer>,
    asked: u64,
    moving: bool,
}

struct Running {
    round: Round,
    at: u64,
    photo: Option<Rights>,
}

#[derive(Clone, Copy, Debug)]
struct Pending {
    who: usize,
    room: usize,
    right: Right,
}

#[derive(Default)]
struct Seen {
    ended: usize,
    waiting_ended: usize,
    silenced: usize,
    entered: usize,
    moved: usize,
    returned: usize,
    refused: usize,
    stale: usize,
    overtaken: usize,
    failed: usize,
}

struct World {
    registry: VoiceRegistry,
    truth: Rights,
    pending: Vec<Pending>,
    running: Option<Running>,
    images: Vec<Image>,
    losses: Vec<Loss>,
    entries: Vec<Entry>,
    step: u64,
    guild_marks: [u64; GUILDS],
    person_marks: [u64; PEOPLE],
    now: Instant,
    story: Vec<String>,
}

const PATIENCE: Patience = Patience {
    limit: Duration::from_secs(90),
    spacing: Duration::from_secs(10),
    failures: 3,
};

fn person(who: usize) -> UserId {
    UserId::from_u64(who as u64 + 1)
}

fn guild_of(room: usize) -> usize {
    room / 2
}

fn guild(number: usize) -> GuildId {
    GuildId::from_u64(number as u64 + 100)
}

fn target(room: usize) -> VoiceTarget {
    VoiceTarget::Guild {
        guild_id: guild(guild_of(room)),
        channel_id: ChannelId::from_u64(room as u64 + 200),
    }
}

fn room_of(state: &VoiceState) -> usize {
    usize::try_from(state.channel_id.as_u64()).expect("a room") - 200
}

impl World {
    fn new() -> Self {
        let open = Right {
            connect: true,
            speak: true,
        };
        Self {
            registry: VoiceRegistry {
                table: Mutex::default(),
                ..VoiceRegistry::default()
            },
            truth: [[open; ROOMS]; PEOPLE],
            pending: Vec::new(),
            running: None,
            images: Vec::new(),
            losses: Vec::new(),
            entries: Vec::new(),
            step: 0,
            guild_marks: [0; GUILDS],
            person_marks: [0; PEOPLE],
            now: Instant::now(),
            story: Vec::new(),
        }
    }

    fn told(&self) -> String {
        self.story.join(", ")
    }

    fn waiting(&self, who: usize) -> Option<VoiceState> {
        (0..GUILDS).find_map(|number| self.registry.expected_in(person(who), guild(number)))
    }

    fn seated(&self, who: usize) -> Option<VoiceState> {
        self.registry.get(person(who))
    }

    fn overtaken(&self, who: usize, room: usize, since: u64) -> bool {
        self.guild_marks[guild_of(room)] > since || self.person_marks[who] > since
    }

    fn notes_losses(&mut self, concerned: impl Fn(usize, usize) -> bool) {
        for who in 0..PEOPLE {
            let seated = self.seated(who);
            for (place, sits) in [(seated, true), (self.waiting(who), false)] {
                let Some(place) = place else { continue };
                let room = room_of(&place);
                if !concerned(who, room) {
                    continue;
                }
                let right = self.truth[who][room];
                let mut lost = Vec::new();
                if !right.connect {
                    lost.push(Lost::Connect);
                } else if sits && !right.speak && !place.speak_denied {
                    lost.push(Lost::Speak);
                }
                for what in lost {
                    let known = |loss: &Loss| (loss.who, loss.room, loss.what) == (who, room, what);
                    if !self.losses.iter().any(known) {
                        self.losses.push(Loss {
                            who,
                            room,
                            what,
                            marked: self.step,
                            rounds: 0,
                        });
                    }
                }
            }
        }
    }

    fn forgets_losses(&mut self) {
        let truth = self.truth;
        self.losses.retain(|loss| {
            let right = truth[loss.who][loss.room];
            match loss.what {
                Lost::Connect => !right.connect,
                Lost::Speak => right.connect && !right.speak,
            }
        });
    }

    fn writes(&mut self, write: Pending) {
        self.truth[write.who][write.room] = write.right;
        self.forgets_losses();
    }

    fn marks(&mut self, number: usize) {
        self.registry.mark(Mark::Guild(guild(number)));
        self.guild_marks[number] = self.step;
    }

    fn route(&mut self, write: Pending) {
        if MARK_BEFORE_THE_WRITE {
            self.marks(guild_of(write.room));
        } else {
            self.writes(write);
        }
        self.pending.push(write);
    }

    fn ends_route(&mut self, index: usize) {
        let write = self.pending.remove(index);
        let number = guild_of(write.room);
        if MARK_BEFORE_THE_WRITE {
            self.writes(write);
        } else {
            self.marks(number);
        }
        self.notes_losses(|_, room| guild_of(room) == number);
    }

    fn revokes(&mut self, who: usize) {
        for right in &mut self.truth[who] {
            right.connect = false;
        }
        self.forgets_losses();
        self.registry.mark(Mark::Person(person(who)));
        self.person_marks[who] = self.step;
        self.notes_losses(|other, _| other == who);
    }

    fn asks(&mut self, who: usize, room: usize, back: bool, moving: bool) {
        let user_id = person(who);
        let leaving = if moving {
            let Some(seat) = self
                .seated(who)
                .filter(|seat| guild_of(room_of(seat)) == guild_of(room))
            else {
                return;
            };
            Some(seat.occupation)
        } else {
            None
        };
        let claim = || {
            self.registry
                .claim(user_id, target(room), false, Some(DEVICE), leaving, false)
        };
        let claim = if back {
            let way_back = self.registry.ask_back(user_id, DEVICE, target(room));
            if way_back != Some(target(room)) {
                return;
            }
            RETURNING.sync_scope((), claim)
        } else {
            if !moving {
                self.registry.ask_in(user_id);
            }
            claim()
        };
        let want = Want::Seat(user_id, Place::at(target(room), Some(DEVICE), false));
        match self.registry.ask(user_id, Topic::Rights(want), Some(claim)) {
            Ok((ask, answer)) => self.entries.push(Entry {
                who,
                room,
                claim,
                ask,
                answer,
                asked: self.step,
                moving,
            }),
            Err(_) => self.registry.withdraw(claim),
        }
    }

    fn forgets(&self, entry: &Entry) {
        self.registry.withdraw_ask(entry.ask);
        self.registry.withdraw(entry.claim);
    }

    fn settles(&mut self, index: usize, seen: &mut Seen) {
        let mut entry = self.entries.remove(index);
        let Ok(answer) = entry.answer.try_recv() else {
            self.entries.push(entry);
            return;
        };
        let (who, room) = (entry.who, entry.room);
        let Answer::Granted(began, rights) = answer else {
            seen.refused += 1;
            self.forgets(&entry);
            return;
        };
        let known = self.images.iter().find(|image| image.began == began);
        let image =
            *known.unwrap_or_else(|| panic!("no reading began at {began}: {}", self.told()));
        let left_from = self.seated(who);
        let returning = left_from.is_none() && self.waiting(who).is_some();
        let entered = if entry.moving {
            match self.registry.settle_move(entry.claim, began, &rights) {
                Relocated::Moved(_) => {
                    seen.moved += 1;
                    true
                }
                Relocated::Stale => {
                    seen.stale += 1;
                    false
                }
                Relocated::Gone | Relocated::Barred(_) => false,
            }
        } else {
            match self
                .registry
                .settle(entry.claim, began, &rights, VoiceMode::P2p)
            {
                Settled::Seated(_) => {
                    seen.entered += 1;
                    seen.returned += usize::from(returning);
                    true
                }
                Settled::Stale => {
                    seen.stale += 1;
                    false
                }
                _ => false,
            }
        };
        if entered {
            assert!(
                image.at > entry.asked,
                "person {who} entered room {room} on a reading older than the request: {}",
                self.told()
            );
            assert!(
                image.seen[who][room].connect,
                "person {who} entered room {room} without the right on the image: {}",
                self.told()
            );
            assert!(
                !self.overtaken(who, room, image.at),
                "person {who} entered room {room} on an overtaken reading: {}",
                self.told()
            );
            let seat = self.seated(who).expect("a seat");
            assert_eq!(room_of(&seat), room);
            if left_from.map(|left| left.occupation) != Some(seat.occupation) || !entry.moving {
                assert_eq!(seat.speak_denied, !image.seen[who][room].speak);
            }
        }
        self.forgets(&entry);
    }

    fn begins(&mut self, sweep: bool) {
        self.now += Duration::from_secs(11);
        if sweep {
            self.registry.mark_everything();
        }
        let round = self.registry.begin_round(self.now, &[]);
        self.running = Some(Running {
            round,
            at: self.step,
            photo: None,
        });
    }

    fn verdict(seen: &Rights, want: &Want) -> Verdict {
        let Want::Seat(user_id, place) = want else {
            return Verdict::Unreadable;
        };
        let who = usize::try_from(user_id.as_u64()).expect("a person") - 1;
        let room = usize::try_from(place.channel_id.as_u64()).expect("a room") - 200;
        let right = seen[who][room];
        if right.connect {
            Verdict::Granted(Box::new(SeatRights {
                speak_denied: !right.speak,
                stream: true,
                ..SeatRights::default()
            }))
        } else {
            Verdict::Refused(Refusal::Forbidden)
        }
    }

    fn concludes(&mut self, failed: bool, seen: &mut Seen) {
        let Some(Running { round, at, photo }) = self.running.take() else {
            return;
        };
        let photo = photo.unwrap_or(self.truth);
        let before: Vec<_> = (0..PEOPLE)
            .map(|who| (self.seated(who), self.waiting(who)))
            .collect();
        let verdicts = round
            .subjects
            .iter()
            .map(|(_, want)| {
                if failed {
                    Verdict::Unreadable
                } else {
                    Self::verdict(&photo, want)
                }
            })
            .collect();
        let began = round.began;
        let conclusion = self
            .registry
            .conclude_round(round, verdicts, self.now, PATIENCE);
        for (reply, answer) in conclusion.replies {
            let _ = reply.send(answer);
        }
        let earlier = self.images.last().map(|image| image.seen);
        let after: Vec<_> = (0..PEOPLE)
            .map(|who| (self.seated(who), self.waiting(who)))
            .collect();
        if failed {
            seen.failed += 1;
            assert_eq!(
                before,
                after,
                "a failed round changed a place: {}",
                self.told()
            );
            return;
        }
        self.images.push(Image {
            began,
            at,
            seen: photo,
        });
        for (who, (was, is)) in before.iter().zip(&after).enumerate() {
            for (kind, was, is) in [("seated", was.0, is.0), ("waiting", was.1, is.1)] {
                let Some(was) = was else { continue };
                let room = room_of(&was);
                let overtaken = self.overtaken(who, room, at);
                let lacks = |rights: &Rights, what: Lost| match what {
                    Lost::Connect => !rights[who][room].connect,
                    Lost::Speak => !rights[who][room].speak || !rights[who][room].connect,
                };
                let allowed = |what: Lost| {
                    lacks(&photo, what)
                        && (!overtaken || earlier.is_some_and(|earlier| lacks(&earlier, what)))
                };
                let Some(is) = is else {
                    seen.overtaken += usize::from(overtaken);
                    seen.ended += usize::from(kind == "seated");
                    seen.waiting_ended += usize::from(kind == "waiting");
                    assert!(
                        allowed(Lost::Connect),
                        "person {who} ({kind}) lost room {room} without being seen without the right (overtaken: {overtaken}): {}",
                        self.told()
                    );
                    continue;
                };
                if !was.speak_denied && is.speak_denied {
                    seen.silenced += 1;
                    assert!(
                        allowed(Lost::Speak),
                        "person {who} was silenced in room {room} without being seen without the right (overtaken: {overtaken}): {}",
                        self.told()
                    );
                }
                if was.speak_denied && !is.speak_denied {
                    assert!(
                        photo[who][room].speak && !overtaken,
                        "person {who} was given speech in room {room} on an overtaken reading: {}",
                        self.told()
                    );
                }
            }
        }
        for index in 0..self.losses.len() {
            if self.losses[index].marked < at {
                self.losses[index].rounds += 1;
            }
        }
        let still = |loss: &Loss| {
            let seated = after[loss.who].0.filter(|seat| room_of(seat) == loss.room);
            let waiting = after[loss.who].1.filter(|seat| room_of(seat) == loss.room);
            match loss.what {
                Lost::Connect => seated.is_some() || waiting.is_some(),
                Lost::Speak => seated.is_some_and(|seat| !seat.speak_denied),
            }
        };
        self.losses.retain(still);
        for loss in &self.losses {
            let bound = if self.overtaken(loss.who, loss.room, at) {
                2
            } else {
                1
            };
            assert!(
                loss.rounds < bound,
                "{loss:?} still stands after {} rounds: {}",
                loss.rounds,
                self.told()
            );
        }
        for index in 0..self.entries.len() {
            let (who, room, asked) = {
                let entry = &self.entries[index];
                (entry.who, entry.room, entry.asked)
            };
            let calm = asked < at && !self.overtaken(who, room, at);
            let entry = &mut self.entries[index];
            let answered = !entry.answer.is_empty() || entry.answer.is_terminated();
            assert!(
                answered || !calm,
                "person {who} asked room {room} and a calm round did not answer"
            );
        }
    }

    fn plays(&mut self, dice: &mut Dice, seen: &mut Seen) {
        self.step += 1;
        let who = dice.below(PEOPLE);
        let room = dice.below(ROOMS);
        let any = dice.below(64);
        let right = Right {
            connect: any.is_multiple_of(2),
            speak: !any.is_multiple_of(3),
        };
        let roll = dice.below(100);
        self.story.push(format!("{roll}:{who}/{room}/{any}"));
        match roll {
            0..=13 => {
                if !self
                    .pending
                    .iter()
                    .any(|other| (other.who, other.room) == (who, room))
                {
                    self.route(Pending { who, room, right });
                }
            }
            14..=29 if !self.pending.is_empty() => self.ends_route(any % self.pending.len()),
            30 => self.revokes(who),
            31..=38 => self.asks(who, room, false, false),
            39..=41 => self.asks(who, room, false, true),
            42..=43 => {
                if let Some(waiting) = self.waiting(who) {
                    self.asks(who, room_of(&waiting), true, false);
                }
            }
            44..=54 if !self.entries.is_empty() => self.settles(any % self.entries.len(), seen),
            55 if !self.entries.is_empty() => {
                let entry = self.entries.remove(any % self.entries.len());
                self.forgets(&entry);
            }
            56..=57 => {
                self.registry.cut_off(person(who));
            }
            58..=59 => {
                self.registry.suspend_person(person(who));
            }
            60 => {
                self.registry.leave_all(person(who));
            }
            61..=62 => {
                self.registry.next_invitations(self.now, 1 + any % 3);
            }
            63..=99 => match &mut self.running {
                None => self.begins(any.is_multiple_of(8)),
                Some(running) if running.photo.is_none() => running.photo = Some(self.truth),
                Some(_) => self.concludes(any.is_multiple_of(6), seen),
            },
            _ => {}
        }
    }
}

#[test]
fn whatever_is_written_marked_asked_or_missed_the_rounds_keep_their_word() {
    let mut seen = Seen::default();
    for seed in 0..SEEDS {
        let mut dice = Dice(seed);
        let mut world = World::new();
        world.story.push(format!("seed {seed}"));
        for _ in 0..STEPS {
            world.plays(&mut dice, &mut seen);
        }
    }
    let covered = seen.ended > 2_000
        && seen.waiting_ended > 1_000
        && seen.silenced > 400
        && seen.entered > 10_000
        && seen.moved > 200
        && seen.returned > 300
        && seen.refused > 1_000
        && seen.stale > 500
        && seen.overtaken > 250
        && seen.failed > 5_000;
    assert!(
        covered,
        "ended {} waiting {} silenced {} entered {} moved {} returned {} refused {} stale {} overtaken {} failed {}",
        seen.ended,
        seen.waiting_ended,
        seen.silenced,
        seen.entered,
        seen.moved,
        seen.returned,
        seen.refused,
        seen.stale,
        seen.overtaken,
        seen.failed
    );
}
