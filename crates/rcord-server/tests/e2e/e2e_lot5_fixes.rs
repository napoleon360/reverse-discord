use crate::common::{connect_async, GatewaySocket};
use rcord_db::repos::feeds::{self, NewFeed};
use rcord_db::Db;
use rcord_proto::feed::{ChannelFeed, FeedKind};
use rcord_proto::ids::{InteractionId, Snowflake, SnowflakeGenerator};
use rcord_proto::template::parse_template;
use rcord_proto::Permissions;
use rcord_server::api::interactions::{Opening, Pending};
use rcord_server::config::Config;
use rcord_server::state::{AppState, LINKS_CLOSED_GAP};
use rcord_server::storage::signed_url::UrlScope;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(900);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const PASSWORD: &str = "lot5 salons caches";
const BOUNDARY: &str = "rcord-lot5-boundary";
const MEMBER: u8 = 1;

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    state: AppState,
    files: PathBuf,
}

struct Account {
    authorization: String,
    identify: String,
    id: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-lot5-{label}-{}-{stamp}",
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
    let worker = crate::common::next_worker();
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = config_in(&files);
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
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

impl TestServer {
    async fn call(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http))
            .header("authorization", &account.authorization);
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

    async fn ok(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Option<Value>,
    ) -> Value {
        let (status, answer) = self.call(method, path, account, body).await;
        assert_eq!(status, StatusCode::OK, "{path}: {answer}");
        answer
    }

    async fn get(&self, path: &str, account: &Account) -> Value {
        self.ok(Method::GET, path, account, None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::POST, path, account, Some(body)).await
    }

    async fn register_as(&self, username: &str, protected: bool) -> Account {
        let response = self
            .client
            .post(format!("{}/api/v1/auth/register", self.http))
            .json(&json!({ "username": username, "password": PASSWORD, "protected": protected }))
            .send()
            .await
            .expect("register request");
        assert_eq!(response.status(), StatusCode::OK, "register {username}");
        let body: Value = response.json().await.expect("register body");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            identify: token,
            id: id_of(&body["user"]["id"]),
        }
    }

    async fn patch(&self, path: &str, account: &Account, body: Value) -> Value {
        self.ok(Method::PATCH, path, account, Some(body)).await
    }

    async fn status(&self, method: Method, path: &str, account: &Account) -> StatusCode {
        self.call(method, path, account, None).await.0
    }

    async fn register(&self, username: &str) -> Account {
        self.register_as(username, false).await
    }

    async fn robot(&self, owner: &Account, guild: Snowflake) -> Account {
        let created = self
            .post(
                "/applications",
                owner,
                json!({ "name": "Facteur", "description": "Robot communautaire" }),
            )
            .await;
        let application = id_of(&created["application"]["id"]);
        self.post(
            &format!("/applications/{application}/install"),
            owner,
            json!({ "guild_id": guild, "permissions": 3 }),
        )
        .await;
        let token = created["token"].as_str().expect("bot token").to_string();
        Account {
            authorization: format!("Bot {token}"),
            identify: format!("Bot {token}"),
            id: id_of(&created["application"]["bot"]["id"]),
        }
    }

    async fn enter(&self, owner: &Account, guild: Snowflake, member: &Account) {
        let invite = self
            .post(&format!("/guilds/{guild}/invites"), owner, json!({}))
            .await;
        let code = invite["code"].as_str().expect("invite code").to_string();
        self.post(&format!("/invites/{code}"), member, json!({}))
            .await;
    }

    async fn guild(&self, owner: &Account, members: &[&Account]) -> Snowflake {
        let guild = self
            .post("/guilds", owner, json!({ "name": "Atelier" }))
            .await;
        let guild = id_of(&guild["id"]);
        for member in members {
            self.enter(owner, guild, member).await;
        }
        guild
    }

    async fn channel(&self, owner: &Account, guild: Snowflake, body: Value) -> Snowflake {
        let created = self
            .post(&format!("/guilds/{guild}/channels"), owner, body)
            .await;
        id_of(&created["id"])
    }

    async fn overwrite(
        &self,
        owner: &Account,
        channel: Snowflake,
        target: Snowflake,
        rule: (u8, Permissions, Permissions),
    ) {
        let (kind, allow, deny) = rule;
        let (status, answer) = self
            .call(
                Method::PUT,
                &format!("/channels/{channel}/permissions/{target}"),
                owner,
                Some(json!({ "type": kind, "allow": allow, "deny": deny })),
            )
            .await;
        assert!(status.is_success(), "{status} {answer}");
    }

    async fn hide(&self, owner: &Account, guild: Snowflake, channel: Snowflake, seer: &Account) {
        let view = Permissions::VIEW_CHANNEL;
        self.overwrite(owner, channel, guild, (0, Permissions::empty(), view))
            .await;
        self.overwrite(
            owner,
            channel,
            seer.id,
            (MEMBER, view, Permissions::empty()),
        )
        .await;
    }

    async fn manager(&self, owner: &Account, guild: Snowflake, member: &Account) {
        let role = self
            .post(
                &format!("/guilds/{guild}/roles"),
                owner,
                json!({ "name": "Équipe", "permissions": Permissions::MANAGE_GUILD }),
            )
            .await;
        let role = id_of(&role["id"]);
        let (status, answer) = self
            .call(
                Method::PUT,
                &format!("/guilds/{guild}/members/{}/roles/{role}", member.id),
                owner,
                None,
            )
            .await;
        assert!(status.is_success(), "{status} {answer}");
    }

    async fn feed(&self, guild: Snowflake, channel: Snowflake, address: &str) -> Snowflake {
        let feed = ChannelFeed {
            id: self.state.next_id().await,
            guild_id: guild,
            channel_id: channel,
            kind: FeedKind::Rss,
            source_url: address.into(),
            normalized_url: address.into(),
            title: "Journal".into(),
            last_checked_at: None,
            last_error: None,
            error_count: 0,
            disabled: false,
            created_by: None,
            created_at: 0,
        };
        feeds::insert(
            &self.state.db.pool,
            &NewFeed {
                feed: &feed,
                last_item_id: None,
                etag: None,
                last_modified: None,
            },
        )
        .await
        .expect("feed");
        feed.id
    }

    async fn refused(&self, method: Method, path: &str, account: &Account, body: Value) {
        let (status, answer) = self.call(method, path, account, Some(body)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {answer}");
    }

    async fn connect(&self, account: &Account) -> (GatewaySocket, Value) {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.identify } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        let ready = dispatched(&mut socket, "READY").await;
        (socket, ready)
    }

    async fn cleanup(self) {
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.files).is_ok() || !self.files.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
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
            if frame["op"] == OP_DISPATCH && frame["t"] == event {
                return frame["d"].clone();
            }
        }
    }
}

async fn heard(socket: &mut GatewaySocket) -> Vec<(String, Value)> {
    let deadline = tokio::time::Instant::now() + QUIET;
    let mut frames = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() {
            return frames;
        }
        match tokio::time::timeout(left, socket.next()).await {
            Err(_) => return frames,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["op"] == OP_DISPATCH {
                    frames.push((
                        frame["t"].as_str().unwrap_or_default().to_string(),
                        frame["d"].clone(),
                    ));
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => panic!("the gateway closed"),
        }
    }
}

#[tokio::test]
async fn a_hidden_room_tells_its_changes_only_to_the_people_who_see_it_or_saw_it() {
    let server = spawn_server("cache").await;
    let owner = server.register("owner_lot5_cache").await;
    let bob = server.register("bob_lot5_cache").await;
    let chloe = server.register("chloe_lot5_cache").await;
    let guild = server.guild(&owner, &[&bob, &chloe]).await;
    let secret = server
        .channel(&owner, guild, json!({ "name": "secret", "kind": "text" }))
        .await;
    let bureau = server
        .channel(
            &owner,
            guild,
            json!({ "name": "Bureau", "kind": "category" }),
        )
        .await;
    server.hide(&owner, guild, secret, &bob).await;
    server.hide(&owner, guild, bureau, &bob).await;
    let (mut seen, _) = server.connect(&bob).await;
    let (mut unseen, _) = server.connect(&chloe).await;

    let view = Permissions::VIEW_CHANNEL;
    let send = Permissions::SEND_MESSAGES;
    server
        .overwrite(
            &owner,
            secret,
            bob.id,
            (MEMBER, view | send, Permissions::empty()),
        )
        .await;
    let told = dispatched(&mut seen, "CHANNEL_OVERWRITE_UPDATE").await;
    assert_eq!(told["channel_id"], json!(secret));
    server
        .patch(
            &format!("/channels/{secret}"),
            &owner,
            json!({ "parent_id": bureau }),
        )
        .await;
    let told = dispatched(&mut seen, "CHANNEL_PERMISSIONS_SYNC").await;
    assert_eq!(told["channel_id"], json!(secret));
    for path in [
        format!("/channels/{secret}/permissions/{}", bob.id),
        format!("/channels/{bureau}/permissions/{}", bob.id),
    ] {
        assert!(server
            .status(Method::DELETE, &path, &owner)
            .await
            .is_success());
        dispatched(&mut seen, "CHANNEL_OVERWRITE_DELETE").await;
    }
    server
        .overwrite(&owner, secret, bob.id, (MEMBER, view, Permissions::empty()))
        .await;
    dispatched(&mut seen, "CHANNEL_OVERWRITE_UPDATE").await;

    assert_eq!(
        server
            .status(
                Method::GET,
                &format!("/channels/{secret}/overwrites"),
                &chloe
            )
            .await,
        StatusCode::NOT_FOUND
    );
    let rules = format!("/guilds/{guild}/overwrites");
    let hidden = json!(secret);
    let names = |listed: &Value| {
        listed
            .as_array()
            .expect("overwrites")
            .iter()
            .any(|rule| rule["channel_id"] == hidden)
    };
    assert!(names(&server.get(&rules, &bob).await));
    assert!(!names(&server.get(&rules, &chloe).await));

    assert!(server
        .status(Method::DELETE, &format!("/channels/{secret}"), &owner)
        .await
        .is_success());
    let told = dispatched(&mut seen, "CHANNEL_DELETE").await;
    assert_eq!(told["id"], json!(secret));
    let leaked: Vec<(String, Value)> = heard(&mut unseen)
        .await
        .into_iter()
        .filter(|(_, data)| data.to_string().contains(&secret.to_string()))
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");
    server.cleanup().await;
}

#[tokio::test]
async fn an_ordinary_room_still_disappears_from_every_screen() {
    let server = spawn_server("ordinaire").await;
    let owner = server.register("owner_lot5_ordinaire").await;
    let bob = server.register("bob_lot5_ordinaire").await;
    let guild = server.guild(&owner, &[&bob]).await;
    let room = server
        .channel(&owner, guild, json!({ "name": "salon", "kind": "text" }))
        .await;
    let (mut seen, _) = server.connect(&bob).await;
    server
        .overwrite(
            &owner,
            room,
            guild,
            (0, Permissions::empty(), Permissions::VIEW_CHANNEL),
        )
        .await;
    let told = dispatched(&mut seen, "CHANNEL_OVERWRITE_UPDATE").await;
    assert_eq!(
        told["channel_id"],
        json!(room),
        "bob saw the room until now"
    );
    let other = server
        .channel(&owner, guild, json!({ "name": "autre", "kind": "text" }))
        .await;
    assert!(server
        .status(Method::DELETE, &format!("/channels/{other}"), &owner)
        .await
        .is_success());
    let told = dispatched(&mut seen, "CHANNEL_DELETE").await;
    assert_eq!(told["id"], json!(other));
    server.cleanup().await;
}

#[tokio::test]
async fn an_erased_account_closes_the_old_file_links_and_says_so() {
    let server = spawn_server("liens").await;
    let owner = server.register("owner_lot5_liens").await;
    let bob = server.register("bob_lot5_liens").await;
    let guild = server.guild(&owner, &[&bob]).await;
    let room = server
        .channel(&owner, guild, json!({ "name": "salon", "kind": "text" }))
        .await;
    let form = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"channel_id\"\r\n\r\n{room}\r\n--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"note.txt\"\r\nContent-Type: text/plain\r\n\r\nbonjour\r\n--{BOUNDARY}--\r\n"
    );
    let sent = server
        .client
        .post(format!("{}/api/v1/uploads", server.http))
        .header("authorization", &owner.authorization)
        .header(
            "content-type",
            format!("multipart/form-data; boundary={BOUNDARY}"),
        )
        .body(form)
        .send()
        .await
        .expect("upload");
    assert_eq!(sent.status(), StatusCode::OK);
    let file: Value = sent.json().await.expect("upload body");
    server
        .post(
            &format!("/channels/{room}/messages"),
            &owner,
            json!({ "content": "pièce", "attachment_ids": [file["id"]] }),
        )
        .await;
    let history = format!("/channels/{room}/messages");
    let link = |listed: &Value| {
        let url = listed[0]["attachments"][0]["url"].as_str().expect("link");
        format!("{}{url}", server.http)
    };
    let old = link(&server.get(&history, &owner).await);
    let client = &server.client;
    let read = |url: String| async move { client.get(url).send().await.expect("file").status() };
    assert_eq!(read(old.clone()).await, StatusCode::OK);
    let (mut socket, _) = server.connect(&owner).await;
    let (status, answer) = server
        .call(
            Method::DELETE,
            "/users/@me",
            &bob,
            Some(json!({ "password": PASSWORD })),
        )
        .await;
    assert!(status.is_success(), "{answer}");
    let told = dispatched(&mut socket, "ATTACHMENT_LINKS_CLOSED").await;
    assert!(!told.to_string().contains(&bob.id.to_string()), "{told}");
    assert!(!read(old).await.is_success(), "an old link still opens");
    let fresh = link(&server.get(&history, &owner).await);
    assert_eq!(read(fresh).await, StatusCode::OK);
    server.cleanup().await;
}

#[tokio::test]
async fn a_protected_account_learns_nothing_of_an_adult_event_and_a_deleted_adult_room_stays_adult()
{
    let server = spawn_server("protege").await;
    let owner = server.register("owner_lot5_protege").await;
    let bob = server.register("bob_lot5_protege").await;
    let youth = server.register_as("lea_lot5_protege", true).await;
    let guild = server.guild(&owner, &[&bob, &youth]).await;
    let room = server
        .channel(&owner, guild, json!({ "name": "adulte", "kind": "voice" }))
        .await;
    for account in [&owner, &bob] {
        server
            .patch(
                "/users/@me/safety",
                account,
                json!({ "age_confirmed": true }),
            )
            .await;
    }
    let starts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
        + 3_600;
    let events = format!("/guilds/{guild}/events");
    let event = server
        .post(
            &events,
            &owner,
            json!({ "name": "Soirée réservée", "channel_id": room, "starts_at": starts }),
        )
        .await;
    let (mut screen, _) = server.connect(&youth).await;
    server
        .patch(
            &format!("/channels/{room}"),
            &owner,
            json!({ "nsfw": true }),
        )
        .await;
    let gone = dispatched(&mut screen, "GUILD_EVENT_DELETE").await;
    assert_eq!(gone["id"], event["id"]);
    let listed = |answer: Value| answer.as_array().expect("events").len();
    assert_eq!(listed(server.get(&events, &youth).await), 0);
    assert_eq!(listed(server.get(&events, &bob).await), 1);
    let renamed = format!("{events}/{}", event["id"].as_str().expect("id"));
    server
        .patch(&renamed, &owner, json!({ "name": "Titre réservé" }))
        .await;
    let leaked: Vec<(String, Value)> = heard(&mut screen)
        .await
        .into_iter()
        .filter(|(_, data)| data.to_string().contains("réservé"))
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");

    let message = server
        .post(
            &format!("/channels/{room}/messages"),
            &bob,
            json!({ "content": "phrase pour adultes" }),
        )
        .await;
    let reports = format!("/guilds/{guild}/reports");
    server
        .post(
            &reports,
            &owner,
            json!({ "target_message_id": message["id"], "channel_id": room, "reason": "à revoir" }),
        )
        .await;
    assert!(server
        .status(Method::DELETE, &format!("/channels/{room}"), &owner)
        .await
        .is_success());
    let read = server.get(&reports, &owner).await;
    assert_eq!(read[0]["message_content"], "phrase pour adultes", "{read}");
    assert_eq!(read[0]["adult_room"], true);
    server
        .patch(
            "/users/@me/safety",
            &owner,
            json!({ "age_confirmed": false }),
        )
        .await;
    let read = server.get(&reports, &owner).await;
    assert!(
        read[0].get("message_content").is_none_or(Value::is_null),
        "{read}"
    );
    server.cleanup().await;
}

#[tokio::test]
async fn an_event_stays_closed_to_a_protected_account_after_its_adult_room_is_deleted() {
    let server = spawn_server("orphelin").await;
    let owner = server.register("owner_lot5_orphelin").await;
    let bob = server.register("bob_lot5_orphelin").await;
    let youth = server.register_as("lea_lot5_orphelin", true).await;
    let guild = server.guild(&owner, &[&bob, &youth]).await;
    let confirmed = json!({ "age_confirmed": true });
    server.patch("/users/@me/safety", &owner, confirmed).await;
    let adult = json!({ "name": "adulte", "kind": "voice" });
    let room = server.channel(&owner, guild, adult).await;
    let marked = json!({ "nsfw": true });
    server
        .patch(&format!("/channels/{room}"), &owner, marked)
        .await;
    let lounge = server
        .channel(&owner, guild, json!({ "name": "salle", "kind": "voice" }))
        .await;
    let starts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock")
        .as_secs()
        + 3_600;
    let events = format!("/guilds/{guild}/events");
    let draft = json!({ "name": "Soirée réservée", "channel_id": room, "starts_at": starts });
    let event = server.post(&events, &owner, draft).await;
    let event = format!("{events}/{}", event["id"].as_str().expect("id"));
    assert!(server
        .status(Method::DELETE, &format!("/channels/{room}"), &owner)
        .await
        .is_success());

    let listed = |answer: Value| answer.as_array().expect("events").len();
    assert_eq!(listed(server.get(&events, &bob).await), 1);
    assert_eq!(listed(server.get(&events, &youth).await), 0);
    let interest = format!("{event}/interested");
    assert_eq!(
        server.status(Method::PUT, &interest, &youth).await,
        StatusCode::NOT_FOUND
    );
    let (mut screen, _) = server.connect(&youth).await;
    let renamed = json!({ "name": "Titre réservé" });
    server.patch(&event, &owner, renamed).await;
    let leaked: Vec<(String, Value)> = heard(&mut screen)
        .await
        .into_iter()
        .filter(|(_, data)| data.to_string().contains("réservé"))
        .collect();
    assert!(leaked.is_empty(), "{leaked:?}");

    let open = json!({ "protected": false });
    server.patch("/users/@me/safety", &youth, open).await;
    let told = dispatched(&mut screen, "GUILD_EVENT_UPDATE").await;
    assert_eq!(told["name"], "Titre réservé");
    let shut = json!({ "protected": true });
    server.patch("/users/@me/safety", &youth, shut).await;
    dispatched(&mut screen, "GUILD_EVENT_DELETE").await;
    assert_eq!(listed(server.get(&events, &youth).await), 0);

    let moved = json!({ "name": "Soirée jeux", "channel_id": lounge });
    server.patch(&event, &owner, moved).await;
    let told = dispatched(&mut screen, "GUILD_EVENT_UPDATE").await;
    assert_eq!(told["name"], "Soirée jeux");
    assert_eq!(listed(server.get(&events, &youth).await), 1);
    server.cleanup().await;
}

#[tokio::test]
async fn many_cuts_in_a_row_close_the_links_at_once_and_are_told_in_two_notices() {
    let server = spawn_server("rafale").await;
    let owner = server.register("owner_lot5_rafale").await;
    let mut screens = Vec::new();
    for _ in 0..10 {
        screens.push(server.connect(&owner).await.0);
    }
    for _ in 0..20 {
        let before = server.state.access.stamp(UrlScope::Private);
        server.state.events.close_links();
        let after = server.state.access.stamp(UrlScope::Private);
        assert_ne!(after, before, "every cut closes the links at once");
    }
    tokio::time::sleep(LINKS_CLOSED_GAP + QUIET).await;
    for screen in &mut screens {
        let notices = heard(screen)
            .await
            .into_iter()
            .filter(|(event, _)| event == "ATTACHMENT_LINKS_CLOSED")
            .count();
        assert_eq!(notices, 2, "the first cut, then all the others");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn a_robot_whispers_nothing_more_to_someone_who_lost_the_room() {
    let server = spawn_server("murmure").await;
    let owner = server.register("owner_lot5_murmure").await;
    let bob = server.register("bob_lot5_murmure").await;
    let guild = server.guild(&owner, &[&bob]).await;
    let robot = server.robot(&owner, guild).await;
    let room = server
        .channel(&owner, guild, json!({ "name": "salon", "kind": "text" }))
        .await;
    let posted = server
        .post(
            &format!("/channels/{room}/messages"),
            &robot,
            json!({ "content": "Menu", "components": [{ "components": [
                { "type": "button", "style": "primary", "label": "Suite", "custom_id": "suite" }
            ] }] }),
        )
        .await;
    let (mut machine, _) = server.connect(&robot).await;
    let press = json!({ "type": "component", "channel_id": room, "message_id": posted["id"], "custom_id": "suite" });
    let whisper = json!({
        "type": "channel_message",
        "data": { "content": "Suite réservée au salon", "ephemeral": true }
    });
    let (status, refused) = server
        .call(Method::POST, "/interactions", &bob, Some(press))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{refused}");
    let asked = dispatched(&mut machine, "INTERACTION_CREATE").await;
    server
        .overwrite(
            &owner,
            room,
            bob.id,
            (MEMBER, Permissions::empty(), Permissions::VIEW_CHANNEL),
        )
        .await;
    let token = asked["token"].as_str().expect("token");
    let id = InteractionId::from_u64(id_of(&asked["id"]).as_u64());
    let route = format!("{}/api/v1/interactions/{id}/{token}", server.http);
    let sent = |method: Method, path: &str, body: &Value| {
        let request = server.client.request(method, format!("{route}/{path}"));
        let answer = request.json(body).send();
        async move { answer.await.expect("answer").status() }
    };
    assert_eq!(
        sent(Method::POST, "callback", &whisper).await,
        StatusCode::OK,
        "the press itself is answered"
    );
    let hub = &server.state.interactions;
    let aged = |by: u64| {
        let known = hub.answered(id, token, Instant::now()).expect("answered");
        let opened = Instant::now()
            .checked_sub(Duration::from_secs(by))
            .expect("a past moment");
        assert_eq!(hub.open(id, Pending { opened, ..known }), Opening::Opened);
    };
    aged(31);
    let more = &whisper["data"];
    let later = [
        (Method::POST, "followups"),
        (Method::PATCH, "messages/@original"),
    ];
    for (method, path) in later.clone() {
        assert_eq!(
            sent(method, path, more).await,
            StatusCode::NOT_FOUND,
            "{path}"
        );
    }
    server
        .overwrite(
            &owner,
            room,
            bob.id,
            (MEMBER, Permissions::VIEW_CHANNEL, Permissions::empty()),
        )
        .await;
    for (method, path) in later {
        assert_eq!(sent(method, path, more).await, StatusCode::OK, "{path}");
    }
    server.cleanup().await;
}

#[tokio::test]
async fn an_invitation_page_asks_the_search_engines_to_stay_out() {
    let server = spawn_server("invitation").await;
    let page = server
        .client
        .get(format!("{}/invite/inconnue", server.http))
        .send()
        .await
        .expect("invitation page");
    assert_eq!(page.headers()["x-robots-tag"], "noindex");
    server.cleanup().await;
}

fn by_name<'a>(listed: &'a Value, name: &str) -> &'a Value {
    listed
        .as_array()
        .and_then(|entries| entries.iter().find(|entry| entry["name"] == name))
        .unwrap_or_else(|| panic!("{name} in {listed}"))
}

#[tokio::test]
async fn a_feed_goes_only_to_a_room_that_its_manager_sees() {
    let server = spawn_server("feed-room").await;
    let owner = server.register("lot5_feed_owner").await;
    let helper = server.register("lot5_feed_helper").await;
    let guild = server.guild(&owner, &[&helper]).await;
    server.manager(&owner, guild, &helper).await;
    let hall = server
        .channel(&owner, guild, json!({ "name": "accueil", "kind": "text" }))
        .await;
    let secret = server
        .channel(&owner, guild, json!({ "name": "conseil", "kind": "text" }))
        .await;
    server.hide(&owner, guild, secret, &owner).await;
    let feeds = format!("/guilds/{guild}/feeds");
    let open = server
        .feed(guild, hall, "https://feeds.example.test/a.xml")
        .await;
    let kept = server
        .feed(guild, secret, "https://feeds.example.test/b.xml")
        .await;

    let posted = json!({ "channel_id": secret, "url": "https://feeds.example.test/c.xml" });
    server.refused(Method::POST, &feeds, &helper, posted).await;
    server
        .refused(
            Method::PATCH,
            &format!("{feeds}/{open}"),
            &helper,
            json!({ "channel_id": secret }),
        )
        .await;

    let seen = server.get(&feeds, &helper).await;
    assert!(!seen.to_string().contains(&secret.to_string()), "{seen}");
    let shown: Vec<&Value> = seen
        .as_array()
        .expect("feeds")
        .iter()
        .map(|feed| &feed["channel_id"])
        .collect();
    assert_eq!(shown, [&json!(hall), &json!("0")]);

    let revived = server
        .patch(
            &format!("{feeds}/{kept}"),
            &helper,
            json!({ "channel_id": "0", "enabled": true }),
        )
        .await;
    assert_eq!(revived["channel_id"], "0");
    let known = server.get(&feeds, &owner).await;
    assert_eq!(known[0]["channel_id"], json!(hall));
    assert_eq!(known[1]["channel_id"], json!(secret));

    server
        .patch(
            &format!("{feeds}/{kept}"),
            &helper,
            json!({ "channel_id": hall }),
        )
        .await;
    server
        .patch(
            &format!("{feeds}/{kept}"),
            &owner,
            json!({ "channel_id": secret }),
        )
        .await;
    server.cleanup().await;
}

#[tokio::test]
async fn an_automation_keeps_the_room_that_its_editor_does_not_see() {
    let server = spawn_server("automation-room").await;
    let owner = server.register("lot5_auto_owner").await;
    let helper = server.register("lot5_auto_helper").await;
    let guild = server.guild(&owner, &[&helper]).await;
    server.manager(&owner, guild, &helper).await;
    let secret = server
        .channel(&owner, guild, json!({ "name": "conseil", "kind": "text" }))
        .await;
    server.hide(&owner, guild, secret, &owner).await;
    let message = server
        .post(
            &format!("/channels/{secret}/messages"),
            &owner,
            json!({ "content": "réagissez ici" }),
        )
        .await;
    let message = id_of(&message["id"]);
    let path = format!("/guilds/{guild}/automations");
    let reply = json!([{ "type": "reply_ephemeral", "content": "noté" }]);
    for body in [
        json!({
            "name": "guet",
            "trigger": { "type": "keyword_match", "channel_id": secret, "keywords": ["vote"] },
            "actions": [{ "type": "send_message", "content": "noté" }],
            "cooldown_secs": 10,
        }),
        json!({
            "name": "relais",
            "trigger": { "type": "slash_command", "name": "relais", "description": "Transmet" },
            "actions": [{ "type": "send_message", "channel_id": secret, "content": "du nouveau" }],
            "cooldown_secs": 10,
        }),
        json!({
            "name": "réaction",
            "trigger": {
                "type": "reaction_add",
                "channel_id": secret,
                "message_id": message,
                "emoji": "✅",
            },
            "actions": [{ "type": "send_message", "content": "merci" }],
            "cooldown_secs": 10,
        }),
        json!({
            "name": "libre",
            "trigger": { "type": "slash_command", "name": "libre", "description": "Répond" },
            "actions": reply,
            "cooldown_secs": 10,
        }),
    ] {
        server.post(&path, &owner, body).await;
    }
    let before = server.get(&path, &owner).await;
    let seen = server.get(&path, &helper).await;
    for hidden in [secret, message] {
        assert!(!seen.to_string().contains(&hidden.to_string()), "{seen}");
        assert!(before.to_string().contains(&hidden.to_string()), "{before}");
    }

    for name in ["guet", "relais", "réaction"] {
        let told = by_name(&seen, name);
        let one = format!("{path}/{}", id_of(&told["id"]));
        assert_eq!(&server.get(&one, &helper).await, told);
        let saved = server
            .patch(
                &one,
                &helper,
                json!({
                    "name": format!("{name} bis"),
                    "enabled": false,
                    "trigger": told["trigger"],
                    "actions": told["actions"],
                    "cooldown_secs": 20,
                }),
            )
            .await;
        assert!(!saved.to_string().contains(&secret.to_string()), "{saved}");
        let kept = server.get(&one, &owner).await;
        let was = by_name(&before, name);
        assert_eq!(kept["name"], format!("{name} bis"));
        assert_eq!(kept["cooldown_secs"], 20);
        for part in ["trigger", "actions", "created_by"] {
            assert_eq!(kept[part], was[part], "{part} of {name}");
        }
        let told = json!([{ "type": "send_message", "content": "{username} est passé" }]);
        server
            .refused(Method::PATCH, &one, &helper, json!({ "actions": told }))
            .await;
        server
            .refused(
                Method::PATCH,
                &one,
                &helper,
                json!({ "trigger": { "type": "slash_command", "name": "autre", "description": "Autre" } }),
            )
            .await;
    }
    let free = by_name(&seen, "libre");
    let one = format!("{path}/{}", id_of(&free["id"]));
    server
        .refused(
            Method::PATCH,
            &one,
            &helper,
            json!({ "actions": [{ "type": "send_message", "channel_id": "0", "content": "ici" }] }),
        )
        .await;
    server
        .patch(&one, &helper, json!({ "actions": reply }))
        .await;
    server.cleanup().await;
}

#[tokio::test]
async fn an_automation_hears_only_the_rooms_that_its_author_sees() {
    let server = spawn_server("automation-ear").await;
    let owner = server.register("lot5_ear_owner").await;
    let helper = server.register("lot5_ear_helper").await;
    let carol = server.register("lot5_ear_carol").await;
    let guild = server.guild(&owner, &[&helper, &carol]).await;
    server.manager(&owner, guild, &helper).await;
    let hall = server
        .channel(&owner, guild, json!({ "name": "accueil", "kind": "text" }))
        .await;
    let secret = server
        .channel(&owner, guild, json!({ "name": "conseil", "kind": "text" }))
        .await;
    server.hide(&owner, guild, secret, &owner).await;
    server
        .post(
            &format!("/guilds/{guild}/automations"),
            &helper,
            json!({
                "name": "partout",
                "trigger": { "type": "keyword_match", "keywords": ["vote"] },
                "actions": [{ "type": "send_message", "channel_id": hall, "content": "dit par {username}" }],
                "cooldown_secs": 600,
            }),
        )
        .await;
    let say = json!({ "content": "le vote est ouvert" });
    server
        .post(&format!("/channels/{secret}/messages"), &owner, say.clone())
        .await;
    tokio::time::sleep(QUIET).await;
    let hall_messages = format!("/channels/{hall}/messages");
    server.post(&hall_messages, &carol, say).await;
    let deadline = Instant::now() + FRAME_TIMEOUT;
    let told = loop {
        let listed = server.get(&hall_messages, &owner).await.to_string();
        if listed.contains("dit par") || Instant::now() > deadline {
            break listed;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert!(told.contains("dit par lot5_ear_carol"), "{told}");
    assert!(!told.contains("dit par lot5_ear_owner"), "{told}");
    server.cleanup().await;
}

#[tokio::test]
async fn an_automod_rule_keeps_the_rooms_that_its_editor_does_not_see() {
    let server = spawn_server("automod-room").await;
    let owner = server.register("lot5_rule_owner").await;
    let helper = server.register("lot5_rule_helper").await;
    let guild = server.guild(&owner, &[&helper]).await;
    server.manager(&owner, guild, &helper).await;
    let hall = server
        .channel(&owner, guild, json!({ "name": "accueil", "kind": "text" }))
        .await;
    let log = server
        .channel(&owner, guild, json!({ "name": "journal", "kind": "text" }))
        .await;
    let secret = server
        .channel(&owner, guild, json!({ "name": "conseil", "kind": "text" }))
        .await;
    server.hide(&owner, guild, log, &owner).await;
    server.hide(&owner, guild, secret, &owner).await;
    let path = format!("/guilds/{guild}/automod/rules");
    let created = server
        .post(
            &path,
            &owner,
            json!({
                "name": "mots",
                "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["interdit"] },
                "actions": [{ "type": "block_message" }, { "type": "send_alert", "channel_id": log }],
                "exempt_channel_ids": [secret, hall],
            }),
        )
        .await;
    let one = format!("{path}/{}", id_of(&created["id"]));

    let told = server.get(&one, &helper).await;
    assert_eq!(server.get(&path, &helper).await[0], told);
    assert_eq!(told["actions"][1]["channel_id"], "0");
    assert_eq!(told["exempt_channel_ids"], json!([hall, "0"]));
    let saved = server
        .patch(
            &one,
            &helper,
            json!({
                "name": "mots et phrases",
                "trigger_metadata": { "keywords": ["interdit", "défendu"] },
                "actions": told["actions"],
                "exempt_channel_ids": told["exempt_channel_ids"],
            }),
        )
        .await;
    for hidden in [log, secret] {
        assert!(!saved.to_string().contains(&hidden.to_string()), "{saved}");
    }
    let kept = server.get(&one, &owner).await;
    assert_eq!(kept["name"], "mots et phrases");
    assert_eq!(kept["actions"], created["actions"]);
    assert_eq!(kept["exempt_channel_ids"], json!([secret, hall]));

    server
        .patch(&one, &helper, json!({ "exempt_channel_ids": [] }))
        .await;
    let kept = server.get(&one, &owner).await;
    assert_eq!(kept["exempt_channel_ids"], json!([secret]));

    for refused in [
        json!({ "exempt_channel_ids": [secret] }),
        json!({ "actions": [{ "type": "send_alert", "channel_id": secret }] }),
    ] {
        server.refused(Method::PATCH, &one, &helper, refused).await;
    }
    let moved = json!([{ "type": "send_alert", "channel_id": hall }]);
    server
        .patch(&one, &helper, json!({ "actions": moved }))
        .await;
    server
        .refused(
            Method::PATCH,
            &one,
            &helper,
            json!({ "actions": [{ "type": "send_alert", "channel_id": "0" }] }),
        )
        .await;
    let stopped = server
        .patch(&one, &helper, json!({ "enabled": false }))
        .await;
    assert_eq!(stopped["exempt_channel_ids"], json!(["0"]));
    server.cleanup().await;
}

#[tokio::test]
async fn a_template_holds_only_the_rooms_that_its_author_sees() {
    let server = spawn_server("template-room").await;
    let owner = server.register("lot5_model_owner").await;
    let helper = server.register("lot5_model_helper").await;
    let guild = server.guild(&owner, &[&helper]).await;
    server.manager(&owner, guild, &helper).await;
    let secret = server
        .channel(&owner, guild, json!({ "name": "conseil", "kind": "text" }))
        .await;
    server.hide(&owner, guild, secret, &owner).await;
    server
        .post(
            &format!("/guilds/{guild}/automod/rules"),
            &owner,
            json!({
                "name": "veille",
                "trigger_type": "invite",
                "actions": [{ "type": "send_alert", "channel_id": secret }],
            }),
        )
        .await;
    server
        .post(
            &format!("/guilds/{guild}/automations"),
            &owner,
            json!({
                "name": "guet",
                "trigger": { "type": "keyword_match", "channel_id": secret, "keywords": ["vote"] },
                "actions": [{ "type": "send_message", "content": "noté" }],
                "cooldown_secs": 10,
            }),
        )
        .await;
    let path = format!("/guilds/{guild}/template");
    let whole = server.get(&path, &owner).await;
    for told in ["conseil", "veille", "guet"] {
        assert!(whole.to_string().contains(told), "{told} in {whole}");
    }
    let partial = server.get(&path, &helper).await;
    for hidden in ["conseil", "veille", "guet"] {
        assert!(
            !partial.to_string().contains(hidden),
            "{hidden} in {partial}"
        );
    }
    for exported in [whole, partial] {
        parse_template(exported.to_string().as_bytes()).expect("a template that rcord reads back");
    }
    server.cleanup().await;
}
