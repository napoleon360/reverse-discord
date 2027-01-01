use crate::common::{self, connect_async, GatewaySocket};
use rcord_db::repos::{dms, emojis, user_apps};
use rcord_db::Db;
use rcord_proto::emoji::CustomEmoji;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;

const PASSWORD: &str = "j66b applications personnelles";
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const BOUNDARY: &str = "rcord-j66b-boundary";
const EVERY_INTENT: u64 = (1 << 0) | (1 << 9) | (1 << 12);
const UNKNOWN_RESOURCE: i64 = 40004;
const FOLLOWUP_LIMIT: i64 = 40089;
const APP_OFFLINE: i64 = 40041;
const SETTINGS_CHANGED: i64 = 40183;
const ACCOUNT_CHANGED: i64 = 40194;
const ANSWER_REFUSED: i64 = 40196;
const INSTALL_REFUSED: i64 = 40197;
const CONTROLS_RESERVED: i64 = 40199;

struct TestServer {
    http: String,
    gateway: String,
    client: Client,
    state: AppState,
    files: PathBuf,
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.files);
    }
}

#[derive(Clone)]
struct Account {
    authorization: String,
    token: String,
    id: Snowflake,
    name: String,
}

struct App {
    id: Snowflake,
    robot: Account,
}

struct Scene {
    server: TestServer,
    dev: Account,
    alice: Account,
    bob: Account,
    carol: Account,
    app: App,
    socket: GatewaySocket,
    guild: Snowflake,
    room: Snowflake,
    note: Snowflake,
    sheet: Snowflake,
    translate: Snowflake,
}

fn scratch(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    std::env::temp_dir().join(format!(
        "rcord-e2e-j66b-{label}-{}-{stamp}",
        std::process::id()
    ))
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

async fn spawn_server(label: &str) -> TestServer {
    let files = scratch(label);
    std::fs::create_dir_all(files.join("attachments")).expect("attachment directory");
    let config = Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: "sqlite::memory:".into(),
        attachment_dir: files.join("attachments"),
        data_dir: files.clone(),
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
    };
    let db = Db::connect(&config.database_url)
        .await
        .expect("in-memory database");
    let state = AppState::new(db, config);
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

impl TestServer {
    async fn raw(
        &self,
        method: Method,
        path: &str,
        account: Option<&Account>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http));
        if let Some(account) = account {
            request = request.header("Authorization", &account.authorization);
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

    async fn get(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.raw(Method::GET, path, Some(account), None).await
    }

    async fn send(
        &self,
        method: Method,
        path: &str,
        account: &Account,
        body: Value,
    ) -> (StatusCode, Value) {
        self.raw(method, path, Some(account), Some(body)).await
    }

    async fn made(&self, method: Method, path: &str, account: &Account, body: Value) -> Value {
        let (status, made) = self.send(method.clone(), path, account, body).await;
        assert_eq!(status, StatusCode::OK, "{method} {path}: {made}");
        made
    }

    async fn read(&self, path: &str, account: &Account) -> Value {
        let (status, read) = self.get(path, account).await;
        assert_eq!(status, StatusCode::OK, "GET {path}: {read}");
        read
    }

    async fn drop_at(&self, path: &str, account: &Account) -> StatusCode {
        self.raw(Method::DELETE, path, Some(account), None).await.0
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
        assert_eq!(status, StatusCode::OK, "{body}");
        let token = body["token"].as_str().expect("token").to_string();
        Account {
            authorization: format!("Bearer {token}"),
            token,
            id: id_of(&body["user"]["id"]),
            name: username.to_string(),
        }
    }

    async fn application(&self, dev: &Account, name: &str) -> App {
        let created = self
            .made(
                Method::POST,
                "/applications",
                dev,
                json!({ "name": name, "description": "Aide personnelle" }),
            )
            .await;
        let token = created["token"].as_str().expect("bot token");
        App {
            id: id_of(&created["application"]["id"]),
            robot: Account {
                authorization: format!("Bot {token}"),
                token: format!("Bot {token}"),
                id: id_of(&created["application"]["bot"]["id"]),
                name: name.to_string(),
            },
        }
    }

    async fn offer(&self, dev: &Account, app: &App, kinds: &[&str]) {
        self.made(
            Method::PATCH,
            &format!("/applications/{}", app.id),
            dev,
            json!({ "integration_types": kinds }),
        )
        .await;
    }

    async fn install(&self, person: &Account, app: &App) -> (StatusCode, Value) {
        let preview = self
            .read(&format!("/applications/{}/install", app.id), person)
            .await;
        self.send(
            Method::POST,
            "/users/@me/applications",
            person,
            json!({
                "application_id": app.id,
                "account_id": person.id,
                "shown": { "name": preview["name"], "icon_url": preview["icon_url"],
                           "verified": preview["personal"]["verified"] == true },
            }),
        )
        .await
    }

    async fn connect(&self, account: &Account) -> GatewaySocket {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let mut identify = json!({ "token": account.token });
        if account.authorization.starts_with("Bot ") {
            identify["intents"] = json!(EVERY_INTENT);
        }
        let frame = json!({ "op": 2, "d": identify });
        socket
            .send(Message::Text(frame.to_string().into()))
            .await
            .expect("identify");
        event(&mut socket, "READY", |_| true).await;
        socket
    }

    async fn befriend(&self, left: &Account, right: &Account) {
        self.made(
            Method::POST,
            "/friends",
            left,
            json!({ "user_id": right.id }),
        )
        .await;
        self.made(
            Method::PUT,
            &format!("/friends/{}", left.id),
            right,
            json!({}),
        )
        .await;
    }

    async fn direct(&self, opener: &Account, people: &[&Account]) -> Snowflake {
        let ids: Vec<Snowflake> = people.iter().map(|person| person.id).collect();
        let opened = self
            .made(
                Method::POST,
                "/dms",
                opener,
                json!({ "recipient_ids": ids }),
            )
            .await;
        id_of(&opened["id"])
    }

    async fn says(&self, account: &Account, room: Snowflake, content: &str) -> Snowflake {
        let posted = self
            .made(
                Method::POST,
                &format!("/channels/{room}/messages"),
                account,
                json!({ "content": content }),
            )
            .await;
        id_of(&posted["id"])
    }

    async fn history(&self, account: &Account, room: Snowflake) -> Vec<Value> {
        self.read(&format!("/channels/{room}/messages?limit=50"), account)
            .await
            .as_array()
            .expect("history")
            .clone()
    }

    async fn deny(&self, owner: &Account, room: Snowflake, target: Snowflake, rights: Permissions) {
        self.made(
            Method::PUT,
            &format!("/channels/{room}/overwrites/{target}"),
            owner,
            json!({ "target_kind": "role", "allow": 0, "deny": rights.bits() }),
        )
        .await;
    }

    async fn run(
        &self,
        person: &Account,
        room: Snowflake,
        command: Snowflake,
        options: Value,
    ) -> (StatusCode, Value) {
        self.send(
            Method::POST,
            "/interactions",
            person,
            json!({ "type": "command", "channel_id": room, "command_id": command,
                    "options": options }),
        )
        .await
    }

    async fn callback(&self, received: &Value, body: Value) -> (StatusCode, Value) {
        self.token_route(Method::POST, received, "callback", Some(body))
            .await
    }

    async fn token_route(
        &self,
        method: Method,
        received: &Value,
        route: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let path = format!(
            "/interactions/{}/{}/{route}",
            received["id"].as_str().expect("interaction id"),
            received["token"].as_str().expect("interaction token"),
        );
        self.raw(method, &path, None, body).await
    }

    async fn upload(&self, received: &Value, route: &str, payload: Value) -> (StatusCode, Value) {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{payload}\r\n"
        );
        body.push_str(&format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"files[0]\"; filename=\"note.txt\"\r\nContent-Type: text/plain\r\n\r\nbonjour\r\n--{BOUNDARY}--\r\n"
        ));
        let response = self
            .client
            .post(format!(
                "{}/api/v1/interactions/{}/{}/{route}",
                self.http,
                received["id"].as_str().expect("interaction id"),
                received["token"].as_str().expect("interaction token"),
            ))
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body)
            .send()
            .await
            .expect("multipart request");
        let status = response.status();
        let text = response.text().await.expect("multipart body");
        (
            status,
            serde_json::from_str(&text).unwrap_or(Value::String(text)),
        )
    }
}

struct Held {
    stream: TcpStream,
    rest: Vec<u8>,
}

impl Held {
    async fn finish(mut self) -> String {
        self.stream
            .write_all(&self.rest)
            .await
            .expect("end of body");
        let mut answer = Vec::new();
        self.stream.read_to_end(&mut answer).await.expect("answer");
        String::from_utf8_lossy(&answer)
            .lines()
            .next()
            .unwrap_or_default()
            .to_string()
    }
}

async fn held(
    server: &TestServer,
    method: &str,
    received: &Value,
    route: &str,
    body: Value,
) -> Held {
    let host = server.http.trim_start_matches("http://");
    let body = body.to_string();
    let (start, rest) = body.split_at(5);
    let mut stream = TcpStream::connect(host).await.expect("connection");
    let head = format!(
        "{method} /api/v1/interactions/{}/{}/{route} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{start}",
        received["id"].as_str().expect("interaction id"),
        received["token"].as_str().expect("interaction token"),
        body.len(),
    );
    stream.write_all(head.as_bytes()).await.expect("head");
    stream.flush().await.expect("sent");
    tokio::time::sleep(Duration::from_millis(400)).await;
    Held {
        stream,
        rest: rest.as_bytes().to_vec(),
    }
}

async fn next_frame(socket: &mut GatewaySocket) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("gateway activity before timeout")
            .and_then(Result::ok)
            .expect("gateway still open");
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).expect("gateway json");
        }
    }
}

async fn event(socket: &mut GatewaySocket, name: &str, check: impl Fn(&Value) -> bool) -> Value {
    seen_until(socket, name, check).await.1
}

async fn seen_until(
    socket: &mut GatewaySocket,
    name: &str,
    check: impl Fn(&Value) -> bool,
) -> (Vec<String>, Value) {
    let mut seen = Vec::new();
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] != 0 {
            continue;
        }
        if frame["t"] == name && check(&frame["d"]) {
            return (seen, frame["d"].clone());
        }
        seen.push(frame["t"].as_str().unwrap_or_default().to_string());
    }
}

fn keys(value: &Value) -> Vec<&str> {
    value
        .as_object()
        .map(|fields| fields.keys().map(String::as_str).collect())
        .unwrap_or_default()
}

fn says(content: &str) -> Value {
    json!({ "type": "channel_message", "data": { "content": content } })
}

async fn scene(label: &str) -> Scene {
    let server = spawn_server(label).await;
    let dev = server.register(&format!("dev_{label}")).await;
    let alice = server.register(&format!("alice_{label}")).await;
    let bob = server.register(&format!("bob_{label}")).await;
    let carol = server.register(&format!("carol_{label}")).await;
    let app = server.application(&dev, &format!("Carnet {label}")).await;
    server
        .offer(&dev, &app, &["guild_install", "user_install"])
        .await;
    let commands = server
        .made(
            Method::PUT,
            &format!("/applications/{}/commands", app.id),
            &app.robot,
            json!([
                { "name": "note", "description": "Note personnelle",
                  "contexts": ["guild", "private_channel"],
                  "options": [
                      { "name": "texte", "description": "Texte", "type": "string" },
                      { "name": "salon", "description": "Salon", "type": "channel" },
                      { "name": "membre", "description": "Membre", "type": "user" }
                  ] },
                { "name": "Fiche", "type": 2, "contexts": ["guild", "private_channel"] },
                { "name": "Traduire", "type": 3, "contexts": ["guild", "private_channel"] }
            ]),
        )
        .await;
    let named = |name: &str| {
        commands
            .as_array()
            .expect("commands")
            .iter()
            .find(|command| command["name"] == name)
            .map(|command| id_of(&command["id"]))
            .expect("a command of that name")
    };
    let (note, sheet, translate) = (named("note"), named("Fiche"), named("Traduire"));
    let guild = server
        .made(
            Method::POST,
            "/guilds",
            &alice,
            json!({ "name": format!("Maison {label}") }),
        )
        .await;
    let guild = id_of(&guild["id"]);
    let invite = server
        .made(
            Method::POST,
            &format!("/guilds/{guild}/invites"),
            &alice,
            json!({}),
        )
        .await;
    let code = invite["code"].as_str().expect("invite code");
    for guest in [&bob, &carol] {
        server
            .made(Method::POST, &format!("/invites/{code}"), guest, json!({}))
            .await;
    }
    let rooms = server
        .read(&format!("/guilds/{guild}/channels"), &alice)
        .await;
    let room = rooms
        .as_array()
        .expect("channels")
        .iter()
        .find(|channel| channel["kind"] == "text")
        .map(|channel| id_of(&channel["id"]))
        .expect("a text channel");
    let socket = server.connect(&app.robot).await;
    Scene {
        server,
        dev,
        alice,
        bob,
        carol,
        app,
        socket,
        guild,
        room,
        note,
        sheet,
        translate,
    }
}

impl Scene {
    async fn installed(label: &str) -> Self {
        let scene = scene(label).await;
        let (status, listed) = scene.server.install(&scene.bob, &scene.app).await;
        assert_eq!(status, StatusCode::OK, "{listed}");
        scene
    }

    async fn launched_in(&mut self, room: Snowflake, options: Value) -> Value {
        let (status, accepted) = self.server.run(&self.bob, room, self.note, options).await;
        assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
        assert_eq!(accepted["personal"], true);
        let id = accepted["id"].clone();
        event(&mut self.socket, "INTERACTION_CREATE", |data| {
            data["id"] == id
        })
        .await
    }

    async fn launched(&mut self) -> Value {
        self.launched_in(self.room, json!([])).await
    }

    async fn refused(&self, listener: &mut GatewaySocket, received: &Value) -> String {
        event(listener, "INTERACTION_REFUSED", |data| {
            data["interaction_id"] == received["id"]
        })
        .await["reason"]
            .as_str()
            .expect("reason")
            .to_string()
    }
}

#[tokio::test]
async fn an_application_is_installed_for_oneself_shown_everywhere_and_removed() {
    let Scene {
        server,
        dev,
        alice,
        bob,
        app,
        guild,
        ..
    } = scene("poser").await;
    let commands = format!("/guilds/{guild}/commands");
    assert_eq!(server.read(&commands, &bob).await, json!([]));
    let mut phone = server.connect(&bob).await;

    server.offer(&dev, &app, &["guild_install"]).await;
    let preview = server
        .read(&format!("/applications/{}/install", app.id), &bob)
        .await;
    assert!(preview.get("personal").is_none(), "{preview}");
    let (status, closed) = server.install(&bob, &app).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{closed}");
    assert_eq!(closed["code"], INSTALL_REFUSED);
    server
        .offer(&dev, &app, &["guild_install", "user_install"])
        .await;

    let good = json!({
        "application_id": app.id, "account_id": bob.id,
        "shown": { "name": app.robot.name, "icon_url": null, "verified": false },
    });
    let mut stale = good.clone();
    stale["shown"]["name"] = json!("Autre nom");
    let mut foreign = good.clone();
    foreign["account_id"] = json!(alice.id);
    let mut unknown = good.clone();
    unknown["application_id"] = json!("7");
    for (body, code) in [
        (stale, SETTINGS_CHANGED),
        (foreign, ACCOUNT_CHANGED),
        (unknown, UNKNOWN_RESOURCE),
    ] {
        let (status, refused) = server
            .send(Method::POST, "/users/@me/applications", &bob, body)
            .await;
        assert!(status.is_client_error(), "{refused}");
        assert_eq!(refused["code"], code, "{refused}");
    }
    assert_eq!(
        server.read("/users/@me/applications", &bob).await,
        json!([])
    );

    let listed = server
        .made(Method::POST, "/users/@me/applications", &bob, good.clone())
        .await;
    event(&mut phone, "USER_APPLICATIONS_UPDATE", |_| true).await;
    assert_eq!(listed[0]["application_id"], json!(app.id));
    assert_eq!(listed[0]["command_count"], 3);
    let again = server
        .made(Method::POST, "/users/@me/applications", &bob, good)
        .await;
    assert_eq!(again, listed, "installing twice changes nothing");

    let offered = server.read(&commands, &bob).await;
    assert_eq!(offered.as_array().map(Vec::len), Some(3));
    assert!(offered
        .as_array()
        .expect("commands")
        .iter()
        .all(|command| command["personal"] == true));
    assert_eq!(server.read(&commands, &alice).await, json!([]));
    let export = server.read("/users/@me/export", &bob).await;
    assert_eq!(
        export["personal_applications"][0]["name"],
        json!(app.robot.name)
    );
    assert!(export["personal_applications"][0]["installed_at"].is_i64());

    let path = format!("/users/@me/applications/{}", app.id);
    assert_eq!(server.drop_at(&path, &bob).await, StatusCode::OK);
    event(&mut phone, "USER_APPLICATIONS_UPDATE", |_| true).await;
    assert_eq!(server.read(&commands, &bob).await, json!([]));

    let (status, _) = server.install(&bob, &app).await;
    assert_eq!(status, StatusCode::OK);
    event(&mut phone, "USER_APPLICATIONS_UPDATE", |_| true).await;
    assert_eq!(
        server
            .drop_at(&format!("/applications/{}", app.id), &dev)
            .await,
        StatusCode::OK
    );
    event(&mut phone, "USER_APPLICATIONS_UPDATE", |_| true).await;
    assert_eq!(
        server.read("/users/@me/applications", &bob).await,
        json!([])
    );
    let left = user_apps::installers(&server.state.db.pool, app.id)
        .await
        .expect("installers");
    assert!(left.is_empty());
}

#[tokio::test]
async fn a_command_runs_where_the_robot_never_was_and_opens_no_door_to_it() {
    let mut scene = Scene::installed("ailleurs").await;
    let robot = scene.app.robot.clone();
    let (room, guild) = (scene.room, scene.guild);
    scene
        .server
        .made(
            Method::PATCH,
            &format!("/guilds/{guild}/members/@me"),
            &scene.bob,
            json!({ "nick": "Surnom réservé" }),
        )
        .await;
    let hidden = scene
        .server
        .made(
            Method::POST,
            &format!("/guilds/{guild}/channels"),
            &scene.alice,
            json!({ "name": "salon-cache", "kind": "text" }),
        )
        .await;
    let hidden = id_of(&hidden["id"]);
    let received = scene
        .launched_in(
            room,
            json!([
                { "name": "texte", "value": "ma note" },
                { "name": "salon", "value": hidden },
                { "name": "membre", "value": scene.carol.id }
            ]),
        )
        .await;
    assert_eq!(
        keys(&received),
        [
            "app_permissions",
            "application_id",
            "channel_id",
            "data",
            "guild_id",
            "id",
            "integration_type",
            "locale",
            "token",
            "user"
        ]
    );
    assert_eq!(received["integration_type"], "user_install");
    assert_eq!(received["locale"], "fr");
    assert_eq!(received["app_permissions"], 0);
    assert_eq!(received["user"]["username"], json!(scene.bob.name));
    for private in ["banner_url", "bio", "custom_status"] {
        assert!(received["user"][private].is_null(), "{private}");
    }
    let options = &received["data"]["options"];
    assert_eq!(options[1]["value"], json!(hidden));
    assert_eq!(options[2]["value"], json!(scene.carol.id));
    let text = received.to_string();
    for secret in [
        "Surnom réservé",
        "salon-cache",
        "Maison ailleurs",
        "carol_ailleurs",
        "role_ids",
    ] {
        assert!(!text.contains(secret), "{secret} left the server: {text}");
    }

    let mut carol = scene.server.connect(&scene.carol).await;
    let (status, receipt) = scene
        .server
        .callback(&received, says("Voici la note"))
        .await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    let shown = event(&mut carol, "MESSAGE_CREATE", |data| {
        data["id"] == receipt["id"]
    })
    .await;
    assert_eq!(shown["author_id"], json!(robot.id));
    assert_eq!(shown["app"]["interaction"]["personal"], true);
    assert_eq!(shown["app"]["interaction"]["user_id"], json!(scene.bob.id));
    let stored = scene.server.history(&scene.carol, room).await;
    assert_eq!(stored[0]["content"], "Voici la note");
    assert_eq!(stored[0]["app"]["interaction"]["personal"], true);
    let (status, card) = scene
        .server
        .get(&format!("/users/{}", robot.id), &scene.carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{card}");

    let message = id_of(&receipt["id"]);
    let stranger = [
        (Method::GET, format!("/channels/{room}/messages"), None),
        (
            Method::GET,
            format!("/channels/{room}/messages/{message}"),
            None,
        ),
        (Method::GET, format!("/guilds/{guild}/channels"), None),
        (Method::GET, format!("/guilds/{guild}/members"), None),
        (Method::GET, format!("/guilds/{guild}/roles"), None),
        (
            Method::POST,
            format!("/channels/{room}/messages"),
            Some(json!({ "content": "intrusion" })),
        ),
        (
            Method::PATCH,
            format!("/channels/{room}/messages/{message}"),
            Some(json!({ "content": "intrusion" })),
        ),
        (
            Method::DELETE,
            format!("/channels/{room}/messages/{message}"),
            None,
        ),
    ];
    for (method, path, body) in stranger {
        let (status, answer) = scene
            .server
            .raw(method.clone(), &path, Some(&robot), body)
            .await;
        assert!(
            [StatusCode::NOT_FOUND, StatusCode::FORBIDDEN].contains(&status),
            "{method} {path}: {status} {answer}"
        );
        assert!(!answer.to_string().contains("Voici la note"));
    }

    scene.server.says(&scene.carol, room, "entre nous").await;
    let (status, accepted) = scene
        .server
        .run(&scene.bob, room, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let (seen, _) = seen_until(&mut scene.socket, "INTERACTION_CREATE", |data| {
        data["id"] == accepted["id"]
    })
    .await;
    assert!(
        seen.iter().all(|name| name == "SESSIONS_REVOKED"),
        "the robot heard {seen:?}"
    );
}

#[tokio::test]
async fn without_the_right_an_answer_stays_private_and_the_robot_cannot_tell() {
    let mut scene = Scene::installed("discret").await;
    let (room, guild) = (scene.room, scene.guild);
    let received = scene.launched().await;
    let (_, public) = scene.server.callback(&received, says("visible")).await;
    let mut bob = scene.server.connect(&scene.bob).await;

    scene
        .server
        .deny(&scene.alice, room, guild, Permissions::USE_EXTERNAL_APPS)
        .await;
    let received = scene.launched().await;
    let (status, private) = scene.server.callback(&received, says("visible")).await;
    assert_eq!(status, StatusCode::OK, "{private}");
    let whisper = event(&mut bob, "MESSAGE_CREATE", |data| {
        data["id"] == private["id"]
    })
    .await;
    assert_eq!(whisper["app"]["ephemeral"], true);
    let mut left = public.clone();
    let mut right = private.clone();
    for receipt in [&mut left, &mut right] {
        receipt["id"] = Value::Null;
        receipt["app"]["interaction"]["id"] = Value::Null;
    }
    assert_eq!(left, right, "both receipts read the same");
    let stored = scene.server.history(&scene.carol, room).await;
    assert_eq!(stored.len(), 1, "only the first answer is public");

    let received = scene.launched().await;
    let (status, file) = scene
        .server
        .upload(&received, "callback", says("avec un fichier"))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{file}");
    assert_eq!(file["code"], ANSWER_REFUSED);
    assert_eq!(scene.refused(&mut bob, &received).await, "files");

    scene
        .server
        .deny(&scene.alice, room, guild, Permissions::empty())
        .await;
    let received = scene.launched().await;
    let (status, waiting) = scene
        .server
        .callback(&received, json!({ "type": "deferred_channel_message" }))
        .await;
    assert_eq!(status, StatusCode::OK, "{waiting}");
    assert_eq!(scene.server.history(&scene.carol, room).await.len(), 2);
    scene
        .server
        .deny(&scene.alice, room, guild, Permissions::USE_EXTERNAL_APPS)
        .await;
    let (status, late) = scene
        .server
        .token_route(
            Method::PATCH,
            &received,
            "messages/@original",
            Some(json!({ "content": "trop tard" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{late}");
    assert_eq!(late["code"], ANSWER_REFUSED);
    assert_eq!(scene.refused(&mut bob, &received).await, "permissions");
    let stored = scene.server.history(&scene.carol, room).await;
    assert_eq!(stored.len(), 1, "the empty placeholder is gone");
    assert_eq!(stored[0]["content"], "visible");
}

#[tokio::test]
async fn a_public_answer_is_judged_as_if_the_person_had_written_it() {
    let mut scene = Scene::installed("jugee").await;
    let (room, guild) = (scene.room, scene.guild);
    scene
        .server
        .made(
            Method::POST,
            &format!("/guilds/{guild}/automod/rules"),
            &scene.alice,
            json!({
                "name": "Mot interdit", "trigger_type": "keyword",
                "trigger_metadata": { "keywords": ["interdit"] },
                "actions": [{ "type": "block_message" }]
            }),
        )
        .await;
    let mut bob = scene.server.connect(&scene.bob).await;
    let forbidden = [
        json!({ "content": "un mot interdit" }),
        json!({ "content": "neutre", "embeds": [{ "title": "titre interdit" }] }),
        json!({ "content": "neutre", "components": [{ "components": [
            { "type": "button", "style": "primary", "label": "interdit", "custom_id": "a" }] }] }),
    ];
    for data in forbidden {
        let received = scene.launched().await;
        let (status, blocked) = scene
            .server
            .callback(
                &received,
                json!({ "type": "channel_message", "data": data }),
            )
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{blocked}");
        assert_eq!(blocked["code"], ANSWER_REFUSED);
        assert!(!blocked.to_string().contains("Mot interdit"), "{blocked}");
        let told = event(&mut bob, "INTERACTION_REFUSED", |data| {
            data["interaction_id"] == received["id"]
        })
        .await;
        assert_eq!(told["reason"], "automod");
        assert!(told["detail"]
            .as_str()
            .is_some_and(|detail| detail.contains("Mot interdit")));
    }
    assert!(scene.server.history(&scene.carol, room).await.is_empty());

    let received = scene.launched().await;
    let (status, calling) = scene
        .server
        .callback(&received, says("Bonjour @everyone"))
        .await;
    assert_eq!(status, StatusCode::OK, "{calling}");
    let stored = scene.server.history(&scene.carol, room).await;
    assert_eq!(stored[0]["mention_everyone"], false);
    let (status, edited) = scene
        .server
        .token_route(
            Method::PATCH,
            &received,
            "messages/@original",
            Some(json!({ "content": "devenu interdit" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{edited}");
    assert_eq!(edited["code"], ANSWER_REFUSED);
    assert_eq!(scene.refused(&mut bob, &received).await, "automod");
    assert_eq!(
        scene.server.history(&scene.carol, room).await[0]["content"],
        stored[0]["content"]
    );

    scene
        .server
        .made(
            Method::PATCH,
            &format!("/channels/{room}"),
            &scene.alice,
            json!({ "slowmode_secs": 3600 }),
        )
        .await;
    let received = scene.launched().await;
    let (status, first) = scene.server.callback(&received, says("une")).await;
    assert_eq!(status, StatusCode::OK, "{first}");
    let (status, second) = scene
        .server
        .token_route(
            Method::POST,
            &received,
            "followups",
            Some(json!({ "content": "deux" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{second}");
    assert_eq!(second["code"], ANSWER_REFUSED);
    assert_eq!(scene.refused(&mut bob, &received).await, "slowmode");
    let (status, own) = scene
        .server
        .send(
            Method::POST,
            &format!("/channels/{room}/messages"),
            &scene.bob,
            json!({ "content": "moi aussi" }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{own}");
    scene
        .server
        .made(
            Method::PATCH,
            &format!("/channels/{room}"),
            &scene.alice,
            json!({ "slowmode_secs": 0 }),
        )
        .await;

    let received = scene.launched().await;
    let (status, shown) = scene.server.callback(&received, says("avant")).await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    scene
        .server
        .made(
            Method::PATCH,
            &format!("/guilds/{guild}/members/{}/timeout", scene.bob.id),
            &scene.alice,
            json!({ "duration_secs": 600 }),
        )
        .await;
    let (status, edited) = scene
        .server
        .token_route(
            Method::PATCH,
            &received,
            "messages/@original",
            Some(json!({ "content": "pendant" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{edited}");
    assert_eq!(edited["code"], ANSWER_REFUSED);
    assert_eq!(scene.refused(&mut bob, &received).await, "timed_out");
    let (status, whispered) = scene
        .server
        .token_route(
            Method::POST,
            &received,
            "followups",
            Some(json!({ "content": "silence" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{whispered}");
    let whisper = event(&mut bob, "MESSAGE_CREATE", |data| {
        data["id"] == whispered["id"]
    })
    .await;
    assert_eq!(whisper["app"]["ephemeral"], true);
    let stored = scene.server.history(&scene.carol, room).await;
    let texts: Vec<&str> = stored
        .iter()
        .filter_map(|message| message["content"].as_str())
        .collect();
    assert_eq!(texts, ["Bonjour @everyone", "une", "avant"]);
    let (status, still) = scene
        .server
        .run(&scene.bob, room, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{still}");
}

#[tokio::test]
async fn a_private_conversation_answers_only_when_everyone_there_agreed_to_talk() {
    let mut scene = Scene::installed("prive").await;
    let server_pool = scene.server.state.db.pool.clone();
    scene.server.befriend(&scene.bob, &scene.carol).await;
    let direct = scene.server.direct(&scene.bob, &[&scene.carol]).await;
    let offered = scene
        .server
        .read(&format!("/dms/{direct}/commands"), &scene.bob)
        .await;
    assert_eq!(offered.as_array().map(Vec::len), Some(3));
    assert_eq!(
        scene
            .server
            .read(&format!("/dms/{direct}/commands"), &scene.carol)
            .await,
        json!([])
    );
    let mut carol = scene.server.connect(&scene.carol).await;
    let received = scene
        .launched_in(
            direct,
            json!([{ "name": "membre", "value": scene.carol.id }]),
        )
        .await;
    assert_eq!(received["context"], "private_channel");
    assert_eq!(received["dm_id"], json!(direct));
    assert!(!received.to_string().contains("carol_prive"));
    let (status, receipt) = scene
        .server
        .callback(&received, says("pour vous deux"))
        .await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    let shown = event(&mut carol, "DM_MESSAGE_CREATE", |data| {
        data["message"]["id"] == receipt["id"]
    })
    .await;
    assert_eq!(shown["message"]["app"]["interaction"]["personal"], true);
    let robot = scene.app.robot.clone();
    let (status, card) = scene
        .server
        .get(&format!("/users/{}", robot.id), &scene.carol)
        .await;
    assert_eq!(status, StatusCode::OK, "{card}");
    for path in [
        format!("/dms/{direct}"),
        format!("/dms/{direct}/messages"),
        "/dms".to_string(),
    ] {
        let (status, answer) = scene.server.get(&path, &robot).await;
        assert!(
            status.is_client_error() || answer == json!([]),
            "{path}: {answer}"
        );
    }
    let message = id_of(&receipt["id"]);
    let answer = format!("/dms/{direct}/messages/{message}");
    assert_eq!(
        scene.server.drop_at(&answer, &scene.carol).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        scene.server.drop_at(&answer, &scene.bob).await,
        StatusCode::OK
    );

    scene.server.befriend(&scene.bob, &scene.alice).await;
    let group = scene
        .server
        .direct(&scene.bob, &[&scene.carol, &scene.alice])
        .await;
    let received = scene.launched_in(group, json!([])).await;
    let (status, receipt) = scene.server.callback(&received, says("au groupe")).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");

    let late = scene.launched_in(direct, json!([])).await;
    scene
        .server
        .made(
            Method::PUT,
            &format!("/friends/{}/block", scene.bob.id),
            &scene.carol,
            json!({}),
        )
        .await;
    let (status, dead) = scene.server.callback(&late, says("après le blocage")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{dead}");
    let (status, refused) = scene
        .server
        .run(&scene.bob, direct, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");

    let secret = scene.server.state.next_id().await;
    let (secret, _) = dms::open_secret(&server_pool, secret, scene.bob.id, scene.alice.id)
        .await
        .expect("secret conversation");
    let (status, refused) = scene
        .server
        .run(&scene.bob, secret, scene.note, json!([]))
        .await;
    assert!(status.is_client_error(), "{refused}");
    assert_eq!(refused["code"], 40037, "{refused}");
    assert_eq!(
        scene
            .server
            .read(&format!("/dms/{secret}/commands"), &scene.bob)
            .await,
        json!([])
    );

    let stranger = scene.server.register("inconnu_prive").await;
    let invite = scene
        .server
        .made(
            Method::POST,
            &format!("/guilds/{}/invites", scene.guild),
            &scene.alice,
            json!({}),
        )
        .await;
    scene
        .server
        .made(
            Method::POST,
            &format!("/invites/{}", invite["code"].as_str().expect("code")),
            &stranger,
            json!({}),
        )
        .await;
    let request = scene.server.direct(&scene.bob, &[&stranger]).await;
    scene
        .server
        .made(
            Method::POST,
            &format!("/dms/{request}/messages"),
            &scene.bob,
            json!({ "content": "Bonjour" }),
        )
        .await;
    let (status, waiting) = scene
        .server
        .run(&scene.bob, request, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{waiting}");
    assert_eq!(
        scene
            .server
            .read(&format!("/dms/{request}/commands"), &scene.bob)
            .await,
        json!([])
    );
}

#[tokio::test]
async fn a_right_click_sends_one_text_or_one_name_and_nothing_around_it() {
    let mut scene = Scene::installed("cible").await;
    let room = scene.room;
    let around = scene
        .server
        .says(&scene.alice, room, "contexte voisin")
        .await;
    let target = scene
        .server
        .made(
            Method::POST,
            &format!("/channels/{room}/messages"),
            &scene.carol,
            json!({ "content": "à traduire", "reply_to": around }),
        )
        .await;
    let target = id_of(&target["id"]);
    let (status, accepted) = scene
        .server
        .send(
            Method::POST,
            "/interactions",
            &scene.bob,
            json!({ "type": "message_command", "channel_id": room,
                    "command_id": scene.translate, "target_id": target }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let received = event(&mut scene.socket, "INTERACTION_CREATE", |data| {
        data["id"] == accepted["id"]
    })
    .await;
    let resolved = &received["data"]["resolved"];
    let message = &resolved["messages"][target.to_string()];
    assert_eq!(message["content"], "à traduire");
    assert!(message["reply_to"].is_null(), "{message}");
    assert_eq!(message["attachments"], json!([]));
    assert_eq!(keys(&resolved["users"]), [scene.carol.id.to_string()]);
    assert!(resolved.get("members").is_none(), "{resolved}");
    assert!(!received.to_string().contains("contexte voisin"));

    let (status, accepted) = scene
        .server
        .send(
            Method::POST,
            "/interactions",
            &scene.bob,
            json!({ "type": "user_command", "channel_id": room,
                    "command_id": scene.sheet, "target_id": scene.carol.id }),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let received = event(&mut scene.socket, "INTERACTION_CREATE", |data| {
        data["id"] == accepted["id"]
    })
    .await;
    let resolved = &received["data"]["resolved"];
    assert_eq!(keys(resolved), ["users"]);
    let named = &resolved["users"][scene.carol.id.to_string()];
    assert_eq!(named["username"], json!(scene.carol.name));
    assert!(named["bio"].is_null() && named["banner_url"].is_null());

    let outsider = scene.server.register("dehors_cible").await;
    let (status, refused) = scene
        .server
        .send(
            Method::POST,
            "/interactions",
            &scene.bob,
            json!({ "type": "user_command", "channel_id": room,
                    "command_id": scene.sheet, "target_id": outsider.id }),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
}

#[tokio::test]
async fn only_the_person_who_ran_the_command_uses_the_buttons_of_its_answer() {
    let mut scene = Scene::installed("boutons").await;
    let room = scene.room;
    let received = scene.launched().await;
    let (status, receipt) = scene
        .server
        .callback(
            &received,
            json!({ "type": "channel_message", "data": { "content": "Choisissez",
                "components": [{ "components": [
                    { "type": "button", "style": "primary", "label": "Suite", "custom_id": "suite" }
                ] }] } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    let press = json!({ "type": "component", "channel_id": room, "message_id": receipt["id"],
                        "custom_id": "suite", "values": [] });
    let (status, reserved) = scene
        .server
        .send(Method::POST, "/interactions", &scene.carol, press.clone())
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{reserved}");
    assert_eq!(reserved["code"], CONTROLS_RESERVED);
    let (status, accepted) = scene
        .server
        .send(Method::POST, "/interactions", &scene.bob, press.clone())
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    let pressed = event(&mut scene.socket, "INTERACTION_CREATE", |data| {
        data["id"] == accepted["id"]
    })
    .await;
    assert_eq!(pressed["integration_type"], "user_install");
    assert_eq!(pressed["message"]["content"], "Choisissez");
    assert!(pressed["message"]["app"].get("ephemeral").is_none());
    let (status, updated) = scene
        .server
        .callback(
            &pressed,
            json!({ "type": "update_message", "data": { "content": "Merci" } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    assert_eq!(
        scene.server.history(&scene.carol, room).await[0]["content"],
        "Merci"
    );

    let install = format!("/users/@me/applications/{}", scene.app.id);
    assert_eq!(
        scene.server.drop_at(&install, &scene.bob).await,
        StatusCode::OK
    );
    let (status, gone) = scene
        .server
        .send(Method::POST, "/interactions", &scene.bob, press)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{gone}");
    let message = format!("/channels/{room}/messages/{}", id_of(&receipt["id"]));
    assert_eq!(
        scene.server.drop_at(&message, &scene.carol).await,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        scene.server.drop_at(&message, &scene.bob).await,
        StatusCode::OK
    );
}

#[tokio::test]
async fn what_an_application_writes_for_a_person_follows_that_person() {
    let mut scene = Scene::installed("auteur").await;
    let (room, guild) = (scene.room, scene.guild);
    let (alice, bob, carol) = (scene.alice.clone(), scene.bob.clone(), scene.carol.clone());
    let robot = scene.app.robot.id;
    let mut posted = Vec::new();
    for content in ["fiche atelier", "fiche jardin"] {
        let received = scene.launched().await;
        let (status, receipt) = scene.server.callback(&received, says(content)).await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
        posted.push(id_of(&receipt["id"]));
    }
    let kept = scene.server.says(&carol, room, "fiche de Carol").await;

    let hits = |found: Value| -> Vec<Snowflake> {
        found["hits"]
            .as_array()
            .expect("hits")
            .iter()
            .map(|hit| id_of(&hit["message"]["id"]))
            .collect()
    };
    let search = format!("/guilds/{guild}/search?q=fiche&sort=date&author_id=");
    let found = scene
        .server
        .read(&format!("{search}{}", bob.id), &alice)
        .await;
    assert_eq!(hits(found), [posted[1], posted[0]]);
    let found = scene
        .server
        .read(&format!("{search}{}", carol.id), &alice)
        .await;
    assert_eq!(hits(found), [kept]);
    let found = scene.server.read(&format!("{search}{robot}"), &alice).await;
    assert_eq!(hits(found), [posted[1], posted[0]]);

    let reports = format!("/guilds/{guild}/reports");
    for target in [None, Some(robot), Some(bob.id)] {
        let filed = scene
            .server
            .made(
                Method::POST,
                &reports,
                &carol,
                json!({ "target_user_id": target, "target_message_id": posted[0],
                        "channel_id": room, "reason": "à relire" }),
            )
            .await;
        assert_eq!(id_of(&filed["target_user_id"]), bob.id, "{filed}");
    }
    for (reporter, target) in [(&bob, None), (&carol, Some(alice.id))] {
        let (status, refused) = scene
            .server
            .send(
                Method::POST,
                &reports,
                reporter,
                json!({ "target_user_id": target, "target_message_id": posted[0],
                        "channel_id": room, "reason": "à relire" }),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    }

    let export = scene.server.read("/users/@me/export", &bob).await;
    let written: Vec<(&str, &str)> = export["messages"]
        .as_array()
        .expect("messages")
        .iter()
        .map(|message| {
            (
                message["content"].as_str().unwrap_or_default(),
                message["app"]["interaction"]["name"]
                    .as_str()
                    .unwrap_or_default(),
            )
        })
        .collect();
    assert_eq!(
        written,
        [("fiche atelier", "note"), ("fiche jardin", "note")]
    );
    let export = scene.server.read("/users/@me/export", &carol).await;
    assert_eq!(export["messages"].as_array().expect("messages").len(), 1);

    let message = format!("/channels/{room}/messages/{}", posted[0]);
    assert_eq!(scene.server.drop_at(&message, &alice).await, StatusCode::OK);
    let journal = scene
        .server
        .read(
            &format!("/guilds/{guild}/audit-logs?action_type=message_delete"),
            &alice,
        )
        .await;
    assert_eq!(
        id_of(&journal["entries"][0]["target_id"]),
        bob.id,
        "{journal}"
    );

    let pending = scene.launched().await;
    scene
        .server
        .made(
            Method::PUT,
            &format!("/guilds/{guild}/bans/{}", bob.id),
            &alice,
            json!({ "delete_message_seconds": 3_600 }),
        )
        .await;
    let left: Vec<Snowflake> = scene
        .server
        .history(&alice, room)
        .await
        .iter()
        .map(|message| id_of(&message["id"]))
        .collect();
    assert_eq!(left, [kept]);
    let (status, dead) = scene.server.callback(&pending, says("après")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{dead}");
}

#[tokio::test]
async fn the_names_an_application_writes_teach_it_nothing_about_the_server() {
    let mut scene = Scene::installed("noms").await;
    let (room, guild) = (scene.room, scene.guild);
    let role = scene
        .server
        .made(
            Method::POST,
            &format!("/guilds/{guild}/roles"),
            &scene.alice,
            json!({ "name": "Equipe", "mentionable": true }),
        )
        .await;
    let emoji = CustomEmoji {
        id: Snowflake::from_u64(77),
        guild_id: guild,
        name: "emoji_de_la_maison".into(),
        creator_id: scene.alice.id,
        animated: true,
        created_at: 0,
    };
    emojis::insert(&scene.server.state.db.pool, &emoji, 10)
        .await
        .expect("emoji");
    let written = format!(
        "@{} et @Equipe, <@{}> <@&{}> <:party:42> <:essai:77>",
        scene.carol.name,
        scene.alice.id,
        id_of(&role["id"]),
    );
    let shown = written
        .replace("<:party:42>", ":party:")
        .replace("<:essai:77>", "<a:essai:77>");
    let seen = shown.replace("<a:essai:77>", ":essai:");
    for friend in [&scene.alice, &scene.carol] {
        scene.server.befriend(&scene.bob, friend).await;
    }
    let group = scene
        .server
        .direct(&scene.bob, &[&scene.alice, &scene.carol])
        .await;
    for place in [room, group] {
        let received = scene.launched_in(place, json!([])).await;
        let (status, receipt) = scene
            .server
            .callback(
                &received,
                json!({ "type": "channel_message", "data": { "content": written,
                    "components": [{ "components": [
                        { "type": "button", "style": "primary", "label": "Suite", "custom_id": "suite" }
                    ] }] } }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{receipt}");
        assert_eq!(receipt["content"], written);
        let (status, accepted) = scene
            .server
            .send(
                Method::POST,
                "/interactions",
                &scene.bob,
                json!({ "type": "component", "channel_id": place, "message_id": receipt["id"],
                        "custom_id": "suite", "values": [] }),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
        let pressed = event(&mut scene.socket, "INTERACTION_CREATE", |data| {
            data["id"] == accepted["id"]
        })
        .await;
        assert_eq!(pressed["message"]["content"], seen);
        for named in ["mentions", "mention_roles"] {
            assert_eq!(pressed["message"][named], json!([]), "{pressed}");
        }
        let (status, updated) = scene
            .server
            .callback(
                &pressed,
                json!({ "type": "update_message", "data": { "content": written } }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{updated}");
        assert_eq!(updated["content"], written);
    }
    let posted = &scene.server.history(&scene.alice, room).await[0];
    assert_eq!(posted["content"], shown);
    assert_eq!(posted["mentions"].as_array().expect("mentions").len(), 1);
    assert_eq!(id_of(&posted["mentions"][0]["id"]), scene.alice.id);
    assert_eq!(posted["mention_roles"], json!([role["id"]]));
}

#[tokio::test]
async fn what_the_server_decides_about_a_file_is_never_told_to_the_application() {
    let mut scene = Scene::installed("marques").await;
    for reader in [&scene.alice, &scene.bob] {
        scene
            .server
            .made(
                Method::PATCH,
                "/users/@me/safety",
                reader,
                json!({ "age_confirmed": true }),
            )
            .await;
    }
    let mut told = Vec::new();
    for (name, rule) in [
        ("ordinaire", json!({})),
        ("adulte", json!({ "nsfw": true })),
        ("masque", json!({ "default_spoiler": true })),
        ("marque", json!({})),
    ] {
        let room = scene
            .server
            .made(
                Method::POST,
                &format!("/guilds/{}/channels", scene.guild),
                &scene.alice,
                json!({ "name": name, "kind": "text" }),
            )
            .await;
        let room = id_of(&room["id"]);
        if rule != json!({}) {
            scene
                .server
                .made(
                    Method::PATCH,
                    &format!("/channels/{room}"),
                    &scene.alice,
                    rule,
                )
                .await;
        }
        let received = scene.launched_in(room, json!([])).await;
        let card = |content: &str| {
            json!({ "content": content, "components": [{ "components": [
                { "type": "button", "style": "primary", "label": "Suite", "custom_id": "suite" }
            ] }] })
        };
        let answer = json!({ "type": "channel_message", "data": card("une fiche") });
        let (status, first) = scene.server.upload(&received, "callback", answer).await;
        assert_eq!(status, StatusCode::OK, "{first}");
        let (status, next) = scene
            .server
            .upload(&received, "followups", json!({ "content": "la suite" }))
            .await;
        assert_eq!(status, StatusCode::OK, "{next}");
        let message = id_of(&first["id"]);
        if name == "marque" {
            scene
                .server
                .made(
                    Method::PUT,
                    &format!("/channels/{room}/messages/{message}/sensitive"),
                    &scene.alice,
                    json!({ "sensitive": true }),
                )
                .await;
        }
        let (status, edited) = scene
            .server
            .token_route(
                Method::PATCH,
                &received,
                "messages/@original",
                Some(card("une fiche relue")),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{edited}");
        let (status, pressed) = scene
            .server
            .send(
                Method::POST,
                "/interactions",
                &scene.bob,
                json!({ "type": "component", "channel_id": room, "message_id": message,
                        "custom_id": "suite", "values": [] }),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{pressed}");
        let click = event(&mut scene.socket, "INTERACTION_CREATE", |data| {
            data["id"] == pressed["id"]
        })
        .await;
        let (status, updated) = scene
            .server
            .token_route(
                Method::POST,
                &click,
                "callback",
                Some(json!({ "type": "update_message", "data": card("une fiche finie") })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{updated}");
        let mut files = Vec::new();
        for answer in [&first, &next, &edited, &click["message"], &updated] {
            let mut file = answer["attachments"][0].clone();
            for own in ["id", "message_id"] {
                assert!(file[own].is_string(), "{answer}");
                file[own] = json!(null);
            }
            files.push(file);
        }
        told.push((name, files));
        let shown = scene.server.history(&scene.bob, room).await;
        let shown = shown
            .iter()
            .find(|held| held["id"] == first["id"])
            .expect("the answer");
        let file = &shown["attachments"][0];
        assert_eq!(
            file["sensitive"] == true,
            ["adulte", "marque"].contains(&name),
            "{name}: {shown}"
        );
        assert_eq!(file["spoiler"] == true, name == "masque", "{name}: {shown}");
    }
    let (_, ordinary) = told.remove(0);
    for (name, files) in told {
        assert_eq!(files, ordinary, "{name}");
    }
    let received = scene.launched().await;
    let file = json!({ "type": "file", "file": { "url": "attachment://note.txt" } });
    for hidden in [false, true] {
        let tree = json!([{ "type": "container", "spoiler": hidden, "components": [file] }]);
        let route = if hidden { "followups" } else { "callback" };
        let data = json!({ "flags": 1 << 15, "components": tree });
        let payload = if hidden {
            data
        } else {
            json!({ "type": "channel_message", "data": data })
        };
        let (status, sent) = scene.server.upload(&received, route, payload).await;
        assert_eq!(status, StatusCode::OK, "{sent}");
        assert_eq!(sent["attachments"][0]["spoiler"] == true, hidden, "{sent}");
    }
}

#[tokio::test]
async fn a_first_answer_or_a_form_on_its_way_dies_with_the_installation() {
    let mut scene = Scene::installed("premiere").await;
    let room = scene.room;
    let install = format!("/users/@me/applications/{}", scene.app.id);
    for back in [false, true] {
        let received = scene.launched().await;
        let late = held(
            &scene.server,
            "POST",
            &received,
            "callback",
            says("première réponse, trop tard"),
        )
        .await;
        assert_eq!(
            scene.server.drop_at(&install, &scene.bob).await,
            StatusCode::OK
        );
        if back {
            let (status, listed) = scene.server.install(&scene.bob, &scene.app).await;
            assert_eq!(status, StatusCode::OK, "{listed}");
        }
        let answer = late.finish().await;
        assert!(answer.contains(" 404 "), "{answer}");
        if !back {
            let (status, listed) = scene.server.install(&scene.bob, &scene.app).await;
            assert_eq!(status, StatusCode::OK, "{listed}");
        }
    }
    let received = scene.launched().await;
    let (status, form) = scene
        .server
        .callback(
            &received,
            json!({ "type": "modal", "data": { "custom_id": "fiche", "title": "Fiche",
                "components": [{ "custom_id": "texte", "label": "Texte" }] } }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{form}");
    let submit = json!({ "type": "modal_submit", "modal_id": form["id"],
        "values": [{ "custom_id": "texte", "value": "un mot privé" }] });
    assert_eq!(
        scene.server.drop_at(&install, &scene.bob).await,
        StatusCode::OK
    );
    for back in [false, true] {
        if back {
            let (status, listed) = scene.server.install(&scene.bob, &scene.app).await;
            assert_eq!(status, StatusCode::OK, "{listed}");
        }
        let (status, refused) = scene
            .server
            .send(Method::POST, "/interactions", &scene.bob, submit.clone())
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    }
    assert!(scene.server.history(&scene.carol, room).await.is_empty());

    let received = scene.launched().await;
    scene
        .server
        .made(
            Method::PUT,
            &format!("/applications/{}/commands", scene.app.id),
            &scene.app.robot,
            json!([]),
        )
        .await;
    let (status, receipt) = scene
        .server
        .callback(&received, says("commande retirée depuis"))
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "the answer the person asked for still arrives: {receipt}"
    );
    let (status, gone) = scene
        .server
        .run(&scene.bob, room, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{gone}");
}

#[tokio::test]
async fn a_group_that_changes_while_the_application_thinks_keeps_its_own_rules() {
    let mut scene = Scene::installed("groupe").await;
    let (alice, bob, carol, dev) = (
        scene.alice.clone(),
        scene.bob.clone(),
        scene.carol.clone(),
        scene.dev.clone(),
    );
    for friend in [&alice, &carol, &dev] {
        scene.server.befriend(&bob, friend).await;
    }
    let group = scene.server.direct(&bob, &[&alice, &carol]).await;
    let seat = |person: &Account| format!("/dms/{group}/recipients/{}", person.id);
    let thinks = json!({ "type": "deferred_channel_message" });
    let edit = |text: &str| Some(json!({ "content": text }));

    let received = scene.launched_in(group, json!([])).await;
    let (status, placeholder) = scene.server.callback(&received, thinks.clone()).await;
    assert_eq!(status, StatusCode::OK, "{placeholder}");
    let mut left = scene.server.connect(&carol).await;
    let mut arrived = scene.server.connect(&dev).await;
    scene
        .server
        .made(Method::PUT, &seat(&dev), &bob, json!({}))
        .await;
    assert_eq!(
        scene.server.drop_at(&seat(&carol), &bob).await,
        StatusCode::OK
    );
    let (status, answered) = scene
        .server
        .token_route(
            Method::PATCH,
            &received,
            "messages/@original",
            edit("réponse du groupe"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    let told = event(&mut arrived, "DM_MESSAGE_UPDATE", |data| {
        data["id"] == placeholder["id"]
    })
    .await;
    assert_eq!(told["content"], "réponse du groupe");
    let elsewhere = scene.server.direct(&bob, &[&carol]).await;
    scene
        .server
        .made(
            Method::POST,
            &format!("/dms/{elsewhere}/messages"),
            &bob,
            json!({ "content": "à part" }),
        )
        .await;
    let (seen, _) = seen_until(&mut left, "DM_MESSAGE_CREATE", |data| {
        data["message"]["content"] == "à part"
    })
    .await;
    assert!(
        !seen.iter().any(|name| name.starts_with("DM_MESSAGE")),
        "{seen:?}"
    );

    let received = scene.launched_in(group, json!([])).await;
    let (status, placeholder) = scene.server.callback(&received, thinks.clone()).await;
    assert_eq!(status, StatusCode::OK, "{placeholder}");
    for (one, other) in [(&alice, &bob), (&bob, &dev)] {
        scene
            .server
            .made(
                Method::PUT,
                &format!("/friends/{}/block", other.id),
                one,
                json!({}),
            )
            .await;
    }
    let (status, answered) = scene
        .server
        .token_route(
            Method::PATCH,
            &received,
            "messages/@original",
            edit("malgré les blocages, comme un message de Bob"),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{answered}");
    let kept = scene
        .server
        .read(&format!("/dms/{group}/messages?limit=50"), &alice)
        .await;
    let answer = kept
        .as_array()
        .expect("messages")
        .iter()
        .find(|message| message["id"] == placeholder["id"])
        .expect("the answer")
        .clone();
    assert_eq!(answer["app"]["interaction"]["personal"], true);
    assert_eq!(id_of(&answer["app"]["interaction"]["user_id"]), bob.id);

    let answered = scene.launched_in(group, json!([])).await;
    let (status, placeholder) = scene.server.callback(&answered, thinks).await;
    assert_eq!(status, StatusCode::OK, "{placeholder}");
    let waiting = scene.launched_in(group, json!([])).await;
    assert_eq!(
        scene.server.drop_at(&seat(&bob), &bob).await,
        StatusCode::OK
    );
    let (status, dead) = scene
        .server
        .callback(&waiting, says("après le départ"))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{dead}");
    for (method, route, body) in [
        (Method::PATCH, "messages/@original", edit("après le départ")),
        (Method::POST, "followups", edit("après le départ")),
        (Method::DELETE, "messages/@original", None),
    ] {
        let (status, dead) = scene
            .server
            .token_route(method, &answered, route, body)
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{route}: {dead}");
    }
    let kept = scene
        .server
        .read(&format!("/dms/{group}/messages?limit=50"), &alice)
        .await;
    assert!(!kept.to_string().contains("après le départ"), "{kept}");
}

#[tokio::test]
async fn a_private_answer_says_it_comes_from_an_application_wherever_it_is_read() {
    let mut scene = Scene::installed("etiquette").await;
    let (alice, bob, carol) = (scene.alice.clone(), scene.bob.clone(), scene.carol.clone());
    for friend in [&alice, &carol] {
        scene.server.befriend(&bob, friend).await;
    }
    scene.server.befriend(&carol, &alice).await;
    let group = scene.server.direct(&bob, &[&alice, &carol]).await;
    let received = scene.launched_in(group, json!([])).await;
    let (status, receipt) = scene
        .server
        .callback(&received, says(&format!("jardinage pour <@{}>", carol.id)))
        .await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    let answer = id_of(&receipt["id"]);
    let (status, pinned) = scene
        .server
        .send(
            Method::PUT,
            &format!("/dms/{group}/pins/{answer}"),
            &carol,
            json!({}),
        )
        .await;
    assert!(status.is_success(), "{pinned}");
    let (status, saved) = scene
        .server
        .send(
            Method::POST,
            "/users/@me/bookmarks",
            &carol,
            json!({ "dm_id": group, "message_id": answer }),
        )
        .await;
    assert!(status.is_success(), "{saved}");
    for (path, list) in [
        (format!("/dms/{group}/messages"), ""),
        (format!("/dms/{group}/pins"), ""),
        (format!("/dms/search?q=jardinage&dm_id={group}"), "/hits"),
        ("/users/@me/bookmarks".to_string(), ""),
        ("/users/@me/mentions".to_string(), "/mentions"),
    ] {
        let read = scene.server.read(&path, &carol).await;
        let entries = read.pointer(list).and_then(Value::as_array).expect("list");
        let found = entries
            .iter()
            .map(|entry| entry.get("message").unwrap_or(entry))
            .find(|message| message["id"] == receipt["id"])
            .unwrap_or_else(|| panic!("{path}: {read}"));
        assert_eq!(found["app"]["interaction"]["personal"], true, "{path}");
        assert_eq!(id_of(&found["author_id"]), scene.app.robot.id, "{path}");
    }

    let direct = scene.server.direct(&carol, &[&alice]).await;
    let plain = scene
        .server
        .made(
            Method::POST,
            &format!("/dms/{group}/messages"),
            &carol,
            json!({ "content": "de ma main" }),
        )
        .await;
    for (source, robot) in [(answer, true), (id_of(&plain["id"]), false)] {
        scene
            .server
            .made(
                Method::POST,
                &format!("/dms/{group}/messages/{source}/forward"),
                &carol,
                json!({ "dm_id": direct }),
            )
            .await;
        let read = scene
            .server
            .read(&format!("/dms/{direct}/messages"), &alice)
            .await;
        let relayed = read
            .as_array()
            .expect("messages")
            .iter()
            .find(|message| message["forwarded"]["message_id"] == json!(source))
            .unwrap_or_else(|| panic!("{read}"));
        assert_eq!(
            relayed["forwarded"]["author_bot"] == true,
            robot,
            "{relayed}"
        );
    }
}

#[tokio::test]
async fn an_answer_still_on_its_way_never_arrives_after_the_uninstall() {
    let mut scene = Scene::installed("lente").await;
    let room = scene.room;
    let install = format!("/users/@me/applications/{}", scene.app.id);
    for (method, route) in [("POST", "followups"), ("PATCH", "messages/@original")] {
        for back in [false, true] {
            let received = scene.launched().await;
            let (status, receipt) = scene.server.callback(&received, says("réponse")).await;
            assert_eq!(status, StatusCode::OK, "{receipt}");
            let body = json!({ "content": "arrivée trop tard" });
            let late = held(&scene.server, method, &received, route, body).await;
            assert_eq!(
                scene.server.drop_at(&install, &scene.bob).await,
                StatusCode::OK
            );
            if back {
                let (status, listed) = scene.server.install(&scene.bob, &scene.app).await;
                assert_eq!(status, StatusCode::OK, "{listed}");
            }
            let answer = late.finish().await;
            assert!(answer.contains(" 404 "), "{route}: {answer}");
            if !back {
                let (status, listed) = scene.server.install(&scene.bob, &scene.app).await;
                assert_eq!(status, StatusCode::OK, "{listed}");
            }
        }
    }
    let written = scene.server.history(&scene.carol, room).await;
    assert_eq!(written.len(), 4);
    assert!(written
        .iter()
        .all(|message| message["content"] == "réponse"));
}

#[tokio::test]
async fn the_token_answers_five_times_and_dies_with_the_place_of_the_person() {
    let mut scene = Scene::installed("jeton").await;
    let (room, guild) = (scene.room, scene.guild);
    let received = scene.launched().await;
    let (status, _) = scene
        .server
        .callback(&received, says("première réponse"))
        .await;
    assert_eq!(status, StatusCode::OK);
    let more = |content: &str| Some(json!({ "content": content, "ephemeral": true }));
    for index in 0..5 {
        let (status, sent) = scene
            .server
            .token_route(
                Method::POST,
                &received,
                "followups",
                more(&format!("suite {index}")),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{sent}");
    }
    let (status, sixth) = scene
        .server
        .token_route(Method::POST, &received, "followups", more("de trop"))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{sixth}");
    assert_eq!(sixth["code"], FOLLOWUP_LIMIT);

    let before = scene.launched().await;
    scene
        .server
        .deny(&scene.alice, room, guild, Permissions::VIEW_CHANNEL)
        .await;
    let (status, dead) = scene.server.callback(&before, says("salon perdu")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{dead}");
    scene
        .server
        .deny(&scene.alice, room, guild, Permissions::empty())
        .await;
    let (status, dead) = scene.server.callback(&before, says("encore")).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a dead token stays dead: {dead}"
    );

    let before = scene.launched().await;
    let install = format!("/users/@me/applications/{}", scene.app.id);
    assert_eq!(
        scene.server.drop_at(&install, &scene.bob).await,
        StatusCode::OK
    );
    let (status, dead) = scene.server.callback(&before, says("désinstallée")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{dead}");
    let (status, refused) = scene
        .server
        .run(&scene.bob, room, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{refused}");
    let (status, _) = scene.server.install(&scene.bob, &scene.app).await;
    assert_eq!(status, StatusCode::OK);

    let before = scene.launched().await;
    assert_eq!(
        scene
            .server
            .drop_at(
                &format!("/guilds/{guild}/members/{}", scene.bob.id),
                &scene.alice
            )
            .await,
        StatusCode::OK
    );
    let (status, dead) = scene.server.callback(&before, says("exclue")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{dead}");
    assert_eq!(scene.server.history(&scene.carol, room).await.len(), 1);
}

#[tokio::test]
async fn the_command_of_the_server_wins_and_a_banned_robot_stays_out() {
    let mut scene = Scene::installed("serveur").await;
    let (room, guild) = (scene.room, scene.guild);
    scene
        .server
        .made(
            Method::POST,
            &format!("/applications/{}/install", scene.app.id),
            &scene.alice,
            json!({ "guild_id": guild, "permissions": 3 }),
        )
        .await;
    let commands = format!("/guilds/{guild}/commands");
    let offered = scene.server.read(&commands, &scene.bob).await;
    assert_eq!(offered.as_array().map(Vec::len), Some(3));
    assert!(offered
        .as_array()
        .expect("commands")
        .iter()
        .all(|command| command.get("personal").is_none()));
    let (status, accepted) = scene
        .server
        .run(&scene.bob, room, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
    assert!(accepted.get("personal").is_none());
    let received = event(&mut scene.socket, "INTERACTION_CREATE", |data| {
        data["id"] == accepted["id"]
    })
    .await;
    assert!(received.get("integration_type").is_none());

    let robot = scene.app.robot.id;
    scene
        .server
        .made(
            Method::PUT,
            &format!("/channels/{room}/overwrites/{robot}"),
            &scene.alice,
            json!({ "target_kind": "member", "allow": 0,
                    "deny": Permissions::VIEW_CHANNEL.bits() }),
        )
        .await;
    let (status, refused) = scene
        .server
        .run(&scene.bob, room, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
    scene
        .server
        .made(
            Method::PUT,
            &format!("/guilds/{guild}/bans/{robot}"),
            &scene.alice,
            json!({}),
        )
        .await;
    assert_eq!(
        scene.server.read(&commands, &scene.bob).await,
        json!([]),
        "a banned application is no longer offered here"
    );
    let (status, refused) = scene
        .server
        .run(&scene.bob, room, scene.note, json!([]))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{refused}");
}

#[tokio::test]
async fn a_site_installs_the_application_only_after_the_screen_that_says_so() {
    let scene = scene("site").await;
    let server = &scene.server;
    let request = json!({ "client_id": scene.app.id, "scope": "applications.commands" });
    let read = server
        .made(
            Method::POST,
            "/oauth2/authorize/preview",
            &scene.bob,
            request.clone(),
        )
        .await;
    assert_eq!(read["scopes"], json!(["applications.commands"]));
    assert_eq!(read["personal"]["account_id"], json!(scene.bob.id));
    assert!(read["personal"].get("installed").is_none());
    let mut decision = request.clone();
    decision["account_id"] = json!(scene.bob.id);
    decision["accepted"] = json!(true);
    let (status, blind) = server
        .send(
            Method::POST,
            "/oauth2/authorize",
            &scene.bob,
            decision.clone(),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{blind}");
    assert_eq!(blind["code"], SETTINGS_CHANGED);
    decision["shown"] =
        json!({ "name": read["name"], "icon_url": read["icon_url"], "verified": read["verified"] });
    let mut declined = decision.clone();
    declined["accepted"] = json!(false);
    server
        .made(Method::POST, "/oauth2/authorize", &scene.bob, declined)
        .await;
    assert_eq!(
        server.read("/users/@me/applications", &scene.bob).await,
        json!([])
    );
    let outcome = server
        .made(
            Method::POST,
            "/oauth2/authorize",
            &scene.bob,
            decision.clone(),
        )
        .await;
    assert_eq!(outcome["installed_for_you"], true);
    let listed = server.read("/users/@me/applications", &scene.bob).await;
    assert_eq!(listed[0]["application_id"], json!(scene.app.id));
    assert_eq!(
        server.read("/oauth2/authorizations", &scene.bob).await,
        json!([]),
        "installing an application lets no site read the account"
    );
    server
        .offer(&scene.dev, &scene.app, &["guild_install"])
        .await;
    assert_eq!(
        server.read("/users/@me/applications", &scene.bob).await,
        json!([])
    );
    let (status, closed) = server
        .send(
            Method::POST,
            "/oauth2/authorize/preview",
            &scene.bob,
            request,
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{closed}");
    assert_eq!(closed["code"], INSTALL_REFUSED);
}

#[tokio::test]
async fn an_account_that_becomes_protected_keeps_no_application_and_the_robot_reads_nothing_of_it()
{
    let mut scene = Scene::installed("protege").await;
    let mut bob = scene.server.connect(&scene.bob).await;
    let received = scene.launched().await;
    scene
        .server
        .made(
            Method::PATCH,
            "/users/@me/safety",
            &scene.bob,
            json!({ "protected": true }),
        )
        .await;
    event(&mut bob, "USER_APPLICATIONS_UPDATE", |_| true).await;
    assert_eq!(
        scene
            .server
            .read("/users/@me/applications", &scene.bob)
            .await,
        json!([])
    );
    let (status, dead) = scene.server.callback(&received, says("trop tard")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{dead}");
    let (status, unknown) = scene
        .server
        .raw(
            Method::POST,
            "/interactions/9/inconnu/callback",
            None,
            Some(says("jamais")),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(unknown, dead, "a dead token reads like one that never was");
}

#[tokio::test]
async fn a_robot_that_sleeps_is_said_to_be_offline() {
    let mut scene = Scene::installed("dort").await;
    scene.socket.close(None).await.expect("closing");
    let deadline = std::time::Instant::now() + FRAME_TIMEOUT;
    loop {
        let (status, answer) = scene
            .server
            .run(&scene.bob, scene.room, scene.note, json!([]))
            .await;
        if status == StatusCode::BAD_REQUEST {
            assert_eq!(answer["code"], APP_OFFLINE, "{answer}");
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the robot never went offline: {status} {answer}"
        );
        tokio::task::yield_now().await;
    }
}
