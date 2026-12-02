use super::{pkce_challenge, unix_of_rfc3339, ConnectionService, Credentials};
use crate::state::AppState;
use crate::storage::unfurl::Answer;
use crate::turn::encode_base64;
use rcord_proto::connections::{
    clean_name, is_github_login, is_numeric_id, is_riot_puuid, is_spotify_id, is_twitch_login,
    riot_id, ConnectionMetadata, ConnectionProvider, CreatorTier,
};
use reqwest::{Method, Url};
use serde::Deserialize;

pub const GITHUB_AUTHORIZE: &str = "https://github.com/login/oauth/authorize";
pub const GITHUB_TOKEN: &str = "https://github.com/login/oauth/access_token";
pub const GITHUB_USER: &str = "https://api.github.com/user";
pub const SPOTIFY_AUTHORIZE: &str = "https://accounts.spotify.com/authorize";
pub const SPOTIFY_TOKEN: &str = "https://accounts.spotify.com/api/token";
pub const SPOTIFY_ME: &str = "https://api.spotify.com/v1/me";
pub const SPOTIFY_PLAYING: &str = "https://api.spotify.com/v1/me/player/currently-playing";
pub const SPOTIFY_SCOPES: &str = "user-read-private user-read-currently-playing";
pub const TWITCH_AUTHORIZE: &str = "https://id.twitch.tv/oauth2/authorize";
pub const TWITCH_TOKEN: &str = "https://id.twitch.tv/oauth2/token";
pub const TWITCH_USERS: &str = "https://api.twitch.tv/helix/users";
pub const RIOT_AUTHORIZE: &str = "https://auth.riotgames.com/authorize";
pub const RIOT_TOKEN: &str = "https://auth.riotgames.com/token";
pub const RIOT_SCOPES: &str = "openid offline_access";
const ANSWER_MAX_BYTES: usize = 64 * 1024;
const TOKEN_MAX_CHARS: usize = 4096;
const EXPIRY_MAX_SECS: i64 = 10 * 365 * 86_400;
const FORM: &str = "application/x-www-form-urlencoded";
const GITHUB_API_VERSION: &str = "2022-11-28";

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Failure {
    #[error("the provider refused the authorization")]
    Refused,
    #[error("the provider could not be reached")]
    Unreachable,
    #[error("the provider answer is not understood")]
    Malformed,
    #[error("the provider is not configured")]
    Unconfigured,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub external_id: String,
    pub name: String,
    pub profile_url: Option<String>,
    pub metadata: ConnectionMetadata,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub artists: String,
    pub started_at: i64,
    pub ends_at: i64,
}

pub fn form(pairs: &[(&str, &str)]) -> Vec<u8> {
    let mut url = Url::parse("http://form.rcord/").expect("a constant absolute address");
    url.query_pairs_mut().extend_pairs(pairs);
    url.query().unwrap_or_default().as_bytes().to_vec()
}

pub fn basic_authorization(credentials: &Credentials) -> String {
    format!(
        "Basic {}",
        encode_base64(
            format!("{}:{}", credentials.client_id, credentials.client_secret).as_bytes()
        )
    )
}

fn token_headers(
    provider: ConnectionProvider,
    credentials: &Credentials,
) -> Vec<(&'static str, String)> {
    let mut headers = vec![("accept", "application/json".to_string())];
    if provider == ConnectionProvider::Riot {
        headers.push(("authorization", basic_authorization(credentials)));
    }
    headers
}

fn with_query(base: &str, pairs: &[(&str, &str)]) -> Option<String> {
    Url::parse_with_params(base, pairs)
        .ok()
        .map(|url| url.to_string())
}

pub fn authorize_url(
    service: &ConnectionService,
    provider: ConnectionProvider,
    state: &str,
    verifier: &str,
) -> Option<String> {
    let credentials = service.credentials(provider)?;
    let redirect = service.redirect_uri(provider)?;
    let challenge = pkce_challenge(verifier);
    match provider {
        ConnectionProvider::Github => with_query(
            GITHUB_AUTHORIZE,
            &[
                ("client_id", credentials.client_id.as_str()),
                ("redirect_uri", redirect.as_str()),
                ("scope", ""),
                ("state", state),
                ("allow_signup", "false"),
                ("prompt", "select_account"),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
            ],
        ),
        ConnectionProvider::Spotify => with_query(
            SPOTIFY_AUTHORIZE,
            &[
                ("response_type", "code"),
                ("client_id", credentials.client_id.as_str()),
                ("scope", SPOTIFY_SCOPES),
                ("redirect_uri", redirect.as_str()),
                ("state", state),
                ("show_dialog", "true"),
                ("code_challenge_method", "S256"),
                ("code_challenge", challenge.as_str()),
            ],
        ),
        ConnectionProvider::Twitch => with_query(
            TWITCH_AUTHORIZE,
            &[
                ("response_type", "code"),
                ("client_id", credentials.client_id.as_str()),
                ("redirect_uri", redirect.as_str()),
                ("scope", ""),
                ("state", state),
                ("force_verify", "true"),
            ],
        ),
        ConnectionProvider::Riot => with_query(
            RIOT_AUTHORIZE,
            &[
                ("response_type", "code"),
                ("client_id", credentials.client_id.as_str()),
                ("redirect_uri", redirect.as_str()),
                ("scope", RIOT_SCOPES),
                ("state", state),
                ("code_challenge", challenge.as_str()),
                ("code_challenge_method", "S256"),
            ],
        ),
        ConnectionProvider::Steam | ConnectionProvider::Domain => None,
    }
}

async fn send(
    state: &AppState,
    method: Method,
    url: &str,
    headers: &[(&'static str, String)],
    body: Option<Vec<u8>>,
) -> Result<Answer, Failure> {
    let url = Url::parse(url).map_err(|_| Failure::Malformed)?;
    state
        .outbound
        .call(
            method,
            &url,
            headers,
            body.map(|bytes| (FORM, bytes)),
            ANSWER_MAX_BYTES,
        )
        .await
        .map_err(|_| Failure::Unreachable)
}

#[derive(Deserialize)]
struct TokenAnswer {
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    error: Option<serde_json::Value>,
}

fn usable_token(raw: Option<String>) -> Option<String> {
    raw.map(|token| token.trim().to_string()).filter(|token| {
        !token.is_empty()
            && token.len() <= TOKEN_MAX_CHARS
            && token.bytes().all(|byte| byte.is_ascii_graphic())
    })
}

pub fn grant_of(answer: &Answer, now: i64) -> Result<Grant, Failure> {
    if matches!(answer.status, 400 | 401 | 403) {
        return Err(Failure::Refused);
    }
    if !answer.ok() {
        return Err(Failure::Unreachable);
    }
    let parsed: TokenAnswer =
        serde_json::from_slice(&answer.body).map_err(|_| Failure::Malformed)?;
    if parsed.error.is_some() {
        return Err(Failure::Refused);
    }
    let access_token = usable_token(parsed.access_token).ok_or(Failure::Malformed)?;
    Ok(Grant {
        access_token,
        refresh_token: usable_token(parsed.refresh_token),
        expires_at: parsed
            .expires_in
            .filter(|seconds| *seconds > 0)
            .map(|seconds| now.saturating_add(seconds.min(EXPIRY_MAX_SECS))),
    })
}

fn identity_answer(answer: &Answer) -> Result<(), Failure> {
    if matches!(answer.status, 401 | 403) {
        return Err(Failure::Refused);
    }
    if !answer.ok() {
        return Err(Failure::Unreachable);
    }
    Ok(())
}

pub async fn exchange(
    state: &AppState,
    provider: ConnectionProvider,
    code: &str,
    verifier: &str,
    now: i64,
) -> Result<Grant, Failure> {
    let service = &state.connections;
    let credentials = service.credentials(provider).ok_or(Failure::Unconfigured)?;
    let redirect = service
        .redirect_uri(provider)
        .ok_or(Failure::Unconfigured)?;
    let (url, headers, body) = match provider {
        ConnectionProvider::Github => (
            GITHUB_TOKEN,
            vec![("accept", "application/json".to_string())],
            form(&[
                ("client_id", &credentials.client_id),
                ("client_secret", &credentials.client_secret),
                ("code", code),
                ("redirect_uri", &redirect),
                ("code_verifier", verifier),
            ]),
        ),
        ConnectionProvider::Spotify => (
            SPOTIFY_TOKEN,
            vec![("accept", "application/json".to_string())],
            form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &redirect),
                ("client_id", &credentials.client_id),
                ("code_verifier", verifier),
            ]),
        ),
        ConnectionProvider::Twitch => (
            TWITCH_TOKEN,
            vec![("accept", "application/json".to_string())],
            form(&[
                ("client_id", &credentials.client_id),
                ("client_secret", &credentials.client_secret),
                ("code", code),
                ("grant_type", "authorization_code"),
                ("redirect_uri", &redirect),
            ]),
        ),
        ConnectionProvider::Riot => (
            RIOT_TOKEN,
            token_headers(provider, credentials),
            form(&[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", &redirect),
                ("code_verifier", verifier),
            ]),
        ),
        ConnectionProvider::Steam | ConnectionProvider::Domain => {
            return Err(Failure::Unconfigured)
        }
    };
    let answer = send(state, Method::POST, url, &headers, Some(body)).await?;
    grant_of(&answer, now)
}

pub async fn refresh(
    state: &AppState,
    provider: ConnectionProvider,
    refresh_token: &str,
    now: i64,
) -> Result<Grant, Failure> {
    let credentials = state
        .connections
        .credentials(provider)
        .ok_or(Failure::Unconfigured)?;
    let (url, body) = match provider {
        ConnectionProvider::Github => (
            GITHUB_TOKEN,
            form(&[
                ("client_id", &credentials.client_id),
                ("client_secret", &credentials.client_secret),
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
            ]),
        ),
        ConnectionProvider::Spotify => (
            SPOTIFY_TOKEN,
            form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", &credentials.client_id),
            ]),
        ),
        ConnectionProvider::Twitch => (
            TWITCH_TOKEN,
            form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
                ("client_id", &credentials.client_id),
                ("client_secret", &credentials.client_secret),
            ]),
        ),
        ConnectionProvider::Riot => (
            RIOT_TOKEN,
            form(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", refresh_token),
            ]),
        ),
        ConnectionProvider::Steam | ConnectionProvider::Domain => {
            return Err(Failure::Unconfigured)
        }
    };
    let answer = send(
        state,
        Method::POST,
        url,
        &token_headers(provider, credentials),
        Some(body),
    )
    .await?;
    grant_of(&answer, now)
}

#[derive(Deserialize)]
struct GithubUser {
    id: u64,
    login: String,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    followers: Option<u64>,
    #[serde(default)]
    public_repos: Option<u64>,
}

#[derive(Deserialize)]
struct SpotifyFollowers {
    #[serde(default)]
    total: Option<u64>,
}

#[derive(Deserialize)]
struct SpotifyUser {
    id: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    followers: Option<SpotifyFollowers>,
    #[serde(default)]
    product: Option<String>,
}

#[derive(Deserialize)]
struct TwitchUser {
    id: String,
    login: String,
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    broadcaster_type: Option<String>,
}

#[derive(Deserialize)]
struct TwitchUsers {
    data: Vec<TwitchUser>,
}

#[derive(Deserialize)]
struct RiotAccount {
    puuid: String,
    #[serde(default, rename = "gameName")]
    game_name: Option<String>,
    #[serde(default, rename = "tagLine")]
    tag_line: Option<String>,
}

pub fn github_identity(body: &[u8]) -> Result<Identity, Failure> {
    let user: GithubUser = serde_json::from_slice(body).map_err(|_| Failure::Malformed)?;
    if !is_github_login(&user.login) {
        return Err(Failure::Malformed);
    }
    let external_id = user.id.to_string();
    Ok(Identity {
        profile_url: ConnectionProvider::Github.profile_url(&external_id, &user.login),
        external_id,
        name: user.login,
        metadata: ConnectionMetadata {
            member_since: user.created_at.as_deref().and_then(unix_of_rfc3339),
            followers: user.followers,
            repositories: user.public_repos,
            ..ConnectionMetadata::default()
        },
    })
}

pub fn spotify_identity(body: &[u8]) -> Result<Identity, Failure> {
    let user: SpotifyUser = serde_json::from_slice(body).map_err(|_| Failure::Malformed)?;
    if !is_spotify_id(&user.id) {
        return Err(Failure::Malformed);
    }
    let name = user
        .display_name
        .as_deref()
        .and_then(clean_name)
        .unwrap_or_else(|| user.id.clone());
    Ok(Identity {
        profile_url: ConnectionProvider::Spotify.profile_url(&user.id, &user.id),
        external_id: user.id,
        name,
        metadata: ConnectionMetadata {
            followers: user.followers.and_then(|followers| followers.total),
            premium: user.product.map(|product| product == "premium"),
            ..ConnectionMetadata::default()
        },
    })
}

pub fn twitch_identity(body: &[u8]) -> Result<Identity, Failure> {
    let users: TwitchUsers = serde_json::from_slice(body).map_err(|_| Failure::Malformed)?;
    let user = users.data.into_iter().next().ok_or(Failure::Malformed)?;
    if !is_numeric_id(&user.id) || !is_twitch_login(&user.login) {
        return Err(Failure::Malformed);
    }
    let name = user
        .display_name
        .as_deref()
        .and_then(clean_name)
        .unwrap_or_else(|| user.login.clone());
    Ok(Identity {
        profile_url: ConnectionProvider::Twitch.profile_url(&user.id, &user.login),
        external_id: user.id,
        name,
        metadata: ConnectionMetadata {
            member_since: user.created_at.as_deref().and_then(unix_of_rfc3339),
            creator: match user.broadcaster_type.as_deref() {
                Some("partner") => Some(CreatorTier::Partner),
                Some("affiliate") => Some(CreatorTier::Affiliate),
                _ => None,
            },
            ..ConnectionMetadata::default()
        },
    })
}

pub fn riot_identity(body: &[u8]) -> Result<Identity, Failure> {
    let account: RiotAccount = serde_json::from_slice(body).map_err(|_| Failure::Malformed)?;
    if !is_riot_puuid(&account.puuid) {
        return Err(Failure::Malformed);
    }
    let name = riot_id(
        account.game_name.as_deref().unwrap_or_default(),
        account.tag_line.as_deref().unwrap_or_default(),
    )
    .ok_or(Failure::Malformed)?;
    Ok(Identity {
        external_id: account.puuid,
        name,
        profile_url: None,
        metadata: ConnectionMetadata::default(),
    })
}

pub async fn identity(
    state: &AppState,
    provider: ConnectionProvider,
    access_token: &str,
) -> Result<Identity, Failure> {
    let bearer = format!("Bearer {access_token}");
    match provider {
        ConnectionProvider::Github => {
            let answer = send(
                state,
                Method::GET,
                GITHUB_USER,
                &[
                    ("authorization", bearer),
                    ("accept", "application/vnd.github+json".to_string()),
                    ("x-github-api-version", GITHUB_API_VERSION.to_string()),
                ],
                None,
            )
            .await?;
            identity_answer(&answer)?;
            github_identity(&answer.body)
        }
        ConnectionProvider::Spotify => {
            let answer = send(
                state,
                Method::GET,
                SPOTIFY_ME,
                &[("authorization", bearer)],
                None,
            )
            .await?;
            identity_answer(&answer)?;
            spotify_identity(&answer.body)
        }
        ConnectionProvider::Twitch => {
            let client_id = state
                .connections
                .credentials(provider)
                .map(|credentials| credentials.client_id.clone())
                .ok_or(Failure::Unconfigured)?;
            let answer = send(
                state,
                Method::GET,
                TWITCH_USERS,
                &[("authorization", bearer), ("client-id", client_id)],
                None,
            )
            .await?;
            identity_answer(&answer)?;
            twitch_identity(&answer.body)
        }
        ConnectionProvider::Riot => {
            let account_url = state.connections.riot_region.account_url();
            let answer = send(
                state,
                Method::GET,
                &account_url,
                &[
                    ("authorization", bearer),
                    ("accept", "application/json".to_string()),
                ],
                None,
            )
            .await?;
            identity_answer(&answer)?;
            riot_identity(&answer.body)
        }
        ConnectionProvider::Steam | ConnectionProvider::Domain => Err(Failure::Unconfigured),
    }
}

#[derive(Deserialize)]
struct SpotifyArtist {
    name: String,
}

#[derive(Deserialize)]
struct SpotifyTrack {
    name: String,
    #[serde(default)]
    duration_ms: Option<i64>,
    #[serde(default)]
    artists: Vec<SpotifyArtist>,
}

#[derive(Deserialize)]
struct SpotifyPlayback {
    #[serde(default)]
    is_playing: bool,
    #[serde(default)]
    progress_ms: Option<i64>,
    #[serde(default)]
    currently_playing_type: Option<String>,
    #[serde(default)]
    item: Option<SpotifyTrack>,
}

pub fn playback_of(body: &[u8], now: i64) -> Result<Option<NowPlaying>, Failure> {
    let playback: SpotifyPlayback = serde_json::from_slice(body).map_err(|_| Failure::Malformed)?;
    if !playback.is_playing || playback.currently_playing_type.as_deref() != Some("track") {
        return Ok(None);
    }
    let Some(track) = playback.item else {
        return Ok(None);
    };
    let Some(title) = clean_name(&track.name) else {
        return Ok(None);
    };
    let artists = track
        .artists
        .iter()
        .filter_map(|artist| clean_name(&artist.name))
        .collect::<Vec<_>>()
        .join(", ");
    let progress = playback.progress_ms.unwrap_or_default().max(0) / 1000;
    let duration = track.duration_ms.unwrap_or_default().max(0) / 1000;
    let started_at = now - progress;
    Ok(Some(NowPlaying {
        title,
        artists: clean_name(&artists).unwrap_or_default(),
        started_at,
        ends_at: started_at + duration.max(progress),
    }))
}

pub async fn now_playing(
    state: &AppState,
    access_token: &str,
    now: i64,
) -> Result<Option<NowPlaying>, Failure> {
    let answer = send(
        state,
        Method::GET,
        SPOTIFY_PLAYING,
        &[("authorization", format!("Bearer {access_token}"))],
        None,
    )
    .await?;
    if answer.status == 204 {
        return Ok(None);
    }
    identity_answer(&answer)?;
    playback_of(&answer.body, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::connections::Credentials;

    #[test]
    fn grants_tell_refusals_from_outages() {
        let ok = Answer {
            status: 200,
            body: br#"{"access_token":"gho_x","refresh_token":"r","expires_in":3600}"#.to_vec(),
        };
        assert_eq!(
            grant_of(&ok, 100),
            Ok(Grant {
                access_token: "gho_x".into(),
                refresh_token: Some("r".into()),
                expires_at: Some(3_700),
            })
        );
        let github_error = Answer {
            status: 200,
            body: br#"{"error":"bad_verification_code"}"#.to_vec(),
        };
        assert_eq!(grant_of(&github_error, 0), Err(Failure::Refused));
        assert_eq!(
            grant_of(
                &Answer {
                    status: 401,
                    body: Vec::new()
                },
                0
            ),
            Err(Failure::Refused)
        );
        assert_eq!(
            grant_of(
                &Answer {
                    status: 502,
                    body: Vec::new()
                },
                0
            ),
            Err(Failure::Unreachable)
        );
        assert_eq!(
            grant_of(
                &Answer {
                    status: 200,
                    body: br#"{"access_token":"a b"}"#.to_vec()
                },
                0
            ),
            Err(Failure::Malformed)
        );
    }

    #[test]
    fn identities_are_read_and_validated() {
        let github = github_identity(
            br#"{"id":583231,"login":"octocat","created_at":"2011-01-25T18:44:36Z","followers":3,"public_repos":8}"#,
        )
        .expect("github");
        assert_eq!(github.external_id, "583231");
        assert_eq!(
            github.profile_url.as_deref(),
            Some("https://github.com/octocat")
        );
        assert_eq!(github.metadata.member_since, Some(1_295_981_076));
        assert_eq!(github.metadata.repositories, Some(8));
        assert_eq!(
            github_identity(br#"{"id":1,"login":"../admin"}"#),
            Err(Failure::Malformed)
        );
        let spotify = spotify_identity(
            br#"{"id":"wizzler","display_name":"Wiz\u0007","followers":{"total":4},"product":"premium"}"#,
        )
        .expect("spotify");
        assert_eq!(spotify.name, "Wiz");
        assert_eq!(spotify.metadata.premium, Some(true));
        let twitch = twitch_identity(
            br#"{"data":[{"id":"141981764","login":"twitchdev","display_name":"TwitchDev","created_at":"2016-12-14T20:32:28Z","broadcaster_type":"partner"}]}"#,
        )
        .expect("twitch");
        assert_eq!(twitch.name, "TwitchDev");
        assert_eq!(
            twitch.profile_url.as_deref(),
            Some("https://www.twitch.tv/twitchdev")
        );
        assert_eq!(twitch.metadata.creator, Some(CreatorTier::Partner));
        assert_eq!(twitch_identity(br#"{"data":[]}"#), Err(Failure::Malformed));
    }

    #[test]
    fn riot_accounts_become_a_riot_id_keyed_by_puuid() {
        let puuid = "rG7mX2-kq_Lw9vT4bN8cJ1yH5zP0sD3fA6eU2iO7uY4tR1wQ9xC5vB8nM3lK6jZ0hG2pE7aS";
        let body = format!(r#"{{"puuid":"{puuid}","gameName":" Zoé Mid ","tagLine":"EUW"}}"#);
        let riot = riot_identity(body.as_bytes()).expect("riot");
        assert_eq!(riot.external_id, puuid);
        assert_eq!(riot.name, "Zoé Mid#EUW");
        assert_eq!(riot.profile_url, None);
        assert!(riot.metadata.is_empty());
        for refused in [
            r#"{"puuid":"abc"}"#.to_string(),
            r#"{"puuid":"abc","gameName":"Faker"}"#.to_string(),
            r#"{"puuid":"abc","tagLine":"KR1"}"#.to_string(),
            r#"{"puuid":"a|b","gameName":"Faker","tagLine":"KR1"}"#.to_string(),
            r#"{"puuid":"abc","gameName":"Fa#ker","tagLine":"KR1"}"#.to_string(),
            r#"{"gameName":"Faker","tagLine":"KR1"}"#.to_string(),
            format!(
                r#"{{"puuid":"{}","gameName":"Faker","tagLine":"KR1"}}"#,
                "p".repeat(129)
            ),
        ] {
            assert_eq!(
                riot_identity(refused.as_bytes()),
                Err(Failure::Malformed),
                "{refused}"
            );
        }
        assert_eq!(
            basic_authorization(&Credentials {
                client_id: "Aladdin".into(),
                client_secret: "open sesame".into(),
            }),
            "Basic QWxhZGRpbjpvcGVuIHNlc2FtZQ=="
        );
    }

    #[test]
    fn playback_is_shown_only_for_a_playing_track() {
        let playing = playback_of(
            br#"{"is_playing":true,"progress_ms":30000,"currently_playing_type":"track","item":{"name":"Song","duration_ms":200000,"artists":[{"name":"A"},{"name":"B"}]}}"#,
            1_000,
        )
        .expect("playing")
        .expect("track");
        assert_eq!(playing.artists, "A, B");
        assert_eq!(playing.started_at, 970);
        assert_eq!(playing.ends_at, 1_170);
        assert_eq!(
            playback_of(
                br#"{"is_playing":false,"currently_playing_type":"track","item":{"name":"x"}}"#,
                0
            ),
            Ok(None)
        );
        assert_eq!(
            playback_of(br#"{"is_playing":true,"currently_playing_type":"ad"}"#, 0),
            Ok(None)
        );
    }

    #[test]
    fn authorize_addresses_carry_state_and_pkce_where_supported() {
        let service = ConnectionService::configure(
            Some("https://chat.example.org"),
            Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
            vec![
                (
                    ConnectionProvider::Github,
                    Credentials {
                        client_id: "gh".into(),
                        client_secret: "s".into(),
                    },
                ),
                (
                    ConnectionProvider::Twitch,
                    Credentials {
                        client_id: "tw".into(),
                        client_secret: "s".into(),
                    },
                ),
                (
                    ConnectionProvider::Riot,
                    Credentials {
                        client_id: "riot-app".into(),
                        client_secret: "riot-secret".into(),
                    },
                ),
            ],
        )
        .expect("service");
        let riot = Url::parse(
            &authorize_url(&service, ConnectionProvider::Riot, "st.sig", "verifier").expect("riot"),
        )
        .expect("riot url");
        assert_eq!(riot.host_str(), Some("auth.riotgames.com"));
        let riot_pairs: Vec<(String, String)> = riot.query_pairs().into_owned().collect();
        let riot_value = |name: &str| {
            riot_pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(
            riot_value("scope").as_deref(),
            Some("openid offline_access")
        );
        assert_eq!(riot_value("response_type").as_deref(), Some("code"));
        assert_eq!(riot_value("client_id").as_deref(), Some("riot-app"));
        assert_eq!(riot_value("state").as_deref(), Some("st.sig"));
        assert_eq!(riot_value("code_challenge_method").as_deref(), Some("S256"));
        assert_eq!(
            riot_value("code_challenge"),
            Some(pkce_challenge("verifier"))
        );
        assert_eq!(
            riot_value("redirect_uri").as_deref(),
            Some("https://chat.example.org/api/v1/connections/riot/callback")
        );
        assert!(!riot.as_str().contains("riot-secret"));
        let github = Url::parse(
            &authorize_url(&service, ConnectionProvider::Github, "st.sig", "verifier")
                .expect("github"),
        )
        .expect("url");
        let pairs: Vec<(String, String)> = github.query_pairs().into_owned().collect();
        let value = |name: &str| {
            pairs
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
        };
        assert_eq!(value("state").as_deref(), Some("st.sig"));
        assert_eq!(value("prompt").as_deref(), Some("select_account"));
        assert_eq!(value("code_challenge_method").as_deref(), Some("S256"));
        assert_eq!(value("code_challenge"), Some(pkce_challenge("verifier")));
        assert_eq!(
            value("redirect_uri").as_deref(),
            Some("https://chat.example.org/api/v1/connections/github/callback")
        );
        assert!(!github.as_str().contains("client_secret"));
        let twitch =
            authorize_url(&service, ConnectionProvider::Twitch, "st", "v").expect("twitch");
        assert!(
            !twitch.contains("code_challenge"),
            "Twitch documents no PKCE"
        );
        assert_eq!(
            authorize_url(&service, ConnectionProvider::Spotify, "st", "v"),
            None
        );
        assert_eq!(
            form(&[("a", "b c"), ("d", "é&=")]),
            b"a=b+c&d=%C3%A9%26%3D".to_vec()
        );
    }
}
