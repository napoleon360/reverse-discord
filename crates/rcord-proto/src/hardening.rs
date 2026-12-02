use crate::ids::UserId;
use serde::{Deserialize, Serialize};

pub const ADMIN_2FA_REQUIRED: &str = "ADMIN_2FA_REQUIRED";
pub const ADMIN_2FA_REQUIRED_CODE: i32 = 40057;
pub const ADMIN_2FA_REQUIRED_MESSAGE: &str =
    "ADMIN_2FA_REQUIRED: enable two-factor authentication (TOTP) before using the administration routes";
pub const SUDO_REQUIRED: &str = "SUDO_REQUIRED";
pub const SUDO_REQUIRED_CODE: i32 = 40058;
pub const SUDO_REQUIRED_MESSAGE: &str =
    "SUDO_REQUIRED: confirm your current password or a two-factor code (valid 10 minutes) before this action";
pub const ADMIN_NOT_ALLOWED: &str = "ADMIN_NOT_ALLOWLISTED";
pub const ADMIN_NOT_ALLOWED_CODE: i32 = 40059;
pub const ADMIN_NOT_ALLOWED_MESSAGE: &str =
    "ADMIN_NOT_ALLOWLISTED: this account is not listed in RCORD_ADMIN_ALLOWLIST on the host";
pub const PRIVILEGED_FIELD_CODE: i32 = 40060;
pub const PRIVILEGED_FIELD_MESSAGE: &str =
    "privileged fields (is_admin, is_instance_admin, is_system, system) cannot be set through the API";
pub const INVALID_CREDENTIALS_CODE: i32 = 40061;
pub const INVALID_CREDENTIALS: &str = "Identifiants invalides";
pub const WEAK_PASSWORD_CODE: i32 = 40062;
pub const STORAGE_QUOTA_CODE: i32 = 40063;
pub const USER_STORAGE_FULL: &str =
    "your storage quota is reached: delete files or ask an administrator for more space";
pub const INSTANCE_STORAGE_FULL: &str =
    "this instance has reached its storage quota: no new file can be stored for now";
pub const LOGIN_LOCKED_CODE: i32 = 40064;
pub const LOGIN_LOCKED: &str = "too many failed attempts on this account: wait before trying again";
pub const REGISTRATION_LOCKED_CODE: i32 = 40065;
pub const REGISTRATION_LOCKED: &str =
    "the registration mode is fixed by RCORD_REGISTRATION_MODE on the host";
pub const ORIGIN_REFUSED_CODE: i32 = 40066;
pub const ORIGIN_REFUSED: &str = "request origin is not allowed (RCORD_ALLOWED_ORIGINS)";
pub const REFRESH_REFUSED_CODE: i32 = 40067;
pub const REFRESH_REFUSED: &str = "refresh token invalid, expired or already used";
pub const MANAGED_ROLE_CODE: i32 = 40097;
pub const MANAGED_ROLE: &str =
    "this role is managed by an application and follows its installation, it cannot be assigned or withdrawn by hand";
pub const ANIMATION_TOO_LARGE_CODE: i32 = 40098;
pub const ANIMATION_TOO_LARGE: &str =
    "this animation holds too many frames or pixels to be processed";
pub const IMAGE_TOO_LARGE_CODE: i32 = 40099;
pub const IMAGE_TOO_LARGE: &str = "this image exceeds the processing limits";
pub const IMAGE_UNREADABLE_CODE: i32 = 40100;
pub const IMAGE_UNREADABLE: &str = "this image could not be decoded";
pub const HASHING_BUSY_CODE: i32 = 50004;
pub const HASHING_BUSY: &str = "authentication is busy, retry in a few seconds";

pub const SUDO_WINDOW_SECS: i64 = 600;
pub const MAX_ACTIVE_SESSIONS: usize = 10;
pub const LOGIN_LOCK_THRESHOLD: u32 = 5;
pub const LOGIN_LOCK_BASE_SECS: i64 = 30;
pub const LOGIN_LOCK_MAX_SECS: i64 = 900;
pub const LOGIN_FAILURE_MEMORY_SECS: i64 = 86_400;
pub const PASSWORD_MIN_CHARS: usize = 12;
pub const PASSWORD_MAX_CHARS: usize = 128;
pub const PRIVILEGED_FIELDS: [&str; 4] = ["is_admin", "is_instance_admin", "is_system", "system"];
pub const REFRESH_COOKIE: &str = "rcord_refresh";
pub const REFRESH_COOKIE_PATH: &str = "/api/v1/auth";
pub const SECURITY_LOG_LISTED: i64 = 200;

const COMMON_PASSWORDS: &[&str] = &[
    "password",
    "passw0rd",
    "motdepasse",
    "123456",
    "1234567",
    "12345678",
    "123456789",
    "1234567890",
    "12345678910",
    "123123",
    "111111",
    "000000",
    "654321",
    "666666",
    "987654321",
    "qwerty",
    "qwertyuiop",
    "azerty",
    "azertyuiop",
    "asdfgh",
    "asdfghjkl",
    "qwertz",
    "zxcvbnm",
    "abc123",
    "abcdef",
    "abcdefgh",
    "iloveyou",
    "jetaime",
    "monkey",
    "dragon",
    "letmein",
    "welcome",
    "bienvenue",
    "football",
    "baseball",
    "soccer",
    "basketball",
    "master",
    "shadow",
    "sunshine",
    "princess",
    "superman",
    "batman",
    "starwars",
    "pokemon",
    "minecraft",
    "fortnite",
    "roblox",
    "discord",
    "rcord",
    "admin",
    "administrator",
    "administrateur",
    "root",
    "toor",
    "changeme",
    "default",
    "secret",
    "access",
    "login",
    "guest",
    "test",
    "testing",
    "trustno1",
    "whatever",
    "freedom",
    "hello",
    "bonjour",
    "salut",
    "soleil",
    "chocolat",
    "doudou",
    "loveme",
    "lovely",
    "michael",
    "jordan",
    "charlie",
    "thomas",
    "nicolas",
    "marseille",
    "paris",
    "france",
    "liverpool",
    "chelsea",
    "arsenal",
    "barcelona",
    "computer",
    "internet",
    "samsung",
    "google",
    "apple",
    "microsoft",
    "windows",
    "linux",
    "ubuntu",
    "raspberry",
    "raspberrypi",
    "hunter",
    "hunter2",
    "killer",
    "ninja",
    "mustang",
    "harley",
    "ranger",
    "matrix",
    "summer",
    "winter",
    "spring",
    "autumn",
    "flower",
    "cookie",
    "cheese",
    "pepper",
    "ginger",
    "butterfly",
    "purple",
    "orange",
    "banana",
    "correcthorsebatterystaple",
    "zaq12wsx",
    "1q2w3e4r",
    "1qaz2wsx",
];

const KEYBOARD_ROWS: [&str; 6] = [
    "qwertyuiopasdfghjklzxcvbnm",
    "azertyuiopqsdfghjklmwxcvbn",
    "qwertzuiopasdfghjklyxcvbnm",
    "1234567890",
    "abcdefghijklmnopqrstuvwxyz",
    "1qaz2wsx3edc4rfv5tgb6yhn7ujm8ik9ol0p",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PasswordIssue {
    TooShort,
    TooLong,
    Common,
    Repetitive,
    MatchesUsername,
}

impl PasswordIssue {
    pub const fn message(self) -> &'static str {
        match self {
            Self::TooShort => "password: at least 12 characters",
            Self::TooLong => "password: at most 128 characters",
            Self::Common => "password: too common, it appears in lists of leaked passwords",
            Self::Repetitive => "password: too repetitive or predictable (repeated characters, sequences, keyboard rows)",
            Self::MatchesUsername => "password: must not be your username",
        }
    }
}

fn letters_and_digits(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

fn leet(c: char) -> char {
    match c {
        '0' => 'o',
        '1' => 'i',
        '3' => 'e',
        '4' => 'a',
        '5' => 's',
        '7' => 't',
        '@' => 'a',
        '$' => 's',
        other => other,
    }
}

fn core_of(normalized: &str) -> &str {
    normalized.trim_matches(|c: char| c.is_ascii_digit())
}

fn is_common(password: &str) -> bool {
    let plain = letters_and_digits(password);
    let unleeted: String = password
        .chars()
        .flat_map(char::to_lowercase)
        .map(leet)
        .filter(|c| c.is_alphanumeric())
        .collect();
    let core = core_of(&plain);
    let unleeted_core: String = core.chars().map(leet).collect();
    let candidates = [
        plain.as_str(),
        core,
        unleeted.as_str(),
        unleeted_core.as_str(),
    ];
    let common = candidates.iter().any(|candidate| {
        !candidate.is_empty() && COMMON_PASSWORDS.iter().any(|known| known == candidate)
    });
    common
}

fn smallest_period(chars: &[char]) -> usize {
    (1..=chars.len())
        .find(|period| {
            chars.len().is_multiple_of(*period)
                && chars
                    .chunks(*period)
                    .all(|chunk| chunk == &chars[..*period])
        })
        .unwrap_or(chars.len())
}

fn is_repetitive(password: &str) -> bool {
    let chars: Vec<char> = password.chars().flat_map(char::to_lowercase).collect();
    let mut distinct = chars.clone();
    distinct.sort_unstable();
    distinct.dedup();
    if distinct.len() < 5 {
        return true;
    }
    if smallest_period(&chars) <= 4 {
        return true;
    }
    let compact = letters_and_digits(password);
    let points: Vec<i64> = compact.chars().map(|c| i64::from(u32::from(c))).collect();
    if points.len() >= 2 {
        let steady = points
            .windows(2)
            .filter(|pair| (pair[1] - pair[0]).abs() <= 1)
            .count();
        if steady * 5 >= (points.len() - 1) * 4 {
            return true;
        }
    }
    compact.len() >= 6
        && KEYBOARD_ROWS.iter().any(|row| {
            let doubled = format!("{row}{row}");
            let reversed: String = doubled.chars().rev().collect();
            doubled.contains(compact.as_str()) || reversed.contains(compact.as_str())
        })
}

fn matches_username(password: &str, username: &str) -> bool {
    let name = letters_and_digits(username);
    let secret = letters_and_digits(password);
    if name.is_empty() {
        return false;
    }
    if secret == name || password.trim().eq_ignore_ascii_case(username.trim()) {
        return true;
    }
    name.chars().count() >= 3
        && secret.contains(name.as_str())
        && secret.chars().count().saturating_sub(name.chars().count()) < 6
}

pub fn password_problem(password: &str, username: &str) -> Option<PasswordIssue> {
    let length = password.chars().count();
    if length < PASSWORD_MIN_CHARS {
        return Some(PasswordIssue::TooShort);
    }
    if length > PASSWORD_MAX_CHARS {
        return Some(PasswordIssue::TooLong);
    }
    if matches_username(password, username) {
        return Some(PasswordIssue::MatchesUsername);
    }
    if is_common(password) {
        return Some(PasswordIssue::Common);
    }
    if is_repetitive(password) {
        return Some(PasswordIssue::Repetitive);
    }
    None
}

pub const fn lockout_secs(failures: u32) -> i64 {
    if failures < LOGIN_LOCK_THRESHOLD {
        return 0;
    }
    let doublings = failures - LOGIN_LOCK_THRESHOLD;
    if doublings >= 5 {
        return LOGIN_LOCK_MAX_SECS;
    }
    let secs = LOGIN_LOCK_BASE_SECS << doublings;
    if secs > LOGIN_LOCK_MAX_SECS {
        LOGIN_LOCK_MAX_SECS
    } else {
        secs
    }
}

pub fn privileged_field(body: &serde_json::Value) -> Option<&'static str> {
    let object = body.as_object()?;
    PRIVILEGED_FIELDS
        .into_iter()
        .find(|field| object.contains_key(*field))
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefreshRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_id: Option<crate::ids::UserId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SudoRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub totp_code: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SudoGrant {
    pub sudo_until: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityLogOutcome {
    Allowed,
    Denied,
    Host,
}

impl SecurityLogOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Denied => "denied",
            Self::Host => "host",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        [Self::Allowed, Self::Denied, Self::Host]
            .into_iter()
            .find(|outcome| outcome.as_str() == raw)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SecurityLogEntry {
    pub id: i64,
    pub created_at: i64,
    pub user_id: Option<UserId>,
    pub ip_addr: Option<String>,
    pub user_agent: Option<String>,
    pub method: String,
    pub route: String,
    pub status: u16,
    pub outcome: SecurityLogOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn issue_code(issue: PasswordIssue) -> &'static str {
        match issue {
            PasswordIssue::TooShort => "too_short",
            PasswordIssue::TooLong => "too_long",
            PasswordIssue::Common => "common",
            PasswordIssue::Repetitive => "repetitive",
            PasswordIssue::MatchesUsername => "matches_username",
        }
    }

    #[test]
    fn password_vectors_shared_with_the_interface_hold() {
        let vectors: Vec<serde_json::Value> =
            serde_json::from_str(include_str!("password_vectors.json")).expect("vectors");
        assert!(vectors.len() >= 20);
        for vector in vectors {
            let password = vector["password"].as_str().expect("password");
            let username = vector["username"].as_str().expect("username");
            assert_eq!(
                password_problem(password, username).map(issue_code),
                vector["issue"].as_str(),
                "{password:?} for {username:?}"
            );
        }
    }

    #[test]
    fn passwords_need_twelve_characters_and_must_not_be_trivial() {
        for strong in [
            "correct horse battery",
            "j34 une phrase de passe solide",
            "Tr0mbone-Lune-Cerise",
            "vélo rouge sur la colline",
        ] {
            assert_eq!(password_problem(strong, "alice"), None, "{strong}");
        }
        assert_eq!(
            password_problem("court1234", "alice"),
            Some(PasswordIssue::TooShort)
        );
        assert_eq!(
            password_problem(&"x".repeat(129), "alice"),
            Some(PasswordIssue::TooLong)
        );
        for common in [
            "password1234",
            "Password!!!!",
            "azertyuiop12",
            "123456789012",
            "P4ssw0rd2024",
            "motdepasse99",
        ] {
            assert!(password_problem(common, "alice").is_some(), "{common}");
        }
        for repetitive in [
            "aaaaaaaaaaaa",
            "abababababab",
            "abcdabcdabcd",
            "abcdefghijklmn",
            "qwertyuiopasd",
            "zyxwvutsrqpo",
        ] {
            assert!(
                password_problem(repetitive, "alice").is_some(),
                "{repetitive}"
            );
        }
        assert_eq!(
            password_problem("AliceWonderland", "alicewonderland"),
            Some(PasswordIssue::MatchesUsername)
        );
        assert_eq!(
            password_problem("gerard_lambert!", "Gerard.Lambert"),
            Some(PasswordIssue::MatchesUsername)
        );
        assert_eq!(
            password_problem("bernadette2024", "bernadette"),
            Some(PasswordIssue::MatchesUsername)
        );
        assert_eq!(password_problem("alice aime les orages", "alice"), None);
    }

    #[test]
    fn lockouts_double_from_thirty_seconds_and_stop_at_fifteen_minutes() {
        assert_eq!(lockout_secs(0), 0);
        assert_eq!(lockout_secs(4), 0);
        assert_eq!(lockout_secs(5), 30);
        assert_eq!(lockout_secs(6), 60);
        assert_eq!(lockout_secs(7), 120);
        assert_eq!(lockout_secs(9), 480);
        assert_eq!(lockout_secs(10), LOGIN_LOCK_MAX_SECS);
        assert_eq!(lockout_secs(u32::MAX), LOGIN_LOCK_MAX_SECS);
    }

    #[test]
    fn privileged_fields_are_spotted_at_the_top_level_only() {
        assert_eq!(
            privileged_field(&json!({ "username": "a", "is_admin": true })),
            Some("is_admin")
        );
        assert_eq!(
            privileged_field(&json!({ "is_instance_admin": false })),
            Some("is_instance_admin")
        );
        assert_eq!(privileged_field(&json!({ "system": 1 })), Some("system"));
        assert_eq!(
            privileged_field(&json!({ "is_system": true })),
            Some("is_system")
        );
        assert_eq!(
            privileged_field(&json!({ "embeds": [{ "is_admin": true }] })),
            None
        );
        assert_eq!(privileged_field(&json!(["is_admin"])), None);
        assert!(
            serde_json::from_value::<SudoRequest>(json!({ "password": "x", "admin": true }))
                .is_err()
        );
        assert!(serde_json::from_value::<RefreshRequest>(json!({})).is_ok());
        assert_eq!(
            SecurityLogOutcome::parse("denied"),
            Some(SecurityLogOutcome::Denied)
        );
        assert_eq!(SecurityLogOutcome::parse("root"), None);
    }
}
