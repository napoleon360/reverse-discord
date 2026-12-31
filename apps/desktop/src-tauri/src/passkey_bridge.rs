use rcord_proto::account::{CreationOptions, RequestOptions};
use serde::Deserialize;
use serde_json::json;
#[cfg(any(test, windows))]
use serde_json::Value;

pub const UNSUPPORTED: &str = "unsupported_platform";
pub const RP_MISMATCH: &str = "rp_mismatch";
pub const MALFORMED: &str = "malformed_options";
#[cfg(any(test, windows))]
const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
const TIMEOUT_MAX_MS: u64 = 300_000;

#[derive(Clone, Debug, Deserialize)]
pub struct CeremonyRequest {
    pub options: String,
    pub origin: String,
    pub server: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Creation {
    pub rp_id: String,
    pub rp_name: String,
    pub user_id: Vec<u8>,
    pub user_name: String,
    pub display_name: String,
    pub algorithms: Vec<i32>,
    pub exclude: Vec<Vec<u8>>,
    pub timeout_ms: u32,
    pub client_data: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub rp_id: String,
    pub allow: Vec<Vec<u8>>,
    pub timeout_ms: u32,
    pub client_data: String,
}

#[cfg(any(test, windows))]
pub fn encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let block = chunk.iter().enumerate().fold(0u32, |acc, (index, byte)| {
            acc | (u32::from(*byte) << (16 - 8 * index))
        });
        for index in 0..=chunk.len() {
            let sextet = (block >> (18 - 6 * index)) & 0x3f;
            out.push(char::from(ALPHABET[sextet as usize]));
        }
    }
    out
}

pub fn decode(text: &str) -> Option<Vec<u8>> {
    let cleaned = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(cleaned.len() * 3 / 4);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    for character in cleaned.bytes() {
        let value = match character {
            b'A'..=b'Z' => character - b'A',
            b'a'..=b'z' => character - b'a' + 26,
            b'0'..=b'9' => character - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(((buffer >> bits) & 0xff) as u8);
        }
    }
    (bits < 6).then_some(out)
}

struct Origin {
    scheme: String,
    host: String,
}

fn origin_of(url: &str) -> Option<Origin> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let host = if let Some(bracketed) = authority.strip_prefix('[') {
        bracketed.split_once(']')?.0
    } else {
        authority
            .rsplit_once(':')
            .map_or(authority, |(host, _)| host)
    };
    Some(Origin {
        scheme: scheme.to_ascii_lowercase(),
        host: host.to_ascii_lowercase(),
    })
}

fn covers(rp_id: &str, host: &str) -> bool {
    let rp_id = rp_id.to_ascii_lowercase();
    !rp_id.is_empty() && (host == rp_id || host.ends_with(&format!(".{rp_id}")))
}

pub fn check_relying_party(rp_id: &str, origin: &str, server: &str) -> Result<(), &'static str> {
    let server = origin_of(server).ok_or(RP_MISMATCH)?;
    let origin = origin_of(origin).ok_or(RP_MISMATCH)?;
    let local = origin.host == "localhost";
    let secure = origin.scheme == "https" || (origin.scheme == "http" && local);
    if !secure || origin.host != server.host || !covers(rp_id, &server.host) {
        return Err(RP_MISMATCH);
    }
    Ok(())
}

pub fn client_data(kind: &str, challenge: &str, origin: &str) -> String {
    json!({
        "type": kind,
        "challenge": challenge,
        "origin": origin.trim_end_matches('/'),
        "crossOrigin": false,
    })
    .to_string()
}

fn timeout(milliseconds: u64) -> u32 {
    u32::try_from(milliseconds.clamp(1, TIMEOUT_MAX_MS)).unwrap_or(120_000)
}

fn credential_ids(
    list: &[rcord_proto::account::CredentialDescriptor],
) -> Result<Vec<Vec<u8>>, &'static str> {
    list.iter()
        .map(|descriptor| decode(&descriptor.id).ok_or(MALFORMED))
        .collect()
}

pub fn creation(request: &CeremonyRequest) -> Result<Creation, &'static str> {
    let options: CreationOptions = serde_json::from_str(&request.options).map_err(|_| MALFORMED)?;
    check_relying_party(&options.rp.id, &request.origin, &request.server)?;
    let user_id = decode(&options.user.id).ok_or(MALFORMED)?;
    decode(&options.challenge).ok_or(MALFORMED)?;
    let algorithms = options
        .pub_key_cred_params
        .iter()
        .filter_map(|param| i32::try_from(param.alg).ok())
        .collect::<Vec<_>>();
    if algorithms.is_empty() || user_id.is_empty() {
        return Err(MALFORMED);
    }
    Ok(Creation {
        rp_id: options.rp.id.clone(),
        rp_name: options.rp.name.clone(),
        user_id,
        user_name: options.user.name.clone(),
        display_name: options.user.display_name.clone(),
        algorithms,
        exclude: credential_ids(&options.exclude_credentials)?,
        timeout_ms: timeout(options.timeout),
        client_data: client_data("webauthn.create", &options.challenge, &request.origin),
    })
}

pub fn assertion_request(request: &CeremonyRequest) -> Result<Request, &'static str> {
    let options: RequestOptions = serde_json::from_str(&request.options).map_err(|_| MALFORMED)?;
    check_relying_party(&options.rp_id, &request.origin, &request.server)?;
    decode(&options.challenge).ok_or(MALFORMED)?;
    Ok(Request {
        rp_id: options.rp_id.clone(),
        allow: credential_ids(&options.allow_credentials)?,
        timeout_ms: timeout(options.timeout),
        client_data: client_data("webauthn.get", &options.challenge, &request.origin),
    })
}

#[cfg(any(test, windows))]
pub fn transports(mask: u32) -> Vec<&'static str> {
    [
        (1, "usb"),
        (2, "nfc"),
        (4, "ble"),
        (16, "internal"),
        (32, "hybrid"),
    ]
    .into_iter()
    .filter(|(bit, _)| mask & bit != 0)
    .map(|(_, name)| name)
    .collect()
}

#[cfg(any(test, windows))]
pub fn registration_json(
    credential_id: &[u8],
    client_data: &str,
    attestation_object: &[u8],
    transport_mask: u32,
) -> Value {
    let id = encode(credential_id);
    json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "response": {
            "clientDataJSON": encode(client_data.as_bytes()),
            "attestationObject": encode(attestation_object),
            "transports": transports(transport_mask),
        },
    })
}

#[cfg(any(test, windows))]
pub fn assertion_json(
    credential_id: &[u8],
    client_data: &str,
    authenticator_data: &[u8],
    signature: &[u8],
    user_handle: &[u8],
) -> Value {
    let id = encode(credential_id);
    json!({
        "id": id,
        "rawId": id,
        "type": "public-key",
        "response": {
            "clientDataJSON": encode(client_data.as_bytes()),
            "authenticatorData": encode(authenticator_data),
            "signature": encode(signature),
            "userHandle": if user_handle.is_empty() { Value::Null } else { Value::String(encode(user_handle)) },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(options: Value, origin: &str, server: &str) -> CeremonyRequest {
        CeremonyRequest {
            options: options.to_string(),
            origin: origin.into(),
            server: server.into(),
        }
    }

    fn creation_options(rp: &str) -> Value {
        json!({
            "rp": { "id": rp, "name": "rcord" },
            "user": { "id": encode(b"42"), "name": "alice", "displayName": "Alice" },
            "challenge": encode(&[9u8; 32]),
            "pubKeyCredParams": [{ "type": "public-key", "alg": -7 }, { "type": "public-key", "alg": -8 }],
            "timeout": 120000,
            "excludeCredentials": [{ "type": "public-key", "id": encode(b"old") }],
            "authenticatorSelection": { "residentKey": "required", "requireResidentKey": true, "userVerification": "required" },
            "attestation": "none",
        })
    }

    #[test]
    fn error_names_match_what_the_interface_recognises() {
        assert_eq!(UNSUPPORTED, "unsupported_platform");
        assert_eq!(RP_MISMATCH, "rp_mismatch");
        assert_eq!(MALFORMED, "malformed_options");
    }

    #[test]
    fn base64url_round_trips_every_length() {
        for length in 0..40usize {
            let bytes = (0..length)
                .map(|index| (index * 37 + 250) as u8)
                .collect::<Vec<_>>();
            let text = encode(&bytes);
            assert!(!text.contains(['+', '/', '=']));
            assert_eq!(decode(&text).as_deref(), Some(bytes.as_slice()));
        }
        assert_eq!(decode("-_8").as_deref(), Some(&[251u8, 255][..]));
        assert_eq!(decode("a"), None);
        assert_eq!(decode("ab$c"), None);
    }

    #[test]
    fn the_relying_party_must_cover_the_connected_server() {
        assert!(check_relying_party(
            "rcord.exemple.fr",
            "https://rcord.exemple.fr",
            "https://rcord.exemple.fr"
        )
        .is_ok());
        assert!(check_relying_party(
            "exemple.fr",
            "https://chat.exemple.fr",
            "https://chat.exemple.fr:8443/"
        )
        .is_ok());
        assert!(check_relying_party(
            "localhost",
            "http://localhost:8080",
            "http://localhost:8080"
        )
        .is_ok());
        assert_eq!(
            check_relying_party("banque.fr", "https://banque.fr", "https://rcord.exemple.fr"),
            Err(RP_MISMATCH)
        );
        assert_eq!(
            check_relying_party(
                "rcord.exemple.fr",
                "https://autre.fr",
                "https://rcord.exemple.fr"
            ),
            Err(RP_MISMATCH)
        );
        assert_eq!(
            check_relying_party(
                "rcord.exemple.fr",
                "http://rcord.exemple.fr",
                "http://rcord.exemple.fr"
            ),
            Err(RP_MISMATCH)
        );
        assert_eq!(
            check_relying_party(
                "exemple.fr",
                "https://faux-exemple.fr",
                "https://faux-exemple.fr"
            ),
            Err(RP_MISMATCH)
        );
        assert_eq!(
            check_relying_party(
                "rcord.exemple.fr",
                "https://rcord.exemple.fr",
                "https://u@rcord.exemple.fr"
            ),
            Err(RP_MISMATCH)
        );
    }

    #[test]
    fn creation_builds_the_client_data_the_server_expects() {
        let built = creation(&request(
            creation_options("rcord.exemple.fr"),
            "https://rcord.exemple.fr/",
            "https://rcord.exemple.fr",
        ))
        .expect("valid");
        assert_eq!(built.user_id, b"42");
        assert_eq!(built.algorithms, vec![-7, -8]);
        assert_eq!(built.exclude, vec![b"old".to_vec()]);
        let parsed: Value = serde_json::from_str(&built.client_data).expect("json");
        assert_eq!(parsed["type"], "webauthn.create");
        assert_eq!(parsed["origin"], "https://rcord.exemple.fr");
        assert_eq!(parsed["challenge"], encode(&[9u8; 32]));
        assert_eq!(parsed["crossOrigin"], false);
        assert_eq!(
            creation(&request(
                creation_options("banque.fr"),
                "https://banque.fr",
                "https://rcord.exemple.fr"
            )),
            Err(RP_MISMATCH)
        );
        assert_eq!(
            creation(&request(
                json!({ "rp": 1 }),
                "https://rcord.exemple.fr",
                "https://rcord.exemple.fr"
            )),
            Err(MALFORMED)
        );
    }

    #[test]
    fn assertions_keep_the_allow_list_and_shape_the_response() {
        let options = json!({
            "challenge": encode(&[3u8; 32]),
            "timeout": 999_999_999u64,
            "rpId": "rcord.exemple.fr",
            "allowCredentials": [{ "type": "public-key", "id": encode(b"key") }],
            "userVerification": "required",
        });
        let built = assertion_request(&request(
            options,
            "https://rcord.exemple.fr",
            "https://rcord.exemple.fr",
        ))
        .expect("valid");
        assert_eq!(built.allow, vec![b"key".to_vec()]);
        assert_eq!(built.timeout_ms, 300_000);
        let answer = assertion_json(b"key", &built.client_data, &[1, 2], &[3], &[]);
        assert_eq!(answer["id"], encode(b"key"));
        assert_eq!(answer["response"]["userHandle"], Value::Null);
        assert_eq!(
            answer["response"]["clientDataJSON"],
            encode(built.client_data.as_bytes())
        );
        let registered = registration_json(b"key", "{}", &[0xa0], 16 | 1);
        assert_eq!(
            registered["response"]["transports"],
            json!(["usb", "internal"])
        );
    }
}
