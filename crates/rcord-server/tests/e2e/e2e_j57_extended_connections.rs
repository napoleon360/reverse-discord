use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, Method as Verb, StatusCode as Code, Uri};
use axum::response::{IntoResponse, Response};
use axum::{Json, Router};
use base64::Engine;
use futures_util::{SinkExt, StreamExt};
use p256::ecdsa::signature::Verifier;
use p256::ecdsa::{Signature, VerifyingKey};
use rcord_db::Db;
use rcord_proto::connections::ConnectionProvider;
use rcord_proto::e2ee::{decode_base64url, encode_base64url};
use rcord_proto::ids::{Snowflake, SnowflakeGenerator, UserId};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::connections::dns::{encode_answer, question_of, Record, Resolver};
use rcord_server::connections::{Column, ConnectionService, Credentials};
use rcord_server::state::AppState;
use rcord_server::storage::unfurl::{Network, Outbound};
use reqwest::header::{CACHE_CONTROL, COOKIE, HOST, LOCATION, ORIGIN, SET_COOKIE};
use reqwest::{Client, Method, StatusCode, Url};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;
type Shared = Arc<Mutex<Fake>>;
type Zone = Arc<Mutex<HashMap<(String, u16), Vec<Record>>>>;
type Stored = (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    String,
);

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const PASSWORD: &str = "j57 connexions etendues";
const ENC_KEY: &str = "57a2c9b8e1d7a6053c2b1e9f8a7d6c5b4a3928170f6e5d4c3b2a1908f7e6d5c4b";
const TOTP_KEY: &str = "j57 extended connections stage totp sealing key 0123456789abcdef";
const REDDIT_OWNER: &str = "rcord_ops";
const ISSUER: &str = "https://auth.bsky-fake.net";
const PDS: &str = "https://pds.alice-host.net";
const ALICE_HANDLE: &str = "alice.bsky.social";
const ALICE_DID: &str = "did:plc:ewvi7nxzyoun6zhxrhs64oiz";
const DAVE_HANDLE: &str = "dave.web-did.net";
const DAVE_DID: &str = "did:web:dave.web-did.net";
const CAROL_HANDLE: &str = "carol.web-handle.net";
const CAROL_DID: &str = "did:plc:cccccccccccccccccccccccc";
const MALLORY_HANDLE: &str = "mallory.bsky.social";
const MALLORY_DID: &str = "did:plc:aaaaaaaaaaaaaaaaaaaaaaaa";
const EVE_HANDLE: &str = "eve.bsky.social";
const EVE_DID: &str = "did:plc:bbbbbbbbbbbbbbbbbbbbbbbb";
const YOUTUBE_CHANNEL: &str = "UC_x5XG1OV2P6uZZ5FSM9Ttw";
const EPIC_ACCOUNT: &str = "2d7fbb5b4bc7425bb0fd7f4d6a0b8f5c";
const CLIENTS: [(&str, &str, &str); 8] = [
    ("youtube", "yt-client", "yt-secret-value"),
    ("reddit", "reddit-client", "reddit-secret-value"),
    ("epic", "epic-client", "epic-secret-value"),
    ("battlenet", "bnet-client", "bnet-secret-value"),
    ("roblox", "roblox-client", "roblox-secret-value"),
    ("x", "x-client", "x-secret-value"),
    ("tiktok", "tiktok-key", "tiktok-secret-value"),
    ("anilist", "anilist-client", "anilist-secret-value"),
];
const PROVIDER_HOSTS: [&str; 23] = [
    "accounts.google.com",
    "oauth2.googleapis.com",
    "youtube.googleapis.com",
    "www.reddit.com",
    "oauth.reddit.com",
    "www.epicgames.com",
    "api.epicgames.dev",
    "oauth.battle.net",
    "apis.roblox.com",
    "x.com",
    "api.x.com",
    "www.tiktok.com",
    "open.tiktokapis.com",
    "anilist.co",
    "graphql.anilist.co",
    "plc.directory",
    "pds.alice-host.net",
    "auth.bsky-fake.net",
    "public.api.bsky.app",
    "carol.web-handle.net",
    "dave.web-did.net",
    "alice2.bsky.social",
    "ghost.bsky.social",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum YoutubeMode {
    Channel,
    Empty,
    Signup,
}

#[derive(Clone)]
struct Par {
    state: String,
    challenge: String,
    jkt: String,
    did: String,
    redirect: String,
}

struct Fake {
    public: String,
    used_codes: HashSet<String>,
    access: HashMap<String, &'static str>,
    refresh: HashMap<String, &'static str>,
    revoked: Vec<(&'static str, String)>,
    hits: HashMap<String, u32>,
    issued: u32,
    youtube: YoutubeMode,
    youtube_hidden: bool,
    battletag: String,
    x_username: String,
    failing_revoke: HashSet<&'static str>,
    nonce: String,
    nonce_challenges: u32,
    pars: HashMap<String, Par>,
    jkt_of: HashMap<String, String>,
    bsky_sub: Option<String>,
    dids: HashMap<String, (String, String)>,
}

impl Fake {
    fn new() -> Self {
        let dids = [
            (ALICE_DID, ALICE_HANDLE, PDS),
            (DAVE_DID, DAVE_HANDLE, PDS),
            (CAROL_DID, CAROL_HANDLE, PDS),
            (MALLORY_DID, MALLORY_HANDLE, "https://10.0.0.7"),
            (EVE_DID, "someone-else.bsky.social", PDS),
        ]
        .into_iter()
        .map(|(did, handle, pds)| (did.to_string(), (handle.to_string(), pds.to_string())))
        .collect();
        Self {
            public: String::new(),
            used_codes: HashSet::new(),
            access: HashMap::new(),
            refresh: HashMap::new(),
            revoked: Vec::new(),
            hits: HashMap::new(),
            issued: 0,
            youtube: YoutubeMode::Channel,
            youtube_hidden: false,
            battletag: "Gamer#1234".into(),
            x_username: "xdev_alice".into(),
            failing_revoke: HashSet::new(),
            nonce: "n-1".into(),
            nonce_challenges: 0,
            pars: HashMap::new(),
            jkt_of: HashMap::new(),
            bsky_sub: None,
            dids,
        }
    }

    fn hits_on(&self, host: &str) -> u32 {
        self.hits.get(host).copied().unwrap_or_default()
    }
}

struct Harness {
    http: String,
    gateway: String,
    client: Client,
    state: AppState,
    fake: Shared,
    fake_addr: SocketAddr,
    zone: Zone,
    files: PathBuf,
}

struct Account {
    token: String,
    id: Snowflake,
    username: String,
}

struct Flow {
    url: Url,
    cookie: Option<String>,
    state: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Setup {
    Full,
    Bare,
    PlainBluesky,
    Stage,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j57-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or_default()
}

fn config_in(root: &std::path::Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: String::new(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: rcord_server::config::DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: rcord_server::config::DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

fn s256(verifier: &str) -> String {
    encode_base64url(&Sha256::digest(verifier.as_bytes()))
}

fn client_of(provider: &str) -> (&'static str, &'static str) {
    CLIENTS
        .iter()
        .find(|(name, _, _)| *name == provider)
        .map(|(_, id, secret)| (*id, *secret))
        .expect("known provider")
}

fn basic_of(provider: &str) -> String {
    let (id, secret) = client_of(provider);
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(format!("{id}:{secret}"))
    )
}

fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

fn pairs_in(raw: &str) -> HashMap<String, String> {
    Url::parse(&format!("http://fake.test/?{raw}"))
        .map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default()
}

fn bearer_of(headers: &HeaderMap) -> String {
    header(headers, "authorization")
        .strip_prefix("Bearer ")
        .unwrap_or_default()
        .to_string()
}

fn refusal(code: Code, error: &str) -> Response {
    (code, Json(json!({ "error": error }))).into_response()
}

fn reddit_agent_ok(headers: &HeaderMap) -> bool {
    let agent = header(headers, "user-agent");
    agent.starts_with("web:rcord:") && agent.ends_with(&format!("(by /u/{REDDIT_OWNER})"))
}

fn client_ok(provider: &str, headers: &HeaderMap, form: &HashMap<String, String>) -> bool {
    let (id, secret) = client_of(provider);
    let field = |name: &str| form.get(name).map(String::as_str);
    match provider {
        "youtube" | "anilist" => {
            field("client_id") == Some(id) && field("client_secret") == Some(secret)
        }
        "tiktok" => field("client_key") == Some(id) && field("client_secret") == Some(secret),
        _ => header(headers, "authorization") == basic_of(provider),
    }
}

fn issue(fake: &mut Fake, provider: &'static str) -> Value {
    fake.issued += 1;
    let access = format!("{provider}-access-plaintext-{}", fake.issued);
    fake.access.insert(access.clone(), provider);
    if provider == "anilist" {
        return json!({ "access_token": access, "token_type": "Bearer", "expires_in": 31_536_000 });
    }
    let refresh = format!("{provider}-refresh-plaintext-{}", fake.issued);
    fake.refresh.insert(refresh.clone(), provider);
    json!({
        "access_token": access,
        "refresh_token": refresh,
        "token_type": "Bearer",
        "expires_in": 3_600,
    })
}

fn token(
    fake: &mut Fake,
    provider: &'static str,
    headers: &HeaderMap,
    form: &HashMap<String, String>,
) -> Response {
    if !client_ok(provider, headers, form) {
        return refusal(Code::UNAUTHORIZED, "invalid_client");
    }
    if provider == "reddit" && !reddit_agent_ok(headers) {
        return refusal(Code::TOO_MANY_REQUESTS, "unidentified client");
    }
    let field = |name: &str| form.get(name).cloned().unwrap_or_default();
    match field("grant_type").as_str() {
        "authorization_code" => {
            let code = field("code");
            let verifier = field("code_verifier");
            let expected = if provider == "tiktok" {
                hex::encode(Sha256::digest(verifier.as_bytes()))
            } else {
                s256(&verifier)
            };
            let redirect = format!("{}/api/v1/connections/{provider}/callback", fake.public);
            if field("redirect_uri") != redirect
                || code.strip_prefix("ok.") != Some(expected.as_str())
                || !fake.used_codes.insert(code)
            {
                return refusal(Code::BAD_REQUEST, "invalid_grant");
            }
            Json(issue(fake, provider)).into_response()
        }
        "refresh_token" => {
            let refresh = field("refresh_token");
            if fake.refresh.get(&refresh) != Some(&provider) {
                return refusal(Code::BAD_REQUEST, "invalid_grant");
            }
            fake.refresh.remove(&refresh);
            Json(issue(fake, provider)).into_response()
        }
        _ => refusal(Code::BAD_REQUEST, "unsupported_grant_type"),
    }
}

fn revoke(
    fake: &mut Fake,
    provider: &'static str,
    headers: &HeaderMap,
    form: &HashMap<String, String>,
) -> Response {
    let (id, secret) = client_of(provider);
    let field = |name: &str| form.get(name).map(String::as_str);
    let authenticated = match provider {
        "youtube" => true,
        "roblox" => field("client_id") == Some(id) && field("client_secret") == Some(secret),
        "tiktok" => field("client_key") == Some(id) && field("client_secret") == Some(secret),
        _ => header(headers, "authorization") == basic_of(provider),
    };
    if !authenticated {
        return refusal(Code::UNAUTHORIZED, "invalid_client");
    }
    if fake.failing_revoke.contains(provider) {
        return refusal(Code::INTERNAL_SERVER_ERROR, "unavailable");
    }
    let token = field("token").unwrap_or_default().to_string();
    fake.access.remove(&token);
    fake.refresh.remove(&token);
    fake.revoked.push((provider, token));
    Json(json!({})).into_response()
}

fn signed_in(fake: &Fake, provider: &str, headers: &HeaderMap) -> bool {
    fake.access.get(&bearer_of(headers)) == Some(&provider)
}

fn oauth_authorize(query: &HashMap<String, String>, issuer: Option<&str>) -> Response {
    let Some(redirect) = query.get("redirect_uri") else {
        return refusal(Code::BAD_REQUEST, "redirect_uri");
    };
    let Ok(mut back) = Url::parse(redirect) else {
        return refusal(Code::BAD_REQUEST, "redirect_uri");
    };
    let challenge = query.get("code_challenge").cloned().unwrap_or_default();
    {
        let mut pairs = back.query_pairs_mut();
        pairs
            .append_pair("code", &format!("ok.{challenge}"))
            .append_pair("state", query.get("state").map_or("", String::as_str));
        if let Some(issuer) = issuer {
            pairs.append_pair("iss", issuer);
        }
    }
    (Code::FOUND, [("location", back.to_string())]).into_response()
}

fn dpop_proof(headers: &HeaderMap, url: &str) -> Option<(String, Option<String>)> {
    let proof = header(headers, "dpop");
    let mut parts = proof.split('.');
    let (head, payload, signature) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let jose: Value = serde_json::from_slice(&decode_base64url(head)?).ok()?;
    if jose["typ"] != "dpop+jwt" || jose["alg"] != "ES256" || jose["jwk"].get("d").is_some() {
        return None;
    }
    let mut point = vec![4u8];
    point.extend(decode_base64url(jose["jwk"]["x"].as_str()?)?);
    point.extend(decode_base64url(jose["jwk"]["y"].as_str()?)?);
    let key = VerifyingKey::from_sec1_bytes(&point).ok()?;
    let signature = Signature::from_slice(&decode_base64url(signature)?).ok()?;
    key.verify(format!("{head}.{payload}").as_bytes(), &signature)
        .ok()?;
    let claims: Value = serde_json::from_slice(&decode_base64url(payload)?).ok()?;
    let fresh = claims["iat"]
        .as_i64()
        .is_some_and(|iat| (iat - now_secs()).abs() <= 300);
    let identified = claims["jti"].as_str().is_some_and(|jti| !jti.is_empty());
    if claims["htm"] != "POST"
        || claims["htu"] != url
        || claims.get("ath").is_some()
        || !fresh
        || !identified
    {
        return None;
    }
    Some((
        format!("{}.{}", jose["jwk"]["x"], jose["jwk"]["y"]),
        claims["nonce"].as_str().map(str::to_string),
    ))
}

fn use_nonce(fake: &mut Fake) -> Response {
    fake.nonce_challenges += 1;
    (
        Code::BAD_REQUEST,
        [("dpop-nonce", fake.nonce.clone())],
        Json(json!({
            "error": "use_dpop_nonce",
            "error_description": "Authorization server requires nonce in DPoP proof"
        })),
    )
        .into_response()
}

fn checked_proof(
    fake: &mut Fake,
    headers: &HeaderMap,
    path: &str,
) -> Result<String, Box<Response>> {
    let Some((jkt, nonce)) = dpop_proof(headers, &format!("{ISSUER}{path}")) else {
        return Err(Box::new(refusal(Code::BAD_REQUEST, "invalid_dpop_proof")));
    };
    if nonce.as_deref() != Some(fake.nonce.as_str()) {
        return Err(Box::new(use_nonce(fake)));
    }
    Ok(jkt)
}

fn par(fake: &mut Fake, headers: &HeaderMap, form: &HashMap<String, String>) -> Response {
    let jkt = match checked_proof(fake, headers, "/oauth/par") {
        Ok(jkt) => jkt,
        Err(answer) => return *answer,
    };
    let field = |name: &str| form.get(name).cloned().unwrap_or_default();
    let client = format!(
        "{}/api/connections/bluesky/client-metadata.json",
        fake.public
    );
    let redirect = format!("{}/api/v1/connections/bluesky/callback", fake.public);
    let did = fake
        .dids
        .iter()
        .find(|(_, (handle, _))| *handle == field("login_hint"))
        .map(|(did, _)| did.clone())
        .unwrap_or_default();
    if field("client_id") != client
        || field("redirect_uri") != redirect
        || field("response_type") != "code"
        || field("code_challenge_method") != "S256"
        || field("scope") != "atproto"
        || field("state").is_empty()
        || field("code_challenge").is_empty()
        || did.is_empty()
        || form.contains_key("client_secret")
    {
        return refusal(Code::BAD_REQUEST, "invalid_request");
    }
    let request_uri = format!(
        "urn:ietf:params:oauth:request_uri:req-{}",
        fake.pars.len() + 1
    );
    fake.pars.insert(
        request_uri.clone(),
        Par {
            state: field("state"),
            challenge: field("code_challenge"),
            jkt,
            did,
            redirect,
        },
    );
    let current = fake.nonce.clone();
    fake.nonce = format!("{current}-next");
    (
        Code::CREATED,
        [("dpop-nonce", current)],
        Json(json!({ "request_uri": request_uri, "expires_in": 299 })),
    )
        .into_response()
}

fn bsky_authorize(fake: &Fake, query: &HashMap<String, String>) -> Response {
    let client = format!(
        "{}/api/connections/bluesky/client-metadata.json",
        fake.public
    );
    if query.get("client_id") != Some(&client) {
        return refusal(Code::BAD_REQUEST, "client_id");
    }
    let Some(par) = query
        .get("request_uri")
        .and_then(|request| fake.pars.get(request))
    else {
        return refusal(Code::BAD_REQUEST, "request_uri");
    };
    let mut forward = HashMap::new();
    forward.insert("redirect_uri".to_string(), par.redirect.clone());
    forward.insert("state".to_string(), par.state.clone());
    forward.insert("code_challenge".to_string(), par.challenge.clone());
    oauth_authorize(&forward, Some(ISSUER))
}

fn bsky_token(fake: &mut Fake, headers: &HeaderMap, form: &HashMap<String, String>) -> Response {
    let jkt = match checked_proof(fake, headers, "/oauth/token") {
        Ok(jkt) => jkt,
        Err(answer) => return *answer,
    };
    let field = |name: &str| form.get(name).cloned().unwrap_or_default();
    let code = field("code");
    let challenge = s256(&field("code_verifier"));
    let found = fake
        .pars
        .values()
        .find(|par| code.strip_prefix("ok.") == Some(par.challenge.as_str()))
        .cloned();
    let Some(par) = found else {
        return refusal(Code::BAD_REQUEST, "invalid_grant");
    };
    let client = format!(
        "{}/api/connections/bluesky/client-metadata.json",
        fake.public
    );
    if field("grant_type") != "authorization_code"
        || par.challenge != challenge
        || par.jkt != jkt
        || field("client_id") != client
        || field("redirect_uri") != par.redirect
        || !fake.used_codes.insert(code)
    {
        return refusal(Code::BAD_REQUEST, "invalid_grant");
    }
    fake.issued += 1;
    let access = format!("bsky-access-plaintext-{}", fake.issued);
    let refresh = format!("bsky-refresh-plaintext-{}", fake.issued);
    fake.jkt_of.insert(access.clone(), jkt.clone());
    fake.jkt_of.insert(refresh.clone(), jkt);
    let sub = fake.bsky_sub.clone().unwrap_or(par.did);
    (
        [("dpop-nonce", fake.nonce.clone())],
        Json(json!({
            "access_token": access,
            "token_type": "DPoP",
            "refresh_token": refresh,
            "expires_in": 900,
            "scope": "atproto",
            "sub": sub,
        })),
    )
        .into_response()
}

fn bsky_revoke(fake: &mut Fake, headers: &HeaderMap, form: &HashMap<String, String>) -> Response {
    let jkt = match checked_proof(fake, headers, "/oauth/revoke") {
        Ok(jkt) => jkt,
        Err(answer) => return *answer,
    };
    let token = form.get("token").cloned().unwrap_or_default();
    if fake.jkt_of.get(&token) == Some(&jkt) {
        fake.jkt_of.remove(&token);
        fake.revoked.push(("bluesky", token));
    }
    Json(json!({})).into_response()
}

fn did_document(fake: &Fake, did: &str) -> Response {
    match fake.dids.get(did) {
        Some((handle, pds)) => Json(json!({
            "@context": ["https://www.w3.org/ns/did/v1"],
            "id": did,
            "alsoKnownAs": [format!("at://{handle}")],
            "verificationMethod": [],
            "service": [{
                "id": "#atproto_pds",
                "type": "AtprotoPersonalDataServer",
                "serviceEndpoint": pds,
            }],
        }))
        .into_response(),
        None => (
            Code::NOT_FOUND,
            Json(json!({ "message": format!("DID not registered: {did}") })),
        )
            .into_response(),
    }
}

fn server_metadata() -> Value {
    json!({
        "issuer": ISSUER,
        "authorization_endpoint": format!("{ISSUER}/oauth/authorize"),
        "token_endpoint": format!("{ISSUER}/oauth/token"),
        "pushed_authorization_request_endpoint": format!("{ISSUER}/oauth/par"),
        "revocation_endpoint": format!("{ISSUER}/oauth/revoke"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none", "private_key_jwt"],
        "token_endpoint_auth_signing_alg_values_supported": ["ES256"],
        "scopes_supported": ["atproto", "transition:generic"],
        "authorization_response_iss_parameter_supported": true,
        "require_pushed_authorization_requests": true,
        "dpop_signing_alg_values_supported": ["ES256"],
        "client_id_metadata_document_supported": true,
    })
}

fn identity(
    fake: &mut Fake,
    host: &str,
    path: &str,
    headers: &HeaderMap,
    query: &HashMap<String, String>,
    body: &[u8],
) -> Option<Response> {
    let answer = match (host, path) {
        ("youtube.googleapis.com", "/youtube/v3/channels") => {
            if !signed_in(fake, "youtube", headers)
                || query.get("mine").map(String::as_str) != Some("true")
            {
                return Some(refusal(Code::UNAUTHORIZED, "authorizationRequired"));
            }
            match fake.youtube {
                YoutubeMode::Channel => Json(json!({
                    "kind": "youtube#channelListResponse",
                    "items": [{
                        "id": YOUTUBE_CHANNEL,
                        "snippet": {
                            "title": "Chaîne d’Alice",
                            "customUrl": "@alicechannel",
                            "publishedAt": "2015-06-01T10:00:00Z",
                        },
                        "statistics": {
                            "subscriberCount": "1234",
                            "hiddenSubscriberCount": fake.youtube_hidden,
                        },
                    }],
                }))
                .into_response(),
                YoutubeMode::Empty => {
                    Json(json!({ "kind": "youtube#channelListResponse", "items": [] }))
                        .into_response()
                }
                YoutubeMode::Signup => (
                    Code::UNAUTHORIZED,
                    Json(json!({ "error": { "errors": [{ "reason": "youtubeSignupRequired" }] } })),
                )
                    .into_response(),
            }
        }
        ("oauth.reddit.com", "/api/v1/me") => {
            if !reddit_agent_ok(headers) {
                return Some(refusal(Code::TOO_MANY_REQUESTS, "unidentified client"));
            }
            if !signed_in(fake, "reddit", headers) {
                return Some(refusal(Code::UNAUTHORIZED, "unauthorized"));
            }
            Json(json!({ "id": "1w72", "name": "spez_fan", "created_utc": 1_118_030_400.0 }))
                .into_response()
        }
        ("oauth.battle.net", "/userinfo") => {
            if !signed_in(fake, "battlenet", headers) {
                return Some(refusal(Code::UNAUTHORIZED, "invalid_token"));
            }
            Json(json!({ "sub": "123456789", "id": 123_456_789, "battletag": fake.battletag }))
                .into_response()
        }
        ("apis.roblox.com", "/oauth/v1/userinfo") => {
            if !signed_in(fake, "roblox", headers) {
                return Some(refusal(Code::UNAUTHORIZED, "invalid_token"));
            }
            Json(json!({
                "sub": "1516563360",
                "name": "Builder",
                "nickname": "Builder",
                "preferred_username": "builderman",
                "created_at": 1_584_664_617,
                "profile": "https://www.roblox.com/users/1516563360/profile",
            }))
            .into_response()
        }
        ("api.x.com", "/2/users/me") => {
            if !signed_in(fake, "x", headers) {
                return Some(refusal(Code::UNAUTHORIZED, "Unauthorized"));
            }
            Json(json!({ "data": {
                "id": "2244994945",
                "username": fake.x_username,
                "name": "Alice X",
                "created_at": "2013-12-14T04:35:55.000Z",
                "public_metrics": { "followers_count": 570 },
            }}))
            .into_response()
        }
        ("open.tiktokapis.com", "/v2/user/info/") => {
            if !signed_in(fake, "tiktok", headers) {
                return Some(
                    Json(json!({ "data": {}, "error": { "code": "access_token_invalid" } }))
                        .into_response(),
                );
            }
            Json(json!({
                "data": { "user": { "open_id": "-000A1b2C3d_4e", "display_name": "Créatrice" } },
                "error": { "code": "ok", "message": "", "log_id": "j57" },
            }))
            .into_response()
        }
        ("graphql.anilist.co", "/") => {
            let query: Value = serde_json::from_slice(body).unwrap_or_default();
            if !signed_in(fake, "anilist", headers)
                || !query["query"]
                    .as_str()
                    .is_some_and(|text| text.contains("Viewer"))
            {
                return Some(refusal(Code::BAD_REQUEST, "Invalid token"));
            }
            Json(json!({ "data": { "Viewer": { "id": 5136, "name": "AliceAni", "createdAt": 1_590_000_000 } } }))
                .into_response()
        }
        ("api.epicgames.dev", "/epic/id/v2/accounts") => {
            if !signed_in(fake, "epic", headers)
                || query.get("accountId").map(String::as_str) != Some(EPIC_ACCOUNT)
            {
                return Some(refusal(
                    Code::UNAUTHORIZED,
                    "errors.com.epicgames.unauthorized",
                ));
            }
            Json(json!([{ "accountId": EPIC_ACCOUNT, "displayName": "Jonesy Épique" }]))
                .into_response()
        }
        _ => return None,
    };
    Some(answer)
}

async fn dispatch(
    State(fake): State<Shared>,
    method: Verb,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut fake = fake.lock().expect("fake");
    let host = header(&headers, "host")
        .split(':')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    *fake.hits.entry(host.clone()).or_default() += 1;
    let path = uri.path().to_string();
    let query = pairs_in(uri.query().unwrap_or_default());
    let form = pairs_in(&String::from_utf8_lossy(&body));
    if method == Verb::GET {
        let authorize = matches!(
            (host.as_str(), path.as_str()),
            ("accounts.google.com", "/o/oauth2/v2/auth")
                | ("www.reddit.com", "/api/v1/authorize")
                | ("www.epicgames.com", "/id/authorize")
                | ("oauth.battle.net", "/authorize")
                | ("apis.roblox.com", "/oauth/v1/authorize")
                | ("x.com", "/i/oauth2/authorize")
                | ("www.tiktok.com", "/v2/auth/authorize/")
                | ("anilist.co", "/api/v2/oauth/authorize")
        );
        if authorize {
            return oauth_authorize(&query, None);
        }
    }
    if let Some(answer) = identity(&mut fake, &host, &path, &headers, &query, &body) {
        return answer;
    }
    match (host.as_str(), method.as_str(), path.as_str()) {
        ("oauth2.googleapis.com", "POST", "/token") => token(&mut fake, "youtube", &headers, &form),
        ("oauth2.googleapis.com", "POST", "/revoke") => {
            revoke(&mut fake, "youtube", &headers, &form)
        }
        ("www.reddit.com", "POST", "/api/v1/access_token") => {
            token(&mut fake, "reddit", &headers, &form)
        }
        ("www.reddit.com", "POST", "/api/v1/revoke_token") => {
            if !reddit_agent_ok(&headers) {
                return refusal(Code::TOO_MANY_REQUESTS, "unidentified client");
            }
            revoke(&mut fake, "reddit", &headers, &form)
        }
        ("api.epicgames.dev", "POST", "/epic/oauth/v2/token") => {
            token(&mut fake, "epic", &headers, &form)
        }
        ("api.epicgames.dev", "POST", "/epic/oauth/v2/revoke") => {
            revoke(&mut fake, "epic", &headers, &form)
        }
        ("api.epicgames.dev", "POST", "/epic/oauth/v2/tokenInfo") => {
            let token = form.get("token").cloned().unwrap_or_default();
            let active = fake.access.get(&token) == Some(&"epic");
            Json(json!({ "active": active, "account_id": EPIC_ACCOUNT, "token_type": "bearer" }))
                .into_response()
        }
        ("oauth.battle.net", "POST", "/token") => token(&mut fake, "battlenet", &headers, &form),
        ("apis.roblox.com", "POST", "/oauth/v1/token") => {
            token(&mut fake, "roblox", &headers, &form)
        }
        ("apis.roblox.com", "POST", "/oauth/v1/token/revoke") => {
            revoke(&mut fake, "roblox", &headers, &form)
        }
        ("api.x.com", "POST", "/2/oauth2/token") => token(&mut fake, "x", &headers, &form),
        ("api.x.com", "POST", "/2/oauth2/revoke") => revoke(&mut fake, "x", &headers, &form),
        ("open.tiktokapis.com", "POST", "/v2/oauth/token/") => {
            token(&mut fake, "tiktok", &headers, &form)
        }
        ("open.tiktokapis.com", "POST", "/v2/oauth/revoke/") => {
            revoke(&mut fake, "tiktok", &headers, &form)
        }
        ("anilist.co", "POST", "/api/v2/oauth/token") => {
            token(&mut fake, "anilist", &headers, &form)
        }
        ("plc.directory", "GET", did) => did_document(&fake, did.trim_start_matches('/')),
        ("dave.web-did.net", "GET", "/.well-known/did.json") => did_document(&fake, DAVE_DID),
        ("carol.web-handle.net", "GET", "/.well-known/atproto-did") => {
            format!("{CAROL_DID}\n").into_response()
        }
        ("pds.alice-host.net", "GET", "/.well-known/oauth-protected-resource") => Json(json!({
            "resource": PDS,
            "authorization_servers": [ISSUER],
            "scopes_supported": [],
            "bearer_methods_supported": ["header"],
        }))
        .into_response(),
        ("auth.bsky-fake.net", "GET", "/.well-known/oauth-authorization-server") => {
            Json(server_metadata()).into_response()
        }
        ("auth.bsky-fake.net", "GET", "/oauth/authorize") => bsky_authorize(&fake, &query),
        ("auth.bsky-fake.net", "POST", "/oauth/par") => par(&mut fake, &headers, &form),
        ("auth.bsky-fake.net", "POST", "/oauth/token") => bsky_token(&mut fake, &headers, &form),
        ("auth.bsky-fake.net", "POST", "/oauth/revoke") => bsky_revoke(&mut fake, &headers, &form),
        ("public.api.bsky.app", "GET", "/xrpc/app.bsky.actor.getProfile") => {
            let actor = query.get("actor").cloned().unwrap_or_default();
            match fake.dids.get(&actor) {
                Some((handle, _)) => Json(json!({
                    "did": actor,
                    "handle": handle,
                    "displayName": "Alice",
                    "followersCount": 42,
                    "createdAt": "2023-04-12T04:53:57.057Z",
                }))
                .into_response(),
                None => (
                    Code::BAD_REQUEST,
                    Json(json!({ "error": "InvalidRequest", "message": "Profile not found" })),
                )
                    .into_response(),
            }
        }
        _ => refusal(Code::NOT_FOUND, "not_found"),
    }
}

async fn spawn_fake(fake: Shared) -> SocketAddr {
    let app = Router::new().fallback(dispatch).with_state(fake);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("fake port");
    let addr = listener.local_addr().expect("fake address");
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    addr
}

async fn spawn_dns(zone: Zone) -> SocketAddr {
    let socket = UdpSocket::bind("127.0.0.1:0").await.expect("dns port");
    let addr = socket.local_addr().expect("dns address");
    tokio::spawn(async move {
        let mut buffer = [0u8; 1500];
        loop {
            let Ok((read, peer)) = socket.recv_from(&mut buffer).await else {
                return;
            };
            let query = &buffer[..read];
            let Some((name, kind)) = question_of(query) else {
                continue;
            };
            let records = zone
                .lock()
                .expect("zone")
                .get(&(name, kind))
                .cloned()
                .unwrap_or_default();
            let code = if records.is_empty() { 3 } else { 0 };
            if let Some(reply) = encode_answer(query, &records, code, false) {
                let _ = socket.send_to(&reply, peer).await;
            }
        }
    });
    addr
}

fn txt(zone: &Zone, handle: &str, did: &str) {
    zone.lock().expect("zone").insert(
        (format!("_atproto.{handle}"), 16),
        vec![Record::Text(format!("did={did}"))],
    );
}

fn credentials() -> Vec<(ConnectionProvider, Credentials)> {
    CLIENTS
        .iter()
        .map(|(name, id, secret)| {
            (
                ConnectionProvider::parse(name).expect("provider"),
                Credentials {
                    client_id: (*id).into(),
                    client_secret: (*secret).into(),
                },
            )
        })
        .collect()
}

async fn spawn(label: &str, setup: Setup) -> Harness {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    spawn_on(label, setup, listener, None).await
}

async fn spawn_on(
    label: &str,
    setup: Setup,
    listener: TcpListener,
    ui: Option<PathBuf>,
) -> Harness {
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let addr = listener.local_addr().expect("local address");
    let http = format!("http://{addr}");
    let fake: Shared = Arc::new(Mutex::new(Fake::new()));
    fake.lock().expect("fake").public = http.clone();
    let zone: Zone = Arc::new(Mutex::new(HashMap::new()));
    txt(&zone, ALICE_HANDLE, ALICE_DID);
    txt(&zone, DAVE_HANDLE, DAVE_DID);
    txt(&zone, MALLORY_HANDLE, MALLORY_DID);
    txt(&zone, EVE_HANDLE, EVE_DID);
    let fake_addr = spawn_fake(Arc::clone(&fake)).await;
    let dns_addr = spawn_dns(Arc::clone(&zone)).await;
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy {
        ui_dir: ui,
        ..HttpPolicy::default()
    });
    if setup == Setup::Stage {
        state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    }
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    state.outbound = Arc::new(Outbound::new(Network::pinned(
        PROVIDER_HOSTS.map(|host| (host, fake_addr)),
    )));
    let mut service = if setup == Setup::Bare {
        ConnectionService::default()
    } else {
        ConnectionService::configure(Some(&http), Some(ENC_KEY), credentials())
            .expect("connection service")
    };
    if setup != Setup::Bare {
        service.bluesky_enabled = true;
        service.atproto_plain_origin = setup != Setup::PlainBluesky;
        service.reddit_owner = Some(REDDIT_OWNER.into());
        service.dns = Resolver::new(Some(dns_addr));
    }
    state.connections = Arc::new(service);
    let app = rcord_server::app::router(state.clone());
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    Harness {
        gateway: format!("ws://{addr}/gateway"),
        http,
        client: Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .expect("client"),
        state,
        fake,
        fake_addr,
        zone,
        files,
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

fn query_value(url: &Url, name: &str) -> Option<String> {
    url.query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

fn claim_code_in(page: &str) -> String {
    let start = page.find("<code data-claim-code>").expect("claim code") + 22;
    let end = start + page[start..].find("</code>").expect("code end");
    page[start..end].to_string()
}

impl Harness {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, self.url(path));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, Some(&account.token), None)
            .await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, Some(&account.token), Some(body))
            .await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, Some(&account.token), Some(body))
            .await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, Some(&account.token), None)
            .await
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .call(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: id_of(&body["user"]["id"]),
            username: username.to_string(),
        }
    }

    async fn guild_with(&self, owner: &Account, members: &[&Account]) {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": "QG" })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = id_of(&guild["id"]);
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), member, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
    }

    async fn page(
        &self,
        url: &str,
        cookie: Option<&str>,
    ) -> (StatusCode, String, reqwest::header::HeaderMap) {
        let mut request = self.client.get(url);
        if let Some(cookie) = cookie {
            request = request.header(COOKIE, cookie);
        }
        let response = request.send().await.expect("page request");
        let status = response.status();
        let headers = response.headers().clone();
        let body = response.text().await.expect("page body");
        (status, body, headers)
    }

    async fn authorize(
        &self,
        account: &Account,
        provider: &str,
        body: Value,
    ) -> (StatusCode, Value, reqwest::header::HeaderMap) {
        let response = self
            .client
            .post(self.url(&format!("/users/@me/connections/{provider}/authorize")))
            .bearer_auth(&account.token)
            .json(&body)
            .send()
            .await
            .expect("authorize request");
        let status = response.status();
        let headers = response.headers().clone();
        let text = response.text().await.expect("authorize body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
            headers,
        )
    }

    async fn begin(&self, account: &Account, provider: &str, body: Value) -> Flow {
        let desktop = body["desktop"] == true;
        let (status, authorized, headers) = self.authorize(account, provider, body).await;
        assert_eq!(status, StatusCode::OK, "authorize {provider}: {authorized}");
        assert_eq!(authorized["code_required"], desktop);
        assert_eq!(
            headers.get(CACHE_CONTROL).and_then(|v| v.to_str().ok()),
            Some("no-store")
        );
        let url = Url::parse(authorized["url"].as_str().expect("provider url")).expect("url");
        assert_eq!(url.scheme(), "https", "{url}");
        assert!(!url.as_str().contains("ticket"), "{url}");
        let cookie = headers
            .get(SET_COOKIE)
            .and_then(|value| value.to_str().ok())
            .map(|raw| {
                assert!(
                    raw.contains("HttpOnly") && raw.contains("SameSite=Lax"),
                    "{raw}"
                );
                assert!(raw.contains("Path=/api/v1/connections/"), "{raw}");
                raw.split(';').next().expect("pair").to_string()
            });
        assert_eq!(
            cookie.is_none(),
            desktop,
            "a binding cookie for web flows only"
        );
        let state = if provider == "bluesky" {
            let request = query_value(&url, "request_uri").expect("request_uri");
            assert!(
                query_value(&url, "state").is_none(),
                "PAR keeps the state server side"
            );
            self.fake
                .lock()
                .expect("fake")
                .pars
                .get(&request)
                .expect("pushed request")
                .state
                .clone()
        } else {
            query_value(&url, "state").expect("state")
        };
        Flow { url, cookie, state }
    }

    async fn consent(&self, flow: &Flow) -> String {
        let target = format!(
            "http://{}{}?{}",
            self.fake_addr,
            flow.url.path(),
            flow.url.query().unwrap_or_default()
        );
        let response = self
            .client
            .get(target)
            .header(HOST, flow.url.host_str().expect("host"))
            .send()
            .await
            .expect("consent");
        assert_eq!(response.status(), StatusCode::FOUND, "{}", flow.url);
        let location = response
            .headers()
            .get(LOCATION)
            .and_then(|value| value.to_str().ok())
            .expect("callback location")
            .to_string();
        let back = Url::parse(&location).expect("callback url");
        assert_eq!(
            query_value(&back, "state").as_deref(),
            Some(flow.state.as_str()),
            "the provider echoes the signed state"
        );
        location
    }

    async fn approve(&self, flow: &Flow) -> (StatusCode, String) {
        let callback = self.consent(flow).await;
        assert!(callback.starts_with(&self.http), "{callback}");
        let (status, body, _) = self.page(&callback, flow.cookie.as_deref()).await;
        (status, body)
    }

    async fn link_with(&self, account: &Account, provider: &str, body: Value) -> Value {
        let flow = self.begin(account, provider, body).await;
        let (status, page) = self.approve(&flow).await;
        assert_eq!(status, StatusCode::OK, "{provider}: {page}");
        assert!(page.contains("data-outcome=\"linked\""), "{page}");
        self.connection(account, provider).await
    }

    async fn link(&self, account: &Account, provider: &str) -> Value {
        self.link_with(account, provider, json!({})).await
    }

    async fn connection(&self, account: &Account, provider: &str) -> Value {
        let (_, list) = self.get("/users/@me/connections", account).await;
        list.as_array()
            .expect("connections")
            .iter()
            .find(|connection| connection["provider"] == provider)
            .cloned()
            .unwrap_or(Value::Null)
    }

    async fn stored(&self, provider: &str) -> Vec<Stored> {
        sqlx::query_as::<_, Stored>(
            "SELECT access_token, refresh_token, dpop_key, session, user_id, external_id
             FROM user_connections WHERE provider = ?",
        )
        .bind(provider)
        .fetch_all(&self.state.db.pool)
        .await
        .expect("stored tokens")
    }

    fn open(&self, provider: &str, row: &Stored, column: Column, sealed: &str) -> Option<String> {
        self.state.connections.open_token(
            UserId::from_u64(row.4 as u64),
            ConnectionProvider::parse(provider).expect("provider"),
            column,
            &row.5,
            sealed,
        )
    }

    async fn cleanup(&self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

async fn next_frame(socket: &mut Socket) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("gateway frame before timeout")
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).expect("gateway json");
        }
    }
}

async fn next_dispatch(socket: &mut Socket, event: &str) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event {
            return frame["d"].clone();
        }
    }
}

async fn connect_as(harness: &Harness, account: &Account) -> Socket {
    let (mut socket, _) = connect_async(&harness.gateway)
        .await
        .expect("gateway upgrade");
    let hello = next_frame(&mut socket).await;
    assert_eq!(hello["op"], OP_HELLO);
    let frame = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("identify");
    next_dispatch(&mut socket, "READY").await;
    socket
}

#[tokio::test]
async fn oauth_providers_link_with_exact_formats_and_column_sealed_tokens() {
    let harness = spawn("oauth", Setup::Full).await;
    let alice = harness.register("alice_j57").await;
    let expected = [
        (
            "youtube",
            "Chaîne d’Alice",
            YOUTUBE_CHANNEL,
            Some("https://www.youtube.com/channel/UC_x5XG1OV2P6uZZ5FSM9Ttw"),
        ),
        (
            "reddit",
            "u/spez_fan",
            "1w72",
            Some("https://www.reddit.com/user/spez_fan"),
        ),
        ("epic", "Jonesy Épique", EPIC_ACCOUNT, None),
        ("battlenet", "Gamer#1234", "123456789", None),
        (
            "roblox",
            "builderman",
            "1516563360",
            Some("https://www.roblox.com/users/1516563360/profile"),
        ),
        (
            "x",
            "@xdev_alice",
            "2244994945",
            Some("https://x.com/xdev_alice"),
        ),
        ("tiktok", "Créatrice", "-000A1b2C3d_4e", None),
        (
            "anilist",
            "AliceAni",
            "5136",
            Some("https://anilist.co/user/AliceAni"),
        ),
    ];
    for (provider, name, external, profile) in expected {
        let flow = harness.begin(&alice, provider, json!({})).await;
        let challenge = query_value(&flow.url, "code_challenge").expect("PKCE challenge");
        assert_eq!(
            query_value(&flow.url, "code_challenge_method").as_deref(),
            Some("S256")
        );
        assert!(!challenge.is_empty());
        assert!(!flow.url.as_str().contains("secret-value"), "{}", flow.url);
        assert_eq!(
            query_value(&flow.url, "redirect_uri"),
            Some(format!(
                "{}/api/v1/connections/{provider}/callback",
                harness.http
            ))
        );
        let (status, page) = harness.approve(&flow).await;
        assert_eq!(status, StatusCode::OK, "{provider}: {page}");
        assert!(page.contains("data-outcome=\"linked\""), "{page}");
        let connection = harness.connection(&alice, provider).await;
        assert_eq!(connection["name"], name, "{provider}");
        assert_eq!(connection["external_id"], external, "{provider}");
        assert_eq!(connection["verified"], true);
        assert_eq!(connection["refreshable"], true);
        match profile {
            Some(url) => assert_eq!(connection["profile_url"], url, "{provider}"),
            None => assert!(connection["profile_url"].is_null(), "{provider}"),
        }
    }
    let youtube = harness.connection(&alice, "youtube").await;
    assert_eq!(youtube["metadata"]["followers"], 1234);
    assert_eq!(youtube["metadata"]["member_since"], 1_433_152_800);
    let reddit = harness.connection(&alice, "reddit").await;
    assert_eq!(reddit["metadata"]["member_since"], 1_118_030_400);
    let x = harness.connection(&alice, "x").await;
    assert_eq!(x["metadata"]["followers"], 570);
    let tiktok = harness.connection(&alice, "tiktok").await;
    assert!(
        tiktok["metadata"]
            .as_object()
            .is_none_or(|meta| meta.is_empty()),
        "{tiktok}"
    );
    for (provider, _, _) in CLIENTS {
        let rows = harness.stored(provider).await;
        assert_eq!(rows.len(), 1, "{provider}");
        let row = &rows[0];
        let access = row.0.as_deref().expect("sealed access token");
        assert!(access.starts_with("enc2:"), "{provider}: {access}");
        assert!(!access.contains("plaintext"));
        let plain = harness
            .open(provider, row, Column::Access, access)
            .expect("the access token opens in its own column");
        assert!(plain.starts_with(&format!("{provider}-access-plaintext-")));
        assert_eq!(
            harness.open(provider, row, Column::Refresh, access),
            None,
            "{provider}: the access column cannot be read as the refresh column"
        );
        assert_eq!(harness.open(provider, row, Column::Dpop, access), None);
        match row.1.as_deref() {
            Some(refresh) => {
                assert!(refresh.starts_with("enc2:"));
                assert!(harness
                    .open(provider, row, Column::Refresh, refresh)
                    .is_some_and(|text| text.contains("refresh-plaintext")));
                assert_eq!(harness.open(provider, row, Column::Access, refresh), None);
            }
            None => assert_eq!(provider, "anilist", "AniList issues no refresh token"),
        }
        assert_eq!(row.2, None, "{provider}: no DPoP key outside Bluesky");
    }
    let plaintext: (i64,) = sqlx::query_as(
        "SELECT COUNT(*) FROM user_connections
         WHERE access_token LIKE ?1 OR refresh_token LIKE ?1",
    )
    .bind("%plaintext%")
    .fetch_one(&harness.state.db.pool)
    .await
    .expect("scan");
    assert_eq!(plaintext.0, 0);
    let (_, providers) = harness.get("/connections/providers", &alice).await;
    let listed: HashMap<String, (bool, String)> = providers
        .as_array()
        .expect("providers")
        .iter()
        .map(|entry| {
            (
                entry["provider"].as_str().expect("id").to_string(),
                (
                    entry["available"].as_bool().expect("available"),
                    entry["category"].as_str().expect("category").to_string(),
                ),
            )
        })
        .collect();
    for (provider, category) in [
        ("youtube", "social"),
        ("reddit", "social"),
        ("x", "social"),
        ("tiktok", "social"),
        ("epic", "gaming"),
        ("battlenet", "gaming"),
        ("roblox", "gaming"),
        ("anilist", "open"),
        ("bluesky", "open"),
    ] {
        assert_eq!(
            listed.get(provider),
            Some(&(true, category.to_string())),
            "{provider}"
        );
    }
    assert_eq!(listed.get("github").map(|entry| entry.0), Some(false));
    harness.cleanup().await;
}

#[tokio::test]
async fn youtube_without_a_channel_is_refused_cleanly() {
    let harness = spawn("youtube", Setup::Full).await;
    let alice = harness.register("alice_nochannel").await;
    for mode in [YoutubeMode::Empty, YoutubeMode::Signup] {
        harness.fake.lock().expect("fake").youtube = mode;
        let flow = harness.begin(&alice, "youtube", json!({})).await;
        let (status, page) = harness.approve(&flow).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{page}");
        assert!(page.contains("data-outcome=\"no_account\""), "{page}");
        assert!(page.contains("Aucun profil YouTube"), "{page}");
        assert!(harness.connection(&alice, "youtube").await.is_null());
    }
    assert!(harness.stored("youtube").await.is_empty());
    {
        let mut fake = harness.fake.lock().expect("fake");
        fake.youtube = YoutubeMode::Channel;
        fake.youtube_hidden = true;
    }
    let youtube = harness.link(&alice, "youtube").await;
    assert!(
        youtube["metadata"].get("followers").is_none(),
        "a hidden subscriber count stays hidden: {youtube}"
    );
    harness.cleanup().await;
}

#[tokio::test]
async fn bluesky_atproto_flow_resolves_pushes_proves_and_links_the_did() {
    let harness = spawn("bluesky", Setup::Full).await;
    let alice = harness.register("alice_bsky").await;
    let mut socket = connect_as(&harness, &alice).await;
    let metadata = harness
        .client
        .get(format!(
            "{}/api/connections/bluesky/client-metadata.json",
            harness.http
        ))
        .send()
        .await
        .expect("metadata");
    assert_eq!(metadata.status(), StatusCode::OK);
    assert!(metadata
        .headers()
        .get("content-type")
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| value.starts_with("application/json")));
    let metadata: Value = metadata.json().await.expect("metadata json");
    let client_id = format!(
        "{}/api/connections/bluesky/client-metadata.json",
        harness.http
    );
    assert_eq!(metadata["client_id"], client_id.as_str());
    assert_eq!(metadata["dpop_bound_access_tokens"], true);
    assert_eq!(metadata["token_endpoint_auth_method"], "none");
    assert_eq!(metadata["scope"], "atproto");
    assert_eq!(
        metadata["redirect_uris"][0],
        format!("{}/api/v1/connections/bluesky/callback", harness.http)
    );
    let (status, body) = harness
        .post(
            "/users/@me/connections/bluesky/authorize",
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], 40131, "Bluesky needs a handle");
    let flow = harness
        .begin(&alice, "bluesky", json!({ "handle": "@Alice.Bsky.Social" }))
        .await;
    assert_eq!(flow.url.host_str(), Some("auth.bsky-fake.net"));
    assert_eq!(flow.url.path(), "/oauth/authorize");
    assert_eq!(
        query_value(&flow.url, "client_id").as_deref(),
        Some(client_id.as_str())
    );
    assert_eq!(
        harness.fake.lock().expect("fake").nonce_challenges,
        1,
        "the PAR was retried once with the server nonce"
    );
    let callback = harness.consent(&flow).await;
    let without_issuer =
        callback.replace(&format!("&iss={}", "https%3A%2F%2Fauth.bsky-fake.net"), "");
    assert_ne!(without_issuer, callback);
    let (status, page, _) = harness.page(&without_issuer, flow.cookie.as_deref()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    assert!(
        page.contains("data-outcome=\"provider_failed\""),
        "a missing iss"
    );
    let flow = harness
        .begin(&alice, "bluesky", json!({ "handle": ALICE_HANDLE }))
        .await;
    let callback = harness.consent(&flow).await.replace(
        "https%3A%2F%2Fauth.bsky-fake.net",
        "https%3A%2F%2Fevil.bsky-fake.net",
    );
    let (status, page, _) = harness.page(&callback, flow.cookie.as_deref()).await;
    assert_eq!(status, StatusCode::BAD_GATEWAY, "{page}");
    assert!(page.contains("provider_failed"), "a mixed-up issuer");
    harness.fake.lock().expect("fake").bsky_sub = Some(EVE_DID.into());
    let flow = harness
        .begin(&alice, "bluesky", json!({ "handle": ALICE_HANDLE }))
        .await;
    let (status, page) = harness.approve(&flow).await;
    assert_eq!(
        status,
        StatusCode::BAD_GATEWAY,
        "a token for another DID: {page}"
    );
    harness.fake.lock().expect("fake").bsky_sub = None;
    assert!(harness.stored("bluesky").await.is_empty());
    let challenges_before = harness.fake.lock().expect("fake").nonce_challenges;
    let flow = harness
        .begin(&alice, "bluesky", json!({ "handle": ALICE_HANDLE }))
        .await;
    let (status, page) = harness.approve(&flow).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("« @alice.bsky.social »"), "{page}");
    assert!(
        harness.fake.lock().expect("fake").nonce_challenges >= challenges_before + 2,
        "PAR and token both followed a fresh DPoP nonce"
    );
    let update = next_dispatch(&mut socket, "USER_CONNECTIONS_UPDATE").await;
    assert!(update["connections"]
        .as_array()
        .expect("list")
        .iter()
        .any(|entry| entry["provider"] == "bluesky"));
    let connection = harness.connection(&alice, "bluesky").await;
    assert_eq!(connection["name"], "@alice.bsky.social");
    assert_eq!(connection["external_id"], ALICE_DID);
    assert_eq!(
        connection["profile_url"],
        "https://bsky.app/profile/alice.bsky.social"
    );
    assert_eq!(connection["metadata"]["followers"], 42);
    assert_eq!(connection["metadata"]["member_since"], 1_681_275_237);
    let rows = harness.stored("bluesky").await;
    let row = &rows[0];
    let dpop = row.2.as_deref().expect("sealed DPoP key");
    assert!(dpop.starts_with("enc2:"), "{dpop}");
    let key = harness
        .open("bluesky", row, Column::Dpop, dpop)
        .expect("the DPoP key opens in its column");
    assert_eq!(key.len(), 43, "a raw P-256 scalar in base64url");
    assert_eq!(harness.open("bluesky", row, Column::Access, dpop), None);
    let access = row.0.as_deref().expect("access");
    assert!(harness
        .open("bluesky", row, Column::Access, access)
        .is_some_and(|text| text.starts_with("bsky-access-plaintext-")));
    assert_eq!(harness.open("bluesky", row, Column::Dpop, access), None);
    let session: Value = serde_json::from_str(row.3.as_deref().expect("session")).expect("json");
    assert_eq!(session["did"], ALICE_DID);
    assert_eq!(session["issuer"], ISSUER);
    let session_text = session.to_string();
    assert!(!session_text.contains("plaintext") && !session_text.contains(&key));
    let (_, own) = harness.get("/users/@me/connections", &alice).await;
    let own_text = own.to_string();
    assert!(!own_text.contains("enc2:") && !own_text.contains("auth.bsky-fake.net"));
    let connection_id = connection["id"].as_str().expect("id").to_string();
    {
        let mut fake = harness.fake.lock().expect("fake");
        fake.dids
            .insert(ALICE_DID.into(), ("alice2.bsky.social".into(), PDS.into()));
    }
    let (status, body) = harness
        .post(
            &format!("/users/@me/connections/{connection_id}/refresh"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body["code"], 40095,
        "a handle that does not point back to the DID is refused"
    );
    txt(&harness.zone, "alice2.bsky.social", ALICE_DID);
    let (status, refreshed) = harness
        .post(
            &format!("/users/@me/connections/{connection_id}/refresh"),
            &alice,
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refreshed}");
    assert_eq!(refreshed["name"], "@alice2.bsky.social");
    assert_eq!(
        refreshed["profile_url"],
        "https://bsky.app/profile/alice2.bsky.social"
    );
    let (status, _) = harness
        .delete(&format!("/users/@me/connections/{connection_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let revoked: Vec<String> = harness
        .fake
        .lock()
        .expect("fake")
        .revoked
        .iter()
        .filter(|(provider, _)| *provider == "bluesky")
        .map(|(_, token)| token.clone())
        .collect();
    assert_eq!(
        revoked.len(),
        2,
        "refresh and access tokens revoked with DPoP: {revoked:?}"
    );
    assert!(revoked
        .iter()
        .any(|token| token.starts_with("bsky-refresh-plaintext-")));
    assert!(harness.stored("bluesky").await.is_empty());
    harness.cleanup().await;
}

#[tokio::test]
async fn bluesky_resolves_dids_and_web_handles_and_refuses_private_or_mismatched_identities() {
    let harness = spawn("bsky_ssrf", Setup::Full).await;
    let alice = harness.register("alice_bsky_ssrf").await;
    for invalid in [
        "not a handle",
        "10.0.0.1",
        "alice.local",
        "did:key:z6Mk",
        "did:plc:SHORT",
        "localhost",
    ] {
        let (status, body) = harness
            .post(
                "/users/@me/connections/bluesky/authorize",
                &alice,
                json!({ "handle": invalid }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{invalid}: {body}");
        assert_eq!(body["code"], 40131, "{invalid}");
    }
    for (handle, pds) in [
        (MALLORY_HANDLE, "https://10.0.0.7"),
        (MALLORY_HANDLE, "https://169.254.169.254"),
        (MALLORY_HANDLE, "https://[::1]"),
        (MALLORY_HANDLE, "https://[fd00::7]"),
        (MALLORY_HANDLE, "http://pds.alice-host.net"),
        (MALLORY_HANDLE, "https://pds.alice-host.net:8443"),
        (EVE_HANDLE, PDS),
        ("ghost.bsky.social", PDS),
    ] {
        {
            let mut fake = harness.fake.lock().expect("fake");
            fake.dids
                .insert(MALLORY_DID.into(), (MALLORY_HANDLE.into(), pds.into()));
        }
        let (status, body) = harness
            .post(
                "/users/@me/connections/bluesky/authorize",
                &alice,
                json!({ "handle": handle }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{handle} {pds}: {body}");
        assert_eq!(body["code"], 40132, "{handle} {pds}");
        assert_eq!(
            body["message"],
            "this Bluesky account could not be resolved to a public AT Protocol server",
            "one opaque refusal"
        );
    }
    {
        let fake = harness.fake.lock().expect("fake");
        assert_eq!(
            fake.hits_on("auth.bsky-fake.net"),
            0,
            "no authorization server was contacted for a refused identity"
        );
        assert!(!fake.hits.keys().any(|host| host.starts_with("10.")
            || host.starts_with("169.254")
            || host.contains("::")));
    }
    let carol = harness
        .link_with(&alice, "bluesky", json!({ "handle": CAROL_HANDLE }))
        .await;
    assert_eq!(
        carol["external_id"], CAROL_DID,
        "handle resolved over HTTPS"
    );
    assert_eq!(carol["name"], "@carol.web-handle.net");
    assert!(
        harness
            .fake
            .lock()
            .expect("fake")
            .hits_on("carol.web-handle.net")
            >= 1
    );
    let bob = harness.register("bob_bsky_did").await;
    let dave = harness
        .link_with(&bob, "bluesky", json!({ "handle": DAVE_DID }))
        .await;
    assert_eq!(
        dave["external_id"], DAVE_DID,
        "did:web resolved from its host"
    );
    assert_eq!(dave["name"], "@dave.web-did.net");
    harness.cleanup().await;
}

#[tokio::test]
async fn refresh_resyncs_names_battle_tags_and_is_rate_limited() {
    let harness = spawn("refresh", Setup::Full).await;
    let alice = harness.register("alice_refresh57").await;
    let mut ids = HashMap::new();
    for provider in ["battlenet", "x", "youtube", "anilist", "epic", "roblox"] {
        let connection = harness.link(&alice, provider).await;
        ids.insert(provider, connection["id"].as_str().expect("id").to_string());
    }
    {
        let mut fake = harness.fake.lock().expect("fake");
        fake.battletag = "Nouveau#5678".into();
        fake.x_username = "x_renamed".into();
        fake.youtube_hidden = true;
    }
    let refresh = |provider: &str| format!("/users/@me/connections/{}/refresh", ids[provider]);
    let (status, battlenet) = harness.post(&refresh("battlenet"), &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{battlenet}");
    assert_eq!(battlenet["name"], "Nouveau#5678");
    assert_eq!(battlenet["external_id"], "123456789");
    let (status, x) = harness.post(&refresh("x"), &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{x}");
    assert_eq!(x["name"], "@x_renamed");
    assert_eq!(x["profile_url"], "https://x.com/x_renamed");
    let (status, youtube) = harness.post(&refresh("youtube"), &alice, json!({})).await;
    assert_eq!(status, StatusCode::OK, "{youtube}");
    assert!(youtube["metadata"].get("followers").is_none());
    for provider in ["anilist", "epic", "roblox"] {
        let (status, body) = harness.post(&refresh(provider), &alice, json!({})).await;
        assert_eq!(status, StatusCode::OK, "{provider}: {body}");
    }
    let (status, body) = harness.post(&refresh("battlenet"), &alice, json!({})).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{body}");
    let (status, updated) = harness
        .patch(
            &format!("/users/@me/connections/{}", ids["epic"]),
            &alice,
            json!({ "show_on_profile": false, "show_metadata": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(updated["show_on_profile"], false);
    let viewer = harness.register("viewer_refresh57").await;
    harness.guild_with(&alice, &[&viewer]).await;
    let (status, profile) = harness.get(&format!("/users/{}", alice.id), &viewer).await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    let public = profile["details"]["connections"]
        .as_array()
        .cloned()
        .expect("public connections");
    let shown: HashSet<&str> = public
        .iter()
        .map(|entry| entry["provider"].as_str().expect("provider"))
        .collect();
    assert_eq!(
        shown,
        HashSet::from(["battlenet", "x", "youtube", "anilist", "roblox"]),
        "every shown connection but the hidden Epic one"
    );
    let battlenet = public
        .iter()
        .find(|entry| entry["provider"] == "battlenet")
        .expect("battlenet");
    assert_eq!(battlenet["name"], "Nouveau#5678");
    assert_eq!(battlenet["verified"], true);
    let x = public
        .iter()
        .find(|entry| entry["provider"] == "x")
        .expect("x");
    assert_eq!(x["profile_url"], "https://x.com/x_renamed");
    assert_eq!(x["metadata"]["followers"], 570);
    for entry in &public {
        assert!(entry.get("external_id").is_none(), "{entry}");
        assert!(entry.get("show_on_profile").is_none(), "{entry}");
    }
    let (status, quiet) = harness
        .patch(
            &format!("/users/@me/connections/{}", ids["x"]),
            &alice,
            json!({ "show_metadata": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{quiet}");
    let (_, profile) = harness.get(&format!("/users/{}", alice.id), &viewer).await;
    let x = profile["details"]["connections"]
        .as_array()
        .expect("public connections")
        .iter()
        .find(|entry| entry["provider"] == "x")
        .cloned()
        .expect("x");
    assert!(
        x["metadata"].as_object().is_none_or(|meta| meta.is_empty()),
        "{x}"
    );
    assert!(!profile.to_string().contains("plaintext"));
    harness.cleanup().await;
}

#[tokio::test]
async fn unconfigured_providers_are_refused_and_bluesky_needs_https() {
    let harness = spawn("bare57", Setup::Bare).await;
    let alice = harness.register("alice_bare57").await;
    let (status, providers) = harness.get("/connections/providers", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(providers
        .as_array()
        .expect("list")
        .iter()
        .all(|entry| entry["available"] == false));
    for provider in [
        "youtube",
        "reddit",
        "epic",
        "battlenet",
        "roblox",
        "x",
        "tiktok",
        "anilist",
    ] {
        let (status, body) = harness
            .post(
                &format!("/users/@me/connections/{provider}/authorize"),
                &alice,
                json!({}),
            )
            .await;
        assert_eq!(
            status,
            StatusCode::SERVICE_UNAVAILABLE,
            "{provider}: {body}"
        );
    }
    let (status, _) = harness
        .post(
            "/users/@me/connections/bluesky/authorize",
            &alice,
            json!({ "handle": ALICE_HANDLE }),
        )
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    for unknown in ["instagram", "crunchyroll", "myspace"] {
        let (status, _) = harness
            .post(
                &format!("/users/@me/connections/{unknown}/authorize"),
                &alice,
                json!({}),
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{unknown}");
    }
    let metadata = harness
        .client
        .get(format!(
            "{}/api/connections/bluesky/client-metadata.json",
            harness.http
        ))
        .send()
        .await
        .expect("metadata");
    assert_eq!(metadata.status(), StatusCode::NOT_FOUND);
    let (status, page, _) = harness
        .page(
            &format!(
                "{}/api/v1/connections/x/callback?state=a.b&code=c",
                harness.http
            ),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{page}");
    harness.cleanup().await;
    let plain = spawn("plain57", Setup::PlainBluesky).await;
    let carol = plain.register("carol_plain57").await;
    let (_, providers) = plain.get("/connections/providers", &carol).await;
    let bluesky = providers
        .as_array()
        .expect("list")
        .iter()
        .find(|entry| entry["provider"] == "bluesky")
        .cloned()
        .expect("bluesky listed");
    assert_eq!(
        bluesky["available"], false,
        "Bluesky needs an https public URL"
    );
    assert_eq!(bluesky["method"], "atproto");
    let (status, _) = plain
        .post(
            "/users/@me/connections/bluesky/authorize",
            &carol,
            json!({ "handle": ALICE_HANDLE }),
        )
        .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let x_only = ConnectionService::configure(
        Some("https://chat.example.org"),
        Some(ENC_KEY),
        vec![(
            ConnectionProvider::X,
            Credentials {
                client_id: "x-client".into(),
                client_secret: String::new(),
            },
        )],
    )
    .expect("service");
    assert!(
        !x_only.available(ConnectionProvider::X),
        "a client id without its secret"
    );
    plain.cleanup().await;
}

#[tokio::test]
async fn csrf_missing_cookie_replayed_state_and_foreign_origin_are_refused() {
    let harness = spawn("csrf57", Setup::Full).await;
    let alice = harness.register("alice_csrf57").await;
    let bob = harness.register("bob_csrf57").await;
    let flow = harness.begin(&alice, "reddit", json!({})).await;
    let callback = harness.consent(&flow).await;
    let (status, page, _) = harness.page(&callback, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    assert!(
        page.contains("data-outcome=\"other_browser\""),
        "no cookie at all"
    );
    let flow = harness.begin(&alice, "reddit", json!({})).await;
    let bob_flow = harness.begin(&bob, "x", json!({})).await;
    let callback = harness.consent(&flow).await;
    let (status, page, _) = harness.page(&callback, bob_flow.cookie.as_deref()).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    assert!(
        page.contains("other_browser"),
        "a cookie of another provider"
    );
    let flow = harness.begin(&alice, "reddit", json!({})).await;
    let forged_cookie = format!("rcord_oauth_reddit={}", "A".repeat(43));
    let callback = harness.consent(&flow).await;
    let (status, page, _) = harness.page(&callback, Some(&forged_cookie)).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{page}");
    let flow = harness.begin(&alice, "reddit", json!({})).await;
    let callback = harness.consent(&flow).await;
    let (status, page, headers) = harness.page(&callback, flow.cookie.as_deref()).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(headers
        .get(SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|cookie| cookie.contains("Max-Age=0")));
    let (status, replayed, _) = harness.page(&callback, flow.cookie.as_deref()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{replayed}");
    assert!(
        replayed.contains("data-outcome=\"expired\""),
        "a state is single use"
    );
    let tiktok = harness.begin(&alice, "tiktok", json!({})).await;
    let crossed = harness
        .consent(&tiktok)
        .await
        .replace("/connections/tiktok/callback", "/connections/x/callback");
    let (status, page, _) = harness.page(&crossed, tiktok.cookie.as_deref()).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{page}");
    assert!(
        page.contains("data-outcome=\"invalid\""),
        "a state bound to TikTok"
    );
    let response = harness
        .client
        .post(harness.url("/users/@me/connections/x/authorize"))
        .bearer_auth(&alice.token)
        .header(ORIGIN, "https://evil.example.net")
        .json(&json!({}))
        .send()
        .await
        .expect("foreign origin");
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
    assert!(
        response.headers().get(SET_COOKIE).is_none(),
        "a foreign page never obtains the binding cookie"
    );
    harness.cleanup().await;
}

#[tokio::test]
async fn desktop_flows_complete_only_with_the_code_of_the_same_account() {
    let harness = spawn("desktop57", Setup::Full).await;
    let alice = harness.register("alice_desktop57").await;
    let bob = harness.register("bob_desktop57").await;
    let flow = harness
        .begin(&alice, "reddit", json!({ "desktop": true }))
        .await;
    assert!(flow.cookie.is_none());
    let (status, page) = harness.approve(&flow).await;
    assert_eq!(status, StatusCode::OK, "{page}");
    assert!(page.contains("data-outcome=\"claim\""), "{page}");
    assert!(page.contains("« u/spez_fan »"), "{page}");
    assert!(
        page.contains(&format!("compte rcord « {} »", alice.username)),
        "the page names the receiving account: {page}"
    );
    assert!(!page.contains("<script"));
    let code = claim_code_in(&page);
    assert_eq!(code.len(), 29, "{code}");
    assert!(harness.connection(&alice, "reddit").await.is_null());
    let (status, body) = harness
        .post(
            "/users/@me/connections/complete",
            &bob,
            json!({ "code": code }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], 40133);
    let (status, body) = harness
        .post(
            "/users/@me/connections/complete",
            &alice,
            json!({ "code": code }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(
        body["code"], 40133,
        "a code tried by another account is burned"
    );
    assert!(harness.connection(&bob, "reddit").await.is_null());
    let flow = harness
        .begin(&alice, "reddit", json!({ "desktop": true }))
        .await;
    let (_, page) = harness.approve(&flow).await;
    let code = claim_code_in(&page);
    let typed = code.to_lowercase().replace('-', " ");
    let (status, linked) = harness
        .post(
            "/users/@me/connections/complete",
            &alice,
            json!({ "code": typed }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{linked}");
    assert_eq!(linked["name"], "u/spez_fan");
    let (status, body) = harness
        .post(
            "/users/@me/connections/complete",
            &alice,
            json!({ "code": code }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    assert_eq!(body["code"], 40133, "a code is single use");
    let (status, body) = harness
        .post(
            "/users/@me/connections/complete",
            &alice,
            json!({ "code": "not-a-code" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
    let rows = harness.stored("reddit").await;
    assert!(rows[0]
        .0
        .as_deref()
        .is_some_and(|token| token.starts_with("enc2:")));
    let pending: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM connection_flows")
        .fetch_one(&harness.state.db.pool)
        .await
        .expect("flows");
    assert_eq!(pending.0, 0, "no claim is left behind");
    let bluesky = harness
        .begin(
            &alice,
            "bluesky",
            json!({ "desktop": true, "handle": ALICE_HANDLE }),
        )
        .await;
    let (_, page) = harness.approve(&bluesky).await;
    let (status, linked) = harness
        .post(
            "/users/@me/connections/complete",
            &alice,
            json!({ "code": claim_code_in(&page) }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{linked}");
    assert_eq!(linked["name"], "@alice.bsky.social");
    let rows = harness.stored("bluesky").await;
    assert!(rows[0]
        .2
        .as_deref()
        .is_some_and(|key| key.starts_with("enc2:")));
    harness.cleanup().await;
}

#[tokio::test]
async fn gdpr_export_and_disconnect_revoke_without_leaking_tokens() {
    let (capture, _capturing) = crate::e2e_security::capture_logs().await;
    let harness = spawn("gdpr57", Setup::Full).await;
    let alice = harness.register("alice_gdpr57").await;
    let x = harness.link(&alice, "x").await;
    let tiktok = harness.link(&alice, "tiktok").await;
    let roblox = harness.link(&alice, "roblox").await;
    let anilist = harness.link(&alice, "anilist").await;
    harness
        .link_with(&alice, "bluesky", json!({ "handle": ALICE_HANDLE }))
        .await;
    let export = harness
        .client
        .get(harness.url("/users/@me/export"))
        .bearer_auth(&alice.token)
        .send()
        .await
        .expect("export");
    assert_eq!(export.status(), StatusCode::OK);
    let export = export.text().await.expect("export body");
    for provider in ["x", "tiktok", "roblox", "anilist", "bluesky"] {
        assert!(
            export.contains(&format!("\"provider\":\"{provider}\"")),
            "{provider} exported"
        );
    }
    for secret in [
        "plaintext",
        "enc2:",
        "enc1:",
        "auth.bsky-fake.net",
        "dpop",
        "x-secret-value",
        "tiktok-secret-value",
    ] {
        assert!(!export.contains(secret), "the export leaks {secret}");
    }
    harness
        .fake
        .lock()
        .expect("fake")
        .failing_revoke
        .insert("tiktok");
    for (connection, provider) in [
        (&x, "x"),
        (&tiktok, "tiktok"),
        (&roblox, "roblox"),
        (&anilist, "anilist"),
    ] {
        let id = connection["id"].as_str().expect("id");
        let (status, body) = harness
            .delete(&format!("/users/@me/connections/{id}"), &alice)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{provider}: {body}");
        assert!(
            harness.stored(provider).await.is_empty(),
            "{provider}: purged even when the revocation fails"
        );
    }
    {
        let fake = harness.fake.lock().expect("fake");
        let revoked = |provider: &str| {
            fake.revoked
                .iter()
                .filter(|(name, _)| *name == provider)
                .map(|(_, token)| token.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(revoked("x").len(), 1);
        assert!(revoked("x")[0].starts_with("x-refresh-plaintext-"));
        assert!(revoked("roblox")[0].starts_with("roblox-refresh-plaintext-"));
        assert!(revoked("tiktok").is_empty(), "the TikTok revocation failed");
        assert!(
            revoked("anilist").is_empty(),
            "AniList has no revocation endpoint"
        );
    }
    let logs = capture.text();
    assert!(logs.contains("provider authorization revoked"), "{logs}");
    for secret in ["plaintext", "enc2:", "secret-value"] {
        assert!(!logs.contains(secret), "the logs leak {secret}");
    }
    harness.cleanup().await;
}

#[tokio::test]
#[ignore]
async fn chrome_stage_serves_extended_connections() {
    let ui = PathBuf::from(std::env::var("RCORD_J57_UI_DIR").expect("RCORD_J57_UI_DIR"));
    let port: u16 = std::env::var("RCORD_J57_PORT")
        .ok()
        .and_then(|raw| raw.parse().ok())
        .unwrap_or(8957);
    let lifetime = Duration::from_secs(
        std::env::var("RCORD_J57_SECONDS")
            .ok()
            .and_then(|raw| raw.parse().ok())
            .unwrap_or(1_200),
    );
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("stage port");
    let harness = spawn_on("stage57", Setup::Stage, listener, Some(ui)).await;
    println!(
        "J57 STAGE READY {} FAKE http://{}",
        harness.http, harness.fake_addr
    );
    tokio::time::sleep(lifetime).await;
    harness.cleanup().await;
}
