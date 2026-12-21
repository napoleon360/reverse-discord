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

use crate::{
    key_package, message, protocol, serialize, server_credential, user_of, Fault, CIPHERSUITE,
    COMMIT_TIMEOUT, EXCLUSION_REPORTERS, GROUP_MEMBERS_MAX, KEY_PACKAGE_CLOCK_MARGIN,
    KEY_PACKAGE_MIN_REMAINING, REPORT_HISTORY, REPORT_WINDOW,
};

pub struct Delivery {
    signer: SignatureKeyPair,
    salt: u64,
}

impl Delivery {
    pub fn new() -> Result<Self, Fault> {
        let signer =
            SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).map_err(|_| Fault::Library)?;
        let salt = OpenMlsRustCrypto::default()
            .rand()
            .random_array::<8>()
            .map_err(|_| Fault::Library)?;
        Ok(Self {
            signer,
            salt: u64::from_be_bytes(salt),
        })
    }

    pub fn signature_key(&self) -> &[u8] {
        self.signer.public()
    }

    fn sender(&self) -> ExternalSender {
        ExternalSender::new(self.signer.public().to_vec().into(), server_credential())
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
    tried: Vec<Vec<u8>>,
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
    batch: Option<Batch>,
}

struct Delivered {
    group_id: Vec<u8>,
    epoch: u64,
    committer: u64,
    recipients: BTreeSet<u64>,
    reported: BTreeSet<u64>,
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
    generation: u64,
    provider: OpenMlsRustCrypto,
    participants: BTreeMap<u64, Participant>,
    phase: Phase,
    delivered: VecDeque<Delivered>,
    accusations: BTreeMap<u64, u64>,
    accusers: BTreeMap<u64, BTreeSet<u64>>,
    excluded: BTreeSet<u64>,
    discredited: BTreeSet<u64>,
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
            generation: 0,
            provider: OpenMlsRustCrypto::default(),
            participants: BTreeMap::new(),
            phase: Phase::Idle,
            delivered: VecDeque::new(),
            accusations: BTreeMap::new(),
            accusers: BTreeMap::new(),
            excluded: BTreeSet::new(),
            discredited: BTreeSet::new(),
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

    pub fn excluded(&self) -> Vec<u64> {
        self.excluded.iter().copied().collect()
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
        let reused = current.as_ref() != Some(&key) && self.in_tree(&key);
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
        self.participants.insert(
            user,
            Participant {
                order,
                package,
                key,
                reference: reference.as_slice().to_vec(),
            },
        );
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
        let barred = match &self.phase {
            Phase::Active(active) => active.batch.as_ref().is_some_and(|batch| {
                batch.committer.0 != user && !self.allowed(user, &batch.added)
            }),
            _ => false,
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
        let designated = !barred
            && key.as_ref().is_some_and(|sender_key| {
                batch
                    .designated
                    .iter()
                    .any(|(member, member_key)| *member == user && member_key == sender_key)
            });
        let verdict = match (&key, batch.epoch == current, designated) {
            (_, false, _) => Err(Reason::StaleEpoch),
            (Some(sender_key), true, true) => {
                stage(active, &batch, user, sender_key, commit, welcome)
            }
            _ => Err(Reason::NotDesignated),
        };
        let trial = match verdict {
            Ok(Staged::Accepted(trial)) => trial,
            Ok(Staged::Unusable) => {
                active.batch = Some(batch);
                self.excluded.insert(user);
                let mut out = rejection(
                    user,
                    key,
                    Submission::Commit,
                    Reason::Invalid,
                    Some(current),
                );
                out.extend(self.redesignate(ds, now));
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
            reported: BTreeSet::new(),
            at: now,
        });
        while self.delivered.len() > REPORT_HISTORY {
            self.delivered.pop_front();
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
        self.delivered
            .retain(|entry| now.saturating_duration_since(entry.at) <= REPORT_WINDOW);
        let Some(entry) = self
            .delivered
            .iter_mut()
            .find(|entry| entry.group_id == group_id && entry.epoch == epoch)
        else {
            return rejection(user, to, Submission::Failure, Reason::Invalid, None);
        };
        if entry.committer == user || !entry.recipients.contains(&user) {
            return rejection(user, to, Submission::Failure, Reason::Invalid, None);
        }
        let accused = entry.committer;
        if !entry.reported.insert(user) || self.discredited.contains(&user) {
            return Vec::new();
        }
        self.accuse(user, accused);
        self.redesignate(ds, now)
    }

    pub fn sync(
        &mut self,
        ds: &Delivery,
        present: &[(u64, Instant)],
        now: Instant,
    ) -> Vec<Outgoing> {
        self.participants
            .retain(|user, _| present.iter().any(|(there, _)| there == user));
        self.accusations
            .retain(|reporter, _| present.iter().any(|(there, _)| there == reporter));
        for (user, order) in present {
            if let Some(participant) = self.participants.get_mut(user) {
                participant.order = *order;
            }
        }
        self.refresh(ds, now)
    }

    pub fn tick(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        match &mut self.phase {
            Phase::Founding(founding) if now >= founding.deadline => {
                let mut tried = std::mem::take(&mut founding.tried);
                tried.push(founding.key.clone());
                self.start_founding(ds, tried, now)
            }
            Phase::Active(active)
                if active
                    .batch
                    .as_ref()
                    .is_some_and(|batch| now >= batch.deadline) =>
            {
                self.designate_next(ds, now)
            }
            _ => Vec::new(),
        }
    }

    fn keys_in_use(&self, user: u64, package: &KeyPackage) -> bool {
        let Some(fresh) = keys_of(package) else {
            return true;
        };
        let leaves: Vec<Vec<u8>> = match &self.phase {
            Phase::Active(active) => active
                .group
                .members()
                .map(|member| member.encryption_key)
                .collect(),
            _ => Vec::new(),
        };
        let pending = self
            .participants
            .iter()
            .filter(|(other, _)| **other != user)
            .flat_map(|(_, participant)| keys_of(&participant.package).unwrap_or_default());
        leaves
            .into_iter()
            .chain(pending)
            .any(|used| fresh.contains(&used))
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
        out
    }

    fn accuse(&mut self, reporter: u64, accused: u64) {
        if let Some(previous) = self.accusations.get(&reporter).copied() {
            let alone = self
                .accusers
                .get(&previous)
                .is_some_and(|accusers| accusers.len() == 1);
            if previous != accused && alone && !self.excluded.contains(&previous) {
                self.accusers.remove(&previous);
                self.accusations.remove(&reporter);
                self.discredited.insert(reporter);
                return;
            }
        }
        self.accusations.insert(reporter, accused);
        let accusers = self.accusers.entry(accused).or_default();
        accusers.insert(reporter);
        if accusers.len() >= EXCLUSION_REPORTERS {
            self.excluded.insert(accused);
        }
    }

    fn allowed(&self, member: u64, added: &[(u64, Vec<u8>)]) -> bool {
        !self.excluded.contains(&member)
            && !added
                .iter()
                .any(|(joiner, _)| self.accusations.get(joiner) == Some(&member))
    }

    fn designees(&self, added: &[(u64, Vec<u8>)]) -> Vec<(u64, Vec<u8>)> {
        let fallback = self
            .participants
            .keys()
            .all(|user| self.excluded.contains(user));
        let (mut chosen, kept): (Vec<_>, Vec<_>) = self
            .current_members()
            .into_iter()
            .filter(|(member, _)| fallback || !self.excluded.contains(member))
            .partition(|(member, _)| self.allowed(*member, added));
        chosen.extend(kept);
        chosen
    }

    fn redesignate(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        let open = match &self.phase {
            Phase::Active(active) => active.batch.as_ref().is_some_and(|batch| {
                !self.allowed(batch.committer.0, &batch.added)
                    && self.designees(&batch.added).iter().any(|member| {
                        self.allowed(member.0, &batch.added) && !batch.designated.contains(member)
                    })
            }),
            _ => false,
        };
        if open {
            self.designate_next(ds, now)
        } else {
            Vec::new()
        }
    }

    fn in_tree(&self, key: &[u8]) -> bool {
        match &self.phase {
            Phase::Active(active) => active
                .group
                .members()
                .any(|member| member.signature_key == key),
            _ => false,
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
        let Phase::Active(active) = &self.phase else {
            return Vec::new();
        };
        let leaves: Vec<Member> = active.group.members().collect();
        self.ordered()
            .into_iter()
            .filter(|(_, key)| leaves.iter().any(|leaf| leaf.signature_key == *key))
            .collect()
    }

    fn refresh(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        match &self.phase {
            Phase::Idle => self.start_founding(ds, Vec::new(), now),
            Phase::Founding(founding) => {
                let holding = self
                    .participants
                    .get(&founding.founder)
                    .is_some_and(|participant| participant.key == founding.key);
                if holding {
                    return Vec::new();
                }
                let mut tried = founding.tried.clone();
                tried.push(founding.key.clone());
                self.start_founding(ds, tried, now)
            }
            Phase::Active(active) => match &active.batch {
                Some(batch) => {
                    let members = self.current_members();
                    if members.contains(&batch.committer) {
                        Vec::new()
                    } else {
                        self.designate_next(ds, now)
                    }
                }
                None => self.next_batch(ds, now),
            },
        }
    }

    fn start_founding(
        &mut self,
        ds: &Delivery,
        tried: Vec<Vec<u8>>,
        now: Instant,
    ) -> Vec<Outgoing> {
        let mut candidates = self.ordered();
        candidates.sort_by_key(|(user, _)| self.excluded.contains(user));
        let fresh = candidates
            .iter()
            .find(|(_, key)| !tried.contains(key))
            .cloned();
        let (pick, tried) = match fresh {
            Some(pick) => (pick, tried),
            None => match candidates.first() {
                Some(first) => (first.clone(), Vec::new()),
                None => {
                    self.phase = Phase::Idle;
                    return Vec::new();
                }
            },
        };
        self.generation = self.generation.wrapping_add(1);
        let mut group_id = self.channel.to_be_bytes().to_vec();
        group_id.extend_from_slice(&ds.salt.wrapping_add(self.generation).to_be_bytes());
        let (founder, key) = pick;
        self.phase = Phase::Founding(Founding {
            founder,
            key: key.clone(),
            group_id: group_id.clone(),
            deadline: now + COMMIT_TIMEOUT,
            tried,
        });
        vec![Outgoing {
            user: founder,
            to: Some(key),
            event: Event::Create { group_id },
        }]
    }

    fn abandon(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        let previous = std::mem::replace(&mut self.phase, Phase::Idle);
        let mut out = Vec::new();
        if let Phase::Active(active) = previous {
            let leaves: Vec<Vec<u8>> = active
                .group
                .members()
                .map(|member| member.signature_key)
                .collect();
            let stale: Vec<u64> = self
                .participants
                .iter()
                .filter(|(_, participant)| leaves.contains(&participant.key))
                .map(|(user, _)| *user)
                .collect();
            for user in stale {
                if let Some(participant) = self.participants.remove(&user) {
                    out.push(Outgoing {
                        user,
                        to: Some(participant.key),
                        event: Event::Reset,
                    });
                }
            }
        }
        out.extend(self.start_founding(ds, Vec::new(), now));
        out
    }

    fn designate_next(&mut self, ds: &Delivery, now: Instant) -> Vec<Outgoing> {
        let members = self.current_members();
        let added = match &self.phase {
            Phase::Active(active) => active
                .batch
                .as_ref()
                .map(|batch| batch.added.clone())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let candidates = self.designees(&added);
        let Phase::Active(active) = &mut self.phase else {
            return Vec::new();
        };
        let Some(batch) = active.batch.as_mut() else {
            return Vec::new();
        };
        let Some(next) = candidates
            .iter()
            .find(|member| !batch.designated.contains(member))
            .cloned()
        else {
            let refused = batch.designated.iter().all(|(user, key)| {
                self.participants
                    .get(user)
                    .is_some_and(|participant| participant.key != *key)
            });
            let poisoned = if refused {
                batch.added.clone()
            } else {
                Vec::new()
            };
            let mut out = self.evict(&poisoned);
            out.extend(self.abandon(ds, now));
            return out;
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
        let Some(committer) = self.designees(&added).first().cloned() else {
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
        batch: None,
    })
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
        batch: None,
    })
}

fn stage(
    active: &Active,
    batch: &Batch,
    user: u64,
    sender_key: &[u8],
    commit: &[u8],
    welcome: Option<&[u8]>,
) -> Result<Staged, Reason> {
    let mut trial = replica(active).ok_or(Reason::Invalid)?;
    let staged = verify_commit(&mut trial, batch, user, sender_key, commit, welcome)?;
    trial
        .group
        .merge_commit(trial.provider.storage(), staged)
        .map_err(|_| Reason::Invalid)?;
    let before = tree_keys(&active.group);
    let usable = tree_keys(&trial.group)
        .difference(&before)
        .all(|key| seals(&trial.provider, key));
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
) -> Result<openmls::prelude::StagedCommit, Reason> {
    let incoming = protocol(commit).ok_or(Reason::Invalid)?;
    let processed = active
        .group
        .process_message(active.provider.crypto(), incoming)
        .map_err(|_| Reason::Invalid)?;
    let Sender::Member(leaf) = processed.sender() else {
        return Err(Reason::NotDesignated);
    };
    let owner = active.group.leaf(*leaf).ok_or(Reason::Invalid)?;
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
    Ok(*staged)
}
