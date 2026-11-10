use rcord_common::config::env_or;
use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub struct Config {
    pub http_bind: SocketAddr,
    pub database_url: String,
    pub data_dir: PathBuf,
    pub attachment_dir: PathBuf,
    pub public_host: String,
    pub voice_public_port: u16,
    pub session_ttl_secs: i64,
    pub max_ws_connections: usize,
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let http_bind: SocketAddr = env_or("RCORD_HTTP_BIND", "0.0.0.0:8080").parse()?;
        let data_dir = PathBuf::from(env_or("RCORD_DATA_DIR", "./data"));
        let attachment_dir = PathBuf::from(env_or(
            "RCORD_ATTACHMENT_DIR",
            data_dir.join("attachments").to_string_lossy().as_ref(),
        ));
        Ok(Self {
            http_bind,
            database_url: env_or("DATABASE_URL", "sqlite://data/rcord.db?mode=rwc"),
            data_dir,
            attachment_dir,
            public_host: env_or("RCORD_PUBLIC_HOST", "127.0.0.1"),
            voice_public_port: env_or("RCORD_VOICE_PUBLIC_PORT", "50000").parse()?,
            session_ttl_secs: env_or("RCORD_SESSION_TTL_SECS", "1209600").parse()?,
            max_ws_connections: env_or("RCORD_MAX_WS_CONNECTIONS", "200").parse()?,
        })
    }
}
