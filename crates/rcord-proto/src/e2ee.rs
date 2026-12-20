use crate::e2ee_devices::{validated_device_keys, DeviceKeyEntry, DeviceKeysIssue};
use crate::ids::{ChannelId, UserId};
use serde::{Deserialize, Serialize};

pub const E2EE_KEY_UPDATE: &str = "E2EE_KEY_UPDATE";
pub const E2EE_PLAINTEXT_REFUSED_CODE: i32 = 40037;
pub const E2EE_KEY_CODE: i32 = 40038;
pub const E2EE_PLAINTEXT_REFUSED: &str =
    "a secret conversation only accepts end-to-end encrypted messages and files";
pub const E2EE_CIPHERTEXT_OUTSIDE: &str =
    "encrypted payloads are only accepted in secret conversations";
pub const E2EE_KEY_MISSING: &str = "both participants must publish an end-to-end key first";
pub const E2EE_STALE_KEY: &str = "sender_key_id does not match the published key";
pub const E2EE_NO_CALLS: &str = "secret conversations have no calls";
pub const E2EE_KEY_TYPE: &str = "EC";
pub const E2EE_CURVE: &str = "P-256";
pub const E2EE_COORDINATE_BYTES: usize = 32;
pub const E2EE_NONCE_BYTES: usize = 12;
pub const E2EE_TAG_BYTES: usize = 16;
pub const E2EE_CIPHERTEXT_MAX_CHARS: usize = 65_536;
pub const E2EE_KEY_ID_CHARS: usize = 16;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicKeyJwk {
    pub kty: String,
    pub crv: String,
    pub x: String,
    pub y: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct E2eeKey {
    pub user_id: UserId,
    pub public_key_jwk: PublicKeyJwk,
    pub key_id: String,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key_jwk: Option<PublicKeyJwk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signing_key_id: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PublishKeyRequest {
    pub public_key_jwk: serde_json::Value,
    #[serde(default)]
    pub signing_key_jwk: Option<serde_json::Value>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncryptedPayload {
    pub ciphertext: String,
    pub nonce: String,
    pub sender_key_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub v: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender_device_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<DeviceKeyEntry>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenSecretRequest {
    pub recipient_id: UserId,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct E2eeKeyUpdateEvent {
    pub user_id: UserId,
    pub key_id: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dm_ids: Vec<ChannelId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyIssue {
    NotObject,
    PrivateMember,
    UnknownMember(String),
    WrongType,
    WrongCurve,
    BadCoordinate,
}

impl KeyIssue {
    pub fn message(&self) -> String {
        match self {
            Self::NotObject => "public_key_jwk must be a JSON object".into(),
            Self::PrivateMember => "public_key_jwk must never contain the private member d".into(),
            Self::UnknownMember(name) => format!("public_key_jwk has an unexpected member {name}"),
            Self::WrongType => "public_key_jwk must be an EC key".into(),
            Self::WrongCurve => "public_key_jwk must use the P-256 curve".into(),
            Self::BadCoordinate => {
                "public_key_jwk coordinates must be 32 bytes in base64url".into()
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayloadIssue {
    Ciphertext,
    Nonce,
    KeyId,
    Devices(DeviceKeysIssue),
}

impl PayloadIssue {
    pub fn message(self) -> &'static str {
        match self {
            Self::Ciphertext => "ciphertext must be base64url and carry its authentication tag",
            Self::Nonce => "nonce must be 12 bytes in base64url",
            Self::KeyId => "sender_key_id must be 16 lowercase hexadecimal characters",
            Self::Devices(issue) => issue.message(),
        }
    }
}

fn base64url_value(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some(u32::from(byte - b'A')),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

pub fn decode_base64url(text: &str) -> Option<Vec<u8>> {
    let bytes = text.as_bytes();
    if bytes.len() % 4 == 1 {
        return None;
    }
    let mut decoded = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        let mut buffer = 0u32;
        for (index, byte) in chunk.iter().enumerate() {
            buffer |= base64url_value(*byte)? << (18 - 6 * index);
        }
        let produced = chunk.len() - 1;
        let mask = match produced {
            1 => 0xffff,
            2 => 0xff,
            _ => 0,
        };
        if buffer & mask != 0 {
            return None;
        }
        decoded.extend_from_slice(&buffer.to_be_bytes()[1..=produced]);
    }
    Some(decoded)
}

pub fn encode_base64url(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut buffer = 0u32;
        for (index, byte) in chunk.iter().enumerate() {
            buffer |= u32::from(*byte) << (16 - 8 * index);
        }
        for index in 0..=chunk.len() {
            let sextet = (buffer >> (18 - 6 * index)) & 0x3f;
            encoded.push(char::from(ALPHABET[sextet as usize]));
        }
    }
    encoded
}

fn coordinate(value: Option<&serde_json::Value>) -> Result<String, KeyIssue> {
    let text = value
        .and_then(serde_json::Value::as_str)
        .ok_or(KeyIssue::BadCoordinate)?;
    match decode_base64url(text) {
        Some(bytes) if bytes.len() == E2EE_COORDINATE_BYTES => Ok(text.to_string()),
        _ => Err(KeyIssue::BadCoordinate),
    }
}

pub fn validated_public_jwk(value: &serde_json::Value) -> Result<PublicKeyJwk, KeyIssue> {
    let object = value.as_object().ok_or(KeyIssue::NotObject)?;
    if object.contains_key("d") {
        return Err(KeyIssue::PrivateMember);
    }
    if let Some(name) = object
        .keys()
        .find(|name| !matches!(name.as_str(), "kty" | "crv" | "x" | "y" | "ext" | "key_ops"))
    {
        return Err(KeyIssue::UnknownMember(name.clone()));
    }
    if object.get("kty").and_then(serde_json::Value::as_str) != Some(E2EE_KEY_TYPE) {
        return Err(KeyIssue::WrongType);
    }
    if object.get("crv").and_then(serde_json::Value::as_str) != Some(E2EE_CURVE) {
        return Err(KeyIssue::WrongCurve);
    }
    Ok(PublicKeyJwk {
        kty: E2EE_KEY_TYPE.into(),
        crv: E2EE_CURVE.into(),
        x: coordinate(object.get("x"))?,
        y: coordinate(object.get("y"))?,
    })
}

pub fn raw_point(jwk: &PublicKeyJwk) -> Option<Vec<u8>> {
    let x = decode_base64url(&jwk.x)?;
    let y = decode_base64url(&jwk.y)?;
    if x.len() != E2EE_COORDINATE_BYTES || y.len() != E2EE_COORDINATE_BYTES {
        return None;
    }
    let mut point = Vec::with_capacity(1 + 2 * E2EE_COORDINATE_BYTES);
    point.push(0x04);
    point.extend_from_slice(&x);
    point.extend_from_slice(&y);
    Some(point)
}

pub fn is_key_id(candidate: &str) -> bool {
    candidate.len() == E2EE_KEY_ID_CHARS
        && candidate
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

pub fn validated_payload(payload: &EncryptedPayload) -> Result<(), PayloadIssue> {
    if payload.ciphertext.len() > E2EE_CIPHERTEXT_MAX_CHARS {
        return Err(PayloadIssue::Ciphertext);
    }
    match decode_base64url(&payload.ciphertext) {
        Some(bytes) if bytes.len() > E2EE_TAG_BYTES => {}
        _ => return Err(PayloadIssue::Ciphertext),
    }
    match decode_base64url(&payload.nonce) {
        Some(bytes) if bytes.len() == E2EE_NONCE_BYTES => {}
        _ => return Err(PayloadIssue::Nonce),
    }
    if !is_key_id(&payload.sender_key_id) {
        return Err(PayloadIssue::KeyId);
    }
    validated_device_keys(
        payload.v,
        payload.sender_device_id.as_deref(),
        payload.keys.as_deref(),
    )
    .map_err(PayloadIssue::Devices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const X: &str = "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU";
    const Y: &str = "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0";

    #[test]
    fn base64url_round_trips_every_length_and_refuses_padding_and_noise() {
        for length in 0..40 {
            let bytes: Vec<u8> = (0..length).map(|index| (index * 37 + 11) as u8).collect();
            let encoded = encode_base64url(&bytes);
            assert!(!encoded.contains('='));
            assert_eq!(decode_base64url(&encoded), Some(bytes), "{length}");
        }
        assert_eq!(decode_base64url("A"), None);
        assert_eq!(decode_base64url("AB=="), None);
        assert_eq!(decode_base64url("A+/B"), None);
        assert_eq!(decode_base64url("AA"), Some(vec![0]));
        assert_eq!(decode_base64url("AB"), None);
    }

    #[test]
    fn a_web_crypto_public_key_is_accepted_and_made_canonical() {
        let exported =
            json!({ "kty": "EC", "crv": "P-256", "x": X, "y": Y, "ext": true, "key_ops": [] });
        let jwk = validated_public_jwk(&exported).expect("public key");
        assert_eq!(
            serde_json::to_value(&jwk).expect("json"),
            json!({ "kty": "EC", "crv": "P-256", "x": X, "y": Y })
        );
        let point = raw_point(&jwk).expect("raw point");
        assert_eq!(point.len(), 65);
        assert_eq!(point[0], 4);
    }

    #[test]
    fn private_or_foreign_keys_are_refused() {
        let private = json!({ "kty": "EC", "crv": "P-256", "x": X, "y": Y, "d": X });
        assert_eq!(validated_public_jwk(&private), Err(KeyIssue::PrivateMember));
        let rsa = json!({ "kty": "RSA", "crv": "P-256", "x": X, "y": Y });
        assert_eq!(validated_public_jwk(&rsa), Err(KeyIssue::WrongType));
        let curve = json!({ "kty": "EC", "crv": "P-384", "x": X, "y": Y });
        assert_eq!(validated_public_jwk(&curve), Err(KeyIssue::WrongCurve));
        let short = json!({ "kty": "EC", "crv": "P-256", "x": "AAAA", "y": Y });
        assert_eq!(validated_public_jwk(&short), Err(KeyIssue::BadCoordinate));
        let extra = json!({ "kty": "EC", "crv": "P-256", "x": X, "y": Y, "kid": "a" });
        assert_eq!(
            validated_public_jwk(&extra),
            Err(KeyIssue::UnknownMember("kid".into()))
        );
        assert_eq!(validated_public_jwk(&json!("EC")), Err(KeyIssue::NotObject));
        assert!(KeyIssue::PrivateMember.message().contains('d'));
    }

    #[test]
    fn encrypted_payloads_are_checked_without_being_read() {
        let valid = EncryptedPayload {
            ciphertext: encode_base64url(&[7u8; 40]),
            nonce: encode_base64url(&[1u8; 12]),
            sender_key_id: "0123456789abcdef".into(),
            ..EncryptedPayload::default()
        };
        assert_eq!(validated_payload(&valid), Ok(()));
        let tagless = EncryptedPayload {
            ciphertext: encode_base64url(&[7u8; 16]),
            ..valid.clone()
        };
        assert_eq!(validated_payload(&tagless), Err(PayloadIssue::Ciphertext));
        let huge = EncryptedPayload {
            ciphertext: "A".repeat(E2EE_CIPHERTEXT_MAX_CHARS + 4),
            ..valid.clone()
        };
        assert_eq!(validated_payload(&huge), Err(PayloadIssue::Ciphertext));
        let nonce = EncryptedPayload {
            nonce: encode_base64url(&[1u8; 16]),
            ..valid.clone()
        };
        assert_eq!(validated_payload(&nonce), Err(PayloadIssue::Nonce));
        let key = EncryptedPayload {
            sender_key_id: "0123456789ABCDEF".into(),
            ..valid
        };
        assert_eq!(validated_payload(&key), Err(PayloadIssue::KeyId));
    }

    fn worst_case_content() -> String {
        let file = |index: u64| {
            format!(
                "{{\"id\":\"{}\",\"key\":\"{}\",\"iv\":\"{}\",\"name\":\"{}\",\"type\":\"{}\",\"size\":1099511627776,\"digest\":\"{}\",\"spoiler\":true,\"format\":2,\"fid\":\"{}\",\"chunk\":4194304}}",
                18_446_744_073_709_551_000u64 + index,
                encode_base64url(&[0u8; 32]),
                encode_base64url(&[0u8; 12]),
                "\\ud800".repeat(120),
                "\\u0001".repeat(100),
                encode_base64url(&[0u8; 32]),
                encode_base64url(&[0u8; 16]),
            )
        };
        let files: Vec<String> = (0..10).map(file).collect();
        format!(
            "{{\"v\":3,\"text\":\"{}\",\"files\":[{}],\"id\":\"{}\",\"sent_at\":99999999999999}}",
            "\\u0001".repeat(4_000),
            files.join(","),
            encode_base64url(&[0u8; 16]),
        )
    }

    #[test]
    fn the_largest_version_3_message_fits_with_ten_recipient_devices() {
        use crate::e2ee_devices::{
            E2EE_DEVICE_KEYS_MAX, E2EE_PREKEY_HEADER_BYTES, E2EE_WRAPPED_KEY_BYTES,
        };
        let content = worst_case_content();
        assert!(content.len() > 39_000, "{}", content.len());
        let sealed = vec![9u8; content.len() + E2EE_TAG_BYTES];
        let ciphertext = encode_base64url(&sealed);
        assert!(
            ciphertext.len() <= E2EE_CIPHERTEXT_MAX_CHARS,
            "{}",
            ciphertext.len()
        );
        assert!(
            ciphertext.len() > 32_768,
            "the former limit did not hold: {}",
            ciphertext.len()
        );
        let sender = "0123456789abcdef";
        let keys: Vec<DeviceKeyEntry> = (0..E2EE_DEVICE_KEYS_MAX as u64)
            .map(|index| {
                let device = format!("{index:016x}");
                let mut header = vec![3u8, 1];
                header.extend_from_slice(&[0x01, 0x23, 0x45, 0x67, 0x89, 0xab, 0xcd, 0xef]);
                header.extend_from_slice(&index.to_be_bytes());
                let mut point = vec![4u8];
                point.extend_from_slice(&[7u8; 64]);
                header.extend_from_slice(&point);
                header.extend_from_slice(&1u32.to_be_bytes());
                header.extend_from_slice(&2u32.to_be_bytes());
                header.extend_from_slice(&point);
                header.extend_from_slice(&3u32.to_be_bytes());
                header.extend_from_slice(&4u32.to_be_bytes());
                assert_eq!(header.len(), E2EE_PREKEY_HEADER_BYTES);
                DeviceKeyEntry {
                    device_id: device,
                    header: encode_base64url(&header),
                    key: encode_base64url(&[1u8; E2EE_WRAPPED_KEY_BYTES]),
                }
            })
            .collect();
        let payload = EncryptedPayload {
            ciphertext,
            nonce: encode_base64url(&[1u8; 12]),
            sender_key_id: sender.into(),
            v: Some(3),
            sender_device_id: Some(sender.into()),
            keys: Some(keys),
        };
        assert_eq!(validated_payload(&payload), Ok(()));
        let body = serde_json::to_string(&payload).expect("json");
        assert!(
            body.len() < E2EE_CIPHERTEXT_MAX_CHARS + 4_096,
            "{}",
            body.len()
        );
    }
}
