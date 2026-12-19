use crate::ids::{ChannelId, Snowflake};
use crate::rest::Attachment;
use serde::{Deserialize, Serialize};

pub const MIB: i64 = 1024 * 1024;
pub const DIRECT_UPLOAD_MAX_BYTES: i64 = 10 * MIB;
pub const UPLOAD_CHUNK_MIN_BYTES: i64 = 2 * MIB;
pub const UPLOAD_CHUNK_MAX_BYTES: i64 = 5 * MIB;
pub const UPLOAD_CEILING_DEFAULT_MB: i64 = 50;
pub const UPLOAD_CEILING_MAX_MB: i64 = 500;
pub const UPLOAD_SESSION_IDLE_SECS: i64 = 7_200;
pub const UPLOAD_SESSION_LIFETIME_SECS: i64 = 86_400;
pub const UPLOAD_CHUNKS_IN_FLIGHT: usize = 3;
pub const UPLOAD_SESSIONS_PER_USER: i64 = 10;
pub const UPLOAD_SHA256_HEX_CHARS: usize = 64;

pub const UPLOAD_SESSION_LIMIT_CODE: i32 = 40148;
pub const UPLOAD_SESSION_LIMIT: &str =
    "you already have 10 uploads in progress: finish or cancel one of them first";
pub const UPLOAD_CHUNK_CONFLICT_CODE: i32 = 40149;
pub const UPLOAD_CHUNK_CONFLICT: &str = "this chunk was already received with a different content";
pub const UPLOAD_DIGEST_MISMATCH_CODE: i32 = 40150;
pub const UPLOAD_DIGEST_MISMATCH: &str =
    "the received file does not match its declared SHA-256: the upload was discarded";
pub const UPLOAD_INCOMPLETE_CODE: i32 = 40151;
pub const UPLOAD_INCOMPLETE: &str = "some chunks of this upload are still missing";
pub const UPLOAD_DISK_FULL: &str =
    "the server disk does not have enough free space for this file right now";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UploadSessionState {
    Open,
    Completing,
    Done,
}

impl UploadSessionState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Completing => "completing",
            Self::Done => "done",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "open" => Some(Self::Open),
            "completing" => Some(Self::Completing),
            "done" => Some(Self::Done),
            _ => None,
        }
    }

    pub const fn reserves_quota(self) -> bool {
        matches!(self, Self::Open | Self::Completing)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreateUploadSession {
    pub filename: String,
    pub total_size: i64,
    pub chunk_size: i64,
    pub sha256: String,
    #[serde(default)]
    pub channel_id: Option<ChannelId>,
    #[serde(default)]
    pub dm_id: Option<ChannelId>,
    #[serde(default)]
    pub encrypted: bool,
    #[serde(default)]
    pub spoiler: bool,
    #[serde(default)]
    pub content_type: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadSession {
    pub id: Snowflake,
    pub filename: String,
    pub content_type: Option<String>,
    pub total_size: i64,
    pub chunk_size: i64,
    pub chunk_count: u32,
    pub sha256: String,
    pub channel_id: Option<ChannelId>,
    pub dm_id: Option<ChannelId>,
    pub encrypted: bool,
    pub spoiler: bool,
    pub received: Vec<u32>,
    pub received_bytes: i64,
    pub state: UploadSessionState,
    pub created_at: i64,
    pub expires_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachment: Option<Attachment>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadChunkReceipt {
    pub index: u32,
    pub received_count: u32,
    pub received_bytes: i64,
    pub expires_at: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadLimits {
    pub max_file_bytes: i64,
    pub ceiling_bytes: i64,
    pub direct_max_bytes: i64,
    pub chunk_min_bytes: i64,
    pub chunk_max_bytes: i64,
    pub allowance_bytes: i64,
    pub storage_quota_bytes: Option<i64>,
    pub storage_remaining_bytes: Option<i64>,
    pub open_sessions: i64,
    pub sessions_max: i64,
}

pub fn chunk_count(total_size: i64, chunk_size: i64) -> Option<u32> {
    if total_size <= 0 || chunk_size <= 0 {
        return None;
    }
    u32::try_from((total_size + chunk_size - 1) / chunk_size).ok()
}

pub fn chunk_len(total_size: i64, chunk_size: i64, index: u32) -> Option<i64> {
    let count = chunk_count(total_size, chunk_size)?;
    if index >= count {
        return None;
    }
    let start = i64::from(index).checked_mul(chunk_size)?;
    Some((total_size - start).min(chunk_size))
}

pub fn chunk_offset(chunk_size: i64, index: u32) -> Option<u64> {
    u64::try_from(i64::from(index).checked_mul(chunk_size)?).ok()
}

pub fn valid_chunk_size(chunk_size: i64) -> bool {
    (UPLOAD_CHUNK_MIN_BYTES..=UPLOAD_CHUNK_MAX_BYTES).contains(&chunk_size)
}

pub fn normalized_sha256(raw: &str) -> Option<String> {
    let lowered = raw.trim().to_ascii_lowercase();
    (lowered.len() == UPLOAD_SHA256_HEX_CHARS
        && lowered.bytes().all(|byte| byte.is_ascii_hexdigit()))
    .then_some(lowered)
}

pub fn ceiling_bytes(megabytes: i64) -> i64 {
    megabytes.clamp(1, UPLOAD_CEILING_MAX_MB) * MIB
}

pub fn parse_ceiling_mb(raw: &str) -> Result<i64, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(UPLOAD_CEILING_DEFAULT_MB);
    }
    match trimmed.parse::<i64>() {
        Ok(value) if (1..=UPLOAD_CEILING_MAX_MB).contains(&value) => Ok(value),
        _ => Err(format!(
            "RCORD_MAX_UPLOAD_MB must be a whole number of MiB between 1 and {UPLOAD_CEILING_MAX_MB}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chunks_cover_the_file_and_the_last_one_holds_the_remainder() {
        assert_eq!(chunk_count(10, 4), Some(3));
        assert_eq!(chunk_count(8, 4), Some(2));
        assert_eq!(chunk_count(0, 4), None);
        assert_eq!(chunk_count(4, 0), None);
        assert_eq!(chunk_len(10, 4, 0), Some(4));
        assert_eq!(chunk_len(10, 4, 2), Some(2));
        assert_eq!(chunk_len(10, 4, 3), None);
        assert_eq!(chunk_offset(4, 2), Some(8));
        let total = 300 * MIB + 17;
        let count = chunk_count(total, UPLOAD_CHUNK_MAX_BYTES).expect("count");
        let sum: i64 = (0..count)
            .map(|index| chunk_len(total, UPLOAD_CHUNK_MAX_BYTES, index).expect("len"))
            .sum();
        assert_eq!(sum, total);
    }

    #[test]
    fn chunk_sizes_stay_between_two_and_five_mebibytes() {
        assert!(!valid_chunk_size(2 * MIB - 1));
        assert!(valid_chunk_size(2 * MIB));
        assert!(valid_chunk_size(4 * MIB));
        assert!(valid_chunk_size(5 * MIB));
        assert!(!valid_chunk_size(5 * MIB + 1));
    }

    #[test]
    fn digests_are_sixty_four_hexadecimal_characters() {
        let digest = "A".repeat(64);
        assert_eq!(normalized_sha256(&digest), Some("a".repeat(64)));
        assert_eq!(normalized_sha256(&"a".repeat(63)), None);
        assert_eq!(normalized_sha256(&"g".repeat(64)), None);
    }

    #[test]
    fn the_host_ceiling_defaults_to_fifty_and_never_exceeds_five_hundred() {
        assert_eq!(parse_ceiling_mb(""), Ok(50));
        assert_eq!(parse_ceiling_mb(" 200 "), Ok(200));
        assert_eq!(parse_ceiling_mb("500"), Ok(500));
        assert!(parse_ceiling_mb("501").is_err());
        assert!(parse_ceiling_mb("0").is_err());
        assert!(parse_ceiling_mb("1.5").is_err());
        assert_eq!(ceiling_bytes(50), 52_428_800);
        assert_eq!(ceiling_bytes(9_000), 500 * MIB);
    }

    #[test]
    fn sessions_reserve_quota_until_they_are_done() {
        for state in [UploadSessionState::Open, UploadSessionState::Completing] {
            assert!(state.reserves_quota());
            assert_eq!(UploadSessionState::parse(state.as_str()), Some(state));
        }
        assert!(!UploadSessionState::Done.reserves_quota());
        assert_eq!(UploadSessionState::parse("other"), None);
    }
}
