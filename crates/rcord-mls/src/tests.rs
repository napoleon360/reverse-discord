use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use crate::client::validity;
use crate::forge::{init_key_of, Forger};
use crate::recovery::{usual, GROUP_VALUES};
use crate::{
    Applied, Delivery, Event, Fault, Outgoing, Reason, Room, Session, Status, Submission,
    COMMIT_SLOW, COMMIT_TIMEOUT, FOUNDING_RETRY, GROUP_MEMBERS_MAX, KEY_PACKAGE_CLOCK_TOLERANCE,
    KEY_PACKAGE_MAX_VALIDITY, REPORT_HISTORY, REPORT_WINDOW, SERVER_IDENTITY,
};

mod frames;
mod random;

const CHANNEL: u64 = 0x0123_4567_89ab_cdef;
const LABEL: &str = "rcord voice test";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Garble {
    Welcome,
    Commit,
}

fn flip_last(bytes: &[u8]) -> Vec<u8> {
    let mut altered = bytes.to_vec();
    if let Some(last) = altered.last_mut() {
        *last ^= 0x01;
    }
    altered
}

struct Net {
    ds: Delivery,
    room: Room,
    now: Instant,
    present: Vec<(u64, Instant)>,
    clients: BTreeMap<u64, Session>,
    queue: VecDeque<(Outgoing, Vec<u64>)>,
    held: BTreeSet<u64>,
    parked: VecDeque<(Outgoing, Vec<u64>)>,
    wire: Vec<Vec<u8>>,
    rejections: Vec<(u64, Submission, Reason, Option<u64>)>,
    commits: Vec<(u64, Vec<u8>)>,
    batches: Vec<(Vec<u8>, u64, Vec<Vec<u8>>)>,
    welcomes: Vec<Vec<u8>>,
    tags: Vec<Vec<u8>>,
    resets: usize,
    hostile: BTreeMap<u64, Garble>,
    forged: Vec<(Vec<u8>, Vec<u8>)>,
    reports: Vec<(u64, u64)>,
    committers: Vec<u64>,
    relayed: Vec<Event>,
    epochs: BTreeMap<Vec<u8>, (u64, Vec<u64>)>,
    skews: BTreeMap<u64, i64>,
    authors: BTreeMap<(Vec<u8>, u64), u64>,
    accused: Vec<(u64, u64)>,
    silent: Vec<(u64, u64)>,
    packages: BTreeMap<u64, u32>,
    muted: BTreeSet<u64>,
}

impl Net {
    fn new() -> Self {
        Self {
            ds: Delivery::new().expect("delivery key"),
            room: Room::new(CHANNEL),
            now: Instant::now(),
            present: Vec::new(),
            clients: BTreeMap::new(),
            queue: VecDeque::new(),
            held: BTreeSet::new(),
            parked: VecDeque::new(),
            wire: Vec::new(),
            rejections: Vec::new(),
            commits: Vec::new(),
            batches: Vec::new(),
            welcomes: Vec::new(),
            tags: Vec::new(),
            resets: 0,
            hostile: BTreeMap::new(),
            forged: Vec::new(),
            reports: Vec::new(),
            committers: Vec::new(),
            relayed: Vec::new(),
            epochs: BTreeMap::new(),
            skews: BTreeMap::new(),
            authors: BTreeMap::new(),
            accused: Vec::new(),
            silent: Vec::new(),
            packages: BTreeMap::new(),
            muted: BTreeSet::new(),
        }
    }

    fn roster(&self) -> Vec<u64> {
        self.present.iter().map(|(user, _)| *user).collect()
    }

    fn emit(&mut self, out: Vec<Outgoing>) {
        let roster = self.roster();
        self.queue
            .extend(out.into_iter().map(|outgoing| (outgoing, roster.clone())));
    }

    fn order_of(&self, user: u64) -> Instant {
        self.present
            .iter()
            .find(|(there, _)| *there == user)
            .map(|(_, order)| *order)
            .expect("present user")
    }

    fn enter(&mut self, user: u64) {
        self.now += Duration::from_millis(1);
        self.present.push((user, self.now));
        self.republish(user);
    }

    fn republish(&mut self, user: u64) {
        let session = match self.skews.get(&user) {
            Some(skew) => Session::with_validity(user, validity(usual(*skew))),
            None => Session::new(user),
        }
        .expect("session");
        let package = session.key_package().to_vec();
        self.clients.insert(user, session);
        *self.packages.entry(user).or_default() += 1;
        self.wire.push(package.clone());
        let order = self.order_of(user);
        let out = self.room.publish(&self.ds, user, order, &package, self.now);
        self.emit(out);
    }

    fn leave(&mut self, user: u64) -> Option<Session> {
        self.present.retain(|(there, _)| *there != user);
        let session = self.clients.remove(&user);
        let out = self.room.sync(&self.ds, &self.present, self.now);
        self.emit(out);
        session
    }

    fn advance(&mut self, by: Duration) {
        self.now += by;
        let out = self.room.tick(&self.ds, self.now);
        self.emit(out);
    }

    fn hold(&mut self, user: u64) {
        self.held.insert(user);
    }

    fn release(&mut self, user: u64) {
        self.held.remove(&user);
        let parked = std::mem::take(&mut self.parked);
        for entry in parked {
            if entry.0.user == user {
                self.queue.push_back(entry);
            } else {
                self.parked.push_back(entry);
            }
        }
    }

    fn settle(&mut self) {
        let mut steps = 0;
        while let Some((outgoing, roster)) = self.queue.pop_front() {
            steps += 1;
            assert!(steps < 10_000, "the exchange never settles");
            self.relayed.push(outgoing.event.clone());
            if self.held.contains(&outgoing.user) {
                self.parked.push_back((outgoing, roster));
                continue;
            }
            self.handle(outgoing, &roster);
        }
    }

    fn note(&mut self, out: &[Outgoing], author: u64) {
        for sent in out {
            if let Event::Commit {
                group_id, epoch, ..
            } = &sent.event
            {
                self.authors.insert((group_id.clone(), *epoch), author);
            }
        }
    }

    fn blame(&mut self, user: u64, group_id: &[u8], epoch: u64) {
        if let Some(author) = self.authors.get(&(group_id.to_vec(), epoch)) {
            self.accused.push((user, *author));
        }
    }

    fn handle(&mut self, outgoing: Outgoing, roster: &[u64]) {
        let user = outgoing.user;
        let reading = matches!(
            outgoing.event,
            Event::Commit { .. } | Event::Welcome { .. } | Event::Proposals { .. }
        );
        let reportable = match &outgoing.event {
            Event::Commit {
                group_id, epoch, ..
            }
            | Event::Welcome {
                group_id, epoch, ..
            }
            | Event::Proposals {
                group_id, epoch, ..
            } => Some((group_id.clone(), *epoch)),
            _ => None,
        };
        if let Event::Proposals { committer, .. } = &outgoing.event {
            if self.committers.last() != Some(committer) {
                self.committers.push(*committer);
            }
        }
        if let Event::Commit { epoch, commit, .. } = &outgoing.event {
            self.commits.push((*epoch, commit.clone()));
        }
        if let Event::Welcome {
            welcome,
            confirmation_tag,
            ..
        } = &outgoing.event
        {
            self.welcomes.push(welcome.clone());
            self.tags.push(confirmation_tag.clone());
        }
        if let Event::Proposals {
            group_id,
            epoch,
            proposals,
            ..
        } = &outgoing.event
        {
            self.batches
                .push((group_id.clone(), *epoch, proposals.clone()));
        }
        if let Event::Rejected {
            submission,
            reason,
            expected_epoch,
        } = &outgoing.event
        {
            self.rejections
                .push((user, *submission, *reason, *expected_epoch));
        }
        let Some(session) = self.clients.get_mut(&user) else {
            return;
        };
        if let Some(to) = &outgoing.to {
            if to.as_slice() != session.signature_key() {
                return;
            }
        }
        let result: Result<(), Fault> = match outgoing.event {
            Event::ExternalSender { signature_key } => {
                session.accept_external_sender(&signature_key, SERVER_IDENTITY)
            }
            Event::Create { group_id } => match session.create(&group_id) {
                Ok(founded) => {
                    self.wire.push(founded.group_info.clone());
                    self.wire.push(founded.ratchet_tree.clone());
                    let out = self.room.found(
                        &self.ds,
                        user,
                        &group_id,
                        &founded.group_info,
                        &founded.ratchet_tree,
                        self.now,
                    );
                    self.emit(out);
                    Ok(())
                }
                Err(fault) => Err(fault),
            },
            Event::Proposals {
                group_id,
                epoch,
                proposals,
                committer,
            } => {
                self.wire.extend(proposals.iter().cloned());
                match session.proposals(&group_id, epoch, &proposals, committer, roster) {
                    Ok(Some(_)) if self.muted.contains(&user) => Ok(()),
                    Ok(Some(mut submitted)) => {
                        match self.hostile.get(&user) {
                            Some(Garble::Welcome) => {
                                submitted.welcome = submitted.welcome.as_deref().map(flip_last);
                            }
                            Some(Garble::Commit) => {
                                let altered = flip_last(&submitted.commit);
                                self.forged
                                    .push((altered.clone(), submitted.commit.clone()));
                                submitted.commit = altered;
                            }
                            None => {}
                        }
                        self.wire.push(submitted.commit.clone());
                        if let Some(welcome) = &submitted.welcome {
                            self.wire.push(welcome.clone());
                        }
                        let out = self.room.commit(
                            &self.ds,
                            user,
                            submitted.epoch,
                            &submitted.commit,
                            submitted.welcome.as_deref(),
                            self.now,
                        );
                        self.note(&out, user);
                        self.emit(out);
                        Ok(())
                    }
                    Ok(None) => Ok(()),
                    Err(fault) => Err(fault),
                }
            }
            Event::Commit {
                group_id,
                epoch,
                commit,
            } => {
                let own = self
                    .forged
                    .iter()
                    .find(|(altered, _)| *altered == commit)
                    .filter(|_| self.hostile.contains_key(&user))
                    .map(|(_, original)| original.clone());
                session
                    .commit(&group_id, epoch, own.as_deref().unwrap_or(&commit))
                    .map(|_| ())
            }
            Event::Welcome {
                group_id,
                epoch,
                welcome,
                confirmation_tag,
            } => session.welcome(&group_id, epoch, &welcome, &confirmation_tag),
            Event::Rejected {
                submission: Submission::Commit,
                reason: Reason::Invalid,
                ..
            } if !self.hostile.contains_key(&user) => {
                if let (Status::Committing, Some(group_id), Some(epoch)) =
                    (session.status(), session.group_id(), session.admission())
                {
                    self.reports.push((user, epoch));
                    self.blame(user, &group_id, epoch);
                    let out = self.room.report(&self.ds, user, &group_id, epoch, self.now);
                    self.emit(out);
                }
                Err(Fault::Resync)
            }
            Event::Rejected { .. } => session.rejected(),
            Event::Reset => Err(Fault::Resync),
        };
        let session = self.clients.get(&user).expect("the client who answered");
        if let Some(secret) = session.export_secret(LABEL, 32) {
            let epoch = session.epoch().expect("the epoch of a secret");
            self.epochs
                .entry(secret)
                .or_insert_with(|| (epoch, session.members()));
        }
        match result {
            Ok(()) | Err(Fault::Ignored) => {}
            Err(Fault::Corrupt) => {
                self.resets += 1;
                if let Some((group_id, epoch)) = reportable {
                    self.reports.push((user, epoch));
                    self.blame(user, &group_id, epoch);
                    let out = self.room.report(&self.ds, user, &group_id, epoch, self.now);
                    self.emit(out);
                }
                self.republish(user);
            }
            Err(Fault::Resync) | Err(Fault::Library) => {
                self.resets += 1;
                if let Some((_, epoch)) = reportable.filter(|_| reading) {
                    self.silent.push((user, epoch));
                }
                self.republish(user);
            }
        }
    }

    fn accuse(&mut self, user: u64) -> Vec<Outgoing> {
        let epoch = self.room.epoch().expect("an epoch");
        self.accuse_author_of(user, epoch)
    }

    fn accuse_author_of(&mut self, user: u64, epoch: u64) -> Vec<Outgoing> {
        let group_id = self.room.group_id().expect("a group");
        let out = self.room.report(&self.ds, user, &group_id, epoch, self.now);
        self.emit(out.clone());
        self.republish(user);
        out
    }

    fn committer_of_a_batch_for(&mut self, user: u64) -> u64 {
        self.republish(user);
        self.settle();
        *self.committers.last().expect("a designated member")
    }

    fn frame(&mut self, reporters: &[u64]) {
        let group_id = self.room.group_id().expect("a group");
        let epoch = self.room.epoch().expect("an epoch");
        for reporter in reporters {
            let out = self
                .room
                .report(&self.ds, *reporter, &group_id, epoch, self.now);
            self.emit(out);
        }
    }

    fn assert_converged(&self, expected: &[u64]) {
        let mut members: Vec<u64> = expected.to_vec();
        members.sort_unstable();
        assert_eq!(self.room.members(), members, "server roster");
        let epoch = self.room.epoch().expect("an active group");
        let mut authenticator = None;
        for user in expected {
            let session = self.clients.get(user).expect("client");
            assert_eq!(session.epoch(), Some(epoch), "epoch of {user}");
            assert_eq!(session.members(), members, "roster seen by {user}");
            let current = session.authenticator().expect("authenticator");
            match &authenticator {
                None => authenticator = Some(current),
                Some(shared) => assert_eq!(&current, shared, "authenticator of {user}"),
            }
        }
        assert!(self.room.committer().is_none(), "no batch is left pending");
    }

    fn secret(&self, user: u64) -> Vec<u8> {
        self.clients[&user]
            .export_secret(LABEL, 32)
            .expect("exported secret")
    }
}

fn overhear(session: &mut Session, relayed: &[Event]) -> BTreeSet<Vec<u8>> {
    let mut opened: BTreeSet<Vec<u8>> = session.export_secret(LABEL, 32).into_iter().collect();
    overhear_with(session, relayed, |session| {
        opened.extend(session.export_secret(LABEL, 32));
    });
    opened
}

fn overhear_with(session: &mut Session, relayed: &[Event], mut note: impl FnMut(&Session)) {
    let anybody: Vec<u64> = (0..64).collect();
    for event in relayed {
        let _ = match event.clone() {
            Event::ExternalSender { signature_key } => {
                session.accept_external_sender(&signature_key, SERVER_IDENTITY)
            }
            Event::Proposals {
                group_id,
                epoch,
                proposals,
                ..
            } => session
                .proposals(&group_id, epoch, &proposals, u64::MAX, &anybody)
                .map(|_| ()),
            Event::Commit {
                group_id,
                epoch,
                commit,
            } => session.commit(&group_id, epoch, &commit).map(|_| ()),
            Event::Welcome {
                group_id,
                epoch,
                welcome,
                confirmation_tag,
            } => session.welcome(&group_id, epoch, &welcome, &confirmation_tag),
            Event::Create { .. } | Event::Rejected { .. } | Event::Reset => Ok(()),
        };
        note(session);
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn three_members_share_one_epoch_and_authenticator() {
    let mut net = Net::new();
    net.enter(1);
    net.settle();
    assert_eq!(net.room.epoch(), Some(0));
    net.enter(2);
    net.settle();
    net.assert_converged(&[1, 2]);
    net.enter(3);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    assert_eq!(net.room.epoch(), Some(2));
    assert_eq!(net.resets, 0);
    assert!(net.rejections.is_empty(), "{:?}", net.rejections);
    let before = net.secret(1);
    let authenticator = net.clients[&1].authenticator();
    net.leave(3);
    net.settle();
    net.assert_converged(&[1, 2]);
    assert_eq!(net.room.epoch(), Some(3));
    assert_ne!(net.secret(1), before);
    assert_ne!(net.clients[&1].authenticator(), authenticator);
}

#[test]
fn ten_members_converge_then_shrink_with_a_new_epoch_per_departure() {
    let mut net = Net::new();
    let everyone: Vec<u64> = (1..=10).collect();
    for user in &everyone {
        net.enter(*user);
        net.settle();
    }
    net.assert_converged(&everyone);
    assert_eq!(net.room.epoch(), Some(9));
    for (round, user) in [4_u64, 1, 9].into_iter().enumerate() {
        net.leave(user);
        net.settle();
        let remaining: Vec<u64> = everyone
            .iter()
            .copied()
            .filter(|kept| ![4, 1, 9][..=round].contains(kept))
            .collect();
        net.assert_converged(&remaining);
        assert_eq!(net.room.epoch(), Some(10 + round as u64));
    }
    assert_eq!(net.resets, 0);
    assert!(net.rejections.is_empty(), "{:?}", net.rejections);
}

#[test]
fn rapid_arrivals_and_departures_converge_without_a_fork() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
    }
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    for user in 4..=8 {
        net.enter(user);
    }
    net.leave(2);
    net.leave(6);
    net.enter(9);
    net.leave(4);
    net.settle();
    net.assert_converged(&[1, 3, 5, 7, 8, 9]);
    net.enter(10);
    net.leave(1);
    net.leave(10);
    net.enter(11);
    net.settle();
    net.assert_converged(&[3, 5, 7, 8, 9, 11]);
    let mut per_epoch: BTreeMap<u64, BTreeSet<Vec<u8>>> = BTreeMap::new();
    for (epoch, commit) in &net.commits {
        per_epoch.entry(*epoch).or_default().insert(commit.clone());
    }
    assert!(per_epoch.len() >= 4, "{per_epoch:?}");
    assert_eq!(net.resets, 0);
    assert!(
        per_epoch.values().all(|commits| commits.len() == 1),
        "one commit per epoch"
    );
}

#[test]
fn concurrent_commits_keep_only_the_first_and_refuse_the_other_with_the_expected_epoch() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.hold(1);
    net.enter(4);
    net.settle();
    assert_eq!(net.room.committer(), Some(1));
    net.advance(COMMIT_TIMEOUT);
    net.settle();
    assert_eq!(
        net.room.epoch(),
        Some(3),
        "the second designated member committed"
    );
    net.release(1);
    net.settle();
    assert!(
        net.rejections
            .contains(&(1, Submission::Commit, Reason::StaleEpoch, Some(3))),
        "{:?}",
        net.rejections
    );
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.resets, 0);
}

#[test]
fn a_removed_member_cannot_derive_the_next_secret() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let shared = net.secret(3);
    let group_id = net.room.group_id().expect("group");
    let mut removed = net.leave(3).expect("session of the leaving member");
    net.settle();
    net.assert_converged(&[1, 2]);
    let removal = net.commits.last().cloned().expect("removal commit");
    assert_ne!(net.secret(1), shared);
    assert_eq!(removed.export_secret(LABEL, 32), Some(shared.clone()));
    net.enter(4);
    net.settle();
    net.assert_converged(&[1, 2, 4]);
    let next = net.commits.last().cloned().expect("next commit");
    assert!(removed.commit(&group_id, removal.0, &removal.1).is_err());
    assert!(removed.commit(&group_id, next.0, &next.1).is_err());
    assert_eq!(removed.epoch(), Some(removal.0 - 1));
    assert_eq!(removed.export_secret(LABEL, 32), Some(shared.clone()));
    assert_ne!(net.secret(1), shared);
    assert_ne!(net.secret(4), shared);
}

#[test]
fn every_message_relayed_by_a_member_opens_no_epoch_to_somebody_outside_it() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let mut stranger = Session::new(9).expect("a session never admitted");
    let mut other_device = Session::new(3).expect("a second device never seated");
    let left_at = net.room.epoch().expect("an epoch");
    let mut gone = net.leave(3).expect("the session of somebody who left");
    net.settle();
    net.enter(4);
    net.settle();
    let ousted_at = net.room.epoch().expect("an epoch");
    let mut ousted = net.leave(4).expect("the session of somebody put out");
    net.settle();
    net.enter(5);
    net.hold(5);
    net.settle();
    let arrived_at = net.room.epoch().expect("an epoch");
    net.republish(2);
    net.settle();
    net.enter(3);
    net.settle();
    net.enter(6);
    net.settle();
    net.leave(6);
    net.settle();
    let last = net.room.epoch().expect("an epoch");
    let mut late = net
        .clients
        .remove(&5)
        .expect("the member who only listened");

    let opened = |session: &mut Session| -> Vec<u64> {
        let mut opened: Vec<u64> = overhear(session, &net.relayed)
            .iter()
            .map(|secret| net.epochs.get(secret).expect("a known epoch").0)
            .collect();
        opened.sort_unstable();
        opened
    };
    assert_eq!(opened(&mut stranger), Vec::<u64>::new());
    assert_eq!(opened(&mut other_device), Vec::<u64>::new());
    assert_eq!(opened(&mut gone), vec![left_at]);
    assert_eq!(opened(&mut ousted), vec![ousted_at]);
    assert_eq!(
        opened(&mut late),
        (arrived_at..=last).collect::<Vec<u64>>(),
        "the relayed messages do open the epochs of a member"
    );
    assert_eq!(last, arrived_at + 4);
    let epochs: BTreeSet<u64> = net.epochs.values().map(|(epoch, _)| *epoch).collect();
    assert_eq!(epochs, (0..=last).collect(), "one secret for every epoch");
    assert_eq!(net.epochs.len(), epochs.len(), "one secret per epoch");
}

#[test]
fn whoever_opens_an_epoch_is_listed_by_every_member_of_it() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.hold(1);
    net.enter(4);
    net.settle();
    let mut gone = net.leave(3).expect("the session of somebody who left");
    net.settle();
    let roster = net.roster();
    assert!(!roster.contains(&3));
    assert!(
        net.clients[&2].members().contains(&3),
        "a member still sees who the key was shared with"
    );
    net.release(1);
    net.settle();
    let opened = overhear(&mut gone, &net.relayed);
    assert!(
        !opened.contains(&net.secret(1)),
        "somebody who left opens the last epoch"
    );
    net.assert_converged(&[1, 2, 4]);
    for secret in &opened {
        let (epoch, members) = net.epochs.get(secret).expect("a known epoch");
        assert!(members.contains(&3), "epoch {epoch} lists {members:?}");
        assert!(members.iter().any(|member| !roster.contains(member)));
    }
    let (_, members) = net.epochs.get(&net.secret(2)).expect("the last epoch");
    assert!(members.iter().all(|member| roster.contains(member)));
}

#[test]
fn somebody_never_admitted_cannot_commit_itself_into_the_group() {
    use openmls::prelude::tls_codec::DeserializeBytes as _;
    use openmls::prelude::{MlsGroup, MlsMessageBodyIn, RatchetTreeIn};
    use openmls_traits::OpenMlsProvider as _;
    let mut net = Net::new();
    net.enter(1);
    net.settle();
    let group_id = net.room.group_id().expect("group");
    let founded = net.wire.len();
    let (info, tree) = (net.wire[founded - 2].clone(), net.wire[founded - 1].clone());
    let stranger = Forger::new(9);
    let MlsMessageBodyIn::GroupInfo(info) = crate::message(&info).expect("a message").extract()
    else {
        panic!("the founder publishes a group info");
    };
    let tree = RatchetTreeIn::tls_deserialize_exact_bytes(&tree).expect("the tree");
    let (entered, bundle) = MlsGroup::external_commit_builder()
        .with_ratchet_tree(tree)
        .build_group(&stranger.provider, info, stranger.credential())
        .expect("a group built from the leaked group info")
        .load_psks(stranger.provider.storage())
        .expect("no shared key")
        .build(
            stranger.provider.rand(),
            stranger.provider.crypto(),
            &stranger.signer,
            |_| true,
        )
        .expect("a commit of somebody never admitted")
        .finalize(&stranger.provider)
        .expect("a commit ready to send");
    let (commit, _, _) = bundle.into_contents();
    assert_eq!(entered.epoch().as_u64(), 1);
    let commit = crate::serialize(&commit).expect("commit bytes");
    let refused = |out: &[Outgoing], expected: Reason| {
        assert!(
            out.iter().any(|sent| matches!(
                sent.event,
                Event::Rejected { submission: Submission::Commit, reason, .. } if reason == expected
            )),
            "{out:?}"
        );
        assert!(!out
            .iter()
            .any(|sent| matches!(sent.event, Event::Commit { .. } | Event::Welcome { .. })));
    };
    let secret = net.secret(1);
    let out = net.room.commit(&net.ds, 9, 0, &commit, None, net.now);
    refused(&out, Reason::NoGroup);

    net.hold(1);
    net.enter(2);
    net.settle();
    let out = net.room.commit(&net.ds, 9, 0, &commit, None, net.now);
    refused(&out, Reason::NotDesignated);
    let (_, epoch, proposals) = net
        .parked
        .iter()
        .find_map(|(sent, _)| match &sent.event {
            Event::Proposals {
                group_id,
                epoch,
                proposals,
                ..
            } => Some((group_id.clone(), *epoch, proposals.clone())),
            _ => None,
        })
        .expect("a batch for the only member");
    let member = net.clients.get_mut(&1).expect("the member");
    assert_eq!(
        member.proposals(&group_id, epoch, &proposals, 2, &[1, 2]),
        Ok(None)
    );
    assert!(member.commit(&group_id, 1, &commit).is_err());
    assert_eq!(member.export_secret(LABEL, 32), Some(secret));
    let out = net.room.commit(&net.ds, 1, 0, &commit, None, net.now);
    refused(&out, Reason::NotDesignated);
    assert_eq!(net.room.epoch(), Some(0));
    assert_eq!(net.room.members(), vec![1]);
}

#[test]
fn a_replaced_session_that_sees_its_removal_drops_the_group() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let mut replaced = net.clients.remove(&3).expect("third member");
    let old_secret = replaced.export_secret(LABEL, 32).expect("secret");
    net.republish(3);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    let (group_id, epoch, proposals) = net.batches.last().cloned().expect("swap batch");
    let commit = net
        .commits
        .iter()
        .find(|(advanced, _)| *advanced == epoch + 1)
        .map(|(_, commit)| commit.clone())
        .expect("swap commit");
    let roster = net.roster();
    assert_eq!(
        replaced.proposals(&group_id, epoch, &proposals, 1, &roster),
        Ok(None)
    );
    assert_eq!(
        replaced.commit(&group_id, epoch + 1, &commit),
        Ok(Applied::Removed)
    );
    assert_eq!(replaced.epoch(), None);
    assert_eq!(replaced.export_secret(LABEL, 32), None);
    assert_ne!(net.secret(3), old_secret);
}

#[test]
fn a_designated_member_who_leaves_before_committing_is_replaced_at_once() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.hold(1);
    net.enter(4);
    net.settle();
    assert_eq!(net.room.committer(), Some(1));
    net.leave(1);
    assert_eq!(net.room.committer(), Some(2), "no wait for the timeout");
    net.settle();
    net.assert_converged(&[2, 3, 4]);
    assert_eq!(net.resets, 0);
}

#[test]
fn a_silent_designated_member_is_replaced_after_five_seconds() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.hold(1);
    net.enter(4);
    net.settle();
    net.advance(COMMIT_TIMEOUT - Duration::from_millis(1));
    net.settle();
    assert_eq!(net.room.committer(), Some(1));
    net.advance(Duration::from_millis(1));
    assert_eq!(net.room.committer(), Some(2));
    net.settle();
    net.release(1);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
}

fn held_by_a_late_commit(slow: &[u64], late: Duration) -> Vec<u128> {
    let mut net = Net::new();
    for user in slow.iter().copied().chain(50..=53) {
        net.enter(user);
        net.settle();
    }
    (60..64)
        .map(|gone| {
            net.enter(gone);
            net.settle();
            slow.iter().for_each(|user| net.hold(*user));
            let (left, epoch) = (net.now, net.room.epoch());
            net.leave(gone);
            net.settle();
            if let Some(user) = net.room.committer() {
                assert!(slow.contains(&user));
                net.advance(late);
                net.release(user);
                net.settle();
            }
            assert_eq!(net.room.epoch(), epoch.map(|epoch| epoch + 1));
            slow.iter().for_each(|user| net.release(*user));
            net.settle();
            net.now.duration_since(left).as_millis()
        })
        .collect()
}

#[test]
fn a_member_that_commits_slowly_holds_a_departure_back_once_then_goes_behind_the_others() {
    let late = COMMIT_TIMEOUT - Duration::from_millis(100);
    assert_eq!(held_by_a_late_commit(&[1], late), [4_900, 0, 0, 0]);
    assert_eq!(held_by_a_late_commit(&[1, 2], late), [4_900, 4_900, 0, 0]);
    assert_eq!(
        held_by_a_late_commit(&[1], COMMIT_SLOW - Duration::from_millis(1)),
        [1_499; 4],
        "an ordinary delay costs nobody its rank"
    );
}

#[test]
fn nobody_able_to_commit_resets_the_group_and_founds_a_new_one() {
    let mut net = Net::new();
    for user in 1..=2 {
        net.enter(user);
        net.settle();
    }
    let first = net.room.group_id();
    net.hold(1);
    net.hold(2);
    net.enter(3);
    net.settle();
    net.advance(COMMIT_TIMEOUT);
    net.advance(COMMIT_TIMEOUT);
    assert_ne!(net.room.group_id(), first, "the group was abandoned");
    net.release(1);
    net.release(2);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    assert_ne!(net.room.group_id(), first);
}

#[test]
fn a_silent_founder_is_replaced_and_its_late_group_is_refused() {
    let mut net = Net::new();
    net.hold(1);
    net.enter(1);
    net.enter(2);
    net.settle();
    assert_eq!(net.room.founder(), Some(1));
    net.advance(COMMIT_TIMEOUT);
    assert_eq!(net.room.founder(), Some(2));
    net.settle();
    net.release(1);
    net.settle();
    assert!(net
        .rejections
        .iter()
        .any(|(user, submission, reason, _)| *user == 1
            && *submission == Submission::GroupInfo
            && *reason == Reason::NotFounder));
    net.assert_converged(&[1, 2]);
}

#[test]
fn a_member_back_with_a_new_session_swaps_its_leaf_in_one_epoch() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let epoch = net.room.epoch().expect("epoch");
    net.republish(2);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    assert_eq!(net.room.epoch(), Some(epoch + 1));
}

#[test]
fn a_lone_member_back_with_a_new_session_founds_a_fresh_group() {
    let mut net = Net::new();
    net.enter(1);
    net.settle();
    let first = net.room.group_id();
    net.republish(1);
    net.settle();
    net.assert_converged(&[1]);
    assert_eq!(net.room.epoch(), Some(0));
    assert_ne!(net.room.group_id(), first);
}

#[test]
fn submissions_out_of_turn_are_refused_with_their_reason() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let epoch = net.room.epoch().expect("epoch");
    let refused = net
        .room
        .commit(&net.ds, 2, epoch, b"not a commit", None, net.now);
    assert_eq!(
        refused[0].event,
        Event::Rejected {
            submission: Submission::Commit,
            reason: Reason::NoGroup,
            expected_epoch: Some(epoch),
        }
    );
    net.hold(1);
    net.hold(3);
    net.enter(4);
    net.settle();
    let group_id = net.room.group_id().expect("group");
    let Some(Event::Proposals { proposals, .. }) = net
        .parked
        .iter()
        .find(|(outgoing, _)| outgoing.user == 3)
        .map(|(outgoing, _)| outgoing.event.clone())
    else {
        panic!("proposals parked for the third member");
    };
    let roster = net.roster();
    let forged = net
        .clients
        .get_mut(&3)
        .expect("third member")
        .proposals(&group_id, epoch, &proposals, 3, &roster)
        .expect("a commit")
        .expect("a submission");
    let refused = net.room.commit(
        &net.ds,
        3,
        epoch,
        &forged.commit,
        forged.welcome.as_deref(),
        net.now,
    );
    assert!(matches!(
        refused[0].event,
        Event::Rejected {
            reason: Reason::NotDesignated,
            ..
        }
    ));
    let stale = net.room.commit(
        &net.ds,
        1,
        epoch + 7,
        &forged.commit,
        forged.welcome.as_deref(),
        net.now,
    );
    assert_eq!(
        stale[0].event,
        Event::Rejected {
            submission: Submission::Commit,
            reason: Reason::StaleEpoch,
            expected_epoch: Some(epoch),
        }
    );
    assert_eq!(net.room.epoch(), Some(epoch));
    net.release(1);
    net.release(3);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
}

#[test]
fn a_commit_without_its_welcome_is_refused_and_the_complete_one_accepted() {
    let mut net = Net::new();
    for user in 1..=2 {
        net.enter(user);
        net.settle();
    }
    net.hold(1);
    net.enter(3);
    net.settle();
    let group_id = net.room.group_id().expect("group");
    let epoch = net.room.epoch().expect("epoch");
    let Some(Event::Proposals { proposals, .. }) = net
        .parked
        .iter()
        .find(|(outgoing, _)| outgoing.user == 1)
        .map(|(outgoing, _)| outgoing.event.clone())
    else {
        panic!("proposals parked for the designated member");
    };
    let roster = net.roster();
    let submitted = net
        .clients
        .get_mut(&1)
        .expect("designated member")
        .proposals(&group_id, epoch, &proposals, 1, &roster)
        .expect("a commit")
        .expect("a submission");
    let refused = net
        .room
        .commit(&net.ds, 1, epoch, &submitted.commit, None, net.now);
    assert!(matches!(
        refused[0].event,
        Event::Rejected {
            reason: Reason::WelcomeMismatch,
            ..
        }
    ));
    let accepted = net.room.commit(
        &net.ds,
        1,
        epoch,
        &submitted.commit,
        submitted.welcome.as_deref(),
        net.now,
    );
    assert!(accepted
        .iter()
        .any(|outgoing| matches!(outgoing.event, Event::Welcome { .. }) && outgoing.user == 3));
    net.emit(accepted);
    net.release(1);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
}

#[test]
fn key_packages_are_bound_to_their_author_and_the_room_size() {
    let mut net = Net::new();
    let stranger = Session::new(7).expect("session");
    let refused = net
        .room
        .publish(&net.ds, 8, net.now, stranger.key_package(), net.now);
    assert!(matches!(
        refused[0].event,
        Event::Rejected {
            submission: Submission::KeyPackage,
            reason: Reason::Invalid,
            ..
        }
    ));
    let garbage = net.room.publish(&net.ds, 8, net.now, b"\x00\x01", net.now);
    assert!(matches!(
        garbage[0].event,
        Event::Rejected {
            reason: Reason::Invalid,
            ..
        }
    ));
    for user in 1..=GROUP_MEMBERS_MAX as u64 {
        let session = Session::new(user).expect("session");
        let out = net
            .room
            .publish(&net.ds, user, net.now, session.key_package(), net.now);
        assert!(matches!(out[0].event, Event::ExternalSender { .. }));
    }
    let late = Session::new(1_000).expect("session");
    let full = net
        .room
        .publish(&net.ds, 1_000, net.now, late.key_package(), net.now);
    assert!(matches!(
        full[0].event,
        Event::Rejected {
            reason: Reason::GroupFull,
            ..
        }
    ));
}

#[test]
fn no_message_seen_by_the_server_carries_an_epoch_secret() {
    let mut net = Net::new();
    let mut secrets = Vec::new();
    for user in 1..=4 {
        net.enter(user);
        net.settle();
        for member in 1..=user {
            secrets.push(net.secret(member));
            let session = &net.clients[&member];
            secrets.push(session.authenticator().expect("authenticator"));
            for length in [16, 32, 64] {
                secrets.push(
                    session
                        .export_secret("rcord voice", length)
                        .expect("export"),
                );
            }
        }
    }
    net.leave(2);
    net.settle();
    secrets.push(net.secret(1));
    assert!(net.wire.len() > 10);
    for blob in &net.wire {
        for secret in &secrets {
            assert!(!contains(blob, secret), "a secret crossed the server");
        }
    }
}

#[test]
fn clients_refuse_adds_outside_the_room_foreign_senders_and_duplicate_identities() {
    let mut net = Net::new();
    for user in 1..=2 {
        net.enter(user);
        net.settle();
    }
    let group_id = net.room.group_id().expect("group");
    let epoch = net.room.epoch().expect("epoch");
    let stranger = Session::new(9).expect("session");
    let outside = net.ds.forge_add(&group_id, epoch, stranger.key_package());
    let rogue = Delivery::new().expect("rogue key");
    let visitor = Session::new(10).expect("session");
    let foreign = rogue.forge_add(&group_id, epoch, visitor.key_package());
    let twin = Session::new(2).expect("session");
    let duplicate = net.ds.forge_add(&group_id, epoch, twin.key_package());
    let first = net.clients.get_mut(&1).expect("first member");
    assert_eq!(first.admission(), None);
    assert_eq!(
        first.proposals(&group_id, epoch, std::slice::from_ref(&outside), 2, &[1, 2]),
        Err(Fault::Resync)
    );
    assert_eq!(
        first.proposals(
            &group_id,
            epoch,
            std::slice::from_ref(&duplicate),
            2,
            &[1, 2]
        ),
        Err(Fault::Resync)
    );
    assert_eq!(
        first.proposals(&group_id, epoch, &[outside], 2, &[1, 2, 9]),
        Ok(None)
    );
    let second = net.clients.get_mut(&2).expect("second member");
    assert_eq!(second.admission(), Some(epoch));
    assert_eq!(
        second.proposals(&group_id, epoch, &[foreign], 1, &[1, 2, 10]),
        Err(Fault::Resync)
    );
    assert_eq!(
        second.proposals(&group_id, epoch, &[duplicate], 1, &[1, 2]),
        Err(Fault::Corrupt)
    );
    assert_eq!(second.epoch(), Some(epoch));
}

#[test]
fn clients_refuse_a_commit_for_proposals_they_never_validated() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.hold(2);
    net.enter(4);
    net.settle();
    let Some((group_id, epoch, commit)) =
        net.parked
            .iter()
            .find_map(|(outgoing, _)| match (&outgoing.event, outgoing.user) {
                (
                    Event::Commit {
                        group_id,
                        epoch,
                        commit,
                    },
                    2,
                ) => Some((group_id.clone(), *epoch, commit.clone())),
                _ => None,
            })
    else {
        panic!("commit parked for the second member");
    };
    let second = net.clients.get_mut(&2).expect("second member");
    assert_eq!(second.commit(&group_id, epoch, &commit), Err(Fault::Resync));
    assert_eq!(second.epoch(), Some(epoch - 1));
}

#[test]
fn a_welcome_into_a_group_with_another_external_sender_is_refused() {
    let mut rogue = Net::new();
    rogue.enter(1);
    rogue.settle();
    let legit = Delivery::new().expect("legit key");
    let mut victim = Session::new(2).expect("victim");
    victim
        .accept_external_sender(legit.signature_key(), SERVER_IDENTITY)
        .expect("legit sender");
    rogue.present.push((2, rogue.now));
    let out = rogue
        .room
        .publish(&rogue.ds, 2, rogue.now, victim.key_package(), rogue.now);
    rogue.emit(out);
    rogue.settle();
    let welcome = rogue
        .welcomes
        .last()
        .cloned()
        .expect("welcome for the victim");
    let tag = rogue.tags.last().cloned().expect("tag for the victim");
    let group_id = rogue.room.group_id().expect("rogue group");
    let epoch = rogue.room.epoch().expect("rogue epoch");
    assert_eq!(
        victim.welcome(&group_id, epoch, &welcome, &tag),
        Err(Fault::Corrupt)
    );
    assert_eq!(victim.epoch(), None);
}

fn first_leaf_key(tree: &[u8]) -> Vec<u8> {
    let skip = match tree[0] >> 6 {
        0 => 1,
        1 => 2,
        _ => 4,
    };
    assert_eq!(
        &tree[skip..skip + 3],
        &[0x01, 0x01, 0x20],
        "present leaf node"
    );
    tree[skip + 3..skip + 35].to_vec()
}

fn refused_as_invalid(out: &[Outgoing]) -> bool {
    matches!(
        out,
        [Outgoing {
            event: Event::Rejected {
                submission: Submission::KeyPackage,
                reason: Reason::Invalid,
                ..
            },
            ..
        }]
    )
}

fn is_published(package: &[u8]) -> bool {
    let net = Net::new();
    let mut room = Room::new(CHANNEL);
    let out = room.publish(&net.ds, 4, net.now, package, net.now);
    assert!(refused_as_invalid(&out) || room.has(4));
    room.has(4)
}

fn refused_at_publication(
    shape: impl FnOnce(openmls::prelude::KeyPackageBuilder) -> openmls::prelude::KeyPackageBuilder,
) {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3]);
    let epoch = net.room.epoch();
    let group = net.room.group_id();
    net.now += Duration::from_millis(1);
    net.present.push((4, net.now));
    let forger = Forger::new(4);
    let forged = forger.package(shape);
    let out = net.room.publish(&net.ds, 4, net.now, &forged, net.now);
    assert!(
        refused_as_invalid(&out),
        "{} events instead of one refusal",
        out.len()
    );
    assert!(!net.room.has(4));
    let honest = forger.package(|builder| builder);
    let accepted = net.room.publish(&net.ds, 4, net.now, &honest, net.now);
    assert!(matches!(accepted[0].event, Event::ExternalSender { .. }));
    assert!(net.room.has(4));
    assert_eq!(net.room.epoch(), epoch);
    assert_eq!(net.room.group_id(), group);
    assert_eq!(net.resets, 0);
}

#[test]
fn a_key_package_without_the_group_ciphersuite_is_refused() {
    use openmls::prelude::{Capabilities, Ciphersuite};
    refused_at_publication(|builder| {
        builder.leaf_node_capabilities(Capabilities::new(
            None,
            Some(&[Ciphersuite::MLS_128_DHKEMP256_AES128GCM_SHA256_P256]),
            None,
            None,
            None,
        ))
    });
}

#[test]
fn a_key_package_without_protocol_version_one_is_refused() {
    use openmls::prelude::{Capabilities, ProtocolVersion};
    refused_at_publication(|builder| {
        builder.leaf_node_capabilities(Capabilities::new(
            Some(&[ProtocolVersion::Other(2)]),
            None,
            None,
            None,
            None,
        ))
    });
}

#[test]
fn a_key_package_without_the_basic_credential_is_refused() {
    use openmls::prelude::{Capabilities, CredentialType};
    refused_at_publication(|builder| {
        builder.leaf_node_capabilities(Capabilities::new(
            None,
            None,
            None,
            None,
            Some(&[CredentialType::X509]),
        ))
    });
}

#[test]
fn a_key_package_expiring_within_thirty_days_is_refused() {
    use openmls::prelude::Lifetime;
    refused_at_publication(|builder| builder.key_package_lifetime(Lifetime::new(3_600)));
}

fn longest_validity(extra: u64) -> openmls::prelude::Lifetime {
    let from = usual(0).not_before() - KEY_PACKAGE_CLOCK_TOLERANCE.as_secs();
    openmls::prelude::Lifetime::init(from, from + KEY_PACKAGE_MAX_VALIDITY.as_secs() + extra)
}

#[test]
fn a_key_package_valid_for_longer_than_a_client_s_is_refused() {
    use openmls::prelude::Lifetime;
    refused_at_publication(|builder| builder.key_package_lifetime(longest_validity(1)));
    refused_at_publication(|builder| builder.key_package_lifetime(Lifetime::init(0, u64::MAX)));
    let before_the_tolerance = usual(0);
    for kept in [
        longest_validity(0),
        validity(Lifetime::default()),
        before_the_tolerance,
    ] {
        let package = Forger::new(4).package(|builder| builder.key_package_lifetime(kept));
        assert!(is_published(&package), "{kept:?}");
    }
    let session = Session::new(4).expect("session");
    assert!(is_published(session.key_package()));
}

#[test]
fn a_key_package_carrying_a_leaf_extension_is_refused() {
    use openmls::prelude::{
        ApplicationIdExtension, Capabilities, Extension, ExtensionType, Extensions,
    };
    refused_at_publication(|builder| {
        builder
            .leaf_node_capabilities(Capabilities::new(
                None,
                None,
                Some(&[ExtensionType::ApplicationId]),
                None,
                None,
            ))
            .leaf_node_extensions(
                Extensions::single(Extension::ApplicationId(ApplicationIdExtension::new(
                    b"rcord",
                )))
                .expect("leaf extensions"),
            )
    });
}

#[test]
fn key_packages_reusing_a_member_or_pending_key_are_refused() {
    let mut net = Net::new();
    net.enter(1);
    net.settle();
    assert_eq!(net.room.epoch(), Some(0));
    let tree = net.wire.last().cloned().expect("founding tree");
    let founder_leaf = first_leaf_key(&tree);
    net.hold(1);
    net.enter(4);
    net.settle();
    net.enter(3);
    net.settle();
    let pending = net.clients[&3].key_package().to_vec();
    let pending_init = init_key_of(&pending);
    let pending_leaf = pending[42..74].to_vec();
    net.now += Duration::from_millis(1);
    net.present.push((2, net.now));
    let forger = Forger::new(2);
    let forged = [
        forger.with_keys(None, Some(&founder_leaf)),
        forger.with_keys(Some(&founder_leaf), None),
        forger.with_keys(Some(&pending_init), None),
        forger.with_keys(None, Some(&pending_init)),
        forger.with_keys(Some(&pending_leaf), None),
    ];
    for package in forged {
        let out = net.room.publish(&net.ds, 2, net.now, &package, net.now);
        assert!(refused_as_invalid(&out), "{} events", out.len());
        assert!(!net.room.has(2));
    }
    let honest = forger.with_keys(None, None);
    let out = net.room.publish(&net.ds, 2, net.now, &honest, net.now);
    assert!(matches!(out[0].event, Event::ExternalSender { .. }));
    net.emit(out);
    net.release(1);
    net.settle();
    assert_eq!(net.room.members(), vec![1, 2, 3, 4]);
    assert_eq!(net.resets, 0);
}
#[test]
fn a_key_package_carrying_a_package_extension_is_refused() {
    use openmls::prelude::{Capabilities, ExtensionType};
    refused_at_publication(|builder| {
        builder
            .leaf_node_capabilities(Capabilities::new(
                None,
                None,
                Some(&[ExtensionType::LastResort]),
                None,
                None,
            ))
            .mark_as_last_resort()
    });
}

fn founded_with(
    config: impl FnOnce(openmls::prelude::ExternalSender) -> openmls::prelude::MlsGroupCreateConfig,
) -> (Option<u64>, Vec<Outgoing>) {
    use openmls::prelude::{ExternalSender, GroupId, MlsGroup};
    let net = Net::new();
    let mut room = Room::new(CHANNEL);
    let forger = Forger::new(1);
    let package = forger.package(|builder| builder);
    let out = room.publish(&net.ds, 1, net.now, &package, net.now);
    let Some(Event::Create { group_id }) = out.iter().map(|outgoing| outgoing.event.clone()).nth(1)
    else {
        panic!("the founder is asked to create the group: {out:?}");
    };
    let sender = ExternalSender::new(
        net.ds.signature_key().to_vec().into(),
        crate::server_credential(),
    );
    let group = MlsGroup::new_with_group_id(
        &forger.provider,
        &forger.signer,
        &config(sender),
        GroupId::from_slice(&group_id),
        forger.credential(),
    )
    .expect("forged group");
    let info = group
        .export_group_info(
            openmls_traits::OpenMlsProvider::crypto(&forger.provider),
            &forger.signer,
            false,
        )
        .expect("group info");
    let founded = room.found(
        &net.ds,
        1,
        &group_id,
        &crate::serialize(&info).expect("info bytes"),
        &crate::serialize(&group.export_ratchet_tree()).expect("tree bytes"),
        net.now,
    );
    (room.epoch(), founded)
}

fn founder_refused(
    config: impl FnOnce(openmls::prelude::ExternalSender) -> openmls::prelude::MlsGroupCreateConfig,
) {
    let (epoch, founded) = founded_with(config);
    assert!(
        matches!(
            founded[..],
            [Outgoing {
                event: Event::Rejected {
                    submission: Submission::GroupInfo,
                    reason: Reason::Invalid,
                    ..
                },
                ..
            }]
        ),
        "{founded:?}"
    );
    assert_eq!(epoch, None);
}

fn founding_for(
    validity: openmls::prelude::Lifetime,
    sender: openmls::prelude::ExternalSender,
) -> openmls::prelude::MlsGroupCreateConfig {
    use openmls::prelude::{Extension, Extensions, MlsGroupCreateConfig};
    MlsGroupCreateConfig::builder()
        .ciphersuite(crate::CIPHERSUITE)
        .use_ratchet_tree_extension(true)
        .lifetime(validity)
        .with_group_context_extensions(
            Extensions::single(Extension::ExternalSenders(vec![sender])).expect("group extensions"),
        )
        .build()
}

#[test]
fn a_founder_group_requiring_capabilities_nobody_else_has_is_refused() {
    use openmls::prelude::{
        Capabilities, Extension, ExtensionType, Extensions, MlsGroupCreateConfig,
        RequiredCapabilitiesExtension,
    };
    let private = ExtensionType::Unknown(0xff00);
    founder_refused(|sender| {
        MlsGroupCreateConfig::builder()
            .ciphersuite(crate::CIPHERSUITE)
            .use_ratchet_tree_extension(true)
            .capabilities(Capabilities::new(None, None, Some(&[private]), None, None))
            .with_group_context_extensions(
                Extensions::from_vec(vec![
                    Extension::ExternalSenders(vec![sender]),
                    Extension::RequiredCapabilities(RequiredCapabilitiesExtension::new(
                        &[private],
                        &[],
                        &[],
                    )),
                ])
                .expect("group extensions"),
            )
            .build()
    });
}

#[test]
fn a_founder_leaf_expiring_within_thirty_days_is_refused() {
    use openmls::prelude::Lifetime;
    founder_refused(|sender| founding_for(Lifetime::new(3_600), sender));
}

#[test]
fn a_founder_leaf_valid_for_longer_than_a_client_s_is_refused() {
    use openmls::prelude::Lifetime;
    founder_refused(|sender| founding_for(longest_validity(1), sender));
    founder_refused(|sender| founding_for(Lifetime::init(0, u64::MAX), sender));
    for kept in [longest_validity(0), validity(Lifetime::default()), usual(0)] {
        let (epoch, founded) = founded_with(|sender| founding_for(kept, sender));
        assert_eq!(epoch, Some(0), "{founded:?}");
    }
}

#[test]
fn a_newcomer_every_designee_refuses_founds_once_and_is_evicted_when_it_does_not() {
    for founds in [true, false] {
        let mut net = Net::new();
        for user in 1..=3 {
            net.enter(user);
            net.settle();
        }
        for user in 1..=3 {
            net.hold(user);
        }
        if !founds {
            net.hold(4);
        }
        net.enter(4);
        net.settle();
        for (user, next) in [(1, Some(2)), (2, Some(3)), (3, None)] {
            assert_eq!(net.room.committer(), Some(user));
            net.republish(user);
            assert_eq!(net.room.committer(), next);
        }
        for user in [2, 3] {
            assert_eq!(net.room.founder(), Some(user));
            net.republish(user);
        }
        assert_eq!(net.room.founder(), Some(4));
        net.settle();
        if !founds {
            net.advance(COMMIT_TIMEOUT);
            assert!(!net.room.has(4));
        }
        for user in 1..=3 {
            net.release(user);
        }
        net.settle();
        if founds {
            net.assert_converged(&[1, 2, 3, 4]);
            assert!(!net
                .rejections
                .contains(&(4, Submission::KeyPackage, Reason::Invalid, None)));
            continue;
        }
        net.assert_converged(&[1, 2, 3]);
        for user in 1..=3 {
            net.hold(user);
        }
        net.republish(4);
        net.settle();
        while let Some(user) = net.room.committer() {
            net.republish(user);
        }
        assert!(
            !net.room.has(4),
            "a newcomer that did not found is evicted at once the next time"
        );
        assert_ne!(net.room.founder(), Some(4));
        for user in 1..=3 {
            net.release(user);
        }
        net.settle();
        net.assert_converged(&[1, 2, 3]);
    }
}

#[test]
fn a_newcomer_joins_a_tree_holding_an_expired_member_leaf() {
    use openmls::prelude::{
        Extension, Extensions, ExternalSender, GroupId, Lifetime, MlsGroup, MlsGroupCreateConfig,
    };
    let net = Net::new();
    let founder = Forger::new(1);
    let fleeting = Forger::new(2);
    let sender = ExternalSender::new(
        net.ds.signature_key().to_vec().into(),
        crate::server_credential(),
    );
    let config = MlsGroupCreateConfig::builder()
        .ciphersuite(crate::CIPHERSUITE)
        .use_ratchet_tree_extension(true)
        .with_group_context_extensions(
            Extensions::single(Extension::ExternalSenders(vec![sender])).expect("group extensions"),
        )
        .build();
    let mut group = MlsGroup::new_with_group_id(
        &founder.provider,
        &founder.signer,
        &config,
        GroupId::from_slice(&[7; crate::GROUP_ID_BYTES]),
        founder.credential(),
    )
    .expect("group");
    let short = fleeting.package(|builder| builder.key_package_lifetime(Lifetime::new(5)));
    let short = crate::key_package(&founder.provider, &short).expect("short package");
    group
        .add_members(&founder.provider, &founder.signer, &[short])
        .expect("short member added");
    group
        .merge_pending_commit(&founder.provider)
        .expect("short member merged");
    std::thread::sleep(Duration::from_millis(6_100));
    let mut newcomer = Session::new(3).expect("newcomer");
    newcomer
        .accept_external_sender(net.ds.signature_key(), crate::SERVER_IDENTITY)
        .expect("external sender");
    let package =
        crate::key_package(&founder.provider, newcomer.key_package()).expect("newcomer package");
    let (_, welcome, _) = group
        .add_members(&founder.provider, &founder.signer, &[package])
        .expect("newcomer added");
    group
        .merge_pending_commit(&founder.provider)
        .expect("newcomer merged");
    let tag = crate::serialize(group.confirmation_tag()).expect("tag bytes");
    newcomer
        .welcome(
            &[7; crate::GROUP_ID_BYTES],
            2,
            &crate::serialize(&welcome).expect("welcome bytes"),
            &tag,
        )
        .expect("the newcomer joins despite the expired leaf of user 2");
    assert_eq!(newcomer.epoch(), Some(2));
    assert_eq!(newcomer.members(), vec![1, 2, 3]);
}

#[test]
fn a_key_package_valid_only_from_now_is_refused() {
    use openmls::prelude::Lifetime;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after the epoch")
        .as_secs();
    refused_at_publication(|builder| {
        builder.key_package_lifetime(Lifetime::init(now - 1, now + 60 * 24 * 60 * 60))
    });
}

#[test]
fn key_packages_with_an_unusable_hpke_key_are_refused() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3]);
    net.now += Duration::from_millis(1);
    net.present.push((4, net.now));
    let forger = Forger::new(4);
    let mut low_order = [0u8; 32];
    low_order[0] = 1;
    for point in [[0u8; 32], low_order] {
        for forged in [
            forger.with_keys(Some(&point), None),
            forger.with_keys(None, Some(&point)),
        ] {
            let out = net.room.publish(&net.ds, 4, net.now, &forged, net.now);
            assert!(refused_as_invalid(&out), "{} events", out.len());
            assert!(!net.room.has(4));
        }
    }
    let honest = forger.with_keys(None, None);
    let out = net.room.publish(&net.ds, 4, net.now, &honest, net.now);
    assert!(matches!(out[0].event, Event::ExternalSender { .. }));
    net.emit(out);
    net.settle();
    net.leave(2);
    net.settle();
    assert_eq!(net.room.members(), vec![1, 3, 4]);
    assert_eq!(net.resets, 0);
}

fn committed_since(net: &Net, from: usize) -> Vec<u64> {
    net.committers[from..].to_vec()
}

#[test]
fn a_designee_whose_welcomes_two_newcomers_cannot_open_commits_no_other_batch() {
    let mut net = Net::new();
    for user in [1, 2, 4] {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 4]);
    net.hostile.insert(1, Garble::Welcome);
    net.enter(3);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.reports.len(), 1, "{:?}", net.reports);
    assert_eq!(net.reports[0].0, 3);
    assert_eq!(net.committers.last(), Some(&2), "{:?}", net.committers);
    net.leave(4);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    assert_eq!(
        net.committers.last(),
        Some(&1),
        "a single report never bars the most senior member from other batches"
    );
    net.enter(5);
    net.settle();
    net.assert_converged(&[1, 2, 3, 5]);
    assert_eq!(net.reports.len(), 2, "{:?}", net.reports);
    let since = net.committers.len();
    net.enter(6);
    net.settle();
    net.leave(2);
    net.settle();
    net.enter(7);
    net.settle();
    net.assert_converged(&[1, 3, 5, 6, 7]);
    assert!(
        !committed_since(&net, since).contains(&1),
        "{:?}",
        net.committers
    );
    assert_eq!(net.reports.len(), 2);
    assert_eq!(net.resets, 2);
}

#[test]
fn a_commit_no_member_can_process_costs_its_author_the_next_batches_at_once() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.hostile.insert(1, Garble::Commit);
    net.enter(4);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    let mut reporters: Vec<u64> = net.reports.iter().map(|(user, _)| *user).collect();
    reporters.sort_unstable();
    assert_eq!(reporters, vec![2, 3]);
    let since = net.committers.len();
    net.enter(5);
    net.settle();
    net.leave(2);
    net.settle();
    net.assert_converged(&[1, 3, 4, 5]);
    assert!(
        !committed_since(&net, since).contains(&1),
        "{:?}",
        net.committers
    );
    assert_eq!(net.reports.len(), 2);
}

#[test]
fn a_lone_false_reporter_never_costs_an_honest_designee_the_batches_of_others() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3]);
    assert!(net.accuse(3).is_empty());
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    assert_eq!(net.committers.last(), Some(&2));
    net.enter(4);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(
        net.committers.last(),
        Some(&1),
        "the honest designee is designated again"
    );
    net.accuse(3);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.committers.last(), Some(&2));
    let opened_by_2 = net.room.epoch().expect("an epoch");
    assert_eq!(net.committer_of_a_batch_for(4), 1);
    net.accuse_author_of(3, opened_by_2);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(
        net.committers.last(),
        Some(&4),
        "a lone reporter only steers its own admission to a member it has not accused"
    );
    let opened_by_4 = net.room.epoch().expect("an epoch");
    assert_eq!(net.committer_of_a_batch_for(2), 1);
    net.accuse_author_of(3, opened_by_4);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(
        net.committers.last(),
        Some(&1),
        "once a lone reporter has accused every member, seniority decides again"
    );
    for _ in 0..3 {
        net.accuse(3);
        net.settle();
        net.assert_converged(&[1, 2, 3, 4]);
        assert_eq!(net.committers.last(), Some(&1));
    }
    net.leave(3);
    net.settle();
    net.enter(5);
    net.settle();
    net.assert_converged(&[1, 2, 4, 5]);
    assert_eq!(net.committers.last(), Some(&1));
}

#[test]
fn failure_reports_count_once_and_only_from_recipients_within_the_window() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let group_id = net.room.group_id().expect("group");
    let refused = |out: &[Outgoing]| {
        matches!(
            out,
            [Outgoing {
                event: Event::Rejected {
                    submission: Submission::Failure,
                    reason: Reason::Invalid,
                    ..
                },
                ..
            }]
        )
    };
    let own = net.room.report(&net.ds, 1, &group_id, 2, net.now);
    assert!(refused(&own), "{own:?}");
    let unknown = net.room.report(&net.ds, 2, &group_id, 99, net.now);
    assert!(refused(&unknown), "{unknown:?}");
    let other_group = net.room.report(&net.ds, 2, &[9; 16], 2, net.now);
    assert!(refused(&other_group), "{other_group:?}");
    net.enter(4);
    net.settle();
    let stranger = net.room.report(&net.ds, 4, &group_id, 2, net.now);
    assert!(refused(&stranger), "{stranger:?}");
    assert!(net
        .room
        .report(&net.ds, 2, &group_id, 3, net.now)
        .is_empty());
    assert!(net
        .room
        .report(&net.ds, 2, &group_id, 3, net.now)
        .is_empty());
    assert_eq!(
        net.committer_of_a_batch_for(4),
        1,
        "one reporter counts once"
    );
    net.advance(REPORT_WINDOW + Duration::from_secs(1));
    let late = net.room.report(&net.ds, 3, &group_id, 3, net.now);
    assert!(refused(&late), "{late:?}");
    assert_eq!(net.committer_of_a_batch_for(4), 1);
    net.assert_converged(&[1, 2, 3, 4]);
}

#[derive(Default)]
struct Omission {
    key: Option<Vec<u8>>,
    sealed: Option<Vec<u8>>,
    swap: Option<(Vec<u8>, Vec<u8>)>,
}

impl Omission {
    fn note(&mut self, key: &[u8], sealed: &openmls_traits::types::HpkeCiphertext) {
        if self.key.as_deref() == Some(key) && self.sealed.is_none() {
            let mut bytes = Vec::new();
            for part in [sealed.kem_output.as_slice(), sealed.ciphertext.as_slice()] {
                bytes.extend(crate::forge::varint(part.len()));
                bytes.extend_from_slice(part);
            }
            self.sealed = Some(bytes);
        }
    }

    fn find(&mut self, payload: &[u8]) {
        let Some(sealed) = self.sealed.as_ref().filter(|_| self.swap.is_none()) else {
            return;
        };
        let Some(at) = position(payload, sealed) else {
            return;
        };
        let (path, end) = (at - 37, at + sealed.len());
        assert_eq!(read_length(&payload[at - 2..]), sealed.len());
        let mut without = crate::forge::varint(read_length(&payload[path..]) - sealed.len() - 1);
        without.extend_from_slice(&payload[path + 2..at - 2]);
        without.push(0);
        self.swap = Some((payload[path..end].to_vec(), without));
    }

    fn apply(&self, data: &[u8]) -> Vec<u8> {
        let Some((from, to)) = &self.swap else {
            return data.to_vec();
        };
        match position(data, from) {
            Some(at) => [&data[..at], to.as_slice(), &data[at + from.len()..]].concat(),
            None => data.to_vec(),
        }
    }
}

fn position(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn read_length(bytes: &[u8]) -> usize {
    assert_eq!(bytes[0] >> 6, 1, "a length on two bytes");
    (usize::from(bytes[0] & 0x3f) << 8) | usize::from(bytes[1])
}

struct Skewed {
    inner: openmls_rust_crypto::RustCrypto,
    mask: std::sync::atomic::AtomicU32,
    calls: std::sync::atomic::AtomicU32,
    omission: std::sync::Mutex<Omission>,
    tag: std::sync::Mutex<Option<Vec<u8>>>,
    welcomes: std::sync::atomic::AtomicU8,
    short_path_secrets: std::sync::atomic::AtomicBool,
    raised: std::sync::Mutex<Vec<(u32, Vec<u8>)>>,
    misdirected: std::sync::Mutex<Option<usize>>,
}

const INTACT: u8 = 0;
const BARE: u8 = 1;
const PADDED: u8 = 2;

impl Skewed {
    fn new() -> Self {
        Self {
            inner: openmls_rust_crypto::RustCrypto::default(),
            mask: std::sync::atomic::AtomicU32::new(0),
            calls: std::sync::atomic::AtomicU32::new(0),
            omission: std::sync::Mutex::default(),
            tag: std::sync::Mutex::default(),
            welcomes: std::sync::atomic::AtomicU8::new(INTACT),
            short_path_secrets: std::sync::atomic::AtomicBool::new(false),
            raised: std::sync::Mutex::default(),
            misdirected: std::sync::Mutex::default(),
        }
    }

    fn omission(&self) -> std::sync::MutexGuard<'_, Omission> {
        self.omission.lock().expect("omission")
    }

    fn shaped(&self, info: &[u8], secret: &[u8]) -> Vec<u8> {
        let labelled = |label: &[u8]| position(info, label).is_some();
        if self
            .short_path_secrets
            .load(std::sync::atomic::Ordering::SeqCst)
            && labelled(b"UpdatePathNode")
        {
            return secret[..31].to_vec();
        }
        let welcomes = self.welcomes.load(std::sync::atomic::Ordering::SeqCst);
        if welcomes == INTACT || !labelled(b"Welcome") {
            return secret.to_vec();
        }
        let joiner = 1 + usize::from(secret[0]);
        assert_eq!(secret[joiner], 1, "a path secret for the newcomer");
        let rest = &secret[joiner + 2 + usize::from(secret[joiner + 1])..];
        if welcomes == BARE {
            return [&secret[..joiner], &[0], rest].concat();
        }
        let mut padded = crate::forge::varint(2 * (joiner - 1));
        padded.extend_from_slice(&secret[1..joiner]);
        padded.extend(std::iter::repeat_n(0, joiner - 1));
        padded.push(0);
        padded.extend_from_slice(rest);
        assert_eq!(padded.len(), secret.len());
        padded
    }
}

impl openmls_traits::crypto::OpenMlsCrypto for Skewed {
    fn supports(
        &self,
        ciphersuite: openmls_traits::types::Ciphersuite,
    ) -> Result<(), openmls_traits::types::CryptoError> {
        self.inner.supports(ciphersuite)
    }

    fn supported_ciphersuites(&self) -> Vec<openmls_traits::types::Ciphersuite> {
        self.inner.supported_ciphersuites()
    }

    fn hkdf_extract(
        &self,
        hash_type: openmls_traits::types::HashType,
        salt: &[u8],
        ikm: &[u8],
    ) -> Result<openmls::prelude::tls_codec::SecretVLBytes, openmls_traits::types::CryptoError>
    {
        self.inner.hkdf_extract(hash_type, salt, ikm)
    }

    fn hmac(
        &self,
        hash_type: openmls_traits::types::HashType,
        key: &[u8],
        message: &[u8],
    ) -> Result<openmls::prelude::tls_codec::SecretVLBytes, openmls_traits::types::CryptoError>
    {
        let message = self.omission().apply(message);
        if message.len() == 32 {
            if let Some(tag) = self.tag.lock().expect("tag").take() {
                return Ok(openmls::prelude::tls_codec::SecretVLBytes::new(tag));
            }
        }
        self.inner.hmac(hash_type, key, &message)
    }

    fn hkdf_expand(
        &self,
        hash_type: openmls_traits::types::HashType,
        prk: &[u8],
        info: &[u8],
        okm_len: usize,
    ) -> Result<openmls::prelude::tls_codec::SecretVLBytes, openmls_traits::types::CryptoError>
    {
        self.inner.hkdf_expand(hash_type, prk, info, okm_len)
    }

    fn hash(
        &self,
        hash_type: openmls_traits::types::HashType,
        data: &[u8],
    ) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        let data = self.omission().apply(data);
        self.inner.hash(hash_type, &data)
    }

    fn aead_encrypt(
        &self,
        alg: openmls_traits::types::AeadType,
        key: &[u8],
        data: &[u8],
        nonce: &[u8],
        aad: &[u8],
    ) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.inner.aead_encrypt(alg, key, data, nonce, aad)
    }

    fn aead_decrypt(
        &self,
        alg: openmls_traits::types::AeadType,
        key: &[u8],
        ct_tag: &[u8],
        nonce: &[u8],
        aad: &[u8],
    ) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.inner.aead_decrypt(alg, key, ct_tag, nonce, aad)
    }

    fn signature_key_gen(
        &self,
        alg: openmls_traits::types::SignatureScheme,
    ) -> Result<(Vec<u8>, Vec<u8>), openmls_traits::types::CryptoError> {
        self.inner.signature_key_gen(alg)
    }

    fn verify_signature(
        &self,
        alg: openmls_traits::types::SignatureScheme,
        data: &[u8],
        pk: &[u8],
        signature: &[u8],
    ) -> Result<(), openmls_traits::types::CryptoError> {
        self.inner.verify_signature(alg, data, pk, signature)
    }

    fn sign(
        &self,
        alg: openmls_traits::types::SignatureScheme,
        data: &[u8],
        key: &[u8],
    ) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.inner.sign(alg, data, key)
    }

    fn hpke_seal(
        &self,
        config: openmls_traits::types::HpkeConfig,
        pk_r: &[u8],
        info: &[u8],
        aad: &[u8],
        ptxt: &[u8],
    ) -> Result<openmls_traits::types::HpkeCiphertext, openmls_traits::types::CryptoError> {
        let mut shaped = self.shaped(info, ptxt);
        let mut misdirected = self.misdirected.lock().expect("misdirected");
        if position(info, b"UpdatePathNode").is_some() {
            match *misdirected {
                Some(0) => {
                    shaped.iter_mut().for_each(|byte| *byte ^= 0x5a);
                    *misdirected = None;
                }
                Some(later) => *misdirected = Some(later - 1),
                None => {}
            }
        }
        drop(misdirected);
        let sealed = self.inner.hpke_seal(config, pk_r, info, aad, &shaped)?;
        self.omission().note(pk_r, &sealed);
        Ok(sealed)
    }

    fn hpke_open(
        &self,
        config: openmls_traits::types::HpkeConfig,
        input: &openmls_traits::types::HpkeCiphertext,
        sk_r: &[u8],
        info: &[u8],
        aad: &[u8],
    ) -> Result<Vec<u8>, openmls_traits::types::CryptoError> {
        self.inner.hpke_open(config, input, sk_r, info, aad)
    }

    fn hpke_setup_sender_and_export(
        &self,
        config: openmls_traits::types::HpkeConfig,
        pk_r: &[u8],
        info: &[u8],
        exporter_context: &[u8],
        exporter_length: usize,
    ) -> Result<
        (
            openmls_traits::types::KemOutput,
            openmls_traits::types::ExporterSecret,
        ),
        openmls_traits::types::CryptoError,
    > {
        self.inner.hpke_setup_sender_and_export(
            config,
            pk_r,
            info,
            exporter_context,
            exporter_length,
        )
    }

    fn hpke_setup_receiver_and_export(
        &self,
        config: openmls_traits::types::HpkeConfig,
        enc: &[u8],
        sk_r: &[u8],
        info: &[u8],
        exporter_context: &[u8],
        exporter_length: usize,
    ) -> Result<openmls_traits::types::ExporterSecret, openmls_traits::types::CryptoError> {
        self.inner.hpke_setup_receiver_and_export(
            config,
            enc,
            sk_r,
            info,
            exporter_context,
            exporter_length,
        )
    }

    fn derive_hpke_keypair(
        &self,
        config: openmls_traits::types::HpkeConfig,
        ikm: &[u8],
    ) -> Result<openmls_traits::types::HpkeKeyPair, openmls_traits::types::CryptoError> {
        let mut pair = self.inner.derive_hpke_keypair(config, ikm)?;
        let call = self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let mask = self.mask.load(std::sync::atomic::Ordering::SeqCst);
        if call < 32 && mask & (1 << call) != 0 {
            pair.public = if call.is_multiple_of(2) {
                crate::forge::low_order_point().to_vec()
            } else {
                vec![0; 32]
            };
        }
        let mut raised = self.raised.lock().expect("raised");
        if let Some(at) = raised.iter().position(|(turn, _)| *turn == call) {
            pair.public = raised.remove(at).1;
        }
        Ok(pair)
    }
}

struct Poisoned {
    user: u64,
    crypto: Skewed,
    storage: openmls_rust_crypto::MemoryStorage,
    signer: openmls_basic_credential::SignatureKeyPair,
}

impl openmls_traits::OpenMlsProvider for Poisoned {
    type CryptoProvider = Skewed;
    type RandProvider = openmls_rust_crypto::RustCrypto;
    type StorageProvider = openmls_rust_crypto::MemoryStorage;

    fn storage(&self) -> &Self::StorageProvider {
        &self.storage
    }

    fn crypto(&self) -> &Self::CryptoProvider {
        &self.crypto
    }

    fn rand(&self) -> &Self::RandProvider {
        &self.crypto.inner
    }
}

impl Poisoned {
    fn new(user: u64) -> Self {
        let signer = openmls_basic_credential::SignatureKeyPair::new(
            crate::CIPHERSUITE.signature_algorithm(),
        )
        .expect("signer");
        let provider = Self {
            user,
            crypto: Skewed::new(),
            storage: openmls_rust_crypto::MemoryStorage::default(),
            signer,
        };
        provider
            .signer
            .store(openmls_traits::OpenMlsProvider::storage(&provider))
            .expect("stored signer");
        provider
    }

    fn twin(&self) -> Self {
        let signer = openmls_basic_credential::SignatureKeyPair::read(
            &self.storage,
            self.signer.public(),
            self.signer.signature_scheme(),
        )
        .expect("the same signer");
        let twin = Self {
            user: self.user,
            crypto: Skewed::new(),
            storage: openmls_rust_crypto::MemoryStorage::default(),
            signer,
        };
        twin.signer
            .store(openmls_traits::OpenMlsProvider::storage(&twin))
            .expect("stored signer");
        twin
    }

    fn poison(&self, mask: u32) {
        self.crypto
            .calls
            .store(0, std::sync::atomic::Ordering::SeqCst);
        self.crypto
            .mask
            .store(mask, std::sync::atomic::Ordering::SeqCst);
    }

    fn credential(&self) -> openmls::prelude::CredentialWithKey {
        openmls::prelude::CredentialWithKey {
            credential: openmls::prelude::BasicCredential::new(
                crate::identity_of(self.user).to_vec(),
            )
            .into(),
            signature_key: self.signer.public().into(),
        }
    }

    fn package(&self) -> Vec<u8> {
        let bundle = openmls::prelude::KeyPackage::builder()
            .build(crate::CIPHERSUITE, self, &self.signer, self.credential())
            .expect("key package");
        crate::serialize(&openmls::prelude::MlsMessageOut::from(
            bundle.key_package().clone(),
        ))
        .expect("key package bytes")
    }

    fn found(
        &self,
        ds: &Delivery,
        group_id: &[u8],
    ) -> (openmls::prelude::MlsGroup, Vec<u8>, Vec<u8>) {
        use openmls::prelude::{
            Extension, Extensions, ExternalSender, GroupId, MlsGroup, MlsGroupCreateConfig,
        };
        let sender = ExternalSender::new(
            ds.signature_key().to_vec().into(),
            crate::server_credential(),
        );
        let config = MlsGroupCreateConfig::builder()
            .ciphersuite(crate::CIPHERSUITE)
            .wire_format_policy(crate::wire_policy())
            .use_ratchet_tree_extension(true)
            .with_group_context_extensions(
                Extensions::single(Extension::ExternalSenders(vec![sender]))
                    .expect("group extensions"),
            )
            .build();
        let group = MlsGroup::new_with_group_id(
            self,
            &self.signer,
            &config,
            GroupId::from_slice(group_id),
            self.credential(),
        )
        .expect("group");
        let info = group
            .export_group_info(&self.crypto, &self.signer, false)
            .expect("group info");
        let info = crate::serialize(&info).expect("info bytes");
        let tree = crate::serialize(&group.export_ratchet_tree()).expect("tree bytes");
        (group, info, tree)
    }

    fn engage(
        &self,
        group: &mut openmls::prelude::MlsGroup,
        proposals: &[Vec<u8>],
    ) -> (Vec<u8>, Option<Vec<u8>>) {
        self.engage_with(group, proposals, None)
    }

    fn admit(
        &self,
        group: &mut openmls::prelude::MlsGroup,
        package: &[u8],
    ) -> (Vec<u8>, Option<Vec<u8>>) {
        let package =
            crate::key_package(&openmls_rust_crypto::OpenMlsRustCrypto::default(), package)
                .expect("the newcomer's package");
        let (commit, welcome, _) = group
            .commit_builder()
            .propose_adds(vec![package])
            .force_self_update(true)
            .load_psks(&self.storage)
            .expect("psks")
            .build(&self.crypto.inner, &self.crypto, self, |_| true)
            .expect("built commit")
            .stage_commit(self)
            .expect("staged commit")
            .into_messages();
        (
            crate::serialize(&commit).expect("commit bytes"),
            welcome.map(|welcome| crate::serialize(&welcome).expect("welcome bytes")),
        )
    }

    fn engage_with(
        &self,
        group: &mut openmls::prelude::MlsGroup,
        proposals: &[Vec<u8>],
        leaf: Option<openmls::prelude::LeafNodeParameters>,
    ) -> (Vec<u8>, Option<Vec<u8>>) {
        use openmls::prelude::ProcessedMessageContent;
        for bytes in proposals {
            let processed = group
                .process_message(self, crate::protocol(bytes).expect("proposal"))
                .expect("processed proposal");
            let ProcessedMessageContent::ProposalMessage(proposal) = processed.into_content()
            else {
                panic!("a proposal");
            };
            group
                .store_pending_proposal(&self.storage, *proposal)
                .expect("stored proposal");
        }
        let builder = group
            .commit_builder()
            .consume_proposal_store(true)
            .force_self_update(true);
        let builder = match leaf {
            Some(leaf) => builder.leaf_node_parameters(leaf),
            None => builder,
        };
        let (commit, welcome, _) = builder
            .load_psks(&self.storage)
            .expect("psks")
            .build(&self.crypto.inner, &self.crypto, self, |_| true)
            .expect("built commit")
            .stage_commit(self)
            .expect("staged commit")
            .into_messages();
        let commit = crate::serialize(&commit).expect("commit bytes");
        (
            self.crypto.omission().apply(&commit),
            welcome.map(|welcome| crate::serialize(&welcome).expect("welcome bytes")),
        )
    }
}

impl openmls_traits::signatures::Signer for Poisoned {
    fn sign(&self, payload: &[u8]) -> Result<Vec<u8>, openmls_traits::signatures::SignerError> {
        let mut omission = self.crypto.omission();
        omission.find(payload);
        let altered = omission.apply(payload);
        if altered == payload {
            return self.signer.sign(payload);
        }
        let content = 1 + usize::from(payload[0]);
        let mut framed = altered[..content].to_vec();
        framed.extend(crate::forge::varint(altered.len() - content - 2));
        framed.extend_from_slice(&altered[content + 2..]);
        self.signer.sign(&framed)
    }

    fn signature_scheme(&self) -> openmls_traits::types::SignatureScheme {
        self.signer.signature_scheme()
    }
}

fn create_event(out: &[Outgoing], user: u64) -> Vec<u8> {
    out.iter()
        .find_map(|outgoing| match &outgoing.event {
            Event::Create { group_id } if outgoing.user == user => Some(group_id.clone()),
            _ => None,
        })
        .expect("the founder is asked to create the group")
}

#[test]
fn a_founder_leaf_with_an_unusable_encryption_key_is_refused() {
    let net = Net::new();
    let mut room = Room::new(CHANNEL);
    let founder = Poisoned::new(1);
    let out = room.publish(&net.ds, 1, net.now, &founder.package(), net.now);
    let group_id = create_event(&out, 1);
    founder.poison(u32::MAX);
    let (_, info, tree) = founder.found(&net.ds, &group_id);
    let refused = room.found(&net.ds, 1, &group_id, &info, &tree, net.now);
    assert!(
        matches!(
            refused[..],
            [Outgoing {
                event: Event::Rejected {
                    submission: Submission::GroupInfo,
                    reason: Reason::Invalid,
                    ..
                },
                ..
            }]
        ),
        "{refused:?}"
    );
    assert_eq!(room.epoch(), None);
}

fn founded_by_a_forger(net: &mut Net) -> (Poisoned, openmls::prelude::MlsGroup) {
    let founder = Poisoned::new(1);
    net.now += Duration::from_millis(1);
    net.present.push((1, net.now));
    let out = net
        .room
        .publish(&net.ds, 1, net.now, &founder.package(), net.now);
    let group_id = create_event(&out, 1);
    let (group, info, tree) = founder.found(&net.ds, &group_id);
    let founded = net.room.found(&net.ds, 1, &group_id, &info, &tree, net.now);
    assert!(founded.is_empty(), "{founded:?}");
    (founder, group)
}

fn batch_queued_for(net: &Net, user: u64) -> Vec<Vec<u8>> {
    net.queue
        .iter()
        .find_map(|(outgoing, _)| match &outgoing.event {
            Event::Proposals { proposals, .. } if outgoing.user == user => Some(proposals.clone()),
            _ => None,
        })
        .expect("a batch for this member")
}

fn poisoned_commit(mask: u32) -> Net {
    let mut net = Net::new();
    let (founder, mut group) = founded_by_a_forger(&mut net);
    net.enter(2);
    founder.poison(mask);
    let (commit, welcome) = founder.engage(&mut group, &batch_queued_for(&net, 1));
    let verdict = net
        .room
        .commit(&net.ds, 1, 0, &commit, welcome.as_deref(), net.now);
    let accepted = verdict
        .iter()
        .any(|outgoing| matches!(outgoing.event, Event::Commit { .. }));
    assert_eq!(accepted, mask == 0, "mask {mask:#b}: {verdict:?}");
    net.emit(verdict);
    net
}

#[test]
fn a_member_a_commit_leaves_without_its_secret_reports_its_author() {
    let mut net = Net::new();
    let (founder, mut group) = founded_by_a_forger(&mut net);
    for (epoch, newcomer) in [(0, 2), (1, 3)] {
        net.enter(newcomer);
        if newcomer == 3 {
            let key = net.clients[&2].signature_key().to_vec();
            let member = group.members().find(|member| member.signature_key == key);
            founder.crypto.omission().key = member.map(|member| member.encryption_key);
        }
        let (commit, welcome) = founder.engage(&mut group, &batch_queued_for(&net, 1));
        group.merge_pending_commit(&founder).expect("merged commit");
        let out = net
            .room
            .commit(&net.ds, 1, epoch, &commit, welcome.as_deref(), net.now);
        assert_eq!(net.room.epoch(), Some(epoch + 1), "{out:?}");
        net.emit(out);
        net.settle();
    }
    assert!(founder.crypto.omission().swap.is_some());
    assert_eq!(net.reports, vec![(2, 2)]);
    assert_eq!(
        net.committers.last(),
        Some(&3),
        "the member left out is admitted again by one it has not accused"
    );
    assert_eq!(net.room.members(), vec![1, 2, 3]);
    assert_eq!(net.clients[&2].epoch(), net.room.epoch());
    assert_eq!(net.secret(2), net.secret(3));
}

#[test]
fn a_commit_whose_update_path_holds_an_unusable_key_is_refused_and_another_founds() {
    poisoned_commit(0);
    for mask in [0b01, 0b10, 0b11] {
        let mut net = poisoned_commit(mask);
        assert_eq!(net.room.epoch(), None, "mask {mask:#b}");
        assert_eq!(net.room.founder(), Some(2), "mask {mask:#b}");
        net.settle();
        net.republish(1);
        net.settle();
        net.assert_converged(&[1, 2]);
        assert_eq!(net.committers, vec![1, 2], "mask {mask:#b}");
        net.enter(3);
        net.settle();
        net.assert_converged(&[1, 2, 3]);
        assert_eq!(net.committers.last(), Some(&2));
        let group = net.room.group_id();
        net.leave(2);
        net.settle();
        net.leave(3);
        net.settle();
        net.assert_converged(&[1]);
        net.enter(4);
        net.settle();
        net.assert_converged(&[1, 4]);
        assert_eq!(net.committers.last(), Some(&1));
        assert_eq!(
            net.room.group_id(),
            group,
            "a failure is forgotten once a Commit has been accepted"
        );
    }
}

#[test]
fn a_key_package_valid_from_within_the_clock_margin_is_refused_and_one_from_before_is_kept() {
    use openmls::prelude::Lifetime;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("clock after the epoch")
        .as_secs();
    let margin = 30 * 60;
    let not_after = now + 60 * 24 * 60 * 60;
    refused_at_publication(|builder| {
        builder.key_package_lifetime(Lifetime::init(now - margin + 60, not_after))
    });
    let mut net = Net::new();
    net.enter(1);
    net.settle();
    net.now += Duration::from_millis(1);
    net.present.push((2, net.now));
    let forger = Forger::new(2);
    let kept = forger.package(|builder| {
        builder.key_package_lifetime(Lifetime::init(now - margin - 60, not_after))
    });
    let out = net.room.publish(&net.ds, 2, net.now, &kept, net.now);
    assert!(
        matches!(out[0].event, Event::ExternalSender { .. }),
        "{out:?}"
    );
    assert!(net.room.has(2));
    assert!(
        Lifetime::init(now - margin - 60, not_after)
            .validate_with_time(std::time::UNIX_EPOCH + Duration::from_secs(now - margin + 1))
            .is_ok(),
        "a member whose clock lags the server by the margin accepts the kept package"
    );
}

#[test]
fn people_whose_clocks_are_two_hours_apart_share_an_epoch() {
    for (user, skew) in [(1, -7_200), (1, 7_200), (2, -7_200), (2, 7_200)] {
        let mut net = Net::new();
        net.skews.insert(user, skew);
        for newcomer in [1, 2] {
            net.enter(newcomer);
            net.settle();
        }
        net.assert_converged(&[1, 2]);
        assert_eq!(net.secret(1), net.secret(2));
        assert_eq!((net.resets, net.rejections.len()), (0, 0));
    }
}

#[test]
fn a_member_adds_somebody_whose_clock_is_two_hours_ahead_of_its_own() {
    let mut net = Net::new();
    net.enter(1);
    net.settle();
    let (group_id, epoch) = (net.room.group_id(), net.room.epoch());
    let (group_id, epoch) = (group_id.expect("a group"), epoch.expect("an epoch"));
    let newcomer = Session::with_validity(2, validity(usual(7_200))).expect("session");
    let add = net.ds.forge_add(&group_id, epoch, newcomer.key_package());
    let member = net.clients.get_mut(&1).expect("the member");
    let submitted = member.proposals(&group_id, epoch, &[add], 1, &[1, 2]);
    assert!(matches!(submitted, Ok(Some(_))));
}

#[test]
fn only_commit_failures_the_committer_caused_are_reported() {
    use openmls::prelude::{
        ApplyUpdatePathError, ProcessMessageError, ProposalValidationError, StageCommitError,
        ValidationError,
    };
    use openmls::treesync::errors::{LeafNodeValidationError, LifetimeError};
    let lifetime = |error: LifetimeError| {
        ProcessMessageError::<()>::InvalidCommit(StageCommitError::ProposalValidationError(
            ProposalValidationError::LeafNodeValidation(LeafNodeValidationError::Lifetime(error)),
        ))
    };
    let committer_faults = [
        ProcessMessageError::<()>::ValidationError(ValidationError::InvalidMembershipTag),
        ProcessMessageError::ValidationError(ValidationError::InvalidSignature),
        ProcessMessageError::ValidationError(ValidationError::UnknownMember),
        ProcessMessageError::InvalidCommit(StageCommitError::ConfirmationTagMismatch),
        ProcessMessageError::InvalidCommit(StageCommitError::UpdatePathError(
            ApplyUpdatePathError::UnableToDecrypt,
        )),
        ProcessMessageError::InvalidCommit(StageCommitError::UpdatePathError(
            ApplyUpdatePathError::PathMismatch,
        )),
        ProcessMessageError::InvalidCommit(StageCommitError::UpdatePathError(
            ApplyUpdatePathError::MissingCiphertext,
        )),
    ];
    for error in &committer_faults {
        assert_eq!(crate::client::blame(error), Fault::Corrupt, "{error:?}");
    }
    let local_faults = [
        lifetime(LifetimeError::NotValidYet {
            not_before: 2,
            now: 1,
        }),
        lifetime(LifetimeError::Expired {
            not_after: 1,
            now: 2,
        }),
        ProcessMessageError::InvalidCommit(StageCommitError::EpochMismatch),
        ProcessMessageError::InvalidCommit(StageCommitError::MissingDecryptionKey),
        ProcessMessageError::InvalidCommit(StageCommitError::MissingProposal),
        ProcessMessageError::InvalidCommit(StageCommitError::OwnKeyNotFound),
        ProcessMessageError::InvalidCommit(StageCommitError::UpdatePathError(
            ApplyUpdatePathError::MissingSender,
        )),
        ProcessMessageError::InvalidCommit(StageCommitError::UpdatePathError(
            ApplyUpdatePathError::MissingOwnLeaf,
        )),
        ProcessMessageError::InvalidCommit(StageCommitError::UpdatePathError(
            ApplyUpdatePathError::ParentHashMismatch,
        )),
        ProcessMessageError::ValidationError(ValidationError::WrongEpoch),
        ProcessMessageError::StorageError(()),
    ];
    for error in &local_faults {
        assert_eq!(crate::client::blame(error), Fault::Resync, "{error:?}");
    }
}

#[test]
fn only_a_disagreement_with_the_state_of_a_welcome_is_blamed_on_its_author() {
    use crate::client::{built, faced, proposed, Cause};
    use openmls::prelude::{
        CommitToPendingProposalsError, CreateCommitError, ProcessMessageError,
        ProposalValidationError, ValidationError,
    };
    assert_eq!(faced(true, Cause::Divergence), Fault::Corrupt);
    assert_eq!(faced(false, Cause::Divergence), Fault::Resync);
    assert_eq!(faced(true, Cause::Local), Fault::Resync);
    assert_eq!(faced(false, Cause::Local), Fault::Resync);
    let processed =
        |error: ValidationError| proposed(&ProcessMessageError::<()>::ValidationError(error));
    assert_eq!(processed(ValidationError::UnknownMember), Cause::Divergence);
    for local in [
        ValidationError::WrongEpoch,
        ValidationError::WrongGroupId,
        ValidationError::InvalidSignature,
        ValidationError::UnauthorizedExternalSender,
    ] {
        assert_eq!(processed(local), Cause::Local);
    }
    let creating = |error: CreateCommitError| {
        built(&CommitToPendingProposalsError::<()>::CreateCommitError(
            error,
        ))
    };
    for divergence in [
        CreateCommitError::CannotRemoveSelf,
        CreateCommitError::ProposalValidationError(ProposalValidationError::UnknownMember),
        CreateCommitError::ProposalValidationError(ProposalValidationError::DuplicateEncryptionKey),
        CreateCommitError::ProposalValidationError(ProposalValidationError::DuplicateSignatureKey),
    ] {
        assert_eq!(creating(divergence), Cause::Divergence);
    }
    for local in [
        CreateCommitError::OwnKeyNotFound,
        CreateCommitError::MissingProposal,
        CreateCommitError::MissingCredential,
        CreateCommitError::InvalidLeafNodeParameters,
    ] {
        assert_eq!(creating(local), Cause::Local);
    }
}

fn parked_welcome(net: &mut Net, user: u64) -> (Vec<u8>, u64, Vec<u8>, Vec<u8>) {
    net.parked
        .iter()
        .find_map(|(outgoing, _)| match (&outgoing.event, outgoing.user) {
            (
                Event::Welcome {
                    group_id,
                    epoch,
                    welcome,
                    confirmation_tag,
                },
                parked,
            ) if parked == user => Some((
                group_id.clone(),
                *epoch,
                welcome.clone(),
                confirmation_tag.clone(),
            )),
            _ => None,
        })
        .expect("welcome parked for the newcomer")
}

#[test]
fn a_welcome_whose_group_differs_from_the_accepted_commit_is_reported() {
    for variant in 0..3 {
        let mut net = Net::new();
        for user in 1..=2 {
            net.enter(user);
            net.settle();
        }
        net.hold(3);
        net.enter(3);
        net.settle();
        let (mut group_id, mut epoch, welcome, mut tag) = parked_welcome(&mut net, 3);
        match variant {
            0 => tag = flip_last(&tag),
            1 => group_id[15] ^= 1,
            _ => epoch += 1,
        }
        let signature_key = net.ds.signature_key().to_vec();
        let newcomer = net.clients.get_mut(&3).expect("newcomer");
        newcomer
            .accept_external_sender(&signature_key, SERVER_IDENTITY)
            .expect("external sender");
        assert_eq!(
            newcomer.welcome(&group_id, epoch, &welcome, &tag),
            Err(Fault::Corrupt),
            "variant {variant}"
        );
        assert_eq!(newcomer.epoch(), None);
    }
}

#[test]
fn an_earlier_designee_accused_while_its_batch_waits_is_relieved_and_then_refused() {
    let mut net = Net::new();
    for user in 1..=4 {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.committers.last(), Some(&1));
    let group_id = net.room.group_id().expect("group");
    let epoch = net.room.epoch().expect("epoch");
    net.hold(1);
    net.hold(2);
    net.republish(4);
    net.settle();
    assert_eq!(net.room.committer(), Some(1));
    let out = net.room.report(&net.ds, 4, &group_id, epoch, net.now);
    assert!(
        out.iter()
            .any(|outgoing| matches!(outgoing.event, Event::Proposals { committer: 2, .. })),
        "{out:?}"
    );
    net.emit(out);
    assert_eq!(net.room.committer(), Some(2));
    net.release(1);
    net.settle();
    assert_eq!(
        net.room.epoch(),
        Some(epoch),
        "the relieved designee's commit is refused"
    );
    net.release(2);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.room.epoch(), Some(epoch + 1));
    net.enter(5);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4, 5]);
    assert_eq!(
        net.committers.last(),
        Some(&1),
        "one accusation costs the batch of its reporter, not the next ones"
    );
}

#[test]
fn an_earlier_designee_two_members_accuse_while_its_batch_waits_is_relieved_and_then_refused() {
    let mut net = Net::new();
    for user in 1..=4 {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.committers.last(), Some(&1));
    let group_id = net.room.group_id().expect("group");
    let epoch = net.room.epoch().expect("epoch");
    net.hold(1);
    net.hold(2);
    net.enter(5);
    net.settle();
    assert_eq!(net.room.committer(), Some(1));
    let first = net.room.report(&net.ds, 3, &group_id, epoch, net.now);
    net.emit(first);
    assert_eq!(
        net.room.committer(),
        Some(1),
        "one report from a member outside the batch keeps the designee"
    );
    let second = net.room.report(&net.ds, 4, &group_id, epoch, net.now);
    assert!(
        second
            .iter()
            .any(|outgoing| matches!(outgoing.event, Event::Proposals { committer: 2, .. })),
        "{second:?}"
    );
    net.emit(second);
    assert_eq!(net.room.committer(), Some(2));
    net.release(1);
    net.settle();
    assert_eq!(
        net.room.epoch(),
        Some(epoch),
        "the relieved designee's commit is refused"
    );
    net.release(2);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4, 5]);
    assert_eq!(net.room.epoch(), Some(epoch + 1));
    assert_eq!(net.committers.last(), Some(&2));
    net.enter(6);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4, 5, 6]);
    assert_eq!(
        net.committers.last(),
        Some(&2),
        "two accusations cost the next batches too"
    );
}

#[test]
fn what_a_room_keeps_stays_bounded_while_accounts_come_and_go() {
    let mut net = Net::new();
    for user in 1..=2 {
        net.enter(user);
        net.settle();
    }
    for passer in 100..120 {
        net.enter(passer);
        net.settle();
        net.frame(&[passer]);
        net.settle();
        assert!(net.room.kept().accusations > 0);
        net.leave(passer);
        net.settle();
        let kept = net.room.kept();
        assert!(kept.accusations <= 6, "{kept:?}");
        assert!(kept.ranks <= 2 && kept.failed <= 2, "{kept:?}");
        assert!(kept.refused <= 2, "{kept:?}");
        assert!(kept.delivered <= REPORT_HISTORY, "{kept:?}");
        assert!(kept.stored <= GROUP_VALUES, "{kept:?}");
    }
    net.assert_converged(&[1, 2]);
}

#[test]
fn a_group_keeps_no_proposal_of_its_past_epochs() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    let mut members = BTreeMap::new();
    for _ in 0..30 {
        net.republish(3);
        let kept = net.room.kept();
        assert!(kept.stored <= GROUP_VALUES, "{kept:?}");
        net.settle();
        let kept = net.room.kept();
        assert!(kept.stored <= GROUP_VALUES, "{kept:?}");
        for user in [1, 2] {
            let stored = net.clients[&user].stored();
            let first = *members.entry(user).or_insert(stored);
            assert_eq!(stored, first, "member {user}");
        }
    }
    assert_eq!(net.room.epoch(), Some(32));
    net.assert_converged(&[1, 2, 3]);
}

#[test]
fn no_two_groups_of_a_channel_share_an_identifier() {
    let mut net = Net::new();
    let mut seen = BTreeSet::new();
    for _ in 0..3 {
        net.room = Room::new(CHANNEL);
        net.enter(1);
        net.settle();
        assert!(seen.insert(net.room.group_id().expect("group")));
        net.republish(1);
        net.settle();
        assert!(seen.insert(net.room.group_id().expect("group")));
        net.leave(1);
        net.settle();
        assert!(net.room.is_empty());
    }
    let channel = CHANNEL.to_be_bytes();
    assert!(seen.iter().all(|id| id.len() == 16 && id[..8] == channel));
}

#[test]
fn a_room_nobody_manages_to_found_keeps_nothing_of_those_who_left() {
    let mut net = Net::new();
    net.hold(1);
    net.enter(1);
    for passer in 100..110 {
        net.hold(passer);
        net.enter(passer);
        net.advance(COMMIT_TIMEOUT);
        assert_eq!(net.room.founder(), Some(passer));
        net.advance(COMMIT_TIMEOUT);
        assert_eq!(net.room.founder(), Some(1));
        net.leave(passer);
        let kept = net.room.kept();
        assert!(kept.failed <= 1 && kept.ranks <= 1, "{kept:?}");
        assert_eq!(
            kept.refused + kept.accusations + kept.delivered,
            0,
            "{kept:?}"
        );
    }
}

#[test]
fn a_newcomer_everybody_refused_is_forgotten_a_minute_after_it_left() {
    let mut net = Net::new();
    for user in 1..=2 {
        net.enter(user);
        net.settle();
    }
    for passer in 100..103 {
        for user in [1, 2, passer] {
            net.hold(user);
        }
        net.enter(passer);
        net.settle();
        while let Some(user) = net.room.committer() {
            net.republish(user);
        }
        let founder = net.room.founder().expect("a founder");
        assert_ne!(founder, passer);
        net.republish(founder);
        assert_eq!(net.room.founder(), Some(passer));
        net.advance(COMMIT_TIMEOUT);
        assert!(!net.room.has(passer));
        net.leave(passer);
        for user in [1, 2] {
            net.release(user);
        }
        net.settle();
        net.assert_converged(&[1, 2]);
    }
    assert_eq!(net.room.kept().refused, 3);
    net.advance(FOUNDING_RETRY);
    let present = net.present.clone();
    net.room.sync(&net.ds, &present, net.now);
    assert_eq!(net.room.kept().refused, 0);
}

#[test]
fn a_member_that_failed_founds_only_when_no_other_participant_can() {
    let mut net = poisoned_commit(0b01);
    net.hold(2);
    net.settle();
    assert_eq!(net.room.founder(), Some(2));
    net.republish(1);
    net.enter(3);
    net.hold(3);
    net.settle();
    net.advance(COMMIT_TIMEOUT);
    net.settle();
    assert_eq!(net.room.founder(), Some(3));
    net.advance(COMMIT_TIMEOUT);
    assert_eq!(net.room.founder(), Some(1));
    net.settle();
    net.release(2);
    net.release(3);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
}

#[test]
fn a_member_that_stops_answering_delays_a_single_batch() {
    let mut net = Net::new();
    for user in 1..=2 {
        net.enter(user);
        net.settle();
    }
    net.hold(1);
    net.enter(3);
    net.settle();
    assert_eq!(net.room.committer(), Some(1));
    net.advance(COMMIT_TIMEOUT);
    net.settle();
    for user in 4..=6 {
        net.enter(user);
        net.settle();
        assert_eq!(net.room.committer(), None);
        assert_eq!(net.committers.last(), Some(&2));
    }
    net.release(1);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4, 5, 6]);
}

#[test]
fn a_member_that_failed_comes_before_later_arrivals_once_a_commit_is_accepted() {
    let mut net = Net::new();
    for user in 1..=2 {
        net.enter(user);
        net.settle();
    }
    net.hold(1);
    net.enter(3);
    net.settle();
    assert_eq!(net.room.committer(), Some(1));
    net.advance(COMMIT_TIMEOUT);
    assert_eq!(net.room.committer(), Some(2));
    net.settle();
    net.release(1);
    net.settle();
    net.enter(4);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    net.leave(2);
    net.settle();
    net.assert_converged(&[1, 3, 4]);
    net.leave(3);
    net.settle();
    net.assert_converged(&[1, 4]);
    assert_eq!(net.committers.last(), Some(&1));
}

#[test]
fn an_accusation_alone_weighs_only_on_the_batches_of_its_reporter() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.accuse(3);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    assert_eq!(net.committers.last(), Some(&2));
    net.leave(3);
    net.settle();
    net.enter(4);
    net.settle();
    assert_eq!(net.committers.last(), Some(&1));
    net.enter(3);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.committers.last(), Some(&2));
    net.enter(5);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4, 5]);
    assert_eq!(net.committers.last(), Some(&1));
}

#[test]
fn two_hostile_senior_members_cannot_hold_newcomers_out_while_an_honest_one_can_commit() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3]);
    let epoch = net.room.epoch().expect("epoch");
    net.hostile.insert(1, Garble::Welcome);
    net.hostile.insert(2, Garble::Welcome);
    net.enter(4);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.reports, vec![(4, epoch + 1), (4, epoch + 2)]);
    assert_eq!(
        net.committers.last(),
        Some(&3),
        "the newcomer is admitted by the member it has not accused"
    );
    net.leave(4);
    net.settle();
    net.assert_converged(&[1, 2, 3]);
    assert_eq!(
        net.committers.last(),
        Some(&1),
        "one reporter costs a member no other batch"
    );
    net.enter(5);
    net.settle();
    net.assert_converged(&[1, 2, 3, 5]);
    assert_eq!(net.reports.len(), 4, "{:?}", net.reports);
    assert!(net.reports[2..].iter().all(|(user, _)| *user == 5));
    assert_eq!(net.committers.last(), Some(&3));
    net.enter(6);
    net.settle();
    net.assert_converged(&[1, 2, 3, 5, 6]);
    assert_eq!(net.reports.len(), 4);
    assert_eq!(net.committers.last(), Some(&3));
}

#[test]
fn two_accomplices_who_report_honest_commits_set_back_at_most_two_honest_members() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3]);
    net.hostile.insert(1, Garble::Welcome);
    net.hostile.insert(2, Garble::Welcome);
    net.enter(4);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.committers.last(), Some(&3));
    net.frame(&[1, 2]);
    net.settle();
    net.leave(4);
    net.settle();
    net.enter(5);
    net.settle();
    net.assert_converged(&[1, 2, 3, 5]);
    assert_eq!(
        net.committers.last(),
        Some(&5),
        "the newcomer founds again a group nobody else may commit to for it"
    );
    net.frame(&[1, 2]);
    net.settle();
    net.enter(6);
    net.settle();
    net.assert_converged(&[1, 2, 3, 5, 6]);
    assert_eq!(net.committers.last(), Some(&6));
    let reports = net.reports.len();
    for _ in 0..3 {
        net.frame(&[1, 2]);
        net.settle();
        assert_eq!(
            net.committer_of_a_batch_for(3),
            6,
            "two accounts that spent their accusations set nobody else back"
        );
        net.assert_converged(&[1, 2, 3, 5, 6]);
    }
    net.enter(7);
    net.settle();
    net.assert_converged(&[1, 2, 3, 5, 6, 7]);
    assert_eq!(net.committers.last(), Some(&6));
    assert_eq!(net.reports.len(), reports);
}

#[test]
fn a_member_back_while_every_participant_is_accused_is_admitted_by_one_it_has_not_accused() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    net.hostile.insert(1, Garble::Welcome);
    net.hostile.insert(2, Garble::Welcome);
    net.enter(4);
    net.settle();
    assert_eq!(net.committers.last(), Some(&3));
    net.frame(&[1, 2]);
    net.settle();
    net.republish(3);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4]);
    assert_eq!(net.committers.last(), Some(&4));
    net.frame(&[1, 2]);
    net.settle();
    let reports = net.reports.len();
    for (back, admitting) in [(3, 4), (4, 3)] {
        net.republish(back);
        assert_eq!(
            net.room.committer(),
            Some(admitting),
            "when every participant is accused by two, a member the returning one has not accused commits first"
        );
        net.settle();
        net.assert_converged(&[1, 2, 3, 4]);
    }
    assert_eq!(net.reports.len(), reports);
    net.enter(5);
    net.settle();
    net.assert_converged(&[1, 2, 3, 4, 5]);
    assert_eq!(
        net.committers.last(),
        Some(&5),
        "somebody nobody has accused founds again a group whose every member two have accused"
    );
}

#[test]
fn a_reporter_spends_its_two_counted_accusations_only_on_members_two_have_not_yet_accused() {
    let mut net = Net::new();
    for user in 1..=7 {
        net.enter(user);
        net.settle();
    }
    net.assert_converged(&[1, 2, 3, 4, 5, 6, 7]);
    assert_eq!(net.committers.last(), Some(&1));
    net.frame(&[2]);
    net.settle();
    assert_eq!(net.committer_of_a_batch_for(7), 1);
    net.frame(&[2, 3, 4]);
    net.settle();
    assert_eq!(net.committer_of_a_batch_for(7), 2);
    net.frame(&[4, 5]);
    net.settle();
    assert_eq!(net.committer_of_a_batch_for(7), 3);
    net.frame(&[2, 4]);
    net.settle();
    assert_eq!(
        net.committer_of_a_batch_for(7),
        4,
        "a repeated accusation and one against a member two have accused spend no credit"
    );
    net.assert_converged(&[1, 2, 3, 4, 5, 6, 7]);
}

#[test]
fn members_no_longer_designated_agree_again_once_their_reporters_have_left() {
    for reporters in [[1, 2], [1, 3], [1, 4], [2, 3], [2, 4], [3, 4]] {
        let mut net = Net::new();
        for user in 1..=4 {
            net.enter(user);
            net.settle();
        }
        let others: Vec<u64> = (1..=4).filter(|user| !reporters.contains(user)).collect();
        for user in reporters.into_iter().cycle().take(6) {
            net.leave(user);
            net.enter(user);
            net.settle();
            if net
                .committers
                .last()
                .is_some_and(|last| others.contains(last))
            {
                net.frame(&reporters);
                net.settle();
            }
        }
        assert_eq!(
            net.committer_of_a_batch_for(reporters[1]),
            reporters[0],
            "the members two have accused commit to no batch"
        );
        for user in reporters {
            net.leave(user);
        }
        net.settle();
        net.assert_converged(&others);
        net.enter(5);
        net.settle();
        net.assert_converged(&[others[0], others[1], 5]);
        assert_eq!(net.secret(others[0]), net.secret(5));
    }
}

fn confirmation_tag_of(commit: &[u8]) -> Vec<u8> {
    let end = commit.len();
    assert_eq!((commit[end - 66], commit[end - 33]), (32, 32), "two tags");
    commit[end - 65..end - 33].to_vec()
}

fn welcome_for(out: &[Outgoing], user: u64) -> Vec<u8> {
    out.iter()
        .find_map(|outgoing| match &outgoing.event {
            Event::Welcome { welcome, .. } if outgoing.user == user => Some(welcome.clone()),
            _ => None,
        })
        .expect("a welcome for the newcomer")
}

fn secret_lengths(welcome: &[u8]) -> Vec<usize> {
    let openmls::prelude::MlsMessageBodyIn::Welcome(welcome) =
        crate::message(welcome).expect("welcome").extract()
    else {
        panic!("a welcome");
    };
    welcome
        .secrets()
        .iter()
        .map(|secret| crate::serialize(secret).expect("secret bytes").len())
        .collect()
}

fn interior_keys(group: &openmls::prelude::MlsGroup) -> Vec<Vec<u8>> {
    group
        .treesync()
        .full_parents()
        .map(|(_, parent)| crate::parent_parts(parent).expect("parent node").0)
        .collect()
}

fn engaged_by_a_forger(
    net: &mut Net,
    founder: &Poisoned,
    group: &mut openmls::prelude::MlsGroup,
    newcomer: u64,
) -> Vec<Outgoing> {
    let epoch = group.epoch().as_u64();
    net.enter(newcomer);
    let (commit, welcome) = founder.engage(group, &batch_queued_for(net, 1));
    group.merge_pending_commit(founder).expect("merged commit");
    let now = net.now;
    net.room
        .commit(&net.ds, 1, epoch, &commit, welcome.as_deref(), now)
}

fn admitted_by_a_twin(
    net: &mut Net,
    founder: &Poisoned,
    group: &mut openmls::prelude::MlsGroup,
    newcomer: u64,
    same_group: bool,
) -> Vec<Outgoing> {
    let twin = founder.twin();
    let mut parallel_id = net.room.group_id().expect("group");
    if !same_group {
        parallel_id[15] ^= 1;
    }
    let (mut parallel, _, _) = twin.found(&net.ds, &parallel_id);
    while same_group && parallel.epoch() < group.epoch() {
        twin.engage(&mut parallel, &[]);
        parallel
            .merge_pending_commit(&twin)
            .expect("parallel epoch");
    }
    let epoch = group.epoch().as_u64();
    net.enter(newcomer);
    let package = net.wire.last().cloned().expect("the newcomer's package");
    let batch = batch_queued_for(net, 1);
    let (parallel_commit, parallel_welcome) = if same_group {
        twin.engage(&mut parallel, &batch)
    } else {
        twin.admit(&mut parallel, &package)
    };
    founder
        .crypto
        .tag
        .lock()
        .expect("tag")
        .replace(confirmation_tag_of(&parallel_commit));
    let (commit, _) = founder.engage(group, &batch);
    assert!(founder.crypto.tag.lock().expect("tag").is_none());
    group.merge_pending_commit(founder).expect("merged commit");
    let out = net.room.commit(
        &net.ds,
        1,
        epoch,
        &commit,
        parallel_welcome.as_deref(),
        net.now,
    );
    assert_eq!(net.room.epoch(), Some(epoch + 1), "{out:?}");
    out
}

#[test]
fn a_newcomer_let_into_a_group_under_another_name_reports_its_admitter() {
    let mut net = Net::new();
    let (founder, mut group) = founded_by_a_forger(&mut net);
    let out = admitted_by_a_twin(&mut net, &founder, &mut group, 2, false);
    net.emit(out);
    net.settle();
    assert_eq!(net.reports, vec![(2, 1)]);
    assert!(!net
        .rejections
        .iter()
        .any(|(user, submission, ..)| *user == 2 && *submission == Submission::Failure));
}

#[test]
fn a_newcomer_let_into_a_parallel_group_reports_its_admitter_once_its_own_commit_is_refused() {
    let mut net = Net::new();
    let (founder, mut group) = founded_by_a_forger(&mut net);
    let out = admitted_by_a_twin(&mut net, &founder, &mut group, 2, true);
    net.emit(out);
    net.settle();
    assert!(net.reports.is_empty());
    assert_eq!(net.clients[&2].epoch(), Some(1));
    assert_eq!(net.clients[&2].admission(), Some(1));
    assert_ne!(
        net.clients[&2].authenticator(),
        Some(group.epoch_authenticator().as_slice().to_vec())
    );
    net.advance(REPORT_WINDOW + Duration::from_secs(1));
    net.enter(3);
    net.settle();
    net.advance(COMMIT_TIMEOUT);
    net.settle();
    assert_eq!(net.reports, vec![(2, 1)]);
    assert!(!net
        .rejections
        .iter()
        .any(|(user, submission, ..)| *user == 2 && *submission == Submission::Failure));
    net.advance(COMMIT_TIMEOUT);
    net.settle();
    net.assert_converged(&[2, 3]);
    assert_eq!(net.secret(2), net.secret(3));
}

#[test]
fn a_newcomer_let_into_a_parallel_group_reports_its_admitter_when_a_batch_does_not_fit_it() {
    let mut net = Net::new();
    let (founder, mut group) = founded_by_a_forger(&mut net);
    let out = engaged_by_a_forger(&mut net, &founder, &mut group, 2);
    net.emit(out);
    net.settle();
    let out = admitted_by_a_twin(&mut net, &founder, &mut group, 3, true);
    net.emit(out);
    net.settle();
    assert_eq!(net.reports, vec![(2, 2), (3, 2)]);
    assert!(!net
        .rejections
        .iter()
        .any(|(_, submission, ..)| *submission == Submission::Failure));
    for _ in 0..12 {
        net.advance(COMMIT_TIMEOUT);
        net.settle();
    }
    net.assert_converged(&[2, 3]);
    assert_eq!(net.secret(2), net.secret(3));
}

#[test]
fn a_newcomer_handed_no_path_secret_reports_its_admitter() {
    let mut lengths = Vec::new();
    for welcomes in [INTACT, BARE, PADDED] {
        let mut net = Net::new();
        let (founder, mut group) = founded_by_a_forger(&mut net);
        founder
            .crypto
            .welcomes
            .store(welcomes, std::sync::atomic::Ordering::SeqCst);
        let out = engaged_by_a_forger(&mut net, &founder, &mut group, 2);
        assert_eq!(net.room.epoch(), Some(1), "{out:?}");
        lengths.push(secret_lengths(&welcome_for(&out, 2)));
        net.emit(out);
        net.settle();
        let expected = if welcomes == INTACT {
            Vec::new()
        } else {
            vec![(2, 1)]
        };
        assert_eq!(net.reports, expected, "welcome {welcomes}");
    }
    assert_eq!(lengths[INTACT as usize], vec![152]);
    assert_eq!(lengths[BARE as usize], vec![118]);
    assert_eq!(lengths[PADDED as usize], vec![152]);
}

#[test]
fn a_member_given_a_path_secret_too_short_to_use_reports_its_author() {
    let mut net = Net::new();
    let (founder, mut group) = founded_by_a_forger(&mut net);
    for newcomer in [2, 3] {
        founder
            .crypto
            .short_path_secrets
            .store(newcomer == 3, std::sync::atomic::Ordering::SeqCst);
        let out = engaged_by_a_forger(&mut net, &founder, &mut group, newcomer);
        net.emit(out);
        net.settle();
    }
    assert_eq!(net.reports, vec![(2, 2)]);
    assert_eq!(net.clients[&2].epoch(), net.room.epoch());
    assert_eq!(net.secret(2), net.secret(3));
}

fn refused_package(out: &[Outgoing]) -> bool {
    matches!(
        out,
        [Outgoing {
            event: Event::Rejected {
                submission: Submission::KeyPackage,
                reason: Reason::Invalid,
                ..
            },
            ..
        }]
    )
}

#[test]
fn a_key_package_whose_key_already_sits_inside_the_tree_is_refused() {
    let mut net = Net::new();
    let (founder, mut group) = founded_by_a_forger(&mut net);
    for newcomer in [2, 3] {
        let out = engaged_by_a_forger(&mut net, &founder, &mut group, newcomer);
        net.emit(out);
        net.settle();
    }
    let taken = interior_keys(&group);
    assert!(!taken.is_empty());
    for key in taken {
        net.now += Duration::from_millis(1);
        let forger = Forger::new(9);
        for package in [
            forger.with_keys(None, Some(&key)),
            forger.with_keys(Some(&key), None),
        ] {
            let out = net.room.publish(&net.ds, 9, net.now, &package, net.now);
            assert!(refused_package(&out), "{out:?}");
        }
    }
}

#[test]
fn a_commit_that_raises_a_key_the_room_already_knows_is_refused() {
    for (turn, waiting) in [(0, false), (1, false), (0, true), (1, true)] {
        let mut net = Net::new();
        let (founder, mut group) = founded_by_a_forger(&mut net);
        let out = engaged_by_a_forger(&mut net, &founder, &mut group, 2);
        net.emit(out);
        net.settle();
        net.enter(3);
        let known = if waiting {
            let fresh = Session::new(9).expect("session");
            let key = crate::key_package(
                &openmls_rust_crypto::OpenMlsRustCrypto::default(),
                fresh.key_package(),
            )
            .expect("package")
            .leaf_node()
            .encryption_key()
            .clone();
            let key = crate::serialize(&key).expect("key bytes")[1..].to_vec();
            net.now += Duration::from_millis(1);
            net.present.push((9, net.now));
            let out = net
                .room
                .publish(&net.ds, 9, net.now, fresh.key_package(), net.now);
            assert!(!refused_package(&out), "{out:?}");
            key
        } else {
            interior_keys(&group).remove(0)
        };
        founder
            .crypto
            .raised
            .lock()
            .expect("raised")
            .push((turn, known));
        founder.poison(0);
        let (commit, welcome) = founder.engage(&mut group, &batch_queued_for(&net, 1));
        assert!(founder.crypto.raised.lock().expect("raised").is_empty());
        let out = net
            .room
            .commit(&net.ds, 1, 1, &commit, welcome.as_deref(), net.now);
        assert_eq!(
            net.room.epoch(),
            Some(1),
            "turn {turn}, waiting {waiting}: {out:?}"
        );
    }
}

#[test]
fn a_commit_whose_leaf_carries_more_than_a_member_leaf_is_refused() {
    use openmls::prelude::{
        Capabilities, Extension, ExtensionType, Extensions, LeafNodeParameters, UnknownExtension,
    };
    let large: Vec<ExtensionType> = (0..300)
        .map(|at| ExtensionType::Unknown(0xf000 + at))
        .collect();
    let marked = Capabilities::new(
        None,
        None,
        Some(&[ExtensionType::Unknown(0xff00)]),
        None,
        None,
    );
    let shapes = [
        None,
        Some(
            LeafNodeParameters::builder()
                .with_capabilities(marked)
                .with_extensions(
                    Extensions::single(Extension::Unknown(0xff00, UnknownExtension(vec![7; 16])))
                        .expect("leaf extensions"),
                )
                .build(),
        ),
        Some(
            LeafNodeParameters::builder()
                .with_capabilities(Capabilities::new(None, None, Some(&large), None, None))
                .build(),
        ),
    ];
    for shape in shapes {
        let honest = shape.is_none();
        let mut net = Net::new();
        let (founder, mut group) = founded_by_a_forger(&mut net);
        net.enter(2);
        let (commit, welcome) = founder.engage_with(&mut group, &batch_queued_for(&net, 1), shape);
        let out = net
            .room
            .commit(&net.ds, 1, 0, &commit, welcome.as_deref(), net.now);
        let accepted = out
            .iter()
            .any(|outgoing| matches!(outgoing.event, Event::Commit { .. }));
        let refused = out.iter().any(|outgoing| {
            matches!(
                outgoing.event,
                Event::Rejected {
                    submission: Submission::Commit,
                    reason: Reason::Invalid,
                    ..
                }
            )
        });
        assert_eq!((accepted, refused), (honest, !honest), "{out:?}");
    }
}

#[test]
fn a_member_leaf_stays_well_inside_the_bound_the_room_sets_on_leaves() {
    let session = Session::new(u64::MAX).expect("session");
    let package = crate::key_package(
        &openmls_rust_crypto::OpenMlsRustCrypto::default(),
        session.key_package(),
    )
    .expect("package");
    let length = crate::serialize(package.leaf_node())
        .expect("leaf bytes")
        .len();
    let after_a_commit = length + 17;
    assert!(
        after_a_commit + 48 <= crate::LEAF_NODE_MAX_BYTES,
        "{length} bytes"
    );
}

#[test]
fn a_welcome_for_every_newcomer_to_a_tree_of_the_largest_leaves_fits_its_frame() {
    use openmls::prelude::{Capabilities, ExtensionType};
    let shaped = |forger: &Forger, listed: u16| {
        let types: Vec<ExtensionType> = (0..listed)
            .map(|at| ExtensionType::Unknown(0xf000 + at))
            .collect();
        forger.package(|builder| {
            builder.leaf_node_capabilities(Capabilities::new(None, None, Some(&types), None, None))
        })
    };
    let leaf_of = |bytes: &[u8]| {
        crate::key_package(&openmls_rust_crypto::OpenMlsRustCrypto::default(), bytes)
            .and_then(|package| crate::serialize(package.leaf_node()))
            .expect("leaf bytes")
            .len()
    };
    let probe = Forger::new(2);
    let listed = (0..256)
        .take_while(|listed| leaf_of(&shaped(&probe, *listed)) <= crate::LEAF_NODE_MAX_BYTES)
        .last()
        .expect("room for a listed extension type");
    let mut net = Net::new();
    net.enter(1);
    net.enter(2);
    net.settle();
    net.republish(2);
    net.leave(2);
    for user in 3..=GROUP_MEMBERS_MAX as u64 + 1 {
        let package = shaped(&Forger::new(user), listed);
        assert!(leaf_of(&package) + 3 > crate::LEAF_NODE_MAX_BYTES);
        net.now += Duration::from_millis(1);
        net.present.push((user, net.now));
        let out = net.room.publish(&net.ds, user, net.now, &package, net.now);
        assert!(
            matches!(out[0].event, Event::ExternalSender { .. }),
            "{:?}",
            out[0].event
        );
        net.emit(out);
    }
    net.settle();
    assert_eq!(net.room.epoch(), Some(3));
    assert_eq!(net.room.members().len(), GROUP_MEMBERS_MAX);
    let welcome = net.welcomes.iter().map(Vec::len).max().expect("welcome");
    let commit = net
        .commits
        .iter()
        .map(|(_, commit)| commit.len())
        .max()
        .expect("commit");
    assert!(
        welcome <= rcord_proto::voice_mls::MLS_WELCOME_MAX_BYTES,
        "{welcome} bytes"
    );
    assert!(
        commit <= rcord_proto::voice_mls::MLS_COMMIT_MAX_BYTES,
        "{commit} bytes"
    );
}

#[test]
fn an_honest_commit_stands_beside_a_package_that_borrows_the_signature_key_of_its_author() {
    let mut net = Net::new();
    for user in 1..=4 {
        net.enter(user);
        net.settle();
    }
    let borrowed = net.clients[&1].signature_key().to_vec();
    let package = Forger::new(4).with_keys(None, Some(&borrowed));
    let order = net.present[3].1;
    let out = net.room.publish(&net.ds, 4, order, &package, net.now);
    net.emit(out);
    net.settle();
    let epoch = net.room.epoch();
    net.republish(3);
    net.settle();
    assert!(net.room.epoch() > epoch);
    assert_eq!(net.committers.last(), Some(&1));
    assert_eq!(net.secret(1), net.secret(3));
}
