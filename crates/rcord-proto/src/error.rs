use serde::{Deserialize, Serialize};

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
        Self::new(40001, "unauthorized")
    }

    pub fn forbidden() -> Self {
        Self::new(40003, "missing permission")
    }

    pub fn not_found() -> Self {
        Self::new(40004, "unknown resource")
    }

    pub fn rate_limited() -> Self {
        Self::new(40029, "rate limited")
    }
}
