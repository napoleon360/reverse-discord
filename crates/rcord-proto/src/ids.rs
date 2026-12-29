use serde::de::{self, Unexpected, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::str::FromStr;
use std::time::{SystemTime, UNIX_EPOCH};

pub const RCORD_EPOCH_MS: u64 = 1_767_225_600_000;

const DECIMAL_DIGITS_MAX: usize = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Snowflake(pub u64);

pub type UserId = Snowflake;
pub type GuildId = Snowflake;
pub type ChannelId = Snowflake;
pub type MessageId = Snowflake;
pub type RoleId = Snowflake;
pub type InviteId = Snowflake;
pub type AttachmentId = Snowflake;
pub type SessionId = Snowflake;
pub type ThreadId = Snowflake;
pub type GuildEventId = Snowflake;
pub type ApplicationId = Snowflake;
pub type WebhookId = Snowflake;
pub type CommandId = Snowflake;
pub type InteractionId = Snowflake;
pub type AutomationId = Snowflake;
pub type ModalId = Snowflake;
pub type ConnectionId = Snowflake;

pub const UNSEEN_CHANNEL: ChannelId = Snowflake(0);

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

    pub fn parse_decimal(raw: &str) -> Option<Self> {
        let digits_only = !raw.is_empty()
            && raw.len() <= DECIMAL_DIGITS_MAX
            && raw.bytes().all(|byte| byte.is_ascii_digit());
        if digits_only {
            raw.parse().ok().map(Self)
        } else {
            None
        }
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

impl Serialize for Snowflake {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

struct SnowflakeVisitor;

impl Visitor<'_> for SnowflakeVisitor {
    type Value = Snowflake;

    fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("a snowflake written as a decimal string or as an unsigned integer")
    }

    fn visit_u64<E: de::Error>(self, value: u64) -> Result<Self::Value, E> {
        Ok(Snowflake(value))
    }

    fn visit_i64<E: de::Error>(self, value: i64) -> Result<Self::Value, E> {
        u64::try_from(value)
            .map(Snowflake)
            .map_err(|_| E::invalid_value(Unexpected::Signed(value), &self))
    }

    fn visit_str<E: de::Error>(self, value: &str) -> Result<Self::Value, E> {
        Snowflake::parse_decimal(value)
            .ok_or_else(|| E::invalid_value(Unexpected::Str(value), &self))
    }
}

impl<'de> Deserialize<'de> for Snowflake {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(SnowflakeVisitor)
    }
}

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
    use serde_json::json;

    #[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Envelope {
        id: Snowflake,
        #[serde(default)]
        parent_id: Option<Snowflake>,
        #[serde(default)]
        member_ids: Vec<Snowflake>,
    }

    #[test]
    fn generates_monotonic_ids() {
        let mut gen = SnowflakeGenerator::new(1);
        let a = gen.generate();
        let b = gen.generate();
        assert!(b.as_u64() >= a.as_u64());
    }

    #[test]
    fn serializes_as_a_decimal_string_even_beyond_the_javascript_safe_range() {
        let beyond_safe_integers = Snowflake::from_u64(9_007_199_254_740_993);
        assert_eq!(
            serde_json::to_string(&beyond_safe_integers).expect("snowflake json"),
            "\"9007199254740993\""
        );
        assert_eq!(
            serde_json::to_value(Snowflake::from_u64(u64::MAX)).expect("snowflake json"),
            json!("18446744073709551615")
        );
        let envelope = Envelope {
            id: Snowflake::from_u64(7),
            parent_id: None,
            member_ids: vec![Snowflake::from_u64(8), Snowflake::from_u64(9)],
        };
        assert_eq!(
            serde_json::to_value(&envelope).expect("envelope json"),
            json!({ "id": "7", "parent_id": null, "member_ids": ["8", "9"] })
        );
    }

    #[test]
    fn accepts_strings_and_unsigned_integers_as_input() {
        let from_strings: Envelope = serde_json::from_value(json!({
            "id": "9007199254740993",
            "parent_id": "12",
            "member_ids": ["1", "18446744073709551615"]
        }))
        .expect("string identifiers");
        assert_eq!(from_strings.id, Snowflake::from_u64(9_007_199_254_740_993));
        assert_eq!(from_strings.parent_id, Some(Snowflake::from_u64(12)));
        assert_eq!(
            from_strings.member_ids,
            [Snowflake::from_u64(1), Snowflake::from_u64(u64::MAX)]
        );

        let from_numbers: Envelope =
            serde_json::from_value(json!({ "id": 42, "parent_id": null, "member_ids": [1, 2] }))
                .expect("numeric identifiers");
        assert_eq!(from_numbers.id, Snowflake::from_u64(42));
        assert_eq!(from_numbers.parent_id, None);
        assert_eq!(
            from_numbers.member_ids,
            [Snowflake::from_u64(1), Snowflake::from_u64(2)]
        );

        let round_trip: Envelope =
            serde_json::from_str(&serde_json::to_string(&from_strings).expect("json"))
                .expect("round trip");
        assert_eq!(round_trip, from_strings);
    }

    #[test]
    fn rejects_everything_that_is_not_a_plain_unsigned_decimal() {
        for invalid in [
            json!(""),
            json!("abc"),
            json!("12a"),
            json!("+12"),
            json!("-1"),
            json!(" 12"),
            json!("1.5"),
            json!("0x10"),
            json!("18446744073709551616"),
            json!("000000000000000000001"),
            json!(-1),
            json!(1.5),
            json!(true),
            json!(null),
            json!([1]),
            json!({ "id": 1 }),
        ] {
            assert!(
                serde_json::from_value::<Snowflake>(invalid.clone()).is_err(),
                "{invalid}"
            );
        }
        assert_eq!(Snowflake::parse_decimal("0"), Some(Snowflake::from_u64(0)));
        assert_eq!(
            Snowflake::parse_decimal("00000000000000000042"),
            Some(Snowflake::from_u64(42))
        );
        assert_eq!(Snowflake::parse_decimal(""), None);
    }

    #[test]
    fn display_and_parsing_stay_decimal() {
        let id = Snowflake::from_u64(1_234_567_890_123);
        assert_eq!(id.to_string(), "1234567890123");
        assert_eq!("1234567890123".parse::<Snowflake>().ok(), Some(id));
        assert!(id.timestamp_ms() >= RCORD_EPOCH_MS);
    }
}
