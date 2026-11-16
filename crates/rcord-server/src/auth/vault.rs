use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload};
use aes_gcm::Aes256Gcm;
use hkdf::Hkdf;
use rand::RngCore;
use rcord_common::config::env_or;
use rcord_db::repos::security;
use rcord_proto::ids::UserId;
use sha2::Sha256;
use sqlx::SqlitePool;

pub const TOTP_SECRET_VAR: &str = "RCORD_TOTP_SECRET";
pub const SEALED_PREFIX: &str = "enc1:";
const SOURCE_MIN_BYTES: usize = 32;
const KEY_BYTES: usize = 32;
const NONCE_BYTES: usize = 12;
const TAG_BYTES: usize = 16;
const SEALED_MAX_CHARS: usize = 512;
const KEY_SALT: &[u8] = b"rcord totp secret salt v1";
const KEY_INFO: &[u8] = b"rcord users.totp_secret aes-256-gcm";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    Plain,
    Primary,
    Fallback,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResealReport {
    pub sealed: u64,
    pub unreadable: u64,
}

#[derive(Clone, Default)]
pub struct TotpVault {
    keys: Vec<[u8; KEY_BYTES]>,
}

fn derive_key(source: &str) -> [u8; KEY_BYTES] {
    let mut key = [0u8; KEY_BYTES];
    Hkdf::<Sha256>::new(Some(KEY_SALT), source.as_bytes())
        .expand(KEY_INFO, &mut key)
        .expect("32 bytes fit in an HKDF-SHA256 output");
    key
}

fn associated_data(user_id: UserId) -> [u8; 8] {
    user_id.as_u64().to_be_bytes()
}

pub fn parse_totp_secret(raw: &str) -> anyhow::Result<String> {
    let secret = raw.trim();
    anyhow::ensure!(
        secret.is_empty() || secret.len() >= SOURCE_MIN_BYTES,
        "{TOTP_SECRET_VAR} must be empty or at least {SOURCE_MIN_BYTES} bytes long"
    );
    Ok(secret.to_string())
}

impl TotpVault {
    pub fn from_sources(sources: &[&str]) -> Self {
        let mut keys: Vec<[u8; KEY_BYTES]> = Vec::new();
        for source in sources.iter().map(|source| source.trim()) {
            if source.is_empty() {
                continue;
            }
            let key = derive_key(source);
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        Self { keys }
    }

    pub fn from_env(voice_token_secret: &str) -> anyhow::Result<Self> {
        let dedicated = parse_totp_secret(&env_or(TOTP_SECRET_VAR, ""))?;
        Ok(Self::from_sources(&[&dedicated, voice_token_secret]))
    }

    pub fn seals(&self) -> bool {
        !self.keys.is_empty()
    }

    pub fn seal(&self, user_id: UserId, secret: &str) -> anyhow::Result<String> {
        let Some(key) = self.keys.first() else {
            return Ok(secret.to_string());
        };
        let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| anyhow::anyhow!("AES key"))?;
        let mut nonce = [0u8; NONCE_BYTES];
        rand::thread_rng().fill_bytes(&mut nonce);
        let aad = associated_data(user_id);
        let sealed = cipher
            .encrypt(
                &Nonce::<Aes256Gcm>::from(nonce),
                Payload {
                    msg: secret.as_bytes(),
                    aad: &aad,
                },
            )
            .map_err(|_| anyhow::anyhow!("the TOTP secret could not be encrypted"))?;
        let mut bytes = Vec::with_capacity(NONCE_BYTES + sealed.len());
        bytes.extend_from_slice(&nonce);
        bytes.extend_from_slice(&sealed);
        Ok(format!("{SEALED_PREFIX}{}", hex::encode(bytes)))
    }

    pub fn open_with_origin(&self, user_id: UserId, stored: &str) -> Option<(String, Opened)> {
        let Some(encoded) = stored.strip_prefix(SEALED_PREFIX) else {
            return Some((stored.to_string(), Opened::Plain));
        };
        if encoded.len() > SEALED_MAX_CHARS {
            return None;
        }
        let bytes = hex::decode(encoded).ok()?;
        if bytes.len() < NONCE_BYTES + TAG_BYTES {
            return None;
        }
        let (nonce, sealed) = bytes.split_at(NONCE_BYTES);
        let nonce: [u8; NONCE_BYTES] = nonce.try_into().ok()?;
        let nonce = Nonce::<Aes256Gcm>::from(nonce);
        let aad = associated_data(user_id);
        self.keys.iter().enumerate().find_map(|(index, key)| {
            let cipher = Aes256Gcm::new_from_slice(key).ok()?;
            let opened = cipher
                .decrypt(
                    &nonce,
                    Payload {
                        msg: sealed,
                        aad: &aad,
                    },
                )
                .ok()?;
            let secret = String::from_utf8(opened).ok()?;
            let origin = if index == 0 {
                Opened::Primary
            } else {
                Opened::Fallback
            };
            Some((secret, origin))
        })
    }

    pub fn open(&self, user_id: UserId, stored: &str) -> Option<String> {
        self.open_with_origin(user_id, stored)
            .map(|(secret, _)| secret)
    }

    pub async fn reseal_stored(&self, pool: &SqlitePool) -> anyhow::Result<ResealReport> {
        let mut report = ResealReport::default();
        for (user_id, stored) in security::stored_secrets(pool).await? {
            match self.open_with_origin(user_id, &stored) {
                None => report.unreadable += 1,
                Some((_, Opened::Primary)) => {}
                Some((_, Opened::Plain)) if !self.seals() => {}
                Some((secret, _)) => {
                    let sealed = self.seal(user_id, &secret)?;
                    if security::replace_secret(pool, user_id, &stored, &sealed).await? {
                        report.sealed += 1;
                    }
                }
            }
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = "0123456789abcdef0123456789abcdef";
    const OTHER_SOURCE: &str = "fedcba9876543210fedcba9876543210";
    const SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

    #[test]
    fn secrets_are_sealed_per_user_and_opened_by_any_configured_key() {
        let alice = UserId::from_u64(7);
        let bob = UserId::from_u64(8);
        let vault = TotpVault::from_sources(&[SOURCE]);
        assert!(vault.seals());
        let sealed = vault.seal(alice, SECRET).expect("sealed");
        assert!(sealed.starts_with(SEALED_PREFIX));
        assert!(!sealed.contains(SECRET));
        assert_eq!(
            sealed.len(),
            SEALED_PREFIX.len() + 2 * (NONCE_BYTES + SECRET.len() + TAG_BYTES)
        );
        assert_ne!(sealed, vault.seal(alice, SECRET).expect("second seal"));
        assert_eq!(vault.open(alice, &sealed).as_deref(), Some(SECRET));
        assert_eq!(
            vault
                .open_with_origin(alice, &sealed)
                .map(|(_, origin)| origin),
            Some(Opened::Primary)
        );
        assert_eq!(vault.open(bob, &sealed), None);
        let mut tampered = sealed.clone();
        let last = tampered.pop().expect("last digit");
        tampered.push(if last == '0' { '1' } else { '0' });
        assert_eq!(vault.open(alice, &tampered), None);
        assert_eq!(vault.open(alice, "enc1:zz"), None);
        assert_eq!(vault.open(alice, "enc1:00ff"), None);
        assert_eq!(
            TotpVault::from_sources(&[OTHER_SOURCE]).open(alice, &sealed),
            None
        );
        let rotated = TotpVault::from_sources(&[OTHER_SOURCE, SOURCE]);
        assert_eq!(
            rotated.open_with_origin(alice, &sealed),
            Some((SECRET.to_string(), Opened::Fallback))
        );
    }

    #[test]
    fn clear_secrets_stay_readable_and_no_key_means_no_sealing() {
        let user = UserId::from_u64(3);
        let vault = TotpVault::from_sources(&[SOURCE]);
        assert_eq!(
            vault.open_with_origin(user, SECRET),
            Some((SECRET.to_string(), Opened::Plain))
        );
        let plain = TotpVault::from_sources(&["", "   "]);
        assert!(!plain.seals());
        assert_eq!(plain.seal(user, SECRET).expect("clear"), SECRET);
        let sealed = vault.seal(user, SECRET).expect("sealed");
        assert_eq!(plain.open(user, &sealed), None);
        assert_eq!(
            TotpVault::from_sources(&[SOURCE, SOURCE]).keys.len(),
            1,
            "a secret named twice gives one key"
        );
    }

    #[test]
    fn the_dedicated_secret_must_be_long_enough() {
        assert_eq!(parse_totp_secret("").expect("unset"), "");
        assert_eq!(
            parse_totp_secret(&format!(" {SOURCE} ")).expect("set"),
            SOURCE
        );
        assert!(parse_totp_secret("short").is_err());
    }
}
