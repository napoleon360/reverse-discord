//! Discord-style snowflake identifiers (timestamp + worker + sequence).

use serde::{Deserialize, Serialize};
use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

/// Custom epoch: 2026-01-01T00:00:00Z in milliseconds.
pub const RCORD_EPOCH_MS: u64 = 1_767_225_600_000;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(transparent)]
pub struct Snowflake(pub u64);

pub type UserId = Snowflake;
pub type GuildId = Snowflake;
pub type ChannelId = Snowflake;
pub type MessageId = Snowflake;
pub type RoleId = Snowflake;
pub type InviteId = Snowflake;
pub type AttachmentId = Snowflake;
pub type SessionId = Snowflake;

impl Snowflake {
    pub const fn from_u64(value: u64) -> Self {
        Self(value)
    }

    pub const fn as_u64(self) -> u64 {
        self.0
    }

    pub fn timestamp_ms(self) -> u64 {
        (self.0 >> 22) + RCORD_EPOCH_MS
    }
}

impl fmt::Display for Snowflake {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl FromStr for Snowflake {
    type Err = std::num::ParseIntError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(Self)
    }
}

/// Process-local generator. One instance per process is enough for a Pi.
pub struct SnowflakeGenerator {
    worker_id: u64,
    sequence: u64,
    last_ms: u64,
}

impl SnowflakeGenerator {
    pub fn new(worker_id: u8) -> Self {
        Self {
            worker_id: u64::from(worker_id) & 0x3FF,
            sequence: 0,
            last_ms: 0,
        }
    }

    pub fn generate(&mut self) -> Snowflake {
        let mut now = now_ms();
        if now == self.last_ms {
            self.sequence = (self.sequence + 1) & 0xFFF;
            if self.sequence == 0 {
                while now <= self.last_ms {
                    now = now_ms();
                }
            }
        } else {
            self.sequence = 0;
            self.last_ms = now;
        }
        let ts = now.saturating_sub(RCORD_EPOCH_MS);
        Snowflake((ts << 22) | (self.worker_id << 12) | self.sequence)
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_monotonic_ids() {
        let mut gen = SnowflakeGenerator::new(1);
        let a = gen.generate();
        let b = gen.generate();
        assert!(b.as_u64() >= a.as_u64());
    }
}
