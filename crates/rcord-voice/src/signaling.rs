use crate::simulcast::Layer;
use rcord_proto::ids::ChannelId;
use rcord_proto::voice::{constant_time_eq, hmac_sha256, VoiceTokenClaims};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

pub const MAX_CONTROL_BYTES: usize = 512;
pub const SESSION_KEY_BYTES: usize = 16;

const SESSION_CONTEXT: &[u8] = b"rcord.voice.session.v1";
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

#[derive(Clone, PartialEq, Eq)]
pub struct SessionKey(String);

impl SessionKey {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn matches(&self, presented: Option<&str>) -> bool {
        presented.is_some_and(|presented| constant_time_eq(presented.as_bytes(), self.0.as_bytes()))
    }
}

pub struct TokenValidator {
    secret: String,
    admitted: HashMap<String, u64>,
    sessions_issued: u64,
}

impl TokenValidator {
    pub fn new(secret: impl Into<String>) -> Self {
        Self {
            secret: secret.into(),
            admitted: HashMap::new(),
            sessions_issued: 0,
        }
    }

    pub fn verify(&self, token: &str, now_secs: u64) -> Option<VoiceTokenClaims> {
        VoiceTokenClaims::decode_verified(token, &self.secret, now_secs)
    }

    pub fn is_spent(&self, token: &str, now_secs: u64) -> bool {
        self.admitted.get(token).is_some_and(|exp| *exp > now_secs)
    }

    pub fn admit(&mut self, token: &str, now_secs: u64) -> Option<VoiceTokenClaims> {
        self.admitted.retain(|_, exp| *exp > now_secs);
        let claims = VoiceTokenClaims::decode_verified(token, &self.secret, now_secs)?;
        if self.admitted.contains_key(token) {
            return None;
        }
        self.admitted.insert(token.to_string(), claims.exp);
        Some(claims)
    }

    pub fn issue_session_key(&mut self, token: &str, addr: SocketAddr, now_ms: u64) -> SessionKey {
        let counter = self.sessions_issued;
        self.sessions_issued = counter.wrapping_add(1);
        let ip = match addr.ip() {
            IpAddr::V4(ip) => ip.to_ipv6_mapped(),
            IpAddr::V6(ip) => ip,
        };
        let mac = hmac_sha256(
            self.secret.as_bytes(),
            &[
                SESSION_CONTEXT,
                token.as_bytes(),
                &ip.octets(),
                &addr.port().to_be_bytes(),
                &now_ms.to_be_bytes(),
                &counter.to_be_bytes(),
            ],
        );
        let mut key = String::with_capacity(SESSION_KEY_BYTES * 2);
        for byte in mac.iter().take(SESSION_KEY_BYTES) {
            key.push(char::from(HEX_DIGITS[usize::from(byte >> 4)]));
            key.push(char::from(HEX_DIGITS[usize::from(byte & 0x0f)]));
        }
        SessionKey(key)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(tag = "op", rename_all = "UPPERCASE")]
pub enum ControlPacket {
    Join {
        token: String,
    },
    Leave {
        #[serde(default)]
        session: Option<String>,
    },
    Mute {
        #[serde(default)]
        session: Option<String>,
        #[serde(default)]
        mute: Option<bool>,
        #[serde(default)]
        deaf: Option<bool>,
    },
    Ping {
        #[serde(default)]
        session: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "op", rename_all = "UPPERCASE")]
pub enum ControlReply {
    Joined {
        channel_id: ChannelId,
        ssrc: u32,
        peers: usize,
        session: String,
    },
    Left,
    Muted {
        mute: bool,
        deaf: bool,
    },
    Pong {
        now_ms: u64,
        estimate_kbps: u32,
        layer: Layer,
    },
    Error {
        reason: &'static str,
    },
}

pub fn is_control(packet: &[u8]) -> bool {
    packet.first() == Some(&b'{')
}

pub fn decode_control(packet: &[u8]) -> Option<ControlPacket> {
    if packet.len() > MAX_CONTROL_BYTES {
        return None;
    }
    serde_json::from_slice(packet).ok()
}

pub fn encode_reply(reply: &ControlReply) -> Vec<u8> {
    serde_json::to_vec(reply).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::ids::{GuildId, UserId};

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    fn token(exp: u64) -> String {
        VoiceTokenClaims {
            user_id: UserId::from_u64(1),
            guild_id: GuildId::from_u64(2),
            channel_id: ChannelId::from_u64(3),
            exp,
            ssrc: 77,
        }
        .encode_signed(SECRET)
    }

    fn join(token: &str) -> Vec<u8> {
        format!(r#"{{"op":"JOIN","token":"{token}"}}"#).into_bytes()
    }

    fn addr(port: u16) -> SocketAddr {
        SocketAddr::from(([127, 0, 0, 1], port))
    }

    #[test]
    fn decodes_control_packets() {
        assert_eq!(
            decode_control(br#"{"op":"JOIN","token":"abc"}"#),
            Some(ControlPacket::Join {
                token: "abc".into()
            })
        );
        assert_eq!(
            decode_control(br#"{"op":"LEAVE"}"#),
            Some(ControlPacket::Leave { session: None })
        );
        assert_eq!(
            decode_control(br#"{"op":"LEAVE","session":"00ff"}"#),
            Some(ControlPacket::Leave {
                session: Some("00ff".into())
            })
        );
        assert_eq!(
            decode_control(br#"{"op":"MUTE","deaf":true}"#),
            Some(ControlPacket::Mute {
                session: None,
                mute: None,
                deaf: Some(true)
            })
        );
        assert_eq!(
            decode_control(br#"{"op":"MUTE","session":"k","mute":false}"#),
            Some(ControlPacket::Mute {
                session: Some("k".into()),
                mute: Some(false),
                deaf: None
            })
        );
        assert_eq!(
            decode_control(br#"{"op":"PING"}"#),
            Some(ControlPacket::Ping { session: None })
        );
        assert_eq!(
            decode_control(br#"{"op":"PING","session":"k"}"#),
            Some(ControlPacket::Ping {
                session: Some("k".into())
            })
        );
        assert_eq!(decode_control(br#"{"op":"PING","session":7}"#), None);
        assert_eq!(decode_control(br#"{"op":"NOPE"}"#), None);
        assert_eq!(decode_control(b"{"), None);
        assert!(is_control(b"{}"));
        assert!(!is_control(&[0x80, 0x6F]));
        assert!(!is_control(&[]));

        let mut oversized = join(&"a".repeat(MAX_CONTROL_BYTES));
        oversized.truncate(MAX_CONTROL_BYTES + 1);
        assert_eq!(decode_control(&oversized), None);
    }

    #[test]
    fn join_requires_a_valid_unused_token() {
        let mut validator = TokenValidator::new(SECRET);
        let valid = token(2_000);
        assert!(!validator.is_spent(&valid, 1_000));
        let claims = validator.admit(&valid, 1_000).expect("admitted");
        assert_eq!(claims.ssrc, 77);
        assert_eq!(claims.channel_id, ChannelId::from_u64(3));
        assert!(validator.is_spent(&valid, 1_000));
        assert!(validator.admit(&valid, 1_000).is_none());
        assert!(validator.verify(&valid, 1_000).is_some());
        assert!(validator.verify(&valid, 2_000).is_none());
        assert!(!validator.is_spent(&valid, 2_000));

        assert!(validator.admit(&token(500), 1_000).is_none());
        assert!(validator.admit("deadbeef", 1_000).is_none());
        assert!(!validator.is_spent("deadbeef", 1_000));
        let mut other_secret = TokenValidator::new("ffffffffffffffffffffffffffffffff");
        assert!(other_secret.admit(&token(3_000), 1_000).is_none());
    }

    #[test]
    fn session_keys_are_unique_unpredictable_and_compared_exactly() {
        let mut validator = TokenValidator::new(SECRET);
        let valid = token(2_000);
        let first = validator.issue_session_key(&valid, addr(4001), 1_000_000);
        let second = validator.issue_session_key(&valid, addr(4001), 1_000_000);
        let third = validator.issue_session_key(&valid, addr(4002), 1_000_000);
        assert_eq!(first.as_str().len(), SESSION_KEY_BYTES * 2);
        assert!(first
            .as_str()
            .bytes()
            .all(|digit| digit.is_ascii_digit() || (b'a'..=b'f').contains(&digit)));
        assert!(first != second && first != third && second != third);

        let mut same_inputs = TokenValidator::new(SECRET);
        assert!(same_inputs.issue_session_key(&valid, addr(4001), 1_000_000) == first);
        assert!(same_inputs.issue_session_key(&valid, addr(4001), 1_000_001) != second);
        let mut other_secret = TokenValidator::new("ffffffffffffffffffffffffffffffff");
        assert!(other_secret.issue_session_key(&valid, addr(4001), 1_000_000) != first);

        assert!(first.matches(Some(first.as_str())));
        assert!(!first.matches(None));
        assert!(!first.matches(Some("")));
        assert!(!first.matches(Some(second.as_str())));
        assert!(!first.matches(Some(&first.as_str()[1..])));
        let flipped = if first.as_str().ends_with('0') {
            "1"
        } else {
            "0"
        };
        let altered = format!("{}{flipped}", &first.as_str()[..SESSION_KEY_BYTES * 2 - 1]);
        assert_eq!(altered.len(), first.as_str().len());
        assert!(!first.matches(Some(&altered)));
        assert!(!first.matches(Some(&format!("{}0", first.as_str()))));
    }

    #[test]
    fn encodes_replies() {
        let joined = encode_reply(&ControlReply::Joined {
            channel_id: ChannelId::from_u64(3),
            ssrc: 77,
            peers: 2,
            session: "00112233445566778899aabbccddeeff".into(),
        });
        assert_eq!(
            String::from_utf8(joined).unwrap_or_default(),
            r#"{"op":"JOINED","channel_id":"3","ssrc":77,"peers":2,"session":"00112233445566778899aabbccddeeff"}"#
        );
        let pong = encode_reply(&ControlReply::Pong {
            now_ms: 1_234,
            estimate_kbps: 1_000,
            layer: Layer::Low,
        });
        assert_eq!(
            String::from_utf8(pong).unwrap_or_default(),
            r#"{"op":"PONG","now_ms":1234,"estimate_kbps":1000,"layer":"low"}"#
        );
        let error = encode_reply(&ControlReply::Error {
            reason: "invalid_token",
        });
        assert_eq!(
            String::from_utf8(error).unwrap_or_default(),
            r#"{"op":"ERROR","reason":"invalid_token"}"#
        );
        assert_eq!(encode_reply(&ControlReply::Left), br#"{"op":"LEFT"}"#);
    }
}
