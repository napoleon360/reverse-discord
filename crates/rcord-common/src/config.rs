use std::env;

#[derive(Clone, Debug)]
pub struct SharedConfig {
    pub public_host: String,
    pub data_dir: String,
}

impl SharedConfig {
    pub fn from_env() -> Self {
        Self {
            public_host: env_or("RCORD_PUBLIC_HOST", "127.0.0.1"),
            data_dir: env_or("RCORD_DATA_DIR", "./data"),
        }
    }
}

pub fn env_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}
