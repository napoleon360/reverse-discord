use crate::ids::Snowflake;
use crate::rest::{SessionResponse, User};
use serde::{Deserialize, Serialize};

pub const EMAIL_MIN_CHARS: usize = 3;
pub const EMAIL_MAX_CHARS: usize = 254;
pub const EMAIL_LOCAL_MAX_CHARS: usize = 64;
pub const EMAIL_LABEL_MAX_CHARS: usize = 63;
pub const EMAIL_VERIFY_TTL_SECS: i64 = 1_800;
pub const PASSWORD_RESET_TTL_SECS: i64 = 1_200;
pub const WEBAUTHN_CHALLENGE_TTL_SECS: i64 = 300;
pub const WEBAUTHN_TIMEOUT_MS: u64 = 120_000;
pub const QR_LOGIN_TTL_SECS: i64 = 120;
pub const MAX_PASSKEYS: i64 = 10;
pub const PASSKEY_LABEL_MAX_CHARS: usize = 64;
pub const DEFAULT_USERNAME_COOLDOWN_DAYS: u32 = 7;
pub const USERNAME_COOLDOWN_MAX_DAYS: u32 = 365;
pub const QR_LOGIN_PREFIX: &str = "rcord://qr-login/";
pub const ACCOUNT_TOKEN_HEX_CHARS: usize = 64;
pub const VERIFY_EMAIL_PATH: &str = "/verify-email";
pub const RESET_PASSWORD_PATH: &str = "/reset-password";

pub const USERNAME_COOLDOWN: &str = "USERNAME_COOLDOWN";
pub const USERNAME_COOLDOWN_CODE: i32 = 40123;
pub const INVALID_LINK: &str = "INVALID_LINK: this link is invalid, already used or expired";
pub const INVALID_LINK_CODE: i32 = 40124;
pub const EMAIL_DISABLED: &str = "EMAIL_DISABLED: this instance does not send e-mail";
pub const EMAIL_DISABLED_CODE: i32 = 40125;
pub const PASSKEY_LIMIT: &str = "PASSKEY_LIMIT: an account keeps at most 10 passkeys";
pub const PASSKEY_LIMIT_CODE: i32 = 40126;
pub const PASSKEY_REFUSED: &str = "PASSKEY_REFUSED: the passkey could not be verified";
pub const PASSKEY_REFUSED_CODE: i32 = 40127;
pub const PASSKEY_CLONED: &str =
    "PASSKEY_CLONED: the signature counter of this passkey went backwards; it may have been copied";
pub const PASSKEY_CLONED_CODE: i32 = 40128;
pub const QR_LOGIN_EXPIRED: &str = "QR_LOGIN_EXPIRED: this QR code expired or was already used";
pub const QR_LOGIN_EXPIRED_CODE: i32 = 40129;
pub const INVALID_EMAIL: &str = "INVALID_EMAIL: this e-mail address is not valid";
pub const INVALID_EMAIL_CODE: i32 = 40130;

const EMAIL_FORBIDDEN: [char; 13] = [
    '<', '>', '(', ')', '[', ']', '\\', ',', ';', ':', '"', '`', '\'',
];

pub fn normalize_email(raw: &str) -> Option<String> {
    let email = raw.trim().to_lowercase();
    let length = email.chars().count();
    if !(EMAIL_MIN_CHARS..=EMAIL_MAX_CHARS).contains(&length) {
        return None;
    }
    let (local, domain) = email.split_once('@')?;
    let local_length = local.chars().count();
    let local_ok = (1..=EMAIL_LOCAL_MAX_CHARS).contains(&local_length)
        && !local.starts_with('.')
        && !local.ends_with('.')
        && !local.contains("..")
        && local.chars().all(|c| {
            !c.is_whitespace() && !c.is_control() && !EMAIL_FORBIDDEN.contains(&c) && c != '@'
        });
    let labels: Vec<&str> = domain.split('.').collect();
    let domain_ok = labels.len() >= 2
        && labels.iter().all(|label| {
            let count = label.chars().count();
            (1..=EMAIL_LABEL_MAX_CHARS).contains(&count)
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
        && labels
            .last()
            .is_some_and(|tld| tld.chars().any(|c| !c.is_ascii_digit()));
    (local_ok && domain_ok).then_some(email)
}

pub fn well_formed_token(token: &str) -> bool {
    token.len() == ACCOUNT_TOKEN_HEX_CHARS && token.bytes().all(|byte| byte.is_ascii_hexdigit())
}

pub fn qr_token_of(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let token = trimmed.strip_prefix(QR_LOGIN_PREFIX).unwrap_or(trimmed);
    let token = token.trim_end_matches('/').to_ascii_lowercase();
    well_formed_token(&token).then_some(token)
}

pub fn cooldown_secs(days: u32) -> i64 {
    i64::from(days.min(USERNAME_COOLDOWN_MAX_DAYS)) * 86_400
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailStatus {
    pub email: Option<String>,
    pub email_verified: bool,
    pub pending_email: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetEmailRequest {
    pub email: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoveEmailRequest {
    #[serde(default)]
    pub password: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenRequest {
    pub token: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordResetRequest {
    pub email: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasswordResetConfirm {
    pub token: String,
    pub new_password: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Accepted {
    pub accepted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeUsernameRequest {
    pub username: String,
    #[serde(default)]
    pub password: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UsernameChanged {
    pub user: User,
    pub username_changed_at: i64,
    pub next_change_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsernameCooldown {
    pub code: i32,
    pub message: String,
    pub next_change_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyInfo {
    pub id: Snowflake,
    pub label: String,
    pub algorithm: i64,
    pub transports: Vec<String>,
    pub created_at: i64,
    pub last_used_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelyingParty {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasskeyUser {
    pub id: String,
    pub name: String,
    pub display_name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialParameter {
    #[serde(rename = "type")]
    pub kind: String,
    pub alg: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CredentialDescriptor {
    #[serde(rename = "type")]
    pub kind: String,
    pub id: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub transports: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticatorSelection {
    pub resident_key: String,
    pub require_resident_key: bool,
    pub user_verification: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreationOptions {
    pub rp: RelyingParty,
    pub user: PasskeyUser,
    pub challenge: String,
    pub pub_key_cred_params: Vec<CredentialParameter>,
    pub timeout: u64,
    pub exclude_credentials: Vec<CredentialDescriptor>,
    pub authenticator_selection: AuthenticatorSelection,
    pub attestation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestOptions {
    pub challenge: String,
    pub timeout: u64,
    pub rp_id: String,
    pub allow_credentials: Vec<CredentialDescriptor>,
    pub user_verification: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PasskeyCeremony<T> {
    pub public_key: T,
    pub origin: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttestationResponse {
    #[serde(rename = "clientDataJSON")]
    pub client_data_json: String,
    pub attestation_object: String,
    #[serde(default)]
    pub transports: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RegistrationCredential {
    pub id: String,
    pub raw_id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub response: AttestationResponse,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssertionResponse {
    #[serde(rename = "clientDataJSON")]
    pub client_data_json: String,
    pub authenticator_data: String,
    pub signature: String,
    #[serde(default)]
    pub user_handle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthenticationCredential {
    pub id: String,
    pub raw_id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub response: AssertionResponse,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyRegisterFinish {
    pub label: String,
    pub credential: RegistrationCredential,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyLoginFinish {
    pub credential: AuthenticationCredential,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_token: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeySudoFinish {
    pub credential: AuthenticationCredential,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfirmPassword {
    #[serde(default)]
    pub password: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QrLoginState {
    Pending,
    Scanned,
    Approved,
    Cancelled,
    Expired,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrLoginStart {
    pub challenge_id: Snowflake,
    pub qr_token: String,
    pub qr_uri: String,
    pub poll_secret: String,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrPollRequest {
    pub challenge_id: Snowflake,
    pub poll_secret: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct QrPoll {
    pub state: QrLoginState,
    pub expires_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<SessionResponse>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrScanRequest {
    pub qr_token: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrRequester {
    pub ip_addr: Option<String>,
    pub user_agent: Option<String>,
    pub browser: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrScan {
    pub challenge_id: Snowflake,
    pub requester: QrRequester,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrDecisionRequest {
    pub challenge_id: Snowflake,
}

pub fn browser_label(agent: Option<&str>) -> String {
    let Some(agent) = agent else {
        return "Navigateur inconnu".into();
    };
    let browser = if agent.contains("rcord-desktop") || agent.contains("rcord/") {
        "Application rcord"
    } else if agent.contains("Edg/") {
        "Microsoft Edge"
    } else if agent.contains("OPR/") {
        "Opera"
    } else if agent.contains("Firefox/") {
        "Firefox"
    } else if agent.contains("Chrome/") {
        "Chrome"
    } else if agent.contains("Safari/") {
        "Safari"
    } else {
        "Navigateur inconnu"
    };
    let system = if agent.contains("Android") {
        Some("Android")
    } else if agent.contains("iPhone") || agent.contains("iPad") {
        Some("iOS")
    } else if agent.contains("Windows") {
        Some("Windows")
    } else if agent.contains("Mac OS X") || agent.contains("Macintosh") {
        Some("macOS")
    } else if agent.contains("Linux") {
        Some("Linux")
    } else {
        None
    };
    match system {
        Some(system) => format!("{browser} sur {system}"),
        None => browser.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_trimmed_lowercased_and_checked() {
        assert_eq!(
            normalize_email("  Alice.Martin+rcord@Exemple.FR "),
            Some("alice.martin+rcord@exemple.fr".into())
        );
        assert_eq!(
            normalize_email("élodie@café.fr"),
            Some("élodie@café.fr".into())
        );
        for invalid in [
            "",
            "a@b",
            "alice",
            "alice@",
            "@exemple.fr",
            "a b@exemple.fr",
            "alice@exemple",
            "alice@@exemple.fr",
            "alice@exemple..fr",
            "alice@-exemple.fr",
            "alice@exemple.123",
            ".alice@exemple.fr",
            "al..ice@exemple.fr",
            "alice<x>@exemple.fr",
            "alice@exem_ple.fr",
        ] {
            assert_eq!(normalize_email(invalid), None, "{invalid}");
        }
        let long = format!("{}@exemple.fr", "a".repeat(65));
        assert_eq!(normalize_email(&long), None);
        let huge = format!("a@{}.fr", "b".repeat(260));
        assert_eq!(normalize_email(&huge), None);
    }

    #[test]
    fn qr_tokens_are_read_from_the_link_or_bare() {
        let token = "ab".repeat(32);
        assert_eq!(
            qr_token_of(&format!("{QR_LOGIN_PREFIX}{token}")),
            Some(token.clone())
        );
        assert_eq!(
            qr_token_of(&format!("  {} ", token.to_uppercase())),
            Some(token.clone())
        );
        assert_eq!(qr_token_of("rcord://qr-login/zz"), None);
        assert_eq!(qr_token_of("https://exemple.fr"), None);
        assert!(well_formed_token(&"0f".repeat(32)));
        assert!(!well_formed_token("0f"));
    }

    #[test]
    fn the_cooldown_is_bounded_and_browsers_are_named() {
        assert_eq!(cooldown_secs(7), 604_800);
        assert_eq!(cooldown_secs(0), 0);
        assert_eq!(cooldown_secs(10_000), 365 * 86_400);
        assert_eq!(
            browser_label(Some(
                "Mozilla/5.0 (Windows NT 10.0) AppleWebKit Chrome/131.0 Safari/537.36"
            )),
            "Chrome sur Windows"
        );
        assert_eq!(
            browser_label(Some(
                "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko Firefox/133.0"
            )),
            "Firefox sur Linux"
        );
        assert_eq!(browser_label(None), "Navigateur inconnu");
    }

    #[test]
    fn credentials_use_the_webauthn_json_names() {
        let credential: AuthenticationCredential = serde_json::from_value(serde_json::json!({
            "id": "abc",
            "rawId": "abc",
            "type": "public-key",
            "response": {
                "clientDataJSON": "e30",
                "authenticatorData": "AA",
                "signature": "AA",
                "userHandle": null
            }
        }))
        .expect("credential");
        assert_eq!(credential.response.client_data_json, "e30");
        let options = RequestOptions {
            challenge: "c".into(),
            timeout: WEBAUTHN_TIMEOUT_MS,
            rp_id: "exemple.fr".into(),
            allow_credentials: Vec::new(),
            user_verification: "required".into(),
        };
        let json = serde_json::to_value(&options).expect("json");
        assert_eq!(json["rpId"], "exemple.fr");
        assert_eq!(json["userVerification"], "required");
        assert!(json["allowCredentials"].as_array().is_some());
    }
}
