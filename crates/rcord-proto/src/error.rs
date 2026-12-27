use serde::{Deserialize, Serialize};

pub const BAD_REQUEST_CODE: i32 = 40000;
pub const UNAUTHORIZED_CODE: i32 = 40001;
pub const FORBIDDEN_CODE: i32 = 40003;
pub const NOT_FOUND_CODE: i32 = 40004;
pub const PAYLOAD_TOO_LARGE_CODE: i32 = 40013;
pub const RATE_LIMITED_CODE: i32 = 40029;
pub const VOICE_ENCRYPTION_REQUIRED_CODE: i32 = 40162;
pub const VOICE_ENCRYPTION_REQUIRED: &str =
    "this call is encrypted and this device cannot encrypt its sound and image";
pub const VOICE_ENCRYPTED_FULL_CODE: i32 = 40163;
pub const VOICE_ENCRYPTED_FULL: &str = "an encrypted call holds 64 people at most";
pub const REMINDER_NOTE_ON_A_SECRET_CODE: i32 = 40164;
pub const REMINDER_NOTE_ON_A_SECRET: &str =
    "a reminder set in an encrypted conversation holds no note: the server could read it";
pub const VOICE_MEMBER_AWAY_CODE: i32 = 40165;
pub const VOICE_MEMBER_AWAY: &str =
    "this member is away from the voice channel for now: move them once they are back";
pub const VOICE_ENTRY_ENDED_CODE: i32 = 40166;
pub const VOICE_ENTRY_ENDED: &str =
    "this entry ended before it was confirmed: ask for the voice channel again";
pub const VOICE_SEAT_ENDED_CODE: i32 = 40159;
pub const VOICE_SEAT_ENDED: &str =
    "this voice seat was ended or taken by another device: only a new entry opens another one";
pub const INTERNAL_CODE: i32 = 50000;
pub const UNAVAILABLE_CODE: i32 = 50003;
pub const VOICE_RIGHTS_UNREADABLE_CODE: i32 = 50005;
pub const VOICE_RIGHTS_UNREADABLE: &str =
    "the voice rights cannot be read right now, nothing was refused: retry in a few seconds";

#[derive(Debug, Clone, thiserror::Error, Serialize, Deserialize)]
#[error("{code}: {message}")]
pub struct ProtoError {
    pub code: i32,
    pub message: String,
}

impl ProtoError {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub fn unauthorized() -> Self {
        Self::new(UNAUTHORIZED_CODE, "unauthorized")
    }

    pub fn forbidden() -> Self {
        Self::new(FORBIDDEN_CODE, "missing permission")
    }

    pub fn not_found() -> Self {
        Self::new(NOT_FOUND_CODE, "unknown resource")
    }

    pub fn rate_limited() -> Self {
        Self::new(RATE_LIMITED_CODE, "rate limited")
    }
}
