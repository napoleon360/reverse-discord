use crate::common::{self, connect_async, GatewaySocket};
use ciborium::Value as Cbor;
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::mail::{Delivery, Mail, MailService, MailTransport};
use rcord_server::state::AppState;
use rcord_server::webauthn::{self, Policy};
use reqwest::header::{SET_COOKIE, USER_AGENT};
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j55 account horse battery";
const NEW_PASSWORD: &str = "j55 renewed staple lantern";
const PUBLIC_URL: &str = "https://rcord.exemple.fr";
const RP_HOST: &str = "rcord.exemple.fr";
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";
const FLAG_UP: u8 = 0x01;
const FLAG_UV: u8 = 0x04;
const FLAG_AT: u8 = 0x40;

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

#[derive(Clone, Default)]
struct Outbox {
    sent: Arc<Mutex<Vec<Mail>>>,
    refuse_next: Arc<AtomicBool>,
}

impl Outbox {
    fn sent(&self) -> Vec<Mail> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    async fn wait_for(&self, count: usize) -> Vec<Mail> {
        for _ in 0..100 {
            let sent = self.sent();
            if sent.len() >= count {
                return sent;
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        self.sent()
    }
}

impl MailTransport for Outbox {
    fn deliver(&self, mail: Mail) -> Delivery<'_> {
        Box::pin(async move {
            if self.refuse_next.swap(false, Ordering::SeqCst) {
                return Err(anyhow::anyhow!("smtp delivery failed: rejected"));
            }
            self.sent
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(mail);
            Ok(())
        })
    }
}

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    state: AppState,
    files: PathBuf,
}

struct Account {
    token: String,
    id: Snowflake,
    username: String,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let directory = std::env::temp_dir().join(format!(
        "rcord-e2e-j55-{label}-{}-{stamp}",
        std::process::id()
    ));
    std::fs::create_dir_all(directory.join("attachments")).expect("scratch directory");
    directory
}

fn test_config(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: RP_HOST.into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 32,
        voice_token_secret: SECRET.into(),
        voice_token_ttl_secs: 120,
        voice_control_addr: None,
        stun_servers: Vec::new(),
        gateway_heartbeat_ms: DEFAULT_GATEWAY_HEARTBEAT_MS,
        gateway_event_buffer: DEFAULT_GATEWAY_EVENT_BUFFER,
        attachment_url_secret: rcord_server::config::random_secret(),
        attachment_url_ttl_secs: rcord_server::config::DEFAULT_ATTACHMENT_URL_TTL_SECS,
    }
}

async fn spawn_server(label: &str, outbox: Option<&Outbox>) -> TestServer {
    let files = scratch(label);
    let config = test_config(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    *state.ids.lock().await = SnowflakeGenerator::new(common::next_worker());
    state.webauthn = Arc::new(Policy::new(None, RP_HOST, true));
    if let Some(outbox) = outbox {
        state.mail = Arc::new(MailService::new(Arc::new(outbox.clone()), PUBLIC_URL));
    }
    let app = rcord_server::app::router(state.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    let addr = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    TestServer {
        http: format!("http://{addr}"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        state,
        files,
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.files);
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs() as i64)
        .unwrap_or_default()
}

impl TestServer {
    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
            .json(&json!({ "username": username, "password": PASSWORD }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
            username: username.to_string(),
        }
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http));
        if let Some(token) = token {
            request = request.bearer_auth(token);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("request");
        let status = response.status();
        let text = response.text().await.expect("body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.raw(method, path, Some(&account.token), body).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
    }

    async fn anonymous(&self, path: &str, body: Value) -> (StatusCode, Value) {
        self.raw(Method::POST, path, None, Some(body)).await
    }

    async fn login(&self, username: &str, password: &str) -> (StatusCode, Value) {
        self.anonymous(
            "/auth/login",
            json!({ "username": username, "password": password }),
        )
        .await
    }

    async fn sudo(&self, account: &Account) {
        let (status, grant) = self
            .post("/auth/sudo", account, json!({ "password": PASSWORD }))
            .await;
        assert_eq!(status, StatusCode::OK, "sudo: {grant}");
    }

    async fn shared_guild(&self, owner: &Account, others: &[&Account]) -> (Snowflake, Snowflake) {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Salon J55" }))
            .await;
        assert_eq!(status, StatusCode::OK, "guild: {guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK);
        let code = invite["code"].as_str().expect("code").to_string();
        for other in others {
            let (status, _) = self
                .call(Method::POST, &format!("/invites/{code}"), other, None)
                .await;
            assert_eq!(status, StatusCode::OK);
        }
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), owner)
            .await;
        assert_eq!(status, StatusCode::OK);
        let voice = channels
            .as_array()
            .expect("channels")
            .iter()
            .find(|channel| channel["kind"] == "voice")
            .and_then(|channel| channel["id"].snowflake())
            .expect("voice channel");
        (guild_id, voice)
    }

    async fn sql(&self, statement: &str) {
        sqlx::query(statement)
            .execute(&self.state.db.pool)
            .await
            .expect("direct statement");
    }
}

async fn next_frame(socket: &mut GatewaySocket) -> Option<Value> {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .ok()??;
        match message {
            Ok(Message::Text(text)) => return serde_json::from_str(&text).ok(),
            Ok(Message::Close(_)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

async fn dispatch_where(
    socket: &mut GatewaySocket,
    event: &str,
    check: impl Fn(&Value) -> bool,
) -> Value {
    loop {
        let frame = next_frame(socket).await.expect("gateway still open");
        if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn closes(socket: &mut GatewaySocket) -> bool {
    let deadline = tokio::time::Instant::now() + FRAME_TIMEOUT;
    while tokio::time::Instant::now() < deadline {
        if next_frame(socket).await.is_none() {
            return true;
        }
    }
    false
}

async fn connect_as(server: &TestServer, account: &Account) -> GatewaySocket {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    assert_eq!(
        next_frame(&mut socket).await.expect("hello")["op"],
        OP_HELLO
    );
    let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
    socket
        .send(Message::Text(identify.to_string().into()))
        .await
        .expect("identify");
    dispatch_where(&mut socket, "READY", |_| true).await;
    socket
}

fn token_in(mail: &Mail, path: &str) -> String {
    let marker = format!("{PUBLIC_URL}{path}#token=");
    let start = mail.body.find(&marker).expect("link in the mail") + marker.len();
    mail.body[start..start + 64].to_string()
}

fn code_of(body: &Value) -> i64 {
    body["code"].as_i64().unwrap_or_default()
}

struct Authenticator {
    key: p256::ecdsa::SigningKey,
    id: Vec<u8>,
    count: u32,
}

impl Authenticator {
    fn new(seed: u8) -> Self {
        Self {
            key: p256::ecdsa::SigningKey::from_slice(&[seed; 32]).expect("key"),
            id: format!("credential-{seed}").into_bytes(),
            count: 0,
        }
    }

    fn cose(&self) -> Vec<u8> {
        let point = self.key.verifying_key().to_sec1_bytes();
        let value = Cbor::Map(vec![
            (Cbor::from(1), Cbor::from(2)),
            (Cbor::from(3), Cbor::from(-7)),
            (Cbor::from(-1), Cbor::from(1)),
            (Cbor::from(-2), Cbor::Bytes(point[1..33].to_vec())),
            (Cbor::from(-3), Cbor::Bytes(point[33..65].to_vec())),
        ]);
        let mut out = Vec::new();
        ciborium::into_writer(&value, &mut out).expect("cbor");
        out
    }

    fn auth_data(&self, flags: u8, attested: bool) -> Vec<u8> {
        let mut data = Sha256::digest(RP_HOST.as_bytes()).to_vec();
        data.push(flags);
        data.extend_from_slice(&self.count.to_be_bytes());
        if attested {
            data.extend_from_slice(&[0u8; 16]);
            data.extend_from_slice(&(self.id.len() as u16).to_be_bytes());
            data.extend_from_slice(&self.id);
            data.extend_from_slice(&self.cose());
        }
        data
    }

    fn client(kind: &str, challenge: &str, origin: &str) -> Vec<u8> {
        json!({ "type": kind, "challenge": challenge, "origin": origin })
            .to_string()
            .into_bytes()
    }

    fn create(&self, options: &Value, origin: &str) -> Value {
        let challenge = options["publicKey"]["challenge"]
            .as_str()
            .expect("challenge");
        let client = Self::client("webauthn.create", challenge, origin);
        let object = Cbor::Map(vec![
            (Cbor::from("fmt"), Cbor::from("none")),
            (Cbor::from("attStmt"), Cbor::Map(Vec::new())),
            (
                Cbor::from("authData"),
                Cbor::Bytes(self.auth_data(FLAG_UP | FLAG_UV | FLAG_AT, true)),
            ),
        ]);
        let mut encoded = Vec::new();
        ciborium::into_writer(&object, &mut encoded).expect("cbor");
        json!({
            "id": webauthn::encode(&self.id),
            "rawId": webauthn::encode(&self.id),
            "type": "public-key",
            "response": {
                "clientDataJSON": webauthn::encode(&client),
                "attestationObject": webauthn::encode(&encoded),
                "transports": ["internal", "telepathy"]
            }
        })
    }

    fn get(&mut self, options: &Value, origin: &str, advance: bool) -> Value {
        if advance {
            self.count += 1;
        }
        let challenge = options["publicKey"]["challenge"]
            .as_str()
            .expect("challenge");
        let client = Self::client("webauthn.get", challenge, origin);
        let data = self.auth_data(FLAG_UP | FLAG_UV, false);
        let mut signed = data.clone();
        signed.extend_from_slice(&Sha256::digest(&client));
        let signature: p256::ecdsa::Signature =
            p256::ecdsa::signature::Signer::sign(&self.key, &signed);
        json!({
            "id": webauthn::encode(&self.id),
            "rawId": webauthn::encode(&self.id),
            "type": "public-key",
            "response": {
                "clientDataJSON": webauthn::encode(&client),
                "authenticatorData": webauthn::encode(&data),
                "signature": webauthn::encode(signature.to_der().as_bytes()),
                "userHandle": null
            }
        })
    }
}

async fn verified_email(server: &TestServer, outbox: &Outbox, account: &Account, email: &str) {
    let before = outbox.sent().len();
    let (status, body) = server
        .call(
            Method::PUT,
            "/users/@me/email",
            account,
            Some(json!({ "email": email, "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{body}");
    let sent = outbox.wait_for(before + 1).await;
    let mail = sent.last().expect("verification mail");
    let token = token_in(mail, "/verify-email");
    let (status, body) = server
        .anonymous("/auth/email/verify", json!({ "token": token }))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
}

#[tokio::test]
async fn a_username_changes_once_per_cooldown_and_reaches_every_viewer() {
    let server = spawn_server("username", None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.shared_guild(&alice, &[&bob]).await;
    let mut bob_socket = connect_as(&server, &bob).await;
    let (status, info) = server.get("/instance", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(info["username_cooldown_days"], 7);

    let rename = |name: &str, password: &str| json!({ "username": name, "password": password });
    let path = "/users/@me/username";
    let (status, body) = server
        .call(
            Method::PATCH,
            path,
            &alice,
            Some(json!({ "username": "alice.m" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    let (status, _) = server
        .call(
            Method::PATCH,
            path,
            &alice,
            Some(rename("alice.m", "faux mot de passe")),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    for refused in ["a", "alice martin", "\u{FF42}OB", "BOB", "rcord", "systeme"] {
        let (status, body) = server
            .call(Method::PATCH, path, &alice, Some(rename(refused, PASSWORD)))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}: {body}");
    }
    let (status, changed) = server
        .call(
            Method::PATCH,
            path,
            &alice,
            Some(rename("alice.m", PASSWORD)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{changed}");
    assert_eq!(changed["user"]["username"], "alice.m");
    assert_eq!(changed["user"]["id"].snowflake(), Some(alice.id));
    let changed_at = changed["username_changed_at"].as_i64().expect("changed at");
    assert_eq!(
        changed["next_change_at"].as_i64(),
        Some(changed_at + 7 * 86_400)
    );

    let update = dispatch_where(&mut bob_socket, "USER_UPDATE", |user| {
        user["id"].snowflake() == Some(alice.id)
    })
    .await;
    assert_eq!(update["username"], "alice.m");
    assert!(update.get("email").is_none());

    let (status, cooldown) = server
        .call(
            Method::PATCH,
            path,
            &alice,
            Some(rename("alice.n", PASSWORD)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(code_of(&cooldown), 40123);
    assert_eq!(
        cooldown["next_change_at"].as_i64(),
        Some(changed_at + 7 * 86_400)
    );
    let (_, account) = server.get("/users/@me/account", &alice).await;
    assert_eq!(
        account["username_available_at"].as_i64(),
        Some(changed_at + 7 * 86_400)
    );
    assert_eq!(
        server.login("alice", PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, session) = server.login("ALICE.M", PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["user"]["id"].snowflake(), Some(alice.id));
    let (status, _) = server
        .call(Method::PATCH, path, &bob, Some(rename("Bob", PASSWORD)))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, profile) = server.get(&format!("/users/{}", bob.id), &alice).await;
    assert_eq!(profile["username"], "Bob");
}

#[tokio::test]
async fn an_email_is_verified_once_kept_private_and_never_logged() {
    let outbox = Outbox::default();
    let server = spawn_server("email", Some(&outbox)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let (capture, guard) = crate::e2e_security::capture_logs().await;
    let (_, info) = server.get("/instance", &alice).await;
    assert_eq!(info["email_enabled"], true);
    let (status, body) = server
        .call(
            Method::PUT,
            "/users/@me/email",
            &alice,
            Some(json!({ "email": "pas-une-adresse", "password": PASSWORD })),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40130));
    let (status, _) = server
        .call(
            Method::PUT,
            "/users/@me/email",
            &alice,
            Some(json!({ "email": "Alice@Exemple.FR" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, accepted) = server
        .call(
            Method::PUT,
            "/users/@me/email",
            &alice,
            Some(json!({ "email": "  Alice@Exemple.FR ", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(accepted, json!({ "accepted": true }));
    let sent = outbox.wait_for(1).await;
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to, "alice@exemple.fr");
    let token = token_in(&sent[0], "/verify-email");
    let (_, pending) = server.get("/users/@me/account", &alice).await;
    assert_eq!(pending["pending_email"], "alice@exemple.fr");
    assert_eq!(pending["email"], Value::Null);
    assert_eq!(pending["email_verified"], false);

    let (status, body) = server
        .anonymous("/auth/email/verify", json!({ "token": "0".repeat(64) }))
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40124));
    let (status, _) = server
        .anonymous("/auth/email/verify", json!({ "token": token }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, body) = server
        .anonymous("/auth/email/verify", json!({ "token": token }))
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40124));
    let (_, verified) = server.get("/users/@me/account", &alice).await;
    assert_eq!(verified["email"], "alice@exemple.fr");
    assert_eq!(verified["email_verified"], true);
    assert_eq!(verified["pending_email"], Value::Null);

    let (status, same) = server
        .call(
            Method::PUT,
            "/users/@me/email",
            &bob,
            Some(json!({ "email": "alice@exemple.fr", "password": PASSWORD })),
        )
        .await;
    assert_eq!((status, same), (StatusCode::ACCEPTED, accepted.clone()));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(outbox.sent().len(), 1);
    let (_, profile) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert!(!profile.to_string().contains("exemple.fr"));

    let (status, _) = server
        .call(
            Method::PUT,
            "/users/@me/email",
            &alice,
            Some(json!({ "email": "alice@nouveau.fr", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let sent = outbox.wait_for(2).await;
    let fresh = token_in(&sent[1], "/verify-email");
    server
        .sql("UPDATE account_tokens SET expires_at = 1 WHERE purpose = 'email_verify'")
        .await;
    let (status, body) = server
        .anonymous("/auth/email/verify", json!({ "token": fresh }))
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40124));
    let (status, _) = server
        .call(Method::POST, "/users/@me/email/resend", &alice, None)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let sent = outbox.wait_for(3).await;
    assert_eq!(sent[2].to, "alice@nouveau.fr");
    let renewed = token_in(&sent[2], "/verify-email");
    let (status, _) = server
        .anonymous("/auth/email/verify", json!({ "token": renewed }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let sent = outbox.wait_for(4).await;
    assert_eq!(sent[3].to, "alice@exemple.fr");
    assert!(!sent[3].body.contains("#token="));

    let response = server
        .client
        .get(format!("{}/api/v1/users/@me/export", server.http))
        .bearer_auth(&alice.token)
        .send()
        .await
        .expect("export");
    assert_eq!(response.status(), StatusCode::OK);
    let export: Value = response.json().await.expect("export json");
    assert_eq!(export["account"]["email"], "alice@nouveau.fr");

    outbox.refuse_next.store(true, Ordering::SeqCst);
    let (status, _) = server
        .call(
            Method::PUT,
            "/users/@me/email",
            &alice,
            Some(json!({ "email": "alice@refus.fr", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let mut reported = false;
    for _ in 0..100 {
        if capture.text().contains("an e-mail could not be delivered") {
            reported = true;
            break;
        }
        tokio::time::sleep(Duration::from_millis(30)).await;
    }
    assert!(reported, "the refused delivery is logged");
    assert_eq!(outbox.sent().len(), 4);
    let (status, _) = server
        .call(
            Method::DELETE,
            "/users/@me/email",
            &alice,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, removed) = server.get("/users/@me/account", &alice).await;
    assert_eq!(removed["email"], Value::Null);
    assert_eq!(removed["pending_email"], Value::Null);
    let logs = capture.text();
    drop(guard);
    for secret in [
        "alice@exemple.fr",
        "alice@nouveau.fr",
        "alice@refus.fr",
        token.as_str(),
        fresh.as_str(),
        renewed.as_str(),
    ] {
        assert!(!logs.contains(secret), "logged: {secret}");
    }

    let quiet = spawn_server("email-off", None).await;
    let carol = quiet.register("carol").await;
    let (_, info) = quiet.get("/instance", &carol).await;
    assert_eq!(info["email_enabled"], false);
    let (status, body) = quiet
        .call(
            Method::PUT,
            "/users/@me/email",
            &carol,
            Some(json!({ "email": "carol@exemple.fr", "password": PASSWORD })),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40125));
    let (status, body) = quiet
        .anonymous(
            "/auth/password-reset/request",
            json!({ "email": "carol@exemple.fr" }),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40125));
}

#[test]
fn smtp_on_port_25_is_refused_at_startup() {
    let refused = rcord_server::mail::SmtpSettings::parse(
        "smtp.exemple.fr",
        "25",
        "rcord",
        "secret",
        "rcord@exemple.fr",
        "",
    );
    assert!(refused.is_err());
}

#[tokio::test]
async fn a_password_reset_is_anonymous_single_use_and_severs_every_session() {
    let outbox = Outbox::default();
    let server = spawn_server("reset", Some(&outbox)).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    verified_email(&server, &outbox, &alice, "alice@exemple.fr").await;
    let (status, _) = server
        .call(
            Method::PUT,
            "/users/@me/email",
            &bob,
            Some(json!({ "email": "bob@exemple.fr", "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let before = outbox.wait_for(2).await.len();
    let (guild_id, voice) = server.shared_guild(&alice, &[&bob]).await;
    let authenticator = Authenticator::new(3);
    server.sudo(&alice).await;
    let (status, options) = server
        .post("/auth/passkeys/register/start", &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{options}");
    let (status, _) = server
        .post(
            "/auth/passkeys/register/finish",
            &alice,
            json!({ "label": "Clé USB", "credential": authenticator.create(&options, PUBLIC_URL) }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (status, _) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id, "channel_id": voice }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mut alice_socket = connect_as(&server, &alice).await;
    let mut bob_socket = connect_as(&server, &bob).await;

    let mut answers = Vec::new();
    for email in ["alice@exemple.fr", "Inconnu@Exemple.fr", "bob@exemple.fr"] {
        answers.push(
            server
                .anonymous("/auth/password-reset/request", json!({ "email": email }))
                .await,
        );
    }
    assert!(answers
        .iter()
        .all(|answer| *answer == (StatusCode::ACCEPTED, json!({ "accepted": true }))));
    let sent = outbox.wait_for(before + 1).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(outbox.sent().len(), before + 1);
    let mail = &sent[before];
    assert_eq!(mail.to, "alice@exemple.fr");
    let stale = token_in(mail, "/reset-password");
    for _ in 0..2 {
        server
            .anonymous(
                "/auth/password-reset/request",
                json!({ "email": "inconnu@exemple.fr" }),
            )
            .await;
    }
    let (status, _) = server
        .anonymous(
            "/auth/password-reset/request",
            json!({ "email": "inconnu@exemple.fr" }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    server
        .anonymous(
            "/auth/password-reset/request",
            json!({ "email": "alice@exemple.fr" }),
        )
        .await;
    let sent = outbox.wait_for(before + 2).await;
    let token = token_in(&sent[before + 1], "/reset-password");
    let (status, body) = server
        .anonymous(
            "/auth/password-reset/confirm",
            json!({ "token": stale, "new_password": NEW_PASSWORD }),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40124));
    let (status, _) = server
        .anonymous(
            "/auth/password-reset/confirm",
            json!({ "token": token, "new_password": "court" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, body) = server
        .anonymous(
            "/auth/password-reset/confirm",
            json!({ "token": token, "new_password": NEW_PASSWORD }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    assert!(closes(&mut alice_socket).await);
    let left = dispatch_where(&mut bob_socket, "VOICE_STATE_UPDATE", |state| {
        state["user_id"].snowflake() == Some(alice.id) && state["channel_id"].is_null()
    })
    .await;
    assert_eq!(left["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(
        server.get("/users/@me", &alice).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, body) = server
        .anonymous(
            "/auth/password-reset/confirm",
            json!({ "token": token, "new_password": "another long lantern" }),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40124));
    assert_eq!(
        server.login("alice", PASSWORD).await.0,
        StatusCode::UNAUTHORIZED
    );
    let (status, session) = server.login("alice", NEW_PASSWORD).await;
    assert_eq!(status, StatusCode::OK, "{session}");
    let renewed = Account {
        token: session["token"].as_str().expect("token").to_string(),
        id: alice.id,
        username: alice.username.clone(),
    };
    let (_, passkeys) = server.get("/auth/passkeys", &renewed).await;
    assert_eq!(passkeys.as_array().map(Vec::len), Some(1));
    let confirmation = outbox.wait_for(before + 3).await;
    assert_eq!(confirmation[before + 2].to, "alice@exemple.fr");

    server
        .anonymous(
            "/auth/password-reset/request",
            json!({ "email": "alice@exemple.fr" }),
        )
        .await;
    let sent = outbox.wait_for(before + 4).await;
    let late = token_in(&sent[before + 3], "/reset-password");
    server
        .sql("UPDATE account_tokens SET expires_at = 1 WHERE purpose = 'password_reset'")
        .await;
    let (status, body) = server
        .anonymous(
            "/auth/password-reset/confirm",
            json!({ "token": late, "new_password": NEW_PASSWORD }),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40124));
}

#[tokio::test]
async fn passkeys_sign_in_confirm_sudo_stay_capped_and_refuse_clones() {
    let server = spawn_server("passkeys", None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let (_, info) = server.get("/instance", &alice).await;
    assert_eq!(info["passkeys_enabled"], true);
    assert_eq!(info["webauthn_rp_id"], RP_HOST);
    assert_eq!(info["webauthn_origin"], PUBLIC_URL);

    let (status, _) = server
        .post("/auth/passkeys/register/start", &alice, json!({}))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, options) = server
        .post(
            "/auth/passkeys/register/start",
            &alice,
            json!({ "password": PASSWORD }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{options}");
    assert_eq!(options["origin"], PUBLIC_URL);
    assert_eq!(options["publicKey"]["rp"]["id"], RP_HOST);
    assert_eq!(
        options["publicKey"]["authenticatorSelection"]["userVerification"],
        "required"
    );
    assert_eq!(
        options["publicKey"]["authenticatorSelection"]["residentKey"],
        "required"
    );
    let algorithms: Vec<i64> = options["publicKey"]["pubKeyCredParams"]
        .as_array()
        .expect("params")
        .iter()
        .filter_map(|param| param["alg"].as_i64())
        .collect();
    assert_eq!(algorithms, vec![-7, -8, -257]);
    let mut first = Authenticator::new(1);
    let finish = |credential: Value| json!({ "label": "Windows Hello", "credential": credential });
    let (status, body) = server
        .post(
            "/auth/passkeys/register/finish",
            &alice,
            finish(first.create(&options, "https://evil.example")),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40127));
    let (status, created) = server
        .post(
            "/auth/passkeys/register/finish",
            &alice,
            finish(first.create(&options, PUBLIC_URL)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{created}");
    assert_eq!(created["transports"], json!(["internal"]));
    let (status, _) = server
        .post(
            "/auth/passkeys/register/finish",
            &alice,
            finish(first.create(&options, PUBLIC_URL)),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, login) = server
        .anonymous("/auth/passkeys/login/start", json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(login["publicKey"]["allowCredentials"], json!([]));
    let (status, body) = server
        .anonymous(
            "/auth/passkeys/login/finish",
            json!({ "credential": first.get(&login, "http://localhost:8080", true) }),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40127));
    let (status, session) = server
        .anonymous(
            "/auth/passkeys/login/finish",
            json!({ "credential": first.get(&login, PUBLIC_URL, false) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{session}");
    assert_eq!(session["user"]["id"].snowflake(), Some(alice.id));
    let fresh = Account {
        token: session["token"].as_str().expect("token").to_string(),
        id: alice.id,
        username: alice.username.clone(),
    };
    assert_eq!(server.get("/users/@me", &fresh).await.0, StatusCode::OK);
    let (status, _) = server
        .anonymous(
            "/auth/passkeys/login/finish",
            json!({ "credential": first.get(&login, PUBLIC_URL, true) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    first.count = 1;
    let (_, again) = server
        .anonymous("/auth/passkeys/login/start", json!({}))
        .await;
    let (status, body) = server
        .anonymous(
            "/auth/passkeys/login/finish",
            json!({ "credential": first.get(&again, PUBLIC_URL, false) }),
        )
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40128));

    let (status, sudo) = server
        .post("/auth/sudo/passkey/options", &fresh, json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        sudo["publicKey"]["allowCredentials"][0]["id"],
        webauthn::encode(&first.id)
    );
    let (status, _) = server
        .post(
            "/auth/sudo/passkey",
            &bob,
            json!({ "credential": first.get(&sudo, PUBLIC_URL, true) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, sudo) = server
        .post("/auth/sudo/passkey/options", &fresh, json!({}))
        .await;
    let (status, grant) = server
        .post(
            "/auth/sudo/passkey",
            &fresh,
            json!({ "credential": first.get(&sudo, PUBLIC_URL, true) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{grant}");
    assert!(grant["sudo_until"].as_i64().expect("sudo") > unix_now());

    for seed in 10..19u8 {
        let (status, options) = server
            .post("/auth/passkeys/register/start", &fresh, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "start {seed}: {options}");
        let (status, body) = server
            .post(
                "/auth/passkeys/register/finish",
                &fresh,
                json!({ "label": format!("Clé {seed}"), "credential": Authenticator::new(seed).create(&options, PUBLIC_URL) }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED, "finish {seed}: {body}");
    }
    let (status, body) = server
        .post("/auth/passkeys/register/start", &fresh, json!({}))
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40126));
    let (_, listed) = server.get("/auth/passkeys", &fresh).await;
    let listed = listed.as_array().expect("passkeys").clone();
    assert_eq!(listed.len(), 10);
    let (_, account) = server.get("/users/@me/account", &fresh).await;
    assert_eq!(account["passkey_count"], 10);
    let victim = listed[1]["id"].as_str().expect("id").to_string();
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/auth/passkeys/{victim}"),
            &bob,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .call(
            Method::DELETE,
            &format!("/auth/passkeys/{victim}"),
            &fresh,
            Some(json!({})),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, listed) = server.get("/auth/passkeys", &fresh).await;
    assert_eq!(listed.as_array().map(Vec::len), Some(9));

    let (_, login) = server
        .anonymous("/auth/passkeys/login/start", json!({}))
        .await;
    server
        .sql(&format!(
            "UPDATE users SET is_disabled = 1 WHERE id = {}",
            alice.id.as_u64()
        ))
        .await;
    let mut eleventh = Authenticator::new(11);
    let (status, _) = server
        .anonymous(
            "/auth/passkeys/login/finish",
            json!({ "credential": eleventh.get(&login, PUBLIC_URL, true) }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn a_qr_login_hands_one_session_to_the_poller_alone() {
    let server = spawn_server("qr", None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let start = || async {
        let response = server
            .client
            .post(format!("{}/api/v1/auth/qr/start", server.http))
            .header(USER_AGENT, FIREFOX)
            .send()
            .await
            .expect("qr start");
        assert_eq!(response.status(), StatusCode::OK);
        response.json::<Value>().await.expect("qr body")
    };
    let poll = |challenge: &Value, secret: &str| json!({ "challenge_id": challenge["challenge_id"], "poll_secret": secret });

    let challenge = start().await;
    let qr_uri = challenge["qr_uri"].as_str().expect("uri").to_string();
    let secret = challenge["poll_secret"]
        .as_str()
        .expect("secret")
        .to_string();
    assert!(qr_uri.starts_with("rcord://qr-login/"));
    assert!(!qr_uri.contains(&secret));
    assert_eq!(secret.len(), 64);
    let wrong = "f".repeat(64);
    let (status, body) = server
        .anonymous("/auth/qr/poll", poll(&challenge, &wrong))
        .await;
    assert_eq!((status, code_of(&body)), (StatusCode::BAD_REQUEST, 40129));
    let (_, pending) = server
        .anonymous("/auth/qr/poll", poll(&challenge, &secret))
        .await;
    assert_eq!(pending["state"], "pending");
    assert!(pending.get("session").is_none());

    let (status, scanned) = server
        .post("/auth/qr/scan", &alice, json!({ "qr_token": qr_uri }))
        .await;
    assert_eq!(status, StatusCode::OK, "{scanned}");
    assert_eq!(scanned["requester"]["browser"], "Firefox sur Linux");
    assert_eq!(scanned["challenge_id"], challenge["challenge_id"]);
    let (_, waiting) = server
        .anonymous("/auth/qr/poll", poll(&challenge, &secret))
        .await;
    assert_eq!(waiting["state"], "scanned");
    let decision = json!({ "challenge_id": challenge["challenge_id"] });
    assert_eq!(
        server
            .post("/auth/qr/scan", &bob, json!({ "qr_token": qr_uri }))
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server
            .post("/auth/qr/approve", &bob, decision.clone())
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server
            .post("/auth/qr/approve", &alice, decision.clone())
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        server
            .post("/auth/qr/approve", &alice, decision.clone())
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (status, _) = server
        .anonymous("/auth/qr/poll", poll(&challenge, &wrong))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let response = server
        .client
        .post(format!("{}/api/v1/auth/qr/poll", server.http))
        .json(&poll(&challenge, &secret))
        .send()
        .await
        .expect("poll");
    assert_eq!(response.status(), StatusCode::OK);
    assert!(response.headers().get(SET_COOKIE).is_some());
    let approved: Value = response.json().await.expect("approved");
    assert_eq!(approved["state"], "approved");
    assert_eq!(
        approved["session"]["user"]["id"].snowflake(),
        Some(alice.id)
    );
    let handed = Account {
        token: approved["session"]["token"]
            .as_str()
            .expect("token")
            .to_string(),
        id: alice.id,
        username: alice.username.clone(),
    };
    assert_eq!(server.get("/users/@me", &handed).await.0, StatusCode::OK);
    let (_, replay) = server
        .anonymous("/auth/qr/poll", poll(&challenge, &secret))
        .await;
    assert_eq!(replay["state"], "expired");
    assert!(replay.get("session").is_none());
    let (_, sessions) = server.get("/auth/sessions", &alice).await;
    assert!(sessions.to_string().contains("Firefox"));

    let cancelled = start().await;
    let cancelled_secret = cancelled["poll_secret"]
        .as_str()
        .expect("secret")
        .to_string();
    server
        .post(
            "/auth/qr/scan",
            &alice,
            json!({ "qr_token": cancelled["qr_token"] }),
        )
        .await;
    let cancel = json!({ "challenge_id": cancelled["challenge_id"] });
    assert_eq!(
        server.post("/auth/qr/cancel", &bob, cancel.clone()).await.0,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        server
            .post("/auth/qr/cancel", &alice, cancel.clone())
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let (_, state) = server
        .anonymous("/auth/qr/poll", poll(&cancelled, &cancelled_secret))
        .await;
    assert_eq!(state["state"], "cancelled");
    assert_eq!(
        server.post("/auth/qr/approve", &alice, cancel).await.0,
        StatusCode::BAD_REQUEST
    );

    let withdrawn = start().await;
    let withdrawn_secret = withdrawn["poll_secret"]
        .as_str()
        .expect("secret")
        .to_string();
    assert_eq!(
        server
            .anonymous("/auth/qr/withdraw", poll(&withdrawn, &withdrawn_secret))
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        server
            .post(
                "/auth/qr/scan",
                &alice,
                json!({ "qr_token": withdrawn["qr_token"] })
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );

    let unclaimed = start().await;
    let unclaimed_secret = unclaimed["poll_secret"]
        .as_str()
        .expect("secret")
        .to_string();
    let unclaimed_id = unclaimed["challenge_id"].as_str().expect("id").to_string();
    server
        .post(
            "/auth/qr/scan",
            &alice,
            json!({ "qr_token": unclaimed["qr_token"] }),
        )
        .await;
    assert_eq!(
        server
            .post(
                "/auth/qr/approve",
                &alice,
                json!({ "challenge_id": unclaimed["challenge_id"] })
            )
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    let live: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM sessions s JOIN qr_logins q ON q.session_id = s.id
         WHERE q.id = {unclaimed_id} AND s.revoked = 0"
    ))
    .fetch_one(&server.state.db.pool)
    .await
    .expect("live session");
    assert_eq!(live, 1);
    server
        .sql(&format!(
            "UPDATE qr_logins SET expires_at = {} WHERE id = {unclaimed_id}",
            unix_now() - 1
        ))
        .await;
    let (_, lapsed) = server
        .anonymous("/auth/qr/poll", poll(&unclaimed, &unclaimed_secret))
        .await;
    assert_eq!(lapsed["state"], "expired");
    assert!(lapsed.get("session").is_none());
    let revoked: i64 = sqlx::query_scalar(&format!(
        "SELECT COUNT(*) FROM sessions s JOIN qr_logins q ON q.session_id = s.id
         WHERE q.id = {unclaimed_id} AND s.revoked = 1"
    ))
    .fetch_one(&server.state.db.pool)
    .await
    .expect("revoked session");
    assert_eq!(revoked, 1);

    let late = start().await;
    let late_secret = late["poll_secret"].as_str().expect("secret").to_string();
    server
        .sql(&format!(
            "UPDATE qr_logins SET expires_at = {} WHERE id = {}",
            unix_now() - 1,
            late["challenge_id"].as_str().expect("id")
        ))
        .await;
    assert_eq!(
        server
            .post(
                "/auth/qr/scan",
                &alice,
                json!({ "qr_token": late["qr_token"] })
            )
            .await
            .0,
        StatusCode::BAD_REQUEST
    );
    let (_, expired) = server
        .anonymous("/auth/qr/poll", poll(&late, &late_secret))
        .await;
    assert_eq!(expired["state"], "expired");

    let suspended = start().await;
    server
        .post(
            "/auth/qr/scan",
            &bob,
            json!({ "qr_token": suspended["qr_token"] }),
        )
        .await;
    server
        .sql(&format!(
            "UPDATE users SET is_disabled = 1 WHERE id = {}",
            bob.id.as_u64()
        ))
        .await;
    let (status, _) = server
        .post(
            "/auth/qr/approve",
            &bob,
            json!({ "challenge_id": suspended["challenge_id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn private_notes_stay_with_their_author_and_reach_the_export() {
    let server = spawn_server("notes", None).await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.shared_guild(&alice, &[&bob]).await;
    let (status, _) = server
        .call(
            Method::PUT,
            &format!("/users/{}/note", bob.id),
            &alice,
            Some(json!({ "note": "Rencontré à la soirée jeux" })),
        )
        .await;
    assert!(status.is_success());
    let (_, seen_by_alice) = server.get(&format!("/users/{}", bob.id), &alice).await;
    assert_eq!(seen_by_alice["note"], "Rencontré à la soirée jeux");
    let (_, seen_by_bob) = server.get(&format!("/users/{}", bob.id), &bob).await;
    assert_ne!(seen_by_bob["note"], "Rencontré à la soirée jeux");
    let (_, bob_on_alice) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert_eq!(bob_on_alice["note"], Value::Null);
    let (status, _) = server
        .call(
            Method::PUT,
            &format!("/users/{}/note", alice.id),
            &bob,
            Some(json!({ "note": "Note de Bob" })),
        )
        .await;
    assert!(status.is_success());
    let (_, unchanged) = server.get(&format!("/users/{}", bob.id), &alice).await;
    assert_eq!(unchanged["note"], "Rencontré à la soirée jeux");
    for (account, kept, absent) in [
        (&alice, "Rencontré à la soirée jeux", "Note de Bob"),
        (&bob, "Note de Bob", "Rencontré à la soirée jeux"),
    ] {
        let response = server
            .client
            .get(format!("{}/api/v1/users/@me/export", server.http))
            .bearer_auth(&account.token)
            .send()
            .await
            .expect("export");
        assert_eq!(response.status(), StatusCode::OK);
        let text = response.text().await.expect("export text");
        assert!(text.contains(kept));
        assert!(!text.contains(absent));
    }
}
