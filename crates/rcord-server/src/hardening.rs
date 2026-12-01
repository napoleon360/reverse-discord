use crate::auth::vault::TOTP_SECRET_VAR;
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::state::AppState;
use rcord_common::config::env_or;
use rcord_db::repos::instance;
use rcord_proto::admin::RegistrationMode;
use rcord_proto::hardening::{
    ADMIN_2FA_REQUIRED_CODE, ADMIN_2FA_REQUIRED_MESSAGE, ADMIN_NOT_ALLOWED_CODE,
    ADMIN_NOT_ALLOWED_MESSAGE, SUDO_REQUIRED_CODE, SUDO_REQUIRED_MESSAGE,
};
use rcord_proto::ids::UserId;
use rcord_proto::ProtoError;
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const ENV_VAR: &str = "RCORD_ENV";
pub const ADMIN_ALLOWLIST_VAR: &str = "RCORD_ADMIN_ALLOWLIST";
pub const REGISTRATION_MODE_VAR: &str = "RCORD_REGISTRATION_MODE";
pub const ACCESS_TTL_VAR: &str = "RCORD_ACCESS_TOKEN_TTL_SECS";
pub const VOICE_SECRET_VAR: &str = "RCORD_VOICE_TOKEN_SECRET";
pub const URL_SECRET_VAR: &str = "RCORD_ATTACHMENT_URL_SECRET";
pub const DEFAULT_ACCESS_TTL_SECS: i64 = 3_600;
const ACCESS_TTL_MIN_SECS: i64 = 300;
const ACCESS_TTL_MAX_SECS: i64 = 7 * 86_400;
const ALLOWLIST_MAX: usize = 64;
const SECRET_MIN_BYTES: usize = 32;
const SECRET_MIN_DISTINCT: usize = 12;
const SECRET_MIN_BITS: f64 = 160.0;
const PLACEHOLDERS: [&str; 8] = [
    "changeme",
    "change-me",
    "change_me",
    "example",
    "replace",
    "placeholder",
    "your-secret",
    "xxxxxxxx",
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SecurityPolicy {
    pub admin_allowlist: Option<BTreeSet<UserId>>,
    pub registration_mode: Option<RegistrationMode>,
    pub access_ttl_secs: i64,
    pub production: bool,
}

impl Default for SecurityPolicy {
    fn default() -> Self {
        Self {
            admin_allowlist: None,
            registration_mode: None,
            access_ttl_secs: DEFAULT_ACCESS_TTL_SECS,
            production: false,
        }
    }
}

impl SecurityPolicy {
    pub fn from_env() -> anyhow::Result<Self> {
        Ok(Self {
            admin_allowlist: parse_allowlist(&env_or(ADMIN_ALLOWLIST_VAR, ""))?,
            registration_mode: parse_registration_mode(&env_or(REGISTRATION_MODE_VAR, ""))?,
            access_ttl_secs: parse_access_ttl(&env_or(
                ACCESS_TTL_VAR,
                &DEFAULT_ACCESS_TTL_SECS.to_string(),
            ))?,
            production: parse_production(&env_or(ENV_VAR, ""))?,
        })
    }

    pub fn admits_admin(&self, user_id: UserId) -> bool {
        self.admin_allowlist
            .as_ref()
            .is_none_or(|listed| listed.contains(&user_id))
    }

    pub fn effective_registration(&self, stored: RegistrationMode) -> RegistrationMode {
        self.registration_mode.unwrap_or(stored)
    }

    pub fn access_expiry(&self, now: i64, session_ttl_secs: i64) -> i64 {
        now.saturating_add(self.access_ttl_secs.min(session_ttl_secs.max(1)))
    }
}

pub fn parse_production(raw: &str) -> anyhow::Result<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" | "development" | "dev" | "local" | "test" => Ok(false),
        "production" | "prod" => Ok(true),
        other => anyhow::bail!("{ENV_VAR} must be production or development, got {other:?}"),
    }
}

pub fn parse_allowlist(raw: &str) -> anyhow::Result<Option<BTreeSet<UserId>>> {
    let entries: Vec<&str> = raw
        .split(',')
        .map(str::trim)
        .filter(|entry| !entry.is_empty())
        .collect();
    if entries.is_empty() {
        return Ok(None);
    }
    anyhow::ensure!(
        entries.len() <= ALLOWLIST_MAX,
        "{ADMIN_ALLOWLIST_VAR} accepts at most {ALLOWLIST_MAX} user IDs"
    );
    let mut listed = BTreeSet::new();
    for entry in entries {
        let id: u64 = entry.parse().map_err(|_| {
            anyhow::anyhow!("{ADMIN_ALLOWLIST_VAR} must list numeric user IDs separated by commas, got {entry:?}")
        })?;
        anyhow::ensure!(id > 0, "{ADMIN_ALLOWLIST_VAR} cannot list the user ID 0");
        listed.insert(UserId::from_u64(id));
    }
    Ok(Some(listed))
}

pub fn parse_registration_mode(raw: &str) -> anyhow::Result<Option<RegistrationMode>> {
    match raw.trim().to_ascii_lowercase().replace('-', "_").as_str() {
        "" => Ok(None),
        "open" => Ok(Some(RegistrationMode::Open)),
        "invite_only" | "invite" => Ok(Some(RegistrationMode::InviteOnly)),
        "closed" => Ok(Some(RegistrationMode::Closed)),
        other => anyhow::bail!(
            "{REGISTRATION_MODE_VAR} must be open, invite_only or closed, got {other:?}"
        ),
    }
}

pub fn parse_access_ttl(raw: &str) -> anyhow::Result<i64> {
    let seconds: i64 = raw.trim().parse()?;
    anyhow::ensure!(
        (ACCESS_TTL_MIN_SECS..=ACCESS_TTL_MAX_SECS).contains(&seconds),
        "{ACCESS_TTL_VAR} must be between {ACCESS_TTL_MIN_SECS} and {ACCESS_TTL_MAX_SECS}"
    );
    Ok(seconds)
}

fn estimated_bits(secret: &str) -> f64 {
    let bytes = secret.as_bytes();
    let mut counts = [0usize; 256];
    for byte in bytes {
        counts[usize::from(*byte)] += 1;
    }
    let total = bytes.len() as f64;
    let per_symbol: f64 = counts
        .iter()
        .filter(|count| **count > 0)
        .map(|count| {
            let share = *count as f64 / total;
            -share * share.log2()
        })
        .sum();
    per_symbol * total
}

pub fn weak_secret(raw: &str) -> Option<&'static str> {
    let secret = raw.trim();
    if secret.is_empty() {
        return Some("is not set");
    }
    if secret.len() < SECRET_MIN_BYTES {
        return Some("is shorter than 32 bytes");
    }
    let lowered = secret.to_ascii_lowercase();
    if PLACEHOLDERS
        .iter()
        .any(|placeholder| lowered.contains(placeholder))
    {
        return Some("still holds a placeholder value");
    }
    let mut distinct: Vec<u8> = secret.bytes().collect();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() < SECRET_MIN_DISTINCT || estimated_bits(secret) < SECRET_MIN_BITS {
        return Some("is too predictable: generate 32 random bytes (openssl rand -hex 32)");
    }
    None
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartupSecret<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub required: bool,
}

pub fn startup_refusal(
    bind: SocketAddr,
    production: bool,
    secrets: &[StartupSecret<'_>],
) -> Option<String> {
    if bind.ip().is_loopback() && !production {
        return None;
    }
    let problems: Vec<String> = secrets
        .iter()
        .filter(|secret| secret.required || !secret.value.trim().is_empty())
        .filter_map(|secret| {
            weak_secret(secret.value).map(|issue| format!("{} {issue}", secret.name))
        })
        .collect();
    if problems.is_empty() {
        return None;
    }
    let reason = if production {
        format!("{ENV_VAR}=production")
    } else {
        format!("the HTTP listener {bind} is reachable from other machines")
    };
    Some(format!(
        "refusing to start: {reason} and {}; set strong secrets (openssl rand -hex 32) in the host configuration (.env or the systemd environment file)",
        problems.join(", ")
    ))
}

pub fn check_startup(bind: SocketAddr, production: bool) -> anyhow::Result<()> {
    let totp = env_or(TOTP_SECRET_VAR, "");
    let voice = env_or(VOICE_SECRET_VAR, "");
    let urls = env_or(URL_SECRET_VAR, "");
    let connections = env_or(crate::connections::ENC_KEY_VAR, "");
    let turn = env_or(crate::turn::SECRET_VAR, "");
    let secrets = [
        StartupSecret {
            name: TOTP_SECRET_VAR,
            value: &totp,
            required: true,
        },
        StartupSecret {
            name: VOICE_SECRET_VAR,
            value: &voice,
            required: true,
        },
        StartupSecret {
            name: URL_SECRET_VAR,
            value: &urls,
            required: false,
        },
        StartupSecret {
            name: crate::connections::ENC_KEY_VAR,
            value: &connections,
            required: false,
        },
        StartupSecret {
            name: crate::turn::SECRET_VAR,
            value: &turn,
            required: false,
        },
    ];
    match startup_refusal(bind, production, &secrets) {
        Some(refusal) => anyhow::bail!(refusal),
        None => Ok(()),
    }
}

pub const DISK_USAGE_REFRESH: Duration = Duration::from_secs(300);

#[derive(Debug, Default)]
pub struct DiskUsage {
    measured: Mutex<Option<(Instant, u64)>>,
}

impl DiskUsage {
    fn cached(&self) -> Option<u64> {
        let guard = self.measured.lock().ok()?;
        guard
            .as_ref()
            .filter(|(at, _)| at.elapsed() < DISK_USAGE_REFRESH)
            .map(|(_, bytes)| *bytes)
    }

    pub async fn usage(&self, config: &crate::config::Config) -> u64 {
        if let Some(bytes) = self.cached() {
            return bytes;
        }
        let measured = crate::maintenance::files_on_disk(config).await;
        if let Ok(mut guard) = self.measured.lock() {
            *guard = Some((Instant::now(), measured));
        }
        measured
    }

    pub fn add(&self, bytes: u64) {
        if let Ok(mut guard) = self.measured.lock() {
            if let Some((_, total)) = guard.as_mut() {
                *total = total.saturating_add(bytes);
            }
        }
    }

    pub fn forget(&self) {
        if let Ok(mut guard) = self.measured.lock() {
            *guard = None;
        }
    }
}

pub fn sudo_required() -> AppError {
    AppError::Refused(ProtoError::new(SUDO_REQUIRED_CODE, SUDO_REQUIRED_MESSAGE))
}

pub fn sudo_active(user: &AuthUser) -> bool {
    let now = AppState::now_secs() as i64;
    user.sudo_until.is_some_and(|until| until > now)
}

pub fn require_sudo(user: &AuthUser) -> AppResult<()> {
    if sudo_active(user) {
        Ok(())
    } else {
        Err(sudo_required())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AdminStanding {
    NotAdmin,
    NotAllowlisted,
    NeedsTwoFactor,
    Ready,
}

impl AdminStanding {
    pub const fn is_ready(self) -> bool {
        matches!(self, Self::Ready)
    }

    pub fn refusal(self) -> Option<AppError> {
        match self {
            Self::Ready => None,
            Self::NotAdmin => Some(AppError::Forbidden),
            Self::NotAllowlisted => Some(AppError::Refused(ProtoError::new(
                ADMIN_NOT_ALLOWED_CODE,
                ADMIN_NOT_ALLOWED_MESSAGE,
            ))),
            Self::NeedsTwoFactor => Some(AppError::Refused(ProtoError::new(
                ADMIN_2FA_REQUIRED_CODE,
                ADMIN_2FA_REQUIRED_MESSAGE,
            ))),
        }
    }
}

pub fn standing_of(
    policy: &SecurityPolicy,
    user_id: UserId,
    flags: Option<&instance::AccountFlags>,
) -> AdminStanding {
    let Some(flags) =
        flags.filter(|flags| flags.is_instance_admin && !flags.is_disabled && !flags.deleted)
    else {
        return AdminStanding::NotAdmin;
    };
    if !policy.admits_admin(user_id) {
        return AdminStanding::NotAllowlisted;
    }
    if !flags.totp_enabled {
        return AdminStanding::NeedsTwoFactor;
    }
    AdminStanding::Ready
}

pub async fn admin_standing(state: &AppState, user_id: UserId) -> AppResult<AdminStanding> {
    let flags = instance::account(&state.db.pool, user_id).await?;
    Ok(standing_of(&state.security, user_id, flags.as_ref()))
}

pub async fn listed_admin(state: &AppState, user_id: UserId) -> AppResult<bool> {
    let flags = instance::account(&state.db.pool, user_id).await?;
    Ok(!matches!(
        standing_of(&state.security, user_id, flags.as_ref()),
        AdminStanding::NotAdmin | AdminStanding::NotAllowlisted
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STRONG: &str = "9f2c4e7a1b3d5f60817263a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8";

    #[test]
    fn host_settings_are_parsed_strictly() {
        assert_eq!(parse_allowlist("").expect("unset"), None);
        assert_eq!(parse_allowlist(" , ").expect("blank"), None);
        let listed = parse_allowlist(" 42, 7 ,42").expect("listed").expect("set");
        assert_eq!(listed.len(), 2);
        assert!(listed.contains(&UserId::from_u64(7)));
        assert!(parse_allowlist("alice").is_err());
        assert!(parse_allowlist("0").is_err());
        assert_eq!(parse_registration_mode("").expect("unset"), None);
        assert_eq!(
            parse_registration_mode("Invite-Only").expect("invite"),
            Some(RegistrationMode::InviteOnly)
        );
        assert_eq!(
            parse_registration_mode("closed").expect("closed"),
            Some(RegistrationMode::Closed)
        );
        assert!(parse_registration_mode("public").is_err());
        assert_eq!(parse_access_ttl("3600").expect("ttl"), 3_600);
        assert!(parse_access_ttl("10").is_err());
        assert!(parse_production("production").expect("production"));
        assert!(!parse_production("").expect("default"));
        assert!(parse_production("staging").is_err());
        let policy = SecurityPolicy {
            admin_allowlist: Some(listed),
            ..SecurityPolicy::default()
        };
        assert!(policy.admits_admin(UserId::from_u64(42)));
        assert!(!policy.admits_admin(UserId::from_u64(43)));
        assert!(SecurityPolicy::default().admits_admin(UserId::from_u64(43)));
        assert_eq!(SecurityPolicy::default().access_expiry(100, 50), 150);
        assert_eq!(
            SecurityPolicy::default().access_expiry(100, 1_209_600),
            3_700
        );
    }

    #[test]
    fn the_secrets_our_installers_generate_are_never_called_weak() {
        use rand::Rng;
        const BASE64: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut rng = rand::thread_rng();
        for _ in 0..500 {
            let hex = crate::config::random_secret();
            assert_eq!(weak_secret(&hex), None, "{hex}");
            let encoded: String = (0..43)
                .map(|_| char::from(BASE64[rng.gen_range(0..BASE64.len())]))
                .chain(std::iter::once('='))
                .collect();
            assert_eq!(weak_secret(&encoded), None, "{encoded}");
        }
    }

    #[test]
    fn weak_secrets_are_refused_outside_localhost() {
        assert_eq!(weak_secret(STRONG), None);
        assert!(weak_secret("").is_some());
        assert!(weak_secret("short").is_some());
        assert!(weak_secret(&"a".repeat(64)).is_some());
        assert!(weak_secret("changeme-changeme-changeme-changeme-1234").is_some());
        assert!(weak_secret("0123456789abcdef0123456789abcdef").is_some());
        let loopback: SocketAddr = "127.0.0.1:8080".parse().expect("addr");
        let public: SocketAddr = "0.0.0.0:8080".parse().expect("addr");
        let empty = [StartupSecret {
            name: "RCORD_TOTP_SECRET",
            value: "",
            required: true,
        }];
        assert_eq!(startup_refusal(loopback, false, &empty), None);
        let refusal = startup_refusal(public, false, &empty).expect("refused");
        assert!(refusal.contains("RCORD_TOTP_SECRET is not set"));
        assert!(startup_refusal(loopback, true, &empty)
            .expect("production")
            .contains("RCORD_ENV=production"));
        let strong = [
            StartupSecret {
                name: "RCORD_TOTP_SECRET",
                value: STRONG,
                required: true,
            },
            StartupSecret {
                name: "RCORD_ATTACHMENT_URL_SECRET",
                value: "",
                required: false,
            },
        ];
        assert_eq!(startup_refusal(public, true, &strong), None);
    }
}
