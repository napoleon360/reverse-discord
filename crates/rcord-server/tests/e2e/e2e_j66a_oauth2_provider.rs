use crate::common::{self, connect_async, GatewaySocket};
use axum::body::{to_bytes, Body};
use axum::extract::ConnectInfo;
use axum::http::Request;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use rcord_db::repos::{emails, instance, sessions};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::header::HeaderMap;
use reqwest::{Client, Method, StatusCode, Url};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::net::{Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use tower::ServiceExt;

const PASSWORD: &str = "j66a connexion rcord";
const TOTP_KEY: &str = "j66a administrator totp sealing key 0123456789abcdef";
const NEW_PASSWORD: &str = "j66a autre mot de passe";
const SITE: &str = "https://site.example/retour?depuis=rcord";
const ISSUER: &str = "https://chat.example.test";
const EVERY_RIGHT: &str = "identify email guilds guilds.members.read";
const VERIFIER: &str = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const SETTINGS_CHANGED: i64 = 40183;
const REDIRECT_REFUSED: i64 = 40193;
const INSTALL_REFUSED: i64 = 40197;
const ACCOUNT_CHANGED: i64 = 40194;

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
}

struct Site {
    id: Snowflake,
    robot: Snowflake,
    secret: Option<String>,
}

#[derive(Debug)]
struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    text: String,
}

impl Answer {
    fn json(&self) -> Value {
        serde_json::from_str(&self.text).unwrap_or(Value::Null)
    }

    fn error(&self) -> String {
        self.json()["error"]
            .as_str()
            .unwrap_or_default()
            .to_string()
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

#[derive(Clone, Debug)]
struct Tokens {
    access: String,
    refresh: String,
    scope: String,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j66a-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
        public_host: "chat.example.test".into(),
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

async fn spawn_server(label: &str) -> TestServer {
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    *state.ids.lock().await = SnowflakeGenerator::new(common::next_worker());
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

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

fn challenge() -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER.as_bytes()))
}

fn code_in(location: &str) -> String {
    returned(location, "code").unwrap_or_else(|| panic!("a code in {location}"))
}

fn returned(location: &str, name: &str) -> Option<String> {
    Url::parse(location)
        .expect("return address")
        .query_pairs()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.into_owned())
}

impl TestServer {
    async fn call(&self, method: Method, path: &str, token: &str, body: Option<Value>) -> Answer {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http))
            .bearer_auth(token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        read(request).await
    }

    async fn ok(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> Value {
        let answer = self.call(method, path, &account.token, body).await;
        assert!(answer.status.is_success(), "{path}: {answer:?}");
        answer.json()
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::POST, path, account, Some(body)).await
    }

    async fn register_as(&self, username: &str, protected: bool) -> Account {
        let body = json!({ "username": username, "password": PASSWORD, "protected": protected });
        let answer = self
            .call(Method::POST, "/auth/register", "", Some(body))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        let body = answer.json();
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn register(&self, username: &str) -> Account {
        self.register_as(username, false).await
    }

    async fn proven_address(&self, account: &Account, address: &str) {
        sqlx::query("UPDATE users SET email = ?, email_verified_at = 1 WHERE id = ?")
            .bind(address)
            .bind(account.id.as_u64() as i64)
            .execute(&self.state.db.pool)
            .await
            .expect("verified address");
    }

    async fn admin(&self, username: &str) -> Account {
        let account = self.register(username).await;
        instance::set_admin_by_username(&self.state.db.pool, username, true)
            .await
            .expect("promotion");
        let api = format!("{}/api/v1", self.http);
        common::arm_admin(&self.client, &api, &account.token, PASSWORD).await;
        account
    }

    async fn site(&self, owner: &Account, public: bool) -> Site {
        let created = self
            .post(
                "/applications",
                owner,
                json!({ "name": "Tableau", "description": "Un site" }),
            )
            .await;
        let id = id_of(&created["application"]["id"]);
        let path = format!("/applications/{id}/oauth2");
        let body = json!({ "redirect_uris": [SITE, "http://127.0.0.1/retour"], "public_client": public, "version": 0 });
        self.ok(Method::PUT, &path, owner, Some(body)).await;
        let secret = if public {
            None
        } else {
            let reset = self
                .post(
                    &format!("{path}/reset-secret"),
                    owner,
                    json!({ "version": 1 }),
                )
                .await;
            Some(reset["client_secret"].as_str().expect("secret").to_string())
        };
        Site {
            id,
            robot: id_of(&created["application"]["bot"]["id"]),
            secret,
        }
    }

    fn asked(&self, site: &Site, scope: &str) -> Value {
        json!({
            "client_id": site.id,
            "redirect_uri": SITE,
            "response_type": "code",
            "scope": scope,
            "code_challenge": challenge(),
            "code_challenge_method": "S256",
        })
    }

    async fn decided(&self, person: &Account, mut asked: Value, changes: Value) -> Answer {
        let fields = asked.as_object_mut().expect("request");
        fields.insert("account_id".into(), json!(person.id));
        fields.insert("accepted".into(), json!(true));
        fields.insert("share_email".into(), json!(true));
        fields.insert("share_guilds".into(), json!(true));
        for (name, value) in changes.as_object().expect("changes") {
            fields.insert(name.clone(), value.clone());
        }
        self.call(
            Method::POST,
            "/oauth2/authorize",
            &person.token,
            Some(asked),
        )
        .await
    }

    async fn code(&self, person: &Account, site: &Site, scope: &str) -> String {
        let answer = self
            .decided(person, self.asked(site, scope), json!({}))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
        code_in(answer.json()["location"].as_str().expect("location"))
    }

    async fn form(&self, path: &str, fields: &[(&str, &str)]) -> Answer {
        read(
            self.client
                .post(format!("{}/api/v1{path}", self.http))
                .form(fields),
        )
        .await
    }

    async fn trade(&self, site: &Site, fields: &[(&str, &str)]) -> Answer {
        let id = site.id.to_string();
        let mut sent = vec![("client_id", id.as_str())];
        if let Some(secret) = &site.secret {
            sent.push(("client_secret", secret));
        }
        sent.extend_from_slice(fields);
        self.form("/oauth2/token", &sent).await
    }

    async fn redeem(&self, site: &Site, code: &str) -> Answer {
        self.trade(
            site,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", SITE),
                ("code_verifier", VERIFIER),
            ],
        )
        .await
    }

    async fn renew(&self, site: &Site, refresh: &str) -> Answer {
        self.trade(
            site,
            &[("grant_type", "refresh_token"), ("refresh_token", refresh)],
        )
        .await
    }

    async fn signed_in(&self, person: &Account, site: &Site, scope: &str) -> Tokens {
        let code = self.code(person, site, scope).await;
        tokens(&self.redeem(site, &code).await)
    }

    async fn me(&self, access: &str) -> Answer {
        self.call(Method::GET, "/oauth2/users/@me", access, None)
            .await
    }

    async fn authorized(&self, person: &Account) -> Vec<Value> {
        self.ok(Method::GET, "/oauth2/authorizations", person, None)
            .await
            .as_array()
            .expect("list")
            .clone()
    }

    async fn guild(&self, owner: &Account, members: &[&Account]) -> Snowflake {
        let guild = self
            .post("/guilds", owner, json!({ "name": "Atelier" }))
            .await;
        let guild = id_of(&guild["id"]);
        let invite = self
            .post(&format!("/guilds/{guild}/invites"), owner, json!({}))
            .await;
        let code = invite["code"].as_str().expect("invite code").to_string();
        for member in members {
            self.post(&format!("/invites/{code}"), member, json!({}))
                .await;
        }
        guild
    }

    async fn connect(&self, account: &Account) -> GatewaySocket {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let identify = json!({ "op": 2, "d": { "token": account.token } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        dispatched(&mut socket, "READY").await;
        socket
    }

    async fn cleanup(self) {
        self.state.db.pool.close().await;
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
}

async fn read(request: reqwest::RequestBuilder) -> Answer {
    let response = request.send().await.expect("request");
    Answer {
        status: response.status(),
        headers: response.headers().clone(),
        text: response.text().await.expect("body"),
    }
}

fn tokens(answer: &Answer) -> Tokens {
    assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    let body = answer.json();
    let text = |name: &str| body[name].as_str().expect(name).to_string();
    Tokens {
        access: text("access_token"),
        refresh: text("refresh_token"),
        scope: text("scope"),
    }
}

async fn dispatched(socket: &mut GatewaySocket, event: &str) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .unwrap_or_else(|_| panic!("{event} before timeout"))
            .expect("gateway still open")
            .expect("gateway frame");
        if let Message::Text(text) = message {
            let frame: Value = serde_json::from_str(&text).expect("gateway json");
            if frame["t"] == event {
                return frame["d"].clone();
            }
        }
    }
}

fn refused(answer: &Answer, status: StatusCode, error: &str) {
    assert_eq!(answer.status, status, "{answer:?}");
    assert_eq!(answer.error(), error, "{answer:?}");
    assert_eq!(answer.header("cache-control"), Some("no-store"));
}

fn refused_code(answer: &Answer, status: StatusCode, code: i64) {
    assert_eq!(answer.status, status, "{answer:?}");
    assert_eq!(answer.json()["code"], code, "{answer:?}");
}

#[tokio::test]
async fn a_person_signs_in_to_a_site_and_takes_the_access_back() {
    let server = spawn_server("parcours").await;
    let dev = server.register("dev_j66a").await;
    let alice = server.register("alice_j66a").await;
    server.proven_address(&alice, "alice@example.org").await;
    let guild = server.guild(&dev, &[&alice]).await;
    server.guild(&dev, &[]).await;
    let site = server.site(&dev, false).await;
    let (mut socket, mut elsewhere) = (server.connect(&alice).await, server.connect(&alice).await);

    let asked = server.asked(&site, EVERY_RIGHT);
    let shown = server
        .post("/oauth2/authorize/preview", &alice, asked.clone())
        .await;
    assert_eq!(shown["account_id"], json!(alice.id));
    assert_eq!(shown["name"], "Tableau");
    assert_eq!(shown["verified"], false);
    assert_eq!(shown["email"], "alice@example.org");
    assert_eq!(shown["sheltered"], false);
    assert_eq!(
        shown["returns_to"],
        json!({ "uri": SITE, "host": "site.example", "local": false })
    );
    assert!(
        server.authorized(&alice).await.is_empty(),
        "nothing before a click"
    );

    let state = "a b&c=é%20#/+";
    let answer = server
        .decided(&alice, asked.clone(), json!({ "state": state }))
        .await;
    assert_eq!(answer.header("cache-control"), Some("no-store"));
    let location = answer.json()["location"]
        .as_str()
        .expect("location")
        .to_string();
    assert!(location.starts_with("https://site.example/retour?depuis=rcord&code="));
    assert_eq!(returned(&location, "state").as_deref(), Some(state));
    assert_eq!(returned(&location, "iss").as_deref(), Some(ISSUER));
    let code = code_in(&location);
    assert_eq!(code.len(), 64);
    dispatched(&mut elsewhere, "OAUTH_AUTHORIZATIONS_UPDATE").await;

    let basic = STANDARD.encode(format!(
        "{}:{}",
        site.id,
        site.secret.as_deref().expect("secret")
    ));
    let traded = read(
        server
            .client
            .post(format!("{}/api/v1/oauth2/token", server.http))
            .header("authorization", format!("Basic {basic}"))
            .form(&[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", SITE),
                ("code_verifier", VERIFIER),
            ]),
    )
    .await;
    let first = tokens(&traded);
    assert_eq!(traded.header("cache-control"), Some("no-store"));
    assert_eq!(traded.json()["token_type"], "Bearer");
    assert_eq!(traded.json()["expires_in"], 3_600);
    assert_eq!(first.scope, EVERY_RIGHT);

    let me = server.me(&first.access).await;
    assert_eq!(
        me.json(),
        json!({
            "id": alice.id,
            "username": "alice_j66a",
            "display_name": me.json()["display_name"],
            "avatar_url": null,
            "banner_url": null,
            "email": "alice@example.org",
            "verified": true,
        })
    );
    let listed = server
        .call(Method::GET, "/oauth2/users/@me/guilds", &first.access, None)
        .await
        .json();
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    assert_eq!(listed[0]["id"], json!(guild));
    assert_eq!(listed[0]["owner"], false);
    assert!(listed[0]["permissions"].as_u64().is_some());
    let member = format!("/oauth2/users/@me/guilds/{guild}/member");
    let card = server.call(Method::GET, &member, &first.access, None).await;
    assert_eq!(card.json()["user_id"], json!(alice.id));
    assert!(!format!("{listed}{}", card.text).contains("channel"));
    server
        .ok(
            Method::DELETE,
            &format!("/guilds/{guild}/members/me"),
            &alice,
            None,
        )
        .await;
    let listed = server
        .call(Method::GET, "/oauth2/users/@me/guilds", &first.access, None)
        .await;
    assert_eq!(listed.text, "[]", "read at the instant of the request");
    let card = server.call(Method::GET, &member, &first.access, None).await;
    refused(&card, StatusCode::NOT_FOUND, "not_found");

    let second = tokens(&server.renew(&site, &first.refresh).await);
    refused(
        &server.me(&first.access).await,
        StatusCode::UNAUTHORIZED,
        "invalid_token",
    );
    assert_eq!(server.me(&second.access).await.status, StatusCode::OK);
    let apps = server.authorized(&alice).await;
    assert_eq!(apps[0]["name"], "Tableau");
    assert_eq!(
        apps[0]["scopes"],
        json!(["identify", "email", "guilds", "guilds.members.read"])
    );
    assert!(apps[0]["last_used_at"].as_i64().is_some());

    let shown = server
        .post("/oauth2/authorize/preview", &alice, asked)
        .await;
    assert_eq!(
        shown["name"], "Tableau",
        "asked again even when already given"
    );
    let export = server
        .call(Method::GET, "/users/@me/export", &alice.token, None)
        .await;
    assert_eq!(
        export.json()["authorized_applications"][0]["name"],
        "Tableau"
    );
    assert!(!export.text.contains(&second.access) && !export.text.contains("rcord_o"));

    while tokio::time::timeout(Duration::from_millis(300), socket.next())
        .await
        .is_ok()
    {}
    let path = format!("/oauth2/authorizations/{}", site.id);
    let left = server.ok(Method::DELETE, &path, &alice, None).await;
    assert_eq!(left, json!([]));
    dispatched(&mut socket, "OAUTH_AUTHORIZATIONS_UPDATE").await;
    refused(
        &server.me(&second.access).await,
        StatusCode::UNAUTHORIZED,
        "invalid_token",
    );
    refused(
        &server.renew(&site, &second.refresh).await,
        StatusCode::BAD_REQUEST,
        "invalid_grant",
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_bad_request_stays_in_rcord_until_the_person_clicks() {
    let server = spawn_server("erreurs").await;
    let dev = server.register("dev_j66a_err").await;
    let alice = server.register("alice_j66a_err").await;
    let site = server.site(&dev, true).await;
    let good = server.asked(&site, "identify");
    let changed = |changes: Value| {
        let mut asked = good.clone();
        for (name, value) in changes.as_object().expect("changes") {
            asked[name] = value.clone();
        }
        asked
    };
    for unknown in ["12", "", "abc", "-1"] {
        let asked = changed(json!({ "client_id": unknown }));
        for path in ["/oauth2/authorize/preview", "/oauth2/authorize"] {
            let mut body = asked.clone();
            body["account_id"] = json!(alice.id);
            body["accepted"] = json!(true);
            let answer = server
                .call(Method::POST, path, &alice.token, Some(body))
                .await;
            assert_eq!(
                answer.status,
                StatusCode::NOT_FOUND,
                "{unknown}: {answer:?}"
            );
        }
    }
    for address in [
        json!(null),
        json!("https://site.example/retour"),
        json!("https://site.example/retour?depuis=rcord&x=1"),
        json!("https://site.example.evil.test/retour?depuis=rcord"),
        json!("http://site.example/retour?depuis=rcord"),
        json!("https://SITE.example/retour?depuis=rcord"),
        json!("http://127.0.0.1:0/retour"),
        json!("http://localhost/retour"),
    ] {
        let asked = changed(json!({ "redirect_uri": address }));
        for accepted in [true, false] {
            let answer = server
                .decided(&alice, asked.clone(), json!({ "accepted": accepted }))
                .await;
            refused_code(&answer, StatusCode::BAD_REQUEST, REDIRECT_REFUSED);
        }
    }
    let alice = server.register("lea_j66a_err").await;
    for (changes, fault) in [
        (
            json!({ "response_type": "token" }),
            "unsupported_response_type",
        ),
        (json!({ "response_type": null }), "invalid_request"),
        (
            json!({ "scope": "identify messages.read" }),
            "invalid_scope",
        ),
        (json!({ "scope": "email" }), "invalid_scope"),
        (
            json!({ "scope": "identify applications.commands" }),
            "invalid_scope",
        ),
        (
            json!({ "scope": "guilds applications.commands" }),
            "invalid_scope",
        ),
        (json!({ "scope": "" }), "invalid_scope"),
        (
            json!({ "code_challenge": null, "code_challenge_method": null }),
            "invalid_request",
        ),
        (
            json!({ "code_challenge_method": "plain" }),
            "invalid_request",
        ),
        (json!({ "code_challenge_method": null }), "invalid_request"),
        (json!({ "code_challenge": "court" }), "invalid_request"),
    ] {
        let asked = changed(changes);
        let shown = server
            .post("/oauth2/authorize/preview", &alice, asked.clone())
            .await;
        assert_eq!(shown["fault"], fault, "{asked}");
        let answer = server
            .decided(&alice, asked, json!({ "state": "xyz" }))
            .await;
        let location = answer.json()["location"]
            .as_str()
            .expect("location")
            .to_string();
        assert_eq!(returned(&location, "error").as_deref(), Some(fault));
        assert_eq!(returned(&location, "state").as_deref(), Some("xyz"));
        assert_eq!(returned(&location, "code"), None);
    }
    let answer = server
        .call(
            Method::POST,
            "/oauth2/authorize/preview",
            &alice.token,
            Some(changed(json!({ "scope": "applications.commands" }))),
        )
        .await;
    refused_code(&answer, StatusCode::FORBIDDEN, INSTALL_REFUSED);
    let answer = server
        .decided(
            &alice,
            good.clone(),
            json!({ "accepted": false, "state": "xyz" }),
        )
        .await;
    let location = answer.json()["location"]
        .as_str()
        .expect("location")
        .to_string();
    assert_eq!(
        returned(&location, "error").as_deref(),
        Some("access_denied")
    );
    for state in ["a".repeat(1_025), "a\nb".to_string()] {
        let answer = server
            .decided(&alice, good.clone(), json!({ "state": state }))
            .await;
        assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    }
    let answer = server
        .decided(&alice, good.clone(), json!({ "account_id": dev.id }))
        .await;
    refused_code(&answer, StatusCode::FORBIDDEN, ACCOUNT_CHANGED);
    assert!(server.authorized(&alice).await.is_empty());

    let local = "http://127.0.0.1:53124/retour";
    let answer = server
        .decided(&alice, changed(json!({ "redirect_uri": local })), json!({}))
        .await;
    let location = answer.json()["location"]
        .as_str()
        .expect("location")
        .to_string();
    assert!(
        location.starts_with(&format!("{local}?code=")),
        "{location}"
    );
    let code = code_in(&location);
    let traded = server
        .trade(
            &site,
            &[
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", local),
                ("code_verifier", VERIFIER),
            ],
        )
        .await;
    assert_eq!(tokens(&traded).scope, "identify");
    server.cleanup().await;
}

#[tokio::test]
async fn an_application_that_changed_since_it_was_shown_is_read_again_before_any_agreement() {
    let server = spawn_server("relue").await;
    let dev = server.register("dev_j66a_relue").await;
    let alice = server.register("alice_j66a_relue").await;
    let site = server.site(&dev, false).await;
    let asked = server.asked(&site, "identify");
    let shown = async || {
        let read = server
            .post("/oauth2/authorize/preview", &alice, asked.clone())
            .await;
        json!({ "name": read["name"], "icon_url": read["icon_url"], "verified": read["verified"] })
    };
    let before = shown().await;
    let path = format!("/applications/{}", site.id);
    let renamed = Some(json!({ "name": "Banque" }));
    server.ok(Method::PATCH, &path, &dev, renamed).await;
    let late = server
        .decided(&alice, asked.clone(), json!({ "shown": before }))
        .await;
    assert_eq!(late.status, StatusCode::FORBIDDEN, "{late:?}");
    assert_eq!(late.json()["code"], 40183);
    let mut promoted = shown().await;
    promoted["verified"] = json!(true);
    let late = server
        .decided(&alice, asked.clone(), json!({ "shown": promoted }))
        .await;
    assert_eq!(late.json()["code"], 40183, "{late:?}");
    let left: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM oauth_grants")
        .fetch_one(&server.state.db.pool)
        .await
        .expect("grants");
    assert_eq!(left, 0);
    let refusal = json!({ "shown": before, "accepted": false });
    let refusal = server.decided(&alice, asked.clone(), refusal).await;
    let location = refusal.json()["location"].as_str().map(str::to_string);
    let location = location.expect("a refusal always goes through");
    assert_eq!(
        returned(&location, "error").as_deref(),
        Some("access_denied")
    );
    let read_again = json!({ "shown": shown().await });
    let given = server.decided(&alice, asked.clone(), read_again).await;
    assert_eq!(given.status, StatusCode::OK, "{given:?}");
    server.cleanup().await;
}

#[tokio::test]
async fn a_code_serves_once_to_the_client_the_address_and_the_challenge_it_was_made_for() {
    let server = spawn_server("codes").await;
    let dev = server.register("dev_j66a_codes").await;
    let alice = server.register("alice_j66a_codes").await;
    let site = server.site(&dev, false).await;
    let rival = server.site(&dev, false).await;
    let invalid = |answer: &Answer| refused(answer, StatusCode::BAD_REQUEST, "invalid_grant");

    let code = server.code(&alice, &site, "identify").await;
    invalid(&server.redeem(&rival, &code).await);
    let first = tokens(&server.redeem(&site, &code).await);
    invalid(&server.redeem(&site, &code).await);
    refused(
        &server.me(&first.access).await,
        StatusCode::UNAUTHORIZED,
        "invalid_token",
    );

    let trade = |code: String, address: &'static str, verifier: Option<&'static str>| {
        let (server, site) = (&server, &site);
        async move {
            let mut fields = vec![
                ("grant_type", "authorization_code"),
                ("code", code.as_str()),
                ("redirect_uri", address),
            ];
            fields.extend(verifier.map(|verifier| ("code_verifier", verifier)));
            server.trade(site, &fields).await
        }
    };
    let wrong = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    for (address, verifier) in [
        ("https://site.example/retour", Some(VERIFIER)),
        (SITE, Some(wrong)),
        (SITE, None),
    ] {
        let code = server.code(&alice, &site, "identify").await;
        invalid(&trade(code.clone(), address, verifier).await);
        invalid(&trade(code, SITE, Some(VERIFIER)).await);
    }
    let mut unproven = server.asked(&site, "identify");
    unproven["code_challenge"] = json!(null);
    unproven["code_challenge_method"] = json!(null);
    let answer = server.decided(&alice, unproven.clone(), json!({})).await;
    let code = code_in(answer.json()["location"].as_str().expect("location"));
    invalid(&trade(code, SITE, Some(VERIFIER)).await);
    let answer = server.decided(&alice, unproven, json!({})).await;
    let code = code_in(answer.json()["location"].as_str().expect("location"));
    tokens(&trade(code, SITE, None).await);

    let code = server.code(&alice, &site, "identify").await;
    sqlx::query("UPDATE oauth_codes SET expires_at = expires_at - 60")
        .execute(&server.state.db.pool)
        .await
        .expect("a minute later");
    invalid(&server.redeem(&site, &code).await);

    let code = server.code(&alice, &site, "identify").await;
    let settings = format!("/applications/{}/oauth2", site.id);
    let body = json!({ "redirect_uris": ["https://autre.example/"], "public_client": false, "version": 2 });
    server.ok(Method::PUT, &settings, &dev, Some(body)).await;
    invalid(&server.redeem(&site, &code).await);
    server.cleanup().await;
}

#[tokio::test]
async fn a_stolen_refresh_token_closes_the_whole_login_and_a_client_proves_who_it_is() {
    let server = spawn_server("renouvellement").await;
    let dev = server.register("dev_j66a_renew").await;
    let alice = server.register("alice_j66a_renew").await;
    let site = server.site(&dev, false).await;
    let rival = server.site(&dev, false).await;
    let kept = server.signed_in(&alice, &site, "identify").await;
    let first = server.signed_in(&alice, &site, "identify guilds").await;
    let kept = tokens(&server.renew(&site, &kept.refresh).await);
    refused(
        &server.renew(&rival, &first.refresh).await,
        StatusCode::BAD_REQUEST,
        "invalid_grant",
    );
    let wider = server
        .trade(
            &site,
            &[
                ("grant_type", "refresh_token"),
                ("refresh_token", &first.refresh),
                ("scope", "identify email"),
            ],
        )
        .await;
    refused(&wider, StatusCode::BAD_REQUEST, "invalid_scope");
    let second = tokens(&server.renew(&site, &first.refresh).await);
    let third = tokens(&server.renew(&site, &second.refresh).await);
    refused(
        &server.renew(&site, &first.refresh).await,
        StatusCode::BAD_REQUEST,
        "invalid_grant",
    );
    refused(
        &server.me(&third.access).await,
        StatusCode::UNAUTHORIZED,
        "invalid_token",
    );
    refused(
        &server.renew(&site, &third.refresh).await,
        StatusCode::BAD_REQUEST,
        "invalid_grant",
    );
    assert_eq!(server.me(&kept.access).await.status, StatusCode::OK);

    let id = site.id.to_string();
    let secret = site.secret.clone().expect("secret");
    let grant = ("grant_type", "refresh_token");
    let presented = ("refresh_token", kept.refresh.as_str());
    for fields in [
        vec![("client_id", id.as_str()), grant, presented],
        vec![
            ("client_id", id.as_str()),
            ("client_secret", "faux"),
            grant,
            presented,
        ],
        vec![("client_secret", secret.as_str()), grant, presented],
        vec![
            ("client_id", "1"),
            ("client_secret", secret.as_str()),
            grant,
            presented,
        ],
    ] {
        let answer = server.form("/oauth2/token", &fields).await;
        refused(&answer, StatusCode::UNAUTHORIZED, "invalid_client");
        assert!(answer.header("www-authenticate").is_some());
    }
    let signed = [
        ("client_id", id.as_str()),
        ("client_secret", secret.as_str()),
    ];
    let twice = [&signed[..], &[grant, grant, presented]].concat();
    refused(
        &server.form("/oauth2/token", &twice).await,
        StatusCode::BAD_REQUEST,
        "invalid_request",
    );
    let other = [&signed[..], &[("grant_type", "password")]].concat();
    refused(
        &server.form("/oauth2/token", &other).await,
        StatusCode::BAD_REQUEST,
        "unsupported_grant_type",
    );
    let in_json = server
        .call(
            Method::POST,
            "/oauth2/token",
            "",
            Some(json!({ "client_id": id, "grant_type": "refresh_token" })),
        )
        .await;
    refused(&in_json, StatusCode::BAD_REQUEST, "invalid_request");

    let unknown = [&signed[..], &[("token", "rcord_oat_inconnu")]].concat();
    let answer = server.form("/oauth2/token/revoke", &unknown).await;
    assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    let revoked = [&signed[..], &[("token", kept.access.as_str())]].concat();
    let answer = server.form("/oauth2/token/revoke", &revoked).await;
    assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    refused(
        &server.renew(&site, &kept.refresh).await,
        StatusCode::BAD_REQUEST,
        "invalid_grant",
    );
    assert!(server.authorized(&alice).await.is_empty());
    server.cleanup().await;
}

fn routes_in(directory: &Path, found: &mut Vec<String>) {
    for entry in std::fs::read_dir(directory).expect("sources") {
        let path = entry.expect("a file").path();
        if path.is_dir() {
            routes_in(&path, found);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            let text = std::fs::read_to_string(&path).expect("a source");
            let served = text.split("#[cfg(test)]").next().unwrap_or_default();
            if !served.contains("Router::new()") {
                continue;
            }
            found.extend(
                served
                    .split(".route(")
                    .skip(1)
                    .map(|rest| match rest.trim_start().strip_prefix('"') {
                        Some(literal) => literal.split('"').next().unwrap_or_default(),
                        None => rest
                            .trim_start()
                            .split([',', '('])
                            .next()
                            .unwrap_or_default(),
                    })
                    .map(str::to_string),
            );
        }
    }
}

fn served_paths() -> Vec<String> {
    let mut found = Vec::new();
    routes_in(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    found.sort();
    found.dedup();
    let paths: Vec<String> = found
        .into_iter()
        .flat_map(|route| match route.as_str() {
            "/health" | "/metrics" | "/gateway" => vec![route],
            literal if literal.starts_with("/public") => vec![route],
            literal if literal.starts_with('/') => vec![format!("/api/v1{route}")],
            "RELAY_PATH" => vec![format!("/api/v1{}", rcord_proto::relay::RELAY_PATH)],
            "rcord_proto::bot_voice::BOT_VOICE_PATH" => {
                vec![format!("/api/v1{}", rcord_proto::bot_voice::BOT_VOICE_PATH)]
            }
            "SANDBOX_ROUTE" => vec![rcord_proto::plugins::SANDBOX_ROUTE.to_string()],
            "crate::connections::CALLBACK_ROUTE" => {
                vec![rcord_server::connections::CALLBACK_ROUTE.to_string()]
            }
            "crate::connections::atproto::CLIENT_METADATA_ROUTE" => {
                vec![rcord_server::connections::atproto::CLIENT_METADATA_ROUTE.to_string()]
            }
            "api::oauth2::METADATA_ROUTE" => {
                vec![rcord_server::api::oauth2::METADATA_ROUTE.to_string()]
            }
            "INVITE_PAGE_ROUTE" | "UI_SOUND_ROUTE" | "path" | "ROOM" => Vec::new(),
            unknown => panic!("a route the list cannot read: {unknown}"),
        })
        .collect();
    assert!(paths.len() > 380, "{} routes", paths.len());
    paths
}

fn filled(path: &str) -> String {
    let mut open = false;
    path.chars()
        .filter_map(|letter| match letter {
            '{' => {
                open = true;
                Some('1')
            }
            '}' => {
                open = false;
                None
            }
            other => (!open).then_some(other),
        })
        .collect()
}

#[tokio::test]
async fn a_token_given_to_a_site_opens_no_other_door() {
    let server = spawn_server("portes").await;
    let dev = server.admin("dev_j66a_portes").await;
    let site = server.site(&dev, false).await;
    let live = server.signed_in(&dev, &site, EVERY_RIGHT).await;
    let ended = server.signed_in(&dev, &site, EVERY_RIGHT).await;
    let renewed = tokens(&server.renew(&site, &ended.refresh).await);
    let app = rcord_server::app::router(server.state.clone());
    let mut visitors = 0u32;
    let mut sent = |method: &Method, path: &str, token: Option<&str>| {
        visitors += 1;
        let [_, high, middle, low] = visitors.to_be_bytes();
        let mut request = Request::builder()
            .method(method.as_str())
            .uri(path)
            .header("content-type", "application/json");
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let mut request = request.body(Body::from("{}")).expect("request");
        let address = SocketAddr::from((Ipv4Addr::new(127, high, middle, low), 9));
        request.extensions_mut().insert(ConnectInfo(address));
        let app = app.clone();
        async move { app.oneshot(request).await.expect("answer") }
    };
    let (mut closed, mut free) = (0, 0);
    for route in served_paths() {
        let path = filled(&route);
        if path.starts_with("/api/v1/oauth2/users/@me") {
            continue;
        }
        for method in [
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ] {
            let alone = sent(&method, &path, None).await.status();
            if alone == StatusCode::METHOD_NOT_ALLOWED {
                continue;
            }
            let held = sent(&method, &path, Some(&live.access)).await.status();
            if alone == StatusCode::UNAUTHORIZED && !path.starts_with("/api/v1/oauth2/token") {
                closed += 1;
                assert_eq!(held, StatusCode::FORBIDDEN, "{method} {path}");
                for old in [&ended.access, "rcord_oat_inconnu"] {
                    let answer = sent(&method, &path, Some(old)).await.status();
                    assert_eq!(answer, StatusCode::UNAUTHORIZED, "{method} {path}");
                }
            } else {
                free += 1;
                assert_eq!(held, alone, "{method} {path}");
            }
        }
    }
    assert!(closed > 460 && free < 90, "{closed} closed, {free} free");
    for path in [
        "/api/v1/dms",
        "/api/v1/users/@me",
        "/api/v1/admin/overview",
        "/api/v1/guilds/1/messages",
        "/metrics",
    ] {
        let answer = sent(&Method::GET, path, Some(&renewed.refresh)).await;
        let expected = if path.ends_with("/messages") {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::FORBIDDEN
        };
        assert_eq!(answer.status(), expected, "{path}");
    }
    let password = json!({ "current_password": PASSWORD, "new_password": NEW_PASSWORD });
    let answer = server
        .call(Method::POST, "/auth/password", &live.access, Some(password))
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    for (opcode, body) in [
        (2, json!({ "token": live.access })),
        (
            6,
            json!({ "token": live.access, "session_id": "x", "seq": 0 }),
        ),
    ] {
        let (mut socket, _) = connect_async(&server.gateway).await.expect("gateway");
        socket
            .send(Message::Text(
                json!({ "op": opcode, "d": body }).to_string().into(),
            ))
            .await
            .expect("frame");
        loop {
            match tokio::time::timeout(FRAME_TIMEOUT, socket.next())
                .await
                .expect("the gateway answers")
            {
                Some(Ok(Message::Text(text))) => {
                    assert!(
                        !text.contains("READY") && !text.contains("RESUMED"),
                        "{text}"
                    );
                    let frame: Value = serde_json::from_str(&text).expect("json");
                    if frame["op"] == 9 {
                        break;
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => {}
            }
        }
    }
    let session = server.me(&dev.token).await;
    refused(&session, StatusCode::UNAUTHORIZED, "invalid_token");
    let narrow = server.signed_in(&dev, &site, "identify").await;
    for path in [
        "/oauth2/users/@me/guilds",
        "/oauth2/users/@me/guilds/1/member",
    ] {
        let answer = server.call(Method::GET, path, &narrow.access, None).await;
        refused(&answer, StatusCode::FORBIDDEN, "insufficient_scope");
    }
    server.cleanup().await;
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    Revoked,
    PasswordChanged,
    PasswordRecovered,
    PasswordResetByAnAdministrator,
    Suspended,
    Deleted,
    SiteDeleted,
    OwnerSuspended,
    OwnerDeleted,
}

#[tokio::test]
async fn every_cut_ends_the_accesses_the_refresh_tokens_and_the_pending_codes_at_once() {
    let server = spawn_server("coupures").await;
    let admin = server.admin("admin_j66a").await;
    let steady = server.site(&admin, false).await;
    for (index, cut) in [
        Cut::Revoked,
        Cut::PasswordChanged,
        Cut::PasswordRecovered,
        Cut::PasswordResetByAnAdministrator,
        Cut::Suspended,
        Cut::Deleted,
        Cut::SiteDeleted,
        Cut::OwnerSuspended,
        Cut::OwnerDeleted,
    ]
    .into_iter()
    .enumerate()
    {
        let person = server.register(&format!("personne_j66a_{index}")).await;
        let owned = matches!(
            cut,
            Cut::SiteDeleted | Cut::OwnerSuspended | Cut::OwnerDeleted
        );
        let owner = if owned {
            Some(server.register(&format!("dev_j66a_{index}")).await)
        } else {
            None
        };
        let own = match &owner {
            Some(owner) => Some(server.site(owner, false).await),
            None => None,
        };
        let site = own.as_ref().unwrap_or(&steady);
        let given = server.signed_in(&person, site, "identify").await;
        let pending = server.code(&person, site, "identify").await;
        assert_eq!(server.me(&given.access).await.status, StatusCode::OK);
        let deletion = Some(json!({ "password": PASSWORD }));
        match (cut, &owner) {
            (Cut::Revoked, _) => {
                let path = format!("/oauth2/authorizations/{}", site.id);
                server.ok(Method::DELETE, &path, &person, None).await;
            }
            (Cut::PasswordChanged, _) => {
                let body = json!({ "current_password": PASSWORD, "new_password": NEW_PASSWORD });
                server.post("/auth/password", &person, body).await;
            }
            (Cut::PasswordRecovered, _) => {
                let now = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .map(|elapsed| elapsed.as_secs() as i64)
                    .unwrap_or_default();
                let token = "a".repeat(64);
                let hash = sessions::token_hash(&token);
                let pool = &server.state.db.pool;
                emails::issue_reset(pool, person.id, "p@example.org", &hash, now, now + 600)
                    .await
                    .expect("reset token");
                let body = json!({ "token": token, "new_password": NEW_PASSWORD });
                let answer = server
                    .call(Method::POST, "/auth/password-reset/confirm", "", Some(body))
                    .await;
                assert!(answer.status.is_success(), "{answer:?}");
            }
            (Cut::PasswordResetByAnAdministrator, _) => {
                let path = format!("/admin/users/{}/password", person.id);
                let body = json!({ "new_password": NEW_PASSWORD });
                server.post(&path, &admin, body).await;
            }
            (Cut::Suspended, _) => {
                let path = format!("/admin/users/{}", person.id);
                let body = Some(json!({ "is_disabled": true }));
                server.ok(Method::PATCH, &path, &admin, body).await;
            }
            (Cut::Deleted, _) => {
                let answer = server
                    .call(Method::DELETE, "/users/@me", &person.token, deletion)
                    .await;
                assert!(answer.status.is_success(), "{answer:?}");
            }
            (Cut::SiteDeleted, Some(owner)) => {
                let path = format!("/applications/{}", site.id);
                let answer = server.call(Method::DELETE, &path, &owner.token, None).await;
                assert!(answer.status.is_success(), "{answer:?}");
            }
            (Cut::OwnerSuspended, Some(owner)) => {
                let path = format!("/admin/users/{}", owner.id);
                let body = Some(json!({ "is_disabled": true }));
                server.ok(Method::PATCH, &path, &admin, body).await;
            }
            (Cut::OwnerDeleted, Some(owner)) => {
                let answer = server
                    .call(Method::DELETE, "/users/@me", &owner.token, deletion)
                    .await;
                assert!(answer.status.is_success(), "{answer:?}");
            }
            (_, None) => unreachable!("an owner for {cut:?}"),
        }
        let left: i64 = sqlx::query_scalar(
            "SELECT (SELECT COUNT(*) FROM oauth_grants WHERE user_id = ?1)
                  + (SELECT COUNT(*) FROM oauth_codes) + (SELECT COUNT(*) FROM oauth_logins)",
        )
        .bind(person.id.as_u64() as i64)
        .fetch_one(&server.state.db.pool)
        .await
        .expect("rows left");
        assert_eq!(left, 0, "{cut:?}");
        refused(
            &server.me(&given.access).await,
            StatusCode::UNAUTHORIZED,
            "invalid_token",
        );
        for answer in [
            server.renew(site, &given.refresh).await,
            server.redeem(site, &pending).await,
        ] {
            assert!(
                matches!(answer.error().as_str(), "invalid_grant" | "invalid_client"),
                "{cut:?}: {answer:?}"
            );
        }
    }
    server.cleanup().await;
}

#[tokio::test]
async fn an_exchange_under_way_at_the_instant_of_a_cut_leaves_nothing_behind() {
    let server = spawn_server("course").await;
    let dev = server.register("dev_j66a_course").await;
    let alice = server.register("alice_j66a_course").await;
    let site = server.site(&dev, false).await;
    let path = format!("/oauth2/authorizations/{}", site.id);
    for _ in 0..8 {
        let given = server.signed_in(&alice, &site, "identify").await;
        let code = server.code(&alice, &site, "identify").await;
        let (_, traded, renewed) = tokio::join!(
            server.call(Method::DELETE, &path, &alice.token, None),
            server.redeem(&site, &code),
            server.renew(&site, &given.refresh),
        );
        for answer in [traded, renewed] {
            if answer.status == StatusCode::OK {
                refused(
                    &server.me(&tokens(&answer).access).await,
                    StatusCode::UNAUTHORIZED,
                    "invalid_token",
                );
            }
        }
        assert!(server.authorized(&alice).await.is_empty());
    }
    server.cleanup().await;
}

fn masked(answer: &Answer, secrets: &[String]) -> String {
    let mut headers: Vec<String> = answer
        .headers
        .iter()
        .filter(|(name, _)| *name != "date")
        .map(|(name, value)| format!("{name}: {value:?}"))
        .collect();
    headers.sort();
    let mut text = format!("{} {headers:?} {}", answer.status, answer.text);
    for secret in secrets {
        text = text.replace(secret, &"*".repeat(secret.len()));
    }
    text
}

#[tokio::test]
async fn a_site_cannot_tell_a_protected_account_from_a_person_who_refused() {
    let server = spawn_server("protege").await;
    let dev = server.register("dev_j66a_abri").await;
    let plain = server.register("personne_a_j66a").await;
    let young = server.register_as("personne_b_j66a", true).await;
    server.proven_address(&plain, "a@example.org").await;
    server.proven_address(&young, "b@example.org").await;
    let guild = server.guild(&dev, &[&plain, &young]).await;
    let site = server.site(&dev, false).await;
    let asked = server.asked(&site, EVERY_RIGHT);
    let shown = server
        .post("/oauth2/authorize/preview", &young, asked.clone())
        .await;
    assert_eq!(shown["sheltered"], true);
    assert_eq!(shown["email"], json!(null));

    let mut seen: Vec<Vec<String>> = Vec::new();
    for (person, name, shared) in [
        (&plain, "personne_a_j66a", false),
        (&young, "personne_b_j66a", true),
    ] {
        let decision = json!({ "share_email": shared, "share_guilds": shared, "state": "s" });
        let answer = server.decided(person, asked.clone(), decision).await;
        let location = answer.json()["location"]
            .as_str()
            .expect("location")
            .to_string();
        let code = code_in(&location);
        let traded = server.redeem(&site, &code).await;
        let first = tokens(&traded);
        let renewed = server.renew(&site, &first.refresh).await;
        let second = tokens(&renewed);
        let secrets: Vec<String> = [
            &code,
            &first.access,
            &first.refresh,
            &second.access,
            &second.refresh,
        ]
        .into_iter()
        .cloned()
        .chain([person.id.to_string(), name.to_string()])
        .collect();
        let mut answers = vec![masked(&traded, &secrets), masked(&renewed, &secrets)];
        answers.push(location.replace(&code, "*"));
        for path in [
            "/oauth2/users/@me".to_string(),
            "/oauth2/users/@me/guilds".to_string(),
            format!("/oauth2/users/@me/guilds/{guild}/member"),
            "/oauth2/users/@me/guilds/1/member".to_string(),
        ] {
            let answer = server.call(Method::GET, &path, &second.access, None).await;
            answers.push(masked(&answer, &secrets));
        }
        for word in ["protect", "sheltered", "age", "famil"] {
            for answer in &answers {
                let read = answer.replace("cache-control", "").replace("max-age", "");
                let read = read.replace("message", "");
                assert!(!read.contains(&format!("\"{word}")), "{word}: {answer}");
            }
        }
        seen.push(answers);
    }
    assert_eq!(seen[0], seen[1], "byte for byte, identifiers aside");
    server.cleanup().await;
}

#[tokio::test]
async fn an_account_that_becomes_protected_looks_like_one_that_withdrew_its_agreement() {
    let server = spawn_server("devenu").await;
    let dev = server.register("dev_j66a_devenu").await;
    let alice = server.register("alice_j66a_devenu").await;
    server.proven_address(&alice, "alice@example.org").await;
    let site = server.site(&dev, false).await;
    let modest = server.site(&dev, false).await;
    let bob = server.register("bob_j66a_devenu").await;
    let kept = server.signed_in(&alice, &modest, "identify").await;
    let mut seen: Vec<Vec<(StatusCode, String)>> = Vec::new();
    for (person, method, path, body) in [
        (
            &bob,
            Method::DELETE,
            format!("/oauth2/authorizations/{}", site.id),
            None,
        ),
        (
            &alice,
            Method::PATCH,
            "/users/@me/safety".to_string(),
            Some(json!({ "protected": true })),
        ),
    ] {
        let given = server.signed_in(person, &site, EVERY_RIGHT).await;
        let pending = server.code(person, &site, EVERY_RIGHT).await;
        server.ok(method, &path, person, body).await;
        let guilds = "/oauth2/users/@me/guilds";
        let answers = [
            server.me(&given.access).await,
            server.call(Method::GET, guilds, &given.access, None).await,
            server.redeem(&site, &pending).await,
            server.renew(&site, &given.refresh).await,
        ];
        refused(&answers[0], StatusCode::UNAUTHORIZED, "invalid_token");
        seen.push(
            answers
                .into_iter()
                .map(|answer| (answer.status, answer.text))
                .collect(),
        );
    }
    assert_eq!(seen[0], seen[1], "byte for byte");
    assert_eq!(server.me(&kept.access).await.status, StatusCode::OK);
    let left = server.authorized(&alice).await;
    assert_eq!(left.len(), 1, "{left:?}");
    assert_eq!(left[0]["application_id"], json!(modest.id));

    let unproven = server.signed_in(&bob, &site, EVERY_RIGHT).await;
    assert_eq!(unproven.scope, "identify guilds guilds.members.read");
    assert!(!server.me(&unproven.access).await.text.contains("email"));
    server.cleanup().await;
}

#[tokio::test]
async fn any_site_may_call_the_four_public_doors_without_a_cookie_and_no_other() {
    let server = spawn_server("cors").await;
    let dev = server.register("dev_j66a_cors").await;
    let site = server.site(&dev, true).await;
    let origin = "https://site.example";
    let asked = |path: &str, method: &str| {
        server
            .client
            .request(Method::OPTIONS, format!("{}{path}", server.http))
            .header("origin", origin)
            .header("access-control-request-method", method)
            .header(
                "access-control-request-headers",
                "authorization,content-type",
            )
    };
    for (path, method) in [
        ("/api/v1/oauth2/token", "POST"),
        ("/api/v1/oauth2/token/revoke", "POST"),
        ("/api/v1/oauth2/users/@me", "GET"),
        ("/api/v1/oauth2/users/@me/guilds", "GET"),
        ("/.well-known/oauth-authorization-server", "GET"),
    ] {
        let answer = read(asked(path, method)).await;
        assert!(answer.status.is_success(), "{path}: {answer:?}");
        assert_eq!(answer.header("access-control-allow-origin"), Some("*"));
        assert_eq!(answer.header("access-control-allow-credentials"), None);
        assert!(answer
            .header("access-control-allow-headers")
            .is_some_and(|names| names.contains("authorization")));
    }
    for path in [
        "/api/v1/oauth2/authorize",
        "/api/v1/oauth2/authorize/preview",
        "/api/v1/oauth2/authorizations",
        "/api/v1/oauth2/users/@mex",
        "/api/v1/users/@me",
        "/api/v1/auth/refresh",
    ] {
        let answer = read(asked(path, "POST")).await;
        assert_eq!(answer.header("access-control-allow-origin"), None, "{path}");
    }
    let code = server.code(&dev, &site, "identify").await;
    let id = site.id.to_string();
    let traded = read(
        server
            .client
            .post(format!("{}/api/v1/oauth2/token", server.http))
            .header("origin", origin)
            .header("cookie", "rcord_refresh=abc")
            .form(&[
                ("client_id", id.as_str()),
                ("grant_type", "authorization_code"),
                ("code", &code),
                ("redirect_uri", SITE),
                ("code_verifier", VERIFIER),
            ]),
    )
    .await;
    tokens(&traded);
    assert_eq!(traded.header("access-control-allow-origin"), Some("*"));
    let mut body = server.asked(&site, "identify");
    body["account_id"] = json!(dev.id);
    body["accepted"] = json!(true);
    let foreign = read(
        server
            .client
            .post(format!("{}/api/v1/oauth2/authorize", server.http))
            .header("origin", origin)
            .bearer_auth(&dev.token)
            .json(&body),
    )
    .await;
    assert_eq!(foreign.status, StatusCode::FORBIDDEN, "{foreign:?}");
    assert_eq!(foreign.header("access-control-allow-origin"), None);

    let known = read(server.client.get(format!(
        "{}/.well-known/oauth-authorization-server",
        server.http
    )))
    .await
    .json();
    assert_eq!(known["issuer"], ISSUER);
    assert_eq!(
        known["authorization_endpoint"],
        format!("{ISSUER}/oauth2/authorize")
    );
    assert_eq!(
        known["token_endpoint"],
        format!("{ISSUER}/api/v1/oauth2/token")
    );
    assert_eq!(known["code_challenge_methods_supported"], json!(["S256"]));
    assert_eq!(known["response_types_supported"], json!(["code"]));
    server.cleanup().await;
}

#[tokio::test]
async fn the_settings_of_a_site_belong_to_its_owner_and_two_tabs_never_overwrite_each_other() {
    let server = spawn_server("portail").await;
    let dev = server.register("dev_j66a_portail").await;
    let rival = server.register("rival_j66a_portail").await;
    let site = server.site(&dev, false).await;
    let secret = site.secret.clone().expect("secret");
    assert!(secret.starts_with("rcord_ocs_") && secret.len() == 74);
    let path = format!("/applications/{}/oauth2", site.id);
    let read = server.ok(Method::GET, &path, &dev, None).await;
    assert_eq!(read["has_secret"], true);
    assert_eq!(read["version"], 2);
    assert!(!read.to_string().contains("rcord_ocs_"));
    let stored: String = sqlx::query_scalar("SELECT oauth_client_secret_hash FROM applications")
        .fetch_one(&server.state.db.pool)
        .await
        .expect("stored secret");
    assert_eq!(stored, sessions::token_hash(&secret));
    let body = |uris: Value, version: i64| {
        Some(json!({ "redirect_uris": uris, "public_client": false, "version": version }))
    };
    let answer = server
        .call(Method::PUT, &path, &dev.token, body(json!([SITE]), 1))
        .await;
    refused_code(&answer, StatusCode::FORBIDDEN, SETTINGS_CHANGED);
    let reset = format!("{path}/reset-secret");
    let answer = server
        .call(
            Method::POST,
            &reset,
            &dev.token,
            Some(json!({ "version": 1 })),
        )
        .await;
    refused_code(&answer, StatusCode::FORBIDDEN, SETTINGS_CHANGED);
    for bad in [
        "https://site.example/#ici",
        "https://moi:secret@site.example/",
        "http://site.example/",
        "https://site.example/\n",
        "https://site.example",
    ] {
        let answer = server
            .call(Method::PUT, &path, &dev.token, body(json!([bad]), 2))
            .await;
        refused_code(&answer, StatusCode::BAD_REQUEST, REDIRECT_REFUSED);
    }
    let many: Vec<String> = (0..11)
        .map(|n| format!("https://site.example/{n}"))
        .collect();
    let answer = server
        .call(Method::PUT, &path, &dev.token, body(json!(many), 2))
        .await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST);
    for (method, path, sent) in [
        (Method::GET, &path, None),
        (Method::PUT, &path, body(json!([SITE]), 2)),
        (Method::POST, &reset, Some(json!({ "version": 2 }))),
    ] {
        let answer = server.call(method, path, &rival.token, sent).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{answer:?}");
    }
    let public = Some(json!({ "redirect_uris": [SITE], "public_client": true, "version": 2 }));
    let saved = server.ok(Method::PUT, &path, &dev, public).await;
    assert_eq!(
        (&saved["has_secret"], &saved["version"]),
        (&json!(false), &json!(3))
    );
    server.cleanup().await;
}

#[tokio::test]
async fn a_robot_joins_through_the_same_screen_and_the_old_link_keeps_its_answers() {
    let server = spawn_server("robot").await;
    let dev = server.register("dev_j66a_robot").await;
    let owner = server.register("owner_j66a_robot").await;
    let member = server.register("membre_j66a_robot").await;
    let site = server.site(&dev, true).await;
    let guild = server.guild(&owner, &[&member]).await;
    let second = server.guild(&owner, &[]).await;
    let asked = json!({ "client_id": site.id, "scope": "bot applications.commands" });
    let shown = server
        .post("/oauth2/authorize/preview", &owner, asked.clone())
        .await;
    assert_eq!(shown["scopes"], json!(["bot", "applications.commands"]));
    assert_eq!(shown["returns_to"], json!(null));
    let rights = Permissions::VIEW_CHANNEL | Permissions::SEND_MESSAGES;
    let seat = json!({ "guild_id": guild, "permissions": rights });
    let answer = server.decided(&owner, asked.clone(), json!({})).await;
    assert_eq!(answer.status, StatusCode::BAD_REQUEST, "a server is chosen");
    let answer = server.decided(&member, asked.clone(), seat.clone()).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{answer:?}");
    let mut denied = seat.clone();
    denied["accepted"] = json!(false);
    let answer = server.decided(&owner, asked.clone(), denied).await;
    assert_eq!(answer.json(), json!({}));
    let members = format!("/guilds/{guild}/members");
    let present = |listed: &Value| listed.to_string().contains(&site.robot.to_string());
    assert!(!present(
        &server.ok(Method::GET, &members, &owner, None).await
    ));
    let answer = server.decided(&owner, asked, seat).await;
    assert_eq!(answer.json(), json!({ "installed_in": guild }));
    assert!(present(
        &server.ok(Method::GET, &members, &owner, None).await
    ));
    let installed = server
        .ok(
            Method::GET,
            &format!("/guilds/{guild}/applications"),
            &owner,
            None,
        )
        .await;
    assert_eq!(installed[0]["permissions"], json!(rights));
    assert!(
        server.authorized(&owner).await.is_empty(),
        "a robot reads no account"
    );

    let mut both = server.asked(&site, "bot identify");
    both["state"] = json!("xyz");
    let seat = json!({ "guild_id": second, "permissions": Permissions::VIEW_CHANNEL });
    let answer = server.decided(&owner, both, seat).await;
    let location = answer.json()["location"]
        .as_str()
        .expect("location")
        .to_string();
    assert_eq!(returned(&location, "guild_id"), Some(second.to_string()));
    let traded = tokens(&server.redeem(&site, &code_in(&location)).await);
    assert_eq!(traded.scope, "identify");

    let mut again = server.asked(&site, "bot identify");
    again["guild_id"] = json!(second);
    let answer = server.decided(&owner, again, json!({})).await;
    let location = answer.json();
    let location = location["location"].as_str().expect("location");
    let kept = Permissions::VIEW_CHANNEL.bits().to_string();
    assert_eq!(returned(location, "permissions"), Some(kept));

    let third = server.guild(&owner, &[]).await;
    let install = format!("/applications/{}/install", site.id);
    let choices = server.ok(Method::GET, &install, &owner, None).await;
    assert_eq!(choices["guilds"].as_array().map(Vec::len), Some(3));
    let body = json!({ "guild_id": third, "permissions": rights });
    let installed = server.post(&install, &owner, body).await;
    assert_eq!(installed["guild_id"], json!(third));
    assert_eq!(installed["permissions"], json!(rights));
    let answer = server
        .call(
            Method::POST,
            &install,
            &member.token,
            Some(json!({ "guild_id": guild, "permissions": rights })),
        )
        .await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    server.cleanup().await;
}

#[tokio::test]
async fn a_robot_that_left_never_returns_with_permissions_the_screen_did_not_show() {
    let server = spawn_server("parti").await;
    let dev = server.register("dev_j66a_parti").await;
    let owner = server.register("owner_j66a_parti").await;
    let site = server.site(&dev, true).await;
    let guild = server.guild(&owner, &[]).await;
    let modest = Permissions::VIEW_CHANNEL;
    let install = format!("/applications/{}/install", site.id);
    let body = json!({ "guild_id": guild, "permissions": modest });
    server.post(&install, &owner, body).await;
    let reset = format!("/applications/{}/bot/reset-token", site.id);
    let robot = server.post(&reset, &dev, json!({})).await;
    let robot = format!("Bot {}", robot["token"].as_str().expect("robot token"));
    let left = read(
        server
            .client
            .delete(format!("{}/api/v1/guilds/{guild}/members/me", server.http))
            .header("authorization", robot),
    )
    .await;
    assert_eq!(left.status, StatusCode::OK, "{left:?}");

    let asked = server.asked(&site, "identify bot");
    let unseen = json!({ "guild_id": guild });
    let answer = server.decided(&owner, asked.clone(), unseen).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN, "{answer:?}");
    assert_eq!(answer.json()["code"], json!(SETTINGS_CHANGED));
    let listed = format!("/guilds/{guild}/applications");
    let installed = server.ok(Method::GET, &listed, &owner, None).await;
    assert_eq!(installed, json!([]), "the robot stays out");
    assert!(server.authorized(&owner).await.is_empty());

    let seen = json!({ "guild_id": guild, "permissions": modest });
    let answer = server.decided(&owner, asked, seen).await;
    assert_eq!(answer.status, StatusCode::OK, "{answer:?}");
    let installed = server.ok(Method::GET, &listed, &owner, None).await;
    assert_eq!(installed[0]["permissions"], json!(modest));
    server.cleanup().await;
}

#[tokio::test]
async fn failed_attempts_slow_down_one_address_for_one_client_only() {
    let server = spawn_server("debit").await;
    let dev = server.register("dev_j66a_debit").await;
    let site = server.site(&dev, false).await;
    let other = server.site(&dev, false).await;
    let app = rcord_server::app::router(server.state.clone());
    let sent = |site: &Site, secret: &str, address: [u8; 4]| {
        let body = format!(
            "client_id={}&client_secret={secret}&grant_type=refresh_token&refresh_token=x",
            site.id
        );
        let mut request = Request::builder()
            .method("POST")
            .uri("/api/v1/oauth2/token")
            .header("content-type", "application/x-www-form-urlencoded")
            .body(Body::from(body))
            .expect("request");
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from((address, 9))));
        let app = app.clone();
        async move {
            let answer = app.oneshot(request).await.expect("answer");
            let wait = answer.headers().get("retry-after").cloned();
            let status = answer.status();
            let body = to_bytes(answer.into_body(), 10_000).await.expect("body");
            (status, wait, String::from_utf8_lossy(&body).into_owned())
        }
    };
    let (guesser, honest) = ([127, 9, 9, 9], [127, 8, 8, 8]);
    let mut passed = 0;
    let wait = loop {
        let (status, wait, body) = sent(&site, "faux", guesser).await;
        if status == StatusCode::TOO_MANY_REQUESTS {
            break wait;
        }
        assert!(body.contains("invalid_client"), "{body}");
        passed += 1;
        assert!(passed < 60, "guesses are never slowed down");
    };
    assert!(passed >= 30 && wait.is_some(), "{passed}");
    let secret = site.secret.as_deref().expect("secret");
    for _ in 0..60 {
        let (status, _, body) = sent(&site, secret, honest).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("invalid_grant"), "{body}");
    }
    let secret = other.secret.as_deref().expect("secret");
    let (status, _, _) = sent(&other, secret, guesser).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    server.cleanup().await;
}

#[tokio::test]
async fn the_journals_never_hold_a_token_a_code_a_secret_a_state_or_an_address() {
    let (capture, _capturing) = crate::e2e_security::capture_logs().await;
    let server = spawn_server("journaux").await;
    let dev = server.register("dev_j66a_journal").await;
    let alice = server.register("alice_j66a_journal").await;
    server.proven_address(&alice, "journal@example.org").await;
    let site = server.site(&dev, false).await;
    let asked = server.asked(&site, EVERY_RIGHT);
    let state = "etat-j66a-secret";
    let page = format!(
        "{}/oauth2/authorize?client_id={}&state={state}",
        server.http, site.id
    );
    read(server.client.get(page)).await;
    let answer = server
        .decided(&alice, asked, json!({ "state": state }))
        .await;
    let code = code_in(answer.json()["location"].as_str().expect("location"));
    let given = tokens(&server.redeem(&site, &code).await);
    server.redeem(&site, &code).await;
    server.me(&given.access).await;
    server.renew(&site, &given.refresh).await;
    let written = capture.text();
    assert!(
        written.contains("/oauth2/"),
        "the witness: {}",
        written.len()
    );
    let secret = site.secret.clone().expect("secret");
    for hidden in [
        state,
        &code,
        &given.access,
        &given.refresh,
        &secret,
        VERIFIER,
        "journal@example.org",
    ] {
        assert!(!written.contains(hidden), "{hidden}");
    }
    server.cleanup().await;
}
