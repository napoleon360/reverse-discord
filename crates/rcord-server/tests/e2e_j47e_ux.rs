use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU8, Ordering};
use tokio::net::TcpListener;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j47e interface battery staple";

static NEXT_WORKER: AtomicU8 = AtomicU8::new(190);

struct TestServer {
    http: String,
    client: Client,
}

struct Account {
    authorization: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-j47e-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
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

async fn spawn() -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
    let worker = NEXT_WORKER.fetch_add(1, Ordering::Relaxed);
    *state.ids.lock().await = SnowflakeGenerator::new(worker);
    let app = rcord_server::app::router(state);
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
    }
}

impl TestServer {
    async fn raw(
        &self,
        method: Method,
        path: &str,
        authorization: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http));
        if let Some(authorization) = authorization {
            request = request.header("Authorization", authorization);
        }
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn register(&self, username: &str) -> Account {
        let (status, body) = self
            .raw(
                Method::POST,
                "/auth/register",
                None,
                Some(json!({ "username": username, "password": PASSWORD })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "register {username}: {body}");
        Account {
            authorization: format!("Bearer {}", body["token"].as_str().expect("token")),
            id: body["user"]["id"]
                .as_str()
                .and_then(Snowflake::parse_decimal)
                .expect("user id"),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.raw(method, path, Some(&account.authorization), body)
            .await
    }
}

#[tokio::test]
async fn the_avatar_motion_preference_is_kept_with_the_account_settings() {
    let server = spawn().await;
    let alice = server.register("j47e_motion").await;
    let (status, fresh) = server
        .call(Method::GET, "/users/@me/settings", &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK, "{fresh}");
    assert!(fresh["ui"].get("avatar_motion").is_none());

    let (status, saved) = server
        .call(
            Method::PATCH,
            "/users/@me/settings",
            &alice,
            Some(json!({ "ui": { "avatar_motion": "always" } })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{saved}");
    assert_eq!(saved["ui"]["avatar_motion"], "always");
    let (_, read) = server
        .call(Method::GET, "/users/@me/settings", &alice, None)
        .await;
    assert_eq!(read["ui"]["avatar_motion"], "always");

    let (status, refused) = server
        .call(
            Method::PATCH,
            "/users/@me/settings",
            &alice,
            Some(json!({ "ui": { "avatar_motion": "sometimes" } })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{refused}");
    let (_, unchanged) = server
        .call(Method::GET, "/users/@me/settings", &alice, None)
        .await;
    assert_eq!(unchanged["ui"]["avatar_motion"], "always");
}

#[tokio::test]
async fn a_global_keybind_on_a_bare_key_is_refused_by_the_server() {
    let server = spawn().await;
    let alice = server.register("j47e_keys").await;
    for bare in ["E", "Shift+E", "Pause", "Space"] {
        let (status, body) = server
            .call(
                Method::PUT,
                "/users/@me/keybinds",
                &alice,
                Some(json!({ "keybinds": [
                    { "id": "k1", "action": "soundboard", "combo": bare, "global": true, "sound": "airhorn" }
                ] })),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{bare}: {body}");
    }
    let (status, kept) = server
        .call(
            Method::PUT,
            "/users/@me/keybinds",
            &alice,
            Some(json!({ "keybinds": [
                { "id": "k1", "action": "soundboard", "combo": "Ctrl+E", "global": true, "sound": "airhorn" },
                { "id": "k2", "action": "toggle-mute", "combo": "F13", "global": true },
                { "id": "k3", "action": "toggle-deafen", "combo": "Numpad5", "global": true },
                { "id": "k4", "action": "toggle-camera", "combo": "Pause" }
            ] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{kept}");
    assert_eq!(kept["keybinds"].as_array().map(Vec::len), Some(4));
}

#[tokio::test]
async fn typing_towards_someone_who_blocked_you_is_silent_and_the_missing_key_is_not_an_error() {
    let server = spawn().await;
    let alice = server.register("j47e_alice").await;
    let bob = server.register("j47e_bob").await;
    let (status, _) = server
        .call(
            Method::POST,
            "/friends",
            &alice,
            Some(json!({ "user_id": bob.id.to_string() })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .call(Method::PUT, &format!("/friends/{}", alice.id), &bob, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, dm) = server
        .call(
            Method::POST,
            "/dms",
            &alice,
            Some(json!({ "recipient_ids": [bob.id.to_string()] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{dm}");
    let dm_id = dm["id"].as_str().expect("dm id").to_string();
    let (status, _) = server
        .call(Method::POST, &format!("/dms/{dm_id}/typing"), &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK);

    let (status, blocked) = server
        .call(
            Method::PUT,
            &format!("/friends/{}/block", alice.id),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{blocked}");
    let (status, typing) = server
        .call(Method::POST, &format!("/dms/{dm_id}/typing"), &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK, "typing stays silent: {typing}");
    let (status, refused) = server
        .call(
            Method::POST,
            &format!("/dms/{dm_id}/messages"),
            &alice,
            Some(json!({ "content": "toujours là ?" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let (status, missing) = server
        .call(Method::GET, "/users/@me/e2ee-key", &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(missing.is_null(), "{missing}");
}
