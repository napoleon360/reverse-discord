use rcord_common::config::env_or;
use std::net::SocketAddr;
use std::path::PathBuf;

const VOICE_SECRET_MIN_BYTES: usize = 32;
const VOICE_TTL_MIN_SECS: u64 = 10;
const VOICE_TTL_MAX_SECS: u64 = 3600;
const STUN_SCHEMES: [&str; 2] = ["stun:", "stuns:"];
const STUN_SERVERS_MAX: usize = 4;
const STUN_URL_MAX_CHARS: usize = 255;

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
    pub stun_servers: Vec<String>,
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
            stun_servers: parse_stun_servers(&env_or("RCORD_STUN_SERVERS", ""))?,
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
}
