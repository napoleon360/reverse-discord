mod accusations;
mod client;
mod delivery;
#[cfg(any(test, feature = "forge"))]
pub mod forge;
#[cfg(any(test, feature = "forge"))]
pub mod frames;

#[cfg(test)]
mod recovery;
#[cfg(test)]
mod tests;

use std::time::Duration;

use openmls::prelude::tls_codec::{Deserialize as _, VLBytes};
use openmls::prelude::{
    BasicCredential, Ciphersuite, Credential, CredentialType, KeyPackage, MlsMessageBodyIn,
    MlsMessageIn, ParentNode, ProtocolMessage, ProtocolVersion, PURE_PLAINTEXT_WIRE_FORMAT_POLICY,
};
use openmls::prelude::{MlsGroupJoinConfig, WireFormatPolicy};
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider as _;

pub use client::{Applied, Founded, Holder, SenderKey, Session, Status, Submitted};
pub use delivery::{Delivery, Event, Outgoing, Reason, Room, Submission};

pub const CIPHERSUITE: Ciphersuite = Ciphersuite::MLS_128_DHKEMX25519_AES128GCM_SHA256_Ed25519;
pub const SERVER_IDENTITY: &[u8] = b"rcord-voice-ds";
pub const GROUP_MEMBERS_MAX: usize = 64;
pub const GROUP_ID_BYTES: usize = 16;
pub const COMMIT_TIMEOUT: Duration = Duration::from_secs(5);
pub const COMMIT_SLOW: Duration = Duration::from_millis(1_500);
pub const KEY_PACKAGE_MIN_REMAINING: Duration = Duration::from_secs(30 * 24 * 60 * 60);
pub const KEY_PACKAGE_CLOCK_MARGIN: Duration = Duration::from_secs(30 * 60);
pub const KEY_PACKAGE_CLOCK_TOLERANCE: Duration = Duration::from_secs(365 * 24 * 60 * 60);
pub const KEY_PACKAGE_MAX_VALIDITY: Duration =
    Duration::from_secs((84 * 24 + 1) * 60 * 60 + 2 * KEY_PACKAGE_CLOCK_TOLERANCE.as_secs());
pub const FOUNDING_RETRY: Duration = Duration::from_secs(60);
pub const REPORT_WINDOW: Duration = Duration::from_secs(60);
pub const REPORT_HISTORY: usize = 32;
pub const DEMOTION_REPORTERS: usize = 2;
pub const REPORTER_ACCUSATIONS: usize = 2;
pub const LEAF_NODE_MAX_BYTES: usize = 256;
pub const SENDER_KEY_LABEL: &str = "rcord dave v1";
pub const SENDER_KEY_BYTES: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Fault {
    #[error("the message does not concern this session")]
    Ignored,
    #[error("the group state diverged and the session must start again")]
    Resync,
    #[error("the cryptographic library failed")]
    Library,
    #[error("the commit or welcome cannot be processed and is reported to the server")]
    Corrupt,
}

pub fn identity_of(user: u64) -> [u8; 8] {
    user.to_be_bytes()
}

pub fn user_of(credential: &Credential) -> Option<u64> {
    if credential.credential_type() != CredentialType::Basic {
        return None;
    }
    let bytes: [u8; 8] = credential.serialized_content().try_into().ok()?;
    Some(u64::from_be_bytes(bytes))
}

pub fn server_credential() -> Credential {
    BasicCredential::new(SERVER_IDENTITY.to_vec()).into()
}

pub(crate) fn wire_policy() -> WireFormatPolicy {
    PURE_PLAINTEXT_WIRE_FORMAT_POLICY
}

pub(crate) fn join_config() -> MlsGroupJoinConfig {
    MlsGroupJoinConfig::builder()
        .wire_format_policy(wire_policy())
        .use_ratchet_tree_extension(true)
        .build()
}

pub(crate) fn message(bytes: &[u8]) -> Option<MlsMessageIn> {
    MlsMessageIn::tls_deserialize_exact(bytes).ok()
}

pub(crate) fn protocol(bytes: &[u8]) -> Option<ProtocolMessage> {
    let message = message(bytes)?;
    match message.try_into_protocol_message().ok()? {
        public @ ProtocolMessage::PublicMessage(_) => Some(public),
        ProtocolMessage::PrivateMessage(_) => None,
    }
}

pub(crate) fn key_package(provider: &OpenMlsRustCrypto, bytes: &[u8]) -> Option<KeyPackage> {
    let MlsMessageBodyIn::KeyPackage(incoming) = message(bytes)?.extract() else {
        return None;
    };
    let package = incoming
        .validate(provider.crypto(), ProtocolVersion::Mls10)
        .ok()?;
    (package.ciphersuite() == CIPHERSUITE).then_some(package)
}

pub(crate) fn serialize(value: &impl openmls::prelude::tls_codec::Serialize) -> Option<Vec<u8>> {
    value.tls_serialize_detached().ok()
}

pub(crate) fn covers(node: u32, other: u32) -> bool {
    node.abs_diff(other) < 1 << node.trailing_ones()
}

pub(crate) fn parent_parts(parent: &ParentNode) -> Option<(Vec<u8>, Vec<u32>)> {
    let bytes = serialize(parent)?;
    let mut rest = bytes.as_slice();
    let key = VLBytes::tls_deserialize(&mut rest).ok()?;
    VLBytes::tls_deserialize(&mut rest).ok()?;
    let unmerged = Vec::<u32>::tls_deserialize(&mut rest).ok()?;
    rest.is_empty().then(|| (key.as_slice().to_vec(), unmerged))
}
