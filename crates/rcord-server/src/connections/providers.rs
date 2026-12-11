use super::registry::{
    self, Challenge, ClientAuth, Lookup, ProviderSpec, RevokeStyle, RevokeToken, EPIC_ACCOUNTS,
    EPIC_TOKEN_INFO, SPOTIFY_PLAYING,
};
use super::{pkce_challenge, unix_of_rfc3339, Column, ConnectionService, Credentials};
use crate::state::AppState;
use crate::storage::unfurl::Answer;
use crate::turn::encode_base64;
use rcord_db::repos::connections::StoredConnection;
use rcord_proto::connections::{
    battle_tag, clean_name, is_anilist_name, is_github_login, is_numeric_id, is_opaque_id,
    is_reddit_name, is_riot_puuid, is_spotify_id, is_twitch_login, is_x_username,
    is_youtube_channel, riot_id, ConnectionMetadata, ConnectionProvider, CreatorTier,
};
use reqwest::{Method, Url};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

const ANSWER_MAX_BYTES: usize = 64 * 1024;
const TOKEN_MAX_CHARS: usize = 4096;
const EXPIRY_MAX_SECS: i64 = 10 * 365 * 86_400;
const FORM: &str = "application/x-www-form-urlencoded";
const JSON: &str = "application/json";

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
    #[error("the provider account has no profile to link")]
    NoAccount,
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

pub fn challenge_of(kind: Challenge, verifier: &str) -> String {
    match kind {
        Challenge::S256 => pkce_challenge(verifier),
        Challenge::S256Hex => hex::encode(Sha256::digest(verifier.as_bytes())),
    }
}

fn oauth_spec(provider: ConnectionProvider) -> Result<&'static ProviderSpec, Failure> {
    registry::spec(provider).ok_or(Failure::Unconfigured)
}

pub fn authorize_url(
    service: &ConnectionService,
    provider: ConnectionProvider,
    state: &str,
    verifier: &str,
) -> Option<String> {
    let spec = registry::spec(provider)?;
    let credentials = service.credentials(provider)?;
    let redirect = service.redirect_uri(provider)?;
    let challenge = challenge_of(spec.challenge, verifier);
    let mut url = Url::parse(spec.authorize).ok()?;
    {
        let mut pairs = url.query_pairs_mut();
        pairs
            .append_pair("response_type", "code")
            .append_pair(spec.client_param, &credentials.client_id)
            .append_pair("redirect_uri", &redirect);
        if !spec.scope.is_empty() {
            pairs.append_pair("scope", spec.scope);
        }
        pairs
            .append_pair("state", state)
            .append_pair("code_challenge", &challenge)
            .append_pair("code_challenge_method", "S256");
        for (name, value) in spec.authorize_extra {
            pairs.append_pair(name, value);
        }
    }
    Some(url.to_string())
}

async fn send(
    state: &AppState,
    method: Method,
    url: &str,
    headers: &[(&'static str, String)],
    body: Option<(&'static str, Vec<u8>)>,
) -> Result<Answer, Failure> {
    let url = Url::parse(url).map_err(|_| Failure::Malformed)?;
    state
        .outbound
        .call(method, &url, headers, body, ANSWER_MAX_BYTES)
        .await
        .map_err(|_| Failure::Unreachable)
}

fn base_headers(service: &ConnectionService, spec: &ProviderSpec) -> Vec<(&'static str, String)> {
    let mut headers = vec![("accept", JSON.to_string())];
    if spec.reddit_agent {
        headers.push(("user-agent", service.reddit_agent()));
    }
    headers
}

fn authenticated<'a>(
    auth: ClientAuth,
    spec: &ProviderSpec,
    credentials: &'a Credentials,
    headers: &mut Vec<(&'static str, String)>,
    fields: &mut Vec<(&'static str, &'a str)>,
) {
    match auth {
        ClientAuth::Basic => headers.push(("authorization", basic_authorization(credentials))),
        ClientAuth::Body => {
            fields.push((spec.client_param, credentials.client_id.as_str()));
            fields.push(("client_secret", credentials.client_secret.as_str()));
        }
        ClientAuth::PublicBody => fields.push((spec.client_param, credentials.client_id.as_str())),
        ClientAuth::Anonymous => {}
    }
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
    error: Option<Value>,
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
    if parsed.error.as_ref().is_some_and(|error| !error.is_null()) {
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

async fn token_call(
    state: &AppState,
    spec: &ProviderSpec,
    mut fields: Vec<(&'static str, &str)>,
    now: i64,
) -> Result<Grant, Failure> {
    let service = &state.connections;
    let credentials = service
        .credentials(spec.provider)
        .ok_or(Failure::Unconfigured)?;
    let mut headers = base_headers(service, spec);
    authenticated(spec.auth, spec, credentials, &mut headers, &mut fields);
    let answer = send(
        state,
        Method::POST,
        spec.token,
        &headers,
        Some((FORM, form(&fields))),
    )
    .await?;
    grant_of(&answer, now)
}

pub async fn exchange(
    state: &AppState,
    provider: ConnectionProvider,
    code: &str,
    verifier: &str,
    now: i64,
) -> Result<Grant, Failure> {
    let spec = oauth_spec(provider)?;
    let redirect = state
        .connections
        .redirect_uri(provider)
        .ok_or(Failure::Unconfigured)?;
    let mut fields = Vec::with_capacity(8);
    if spec.exchange_grant_type {
        fields.push(("grant_type", "authorization_code"));
    }
    fields.push(("code", code));
    fields.push(("redirect_uri", redirect.as_str()));
    fields.push(("code_verifier", verifier));
    token_call(state, spec, fields, now).await
}

pub async fn refresh(
    state: &AppState,
    provider: ConnectionProvider,
    refresh_token: &str,
    now: i64,
) -> Result<Grant, Failure> {
    let spec = oauth_spec(provider)?;
    token_call(
        state,
        spec,
        vec![
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
        ],
        now,
    )
    .await
}

fn identity_answer(spec: &ProviderSpec, answer: &Answer) -> Result<(), Failure> {
    if matches!(answer.status, 401 | 403) {
        let missing = spec
            .no_account_marker
            .is_some_and(|marker| String::from_utf8_lossy(&answer.body).contains(marker));
        return Err(if missing {
            Failure::NoAccount
        } else {
            Failure::Refused
        });
    }
    if !answer.ok() {
        return Err(Failure::Unreachable);
    }
    Ok(())
}

#[derive(Deserialize)]
struct EpicTokenInfo {
    #[serde(default)]
    active: bool,
    #[serde(default)]
    account_id: Option<String>,
}

async fn epic_account(
    state: &AppState,
    spec: &ProviderSpec,
    headers: Vec<(&'static str, String)>,
    access_token: &str,
) -> Result<Identity, Failure> {
    let info = send(
        state,
        Method::POST,
        EPIC_TOKEN_INFO,
        &headers,
        Some((FORM, form(&[("token", access_token)]))),
    )
    .await?;
    identity_answer(spec, &info)?;
    let info: EpicTokenInfo = serde_json::from_slice(&info.body).map_err(|_| Failure::Malformed)?;
    let account_id = info
        .account_id
        .filter(|id| info.active && is_opaque_id(id))
        .ok_or(Failure::Refused)?;
    let mut url = Url::parse(EPIC_ACCOUNTS).map_err(|_| Failure::Malformed)?;
    url.query_pairs_mut().append_pair("accountId", &account_id);
    let mut bearer = headers;
    bearer.push(("authorization", format!("Bearer {access_token}")));
    let answer = send(state, Method::GET, url.as_str(), &bearer, None).await?;
    identity_answer(spec, &answer)?;
    let identity = (spec.read)(&answer.body)?;
    if identity.external_id != account_id {
        return Err(Failure::Malformed);
    }
    Ok(identity)
}

pub async fn identity(
    state: &AppState,
    provider: ConnectionProvider,
    access_token: &str,
) -> Result<Identity, Failure> {
    let spec = oauth_spec(provider)?;
    let service = &state.connections;
    let mut headers: Vec<(&'static str, String)> = spec
        .lookup_headers
        .iter()
        .map(|(name, value)| (*name, (*value).to_string()))
        .collect();
    if spec.reddit_agent {
        headers.push(("user-agent", service.reddit_agent()));
    }
    if spec.client_id_header {
        let credentials = service.credentials(provider).ok_or(Failure::Unconfigured)?;
        headers.push(("client-id", credentials.client_id.clone()));
    }
    if spec.lookup == Lookup::EpicAccount {
        return epic_account(state, spec, headers, access_token).await;
    }
    headers.push(("authorization", format!("Bearer {access_token}")));
    let answer = match spec.lookup {
        Lookup::Get(url) => send(state, Method::GET, url, &headers, None).await?,
        Lookup::Graphql(url, query) => {
            let body = json!({ "query": query }).to_string().into_bytes();
            send(state, Method::POST, url, &headers, Some((JSON, body))).await?
        }
        Lookup::RiotAccount => {
            let url = service.riot_region.account_url();
            send(state, Method::GET, &url, &headers, None).await?
        }
        Lookup::EpicAccount => return Err(Failure::Unconfigured),
    };
    identity_answer(spec, &answer)?;
    (spec.read)(&answer.body)
}

pub async fn revoke(state: &AppState, stored: &StoredConnection) -> bool {
    let connection = &stored.connection;
    let Some(spec) = registry::spec(connection.provider) else {
        return false;
    };
    let Some(revocation) = spec.revocation else {
        return false;
    };
    let service = &state.connections;
    let Some(credentials) = service.credentials(connection.provider) else {
        return false;
    };
    let open = |column: Column, sealed: Option<&str>| {
        sealed.and_then(|sealed| {
            service.open_token(
                stored.user_id,
                connection.provider,
                column,
                &connection.external_id,
                sealed,
            )
        })
    };
    let refresh = open(Column::Refresh, stored.refresh_token.as_deref());
    let access = open(Column::Access, stored.access_token.as_deref());
    let chosen = match revocation.token {
        RevokeToken::Refresh => refresh
            .map(|token| (token, "refresh_token"))
            .or_else(|| access.map(|token| (token, "access_token"))),
        RevokeToken::Access => access.map(|token| (token, "access_token")),
    };
    let Some((token, hint)) = chosen else {
        return false;
    };
    let mut headers = base_headers(service, spec);
    let answer = match revocation.style {
        RevokeStyle::GithubGrant => {
            headers.push(("authorization", basic_authorization(credentials)));
            headers.push(("x-github-api-version", registry::GITHUB_API_VERSION.into()));
            let url = revocation
                .url
                .replace("{client_id}", &credentials.client_id);
            let body = json!({ "access_token": token }).to_string().into_bytes();
            send(state, Method::DELETE, &url, &headers, Some((JSON, body))).await
        }
        RevokeStyle::Form { hint: with_hint } => {
            let mut fields = vec![("token", token.as_str())];
            if with_hint {
                fields.push(("token_type_hint", hint));
            }
            authenticated(
                revocation.auth,
                spec,
                credentials,
                &mut headers,
                &mut fields,
            );
            send(
                state,
                Method::POST,
                revocation.url,
                &headers,
                Some((FORM, form(&fields))),
            )
            .await
        }
    };
    answer.is_ok_and(|answer| answer.ok())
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

fn parsed<T: for<'de> Deserialize<'de>>(body: &[u8]) -> Result<T, Failure> {
    serde_json::from_slice(body).map_err(|_| Failure::Malformed)
}

fn with_profile(
    provider: ConnectionProvider,
    external_id: String,
    name: String,
    metadata: ConnectionMetadata,
) -> Identity {
    Identity {
        profile_url: provider.profile_url(&external_id, &name),
        external_id,
        name,
        metadata,
    }
}

pub fn github_identity(body: &[u8]) -> Result<Identity, Failure> {
    let user: GithubUser = parsed(body)?;
    if !is_github_login(&user.login) {
        return Err(Failure::Malformed);
    }
    Ok(with_profile(
        ConnectionProvider::Github,
        user.id.to_string(),
        user.login,
        ConnectionMetadata {
            member_since: user.created_at.as_deref().and_then(unix_of_rfc3339),
            followers: user.followers,
            repositories: user.public_repos,
            ..ConnectionMetadata::default()
        },
    ))
}

pub fn spotify_identity(body: &[u8]) -> Result<Identity, Failure> {
    let user: SpotifyUser = parsed(body)?;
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
    let users: TwitchUsers = parsed(body)?;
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
    let account: RiotAccount = parsed(body)?;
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

#[derive(Deserialize)]
struct YoutubeSnippet {
    #[serde(default)]
    title: Option<String>,
    #[serde(default, rename = "customUrl")]
    custom_url: Option<String>,
    #[serde(default, rename = "publishedAt")]
    published_at: Option<String>,
}

#[derive(Deserialize)]
struct YoutubeStatistics {
    #[serde(default, rename = "subscriberCount")]
    subscribers: Option<String>,
    #[serde(default, rename = "hiddenSubscriberCount")]
    hidden: bool,
}

#[derive(Deserialize)]
struct YoutubeChannel {
    id: String,
    #[serde(default)]
    snippet: Option<YoutubeSnippet>,
    #[serde(default)]
    statistics: Option<YoutubeStatistics>,
}

#[derive(Deserialize)]
struct YoutubeChannels {
    #[serde(default)]
    items: Vec<YoutubeChannel>,
}

pub fn youtube_identity(body: &[u8]) -> Result<Identity, Failure> {
    let channels: YoutubeChannels = parsed(body)?;
    let channel = channels
        .items
        .into_iter()
        .next()
        .ok_or(Failure::NoAccount)?;
    if !is_youtube_channel(&channel.id) {
        return Err(Failure::Malformed);
    }
    let snippet = channel.snippet.unwrap_or(YoutubeSnippet {
        title: None,
        custom_url: None,
        published_at: None,
    });
    let name = snippet
        .title
        .as_deref()
        .and_then(clean_name)
        .or_else(|| snippet.custom_url.as_deref().and_then(clean_name))
        .unwrap_or_else(|| channel.id.clone());
    let followers = channel
        .statistics
        .filter(|statistics| !statistics.hidden)
        .and_then(|statistics| statistics.subscribers)
        .and_then(|count| count.trim().parse::<u64>().ok());
    Ok(with_profile(
        ConnectionProvider::Youtube,
        channel.id,
        name,
        ConnectionMetadata {
            member_since: snippet.published_at.as_deref().and_then(unix_of_rfc3339),
            followers,
            ..ConnectionMetadata::default()
        },
    ))
}

#[derive(Deserialize)]
struct RedditUser {
    id: String,
    name: String,
    #[serde(default)]
    created_utc: Option<f64>,
}

fn whole_seconds(value: f64) -> Option<i64> {
    (value.is_finite() && value > 0.0 && value < 1e11).then(|| value.trunc() as i64)
}

pub fn reddit_identity(body: &[u8]) -> Result<Identity, Failure> {
    let user: RedditUser = parsed(body)?;
    if !is_reddit_name(&user.name) || !is_opaque_id(&user.id) {
        return Err(Failure::Malformed);
    }
    Ok(with_profile(
        ConnectionProvider::Reddit,
        user.id,
        format!("u/{}", user.name),
        ConnectionMetadata {
            member_since: user.created_utc.and_then(whole_seconds),
            ..ConnectionMetadata::default()
        },
    ))
}

#[derive(Deserialize)]
struct EpicAccount {
    #[serde(rename = "accountId")]
    account_id: String,
    #[serde(default, rename = "displayName")]
    display_name: Option<String>,
}

pub fn epic_identity(body: &[u8]) -> Result<Identity, Failure> {
    let accounts: Vec<EpicAccount> = parsed(body)?;
    let account = accounts.into_iter().next().ok_or(Failure::Malformed)?;
    if !is_opaque_id(&account.account_id) {
        return Err(Failure::Malformed);
    }
    let name = account
        .display_name
        .as_deref()
        .and_then(clean_name)
        .ok_or(Failure::Malformed)?;
    Ok(with_profile(
        ConnectionProvider::Epic,
        account.account_id,
        name,
        ConnectionMetadata::default(),
    ))
}

#[derive(Deserialize)]
struct BattlenetUser {
    #[serde(default)]
    sub: Option<String>,
    #[serde(default)]
    id: Option<u64>,
    #[serde(default)]
    battletag: Option<String>,
}

pub fn battlenet_identity(body: &[u8]) -> Result<Identity, Failure> {
    let user: BattlenetUser = parsed(body)?;
    let external_id = user
        .sub
        .or_else(|| user.id.map(|id| id.to_string()))
        .filter(|id| is_opaque_id(id))
        .ok_or(Failure::Malformed)?;
    let name = user
        .battletag
        .as_deref()
        .and_then(battle_tag)
        .ok_or(Failure::Malformed)?;
    Ok(with_profile(
        ConnectionProvider::Battlenet,
        external_id,
        name,
        ConnectionMetadata::default(),
    ))
}

#[derive(Deserialize)]
struct RobloxUser {
    sub: String,
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    nickname: Option<String>,
    #[serde(default)]
    created_at: Option<i64>,
}

pub fn roblox_identity(body: &[u8]) -> Result<Identity, Failure> {
    let user: RobloxUser = parsed(body)?;
    if !is_numeric_id(&user.sub) {
        return Err(Failure::Malformed);
    }
    let name = user
        .preferred_username
        .as_deref()
        .and_then(clean_name)
        .or_else(|| user.nickname.as_deref().and_then(clean_name))
        .ok_or(Failure::Malformed)?;
    Ok(with_profile(
        ConnectionProvider::Roblox,
        user.sub,
        name,
        ConnectionMetadata {
            member_since: user.created_at.filter(|seconds| *seconds > 0),
            ..ConnectionMetadata::default()
        },
    ))
}

#[derive(Deserialize)]
struct XMetrics {
    #[serde(default)]
    followers_count: Option<u64>,
}

#[derive(Deserialize)]
struct XUser {
    id: String,
    username: String,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    public_metrics: Option<XMetrics>,
}

#[derive(Deserialize)]
struct XAnswer {
    data: XUser,
}

pub fn x_identity(body: &[u8]) -> Result<Identity, Failure> {
    let user = parsed::<XAnswer>(body)?.data;
    if !is_numeric_id(&user.id) || !is_x_username(&user.username) {
        return Err(Failure::Malformed);
    }
    Ok(with_profile(
        ConnectionProvider::X,
        user.id,
        format!("@{}", user.username),
        ConnectionMetadata {
            member_since: user.created_at.as_deref().and_then(unix_of_rfc3339),
            followers: user
                .public_metrics
                .and_then(|metrics| metrics.followers_count),
            ..ConnectionMetadata::default()
        },
    ))
}

#[derive(Deserialize)]
struct TiktokUser {
    open_id: String,
    #[serde(default)]
    display_name: Option<String>,
}

#[derive(Deserialize)]
struct TiktokData {
    user: TiktokUser,
}

#[derive(Deserialize)]
struct TiktokError {
    #[serde(default)]
    code: Option<String>,
}

#[derive(Deserialize)]
struct TiktokAnswer {
    data: TiktokData,
    #[serde(default)]
    error: Option<TiktokError>,
}

pub fn tiktok_identity(body: &[u8]) -> Result<Identity, Failure> {
    let answer: TiktokAnswer = parsed(body)?;
    if answer
        .error
        .and_then(|error| error.code)
        .is_some_and(|code| code != "ok")
    {
        return Err(Failure::Refused);
    }
    let user = answer.data.user;
    if !is_opaque_id(&user.open_id) {
        return Err(Failure::Malformed);
    }
    let name = user
        .display_name
        .as_deref()
        .and_then(clean_name)
        .ok_or(Failure::Malformed)?;
    Ok(with_profile(
        ConnectionProvider::Tiktok,
        user.open_id,
        name,
        ConnectionMetadata::default(),
    ))
}

#[derive(Deserialize)]
struct AnilistViewer {
    id: u64,
    name: String,
    #[serde(default, rename = "createdAt")]
    created_at: Option<i64>,
}

#[derive(Deserialize)]
struct AnilistData {
    #[serde(rename = "Viewer")]
    viewer: AnilistViewer,
}

#[derive(Deserialize)]
struct AnilistAnswer {
    data: AnilistData,
}

pub fn anilist_identity(body: &[u8]) -> Result<Identity, Failure> {
    let viewer = parsed::<AnilistAnswer>(body)?.data.viewer;
    if !is_anilist_name(&viewer.name) {
        return Err(Failure::Malformed);
    }
    Ok(with_profile(
        ConnectionProvider::Anilist,
        viewer.id.to_string(),
        viewer.name,
        ConnectionMetadata {
            member_since: viewer.created_at.filter(|seconds| *seconds > 0),
            ..ConnectionMetadata::default()
        },
    ))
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
    identity_answer(oauth_spec(ConnectionProvider::Spotify)?, &answer)?;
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
    fn new_providers_read_exact_identifier_formats() {
        let youtube = youtube_identity(
            br#"{"items":[{"id":"UC_x5XG1OV2P6uZZ5FSM9Ttw","snippet":{"title":"Google for Developers","customUrl":"@googledevelopers","publishedAt":"2007-08-23T00:34:43Z"},"statistics":{"subscriberCount":"2390000","hiddenSubscriberCount":false}}]}"#,
        )
        .expect("youtube");
        assert_eq!(youtube.external_id, "UC_x5XG1OV2P6uZZ5FSM9Ttw");
        assert_eq!(youtube.name, "Google for Developers");
        assert_eq!(
            youtube.profile_url.as_deref(),
            Some("https://www.youtube.com/channel/UC_x5XG1OV2P6uZZ5FSM9Ttw")
        );
        assert_eq!(youtube.metadata.followers, Some(2_390_000));
        let hidden = youtube_identity(
            br#"{"items":[{"id":"UC_x5XG1OV2P6uZZ5FSM9Ttw","snippet":{"title":"t"},"statistics":{"subscriberCount":"12","hiddenSubscriberCount":true}}]}"#,
        )
        .expect("hidden");
        assert_eq!(hidden.metadata.followers, None);
        assert_eq!(
            youtube_identity(br#"{"items":[]}"#),
            Err(Failure::NoAccount)
        );
        assert_eq!(
            youtube_identity(br#"{"kind":"x"}"#),
            Err(Failure::NoAccount)
        );
        let reddit = reddit_identity(br#"{"id":"1w72","name":"spez","created_utc":1118030400.0}"#)
            .expect("reddit");
        assert_eq!(reddit.name, "u/spez");
        assert_eq!(
            reddit.profile_url.as_deref(),
            Some("https://www.reddit.com/user/spez")
        );
        assert_eq!(reddit.metadata.member_since, Some(1_118_030_400));
        assert_eq!(
            reddit_identity(br#"{"id":"1","name":"../x"}"#),
            Err(Failure::Malformed)
        );
        let battlenet = battlenet_identity(
            br#"{"sub":"123456789","id":123456789,"battletag":"H\u00e9ros#1234"}"#,
        )
        .expect("battlenet");
        assert_eq!(battlenet.external_id, "123456789");
        assert_eq!(battlenet.name, "Héros#1234");
        assert_eq!(battlenet.profile_url, None);
        assert_eq!(
            battlenet_identity(br#"{"id":5,"battletag":"NoNumber"}"#),
            Err(Failure::Malformed)
        );
        let epic = epic_identity(
            br#"[{"accountId":"2d7fbb5b4bc7425bb0fd7f4d6a0b8f5c","displayName":"Jonesy"}]"#,
        )
        .expect("epic");
        assert_eq!(epic.name, "Jonesy");
        assert_eq!(epic.profile_url, None);
        let roblox = roblox_identity(
            br#"{"sub":"1516563360","preferred_username":"builderman","nickname":"Builder","created_at":1584664617}"#,
        )
        .expect("roblox");
        assert_eq!(roblox.name, "builderman");
        assert_eq!(
            roblox.profile_url.as_deref(),
            Some("https://www.roblox.com/users/1516563360/profile")
        );
        let x = x_identity(
            br#"{"data":{"id":"2244994945","username":"XDevelopers","name":"Developers","created_at":"2013-12-14T04:35:55.000Z","public_metrics":{"followers_count":570000}}}"#,
        )
        .expect("x");
        assert_eq!(x.name, "@XDevelopers");
        assert_eq!(x.profile_url.as_deref(), Some("https://x.com/XDevelopers"));
        assert_eq!(x.metadata.followers, Some(570_000));
        let tiktok = tiktok_identity(
            br#"{"data":{"user":{"open_id":"-000A1b2C3d_4e","display_name":"Cr\u00e9atrice"}},"error":{"code":"ok"}}"#,
        )
        .expect("tiktok");
        assert_eq!(tiktok.external_id, "-000A1b2C3d_4e");
        assert_eq!(tiktok.name, "Créatrice");
        assert_eq!(
            tiktok_identity(
                br#"{"data":{"user":{"open_id":"a","display_name":"b"}},"error":{"code":"access_token_invalid"}}"#
            ),
            Err(Failure::Refused)
        );
        let anilist = anilist_identity(
            br#"{"data":{"Viewer":{"id":5136,"name":"Josh","createdAt":1590000000}}}"#,
        )
        .expect("anilist");
        assert_eq!(anilist.external_id, "5136");
        assert_eq!(
            anilist.profile_url.as_deref(),
            Some("https://anilist.co/user/Josh")
        );
    }

    #[test]
    fn authorize_addresses_carry_state_and_pkce_everywhere() {
        let credentials = |id: &str| Credentials {
            client_id: id.into(),
            client_secret: "s3cret".into(),
        };
        let service = ConnectionService::configure(
            Some("https://chat.example.org"),
            Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
            registry::SPECS
                .iter()
                .map(|spec| (spec.provider, credentials(spec.provider.as_str())))
                .collect(),
        )
        .expect("service");
        for spec in &registry::SPECS {
            let raw = authorize_url(&service, spec.provider, "st.sig", "verifier")
                .unwrap_or_else(|| panic!("{}", spec.provider.as_str()));
            let url = Url::parse(&raw).expect("url");
            let pairs: Vec<(String, String)> = url.query_pairs().into_owned().collect();
            let value = |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.clone())
            };
            assert_eq!(value("state").as_deref(), Some("st.sig"));
            assert_eq!(value("response_type").as_deref(), Some("code"));
            assert_eq!(value("code_challenge_method").as_deref(), Some("S256"));
            assert_eq!(
                value(spec.client_param).as_deref(),
                Some(spec.provider.as_str())
            );
            assert_eq!(
                value("redirect_uri"),
                Some(format!(
                    "https://chat.example.org/api/v1/connections/{}/callback",
                    spec.provider.as_str()
                ))
            );
            let expected = match spec.challenge {
                Challenge::S256 => pkce_challenge("verifier"),
                Challenge::S256Hex => hex::encode(Sha256::digest(b"verifier")),
            };
            assert_eq!(value("code_challenge"), Some(expected));
            assert!(!raw.contains("s3cret"), "{raw}");
        }
        let tiktok = Url::parse(
            &authorize_url(&service, ConnectionProvider::Tiktok, "st", "v").expect("tiktok"),
        )
        .expect("url");
        assert!(tiktok.query_pairs().any(|(key, _)| key == "client_key"));
        assert!(!tiktok.query_pairs().any(|(key, _)| key == "client_id"));
        let youtube =
            authorize_url(&service, ConnectionProvider::Youtube, "st", "v").expect("youtube");
        assert!(youtube.contains("access_type=offline"));
        assert!(youtube.contains("youtube.readonly"));
        let reddit =
            authorize_url(&service, ConnectionProvider::Reddit, "st", "v").expect("reddit");
        assert!(reddit.contains("duration=permanent"));
        assert!(reddit.contains("scope=identity"));
        assert_eq!(
            authorize_url(&service, ConnectionProvider::Steam, "st", "v"),
            None
        );
        assert_eq!(
            authorize_url(&service, ConnectionProvider::Bluesky, "st", "v"),
            None
        );
        let unconfigured = ConnectionService::configure(
            Some("https://chat.example.org"),
            Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
            Vec::new(),
        )
        .expect("service");
        assert_eq!(
            authorize_url(&unconfigured, ConnectionProvider::X, "st", "v"),
            None
        );
        assert_eq!(
            form(&[("a", "b c"), ("d", "é&=")]),
            b"a=b+c&d=%C3%A9%26%3D".to_vec()
        );
    }
}
