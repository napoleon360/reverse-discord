use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ciborium::Value;
use p256::pkcs8::DecodePublicKey;
use rcord_proto::account::{AssertionResponse, AuthenticationCredential, RegistrationCredential};
use reqwest::Url;
use sha2::{Digest, Sha256};
use std::net::IpAddr;

pub const ES256: i64 = -7;
pub const EDDSA: i64 = -8;
pub const RS256: i64 = -257;
pub const ALGORITHMS: [i64; 3] = [ES256, EDDSA, RS256];
pub const CHALLENGE_BYTES: usize = 32;
pub const CREDENTIAL_ID_MAX_BYTES: usize = 1023;
pub const RELYING_PARTY_NAME: &str = "rcord";

const RSA_MIN_MODULUS_BYTES: usize = 256;
const FLAG_UP: u8 = 0x01;
const FLAG_UV: u8 = 0x04;
const FLAG_AT: u8 = 0x40;
const FLAG_ED: u8 = 0x80;
const AUTH_DATA_MIN: usize = 37;
const AAGUID_BYTES: usize = 16;
const CREATE: &str = "webauthn.create";
const GET: &str = "webauthn.get";
const PUBLIC_KEY: &str = "public-key";

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("passkey refused: {0}")]
pub struct Refused(pub &'static str);

type Checked<T> = Result<T, Refused>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Policy {
    rp_id: Option<String>,
    origin: Option<String>,
    origins: Vec<String>,
    loopback: bool,
}

fn is_domain(host: &str) -> bool {
    !host.is_empty()
        && host.parse::<IpAddr>().is_err()
        && !host.starts_with('[')
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
        && host.contains(|c: char| c.is_ascii_alphabetic())
}

fn is_loopback_host(host: &str) -> bool {
    host == "localhost"
        || host
            .trim_start_matches('[')
            .trim_end_matches(']')
            .parse::<IpAddr>()
            .is_ok_and(|address| address.is_loopback())
}

impl Policy {
    pub fn disabled() -> Self {
        Self {
            rp_id: None,
            origin: None,
            origins: Vec::new(),
            loopback: false,
        }
    }

    pub fn new(public_url: Option<&str>, public_host: &str, production: bool) -> Self {
        let public_host = public_host.trim().to_ascii_lowercase();
        if let Some(raw) = public_url {
            let Ok(url) = Url::parse(raw) else {
                return Self::disabled();
            };
            let origin = url.origin().ascii_serialization();
            let host = url.host_str().unwrap_or_default().to_ascii_lowercase();
            if host == "localhost" {
                return Self {
                    rp_id: Some(host),
                    origin: Some(origin.clone()),
                    origins: vec![origin],
                    loopback: false,
                };
            }
            if !is_domain(&host) {
                return Self::disabled();
            }
            let mut origins = vec![origin.clone()];
            if is_domain(&public_host) {
                let alternate = format!("https://{public_host}");
                if !origins.contains(&alternate) {
                    origins.push(alternate);
                }
            }
            return Self {
                rp_id: Some(host),
                origin: Some(origin),
                origins,
                loopback: false,
            };
        }
        if is_domain(&public_host) && public_host != "localhost" {
            let origin = format!("https://{public_host}");
            return Self {
                rp_id: Some(public_host),
                origin: Some(origin.clone()),
                origins: vec![origin],
                loopback: false,
            };
        }
        if !production && (public_host.is_empty() || is_loopback_host(&public_host)) {
            return Self {
                rp_id: Some("localhost".into()),
                origin: Some("http://localhost".into()),
                origins: Vec::new(),
                loopback: true,
            };
        }
        Self::disabled()
    }

    pub fn from_env(public_host: &str, production: bool) -> anyhow::Result<Self> {
        let raw = std::env::var(crate::connections::PUBLIC_URL_VAR).unwrap_or_default();
        let public_url = crate::connections::parse_public_url(&raw)?;
        Ok(Self::new(public_url.as_deref(), public_host, production))
    }

    pub fn enabled(&self) -> bool {
        self.rp_id.is_some()
    }

    pub fn rp_id(&self) -> Option<&str> {
        self.rp_id.as_deref()
    }

    pub fn origin(&self) -> Option<&str> {
        self.origin.as_deref()
    }

    pub fn accepts(&self, origin: &str) -> bool {
        if self.origins.iter().any(|allowed| allowed == origin) {
            return true;
        }
        if !self.loopback {
            return false;
        }
        let Ok(url) = Url::parse(origin) else {
            return false;
        };
        matches!(url.scheme(), "http" | "https")
            && url.host_str() == Some("localhost")
            && url.origin().ascii_serialization() == origin
    }

    fn rp_hash(&self) -> Checked<[u8; 32]> {
        let rp_id = self.rp_id.as_deref().ok_or(Refused("passkeys disabled"))?;
        Ok(Sha256::digest(rp_id.as_bytes()).into())
    }
}

pub fn encode(bytes: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn decode(text: &str) -> Checked<Vec<u8>> {
    let cleaned: String = text
        .trim()
        .trim_end_matches('=')
        .chars()
        .map(|c| match c {
            '+' => '-',
            '/' => '_',
            other => other,
        })
        .collect();
    URL_SAFE_NO_PAD
        .decode(cleaned.as_bytes())
        .map_err(|_| Refused("invalid base64url"))
}

pub fn challenge_key(challenge: &[u8]) -> String {
    hex::encode(Sha256::digest(challenge))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientData {
    pub challenge: Vec<u8>,
    pub hash: [u8; 32],
}

#[derive(serde::Deserialize)]
struct CollectedClientData {
    #[serde(rename = "type")]
    kind: String,
    challenge: String,
    origin: String,
    #[serde(rename = "crossOrigin", default)]
    cross_origin: Option<bool>,
}

fn client_data(policy: &Policy, encoded: &str, expected: &str) -> Checked<ClientData> {
    let raw = decode(encoded)?;
    let collected: CollectedClientData =
        serde_json::from_slice(&raw).map_err(|_| Refused("invalid clientDataJSON"))?;
    if collected.kind != expected {
        return Err(Refused("unexpected ceremony type"));
    }
    if !policy.accepts(&collected.origin) {
        return Err(Refused("origin not allowed"));
    }
    if collected.cross_origin == Some(true) {
        return Err(Refused("cross-origin ceremony"));
    }
    let challenge = decode(&collected.challenge)?;
    if challenge.len() != CHALLENGE_BYTES {
        return Err(Refused("invalid challenge"));
    }
    Ok(ClientData {
        challenge,
        hash: Sha256::digest(&raw).into(),
    })
}

#[derive(Clone, Debug)]
pub enum CoseKey {
    Es256(p256::ecdsa::VerifyingKey),
    EdDsa(ed25519_dalek::VerifyingKey),
    Rs256(rsa::PublicKey),
}

fn map_entry(map: &[(Value, Value)], key: i64) -> Option<&Value> {
    map.iter().find_map(|(name, value)| {
        let name = name.as_integer().and_then(|n| i64::try_from(n).ok())?;
        (name == key).then_some(value)
    })
}

fn int_entry(map: &[(Value, Value)], key: i64) -> Checked<i64> {
    map_entry(map, key)
        .and_then(Value::as_integer)
        .and_then(|n| i64::try_from(n).ok())
        .ok_or(Refused("missing COSE integer"))
}

fn bytes_entry(map: &[(Value, Value)], key: i64) -> Checked<&[u8]> {
    map_entry(map, key)
        .and_then(Value::as_bytes)
        .map(Vec::as_slice)
        .ok_or(Refused("missing COSE bytes"))
}

impl CoseKey {
    pub fn parse(bytes: &[u8]) -> Checked<(Self, i64)> {
        let value: Value = ciborium::from_reader(bytes).map_err(|_| Refused("invalid COSE key"))?;
        Self::from_value(&value)
    }

    fn from_value(value: &Value) -> Checked<(Self, i64)> {
        let map = value.as_map().ok_or(Refused("COSE key is not a map"))?;
        let kty = int_entry(map, 1)?;
        let alg = int_entry(map, 3)?;
        match (kty, alg) {
            (2, ES256) => {
                if int_entry(map, -1)? != 1 {
                    return Err(Refused("unsupported curve"));
                }
                let x = bytes_entry(map, -2)?;
                let y = bytes_entry(map, -3)?;
                if x.len() != 32 || y.len() != 32 {
                    return Err(Refused("invalid P-256 point"));
                }
                let mut point = Vec::with_capacity(65);
                point.push(0x04);
                point.extend_from_slice(x);
                point.extend_from_slice(y);
                let key = p256::ecdsa::VerifyingKey::from_sec1_bytes(&point)
                    .map_err(|_| Refused("invalid P-256 point"))?;
                Ok((Self::Es256(key), alg))
            }
            (1, EDDSA) => {
                if int_entry(map, -1)? != 6 {
                    return Err(Refused("unsupported curve"));
                }
                let x: [u8; 32] = bytes_entry(map, -2)?
                    .try_into()
                    .map_err(|_| Refused("invalid Ed25519 key"))?;
                let key = ed25519_dalek::VerifyingKey::from_bytes(&x)
                    .map_err(|_| Refused("invalid Ed25519 key"))?;
                Ok((Self::EdDsa(key), alg))
            }
            (3, RS256) => {
                let n = bytes_entry(map, -1)?;
                let e = bytes_entry(map, -2)?;
                let modulus = n.iter().skip_while(|byte| **byte == 0).count();
                if modulus < RSA_MIN_MODULUS_BYTES || e.is_empty() || e.len() > 8 {
                    return Err(Refused("weak RSA key"));
                }
                let key = rsa::PublicKey::new(
                    rsa::BoxedUint::from_be_slice_vartime(n),
                    rsa::BoxedUint::from_be_slice_vartime(e),
                )
                .map_err(|_| Refused("invalid RSA key"))?;
                Ok((Self::Rs256(key), alg))
            }
            _ => Err(Refused("unsupported algorithm")),
        }
    }

    pub fn verify(&self, message: &[u8], signature: &[u8]) -> Checked<()> {
        use p256::ecdsa::signature::Verifier;
        match self {
            Self::Es256(key) => {
                let signature = p256::ecdsa::Signature::from_der(signature)
                    .map_err(|_| Refused("invalid ES256 signature"))?;
                key.verify(message, &signature)
                    .map_err(|_| Refused("bad signature"))
            }
            Self::EdDsa(key) => {
                let signature = ed25519_dalek::Signature::from_slice(signature)
                    .map_err(|_| Refused("invalid EdDSA signature"))?;
                key.verify_strict(message, &signature)
                    .map_err(|_| Refused("bad signature"))
            }
            Self::Rs256(key) => {
                let verifier = rsa::pkcs1v15::VerifyingKey::<rsa::sha2::Sha256>::new(key.clone());
                let signature = rsa::pkcs1v15::Signature::try_from(signature)
                    .map_err(|_| Refused("invalid RS256 signature"))?;
                rsa::signature::Verifier::verify(&verifier, message, &signature)
                    .map_err(|_| Refused("bad signature"))
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct AttestedCredential {
    pub id: Vec<u8>,
    pub key_cbor: Vec<u8>,
    pub key: CoseKey,
    pub algorithm: i64,
}

#[derive(Clone, Debug)]
struct AuthData {
    sign_count: u32,
    credential: Option<AttestedCredential>,
}

fn read_cbor(bytes: &[u8]) -> Checked<(Value, usize)> {
    let mut cursor = bytes;
    let value: Value = ciborium::from_reader(&mut cursor).map_err(|_| Refused("invalid CBOR"))?;
    Ok((value, bytes.len() - cursor.len()))
}

fn auth_data(policy: &Policy, raw: &[u8], attested: bool) -> Checked<AuthData> {
    if raw.len() < AUTH_DATA_MIN {
        return Err(Refused("authenticator data too short"));
    }
    if raw[..32] != policy.rp_hash()? {
        return Err(Refused("relying party mismatch"));
    }
    let flags = raw[32];
    if flags & FLAG_UP == 0 {
        return Err(Refused("user not present"));
    }
    if flags & FLAG_UV == 0 {
        return Err(Refused("user not verified"));
    }
    let sign_count = u32::from_be_bytes([raw[33], raw[34], raw[35], raw[36]]);
    let mut rest = &raw[AUTH_DATA_MIN..];
    let has_credential = flags & FLAG_AT != 0;
    if has_credential != attested {
        return Err(Refused("unexpected attested credential data"));
    }
    let credential = if has_credential {
        if rest.len() < AAGUID_BYTES + 2 {
            return Err(Refused("attested credential data too short"));
        }
        let length = usize::from(u16::from_be_bytes([rest[16], rest[17]]));
        rest = &rest[AAGUID_BYTES + 2..];
        if length == 0 || length > CREDENTIAL_ID_MAX_BYTES || rest.len() < length {
            return Err(Refused("invalid credential id"));
        }
        let id = rest[..length].to_vec();
        rest = &rest[length..];
        let (value, used) = read_cbor(rest)?;
        let key_cbor = rest[..used].to_vec();
        rest = &rest[used..];
        let (key, algorithm) = CoseKey::from_value(&value)?;
        Some(AttestedCredential {
            id,
            key_cbor,
            key,
            algorithm,
        })
    } else {
        None
    };
    if flags & FLAG_ED != 0 {
        let (value, used) = read_cbor(rest)?;
        if value.as_map().is_none() {
            return Err(Refused("invalid extensions"));
        }
        rest = &rest[used..];
    }
    if !rest.is_empty() {
        return Err(Refused("trailing authenticator data"));
    }
    Ok(AuthData {
        sign_count,
        credential,
    })
}

struct DerElement<'a> {
    tag: u8,
    content: &'a [u8],
    whole: &'a [u8],
    rest: &'a [u8],
}

fn der_element(bytes: &[u8]) -> Checked<DerElement<'_>> {
    let malformed = Refused("invalid certificate");
    let (&tag, rest) = bytes.split_first().ok_or(malformed)?;
    let (&first, rest) = rest.split_first().ok_or(malformed)?;
    let (length, rest) = if first & 0x80 == 0 {
        (usize::from(first), rest)
    } else {
        let count = usize::from(first & 0x7f);
        if count == 0 || count > 3 || rest.len() < count {
            return Err(malformed);
        }
        let length = rest[..count]
            .iter()
            .fold(0usize, |total, byte| (total << 8) | usize::from(*byte));
        (length, &rest[count..])
    };
    if rest.len() < length {
        return Err(malformed);
    }
    let header = bytes.len() - rest.len();
    Ok(DerElement {
        tag,
        content: &rest[..length],
        whole: &bytes[..header + length],
        rest: &rest[length..],
    })
}

fn certificate_key(certificate: &[u8]) -> Checked<p256::ecdsa::VerifyingKey> {
    let outer = der_element(certificate)?;
    if outer.tag != 0x30 {
        return Err(Refused("invalid certificate"));
    }
    let tbs = der_element(outer.content)?;
    if tbs.tag != 0x30 {
        return Err(Refused("invalid certificate"));
    }
    let mut rest = tbs.content;
    let first = der_element(rest)?;
    if first.tag == 0xa0 {
        rest = first.rest;
    }
    for _ in 0..5 {
        rest = der_element(rest)?.rest;
    }
    let spki = der_element(rest)?;
    if spki.tag != 0x30 {
        return Err(Refused("invalid certificate"));
    }
    p256::ecdsa::VerifyingKey::from_public_key_der(spki.whole)
        .map_err(|_| Refused("unsupported attestation certificate"))
}

fn text_entry<'a>(map: &'a [(Value, Value)], key: &str) -> Option<&'a Value> {
    map.iter()
        .find_map(|(name, value)| (name.as_text() == Some(key)).then_some(value))
}

fn check_attestation(
    format: &str,
    statement: &[(Value, Value)],
    auth_data: &[u8],
    client_hash: &[u8; 32],
    credential: &AttestedCredential,
) -> Checked<()> {
    match format {
        "none" if statement.is_empty() => Ok(()),
        "packed" => {
            let alg = text_entry(statement, "alg")
                .and_then(Value::as_integer)
                .and_then(|n| i64::try_from(n).ok())
                .ok_or(Refused("packed attestation without alg"))?;
            let signature = text_entry(statement, "sig")
                .and_then(Value::as_bytes)
                .ok_or(Refused("packed attestation without sig"))?;
            let mut signed = auth_data.to_vec();
            signed.extend_from_slice(client_hash);
            match text_entry(statement, "x5c") {
                None => {
                    if alg != credential.algorithm {
                        return Err(Refused("self attestation algorithm mismatch"));
                    }
                    credential.key.verify(&signed, signature)
                }
                Some(chain) => {
                    let leaf = chain
                        .as_array()
                        .and_then(|certificates| certificates.first())
                        .and_then(Value::as_bytes)
                        .ok_or(Refused("empty attestation chain"))?;
                    if alg != ES256 {
                        return Err(Refused("unsupported attestation algorithm"));
                    }
                    CoseKey::Es256(certificate_key(leaf)?).verify(&signed, signature)
                }
            }
        }
        _ => Err(Refused("unsupported attestation format")),
    }
}

#[derive(Clone, Debug)]
pub struct Registration {
    pub client: ClientData,
    pub credential: AttestedCredential,
    pub sign_count: u32,
}

pub fn verify_registration(
    policy: &Policy,
    credential: &RegistrationCredential,
) -> Checked<Registration> {
    if credential.kind != PUBLIC_KEY {
        return Err(Refused("unexpected credential type"));
    }
    let raw_id = decode(&credential.raw_id)?;
    if decode(&credential.id)? != raw_id {
        return Err(Refused("credential id mismatch"));
    }
    let client = client_data(policy, &credential.response.client_data_json, CREATE)?;
    let object = decode(&credential.response.attestation_object)?;
    let (value, used) = read_cbor(&object)?;
    if used != object.len() {
        return Err(Refused("trailing attestation data"));
    }
    let map = value
        .as_map()
        .ok_or(Refused("invalid attestation object"))?;
    let format = text_entry(map, "fmt")
        .and_then(Value::as_text)
        .ok_or(Refused("attestation without fmt"))?;
    let statement = text_entry(map, "attStmt")
        .and_then(Value::as_map)
        .ok_or(Refused("attestation without attStmt"))?;
    let raw_auth = text_entry(map, "authData")
        .and_then(Value::as_bytes)
        .ok_or(Refused("attestation without authData"))?;
    let parsed = auth_data(policy, raw_auth, true)?;
    let attested = parsed
        .credential
        .ok_or(Refused("attested credential data missing"))?;
    if attested.id != raw_id {
        return Err(Refused("credential id mismatch"));
    }
    check_attestation(format, statement, raw_auth, &client.hash, &attested)?;
    Ok(Registration {
        client,
        credential: attested,
        sign_count: parsed.sign_count,
    })
}

#[derive(Clone, Debug)]
pub struct Assertion {
    pub client: ClientData,
    pub credential_id: Vec<u8>,
    pub user_handle: Option<Vec<u8>>,
    auth_data: Vec<u8>,
    signature: Vec<u8>,
}

pub fn read_assertion(
    policy: &Policy,
    credential: &AuthenticationCredential,
) -> Checked<Assertion> {
    if credential.kind != PUBLIC_KEY {
        return Err(Refused("unexpected credential type"));
    }
    let credential_id = decode(&credential.raw_id)?;
    if decode(&credential.id)? != credential_id {
        return Err(Refused("credential id mismatch"));
    }
    let AssertionResponse {
        client_data_json,
        authenticator_data,
        signature,
        user_handle,
    } = &credential.response;
    let client = client_data(policy, client_data_json, GET)?;
    let user_handle = match user_handle.as_deref().filter(|text| !text.is_empty()) {
        Some(text) => Some(decode(text)?),
        None => None,
    };
    Ok(Assertion {
        client,
        credential_id,
        user_handle,
        auth_data: decode(authenticator_data)?,
        signature: decode(signature)?,
    })
}

impl Assertion {
    pub fn verify(&self, policy: &Policy, stored_key: &[u8]) -> Checked<u32> {
        let parsed = auth_data(policy, &self.auth_data, false)?;
        let (key, _) = CoseKey::parse(stored_key)?;
        let mut signed = self.auth_data.clone();
        signed.extend_from_slice(&self.client.hash);
        key.verify(&signed, &self.signature)?;
        Ok(parsed.sign_count)
    }
}

pub fn user_handle(user_id: rcord_proto::ids::UserId) -> Vec<u8> {
    user_id.as_u64().to_string().into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::Signer as _;
    use rcord_proto::account::AttestationResponse;

    const RP: &str = "rcord.exemple.fr";
    const ORIGIN: &str = "https://rcord.exemple.fr";
    const RSA_P: &str = "c24e46b05bd583e7648a814ee4d30e25a00418247ab68b972aeca447ed73e54a2cc98489eaa0951905131e4b033ca2c94a0f902e6cf8d3035007f76b69cf3d1354497548a8bacd40b166e69f68140c28c72934624ac76e1c0ae254a475c4aa8648e36c59d9cf7ceeb09df35b1331c699786e010d09e8dd5047ad2300f7e03e49";
    const RSA_Q: &str = "ee8b66bcdf1dcff6480619ee3997e609cb6747d81c02c75fdebf1423a658c3b0ab4a8339d5bdf70696be12b13329fcef930634eb94df6b033190e865895aa3da99e2576005d761172cd388ef8a2929b13f2a4b28f25f159d4ab2b2b2c35bc6b0ee615fbcd8c05a16a4c16b5e0bbab47354e9b1b165684798caa858cfcb85f639";

    fn policy() -> Policy {
        Policy::new(Some(ORIGIN), "rcord.exemple.fr", true)
    }

    fn client_json(kind: &str, challenge: &[u8], origin: &str) -> String {
        encode(
            serde_json::json!({
                "type": kind,
                "challenge": encode(challenge),
                "origin": origin,
                "crossOrigin": false
            })
            .to_string()
            .as_bytes(),
        )
    }

    fn cose_es256(key: &p256::ecdsa::SigningKey) -> Vec<u8> {
        let point = key.verifying_key().to_sec1_bytes();
        let value = Value::Map(vec![
            (Value::from(1), Value::from(2)),
            (Value::from(3), Value::from(ES256)),
            (Value::from(-1), Value::from(1)),
            (Value::from(-2), Value::Bytes(point[1..33].to_vec())),
            (Value::from(-3), Value::Bytes(point[33..65].to_vec())),
        ]);
        let mut out = Vec::new();
        ciborium::into_writer(&value, &mut out).expect("cbor");
        out
    }

    fn cose_eddsa(key: &ed25519_dalek::SigningKey) -> Vec<u8> {
        let value = Value::Map(vec![
            (Value::from(1), Value::from(1)),
            (Value::from(3), Value::from(EDDSA)),
            (Value::from(-1), Value::from(6)),
            (
                Value::from(-2),
                Value::Bytes(key.verifying_key().to_bytes().to_vec()),
            ),
        ]);
        let mut out = Vec::new();
        ciborium::into_writer(&value, &mut out).expect("cbor");
        out
    }

    fn auth(rp: &str, flags: u8, count: u32, attested: Option<(&[u8], &[u8])>) -> Vec<u8> {
        let mut data = Sha256::digest(rp.as_bytes()).to_vec();
        data.push(flags);
        data.extend_from_slice(&count.to_be_bytes());
        if let Some((id, key)) = attested {
            data.extend_from_slice(&[0u8; 16]);
            data.extend_from_slice(&(id.len() as u16).to_be_bytes());
            data.extend_from_slice(id);
            data.extend_from_slice(key);
        }
        data
    }

    fn attestation(format: &str, statement: Value, auth_data: &[u8]) -> String {
        let value = Value::Map(vec![
            (Value::from("fmt"), Value::from(format)),
            (Value::from("attStmt"), statement),
            (Value::from("authData"), Value::Bytes(auth_data.to_vec())),
        ]);
        let mut out = Vec::new();
        ciborium::into_writer(&value, &mut out).expect("cbor");
        encode(&out)
    }

    fn registration(id: &[u8], client: String, object: String) -> RegistrationCredential {
        RegistrationCredential {
            id: encode(id),
            raw_id: encode(id),
            kind: PUBLIC_KEY.into(),
            response: AttestationResponse {
                client_data_json: client,
                attestation_object: object,
                transports: vec!["internal".into()],
            },
        }
    }

    fn assertion(
        id: &[u8],
        client: String,
        data: &[u8],
        signature: &[u8],
    ) -> AuthenticationCredential {
        AuthenticationCredential {
            id: encode(id),
            raw_id: encode(id),
            kind: PUBLIC_KEY.into(),
            response: AssertionResponse {
                client_data_json: client,
                authenticator_data: encode(data),
                signature: encode(signature),
                user_handle: None,
            },
        }
    }

    fn signed(data: &[u8], client: &str) -> Vec<u8> {
        let mut message = data.to_vec();
        message.extend_from_slice(&Sha256::digest(decode(client).expect("client")));
        message
    }

    #[test]
    fn the_relying_party_follows_the_public_url_or_the_public_host() {
        let public = policy();
        assert_eq!(public.rp_id(), Some(RP));
        assert!(public.accepts(ORIGIN));
        assert!(!public.accepts("https://evil.example"));
        assert!(!public.accepts("http://localhost:8080"));
        let host = Policy::new(None, "chat.exemple.fr", true);
        assert_eq!(host.rp_id(), Some("chat.exemple.fr"));
        assert!(host.accepts("https://chat.exemple.fr"));
        let both = Policy::new(Some("https://exemple.fr"), "chat.exemple.fr", true);
        assert!(both.accepts("https://exemple.fr"));
        assert!(both.accepts("https://chat.exemple.fr"));
        let local = Policy::new(None, "127.0.0.1", false);
        assert_eq!(local.rp_id(), Some("localhost"));
        assert!(local.accepts("http://localhost:5173"));
        assert!(!local.accepts("http://localhost.evil.fr"));
        assert!(!local.accepts("http://127.0.0.1:8080"));
        assert!(!Policy::new(None, "127.0.0.1", true).enabled());
        assert!(!Policy::new(None, "192.168.1.20", false).enabled());
        assert!(!Policy::new(Some("http://127.0.0.1:8080"), "127.0.0.1", false).enabled());
        assert!(!Policy::disabled().enabled());
    }

    #[test]
    fn an_es256_passkey_registers_and_then_signs_in() {
        let policy = policy();
        let key = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).expect("key");
        let id = b"credential-es256";
        let challenge = [1u8; 32];
        let client = client_json(CREATE, &challenge, ORIGIN);
        let data = auth(
            RP,
            FLAG_UP | FLAG_UV | FLAG_AT,
            0,
            Some((id, &cose_es256(&key))),
        );
        let registered = verify_registration(
            &policy,
            &registration(
                id,
                client.clone(),
                attestation("none", Value::Map(Vec::new()), &data),
            ),
        )
        .expect("registered");
        assert_eq!(registered.client.challenge, challenge);
        assert_eq!(registered.credential.algorithm, ES256);
        assert_eq!(registered.credential.id, id);
        let login_challenge = [2u8; 32];
        let login_client = client_json(GET, &login_challenge, ORIGIN);
        let login_data = auth(RP, FLAG_UP | FLAG_UV, 4, None);
        let signature: p256::ecdsa::Signature = key.sign(&signed(&login_data, &login_client));
        let read = read_assertion(
            &policy,
            &assertion(
                id,
                login_client.clone(),
                &login_data,
                signature.to_der().as_bytes(),
            ),
        )
        .expect("read");
        assert_eq!(read.client.challenge, login_challenge);
        assert_eq!(read.verify(&policy, &registered.credential.key_cbor), Ok(4));
        let forged = read_assertion(
            &policy,
            &assertion(
                id,
                client_json(GET, &[3u8; 32], ORIGIN),
                &login_data,
                signature.to_der().as_bytes(),
            ),
        )
        .expect("read");
        assert_eq!(
            forged.verify(&policy, &registered.credential.key_cbor),
            Err(Refused("bad signature"))
        );
    }

    #[test]
    fn packed_self_attestation_and_eddsa_are_verified() {
        let policy = policy();
        let key = ed25519_dalek::SigningKey::from_bytes(&[9u8; 32]);
        let id = b"credential-eddsa";
        let client = client_json(CREATE, &[4u8; 32], ORIGIN);
        let data = auth(
            RP,
            FLAG_UP | FLAG_UV | FLAG_AT,
            1,
            Some((id, &cose_eddsa(&key))),
        );
        let good = key.sign(&signed(&data, &client)).to_bytes().to_vec();
        let statement = |sig: Vec<u8>, alg: i64| {
            Value::Map(vec![
                (Value::from("alg"), Value::from(alg)),
                (Value::from("sig"), Value::Bytes(sig)),
            ])
        };
        let registered = verify_registration(
            &policy,
            &registration(
                id,
                client.clone(),
                attestation("packed", statement(good.clone(), EDDSA), &data),
            ),
        )
        .expect("packed");
        assert_eq!(registered.sign_count, 1);
        assert_eq!(registered.credential.algorithm, EDDSA);
        let mut bad = good.clone();
        bad[0] ^= 1;
        assert!(verify_registration(
            &policy,
            &registration(
                id,
                client.clone(),
                attestation("packed", statement(bad, EDDSA), &data)
            ),
        )
        .is_err());
        assert!(verify_registration(
            &policy,
            &registration(
                id,
                client.clone(),
                attestation("packed", statement(good, ES256), &data)
            ),
        )
        .is_err());
        assert!(verify_registration(
            &policy,
            &registration(
                id,
                client,
                attestation("tpm", Value::Map(Vec::new()), &data)
            ),
        )
        .is_err());
    }

    #[test]
    fn an_rs256_passkey_signs_in() {
        let p = rsa::BoxedUint::from_be_slice_vartime(&hex::decode(RSA_P).expect("p"));
        let q = rsa::BoxedUint::from_be_slice_vartime(&hex::decode(RSA_Q).expect("q"));
        let private =
            rsa::PrivateKey::from_p_q(p, q, rsa::BoxedUint::from(65_537u32)).expect("rsa");
        let public = rsa::PublicKey::from(&private);
        use rsa::traits::PublicKeyParts;
        let value = Value::Map(vec![
            (Value::from(1), Value::from(3)),
            (Value::from(3), Value::from(RS256)),
            (
                Value::from(-1),
                Value::Bytes(public.n().to_be_bytes().to_vec()),
            ),
            (
                Value::from(-2),
                Value::Bytes(public.e().to_be_bytes().to_vec()),
            ),
        ]);
        let mut cose = Vec::new();
        ciborium::into_writer(&value, &mut cose).expect("cbor");
        let (_, alg) = CoseKey::parse(&cose).expect("parse");
        assert_eq!(alg, RS256);
        let policy = policy();
        let client = client_json(GET, &[5u8; 32], ORIGIN);
        let data = auth(RP, FLAG_UP | FLAG_UV, 9, None);
        let signer = rsa::pkcs1v15::SigningKey::<rsa::sha2::Sha256>::new(private);
        let signature = rsa::signature::Signer::sign(&signer, &signed(&data, &client));
        let bytes: Box<[u8]> = rsa::signature::SignatureEncoding::to_bytes(&signature);
        let read =
            read_assertion(&policy, &assertion(b"rsa", client, &data, &bytes)).expect("read");
        assert_eq!(read.verify(&policy, &cose), Ok(9));
    }

    #[test]
    fn origin_type_flags_and_relying_party_are_strict() {
        let policy = policy();
        let key = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).expect("key");
        let id = b"credential";
        let cose = cose_es256(&key);
        let none = || Value::Map(Vec::new());
        let attempt = |client: String, data: Vec<u8>| {
            verify_registration(
                &policy,
                &registration(id, client, attestation("none", none(), &data)),
            )
            .map(|_| ())
        };
        let good_data = auth(RP, FLAG_UP | FLAG_UV | FLAG_AT, 0, Some((id, &cose)));
        assert_eq!(
            attempt(
                client_json(CREATE, &[1u8; 32], "https://evil.example"),
                good_data.clone()
            ),
            Err(Refused("origin not allowed"))
        );
        assert_eq!(
            attempt(client_json(GET, &[1u8; 32], ORIGIN), good_data.clone()),
            Err(Refused("unexpected ceremony type"))
        );
        assert_eq!(
            attempt(client_json(CREATE, &[1u8; 16], ORIGIN), good_data.clone()),
            Err(Refused("invalid challenge"))
        );
        assert_eq!(
            attempt(
                client_json(CREATE, &[1u8; 32], ORIGIN),
                auth(
                    "evil.example",
                    FLAG_UP | FLAG_UV | FLAG_AT,
                    0,
                    Some((id, &cose))
                )
            ),
            Err(Refused("relying party mismatch"))
        );
        assert_eq!(
            attempt(
                client_json(CREATE, &[1u8; 32], ORIGIN),
                auth(RP, FLAG_UP | FLAG_AT, 0, Some((id, &cose)))
            ),
            Err(Refused("user not verified"))
        );
        assert_eq!(
            attempt(
                client_json(CREATE, &[1u8; 32], ORIGIN),
                auth(RP, FLAG_UV | FLAG_AT, 0, Some((id, &cose)))
            ),
            Err(Refused("user not present"))
        );
        let mut trailing = good_data.clone();
        trailing.push(0);
        assert_eq!(
            attempt(client_json(CREATE, &[1u8; 32], ORIGIN), trailing),
            Err(Refused("trailing authenticator data"))
        );
        let cross = encode(
            serde_json::json!({
                "type": CREATE,
                "challenge": encode(&[1u8; 32]),
                "origin": ORIGIN,
                "crossOrigin": true
            })
            .to_string()
            .as_bytes(),
        );
        assert_eq!(
            attempt(cross, good_data),
            Err(Refused("cross-origin ceremony"))
        );
    }

    fn der(tag: u8, content: &[u8]) -> Vec<u8> {
        let mut out = vec![tag];
        if content.len() < 0x80 {
            out.push(content.len() as u8);
        } else {
            out.push(0x81);
            out.push(content.len() as u8);
        }
        out.extend_from_slice(content);
        out
    }

    fn certificate(key: &p256::ecdsa::SigningKey) -> Vec<u8> {
        let mut spki =
            hex::decode("3059301306072a8648ce3d020106082a8648ce3d030107034200").expect("prefix");
        spki.extend_from_slice(&key.verifying_key().to_sec1_bytes());
        let mut tbs = der(0xa0, &der(0x02, &[2]));
        tbs.extend(der(0x02, &[1]));
        for _ in 0..4 {
            tbs.extend(der(0x30, &[]));
        }
        tbs.extend(spki);
        let mut body = der(0x30, &tbs);
        body.extend(der(0x30, &[]));
        body.extend(der(0x03, &[0]));
        der(0x30, &body)
    }

    #[test]
    fn packed_attestation_with_a_certificate_uses_the_certificate_key() {
        use p256::ecdsa::signature::Signer;
        let policy = policy();
        let credential_key = p256::ecdsa::SigningKey::from_slice(&[7u8; 32]).expect("key");
        let attestation_key = p256::ecdsa::SigningKey::from_slice(&[8u8; 32]).expect("key");
        let id = b"credential-x5c";
        let client = client_json(CREATE, &[6u8; 32], ORIGIN);
        let data = auth(
            RP,
            FLAG_UP | FLAG_UV | FLAG_AT,
            0,
            Some((id, &cose_es256(&credential_key))),
        );
        let signed_message = signed(&data, &client);
        let statement = |signer: &p256::ecdsa::SigningKey| {
            let signature: p256::ecdsa::Signature = signer.sign(&signed_message);
            Value::Map(vec![
                (Value::from("alg"), Value::from(ES256)),
                (
                    Value::from("sig"),
                    Value::Bytes(signature.to_der().as_bytes().to_vec()),
                ),
                (
                    Value::from("x5c"),
                    Value::Array(vec![Value::Bytes(certificate(&attestation_key))]),
                ),
            ])
        };
        assert!(verify_registration(
            &policy,
            &registration(
                id,
                client.clone(),
                attestation("packed", statement(&attestation_key), &data)
            ),
        )
        .is_ok());
        assert!(verify_registration(
            &policy,
            &registration(
                id,
                client,
                attestation("packed", statement(&credential_key), &data)
            ),
        )
        .is_err());
        assert!(certificate_key(&[0x30, 0x05, 0x01]).is_err());
    }

    #[test]
    fn base64_variants_and_challenge_keys_are_stable() {
        assert_eq!(decode("AQID").expect("plain"), vec![1, 2, 3]);
        assert_eq!(decode("-_8=").expect("padded"), vec![0xfb, 0xff]);
        assert_eq!(decode("+/8").expect("standard"), vec![0xfb, 0xff]);
        assert!(decode("***").is_err());
        assert_eq!(challenge_key(&[0u8; 32]).len(), 64);
        assert_eq!(
            user_handle(rcord_proto::ids::UserId::from_u64(42)),
            b"42".to_vec()
        );
    }
}
