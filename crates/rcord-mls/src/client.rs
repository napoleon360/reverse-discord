use std::collections::BTreeSet;

use openmls::prelude::tls_codec::{Deserialize as _, VLBytes};
use openmls::prelude::{
    ApplyUpdatePathError, BasicCredential, CommitToPendingProposalsError, CreateCommitError,
    CreationFromExternalError, CredentialWithKey, Extension, Extensions, ExternalSender, GroupId,
    KeyPackage, LeafNodeIndex, Lifetime, MergeCommitError, MergePendingCommitError, MlsGroup,
    MlsGroupCreateConfig, MlsMessageBodyIn, MlsMessageOut, ProcessMessageError,
    ProcessedMessageContent, Proposal, ProposalOrRefType, ProposalValidationError, QueuedProposal,
    Sender, SenderExtensionIndex, StageCommitError, StagedWelcome, ValidationError, WelcomeError,
};
use openmls::treesync::errors::LeafNodeValidationError;
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::storage::{traits, Entity, StorageProvider as _, CURRENT_VERSION};
use openmls_traits::OpenMlsProvider as _;

use crate::{
    covers, identity_of, join_config, message, parent_parts, protocol, serialize,
    server_credential, user_of, wire_policy, Fault, CIPHERSUITE, GROUP_ID_BYTES,
    KEY_PACKAGE_CLOCK_TOLERANCE, SENDER_KEY_BYTES, SENDER_KEY_LABEL, SERVER_IDENTITY,
};

pub(crate) fn validity(usual: Lifetime) -> Lifetime {
    let tolerance = KEY_PACKAGE_CLOCK_TOLERANCE.as_secs();
    Lifetime::init(
        usual.not_before().saturating_sub(tolerance),
        usual.not_after().saturating_add(tolerance),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Waiting,
    Joined,
    Committing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Founded {
    pub group_info: Vec<u8>,
    pub ratchet_tree: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submitted {
    pub epoch: u64,
    pub commit: Vec<u8>,
    pub welcome: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Applied {
    Advanced,
    Removed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SenderKey {
    pub leaf: u32,
    pub user: u64,
    pub key: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    pub leaf: u32,
    pub user: u64,
    pub signature_key: Vec<u8>,
}

struct Batch {
    epoch: u64,
    messages: Vec<Vec<u8>>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct HeldKey {
    public_key: HeldPublicKey,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct HeldPublicKey {
    key: VLBytes,
}

impl Entity<CURRENT_VERSION> for HeldKey {}

impl traits::HpkeKeyPair<CURRENT_VERSION> for HeldKey {}

pub struct Session {
    user: u64,
    provider: OpenMlsRustCrypto,
    signer: SignatureKeyPair,
    credential: CredentialWithKey,
    validity: Lifetime,
    key_package: Vec<u8>,
    external: Option<ExternalSender>,
    group: Option<MlsGroup>,
    batch: Option<Batch>,
    pending: Option<Submitted>,
    admission: Option<u64>,
}

impl Session {
    pub fn new(user: u64) -> Result<Self, Fault> {
        Self::with_validity(user, validity(Lifetime::default()))
    }

    pub(crate) fn with_validity(user: u64, validity: Lifetime) -> Result<Self, Fault> {
        let provider = OpenMlsRustCrypto::default();
        let signer =
            SignatureKeyPair::new(CIPHERSUITE.signature_algorithm()).map_err(|_| Fault::Library)?;
        signer
            .store(provider.storage())
            .map_err(|_| Fault::Library)?;
        let credential = CredentialWithKey {
            credential: BasicCredential::new(identity_of(user).to_vec()).into(),
            signature_key: signer.public().into(),
        };
        let bundle = KeyPackage::builder()
            .key_package_lifetime(validity)
            .build(CIPHERSUITE, &provider, &signer, credential.clone())
            .map_err(|_| Fault::Library)?;
        let key_package =
            serialize(&MlsMessageOut::from(bundle.key_package().clone())).ok_or(Fault::Library)?;
        Ok(Self {
            user,
            provider,
            signer,
            credential,
            validity,
            key_package,
            external: None,
            group: None,
            batch: None,
            pending: None,
            admission: None,
        })
    }

    pub fn user(&self) -> u64 {
        self.user
    }

    pub fn key_package(&self) -> &[u8] {
        &self.key_package
    }

    pub fn signature_key(&self) -> &[u8] {
        self.signer.public()
    }

    pub fn status(&self) -> Status {
        match (&self.group, &self.pending) {
            (Some(_), Some(_)) => Status::Committing,
            (Some(_), None) => Status::Joined,
            (None, _) => Status::Waiting,
        }
    }

    pub fn group_id(&self) -> Option<Vec<u8>> {
        self.group
            .as_ref()
            .map(|group| group.group_id().as_slice().to_vec())
    }

    pub fn epoch(&self) -> Option<u64> {
        self.group.as_ref().map(|group| group.epoch().as_u64())
    }

    pub fn admission(&self) -> Option<u64> {
        self.admission
    }

    pub fn authenticator(&self) -> Option<Vec<u8>> {
        self.group
            .as_ref()
            .map(|group| group.epoch_authenticator().as_slice().to_vec())
    }

    pub fn members(&self) -> Vec<u64> {
        let mut members: Vec<u64> = self
            .group
            .iter()
            .flat_map(|group| group.members())
            .filter_map(|member| user_of(&member.credential))
            .collect();
        members.sort_unstable();
        members
    }

    pub fn export_secret(&self, label: &str, length: usize) -> Option<Vec<u8>> {
        self.group.as_ref().and_then(|group| {
            group
                .export_secret(self.provider.crypto(), label, &[], length)
                .ok()
        })
    }

    pub fn own_leaf(&self) -> Option<u32> {
        self.group
            .as_ref()
            .map(|group| group.own_leaf_index().u32())
    }

    pub fn holders(&self) -> Option<Vec<Holder>> {
        self.group
            .as_ref()?
            .members()
            .map(|member| {
                Some(Holder {
                    leaf: member.index.u32(),
                    user: user_of(&member.credential)?,
                    signature_key: member.signature_key,
                })
            })
            .collect()
    }

    pub fn sender_keys(&self) -> Option<Vec<SenderKey>> {
        let group = self.group.as_ref()?;
        group
            .members()
            .map(|member| {
                let leaf = member.index.u32();
                let key = group
                    .export_secret(
                        self.provider.crypto(),
                        SENDER_KEY_LABEL,
                        &leaf.to_be_bytes(),
                        SENDER_KEY_BYTES,
                    )
                    .ok()?;
                Some(SenderKey {
                    leaf,
                    user: user_of(&member.credential)?,
                    key,
                })
            })
            .collect()
    }

    pub fn accept_external_sender(
        &mut self,
        signature_key: &[u8],
        identity: &[u8],
    ) -> Result<(), Fault> {
        if identity != SERVER_IDENTITY || signature_key.len() != 32 {
            return Err(Fault::Resync);
        }
        let announced = ExternalSender::new(signature_key.to_vec().into(), server_credential());
        match &self.external {
            Some(known) if *known != announced => Err(Fault::Resync),
            _ => {
                self.external = Some(announced);
                Ok(())
            }
        }
    }

    pub fn create(&mut self, group_id: &[u8]) -> Result<Founded, Fault> {
        if group_id.len() != GROUP_ID_BYTES {
            return Err(Fault::Resync);
        }
        if self.group_id().as_deref() == Some(group_id) {
            return Err(Fault::Ignored);
        }
        let external = self.external.clone().ok_or(Fault::Resync)?;
        let extensions = Extensions::single(Extension::ExternalSenders(vec![external]))
            .map_err(|_| Fault::Library)?;
        let config = MlsGroupCreateConfig::builder()
            .lifetime(self.validity)
            .ciphersuite(CIPHERSUITE)
            .wire_format_policy(wire_policy())
            .use_ratchet_tree_extension(true)
            .with_group_context_extensions(extensions)
            .build();
        let group = MlsGroup::new_with_group_id(
            &self.provider,
            &self.signer,
            &config,
            GroupId::from_slice(group_id),
            self.credential.clone(),
        )
        .map_err(|_| Fault::Library)?;
        let info = group
            .export_group_info(self.provider.crypto(), &self.signer, false)
            .map_err(|_| Fault::Library)?;
        let founded = Founded {
            group_info: serialize(&info).ok_or(Fault::Library)?,
            ratchet_tree: serialize(&group.export_ratchet_tree()).ok_or(Fault::Library)?,
        };
        self.group = Some(group);
        self.batch = None;
        self.pending = None;
        self.admission = None;
        Ok(founded)
    }

    pub fn welcome(
        &mut self,
        group_id: &[u8],
        epoch: u64,
        bytes: &[u8],
        confirmation_tag: &[u8],
    ) -> Result<(), Fault> {
        let external = self.external.clone().ok_or(Fault::Resync)?;
        let MlsMessageBodyIn::Welcome(welcome) = message(bytes).ok_or(Fault::Corrupt)?.extract()
        else {
            return Err(Fault::Corrupt);
        };
        if welcome.ciphersuite() != CIPHERSUITE {
            return Err(Fault::Corrupt);
        }
        let group = StagedWelcome::build_from_welcome(&self.provider, &join_config(), welcome)
            .and_then(|join| join.skip_lifetime_validation().build())
            .and_then(|staged| staged.into_group(&self.provider))
            .map_err(|error| entry(&error))?;
        let mut seen = BTreeSet::new();
        let distinct = group
            .members()
            .all(|member| user_of(&member.credential).is_some_and(|user| seen.insert(user)));
        let agreed = group.group_id().as_slice() == group_id
            && group.epoch().as_u64() == epoch
            && serialize(group.confirmation_tag()).as_deref() == Some(confirmation_tag)
            && group.extensions().external_senders() == Some(&vec![external])
            && distinct;
        if !agreed || !self.holds_its_keys(&group)? {
            return Err(Fault::Corrupt);
        }
        self.group = Some(group);
        self.batch = None;
        self.pending = None;
        self.admission = Some(epoch);
        Ok(())
    }

    fn holds_its_keys(&self, group: &MlsGroup) -> Result<bool, Fault> {
        let held: Vec<HeldKey> = self
            .provider
            .storage()
            .encryption_epoch_key_pairs(
                group.group_id(),
                &group.epoch(),
                group.own_leaf_index().u32(),
            )
            .map_err(|_| Fault::Resync)?;
        let held: Vec<Vec<u8>> = held
            .into_iter()
            .map(|pair| pair.public_key.key.as_slice().to_vec())
            .collect();
        let Some(owned) = owned_keys(group) else {
            return Ok(false);
        };
        let distinct: BTreeSet<&Vec<u8>> = owned.iter().collect();
        Ok(distinct.len() == owned.len()
            && held.len() == owned.len()
            && held.iter().all(|key| distinct.contains(key)))
    }

    pub fn proposals(
        &mut self,
        group_id: &[u8],
        epoch: u64,
        messages: &[Vec<u8>],
        committer: u64,
        roster: &[u64],
    ) -> Result<Option<Submitted>, Fault> {
        let current = self.current(group_id)?;
        if epoch < current {
            return Err(Fault::Ignored);
        }
        if epoch > current || messages.is_empty() {
            return Err(Fault::Resync);
        }
        match &self.batch {
            Some(batch) if batch.epoch == epoch => {
                if batch.messages != messages {
                    return Err(Fault::Resync);
                }
            }
            _ => {
                self.store(messages, roster)?;
                self.batch = Some(Batch {
                    epoch,
                    messages: messages.to_vec(),
                });
            }
        }
        if committer != self.user {
            return Ok(None);
        }
        if let Some(pending) = &self.pending {
            return Ok(Some(pending.clone()));
        }
        let unconfirmed = self.admission.is_some();
        let group = self.group.as_mut().ok_or(Fault::Resync)?;
        let (commit, welcome, _) = group
            .commit_to_pending_proposals(&self.provider, &self.signer)
            .map_err(|error| faced(unconfirmed, built(&error)))?;
        let submitted = Submitted {
            epoch,
            commit: serialize(&commit).ok_or(Fault::Library)?,
            welcome: match welcome {
                Some(welcome) => Some(serialize(&welcome).ok_or(Fault::Library)?),
                None => None,
            },
        };
        self.pending = Some(submitted.clone());
        Ok(Some(submitted))
    }

    pub fn commit(&mut self, group_id: &[u8], epoch: u64, bytes: &[u8]) -> Result<Applied, Fault> {
        let current = self.current(group_id)?;
        if epoch <= current {
            return Err(Fault::Ignored);
        }
        if epoch != current + 1 {
            return Err(Fault::Resync);
        }
        let group = self.group.as_mut().ok_or(Fault::Resync)?;
        for queued in group.pending_proposals() {
            self.provider
                .storage()
                .remove_proposal(group.group_id(), queued.proposal_reference_ref())
                .map_err(|_| Fault::Library)?;
        }
        if let Some(pending) = self.pending.take() {
            if pending.commit == bytes {
                group
                    .merge_pending_commit(&self.provider)
                    .map_err(|error| match error {
                        MergePendingCommitError::MlsGroupStateError(_)
                        | MergePendingCommitError::MergeCommitError(
                            MergeCommitError::LibraryError(_) | MergeCommitError::StorageError(_),
                        ) => Fault::Resync,
                    })?;
                self.batch = None;
                self.admission = None;
                return Ok(Applied::Advanced);
            }
            group
                .clear_pending_commit(self.provider.storage())
                .map_err(|_| Fault::Library)?;
        }
        let expected = self
            .batch
            .as_ref()
            .filter(|batch| batch.epoch == current)
            .map(|batch| batch.messages.len())
            .ok_or(Fault::Resync)?;
        let incoming = protocol(bytes).ok_or(Fault::Resync)?;
        let processed = group
            .process_message(&self.provider, incoming)
            .map_err(|error| blame(&error))?;
        if !matches!(processed.sender(), Sender::Member(_)) {
            return Err(Fault::Resync);
        }
        let ProcessedMessageContent::StagedCommitMessage(staged) = processed.into_content() else {
            return Err(Fault::Resync);
        };
        let by_reference = staged
            .queued_proposals()
            .all(|queued| queued.proposal_or_ref_type() == ProposalOrRefType::Reference);
        if !by_reference || staged.queued_proposals().count() != expected {
            return Err(Fault::Resync);
        }
        let removed = staged.self_removed();
        group
            .merge_staged_commit(&self.provider, *staged)
            .map_err(|error| match error {
                MergeCommitError::LibraryError(_) => Fault::Corrupt,
                MergeCommitError::StorageError(_) => Fault::Resync,
            })?;
        self.batch = None;
        self.admission = None;
        if removed {
            self.group = None;
            return Ok(Applied::Removed);
        }
        Ok(Applied::Advanced)
    }

    pub fn rejected(&mut self) -> Result<(), Fault> {
        if self.pending.take().is_none() {
            return Ok(());
        }
        match self.group.as_mut() {
            Some(group) => group
                .clear_pending_commit(self.provider.storage())
                .map_err(|_| Fault::Library),
            None => Ok(()),
        }
    }

    fn current(&self, group_id: &[u8]) -> Result<u64, Fault> {
        let group = self.group.as_ref().ok_or(Fault::Ignored)?;
        if group.group_id().as_slice() != group_id {
            return Err(Fault::Ignored);
        }
        Ok(group.epoch().as_u64())
    }

    fn store(&mut self, messages: &[Vec<u8>], roster: &[u64]) -> Result<(), Fault> {
        let unconfirmed = self.admission.is_some();
        let group = self.group.as_mut().ok_or(Fault::Resync)?;
        let mut queued: Vec<QueuedProposal> = Vec::with_capacity(messages.len());
        let mut added = Vec::new();
        let mut removed: BTreeSet<LeafNodeIndex> = BTreeSet::new();
        for bytes in messages {
            let incoming = protocol(bytes).ok_or(Fault::Resync)?;
            let processed = group
                .process_message(&self.provider, incoming)
                .map_err(|error| faced(unconfirmed, proposed(&error)))?;
            if *processed.sender() != Sender::External(SenderExtensionIndex::new(0)) {
                return Err(Fault::Resync);
            }
            let ProcessedMessageContent::ProposalMessage(proposal) = processed.into_content()
            else {
                return Err(Fault::Resync);
            };
            match proposal.proposal() {
                Proposal::Add(add) => {
                    let package = add.key_package();
                    let user = user_of(package.leaf_node().credential()).ok_or(Fault::Resync)?;
                    if package.ciphersuite() != CIPHERSUITE || !roster.contains(&user) {
                        return Err(Fault::Resync);
                    }
                    added.push(user);
                }
                Proposal::Remove(remove) => {
                    if !removed.insert(remove.removed()) {
                        return Err(Fault::Resync);
                    }
                }
                _ => return Err(Fault::Resync),
            }
            queued.push(*proposal);
        }
        let mut seen = BTreeSet::new();
        let kept = group
            .members()
            .filter(|member| !removed.contains(&member.index))
            .map(|member| user_of(&member.credential))
            .collect::<Vec<_>>();
        for user in kept.into_iter().chain(added.into_iter().map(Some)) {
            if !seen.insert(user.ok_or(Fault::Resync)?) {
                return Err(faced(unconfirmed, Cause::Divergence));
            }
        }
        for proposal in queued {
            group
                .store_pending_proposal(self.provider.storage(), proposal)
                .map_err(|_| Fault::Library)?;
        }
        Ok(())
    }
}

#[cfg(test)]
impl Session {
    pub(crate) fn stored(&self) -> usize {
        self.provider.storage().values.read().expect("store").len()
    }
}

fn owned_keys(group: &MlsGroup) -> Option<Vec<Vec<u8>>> {
    let tree = group.treesync();
    let own = group.own_leaf_index().u32();
    let place = 2 * own;
    let filled: Vec<u32> = tree
        .full_leaves()
        .map(|(index, _)| 2 * index.u32())
        .chain(tree.full_parents().map(|(index, _)| 2 * index.u32() + 1))
        .collect();
    let leaf = serialize(group.own_leaf_node()?.encryption_key())?;
    let mut owned = vec![VLBytes::tls_deserialize_exact(leaf)
        .ok()?
        .as_slice()
        .to_vec()];
    for (index, parent) in tree.full_parents() {
        let node = 2 * index.u32() + 1;
        if !covers(node, place) {
            continue;
        }
        let half = 1 << (node.trailing_ones() - 1);
        let sibling = if place < node {
            node + half
        } else {
            node - half
        };
        if !filled.iter().any(|filled| covers(sibling, *filled)) {
            continue;
        }
        let (key, unmerged) = parent_parts(parent)?;
        if !unmerged.contains(&own) {
            owned.push(key);
        }
    }
    Some(owned)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cause {
    Local,
    Divergence,
}

pub(crate) fn faced(unconfirmed: bool, cause: Cause) -> Fault {
    match (cause, unconfirmed) {
        (Cause::Divergence, true) => Fault::Corrupt,
        (Cause::Divergence, false) | (Cause::Local, _) => Fault::Resync,
    }
}

pub(crate) fn proposed<E>(error: &ProcessMessageError<E>) -> Cause {
    match error {
        ProcessMessageError::ValidationError(ValidationError::UnknownMember) => Cause::Divergence,
        ProcessMessageError::ValidationError(
            ValidationError::LibraryError(_)
            | ValidationError::UnauthorizedExternalSender
            | ValidationError::NoExternalSendersExtension
            | ValidationError::InvalidSignature
            | ValidationError::WrongGroupId
            | ValidationError::WrongEpoch
            | ValidationError::InvalidMembershipTag
            | ValidationError::NotACommit
            | ValidationError::NotAnExternalAddProposal
            | ValidationError::NoPath
            | ValidationError::UnencryptedApplicationMessage
            | ValidationError::MissingMembershipTag
            | ValidationError::MissingConfirmationTag
            | ValidationError::WrongWireFormat
            | ValidationError::NonMemberApplicationMessage
            | ValidationError::UnableToDecrypt(_)
            | ValidationError::NoPastEpochData
            | ValidationError::KeyPackageVerifyError(_)
            | ValidationError::UpdatePathError(_)
            | ValidationError::InvalidLeafNodeSignature
            | ValidationError::InvalidLeafNodeSourceType
            | ValidationError::InvalidSenderType
            | ValidationError::CommitterIncludedOwnUpdate
            | ValidationError::InvalidAddProposalCiphersuite
            | ValidationError::ExternalCommitValidation(_)
            | ValidationError::InvalidExtension(_),
        )
        | ProcessMessageError::LibraryError(_)
        | ProcessMessageError::InvalidCommit(_)
        | ProcessMessageError::StorageError(_)
        | ProcessMessageError::IncompatibleWireFormat
        | ProcessMessageError::GroupStateError(_)
        | ProcessMessageError::UnauthorizedExternalApplicationMessage
        | ProcessMessageError::UnauthorizedExternalCommitMessage
        | ProcessMessageError::UnsupportedProposalType => Cause::Local,
    }
}

pub(crate) fn built<E>(error: &CommitToPendingProposalsError<E>) -> Cause {
    match error {
        CommitToPendingProposalsError::CreateCommitError(error) => created(error),
        CommitToPendingProposalsError::LibraryError(_)
        | CommitToPendingProposalsError::CommitBuilderStageError(_)
        | CommitToPendingProposalsError::GroupStateError(_)
        | CommitToPendingProposalsError::StorageError(_) => Cause::Local,
    }
}

fn created(error: &CreateCommitError) -> Cause {
    match error {
        CreateCommitError::ProposalValidationError(error) => checked_batch(error),
        CreateCommitError::LeafNodeValidation(error) => fitted(error),
        CreateCommitError::CannotRemoveSelf
        | CreateCommitError::PublicTreeError(_)
        | CreateCommitError::InvalidExtensionError(_)
        | CreateCommitError::GroupContextExtensionsProposalValidationError(_)
        | CreateCommitError::TreeSyncAddLeaf(_) => Cause::Divergence,
        CreateCommitError::LibraryError(_)
        | CreateCommitError::OwnKeyNotFound
        | CreateCommitError::MissingProposal
        | CreateCommitError::WrongProposalSenderType
        | CreateCommitError::PskError(_)
        | CreateCommitError::SignatureError(_)
        | CreateCommitError::MissingCredential
        | CreateCommitError::InvalidLeafNodeParameters
        | CreateCommitError::InvalidSignerCiphersuite
        | CreateCommitError::ExternalCommitWithNewSigner
        | CreateCommitError::ExternalCommitCredentialMismatch
        | CreateCommitError::InvalidExternalCommit(_) => Cause::Local,
    }
}

fn checked_batch(error: &ProposalValidationError) -> Cause {
    match error {
        ProposalValidationError::LeafNodeValidation(error) => fitted(error),
        ProposalValidationError::UnknownMember
        | ProposalValidationError::DuplicateSignatureKey
        | ProposalValidationError::DuplicateEncryptionKey
        | ProposalValidationError::DuplicateInitKey
        | ProposalValidationError::InitEncryptionKeyCollision
        | ProposalValidationError::DuplicateMemberRemoval
        | ProposalValidationError::UnknownMemberRemoval
        | ProposalValidationError::UpdateFromNonMember
        | ProposalValidationError::CommitterIncludedOwnUpdate
        | ProposalValidationError::InsufficientCapabilities
        | ProposalValidationError::InvalidAddProposalCiphersuiteOrVersion
        | ProposalValidationError::UnsupportedProposalType
        | ProposalValidationError::ExternalInitProposalInRegularCommit => Cause::Divergence,
        ProposalValidationError::LibraryError(_) | ProposalValidationError::Psk(_) => Cause::Local,
    }
}

fn fitted(error: &LeafNodeValidationError) -> Cause {
    match error {
        LeafNodeValidationError::Lifetime(_) => Cause::Local,
        LeafNodeValidationError::UnsupportedExtensions
        | LeafNodeValidationError::UnsupportedProposals
        | LeafNodeValidationError::UnsupportedCredentials
        | LeafNodeValidationError::CredentialNotInCapabilities
        | LeafNodeValidationError::ExtensionsNotInCapabilities
        | LeafNodeValidationError::CiphersuiteNotInCapabilities
        | LeafNodeValidationError::SignatureKeyAlreadyInUse
        | LeafNodeValidationError::EncryptionKeyAlreadyInUse
        | LeafNodeValidationError::InvalidLeafNodeSource
        | LeafNodeValidationError::LeafNodeCredentialNotSupportedByMember
        | LeafNodeValidationError::MemberCredentialNotSupportedByLeafNode => Cause::Divergence,
    }
}

pub(crate) fn entry<E>(error: &WelcomeError<E>) -> Fault {
    match error {
        WelcomeError::NoMatchingKeyPackage => Fault::Ignored,
        WelcomeError::PrivateInitKeyNotFound
        | WelcomeError::NoMatchingEncryptionKey
        | WelcomeError::StorageError(_)
        | WelcomeError::GroupAlreadyExists
        | WelcomeError::PublicGroupError(CreationFromExternalError::WriteToStorageError(_)) => {
            Fault::Resync
        }
        WelcomeError::GroupSecrets(_)
        | WelcomeError::LibraryError(_)
        | WelcomeError::CiphersuiteMismatch
        | WelcomeError::GroupInfo(_)
        | WelcomeError::JoinerSecretNotFound
        | WelcomeError::MissingRatchetTree
        | WelcomeError::ConfirmationTagMismatch
        | WelcomeError::InvalidGroupInfoSignature
        | WelcomeError::UnsupportedMlsVersion
        | WelcomeError::UnsupportedCapability
        | WelcomeError::UnsupportedCiphersuite(_)
        | WelcomeError::UnknownSender
        | WelcomeError::NotAWelcomeMessage
        | WelcomeError::MalformedWelcomeMessage
        | WelcomeError::UnableToDecrypt
        | WelcomeError::UnsupportedExtensions
        | WelcomeError::Psk(_)
        | WelcomeError::PublicTreeError(_)
        | WelcomeError::PublicGroupError(
            CreationFromExternalError::LibraryError(_)
            | CreationFromExternalError::TreeSyncError(_)
            | CreationFromExternalError::UnknownSender
            | CreationFromExternalError::InvalidGroupInfoSignature
            | CreationFromExternalError::TreeHashMismatch
            | CreationFromExternalError::UnsupportedMlsVersion
            | CreationFromExternalError::UnsupportedCiphersuite(_)
            | CreationFromExternalError::LeafNodeValidation(_)
            | CreationFromExternalError::UnmergedLeafNotADescendant
            | CreationFromExternalError::IntermediateNodeMissingUnmergedLeaf
            | CreationFromExternalError::DuplicateEncryptionKey
            | CreationFromExternalError::DuplicateSignatureKey,
        )
        | WelcomeError::LeafNodeValidation(_)
        | WelcomeError::KeySchedule(_) => Fault::Corrupt,
    }
}

pub(crate) fn blame<E>(error: &ProcessMessageError<E>) -> Fault {
    match error {
        ProcessMessageError::LibraryError(_) => Fault::Corrupt,
        ProcessMessageError::ValidationError(validation) => checked(validation),
        ProcessMessageError::InvalidCommit(staging) => staged(staging),
        ProcessMessageError::StorageError(_)
        | ProcessMessageError::IncompatibleWireFormat
        | ProcessMessageError::GroupStateError(_)
        | ProcessMessageError::UnauthorizedExternalApplicationMessage
        | ProcessMessageError::UnauthorizedExternalCommitMessage
        | ProcessMessageError::UnsupportedProposalType => Fault::Resync,
    }
}

fn checked(error: &ValidationError) -> Fault {
    match error {
        ValidationError::LibraryError(_)
        | ValidationError::InvalidMembershipTag
        | ValidationError::InvalidSignature
        | ValidationError::UnknownMember => Fault::Corrupt,
        ValidationError::WrongGroupId
        | ValidationError::WrongEpoch
        | ValidationError::NotACommit
        | ValidationError::NotAnExternalAddProposal
        | ValidationError::NoPath
        | ValidationError::UnencryptedApplicationMessage
        | ValidationError::MissingMembershipTag
        | ValidationError::MissingConfirmationTag
        | ValidationError::WrongWireFormat
        | ValidationError::NonMemberApplicationMessage
        | ValidationError::UnableToDecrypt(_)
        | ValidationError::NoPastEpochData
        | ValidationError::UnauthorizedExternalSender
        | ValidationError::NoExternalSendersExtension
        | ValidationError::KeyPackageVerifyError(_)
        | ValidationError::UpdatePathError(_)
        | ValidationError::InvalidLeafNodeSignature
        | ValidationError::InvalidLeafNodeSourceType
        | ValidationError::InvalidSenderType
        | ValidationError::CommitterIncludedOwnUpdate
        | ValidationError::InvalidAddProposalCiphersuite
        | ValidationError::ExternalCommitValidation(_)
        | ValidationError::InvalidExtension(_) => Fault::Resync,
    }
}

fn staged(error: &StageCommitError) -> Fault {
    match error {
        StageCommitError::LibraryError(_) | StageCommitError::ConfirmationTagMismatch => {
            Fault::Corrupt
        }
        StageCommitError::UpdatePathError(path) => decrypted(path),
        StageCommitError::EpochMismatch
        | StageCommitError::OwnCommitMismatch
        | StageCommitError::WrongPlaintextContentType
        | StageCommitError::PathLeafNodeVerificationFailure
        | StageCommitError::RequiredPathNotFound
        | StageCommitError::ConfirmationTagMissing
        | StageCommitError::AttemptedSelfRemoval
        | StageCommitError::MissingProposal
        | StageCommitError::OwnKeyNotFound
        | StageCommitError::InconsistentSenderIndex
        | StageCommitError::SenderTypeExternal
        | StageCommitError::SenderTypeNewMemberProposal
        | StageCommitError::TooManyNewMembers
        | StageCommitError::ProposalValidationError(_)
        | StageCommitError::PskError(_)
        | StageCommitError::ExternalCommitValidation(_)
        | StageCommitError::MissingDecryptionKey
        | StageCommitError::VerifiedUpdatePathError(_)
        | StageCommitError::GroupContextExtensionsProposalValidationError(_)
        | StageCommitError::LeafNodeValidation(_)
        | StageCommitError::DuplicatePskId(_) => Fault::Resync,
    }
}

fn decrypted(error: &ApplyUpdatePathError) -> Fault {
    match error {
        ApplyUpdatePathError::LibraryError(_)
        | ApplyUpdatePathError::UnableToDecrypt
        | ApplyUpdatePathError::PathMismatch
        | ApplyUpdatePathError::MissingCiphertext => Fault::Corrupt,
        ApplyUpdatePathError::PathLengthMismatch
        | ApplyUpdatePathError::ParentHashMismatch
        | ApplyUpdatePathError::MissingParentHash
        | ApplyUpdatePathError::TreeFull
        | ApplyUpdatePathError::InconsistentSenderIndex
        | ApplyUpdatePathError::MissingSender
        | ApplyUpdatePathError::MissingOwnLeaf => Fault::Resync,
    }
}
