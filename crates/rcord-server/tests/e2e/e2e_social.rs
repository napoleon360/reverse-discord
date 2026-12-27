use futures_util::{SinkExt, StreamExt};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_PRESENCE_UPDATE: u64 = 3;
const OP_VOICE_STATE_UPDATE: u64 = 4;
const OP_HELLO: u64 = 10;
const OP_VOICE_SPEAKING: u64 = 13;
const THUMBS_UP: &str = "👍";
const PARTY: &str = "🎉";
const UNKNOWN_ID: Snowflake = Snowflake::from_u64(424_242);

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
}

struct Account {
    token: String,
    id: Snowflake,
}

fn test_config() -> Config {
    let data_dir = std::env::temp_dir().join("rcord-e2e-social-unused");
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: data_dir.join("attachments"),
        data_dir,
        public_host: "127.0.0.1".into(),
        voice_public_port: 50_000,
        session_ttl_secs: 3_600,
        max_ws_connections: 16,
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

async fn spawn_server() -> TestServer {
    let config = test_config();
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
    let worker = crate::common::next_worker();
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
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
    }
}

fn percent_encoded(raw: &str) -> String {
    raw.bytes().map(|byte| format!("%{byte:02X}")).collect()
}

fn bits(permissions: Permissions) -> u64 {
    permissions.bits()
}

impl TestServer {
    fn url(&self, path: &str) -> String {
        format!("{}/api/v1{path}", self.http)
    }

    async fn register(&self, username: &str) -> Account {
        let response = self
            .client
            .post(self.url("/auth/register"))
            .json(&json!({ "username": username, "password": "correct horse battery" }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        Account {
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, self.url(path))
            .bearer_auth(&account.token);
        if let Some(body) = body {
            request = request.json(&body);
        }
        let response = request.send().await.expect("api request");
        let status = response.status();
        let text = response.text().await.expect("api body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, path, account, Some(body)).await
    }

    async fn put(&self, path: &str, account: &Account, body: Option<Value>) -> (StatusCode, Value) {
        self.call(Method::PUT, path, account, body).await
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.call(Method::PATCH, path, account, Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.call(Method::DELETE, path, account, None).await
    }

    async fn search(
        &self,
        guild_id: Snowflake,
        account: &Account,
        params: &[(&str, &str)],
    ) -> (StatusCode, Value) {
        let response = self
            .client
            .get(self.url(&format!("/guilds/{guild_id}/search")))
            .bearer_auth(&account.token)
            .query(params)
            .send()
            .await
            .expect("search request");
        let status = response.status();
        let text = response.text().await.expect("search body");
        let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
        (status, value)
    }

    async fn create_guild(&self, owner: &Account, name: &str, guests: &[&Account]) -> Snowflake {
        let (status, guild) = self.post("/guilds", owner, json!({ "name": name })).await;
        assert_eq!(status, StatusCode::OK);
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK);
        let code = invite["code"].as_str().expect("invite code");
        for guest in guests {
            let (status, _) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK);
        }
        guild_id
    }

    async fn channel_of_kind(
        &self,
        account: &Account,
        guild_id: Snowflake,
        kind: &str,
    ) -> Snowflake {
        let (status, channels) = self
            .get(&format!("/guilds/{guild_id}/channels"), account)
            .await;
        assert_eq!(status, StatusCode::OK);
        channels
            .as_array()
            .expect("channel list")
            .iter()
            .find(|channel| channel["kind"] == kind)
            .and_then(|channel| channel["id"].snowflake())
            .expect("channel of the requested kind")
    }

    async fn create_text_channel(
        &self,
        owner: &Account,
        guild_id: Snowflake,
        name: &str,
    ) -> Snowflake {
        let (status, channel) = self
            .post(
                &format!("/guilds/{guild_id}/channels"),
                owner,
                json!({ "name": name, "kind": "text", "parent_id": null }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        channel["id"].snowflake().expect("channel id")
    }

    async fn send_message(
        &self,
        author: &Account,
        channel_id: Snowflake,
        content: &str,
    ) -> Snowflake {
        let (status, message) = self
            .post(
                &format!("/channels/{channel_id}/messages"),
                author,
                json!({ "content": content }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "send {content}");
        message["id"].snowflake().expect("message id")
    }

    async fn befriend(&self, requester: &Account, target: &Account) {
        let (status, _) = self
            .post("/friends", requester, json!({ "user_id": target.id }))
            .await;
        assert_eq!(status, StatusCode::OK);
        let (status, accepted) = self
            .put(&format!("/friends/{}", requester.id), target, None)
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(accepted["kind"], "friend");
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
            return frame;
        }
    }
}

async fn next_direct_message(socket: &mut Socket, message_id: Snowflake) -> Value {
    loop {
        let frame = next_dispatch(socket, "DM_MESSAGE_CREATE").await;
        if frame["d"]["message"]["id"].snowflake() == Some(message_id) {
            return frame;
        }
    }
}

async fn send_op(socket: &mut Socket, op: u64, data: Value) {
    let frame = json!({ "op": op, "d": data });
    socket
        .send(Message::Text(frame.to_string().into()))
        .await
        .expect("gateway send");
}

async fn connect_as(server: &TestServer, account: &Account) -> (Socket, Value) {
    let (mut socket, _) = connect_async(&server.gateway)
        .await
        .expect("gateway upgrade");
    let hello = next_frame(&mut socket).await;
    assert_eq!(hello["op"], OP_HELLO);
    send_op(&mut socket, OP_IDENTIFY, json!({ "token": account.token })).await;
    let ready = next_dispatch(&mut socket, "READY").await;
    (socket, ready)
}

fn ids_of(list: &Value, pointer: &str) -> Vec<Snowflake> {
    list.as_array()
        .expect("json array")
        .iter()
        .filter_map(|entry| entry.pointer(pointer).and_then(JsonId::snowflake))
        .collect()
}

#[tokio::test]
async fn profiles_are_enriched_updated_and_validated() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;

    let (status, me) = server.get("/users/me", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["username"], "alice");
    assert!(me["bio"].is_null());
    assert!(me["custom_status"].is_null());

    let (status, updated) = server
        .patch(
            "/users/me",
            &alice,
            json!({
                "display_name": "  Alice L. ",
                "bio": "Bonjour à tous",
                "custom_status": "En pause"
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(updated["display_name"], "Alice L.");
    assert!(updated["avatar_url"].is_null());
    assert_eq!(updated["bio"], "Bonjour à tous");
    assert_eq!(updated["custom_status"], "En pause");

    let (status, _) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "strangers do not see the profile"
    );
    server.befriend(&bob, &alice).await;
    let (status, seen) = server.get(&format!("/users/{}", alice.id), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(seen["note"], Value::Null);
    let mut profile = seen.clone();
    let fields = profile.as_object_mut().expect("profile");
    fields.remove("note");
    assert!(
        fields
            .remove("details")
            .is_some_and(|details| details.is_object()),
        "a friend sees the full profile details"
    );
    let mut public = updated.clone();
    public["custom_status"] = Value::Null;
    assert_eq!(
        profile, public,
        "the text of someone who is not connected stays with them"
    );
    let (status, _) = server.get(&format!("/users/{UNKNOWN_ID}"), &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, cleared) = server
        .patch("/users/me", &alice, json!({ "bio": null }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(cleared["bio"].is_null());
    assert_eq!(cleared["display_name"], "Alice L.");
    assert_eq!(cleared["custom_status"], "En pause");

    let (status, exact) = server
        .patch("/users/me", &alice, json!({ "bio": "é".repeat(190) }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        exact["bio"].as_str().map(|bio| bio.chars().count()),
        Some(190)
    );
    for rejected in [
        json!({ "bio": "é".repeat(191) }),
        json!({ "custom_status": "a".repeat(129) }),
        json!({ "avatar_url": "javascript:alert(1)" }),
        json!({ "avatar_url": "https://cdn.example.org/alice.png" }),
        json!({ "banner_url": "https://cdn.example.org/alice-banner.png" }),
        json!({ "display_name": "a".repeat(33) }),
    ] {
        let (status, _) = server.patch("/users/me", &alice, rejected).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, unchanged) = server.get("/users/me", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(unchanged, exact);

    let login = server
        .client
        .post(server.url("/auth/login"))
        .json(&json!({ "username": "alice", "password": "correct horse battery" }))
        .send()
        .await
        .expect("login request");
    assert_eq!(login.status(), StatusCode::OK);
    let session: Value = login.json().await.expect("login body");
    assert_eq!(session["user"]["display_name"], "Alice L.");
    assert_eq!(session["user"]["custom_status"], "En pause");

    let guild_id = server.create_guild(&alice, "Profils", &[&bob]).await;
    let (status, members) = server
        .get(&format!("/guilds/{guild_id}/members"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(members[0]["username"], "alice");
    assert!(members[0]["custom_status"].is_null());
}

#[tokio::test]
async fn friend_requests_flow_through_acceptance_removal_and_blocking() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let (status, pending) = server
        .post("/friends", &alice, json!({ "username": "bob" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pending["kind"], "pending_out");
    assert_eq!(pending["user"]["id"].snowflake(), Some(bob.id));
    assert!(pending["status"].is_null());
    let outgoing = next_dispatch(&mut alice_ws, "FRIEND_UPDATE").await;
    assert_eq!(outgoing["d"]["kind"], "pending_out");
    assert_eq!(outgoing["d"]["user"]["id"].snowflake(), Some(bob.id));
    let incoming = next_dispatch(&mut bob_ws, "FRIEND_UPDATE").await;
    assert_eq!(incoming["d"]["kind"], "pending_in");
    assert_eq!(incoming["d"]["user"]["username"], "alice");

    let (status, again) = server
        .post("/friends", &alice, json!({ "username": "BOB" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(again["kind"], "pending_out");
    let (status, _) = server
        .post("/friends", &alice, json!({ "username": "alice" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .post("/friends", &alice, json!({ "username": "nobody" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.post("/friends", &alice, json!({})).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = server
        .put(&format!("/friends/{}", alice.id), &carol, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .put(&format!("/friends/{}", bob.id), &alice, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, listed) = server.get("/friends", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(1));
    assert_eq!(listed[0]["kind"], "pending_in");
    assert_eq!(listed[0]["user"]["id"].snowflake(), Some(alice.id));

    let (status, accepted) = server
        .put(&format!("/friends/{}", alice.id), &bob, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(accepted["kind"], "friend");
    assert_eq!(accepted["status"], "online");
    let confirmed = next_dispatch(&mut bob_ws, "FRIEND_UPDATE").await;
    assert_eq!(confirmed["d"]["kind"], "friend");
    let confirmed = next_dispatch(&mut alice_ws, "FRIEND_UPDATE").await;
    assert_eq!(confirmed["d"]["kind"], "friend");
    assert_eq!(confirmed["d"]["user"]["id"].snowflake(), Some(bob.id));
    assert_eq!(confirmed["d"]["status"], "online");

    send_op(&mut bob_ws, OP_PRESENCE_UPDATE, json!({ "status": "dnd" })).await;
    let presence = next_dispatch(&mut alice_ws, "PRESENCE_UPDATE").await;
    assert_eq!(presence["d"]["user_id"].snowflake(), Some(bob.id));
    assert_eq!(presence["d"]["status"], "dnd");
    assert!(presence["d"]["guild_id"].is_null());
    let (status, listed) = server.get("/friends", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["kind"], "friend");
    assert_eq!(listed[0]["status"], "dnd");

    let (status, _) = server.delete(&format!("/friends/{}", bob.id), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(next_dispatch(&mut alice_ws, "FRIEND_UPDATE").await["d"]["kind"].is_null());
    let removed = next_dispatch(&mut bob_ws, "FRIEND_UPDATE").await;
    assert!(removed["d"]["kind"].is_null());
    assert_eq!(removed["d"]["user"]["id"].snowflake(), Some(alice.id));
    let (status, _) = server.delete(&format!("/friends/{}", bob.id), &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    for account in [&alice, &bob] {
        let (status, listed) = server.get("/friends", account).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(listed, json!([]));
    }

    let (status, pending) = server
        .post("/friends", &bob, json!({ "user_id": alice.id }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pending["kind"], "pending_out");
    assert_eq!(
        next_dispatch(&mut alice_ws, "FRIEND_UPDATE").await["d"]["kind"],
        "pending_in"
    );
    assert_eq!(
        next_dispatch(&mut bob_ws, "FRIEND_UPDATE").await["d"]["kind"],
        "pending_out"
    );
    let (status, crossed) = server
        .post("/friends", &alice, json!({ "user_id": bob.id }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(crossed["kind"], "friend");
    assert_eq!(
        next_dispatch(&mut alice_ws, "FRIEND_UPDATE").await["d"]["kind"],
        "friend"
    );
    assert_eq!(
        next_dispatch(&mut bob_ws, "FRIEND_UPDATE").await["d"]["kind"],
        "friend"
    );

    let (status, blocked) = server
        .put(&format!("/friends/{}/block", bob.id), &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(blocked["kind"], "blocked");
    assert!(blocked["status"].is_null());
    assert_eq!(
        next_dispatch(&mut alice_ws, "FRIEND_UPDATE").await["d"]["kind"],
        "blocked"
    );
    assert!(next_dispatch(&mut bob_ws, "FRIEND_UPDATE").await["d"]["kind"].is_null());
    let (status, listed) = server.get("/friends", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed, json!([]));
    let (status, listed) = server.get("/friends", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed[0]["kind"], "blocked");

    let (status, _) = server
        .post("/friends", &bob, json!({ "user_id": alice.id }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .post("/friends", &alice, json!({ "username": "bob" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .put(&format!("/friends/{}/block", alice.id), &alice, None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .put(&format!("/friends/{UNKNOWN_ID}/block"), &alice, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = server.delete(&format!("/friends/{}", bob.id), &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(next_dispatch(&mut alice_ws, "FRIEND_UPDATE").await["d"]["kind"].is_null());
    let (status, pending) = server
        .post("/friends", &bob, json!({ "user_id": alice.id }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pending["kind"], "pending_out");
    assert_eq!(
        next_dispatch(&mut bob_ws, "FRIEND_UPDATE").await["d"]["kind"],
        "pending_out"
    );
}

#[tokio::test]
async fn direct_messages_reach_recipients_in_real_time() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    server.befriend(&alice, &bob).await;

    let (status, _) = server
        .post("/dms", &carol, json!({ "recipient_ids": [alice.id] }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, direct) = server
        .post("/dms", &alice, json!({ "recipient_ids": [bob.id] }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let dm_id = direct["id"].snowflake().expect("dm id");
    assert_eq!(direct["is_group"], false);
    assert!(direct["name"].is_null());
    assert_eq!(ids_of(&direct["recipients"], "/id"), [alice.id, bob.id]);
    let (status, reopened) = server
        .post(
            "/dms",
            &bob,
            json!({ "recipient_ids": [alice.id, alice.id] }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reopened["id"].snowflake(), Some(dm_id));
    for rejected in [json!([]), json!([alice.id])] {
        let (status, _) = server
            .post("/dms", &alice, json!({ "recipient_ids": rejected }))
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, _) = server
        .post("/dms", &alice, json!({ "recipient_ids": [UNKNOWN_ID] }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let messages_path = format!("/dms/{dm_id}/messages");
    let (status, first) = server
        .post(
            &messages_path,
            &alice,
            json!({ "content": "  salut bob  " }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let first_id = first["id"].snowflake().expect("dm message id");
    assert_eq!(first["content"], "salut bob");
    assert_eq!(first["dm_id"].snowflake(), Some(dm_id));
    assert_eq!(first["author_id"].snowflake(), Some(alice.id));
    let delivered = next_direct_message(&mut bob_ws, first_id).await;
    assert_eq!(delivered["d"]["message"]["content"], "salut bob");
    assert_eq!(
        delivered["d"]["message"]["author_id"].snowflake(),
        Some(alice.id)
    );
    assert_eq!(delivered["d"]["channel"]["id"].snowflake(), Some(dm_id));
    assert_eq!(delivered["d"]["channel"]["is_group"], false);
    let echoed = next_direct_message(&mut alice_ws, first_id).await;
    assert_eq!(echoed["d"]["message"]["content"], "salut bob");

    let (status, _) = server.get(&messages_path, &carol).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .post(&messages_path, &carol, json!({ "content": "intrusion" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.get(&format!("/dms/{dm_id}"), &carol).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .post(&messages_path, &alice, json!({ "content": "   " }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, second) = server
        .post(&messages_path, &bob, json!({ "content": "deuxième" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let second_id = second["id"].snowflake().expect("dm message id");
    let (status, third) = server
        .post(&messages_path, &alice, json!({ "content": "troisième" }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let third_id = third["id"].snowflake().expect("dm message id");
    let (status, page) = server.get(&format!("{messages_path}?limit=2"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&page, "/id"), [second_id, third_id]);
    let (status, older) = server
        .get(&format!("{messages_path}?limit=2&before={second_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&older, "/id"), [first_id]);
    let (status, listed) = server.get("/dms", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&listed, "/id"), [dm_id]);
    let (status, fetched) = server.get(&format!("/dms/{dm_id}"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(fetched["id"].snowflake(), Some(dm_id));

    server.create_guild(&alice, "Voisins", &[&dave]).await;
    let (status, neighbour) = server
        .post("/dms", &dave, json!({ "recipient_ids": [alice.id] }))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(neighbour["is_group"], false);
    assert_ne!(neighbour["id"].snowflake(), Some(dm_id));

    let group_body = json!({ "recipient_ids": [bob.id, dave.id], "name": " Trio " });
    let (status, _) = server.post("/dms", &alice, group_body.clone()).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    server.befriend(&alice, &dave).await;
    let (status, group) = server.post("/dms", &alice, group_body).await;
    assert_eq!(status, StatusCode::OK);
    let group_id = group["id"].snowflake().expect("group id");
    assert_eq!(group["is_group"], true);
    assert_eq!(group["name"], "Trio");
    assert_eq!(group["recipients"].as_array().map(Vec::len), Some(3));
    let (status, welcome) = server
        .post(
            &format!("/dms/{group_id}/messages"),
            &alice,
            json!({ "content": "bienvenue" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let welcome_id = welcome["id"].snowflake().expect("group message id");
    let delivered = next_direct_message(&mut bob_ws, welcome_id).await;
    assert_eq!(delivered["d"]["channel"]["is_group"], true);
    assert_eq!(delivered["d"]["channel"]["name"], "Trio");
    assert_eq!(
        delivered["d"]["channel"]["recipients"]
            .as_array()
            .map(Vec::len),
        Some(3)
    );
    let (status, listed) = server.get("/dms", &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&listed, "/id"), [group_id, dm_id]);

    let (status, _) = server
        .put(&format!("/friends/{}/block", alice.id), &bob, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    for author in [&alice, &bob] {
        let (status, _) = server
            .post(&messages_path, author, json!({ "content": "encore là ?" }))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, _) = server
        .post("/dms", &alice, json!({ "recipient_ids": [bob.id] }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .post(
            &format!("/dms/{group_id}/messages"),
            &alice,
            json!({ "content": "le groupe reste ouvert" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn reactions_and_pins_are_aggregated_and_broadcast() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Réactions", &[&bob]).await;
    let channel_id = server.channel_of_kind(&alice, guild_id, "text").await;
    let message_id = server
        .send_message(&alice, channel_id, "réagissez ici")
        .await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;
    let reaction_path = |target: Snowflake, emoji: &str| {
        format!(
            "/channels/{channel_id}/messages/{target}/reactions/{}",
            percent_encoded(emoji)
        )
    };
    let thumbs = reaction_path(message_id, THUMBS_UP);
    let party = reaction_path(message_id, PARTY);

    let (status, summary) = server.put(&thumbs, &bob, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        summary,
        json!([{ "emoji": THUMBS_UP, "count": 1, "count_details": { "normal": 1, "burst": 0 }, "me": true, "me_burst": false }])
    );
    let added = next_dispatch(&mut bob_ws, "REACTION_ADD").await;
    assert_eq!(added["d"]["message_id"].snowflake(), Some(message_id));
    assert_eq!(added["d"]["channel_id"].snowflake(), Some(channel_id));
    assert_eq!(added["d"]["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(added["d"]["user_id"].snowflake(), Some(bob.id));
    assert_eq!(added["d"]["emoji"], THUMBS_UP);

    let (status, summary) = server.put(&thumbs, &alice, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        summary,
        json!([{ "emoji": THUMBS_UP, "count": 2, "count_details": { "normal": 2, "burst": 0 }, "me": true, "me_burst": false }])
    );
    let (status, summary) = server.put(&party, &alice, None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(summary.as_array().map(Vec::len), Some(2));
    let (status, summary) = server.put(&thumbs, &bob, None).await;
    assert_eq!(status, StatusCode::OK);
    let expected = json!([
        { "emoji": THUMBS_UP, "count": 2, "count_details": { "normal": 2, "burst": 0 }, "me": true, "me_burst": false },
        { "emoji": PARTY, "count": 1, "count_details": { "normal": 1, "burst": 0 }, "me": false, "me_burst": false }
    ]);
    assert_eq!(summary, expected);

    let messages_path = format!("/channels/{channel_id}/messages");
    let (status, history) = server.get(&messages_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history[0]["reactions"], expected);
    assert_eq!(history[0]["pinned"], false);
    let (status, history) = server.get(&messages_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history[0]["reactions"][1]["me"], true);

    let (status, _) = server
        .put(&reaction_path(message_id, "lol"), &bob, None)
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server.put(&thumbs, &carol, None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .put(&reaction_path(UNKNOWN_ID, THUMBS_UP), &bob, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, summary) = server.delete(&thumbs, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        summary,
        json!([
            { "emoji": THUMBS_UP, "count": 1, "count_details": { "normal": 1, "burst": 0 }, "me": false, "me_burst": false },
            { "emoji": PARTY, "count": 1, "count_details": { "normal": 1, "burst": 0 }, "me": false, "me_burst": false }
        ])
    );
    let removed = next_dispatch(&mut bob_ws, "REACTION_REMOVE").await;
    assert_eq!(removed["d"]["user_id"].snowflake(), Some(bob.id));
    assert_eq!(removed["d"]["emoji"], THUMBS_UP);
    let (status, _) = server.delete(&thumbs, &bob).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let pins_path = format!("/channels/{channel_id}/pins");
    let pin_path = format!("{pins_path}/{message_id}");
    let (status, _) = server.put(&pin_path, &bob, None).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server.put(&pin_path, &alice, None).await;
    assert_eq!(status, StatusCode::OK);
    let pinned = next_dispatch(&mut bob_ws, "CHANNEL_PINS_UPDATE").await;
    assert_eq!(pinned["d"]["message_id"].snowflake(), Some(message_id));
    assert_eq!(pinned["d"]["pinned"], true);
    let (status, _) = server.put(&pin_path, &alice, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, pins) = server.get(&pins_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&pins, "/id"), [message_id]);
    assert_eq!(pins[0]["pinned"], true);
    assert_eq!(pins[0]["reactions"].as_array().map(Vec::len), Some(2));
    let (status, history) = server.get(&messages_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(history[0]["pinned"], true);
    let (status, _) = server
        .put(&format!("{pins_path}/{UNKNOWN_ID}"), &alice, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server.get(&pins_path, &carol).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = server.delete(&pin_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    let unpinned = next_dispatch(&mut bob_ws, "CHANNEL_PINS_UPDATE").await;
    assert_eq!(unpinned["d"]["pinned"], false);
    let (status, pins) = server.get(&pins_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pins, json!([]));

    let (status, _) = server.put(&pin_path, &alice, None).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .delete(&format!("{messages_path}/{message_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, pins) = server.get(&pins_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pins, json!([]));
}

#[tokio::test]
async fn roles_hierarchy_and_overwrites_shape_effective_permissions() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    let guild_id = server.create_guild(&alice, "Rôles", &[&bob, &carol]).await;
    let channel_id = server.channel_of_kind(&alice, guild_id, "text").await;
    let roles_path = format!("/guilds/{guild_id}/roles");
    let member_role = |member: &Account, role_id: Snowflake| {
        format!("/guilds/{guild_id}/members/{}/roles/{role_id}", member.id)
    };

    let (status, _) = server
        .post(&roles_path, &bob, json!({ "name": "Refusé" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .post(&roles_path, &dave, json!({ "name": "Inconnu" }))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let moderator_bits = bits(Permissions::MANAGE_MESSAGES | Permissions::MANAGE_GUILD);
    let (status, moderators) = server
        .post(
            &roles_path,
            &alice,
            json!({
                "name": " Modération ",
                "color": 15_105_570,
                "hoist": true,
                "position": 5,
                "permissions": moderator_bits
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let moderators_id = moderators["id"].snowflake().expect("role id");
    assert_eq!(moderators["name"], "Modération");
    assert_eq!(moderators["color"], 15_105_570);
    assert_eq!(moderators["hoist"], true);
    assert_eq!(moderators["position"], 5);
    assert_eq!(moderators["permissions"].as_u64(), Some(moderator_bits));
    for rejected in [
        json!({ "name": "Couleur", "color": 16_777_216 }),
        json!({ "color": 1 }),
        json!({ "name": "Position", "position": -1 }),
    ] {
        let (status, _) = server.post(&roles_path, &alice, rejected).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }
    let (status, listed) = server.get(&roles_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&listed, "/id"), [moderators_id, guild_id]);

    let (status, _) = server
        .put(&member_role(&bob, moderators_id), &alice, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .put(&member_role(&dave, moderators_id), &alice, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .put(&member_role(&bob, UNKNOWN_ID), &alice, None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, assignments) = server
        .get(&format!("/guilds/{guild_id}/member-roles"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        assignments,
        json!([{ "user_id": bob.id, "role_ids": [moderators_id] }])
    );

    let (status, helpers) = server
        .post(
            &roles_path,
            &bob,
            json!({
                "name": "Aides",
                "position": 2,
                "permissions": bits(Permissions::MANAGE_MESSAGES)
            }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let helpers_id = helpers["id"].snowflake().expect("role id");
    for refused in [
        json!({ "name": "Trop haut", "position": 5 }),
        json!({ "name": "Escalade", "position": 1, "permissions": bits(Permissions::BAN_MEMBERS) }),
    ] {
        let (status, _) = server.post(&roles_path, &bob, refused).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let (status, _) = server
        .patch(
            &format!("{roles_path}/{moderators_id}"),
            &bob,
            json!({ "name": "Chefs" }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let helpers_path = format!("{roles_path}/{helpers_id}");
    let (status, renamed) = server
        .patch(
            &helpers_path,
            &bob,
            json!({ "name": "Assistants", "color": 65_280 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(renamed["name"], "Assistants");
    assert_eq!(renamed["color"], 65_280);
    assert_eq!(renamed["position"], 2);
    assert_eq!(renamed["hoist"], false);
    assert_eq!(
        renamed["permissions"].as_u64(),
        Some(bits(Permissions::MANAGE_MESSAGES))
    );
    let (status, _) = server
        .patch(&helpers_path, &bob, json!({ "position": 7 }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = server
        .patch(
            &format!("{roles_path}/{UNKNOWN_ID}"),
            &alice,
            json!({ "name": "Fantôme" }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = server
        .put(&member_role(&carol, helpers_id), &bob, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server
        .delete(&format!("{roles_path}/{moderators_id}"), &bob)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, listed) = server.get(&roles_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids_of(&listed, "/id"),
        [moderators_id, helpers_id, guild_id]
    );

    let permissions_path = format!("/channels/{channel_id}/permissions");
    let defaults = Permissions::everyone_default();
    let (status, granted) = server.get(&permissions_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(granted["channel_id"].snowflake(), Some(channel_id));
    assert_eq!(
        granted["permissions"].as_u64(),
        Some(bits(defaults | Permissions::MANAGE_MESSAGES))
    );
    let (status, granted) = server.get(&permissions_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        granted["permissions"].as_u64(),
        Some(bits(Permissions::all()))
    );
    let (status, _) = server.get(&permissions_path, &dave).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let messages_path = format!("/channels/{channel_id}/messages");
    let moderated = server.send_message(&alice, channel_id, "à modérer").await;
    let (status, _) = server
        .delete(&format!("{messages_path}/{moderated}"), &carol)
        .await;
    assert_eq!(status, StatusCode::OK);

    let overwrites_path = format!("/channels/{channel_id}/overwrites");
    let everyone_path = format!("{overwrites_path}/{guild_id}");
    let mute_everyone = json!({
        "target_kind": "role",
        "deny": bits(Permissions::SEND_MESSAGES)
    });
    let (status, _) = server
        .put(&everyone_path, &bob, Some(mute_everyone.clone()))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, overwrite) = server
        .put(&everyone_path, &alice, Some(mute_everyone))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        overwrite,
        json!({
            "channel_id": channel_id,
            "target_id": guild_id,
            "target_kind": "role",
            "allow": 0,
            "deny": bits(Permissions::SEND_MESSAGES)
        })
    );
    for muted in [&bob, &carol] {
        let (status, _) = server
            .post(&messages_path, muted, json!({ "content": "silence" }))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    server.send_message(&alice, channel_id, "annonce").await;

    let (status, _) = server
        .put(
            &format!("{overwrites_path}/{}", carol.id),
            &alice,
            Some(json!({
                "target_kind": "member",
                "allow": bits(Permissions::SEND_MESSAGES)
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    server.send_message(&carol, channel_id, "exception").await;
    let (status, _) = server
        .post(&messages_path, &bob, json!({ "content": "toujours muet" }))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let helpers_overwrite = format!("{overwrites_path}/{helpers_id}");
    let (status, _) = server
        .put(
            &helpers_overwrite,
            &alice,
            Some(json!({
                "target_kind": "role",
                "deny": bits(Permissions::VIEW_CHANNEL)
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.get(&messages_path, &carol).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, granted) = server.get(&permissions_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(granted["permissions"].as_u64(), Some(0));
    let (status, listed) = server.get(&overwrites_path, &bob).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(listed.as_array().map(Vec::len), Some(3));

    for (path, body, expected) in [
        (
            everyone_path.clone(),
            json!({ "target_kind": "role", "allow": 2, "deny": 2 }),
            StatusCode::BAD_REQUEST,
        ),
        (
            everyone_path.clone(),
            json!({ "target_kind": "role", "allow": bits(Permissions::ADMINISTRATOR) }),
            StatusCode::BAD_REQUEST,
        ),
        (
            format!("{overwrites_path}/{UNKNOWN_ID}"),
            json!({ "target_kind": "role", "deny": 2 }),
            StatusCode::NOT_FOUND,
        ),
        (
            format!("{overwrites_path}/{}", dave.id),
            json!({ "target_kind": "member", "deny": 2 }),
            StatusCode::NOT_FOUND,
        ),
    ] {
        let (status, _) = server.put(&path, &alice, Some(body)).await;
        assert_eq!(status, expected, "{path}");
    }

    let (status, _) = server.delete(&helpers_overwrite, &alice).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.get(&messages_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.delete(&helpers_overwrite, &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = server
        .delete(&member_role(&carol, helpers_id), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, granted) = server.get(&permissions_path, &carol).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(granted["permissions"].as_u64(), Some(bits(defaults)));
    let (status, _) = server.delete(&helpers_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = server.delete(&helpers_path, &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, listed) = server.get(&roles_path, &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&listed, "/id"), [moderators_id, guild_id]);
    let (status, assignments) = server
        .get(&format!("/guilds/{guild_id}/member-roles"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        assignments,
        json!([{ "user_id": bob.id, "role_ids": [moderators_id] }])
    );
}

#[tokio::test]
async fn full_text_search_ranks_filters_and_paginates() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let guild_id = server.create_guild(&alice, "Recherche", &[&bob]).await;
    let general = server.channel_of_kind(&alice, guild_id, "text").await;
    let dev = server.create_text_channel(&alice, guild_id, "dev").await;
    let staff = server.create_text_channel(&alice, guild_id, "staff").await;
    let (status, _) = server
        .put(
            &format!("/channels/{staff}/overwrites/{guild_id}"),
            &alice,
            Some(json!({
                "target_kind": "role",
                "deny": bits(Permissions::VIEW_CHANNEL)
            })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);

    let systems = server
        .send_message(&alice, general, "Rust is a systems programming language")
        .await;
    let enthusiast = server
        .send_message(&alice, general, "I love rust, rust and more RUST")
        .await;
    let filler = server
        .send_message(&alice, general, "nothing to see here")
        .await;
    let french = server
        .send_message(&alice, general, "Le général aime les crêpes")
        .await;
    let crustaceans = server.send_message(&alice, dev, "rustaceans unite").await;
    let roadmap = server
        .send_message(&alice, staff, "secret rust roadmap")
        .await;

    let (status, found) = server.search(guild_id, &bob, &[("q", "rust")]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 3);
    assert_eq!(found["offset"], 0);
    assert_eq!(found["limit"], 25);
    let mut ranked = ids_of(&found["hits"], "/message/id");
    assert_eq!(ranked.first(), Some(&enthusiast));
    ranked.sort_unstable();
    assert_eq!(ranked, [systems, enthusiast, crustaceans]);
    let scores: Vec<f64> = found["hits"]
        .as_array()
        .expect("hits")
        .iter()
        .filter_map(|hit| hit["score"].as_f64())
        .collect();
    assert_eq!(scores.len(), 3);
    assert!(scores.windows(2).all(|pair| pair[0] >= pair[1]));

    let (status, found) = server.search(guild_id, &alice, &[("q", "rust")]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 4);
    assert!(ids_of(&found["hits"], "/message/id").contains(&roadmap));

    let by_date = [("q", "rust"), ("sort", "date")];
    let (status, found) = server.search(guild_id, &bob, &by_date).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        ids_of(&found["hits"], "/message/id"),
        [crustaceans, enthusiast, systems]
    );
    let page = |offset: &'static str| {
        [
            ("q", "rust"),
            ("sort", "date"),
            ("limit", "1"),
            ("offset", offset),
        ]
    };
    let (status, found) = server.search(guild_id, &bob, &page("1")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 3);
    assert_eq!(found["limit"], 1);
    assert_eq!(found["offset"], 1);
    assert_eq!(ids_of(&found["hits"], "/message/id"), [enthusiast]);
    let (status, found) = server.search(guild_id, &bob, &page("3")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 3);
    assert_eq!(found["hits"], json!([]));
    let (status, found) = server
        .search(guild_id, &bob, &[("q", "rust"), ("limit", "500")])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["limit"], 50);

    let dev_id = dev.to_string();
    let staff_id = staff.to_string();
    let (status, found) = server
        .search(guild_id, &bob, &[("q", "rust"), ("channel_id", &dev_id)])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&found["hits"], "/message/id"), [crustaceans]);
    let (status, _) = server
        .search(guild_id, &bob, &[("q", "rust"), ("channel_id", &staff_id)])
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, found) = server
        .search(
            guild_id,
            &alice,
            &[("q", "rust"), ("channel_id", &staff_id)],
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&found["hits"], "/message/id"), [roadmap]);

    let (status, found) = server
        .search(guild_id, &bob, &[("q", "general crepes")])
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&found["hits"], "/message/id"), [french]);
    for harmless in ["\"unterminated AND (", "* ^ -", "NEAR(rust, 5) OR"] {
        let (status, found) = server.search(guild_id, &bob, &[("q", harmless)]).await;
        assert_eq!(status, StatusCode::OK, "{harmless}");
        assert_eq!(found["total"], 0, "{harmless}");
        assert_eq!(found["hits"], json!([]), "{harmless}");
    }
    let (status, _) = server.search(guild_id, &bob, &[("q", "   ")]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server.search(guild_id, &bob, &[]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server
        .search(guild_id, &bob, &[("q", "rust"), ("offset", "5001")])
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, _) = server.search(guild_id, &carol, &[("q", "rust")]).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let (status, _) = server
        .patch(
            &format!("/channels/{general}/messages/{filler}"),
            &alice,
            json!({ "content": "tokio runtime internals" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, found) = server.search(guild_id, &bob, &[("q", "tokio")]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(ids_of(&found["hits"], "/message/id"), [filler]);
    assert_eq!(found["hits"][0]["message"]["edited"], true);
    let (status, found) = server.search(guild_id, &bob, &[("q", "nothing")]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 0);

    let (status, _) = server
        .delete(
            &format!("/channels/{general}/messages/{enthusiast}"),
            &alice,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, found) = server.search(guild_id, &bob, &[("q", "rust")]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(found["total"], 2);

    let (status, _) = server
        .put(
            &format!(
                "/channels/{dev}/messages/{crustaceans}/reactions/{}",
                percent_encoded(THUMBS_UP)
            ),
            &bob,
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, found) = server.search(guild_id, &bob, &[("q", "rustaceans")]).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        found["hits"][0]["message"]["reactions"],
        json!([{ "emoji": THUMBS_UP, "count": 1, "count_details": { "normal": 1, "burst": 0 }, "me": true, "me_burst": false }])
    );
}

#[tokio::test]
async fn voice_activity_and_stream_flags_are_broadcast() {
    let server = spawn_server().await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let guild_id = server.create_guild(&alice, "Vocal", &[&bob]).await;
    let voice_id = server.channel_of_kind(&alice, guild_id, "voice").await;
    let (mut alice_ws, _) = connect_as(&server, &alice).await;
    let (mut bob_ws, _) = connect_as(&server, &bob).await;

    let (status, _) = server
        .post(
            "/voice/join",
            &alice,
            json!({ "guild_id": guild_id, "channel_id": voice_id }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let joined = next_dispatch(&mut bob_ws, "VOICE_STATE_UPDATE").await;
    assert_eq!(joined["d"]["user_id"].snowflake(), Some(alice.id));
    assert_eq!(joined["d"]["self_stream"], false);

    send_op(&mut bob_ws, OP_VOICE_SPEAKING, json!({ "speaking": true })).await;
    send_op(
        &mut alice_ws,
        OP_VOICE_SPEAKING,
        json!({ "speaking": true }),
    )
    .await;
    let speaking = next_dispatch(&mut bob_ws, "VOICE_SPEAKING").await;
    assert_eq!(speaking["d"]["user_id"].snowflake(), Some(alice.id));
    assert_eq!(speaking["d"]["channel_id"].snowflake(), Some(voice_id));
    assert_eq!(speaking["d"]["guild_id"].snowflake(), Some(guild_id));
    assert_eq!(speaking["d"]["speaking"], true);

    send_op(
        &mut alice_ws,
        OP_VOICE_STATE_UPDATE,
        json!({ "guild_id": guild_id, "channel_id": voice_id, "self_stream": true }),
    )
    .await;
    let live = next_dispatch(&mut bob_ws, "VOICE_STATE_UPDATE").await;
    assert_eq!(live["d"]["user_id"].snowflake(), Some(alice.id));
    assert_eq!(live["d"]["self_stream"], true);
    assert_eq!(live["d"]["self_mute"], false);
    let (_late_ws, ready) = connect_as(&server, &bob).await;
    assert_eq!(ready["d"]["voice_states"][0]["self_stream"], true);

    send_op(
        &mut alice_ws,
        OP_VOICE_STATE_UPDATE,
        json!({
            "guild_id": guild_id,
            "channel_id": voice_id,
            "self_mute": true,
            "self_stream": true
        }),
    )
    .await;
    let muted = next_dispatch(&mut bob_ws, "VOICE_STATE_UPDATE").await;
    assert_eq!(muted["d"]["self_mute"], true);
    assert_eq!(muted["d"]["self_stream"], true);
    send_op(
        &mut alice_ws,
        OP_VOICE_SPEAKING,
        json!({ "speaking": true }),
    )
    .await;
    send_op(
        &mut alice_ws,
        OP_VOICE_SPEAKING,
        json!({ "speaking": false }),
    )
    .await;
    let silent = next_dispatch(&mut bob_ws, "VOICE_SPEAKING").await;
    assert_eq!(silent["d"]["user_id"].snowflake(), Some(alice.id));
    assert_eq!(silent["d"]["speaking"], false);
}
