use crate::ids::ConnectionId;
use serde::{Deserialize, Serialize};

pub const USER_CONNECTIONS_UPDATE: &str = "USER_CONNECTIONS_UPDATE";
pub const CONNECTIONS_MAX: usize = 20;
pub const DOMAINS_MAX: usize = 5;
pub const OAUTH_TICKET_TTL_SECS: i64 = 60;
pub const OAUTH_STATE_TTL_SECS: i64 = 600;
pub const OAUTH_PENDING_MAX: usize = 5;
pub const DOMAIN_CHALLENGE_TTL_SECS: i64 = 7 * 86_400;
pub const DOMAIN_MAX_CHARS: usize = 253;
pub const DOMAIN_LABEL_MAX_CHARS: usize = 63;
pub const DOMAIN_RECORD_LABEL: &str = "_rcord";
pub const DOMAIN_TOKEN_PREFIX: &str = "rcord-verification=";
pub const DOMAIN_WELL_KNOWN_PATH: &str = "/.well-known/rcord-verification.txt";
pub const CONNECTION_NAME_MAX_CHARS: usize = 100;
pub const EXTERNAL_ID_MAX_CHARS: usize = 255;
pub const RIOT_PUUID_MAX_CHARS: usize = 128;
pub const RIOT_GAME_NAME_MAX_CHARS: usize = 32;
pub const RIOT_TAG_LINE_MAX_CHARS: usize = 10;

pub const CONNECTIONS_LIMIT_CODE: i32 = 40091;
pub const CONNECTIONS_LIMIT: &str = "too many connections on this account";
pub const DOMAIN_INVALID_CODE: i32 = 40092;
pub const DOMAIN_INVALID: &str = "give a public domain name such as example.org";
pub const DOMAIN_UNVERIFIED_CODE: i32 = 40093;
pub const DOMAIN_UNVERIFIED: &str = "the verification record was not found on this domain";
pub const DOMAIN_REFUSED_CODE: i32 = 40094;
pub const DOMAIN_REFUSED: &str =
    "this domain could not be reached at a public address to read the verification record";
pub const CONNECTION_REVOKED_CODE: i32 = 40095;
pub const CONNECTION_REVOKED: &str = "the provider refused the stored authorization";
pub const DOMAIN_CHALLENGE_MISSING_CODE: i32 = 40096;
pub const DOMAIN_CHALLENGE_MISSING: &str = "ask for a verification token for this domain first";

const RESERVED_SUFFIXES: [&str; 12] = [
    "localhost",
    "local",
    "internal",
    "intranet",
    "lan",
    "home",
    "corp",
    "test",
    "example",
    "invalid",
    "onion",
    "arpa",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionProvider {
    Github,
    Spotify,
    Twitch,
    Steam,
    Riot,
    Domain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderMethod {
    Oauth2,
    Openid,
    Domain,
}

impl ConnectionProvider {
    pub const ALL: [ConnectionProvider; 6] = [
        Self::Github,
        Self::Spotify,
        Self::Twitch,
        Self::Steam,
        Self::Riot,
        Self::Domain,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Spotify => "spotify",
            Self::Twitch => "twitch",
            Self::Steam => "steam",
            Self::Riot => "riot",
            Self::Domain => "domain",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Github => "GitHub",
            Self::Spotify => "Spotify",
            Self::Twitch => "Twitch",
            Self::Steam => "Steam",
            Self::Riot => "Riot Games",
            Self::Domain => "Domaine",
        }
    }

    pub const fn method(self) -> ProviderMethod {
        match self {
            Self::Github | Self::Spotify | Self::Twitch | Self::Riot => ProviderMethod::Oauth2,
            Self::Steam => ProviderMethod::Openid,
            Self::Domain => ProviderMethod::Domain,
        }
    }

    pub const fn pkce(self) -> bool {
        matches!(self, Self::Github | Self::Spotify | Self::Riot)
    }

    pub const fn stores_tokens(self) -> bool {
        matches!(self.method(), ProviderMethod::Oauth2)
    }

    pub const fn activity(self) -> bool {
        matches!(self, Self::Spotify)
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|provider| provider.as_str() == raw)
    }

    pub fn profile_url(self, external_id: &str, name: &str) -> Option<String> {
        match self {
            Self::Github => is_github_login(name).then(|| format!("https://github.com/{name}")),
            Self::Spotify => is_spotify_id(external_id)
                .then(|| format!("https://open.spotify.com/user/{external_id}")),
            Self::Twitch => is_twitch_login(name)
                .then(|| format!("https://www.twitch.tv/{}", name.to_ascii_lowercase())),
            Self::Steam => is_steam_id(external_id)
                .then(|| format!("https://steamcommunity.com/profiles/{external_id}")),
            Self::Riot => None,
            Self::Domain => validated_domain(external_id)
                .ok()
                .map(|domain| format!("https://{domain}")),
        }
    }
}

pub fn is_github_login(login: &str) -> bool {
    (1..=39).contains(&login.len())
        && !login.starts_with('-')
        && !login.ends_with('-')
        && login
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
}

pub fn is_spotify_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

pub fn is_twitch_login(login: &str) -> bool {
    (1..=25).contains(&login.len())
        && login
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

pub fn is_steam_id(id: &str) -> bool {
    id.len() == 17 && id.starts_with("7656119") && id.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn is_riot_puuid(id: &str) -> bool {
    (1..=RIOT_PUUID_MAX_CHARS).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

fn riot_part(raw: &str, max_chars: usize) -> Option<&str> {
    let part = raw.trim();
    let chars = part.chars().count();
    (chars > 0 && chars <= max_chars && !part.contains('#') && !part.chars().any(char::is_control))
        .then_some(part)
}

pub fn riot_id(game_name: &str, tag_line: &str) -> Option<String> {
    let game = riot_part(game_name, RIOT_GAME_NAME_MAX_CHARS)?;
    let tag = riot_part(tag_line, RIOT_TAG_LINE_MAX_CHARS)?;
    if tag.chars().any(char::is_whitespace) {
        return None;
    }
    Some(format!("{game}#{tag}"))
}

pub fn is_numeric_id(id: &str) -> bool {
    (1..=20).contains(&id.len()) && id.bytes().all(|byte| byte.is_ascii_digit())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreatorTier {
    Partner,
    Affiliate,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionMetadata {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member_since: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub followers: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repositories: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub premium: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub creator: Option<CreatorTier>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub verified_at: Option<i64>,
}

impl ConnectionMetadata {
    pub fn is_empty(&self) -> bool {
        self.member_since.is_none()
            && self.followers.is_none()
            && self.repositories.is_none()
            && self.premium.is_none()
            && self.creator.is_none()
            && self.verified_at.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserConnection {
    pub id: ConnectionId,
    pub provider: ConnectionProvider,
    pub external_id: String,
    pub name: String,
    #[serde(default)]
    pub profile_url: Option<String>,
    pub verified: bool,
    #[serde(default)]
    pub metadata: ConnectionMetadata,
    pub show_on_profile: bool,
    pub show_metadata: bool,
    pub show_activity: bool,
    pub refreshable: bool,
    pub created_at: i64,
    pub refreshed_at: i64,
}

impl UserConnection {
    pub fn public(&self) -> PublicConnection {
        PublicConnection {
            id: self.id,
            provider: self.provider,
            name: self.name.clone(),
            profile_url: self.profile_url.clone(),
            verified: self.verified,
            metadata: (self.show_metadata && !self.metadata.is_empty())
                .then(|| self.metadata.clone()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicConnection {
    pub id: ConnectionId,
    pub provider: ConnectionProvider,
    pub name: String,
    #[serde(default)]
    pub profile_url: Option<String>,
    pub verified: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<ConnectionMetadata>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionProviderInfo {
    pub provider: ConnectionProvider,
    pub method: ProviderMethod,
    pub available: bool,
    pub refreshable: bool,
    pub activity: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizeConnectionResponse {
    pub url: String,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainChallengeRequest {
    pub domain: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainChallenge {
    pub domain: String,
    pub token: String,
    pub record_name: String,
    pub record_value: String,
    pub well_known_url: String,
    pub expires_at: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DomainMethod {
    #[default]
    Any,
    Dns,
    Http,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainVerifyRequest {
    pub domain: String,
    #[serde(default)]
    pub method: DomainMethod,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateConnectionRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_on_profile: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_metadata: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub show_activity: Option<bool>,
}

impl UpdateConnectionRequest {
    pub fn is_empty(&self) -> bool {
        self.show_on_profile.is_none()
            && self.show_metadata.is_none()
            && self.show_activity.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UserConnectionsUpdate {
    pub connections: Vec<UserConnection>,
}

pub fn domain_record_name(domain: &str) -> String {
    format!("{DOMAIN_RECORD_LABEL}.{domain}")
}

pub fn domain_record_value(token: &str) -> String {
    format!("{DOMAIN_TOKEN_PREFIX}{token}")
}

pub fn domain_well_known_url(domain: &str) -> String {
    format!("https://{domain}{DOMAIN_WELL_KNOWN_PATH}")
}

pub fn validated_domain(raw: &str) -> Result<String, &'static str> {
    let domain = raw.trim().trim_end_matches('.').to_ascii_lowercase();
    if domain.is_empty() || domain.len() > DOMAIN_MAX_CHARS {
        return Err(DOMAIN_INVALID);
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2 {
        return Err(DOMAIN_INVALID);
    }
    let well_formed = labels.iter().all(|label| {
        !label.is_empty()
            && label.len() <= DOMAIN_LABEL_MAX_CHARS
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    });
    if !well_formed {
        return Err(DOMAIN_INVALID);
    }
    let top = labels[labels.len() - 1];
    if top.bytes().all(|byte| byte.is_ascii_digit())
        || top.len() < 2
        || RESERVED_SUFFIXES.contains(&top)
    {
        return Err(DOMAIN_INVALID);
    }
    Ok(domain)
}

pub fn is_verification_token(token: &str) -> bool {
    token.len() == 43
        && token
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn record_matches(record: &str, token: &str) -> bool {
    record
        .trim()
        .strip_prefix(DOMAIN_TOKEN_PREFIX)
        .is_some_and(|found| found.trim() == token)
}

pub fn clean_name(raw: &str) -> Option<String> {
    let name: String = raw
        .trim()
        .chars()
        .filter(|character| !character.is_control())
        .take(CONNECTION_NAME_MAX_CHARS)
        .collect();
    (!name.trim().is_empty()).then(|| name.trim().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_round_trip_and_declare_their_method() {
        for provider in ConnectionProvider::ALL {
            assert_eq!(ConnectionProvider::parse(provider.as_str()), Some(provider));
            assert_eq!(
                serde_json::to_value(provider).expect("provider"),
                serde_json::json!(provider.as_str())
            );
        }
        assert_eq!(ConnectionProvider::parse("myspace"), None);
        assert_eq!(ConnectionProvider::parse("youtube"), None);
        assert!(ConnectionProvider::Github.pkce());
        assert!(ConnectionProvider::Spotify.pkce());
        assert!(!ConnectionProvider::Twitch.pkce());
        assert_eq!(ConnectionProvider::Steam.method(), ProviderMethod::Openid);
        assert!(!ConnectionProvider::Steam.stores_tokens());
        assert!(!ConnectionProvider::Domain.stores_tokens());
        assert!(ConnectionProvider::Spotify.activity());
        assert!(!ConnectionProvider::Github.activity());
        assert_eq!(ConnectionProvider::Riot.method(), ProviderMethod::Oauth2);
        assert!(ConnectionProvider::Riot.pkce());
        assert!(ConnectionProvider::Riot.stores_tokens());
        assert!(!ConnectionProvider::Riot.activity());
        assert_eq!(ConnectionProvider::Riot.label(), "Riot Games");
        assert_eq!(
            ConnectionProvider::ALL.last(),
            Some(&ConnectionProvider::Domain)
        );
    }

    #[test]
    fn riot_ids_are_joined_from_clean_parts_and_never_linked() {
        assert_eq!(riot_id(" Faker ", "KR1"), Some("Faker#KR1".into()));
        assert_eq!(
            riot_id("Hide on bush", "KR1"),
            Some("Hide on bush#KR1".into())
        );
        assert_eq!(riot_id("Zoé", "EUW"), Some("Zoé#EUW".into()));
        for (game, tag) in [
            ("", "EUW"),
            ("Faker", ""),
            ("Fa#ker", "KR1"),
            ("Faker", "K#1"),
            ("Faker", "K R"),
            ("Fa\u{7}ker", "KR1"),
            ("Faker", "K\nR"),
        ] {
            assert_eq!(riot_id(game, tag), None, "{game:?} {tag:?}");
        }
        let long = "a".repeat(RIOT_GAME_NAME_MAX_CHARS + 1);
        assert_eq!(riot_id(&long, "EUW"), None);
        assert_eq!(riot_id("Faker", "ABCDEFGHIJK"), None);
        let puuid = "x".repeat(78);
        assert!(is_riot_puuid(&puuid));
        assert!(is_riot_puuid("Ab-9_z"));
        for refused in ["", "a|b", "a b", "a/b", "é"] {
            assert!(!is_riot_puuid(refused), "{refused}");
        }
        assert!(!is_riot_puuid(&"a".repeat(RIOT_PUUID_MAX_CHARS + 1)));
        assert_eq!(
            ConnectionProvider::Riot.profile_url(&puuid, "Faker#KR1"),
            None
        );
    }

    #[test]
    fn profile_links_are_built_only_from_validated_identifiers() {
        assert_eq!(
            ConnectionProvider::Github.profile_url("583231", "octo-cat"),
            Some("https://github.com/octo-cat".into())
        );
        assert_eq!(
            ConnectionProvider::Github.profile_url("1", "evil/../x"),
            None
        );
        assert_eq!(
            ConnectionProvider::Steam.profile_url("76561197960287930", "Gabe"),
            Some("https://steamcommunity.com/profiles/76561197960287930".into())
        );
        assert_eq!(ConnectionProvider::Steam.profile_url("123", "x"), None);
        assert_eq!(
            ConnectionProvider::Twitch.profile_url("12", "Rcord_Live"),
            Some("https://www.twitch.tv/rcord_live".into())
        );
        assert_eq!(ConnectionProvider::Twitch.profile_url("12", "a b"), None);
        assert_eq!(
            ConnectionProvider::Spotify.profile_url("wizzler", "Wiz"),
            Some("https://open.spotify.com/user/wizzler".into())
        );
        assert_eq!(ConnectionProvider::Spotify.profile_url("a?b", "x"), None);
        assert_eq!(
            ConnectionProvider::Domain.profile_url("alice.dev", "alice.dev"),
            Some("https://alice.dev".into())
        );
    }

    #[test]
    fn domains_are_public_names_only() {
        assert_eq!(validated_domain(" Alice.Dev. "), Ok("alice.dev".into()));
        assert_eq!(
            validated_domain("xn--caf-dma.fr"),
            Ok("xn--caf-dma.fr".into())
        );
        for refused in [
            "",
            "localhost",
            "127.0.0.1",
            "10.0.0.5",
            "169.254.169.254",
            "[::1]",
            "::1",
            "alice.localhost",
            "printer.local",
            "db.internal",
            "router.home.arpa",
            "1.0.0.127.in-addr.arpa",
            "site.test",
            "site.example",
            "hidden.onion",
            "https://alice.dev",
            "alice.dev/path",
            "alice.dev:8443",
            "-alice.dev",
            "alice-.dev",
            "al ice.dev",
            "alice..dev",
            "user@alice.dev",
            "alice.d",
        ] {
            assert_eq!(validated_domain(refused), Err(DOMAIN_INVALID), "{refused}");
        }
        let long = format!("{}.org", "a".repeat(DOMAIN_LABEL_MAX_CHARS + 1));
        assert_eq!(validated_domain(&long), Err(DOMAIN_INVALID));
        assert_eq!(domain_record_name("alice.dev"), "_rcord.alice.dev");
        assert_eq!(
            domain_well_known_url("alice.dev"),
            "https://alice.dev/.well-known/rcord-verification.txt"
        );
    }

    #[test]
    fn records_match_the_exact_token_only() {
        let token = "A".repeat(43);
        assert!(is_verification_token(&token));
        assert!(!is_verification_token("short"));
        assert!(record_matches(
            &format!("rcord-verification={token}"),
            &token
        ));
        assert!(record_matches(
            &format!("  rcord-verification={token}\r"),
            &token
        ));
        assert!(!record_matches(
            &format!("rcord-verification={token}x"),
            &token
        ));
        assert!(!record_matches(&format!("other={token}"), &token));
    }

    #[test]
    fn public_views_hide_metadata_unless_shown() {
        let mut connection = UserConnection {
            id: ConnectionId::from_u64(9),
            provider: ConnectionProvider::Github,
            external_id: "1".into(),
            name: "octo".into(),
            profile_url: Some("https://github.com/octo".into()),
            verified: true,
            metadata: ConnectionMetadata {
                member_since: Some(1_586_131_200),
                ..ConnectionMetadata::default()
            },
            show_on_profile: true,
            show_metadata: false,
            show_activity: false,
            refreshable: true,
            created_at: 1,
            refreshed_at: 1,
        };
        assert_eq!(connection.public().metadata, None);
        connection.show_metadata = true;
        assert_eq!(
            connection
                .public()
                .metadata
                .and_then(|meta| meta.member_since),
            Some(1_586_131_200)
        );
        let value = serde_json::to_value(connection.public()).expect("public");
        assert!(value.get("external_id").is_none());
        assert!(value.get("show_on_profile").is_none());
        let patch: Result<UpdateConnectionRequest, _> =
            serde_json::from_str(r#"{"show_on_profile":false,"access_token":"x"}"#);
        assert!(patch.is_err());
        assert!(UpdateConnectionRequest::default().is_empty());
        assert_eq!(clean_name("  Alice\u{7}  "), Some("Alice".into()));
        assert_eq!(clean_name(" \n "), None);
    }
}
