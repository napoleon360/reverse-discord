use rcord_proto::ids::{GuildId, UserId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};
use tokio::sync::{oneshot, Notify};

pub const SEATS: usize = 2;
pub const ORDINARY_TEXT: usize = 1_000;
const BEFORE_PER_PERSON: usize = 9;
const BEFORE_PER_GUILD: usize = 24;
const AFTER_PER_PERSON: usize = 8;
const AFTER_PER_GUILD: usize = 16;
const SHARED_FOR: Duration = Duration::from_secs(600);
const GUILDS_REMEMBERED: usize = 256;
const BEFORE_IN_A_ROW: u32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Before,
    After,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reader {
    pub guild_id: GuildId,
    pub person: UserId,
    pub lane: Lane,
    pub since: Instant,
    pub long: bool,
    pub gives_way: bool,
}

struct Waiting {
    ticket: u64,
    reader: Reader,
    call: oneshot::Sender<Seat>,
}

struct Seated {
    ticket: u64,
    reader: Reader,
    gives_way: bool,
    recalled: bool,
    recall: Arc<Notify>,
}

struct Called {
    ticket: u64,
    recall: Arc<Notify>,
    call: oneshot::Sender<Seat>,
}

#[derive(Default)]
struct Book {
    tickets: u64,
    turns: u64,
    before_in_a_row: u32,
    seated: Vec<Seated>,
    waiting: Vec<Waiting>,
    guilds: HashMap<GuildId, u64>,
    people: HashMap<UserId, u64>,
    recent: HashMap<GuildId, Instant>,
}

impl Book {
    fn crowded(&self, reader: &Reader) -> bool {
        let count = |same: &dyn Fn(&Reader) -> bool| {
            self.waiting
                .iter()
                .filter(|entry| entry.reader.lane == reader.lane && same(&entry.reader))
                .count()
        };
        let (person, guild) = match reader.lane {
            Lane::Before => (BEFORE_PER_PERSON, BEFORE_PER_GUILD),
            Lane::After => (AFTER_PER_PERSON, AFTER_PER_GUILD),
        };
        count(&|other| other.person == reader.person) >= person
            || count(&|other| other.guild_id == reader.guild_id) >= guild
    }

    fn remember(&mut self, reader: &Reader) {
        if reader.lane == Lane::After {
            return;
        }
        let now = Instant::now();
        self.recent
            .retain(|_, at| now.saturating_duration_since(*at) < SHARED_FOR);
        if self.recent.len() < GUILDS_REMEMBERED || self.recent.contains_key(&reader.guild_id) {
            self.recent.insert(reader.guild_id, now);
        }
    }

    fn shared(&self, guild_id: GuildId) -> bool {
        self.recent
            .iter()
            .any(|(other, at)| *other != guild_id && at.elapsed() < SHARED_FOR)
    }

    fn sits_already(&self, guild_id: GuildId, lane: Lane) -> bool {
        self.seated
            .iter()
            .any(|seat| seat.reader.guild_id == guild_id && seat.reader.lane == lane)
    }

    fn may_sit(&self, reader: &Reader) -> bool {
        let shared = self.shared(reader.guild_id);
        self.seated.iter().all(|seat| {
            let other = &seat.reader;
            let neighbour = other.guild_id == reader.guild_id;
            match (reader.lane, other.lane) {
                (Lane::After, Lane::After) => false,
                (Lane::Before, Lane::Before) => {
                    let another = other.person == reader.person && other.since != reader.since;
                    !another && !(neighbour && (reader.long || shared))
                }
                (Lane::Before, Lane::After) => seat.gives_way || !(neighbour && shared),
                (Lane::After, Lane::Before) => reader.gives_way || !(neighbour && shared),
            }
        })
    }

    fn overdue(&self) -> bool {
        self.before_in_a_row >= BEFORE_IN_A_ROW
    }

    fn gives_way(&self, reader: &Reader) -> bool {
        let alone = !self.sits_already(reader.guild_id, Lane::Before);
        reader.gives_way && !(self.overdue() && (alone || !self.shared(reader.guild_id)))
    }

    fn rank(&self, entry: &Waiting) -> (bool, usize, u64, bool, u64, u64) {
        let reader = &entry.reader;
        let seated = self
            .seated
            .iter()
            .filter(|seat| seat.reader.guild_id == reader.guild_id)
            .count();
        (
            self.gives_way(reader),
            seated,
            self.guilds.get(&reader.guild_id).copied().unwrap_or(0),
            !(reader.lane == Lane::After && self.overdue()),
            self.people.get(&reader.person).copied().unwrap_or(0),
            entry.ticket,
        )
    }

    fn recall(&mut self) {
        let expected = self
            .waiting
            .iter()
            .any(|entry| entry.reader.lane == Lane::Before && self.may_sit(&entry.reader));
        if !expected {
            return;
        }
        for seat in self.seated.iter_mut().filter(|seat| seat.gives_way) {
            seat.recalled = true;
            seat.recall.notify_one();
        }
    }

    fn next(&mut self) -> Option<Called> {
        self.waiting.retain(|entry| !entry.call.is_closed());
        if self.seated.len() >= SEATS {
            self.recall();
            return None;
        }
        let ticket = self
            .waiting
            .iter()
            .filter(|entry| self.may_sit(&entry.reader))
            .min_by_key(|entry| self.rank(entry))?
            .ticket;
        let place = self
            .waiting
            .iter()
            .position(|entry| entry.ticket == ticket)?;
        let Waiting { reader, call, .. } = self.waiting.remove(place);
        self.turns += 1;
        self.guilds.insert(reader.guild_id, self.turns);
        self.people.insert(reader.person, self.turns);
        let gives_way = self.gives_way(&reader);
        if reader.lane == Lane::Before {
            let expected = |entry: &Waiting| entry.reader.lane == Lane::After;
            self.before_in_a_row = if self.waiting.iter().any(expected) {
                self.before_in_a_row.saturating_add(1)
            } else {
                0
            };
        }
        let recall = Arc::new(Notify::new());
        self.seated.push(Seated {
            ticket,
            reader,
            gives_way,
            recalled: false,
            recall: Arc::clone(&recall),
        });
        Some(Called {
            ticket,
            recall,
            call,
        })
    }

    fn leave(&mut self, ticket: u64) {
        if let Some(place) = self.seated.iter().position(|seat| seat.ticket == ticket) {
            let left = self.seated.remove(place);
            if left.reader.lane == Lane::After && !left.recalled {
                self.before_in_a_row = 0;
            }
        }
        let Self {
            seated,
            waiting,
            guilds,
            people,
            ..
        } = self;
        let present = |same: &dyn Fn(&Reader) -> bool| {
            seated.iter().any(|seat| same(&seat.reader))
                || waiting.iter().any(|entry| same(&entry.reader))
        };
        guilds.retain(|guild_id, _| present(&|reader| reader.guild_id == *guild_id));
        people.retain(|person, _| present(&|reader| reader.person == *person));
    }
}

#[derive(Default)]
pub struct Line(Mutex<Book>);

pub struct Seat {
    line: Arc<Line>,
    ticket: u64,
    recall: Arc<Notify>,
}

impl Seat {
    pub async fn recalled(&self) {
        self.recall.notified().await;
    }

    pub fn again(self) -> Turn {
        let (call, called) = oneshot::channel();
        let mut book = self.line.book();
        let reader = book
            .seated
            .iter()
            .find(|seat| seat.ticket == self.ticket)
            .map(|seat| seat.reader);
        if let Some(reader) = reader {
            book.waiting.push(Waiting {
                ticket: self.ticket,
                reader,
                call,
            });
        }
        drop(book);
        Turn(called)
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.line.book().leave(self.ticket);
        self.line.serve();
    }
}

pub struct Turn(oneshot::Receiver<Seat>);

impl Turn {
    pub async fn before(self, deadline: Instant) -> Option<Seat> {
        tokio::time::timeout_at(deadline.into(), self.0)
            .await
            .ok()?
            .ok()
    }
}

impl Line {
    fn book(&self) -> MutexGuard<'_, Book> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn join(self: &Arc<Self>, reader: Reader) -> Option<Turn> {
        let (call, called) = oneshot::channel();
        {
            let mut book = self.book();
            book.waiting.retain(|entry| !entry.call.is_closed());
            if book.crowded(&reader) {
                return None;
            }
            book.remember(&reader);
            book.tickets += 1;
            let ticket = book.tickets;
            book.waiting.push(Waiting {
                ticket,
                reader,
                call,
            });
        }
        self.serve();
        Some(Turn(called))
    }

    fn serve(self: &Arc<Self>) {
        loop {
            let next = self.book().next();
            let Some(Called {
                ticket,
                recall,
                call,
            }) = next
            else {
                return;
            };
            let seat = Seat {
                line: Arc::clone(self),
                ticket,
                recall,
            };
            if let Err(unused) = call.send(seat) {
                drop(unused);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(guild: u64, person: u64, lane: Lane) -> Reader {
        Reader {
            guild_id: GuildId::from_u64(guild),
            person: UserId::from_u64(person),
            lane,
            since: Instant::now(),
            long: false,
            gives_way: lane == Lane::After,
        }
    }

    async fn seat(turn: Turn) -> Option<Seat> {
        turn.before(Instant::now()).await
    }

    fn empty(line: &Line) -> bool {
        let book = line.book();
        book.seated.is_empty()
            && book.waiting.is_empty()
            && book.guilds.is_empty()
            && book.people.is_empty()
    }

    #[tokio::test]
    async fn one_person_reads_one_message_at_a_time_and_another_guild_comes_next() {
        let line = Arc::new(Line::default());
        let mut noisy: Vec<Turn> = (0..6)
            .filter_map(|_| line.join(reader(1, 1, Lane::Before)))
            .collect();
        let first = seat(noisy.remove(0)).await.expect("the first message");
        assert!(
            seat(noisy.remove(0)).await.is_none(),
            "a second message of the same person waits"
        );
        let calm = line.join(reader(2, 2, Lane::Before)).expect("room");
        let calm = seat(calm).await.expect("a seat is always left");
        let neighbour = line.join(reader(1, 3, Lane::Before)).expect("room");
        drop(first);
        let neighbour = seat(neighbour).await.expect("before the noisy member");
        assert!(seat(noisy.remove(0)).await.is_none());
        drop((calm, neighbour));
        assert!(seat(noisy.remove(0)).await.is_some());
        drop(noisy);
        line.serve();
        drop(line.join(reader(9, 9, Lane::After)));
        line.serve();
        assert!(empty(&line));
    }

    #[tokio::test]
    async fn the_rules_of_an_ordinary_message_share_both_seats_and_a_long_one_takes_one() {
        let line = Arc::new(Line::default());
        let short = reader(1, 1, Lane::Before);
        let both = [line.join(short), line.join(short)];
        let mut seats = Vec::new();
        for turn in both.into_iter().flatten() {
            seats.push(seat(turn).await.expect("both rules at once"));
        }
        seats.clear();
        let long = Reader {
            long: true,
            ..reader(1, 1, Lane::Before)
        };
        let accomplice = Reader {
            long: true,
            ..reader(1, 2, Lane::Before)
        };
        let _held = seat(line.join(long).expect("room")).await.expect("seat");
        for greedy in [long, accomplice] {
            let turn = line.join(greedy).expect("room");
            assert!(seat(turn).await.is_none(), "one long text per server");
        }
        let turn = line.join(reader(2, 3, Lane::Before)).expect("room");
        assert!(seat(turn).await.is_some());
    }

    #[tokio::test]
    async fn a_server_leaves_a_seat_as_soon_as_another_one_reads_too() {
        let line = Arc::new(Line::default());
        let pair = |guild: u64| {
            [
                reader(guild, 1, Lane::Before),
                reader(guild, 2, Lane::Before),
            ]
        };
        let mut alone = Vec::new();
        for reader in pair(1) {
            let turn = line.join(reader).expect("room");
            alone.push(seat(turn).await.expect("both seats for a server alone"));
        }
        alone.clear();
        let visit = line.join(reader(2, 9, Lane::Before)).expect("room");
        drop(seat(visit).await.expect("seat"));
        let [first, second] = pair(1).map(|reader| line.join(reader).expect("room"));
        let _held = seat(first).await.expect("seat");
        assert!(seat(second).await.is_none());
        let back = line.join(reader(2, 9, Lane::Before)).expect("room");
        assert!(seat(back).await.is_some(), "the other server never waits");
    }

    #[tokio::test]
    async fn reviews_take_one_seat_and_every_guild_in_its_turn() {
        let line = Arc::new(Line::default());
        let noisy: Vec<Turn> = std::iter::from_fn(|| line.join(reader(1, 1, Lane::After)))
            .take(50)
            .collect();
        assert_eq!(
            noisy.len(),
            AFTER_PER_PERSON + 1,
            "one seated, the others wait"
        );
        let mut noisy = noisy.into_iter();
        let first = seat(noisy.next().expect("turn")).await.expect("seat");
        let neighbour = line.join(reader(1, 2, Lane::After));
        assert!(
            neighbour.is_some(),
            "a member never fills the line of a server"
        );
        let calm = line.join(reader(2, 3, Lane::After)).expect("room");
        let posting = line.join(reader(3, 4, Lane::Before)).expect("room");
        assert!(seat(posting).await.is_some(), "a review leaves a seat");
        drop(first);
        assert!(seat(calm).await.is_some(), "the other server comes next");
    }

    async fn recalled(seat: &Seat) -> bool {
        tokio::time::timeout(Duration::ZERO, seat.recalled())
            .await
            .is_ok()
    }

    #[tokio::test]
    async fn one_member_with_a_message_and_a_review_never_holds_the_seat_of_another_server() {
        let line = Arc::new(Line::default());
        let review = line.join(reader(1, 1, Lane::After)).expect("room");
        let review = seat(review).await.expect("seat");
        let posting = line.join(reader(1, 1, Lane::Before)).expect("room");
        let posting = seat(posting).await.expect("seat");
        let more = line.join(reader(1, 1, Lane::Before)).expect("room");
        assert!(!recalled(&review).await, "nobody else needs this seat");
        let calm = line.join(reader(2, 2, Lane::Before)).expect("room");
        assert!(recalled(&review).await);
        let review = review.again();
        let calm = seat(calm).await.expect("the other server reads at once");
        drop(calm);
        let review = seat(review).await.expect("the review resumes");
        assert!(!recalled(&review).await);
        drop((review, posting, more));
        line.serve();
        assert!(line.book().seated.is_empty());
    }

    #[tokio::test]
    async fn a_review_is_never_put_off_for_ever_and_keeps_its_server_to_one_seat() {
        let line = Arc::new(Line::default());
        let first = seat(line.join(reader(1, 1, Lane::Before)).expect("room"))
            .await
            .expect("seat");
        let mut other = seat(line.join(reader(2, 2, Lane::Before)).expect("room"))
            .await
            .expect("seat");
        let review = line.join(reader(1, 3, Lane::After)).expect("room");
        for _ in 0..BEFORE_IN_A_ROW {
            let next = line.join(reader(2, 2, Lane::Before)).expect("room");
            drop(other);
            other = match seat(next).await {
                Some(seat) => seat,
                None => panic!("the messages of a server that waits its turn go first"),
            };
        }
        let mine = line.join(reader(1, 4, Lane::Before)).expect("room");
        drop(first);
        let review = seat(review).await.expect("its turn has come");
        assert!(
            seat(mine).await.is_none(),
            "one seat for a server while another one reads"
        );
        let waiting = line.join(reader(3, 5, Lane::Before)).expect("room");
        assert!(
            !recalled(&review).await,
            "a review put off long enough ends"
        );
        drop(review);
        assert!(seat(waiting).await.is_some());
        assert_eq!(line.book().before_in_a_row, 0);
        drop(other);
    }

    #[tokio::test]
    async fn a_turn_nobody_waits_for_any_more_goes_to_the_next() {
        let line = Arc::new(Line::default());
        let first = seat(line.join(reader(1, 1, Lane::After)).expect("room"))
            .await
            .expect("seat");
        let gone = line.join(reader(2, 2, Lane::After)).expect("room");
        let next = line.join(reader(3, 3, Lane::After)).expect("room");
        drop(gone);
        drop(first);
        let deadline = Instant::now() + Duration::from_secs(5);
        assert!(next.before(deadline).await.is_some());
        assert!(empty(&line));
    }
}
