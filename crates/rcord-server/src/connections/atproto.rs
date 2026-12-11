use super::link::Linked;
use super::providers::{Failure, Identity};
use super::{pkce_challenge, random_token, unix_of_rfc3339, Column, ConnectionService};
use crate::state::AppState;
use crate::storage::unfurl::Answer;
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use rand::RngCore;
use rcord_db::repos::connections::{ProviderSession, StoredConnection};
use rcord_proto::connections::{
    validated_did, validated_domain, validated_handle, web_did_host, AccountHint,
    ConnectionMetadata, ConnectionProvider,
};
use rcord_proto::e2ee::{decode_base64url, encode_base64url};
use reqwest::{Method, Url};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

pub const BLUESKY_ENABLED_VAR: &str = "RCORD_OAUTH_BLUESKY_ENABLED";
pub const CLIENT_METADATA_ROUTE: &str = "/api/connections/bluesky/client-metadata.json";
pub const PLC_DIRECTORY: &str = "https://plc.directory";
pub const PUBLIC_APPVIEW: &str = "https://public.api.bsky.app";
pub const SCOPE: &str = "atproto";
pub const CLIENT_NAME: &str = "rcord";
const NONCE_HEADER: &str = "dpop-nonce";
const ANSWER_MAX_BYTES: usize = 64 * 1024;
const FORM: &str = "application/x-www-form-urlencoded";
const TOKEN_MAX_CHARS: usize = 4096;
const REQUEST_URI_MAX_CHARS: usize = 1024;
const EXPIRY_MAX_SECS: i64 = 7 * 86_400;
const HANDLE_SCHEME: &str = "at://";
const PDS_SERVICE_SUFFIX: &str = "#atproto_pds";
const PDS_SERVICE_TYPE: &str = "AtprotoPersonalDataServer";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtFailure {
    Unresolved,
    Unconfigured,
}

pub struct Started {
    pub url: String,
    pub dpop_key: String,
    pub session: String,
}

pub struct Callback<'a> {
    pub code: &'a str,
    pub issuer: Option<&'a str>,
    pub verifier: &'a str,
    pub dpop_key: &'a str,
    pub session: &'a str,
    pub now: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub did: String,
    pub handle: String,
    pub pds: String,
    pub issuer: String,
    pub token_endpoint: String,
    #[serde(default)]
    pub revocation_endpoint: Option<String>,
    #[serde(default)]
    pub nonce: Option<String>,
}

pub fn client_id(service: &ConnectionService) -> Option<String> {
    service
        .public_url()
        .map(|base| format!("{base}{CLIENT_METADATA_ROUTE}"))
}

pub fn client_metadata(service: &ConnectionService) -> Option<Value> {
    if !service.available(ConnectionProvider::Bluesky) {
        return None;
    }
    let base = service.public_url()?;
    let redirect = service.redirect_uri(ConnectionProvider::Bluesky)?;
    Some(json!({
        "client_id": client_id(service)?,
        "client_name": CLIENT_NAME,
        "client_uri": format!("{base}/"),
        "application_type": "web",
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "redirect_uris": [redirect],
        "scope": SCOPE,
        "token_endpoint_auth_method": "none",
        "dpop_bound_access_tokens": true,
    }))
}

pub fn new_key() -> SigningKey {
    loop {
        let mut bytes = [0u8; 32];
        rand::thread_rng().fill_bytes(&mut bytes);
        if let Ok(key) = SigningKey::from_slice(&bytes) {
            return key;
        }
    }
}

pub fn key_text(key: &SigningKey) -> String {
    encode_base64url(&key.to_bytes())
}

pub fn key_of(text: &str) -> Option<SigningKey> {
    SigningKey::from_slice(&decode_base64url(text)?).ok()
}

pub fn public_jwk(key: &SigningKey) -> Value {
    let point = key.verifying_key().to_sec1_point(false);
    let bytes = point.as_bytes();
    json!({
        "kty": "EC",
        "crv": "P-256",
        "x": encode_base64url(&bytes[1..33]),
        "y": encode_base64url(&bytes[33..65]),
    })
}

fn htu(url: &str) -> Option<String> {
    let mut parsed = Url::parse(url).ok()?;
    parsed.set_query(None);
    parsed.set_fragment(None);
    Some(parsed.to_string())
}

pub fn proof(key: &SigningKey, method: &str, url: &str, nonce: Option<&str>, now: i64) -> String {
    let header = json!({ "typ": "dpop+jwt", "alg": "ES256", "jwk": public_jwk(key) });
    let mut claims = json!({
        "jti": random_token(),
        "htm": method,
        "htu": htu(url).unwrap_or_else(|| url.to_string()),
        "iat": now,
    });
    if let Some(nonce) = nonce {
        claims["nonce"] = Value::String(nonce.to_string());
    }
    let input = format!(
        "{}.{}",
        encode_base64url(header.to_string().as_bytes()),
        encode_base64url(claims.to_string().as_bytes())
    );
    let signature: Signature = key.sign(input.as_bytes());
    format!("{input}.{}", encode_base64url(&signature.to_bytes()))
}

fn form(pairs: &[(&str, &str)]) -> Vec<u8> {
    super::providers::form(pairs)
}

pub fn https_origin(raw: &str) -> Option<String> {
    let url = Url::parse(raw.trim()).ok()?;
    let host = url.host_str()?;
    let valid = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.query().is_none()
        && url.fragment().is_none()
        && matches!(url.path(), "" | "/")
        && validated_domain(host).ok().as_deref() == Some(host);
    valid.then(|| format!("https://{host}"))
}

pub fn https_endpoint(raw: &str) -> Option<Url> {
    let url = Url::parse(raw.trim()).ok()?;
    let host = url.host_str()?;
    let valid = url.scheme() == "https"
        && url.username().is_empty()
        && url.password().is_none()
        && url.port().is_none()
        && url.fragment().is_none()
        && validated_domain(host).ok().as_deref() == Some(host);
    valid.then_some(url)
}

async fn fetch(state: &AppState, url: &str) -> Option<Answer> {
    let url = Url::parse(url).ok()?;
    state
        .outbound
        .call(
            Method::GET,
            &url,
            &[("accept", "application/json".to_string())],
            None,
            ANSWER_MAX_BYTES,
        )
        .await
        .ok()
}

async fn fetch_json<T: for<'de> Deserialize<'de>>(state: &AppState, url: &str) -> Option<T> {
    let answer = fetch(state, url).await?;
    if answer.status != 200 {
        return None;
    }
    serde_json::from_slice(&answer.body).ok()
}

async fn handle_by_dns(state: &AppState, handle: &str) -> Option<Result<String, AtFailure>> {
    state.connections.dns.server()?;
    let records = state
        .connections
        .dns
        .txt(&format!("_atproto.{handle}"))
        .await
        .ok()?;
    let found: BTreeSet<String> = records
        .iter()
        .filter_map(|record| record.trim().strip_prefix("did="))
        .map(|did| did.trim().to_string())
        .collect();
    match found.len() {
        0 => None,
        1 => Some(
            found
                .into_iter()
                .next()
                .and_then(|did| validated_did(&did))
                .ok_or(AtFailure::Unresolved),
        ),
        _ => Some(Err(AtFailure::Unresolved)),
    }
}

async fn handle_by_https(state: &AppState, handle: &str) -> Result<String, AtFailure> {
    let answer = fetch(state, &format!("https://{handle}/.well-known/atproto-did"))
        .await
        .ok_or(AtFailure::Unresolved)?;
    if !answer.ok() {
        return Err(AtFailure::Unresolved);
    }
    let text = String::from_utf8(answer.body).map_err(|_| AtFailure::Unresolved)?;
    text.lines()
        .next()
        .and_then(|line| validated_did(line.trim()))
        .ok_or(AtFailure::Unresolved)
}

pub async fn resolve_handle(state: &AppState, handle: &str) -> Result<String, AtFailure> {
    match handle_by_dns(state, handle).await {
        Some(result) => result,
        None => handle_by_https(state, handle).await,
    }
}

#[derive(Deserialize)]
struct DidService {
    id: String,
    #[serde(rename = "type")]
    kind: String,
    #[serde(rename = "serviceEndpoint")]
    endpoint: Value,
}

#[derive(Deserialize)]
struct DidDocument {
    id: String,
    #[serde(default, rename = "alsoKnownAs")]
    also_known_as: Vec<String>,
    #[serde(default)]
    service: Vec<DidService>,
}

pub struct ResolvedDid {
    pub handle: Option<String>,
    pub pds: String,
}

pub fn document_url(did: &str) -> Option<String> {
    if rcord_proto::connections::is_plc_did(did) {
        return Some(format!("{PLC_DIRECTORY}/{did}"));
    }
    web_did_host(did).map(|host| format!("https://{host}/.well-known/did.json"))
}

pub async fn resolve_did(state: &AppState, did: &str) -> Result<ResolvedDid, AtFailure> {
    let url = document_url(did).ok_or(AtFailure::Unresolved)?;
    let document: DidDocument = fetch_json(state, &url).await.ok_or(AtFailure::Unresolved)?;
    if document.id != did {
        return Err(AtFailure::Unresolved);
    }
    let handle = document
        .also_known_as
        .iter()
        .filter_map(|alias| alias.strip_prefix(HANDLE_SCHEME))
        .find_map(|handle| validated_handle(handle).ok());
    let pds = document
        .service
        .iter()
        .find(|service| {
            service.id.ends_with(PDS_SERVICE_SUFFIX) && service.kind == PDS_SERVICE_TYPE
        })
        .and_then(|service| service.endpoint.as_str())
        .and_then(https_origin)
        .ok_or(AtFailure::Unresolved)?;
    Ok(ResolvedDid { handle, pds })
}

pub struct Account {
    pub did: String,
    pub handle: String,
    pub pds: String,
}

pub async fn verified_account(state: &AppState, hint: &AccountHint) -> Result<Account, AtFailure> {
    match hint {
        AccountHint::Handle(handle) => {
            let did = resolve_handle(state, handle).await?;
            let resolved = resolve_did(state, &did).await?;
            if resolved.handle.as_deref() != Some(handle.as_str()) {
                return Err(AtFailure::Unresolved);
            }
            Ok(Account {
                did,
                handle: handle.clone(),
                pds: resolved.pds,
            })
        }
        AccountHint::Did(did) => {
            let resolved = resolve_did(state, did).await?;
            let handle = resolved.handle.ok_or(AtFailure::Unresolved)?;
            if resolve_handle(state, &handle).await? != *did {
                return Err(AtFailure::Unresolved);
            }
            Ok(Account {
                did: did.clone(),
                handle,
                pds: resolved.pds,
            })
        }
    }
}

#[derive(Deserialize)]
struct ProtectedResource {
    #[serde(default)]
    authorization_servers: Vec<String>,
}

#[derive(Deserialize)]
struct ServerMetadata {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    pushed_authorization_request_endpoint: String,
    #[serde(default)]
    revocation_endpoint: Option<String>,
    #[serde(default)]
    dpop_signing_alg_values_supported: Vec<String>,
    #[serde(default)]
    code_challenge_methods_supported: Vec<String>,
    #[serde(default)]
    scopes_supported: Vec<String>,
    #[serde(default)]
    client_id_metadata_document_supported: bool,
    #[serde(default)]
    authorization_response_iss_parameter_supported: bool,
}

pub struct AuthorizationServer {
    pub issuer: String,
    pub authorization_endpoint: Url,
    pub token_endpoint: String,
    pub par_endpoint: String,
    pub revocation_endpoint: Option<String>,
}

pub async fn authorization_server(
    state: &AppState,
    pds: &str,
) -> Result<AuthorizationServer, AtFailure> {
    let resource: ProtectedResource = fetch_json(
        state,
        &format!("{pds}/.well-known/oauth-protected-resource"),
    )
    .await
    .ok_or(AtFailure::Unresolved)?;
    let [issuer] = resource.authorization_servers.as_slice() else {
        return Err(AtFailure::Unresolved);
    };
    if https_origin(issuer).as_deref() != Some(issuer.as_str()) {
        return Err(AtFailure::Unresolved);
    }
    let metadata: ServerMetadata = fetch_json(
        state,
        &format!("{issuer}/.well-known/oauth-authorization-server"),
    )
    .await
    .ok_or(AtFailure::Unresolved)?;
    let has = |list: &[String], wanted: &str| list.iter().any(|value| value == wanted);
    let authorization_endpoint =
        https_endpoint(&metadata.authorization_endpoint).ok_or(AtFailure::Unresolved)?;
    let token_endpoint = https_endpoint(&metadata.token_endpoint).ok_or(AtFailure::Unresolved)?;
    let par_endpoint = https_endpoint(&metadata.pushed_authorization_request_endpoint)
        .ok_or(AtFailure::Unresolved)?;
    let revocation_endpoint = match metadata.revocation_endpoint.as_deref() {
        Some(raw) => Some(https_endpoint(raw).ok_or(AtFailure::Unresolved)?),
        None => None,
    };
    let sound = metadata.issuer == *issuer
        && has(&metadata.dpop_signing_alg_values_supported, "ES256")
        && has(&metadata.code_challenge_methods_supported, "S256")
        && has(&metadata.scopes_supported, SCOPE)
        && metadata.client_id_metadata_document_supported
        && metadata.authorization_response_iss_parameter_supported;
    if !sound {
        return Err(AtFailure::Unresolved);
    }
    Ok(AuthorizationServer {
        issuer: issuer.clone(),
        authorization_endpoint,
        token_endpoint: token_endpoint.to_string(),
        par_endpoint: par_endpoint.to_string(),
        revocation_endpoint: revocation_endpoint.map(|url| url.to_string()),
    })
}

fn nonce_requested(answer: &Answer) -> bool {
    matches!(answer.status, 400 | 401)
        && serde_json::from_slice::<Value>(&answer.body)
            .ok()
            .and_then(|body| {
                body.get("error")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            })
            .is_some_and(|error| error == "use_dpop_nonce")
}

async fn dpop_post(
    state: &AppState,
    key: &SigningKey,
    url: &str,
    body: Vec<u8>,
    nonce: &mut Option<String>,
    now: i64,
) -> Result<Answer, Failure> {
    let target = Url::parse(url).map_err(|_| Failure::Malformed)?;
    for attempt in 0..2 {
        let headers = [
            ("dpop", proof(key, "POST", url, nonce.as_deref(), now)),
            ("accept", "application/json".to_string()),
        ];
        let (answer, fresh) = state
            .outbound
            .call_reading(
                Method::POST,
                &target,
                &headers,
                Some((FORM, body.clone())),
                ANSWER_MAX_BYTES,
                Some(NONCE_HEADER),
            )
            .await
            .map_err(|_| Failure::Unreachable)?;
        let retry = attempt == 0 && fresh.is_some() && nonce_requested(&answer);
        if fresh.is_some() {
            *nonce = fresh;
        }
        if !retry {
            return Ok(answer);
        }
    }
    Err(Failure::Refused)
}

#[derive(Deserialize)]
struct ParAnswer {
    request_uri: String,
}

pub async fn begin(
    state: &AppState,
    hint: &AccountHint,
    signed_state: &str,
    verifier: &str,
) -> Result<Started, AtFailure> {
    let service = &state.connections;
    let client = client_id(service).ok_or(AtFailure::Unconfigured)?;
    let redirect = service
        .redirect_uri(ConnectionProvider::Bluesky)
        .ok_or(AtFailure::Unconfigured)?;
    let account = verified_account(state, hint).await?;
    let server = authorization_server(state, &account.pds).await?;
    let key = new_key();
    let challenge = pkce_challenge(verifier);
    let mut nonce = None;
    let now = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    let answer = dpop_post(
        state,
        &key,
        &server.par_endpoint,
        form(&[
            ("client_id", &client),
            ("response_type", "code"),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
            ("state", signed_state),
            ("redirect_uri", &redirect),
            ("scope", SCOPE),
            ("login_hint", &account.handle),
        ]),
        &mut nonce,
        now,
    )
    .await
    .map_err(|_| AtFailure::Unresolved)?;
    if !matches!(answer.status, 200 | 201) {
        return Err(AtFailure::Unresolved);
    }
    let par: ParAnswer = serde_json::from_slice(&answer.body).map_err(|_| AtFailure::Unresolved)?;
    if par.request_uri.is_empty() || par.request_uri.len() > REQUEST_URI_MAX_CHARS {
        return Err(AtFailure::Unresolved);
    }
    let mut url = server.authorization_endpoint.clone();
    url.query_pairs_mut()
        .append_pair("client_id", &client)
        .append_pair("request_uri", &par.request_uri);
    let session = Session {
        did: account.did,
        handle: account.handle,
        pds: account.pds,
        issuer: server.issuer,
        token_endpoint: server.token_endpoint,
        revocation_endpoint: server.revocation_endpoint,
        nonce,
    };
    Ok(Started {
        url: url.to_string(),
        dpop_key: key_text(&key),
        session: serde_json::to_string(&session).map_err(|_| AtFailure::Unresolved)?,
    })
}

#[derive(Deserialize)]
struct TokenAnswer {
    #[serde(default)]
    access_token: Option<String>,
    #[serde(default)]
    token_type: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    sub: Option<String>,
}

fn usable(raw: Option<String>) -> Option<String> {
    raw.map(|token| token.trim().to_string()).filter(|token| {
        !token.is_empty()
            && token.len() <= TOKEN_MAX_CHARS
            && token.bytes().all(|byte| byte.is_ascii_graphic())
    })
}

pub async fn finish(state: &AppState, callback: Callback<'_>) -> Result<Linked, Failure> {
    let service = &state.connections;
    let mut session: Session =
        serde_json::from_str(callback.session).map_err(|_| Failure::Malformed)?;
    if callback.issuer != Some(session.issuer.as_str()) {
        return Err(Failure::Refused);
    }
    let key = key_of(callback.dpop_key).ok_or(Failure::Malformed)?;
    let client = client_id(service).ok_or(Failure::Unconfigured)?;
    let redirect = service
        .redirect_uri(ConnectionProvider::Bluesky)
        .ok_or(Failure::Unconfigured)?;
    let token_endpoint = session.token_endpoint.clone();
    let answer = dpop_post(
        state,
        &key,
        &token_endpoint,
        form(&[
            ("grant_type", "authorization_code"),
            ("code", callback.code),
            ("redirect_uri", &redirect),
            ("code_verifier", callback.verifier),
            ("client_id", &client),
        ]),
        &mut session.nonce,
        callback.now,
    )
    .await?;
    if matches!(answer.status, 400 | 401 | 403) {
        return Err(Failure::Refused);
    }
    if !answer.ok() {
        return Err(Failure::Unreachable);
    }
    let token: TokenAnswer =
        serde_json::from_slice(&answer.body).map_err(|_| Failure::Malformed)?;
    let bound = token
        .token_type
        .as_deref()
        .is_some_and(|kind| kind.eq_ignore_ascii_case("DPoP"));
    let scoped = token
        .scope
        .as_deref()
        .is_some_and(|scope| scope.split(' ').any(|entry| entry == SCOPE));
    if !bound || !scoped || token.sub.as_deref() != Some(session.did.as_str()) {
        return Err(Failure::Refused);
    }
    let access_token = usable(token.access_token).ok_or(Failure::Malformed)?;
    let name = format!("@{}", session.handle);
    let metadata = profile_metadata(state, &session.did).await;
    Ok(Linked {
        profile_url: ConnectionProvider::Bluesky.profile_url(&session.did, &name),
        external_id: session.did.clone(),
        name,
        metadata,
        access_token: Some(access_token),
        refresh_token: usable(token.refresh_token),
        expires_at: token
            .expires_in
            .filter(|seconds| *seconds > 0)
            .map(|seconds| callback.now.saturating_add(seconds.min(EXPIRY_MAX_SECS))),
        dpop_key: Some(callback.dpop_key.to_string()),
        session: serde_json::to_string(&session).ok(),
    })
}

#[derive(Deserialize)]
struct Profile {
    #[serde(default, rename = "followersCount")]
    followers: Option<u64>,
    #[serde(default, rename = "createdAt")]
    created_at: Option<String>,
}

pub async fn profile_metadata(state: &AppState, did: &str) -> ConnectionMetadata {
    let mut url = match Url::parse(&format!("{PUBLIC_APPVIEW}/xrpc/app.bsky.actor.getProfile")) {
        Ok(url) => url,
        Err(_) => return ConnectionMetadata::default(),
    };
    url.query_pairs_mut().append_pair("actor", did);
    let profile: Option<Profile> = fetch_json(state, url.as_str()).await;
    profile.map_or_else(ConnectionMetadata::default, |profile| ConnectionMetadata {
        followers: profile.followers,
        member_since: profile.created_at.as_deref().and_then(unix_of_rfc3339),
        ..ConnectionMetadata::default()
    })
}

pub async fn current_identity(state: &AppState, did: &str) -> Result<Identity, Failure> {
    let resolved = resolve_did(state, did)
        .await
        .map_err(|_| Failure::Unreachable)?;
    let handle = resolved.handle.ok_or(Failure::Refused)?;
    let back = resolve_handle(state, &handle)
        .await
        .map_err(|_| Failure::Refused)?;
    if back != did {
        return Err(Failure::Refused);
    }
    let name = format!("@{handle}");
    Ok(Identity {
        profile_url: ConnectionProvider::Bluesky.profile_url(did, &name),
        external_id: did.to_string(),
        name,
        metadata: profile_metadata(state, did).await,
    })
}

pub async fn revoke(state: &AppState, stored: &StoredConnection, held: &ProviderSession) -> bool {
    let service = &state.connections;
    let connection = &stored.connection;
    let Some(mut session) = held
        .session
        .as_deref()
        .and_then(|text| serde_json::from_str::<Session>(text).ok())
    else {
        return false;
    };
    let Some(endpoint) = session.revocation_endpoint.clone() else {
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
    let Some(key) = open(Column::Dpop, held.dpop_key.as_deref()).and_then(|text| key_of(&text))
    else {
        return false;
    };
    let Some(client) = client_id(service) else {
        return false;
    };
    let now = i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX);
    let mut revoked = false;
    for (column, hint) in [
        (Column::Refresh, "refresh_token"),
        (Column::Access, "access_token"),
    ] {
        let sealed = match column {
            Column::Refresh => stored.refresh_token.as_deref(),
            _ => stored.access_token.as_deref(),
        };
        let Some(token) = open(column, sealed) else {
            continue;
        };
        let answer = dpop_post(
            state,
            &key,
            &endpoint,
            form(&[
                ("token", &token),
                ("token_type_hint", hint),
                ("client_id", &client),
            ]),
            &mut session.nonce,
            now,
        )
        .await;
        revoked |= answer.is_ok_and(|answer| answer.ok());
    }
    revoked
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::signature::Verifier;
    use p256::ecdsa::VerifyingKey;

    #[test]
    fn dpop_proofs_are_es256_jwts_over_raw_r_and_s() {
        let key = new_key();
        let restored = key_of(&key_text(&key)).expect("key round trip");
        assert_eq!(restored.to_bytes(), key.to_bytes());
        let jwt = proof(
            &key,
            "POST",
            "https://auth.example.org/oauth/par?x=1#y",
            Some("n-1"),
            1_700_000_000,
        );
        let parts: Vec<&str> = jwt.split('.').collect();
        assert_eq!(parts.len(), 3);
        let header: Value =
            serde_json::from_slice(&decode_base64url(parts[0]).expect("header")).expect("json");
        assert_eq!(header["typ"], "dpop+jwt");
        assert_eq!(header["alg"], "ES256");
        assert_eq!(header["jwk"]["kty"], "EC");
        assert_eq!(header["jwk"]["crv"], "P-256");
        assert!(header["jwk"].get("d").is_none(), "no private part");
        let claims: Value =
            serde_json::from_slice(&decode_base64url(parts[1]).expect("claims")).expect("json");
        assert_eq!(claims["htm"], "POST");
        assert_eq!(claims["htu"], "https://auth.example.org/oauth/par");
        assert_eq!(claims["nonce"], "n-1");
        assert_eq!(claims["iat"], 1_700_000_000);
        assert!(claims.get("ath").is_none());
        let raw = decode_base64url(parts[2]).expect("signature");
        assert_eq!(raw.len(), 64, "JWS signatures are r || s, not DER");
        let signature = Signature::from_slice(&raw).expect("signature");
        let verifying: VerifyingKey = *key.verifying_key();
        assert!(verifying
            .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
            .is_ok());
        let other = proof(&key, "POST", "https://auth.example.org/oauth/par", None, 1);
        let other_claims: Value = serde_json::from_slice(
            &decode_base64url(other.split('.').nth(1).expect("claims")).expect("claims"),
        )
        .expect("json");
        assert!(other_claims.get("nonce").is_none());
        assert_ne!(other_claims["jti"], claims["jti"]);
    }

    #[test]
    fn origins_and_endpoints_must_be_public_https_names() {
        assert_eq!(
            https_origin("https://PDS.example.org/").as_deref(),
            Some("https://pds.example.org")
        );
        for refused in [
            "http://pds.example.org",
            "https://10.0.0.1",
            "https://[::1]",
            "https://pds.local",
            "https://pds.example.org:8443",
            "https://pds.example.org/path",
            "https://user@pds.example.org",
            "https://localhost",
        ] {
            assert_eq!(https_origin(refused), None, "{refused}");
        }
        assert!(https_endpoint("https://auth.example.org/oauth/token").is_some());
        assert!(https_endpoint("https://127.0.0.1/oauth/token").is_none());
        assert!(https_endpoint("https://auth.internal/oauth/token").is_none());
        assert_eq!(
            document_url("did:plc:ewvi7nxzyoun6zhxrhs64oiz").as_deref(),
            Some("https://plc.directory/did:plc:ewvi7nxzyoun6zhxrhs64oiz")
        );
        assert_eq!(
            document_url("did:web:alice.dev").as_deref(),
            Some("https://alice.dev/.well-known/did.json")
        );
        assert_eq!(document_url("did:web:192.168.1.2"), None);
    }

    #[test]
    fn client_metadata_is_a_public_dpop_client_on_the_public_origin() {
        let mut service = ConnectionService::configure(
            Some("https://chat.example.org"),
            Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08"),
            Vec::new(),
        )
        .expect("service");
        assert_eq!(client_metadata(&service), None, "disabled by default");
        service.bluesky_enabled = true;
        let document = client_metadata(&service).expect("metadata");
        assert_eq!(
            document["client_id"],
            "https://chat.example.org/api/connections/bluesky/client-metadata.json"
        );
        assert_eq!(document["client_uri"], "https://chat.example.org/");
        assert_eq!(
            document["redirect_uris"][0],
            "https://chat.example.org/api/v1/connections/bluesky/callback"
        );
        assert_eq!(document["dpop_bound_access_tokens"], true);
        assert_eq!(document["token_endpoint_auth_method"], "none");
        assert_eq!(document["scope"], "atproto");
    }
}
