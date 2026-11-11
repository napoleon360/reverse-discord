use rcord_common::config::env_or;
use std::net::SocketAddr;
use std::path::PathBuf;

const VOICE_SECRET_MIN_BYTES: usize = 32;
const VOICE_TTL_MIN_SECS: u64 = 10;
const VOICE_TTL_MAX_SECS: u64 = 3600;
const STUN_SCHEMES: [&str; 2] = ["stun:", "stuns:"];
const STUN_SERVERS_MAX: usize = 4;
const STUN_URL_MAX_CHARS: usize = 255;
const HEARTBEAT_MIN_MS: u64 = 1_000;
const HEARTBEAT_MAX_MS: u64 = 600_000;
const EVENT_BUFFER_MIN: usize = 16;
const EVENT_BUFFER_MAX: usize = 65_536;
const URL_SECRET_MIN_BYTES: usize = 32;
const URL_TTL_MIN_SECS: u64 = 60;
const URL_TTL_MAX_SECS: u64 = 604_800;

pub const DEFAULT_GATEWAY_HEARTBEAT_MS: u64 = 45_000;
pub const DEFAULT_GATEWAY_EVENT_BUFFER: usize = 1_024;
pub const DEFAULT_ATTACHMENT_URL_TTL_SECS: u64 = 3_600;
pub const DEFAULT_VOICE_CONTROL_ADDR: &str = "127.0.0.1:50001";

#[derive(Clone)]
pub struct Config {
    pub http_bind: SocketAddr,
    pub database_url: String,
    pub data_dir: PathBuf,
    pub attachment_dir: PathBuf,
    pub public_host: String,
    pub voice_public_port: u16,
    pub session_ttl_secs: i64,
    pub max_ws_connections: usize,
    pub voice_token_secret: String,
    pub voice_token_ttl_secs: u64,
    pub voice_control_addr: Option<SocketAddr>,
    pub stun_servers: Vec<String>,
    pub gateway_heartbeat_ms: u64,
    pub gateway_event_buffer: usize,
    pub attachment_url_secret: String,
    pub attachment_url_ttl_secs: u64,
}

pub fn random_secret() -> String {
    use rand::RngCore;
    let mut bytes = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

pub fn resolve_attachment_url_secret(raw: &str) -> anyhow::Result<String> {
    if raw.is_empty() {
        return Ok(random_secret());
    }
    anyhow::ensure!(
        raw.len() >= URL_SECRET_MIN_BYTES,
        "RCORD_ATTACHMENT_URL_SECRET must be empty or at least {URL_SECRET_MIN_BYTES} bytes long"
    );
    Ok(raw.to_string())
}

pub fn parse_attachment_url_ttl(raw: &str) -> anyhow::Result<u64> {
    let seconds: u64 = raw.trim().parse()?;
    anyhow::ensure!(
        (URL_TTL_MIN_SECS..=URL_TTL_MAX_SECS).contains(&seconds),
        "RCORD_ATTACHMENT_URL_TTL_SECS must be between {URL_TTL_MIN_SECS} and {URL_TTL_MAX_SECS}"
    );
    Ok(seconds)
}

pub fn parse_gateway_heartbeat(raw: &str) -> anyhow::Result<u64> {
    let millis: u64 = raw.trim().parse()?;
    anyhow::ensure!(
        (HEARTBEAT_MIN_MS..=HEARTBEAT_MAX_MS).contains(&millis),
        "RCORD_GATEWAY_HEARTBEAT_MS must be between {HEARTBEAT_MIN_MS} and {HEARTBEAT_MAX_MS}"
    );
    Ok(millis)
}

pub fn parse_gateway_event_buffer(raw: &str) -> anyhow::Result<usize> {
    let capacity: usize = raw.trim().parse()?;
    anyhow::ensure!(
        (EVENT_BUFFER_MIN..=EVENT_BUFFER_MAX).contains(&capacity),
        "RCORD_GATEWAY_EVENT_BUFFER must be between {EVENT_BUFFER_MIN} and {EVENT_BUFFER_MAX}"
    );
    Ok(capacity)
}

pub fn parse_voice_control_addr(raw: &str) -> anyhow::Result<Option<SocketAddr>> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    Ok(Some(trimmed.parse().map_err(|_| {
        anyhow::anyhow!("RCORD_VOICE_CONTROL_ADDR must be empty or host:port, got {trimmed:?}")
    })?))
}

pub fn parse_stun_servers(raw: &str) -> anyhow::Result<Vec<String>> {
    let servers: Vec<String> = raw
        .split(',')
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(str::to_string)
        .collect();
    anyhow::ensure!(
        servers.len() <= STUN_SERVERS_MAX,
        "RCORD_STUN_SERVERS accepts at most {STUN_SERVERS_MAX} URLs"
    );
    for url in &servers {
        let known_scheme = STUN_SCHEMES
            .iter()
            .any(|scheme| url.len() > scheme.len() && url.starts_with(scheme));
        let printable = url.chars().all(|c| c.is_ascii_graphic());
        anyhow::ensure!(
            known_scheme && printable && url.len() <= STUN_URL_MAX_CHARS,
            "RCORD_STUN_SERVERS entries must look like stun:host:port, got {url:?}"
        );
    }
    Ok(servers)
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let http_bind: SocketAddr = env_or("RCORD_HTTP_BIND", "0.0.0.0:8080").parse()?;
        let data_dir = PathBuf::from(env_or("RCORD_DATA_DIR", "./data"));
        let attachment_dir = PathBuf::from(env_or(
            "RCORD_ATTACHMENT_DIR",
            data_dir.join("attachments").to_string_lossy().as_ref(),
        ));
        let voice_token_secret = env_or("RCORD_VOICE_TOKEN_SECRET", "");
        anyhow::ensure!(
            voice_token_secret.is_empty() || voice_token_secret.len() >= VOICE_SECRET_MIN_BYTES,
            "RCORD_VOICE_TOKEN_SECRET must be empty or at least 32 bytes long"
        );
        let voice_token_ttl_secs: u64 = env_or("RCORD_VOICE_TOKEN_TTL_SECS", "120").parse()?;
        anyhow::ensure!(
            (VOICE_TTL_MIN_SECS..=VOICE_TTL_MAX_SECS).contains(&voice_token_ttl_secs),
            "RCORD_VOICE_TOKEN_TTL_SECS must be between 10 and 3600"
        );
        Ok(Self {
            http_bind,
            database_url: env_or("DATABASE_URL", "sqlite://data/rcord.db?mode=rwc"),
            data_dir,
            attachment_dir,
            public_host: env_or("RCORD_PUBLIC_HOST", "127.0.0.1"),
            voice_public_port: env_or("RCORD_VOICE_PUBLIC_PORT", "50000").parse()?,
            session_ttl_secs: env_or("RCORD_SESSION_TTL_SECS", "1209600").parse()?,
            max_ws_connections: env_or("RCORD_MAX_WS_CONNECTIONS", "200").parse()?,
            voice_token_secret,
            voice_token_ttl_secs,
            voice_control_addr: parse_voice_control_addr(&env_or(
                "RCORD_VOICE_CONTROL_ADDR",
                DEFAULT_VOICE_CONTROL_ADDR,
            ))?,
            stun_servers: parse_stun_servers(&env_or("RCORD_STUN_SERVERS", ""))?,
            gateway_heartbeat_ms: parse_gateway_heartbeat(&env_or(
                "RCORD_GATEWAY_HEARTBEAT_MS",
                &DEFAULT_GATEWAY_HEARTBEAT_MS.to_string(),
            ))?,
            gateway_event_buffer: parse_gateway_event_buffer(&env_or(
                "RCORD_GATEWAY_EVENT_BUFFER",
                &DEFAULT_GATEWAY_EVENT_BUFFER.to_string(),
            ))?,
            attachment_url_secret: resolve_attachment_url_secret(&env_or(
                "RCORD_ATTACHMENT_URL_SECRET",
                "",
            ))?,
            attachment_url_ttl_secs: parse_attachment_url_ttl(&env_or(
                "RCORD_ATTACHMENT_URL_TTL_SECS",
                &DEFAULT_ATTACHMENT_URL_TTL_SECS.to_string(),
            ))?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stun_servers_are_trimmed_and_validated() {
        assert!(parse_stun_servers("").expect("empty list").is_empty());
        assert_eq!(
            parse_stun_servers(" stun:stun.example.org:3478 ,stuns:turn.example.org:5349,")
                .expect("two servers"),
            ["stun:stun.example.org:3478", "stuns:turn.example.org:5349"]
        );
        assert!(parse_stun_servers("turn:relay.example.org").is_err());
        assert!(parse_stun_servers("stun:").is_err());
        assert!(parse_stun_servers("stun:bad host").is_err());
        assert!(parse_stun_servers("stun:a,stun:b,stun:c,stun:d,stun:e").is_err());
    }

    #[test]
    fn the_sfu_control_address_is_optional() {
        assert_eq!(parse_voice_control_addr("").expect("empty"), None);
        assert_eq!(parse_voice_control_addr("  ").expect("blank"), None);
        assert_eq!(
            parse_voice_control_addr(DEFAULT_VOICE_CONTROL_ADDR).expect("default"),
            Some(SocketAddr::from(([127, 0, 0, 1], 50_001)))
        );
        assert!(parse_voice_control_addr("sfu.local").is_err());
    }

    #[test]
    fn gateway_settings_are_bounded() {
        assert_eq!(
            parse_gateway_heartbeat(&DEFAULT_GATEWAY_HEARTBEAT_MS.to_string()).ok(),
            Some(45_000)
        );
        assert_eq!(parse_gateway_heartbeat(" 1000 ").ok(), Some(1_000));
        assert!(parse_gateway_heartbeat("999").is_err());
        assert!(parse_gateway_heartbeat("600001").is_err());
        assert!(parse_gateway_heartbeat("soon").is_err());
        assert_eq!(
            parse_gateway_event_buffer(&DEFAULT_GATEWAY_EVENT_BUFFER.to_string()).ok(),
            Some(1_024)
        );
        assert!(parse_gateway_event_buffer("15").is_err());
        assert!(parse_gateway_event_buffer("65537").is_err());
        assert!(parse_gateway_event_buffer("-1").is_err());
    }

    #[test]
    fn attachment_links_need_a_long_secret_and_a_bounded_lifetime() {
        let generated = resolve_attachment_url_secret("").expect("generated secret");
        assert_eq!(generated.len(), 64);
        assert_ne!(
            generated,
            resolve_attachment_url_secret("").expect("another generated secret")
        );
        let chosen = "0123456789abcdef0123456789abcdef";
        assert_eq!(
            resolve_attachment_url_secret(chosen).expect("chosen secret"),
            chosen
        );
        assert!(resolve_attachment_url_secret("too short").is_err());
        assert_eq!(
            parse_attachment_url_ttl(&DEFAULT_ATTACHMENT_URL_TTL_SECS.to_string()).ok(),
            Some(3_600)
        );
        assert_eq!(parse_attachment_url_ttl(" 60 ").ok(), Some(60));
        assert!(parse_attachment_url_ttl("59").is_err());
        assert!(parse_attachment_url_ttl("604801").is_err());
        assert!(parse_attachment_url_ttl("bientôt").is_err());
    }
}
