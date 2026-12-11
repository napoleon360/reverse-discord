pub mod activity;
pub mod atproto;
pub mod dns;
pub mod domain;
pub mod link;
pub mod page;
pub mod providers;
pub mod registry;
pub mod steam;

use crate::storage::unfurl::Network;
use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload};
use aes_gcm::Aes256Gcm;
use hkdf::Hkdf;
use hmac::{Hmac, Mac};
use rand::RngCore;
use rcord_proto::connections::{
    is_reddit_name, ConnectionProvider, ConnectionProviderInfo, ProviderMethod,
};
use rcord_proto::e2ee::{decode_base64url, encode_base64url};
use rcord_proto::ids::UserId;
use reqwest::Url;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::time::Duration;

pub const PUBLIC_URL_VAR: &str = "RCORD_PUBLIC_URL";
pub const ENC_KEY_VAR: &str = "RCORD_OAUTH_ENC_KEY";
pub const RIOT_REGION_VAR: &str = "RCORD_OAUTH_RIOT_REGION";
pub const BATTLENET_REGION_VAR: &str = "RCORD_OAUTH_BATTLENET_REGION";
pub const REDDIT_USERNAME_VAR: &str = "RCORD_OAUTH_REDDIT_USERNAME";
pub const ROUTE_PREFIX: &str = "/api/v1/connections";
pub const CALLBACK_ROUTE: &str = "/api/v1/connections/{provider}/callback";
pub const COOKIE_PREFIX: &str = "rcord_oauth_";
pub const SEALED_PREFIX: &str = "enc2:";
pub const LEGACY_SEALED_PREFIX: &str = "enc1:";
pub const ACTIVITY_EVERY: Duration = Duration::from_secs(30);
const KEY_MIN_BYTES: usize = 32;
const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 12;
const TAG_BYTES: usize = 16;
const SEALED_MAX_CHARS: usize = 16 * 1024;
const KEY_SALT: &[u8] = b"rcord connections salt v1";
const SEAL_INFO: &[u8] = b"rcord user_connections tokens aes-256-gcm";
const STATE_INFO: &[u8] = b"rcord connection flows hmac-sha256";
const STATE_CONTEXT: &str = "rcord-state-v1";
const PKCE_CONTEXT: &str = "rcord-pkce-v1";
const RANDOM_BYTES: usize = 32;

type HmacSha256 = Hmac<Sha256>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credentials {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Clone)]
pub struct ConnectionService {
    public_url: Option<String>,
    secure_cookie: bool,
    sealing: Option<[u8; KEY_BYTES]>,
    state_key: [u8; KEY_BYTES],
    credentials: HashMap<ConnectionProvider, Credentials>,
    pub dns: dns::Resolver,
    pub web: Network,
    pub activity_every: Duration,
    pub riot_region: RiotRegion,
    pub battlenet_region: BattlenetRegion,
    pub reddit_owner: Option<String>,
    pub bluesky_enabled: bool,
    pub atproto_plain_origin: bool,
}

impl Default for ConnectionService {
    fn default() -> Self {
        Self {
            public_url: None,
            secure_cookie: true,
            sealing: None,
            state_key: random_key(),
            credentials: HashMap::new(),
            dns: dns::Resolver::new(None),
            web: Network::Public,
            activity_every: ACTIVITY_EVERY,
            riot_region: RiotRegion::default(),
            battlenet_region: BattlenetRegion::default(),
            reddit_owner: None,
            bluesky_enabled: false,
            atproto_plain_origin: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RiotRegion {
    #[default]
    Europe,
    Americas,
    Asia,
}

impl RiotRegion {
    pub const ALL: [RiotRegion; 3] = [Self::Europe, Self::Americas, Self::Asia];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Europe => "europe",
            Self::Americas => "americas",
            Self::Asia => "asia",
        }
    }

    pub fn parse(raw: &str) -> anyhow::Result<Self> {
        let value = raw.trim().to_ascii_lowercase();
        if value.is_empty() {
            return Ok(Self::default());
        }
        Self::ALL
            .into_iter()
            .find(|region| region.as_str() == value)
            .ok_or_else(|| {
                anyhow::anyhow!(
                    "{RIOT_REGION_VAR} must be europe, americas or asia (empty means europe)"
                )
            })
    }

    pub fn account_url(self) -> String {
        format!(
            "https://{}.api.riotgames.com/riot/account/v1/accounts/me",
            self.as_str()
        )
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BattlenetRegion {
    #[default]
    Eu,
    Us,
    Apac,
}

impl BattlenetRegion {
    pub const ALL: [BattlenetRegion; 3] = [Self::Eu, Self::Us, Self::Apac];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eu => "eu",
            Self::Us => "us",
            Self::Apac => "apac",
        }
    }

    pub fn parse(raw: &str) -> anyhow::Result<Self> {
        let value = raw.trim().to_ascii_lowercase();
        if value.is_empty() {
            return Ok(Self::default());
        }
        Self::ALL
            .into_iter()
            .find(|region| region.as_str() == value)
            .ok_or_else(|| {
                anyhow::anyhow!("{BATTLENET_REGION_VAR} must be eu, us or apac (empty means eu)")
            })
    }
}

pub fn parse_reddit_owner(raw: &str) -> anyhow::Result<Option<String>> {
    let name = raw
        .trim()
        .trim_start_matches("/u/")
        .trim_start_matches("u/");
    if name.is_empty() {
        return Ok(None);
    }
    anyhow::ensure!(
        is_reddit_name(name),
        "{REDDIT_USERNAME_VAR} must be the Reddit user name of the instance operator, such as alice"
    );
    Ok(Some(name.to_string()))
}

pub fn parse_flag(name: &str, raw: &str) -> anyhow::Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "0" | "false" | "no" | "off" => Ok(false),
        "1" | "true" | "yes" | "on" => Ok(true),
        _ => Err(anyhow::anyhow!("{name} must be true or false")),
    }
}

fn random_key() -> [u8; KEY_BYTES] {
    let mut key = [0u8; KEY_BYTES];
    rand::thread_rng().fill_bytes(&mut key);
    key
}

pub fn random_token() -> String {
    let mut bytes = [0u8; RANDOM_BYTES];
    rand::thread_rng().fill_bytes(&mut bytes);
    encode_base64url(&bytes)
}

pub fn digest(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

fn derive(source: &str, info: &[u8]) -> [u8; KEY_BYTES] {
    let mut key = [0u8; KEY_BYTES];
    Hkdf::<Sha256>::new(Some(KEY_SALT), source.as_bytes())
        .expand(info, &mut key)
        .expect("32 bytes fit in an HKDF-SHA256 output");
    key
}

pub fn parse_public_url(raw: &str) -> anyhow::Result<Option<String>> {
    let text = raw.trim().trim_end_matches('/');
    if text.is_empty() {
        return Ok(None);
    }
    let url = Url::parse(text)
        .map_err(|_| anyhow::anyhow!("{PUBLIC_URL_VAR} must be an absolute https:// address"))?;
    let loopback = matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"));
    let scheme_ok = url.scheme() == "https" || (url.scheme() == "http" && loopback);
    anyhow::ensure!(
        scheme_ok
            && url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none()
            && (url.path() == "/" || url.path().is_empty()),
        "{PUBLIC_URL_VAR} must be the bare https:// origin of this server (plain http only on the loopback interface)"
    );
    Ok(Some(url.origin().ascii_serialization()))
}

pub fn parse_enc_key(raw: &str) -> anyhow::Result<Option<String>> {
    let key = raw.trim();
    if key.is_empty() {
        return Ok(None);
    }
    anyhow::ensure!(
        key.len() >= KEY_MIN_BYTES,
        "{ENC_KEY_VAR} must be at least {KEY_MIN_BYTES} bytes long (openssl rand -hex 32)"
    );
    Ok(Some(key.to_string()))
}

fn credential_var(provider: ConnectionProvider, suffix: &str) -> String {
    format!(
        "RCORD_OAUTH_{}_{suffix}",
        provider.as_str().to_ascii_uppercase()
    )
}

pub fn credential_vars(provider: ConnectionProvider) -> (String, String) {
    (
        credential_var(provider, registry::id_var(provider)),
        credential_var(provider, "CLIENT_SECRET"),
    )
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Column {
    Access,
    Refresh,
    Dpop,
}

impl Column {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Access => "access",
            Self::Refresh => "refresh",
            Self::Dpop => "dpop",
        }
    }
}

pub fn token_aad(
    user_id: UserId,
    provider: ConnectionProvider,
    column: Column,
    external_id: &str,
) -> Vec<u8> {
    format!(
        "{}|{}|{}|{external_id}",
        user_id.as_u64(),
        provider.as_str(),
        column.as_str()
    )
    .into_bytes()
}

pub fn legacy_token_aad(
    user_id: UserId,
    provider: ConnectionProvider,
    external_id: &str,
) -> Vec<u8> {
    format!("{}|{}|{external_id}", user_id.as_u64(), provider.as_str()).into_bytes()
}

pub fn flow_aad(user_id: UserId, provider: ConnectionProvider, purpose: &str) -> Vec<u8> {
    format!("{}|{}|{purpose}", user_id.as_u64(), provider.as_str()).into_bytes()
}

pub fn claim_code() -> String {
    let alphabet = rcord_proto::connections::CLAIM_CODE_ALPHABET;
    let length = rcord_proto::connections::CLAIM_CODE_GROUPS
        * rcord_proto::connections::CLAIM_CODE_GROUP_CHARS;
    let mut bytes = vec![0u8; length];
    rand::thread_rng().fill_bytes(&mut bytes);
    bytes
        .iter()
        .map(|byte| char::from(alphabet[usize::from(*byte) % alphabet.len()]))
        .collect()
}

impl ConnectionService {
    pub fn configure(
        public_url: Option<&str>,
        enc_key: Option<&str>,
        credentials: Vec<(ConnectionProvider, Credentials)>,
    ) -> anyhow::Result<Self> {
        let public_url = match public_url {
            Some(raw) => parse_public_url(raw)?,
            None => None,
        };
        let enc_key = match enc_key {
            Some(raw) => parse_enc_key(raw)?,
            None => None,
        };
        let secure_cookie = public_url
            .as_deref()
            .is_none_or(|url| url.starts_with("https://"));
        Ok(Self {
            public_url,
            secure_cookie,
            sealing: enc_key.as_deref().map(|key| derive(key, SEAL_INFO)),
            state_key: enc_key
                .as_deref()
                .map_or_else(random_key, |key| derive(key, STATE_INFO)),
            credentials: credentials
                .into_iter()
                .filter(|(provider, credentials)| {
                    *provider != ConnectionProvider::Domain
                        && (!credentials.client_id.trim().is_empty()
                            || !credentials.client_secret.trim().is_empty())
                })
                .map(|(provider, credentials)| {
                    (
                        provider,
                        Credentials {
                            client_id: credentials.client_id.trim().to_string(),
                            client_secret: credentials.client_secret.trim().to_string(),
                        },
                    )
                })
                .collect(),
            dns: dns::Resolver::new(None),
            web: Network::Public,
            activity_every: ACTIVITY_EVERY,
            riot_region: RiotRegion::default(),
            battlenet_region: BattlenetRegion::default(),
            reddit_owner: None,
            bluesky_enabled: false,
            atproto_plain_origin: false,
        })
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let read = |name: &str| std::env::var(name).unwrap_or_default();
        let credentials = ConnectionProvider::ALL
            .into_iter()
            .filter(|provider| {
                registry::spec(*provider).is_some() || *provider == ConnectionProvider::Steam
            })
            .map(|provider| {
                let (id, secret) = credential_vars(provider);
                (
                    provider,
                    Credentials {
                        client_id: read(&id),
                        client_secret: read(&secret),
                    },
                )
            })
            .collect();
        let mut service = Self::configure(
            Some(&read(PUBLIC_URL_VAR)),
            Some(&read(ENC_KEY_VAR)),
            credentials,
        )?;
        service.dns = dns::Resolver::from_env()?;
        service.riot_region = RiotRegion::parse(&read(RIOT_REGION_VAR))?;
        service.battlenet_region = BattlenetRegion::parse(&read(BATTLENET_REGION_VAR))?;
        service.reddit_owner = parse_reddit_owner(&read(REDDIT_USERNAME_VAR))?;
        service.bluesky_enabled = parse_flag(
            atproto::BLUESKY_ENABLED_VAR,
            &read(atproto::BLUESKY_ENABLED_VAR),
        )?;
        Ok(service)
    }

    pub fn public_url(&self) -> Option<&str> {
        self.public_url.as_deref()
    }

    pub fn seals(&self) -> bool {
        self.sealing.is_some()
    }

    pub fn secure_cookie(&self) -> bool {
        self.secure_cookie
    }

    pub fn credentials(&self, provider: ConnectionProvider) -> Option<&Credentials> {
        self.credentials.get(&provider)
    }

    pub fn available(&self, provider: ConnectionProvider) -> bool {
        let credentials = self.credentials.get(&provider);
        match provider.method() {
            ProviderMethod::Domain => self.dns.server().is_some(),
            ProviderMethod::Openid => {
                self.public_url.is_some()
                    && credentials.is_some_and(|found| !found.client_secret.is_empty())
            }
            ProviderMethod::Oauth2 => {
                let secret_required =
                    registry::spec(provider).is_none_or(|spec| spec.secret_required);
                self.public_url.is_some()
                    && self.sealing.is_some()
                    && registry::spec(provider).is_some()
                    && credentials.is_some_and(|found| {
                        !found.client_id.is_empty()
                            && (!secret_required || !found.client_secret.is_empty())
                    })
            }
            ProviderMethod::Atproto => {
                self.bluesky_enabled
                    && self.sealing.is_some()
                    && self
                        .public_url
                        .as_deref()
                        .is_some_and(|url| url.starts_with("https://") || self.atproto_plain_origin)
            }
        }
    }

    pub fn reddit_agent(&self) -> String {
        let version = env!("CARGO_PKG_VERSION");
        match self.reddit_owner.as_deref() {
            Some(owner) => format!("web:rcord:{version} (by /u/{owner})"),
            None => format!("web:rcord:{version} (self-hosted rcord instance)"),
        }
    }

    pub fn providers(&self) -> Vec<ConnectionProviderInfo> {
        ConnectionProvider::ALL
            .into_iter()
            .map(|provider| {
                let available = self.available(provider);
                ConnectionProviderInfo {
                    provider,
                    method: provider.method(),
                    category: provider.category(),
                    available,
                    refreshable: available,
                    activity: provider.activity() && available,
                }
            })
            .collect()
    }

    pub fn missing(&self) -> Vec<&'static str> {
        ConnectionProvider::ALL
            .into_iter()
            .filter(|provider| !self.available(*provider))
            .map(ConnectionProvider::as_str)
            .collect()
    }

    pub fn redirect_uri(&self, provider: ConnectionProvider) -> Option<String> {
        self.public_url
            .as_deref()
            .map(|base| format!("{base}{ROUTE_PREFIX}/{}/callback", provider.as_str()))
    }

    pub fn cookie_name(provider: ConnectionProvider) -> String {
        format!("{COOKIE_PREFIX}{}", provider.as_str())
    }

    pub fn binding_cookie(
        &self,
        provider: ConnectionProvider,
        value: &str,
        max_age: i64,
    ) -> String {
        let secure = if self.secure_cookie { "; Secure" } else { "" };
        format!(
            "{}={value}; Path={ROUTE_PREFIX}/; Max-Age={max_age}; HttpOnly; SameSite=Lax{secure}",
            Self::cookie_name(provider)
        )
    }

    fn mac(&self) -> HmacSha256 {
        <HmacSha256 as Mac>::new_from_slice(&self.state_key).expect("HMAC takes any key size")
    }

    fn state_signature(
        &self,
        nonce: &str,
        user_id: UserId,
        provider: ConnectionProvider,
        expires_at: i64,
    ) -> Vec<u8> {
        let mut mac = self.mac();
        mac.update(
            format!(
                "{STATE_CONTEXT}|{nonce}|{}|{}|{expires_at}",
                user_id.as_u64(),
                provider.as_str()
            )
            .as_bytes(),
        );
        mac.finalize().into_bytes().to_vec()
    }

    pub fn signed_state(
        &self,
        nonce: &str,
        user_id: UserId,
        provider: ConnectionProvider,
        expires_at: i64,
    ) -> String {
        format!(
            "{nonce}.{}",
            encode_base64url(&self.state_signature(nonce, user_id, provider, expires_at))
        )
    }

    pub fn state_matches(
        &self,
        nonce: &str,
        signature: &str,
        user_id: UserId,
        provider: ConnectionProvider,
        expires_at: i64,
    ) -> bool {
        let Some(given) = decode_base64url(signature) else {
            return false;
        };
        constant_time_eq(
            &given,
            &self.state_signature(nonce, user_id, provider, expires_at),
        )
    }

    pub fn pkce_verifier(&self, nonce: &str) -> String {
        let mut mac = self.mac();
        mac.update(format!("{PKCE_CONTEXT}|{nonce}").as_bytes());
        encode_base64url(&mac.finalize().into_bytes())
    }

    pub fn seal(&self, aad: &[u8], plain: &str) -> anyhow::Result<String> {
        let key = self
            .sealing
            .ok_or_else(|| anyhow::anyhow!("{ENC_KEY_VAR} is not set: tokens cannot be stored"))?;
        let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow::anyhow!("AES key"))?;
        let mut nonce = [0u8; NONCE_BYTES];
        rand::thread_rng().fill_bytes(&mut nonce);
        let sealed = cipher
            .encrypt(
                &Nonce::<Aes256Gcm>::from(nonce),
                Payload {
                    msg: plain.as_bytes(),
                    aad,
                },
            )
            .map_err(|_| anyhow::anyhow!("the token could not be encrypted"))?;
        let mut bytes = Vec::with_capacity(NONCE_BYTES + sealed.len());
        bytes.extend_from_slice(&nonce);
        bytes.extend_from_slice(&sealed);
        Ok(format!("{SEALED_PREFIX}{}", hex::encode(bytes)))
    }

    pub fn seal_token(
        &self,
        user_id: UserId,
        provider: ConnectionProvider,
        column: Column,
        external_id: &str,
        plain: &str,
    ) -> anyhow::Result<String> {
        self.seal(&token_aad(user_id, provider, column, external_id), plain)
    }

    pub fn open_token(
        &self,
        user_id: UserId,
        provider: ConnectionProvider,
        column: Column,
        external_id: &str,
        stored: &str,
    ) -> Option<String> {
        if stored.starts_with(LEGACY_SEALED_PREFIX) {
            if column == Column::Dpop {
                return None;
            }
            return self.open_prefixed(
                &legacy_token_aad(user_id, provider, external_id),
                stored,
                LEGACY_SEALED_PREFIX,
            );
        }
        self.open(&token_aad(user_id, provider, column, external_id), stored)
    }

    pub fn open(&self, aad: &[u8], stored: &str) -> Option<String> {
        self.open_prefixed(aad, stored, SEALED_PREFIX)
    }

    fn open_prefixed(&self, aad: &[u8], stored: &str, prefix: &str) -> Option<String> {
        let key = self.sealing?;
        let encoded = stored.strip_prefix(prefix)?;
        if encoded.len() > SEALED_MAX_CHARS {
            return None;
        }
        let bytes = hex::decode(encoded).ok()?;
        if bytes.len() < NONCE_BYTES + TAG_BYTES {
            return None;
        }
        let (nonce, sealed) = bytes.split_at(NONCE_BYTES);
        let nonce: [u8; NONCE_BYTES] = nonce.try_into().ok()?;
        let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
        let plain = cipher
            .decrypt(
                &Nonce::<Aes256Gcm>::from(nonce),
                Payload { msg: sealed, aad },
            )
            .ok()?;
        String::from_utf8(plain).ok()
    }
}

pub fn pkce_challenge(verifier: &str) -> String {
    encode_base64url(&Sha256::digest(verifier.as_bytes()))
}

pub fn cookie_value(headers: &axum::http::HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(axum::http::header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.trim().to_string())
        .filter(|value| !value.is_empty() && value.len() <= 128)
}

pub fn same_digest(stored: &[u8], value: &str) -> bool {
    constant_time_eq(stored, &digest(value))
}

pub fn unix_of_rfc3339(raw: &str) -> Option<i64> {
    let text = raw.trim();
    let bytes = text.as_bytes();
    if bytes.len() < 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
    {
        return None;
    }
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = text.get(range)?;
        part.bytes()
            .all(|byte| byte.is_ascii_digit())
            .then(|| part.parse().ok())
            .flatten()
    };
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    if bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut rest = &text[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        rest = &fraction[digits..];
    }
    let offset = match rest {
        "Z" | "z" => 0,
        zone if zone.len() == 6
            && matches!(zone.as_bytes()[0], b'+' | b'-')
            && zone.as_bytes()[3] == b':' =>
        {
            let hours: i64 = zone.get(1..3)?.parse().ok()?;
            let minutes: i64 = zone.get(4..6)?.parse().ok()?;
            let total = hours * 3_600 + minutes * 60;
            if zone.starts_with('-') {
                -total
            } else {
                total
            }
        }
        _ => return None,
    };
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let year_of_era = shifted_year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second - offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn service() -> ConnectionService {
        ConnectionService::configure(
            Some("https://chat.example.org/"),
            Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
            vec![
                (
                    ConnectionProvider::Github,
                    Credentials {
                        client_id: "gh-id".into(),
                        client_secret: "gh-secret".into(),
                    },
                ),
                (
                    ConnectionProvider::Spotify,
                    Credentials {
                        client_id: "sp-id".into(),
                        client_secret: String::new(),
                    },
                ),
                (
                    ConnectionProvider::Twitch,
                    Credentials {
                        client_id: "tw-id".into(),
                        client_secret: String::new(),
                    },
                ),
            ],
        )
        .expect("service")
    }

    #[test]
    fn providers_are_available_only_when_fully_configured() {
        let service = service();
        assert!(service.available(ConnectionProvider::Github));
        assert!(
            service.available(ConnectionProvider::Spotify),
            "PKCE without secret"
        );
        assert!(
            !service.available(ConnectionProvider::Twitch),
            "Twitch needs its secret"
        );
        assert!(
            !service.available(ConnectionProvider::Steam),
            "no Web API key"
        );
        assert!(
            !service.available(ConnectionProvider::Domain),
            "no resolver in tests"
        );
        assert_eq!(
            service.redirect_uri(ConnectionProvider::Github).as_deref(),
            Some("https://chat.example.org/api/v1/connections/github/callback")
        );
        let unkeyed = ConnectionService::configure(
            Some("https://chat.example.org"),
            None,
            vec![(
                ConnectionProvider::Github,
                Credentials {
                    client_id: "gh-id".into(),
                    client_secret: "gh-secret".into(),
                },
            )],
        )
        .expect("unkeyed");
        assert!(
            !unkeyed.available(ConnectionProvider::Github),
            "no encryption key, no token-storing provider"
        );
        assert!(ConnectionService::default()
            .providers()
            .iter()
            .all(|info| !info.available));
    }

    #[test]
    fn riot_needs_its_secret_and_reads_a_known_region() {
        let configured = |secret: &str| {
            ConnectionService::configure(
                Some("https://chat.example.org"),
                Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
                vec![(
                    ConnectionProvider::Riot,
                    Credentials {
                        client_id: "riot-id".into(),
                        client_secret: secret.into(),
                    },
                )],
            )
            .expect("service")
        };
        assert!(configured("riot-secret").available(ConnectionProvider::Riot));
        assert!(
            !configured("  ").available(ConnectionProvider::Riot),
            "RSO always authenticates the client"
        );
        assert!(!ConnectionService::default().available(ConnectionProvider::Riot));
        assert_eq!(configured("s").riot_region, RiotRegion::Europe);
        assert_eq!(
            credential_vars(ConnectionProvider::Riot),
            (
                "RCORD_OAUTH_RIOT_CLIENT_ID".to_string(),
                "RCORD_OAUTH_RIOT_CLIENT_SECRET".to_string()
            )
        );
        assert_eq!(RiotRegion::parse("").expect("empty"), RiotRegion::Europe);
        assert_eq!(RiotRegion::parse("  ").expect("blank"), RiotRegion::Europe);
        assert_eq!(
            RiotRegion::parse(" Americas ").expect("americas"),
            RiotRegion::Americas
        );
        assert_eq!(RiotRegion::parse("asia").expect("asia"), RiotRegion::Asia);
        for refused in ["sea", "euw", "europe-west", "na1", "ap"] {
            assert!(RiotRegion::parse(refused).is_err(), "{refused}");
        }
        assert_eq!(
            RiotRegion::Asia.account_url(),
            "https://asia.api.riotgames.com/riot/account/v1/accounts/me"
        );
    }

    #[test]
    fn public_urls_are_https_origins_or_loopback() {
        assert_eq!(
            parse_public_url("https://Chat.Example.org/")
                .expect("ok")
                .as_deref(),
            Some("https://chat.example.org")
        );
        assert_eq!(
            parse_public_url("http://127.0.0.1:8080")
                .expect("ok")
                .as_deref(),
            Some("http://127.0.0.1:8080")
        );
        assert_eq!(parse_public_url("  ").expect("empty"), None);
        for refused in [
            "http://chat.example.org",
            "https://chat.example.org/rcord",
            "https://user:pw@chat.example.org",
            "https://chat.example.org/?next=x",
            "chat.example.org",
            "javascript:alert(1)",
        ] {
            assert!(parse_public_url(refused).is_err(), "{refused}");
        }
        assert!(parse_enc_key("short").is_err());
    }

    #[test]
    fn tokens_are_sealed_and_bound_to_their_connection() {
        let service = service();
        let alice = UserId::from_u64(1);
        let github = ConnectionProvider::Github;
        let aad = token_aad(alice, github, Column::Access, "583231");
        assert_eq!(aad, b"1|github|access|583231".to_vec());
        let sealed = service.seal(&aad, "gho_secret_token").expect("sealed");
        assert!(sealed.starts_with(SEALED_PREFIX));
        assert!(!sealed.contains("gho_secret_token"));
        assert_eq!(
            service.open(&aad, &sealed).as_deref(),
            Some("gho_secret_token")
        );
        let other = token_aad(UserId::from_u64(2), github, Column::Access, "583231");
        assert_eq!(
            service.open(&other, &sealed),
            None,
            "another account cannot open it"
        );
        for column in [Column::Refresh, Column::Dpop] {
            assert_eq!(
                service.open_token(alice, github, column, "583231", &sealed),
                None,
                "an access token does not open as {column:?}"
            );
        }
        assert_eq!(
            service
                .open_token(alice, github, Column::Access, "583231", &sealed)
                .as_deref(),
            Some("gho_secret_token")
        );
        assert_eq!(
            service.open(&aad, "gho_secret_token"),
            None,
            "plaintext is never accepted"
        );
        let legacy = service
            .seal(&legacy_token_aad(alice, github, "583231"), "gho_legacy")
            .expect("legacy")
            .replacen(SEALED_PREFIX, LEGACY_SEALED_PREFIX, 1);
        for column in [Column::Access, Column::Refresh] {
            assert_eq!(
                service
                    .open_token(alice, github, column, "583231", &legacy)
                    .as_deref(),
                Some("gho_legacy"),
                "{column:?}"
            );
        }
        assert_eq!(
            service.open_token(alice, github, Column::Dpop, "583231", &legacy),
            None
        );
        assert!(ConnectionService::default().seal(&aad, "x").is_err());
        let code = claim_code();
        assert_eq!(code.len(), 24);
        assert!(rcord_proto::connections::claim_code_text(&code).is_some());
        assert_ne!(code, claim_code());
    }

    #[test]
    fn states_are_signed_over_the_whole_flow() {
        let service = service();
        let user = UserId::from_u64(7);
        let state = service.signed_state("nonce", user, ConnectionProvider::Github, 100);
        let (nonce, signature) = state.split_once('.').expect("two parts");
        assert!(service.state_matches(nonce, signature, user, ConnectionProvider::Github, 100));
        assert!(!service.state_matches(
            nonce,
            signature,
            UserId::from_u64(8),
            ConnectionProvider::Github,
            100
        ));
        assert!(!service.state_matches(nonce, signature, user, ConnectionProvider::Spotify, 100));
        assert!(!service.state_matches(nonce, signature, user, ConnectionProvider::Github, 101));
        assert!(!service.state_matches("other", signature, user, ConnectionProvider::Github, 100));
        let verifier = service.pkce_verifier("nonce");
        assert_eq!(verifier.len(), 43);
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        let cookie = service.binding_cookie(ConnectionProvider::Github, "abc", 600);
        assert!(cookie.contains("HttpOnly"));
        assert!(cookie.contains("SameSite=Lax"));
        assert!(cookie.contains("Secure"));
        assert!(cookie.contains("Path=/api/v1/connections/"));
    }

    #[test]
    fn rfc3339_dates_become_unix_seconds() {
        assert_eq!(unix_of_rfc3339("2020-04-06T00:00:00Z"), Some(1_586_131_200));
        assert_eq!(unix_of_rfc3339("2011-01-25T18:44:36Z"), Some(1_295_981_076));
        assert_eq!(
            unix_of_rfc3339("2016-12-14T20:32:28.735216Z"),
            Some(1_481_747_548)
        );
        assert_eq!(
            unix_of_rfc3339("2020-04-06T02:00:00+02:00"),
            Some(1_586_131_200)
        );
        assert_eq!(unix_of_rfc3339("2000-02-29T00:00:00Z"), Some(951_782_400));
        assert_eq!(unix_of_rfc3339("1969-12-31T23:59:59Z"), Some(-1));
        for refused in [
            "",
            "2020-04-06",
            "2020-13-01T00:00:00Z",
            "2020-04-06T00:00:00",
            "hier",
        ] {
            assert_eq!(unix_of_rfc3339(refused), None, "{refused}");
        }
    }
}
