use anyhow::{bail, Context};
use hmac::{Hmac, Mac};
use rcord_proto::ids::UserId;
use rcord_proto::voice::{constant_time_eq, TurnCredentials};
use sha1::Sha1;

pub const URLS_VAR: &str = "RCORD_TURN_URLS";
pub const SECRET_VAR: &str = "RCORD_TURN_SECRET";
pub const TTL_VAR: &str = "RCORD_TURN_TTL_SECS";
pub const URLS_MAX: usize = 4;
pub const URL_MAX_CHARS: usize = 256;
pub const SECRET_MIN_BYTES: usize = 32;
pub const TTL_MIN_SECS: u64 = 60;
pub const TTL_MAX_SECS: u64 = 172_800;
pub const DEFAULT_TTL_SECS: u64 = 86_400;

const SCHEMES: [&str; 2] = ["turn:", "turns:"];
const TRANSPORTS: [&str; 2] = ["udp", "tcp"];
const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[derive(Clone, Default)]
pub struct TurnService {
    urls: Vec<String>,
    secret: Vec<u8>,
    ttl_secs: u64,
}

impl std::fmt::Debug for TurnService {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("TurnService")
            .field("urls", &self.urls)
            .field("ttl_secs", &self.ttl_secs)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnCheck {
    Valid,
    Expired,
    Forged,
    Malformed,
}

impl TurnService {
    pub fn disabled() -> Self {
        Self::default()
    }

    pub fn new(urls: Vec<String>, secret: &str, ttl_secs: u64) -> anyhow::Result<Self> {
        if urls.is_empty() {
            bail!("{URLS_VAR} must list at least one turn: or turns: address");
        }
        if secret.len() < SECRET_MIN_BYTES {
            bail!("{SECRET_VAR} must hold at least {SECRET_MIN_BYTES} bytes");
        }
        if !(TTL_MIN_SECS..=TTL_MAX_SECS).contains(&ttl_secs) {
            bail!("{TTL_VAR} must be between {TTL_MIN_SECS} and {TTL_MAX_SECS} seconds");
        }
        Ok(Self {
            urls,
            secret: secret.as_bytes().to_vec(),
            ttl_secs,
        })
    }

    pub fn configure(urls: &str, secret: &str, ttl: &str) -> anyhow::Result<Self> {
        let urls = parse_turn_urls(urls)?;
        let secret = secret.trim();
        match (urls.is_empty(), secret.is_empty()) {
            (true, true) => return Ok(Self::disabled()),
            (false, true) => bail!("{URLS_VAR} is set but {SECRET_VAR} is empty"),
            (true, false) => bail!("{SECRET_VAR} is set but {URLS_VAR} is empty"),
            (false, false) => {}
        }
        let ttl = ttl.trim();
        let ttl_secs = if ttl.is_empty() {
            DEFAULT_TTL_SECS
        } else {
            ttl.parse::<u64>()
                .with_context(|| format!("{TTL_VAR} must be a whole number of seconds"))?
        };
        Self::new(urls, secret, ttl_secs)
    }

    pub fn from_env() -> anyhow::Result<Self> {
        let read = |name: &str| std::env::var(name).unwrap_or_default();
        Self::configure(&read(URLS_VAR), &read(SECRET_VAR), &read(TTL_VAR))
    }

    pub fn enabled(&self) -> bool {
        !self.urls.is_empty() && !self.secret.is_empty()
    }

    pub fn urls(&self) -> &[String] {
        &self.urls
    }

    pub fn ttl_secs(&self) -> u64 {
        self.ttl_secs
    }

    pub fn credentials(&self, user_id: UserId, now_secs: u64) -> Option<TurnCredentials> {
        if !self.enabled() {
            return None;
        }
        let expires_at = now_secs.saturating_add(self.ttl_secs);
        let username = turn_username(expires_at, user_id);
        let credential = turn_password(&self.secret, &username);
        Some(TurnCredentials {
            urls: self.urls.clone(),
            username,
            credential,
            ttl_secs: self.ttl_secs,
            expires_at,
        })
    }

    pub fn check(&self, username: &str, credential: &str, now_secs: u64) -> TurnCheck {
        verify_turn_credential(&self.secret, username, credential, now_secs)
    }
}

pub fn turn_username(expires_at: u64, user_id: UserId) -> String {
    format!("{expires_at}:{user_id}")
}

pub fn turn_password(secret: &[u8], username: &str) -> String {
    let mut mac = Hmac::<Sha1>::new_from_slice(secret).expect("HMAC accepts keys of any length");
    mac.update(username.as_bytes());
    encode_base64(&mac.finalize().into_bytes())
}

pub fn verify_turn_credential(
    secret: &[u8],
    username: &str,
    credential: &str,
    now_secs: u64,
) -> TurnCheck {
    let Some((stamp, user)) = username.split_once(':') else {
        return TurnCheck::Malformed;
    };
    let Ok(expires_at) = stamp.parse::<u64>() else {
        return TurnCheck::Malformed;
    };
    if user.is_empty() || secret.is_empty() {
        return TurnCheck::Malformed;
    }
    let expected = turn_password(secret, username);
    if !constant_time_eq(expected.as_bytes(), credential.as_bytes()) {
        return TurnCheck::Forged;
    }
    if expires_at <= now_secs {
        TurnCheck::Expired
    } else {
        TurnCheck::Valid
    }
}

pub fn encode_base64(bytes: &[u8]) -> String {
    let mut encoded = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let mut buffer = 0u32;
        for (index, byte) in chunk.iter().enumerate() {
            buffer |= u32::from(*byte) << (16 - 8 * index);
        }
        for index in 0..4 {
            if index <= chunk.len() {
                let sextet = (buffer >> (18 - 6 * index)) & 0x3f;
                encoded.push(char::from(BASE64[sextet as usize]));
            } else {
                encoded.push('=');
            }
        }
    }
    encoded
}

fn valid_host(host: &str) -> bool {
    if let Some(inner) = host.strip_prefix('[') {
        return inner.strip_suffix(']').is_some_and(|address| {
            !address.is_empty() && address.parse::<std::net::Ipv6Addr>().is_ok()
        });
    }
    !host.is_empty()
        && host.len() <= 253
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'))
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-'])
}

fn parse_turn_url(candidate: &str) -> anyhow::Result<String> {
    if candidate.chars().count() > URL_MAX_CHARS {
        bail!("a TURN address holds at most {URL_MAX_CHARS} characters");
    }
    let scheme = SCHEMES
        .iter()
        .find(|scheme| candidate.starts_with(**scheme))
        .with_context(|| format!("{candidate} must start with turn: or turns:"))?;
    let rest = &candidate[scheme.len()..];
    let (authority, query) = match rest.split_once('?') {
        Some((authority, query)) => (authority, Some(query)),
        None => (rest, None),
    };
    if let Some(query) = query {
        let transport = query.strip_prefix("transport=").with_context(|| {
            format!("{candidate} only accepts ?transport=udp or ?transport=tcp")
        })?;
        if !TRANSPORTS.contains(&transport) {
            bail!("{candidate} only accepts ?transport=udp or ?transport=tcp");
        }
    }
    let (host, port) = if authority.starts_with('[') {
        match authority.split_once("]:") {
            Some((host, port)) => (format!("{host}]"), Some(port)),
            None => (authority.to_string(), None),
        }
    } else {
        match authority.rsplit_once(':') {
            Some((host, port)) => (host.to_string(), Some(port)),
            None => (authority.to_string(), None),
        }
    };
    if !valid_host(&host) {
        bail!("{candidate} names an invalid host");
    }
    if let Some(port) = port {
        let valid = port
            .parse::<u16>()
            .is_ok_and(|number| number > 0 && !port.starts_with('0'));
        if !valid {
            bail!("{candidate} names an invalid port");
        }
    }
    Ok(candidate.to_string())
}

pub fn parse_turn_urls(raw: &str) -> anyhow::Result<Vec<String>> {
    let mut urls: Vec<String> = Vec::new();
    for candidate in raw
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
    {
        let url = parse_turn_url(candidate)?;
        if !urls.contains(&url) {
            urls.push(url);
        }
    }
    if urls.len() > URLS_MAX {
        bail!("{URLS_VAR} lists at most {URLS_MAX} addresses");
    }
    Ok(urls)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECRET: &str = "rcord-turn-shared-secret-for-tests-0123456789";

    #[test]
    fn base64_is_standard_and_padded() {
        assert_eq!(encode_base64(b""), "");
        assert_eq!(encode_base64(b"f"), "Zg==");
        assert_eq!(encode_base64(b"fo"), "Zm8=");
        assert_eq!(encode_base64(b"foo"), "Zm9v");
        assert_eq!(encode_base64(b"foob"), "Zm9vYg==");
        assert_eq!(encode_base64(&[0xfb, 0xff]), "+/8=");
    }

    #[test]
    fn passwords_follow_rfc_2202_and_the_coturn_rest_scheme() {
        assert_eq!(
            turn_password(b"Jefe", "what do ya want for nothing?"),
            "7/zfauXrL6LSdBbV8YTfnCWafHk="
        );
        assert_eq!(
            turn_password(SECRET.as_bytes(), "1700086400:4242"),
            "NzFb/2KVEv+Nskx8JU+SCJaDkKE="
        );
        assert_eq!(
            turn_username(1_700_086_400, UserId::from_u64(4242)),
            "1700086400:4242"
        );
    }

    #[test]
    fn credentials_expire_after_their_lifetime() {
        let service =
            TurnService::new(vec!["turn:turn.example.org:3478".into()], SECRET, 600).expect("turn");
        let issued = service
            .credentials(UserId::from_u64(7), 1_000)
            .expect("credentials");
        assert_eq!(issued.username, "1600:7");
        assert_eq!(issued.expires_at, 1_600);
        assert_eq!(issued.ttl_secs, 600);
        assert_eq!(
            service.check(&issued.username, &issued.credential, 1_599),
            TurnCheck::Valid
        );
        assert_eq!(
            service.check(&issued.username, &issued.credential, 1_600),
            TurnCheck::Expired
        );
        assert_eq!(
            service.check("9999999999:7", &issued.credential, 1_000),
            TurnCheck::Forged
        );
        assert_eq!(
            service.check("not-a-stamp", &issued.credential, 1_000),
            TurnCheck::Malformed
        );
        assert!(TurnService::disabled()
            .credentials(UserId::from_u64(7), 1_000)
            .is_none());
    }

    #[test]
    fn configuration_is_all_or_nothing_and_bounded() {
        assert!(!TurnService::configure("", "", "").expect("off").enabled());
        assert!(!TurnService::configure("", "", "86400")
            .expect("ttl alone")
            .enabled());
        assert!(!TurnService::configure(" , ", "  ", " ")
            .expect("blank")
            .enabled());
        assert!(TurnService::configure("turn:a.example:3478", "", "").is_err());
        assert!(TurnService::configure("", SECRET, "").is_err());
        assert!(TurnService::configure("turn:a.example", "court", "").is_err());
        assert!(TurnService::configure("turn:a.example", SECRET, "30").is_err());
        assert!(TurnService::configure("turn:a.example", SECRET, "x").is_err());
        let service = TurnService::configure(
            " turn:turn.example.org:3478?transport=udp , turns:turn.example.org:5349?transport=tcp,turn:[2001:db8::1]:3478",
            SECRET,
            "",
        )
        .expect("turn");
        assert_eq!(service.ttl_secs(), DEFAULT_TTL_SECS);
        assert_eq!(service.urls().len(), 3);
        for refused in [
            "stun:a.example",
            "turn:",
            "turn:bad host",
            "turn:a.example:0",
            "turn:a.example:99999",
            "turn:a.example?transport=sctp",
            "turn:a.example?foo=bar",
            "turn:[nope]:3478",
            "turn:a,turn:b,turn:c,turn:d,turn:e",
        ] {
            assert!(parse_turn_urls(refused).is_err(), "{refused}");
        }
        assert!(!format!("{service:?}").contains(SECRET));
    }
}
