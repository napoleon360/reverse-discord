use crate::ids::{GuildId, UserId};
use crate::patch::nullable;
use crate::preferences::is_accent_color;
use crate::presence::ActivityKind;
use serde::{Deserialize, Serialize};

pub const PRONOUNS_MAX_CHARS: usize = 40;
pub const SHOWCASE_GAMES_MAX: usize = 5;
pub const SHOWCASE_GAME_MAX_CHARS: usize = 64;
pub const CONNECTION_NAME_MAX_CHARS: usize = 64;
pub const CONNECTION_URL_MAX_CHARS: usize = 512;
pub const FRIEND_NICKNAME_MAX_CHARS: usize = 32;
pub const RECENT_ACTIVITIES_MAX: usize = 10;
pub const LONG_TIME_MEMBER_SECS: i64 = 365 * 86_400;
pub const AVATAR_DECORATIONS: [&str; 6] = ["aurora", "ember", "frost", "neon", "sakura", "gold"];
pub const FRIEND_NICKNAME_UPDATE: &str = "FRIEND_NICKNAME_UPDATE";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionProvider {
    Spotify,
    Steam,
    Github,
    Twitch,
    Playstation,
    Xbox,
    Youtube,
    Riot,
}

impl ConnectionProvider {
    pub const ALL: [ConnectionProvider; 8] = [
        Self::Spotify,
        Self::Steam,
        Self::Github,
        Self::Twitch,
        Self::Playstation,
        Self::Xbox,
        Self::Youtube,
        Self::Riot,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Spotify => "spotify",
            Self::Steam => "steam",
            Self::Github => "github",
            Self::Twitch => "twitch",
            Self::Playstation => "playstation",
            Self::Xbox => "xbox",
            Self::Youtube => "youtube",
            Self::Riot => "riot",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|provider| provider.as_str() == raw)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedAccount {
    pub provider: ConnectionProvider,
    pub display_name: String,
    #[serde(default)]
    pub url: Option<String>,
    pub visible: bool,
}

fn shown() -> bool {
    true
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkedAccountRequest {
    pub display_name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default = "shown")]
    pub visible: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileTheme {
    pub primary: u32,
    pub accent: u32,
}

impl ProfileTheme {
    pub fn is_valid(self) -> bool {
        is_accent_color(self.primary) && is_accent_color(self.accent)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProfileBadge {
    System,
    Bot,
    ActiveDeveloper,
    LongTimeMember,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentActivity {
    pub kind: ActivityKind,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    pub started_at: i64,
    pub ended_at: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileDetails {
    #[serde(default)]
    pub pronouns: Option<String>,
    #[serde(default)]
    pub theme: Option<ProfileTheme>,
    #[serde(default)]
    pub avatar_decoration: Option<String>,
    #[serde(default)]
    pub showcase_games: Vec<String>,
    #[serde(default)]
    pub connections: Vec<LinkedAccount>,
    #[serde(default)]
    pub badges: Vec<ProfileBadge>,
    #[serde(default)]
    pub created_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guild_joined_at: Option<i64>,
    #[serde(default)]
    pub recent_activities: Vec<RecentActivity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub friend_nickname: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateProfileDetailsRequest {
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub pronouns: Option<Option<String>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub theme: Option<Option<ProfileTheme>>,
    #[serde(
        default,
        deserialize_with = "nullable",
        skip_serializing_if = "Option::is_none"
    )]
    pub avatar_decoration: Option<Option<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub showcase_games: Option<Vec<String>>,
}

impl UpdateProfileDetailsRequest {
    pub fn is_empty(&self) -> bool {
        self.pronouns.is_none()
            && self.theme.is_none()
            && self.avatar_decoration.is_none()
            && self.showcase_games.is_none()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileQuery {
    #[serde(default)]
    pub guild_id: Option<GuildId>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendNicknameRequest {
    #[serde(default)]
    pub nickname: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriendNickname {
    pub user_id: UserId,
    pub nickname: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileIssue {
    Pronouns,
    Games,
    TooManyGames,
    Theme,
    Decoration,
    ConnectionName,
    ConnectionUrl,
    Nickname,
}

impl ProfileIssue {
    pub fn message(self) -> String {
        match self {
            Self::Pronouns => {
                format!("pronouns must contain at most {PRONOUNS_MAX_CHARS} printable characters")
            }
            Self::Games => format!(
                "each showcase game must contain 1 to {SHOWCASE_GAME_MAX_CHARS} printable characters"
            ),
            Self::TooManyGames => format!("a profile shows at most {SHOWCASE_GAMES_MAX} games"),
            Self::Theme => "theme colors must be between 0 and 16777215".into(),
            Self::Decoration => format!(
                "avatar_decoration must be one of {}",
                AVATAR_DECORATIONS.join(", ")
            ),
            Self::ConnectionName => format!(
                "display_name must contain 1 to {CONNECTION_NAME_MAX_CHARS} printable characters"
            ),
            Self::ConnectionUrl => format!(
                "url must be an https:// address of at most {CONNECTION_URL_MAX_CHARS} characters"
            ),
            Self::Nickname => format!(
                "nickname must contain at most {FRIEND_NICKNAME_MAX_CHARS} printable characters"
            ),
        }
    }
}

fn single_line(text: &str, max_chars: usize) -> Option<String> {
    let trimmed = text.trim();
    if trimmed.is_empty()
        || trimmed.chars().count() > max_chars
        || trimmed.chars().any(char::is_control)
    {
        return None;
    }
    Some(trimmed.to_string())
}

fn optional_line(
    raw: Option<&str>,
    max_chars: usize,
    issue: ProfileIssue,
) -> Result<Option<String>, ProfileIssue> {
    let text = raw.map(str::trim).unwrap_or_default();
    if text.is_empty() {
        return Ok(None);
    }
    single_line(text, max_chars).map(Some).ok_or(issue)
}

pub fn validated_pronouns(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    optional_line(raw, PRONOUNS_MAX_CHARS, ProfileIssue::Pronouns)
}

pub fn validated_nickname(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    optional_line(raw, FRIEND_NICKNAME_MAX_CHARS, ProfileIssue::Nickname)
}

pub fn validated_games(raw: &[String]) -> Result<Vec<String>, ProfileIssue> {
    let mut games: Vec<String> = Vec::new();
    for entry in raw {
        if entry.trim().is_empty() {
            continue;
        }
        let game = single_line(entry, SHOWCASE_GAME_MAX_CHARS).ok_or(ProfileIssue::Games)?;
        if !games
            .iter()
            .any(|known| known.to_lowercase() == game.to_lowercase())
        {
            games.push(game);
        }
    }
    if games.len() > SHOWCASE_GAMES_MAX {
        return Err(ProfileIssue::TooManyGames);
    }
    Ok(games)
}

pub fn validated_decoration(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    let Some(id) = raw.map(str::trim).filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    AVATAR_DECORATIONS
        .iter()
        .find(|known| **known == id)
        .map(|known| Some((*known).to_string()))
        .ok_or(ProfileIssue::Decoration)
}

pub fn validated_connection_name(raw: &str) -> Result<String, ProfileIssue> {
    single_line(raw, CONNECTION_NAME_MAX_CHARS).ok_or(ProfileIssue::ConnectionName)
}

fn host_is_public_name(host: &str) -> bool {
    let labels: Vec<&str> = host.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
        && labels
            .last()
            .is_some_and(|top| top.bytes().any(|byte| byte.is_ascii_alphabetic()))
}

pub fn validated_connection_url(raw: Option<&str>) -> Result<Option<String>, ProfileIssue> {
    let Some(text) = raw.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    let refused = Err(ProfileIssue::ConnectionUrl);
    if text.chars().count() > CONNECTION_URL_MAX_CHARS
        || text
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '\\' | '"' | '<' | '>'))
    {
        return refused;
    }
    let Some(scheme) = text.get(..8) else {
        return refused;
    };
    if !scheme.eq_ignore_ascii_case("https://") {
        return refused;
    }
    let rest = &text[8..];
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.contains('@') {
        return refused;
    }
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    if port.is_some_and(|port| port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit())) {
        return refused;
    }
    if !host_is_public_name(host) {
        return refused;
    }
    Ok(Some(format!(
        "https://{}{}",
        authority.to_ascii_lowercase(),
        &rest[authority_end..]
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn providers_round_trip_and_serialize_in_snake_case() {
        for provider in ConnectionProvider::ALL {
            assert_eq!(ConnectionProvider::parse(provider.as_str()), Some(provider));
            assert_eq!(
                serde_json::to_value(provider).expect("provider"),
                serde_json::json!(provider.as_str())
            );
        }
        assert_eq!(ConnectionProvider::parse("myspace"), None);
        assert_eq!(
            serde_json::to_value(ProfileBadge::LongTimeMember).expect("badge"),
            serde_json::json!("long_time_member")
        );
    }

    #[test]
    fn connection_urls_must_be_https_with_a_public_host() {
        assert_eq!(validated_connection_url(None), Ok(None));
        assert_eq!(validated_connection_url(Some("   ")), Ok(None));
        assert_eq!(
            validated_connection_url(Some(" HTTPS://GitHub.com/rcord?tab=repos ")),
            Ok(Some("https://github.com/rcord?tab=repos".into()))
        );
        assert_eq!(
            validated_connection_url(Some("https://open.spotify.com:443/user/x")),
            Ok(Some("https://open.spotify.com:443/user/x".into()))
        );
        for refused in [
            "http://github.com/rcord",
            "javascript:alert(1)",
            "//github.com/rcord",
            "https://",
            "https://localhost/x",
            "https://user:pass@github.com/",
            "https://github.com:/x",
            "https://-bad.example.com",
            "https://github.com/a b",
            "https://github.com/\"onload=",
            "https://127.0.0.1/x",
            "ftp://github.com",
        ] {
            assert_eq!(
                validated_connection_url(Some(refused)),
                Err(ProfileIssue::ConnectionUrl),
                "{refused}"
            );
        }
        let long = format!(
            "https://github.com/{}",
            "a".repeat(CONNECTION_URL_MAX_CHARS)
        );
        assert_eq!(
            validated_connection_url(Some(&long)),
            Err(ProfileIssue::ConnectionUrl)
        );
    }

    #[test]
    fn games_are_trimmed_deduplicated_and_bounded() {
        let raw: Vec<String> = ["  Hades ", "", "hades", "Celeste", "Outer Wilds"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            validated_games(&raw),
            Ok(vec!["Hades".into(), "Celeste".into(), "Outer Wilds".into()])
        );
        let six: Vec<String> = (0..6).map(|index| format!("Jeu {index}")).collect();
        assert_eq!(validated_games(&six), Err(ProfileIssue::TooManyGames));
        assert_eq!(
            validated_games(&["a".repeat(SHOWCASE_GAME_MAX_CHARS + 1)]),
            Err(ProfileIssue::Games)
        );
        assert_eq!(
            validated_games(&["deux\nlignes".to_string()]),
            Err(ProfileIssue::Games)
        );
    }

    #[test]
    fn short_texts_and_decorations_are_validated() {
        assert_eq!(
            validated_pronouns(Some(" iel/ellui ")),
            Ok(Some("iel/ellui".into()))
        );
        assert_eq!(validated_pronouns(Some("")), Ok(None));
        assert_eq!(
            validated_pronouns(Some(&"x".repeat(PRONOUNS_MAX_CHARS + 1))),
            Err(ProfileIssue::Pronouns)
        );
        assert_eq!(validated_nickname(Some("Bibou")), Ok(Some("Bibou".into())));
        assert_eq!(
            validated_nickname(Some("a\u{7}")),
            Err(ProfileIssue::Nickname)
        );
        assert_eq!(validated_decoration(Some("neon")), Ok(Some("neon".into())));
        assert_eq!(validated_decoration(None), Ok(None));
        assert_eq!(
            validated_decoration(Some("rainbow")),
            Err(ProfileIssue::Decoration)
        );
        assert!(ProfileTheme {
            primary: 0x5865F2,
            accent: 0xEB459E
        }
        .is_valid());
        assert!(!ProfileTheme {
            primary: 0x0100_0000,
            accent: 0
        }
        .is_valid());
    }

    #[test]
    fn update_requests_tell_cleared_fields_from_untouched_ones() {
        let parsed: UpdateProfileDetailsRequest =
            serde_json::from_str(r#"{"pronouns":null,"showcase_games":["Hades"]}"#)
                .expect("request");
        assert_eq!(parsed.pronouns, Some(None));
        assert_eq!(parsed.theme, None);
        assert_eq!(parsed.showcase_games, Some(vec!["Hades".to_string()]));
        assert!(!parsed.is_empty());
        assert!(UpdateProfileDetailsRequest::default().is_empty());
        let linked: LinkedAccountRequest =
            serde_json::from_str(r#"{"display_name":"rcord"}"#).expect("linked");
        assert!(linked.visible);
    }
}
