use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Duration, Instant};

use crate::{
    Applied, Delivery, Event, Fault, Outgoing, Reason, Room, Session, Submission, COMMIT_TIMEOUT,
    GROUP_MEMBERS_MAX, SERVER_IDENTITY,
};

const CHANNEL: u64 = 0x0123_4567_89ab_cdef;
const LABEL: &str = "rcord voice test";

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
    resets: usize,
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
            resets: 0,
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
        let session = Session::new(user).expect("session");
        let package = session.key_package().to_vec();
        self.clients.insert(user, session);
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
            if self.held.contains(&outgoing.user) {
                self.parked.push_back((outgoing, roster));
                continue;
            }
            self.handle(outgoing, &roster);
        }
    }

    fn handle(&mut self, outgoing: Outgoing, roster: &[u64]) {
        let user = outgoing.user;
        if let Event::Commit { epoch, commit, .. } = &outgoing.event {
            self.commits.push((*epoch, commit.clone()));
        }
        if let Event::Welcome { welcome, .. } = &outgoing.event {
            self.welcomes.push(welcome.clone());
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
                    Ok(Some(submitted)) => {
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
            } => session.commit(&group_id, epoch, &commit).map(|_| ()),
            Event::Welcome { welcome, .. } => session.welcome(&welcome),
            Event::Rejected { .. } => session.rejected(),
            Event::Reset => Err(Fault::Resync),
        };
        match result {
            Ok(()) | Err(Fault::Ignored) => {}
            Err(Fault::Resync) | Err(Fault::Library) => {
                self.resets += 1;
                self.republish(user);
            }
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
    let first = net.clients.get_mut(&1).expect("first member");
    assert_eq!(
        first.proposals(&group_id, epoch, std::slice::from_ref(&outside), 2, &[1, 2]),
        Err(Fault::Resync)
    );
    assert_eq!(
        first.proposals(&group_id, epoch, &[outside], 2, &[1, 2, 9]),
        Ok(None)
    );
    let rogue = Delivery::new().expect("rogue key");
    let visitor = Session::new(10).expect("session");
    let foreign = rogue.forge_add(&group_id, epoch, visitor.key_package());
    let twin = Session::new(2).expect("session");
    let duplicate = net.ds.forge_add(&group_id, epoch, twin.key_package());
    let second = net.clients.get_mut(&2).expect("second member");
    assert_eq!(
        second.proposals(&group_id, epoch, &[foreign], 1, &[1, 2, 10]),
        Err(Fault::Resync)
    );
    assert_eq!(
        second.proposals(&group_id, epoch, &[duplicate], 1, &[1, 2]),
        Err(Fault::Resync)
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
    assert_eq!(victim.welcome(&welcome), Err(Fault::Resync));
    assert_eq!(victim.epoch(), None);
}

struct Forger {
    user: u64,
    provider: openmls_rust_crypto::OpenMlsRustCrypto,
    signer: openmls_basic_credential::SignatureKeyPair,
}

impl Forger {
    fn new(user: u64) -> Self {
        use openmls_traits::OpenMlsProvider as _;
        let provider = openmls_rust_crypto::OpenMlsRustCrypto::default();
        let signer = openmls_basic_credential::SignatureKeyPair::new(
            crate::CIPHERSUITE.signature_algorithm(),
        )
        .expect("signer");
        signer.store(provider.storage()).expect("stored signer");
        Self {
            user,
            provider,
            signer,
        }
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

    fn package(
        &self,
        shape: impl FnOnce(openmls::prelude::KeyPackageBuilder) -> openmls::prelude::KeyPackageBuilder,
    ) -> Vec<u8> {
        let bundle = shape(openmls::prelude::KeyPackage::builder())
            .build(
                crate::CIPHERSUITE,
                &self.provider,
                &self.signer,
                self.credential(),
            )
            .expect("forged key package");
        crate::serialize(&openmls::prelude::MlsMessageOut::from(
            bundle.key_package().clone(),
        ))
        .expect("key package bytes")
    }

    fn sign(&self, label: &str, content: &[u8]) -> Vec<u8> {
        use openmls_traits::signatures::Signer as _;
        let label = format!("MLS 1.0 {label}");
        let mut payload = varint(label.len());
        payload.extend_from_slice(label.as_bytes());
        payload.extend(varint(content.len()));
        payload.extend_from_slice(content);
        self.signer.sign(&payload).expect("signature")
    }

    fn with_keys(&self, init: Option<&[u8]>, encryption: Option<&[u8]>) -> Vec<u8> {
        let bytes = self.package(|builder| builder);
        let leaf_len = crate::key_package(&self.provider, &bytes)
            .and_then(|package| crate::serialize(package.leaf_node()))
            .expect("leaf bytes")
            .len();
        let leaf_at = 41;
        let signed = |end: usize| {
            assert_eq!(
                &bytes[end - 66..end - 64],
                &[0x40, 0x40],
                "signature length"
            );
            end - 66
        };
        assert_eq!(bytes[8], 0x20, "init key length");
        let mut content = bytes[leaf_at..signed(leaf_at + leaf_len)].to_vec();
        assert_eq!(content[0], 0x20, "encryption key length");
        if let Some(key) = encryption {
            content[1..33].copy_from_slice(key);
        }
        let mut leaf = content.clone();
        leaf.extend([0x40, 0x40]);
        leaf.extend(self.sign("LeafNodeTBS", &content));
        let mut tbs = bytes[4..9].to_vec();
        match init {
            Some(key) => tbs.extend_from_slice(key),
            None => tbs.extend_from_slice(&bytes[9..41]),
        }
        tbs.extend(leaf);
        tbs.extend_from_slice(&bytes[leaf_at + leaf_len..signed(bytes.len())]);
        let mut forged = bytes[..4].to_vec();
        forged.extend_from_slice(&tbs);
        forged.extend([0x40, 0x40]);
        forged.extend(self.sign("KeyPackageTBS", &tbs));
        assert!(
            crate::key_package(&self.provider, &forged).is_some(),
            "the forged package still carries valid signatures"
        );
        forged
    }
}

fn varint(length: usize) -> Vec<u8> {
    if length < 0x40 {
        vec![length as u8]
    } else {
        vec![0x40 | (length >> 8) as u8, (length & 0xff) as u8]
    }
}

fn init_key_of(package: &[u8]) -> Vec<u8> {
    assert_eq!(package[8], 0x20);
    package[9..41].to_vec()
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

fn founder_refused(
    config: impl FnOnce(openmls::prelude::ExternalSender) -> openmls::prelude::MlsGroupCreateConfig,
) {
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
    assert_eq!(room.epoch(), None);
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
    use openmls::prelude::{Extension, Extensions, Lifetime, MlsGroupCreateConfig};
    founder_refused(|sender| {
        MlsGroupCreateConfig::builder()
            .ciphersuite(crate::CIPHERSUITE)
            .use_ratchet_tree_extension(true)
            .lifetime(Lifetime::new(3_600))
            .with_group_context_extensions(
                Extensions::single(Extension::ExternalSenders(vec![sender]))
                    .expect("group extensions"),
            )
            .build()
    });
}

#[test]
fn a_batch_no_designee_could_commit_evicts_its_newcomers() {
    let mut net = Net::new();
    for user in 1..=3 {
        net.enter(user);
        net.settle();
    }
    for user in 1..=3 {
        net.hold(user);
    }
    net.enter(4);
    net.settle();
    assert_eq!(net.room.committer(), Some(1));
    net.republish(1);
    assert_eq!(net.room.committer(), Some(2));
    net.republish(2);
    assert_eq!(net.room.committer(), Some(3));
    net.republish(3);
    net.settle();
    assert!(
        net.rejections
            .contains(&(4, Submission::KeyPackage, Reason::Invalid, None)),
        "{:?}",
        net.rejections
    );
    assert!(!net.room.has(4));
    for user in 1..=3 {
        net.release(user);
    }
    net.settle();
    net.assert_converged(&[1, 2, 3]);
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
    newcomer
        .welcome(&crate::serialize(&welcome).expect("welcome bytes"))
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
