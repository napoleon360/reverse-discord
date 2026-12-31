use super::applications::{install_for, owned, personal_preview, throttle_changes, Accord};
use super::guide::settings_changed;
use super::personal_apps::{install_for_self, install_refused};
use crate::auth::code::{code_digest, OneTimeCode};
use crate::auth::oauth::{
    challenge_of, family_of, fresh_client_secret, never_stored, FreshTokens, OauthCaller,
    OauthError,
};
use crate::auth::AuthUser;
use crate::error::{AppError, AppResult};
use crate::gateway::dispatcher::GatewayEvent;
use crate::middleware::client_ip::{rate_network, ClientIp};
use crate::state::AppState;
use axum::extract::{Extension, Form, FromRequest, Path, Request, State};
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, HOST};
use axum::http::{HeaderMap, HeaderValue};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use rcord_db::repos::oauth::{
    self, Agreed, Agreement, Client, CodeExchange, Exchanged, Issued, Renewal, Saved,
};
use rcord_db::repos::{guilds, roles, safety, sessions, user_apps, users};
use rcord_proto::ids::{ApplicationId, GuildId, Snowflake, UserId};
use rcord_proto::oauth::{
    is_local_address, redirect_matches, valid_code_challenge, valid_code_verifier, valid_state,
    AppOauthSettings, AuthorizationDecision, AuthorizationFault, AuthorizationOutcome,
    AuthorizationPreview, AuthorizationQuery, AuthorizedApp, AuthorizedReturn, OauthGuild,
    OauthMember, OauthScope, OauthScopes, OauthSecretReset, OauthTokens, OauthUser,
    ResetOauthSecretRequest, ShownApplication, UpdateAppOauthRequest, OAUTH_ACCESS_TTL_SECS,
    OAUTH_ACCOUNT_CHANGED, OAUTH_ACCOUNT_CHANGED_CODE, OAUTH_AUTHORIZATIONS_UPDATE,
    OAUTH_GRANTS_FULL, OAUTH_GRANTS_FULL_CODE, OAUTH_REDIRECTS_MAX, OAUTH_REDIRECT_MAX_CHARS,
    OAUTH_REDIRECT_REFUSED, OAUTH_REDIRECT_REFUSED_CODE,
};
use rcord_proto::personal_apps::InstallForSelfRequest;
use rcord_proto::voice::constant_time_eq;
use rcord_proto::ProtoError;
use reqwest::Url;
use std::collections::HashMap;
use std::time::Duration;

pub const METADATA_ROUTE: &str = "/.well-known/oauth-authorization-server";
pub const AUTHORIZE_PAGE: &str = "/oauth2/authorize";
const API_PREFIX: &str = "/api/v1";
const TOKEN_ROUTE: &str = "/oauth2/token";
const REVOKE_ROUTE: &str = "/oauth2/token/revoke";
const DECISION_LIMIT: u32 = 30;
const READ_LIMIT: u32 = 60;
const MINUTE: Duration = Duration::from_secs(60);
const FAILURE_BURST: f64 = 30.0;
const FAILURE_REFILL_PER_SEC: f64 = 0.1;
const FORM_FIELDS_MAX: usize = 16;

type OauthResult<T> = Result<T, OauthError>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/oauth2/token", post(token))
        .route("/oauth2/token/revoke", post(revoke_token))
        .route("/oauth2/users/@me", get(me))
        .route("/oauth2/users/@me/guilds", get(my_guilds))
        .route("/oauth2/users/@me/guilds/{guild_id}/member", get(my_member))
        .route("/oauth2/authorize/preview", post(preview))
        .route("/oauth2/authorize", post(decide))
        .route("/oauth2/authorizations", get(authorizations))
        .route(
            "/oauth2/authorizations/{application_id}",
            delete(revoke_authorization),
        )
        .route(
            "/applications/{application_id}/oauth2",
            get(settings).put(save_settings),
        )
        .route(
            "/applications/{application_id}/oauth2/reset-secret",
            post(reset_secret),
        )
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub fn issuer(state: &AppState, headers: &HeaderMap) -> String {
    if let Some(url) = state.connections.public_url() {
        return url.to_string();
    }
    if let Some(origin) = state
        .webauthn
        .origin()
        .filter(|origin| origin.starts_with("https://"))
    {
        return origin.to_string();
    }
    headers
        .get(HOST)
        .and_then(|host| host.to_str().ok())
        .and_then(|host| Url::parse(&format!("http://{host}")).ok())
        .map(|url| url.origin().ascii_serialization())
        .unwrap_or_else(|| "http://localhost".to_string())
}

pub async fn metadata(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let issuer = issuer(&state, &headers);
    let scopes: Vec<&str> = OauthScope::ALL
        .into_iter()
        .map(OauthScope::as_str)
        .collect();
    let mut response = Json(serde_json::json!({
        "issuer": issuer,
        "authorization_endpoint": format!("{issuer}{AUTHORIZE_PAGE}"),
        "token_endpoint": format!("{issuer}{API_PREFIX}{TOKEN_ROUTE}"),
        "revocation_endpoint": format!("{issuer}{API_PREFIX}{REVOKE_ROUTE}"),
        "scopes_supported": scopes,
        "response_types_supported": ["code"],
        "response_modes_supported": ["query"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post", "none"],
        "revocation_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post", "none"],
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
    }))
    .into_response();
    response
        .headers_mut()
        .insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    response
}

fn announce(state: &AppState, user_id: UserId) {
    let _ = state.events.send(GatewayEvent::user(
        user_id,
        OAUTH_AUTHORIZATIONS_UPDATE,
        serde_json::json!({}),
    ));
}

pub fn acceptable_redirect(raw: &str) -> bool {
    if raw.len() > OAUTH_REDIRECT_MAX_CHARS || !raw.bytes().all(|byte| byte.is_ascii_graphic()) {
        return false;
    }
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    url.as_str() == raw
        && (url.scheme() == "https" || (url.scheme() == "http" && is_local_address(raw)))
        && url
            .host_str()
            .is_some_and(|host| !host.is_empty() && !host.contains('*'))
        && url.username().is_empty()
        && url.password().is_none()
        && url.fragment().is_none()
}

fn redirect_refused() -> AppError {
    AppError::Proto(ProtoError::new(
        OAUTH_REDIRECT_REFUSED_CODE,
        OAUTH_REDIRECT_REFUSED,
    ))
}

async fn settings_of(
    state: &AppState,
    application_id: ApplicationId,
) -> AppResult<AppOauthSettings> {
    let found = oauth::client(&state.db.pool, application_id)
        .await?
        .ok_or(AppError::NotFound)?;
    Ok(AppOauthSettings {
        application_id: found.application_id,
        has_secret: found.secret_hash.is_some(),
        redirect_uris: found.redirect_uris,
        public_client: found.public_client,
        version: found.version,
    })
}

fn saved(outcome: Saved) -> AppResult<()> {
    match outcome {
        Saved::Done => Ok(()),
        Saved::ReadAgain => Err(settings_changed()),
        Saved::PublicClient => Err(AppError::BadRequest("a public client has no secret".into())),
        Saved::Unknown => Err(AppError::NotFound),
    }
}

pub async fn settings(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<Json<AppOauthSettings>> {
    let record = owned(&state, application_id, user.id).await?;
    settings_of(&state, record.id).await.map(Json)
}

pub async fn save_settings(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
    Json(body): Json<UpdateAppOauthRequest>,
) -> AppResult<Json<AppOauthSettings>> {
    let record = owned(&state, application_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    if body.redirect_uris.len() > OAUTH_REDIRECTS_MAX {
        return Err(AppError::BadRequest(format!(
            "an application holds at most {OAUTH_REDIRECTS_MAX} return addresses"
        )));
    }
    let mut kept: Vec<String> = Vec::with_capacity(body.redirect_uris.len());
    for uri in body.redirect_uris {
        if !acceptable_redirect(&uri) {
            return Err(redirect_refused());
        }
        if !kept.contains(&uri) {
            kept.push(uri);
        }
    }
    saved(
        oauth::save_settings(
            &state.db.pool,
            record.id,
            &kept,
            body.public_client,
            body.version,
        )
        .await?,
    )?;
    settings_of(&state, record.id).await.map(Json)
}

pub async fn reset_secret(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
    Json(body): Json<ResetOauthSecretRequest>,
) -> AppResult<Response> {
    let record = owned(&state, application_id, user.id).await?;
    throttle_changes(&state, user.id)?;
    let client_secret = fresh_client_secret();
    let hash = sessions::token_hash(&client_secret);
    saved(oauth::replace_secret(&state.db.pool, record.id, &hash, body.version).await?)?;
    let mut response = Json(OauthSecretReset {
        client_secret,
        settings: settings_of(&state, record.id).await?,
    })
    .into_response();
    never_stored(response.headers_mut());
    Ok(response)
}

struct Demand {
    client: Client,
    scopes: OauthScopes,
    returns_to: Option<String>,
    challenge: Option<String>,
    fault: Option<AuthorizationFault>,
}

fn challenge_in(
    query: &AuthorizationQuery,
    public_client: bool,
) -> Result<Option<String>, AuthorizationFault> {
    let challenge = query.code_challenge.as_deref();
    let method = query.code_challenge_method.as_deref();
    match (challenge, method) {
        (None, None) if !public_client => Ok(None),
        (Some(challenge), Some("S256")) if valid_code_challenge(challenge) => {
            Ok(Some(challenge.to_string()))
        }
        _ => Err(AuthorizationFault::InvalidRequest),
    }
}

fn response_type_in(query: &AuthorizationQuery) -> Result<(), AuthorizationFault> {
    match query.response_type.as_deref() {
        Some("code") => Ok(()),
        Some(_) => Err(AuthorizationFault::UnsupportedResponseType),
        None => Err(AuthorizationFault::InvalidRequest),
    }
}

async fn read_demand(state: &AppState, query: &AuthorizationQuery) -> AppResult<Demand> {
    let application_id = Snowflake::parse_decimal(&query.client_id).ok_or(AppError::NotFound)?;
    let client = oauth::client(&state.db.pool, application_id)
        .await?
        .ok_or(AppError::NotFound)?;
    let scopes = OauthScopes::parse(&query.scope).filter(|scopes| scopes.acceptable());
    let for_the_person = scopes.is_some_and(OauthScopes::installs_for_the_person);
    let offered = !for_the_person
        || user_apps::offers_personal_install(&state.db.pool, application_id).await?;
    if let Some(scopes) = scopes.filter(|scopes| scopes.within(OauthScopes::PERSONAL).is_empty()) {
        if !offered {
            return Err(install_refused());
        }
        return Ok(Demand {
            client,
            scopes,
            returns_to: None,
            challenge: None,
            fault: None,
        });
    }
    let returns_to = query
        .redirect_uri
        .as_deref()
        .filter(|asked| {
            client
                .redirect_uris
                .iter()
                .any(|known| redirect_matches(known, asked))
        })
        .ok_or_else(redirect_refused)?
        .to_string();
    let checked = response_type_in(query)
        .and_then(|()| challenge_in(query, client.public_client))
        .and_then(|challenge| {
            scopes
                .filter(|_| offered)
                .map(|scopes| (scopes, challenge))
                .ok_or(AuthorizationFault::InvalidScope)
        });
    let (scopes, challenge, fault) = match checked {
        Ok((scopes, challenge)) => (scopes, challenge, None),
        Err(fault) => (OauthScopes::default(), None, Some(fault)),
    };
    Ok(Demand {
        client,
        scopes,
        returns_to: Some(returns_to),
        challenge,
        fault,
    })
}

fn described(uri: &str) -> AuthorizedReturn {
    AuthorizedReturn {
        uri: uri.to_string(),
        host: Url::parse(uri)
            .ok()
            .and_then(|url| url.host_str().map(str::to_string))
            .unwrap_or_default(),
        local: is_local_address(uri),
    }
}

pub async fn preview(
    State(state): State<AppState>,
    user: AuthUser,
    Json(query): Json<AuthorizationQuery>,
) -> AppResult<Json<AuthorizationPreview>> {
    state.throttle(&format!("oauth-read:{}", user.id), READ_LIMIT, MINUTE)?;
    let demand = read_demand(&state, &query).await?;
    let pool = &state.db.pool;
    let sheltered = safety::is_protected(pool, user.id).await?;
    let email = if demand.scopes.has(OauthScope::Email) && !sheltered {
        oauth::verified_email(pool, user.id).await?
    } else {
        None
    };
    let personal = if demand.scopes.installs_for_the_person() {
        personal_preview(&state, user.id, demand.client.application_id).await?
    } else {
        None
    };
    Ok(Json(AuthorizationPreview {
        personal,
        account_id: user.id,
        application_id: demand.client.application_id,
        name: demand.client.name,
        description: demand.client.description,
        icon_url: demand.client.icon_url,
        verified: demand.client.verified,
        scopes: demand.scopes.list(),
        returns_to: demand.returns_to.as_deref().map(described),
        fault: demand.fault,
        email,
        sheltered,
    }))
}

fn location(uri: &str, fields: &[(&str, &str)]) -> AppResult<String> {
    let mut url = Url::parse(uri).map_err(|_| redirect_refused())?;
    url.query_pairs_mut().extend_pairs(fields);
    Ok(url.into())
}

fn as_shown(client: &Client) -> ShownApplication {
    ShownApplication {
        name: client.name.clone(),
        icon_url: client.icon_url.clone(),
        verified: client.verified,
    }
}

fn consented(asked: OauthScopes, decision: &AuthorizationDecision) -> OauthScopes {
    let mut scopes = asked.within(OauthScopes::PERSONAL);
    if !decision.share_email {
        scopes = scopes.without(OauthScopes::default().with(OauthScope::Email));
    }
    if !decision.share_guilds {
        scopes = scopes.without(OauthScopes::GUILD_LIST);
    }
    scopes
}

pub async fn decide(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    Json(decision): Json<AuthorizationDecision>,
) -> AppResult<Response> {
    if decision.account_id != user.id {
        return Err(AppError::Refused(ProtoError::new(
            OAUTH_ACCOUNT_CHANGED_CODE,
            OAUTH_ACCOUNT_CHANGED,
        )));
    }
    state.throttle(
        &format!("oauth-decision:{}", user.id),
        DECISION_LIMIT,
        MINUTE,
    )?;
    if !decision.state.as_deref().is_none_or(valid_state) {
        return Err(AppError::BadRequest("state is too long".into()));
    }
    let demand = read_demand(&state, &decision.request).await?;
    let read_as_it_is = decision
        .shown
        .as_ref()
        .is_none_or(|shown| *shown == as_shown(&demand.client));
    if decision.accepted && !read_as_it_is {
        return Err(settings_changed());
    }
    let issuer = issuer(&state, &headers);
    let mut fields: Vec<(&str, &str)> = Vec::new();
    if let Some(state) = decision.state.as_deref() {
        fields.push(("state", state));
    }
    fields.push(("iss", &issuer));
    let refused = match demand.fault {
        Some(fault) => Some(fault.as_str()),
        None if !decision.accepted => Some("access_denied"),
        None => None,
    };
    if let Some(error) = refused {
        fields.insert(0, ("error", error));
        let location = demand
            .returns_to
            .as_deref()
            .map(|uri| location(uri, &fields))
            .transpose()?;
        return Ok(outcome(location, None, false));
    }
    let pool = &state.db.pool;
    let application_id = demand.client.application_id;
    let personal = demand.returns_to.as_deref();
    if personal.is_some() && !oauth::has_room(pool, user.id, application_id).await? {
        return Err(grants_full());
    }
    let mut installed_in = None;
    if demand.scopes.has(OauthScope::Bot) {
        let guild_id = decision
            .guild_id
            .ok_or_else(|| AppError::BadRequest("a server is required".into()))?;
        let installed = install_for(
            &state,
            user.id,
            application_id.as_u64(),
            guild_id,
            Accord {
                permissions: decision.permissions,
                shown: decision.shown.as_ref(),
            },
        )
        .await?;
        installed_in = Some((guild_id, installed.permissions));
    }
    let for_the_person = demand.scopes.installs_for_the_person();
    if for_the_person {
        let request = InstallForSelfRequest {
            application_id,
            account_id: decision.account_id,
            shown: decision.shown.clone().ok_or_else(settings_changed)?,
        };
        install_for_self(&state, user.id, &request).await?;
    }
    let Some(redirect_uri) = personal else {
        let place = installed_in.map(|(guild_id, _)| guild_id);
        return Ok(outcome(None, place, for_the_person));
    };
    let code = OneTimeCode::fresh();
    let agreement = Agreement {
        user_id: user.id,
        session_id: user.session_id,
        application_id,
        scopes: consented(demand.scopes, &decision),
        redirect_uri,
        code_challenge: demand.challenge.as_deref(),
        code_hash: &code.hash(),
        now: now(),
    };
    match oauth::agree(pool, &agreement).await? {
        Agreed::Given(_) => {}
        Agreed::Full => return Err(grants_full()),
        Agreed::SignedOut => return Err(AppError::Unauthorized),
        Agreed::UnknownClient => return Err(AppError::NotFound),
    }
    announce(&state, user.id);
    fields.insert(0, ("code", &code.raw));
    let seat = installed_in
        .map(|(guild_id, permissions)| (guild_id.to_string(), permissions.bits().to_string()));
    if let Some((guild_id, permissions)) = &seat {
        fields.push(("guild_id", guild_id));
        fields.push(("permissions", permissions));
    }
    Ok(outcome(
        Some(location(redirect_uri, &fields)?),
        installed_in.map(|(guild_id, _)| guild_id),
        for_the_person,
    ))
}

fn grants_full() -> AppError {
    AppError::Refused(ProtoError::new(OAUTH_GRANTS_FULL_CODE, OAUTH_GRANTS_FULL))
}

fn outcome(
    location: Option<String>,
    installed_in: Option<GuildId>,
    installed_for_you: bool,
) -> Response {
    let mut response = Json(AuthorizationOutcome {
        location,
        installed_in,
        installed_for_you,
    })
    .into_response();
    never_stored(response.headers_mut());
    response
}

pub async fn authorizations(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<Json<Vec<AuthorizedApp>>> {
    Ok(Json(
        oauth::authorized(&state.db.pool, user.id, now()).await?,
    ))
}

pub async fn revoke_authorization(
    State(state): State<AppState>,
    user: AuthUser,
    Path(application_id): Path<u64>,
) -> AppResult<Json<Vec<AuthorizedApp>>> {
    let pool = &state.db.pool;
    let application_id = ApplicationId::from_u64(application_id);
    if oauth::revoke(pool, user.id, application_id).await? {
        announce(&state, user.id);
    }
    Ok(Json(oauth::authorized(pool, user.id, now()).await?))
}

struct Sent {
    fields: HashMap<String, String>,
    application_id: Option<ApplicationId>,
    secret: Option<String>,
}

impl Sent {
    fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }

    fn required(&self, name: &str) -> OauthResult<&str> {
        self.field(name)
            .ok_or(OauthError::request("a required parameter is missing"))
    }
}

fn basic_credentials(header: &str) -> Option<(String, String)> {
    let encoded = header.strip_prefix("Basic ")?;
    let decoded = String::from_utf8(STANDARD.decode(encoded.trim()).ok()?).ok()?;
    let (client_id, secret) = decoded.split_once(':')?;
    Some((client_id.to_string(), secret.to_string()))
}

async fn sent(request: Request) -> OauthResult<Sent> {
    let header = request
        .headers()
        .get(AUTHORIZATION)
        .map(|value| value.to_str().unwrap_or_default().to_string());
    let Form(pairs) = Form::<Vec<(String, String)>>::from_request(request, &())
        .await
        .map_err(|_| {
            OauthError::request(
                "send the parameters as application/x-www-form-urlencoded in the body",
            )
        })?;
    if pairs.len() > FORM_FIELDS_MAX {
        return Err(OauthError::request("too many parameters"));
    }
    let count = pairs.len();
    let fields: HashMap<String, String> = pairs.into_iter().collect();
    if fields.len() != count {
        return Err(OauthError::request("a parameter is sent twice"));
    }
    let named = fields.get("client_id").cloned();
    let in_body = fields.get("client_secret").cloned();
    let (client_id, secret) = match header {
        None => (named, in_body),
        Some(header) => {
            let (client_id, secret) = basic_credentials(&header).ok_or_else(OauthError::client)?;
            if in_body.is_some() || named.is_some_and(|named| named != client_id) {
                return Err(OauthError::request(
                    "send the client credentials once, in the header or in the body",
                ));
            }
            (Some(client_id), Some(secret))
        }
    };
    Ok(Sent {
        application_id: client_id.as_deref().and_then(Snowflake::parse_decimal),
        secret,
        fields,
    })
}

struct Pace {
    key: String,
}

impl Pace {
    fn start(
        state: &AppState,
        client: Option<Extension<ClientIp>>,
        application_id: Option<ApplicationId>,
    ) -> OauthResult<Self> {
        let address = client
            .and_then(|Extension(ClientIp(address))| address)
            .map_or_else(|| "unknown".to_string(), rate_network);
        let named = application_id.map_or_else(|| "unknown".to_string(), |id| id.to_string());
        let key = format!("oauth-failure:{named}:{address}");
        state
            .rate_limiter
            .take(&key, FAILURE_BURST, FAILURE_REFILL_PER_SEC)
            .map_err(OauthError::paced)?;
        Ok(Self { key })
    }

    fn forgive(&self, state: &AppState) {
        state.rate_limiter.give_back(&self.key, FAILURE_BURST);
    }
}

fn proven(client: &Client, secret: Option<&str>) -> bool {
    match (client.public_client, client.secret_hash.as_deref(), secret) {
        (true, _, None) => true,
        (false, Some(known), Some(secret)) => {
            constant_time_eq(known.as_bytes(), sessions::token_hash(secret).as_bytes())
        }
        _ => false,
    }
}

async fn known_client(state: &AppState, sent: &Sent) -> OauthResult<Client> {
    let application_id = sent.application_id.ok_or_else(OauthError::client)?;
    oauth::client(&state.db.pool, application_id)
        .await?
        .filter(|client| proven(client, sent.secret.as_deref()))
        .ok_or_else(OauthError::client)
}

fn granted(tokens: FreshTokens, scopes: OauthScopes) -> Response {
    let mut response = Json(OauthTokens {
        access_token: tokens.access,
        token_type: "Bearer".into(),
        expires_in: OAUTH_ACCESS_TTL_SECS,
        refresh_token: tokens.refresh,
        scope: scopes.text(),
    })
    .into_response();
    never_stored(response.headers_mut());
    response
}

async fn trade_code(state: &AppState, client: &Client, sent: &Sent) -> OauthResult<Response> {
    let code = sent.required("code")?;
    let redirect_uri = sent.required("redirect_uri")?;
    let verifier = sent.field("code_verifier");
    if !verifier.is_none_or(valid_code_verifier) {
        return Err(OauthError::request("code_verifier is malformed"));
    }
    let digest = code_digest(code).ok_or_else(OauthError::grant)?;
    let challenge = verifier.map(challenge_of);
    let tokens = FreshTokens::issue();
    let exchange = CodeExchange {
        application_id: client.application_id,
        code_hash: &hex::encode(digest),
        redirect_uri,
        code_challenge: challenge.as_deref(),
        issued: Issued {
            family_hash: &tokens.family_hash,
            access_hash: &tokens.access_hash,
            refresh_hash: &tokens.refresh_hash,
        },
        now: now(),
    };
    let exchanged = oauth::exchange(&state.db.pool, &exchange).await?;
    if let Exchanged::Issued { user_id, .. } = exchanged {
        announce(state, user_id);
    }
    finished(state, exchanged, tokens)
}

fn finished(state: &AppState, exchanged: Exchanged, tokens: FreshTokens) -> OauthResult<Response> {
    match exchanged {
        Exchanged::Issued { scopes, .. } => Ok(granted(tokens, scopes)),
        Exchanged::BeyondTheAgreement => Err(OauthError::new(
            axum::http::StatusCode::BAD_REQUEST,
            "invalid_scope",
            "ask for rights that this access already holds",
        )),
        Exchanged::Replayed(user_id) => {
            announce(state, user_id);
            Err(OauthError::grant())
        }
        Exchanged::Refused => Err(OauthError::grant()),
    }
}

async fn trade_refresh(state: &AppState, client: &Client, sent: &Sent) -> OauthResult<Response> {
    let presented = sent.required("refresh_token")?;
    let scopes = sent
        .field("scope")
        .map(|raw| OauthScopes::parse(raw).unwrap_or_default());
    let family = family_of(presented).ok_or_else(OauthError::grant)?;
    let tokens = FreshTokens::within(family);
    let renewal = Renewal {
        application_id: client.application_id,
        family_hash: &tokens.family_hash,
        presented_hash: &sessions::token_hash(presented),
        scopes,
        access_hash: &tokens.access_hash,
        refresh_hash: &tokens.refresh_hash,
        now: now(),
    };
    let exchanged = oauth::renew(&state.db.pool, &renewal).await?;
    finished(state, exchanged, tokens)
}

async fn traded(state: &AppState, client: &Client, sent: &Sent) -> OauthResult<Response> {
    match sent.required("grant_type")? {
        "authorization_code" => trade_code(state, client, sent).await,
        "refresh_token" => trade_refresh(state, client, sent).await,
        _ => Err(OauthError::new(
            axum::http::StatusCode::BAD_REQUEST,
            "unsupported_grant_type",
            "use authorization_code or refresh_token",
        )),
    }
}

pub async fn token(
    State(state): State<AppState>,
    address: Option<Extension<ClientIp>>,
    request: Request,
) -> OauthResult<Response> {
    let sent = sent(request).await?;
    let pace = Pace::start(&state, address, sent.application_id)?;
    let client = known_client(&state, &sent).await?;
    let answer = traded(&state, &client, &sent).await;
    if answer.is_ok() || !client.public_client {
        pace.forgive(&state);
    }
    answer
}

pub async fn revoke_token(
    State(state): State<AppState>,
    address: Option<Extension<ClientIp>>,
    request: Request,
) -> OauthResult<Response> {
    let sent = sent(request).await?;
    let pace = Pace::start(&state, address, sent.application_id)?;
    let client = known_client(&state, &sent).await?;
    pace.forgive(&state);
    let presented = sent.required("token")?;
    let family = family_of(presented).map(sessions::token_hash);
    let ended = oauth::end_login(
        &state.db.pool,
        client.application_id,
        &sessions::token_hash(presented),
        family.as_deref(),
        now(),
    )
    .await?;
    if let Some(user_id) = ended {
        announce(&state, user_id);
    }
    let mut response = Json(serde_json::json!({})).into_response();
    never_stored(response.headers_mut());
    Ok(response)
}

fn absolute(issuer: &str, path: Option<String>) -> Option<String> {
    path.map(|path| {
        if path.starts_with('/') {
            format!("{issuer}{path}")
        } else {
            path
        }
    })
}

fn private(body: impl serde::Serialize) -> Response {
    let mut response = Json(body).into_response();
    never_stored(response.headers_mut());
    response
}

pub async fn me(
    State(state): State<AppState>,
    caller: OauthCaller,
    headers: HeaderMap,
) -> OauthResult<Response> {
    caller.require(OauthScope::Identify)?;
    let user = users::find_by_id(&state.db.pool, caller.user_id)
        .await?
        .ok_or_else(OauthError::token)?;
    let issuer = issuer(&state, &headers);
    let email = caller
        .email
        .filter(|_| caller.scopes.has(OauthScope::Email));
    Ok(private(OauthUser {
        id: user.id,
        username: user.username,
        display_name: user.display_name,
        avatar_url: absolute(&issuer, user.avatar_url),
        banner_url: absolute(&issuer, user.banner_url),
        verified: email.as_ref().map(|_| true),
        email,
    }))
}

pub async fn my_guilds(
    State(state): State<AppState>,
    caller: OauthCaller,
    headers: HeaderMap,
) -> OauthResult<Response> {
    caller.require(OauthScope::Guilds)?;
    let pool = &state.db.pool;
    let issuer = issuer(&state, &headers);
    let permissions = guilds::permissions_everywhere(pool, caller.user_id).await?;
    let listed: Vec<OauthGuild> = guilds::list_for_user(pool, caller.user_id)
        .await?
        .into_iter()
        .filter_map(|guild| {
            Some(OauthGuild {
                permissions: *permissions.get(&guild.id)?,
                owner: guild.owner_id == caller.user_id,
                id: guild.id,
                name: guild.name,
                icon_url: absolute(&issuer, guild.icon_url),
                banner_url: absolute(&issuer, guild.banner_url),
            })
        })
        .collect();
    Ok(private(listed))
}

pub async fn my_member(
    State(state): State<AppState>,
    caller: OauthCaller,
    Path(guild_id): Path<u64>,
) -> OauthResult<Response> {
    caller.require(OauthScope::GuildsMembersRead)?;
    let pool = &state.db.pool;
    let guild_id = GuildId::from_u64(guild_id);
    let missing = || {
        OauthError::new(
            axum::http::StatusCode::NOT_FOUND,
            "not_found",
            "this person is not a member of that server",
        )
    };
    let nick = guilds::nickname(pool, guild_id, caller.user_id)
        .await?
        .ok_or_else(missing)?;
    Ok(private(OauthMember {
        guild_id,
        user_id: caller.user_id,
        nick,
        role_ids: roles::member_role_ids(pool, guild_id, caller.user_id).await?,
        joined_at: guilds::joined_at(pool, guild_id, caller.user_id).await?,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn return_addresses_are_refused_at_registration_when_a_browser_would_read_them_otherwise() {
        for good in [
            "https://site.example/",
            "https://site.example/cb?from=rcord",
            "https://xn--caf-dma.example/cb",
            "https://site.example:8443/cb",
            "http://127.0.0.1/cb",
            "http://127.0.0.1:4000/cb",
            "http://[::1]:4000/cb",
            "http://localhost/cb",
        ] {
            assert!(acceptable_redirect(good), "{good}");
        }
        let long = format!(
            "https://site.example/{}",
            "a".repeat(OAUTH_REDIRECT_MAX_CHARS)
        );
        for bad in [
            "",
            "site.example/cb",
            "https://site.example",
            "https://site.example/cb#fragment",
            "https://site.example/cb#",
            "https://user@site.example/cb",
            "https://user:secret@site.example/cb",
            "https://:secret@site.example/cb",
            "http://site.example/cb",
            "http://127.0.0.1.evil.test/cb",
            "http://192.168.1.2/cb",
            "https://café.example/cb",
            "https://SITE.example/cb",
            "https://site.example:443/cb",
            "https://site.example/a/../cb",
            "https://site.example\\cb",
            "https://*.site.example/cb",
            "https://site.example/cb\n",
            "https://site.example/c b",
            "https://site.example/\u{202e}cb",
            "javascript:alert(1)",
            "monapp://cb",
            "data:text/html,hi",
            &long,
        ] {
            assert!(!acceptable_redirect(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_answer_keeps_the_address_and_carries_the_state_unchanged() {
        let state = "a b&c=é%20#/+?";
        let sent = location(
            "https://site.example/cb?from=rcord",
            &[("code", "12"), ("state", state)],
        )
        .expect("location");
        assert!(sent.starts_with("https://site.example/cb?from=rcord&code=12&state="));
        let read = Url::parse(&sent).expect("url");
        assert!(read
            .query_pairs()
            .any(|(name, value)| name == "state" && value == state));
        assert_eq!(read.fragment(), None);
    }

    #[test]
    fn credentials_are_read_from_a_basic_header() {
        let header = format!("Basic {}", STANDARD.encode("12:rcord_ocs_00"));
        assert_eq!(
            basic_credentials(&header),
            Some(("12".into(), "rcord_ocs_00".into()))
        );
        assert_eq!(basic_credentials("Basic %%%"), None);
        assert_eq!(basic_credentials("Bearer 12"), None);
    }
}
