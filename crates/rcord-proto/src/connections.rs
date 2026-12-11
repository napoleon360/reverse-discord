use crate::ids::ConnectionId;
use serde::{Deserialize, Serialize};

pub const USER_CONNECTIONS_UPDATE: &str = "USER_CONNECTIONS_UPDATE";
pub const CONNECTIONS_MAX: usize = 20;
pub const DOMAINS_MAX: usize = 5;
pub const OAUTH_STATE_TTL_SECS: i64 = 600;
pub const OAUTH_CLAIM_TTL_SECS: i64 = 600;
pub const OAUTH_PENDING_MAX: usize = 5;
pub const CLAIM_CODE_GROUPS: usize = 6;
pub const CLAIM_CODE_GROUP_CHARS: usize = 4;
pub const CLAIM_CODE_ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
pub const HANDLE_MAX_CHARS: usize = 253;
pub const DID_MAX_CHARS: usize = 2048;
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
pub const HANDLE_INVALID_CODE: i32 = 40131;
pub const HANDLE_INVALID: &str =
    "give a Bluesky handle such as name.bsky.social, or a did:plc or did:web identifier";
pub const HANDLE_UNRESOLVED_CODE: i32 = 40132;
pub const HANDLE_UNRESOLVED: &str =
    "this Bluesky account could not be resolved to a public AT Protocol server";
pub const CLAIM_INVALID_CODE: i32 = 40133;
pub const CLAIM_INVALID: &str =
    "this completion code is not valid, has expired or belongs to another rcord account";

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
    Youtube,
    Bluesky,
    Reddit,
    Epic,
    Battlenet,
    Roblox,
    X,
    Tiktok,
    Anilist,
    Domain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderMethod {
    Oauth2,
    Openid,
    Atproto,
    Domain,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderCategory {
    Gaming,
    Social,
    Open,
}

impl ConnectionProvider {
    pub const ALL: [ConnectionProvider; 15] = [
        Self::Github,
        Self::Spotify,
        Self::Twitch,
        Self::Steam,
        Self::Riot,
        Self::Youtube,
        Self::Bluesky,
        Self::Reddit,
        Self::Epic,
        Self::Battlenet,
        Self::Roblox,
        Self::X,
        Self::Tiktok,
        Self::Anilist,
        Self::Domain,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
            Self::Spotify => "spotify",
            Self::Twitch => "twitch",
            Self::Steam => "steam",
            Self::Riot => "riot",
            Self::Youtube => "youtube",
            Self::Bluesky => "bluesky",
            Self::Reddit => "reddit",
            Self::Epic => "epic",
            Self::Battlenet => "battlenet",
            Self::Roblox => "roblox",
            Self::X => "x",
            Self::Tiktok => "tiktok",
            Self::Anilist => "anilist",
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
            Self::Youtube => "YouTube",
            Self::Bluesky => "Bluesky",
            Self::Reddit => "Reddit",
            Self::Epic => "Epic Games",
            Self::Battlenet => "Battle.net",
            Self::Roblox => "Roblox",
            Self::X => "X",
            Self::Tiktok => "TikTok",
            Self::Anilist => "AniList",
            Self::Domain => "Domaine",
        }
    }

    pub const fn method(self) -> ProviderMethod {
        match self {
            Self::Steam => ProviderMethod::Openid,
            Self::Bluesky => ProviderMethod::Atproto,
            Self::Domain => ProviderMethod::Domain,
            _ => ProviderMethod::Oauth2,
        }
    }

    pub const fn category(self) -> ProviderCategory {
        match self {
            Self::Steam | Self::Riot | Self::Epic | Self::Battlenet | Self::Roblox => {
                ProviderCategory::Gaming
            }
            Self::Spotify
            | Self::Twitch
            | Self::Youtube
            | Self::Reddit
            | Self::X
            | Self::Tiktok => ProviderCategory::Social,
            Self::Github | Self::Bluesky | Self::Anilist | Self::Domain => ProviderCategory::Open,
        }
    }

    pub const fn pkce(self) -> bool {
        matches!(
            self.method(),
            ProviderMethod::Oauth2 | ProviderMethod::Atproto
        )
    }

    pub const fn stores_tokens(self) -> bool {
        matches!(
            self.method(),
            ProviderMethod::Oauth2 | ProviderMethod::Atproto
        )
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
            Self::Youtube => is_youtube_channel(external_id)
                .then(|| format!("https://www.youtube.com/channel/{external_id}")),
            Self::Bluesky => name
                .strip_prefix('@')
                .and_then(|handle| validated_handle(handle).ok())
                .map(|handle| format!("https://bsky.app/profile/{handle}")),
            Self::Reddit => name
                .strip_prefix("u/")
                .filter(|login| is_reddit_name(login))
                .map(|login| format!("https://www.reddit.com/user/{login}")),
            Self::Roblox => is_numeric_id(external_id)
                .then(|| format!("https://www.roblox.com/users/{external_id}/profile")),
            Self::X => name
                .strip_prefix('@')
                .filter(|login| is_x_username(login))
                .map(|login| format!("https://x.com/{login}")),
            Self::Anilist => {
                is_anilist_name(name).then(|| format!("https://anilist.co/user/{name}"))
            }
            Self::Riot | Self::Epic | Self::Battlenet | Self::Tiktok => None,
            Self::Domain => validated_domain(external_id)
                .ok()
                .map(|domain| format!("https://{domain}")),
        }
    }
}

pub fn is_youtube_channel(id: &str) -> bool {
    id.len() == 24
        && id.starts_with("UC")
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn is_reddit_name(name: &str) -> bool {
    (3..=20).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn is_x_username(name: &str) -> bool {
    (1..=15).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_')
}

pub fn is_anilist_name(name: &str) -> bool {
    (1..=40).contains(&name.len())
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
}

pub fn is_opaque_id(id: &str) -> bool {
    (1..=EXTERNAL_ID_MAX_CHARS).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

pub fn battle_tag(raw: &str) -> Option<String> {
    let tag = raw.trim();
    let (name, number) = tag.rsplit_once('#')?;
    let name_chars = name.chars().count();
    ((3..=12).contains(&name_chars)
        && name.chars().all(char::is_alphanumeric)
        && (1..=8).contains(&number.len())
        && number.bytes().all(|byte| byte.is_ascii_digit()))
    .then(|| format!("{name}#{number}"))
}

pub fn validated_handle(raw: &str) -> Result<String, &'static str> {
    let handle = raw.trim().trim_start_matches('@');
    if handle.chars().count() > HANDLE_MAX_CHARS {
        return Err(HANDLE_INVALID);
    }
    validated_domain(handle).map_err(|_| HANDLE_INVALID)
}

pub fn is_plc_did(did: &str) -> bool {
    did.strip_prefix("did:plc:").is_some_and(|rest| {
        rest.len() == 24
            && rest
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || (b'2'..=b'7').contains(&byte))
    })
}

pub fn web_did_host(did: &str) -> Option<String> {
    let host = did.strip_prefix("did:web:")?;
    validated_domain(host).ok().filter(|valid| valid == host)
}

pub fn validated_did(raw: &str) -> Option<String> {
    let did = raw.trim();
    (did.len() <= DID_MAX_CHARS && (is_plc_did(did) || web_did_host(did).is_some()))
        .then(|| did.to_string())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountHint {
    Handle(String),
    Did(String),
}

pub fn account_hint(raw: &str) -> Result<AccountHint, &'static str> {
    let text = raw.trim();
    if text.starts_with("did:") {
        return validated_did(text)
            .map(AccountHint::Did)
            .ok_or(HANDLE_INVALID);
    }
    validated_handle(text).map(AccountHint::Handle)
}

pub fn claim_code_text(raw: &str) -> Option<String> {
    let compact: String = raw
        .chars()
        .filter(|character| !matches!(character, '-' | ' '))
        .map(|character| character.to_ascii_uppercase())
        .collect();
    (compact.len() == CLAIM_CODE_GROUPS * CLAIM_CODE_GROUP_CHARS
        && compact
            .bytes()
            .all(|byte| CLAIM_CODE_ALPHABET.contains(&byte)))
    .then_some(compact)
}

pub fn claim_code_display(compact: &str) -> String {
    compact
        .as_bytes()
        .chunks(CLAIM_CODE_GROUP_CHARS)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect::<Vec<_>>()
        .join("-")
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
    pub category: ProviderCategory,
    pub available: bool,
    pub refreshable: bool,
    pub activity: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuthorizeConnectionRequest {
    #[serde(default)]
    pub desktop: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handle: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuthorizeConnectionResponse {
    pub url: String,
    pub expires_at: i64,
    #[serde(default)]
    pub code_required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompleteConnectionRequest {
    pub code: String,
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
        assert_eq!(ConnectionProvider::parse("instagram"), None);
        assert_eq!(ConnectionProvider::parse("crunchyroll"), None);
        assert_eq!(
            ConnectionProvider::parse("youtube"),
            Some(ConnectionProvider::Youtube)
        );
        assert!(ConnectionProvider::Github.pkce());
        assert!(ConnectionProvider::Spotify.pkce());
        assert!(ConnectionProvider::Twitch.pkce());
        assert!(!ConnectionProvider::Steam.pkce());
        assert!(!ConnectionProvider::Domain.pkce());
        assert_eq!(
            ConnectionProvider::Bluesky.method(),
            ProviderMethod::Atproto
        );
        assert!(ConnectionProvider::Bluesky.stores_tokens());
        for provider in [
            ConnectionProvider::Youtube,
            ConnectionProvider::Reddit,
            ConnectionProvider::Epic,
            ConnectionProvider::Battlenet,
            ConnectionProvider::Roblox,
            ConnectionProvider::X,
            ConnectionProvider::Tiktok,
            ConnectionProvider::Anilist,
        ] {
            assert_eq!(provider.method(), ProviderMethod::Oauth2, "{provider:?}");
            assert!(provider.pkce(), "{provider:?}");
            assert!(!provider.activity(), "{provider:?}");
        }
        assert_eq!(
            ConnectionProvider::Battlenet.category(),
            ProviderCategory::Gaming
        );
        assert_eq!(ConnectionProvider::X.category(), ProviderCategory::Social);
        assert_eq!(
            ConnectionProvider::Anilist.category(),
            ProviderCategory::Open
        );
        assert_eq!(
            serde_json::to_value(ProviderCategory::Social).expect("category"),
            serde_json::json!("social")
        );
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
        assert_eq!(
            ConnectionProvider::Youtube.profile_url("UC_x5XG1OV2P6uZZ5FSM9Ttw", "Google"),
            Some("https://www.youtube.com/channel/UC_x5XG1OV2P6uZZ5FSM9Ttw".into())
        );
        assert_eq!(
            ConnectionProvider::Youtube.profile_url("UC/../evil", "x"),
            None
        );
        assert_eq!(
            ConnectionProvider::Bluesky.profile_url("did:plc:abc", "@alice.bsky.social"),
            Some("https://bsky.app/profile/alice.bsky.social".into())
        );
        assert_eq!(
            ConnectionProvider::Bluesky.profile_url("did:plc:abc", "alice.bsky.social"),
            None
        );
        assert_eq!(
            ConnectionProvider::Reddit.profile_url("t2_abc", "u/spez"),
            Some("https://www.reddit.com/user/spez".into())
        );
        assert_eq!(ConnectionProvider::Reddit.profile_url("t2", "spez"), None);
        assert_eq!(
            ConnectionProvider::X.profile_url("2244994945", "@XDevelopers"),
            Some("https://x.com/XDevelopers".into())
        );
        assert_eq!(ConnectionProvider::X.profile_url("1", "@a/b"), None);
        assert_eq!(
            ConnectionProvider::Roblox.profile_url("156", "builderman"),
            Some("https://www.roblox.com/users/156/profile".into())
        );
        assert_eq!(ConnectionProvider::Roblox.profile_url("1x", "b"), None);
        assert_eq!(
            ConnectionProvider::Anilist.profile_url("1", "Josh"),
            Some("https://anilist.co/user/Josh".into())
        );
        for provider in [
            ConnectionProvider::Epic,
            ConnectionProvider::Battlenet,
            ConnectionProvider::Tiktok,
        ] {
            assert_eq!(provider.profile_url("1", "name"), None, "{provider:?}");
        }
    }

    #[test]
    fn handles_dids_battle_tags_and_claim_codes_are_validated() {
        assert_eq!(
            validated_handle(" @Alice.BSKY.social ").as_deref(),
            Ok("alice.bsky.social")
        );
        for refused in ["alice", "alice.local", "@", "a..b", "https://alice.dev"] {
            assert_eq!(validated_handle(refused), Err(HANDLE_INVALID), "{refused}");
        }
        assert!(is_plc_did("did:plc:ewvi7nxzyoun6zhxrhs64oiz"));
        assert!(!is_plc_did("did:plc:EWVI7NXZYOUN6ZHXRHS64OIZ"));
        assert!(!is_plc_did("did:plc:short"));
        assert_eq!(
            web_did_host("did:web:alice.dev").as_deref(),
            Some("alice.dev")
        );
        assert_eq!(web_did_host("did:web:localhost%3A8080"), None);
        assert_eq!(web_did_host("did:web:10.0.0.1"), None);
        assert_eq!(
            account_hint("did:plc:ewvi7nxzyoun6zhxrhs64oiz"),
            Ok(AccountHint::Did("did:plc:ewvi7nxzyoun6zhxrhs64oiz".into()))
        );
        assert_eq!(
            account_hint("@bob.example"),
            Err(HANDLE_INVALID),
            "reserved names are refused"
        );
        assert_eq!(
            account_hint("bob.bsky.social"),
            Ok(AccountHint::Handle("bob.bsky.social".into()))
        );
        assert_eq!(account_hint("did:key:z6Mk"), Err(HANDLE_INVALID));
        assert_eq!(battle_tag("Player#1234").as_deref(), Some("Player#1234"));
        assert_eq!(battle_tag(" Zoé#21 ").as_deref(), Some("Zoé#21"));
        for refused in ["Player", "Pl#1", "Player#12a4", "Bad Name#1234", "#1234"] {
            assert_eq!(battle_tag(refused), None, "{refused}");
        }
        assert_eq!(
            claim_code_text("abcd-efgh jkmn-pqrs-tuvw-xyz2").as_deref(),
            Some("ABCDEFGHJKMNPQRSTUVWXYZ2")
        );
        assert_eq!(claim_code_text("ABCD-EFGH-IJKL-MNOP-QRST-UVWX"), None);
        assert_eq!(claim_code_text("ABCD"), None);
        assert_eq!(
            claim_code_display("ABCDEFGHJKMNPQRSTUVWXYZ2"),
            "ABCD-EFGH-JKMN-PQRS-TUVW-XYZ2"
        );
        let request: AuthorizeConnectionRequest =
            serde_json::from_str("{}").expect("empty request");
        assert!(!request.desktop);
        assert!(serde_json::from_str::<AuthorizeConnectionRequest>(r#"{"ticket":"x"}"#).is_err());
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
