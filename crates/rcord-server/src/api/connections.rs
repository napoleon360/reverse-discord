use crate::auth::AuthUser;
use crate::connections::page::{self, Outcome};
use crate::connections::providers::{self, Failure, Identity};
use crate::connections::{
    activity, cookie_value, digest, domain, random_token, same_digest, steam, token_aad,
    ConnectionService,
};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::middleware::rate_limit::connection_page_admitted;
use crate::state::AppState;
use axum::extract::{Path, Request, State};
use axum::http::header::{CACHE_CONTROL, LOCATION, REFERRER_POLICY, SET_COOKIE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use rcord_db::repos::connections::{self, NewConnection, Saved, StoredConnection, Tokens};
use rcord_proto::connections::{
    domain_record_name, domain_record_value, domain_well_known_url, is_verification_token,
    validated_domain, AuthorizeConnectionResponse, ConnectionMetadata, ConnectionProvider,
    ConnectionProviderInfo, DomainChallenge, DomainChallengeRequest, DomainMethod,
    DomainVerifyRequest, ProviderMethod, UpdateConnectionRequest, UserConnection,
    UserConnectionsUpdate, CONNECTIONS_LIMIT, CONNECTIONS_LIMIT_CODE, CONNECTION_REVOKED,
    CONNECTION_REVOKED_CODE, DOMAIN_CHALLENGE_MISSING, DOMAIN_CHALLENGE_MISSING_CODE,
    DOMAIN_CHALLENGE_TTL_SECS, DOMAIN_INVALID_CODE, DOMAIN_REFUSED, DOMAIN_REFUSED_CODE,
    DOMAIN_UNVERIFIED, DOMAIN_UNVERIFIED_CODE, OAUTH_STATE_TTL_SECS, OAUTH_TICKET_TTL_SECS,
    USER_CONNECTIONS_UPDATE,
};
use rcord_proto::ids::{ConnectionId, Snowflake, UserId};
use rcord_proto::ProtoError;
use reqwest::Url;
use std::time::Duration;
use tracing::{info, warn};

const AUTHORIZE_LIMIT: u32 = 10;
const AUTHORIZE_WINDOW: Duration = Duration::from_secs(600);
const CHALLENGE_LIMIT: u32 = 20;
const CHALLENGE_WINDOW: Duration = Duration::from_secs(600);
const VERIFY_LIMIT: u32 = 10;
const VERIFY_WINDOW: Duration = Duration::from_secs(600);
const REFRESH_LIMIT: u32 = 6;
const REFRESH_WINDOW: Duration = Duration::from_secs(60);
const UPDATE_LIMIT: u32 = 30;
const UPDATE_WINDOW: Duration = Duration::from_secs(60);
const QUERY_MAX_CHARS: usize = 8 * 1024;
const CODE_MAX_CHARS: usize = 2048;
const NONCE_CHARS: usize = 43;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/connections/providers", get(providers_list))
        .route("/users/@me/connections", get(list))
        .route(
            "/users/@me/connections/domain/challenge",
            post(domain_challenge),
        )
        .route("/users/@me/connections/domain/verify", post(domain_verify))
        .route("/users/@me/connections/{target}/authorize", post(authorize))
        .route("/users/@me/connections/{target}/refresh", post(refresh))
        .route(
            "/users/@me/connections/{target}",
            patch(update).delete(remove),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

fn refused(code: i32, message: &str) -> AppError {
    AppError::Proto(ProtoError::new(code, message))
}

fn connection_id(raw: &str) -> AppResult<ConnectionId> {
    Snowflake::parse_decimal(raw).ok_or(AppError::NotFound)
}

fn presented(service: &ConnectionService, mut connection: UserConnection) -> UserConnection {
    connection.refreshable = service.available(connection.provider);
    connection.show_activity = connection.show_activity && connection.provider.activity();
    connection
}

pub async fn own_view(state: &AppState, user_id: UserId) -> AppResult<Vec<UserConnection>> {
    Ok(connections::own(&state.db.pool, user_id)
        .await?
        .into_iter()
        .map(|connection| presented(&state.connections, connection))
        .collect())
}

pub async fn announce(state: &AppState, user_id: UserId) -> AppResult<Vec<UserConnection>> {
    let list = own_view(state, user_id).await?;
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        USER_CONNECTIONS_UPDATE,
        GatewayEvent::payload(&UserConnectionsUpdate {
            connections: list.clone(),
        }),
    ));
    Ok(list)
}

pub async fn providers_list(
    State(state): State<AppState>,
    _user: AuthUser,
) -> Json<Vec<ConnectionProviderInfo>> {
    Json(state.connections.providers())
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<UserConnection>>> {
    Ok(Json(own_view(&state, user.id).await?))
}

pub async fn authorize(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target): Path<String>,
) -> AppResult<Json<AuthorizeConnectionResponse>> {
    let provider = ConnectionProvider::parse(&target)
        .filter(|provider| provider.method() != ProviderMethod::Domain)
        .ok_or(AppError::NotFound)?;
    if !state.connections.available(provider) {
        return Err(AppError::Unavailable);
    }
    state.throttle(
        &format!("connections-authorize:{}", user.id),
        AUTHORIZE_LIMIT,
        AUTHORIZE_WINDOW,
    )?;
    let at = now();
    let ticket = random_token();
    let expires_at = at + OAUTH_TICKET_TTL_SECS;
    if !connections::open_flow(
        &state.db.pool,
        user.id,
        provider,
        &digest(&ticket),
        expires_at,
        at,
    )
    .await?
    {
        return Err(AppError::TooManyRequests);
    }
    let url = state
        .connections
        .start_url(provider, &ticket)
        .ok_or(AppError::Unavailable)?;
    Ok(Json(AuthorizeConnectionResponse { url, expires_at }))
}

fn query_pairs(request: &Request) -> Option<Vec<(String, String)>> {
    let raw = request.uri().query().unwrap_or_default();
    if raw.len() > QUERY_MAX_CHARS {
        return None;
    }
    let url = Url::parse(&format!("http://callback.rcord/?{raw}")).ok()?;
    Some(url.query_pairs().into_owned().collect())
}

fn single<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    let mut found = pairs.iter().filter(|(key, _)| key == name);
    let first = found.next()?;
    found.next().is_none().then_some(first.1.as_str())
}

fn page_provider(raw: &str) -> Option<ConnectionProvider> {
    ConnectionProvider::parse(raw).filter(|provider| provider.method() != ProviderMethod::Domain)
}

fn label_of(raw: &str) -> &'static str {
    ConnectionProvider::parse(raw).map_or("ce service", ConnectionProvider::label)
}

pub async fn start_page(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    request: Request,
) -> Response {
    let label = label_of(&raw);
    if !connection_page_admitted(&state, &request) {
        return page::respond(Outcome::TooManyRequests, label, None, None);
    }
    let Some(provider) = page_provider(&raw) else {
        return page::respond(Outcome::Invalid, label, None, None);
    };
    let service = &state.connections;
    if !service.available(provider) {
        return page::respond(Outcome::Unavailable, label, None, None);
    }
    let Some(ticket) = query_pairs(&request)
        .as_deref()
        .and_then(|pairs| single(pairs, "ticket").map(str::to_string))
        .filter(|ticket| is_verification_token(ticket))
    else {
        return page::respond(Outcome::Invalid, label, None, None);
    };
    let at = now();
    let nonce = random_token();
    let binding = random_token();
    let expires_at = at + OAUTH_STATE_TTL_SECS;
    let started = connections::start_flow(
        &state.db.pool,
        provider,
        &digest(&ticket),
        &digest(&nonce),
        &digest(&binding),
        expires_at,
        at,
    )
    .await;
    let user_id = match started {
        Ok(Some(user_id)) => user_id,
        Ok(None) => return page::respond(Outcome::Expired, label, None, None),
        Err(error) => {
            warn!(%error, "connection flow could not start");
            return page::respond(Outcome::ProviderFailed, label, None, None);
        }
    };
    let signed = service.signed_state(&nonce, user_id, provider, expires_at);
    let target = match provider.method() {
        ProviderMethod::Openid => steam::login_url(service, &signed),
        _ => providers::authorize_url(service, provider, &signed, &service.pkce_verifier(&nonce)),
    };
    let Some(target) = target.and_then(|url| HeaderValue::from_str(&url).ok()) else {
        return page::respond(Outcome::Unavailable, label, None, None);
    };
    let mut response = StatusCode::FOUND.into_response();
    let headers = response.headers_mut();
    headers.insert(LOCATION, target);
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    if let Ok(cookie) =
        HeaderValue::from_str(&service.binding_cookie(provider, &binding, OAUTH_STATE_TTL_SECS))
    {
        headers.append(SET_COOKIE, cookie);
    }
    response
}

fn failure_outcome(failure: Failure) -> Outcome {
    match failure {
        Failure::Unconfigured => Outcome::Unavailable,
        Failure::Refused | Failure::Unreachable | Failure::Malformed => Outcome::ProviderFailed,
    }
}

struct Linked {
    identity: Identity,
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_at: Option<i64>,
}

async fn linked_identity(
    state: &AppState,
    provider: ConnectionProvider,
    pairs: &[(String, String)],
    state_param: &str,
    nonce: &str,
    at: i64,
) -> Result<Linked, Outcome> {
    if provider.method() == ProviderMethod::Openid {
        if single(pairs, "openid.mode") == Some("cancel") {
            return Err(Outcome::Cancelled);
        }
        let expected =
            steam::return_to(&state.connections, state_param).ok_or(Outcome::Unavailable)?;
        let steam_id = steam::verify(state, pairs, &expected)
            .await
            .map_err(failure_outcome)?;
        let identity = steam::identity(state, &steam_id)
            .await
            .map_err(failure_outcome)?;
        return Ok(Linked {
            identity,
            access_token: None,
            refresh_token: None,
            expires_at: None,
        });
    }
    if single(pairs, "error").is_some() {
        return Err(Outcome::Cancelled);
    }
    let code = single(pairs, "code")
        .filter(|code| !code.is_empty() && code.len() <= CODE_MAX_CHARS)
        .ok_or(Outcome::Invalid)?;
    let verifier = state.connections.pkce_verifier(nonce);
    let grant = providers::exchange(state, provider, code, &verifier, at)
        .await
        .map_err(failure_outcome)?;
    let identity = providers::identity(state, provider, &grant.access_token)
        .await
        .map_err(failure_outcome)?;
    Ok(Linked {
        identity,
        access_token: Some(grant.access_token),
        refresh_token: grant.refresh_token,
        expires_at: grant.expires_at,
    })
}

async fn complete(
    state: &AppState,
    provider: ConnectionProvider,
    pairs: Option<Vec<(String, String)>>,
    binding: Option<String>,
) -> Result<(String, String), Outcome> {
    let pairs = pairs.ok_or(Outcome::Invalid)?;
    let state_param = single(&pairs, "state").ok_or(Outcome::Invalid)?;
    let (nonce, signature) = state_param.split_once('.').ok_or(Outcome::Invalid)?;
    if nonce.len() != NONCE_CHARS || signature.len() != NONCE_CHARS {
        return Err(Outcome::Invalid);
    }
    let service = &state.connections;
    let flow = connections::take_flow(&state.db.pool, &digest(nonce))
        .await
        .map_err(|_| Outcome::ProviderFailed)?
        .ok_or(Outcome::Expired)?;
    if flow.provider != provider
        || !service.state_matches(
            nonce,
            signature,
            flow.user_id,
            flow.provider,
            flow.expires_at,
        )
    {
        return Err(Outcome::Invalid);
    }
    let at = now();
    if flow.expires_at < at {
        return Err(Outcome::Expired);
    }
    let bound = match (flow.binding_hash.as_deref(), binding.as_deref()) {
        (Some(stored), Some(presented)) => same_digest(stored, presented),
        _ => false,
    };
    if !bound {
        return Err(Outcome::OtherBrowser);
    }
    let account = connections::holder(&state.db.pool, flow.user_id)
        .await
        .map_err(|_| Outcome::ProviderFailed)?
        .ok_or(Outcome::AccountGone)?;
    if !service.available(provider) {
        return Err(Outcome::Unavailable);
    }
    let linked = linked_identity(state, provider, &pairs, state_param, nonce, at).await?;
    let identity = linked.identity;
    let aad = token_aad(flow.user_id, provider, &identity.external_id);
    let seal = |token: Option<&str>| -> Result<Option<String>, Outcome> {
        token
            .map(|token| service.seal(&aad, token).map_err(|_| Outcome::Unavailable))
            .transpose()
    };
    let access = seal(linked.access_token.as_deref())?;
    let refresh = seal(linked.refresh_token.as_deref())?;
    let id = state.next_id().await;
    let saved = connections::save(
        &state.db.pool,
        NewConnection {
            id,
            user_id: flow.user_id,
            provider,
            external_id: &identity.external_id,
            name: &identity.name,
            profile_url: identity.profile_url.as_deref(),
            metadata: &identity.metadata,
            tokens: Tokens {
                access_token: access.as_deref(),
                refresh_token: refresh.as_deref(),
                expires_at: linked.expires_at,
            },
            now: at,
        },
    )
    .await
    .map_err(|_| Outcome::ProviderFailed)?;
    if saved == Saved::Full {
        return Err(Outcome::Full);
    }
    if announce(state, flow.user_id).await.is_err() {
        warn!("the new connection could not be announced");
    }
    info!(provider = provider.as_str(), "account connection verified");
    Ok((identity.name, account))
}

pub async fn callback_page(
    State(state): State<AppState>,
    Path(raw): Path<String>,
    request: Request,
) -> Response {
    let label = label_of(&raw);
    if !connection_page_admitted(&state, &request) {
        return page::respond(Outcome::TooManyRequests, label, None, None);
    }
    let Some(provider) = page_provider(&raw) else {
        return page::respond(Outcome::Invalid, label, None, None);
    };
    let cleared = Some(state.connections.binding_cookie(provider, "", 0));
    let pairs = query_pairs(&request);
    let binding = cookie_value(request.headers(), &ConnectionService::cookie_name(provider));
    drop(request);
    match complete(&state, provider, pairs, binding).await {
        Ok((name, account)) => page::respond(
            Outcome::Linked,
            label,
            Some((name.as_str(), account.as_str())),
            cleared,
        ),
        Err(outcome) => page::respond(outcome, label, None, cleared),
    }
}

fn domain_of(raw: &str) -> AppResult<String> {
    validated_domain(raw).map_err(|message| refused(DOMAIN_INVALID_CODE, message))
}

pub async fn domain_challenge(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<DomainChallengeRequest>,
) -> AppResult<Json<DomainChallenge>> {
    let domain = domain_of(&body.domain)?;
    if !state.connections.available(ConnectionProvider::Domain) {
        return Err(AppError::Unavailable);
    }
    state.throttle(
        &format!("connections-challenge:{}", user.id),
        CHALLENGE_LIMIT,
        CHALLENGE_WINDOW,
    )?;
    let at = now();
    let (token, expires_at) = connections::challenge(
        &state.db.pool,
        user.id,
        &domain,
        &random_token(),
        at + DOMAIN_CHALLENGE_TTL_SECS,
        at,
    )
    .await?
    .ok_or(AppError::TooManyRequests)?;
    Ok(Json(DomainChallenge {
        record_name: domain_record_name(&domain),
        record_value: domain_record_value(&token),
        well_known_url: domain_well_known_url(&domain),
        domain,
        token,
        expires_at,
    }))
}

fn domain_failure(failure: domain::DomainFailure) -> AppError {
    match failure {
        domain::DomainFailure::NotFound => refused(DOMAIN_UNVERIFIED_CODE, DOMAIN_UNVERIFIED),
        domain::DomainFailure::Refused => refused(DOMAIN_REFUSED_CODE, DOMAIN_REFUSED),
        domain::DomainFailure::Unreachable => refused(
            DOMAIN_UNVERIFIED_CODE,
            "the domain could not be reached in time to read the verification record",
        ),
    }
}

pub async fn domain_verify(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<DomainVerifyRequest>,
) -> AppResult<(StatusCode, Json<UserConnection>)> {
    let domain = domain_of(&body.domain)?;
    if !state.connections.available(ConnectionProvider::Domain) {
        return Err(AppError::Unavailable);
    }
    state.throttle(
        &format!("connections-verify:{}", user.id),
        VERIFY_LIMIT,
        VERIFY_WINDOW,
    )?;
    let at = now();
    let token = connections::challenge_of(&state.db.pool, user.id, &domain, at)
        .await?
        .ok_or_else(|| refused(DOMAIN_CHALLENGE_MISSING_CODE, DOMAIN_CHALLENGE_MISSING))?;
    domain::verify(&state.connections, &domain, &token, body.method)
        .await
        .map_err(domain_failure)?;
    let metadata = ConnectionMetadata {
        verified_at: Some(at),
        ..ConnectionMetadata::default()
    };
    let profile_url = ConnectionProvider::Domain.profile_url(&domain, &domain);
    let saved = connections::save(
        &state.db.pool,
        NewConnection {
            id: state.next_id().await,
            user_id: user.id,
            provider: ConnectionProvider::Domain,
            external_id: &domain,
            name: &domain,
            profile_url: profile_url.as_deref(),
            metadata: &metadata,
            tokens: Tokens {
                access_token: None,
                refresh_token: None,
                expires_at: None,
            },
            now: at,
        },
    )
    .await?;
    let id = match saved {
        Saved::Created(id) | Saved::Updated(id) => id,
        Saved::Full => return Err(refused(CONNECTIONS_LIMIT_CODE, CONNECTIONS_LIMIT)),
    };
    connections::keep_challenge(&state.db.pool, user.id, &domain).await?;
    announce(&state, user.id).await?;
    let connection = connections::get(&state.db.pool, user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((
        StatusCode::CREATED,
        Json(presented(&state.connections, connection.connection)),
    ))
}

async fn stored_connection(
    state: &AppState,
    user_id: UserId,
    target: &str,
) -> AppResult<StoredConnection> {
    connections::get(&state.db.pool, user_id, connection_id(target)?)
        .await?
        .ok_or(AppError::NotFound)
}

fn provider_failure(failure: Failure) -> AppError {
    match failure {
        Failure::Refused | Failure::Malformed => {
            refused(CONNECTION_REVOKED_CODE, CONNECTION_REVOKED)
        }
        Failure::Unreachable | Failure::Unconfigured => AppError::Unavailable,
    }
}

async fn fresh_identity(
    state: &AppState,
    stored: &StoredConnection,
    at: i64,
) -> AppResult<(String, Option<String>, ConnectionMetadata)> {
    let connection = &stored.connection;
    match connection.provider.method() {
        ProviderMethod::Domain => {
            let token = connections::challenge_of(
                &state.db.pool,
                stored.user_id,
                &connection.external_id,
                at,
            )
            .await?
            .ok_or_else(|| refused(DOMAIN_CHALLENGE_MISSING_CODE, DOMAIN_CHALLENGE_MISSING))?;
            domain::verify(
                &state.connections,
                &connection.external_id,
                &token,
                DomainMethod::Any,
            )
            .await
            .map_err(domain_failure)?;
            Ok((
                connection.name.clone(),
                connection.profile_url.clone(),
                ConnectionMetadata {
                    verified_at: Some(at),
                    ..ConnectionMetadata::default()
                },
            ))
        }
        ProviderMethod::Openid => {
            let identity = steam::identity(state, &connection.external_id)
                .await
                .map_err(provider_failure)?;
            Ok((identity.name, identity.profile_url, identity.metadata))
        }
        ProviderMethod::Oauth2 => {
            let token = activity::access_token(state, stored, at)
                .await
                .map_err(provider_failure)?;
            let identity = providers::identity(state, connection.provider, &token)
                .await
                .map_err(provider_failure)?;
            if identity.external_id != connection.external_id {
                return Err(refused(CONNECTION_REVOKED_CODE, CONNECTION_REVOKED));
            }
            Ok((identity.name, identity.profile_url, identity.metadata))
        }
    }
}

pub async fn refresh(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target): Path<String>,
) -> AppResult<Json<UserConnection>> {
    let stored = stored_connection(&state, user.id, &target).await?;
    if !state.connections.available(stored.connection.provider) {
        return Err(AppError::Unavailable);
    }
    state.throttle(
        &format!("connections-refresh:{}", user.id),
        REFRESH_LIMIT,
        REFRESH_WINDOW,
    )?;
    let at = now();
    let (name, profile_url, metadata) = fresh_identity(&state, &stored, at).await?;
    connections::refreshed(
        &state.db.pool,
        user.id,
        stored.connection.id,
        &name,
        profile_url.as_deref(),
        &metadata,
        at,
    )
    .await?;
    announce(&state, user.id).await?;
    let updated = connections::get(&state.db.pool, user.id, stored.connection.id)
        .await?
        .ok_or(AppError::NotFound)?;
    if updated.connection.show_activity {
        activity::refresh_user(&state, &updated, at).await;
    }
    Ok(Json(presented(&state.connections, updated.connection)))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target): Path<String>,
    Json(body): Json<UpdateConnectionRequest>,
) -> AppResult<Json<UserConnection>> {
    if body.is_empty() {
        return Err(AppError::BadRequest(
            "give show_on_profile, show_metadata or show_activity".into(),
        ));
    }
    let stored = stored_connection(&state, user.id, &target).await?;
    if body.show_activity == Some(true) && !stored.connection.provider.activity() {
        return Err(AppError::BadRequest(
            "only a Spotify connection can be shown as an activity".into(),
        ));
    }
    if body.show_activity == Some(true) && !state.connections.available(ConnectionProvider::Spotify)
    {
        return Err(AppError::Unavailable);
    }
    state.throttle(
        &format!("connections-update:{}", user.id),
        UPDATE_LIMIT,
        UPDATE_WINDOW,
    )?;
    let updated =
        connections::update_preferences(&state.db.pool, user.id, stored.connection.id, &body)
            .await?
            .ok_or(AppError::NotFound)?;
    if stored.connection.provider.activity() && body.show_activity.is_some() {
        if updated.show_activity {
            if let Some(fresh) =
                connections::get(&state.db.pool, user.id, stored.connection.id).await?
            {
                activity::refresh_user(&state, &fresh, now()).await;
            }
        } else {
            activity::show(&state, user.id, None).await;
        }
    }
    announce(&state, user.id).await?;
    Ok(Json(presented(&state.connections, updated)))
}

pub async fn remove(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target): Path<String>,
) -> AppResult<StatusCode> {
    let id = connection_id(&target)?;
    state.throttle(
        &format!("connections-update:{}", user.id),
        UPDATE_LIMIT,
        UPDATE_WINDOW,
    )?;
    let removed = connections::remove(&state.db.pool, user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    match removed.connection.provider {
        ConnectionProvider::Spotify if removed.connection.show_activity => {
            activity::show(&state, user.id, None).await;
        }
        ConnectionProvider::Domain => {
            connections::drop_challenge(&state.db.pool, user.id, &removed.connection.external_id)
                .await?;
        }
        _ => {}
    }
    announce(&state, user.id).await?;
    Ok(StatusCode::NO_CONTENT)
}
