use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use openmls::prelude::Lifetime;

use crate::client::validity;
use crate::{
    Applied, Delivery, Event, Fault, Outgoing, Reason, Room, Session, Status, Submission,
    Submitted, REPORT_HISTORY, SERVER_IDENTITY,
};

const CHANNEL: u64 = 77;
const HOUR: i64 = 3_600;
const DAY: i64 = 24 * HOUR;
const SLOWEST_CAPABLE: u64 = 4_800;
const SAMPLE: u64 = 250;
const MESSAGES_PER_SECOND_MAX: usize = 5_000;
const PACKAGE_BUDGET: usize = 5;
const PACKAGE_WINDOW: u64 = 60_000;
const RETRY: u64 = 15_000;
const PACKAGE_RATE: (u32, u64) = (6, 60_000);
const HANDSHAKE_RATE: (u32, u64) = (20, 10_000);
pub(crate) const GROUP_VALUES: usize = 5;

pub(crate) struct Dice(pub(crate) u64);

impl Dice {
    pub(crate) fn roll(&mut self, sides: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % sides
    }

    fn pick(&mut self, from: &[u64]) -> u64 {
        from[self.roll(from.len() as u64) as usize]
    }
}

fn clock(skew: i64) -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after the epoch")
        .as_secs()
        .saturating_add_signed(skew)
}

pub(crate) fn usual(skew: i64) -> Lifetime {
    let now = clock(skew);
    Lifetime::init(now - 60 * 60, now + 84 * 24 * 60 * 60)
}

pub(crate) fn bound(present: u64) -> u64 {
    85 + 18 * present.saturating_sub(1)
}

#[derive(Clone, Copy, Debug, Default)]
struct Conduct {
    misreports: bool,
    spoils_commit: bool,
    spoils_welcome: bool,
    spoils_for_some: bool,
    silent: bool,
    never_founds: bool,
    declines: bool,
    malformed: bool,
    delay: u64,
}

#[derive(Clone, Debug)]
enum Act {
    Enter {
        user: u64,
        faulty: bool,
        lag: u64,
        skew: i64,
    },
    Leave(u64),
    Reload(u64),
    Resync(u64),
    Stop(u64),
    Pause {
        user: u64,
        until: u64,
        lag: u64,
    },
    Behave(u64, Conduct),
}

enum Upload {
    Package(Vec<u8>),
    Group(Vec<u8>, Vec<u8>, Vec<u8>),
    Commit(u64, Vec<u8>, Option<Vec<u8>>),
    Report(Vec<u8>, u64),
}

enum Due {
    Receive(u64, u64, Box<Outgoing>, Rc<Vec<u64>>),
    Timer(u64, u64),
    Send(u64, u64, Upload),
    Act(Act),
    Tick,
}

struct Client {
    instance: u64,
    faulty: bool,
    stopped: bool,
    session: Option<Session>,
    published: Vec<u64>,
    timer: Option<u64>,
    woken: u64,
    lag: u64,
    skew: i64,
    pause: Option<(u64, u64)>,
    last: u64,
    conduct: Conduct,
    seen: Option<(Vec<u8>, u64)>,
    entered: u64,
    outside: u64,
}

impl Client {
    fn capable(&self) -> bool {
        !self.faulty && !self.stopped && self.lag <= SLOWEST_CAPABLE
    }
}

struct World {
    ds: Delivery,
    room: Option<Room>,
    start: Instant,
    ms: u64,
    present: Vec<(u64, Instant)>,
    departures: Vec<u64>,
    clients: BTreeMap<u64, Client>,
    agenda: BTreeMap<(u64, u64), Due>,
    sequence: u64,
    limits: BTreeMap<(u64, bool), (u64, u32)>,
    forged: HashMap<Vec<u8>, Vec<u8>>,
    unreadable: HashMap<Vec<u8>, BTreeSet<u64>>,
    authors: BTreeMap<(Vec<u8>, u64), u64>,
    lifetimes: HashMap<Vec<u8>, Lifetime>,
    dice: Dice,
    burst: (u64, usize),
    flooded: bool,
    bad: BTreeSet<u64>,
    outdated: bool,
    wrongs: Wrongs,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wrongs {
    pub(crate) refused: u64,
    pub(crate) blamed: u64,
}

fn flip(bytes: &[u8]) -> Vec<u8> {
    let mut altered = bytes.to_vec();
    if let Some(last) = altered.last_mut() {
        *last ^= 1;
    }
    altered
}

impl World {
    fn new(seed: u64) -> Self {
        let mut world = Self {
            ds: Delivery::new().expect("delivery key"),
            room: None,
            start: Instant::now(),
            ms: 0,
            present: Vec::new(),
            departures: Vec::new(),
            clients: BTreeMap::new(),
            agenda: BTreeMap::new(),
            sequence: 0,
            limits: BTreeMap::new(),
            forged: HashMap::new(),
            unreadable: HashMap::new(),
            authors: BTreeMap::new(),
            lifetimes: HashMap::new(),
            dice: Dice(seed.wrapping_mul(0xd134_2543_de82_ef95) | 1),
            burst: (0, 0),
            flooded: false,
            bad: BTreeSet::new(),
            outdated: false,
            wrongs: Wrongs::default(),
        };
        let phase = world.dice.roll(1_000);
        world.plan(phase, Due::Tick);
        world
    }

    fn now(&self) -> Instant {
        self.start + Duration::from_millis(self.ms)
    }

    fn plan(&mut self, at: u64, due: Due) {
        self.sequence += 1;
        self.agenda.insert((at, self.sequence), due);
    }

    fn act_at(&mut self, at: u64, act: Act) {
        self.plan(at, Due::Act(act));
    }

    fn enter_at(&mut self, at: u64, user: u64, faulty: bool, lag: u64, skew: i64) {
        self.act_at(
            at,
            Act::Enter {
                user,
                faulty,
                lag,
                skew,
            },
        );
    }

    fn admitted(&mut self, user: u64, package: bool) -> bool {
        let (limit, period) = if package {
            PACKAGE_RATE
        } else {
            HANDSHAKE_RATE
        };
        let window = self.limits.entry((user, package)).or_insert((self.ms, 0));
        if self.ms - window.0 >= period {
            *window = (self.ms, 0);
        }
        if window.1 >= limit {
            return false;
        }
        window.1 += 1;
        true
    }

    fn deliver(&mut self, out: Vec<Outgoing>) {
        let roster: Rc<Vec<u64>> = Rc::new(self.present.iter().map(|(user, _)| *user).collect());
        for outgoing in out {
            let user = outgoing.user;
            let ms = self.ms;
            if !roster.contains(&user) {
                continue;
            }
            let Some(client) = self.clients.get_mut(&user) else {
                continue;
            };
            let pause = client
                .pause
                .filter(|(until, _)| ms < *until)
                .map_or(0, |(_, lag)| lag);
            let due = (ms + client.lag.max(pause)).max(client.last);
            client.last = due;
            let instance = client.instance;
            self.plan(
                due,
                Due::Receive(user, instance, Box::new(outgoing), roster.clone()),
            );
        }
    }

    fn refuse(&mut self, user: u64, submission: Submission, reason: Reason) {
        self.deliver(vec![Outgoing {
            user,
            to: None,
            event: Event::Rejected {
                submission,
                reason,
                expected_epoch: None,
            },
        }]);
    }

    fn upload(&mut self, user: u64, upload: Upload) {
        let submission = match &upload {
            Upload::Package(_) => Submission::KeyPackage,
            Upload::Group(..) => Submission::GroupInfo,
            Upload::Commit(..) => Submission::Commit,
            Upload::Report(..) => Submission::Failure,
        };
        if !self.admitted(user, submission == Submission::KeyPackage) {
            self.refuse(user, submission, Reason::RateLimited);
            return;
        }
        let seat = self.present.iter().find(|(there, _)| *there == user);
        let Some(order) = seat.map(|(_, order)| *order) else {
            return;
        };
        if self.room.is_none() && submission != Submission::KeyPackage {
            self.refuse(user, submission, Reason::NoGroup);
            return;
        }
        let honest = !self.bad.contains(&user);
        if let (true, Upload::Report(group_id, epoch)) = (honest, &upload) {
            let author = self.authors.get(&(group_id.clone(), *epoch));
            if author.is_some_and(|author| !self.bad.contains(author)) {
                self.wrongs.blamed += 1;
            }
        }
        let now = self.now();
        let room = self.room.get_or_insert_with(|| Room::new(CHANNEL));
        let mut out = room.sync(&self.ds, &self.present, now);
        let answer = match upload {
            Upload::Package(bytes) => room.publish(&self.ds, user, order, &bytes, now),
            Upload::Group(id, info, tree) => room.found(&self.ds, user, &id, &info, &tree, now),
            Upload::Commit(epoch, commit, welcome) => {
                room.commit(&self.ds, user, epoch, &commit, welcome.as_deref(), now)
            }
            Upload::Report(id, epoch) => room.report(&self.ds, user, &id, epoch, now),
        };
        let unusable = answer.iter().any(|sent| {
            matches!(
                sent.event,
                Event::Rejected {
                    submission: Submission::Commit,
                    reason: Reason::Invalid,
                    ..
                }
            )
        });
        if honest && unusable {
            self.wrongs.refused += 1;
        }
        for sent in answer.iter().filter(|_| submission == Submission::Commit) {
            if let Event::Commit {
                group_id, epoch, ..
            }
            | Event::Welcome {
                group_id, epoch, ..
            } = &sent.event
            {
                self.authors.insert((group_id.clone(), *epoch), user);
            }
        }
        out.extend(answer);
        self.assert_little_is_kept();
        self.deliver(out);
    }

    fn assert_little_is_kept(&self) {
        let Some(kept) = self.room.as_ref().map(Room::kept) else {
            return;
        };
        let here = self.present.len();
        let gone = self.departures.iter().rev();
        let gone = gone.take_while(|at| self.ms - **at <= 60_000).count();
        assert!(kept.accusations <= here * (here + 1), "{kept:?}");
        assert!(kept.ranks <= here && kept.failed <= here, "{kept:?}");
        assert!(kept.refused <= here + gone, "{kept:?}");
        assert!(kept.delivered <= REPORT_HISTORY, "{kept:?}");
        assert!(kept.stored <= GROUP_VALUES, "{kept:?}");
    }

    fn tick(&mut self) {
        self.plan(self.ms + 1_000, Due::Tick);
        let now = self.now();
        let Some(room) = &mut self.room else {
            return;
        };
        let mut out = room.sync(&self.ds, &self.present, now);
        out.extend(room.tick(&self.ds, now));
        if room.is_empty() {
            self.room = None;
        }
        self.assert_little_is_kept();
        self.deliver(out);
    }

    fn join(&mut self, user: u64) {
        let ms = self.ms;
        let Some(client) = self.clients.get_mut(&user).filter(|one| !one.stopped) else {
            return;
        };
        client.published.retain(|at| ms - at < PACKAGE_WINDOW);
        if !client.faulty && client.published.len() >= PACKAGE_BUDGET {
            let at = client.published[0] + PACKAGE_WINDOW;
            self.retry(user, at);
            return;
        }
        client.timer = None;
        let lifetime = validity(usual(client.skew));
        let session = Session::with_validity(user, lifetime).expect("session");
        let bytes = session.key_package().to_vec();
        self.lifetimes
            .insert(session.signature_key().to_vec(), lifetime);
        client.session = Some(session);
        client.published.push(ms);
        client.seen = None;
        self.upload(user, Upload::Package(bytes));
    }

    fn retry(&mut self, user: u64, at: u64) {
        if let Some(client) = self.clients.get_mut(&user) {
            client.timer = Some(at);
            let instance = client.instance;
            self.plan(at, Due::Timer(user, instance));
        }
    }

    fn dated(&self, skew: i64, proposals: &[Vec<u8>]) -> bool {
        let now = UNIX_EPOCH + Duration::from_secs(clock(skew));
        skew == 0
            || proposals.iter().all(|bytes| {
                bytes
                    .windows(32)
                    .filter_map(|window| self.lifetimes.get(window))
                    .all(|lifetime| lifetime.validate_with_time(now).is_ok())
            })
    }

    fn misreport(&mut self, user: u64, group_id: &[u8], epoch: u64) {
        let author = self.authors.get(&(group_id.to_vec(), epoch));
        let reliable = author
            .and_then(|author| self.clients.get(author))
            .is_some_and(|client| !client.faulty);
        let client = &self.clients[&user];
        if client.faulty && client.conduct.misreports && reliable {
            self.upload(user, Upload::Report(group_id.to_vec(), epoch));
        }
    }

    fn receive(&mut self, user: u64, outgoing: Outgoing, roster: &[u64]) {
        let Some(client) = self.clients.get_mut(&user).filter(|one| !one.stopped) else {
            return;
        };
        let (faulty, conduct, skew) = (client.faulty, client.conduct, client.skew);
        let Some(session) = client.session.as_mut() else {
            return;
        };
        match (&outgoing.to, &outgoing.event) {
            (Some(to), _) if to.as_slice() == session.signature_key() => {}
            (None, Event::Rejected { .. }) => {}
            _ => return,
        }
        match outgoing.event {
            Event::ExternalSender { signature_key } => {
                if session
                    .accept_external_sender(&signature_key, SERVER_IDENTITY)
                    .is_err()
                {
                    self.join(user);
                }
            }
            Event::Create { group_id } => {
                if faulty && conduct.never_founds {
                    return;
                }
                match session.create(&group_id) {
                    Ok(founded) => self.answer(
                        user,
                        Upload::Group(group_id, founded.group_info, founded.ratchet_tree),
                    ),
                    Err(_) => self.join(user),
                }
            }
            Event::Proposals {
                group_id,
                epoch,
                proposals,
                committer,
            } => {
                let fresh = session.group_id().as_deref() == Some(group_id.as_slice())
                    && session.epoch() == Some(epoch)
                    && client.seen.as_ref() != Some(&(group_id.clone(), epoch));
                if fresh && !faulty && !self.dated(skew, &proposals) {
                    self.join(user);
                    return;
                }
                let Some(client) = self.clients.get_mut(&user) else {
                    return;
                };
                let Some(session) = client.session.as_mut() else {
                    return;
                };
                match session.proposals(&group_id, epoch, &proposals, committer, roster) {
                    Ok(submitted) => {
                        client.seen = Some((group_id, epoch));
                        if let Some(submitted) = submitted {
                            self.engage(user, submitted);
                        }
                    }
                    Err(Fault::Ignored) => {}
                    Err(Fault::Corrupt) => {
                        self.upload(user, Upload::Report(group_id, epoch));
                        self.join(user);
                    }
                    Err(Fault::Resync | Fault::Library) => self.join(user),
                }
            }
            Event::Commit {
                group_id,
                epoch,
                commit,
            } => {
                let concerned = session.group_id().as_deref() == Some(group_id.as_slice())
                    && session.epoch() == Some(epoch - 1);
                let blind = self
                    .unreadable
                    .get(&commit)
                    .is_some_and(|victims| victims.contains(&user));
                let original = self.forged.get(&commit).filter(|_| faulty);
                let read = if concerned && blind {
                    Err(Fault::Corrupt)
                } else {
                    session.commit(&group_id, epoch, original.unwrap_or(&commit))
                };
                self.read(user, &group_id, epoch, read);
            }
            Event::Welcome {
                group_id,
                epoch,
                welcome,
                confirmation_tag,
            } => {
                let read = session
                    .welcome(&group_id, epoch, &welcome, &confirmation_tag)
                    .map(|()| Applied::Advanced);
                self.read(user, &group_id, epoch, read);
            }
            Event::Rejected {
                submission,
                reason,
                expected_epoch,
            } => self.refused(user, submission, reason, expected_epoch),
            Event::Reset => self.join(user),
        }
    }

    fn read(&mut self, user: u64, group_id: &[u8], epoch: u64, read: Result<Applied, Fault>) {
        match read {
            Ok(Applied::Advanced) => self.misreport(user, group_id, epoch),
            Ok(Applied::Removed) => self.join(user),
            Err(Fault::Ignored) => {}
            Err(fault) => {
                if fault == Fault::Corrupt {
                    self.upload(user, Upload::Report(group_id.to_vec(), epoch));
                }
                self.join(user);
            }
        }
    }

    fn refused(
        &mut self,
        user: u64,
        submission: Submission,
        reason: Reason,
        expected: Option<u64>,
    ) {
        let ms = self.ms;
        let Some(client) = self.clients.get_mut(&user) else {
            return;
        };
        let reached = client.session.as_ref().and_then(Session::epoch);
        match (submission, reason) {
            (Submission::Failure, _) => {}
            (
                Submission::KeyPackage,
                Reason::Unsupported | Reason::GroupFull | Reason::NotInVoice,
            ) => {
                client.session = None;
                client.timer = None;
            }
            (Submission::KeyPackage, _) => self.retry(user, ms + RETRY),
            (Submission::Commit, Reason::StaleEpoch)
                if expected.is_some() && expected == reached => {}
            (
                Submission::Commit,
                Reason::StaleEpoch | Reason::NotDesignated | Reason::RateLimited,
            ) => {
                if let Some(session) = client.session.as_mut() {
                    session.rejected().expect("a commit taken back");
                }
            }
            (Submission::Commit, Reason::Invalid) if !client.faulty => {
                let admitted = client
                    .session
                    .as_ref()
                    .filter(|session| session.status() == Status::Committing)
                    .and_then(|session| Some((session.group_id()?, session.admission()?)))
                    .filter(|_| !(self.outdated && user.is_multiple_of(2)));
                if let Some((group_id, epoch)) = admitted {
                    self.upload(user, Upload::Report(group_id, epoch));
                }
                self.join(user);
            }
            _ if client.faulty && client.conduct.malformed => {}
            _ => self.join(user),
        }
    }

    fn answer(&mut self, user: u64, upload: Upload) {
        let client = &self.clients[&user];
        if client.faulty && client.conduct.delay > 0 {
            let (at, instance) = (self.ms + client.conduct.delay, client.instance);
            self.plan(at, Due::Send(user, instance, upload));
        } else {
            self.upload(user, upload);
        }
    }

    fn engage(&mut self, user: u64, submitted: Submitted) {
        let Submitted {
            epoch,
            mut commit,
            mut welcome,
        } = submitted;
        let client = &self.clients[&user];
        let conduct = client.conduct;
        if client.faulty {
            if conduct.silent {
                return;
            }
            if conduct.declines {
                self.join(user);
                return;
            }
            if conduct.spoils_welcome {
                welcome = welcome.as_deref().map(flip);
            }
            if conduct.spoils_commit {
                let altered = flip(&commit);
                self.forged.insert(altered.clone(), commit);
                commit = altered;
            } else if conduct.spoils_for_some {
                let every = self.dice.roll(3) == 0;
                let victims = self
                    .clients
                    .iter()
                    .filter(|(_, client)| !client.faulty)
                    .filter(|_| every || self.dice.roll(2) == 0)
                    .map(|(user, _)| *user)
                    .collect();
                self.unreadable.insert(commit.clone(), victims);
            }
            if conduct.malformed {
                commit = vec![7; 64];
            }
        }
        self.answer(user, Upload::Commit(epoch, commit, welcome));
    }

    fn open(&mut self, user: u64, faulty: bool, lag: u64, skew: i64, old: Option<&Client>) {
        self.sequence += 1;
        let client = Client {
            instance: self.sequence,
            faulty,
            stopped: false,
            session: None,
            published: Vec::new(),
            timer: None,
            woken: 0,
            lag,
            skew,
            pause: None,
            last: 0,
            conduct: old.map(|old| old.conduct).unwrap_or_default(),
            seen: None,
            entered: old.map_or(self.ms, |old| old.entered),
            outside: old.map_or(0, |old| old.outside),
        };
        self.clients.insert(user, client);
        self.join(user);
    }

    fn act(&mut self, act: Act) {
        match act {
            Act::Enter {
                user,
                faulty,
                lag,
                skew,
            } => {
                if !self.clients.contains_key(&user) {
                    if faulty {
                        self.bad.insert(user);
                    }
                    self.present.push((user, self.now()));
                    self.open(user, faulty, lag, skew, None);
                }
            }
            Act::Leave(user) => {
                self.present.retain(|(there, _)| *there != user);
                self.departures.push(self.ms);
                self.clients.remove(&user);
            }
            Act::Reload(user) => {
                if let Some(old) = self.clients.remove(&user) {
                    self.open(user, old.faulty, old.lag, old.skew, Some(&old));
                }
            }
            Act::Resync(user) => self.join(user),
            Act::Stop(user) => {
                if let Some(client) = self.clients.get_mut(&user) {
                    client.stopped = true;
                    client.session = None;
                    client.timer = None;
                }
            }
            Act::Pause { user, until, lag } => {
                if let Some(client) = self.clients.get_mut(&user) {
                    client.pause = Some((until, lag));
                }
            }
            Act::Behave(user, conduct) => {
                if let Some(client) = self.clients.get_mut(&user) {
                    client.conduct = conduct;
                }
            }
        }
    }

    fn run_until(&mut self, end: u64) {
        while let Some(entry) = self.agenda.first_entry() {
            let at = entry.key().0;
            if at > end || self.flooded {
                break;
            }
            let due = entry.remove();
            self.ms = self.ms.max(at);
            match due {
                Due::Tick => self.tick(),
                Due::Act(act) => self.act(act),
                Due::Receive(user, instance, outgoing, roster) => {
                    let second = self.ms / 1_000;
                    if self.burst.0 != second {
                        self.burst = (second, 0);
                    }
                    self.burst.1 += 1;
                    self.flooded = self.burst.1 > MESSAGES_PER_SECOND_MAX;
                    if self.same(user, instance) {
                        self.receive(user, *outgoing, &roster);
                    }
                }
                Due::Send(user, instance, upload) => {
                    if self.same(user, instance) {
                        self.upload(user, upload);
                    }
                }
                Due::Timer(user, instance) => {
                    let ms = self.ms;
                    let armed = self
                        .clients
                        .get_mut(&user)
                        .filter(|client| client.instance == instance && client.timer == Some(ms));
                    if let Some(client) = armed {
                        client.timer = None;
                        client.woken = ms;
                        self.join(user);
                    }
                }
            }
        }
        self.ms = self.ms.max(end);
    }

    fn same(&self, user: u64, instance: u64) -> bool {
        self.clients
            .get(&user)
            .is_some_and(|client| client.instance == instance)
    }

    fn inside(&self, client: &Client) -> bool {
        let (Some(room), Some(session)) = (&self.room, &client.session) else {
            return false;
        };
        room.epoch().is_some()
            && session.epoch() == room.epoch()
            && session.group_id() == room.group_id()
    }

    fn shared(&self) -> bool {
        let capable: Vec<&Client> = self.clients.values().filter(|one| one.capable()).collect();
        let keys: BTreeSet<Option<Vec<u8>>> = capable
            .iter()
            .map(|client| client.session.as_ref().and_then(Session::authenticator))
            .collect();
        keys.len() == 1 && capable.iter().all(|client| self.inside(client))
    }

    fn sound(&self) -> bool {
        let secrets: BTreeSet<Option<Vec<u8>>> = self
            .clients
            .values()
            .filter(|client| client.capable())
            .filter_map(|client| client.session.as_ref())
            .map(|session| session.export_secret("recovery", 32))
            .collect();
        let members = self.room.as_ref().map(Room::members).unwrap_or_default();
        secrets.len() == 1
            && !secrets.contains(&None)
            && members.iter().all(|user| self.clients.contains_key(user))
    }

    fn watch(&mut self, end: u64) -> Option<u64> {
        let mut last = None;
        while self.ms < end && !self.flooded {
            self.run_until(self.ms + SAMPLE);
            if !self.shared() {
                last = Some(self.ms);
            }
            let ms = self.ms;
            let outside: Vec<u64> = self
                .clients
                .iter()
                .filter(|(_, client)| client.capable() && ms >= client.entered + 10_000)
                .filter(|(_, client)| !self.inside(client))
                .map(|(user, _)| *user)
                .collect();
            for user in outside {
                if let Some(client) = self.clients.get_mut(&user) {
                    client.outside += SAMPLE;
                }
            }
        }
        last
    }

    fn back(&self, from: u64, last: Option<u64>) -> Option<u64> {
        let agreed = self.shared() && !self.flooded && self.sound();
        agreed.then(|| last.map_or(0, |at| at.saturating_sub(from).div_ceil(1_000)))
    }

    fn returned(&mut self, from: u64, present: u64) -> Option<u64> {
        let last = self.watch(from + (bound(present) + 120) * 1_000);
        self.back(from, last)
    }

    fn settle(&mut self, limit: u64) -> Option<u64> {
        let from = self.ms;
        let mut last = self.watch(from + 60_000.min(limit * 1_000));
        if !self.shared() {
            last = self.watch(from + limit * 1_000);
        }
        self.back(from, last)
    }

    fn failing(&self) -> u64 {
        self.clients.values().filter(|one| !one.capable()).count() as u64
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Clocks {
    Right,
    Off,
}

struct Script {
    acts: Vec<(u64, Act)>,
    departure: u64,
    after: Vec<Act>,
}

fn conduct(dice: &mut Dice) -> Conduct {
    let mut conduct = Conduct {
        misreports: dice.roll(2) == 0,
        silent: dice.roll(6) == 0,
        never_founds: dice.roll(5) == 0,
        declines: dice.roll(10) == 0,
        malformed: dice.roll(12) == 0,
        delay: match dice.roll(8) {
            0 => 4_900,
            1 => 5_800,
            _ => 0,
        },
        ..Conduct::default()
    };
    match dice.roll(6) {
        0 => conduct.spoils_commit = true,
        1 => conduct.spoils_welcome = true,
        2 | 3 => conduct.spoils_for_some = true,
        4 => {
            conduct.spoils_commit = true;
            conduct.spoils_welcome = true;
        }
        _ => {}
    }
    conduct
}

fn person(dice: &mut Dice, clocks: Clocks, steady: bool) -> (u64, i64) {
    let lag = match dice.roll(20) {
        0..=10 => 20 + dice.roll(380),
        11..=14 => 400 + dice.roll(2_600),
        15..=17 => 3_000 + dice.roll(1_800),
        _ if steady => 20 + dice.roll(380),
        _ => 5_500 + dice.roll(6_500),
    };
    let skews = [
        -3 * DAY,
        -5 * HOUR,
        -2 * HOUR,
        -61 * 60,
        -45 * 60,
        20 * 60,
        45 * 60,
        2 * HOUR,
        3 * DAY,
    ];
    let skew = if clocks == Clocks::Off && dice.roll(3) == 0 {
        skews[dice.roll(9) as usize]
    } else {
        0
    };
    (lag, skew)
}

fn script(seed: u64, present: u64, faulty: u64, clocks: Clocks, brevity: u64) -> Script {
    let start = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (present << 40) ^ (faulty << 48) | 1;
    let mut dice = Dice(start);
    for _ in 0..8 {
        dice.roll(2);
    }
    let enter = |user: u64, faulty: bool, (lag, skew): (u64, i64)| Act::Enter {
        user,
        faulty,
        lag,
        skew,
    };
    let mut acts: Vec<(u64, Act)> = Vec::new();
    let mut people: BTreeMap<u64, (u64, i64)> = BTreeMap::new();
    let mut bad: Vec<u64> = (101..101 + faulty).collect();
    let mut good: Vec<u64> = (1..=2 + dice.roll(present - 1)).collect();
    let anchor = dice.pick(&good);
    let mut stopped: BTreeSet<u64> = BTreeSet::new();
    let mut order: Vec<u64> = good.iter().chain(&bad).copied().collect();
    for at in (1..order.len()).rev() {
        order.swap(at, dice.roll(at as u64 + 1) as usize);
    }
    let mut ms = 0;
    for user in order {
        let one = if bad.contains(&user) {
            (20 + dice.roll(200), 0)
        } else {
            person(&mut dice, clocks, user == anchor)
        };
        people.insert(user, one);
        acts.push((ms, enter(user, bad.contains(&user), one)));
        ms += 1 + dice.roll(4_000);
    }
    let mut next = present + 1;
    let end = ms + (60_000 + dice.roll(120_000)) / brevity;
    let tempers: BTreeMap<u64, u64> = bad
        .iter()
        .map(|user| (*user, [2, 6, 15][dice.roll(3) as usize]))
        .collect();
    let mut away: Vec<(u64, u64, bool)> = Vec::new();
    while ms < end {
        ms += 500 + dice.roll(1_000);
        let (back, still): (Vec<_>, Vec<_>) = away.into_iter().partition(|(at, ..)| *at <= ms);
        away = still;
        for (_, user, faulty) in back {
            acts.push((ms, enter(user, faulty, people[&user])));
            if faulty { &mut bad } else { &mut good }.push(user);
        }
        for user in bad.clone() {
            if dice.roll(12) == 0 {
                let at = ms + dice.roll(400);
                acts.push((at, Act::Behave(user, conduct(&mut dice))));
            }
            if dice.roll(tempers[&user]) == 0 {
                acts.push((ms + dice.roll(400), Act::Resync(user)));
            }
            if dice.roll(40) == 0 {
                acts.push((ms + 450, Act::Leave(user)));
                bad.retain(|other| *other != user);
                away.push((ms + 1_000 + dice.roll(8_000), user, true));
            }
        }
        if dice.roll(10) != 0 {
            continue;
        }
        let user = dice.pick(&good);
        let at = ms + dice.roll(400);
        let expected = good.len() + away.iter().filter(|(_, _, faulty)| !faulty).count();
        match dice.roll(20) {
            0..=5 => acts.push((at, Act::Reload(user))),
            6..=8 => acts.push((at, Act::Resync(user))),
            9..=11 if good.len() > 2 => {
                acts.push((at, Act::Leave(user)));
                good.retain(|other| *other != user);
                stopped.remove(&user);
                away.push((ms + 1_000 + dice.roll(10_000), user, false));
            }
            12..=14 if expected < present as usize => {
                let one = person(&mut dice, clocks, false);
                people.insert(next, one);
                acts.push((at, enter(next, false, one)));
                good.push(next);
                next += 1;
            }
            15..=16 if user != anchor => {
                acts.push((at, Act::Stop(user)));
                stopped.insert(user);
            }
            17..=19 => {
                let until = at + 2_000 + dice.roll(10_000);
                let lag = 5_200 + dice.roll(5_000);
                acts.push((at, Act::Pause { user, until, lag }));
            }
            _ => {}
        }
    }
    for (at, user, _) in away.into_iter().filter(|(_, _, faulty)| !faulty) {
        acts.push((at.max(ms), enter(user, false, people[&user])));
        good.push(user);
        ms = ms.max(at);
    }
    while good.len() > present as usize {
        let at = good.iter().position(|user| *user != anchor);
        ms += dice.roll(2_000);
        acts.push((ms, Act::Leave(good.remove(at.expect("somebody else")))));
    }
    while good.len() < present as usize {
        let one = person(&mut dice, clocks, false);
        people.insert(next, one);
        ms += dice.roll(2_000);
        acts.push((ms, enter(next, false, one)));
        good.push(next);
        next += 1;
    }
    let departure = ms + dice.roll(3_000);
    acts.extend(bad.iter().map(|user| (departure, Act::Leave(*user))));
    let mut steady: Vec<u64> = good
        .iter()
        .copied()
        .filter(|user| !stopped.contains(user) && people[user].0 <= SLOWEST_CAPABLE)
        .collect();
    let mut after = Vec::new();
    for turn in 0..4 {
        match (turn + dice.roll(2)) % 3 {
            0 => {
                after.push(enter(next, false, person(&mut dice, clocks, true)));
                steady.push(next);
                next += 1;
            }
            2 if steady.len() > 2 => {
                let gone = dice.pick(&steady);
                steady.retain(|user| *user != gone);
                after.push(Act::Leave(gone));
            }
            _ => after.push(Act::Reload(dice.pick(&steady))),
        }
    }
    for (at, act) in &mut acts {
        if let Act::Pause { until, .. } = act {
            *until = (*until).min(departure.saturating_sub(10_300)).max(*at);
        }
    }
    acts.sort_by_key(|(at, _)| *at);
    Script {
        acts,
        departure,
        after,
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Verdict {
    pub(crate) bound: u64,
    pub(crate) back: Option<u64>,
    pub(crate) wait: u64,
    pub(crate) failing: u64,
    pub(crate) events: Vec<(Option<u64>, u64)>,
    pub(crate) wrongs: Wrongs,
}

impl Verdict {
    pub(crate) fn holds(&self) -> bool {
        self.back.is_some_and(|back| back <= self.bound)
            && self.events.iter().all(|(back, _)| back.is_some())
            && self.wrongs == Wrongs::default()
    }

    pub(crate) fn within_the_closer_estimate(&self) -> bool {
        self.back
            .is_some_and(|back| back <= self.wait + 25 + 18 * self.failing)
            && self
                .events
                .iter()
                .all(|(back, failing)| back.is_some_and(|back| back <= 16 + 11 * failing))
    }
}

pub(crate) fn play_among(
    seed: u64,
    present: u64,
    faulty: u64,
    clocks: Clocks,
    brevity: u64,
    outdated: bool,
) -> Verdict {
    let script = script(seed, present, faulty, clocks, brevity);
    let mut world = World::new(seed);
    world.outdated = outdated;
    for (at, act) in script.acts {
        world.act_at(at, act);
    }
    world.run_until(script.departure);
    let mut verdict = Verdict {
        bound: bound(present),
        failing: world.failing(),
        back: world.returned(script.departure, present),
        wait: 0,
        events: Vec::new(),
        wrongs: world.wrongs,
    };
    if verdict.back.is_none() {
        return verdict;
    }
    verdict.wait = world
        .clients
        .values()
        .filter(|client| client.capable())
        .map(|client| client.woken.saturating_sub(script.departure))
        .max()
        .unwrap_or(0)
        .div_ceil(1_000);
    for act in script.after {
        world.act(act);
        let back = world.settle(verdict.bound);
        verdict.events.push((back, world.failing()));
    }
    verdict.wrongs = world.wrongs;
    verdict
}

fn assert_everybody_recovers(games: &[(u64, u64, u64)], clocks: Clocks) {
    assert_everybody_recovers_among(games, clocks, false);
}

fn assert_everybody_recovers_among(games: &[(u64, u64, u64)], clocks: Clocks, outdated: bool) {
    for (seed, present, faulty) in games.iter().copied() {
        let verdict = play_among(seed, present, faulty, clocks, 4, outdated);
        if !verdict.within_the_closer_estimate() {
            println!("seed {seed} goes past the closer estimate: {verdict:?}");
        }
        assert!(
            verdict.holds(),
            "seed {seed}, {present} present, {faulty} faulty, clocks {clocks:?}: {verdict:?}"
        );
    }
}

fn assert_back_in_time(world: &mut World, from: u64, present: u64) {
    world.run_until(from);
    let back = world.returned(from, present);
    assert!(
        back.is_some_and(|back| back <= bound(present)),
        "back after {back:?} s, {} s allowed",
        bound(present)
    );
}

const DEPARTURE: u64 = 140_000;

fn disturbed(skew: i64) -> World {
    let mut world = World::new(1);
    for user in 1..=5u64 {
        let own = if user == 5 { skew } else { 0 };
        world.enter_at(
            user * 1_000,
            user,
            [3, 4].contains(&user),
            40 + user * 10,
            own,
        );
    }
    let misreports = Conduct {
        misreports: true,
        ..Conduct::default()
    };
    for user in [3, 4] {
        world.act_at(70_000, Act::Behave(user, misreports));
        world.act_at(70_000 + user * 1_000, Act::Resync(user));
        world.act_at(80_000, Act::Behave(user, Conduct::default()));
        world.act_at(DEPARTURE, Act::Leave(user));
    }
    world.act_at(DEPARTURE, Act::Resync(5));
    world
}

fn assert_two_people_agree_at_once(skew: i64) {
    let mut world = World::new(1);
    world.enter_at(0, 9, false, 60, skew);
    world.enter_at(3_000, 1, false, 50, 0);
    assert_back_in_time(&mut world, 3_000, 2);
    for client in world.clients.values() {
        assert_eq!(client.published.len(), 1);
    }
}

#[test]
fn everybody_able_to_agree_shares_an_epoch_within_the_bound_once_the_faulty_have_left() {
    assert_everybody_recovers(
        &[(40, 3, 3), (171, 2, 2), (312, 2, 3), (2, 5, 1)],
        Clocks::Right,
    );
}

#[test]
fn everybody_able_to_agree_shares_an_epoch_within_the_bound_whatever_their_clocks_say() {
    assert_everybody_recovers(
        &[(242, 2, 2), (498, 2, 3), (357, 3, 2), (1, 5, 1)],
        Clocks::Off,
    );
}

#[test]
fn everybody_able_to_agree_shares_an_epoch_within_the_bound_beside_clients_that_report_less() {
    assert_everybody_recovers_among(&[(40, 3, 3), (357, 3, 2), (2, 5, 1)], Clocks::Off, true);
}

#[test]
fn two_people_agree_again_beside_one_who_stops_answering_as_the_faulty_leave() {
    let mut world = disturbed(0);
    world.act_at(DEPARTURE, Act::Stop(5));
    assert_back_in_time(&mut world, DEPARTURE, 3);
}

#[test]
fn three_people_agree_again_when_one_of_their_clocks_is_two_hours_behind() {
    assert_back_in_time(&mut disturbed(-2 * HOUR), DEPARTURE, 3);
}

#[test]
fn two_people_agree_at_once_when_the_first_one_s_clock_is_two_hours_behind() {
    assert_two_people_agree_at_once(-2 * HOUR);
}

#[test]
fn two_people_agree_at_once_when_the_first_one_s_clock_is_two_hours_ahead() {
    assert_two_people_agree_at_once(2 * HOUR);
}

#[test]
fn one_faulty_participant_alone_with_the_others_barely_delays_them() {
    let misreports = Conduct {
        misreports: true,
        ..Conduct::default()
    };
    let silent = Conduct {
        silent: true,
        ..misreports
    };
    let mut world = World::new(1);
    for user in 1..=4u64 {
        world.enter_at(user * 100, user, user > 2, 40, 0);
    }
    for user in [3, 4] {
        world.act_at(1_000, Act::Behave(user, misreports));
        world.act_at(20_000, Act::Behave(user, silent));
        for turn in 0..14 {
            world.act_at(2_000 + turn * 15_000 + user, Act::Resync(user));
        }
    }
    world.act_at(30_000, Act::Leave(3));
    world.run_until(30_000);
    world.watch(210_000);
    for user in [1, 2] {
        assert!(world.clients[&user].outside <= 18_000);
    }
}
