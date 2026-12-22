use crate::e2ee::{decode_base64url, is_key_id, validated_public_jwk, PublicKeyJwk};
use crate::ids::{ChannelId, UserId};
use serde::{Deserialize, Serialize};

pub const E2EE_DEVICES_UPDATE: &str = "E2EE_DEVICES_UPDATE";
pub const E2EE_PREKEYS_LOW: &str = "E2EE_PREKEYS_LOW";
pub const E2EE_DEVICE_CODE: i32 = 40152;
pub const E2EE_DEVICE_LIST_KIND: &str = "rcord-e2ee-devices";
pub const E2EE_PROTOCOL_VERSION: u8 = 3;
pub const E2EE_DEVICES_MAX: usize = 5;
pub const E2EE_DEVICE_KEYS_MAX: usize = 10;
pub const E2EE_DEVICE_LIST_MAX_BYTES: usize = 6_144;
pub const E2EE_SIGNATURE_BYTES: usize = 64;
pub const E2EE_PREKEY_ID_MAX: u32 = 2_147_483_647;
pub const E2EE_ONE_TIME_UPLOAD_MAX: usize = 50;
pub const E2EE_ONE_TIME_STOCK_MAX: u32 = 100;
pub const E2EE_PREKEYS_LOW_MARK: u32 = 10;
pub const E2EE_HEADER_BYTES: usize = 91;
pub const E2EE_PREKEY_HEADER_BYTES: usize = 164;
pub const E2EE_WRAPPED_KEY_BYTES: usize = 48;
pub const E2EE_UNKNOWN_DEVICE: &str = "sender_device_id is not in your signed device list";
pub const E2EE_V3_ONLY: &str =
    "this account has a signed device list: secret messages must use version 3";
pub const E2EE_LIST_ROLLBACK: &str = "the device list version must be higher than the stored one";
pub const E2EE_BAD_SIGNATURE: &str = "the signature does not verify against your signing key";
pub const E2EE_SIGNING_MISSING: &str = "publish a signing key before a device list";
pub const E2EE_LIST_MISMATCH: &str =
    "the device list must name your account and your current identity and signing keys";
pub const E2EE_DEVICE_NOT_LISTED: &str = "this device is not in your signed device list";
pub const E2EE_PREKEY_STOCK_FULL: &str = "this device already holds 100 one-time prekeys";
pub const E2EE_PREKEY_TAKEN: &str = "a one-time prekey with this id was already published";

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceKeyEntry {
    pub device_id: String,
    pub header: String,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedDeviceList {
    pub payload: String,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct E2eeDeviceList {
    pub user_id: UserId,
    pub version: u64,
    pub payload: String,
    pub signature: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceRecord {
    pub id: String,
    pub key: serde_json::Value,
    pub added_at: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeviceListPayload {
    pub v: u8,
    pub kind: String,
    pub user_id: String,
    pub version: u64,
    pub issued_at: i64,
    pub identity_key_id: String,
    pub signing_key_id: String,
    pub devices: Vec<DeviceRecord>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedDevice {
    pub id: String,
    pub key: PublicKeyJwk,
    pub added_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedDeviceList {
    pub bytes: Vec<u8>,
    pub signature: Vec<u8>,
    pub user_id: String,
    pub version: u64,
    pub identity_key_id: String,
    pub signing_key_id: String,
    pub devices: Vec<ListedDevice>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SignedPrekeyUpload {
    pub id: u32,
    pub public_key_jwk: serde_json::Value,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OneTimePrekeyUpload {
    pub id: u32,
    pub public_key_jwk: serde_json::Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PublishPrekeysRequest {
    #[serde(default)]
    pub signed_prekey: Option<SignedPrekeyUpload>,
    #[serde(default)]
    pub one_time_prekeys: Vec<OneTimePrekeyUpload>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrekeyStock {
    pub device_id: String,
    pub signed_prekey_id: Option<u32>,
    pub signed_prekey_created_at: Option<i64>,
    pub one_time_prekeys: u32,
    pub highest_one_time_prekey_id: u32,
    #[serde(default)]
    pub unordered_ids: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimBundlesRequest {
    pub device_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignedPrekey {
    pub id: u32,
    pub public_key_jwk: PublicKeyJwk,
    pub signature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OneTimePrekey {
    pub id: u32,
    pub public_key_jwk: PublicKeyJwk,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrekeyBundle {
    pub device_id: String,
    pub device_key: PublicKeyJwk,
    pub signed_prekey: SignedPrekey,
    pub one_time_prekey: Option<OneTimePrekey>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClaimedBundles {
    pub user_id: UserId,
    pub bundles: Vec<PrekeyBundle>,
    pub missing: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct E2eeDevicesUpdateEvent {
    pub user_id: UserId,
    pub version: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dm_ids: Vec<ChannelId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct E2eePrekeysLowEvent {
    pub device_id: String,
    pub remaining: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceListIssue {
    Encoding,
    TooLarge,
    Signature,
    Shape,
    Version,
    DeviceCount,
    DeviceId,
    DeviceKey,
    Duplicate,
}

impl DeviceListIssue {
    pub fn message(self) -> &'static str {
        match self {
            Self::Encoding => "payload and signature must be base64url",
            Self::TooLarge => "the device list payload is limited to 6 144 bytes",
            Self::Signature => "signature must be 64 bytes (r and s)",
            Self::Shape => "the device list payload is not a version 3 device list",
            Self::Version => "the device list version must be at least 1",
            Self::DeviceCount => "a device list names between 1 and 5 devices",
            Self::DeviceId => "device ids are 16 lowercase hexadecimal characters",
            Self::DeviceKey => "each device key must be a P-256 public key",
            Self::Duplicate => "a device appears twice in the list",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceKeysIssue {
    Version,
    SenderDevice,
    Count,
    DeviceId,
    Duplicate,
    Header,
    WrappedKey,
}

impl DeviceKeysIssue {
    pub fn message(self) -> &'static str {
        match self {
            Self::Version => "encrypted.v must be absent or 3, and only version 3 carries device keys",
            Self::SenderDevice => "sender_device_id must be 16 lowercase hexadecimal characters",
            Self::Count => "keys must name between 1 and 10 recipient devices",
            Self::DeviceId => "keys[].device_id must be 16 lowercase hexadecimal characters",
            Self::Duplicate => "a recipient device appears twice in keys",
            Self::Header => "keys[].header must be a 91 or 164 byte version 3 ratchet header for this sender and device",
            Self::WrappedKey => "keys[].key must be 48 bytes in base64url",
        }
    }
}

pub fn parse_device_list(signed: &SignedDeviceList) -> Result<ParsedDeviceList, DeviceListIssue> {
    if signed.payload.len() > E2EE_DEVICE_LIST_MAX_BYTES.div_ceil(3) * 4 {
        return Err(DeviceListIssue::TooLarge);
    }
    let bytes = decode_base64url(&signed.payload).ok_or(DeviceListIssue::Encoding)?;
    if bytes.len() > E2EE_DEVICE_LIST_MAX_BYTES {
        return Err(DeviceListIssue::TooLarge);
    }
    let signature = decode_base64url(&signed.signature).ok_or(DeviceListIssue::Encoding)?;
    if signature.len() != E2EE_SIGNATURE_BYTES {
        return Err(DeviceListIssue::Signature);
    }
    let payload: DeviceListPayload =
        serde_json::from_slice(&bytes).map_err(|_| DeviceListIssue::Shape)?;
    if payload.v != E2EE_PROTOCOL_VERSION
        || payload.kind != E2EE_DEVICE_LIST_KIND
        || !is_key_id(&payload.identity_key_id)
        || !is_key_id(&payload.signing_key_id)
        || payload.issued_at < 0
    {
        return Err(DeviceListIssue::Shape);
    }
    if payload.version == 0 || payload.version > i64::MAX as u64 {
        return Err(DeviceListIssue::Version);
    }
    if payload.devices.is_empty() || payload.devices.len() > E2EE_DEVICES_MAX {
        return Err(DeviceListIssue::DeviceCount);
    }
    let mut devices: Vec<ListedDevice> = Vec::with_capacity(payload.devices.len());
    for record in &payload.devices {
        if !is_key_id(&record.id) {
            return Err(DeviceListIssue::DeviceId);
        }
        if devices.iter().any(|known| known.id == record.id) {
            return Err(DeviceListIssue::Duplicate);
        }
        let key = validated_public_jwk(&record.key).map_err(|_| DeviceListIssue::DeviceKey)?;
        if record.added_at < 0 {
            return Err(DeviceListIssue::Shape);
        }
        devices.push(ListedDevice {
            id: record.id.clone(),
            key,
            added_at: record.added_at,
        });
    }
    Ok(ParsedDeviceList {
        bytes,
        signature,
        user_id: payload.user_id,
        version: payload.version,
        identity_key_id: payload.identity_key_id,
        signing_key_id: payload.signing_key_id,
        devices,
    })
}

pub fn prekey_statement(user_id: UserId, device_id: &str, prekey_id: u32, point: &[u8]) -> Vec<u8> {
    let mut statement = format!(
        "rcord-e2ee-spk-v3:{}:{device_id}:{prekey_id}:",
        user_id.as_u64()
    )
    .into_bytes();
    statement.extend_from_slice(point);
    statement
}

pub fn valid_prekey_id(id: u32) -> bool {
    (1..=E2EE_PREKEY_ID_MAX).contains(&id)
}

fn hex_of(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn valid_point(bytes: &[u8]) -> bool {
    bytes.len() == 65 && bytes[0] == 4
}

fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

pub fn header_matches(bytes: &[u8], sender: &str, recipient: &str) -> bool {
    let prekey = match (bytes.len(), bytes.get(1)) {
        (E2EE_HEADER_BYTES, Some(0)) => false,
        (E2EE_PREKEY_HEADER_BYTES, Some(1)) => true,
        _ => return false,
    };
    if bytes[0] != E2EE_PROTOCOL_VERSION
        || hex_of(&bytes[2..10]) != sender
        || hex_of(&bytes[10..18]) != recipient
        || !valid_point(&bytes[18..83])
    {
        return false;
    }
    if !prekey {
        return true;
    }
    let one_time = word(bytes, 160);
    valid_point(&bytes[91..156])
        && valid_prekey_id(word(bytes, 156))
        && (one_time == 0 || valid_prekey_id(one_time))
}

pub fn validated_device_keys(
    version: Option<u8>,
    sender_device_id: Option<&str>,
    keys: Option<&[DeviceKeyEntry]>,
) -> Result<(), DeviceKeysIssue> {
    let (sender, keys) = match (version, sender_device_id, keys) {
        (None, None, None) => return Ok(()),
        (Some(E2EE_PROTOCOL_VERSION), Some(sender), Some(keys)) => (sender, keys),
        (Some(E2EE_PROTOCOL_VERSION), None, _) => return Err(DeviceKeysIssue::SenderDevice),
        (Some(E2EE_PROTOCOL_VERSION), Some(_), None) => return Err(DeviceKeysIssue::Count),
        _ => return Err(DeviceKeysIssue::Version),
    };
    if !is_key_id(sender) {
        return Err(DeviceKeysIssue::SenderDevice);
    }
    if keys.is_empty() || keys.len() > E2EE_DEVICE_KEYS_MAX {
        return Err(DeviceKeysIssue::Count);
    }
    for (index, entry) in keys.iter().enumerate() {
        if !is_key_id(&entry.device_id) {
            return Err(DeviceKeysIssue::DeviceId);
        }
        if keys[..index]
            .iter()
            .any(|known| known.device_id == entry.device_id)
        {
            return Err(DeviceKeysIssue::Duplicate);
        }
        if entry.header.len() > E2EE_PREKEY_HEADER_BYTES.div_ceil(3) * 4 {
            return Err(DeviceKeysIssue::Header);
        }
        match decode_base64url(&entry.header) {
            Some(header) if header_matches(&header, sender, &entry.device_id) => {}
            _ => return Err(DeviceKeysIssue::Header),
        }
        match decode_base64url(&entry.key) {
            Some(key) if key.len() == E2EE_WRAPPED_KEY_BYTES => {}
            _ => return Err(DeviceKeysIssue::WrappedKey),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::e2ee::{encode_base64url, raw_point};
    use serde_json::json;

    const X: &str = "f83OJ3D2xF1Bg8vub9tLe1gHMzV76e8Tus9uPHvRVEU";
    const Y: &str = "x_FEzRu9m36HLN_tue659LNpXW6pCyStikYjKIWI5a0";
    const SENDER: &str = "0123456789abcdef";
    const RECIPIENT: &str = "fedcba9876543210";

    fn point() -> Vec<u8> {
        raw_point(&PublicKeyJwk {
            kty: "EC".into(),
            crv: "P-256".into(),
            x: X.into(),
            y: Y.into(),
        })
        .expect("point")
    }

    fn header(prekey: bool) -> Vec<u8> {
        let mut bytes = vec![3, u8::from(prekey)];
        bytes.extend(hex_bytes(SENDER));
        bytes.extend(hex_bytes(RECIPIENT));
        bytes.extend(point());
        bytes.extend(4u32.to_be_bytes());
        bytes.extend(9u32.to_be_bytes());
        if prekey {
            bytes.extend(point());
            bytes.extend(7u32.to_be_bytes());
            bytes.extend(0u32.to_be_bytes());
        }
        bytes
    }

    fn hex_bytes(text: &str) -> Vec<u8> {
        (0..text.len())
            .step_by(2)
            .map(|at| u8::from_str_radix(&text[at..at + 2], 16).expect("hex"))
            .collect()
    }

    fn entry(device: &str, prekey: bool) -> DeviceKeyEntry {
        let mut bytes = header(prekey);
        bytes[10..18].copy_from_slice(&hex_bytes(device));
        DeviceKeyEntry {
            device_id: device.into(),
            header: encode_base64url(&bytes),
            key: encode_base64url(&[5u8; E2EE_WRAPPED_KEY_BYTES]),
        }
    }

    fn list(devices: serde_json::Value) -> SignedDeviceList {
        let payload = json!({
            "v": 3,
            "kind": "rcord-e2ee-devices",
            "user_id": "42",
            "version": 2,
            "issued_at": 1_900_000_000,
            "identity_key_id": SENDER,
            "signing_key_id": RECIPIENT,
            "devices": devices,
        });
        SignedDeviceList {
            payload: encode_base64url(payload.to_string().as_bytes()),
            signature: encode_base64url(&[1u8; 64]),
        }
    }

    #[test]
    fn a_device_list_is_parsed_with_its_exact_signed_bytes() {
        let signed = list(
            json!([{ "id": SENDER, "key": { "kty": "EC", "crv": "P-256", "x": X, "y": Y }, "added_at": 5 }]),
        );
        let parsed = parse_device_list(&signed).expect("list");
        assert_eq!(encode_base64url(&parsed.bytes), signed.payload);
        assert_eq!(parsed.version, 2);
        assert_eq!(parsed.user_id, "42");
        assert_eq!(parsed.devices.len(), 1);
        assert_eq!(parsed.devices[0].added_at, 5);
    }

    #[test]
    fn malformed_device_lists_are_refused_before_any_signature_check() {
        let device = |id: &str| json!({ "id": id, "key": { "kty": "EC", "crv": "P-256", "x": X, "y": Y }, "added_at": 1 });
        assert_eq!(
            parse_device_list(&list(json!([]))),
            Err(DeviceListIssue::DeviceCount)
        );
        let six: Vec<serde_json::Value> = (0..6)
            .map(|index| device(&format!("{index:016x}")))
            .collect();
        assert_eq!(
            parse_device_list(&list(json!(six))),
            Err(DeviceListIssue::DeviceCount)
        );
        assert_eq!(
            parse_device_list(&list(json!([device(SENDER), device(SENDER)]))),
            Err(DeviceListIssue::Duplicate)
        );
        assert_eq!(
            parse_device_list(&list(json!([device("ABCDEF0123456789")]))),
            Err(DeviceListIssue::DeviceId)
        );
        let private = json!([{ "id": SENDER, "key": { "kty": "EC", "crv": "P-256", "x": X, "y": Y, "d": X }, "added_at": 1 }]);
        assert_eq!(
            parse_device_list(&list(private)),
            Err(DeviceListIssue::DeviceKey)
        );
        let extra = json!([{ "id": SENDER, "key": { "kty": "EC", "crv": "P-256", "x": X, "y": Y }, "added_at": 1, "name": "x" }]);
        assert_eq!(parse_device_list(&list(extra)), Err(DeviceListIssue::Shape));
        let mut short = list(json!([device(SENDER)]));
        short.signature = encode_base64url(&[1u8; 63]);
        assert_eq!(parse_device_list(&short), Err(DeviceListIssue::Signature));
        let huge = SignedDeviceList {
            payload: encode_base64url(&vec![b' '; E2EE_DEVICE_LIST_MAX_BYTES + 1]),
            signature: encode_base64url(&[1u8; 64]),
        };
        assert_eq!(parse_device_list(&huge), Err(DeviceListIssue::TooLarge));
        let zero = SignedDeviceList {
            payload: encode_base64url(
                json!({ "v": 3, "kind": "rcord-e2ee-devices", "user_id": "42", "version": 0, "issued_at": 1, "identity_key_id": SENDER, "signing_key_id": SENDER, "devices": [device(SENDER)] })
                    .to_string()
                    .as_bytes(),
            ),
            signature: encode_base64url(&[1u8; 64]),
        };
        assert_eq!(parse_device_list(&zero), Err(DeviceListIssue::Version));
    }

    #[test]
    fn device_keys_are_checked_against_the_header_they_carry() {
        let keys = vec![entry(RECIPIENT, true), entry(SENDER, false)];
        assert_eq!(validated_device_keys(None, None, None), Ok(()));
        assert_eq!(
            validated_device_keys(Some(3), Some(SENDER), Some(&keys)),
            Ok(())
        );
        assert_eq!(
            validated_device_keys(Some(2), Some(SENDER), Some(&keys)),
            Err(DeviceKeysIssue::Version)
        );
        assert_eq!(
            validated_device_keys(None, Some(SENDER), None),
            Err(DeviceKeysIssue::Version)
        );
        assert_eq!(
            validated_device_keys(Some(3), None, Some(&keys)),
            Err(DeviceKeysIssue::SenderDevice)
        );
        assert_eq!(
            validated_device_keys(Some(3), Some(SENDER), Some(&[])),
            Err(DeviceKeysIssue::Count)
        );
        let eleven: Vec<DeviceKeyEntry> = (0..11)
            .map(|index| entry(&format!("{index:016x}"), false))
            .collect();
        assert_eq!(
            validated_device_keys(Some(3), Some(SENDER), Some(&eleven)),
            Err(DeviceKeysIssue::Count)
        );
        let twice = vec![entry(RECIPIENT, false), entry(RECIPIENT, true)];
        assert_eq!(
            validated_device_keys(Some(3), Some(SENDER), Some(&twice)),
            Err(DeviceKeysIssue::Duplicate)
        );
        let mut foreign = entry(RECIPIENT, false);
        foreign.device_id = "1111111111111111".into();
        assert_eq!(
            validated_device_keys(Some(3), Some(SENDER), Some(&[foreign])),
            Err(DeviceKeysIssue::Header)
        );
        assert_eq!(
            validated_device_keys(Some(3), Some(RECIPIENT), Some(&[entry(RECIPIENT, false)])),
            Err(DeviceKeysIssue::Header)
        );
        let mut truncated = entry(RECIPIENT, true);
        truncated.header = encode_base64url(&header(true)[..120]);
        assert_eq!(
            validated_device_keys(Some(3), Some(SENDER), Some(&[truncated])),
            Err(DeviceKeysIssue::Header)
        );
        let mut flagged = header(false);
        flagged[1] = 1;
        let lying = DeviceKeyEntry {
            header: encode_base64url(&flagged),
            ..entry(RECIPIENT, false)
        };
        assert_eq!(
            validated_device_keys(Some(3), Some(SENDER), Some(&[lying])),
            Err(DeviceKeysIssue::Header)
        );
        let mut wrapped = entry(RECIPIENT, false);
        wrapped.key = encode_base64url(&[5u8; 32]);
        assert_eq!(
            validated_device_keys(Some(3), Some(SENDER), Some(&[wrapped])),
            Err(DeviceKeysIssue::WrappedKey)
        );
    }

    #[test]
    fn the_prekey_statement_binds_account_device_id_and_point() {
        let statement = prekey_statement(UserId::from_u64(42), SENDER, 7, &point());
        let prefix = format!("rcord-e2ee-spk-v3:42:{SENDER}:7:");
        assert!(statement.starts_with(prefix.as_bytes()));
        assert_eq!(statement.len(), prefix.len() + 65);
        assert!(valid_prekey_id(1) && valid_prekey_id(E2EE_PREKEY_ID_MAX));
        assert!(!valid_prekey_id(0) && !valid_prekey_id(E2EE_PREKEY_ID_MAX + 1));
    }
}
