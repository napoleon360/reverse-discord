use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};

use crate::ids::{ChannelId, UserId};

pub const VOICE_MLS_EXTERNAL_SENDER: &str = "VOICE_MLS_EXTERNAL_SENDER";
pub const VOICE_MLS_CREATE: &str = "VOICE_MLS_CREATE";
pub const VOICE_MLS_PROPOSALS: &str = "VOICE_MLS_PROPOSALS";
pub const VOICE_MLS_COMMIT: &str = "VOICE_MLS_COMMIT";
pub const VOICE_MLS_WELCOME: &str = "VOICE_MLS_WELCOME";
pub const VOICE_MLS_REJECTED: &str = "VOICE_MLS_REJECTED";
pub const VOICE_MLS_RESET: &str = "VOICE_MLS_RESET";

pub const VOICE_MLS_EVENTS: [&str; 7] = [
    VOICE_MLS_EXTERNAL_SENDER,
    VOICE_MLS_CREATE,
    VOICE_MLS_PROPOSALS,
    VOICE_MLS_COMMIT,
    VOICE_MLS_WELCOME,
    VOICE_MLS_REJECTED,
    VOICE_MLS_RESET,
];

pub const MLS_KEY_PACKAGE_MAX_BYTES: usize = 2_048;
pub const MLS_COMMIT_MAX_BYTES: usize = 12_288;
pub const MLS_WELCOME_MAX_BYTES: usize = 32_768;
pub const MLS_GROUP_INFO_MAX_BYTES: usize = 4_096;
pub const MLS_RATCHET_TREE_MAX_BYTES: usize = 4_096;
pub const MLS_GROUP_ID_BYTES: usize = 16;
pub const MLS_SERVER_IDENTITY: &str = "rcord-voice-ds";
pub const MLS_CIPHERSUITE: u16 = 1;

pub fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn decode_bounded(value: &str, max: usize) -> Option<Vec<u8>> {
    if value.is_empty() || value.len() > max.div_ceil(3) * 4 {
        return None;
    }
    let bytes = STANDARD.decode(value).ok()?;
    (!bytes.is_empty() && bytes.len() <= max).then_some(bytes)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceMlsKeyPackageRequest {
    pub key_package: String,
}

impl VoiceMlsKeyPackageRequest {
    pub fn decoded(&self) -> Option<Vec<u8>> {
        decode_bounded(&self.key_package, MLS_KEY_PACKAGE_MAX_BYTES)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceMlsCommitRequest {
    pub epoch: u64,
    pub commit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub welcome: Option<String>,
}

pub struct DecodedCommit {
    pub commit: Vec<u8>,
    pub welcome: Option<Vec<u8>>,
}

impl VoiceMlsCommitRequest {
    pub fn decoded(&self) -> Option<DecodedCommit> {
        let commit = decode_bounded(&self.commit, MLS_COMMIT_MAX_BYTES)?;
        let welcome = match &self.welcome {
            Some(welcome) => Some(decode_bounded(welcome, MLS_WELCOME_MAX_BYTES)?),
            None => None,
        };
        Some(DecodedCommit { commit, welcome })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceMlsGroupInfoRequest {
    pub group_id: String,
    pub group_info: String,
    pub ratchet_tree: String,
}

pub struct DecodedGroupInfo {
    pub group_id: Vec<u8>,
    pub group_info: Vec<u8>,
    pub ratchet_tree: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VoiceMlsFailureRequest {
    pub group_id: String,
    pub epoch: u64,
}

impl VoiceMlsFailureRequest {
    pub fn decoded(&self) -> Option<Vec<u8>> {
        decode_bounded(&self.group_id, MLS_GROUP_ID_BYTES)
            .filter(|group_id| group_id.len() == MLS_GROUP_ID_BYTES)
    }
}

impl VoiceMlsGroupInfoRequest {
    pub fn decoded(&self) -> Option<DecodedGroupInfo> {
        let group_id = decode_bounded(&self.group_id, MLS_GROUP_ID_BYTES)?;
        if group_id.len() != MLS_GROUP_ID_BYTES {
            return None;
        }
        Some(DecodedGroupInfo {
            group_id,
            group_info: decode_bounded(&self.group_info, MLS_GROUP_INFO_MAX_BYTES)?,
            ratchet_tree: decode_bounded(&self.ratchet_tree, MLS_RATCHET_TREE_MAX_BYTES)?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMlsExternalSender {
    pub channel_id: ChannelId,
    pub to: String,
    pub signature_key: String,
    pub identity: String,
    pub ciphersuite: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMlsCreate {
    pub channel_id: ChannelId,
    pub to: String,
    pub group_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMlsProposals {
    pub channel_id: ChannelId,
    pub to: String,
    pub group_id: String,
    pub epoch: u64,
    pub proposals: Vec<String>,
    pub committer: UserId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMlsCommit {
    pub channel_id: ChannelId,
    pub to: String,
    pub group_id: String,
    pub epoch: u64,
    pub commit: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMlsWelcome {
    pub channel_id: ChannelId,
    pub to: String,
    pub group_id: String,
    pub epoch: u64,
    pub welcome: String,
    pub confirmation_tag: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMlsRejected {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channel_id: Option<ChannelId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    pub op: u8,
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_epoch: Option<u64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceMlsReset {
    pub channel_id: ChannelId,
    pub to: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opaque_fields_are_bounded_after_and_before_decoding() {
        let exact = encode(&[7_u8; MLS_KEY_PACKAGE_MAX_BYTES]);
        assert_eq!(
            decode_bounded(&exact, MLS_KEY_PACKAGE_MAX_BYTES).map(|bytes| bytes.len()),
            Some(MLS_KEY_PACKAGE_MAX_BYTES)
        );
        let over = encode(&[7_u8; MLS_KEY_PACKAGE_MAX_BYTES + 1]);
        assert_eq!(decode_bounded(&over, MLS_KEY_PACKAGE_MAX_BYTES), None);
        assert_eq!(decode_bounded("", MLS_KEY_PACKAGE_MAX_BYTES), None);
        assert_eq!(
            decode_bounded("not base64 !", MLS_KEY_PACKAGE_MAX_BYTES),
            None
        );
        assert_eq!(
            decode_bounded(&"A".repeat(4_000), MLS_KEY_PACKAGE_MAX_BYTES),
            None
        );
    }

    #[test]
    fn requests_refuse_unknown_fields_and_wrong_group_ids() {
        let parsed: Result<VoiceMlsKeyPackageRequest, _> =
            serde_json::from_value(serde_json::json!({ "key_package": "AAAA", "extra": 1 }));
        assert!(parsed.is_err());
        let info = VoiceMlsGroupInfoRequest {
            group_id: encode(&[1_u8; 15]),
            group_info: encode(b"info"),
            ratchet_tree: encode(b"tree"),
        };
        assert!(info.decoded().is_none());
        let info = VoiceMlsGroupInfoRequest {
            group_id: encode(&[1_u8; MLS_GROUP_ID_BYTES]),
            ..info
        };
        assert!(info.decoded().is_some());
        let commit = VoiceMlsCommitRequest {
            epoch: 3,
            commit: encode(b"commit"),
            welcome: Some(encode(&vec![0_u8; MLS_WELCOME_MAX_BYTES + 1])),
        };
        assert!(commit.decoded().is_none());
        let wire = serde_json::to_value(VoiceMlsCommitRequest {
            welcome: None,
            ..commit
        })
        .expect("json");
        assert!(wire.get("welcome").is_none());
    }

    #[test]
    fn failure_reports_carry_a_whole_group_id_and_nothing_else() {
        let parse = |value: serde_json::Value| {
            serde_json::from_value::<VoiceMlsFailureRequest>(value)
                .ok()
                .and_then(|request| request.decoded())
        };
        let group_id = encode(&[5_u8; MLS_GROUP_ID_BYTES]);
        assert_eq!(
            parse(serde_json::json!({ "group_id": group_id, "epoch": 4 })),
            Some(vec![5_u8; MLS_GROUP_ID_BYTES])
        );
        assert_eq!(
            parse(serde_json::json!({ "group_id": encode(&[5_u8; 15]), "epoch": 4 })),
            None
        );
        assert_eq!(
            parse(serde_json::json!({ "group_id": encode(&[5_u8; 17]), "epoch": 4 })),
            None
        );
        assert_eq!(
            parse(serde_json::json!({ "group_id": group_id, "epoch": 4, "commit": "AAAA" })),
            None
        );
        assert_eq!(parse(serde_json::json!({ "group_id": group_id })), None);
        assert_eq!(
            parse(serde_json::json!({ "group_id": group_id, "epoch": -1 })),
            None
        );
    }

    #[test]
    fn the_largest_commit_frame_fits_the_gateway_frame() {
        let commit = VoiceMlsCommitRequest {
            epoch: u64::from(u32::MAX),
            commit: encode(&vec![0_u8; MLS_COMMIT_MAX_BYTES]),
            welcome: Some(encode(&vec![0_u8; MLS_WELCOME_MAX_BYTES])),
        };
        let frame = serde_json::json!({ "op": 18, "d": commit });
        assert!(serde_json::to_vec(&frame).expect("json").len() < 64 * 1024);
    }
}
