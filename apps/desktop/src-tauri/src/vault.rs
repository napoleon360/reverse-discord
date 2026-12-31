use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SECRET_MAX: usize = 2560;
const SERVER_MAX: usize = 255;
const ACCOUNT_MAX: usize = 20;
const TOKEN_LEN: usize = 64;
const ADOPTED: u64 = 0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VaultIssue {
    Unavailable,
    Refused,
    Invalid,
    Altered,
}

pub trait SecureVaultBackend: Send + Sync {
    fn ready(&self) -> bool;
    fn read(&self, name: &str) -> Result<Option<Vec<u8>>, VaultIssue>;
    fn write(&self, name: &str, account: &str, secret: &[u8]) -> Result<(), VaultIssue>;
    fn erase(&self, name: &str) -> Result<(), VaultIssue>;
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub turn: u64,
    pub token: String,
}

impl Kept {
    fn parse(bytes: &[u8]) -> Option<Kept> {
        serde_json::from_slice::<Kept>(bytes)
            .ok()
            .filter(|kept| valid_token(&kept.token))
    }
}

fn valid_token(token: &str) -> bool {
    token.len() == TOKEN_LEN
        && token
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn valid_account(account: &str) -> bool {
    (1..=ACCOUNT_MAX).contains(&account.len()) && account.bytes().all(|byte| byte.is_ascii_digit())
}

fn valid_server(server: &str) -> bool {
    let Some(place) = server
        .strip_prefix("https://")
        .or_else(|| server.strip_prefix("http://"))
    else {
        return false;
    };
    let plain = place.bytes().all(|byte| {
        byte.is_ascii_lowercase()
            || byte.is_ascii_digit()
            || matches!(byte, b'.' | b'-' | b'_' | b'~' | b':' | b'[' | b']' | b'/')
    });
    server.len() <= SERVER_MAX
        && plain
        && !place.is_empty()
        && !place.starts_with(['/', ':', '.'])
        && !place.ends_with('/')
        && !place.contains("//")
        && !place.contains("..")
}

pub fn entry_name(prefix: &str, server: &str, account: &str) -> Result<String, VaultIssue> {
    if !valid_server(server) || !valid_account(account) {
        return Err(VaultIssue::Invalid);
    }
    Ok(format!("{prefix}{server} compte {account}"))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64)
}

pub struct Vault {
    backend: Box<dyn SecureVaultBackend>,
    prefix: &'static str,
    gate: Mutex<()>,
}

impl Vault {
    pub fn new(backend: Box<dyn SecureVaultBackend>, prefix: &'static str) -> Vault {
        Vault {
            backend,
            prefix,
            gate: Mutex::new(()),
        }
    }

    fn enter(&self) -> MutexGuard<'_, ()> {
        self.gate.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn current(&self, name: &str) -> Result<Option<Kept>, VaultIssue> {
        Ok(self
            .backend
            .read(name)?
            .and_then(|bytes| Kept::parse(&bytes)))
    }

    fn put(&self, name: &str, account: &str, kept: Kept) -> Result<Kept, VaultIssue> {
        let secret = serde_json::to_vec(&kept).map_err(|_| VaultIssue::Invalid)?;
        if secret.len() > SECRET_MAX {
            return Err(VaultIssue::Invalid);
        }
        self.backend.write(name, account, &secret)?;
        match self.current(name)? {
            Some(read) if read == kept => Ok(kept),
            _ => Err(VaultIssue::Altered),
        }
    }

    pub fn ready(&self) -> bool {
        self.backend.ready()
    }

    pub fn read(&self, server: &str, account: &str) -> Result<Option<Kept>, VaultIssue> {
        let name = entry_name(self.prefix, server, account)?;
        let _entered = self.enter();
        self.current(&name)
    }

    pub fn adopt(&self, server: &str, account: &str, token: &str) -> Result<Kept, VaultIssue> {
        let name = entry_name(self.prefix, server, account)?;
        if !valid_token(token) {
            return Err(VaultIssue::Invalid);
        }
        let _entered = self.enter();
        if let Some(kept) = self.current(&name)? {
            return Ok(kept);
        }
        self.put(
            &name,
            account,
            Kept {
                turn: ADOPTED,
                token: token.to_owned(),
            },
        )
    }

    pub fn store(
        &self,
        server: &str,
        account: &str,
        token: &str,
        after: u64,
    ) -> Result<Kept, VaultIssue> {
        let name = entry_name(self.prefix, server, account)?;
        if !valid_token(token) {
            return Err(VaultIssue::Invalid);
        }
        let _entered = self.enter();
        let previous = self.current(&name)?.map_or(0, |kept| kept.turn);
        self.put(
            &name,
            account,
            Kept {
                turn: now_ms().max(previous.max(after).saturating_add(1)),
                token: token.to_owned(),
            },
        )
    }

    pub fn erase(&self, server: &str, account: &str) -> Result<(), VaultIssue> {
        let name = entry_name(self.prefix, server, account)?;
        let _entered = self.enter();
        self.backend.erase(&name)?;
        match self.backend.read(&name)? {
            None => Ok(()),
            Some(_) => Err(VaultIssue::Altered),
        }
    }
}

#[cfg(test)]
#[path = "vault_tests.rs"]
mod tests;
