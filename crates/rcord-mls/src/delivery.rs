use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use openmls::ciphersuite::hash_ref::ProposalRef;
use openmls::prelude::tls_codec::{Deserialize as _, VLBytes};
use openmls::prelude::{
    CredentialType, ExtensionType, ExternalProposal, ExternalSender, GroupId, KeyPackage, LeafNode,
    LeafNodeIndex, Member, MlsMessageBodyIn, ProcessedMessageContent, ProposalOrRefType,
    ProposalStore, ProtocolVersion, PublicGroup, RatchetTreeIn, Sender, SenderExtensionIndex,
    VerifiableCiphersuite,
};
use openmls::treesync::{LeafNodeSource, Node};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::crypto::OpenMlsCrypto as _;
use openmls_traits::random::OpenMlsRand as _;
use openmls_traits::OpenMlsProvider as _;

use crate::accusations::Accusations;
use crate::{
    covers, key_package, message, parent_parts, protocol, serialize, server_credential, user_of,
    Fault, CIPHERSUITE, COMMIT_SLOW, COMMIT_TIMEOUT, FOUNDING_RETRY, GROUP_MEMBERS_MAX,
    KEY_PACKAGE_CLOCK_MARGIN, KEY_PACKAGE_MAX_VALIDITY, KEY_PACKAGE_MIN_REMAINING,
    LEAF_NODE_MAX_BYTES, REPORT_HISTORY, REPORT_WINDOW,
};

pub struct Delivery {
    signer: SignatureKeyPair,
    provider: OpenMlsRustCrypto,
}

impl Delivery {
    pub fn new() -> Result<Self, Fault> {
        let signer =
            SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).map_err(|_| Fault::Library)?;
        Ok(Self {
            signer,
            provider: OpenMlsRustCrypto::default(),
        })
    }

    pub fn signature_key(&self) -> &[u8] {
        self.signer.public()
    }

    fn sender(&self) -> ExternalSender {
        ExternalSender::new(self.signer.public().to_vec().into(), server_credential())
    }

    fn group_id(&self, channel: u64) -> Option<Vec<u8>> {
        let drawn = self.provider.rand().random_array::<8>().ok()?;
        Some([channel.to_be_bytes(), drawn].concat())
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Kept {
    pub(crate) accusations: usize,
    pub(crate) ranks: usize,
    pub(crate) failed: usize,
    pub(crate) refused: usize,
    pub(crate) delivered: usize,
    pub(crate) stored: usize,
}

#[cfg(test)]
impl Room {
    pub(crate) fn kept(&self) -> Kept {
        self.accusations
            .assert_matches_a_full_recount(|user| self.participants.contains_key(&user));
        Kept {
            accusations: self.accusations.pairs().len(),
            ranks: self.ranks.len(),
            failed: self.failed.len(),
            refused: self.refused.len(),
            delivered: self.delivered.len(),
            stored: self.stored(),
        }
    }

    fn stored(&self) -> usize {
        let Phase::Active(active) = &self.phase else {
            return 0;
        };
        let values = active.provider.storage().values.read().expect("store");
        let waiting = active
            .batch
            .as_ref()
            .map_or(0, |batch| batch.messages.len());
        values.len() - waiting
    }
}

#[cfg(test)]
impl Delivery {
    pub(crate) fn forge_add(&self, group_id: &[u8], epoch: u64, package: &[u8]) -> Vec<u8> {
        let provider = OpenMlsRustCrypto::default();
        let package = key_package(&provider, package).expect("key package");
        let proposal = ExternalProposal::new_add::<OpenMlsRustCrypto>(
            package,
            GroupId::from_slice(group_id),
            openmls::prelude::GroupEpoch::from(epoch),
            &self.signer,
            SenderExtensionIndex::new(0),
        )
        .expect("external add");
        serialize(&proposal).expect("proposal bytes")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Submission {
    KeyPackage,
    Commit,
    GroupInfo,
    Failure,
    Withdrawal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Unsupported,
    Unavailable,
    Invalid,
    RateLimited,
    NotInVoice,
    GroupFull,
    NoGroup,
    StaleEpoch,
    NotDesignated,
    NotFounder,
    UnexpectedProposals,
    WelcomeMismatch,
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unsupported => "unsupported",
            Self::Unavailable => "unavailable",
            Self::Invalid => "invalid",
            Self::RateLimited => "rate_limited",
            Self::NotInVoice => "not_in_voice",
            Self::GroupFull => "group_full",
            Self::NoGroup => "no_group",
            Self::StaleEpoch => "stale_epoch",
            Self::NotDesignated => "not_designated",
            Self::NotFounder => "not_founder",
            Self::UnexpectedProposals => "unexpected_proposals",
            Self::WelcomeMismatch => "welcome_mismatch",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    ExternalSender {
        signature_key: Vec<u8>,
    },
    Create {
        group_id: Vec<u8>,
    },
    Proposals {
        group_id: Vec<u8>,
        epoch: u64,
        proposals: Vec<Vec<u8>>,
        committer: u64,
    },
    Commit {
        group_id: Vec<u8>,
        epoch: u64,
        commit: Vec<u8>,
    },
    Welcome {
        group_id: Vec<u8>,
        epoch: u64,
        welcome: Vec<u8>,
        confirmation_tag: Vec<u8>,
    },
    Rejected {
        submission: Submission,
        reason: Reason,
        expected_epoch: Option<u64>,
    },
    Reset,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Outgoing {
    pub user: u64,
    pub to: Option<Vec<u8>>,
    pub event: Event,
}

struct Participant {
    order: Instant,
    package: KeyPackage,
    key: Vec<u8>,
    reference: Vec<u8>,
}

struct Founding {
    founder: u64,
    key: Vec<u8>,
    group_id: Vec<u8>,
    deadline: Instant,
}

struct Batch {
    epoch: u64,
    messages: Vec<Vec<u8>>,
    references: Vec<ProposalRef>,
    added: Vec<(u64, Vec<u8>)>,
    committer: (u64, Vec<u8>),
    designated: Vec<(u64, Vec<u8>)>,
    deadline: Instant,
}

struct Active {
    provider: OpenMlsRustCrypto,
    group: PublicGroup,
    author: u64,
    batch: Option<Batch>,
}

struct Delivered {
    group_id: Vec<u8>,
    epoch: u64,
    committer: u64,
    recipients: BTreeSet<u64>,
    at: Instant,
}

enum Staged {
    Accepted(Box<Active>),
    Unusable,
}

enum Phase {
    Idle,
    Founding(Founding),
    Active(Box<Active>),
}

pub struct Room {
    channel: u64,
    provider: OpenMlsRustCrypto,
    participants: BTreeMap<u64, Participant>,
    phase: Phase,
    delivered: VecDeque<Delivered>,
    accusations: Accusations,
    ranks: BTreeMap<u64, u64>,
    setbacks: u64,
    failed: BTreeSet<u64>,
    refused: BTreeMap<u64, Option<Instant>>,
}

fn rejection(
    user: u64,
    to: Option<Vec<u8>>,
    submission: Submission,
    reason: Reason,
    expected_epoch: Option<u64>,
) -> Vec<Outgoing> {
    vec![Outgoing {
        user,
        to,
        event: Event::Rejected {
            submission,
            reason,
            expected_epoch,
        },
    }]
}

impl Room {
    pub fn new(channel: u64) -> Self {
        Self {
            channel,
            provider: OpenMlsRustCrypto::default(),
            participants: BTreeMap::new(),
            phase: Phase::Idle,
            delivered: VecDeque::new(),
            accusations: Accusations::default(),
            ranks: BTreeMap::new(),
            setbacks: 0,
            failed: BTreeSet::new(),
            refused: BTreeMap::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.participants.is_empty()
    }

    pub fn has(&self, user: u64) -> bool {
        self.participants.contains_key(&user)
    }

    pub fn epoch(&self) -> Option<u64> {
        match &self.phase {
            Phase::Active(active) => Some(active.group.group_context().epoch().as_u64()),
            _ => None,
        }
    }

    pub fn group_id(&self) -> Option<Vec<u8>> {
        match &self.phase {
            Phase::Active(active) => Some(active.group.group_id().as_slice().to_vec()),
            Phase::Founding(founding) => Some(founding.group_id.clone()),
            Phase::Idle => None,
        }
    }

    pub fn members(&self) -> Vec<u64> {
        let mut members: Vec<u64> = match &self.phase {
            Phase::Active(active) => active
                .group
                .members()
                .filter_map(|member| user_of(&member.credential))
                .collect(),
            _ => Vec::new(),
        };
        members.sort_unstable();
        members
    }

    pub fn founder(&self) -> Option<u64> {
        match &self.phase {
            Phase::Founding(founding) => Some(founding.founder),
            _ => None,
        }
    }

    pub fn committer(&self) -> Option<u64> {
        match &self.phase {
            Phase::Active(active) => active.batch.as_ref().map(|batch| batch.committer.0),
            _ => None,
        }
    }

    pub fn demoted(&self) -> Vec<u64> {
        self.accusations.all_demoted().into_iter().collect()
    }

    pub fn publish(
        &mut self,
        ds: &Delivery,
        user: u64,
        order: Instant,
        bytes: &[u8],
        now: Instant,
    ) -> Vec<Outgoing> {
        let epoch = self.epoch();
        let Some(package) = key_package(&self.provider, bytes) else {
            return rejection(user, None, Submission::KeyPackage, Reason::Invalid, epoch);
        };
        let key = package.leaf_node().signature_key().as_slice().to_vec();
        if user_of(package.leaf_node().credential()) != Some(user) {
            return rejection(
                user,
                Some(key),
                Submission::KeyPackage,
                Reason::Invalid,
                epoch,
            );
        }
        if !committable(&package)
            || self.keys_in_use(user, &package)
            || !sealable(&self.provider, &package)
        {
            return rejection(
                user,
                Some(key),
                Submission::KeyPackage,
                Reason::Invalid,
                epoch,
            );
        }
        let current = self.participants.get(&user).map(|known| known.key.clone());
        let taken = self
            .participants
            .iter()
            .any(|(other, known)| *other != user && known.key == key);
        let reused = current.as_ref() != Some(&key) && self.leaves().contains(&key);
        if taken || reused {
            return rejection(
                user,
                Some(key),
                Submission::KeyPackage,
                Reason::Invalid,
                epoch,
            );
        }
        if current.is_none() && self.participants.len() >= GROUP_MEMBERS_MAX {
            return rejection(
                user,
                Some(key),
                Submission::KeyPackage,
                Reason::GroupFull,
                epoch,
            );
        }
        let Ok(reference) = package.hash_ref(self.provider.crypto()) else {
            return rejection(
                user,
                Some(key),
                Submission::KeyPackage,
                Reason::Invalid,
                epoch,
            );
        };
        let mut out = vec![Outgoing {
            user,
            to: Some(key.clone()),
            event: Event::ExternalSender {
                signature_key: ds.signature_key().to_vec(),
            },
        }];
        if current.as_ref() == Some(&key) {
            return out;
        }
        self.ranks.entry(user).or_insert(self.setbacks);
        self.participants.insert(
            user,
            Participant {
                order,
                package,
                key,
                reference: reference.as_slice().to_vec(),
            },
        );
        if current.is_none() {
            self.reseat();
        }
        out.extend(self.refresh(ds, now));
        out
    }

    pub fn found(
        &mut self,
        ds: &Delivery,
        user: u64,
        group_id: &[u8],
        group_info: &[u8],
        ratchet_tree: &[u8],
        now: Instant,
    ) -> Vec<Outgoing> {
        let to = self.participants.get(&user).map(|known| known.key.clone());
        let expected = match &self.phase {
            Phase::Founding(founding)
                if founding.founder == user
                    && founding.group_id == group_id
                    && to.as_ref() == Some(&founding.key) =>
            {
                founding.key.clone()
            }
            Phase::Idle => {
                return rejection(user, to, Submission::GroupInfo, Reason::NoGroup, None)
            }
            _ => {
                let epoch = self.epoch();
                return rejection(user, to, Submission::GroupInfo, Reason::NotFounder, epoch);
            }
        };
        match open_group(ds, user, &expected, group_id, group_info, ratchet_tree) {
            Some(active) => {
                self.refused.remove(&user);
                self.phase = Phase::Active(Box::new(active));
                self.refresh(ds, now)
            }
            None => rejection(user, to, Submission::GroupInfo, Reason::Invalid, None),
        }
    }

    pub fn commit(
        &mut self,
        ds: &Delivery,
        user: u64,
        epoch: u64,
        commit: &[u8],
        welcome: Option<&[u8]>,
        now: Instant,
    ) -> Vec<Outgoing> {
        let key = self.participants.get(&user).map(|known| known.key.clone());
        let recipients = self.current_members();
        let designated = match &self.phase {
            Phase::Active(active) => active.batch.as_ref().is_some_and(|batch| {
                key.as_ref().is_some_and(|sender_key| {
                    batch
                        .designated
                        .iter()
                        .any(|(member, member_key)| *member == user && member_key == sender_key)
                }) && (batch.committer.0 == user || self.allowed(user, &batch.added))
            }),
            _ => false,
        };
        let known = if designated && self.epoch() == Some(epoch) {
            self.known_keys(None)
        } else {
            BTreeSet::new()
        };
        let Phase::Active(active) = &mut self.phase else {
            return rejection(user, key, Submission::Commit, Reason::NoGroup, None);
        };
        let current = active.group.group_context().epoch().as_u64();
        if epoch != current {
            return rejection(
                user,
                key,
                Submission::Commit,
                Reason::StaleEpoch,
                Some(current),
            );
        }
        let Some(batch) = active.batch.take() else {
            return rejection(
                user,
                key,
                Submission::Commit,
                Reason::NoGroup,
                Some(current),
            );
        };
        let verdict = match (&key, batch.epoch == current, designated) {
            (_, false, _) => Err(Reason::StaleEpoch),
            (Some(sender_key), true, true) => {
                stage(active, &batch, &known, user, sender_key, commit, welcome)
            }
            _ => Err(Reason::NotDesignated),
        };
        let trial = match verdict {
            Ok(Staged::Accepted(trial)) => trial,
            Ok(Staged::Unusable) => {
                let serving = batch.committer.0 == user;
                active.batch = Some(batch);
                self.fail(user);
                let mut out = rejection(
                    user,
                    key,
                    Submission::Commit,
                    Reason::Invalid,
                    Some(current),
                );
                if serving {
                    out.extend(self.designate_next(ds, now));
                }
                return out;
            }
            Err(reason) => {
                active.batch = Some(batch);
                return rejection(user, key, Submission::Commit, reason, Some(current));
            }
        };
        let Active {
            provider, group, ..
        } = *trial;
        active.provider = provider;
        active.group = group;
        active.author = user;
        let designated_at = batch.deadline.checked_sub(COMMIT_TIMEOUT).unwrap_or(now);
        let slow = batch.committer.0 == user
            && now.saturating_duration_since(designated_at) >= COMMIT_SLOW;
        self.failed.clear();
        self.refused
            .retain(|other, missed| missed.is_some() && *other != user);
        let confirmation_tag = serialize(active.group.confirmation_tag()).unwrap_or_default();
        let added = batch.added;
        let group_id = active.group.group_id().as_slice().to_vec();
        let advanced = current + 1;
        let mut reached: BTreeSet<u64> = recipients
            .iter()
            .map(|(member, _)| *member)
            .filter(|member| *member != user)
            .collect();
        let mut out: Vec<Outgoing> = recipients
            .into_iter()
            .map(|(member, member_key)| Outgoing {
                user: member,
                to: Some(member_key),
                event: Event::Commit {
                    group_id: group_id.clone(),
                    epoch: advanced,
                    commit: commit.to_vec(),
                },
            })
            .collect();
        if let Some(welcome) = welcome {
            for (joined, reference) in added {
                let Some(participant) = self.participants.get(&joined) else {
                    continue;
                };
                if participant.reference != reference {
                    continue;
                }
                reached.insert(joined);
                out.push(Outgoing {
                    user: joined,
                    to: Some(participant.key.clone()),
                    event: Event::Welcome {
                        group_id: group_id.clone(),
                        epoch: advanced,
                        welcome: welcome.to_vec(),
                        confirmation_tag: confirmation_tag.clone(),
                    },
                });
            }
        }
        self.delivered.push_back(Delivered {
            group_id,
            epoch: advanced,
            committer: user,
            recipients: reached,
            at: now,
        });
        while self.delivered.len() > REPORT_HISTORY {
            self.delivered.pop_front();
        }
        if slow {
            self.set_back(user);
        }
        out.extend(self.refresh(ds, now));
        out
    }

    pub fn report(
        &mut self,
        ds: &Delivery,
        user: u64,
        group_id: &[u8],
        epoch: u64,
        now: Instant,
    ) -> Vec<Outgoing> {
        let to = self.participants.get(&user).map(|known| known.key.clone());
        let current = match &self.phase {
            Phase::Active(active) => Some((
                active.group.group_id().as_slice().to_vec(),
                active.group.group_context().epoch().as_u64(),
            )),
            _ => None,
        };
        self.delivered.retain(|entry| {
            now.saturating_duration_since(entry.at) <= REPORT_WINDOW
                || current.as_ref().is_some_and(|(group_id, epoch)| {
                    entry.group_id == *group_id && entry.epoch == *epoch
                })
        });
        let Some(entry) = self
            .delivered
            .iter()
            .find(|entry| entry.group_id == group_id && entry.epoch == epoch)
        else {
            return rejection(user, to, Submission::Failure, Reason::Invalid, None);
        };
        if !entry.recipients.contains(&user) {
            return rejection(user, to, Submission::Failure, Reason::Invalid, None);
        }
        let accused = entry.committer;
        let seated = self.participants.contains_key(&user);
        self.accusations.add(user, accused, seated);
        if self.accusations.contested(accused) {
            self.set_back(accused);
        }
        self.refresh(ds, now)
    }

    pub fn withdraw(&mut self, ds: &Delivery, user: u64, now: Instant) -> Vec<Outgoing> {
        if self.participants.remove(&user).is_none() {
            return Vec::new();
        }
        if self.founder() == Some(user) {
            self.miss_founding(user, now);
        } else if self.committer() == Some(user) {
            self.fail(user);
        }
        self.reseat();
        self.refresh(ds, now)
    }

    pub fn sync(
        &mut self,
        ds: &Delivery,
        present: &[(u64, Instant)],
        now: Instant,
    ) -> Vec<Outgoing> {
        let here: BTreeSet<u64> = present.iter().map(|(user, _)| *user).collect();
        let seats = self.participants.len();
        self.participants.retain(|user, _| here.contains(user));
        self.ranks.retain(|user, _| here.contains(user));
        self.failed.retain(|user| here.contains(user));
        self.refused
            .retain(|user, missed| here.contains(user) || missed.is_some_and(|at| recent(at, now)));
        if self.accusations.keep(&here) || self.participants.len() != seats {
            self.reseat();
        }
        for (user, order) in present {
            if let Some(participant) = self.participants.get_mut(user) {
                participant.order = *order;
            }
        }
        self.refresh(ds, now)
    }

    pub fn tick(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        match &self.phase {
            Phase::Founding(founding) if now >= founding.deadline => {
                let founder = founding.founder;
                let hopeless = self
                    .miss_founding(founder, now)
                    .then(|| self.participants.get(&founder))
                    .flatten()
                    .map(|participant| (founder, participant.reference.clone()));
                let mut out = self.evict(hopeless.as_slice());
                out.extend(self.start_founding(ds, now));
                out
            }
            Phase::Active(active) => match &active.batch {
                Some(batch) if now >= batch.deadline => {
                    self.fail(batch.committer.0);
                    self.designate_next(ds, now)
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn keys_in_use(&self, user: u64, package: &KeyPackage) -> bool {
        let Some(fresh) = keys_of(package) else {
            return true;
        };
        let known = self.known_keys(Some(user));
        fresh.iter().any(|key| known.contains(key))
    }

    fn known_keys(&self, except: Option<u64>) -> BTreeSet<Vec<u8>> {
        let mut known = match &self.phase {
            Phase::Active(active) => tree_keys(&active.group),
            _ => BTreeSet::new(),
        };
        known.extend(
            self.participants
                .iter()
                .filter(|(user, _)| Some(**user) != except)
                .flat_map(|(_, participant)| keys_of(&participant.package).unwrap_or_default()),
        );
        known
    }

    fn evict(&mut self, added: &[(u64, Vec<u8>)]) -> Vec<Outgoing> {
        let mut out = Vec::new();
        for (user, reference) in added {
            let same = self
                .participants
                .get(user)
                .is_some_and(|participant| participant.reference == *reference);
            if let Some(participant) = same.then(|| self.participants.remove(user)).flatten() {
                out.extend(rejection(
                    *user,
                    Some(participant.key),
                    Submission::KeyPackage,
                    Reason::Invalid,
                    None,
                ));
            }
        }
        if !out.is_empty() {
            self.reseat();
        }
        out
    }

    fn reseat(&mut self) {
        let participants = &self.participants;
        self.accusations
            .seat(|user| participants.contains_key(&user));
    }

    fn set_back(&mut self, user: u64) {
        self.setbacks += 1;
        self.ranks.insert(user, self.setbacks);
    }

    fn fail(&mut self, user: u64) {
        self.set_back(user);
        self.failed.insert(user);
    }

    fn miss_founding(&mut self, founder: u64, now: Instant) -> bool {
        self.fail(founder);
        match self.refused.get_mut(&founder) {
            Some(missed) => {
                *missed = Some(now);
                true
            }
            None => false,
        }
    }

    fn behind(&self) -> BTreeSet<u64> {
        let demoted = self.accusations.all_demoted();
        if self.participants.keys().all(|user| demoted.contains(user)) {
            return BTreeSet::new();
        }
        demoted
    }

    fn blamed(&self, behind: &BTreeSet<u64>, user: u64, added: &[(u64, Vec<u8>)]) -> bool {
        behind.contains(&user)
            || added
                .iter()
                .any(|(joiner, _)| self.accusations.made(*joiner, user))
    }

    fn allowed(&self, user: u64, added: &[(u64, Vec<u8>)]) -> bool {
        !self.blamed(&self.behind(), user, added)
    }

    fn queue(&self, added: &[(u64, Vec<u8>)]) -> Vec<(u64, Vec<u8>)> {
        let behind = self.behind();
        let mut queue = self.ordered();
        queue.sort_by_cached_key(|(user, _)| {
            let failed = self.failed.contains(user);
            let blamed = !failed && self.blamed(&behind, *user, added);
            (failed, blamed, self.ranks.get(user).copied())
        });
        queue
    }

    fn successor(
        &self,
        added: &[(u64, Vec<u8>)],
        designated: &[(u64, Vec<u8>)],
    ) -> Option<(u64, Vec<u8>)> {
        let leaves = self.leaves();
        let awaited = self.participants.iter().any(|(user, participant)| {
            !self.accusations.demoted(*user)
                && !self.failed.contains(user)
                && !leaves.contains(&participant.key)
        });
        self.queue(added)
            .into_iter()
            .filter(|(_, key)| leaves.contains(key))
            .find(|member| !designated.contains(member))
            .filter(|(user, _)| !awaited || !self.accusations.demoted(*user))
    }

    fn serving(&self, user: u64, key: &[u8]) -> bool {
        self.participants
            .get(&user)
            .is_some_and(|participant| participant.key == key)
    }

    fn poisoned(
        &mut self,
        added: &[(u64, Vec<u8>)],
        designated: &[(u64, Vec<u8>)],
        now: Instant,
    ) -> Vec<(u64, Vec<u8>)> {
        let refused = designated.iter().all(|(user, key)| {
            self.participants
                .get(user)
                .is_some_and(|participant| participant.key != *key)
        });
        if !refused {
            return Vec::new();
        }
        added
            .iter()
            .filter(|(user, _)| {
                let missed = self.refused.entry(*user).or_default();
                *missed = missed.filter(|at| recent(*at, now));
                missed.is_some()
            })
            .cloned()
            .collect()
    }

    fn leaves(&self) -> BTreeSet<Vec<u8>> {
        match &self.phase {
            Phase::Active(active) => active
                .group
                .members()
                .map(|member| member.signature_key)
                .collect(),
            _ => BTreeSet::new(),
        }
    }

    fn ordered(&self) -> Vec<(u64, Vec<u8>)> {
        let mut ordered: Vec<(&u64, &Participant)> = self.participants.iter().collect();
        ordered.sort_by_key(|(user, participant)| (participant.order, **user));
        ordered
            .into_iter()
            .map(|(user, participant)| (*user, participant.key.clone()))
            .collect()
    }

    fn current_members(&self) -> Vec<(u64, Vec<u8>)> {
        let leaves = self.leaves();
        self.ordered()
            .into_iter()
            .filter(|(_, key)| leaves.contains(key))
            .collect()
    }

    fn refresh(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        match &self.phase {
            Phase::Idle => self.start_founding(ds, now),
            Phase::Founding(founding) => {
                let founder = founding.founder;
                match self.participants.get(&founder) {
                    Some(participant) if participant.key == founding.key => return Vec::new(),
                    Some(_) => {
                        self.miss_founding(founder, now);
                    }
                    None => {}
                }
                self.start_founding(ds, now)
            }
            Phase::Active(active) => match &active.batch {
                Some(batch) => {
                    let (committer, key) = &batch.committer;
                    let relieved = !self.allowed(*committer, &batch.added)
                        && self
                            .successor(&batch.added, &batch.designated)
                            .is_some_and(|(user, _)| self.allowed(user, &batch.added));
                    if self.serving(*committer, key) && !relieved {
                        return Vec::new();
                    }
                    let refusing = active.author == *committer
                        && self
                            .participants
                            .get(committer)
                            .is_some_and(|participant| participant.key != *key);
                    if refusing {
                        self.fail(*committer);
                    }
                    self.designate_next(ds, now)
                }
                None => self.next_batch(ds, now),
            },
        }
    }

    fn start_founding(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        let first = self.queue(&[]).into_iter().next();
        let (Some((founder, key)), Some(group_id)) = (first, ds.group_id(self.channel)) else {
            self.phase = Phase::Idle;
            return Vec::new();
        };
        self.phase = Phase::Founding(Founding {
            founder,
            key: key.clone(),
            group_id: group_id.clone(),
            deadline: now + COMMIT_TIMEOUT,
        });
        vec![Outgoing {
            user: founder,
            to: Some(key),
            event: Event::Create { group_id },
        }]
    }

    fn abandon(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        let leaves = self.leaves();
        self.phase = Phase::Idle;
        let mut out = Vec::new();
        self.participants.retain(|user, participant| {
            let stale = leaves.contains(&participant.key);
            if stale {
                out.push(Outgoing {
                    user: *user,
                    to: Some(participant.key.clone()),
                    event: Event::Reset,
                });
            }
            !stale
        });
        self.reseat();
        out.extend(self.start_founding(ds, now));
        out
    }

    fn designate_next(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        let (added, designated) = match &self.phase {
            Phase::Active(active) => match &active.batch {
                Some(batch) => (batch.added.clone(), batch.designated.clone()),
                None => return Vec::new(),
            },
            _ => return Vec::new(),
        };
        let Some(next) = self.successor(&added, &designated) else {
            let poisoned = self.poisoned(&added, &designated, now);
            let mut out = self.evict(&poisoned);
            out.extend(self.abandon(ds, now));
            return out;
        };
        let members = self.current_members();
        let Phase::Active(active) = &mut self.phase else {
            return Vec::new();
        };
        let Some(batch) = active.batch.as_mut() else {
            return Vec::new();
        };
        batch.committer = next.clone();
        batch.designated.push(next);
        batch.deadline = now + COMMIT_TIMEOUT;
        announce(active, &members)
    }

    fn next_batch(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        let ordered = self.ordered();
        let members = self.current_members();
        let leaves: Vec<Member> = match &self.phase {
            Phase::Active(active) => active.group.members().collect(),
            _ => return Vec::new(),
        };
        let removed: Vec<LeafNodeIndex> = leaves
            .iter()
            .filter(|leaf| !members.iter().any(|(_, key)| *key == leaf.signature_key))
            .map(|leaf| leaf.index)
            .collect();
        let joining: Vec<u64> = ordered
            .iter()
            .filter(|(_, key)| !leaves.iter().any(|leaf| leaf.signature_key == *key))
            .map(|(user, _)| *user)
            .collect();
        if removed.is_empty() && joining.is_empty() {
            return Vec::new();
        }
        let packages: Vec<(u64, KeyPackage, Vec<u8>)> = joining
            .iter()
            .filter_map(|user| {
                self.participants.get(user).map(|participant| {
                    (
                        *user,
                        participant.package.clone(),
                        participant.reference.clone(),
                    )
                })
            })
            .collect();
        let added: Vec<(u64, Vec<u8>)> = packages
            .iter()
            .map(|(user, _, reference)| (*user, reference.clone()))
            .collect();
        let Some(committer) = self.successor(&added, &[]) else {
            return self.abandon(ds, now);
        };
        let Phase::Active(active) = &mut self.phase else {
            return Vec::new();
        };
        match propose(ds, active, &removed, &packages) {
            Some((messages, references)) => {
                let epoch = active.group.group_context().epoch().as_u64();
                active.batch = Some(Batch {
                    epoch,
                    messages,
                    references,
                    added,
                    committer: committer.clone(),
                    designated: vec![committer],
                    deadline: now + COMMIT_TIMEOUT,
                });
                announce(active, &members)
            }
            None => self.abandon(ds, now),
        }
    }
}

fn announce(active: &Active, members: &[(u64, Vec<u8>)]) -> Vec<Outgoing> {
    let Some(batch) = &active.batch else {
        return Vec::new();
    };
    let group_id = active.group.group_id().as_slice().to_vec();
    members
        .iter()
        .map(|(user, key)| Outgoing {
            user: *user,
            to: Some(key.clone()),
            event: Event::Proposals {
                group_id: group_id.clone(),
                epoch: batch.epoch,
                proposals: batch.messages.clone(),
                committer: batch.committer.0,
            },
        })
        .collect()
}

fn propose(
    ds: &Delivery,
    active: &mut Active,
    removed: &[LeafNodeIndex],
    packages: &[(u64, KeyPackage, Vec<u8>)],
) -> Option<(Vec<Vec<u8>>, Vec<ProposalRef>)> {
    let group_id: GroupId = active.group.group_id().clone();
    let epoch = active.group.group_context().epoch();
    let index = SenderExtensionIndex::new(0);
    let mut outgoing = Vec::with_capacity(removed.len() + packages.len());
    for leaf in removed {
        let proposal = ExternalProposal::new_remove::<OpenMlsRustCrypto>(
            *leaf,
            group_id.clone(),
            epoch,
            &ds.signer,
            index,
        )
        .ok()?;
        outgoing.push(serialize(&proposal)?);
    }
    for (_, package, _) in packages {
        let proposal = ExternalProposal::new_add::<OpenMlsRustCrypto>(
            package.clone(),
            group_id.clone(),
            epoch,
            &ds.signer,
            index,
        )
        .ok()?;
        outgoing.push(serialize(&proposal)?);
    }
    let mut references = Vec::with_capacity(outgoing.len());
    for bytes in &outgoing {
        let processed = active
            .group
            .process_message(active.provider.crypto(), protocol(bytes)?)
            .ok()?;
        let ProcessedMessageContent::ProposalMessage(queued) = processed.into_content() else {
            return None;
        };
        references.push(queued.proposal_reference_ref().clone());
        active
            .group
            .add_proposal(active.provider.storage(), *queued)
            .ok()?;
    }
    Some((outgoing, references))
}

fn open_group(
    ds: &Delivery,
    user: u64,
    expected_key: &[u8],
    group_id: &[u8],
    group_info: &[u8],
    ratchet_tree: &[u8],
) -> Option<Active> {
    let MlsMessageBodyIn::GroupInfo(info) = message(group_info)?.extract() else {
        return None;
    };
    if info.ciphersuite() != CIPHERSUITE {
        return None;
    }
    let tree = RatchetTreeIn::tls_deserialize_exact(ratchet_tree).ok()?;
    let provider = OpenMlsRustCrypto::default();
    let (group, _) = PublicGroup::from_external(
        provider.crypto(),
        provider.storage(),
        tree,
        info,
        ProposalStore::new(),
    )
    .ok()?;
    let members: Vec<Member> = group.members().collect();
    let extensions = group.group_context().extensions();
    let valid = group.group_id().as_slice() == group_id
        && group.group_context().epoch().as_u64() == 0
        && group.ciphersuite() == CIPHERSUITE
        && members.len() == 1
        && members.iter().all(|member| {
            user_of(&member.credential) == Some(user)
                && member.signature_key == expected_key
                && group.leaf(member.index).is_some_and(fit)
                && seals(&provider, &member.encryption_key)
        })
        && extensions
            .iter()
            .all(|extension| extension.extension_type() == ExtensionType::ExternalSenders)
        && extensions.external_senders() == Some(&vec![ds.sender()]);
    valid.then_some(Active {
        provider,
        group,
        author: user,
        batch: None,
    })
}

fn recent(at: Instant, now: Instant) -> bool {
    now.saturating_duration_since(at) < FOUNDING_RETRY
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(u64::MAX, |elapsed| elapsed.as_secs())
}

fn fit(leaf: &LeafNode) -> bool {
    let capabilities = leaf.capabilities();
    let lasting = match leaf.leaf_node_source() {
        LeafNodeSource::KeyPackage(lifetime) => {
            lifetime.not_after() >= unix_now().saturating_add(KEY_PACKAGE_MIN_REMAINING.as_secs())
                && lifetime.not_before()
                    <= unix_now().saturating_sub(KEY_PACKAGE_CLOCK_MARGIN.as_secs())
                && lifetime.not_after().saturating_sub(lifetime.not_before())
                    <= KEY_PACKAGE_MAX_VALIDITY.as_secs()
        }
        LeafNodeSource::Update | LeafNodeSource::Commit(_) => true,
    };
    lasting
        && capabilities.versions().contains(&ProtocolVersion::Mls10)
        && capabilities
            .ciphersuites()
            .contains(&VerifiableCiphersuite::from(CIPHERSUITE))
        && capabilities.credentials().contains(&CredentialType::Basic)
        && leaf.extensions().iter().next().is_none()
        && serialize(leaf).is_some_and(|bytes| bytes.len() <= LEAF_NODE_MAX_BYTES)
}

fn keys_of(package: &KeyPackage) -> Option<[Vec<u8>; 2]> {
    let encoded = serialize(package.leaf_node().encryption_key())?;
    let encryption = VLBytes::tls_deserialize_exact(&encoded).ok()?;
    Some([
        encryption.as_slice().to_vec(),
        package.hpke_init_key().as_slice().to_vec(),
    ])
}

fn committable(package: &KeyPackage) -> bool {
    fit(package.leaf_node()) && package.extensions().iter().next().is_none()
}

fn seals(provider: &OpenMlsRustCrypto, key: &[u8]) -> bool {
    provider
        .crypto()
        .hpke_seal(CIPHERSUITE.hpke_config(), key, &[], &[], &[])
        .is_ok()
}

fn sealable(provider: &OpenMlsRustCrypto, package: &KeyPackage) -> bool {
    keys_of(package).is_some_and(|keys| keys.iter().all(|key| seals(provider, key)))
}

fn tree_keys(group: &PublicGroup) -> BTreeSet<Vec<u8>> {
    group
        .export_ratchet_tree()
        .nodes()
        .filter_map(|node| match node {
            Node::LeafNode(leaf) => serialize(leaf.encryption_key()),
            Node::ParentNode(parent) => serialize(&**parent),
        })
        .filter_map(|bytes| VLBytes::tls_deserialize(&mut bytes.as_slice()).ok())
        .map(|key| key.as_slice().to_vec())
        .collect()
}

fn replica(active: &Active) -> Option<Active> {
    let provider = OpenMlsRustCrypto::default();
    let values = active.provider.storage().values.read().ok()?.clone();
    *provider.storage().values.write().ok()? = values;
    let group = PublicGroup::load(provider.storage(), active.group.group_id())
        .ok()
        .flatten()?;
    Some(Active {
        provider,
        group,
        author: active.author,
        batch: None,
    })
}

fn raised_keys(
    group: &PublicGroup,
    committer: LeafNodeIndex,
    leaf: &LeafNode,
) -> Option<Vec<Vec<u8>>> {
    let place = 2 * committer.u32();
    let own = serialize(leaf.encryption_key())?;
    let mut raised = vec![VLBytes::tls_deserialize_exact(own)
        .ok()?
        .as_slice()
        .to_vec()];
    for (index, parent) in group.treesync().full_parents() {
        if covers(2 * index.u32() + 1, place) {
            raised.push(parent_parts(parent)?.0);
        }
    }
    Some(raised)
}

fn stage(
    active: &Active,
    batch: &Batch,
    known: &BTreeSet<Vec<u8>>,
    user: u64,
    sender_key: &[u8],
    commit: &[u8],
    welcome: Option<&[u8]>,
) -> Result<Staged, Reason> {
    let mut trial = replica(active).ok_or(Reason::Invalid)?;
    let (staged, committer) = verify_commit(&mut trial, batch, user, sender_key, commit, welcome)?;
    let path = staged.update_path_leaf_node().cloned();
    trial.provider = OpenMlsRustCrypto::default();
    trial
        .group
        .merge_commit(trial.provider.storage(), staged)
        .map_err(|_| Reason::Invalid)?;
    let before = tree_keys(&active.group);
    let sealed = tree_keys(&trial.group)
        .difference(&before)
        .all(|key| seals(&trial.provider, key));
    let fresh = path.as_ref().is_none_or(|leaf| {
        raised_keys(&trial.group, committer, leaf).is_some_and(|raised| {
            let distinct: BTreeSet<&Vec<u8>> = raised.iter().collect();
            fit(leaf)
                && distinct.len() == raised.len()
                && raised.iter().all(|key| !known.contains(key))
        })
    });
    let usable = sealed && fresh;
    Ok(if usable {
        Staged::Accepted(Box::new(trial))
    } else {
        Staged::Unusable
    })
}

fn verify_commit(
    active: &mut Active,
    batch: &Batch,
    user: u64,
    sender_key: &[u8],
    commit: &[u8],
    welcome: Option<&[u8]>,
) -> Result<(openmls::prelude::StagedCommit, LeafNodeIndex), Reason> {
    let incoming = protocol(commit).ok_or(Reason::Invalid)?;
    let processed = active
        .group
        .process_message(active.provider.crypto(), incoming)
        .map_err(|_| Reason::Invalid)?;
    let Sender::Member(leaf) = *processed.sender() else {
        return Err(Reason::NotDesignated);
    };
    let owner = active.group.leaf(leaf).ok_or(Reason::Invalid)?;
    if owner.signature_key().as_slice() != sender_key || user_of(owner.credential()) != Some(user) {
        return Err(Reason::NotDesignated);
    }
    let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() else {
        return Err(Reason::Invalid);
    };
    if let Some(path) = staged.update_path_leaf_node() {
        if path.signature_key().as_slice() != sender_key || user_of(path.credential()) != Some(user)
        {
            return Err(Reason::Invalid);
        }
    }
    let covered: Vec<&ProposalRef> = staged
        .queued_proposals()
        .filter(|queued| queued.proposal_or_ref_type() == ProposalOrRefType::Reference)
        .map(|queued| queued.proposal_reference_ref())
        .collect();
    let exact = covered.len() == staged.queued_proposals().count()
        && covered.len() == batch.references.len()
        && batch
            .references
            .iter()
            .all(|reference| covered.contains(&reference));
    if !exact {
        return Err(Reason::UnexpectedProposals);
    }
    let invited: BTreeSet<&[u8]> = batch
        .added
        .iter()
        .map(|(_, reference)| reference.as_slice())
        .collect();
    match welcome {
        None if invited.is_empty() => {}
        Some(bytes) if !invited.is_empty() => {
            let MlsMessageBodyIn::Welcome(welcome) =
                message(bytes).ok_or(Reason::WelcomeMismatch)?.extract()
            else {
                return Err(Reason::WelcomeMismatch);
            };
            let addressed: Vec<Vec<u8>> = welcome
                .secrets()
                .iter()
                .map(|secret| secret.new_member().as_slice().to_vec())
                .collect();
            let distinct: BTreeSet<&[u8]> = addressed.iter().map(Vec::as_slice).collect();
            if welcome.ciphersuite() != CIPHERSUITE
                || distinct.len() != addressed.len()
                || distinct != invited
            {
                return Err(Reason::WelcomeMismatch);
            }
        }
        _ => return Err(Reason::WelcomeMismatch),
    }
    Ok((*staged, leaf))
}
