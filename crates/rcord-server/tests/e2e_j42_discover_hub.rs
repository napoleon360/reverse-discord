mod support;

use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::auth::vault::TotpVault;
use rcord_server::config::{Config, HttpPolicy};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;

const PASSWORD: &str = "j42 découvrir ensemble";
const TOTP_KEY: &str = "j42 discover hub administrator totp sealing key 0123456789";

static NEXT_WORKER: AtomicU8 = AtomicU8::new(190);

struct TestServer {
    http: String,
    client: Client,
    files: PathBuf,
    state: AppState,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j42-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn config_in(root: &Path) -> Config {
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

async fn spawn_server(label: &str) -> TestServer {
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let mut state = AppState::new(db, config);
    state.http = Arc::new(HttpPolicy::default());
    state.totp_vault = Arc::new(TotpVault::from_sources(&[TOTP_KEY]));
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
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
        client: Client::new(),
        files,
        state,
    }
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .expect("identifier")
}

fn ids_of(listed: &Value) -> Vec<Snowflake> {
    listed
        .as_array()
        .expect("listing")
        .iter()
        .map(|entry| id_of(&entry["id"]))
        .collect()
}

impl TestServer {
    fn api(&self) -> String {
        format!("{}/api/v1", self.http)
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self.client.request(method, format!("{}{path}", self.api()));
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
        }
    }

    async fn admin(&self, username: &str) -> Account {
        let account = self.register(username).await;
        rcord_db::repos::instance::set_admin_by_username(&self.state.db.pool, username, true)
            .await
            .expect("promotion");
        support::arm_admin(&self.client, &self.api(), &account.token, PASSWORD).await;
        account
    }

    async fn guild(&self, owner: &Account, name: &str) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        id_of(&guild["id"])
    }

    async fn finish(self) {
        drop(self.state);
        let _ = std::fs::remove_dir_all(&self.files);
    }
}

#[tokio::test]
async fn servers_list_student_hubs_and_only_an_instance_admin_verifies_them() {
    let server = spawn_server("servers").await;
    let alice = server.register("alice_j42").await;
    let bob = server.register("bob_j42").await;
    let campus = server.guild(&alice, "Campus Nord").await;
    let (status, saved) = server
        .patch(
            &format!("/guilds/{campus}/discovery"),
            &alice,
            json!({
                "is_discoverable": true,
                "category": "student_hubs",
                "description": "Le pôle des étudiants en informatique"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["category"], "student_hubs");
    assert_eq!(saved["verified"], false);
    let (status, listed) = server
        .get("/guilds/discover?category=student_hubs", &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(ids_of(&listed), vec![campus]);
    assert_eq!(listed[0]["verified"], false);
    let (_, gaming) = server.get("/guilds/discover?category=gaming", &bob).await;
    assert!(ids_of(&gaming).is_empty());
    let (status, refused) = server
        .patch(
            &format!("/guilds/{campus}/discovery"),
            &alice,
            json!({ "verified": true }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "an owner never verifies a server: {refused}"
    );
    let (status, _) = server
        .patch(
            &format!("/admin/discovery/guilds/{campus}"),
            &bob,
            json!({ "verified": true }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let carol = server.admin("carol_j42").await;
    let (status, verified) = server
        .patch(
            &format!("/admin/discovery/guilds/{campus}"),
            &carol,
            json!({ "verified": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{verified}");
    assert_eq!(verified["verified"], true);
    let (_, listed) = server.get("/guilds/discover", &bob).await;
    assert_eq!(listed[0]["verified"], true);
    let (_, settings) = server
        .get(&format!("/guilds/{campus}/discovery"), &alice)
        .await;
    assert_eq!(settings["verified"], true);
    let (status, kept) = server
        .patch(
            &format!("/guilds/{campus}/discovery"),
            &alice,
            json!({ "description": "Toujours le pôle des étudiants" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept["verified"], true);
    let (status, _) = server
        .patch(
            "/admin/discovery/guilds/999999",
            &carol,
            json!({ "verified": true }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .patch(
            &format!("/admin/discovery/guilds/{campus}"),
            &carol,
            json!({ "verified": true, "is_discoverable": false }),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = server
        .get("/guilds/discover?category=pole_etudiant", &bob)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    server.finish().await;
}

#[tokio::test]
async fn applications_are_discoverable_by_opt_in_and_installable_by_managers() {
    let server = spawn_server("applications").await;
    let alice = server.register("alice_apps").await;
    let bob = server.register("bob_apps").await;
    let (status, created) = server
        .post(
            "/applications",
            &alice,
            json!({ "name": "Quiz Party", "description": "Des quiz musicaux en salon vocal" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{created}");
    let app = id_of(&created["application"]["id"]);
    let bot = id_of(&created["application"]["bot"]["id"]);
    let (status, empty) = server.get("/applications/discover", &bob).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the catalogue route is not taken by /applications/{{id}}: {empty}"
    );
    assert!(ids_of(&empty).is_empty());
    let (status, _) = server
        .get(&format!("/applications/{app}/discovery"), &bob)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .patch(
            &format!("/applications/{app}/discovery"),
            &bob,
            json!({ "is_discoverable": true, "category": "games" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, settings) = server
        .get(&format!("/applications/{app}/discovery"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{settings}");
    assert_eq!(
        settings,
        json!({ "is_discoverable": false, "category": null, "tags": [], "verified": false })
    );
    let (status, _) = server
        .patch(
            &format!("/applications/{app}/discovery"),
            &alice,
            json!({ "is_discoverable": true }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .patch(
            &format!("/applications/{app}/discovery"),
            &alice,
            json!({ "tags": ["a"] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, saved) = server
        .patch(
            &format!("/applications/{app}/discovery"),
            &alice,
            json!({
                "is_discoverable": true,
                "category": "games",
                "tags": ["Quiz", "quiz", "Classements"]
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["tags"], json!(["Quiz", "Classements"]));
    let (status, listed) = server.get("/applications/discover", &bob).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    assert_eq!(ids_of(&listed), vec![app]);
    assert_eq!(id_of(&listed[0]["bot_id"]), bot);
    assert_eq!(listed[0]["category"], "games");
    assert_eq!(listed[0]["can_install"], false);
    assert_eq!(listed[0]["guild_count"], 0);
    for (query, expected) in [
        ("?category=games", vec![app]),
        ("?category=now", vec![app]),
        ("?category=social", Vec::new()),
        ("?q=classements", vec![app]),
        ("?q=cuisine", Vec::new()),
    ] {
        let (status, found) = server
            .get(&format!("/applications/discover{query}"), &bob)
            .await;
        assert_eq!(status, StatusCode::OK, "{query}: {found}");
        assert_eq!(ids_of(&found), expected, "{query}");
    }
    let (status, _) = server
        .get("/applications/discover?category=gaming", &bob)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let studio = server.guild(&bob, "Studio de Bob").await;
    let (_, listed) = server.get("/applications/discover", &bob).await;
    assert_eq!(listed[0]["can_install"], true);
    let (status, installed) = server
        .post(
            &format!("/applications/{app}/install"),
            &bob,
            json!({ "guild_id": studio.to_string(), "permissions": 3 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{installed}");
    let (_, listed) = server.get("/applications/discover", &bob).await;
    assert_eq!(listed[0]["can_install"], false);
    assert_eq!(listed[0]["guild_count"], 1);
    let (status, _) = server
        .patch(
            &format!("/admin/discovery/applications/{app}"),
            &alice,
            json!({ "verified": true }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let carol = server.admin("carol_apps").await;
    let (status, verified) = server
        .patch(
            &format!("/admin/discovery/applications/{app}"),
            &carol,
            json!({ "verified": true }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{verified}");
    assert_eq!(verified["verified"], true);
    assert_eq!(verified["tags"], json!(["Quiz", "Classements"]));
    let (_, listed) = server.get("/applications/discover", &carol).await;
    assert_eq!(listed[0]["verified"], true);
    let (status, _) = server
        .patch(
            "/admin/discovery/applications/999999",
            &carol,
            json!({ "verified": true }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, hidden) = server
        .patch(
            &format!("/applications/{app}/discovery"),
            &alice,
            json!({ "is_discoverable": false }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{hidden}");
    assert_eq!(hidden["verified"], true);
    let (_, listed) = server.get("/applications/discover", &bob).await;
    assert!(ids_of(&listed).is_empty());
    assert_ne!(alice.id, bob.id);
    server.finish().await;
}
