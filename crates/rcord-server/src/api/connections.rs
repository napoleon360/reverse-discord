use crate::auth::AuthUser;
use crate::connections::link::{self, Linked, Persisted, FLOW_DPOP_PURPOSE};
use crate::connections::page::{self, Outcome};
use crate::connections::providers::{self, Failure};
use crate::connections::{
    activity, atproto, claim_code, cookie_value, digest, domain, flow_aad, random_token,
    same_digest, steam, ConnectionService,
};
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::middleware::rate_limit::connection_page_admitted;
use crate::state::AppState;
use axum::extract::{Path, Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE, SET_COOKIE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use rcord_db::repos::connections::{self, NewFlow, StoredConnection};
use rcord_proto::connections::{
    account_hint, claim_code_display, claim_code_text, domain_record_name, domain_record_value,
    domain_well_known_url, validated_domain, AuthorizeConnectionRequest,
    AuthorizeConnectionResponse, CompleteConnectionRequest, ConnectionMetadata, ConnectionProvider,
    ConnectionProviderInfo, DomainChallenge, DomainChallengeRequest, DomainMethod,
    DomainVerifyRequest, ProviderMethod, UpdateConnectionRequest, UserConnection,
    UserConnectionsUpdate, CLAIM_INVALID, CLAIM_INVALID_CODE, CONNECTIONS_LIMIT,
    CONNECTIONS_LIMIT_CODE, CONNECTION_REVOKED, CONNECTION_REVOKED_CODE, DOMAIN_CHALLENGE_MISSING,
    DOMAIN_CHALLENGE_MISSING_CODE, DOMAIN_CHALLENGE_TTL_SECS, DOMAIN_INVALID_CODE, DOMAIN_REFUSED,
    DOMAIN_REFUSED_CODE, DOMAIN_UNVERIFIED, DOMAIN_UNVERIFIED_CODE, HANDLE_INVALID_CODE,
    OAUTH_CLAIM_TTL_SECS, OAUTH_STATE_TTL_SECS, USER_CONNECTIONS_UPDATE,
};
use rcord_proto::ids::{ConnectionId, Snowflake, UserId};
use rcord_proto::ProtoError;
use reqwest::Url;
use std::time::Duration;
use tracing::{info, warn};

const AUTHORIZE_LIMIT: u32 = 10;
const AUTHORIZE_WINDOW: Duration = Duration::from_secs(600);
const COMPLETE_LIMIT: u32 = 10;
const COMPLETE_WINDOW: Duration = Duration::from_secs(600);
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
const REVOKE_BUDGET: Duration = Duration::from_secs(5);

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/connections/providers", get(providers_list))
        .route("/users/@me/connections", get(list))
        .route("/users/@me/connections/complete", post(complete))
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

fn atproto_refusal(failure: atproto::AtFailure) -> AppError {
    match failure {
        atproto::AtFailure::Unresolved => refused(
            rcord_proto::connections::HANDLE_UNRESOLVED_CODE,
            rcord_proto::connections::HANDLE_UNRESOLVED,
        ),
        atproto::AtFailure::Unconfigured => AppError::Unavailable,
    }
}

pub async fn authorize(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target): Path<String>,
    Json(body): Json<AuthorizeConnectionRequest>,
) -> AppResult<Response> {
    let provider = ConnectionProvider::parse(&target)
        .filter(|provider| provider.method() != ProviderMethod::Domain)
        .ok_or(AppError::NotFound)?;
    let hint = match (provider.method(), body.handle.as_deref()) {
        (ProviderMethod::Atproto, Some(raw)) => {
            Some(account_hint(raw).map_err(|message| refused(HANDLE_INVALID_CODE, message))?)
        }
        (ProviderMethod::Atproto, None) => {
            return Err(refused(
                HANDLE_INVALID_CODE,
                rcord_proto::connections::HANDLE_INVALID,
            ))
        }
        (_, Some(_)) => {
            return Err(AppError::BadRequest(
                "only a Bluesky connection takes a handle".into(),
            ))
        }
        (_, None) => None,
    };
    let service = &state.connections;
    if !service.available(provider) {
        return Err(AppError::Unavailable);
    }
    state.throttle(
        &format!("connections-authorize:{}", user.id),
        AUTHORIZE_LIMIT,
        AUTHORIZE_WINDOW,
    )?;
    let at = now();
    let nonce = random_token();
    let binding = random_token();
    let expires_at = at + OAUTH_STATE_TTL_SECS;
    let signed = service.signed_state(&nonce, user.id, provider, expires_at);
    let verifier = service.pkce_verifier(&nonce);
    let (url, dpop_key, session) = match (provider.method(), hint) {
        (ProviderMethod::Atproto, Some(hint)) => {
            let started = atproto::begin(&state, &hint, &signed, &verifier)
                .await
                .map_err(atproto_refusal)?;
            let sealed = service
                .seal(
                    &flow_aad(user.id, provider, FLOW_DPOP_PURPOSE),
                    &started.dpop_key,
                )
                .map_err(|_| AppError::Unavailable)?;
            (started.url, Some(sealed), Some(started.session))
        }
        (ProviderMethod::Openid, _) => (
            steam::login_url(service, &signed).ok_or(AppError::Unavailable)?,
            None,
            None,
        ),
        _ => (
            providers::authorize_url(service, provider, &signed, &verifier)
                .ok_or(AppError::Unavailable)?,
            None,
            None,
        ),
    };
    let binding_hash = digest(&binding);
    if !connections::open_flow(
        &state.db.pool,
        NewFlow {
            user_id: user.id,
            provider,
            state_hash: &digest(&nonce),
            binding_hash: (!body.desktop).then_some(&binding_hash[..]),
            desktop: body.desktop,
            dpop_key: dpop_key.as_deref(),
            session: session.as_deref(),
            expires_at,
            now: at,
        },
    )
    .await?
    {
        return Err(AppError::TooManyRequests);
    }
    let mut response = Json(AuthorizeConnectionResponse {
        url,
        expires_at,
        code_required: body.desktop,
    })
    .into_response();
    let headers = response.headers_mut();
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if !body.desktop {
        if let Ok(cookie) =
            HeaderValue::from_str(&service.binding_cookie(provider, &binding, OAUTH_STATE_TTL_SECS))
        {
            headers.append(SET_COOKIE, cookie);
        }
    }
    Ok(response)
}

fn query_pairs(request: &Request) -> Option<Vec<(String, String)>> {
    let raw = request.uri().query().unwrap_or_default();
    if raw.len() > QUERY_MAX_CHARS {
        return None;
    }
    let url = Url::parse(&format!("http://callback.rcord/?{raw}")).ok()?;
    Some(url.query_pairs().into_owned().collect())
}

pub fn single<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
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

fn failure_outcome(failure: Failure) -> Outcome {
    match failure {
        Failure::Unconfigured => Outcome::Unavailable,
        Failure::NoAccount => Outcome::NoAccount,
        Failure::Refused | Failure::Unreachable | Failure::Malformed => Outcome::ProviderFailed,
    }
}

struct FlowContext<'a> {
    user_id: UserId,
    provider: ConnectionProvider,
    state_param: &'a str,
    nonce: &'a str,
    dpop_key: Option<String>,
    session: Option<String>,
    at: i64,
}

async fn linked_identity(
    state: &AppState,
    pairs: &[(String, String)],
    flow: FlowContext<'_>,
) -> Result<Linked, Outcome> {
    let provider = flow.provider;
    match provider.method() {
        ProviderMethod::Openid => {
            if single(pairs, "openid.mode") == Some("cancel") {
                return Err(Outcome::Cancelled);
            }
            let expected = steam::return_to(&state.connections, flow.state_param)
                .ok_or(Outcome::Unavailable)?;
            let steam_id = steam::verify(state, pairs, &expected)
                .await
                .map_err(failure_outcome)?;
            let identity = steam::identity(state, &steam_id)
                .await
                .map_err(failure_outcome)?;
            return Ok(Linked::of(identity));
        }
        ProviderMethod::Domain => return Err(Outcome::Invalid),
        ProviderMethod::Oauth2 | ProviderMethod::Atproto => {}
    }
    if single(pairs, "error").is_some() {
        return Err(Outcome::Cancelled);
    }
    let code = single(pairs, "code")
        .filter(|code| !code.is_empty() && code.len() <= CODE_MAX_CHARS)
        .ok_or(Outcome::Invalid)?;
    let verifier = state.connections.pkce_verifier(flow.nonce);
    if provider.method() == ProviderMethod::Atproto {
        let sealed = flow.dpop_key.as_deref().ok_or(Outcome::Invalid)?;
        let key = state
            .connections
            .open(&flow_aad(flow.user_id, provider, FLOW_DPOP_PURPOSE), sealed)
            .ok_or(Outcome::Invalid)?;
        let session = flow.session.as_deref().ok_or(Outcome::Invalid)?;
        return atproto::finish(
            state,
            atproto::Callback {
                code,
                issuer: single(pairs, "iss"),
                verifier: &verifier,
                dpop_key: &key,
                session,
                now: flow.at,
            },
        )
        .await
        .map_err(failure_outcome);
    }
    let grant = providers::exchange(state, provider, code, &verifier, flow.at)
        .await
        .map_err(failure_outcome)?;
    let identity = providers::identity(state, provider, &grant.access_token)
        .await
        .map_err(failure_outcome)?;
    let mut linked = Linked::of(identity);
    linked.access_token = Some(grant.access_token);
    linked.refresh_token = grant.refresh_token;
    linked.expires_at = grant.expires_at;
    Ok(linked)
}

enum Finished {
    Linked {
        name: String,
        account: String,
    },
    Claim {
        name: String,
        account: String,
        code: String,
    },
}

async fn save_linked(
    state: &AppState,
    user_id: UserId,
    provider: ConnectionProvider,
    linked: &Linked,
    at: i64,
) -> Result<(), Outcome> {
    match link::persist(state, user_id, provider, linked, at).await {
        Ok(Persisted::Saved(_)) => {}
        Ok(Persisted::Full) => return Err(Outcome::Full),
        Err(error) => {
            warn!(%error, provider = provider.as_str(), "the connection could not be stored");
            return Err(Outcome::ProviderFailed);
        }
    }
    if announce(state, user_id).await.is_err() {
        warn!("the new connection could not be announced");
    }
    info!(provider = provider.as_str(), "account connection verified");
    Ok(())
}

async fn finish_flow(
    state: &AppState,
    provider: ConnectionProvider,
    pairs: Option<Vec<(String, String)>>,
    binding: Option<String>,
) -> Result<Finished, Outcome> {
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
    if !flow.desktop {
        let bound = match (flow.binding_hash.as_deref(), binding.as_deref()) {
            (Some(stored), Some(presented)) => same_digest(stored, presented),
            _ => false,
        };
        if !bound {
            return Err(Outcome::OtherBrowser);
        }
    }
    let account = connections::holder(&state.db.pool, flow.user_id)
        .await
        .map_err(|_| Outcome::ProviderFailed)?
        .ok_or(Outcome::AccountGone)?;
    if !service.available(provider) {
        return Err(Outcome::Unavailable);
    }
    let linked = linked_identity(
        state,
        &pairs,
        FlowContext {
            user_id: flow.user_id,
            provider,
            state_param,
            nonce,
            dpop_key: flow.dpop_key,
            session: flow.session,
            at,
        },
    )
    .await?;
    let name = linked.name.clone();
    if flow.desktop {
        let code = claim_code();
        let pending = link::seal_pending(service, flow.user_id, provider, &linked)
            .map_err(|_| Outcome::Unavailable)?;
        connections::hold_claim(
            &state.db.pool,
            flow.user_id,
            provider,
            &digest(&code),
            &pending,
            at + OAUTH_CLAIM_TTL_SECS,
            at,
        )
        .await
        .map_err(|_| Outcome::ProviderFailed)?;
        return Ok(Finished::Claim {
            name,
            account,
            code: claim_code_display(&code),
        });
    }
    save_linked(state, flow.user_id, provider, &linked, at).await?;
    Ok(Finished::Linked { name, account })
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
    match finish_flow(&state, provider, pairs, binding).await {
        Ok(Finished::Linked { name, account }) => page::respond(
            Outcome::Linked,
            label,
            Some((name.as_str(), account.as_str())),
            cleared,
        ),
        Ok(Finished::Claim {
            name,
            account,
            code,
        }) => page::respond_claim(label, &name, &account, &code, cleared),
        Err(outcome) => page::respond(outcome, label, None, cleared),
    }
}

pub async fn client_metadata(State(state): State<AppState>) -> Response {
    match atproto::client_metadata(&state.connections) {
        Some(document) => {
            let mut response = Json(document).into_response();
            let headers = response.headers_mut();
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
            headers.insert(
                CACHE_CONTROL,
                HeaderValue::from_static("public, max-age=300"),
            );
            response
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

pub async fn complete(
    State(state): State<AppState>,
    user: AuthUser,
    Json(body): Json<CompleteConnectionRequest>,
) -> AppResult<(StatusCode, Json<UserConnection>)> {
    state.throttle(
        &format!("connections-complete:{}", user.id),
        COMPLETE_LIMIT,
        COMPLETE_WINDOW,
    )?;
    let invalid = || refused(CLAIM_INVALID_CODE, CLAIM_INVALID);
    let code = claim_code_text(&body.code).ok_or_else(invalid)?;
    let claim = connections::take_claim(&state.db.pool, &digest(&code))
        .await?
        .ok_or_else(invalid)?;
    let at = now();
    if claim.user_id != user.id || claim.expires_at < at {
        if claim.user_id != user.id {
            warn!(
                provider = claim.provider.as_str(),
                "a completion code was presented by another account and burned"
            );
        }
        return Err(invalid());
    }
    let linked = link::open_pending(&state.connections, user.id, claim.provider, &claim.pending)
        .ok_or_else(invalid)?;
    let id = match link::persist(&state, user.id, claim.provider, &linked, at)
        .await
        .map_err(|_| AppError::Unavailable)?
    {
        Persisted::Saved(id) => id,
        Persisted::Full => return Err(refused(CONNECTIONS_LIMIT_CODE, CONNECTIONS_LIMIT)),
    };
    announce(&state, user.id).await?;
    info!(
        provider = claim.provider.as_str(),
        "account connection verified by completion code"
    );
    let connection = connections::get(&state.db.pool, user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok((
        StatusCode::CREATED,
        Json(presented(&state.connections, connection.connection)),
    ))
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
        domain::DomainFailure::Refused | domain::DomainFailure::Unreachable => {
            refused(DOMAIN_REFUSED_CODE, DOMAIN_REFUSED)
        }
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
    let linked = Linked {
        external_id: domain.clone(),
        name: domain.clone(),
        profile_url: ConnectionProvider::Domain.profile_url(&domain, &domain),
        metadata: ConnectionMetadata {
            verified_at: Some(at),
            ..ConnectionMetadata::default()
        },
        access_token: None,
        refresh_token: None,
        expires_at: None,
        dpop_key: None,
        session: None,
    };
    let id = match link::persist(&state, user.id, ConnectionProvider::Domain, &linked, at)
        .await
        .map_err(|_| AppError::Unavailable)?
    {
        Persisted::Saved(id) => id,
        Persisted::Full => return Err(refused(CONNECTIONS_LIMIT_CODE, CONNECTIONS_LIMIT)),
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
        Failure::Refused | Failure::Malformed | Failure::NoAccount => {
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
        ProviderMethod::Atproto => {
            let identity = atproto::current_identity(state, &connection.external_id)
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

async fn revoke_quietly(state: &AppState, stored: &StoredConnection) {
    let provider = stored.connection.provider;
    if !provider.stores_tokens() {
        return;
    }
    let session = connections::session_of(&state.db.pool, stored.user_id, stored.connection.id)
        .await
        .unwrap_or_default();
    let work = async {
        if provider.method() == ProviderMethod::Atproto {
            atproto::revoke(state, stored, &session).await
        } else {
            providers::revoke(state, stored).await
        }
    };
    match tokio::time::timeout(REVOKE_BUDGET, work).await {
        Ok(true) => info!(
            provider = provider.as_str(),
            "provider authorization revoked"
        ),
        Ok(false) => info!(
            provider = provider.as_str(),
            "provider authorization not revoked (no endpoint or refused)"
        ),
        Err(_) => warn!(
            provider = provider.as_str(),
            "provider revocation timed out; the connection is removed anyway"
        ),
    }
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
    let stored = connections::get(&state.db.pool, user.id, id)
        .await?
        .ok_or(AppError::NotFound)?;
    revoke_quietly(&state, &stored).await;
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
