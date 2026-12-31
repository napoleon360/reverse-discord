use crate::ids::{ApplicationId, GuildId, UserId};
use crate::Permissions;
use serde::{Deserialize, Serialize};

pub const OAUTH_ACCESS_PREFIX: &str = "rcord_oat_";
pub const OAUTH_REFRESH_PREFIX: &str = "rcord_ort_";
pub const OAUTH_SECRET_PREFIX: &str = "rcord_ocs_";
pub const OAUTH_ACCESS_TTL_SECS: i64 = 3_600;
pub const OAUTH_REFRESH_TTL_SECS: i64 = 30 * 86_400;
pub const OAUTH_CODE_TTL_SECS: i64 = 60;
pub const OAUTH_REDIRECTS_MAX: usize = 10;
pub const OAUTH_REDIRECT_MAX_CHARS: usize = 512;
pub const OAUTH_STATE_MAX_CHARS: usize = 1_024;
pub const OAUTH_GRANTS_MAX: i64 = 100;
pub const OAUTH_LOGINS_PER_GRANT: i64 = 50;
pub const OAUTH_VERIFIER_MIN_CHARS: usize = 43;
pub const OAUTH_VERIFIER_MAX_CHARS: usize = 128;
const OAUTH_CHALLENGE_CHARS: usize = 43;

pub const OAUTH_REDIRECT_REFUSED_CODE: i32 = 40193;
pub const OAUTH_REDIRECT_REFUSED: &str =
    "this return address is not accepted: write it exactly as a browser opens it, in https, or in http on this machine only, without a fragment, a user name or a password";
pub const OAUTH_ACCOUNT_CHANGED_CODE: i32 = 40194;
pub const OAUTH_ACCOUNT_CHANGED: &str =
    "another account is signed in now: read the request again before answering";
pub const OAUTH_GRANTS_FULL_CODE: i32 = 40195;
pub const OAUTH_GRANTS_FULL: &str =
    "this account already gave access to 100 applications: revoke one first";

pub const OAUTH_AUTHORIZATIONS_UPDATE: &str = "OAUTH_AUTHORIZATIONS_UPDATE";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum OauthScope {
    #[serde(rename = "identify")]
    Identify,
    #[serde(rename = "email")]
    Email,
    #[serde(rename = "guilds")]
    Guilds,
    #[serde(rename = "guilds.members.read")]
    GuildsMembersRead,
    #[serde(rename = "bot")]
    Bot,
    #[serde(rename = "applications.commands")]
    ApplicationsCommands,
}

impl OauthScope {
    pub const ALL: [Self; 6] = [
        Self::Identify,
        Self::Email,
        Self::Guilds,
        Self::GuildsMembersRead,
        Self::Bot,
        Self::ApplicationsCommands,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Identify => "identify",
            Self::Email => "email",
            Self::Guilds => "guilds",
            Self::GuildsMembersRead => "guilds.members.read",
            Self::Bot => "bot",
            Self::ApplicationsCommands => "applications.commands",
        }
    }

    pub const fn bit(self) -> i64 {
        match self {
            Self::Identify => 1,
            Self::Email => 1 << 1,
            Self::Guilds => 1 << 2,
            Self::GuildsMembersRead => 1 << 3,
            Self::Bot => 1 << 4,
            Self::ApplicationsCommands => 1 << 5,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OauthScopes(i64);

impl OauthScopes {
    pub const PERSONAL: Self = Self(
        OauthScope::Identify.bit()
            | OauthScope::Email.bit()
            | OauthScope::Guilds.bit()
            | OauthScope::GuildsMembersRead.bit(),
    );
    pub const GUILD_LIST: Self =
        Self(OauthScope::Guilds.bit() | OauthScope::GuildsMembersRead.bit());
    pub const SHELTERED: Self = Self(OauthScope::Email.bit() | Self::GUILD_LIST.0);

    pub const fn from_bits(bits: i64) -> Self {
        Self(bits & 0b11_1111)
    }

    pub const fn bits(self) -> i64 {
        self.0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn has(self, scope: OauthScope) -> bool {
        self.0 & scope.bit() != 0
    }

    pub const fn with(self, scope: OauthScope) -> Self {
        Self(self.0 | scope.bit())
    }

    pub const fn within(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    pub const fn without(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    pub const fn covers(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn list(self) -> Vec<OauthScope> {
        OauthScope::ALL
            .into_iter()
            .filter(|scope| self.has(*scope))
            .collect()
    }

    pub fn text(self) -> String {
        let words: Vec<&str> = self.list().into_iter().map(OauthScope::as_str).collect();
        words.join(" ")
    }

    pub fn parse(raw: &str) -> Option<Self> {
        let mut found = Self::default();
        for word in raw.split(' ').filter(|word| !word.is_empty()) {
            let scope = OauthScope::ALL
                .into_iter()
                .find(|scope| scope.as_str() == word)?;
            found = found.with(scope);
        }
        Some(found)
    }

    pub fn acceptable(self) -> bool {
        let personal = self.within(Self::PERSONAL);
        if personal.is_empty() {
            self.has(OauthScope::Bot) || self.has(OauthScope::ApplicationsCommands)
        } else {
            personal.has(OauthScope::Identify)
        }
    }

    pub const fn installs_for_the_person(self) -> bool {
        self.has(OauthScope::ApplicationsCommands) && !self.has(OauthScope::Bot)
    }
}

pub fn valid_code_challenge(challenge: &str) -> bool {
    challenge.len() == OAUTH_CHALLENGE_CHARS
        && challenge
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn valid_code_verifier(verifier: &str) -> bool {
    (OAUTH_VERIFIER_MIN_CHARS..=OAUTH_VERIFIER_MAX_CHARS).contains(&verifier.len())
        && verifier
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~'))
}

pub fn valid_state(state: &str) -> bool {
    state.chars().count() <= OAUTH_STATE_MAX_CHARS && !state.chars().any(char::is_control)
}

fn local_address(uri: &str) -> Option<(&'static str, &'static str, &str)> {
    let (scheme, rest) = ["https://", "http://"]
        .into_iter()
        .find_map(|scheme| uri.strip_prefix(scheme).map(|rest| (scheme, rest)))?;
    let (host, rest) = ["127.0.0.1", "[::1]", "localhost"]
        .into_iter()
        .find_map(|host| rest.strip_prefix(host).map(|rest| (host, rest)))?;
    let Some(numbered) = rest.strip_prefix(':') else {
        return rest.starts_with('/').then_some((scheme, host, rest));
    };
    let (port, path) = numbered.split_at(numbered.find('/')?);
    let written = !port.starts_with('0') && port.bytes().all(|byte| byte.is_ascii_digit());
    (written && port.parse::<u16>().is_ok()).then_some((scheme, host, path))
}

pub fn is_local_address(uri: &str) -> bool {
    local_address(uri).is_some()
}

pub fn redirect_matches(registered: &str, presented: &str) -> bool {
    if registered == presented {
        return true;
    }
    match (local_address(registered), local_address(presented)) {
        (Some(known), Some(asked)) => known == asked,
        _ => false,
    }
}

pub fn is_oauth_token(token: &str) -> bool {
    token.starts_with(OAUTH_ACCESS_PREFIX) || token.starts_with(OAUTH_REFRESH_PREFIX)
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppOauthSettings {
    pub application_id: ApplicationId,
    pub redirect_uris: Vec<String>,
    pub public_client: bool,
    pub has_secret: bool,
    pub version: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateAppOauthRequest {
    pub redirect_uris: Vec<String>,
    pub public_client: bool,
    pub version: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResetOauthSecretRequest {
    pub version: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OauthSecretReset {
    pub client_secret: String,
    pub settings: AppOauthSettings,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationQuery {
    #[serde(default)]
    pub client_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_type: Option<String>,
    #[serde(default)]
    pub scope: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_challenge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code_challenge_method: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthorizationFault {
    InvalidRequest,
    InvalidScope,
    UnsupportedResponseType,
}

impl AuthorizationFault {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRequest => "invalid_request",
            Self::InvalidScope => "invalid_scope",
            Self::UnsupportedResponseType => "unsupported_response_type",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizedReturn {
    pub uri: String,
    pub host: String,
    pub local: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationPreview {
    pub account_id: UserId,
    pub application_id: ApplicationId,
    pub name: String,
    pub description: String,
    pub icon_url: Option<String>,
    pub verified: bool,
    pub scopes: Vec<OauthScope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub returns_to: Option<AuthorizedReturn>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fault: Option<AuthorizationFault>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    pub sheltered: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub personal: Option<crate::personal_apps::PersonalInstallPreview>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShownApplication {
    pub name: String,
    pub icon_url: Option<String>,
    pub verified: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationDecision {
    #[serde(flatten)]
    pub request: AuthorizationQuery,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    pub account_id: UserId,
    pub accepted: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shown: Option<ShownApplication>,
    #[serde(default)]
    pub share_email: bool,
    #[serde(default)]
    pub share_guilds: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_id: Option<GuildId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub permissions: Option<Permissions>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizationOutcome {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub location: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_in: Option<GuildId>,
    #[serde(default, skip_serializing_if = "crate::embed::is_false")]
    pub installed_for_you: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizedApp {
    pub application_id: ApplicationId,
    pub name: String,
    pub icon_url: Option<String>,
    pub verified: bool,
    pub scopes: Vec<OauthScope>,
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedAuthorizedApp {
    pub application_id: ApplicationId,
    pub name: String,
    pub scopes: Vec<OauthScope>,
    pub created_at: i64,
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_used_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OauthTokens {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: i64,
    pub refresh_token: String,
    pub scope: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OauthFailure {
    pub error: String,
    pub error_description: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OauthUser {
    pub id: UserId,
    pub username: String,
    pub display_name: Option<String>,
    pub avatar_url: Option<String>,
    pub banner_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OauthGuild {
    pub id: GuildId,
    pub name: String,
    pub icon_url: Option<String>,
    pub banner_url: Option<String>,
    pub owner: bool,
    pub permissions: Permissions,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OauthMember {
    pub guild_id: GuildId,
    pub user_id: UserId,
    pub nick: Option<String>,
    pub role_ids: Vec<crate::ids::RoleId>,
    pub joined_at: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scopes_are_bounded_and_written_in_one_order() {
        let read = OauthScopes::parse("guilds  identify guilds").expect("scopes");
        assert_eq!(read.text(), "identify guilds");
        assert_eq!(OauthScopes::parse("identify messages.read"), None);
        assert_eq!(OauthScopes::parse("identify\tguilds"), None);
        assert_eq!(OauthScopes::parse(""), Some(OauthScopes::default()));
        assert_eq!(OauthScopes::from_bits(-1).list(), OauthScope::ALL);
        for (raw, accepted) in [
            ("identify", true),
            ("identify email guilds guilds.members.read", true),
            ("bot", true),
            ("bot applications.commands", true),
            ("bot identify", true),
            ("applications.commands", true),
            ("identify applications.commands", true),
            ("guilds applications.commands", false),
            ("email", false),
            ("bot guilds", false),
            ("", false),
        ] {
            let scopes = OauthScopes::parse(raw).expect(raw);
            assert_eq!(scopes.acceptable(), accepted, "{raw}");
        }
        let all = OauthScopes::from_bits(-1);
        assert_eq!(
            all.within(OauthScopes::PERSONAL)
                .without(OauthScopes::SHELTERED)
                .text(),
            "identify"
        );
        assert_eq!(
            serde_json::to_string(&OauthScopes::GUILD_LIST.list()).expect("json"),
            "[\"guilds\",\"guilds.members.read\"]"
        );
    }

    #[test]
    fn a_return_address_is_compared_letter_by_letter_and_only_a_local_port_is_free() {
        let site = "https://site.example/cb?from=rcord";
        assert!(redirect_matches(site, site));
        for other in [
            "https://site.example/cb",
            "https://site.example/cb?from=rcord&x=1",
            "https://site.example/cb?from=rcor",
            "https://SITE.example/cb?from=rcord",
            "https://site.example:444/cb?from=rcord",
            "http://site.example/cb?from=rcord",
            "https://site.example.evil.test/cb?from=rcord",
            "",
        ] {
            assert!(!redirect_matches(site, other), "{other}");
        }
        for local in ["http://127.0.0.1/cb", "http://127.0.0.1:4000/cb"] {
            assert!(redirect_matches(local, "http://127.0.0.1:53124/cb"));
            assert!(redirect_matches(local, "http://127.0.0.1/cb"));
            for other in [
                "http://localhost:4000/cb",
                "https://127.0.0.1:4000/cb",
                "http://127.0.0.1:4000/cb/",
                "http://127.0.0.1:4000/cb?x=1",
                "http://127.0.0.1:0/cb",
                "http://127.0.0.1:070/cb",
                "http://127.0.0.1:99999/cb",
                "http://127.0.0.1:/cb",
                "http://127.0.0.1:40@evil.test/cb",
                "http://127.0.0.1.evil.test/cb",
                "http://127.0.0.10/cb",
                "http://127.0.0.1:4000",
            ] {
                assert!(!redirect_matches(local, other), "{local} {other}");
            }
        }
        assert!(redirect_matches("http://[::1]/", "http://[::1]:9/"));
        assert!(is_local_address("http://localhost:3000/") && !is_local_address(site));
    }

    #[test]
    fn challenges_verifiers_and_states_are_bounded() {
        assert!(valid_code_challenge(&"a".repeat(43)));
        assert!(!valid_code_challenge(&"a".repeat(42)));
        assert!(!valid_code_challenge(&format!("{}=", "a".repeat(42))));
        assert!(valid_code_verifier(&format!("{}~.-_", "a".repeat(39))));
        assert!(!valid_code_verifier(&"a".repeat(42)));
        assert!(!valid_code_verifier(&"a".repeat(129)));
        assert!(!valid_code_verifier(&"é".repeat(43)));
        assert!(valid_state("a b&c=é"));
        assert!(valid_state(&"é".repeat(OAUTH_STATE_MAX_CHARS)));
        assert!(!valid_state(&"a".repeat(OAUTH_STATE_MAX_CHARS + 1)));
        assert!(!valid_state("a\nb"));
        assert!(is_oauth_token("rcord_oat_00") && is_oauth_token("rcord_ort_00"));
        assert!(!is_oauth_token(&"0".repeat(64)) && !is_oauth_token("rcord_ocs_00"));
    }
}
