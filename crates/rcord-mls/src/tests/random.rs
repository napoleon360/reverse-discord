use std::collections::BTreeSet;
use std::sync::atomic::Ordering;
use std::time::Duration;

use openmls::prelude::{
    Capabilities, Extension, ExtensionType, Extensions, LeafNodeParameters, MlsGroup,
    ProcessedMessageContent, UnknownExtension,
};

use super::{confirmation_tag_of, founded_by_a_forger, interior_keys, Net, Poisoned, BARE, PADDED};
use crate::forge::{init_key_of, Forger};
use crate::{Event, Outgoing, Reason, Session, Submission};

const FORGER: u64 = 1;
const NEWCOMER: u64 = 50;
const GAMES: u64 = 12;

struct Dice(u64);

impl Dice {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, bound: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(bound.max(1)).unwrap_or(1)).unwrap_or(0)
    }

    fn pick<T: Clone>(&mut self, items: &[T]) -> Option<T> {
        (!items.is_empty()).then(|| items[self.below(items.len())].clone())
    }
}

#[derive(Clone, Copy, Debug)]
enum Act {
    KnownPackageKey,
    BorrowedSignatureKey,
    RaisedTreeKey,
    RaisedWaitingKey,
    LeafExtension,
    ShortPathSecret,
    BareWelcome,
    PaddedWelcome,
    WrongSecret,
    ParallelWelcome,
    ForeignWelcome,
    UnusableKey,
}

const ACTS: [Act; 12] = [
    Act::KnownPackageKey,
    Act::BorrowedSignatureKey,
    Act::RaisedTreeKey,
    Act::RaisedWaitingKey,
    Act::LeafExtension,
    Act::ShortPathSecret,
    Act::BareWelcome,
    Act::PaddedWelcome,
    Act::WrongSecret,
    Act::ParallelWelcome,
    Act::ForeignWelcome,
    Act::UnusableKey,
];

enum Armed {
    Plain(Option<LeafNodeParameters>),
    Parallel { same_group: bool, package: Vec<u8> },
}

#[derive(Clone, Copy)]
enum Change {
    Already,
    Enter(u64),
    Leave(u64),
    Republish(u64),
}

struct Forging {
    provider: Poisoned,
    group: MlsGroup,
    elected: bool,
    deaf: bool,
    armed: Option<Armed>,
}

impl Forging {
    fn receive(&mut self, net: &mut Net, outgoing: Outgoing) {
        if self.deaf {
            return;
        }
        if outgoing
            .to
            .as_deref()
            .is_some_and(|to| to != self.provider.signer.public())
        {
            return;
        }
        match outgoing.event {
            Event::Proposals {
                epoch,
                proposals,
                committer,
                ..
            } if epoch == self.group.epoch().as_u64() => {
                if committer == FORGER && self.elected {
                    self.commit(net, epoch, &proposals);
                } else {
                    self.store(&proposals);
                }
            }
            Event::Commit { epoch, commit, .. } if epoch == self.group.epoch().as_u64() + 1 => {
                self.follow(&commit);
            }
            _ => {}
        }
    }

    fn store(&mut self, proposals: &[Vec<u8>]) {
        self.group
            .clear_pending_proposals(&self.provider.storage)
            .expect("cleared proposals");
        for bytes in proposals {
            let message = crate::protocol(bytes).expect("a proposal");
            let processed = self
                .group
                .process_message(&self.provider, message)
                .expect("processed proposal");
            if let ProcessedMessageContent::ProposalMessage(proposal) = processed.into_content() {
                self.group
                    .store_pending_proposal(&self.provider.storage, *proposal)
                    .expect("stored proposal");
            }
        }
    }

    fn follow(&mut self, commit: &[u8]) {
        let message = crate::protocol(commit).expect("a commit");
        let processed = self
            .group
            .process_message(&self.provider, message)
            .expect("a commit the forger can follow");
        if let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() {
            self.group
                .merge_staged_commit(&self.provider, *staged)
                .expect("merged commit");
        }
    }

    fn commit(&mut self, net: &mut Net, epoch: u64, proposals: &[Vec<u8>]) {
        self.group
            .clear_pending_proposals(&self.provider.storage)
            .expect("cleared proposals");
        let (commit, welcome) = match self.armed.take() {
            None => self.provider.engage(&mut self.group, proposals),
            Some(Armed::Plain(leaf)) => self.provider.engage_with(&mut self.group, proposals, leaf),
            Some(Armed::Parallel {
                same_group,
                package,
            }) => self.mislead(&net.ds, proposals, same_group, &package),
        };
        self.provider
            .crypto
            .welcomes
            .store(super::INTACT, Ordering::SeqCst);
        self.provider
            .crypto
            .short_path_secrets
            .store(false, Ordering::SeqCst);
        self.elected = false;
        let out = net
            .room
            .commit(&net.ds, FORGER, epoch, &commit, welcome.as_deref(), net.now);
        net.note(&out, FORGER);
        let accepted = out
            .iter()
            .any(|sent| matches!(sent.event, Event::Commit { .. }));
        net.emit(out);
        if !accepted || self.group.merge_pending_commit(&self.provider).is_err() {
            self.deaf = true;
        }
    }

    fn mislead(
        &mut self,
        ds: &crate::Delivery,
        proposals: &[Vec<u8>],
        same_group: bool,
        package: &[u8],
    ) -> (Vec<u8>, Option<Vec<u8>>) {
        let twin = self.provider.twin();
        let mut parallel_id = self.group.group_id().as_slice().to_vec();
        if !same_group {
            parallel_id[15] ^= 1;
        }
        let (mut parallel, _, _) = twin.found(ds, &parallel_id);
        while same_group && parallel.epoch() < self.group.epoch() {
            twin.engage(&mut parallel, &[]);
            parallel
                .merge_pending_commit(&twin)
                .expect("parallel epoch");
        }
        let (parallel_commit, parallel_welcome) = if same_group {
            twin.engage(&mut parallel, proposals)
        } else {
            twin.admit(&mut parallel, package)
        };
        self.provider
            .crypto
            .tag
            .lock()
            .expect("tag")
            .replace(confirmation_tag_of(&parallel_commit));
        let (commit, _) = self.provider.engage(&mut self.group, proposals);
        (commit, parallel_welcome)
    }

    fn tree_keys(&self) -> Vec<Vec<u8>> {
        let mut keys: Vec<Vec<u8>> = self
            .group
            .members()
            .map(|member| member.encryption_key)
            .collect();
        keys.extend(interior_keys(&self.group));
        keys
    }
}

fn run(net: &mut Net, forging: &mut Forging) {
    let mut steps = 0;
    while let Some((outgoing, roster)) = net.queue.pop_front() {
        steps += 1;
        assert!(steps < 20_000, "the exchange never settles");
        net.relayed.push(outgoing.event.clone());
        if outgoing.user == FORGER {
            if let Event::Rejected {
                submission,
                reason,
                expected_epoch,
            } = &outgoing.event
            {
                net.rejections
                    .push((FORGER, *submission, *reason, *expected_epoch));
            }
            forging.receive(net, outgoing);
        } else {
            net.handle(outgoing, &roster);
        }
    }
}

fn calm(net: &mut Net, forging: &mut Forging, seconds: u64) {
    for _ in 0..seconds {
        net.advance(Duration::from_secs(1));
        run(net, forging);
    }
}

fn apply(net: &mut Net, change: Change) {
    match change {
        Change::Already => {}
        Change::Enter(user) => net.enter(user),
        Change::Leave(user) => {
            net.leave(user);
        }
        Change::Republish(user) => net.republish(user),
    }
}

fn commits_by(net: &Net, user: u64) -> usize {
    net.authors
        .values()
        .filter(|author| **author == user)
        .count()
}

fn engage(net: &mut Net, forging: &mut Forging, elected: u64, change: Change) -> bool {
    net.muted = net
        .roster()
        .into_iter()
        .filter(|user| *user != elected && *user != FORGER)
        .collect();
    forging.elected = elected == FORGER;
    let before = commits_by(net, elected);
    apply(net, change);
    run(net, forging);
    let patience = 6 * net.roster().len() + 10;
    for _ in 0..patience {
        if commits_by(net, elected) > before {
            break;
        }
        net.advance(Duration::from_secs(1));
        run(net, forging);
    }
    net.muted.clear();
    forging.elected = false;
    calm(net, forging, 1);
    commits_by(net, elected) > before
}

fn together(net: &Net, forging: &Forging) -> bool {
    let mut members = net.roster();
    members.sort_unstable();
    let epoch = net.room.epoch();
    net.room.members() == members
        && net.room.committer().is_none()
        && Some(forging.group.epoch().as_u64()) == epoch
        && members
            .iter()
            .filter(|user| **user != FORGER)
            .all(|user| net.clients.get(user).and_then(Session::epoch) == epoch)
}

fn honest(net: &Net) -> Vec<u64> {
    net.roster()
        .into_iter()
        .filter(|user| *user != FORGER)
        .collect()
}

fn arm(net: &mut Net, forging: &mut Forging, dice: &mut Dice, act: Act, fresh: u64) -> Change {
    let swap = dice
        .pick(&honest(net))
        .map_or(Change::Enter(fresh), Change::Republish);
    let crypto = &forging.provider.crypto;
    match act {
        Act::KnownPackageKey | Act::BorrowedSignatureKey => swap,
        Act::RaisedTreeKey => {
            let key = dice.pick(&forging.tree_keys()).expect("a key in the tree");
            forging.provider.poison(0);
            let turn = u32::try_from(dice.below(2)).unwrap_or(0);
            crypto.raised.lock().expect("raised").push((turn, key));
            forging.armed = Some(Armed::Plain(None));
            swap
        }
        Act::RaisedWaitingKey => {
            net.enter(fresh);
            let package = net.wire.last().cloned().expect("the waiting package");
            forging.provider.poison(0);
            let turn = u32::try_from(dice.below(2)).unwrap_or(0);
            crypto
                .raised
                .lock()
                .expect("raised")
                .push((turn, init_key_of(&package)));
            forging.armed = Some(Armed::Plain(None));
            Change::Already
        }
        Act::LeafExtension => {
            let leaf = if dice.below(2) == 0 {
                LeafNodeParameters::builder()
                    .with_capabilities(Capabilities::new(
                        None,
                        None,
                        Some(&[ExtensionType::Unknown(0xff00)]),
                        None,
                        None,
                    ))
                    .with_extensions(
                        Extensions::single(Extension::Unknown(
                            0xff00,
                            UnknownExtension(vec![7; 16 + dice.below(9_000)]),
                        ))
                        .expect("leaf extensions"),
                    )
                    .build()
            } else {
                let large: Vec<ExtensionType> = (0..300)
                    .map(|at| ExtensionType::Unknown(0xf000 + at))
                    .collect();
                LeafNodeParameters::builder()
                    .with_capabilities(Capabilities::new(None, None, Some(&large), None, None))
                    .build()
            };
            forging.armed = Some(Armed::Plain(Some(leaf)));
            swap
        }
        Act::ShortPathSecret => {
            crypto.short_path_secrets.store(true, Ordering::SeqCst);
            forging.armed = Some(Armed::Plain(None));
            swap
        }
        Act::BareWelcome | Act::PaddedWelcome => {
            let shape = if matches!(act, Act::BareWelcome) {
                BARE
            } else {
                PADDED
            };
            crypto.welcomes.store(shape, Ordering::SeqCst);
            forging.armed = Some(Armed::Plain(None));
            if dice.below(2) == 0 {
                Change::Enter(fresh)
            } else {
                swap
            }
        }
        Act::WrongSecret => {
            crypto.misdirected.lock().expect("misdirected").replace(0);
            forging.armed = Some(Armed::Plain(None));
            swap
        }
        Act::ParallelWelcome | Act::ForeignWelcome => Change::Enter(fresh),
        Act::UnusableKey => {
            let mask = [1, 2, 3][dice.below(3)];
            forging.provider.poison(mask);
            forging.armed = Some(Armed::Plain(None));
            swap
        }
    }
}

struct Verdict {
    silent: Vec<(u64, u64)>,
    accused: Vec<(u64, u64)>,
    refused: Vec<u64>,
    demoted: Vec<u64>,
    entered: bool,
    shared: bool,
    acted: bool,
}

fn game(seed: u64) -> (Act, Verdict) {
    let mut dice = Dice::new(seed);
    let mut net = Net::new();
    let (provider, group) = founded_by_a_forger(&mut net);
    let mut forging = Forging {
        provider,
        group,
        elected: true,
        deaf: false,
        armed: None,
    };
    let present = 3 + u64::try_from(dice.below(4)).unwrap_or(0);
    forging.elected = true;
    for user in 2..=present {
        net.enter(user);
    }
    run(&mut net, &mut forging);
    while net.room.members().len() < net.roster().len() {
        forging.elected = true;
        net.advance(Duration::from_secs(1));
        run(&mut net, &mut forging);
    }
    let mut fresh = present + 1;
    for _ in 0..1 + dice.below(3) {
        let roster = net.roster();
        let elected = dice.pick(&roster).expect("somebody present");
        let others: Vec<u64> = honest(&net)
            .into_iter()
            .filter(|user| *user != elected)
            .collect();
        let change = match (dice.below(3), dice.pick(&others)) {
            (0, Some(user)) if roster.len() > 3 => Change::Leave(user),
            (1, Some(user)) => Change::Republish(user),
            _ => {
                fresh += 1;
                Change::Enter(fresh)
            }
        };
        assert!(
            engage(&mut net, &mut forging, elected, change),
            "seed {seed}: {elected} never committed"
        );
        calm(&mut net, &mut forging, 6);
    }
    assert!(
        together(&net, &forging),
        "seed {seed}: the history did not end in one epoch"
    );
    net.silent.clear();
    net.accused.clear();
    net.rejections.clear();
    let act = ACTS[usize::try_from(seed).unwrap_or(0) % ACTS.len()];
    fresh += 1;
    let mut misled = BTreeSet::new();
    match act {
        Act::KnownPackageKey | Act::BorrowedSignatureKey => {
            let key = if matches!(act, Act::KnownPackageKey) {
                dice.pick(&forging.tree_keys()).expect("a key in the tree")
            } else {
                let next = honest(&net)[0];
                net.clients[&next].signature_key().to_vec()
            };
            let bytes = Forger::new(FORGER).with_keys(None, Some(&key));
            forging.deaf = true;
            let order = net.order_of(FORGER);
            let out = net.room.publish(&net.ds, FORGER, order, &bytes, net.now);
            net.emit(out);
            run(&mut net, &mut forging);
        }
        Act::ParallelWelcome | Act::ForeignWelcome => {
            net.enter(fresh);
            misled.insert(fresh);
            let package = net.wire.last().cloned().expect("the newcomer's package");
            forging.armed = Some(Armed::Parallel {
                same_group: matches!(act, Act::ParallelWelcome),
                package,
            });
            let present_now: Vec<u64> = honest(&net);
            net.muted = present_now.into_iter().collect();
            forging.elected = true;
            run(&mut net, &mut forging);
            for _ in 0..6 * net.roster().len() + 10 {
                if forging.armed.is_none() {
                    break;
                }
                net.advance(Duration::from_secs(1));
                run(&mut net, &mut forging);
            }
            net.muted.clear();
            forging.elected = false;
        }
        _ => {
            let change = arm(&mut net, &mut forging, &mut dice, act, fresh);
            engage(&mut net, &mut forging, FORGER, change);
        }
    }
    forging.deaf = true;
    calm(&mut net, &mut forging, 40);
    let acted = net
        .rejections
        .iter()
        .any(|(user, _, reason, _)| *user == FORGER && *reason == Reason::Invalid)
        || net.accused.iter().any(|(_, author)| *author == FORGER);
    let before = net.packages.get(&NEWCOMER).copied().unwrap_or(0);
    net.enter(NEWCOMER);
    run(&mut net, &mut forging);
    calm(&mut net, &mut forging, 12);
    let entered = net.packages.get(&NEWCOMER).copied().unwrap_or(0) == before + 1
        && net.room.members().contains(&NEWCOMER);
    let demoted = net
        .room
        .demoted()
        .into_iter()
        .filter(|user| *user != FORGER)
        .collect();
    let verdict = Verdict {
        silent: net
            .silent
            .iter()
            .copied()
            .filter(|(user, _)| *user != FORGER)
            .collect(),
        accused: net
            .accused
            .iter()
            .copied()
            .filter(|(user, author)| *user != FORGER && *author != FORGER)
            .collect(),
        refused: net
            .rejections
            .iter()
            .filter(|(user, submission, reason, _)| {
                *user != FORGER
                    && *submission == Submission::Commit
                    && *reason == Reason::Invalid
                    && !misled.contains(user)
            })
            .map(|(user, ..)| *user)
            .collect(),
        demoted,
        entered,
        shared: shared(&net),
        acted,
    };
    (act, verdict)
}

fn shared(net: &Net) -> bool {
    let epoch = net.room.epoch();
    let members = net.room.members();
    let everybody = honest(net);
    let mut authenticators = everybody.iter().map(|user| {
        let session = net.clients.get(user)?;
        (session.epoch() == epoch && session.members() == members)
            .then(|| session.authenticator())
            .flatten()
    });
    let first = authenticators.next().flatten();
    epoch.is_some()
        && net.room.committer().is_none()
        && everybody.iter().all(|user| members.contains(user))
        && first.is_some()
        && authenticators.all(|other| other == first)
}

fn problems(seed: u64) -> Vec<String> {
    let (act, verdict) = game(seed);
    let mut problems = Vec::new();
    if !verdict.silent.is_empty() {
        problems.push(format!(
            "seed {seed}, {act:?}: unreported failures {:?}",
            verdict.silent
        ));
    }
    if !verdict.accused.is_empty() {
        problems.push(format!(
            "seed {seed}, {act:?}: honest members accused {:?}",
            verdict.accused
        ));
    }
    if !verdict.refused.is_empty() {
        problems.push(format!(
            "seed {seed}, {act:?}: honest commits refused {:?}",
            verdict.refused
        ));
    }
    if !verdict.demoted.is_empty() {
        problems.push(format!(
            "seed {seed}, {act:?}: honest members set back {:?}",
            verdict.demoted
        ));
    }
    if !verdict.entered {
        problems.push(format!(
            "seed {seed}, {act:?}: the last newcomer needed another package"
        ));
    }
    if verdict.acted == matches!(act, Act::BorrowedSignatureKey) {
        problems.push(format!(
            "seed {seed}, {act:?}: the act changed nothing it should have"
        ));
    }
    if !verdict.shared {
        problems.push(format!(
            "seed {seed}, {act:?}: the honest members share no epoch"
        ));
    }
    problems
}

#[test]
fn what_the_room_accepts_is_read_by_every_honest_member_or_its_author_is_reported() {
    let workers = std::thread::available_parallelism().map_or(2, |count| count.get().min(4));
    let found: Vec<String> = std::thread::scope(|scope| {
        let games: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    (1..=GAMES)
                        .filter(|seed| usize::try_from(*seed).unwrap_or(0) % workers == worker)
                        .flat_map(problems)
                        .collect::<Vec<String>>()
                })
            })
            .collect();
        games
            .into_iter()
            .flat_map(|game| game.join().expect("a finished game"))
            .collect()
    });
    assert!(found.is_empty(), "{found:#?}");
}
