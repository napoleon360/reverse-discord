use rcord_proto::voice::{constant_time_eq, hmac_sha256, VoiceTokenClaims};
use std::collections::HashMap;

pub const SESSION_KEY_BYTES: usize = 16;

const SESSION_CONTEXT: &[u8] = b"rcord.voice.session.v2";
const HEX_DIGITS: &[u8; 16] = b"0123456789abcdef";

#[derive(Clone, Debug, PartialEq, Eq)]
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

    pub fn issue_session_key(&mut self, token: &str, now_ms: u64) -> SessionKey {
        let counter = self.sessions_issued;
        self.sessions_issued = counter.wrapping_add(1);
        let mac = hmac_sha256(
            self.secret.as_bytes(),
            &[
                SESSION_CONTEXT,
                token.as_bytes(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::ids::{ChannelId, GuildId, UserId};

    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    fn token(exp: u64) -> String {
        VoiceTokenClaims {
            user_id: UserId::from_u64(1),
            guild_id: Some(GuildId::from_u64(2)),
            channel_id: ChannelId::from_u64(3),
            exp,
            ssrc: 77,
        }
        .encode_signed(SECRET)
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
        let first = validator.issue_session_key(&valid, 1_000_000);
        let second = validator.issue_session_key(&valid, 1_000_000);
        let third = validator.issue_session_key(&token(2_001), 1_000_000);
        assert_eq!(first.as_str().len(), SESSION_KEY_BYTES * 2);
        assert!(first
            .as_str()
            .bytes()
            .all(|digit| digit.is_ascii_digit() || (b'a'..=b'f').contains(&digit)));
        assert!(first != second && first != third && second != third);

        let mut same_inputs = TokenValidator::new(SECRET);
        assert!(same_inputs.issue_session_key(&valid, 1_000_000) == first);
        assert!(same_inputs.issue_session_key(&valid, 1_000_001) != second);
        let mut other_secret = TokenValidator::new("ffffffffffffffffffffffffffffffff");
        assert!(other_secret.issue_session_key(&valid, 1_000_000) != first);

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
}
