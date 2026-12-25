use std::collections::BTreeSet;

use openmls::prelude::{
    ApplyUpdatePathError, BasicCredential, CredentialWithKey, Extension, Extensions,
    ExternalSender, GroupId, KeyPackage, LeafNodeIndex, Lifetime, MlsGroup, MlsGroupCreateConfig,
    MlsMessageBodyIn, MlsMessageOut, ProcessMessageError, ProcessedMessageContent, Proposal,
    ProposalOrRefType, QueuedProposal, Sender, SenderExtensionIndex, StageCommitError,
    StagedWelcome, ValidationError, WelcomeError,
};
use openmls_basic_credential::SignatureKeyPair;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::storage::StorageProvider as _;
use openmls_traits::OpenMlsProvider as _;

use crate::{
    identity_of, join_config, message, protocol, serialize, server_credential, user_of,
    wire_policy, Fault, CIPHERSUITE, GROUP_ID_BYTES, KEY_PACKAGE_CLOCK_TOLERANCE, SERVER_IDENTITY,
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

struct Batch {
    epoch: u64,
    messages: Vec<Vec<u8>>,
}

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
        Ok(founded)
    }

    pub fn welcome(&mut self, bytes: &[u8], confirmation_tag: &[u8]) -> Result<(), Fault> {
        let external = self.external.clone().ok_or(Fault::Resync)?;
        let MlsMessageBodyIn::Welcome(welcome) = message(bytes).ok_or(Fault::Corrupt)?.extract()
        else {
            return Err(Fault::Corrupt);
        };
        if welcome.ciphersuite() != CIPHERSUITE {
            return Err(Fault::Corrupt);
        }
        let staged =
            match StagedWelcome::build_from_welcome(&self.provider, &join_config(), welcome)
                .and_then(|join| join.skip_lifetime_validation().build())
            {
                Ok(staged) => staged,
                Err(WelcomeError::NoMatchingKeyPackage) => return Err(Fault::Ignored),
                Err(_) => return Err(Fault::Corrupt),
            };
        let group = staged
            .into_group(&self.provider)
            .map_err(|_| Fault::Corrupt)?;
        if serialize(group.confirmation_tag()).as_deref() != Some(confirmation_tag) {
            return Err(Fault::Corrupt);
        }
        if group.extensions().external_senders() != Some(&vec![external]) {
            return Err(Fault::Resync);
        }
        let mut seen = BTreeSet::new();
        for member in group.members() {
            let user = user_of(&member.credential).ok_or(Fault::Resync)?;
            if !seen.insert(user) {
                return Err(Fault::Resync);
            }
        }
        self.group = Some(group);
        self.batch = None;
        self.pending = None;
        Ok(())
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
        let group = self.group.as_mut().ok_or(Fault::Resync)?;
        let (commit, welcome, _) = group
            .commit_to_pending_proposals(&self.provider, &self.signer)
            .map_err(|_| Fault::Resync)?;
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
                    .map_err(|_| Fault::Resync)?;
                self.batch = None;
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
            .map_err(|_| Fault::Resync)?;
        self.batch = None;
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
        let group = self.group.as_mut().ok_or(Fault::Resync)?;
        let mut queued: Vec<QueuedProposal> = Vec::with_capacity(messages.len());
        let mut added = Vec::new();
        let mut removed: BTreeSet<LeafNodeIndex> = BTreeSet::new();
        for bytes in messages {
            let incoming = protocol(bytes).ok_or(Fault::Resync)?;
            let processed = group
                .process_message(&self.provider, incoming)
                .map_err(|_| Fault::Resync)?;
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
                return Err(Fault::Resync);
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

pub(crate) fn blame<E>(error: &ProcessMessageError<E>) -> Fault {
    match error {
        ProcessMessageError::ValidationError(ValidationError::InvalidMembershipTag)
        | ProcessMessageError::InvalidCommit(
            StageCommitError::ConfirmationTagMismatch
            | StageCommitError::UpdatePathError(
                ApplyUpdatePathError::UnableToDecrypt
                | ApplyUpdatePathError::PathMismatch
                | ApplyUpdatePathError::MissingCiphertext,
            ),
        ) => Fault::Corrupt,
        _ => Fault::Resync,
    }
}
