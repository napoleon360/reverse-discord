use crate::common::{self, connect_async, GatewaySocket};
use rcord_db::Db;
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_proto::Permissions;
use rcord_server::api::public_web::PublicWeb;
use rcord_server::config::Config;
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

const PASSWORD: &str = "j67a composants en couches";
const FRAME_TIMEOUT: Duration = Duration::from_secs(20);
const BOUNDARY: &str = "rcord-j67a-boundary";
const HOST: &str = "chat.example.test";
const V2: u64 = 1 << 15;
const MESSAGE_CONTENT: u64 = 1 << 12;
const INTENTS: u64 = (1 << 0) | (1 << 9);
const AUTOMOD_BLOCKED: i64 = 40034;
const EPHEMERAL_FILES: i64 = 40111;
const CONTROLS_RESERVED: i64 = 40199;
const LAYOUT_INVALID: i64 = 40200;
const MEDIA_REFUSED: i64 = 40201;
const LAYOUT_LOCKED: i64 = 40202;
const ROBOT_RIGHTS: Permissions = Permissions::VIEW_CHANNEL
    .union(Permissions::SEND_MESSAGES)
    .union(Permissions::ATTACH_FILES);

struct Account {
    authorization: String,
    token: String,
    id: Snowflake,
}

struct Server {
    http: String,
    gateway: String,
    client: Client,
    files: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.files);
    }
}

struct Scene {
    server: Server,
    alice: Account,
    bob: Account,
    robot: Account,
    app: Snowflake,
    guild: Snowflake,
    room: Snowflake,
}

struct File<'a> {
    name: &'a str,
    kind: &'a str,
    bytes: Vec<u8>,
}

fn id_of(value: &Value) -> Snowflake {
    value
        .as_str()
        .and_then(Snowflake::parse_decimal)
        .unwrap_or_else(|| panic!("identifier in {value}"))
}

fn picture(name: &str) -> File<'_> {
    let drawn = image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(8, 8, |x, y| {
        image::Rgb([(x * 30) as u8, (y * 30) as u8, 90])
    }));
    let mut cursor = std::io::Cursor::new(Vec::new());
    drawn
        .write_to(&mut cursor, image::ImageFormat::Png)
        .expect("png");
    File {
        name,
        kind: "image/png",
        bytes: cursor.into_inner(),
    }
}

fn note(name: &str) -> File<'_> {
    File {
        name,
        kind: "text/plain",
        bytes: b"bonjour".to_vec(),
    }
}

fn text(content: &str) -> Value {
    json!({ "type": "text_display", "content": content })
}

fn laid(components: Value) -> Value {
    json!({ "flags": V2, "components": components })
}

fn button(label: &str, custom_id: &str) -> Value {
    json!({ "type": "button", "style": "primary", "label": label, "custom_id": custom_id })
}

fn gallery(url: &str) -> Value {
    json!({ "type": "media_gallery", "items": [{ "media": { "url": url }, "description": "Un chat roux" }] })
}

fn section(content: &str, accessory: Value) -> Value {
    json!({ "type": "section", "components": [text(content)], "accessory": accessory })
}

async fn spawn_server(label: &str) -> Server {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or_default();
    let files = std::env::temp_dir().join(format!(
        "rcord-e2e-j67a-{label}-{}-{stamp}",
        std::process::id()
    ));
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
    let mut state = AppState::new(db, config);
    state.public_web = Arc::new(PublicWeb::new(true, None, HOST));
    *state.ids.lock().await = SnowflakeGenerator::new(common::next_worker());
    let app = rcord_server::app::router(state);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("ephemeral port");
    let addr = listener.local_addr().expect("local address");
    tokio::spawn(async move {
        let service = app.into_make_service_with_connect_info::<SocketAddr>();
        let _ = axum::serve(listener, service).await;
    });
    Server {
        http: format!("http://{addr}"),
        gateway: format!("ws://{addr}/gateway"),
        client: Client::new(),
        files,
    }
}

impl Server {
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
        answered(request).await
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
        let (status, read) = self.raw(Method::GET, path, Some(account), None).await;
        assert_eq!(status, StatusCode::OK, "GET {path}: {read}");
        read
    }

    async fn upload(
        &self,
        method: Method,
        path: &str,
        account: Option<&Account>,
        payload: Value,
        files: &[File<'_>],
    ) -> (StatusCode, Value) {
        let mut body = format!(
            "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"payload_json\"\r\nContent-Type: application/json\r\n\r\n{payload}\r\n"
        )
        .into_bytes();
        for (index, file) in files.iter().enumerate() {
            body.extend_from_slice(
                format!(
                    "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"files[{index}]\"; filename=\"{}\"\r\nContent-Type: {}\r\n\r\n",
                    file.name, file.kind
                )
                .as_bytes(),
            );
            body.extend_from_slice(&file.bytes);
            body.extend_from_slice(b"\r\n");
        }
        body.extend_from_slice(format!("--{BOUNDARY}--\r\n").as_bytes());
        let mut request = self
            .client
            .request(method, format!("{}/api/v1{path}", self.http))
            .header(
                "Content-Type",
                format!("multipart/form-data; boundary={BOUNDARY}"),
            )
            .body(body);
        if let Some(account) = account {
            request = request.header("Authorization", &account.authorization);
        }
        answered(request).await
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
        }
    }

    async fn connect(&self, account: &Account, intents: u64) -> GatewaySocket {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway");
        let mut identify = json!({ "token": account.token });
        if account.authorization.starts_with("Bot ") {
            identify["intents"] = json!(intents);
        }
        let frame = json!({ "op": 2, "d": identify });
        socket
            .send(Message::Text(frame.to_string().into()))
            .await
            .expect("identify");
        event(&mut socket, "READY", |_| true).await;
        socket
    }

    async fn application(&self, owner: &Account, name: &str) -> (Snowflake, Account) {
        let created = self
            .made(
                Method::POST,
                "/applications",
                owner,
                json!({ "name": name, "description": "Mises en page" }),
            )
            .await;
        let token = created["token"].as_str().expect("bot token");
        (
            id_of(&created["application"]["id"]),
            Account {
                authorization: format!("Bot {token}"),
                token: format!("Bot {token}"),
                id: id_of(&created["application"]["bot"]["id"]),
            },
        )
    }
}

async fn answered(request: reqwest::RequestBuilder) -> (StatusCode, Value) {
    let response = request.send().await.expect("api request");
    let status = response.status();
    let text = response.text().await.expect("api body");
    let value = serde_json::from_str(&text).unwrap_or(Value::String(text));
    (status, value)
}

async fn event(socket: &mut GatewaySocket, name: &str, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let message = tokio::time::timeout(FRAME_TIMEOUT, socket.next())
            .await
            .expect("gateway activity before timeout")
            .and_then(Result::ok)
            .expect("gateway still open");
        let Message::Text(text) = message else {
            continue;
        };
        let frame: Value = serde_json::from_str(&text).expect("gateway json");
        if frame["op"] == 0 && frame["t"] == name && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn scene(label: &str) -> Scene {
    let server = spawn_server(label).await;
    let alice = server.register(&format!("alice_{label}")).await;
    let bob = server.register(&format!("bob_{label}")).await;
    let (app, robot) = server.application(&alice, &format!("Carte {label}")).await;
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
    server
        .made(Method::POST, &format!("/invites/{code}"), &bob, json!({}))
        .await;
    server
        .made(
            Method::POST,
            &format!("/applications/{app}/install"),
            &alice,
            json!({ "guild_id": guild, "permissions": ROBOT_RIGHTS.bits() }),
        )
        .await;
    server
        .made(
            Method::PUT,
            &format!("/applications/{app}/intents"),
            &alice,
            json!({ "intents": INTENTS | MESSAGE_CONTENT }),
        )
        .await;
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
    Scene {
        server,
        alice,
        bob,
        robot,
        app,
        guild,
        room,
    }
}

impl Scene {
    fn messages(&self) -> String {
        format!("/channels/{}/messages", self.room)
    }

    fn at(&self, message: &Value) -> String {
        format!("{}/{}", self.messages(), id_of(&message["id"]))
    }

    async fn post(&self, body: Value) -> (StatusCode, Value) {
        self.server
            .send(Method::POST, &self.messages(), &self.robot, body)
            .await
    }

    async fn posted(&self, components: Value) -> Value {
        let (status, posted) = self.post(laid(components)).await;
        assert_eq!(status, StatusCode::OK, "{posted}");
        posted
    }

    async fn with_files(&self, payload: Value, files: &[File<'_>]) -> (StatusCode, Value) {
        self.server
            .upload(
                Method::POST,
                &self.messages(),
                Some(&self.robot),
                payload,
                files,
            )
            .await
    }

    async fn rewrite(&self, message: &Value, body: Value) -> (StatusCode, Value) {
        self.server
            .send(Method::PATCH, &self.at(message), &self.robot, body)
            .await
    }

    async fn history(&self, reader: &Account) -> Vec<Value> {
        self.server
            .read(&format!("{}?limit=50", self.messages()), reader)
            .await
            .as_array()
            .expect("history")
            .clone()
    }

    async fn stored(&self, message: &Value) -> Value {
        self.history(&self.bob)
            .await
            .into_iter()
            .find(|held| held["id"] == message["id"])
            .expect("a stored message")
    }

    async fn found(&self, word: &str) -> usize {
        let results = self
            .server
            .read(
                &format!("/guilds/{}/search?q={word}", self.guild),
                &self.bob,
            )
            .await;
        results["total"].as_u64().expect("total") as usize
    }

    async fn forbid(&self, word: &str) {
        self.server
            .made(
                Method::POST,
                &format!("/guilds/{}/automod/rules", self.guild),
                &self.alice,
                json!({
                    "name": "Mot interdit", "trigger_type": "keyword",
                    "trigger_metadata": { "keywords": [word] },
                    "actions": [{ "type": "block_message" }]
                }),
            )
            .await;
    }

    async fn commands(&self, kinds: &[&str]) -> (Snowflake, Snowflake) {
        self.server
            .made(
                Method::PATCH,
                &format!("/applications/{}", self.app),
                &self.alice,
                json!({ "integration_types": kinds }),
            )
            .await;
        let commands = self
            .server
            .made(
                Method::PUT,
                &format!("/applications/{}/commands", self.app),
                &self.robot,
                json!([
                    { "name": "carte", "description": "Une carte",
                      "contexts": ["guild", "private_channel"] },
                    { "name": "Traduire", "type": 3, "contexts": ["guild"] }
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
        (named("carte"), named("Traduire"))
    }

    async fn asks(&self, person: &Account, socket: &mut GatewaySocket, request: Value) -> Value {
        let (status, accepted) = self
            .server
            .send(Method::POST, "/interactions", person, request)
            .await;
        assert_eq!(status, StatusCode::ACCEPTED, "{accepted}");
        event(socket, "INTERACTION_CREATE", |data| {
            data["id"] == accepted["id"]
        })
        .await
    }

    async fn runs(
        &self,
        person: &Account,
        socket: &mut GatewaySocket,
        command: Snowflake,
    ) -> Value {
        let request = json!({ "type": "command", "channel_id": self.room,
                              "command_id": command, "options": [] });
        self.asks(person, socket, request).await
    }

    fn press(&self, message: &Value, custom_id: &str) -> Value {
        json!({ "type": "component", "channel_id": self.room, "message_id": message["id"],
                "custom_id": custom_id, "values": [] })
    }

    async fn installed_for_bob_alone(&self) {
        let preview = self
            .server
            .read(&format!("/applications/{}/install", self.app), &self.bob)
            .await;
        self.server
            .made(
                Method::POST,
                "/users/@me/applications",
                &self.bob,
                json!({
                    "application_id": self.app, "account_id": self.bob.id,
                    "shown": { "name": preview["name"], "icon_url": preview["icon_url"],
                               "verified": preview["personal"]["verified"] == true },
                }),
            )
            .await;
        let (status, removed) = self
            .server
            .raw(
                Method::DELETE,
                &format!("/guilds/{}/members/{}", self.guild, self.robot.id),
                Some(&self.alice),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{removed}");
    }

    async fn conversation(&self) -> Value {
        self.server
            .made(
                Method::POST,
                "/friends",
                &self.alice,
                json!({ "user_id": self.bob.id }),
            )
            .await;
        self.server
            .made(
                Method::PUT,
                &format!("/friends/{}", self.alice.id),
                &self.bob,
                json!({}),
            )
            .await;
        self.server
            .made(
                Method::POST,
                "/dms",
                &self.bob,
                json!({ "recipient_ids": [self.alice.id] }),
            )
            .await
    }

    async fn answer(&self, received: &Value, data: Value) -> (StatusCode, Value) {
        self.token(
            Method::POST,
            received,
            "callback",
            json!({ "type": "channel_message", "data": data }),
        )
        .await
    }

    async fn token(
        &self,
        method: Method,
        received: &Value,
        route: &str,
        body: Value,
    ) -> (StatusCode, Value) {
        let path = format!(
            "/interactions/{}/{}/{route}",
            received["id"].as_str().expect("interaction id"),
            received["token"].as_str().expect("interaction token"),
        );
        self.server.raw(method, &path, None, Some(body)).await
    }
}

fn private(mut body: Value) -> Value {
    body["ephemeral"] = json!(true);
    body
}

#[tokio::test]
async fn a_layout_is_posted_read_clicked_searched_edited_and_removed() {
    let scene = scene("parcours").await;
    let mut robot = scene
        .server
        .connect(&scene.robot, INTENTS | MESSAGE_CONTENT)
        .await;
    let mut bob = scene.server.connect(&scene.bob, 0).await;
    let tree = json!([{
        "type": "container", "accent_color": 0x5865F2, "components": [
            text("# Lanterne"),
            section("Version deux", button("Voir", "notes")),
            { "type": "separator", "divider": false, "spacing": "large" },
            { "type": "action_row", "components": [button("Suite", "suite")] }
        ]
    }]);
    let posted = scene.posted(tree.clone()).await;
    assert_eq!(posted["flags"], V2);
    assert_eq!(posted["app"]["layout"], tree);
    assert_eq!(posted["content"], "# Lanterne\nVersion deux");
    assert!(posted["app"].get("components").is_none());
    let live = event(&mut bob, "MESSAGE_CREATE", |data| {
        data["id"] == posted["id"]
    })
    .await;
    assert_eq!(live["flags"], V2);
    assert_eq!(live["app"]["layout"], tree);
    assert_eq!(scene.stored(&posted).await["app"]["layout"], tree);

    let pressed = scene
        .asks(&scene.bob, &mut robot, scene.press(&posted, "notes"))
        .await;
    assert_eq!(pressed["data"]["component_type"], "button");
    assert_eq!(pressed["message"]["app"]["layout"], tree);
    let (status, updated) = scene
        .token(
            Method::POST,
            &pressed,
            "callback",
            json!({ "type": "update_message", "data": laid(json!([text("Lanterne éteinte")])) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{updated}");
    let changed = event(&mut bob, "MESSAGE_UPDATE", |data| {
        data["id"] == posted["id"]
    })
    .await;
    assert_eq!(changed["flags"], V2);
    assert_eq!(changed["app"]["layout"], json!([text("Lanterne éteinte")]));
    let (status, gone) = scene
        .server
        .send(
            Method::POST,
            "/interactions",
            &scene.bob,
            scene.press(&posted, "notes"),
        )
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{gone}");

    assert_eq!(scene.found("lanterne").await, 1);
    let (status, edited) = scene
        .rewrite(&posted, json!({ "components": [text("Boussole")] }))
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(
        (&edited["flags"], &edited["edited"]),
        (&json!(V2), &json!(true))
    );
    assert_eq!(scene.found("lanterne").await, 0);
    assert_eq!(scene.found("boussole").await, 1);
    let (status, _) = scene
        .server
        .raw(Method::DELETE, &scene.at(&posted), Some(&scene.robot), None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(scene.found("boussole").await, 0);
}

#[tokio::test]
async fn an_older_message_keeps_exactly_its_shape() {
    let scene = scene("ancien").await;
    let (status, posted) = scene
        .post(json!({
            "content": "Choix",
            "embeds": [{ "title": "Carte" }],
            "components": [{ "components": [button("Oui", "oui")] }]
        }))
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let stored = scene.stored(&posted).await;
    for message in [&posted, &stored] {
        assert!(message.get("flags").is_none(), "{message}");
        assert!(message["app"].get("layout").is_none(), "{message}");
        assert_eq!(
            message["app"]["components"],
            json!([{ "components": [button("Oui", "oui")] }])
        );
    }
    let (status, plain) = scene.post(json!({ "content": "a", "flags": 4096 })).await;
    assert_eq!(status, StatusCode::OK, "{plain}");
    assert!(plain.get("flags").is_none());
    let (status, laid_out) = scene
        .rewrite(&posted, laid(json!([text("Nouvelle page")])))
        .await;
    assert_eq!(status, StatusCode::OK, "{laid_out}");
    assert_eq!(laid_out["content"], "Nouvelle page");
    assert!(laid_out["app"].get("embeds").is_none());
    assert!(laid_out["app"].get("components").is_none());
}

#[tokio::test]
async fn a_layout_that_breaks_a_rule_is_refused_whole() {
    let scene = scene("refus").await;
    let many: Vec<Value> = (0..41).map(|_| json!({ "type": "separator" })).collect();
    let row = json!({ "type": "action_row", "components": [button("a", "a")] });
    let mut with_content = laid(json!([text("a")]));
    with_content["content"] = json!("b");
    let mut with_embed = laid(json!([text("a")]));
    with_embed["embeds"] = json!([{ "title": "b" }]);
    let mut with_flags = laid(json!([text("a")]));
    with_flags["flags"] = json!(32_768 | 64);
    let mut with_poll = laid(json!([text("a")]));
    with_poll["poll"] = json!({ "question": "Quand ?", "answers": ["a", "b"] });
    let refused = [
        (with_content, LAYOUT_INVALID),
        (with_embed, LAYOUT_INVALID),
        (with_poll, LAYOUT_INVALID),
        (with_flags, LAYOUT_INVALID),
        (laid(json!([])), LAYOUT_INVALID),
        (laid(json!(many)), LAYOUT_INVALID),
        (
            laid(json!([{ "type": "container", "components": [
                { "type": "container", "components": [row] }] }])),
            LAYOUT_INVALID,
        ),
        (
            laid(json!([row, section("b", button("b", "a"))])),
            LAYOUT_INVALID,
        ),
        (
            laid(json!([text(&"a".repeat(2_001)), text(&"b".repeat(2_000))])),
            LAYOUT_INVALID,
        ),
        (laid(json!([{ "type": "carrousel" }])), LAYOUT_INVALID),
        (
            laid(json!([gallery("https://pisteur.example/pixel.png")])),
            MEDIA_REFUSED,
        ),
        (
            laid(json!([gallery("//pisteur.example/pixel.png")])),
            MEDIA_REFUSED,
        ),
        (
            laid(json!([gallery("/api/v1/attachments/12?sig=a")])),
            MEDIA_REFUSED,
        ),
        (
            laid(json!([gallery("attachment://absent.png")])),
            MEDIA_REFUSED,
        ),
        (
            laid(json!([{ "type": "file", "file": { "url": "https://pisteur.example/a.zip" } }])),
            LAYOUT_INVALID,
        ),
    ];
    for (body, code) in refused {
        let (status, refusal) = scene.post(body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}: {refusal}");
        assert_eq!(refusal["code"], code, "{body}: {refusal}");
    }
    let (status, unflagged) = scene
        .post(json!({ "content": "a", "components": [text("b")] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{unflagged}");
    assert!(unflagged.to_string().contains("32768"), "{unflagged}");
    let (status, person) = scene
        .server
        .send(
            Method::POST,
            &scene.messages(),
            &scene.bob,
            laid(json!([text("a")])),
        )
        .await;
    assert!(status.is_client_error(), "{person}");
    assert!(scene.history(&scene.bob).await.is_empty());
}

#[tokio::test]
async fn a_media_never_outlives_its_file_and_a_hidden_one_stays_hidden() {
    let scene = scene("fichiers").await;
    let tree = json!([
        gallery("attachment://chat.png"),
        { "type": "container", "spoiler": true, "components": [
            { "type": "file", "file": { "url": "attachment://fin.txt" } }
        ] }
    ]);
    let (status, posted) = scene
        .with_files(laid(tree.clone()), &[picture("chat.png"), note("fin.txt")])
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert_eq!(posted["app"]["layout"], tree);
    let files = posted["attachments"].as_array().expect("files").clone();
    let held = |name: &str| {
        files
            .iter()
            .find(|file| file["filename"] == name)
            .cloned()
            .expect("file")
    };
    assert!(held("chat.png").get("spoiler").is_none());
    assert_eq!(held("fin.txt")["spoiler"], true);
    assert!(posted["content"]
        .as_str()
        .is_some_and(|content| content.contains("Un chat roux")));

    let (status, dead) = scene
        .rewrite(
            &posted,
            json!({ "attachments": [{ "id": held("fin.txt")["id"] }] }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{dead}");
    assert_eq!(dead["code"], MEDIA_REFUSED);
    assert_eq!(
        scene.stored(&posted).await["attachments"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );

    let (status, shown) = scene
        .rewrite(
            &posted,
            laid(json!([
                gallery("attachment://chat.png"),
                { "type": "file", "file": { "url": "attachment://fin.txt" } }
            ])),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{shown}");
    assert!(shown["attachments"].as_array().is_some_and(
        |files| files.len() == 2 && files.iter().all(|file| file.get("spoiler").is_none())
    ));

    let mut replaced = laid(json!([gallery("attachment://chien.png")]));
    replaced["attachments"] = json!([{ "id": 0 }]);
    let (status, edited) = scene
        .server
        .upload(
            Method::PATCH,
            &scene.at(&posted),
            Some(&scene.robot),
            replaced,
            &[picture("chien.png")],
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{edited}");
    assert_eq!(edited["attachments"].as_array().map(Vec::len), Some(1));
    assert_eq!(edited["attachments"][0]["filename"], "chien.png");

    let (status, locked) = scene
        .rewrite(&posted, json!({ "content": "du texte" }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{locked}");
    assert_eq!(locked["code"], LAYOUT_LOCKED);
    let (status, locked) = scene
        .rewrite(&posted, json!({ "embeds": [{ "title": "carte" }] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{locked}");
    assert_eq!(locked["code"], LAYOUT_LOCKED);

    let thumbnail = json!({ "type": "thumbnail", "media": { "url": "attachment://note.txt" } });
    let (status, wrong) = scene
        .with_files(
            laid(json!([section("Une image", thumbnail)])),
            &[note("note.txt")],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{wrong}");
    assert_eq!(wrong["code"], MEDIA_REFUSED);
}

#[tokio::test]
async fn a_mention_is_read_block_by_block_and_only_by_its_identifier() {
    let scene = scene("mention").await;
    let called = format!("<@{}>", scene.bob.id);
    let posted = scene
        .posted(json!([
            text("```avant"),
            text(&called),
            text("@alice_mention"),
            text("```")
        ]))
        .await;
    assert_eq!(posted["mentions"].as_array().map(Vec::len), Some(1));
    assert_eq!(posted["mentions"][0]["id"], json!(scene.bob.id));
    assert_eq!(posted["app"]["layout"][2]["content"], "@alice_mention");
    let quiet = scene.posted(json!([text(&format!("`{called}`"))])).await;
    assert_eq!(quiet["mentions"], json!([]));
}

#[tokio::test]
async fn two_edits_at_once_never_mix() {
    let scene = scene("ensemble").await;
    let posted = scene.posted(json!([text("depart")])).await;
    let words = ["rouge", "verte", "bleue", "jaune"];
    let edits = words.map(|word| {
        scene.rewrite(
            &posted,
            json!({ "components": [text(word), section(word, button(word, word))] }),
        )
    });
    let [first, second, third, fourth] = edits;
    let answers = tokio::join!(first, second, third, fourth);
    for (status, answer) in [answers.0, answers.1, answers.2, answers.3] {
        assert_eq!(status, StatusCode::OK, "{answer}");
    }
    let kept = scene.stored(&posted).await;
    let word = kept["app"]["layout"][0]["content"].as_str().expect("text");
    assert!(words.contains(&word), "{kept}");
    assert_eq!(kept["content"], format!("{word}\n{word}"));
    assert_eq!(
        kept["app"]["layout"][1]["accessory"]["custom_id"], word,
        "{kept}"
    );
    assert_eq!(scene.found(word).await, 1);
}

#[tokio::test]
async fn the_filters_read_every_word_of_a_layout() {
    let scene = scene("filtre").await;
    scene.forbid("interdit").await;
    let link = json!({ "type": "button", "style": "link", "label": "Lien",
                       "url": "https://example.org/interdit" });
    for tree in [
        json!([text("un mot interdit")]),
        json!([text("un mot inter"), text("dit")]),
        json!([
            text("un **inter**"),
            section("dit partout", button("a", "a"))
        ]),
        json!([section("a", button("interdit", "a"))]),
        json!([{ "type": "action_row", "components": [link] }]),
        json!([{ "type": "container", "spoiler": true, "components": [text("interdit")] }]),
    ] {
        let (status, blocked) = scene.post(laid(tree.clone())).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{tree}: {blocked}");
        assert_eq!(blocked["code"], AUTOMOD_BLOCKED);
    }
    let mut described = gallery("attachment://chat.png");
    described["items"][0]["description"] = json!("objet interdit");
    let (status, blocked) = scene
        .with_files(laid(json!([described])), &[picture("chat.png")])
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{blocked}");
    assert_eq!(blocked["code"], AUTOMOD_BLOCKED);
    let posted = scene.posted(json!([text("neutre")])).await;
    let (status, blocked) = scene
        .rewrite(&posted, json!({ "components": [text("interdit")] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{blocked}");
    assert_eq!(blocked["code"], AUTOMOD_BLOCKED);
    assert_eq!(scene.history(&scene.bob).await.len(), 1);
}

#[tokio::test]
async fn a_webhook_lays_out_its_message_without_files_nor_buttons_to_answer() {
    let scene = scene("webhook").await;
    let created = scene
        .server
        .made(
            Method::POST,
            &format!("/guilds/{}/webhooks", scene.guild),
            &scene.alice,
            json!({ "name": "Chaîne", "channel_id": scene.room }),
        )
        .await;
    let url = created["url"].as_str().expect("url");
    let path = url.trim_start_matches("/api/v1").to_string();
    let execute = |body: Value| scene.server.raw(Method::POST, &path, None, Some(body));
    let link = json!({ "type": "button", "style": "link", "label": "Voir",
                       "url": "https://example.org/build" });
    let (status, posted) = execute(laid(json!([section("Construction réussie", link)]))).await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert_eq!(posted["flags"], V2);
    assert_eq!(posted["content"], "Construction réussie");
    assert_eq!(posted["app"]["author_name"], "Chaîne");
    let (status, refused) = execute(laid(json!([section("a", button("a", "a"))]))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], LAYOUT_INVALID);
    let (status, refused) = execute(laid(json!([gallery("https://pisteur.example/a.png")]))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], MEDIA_REFUSED);
    let (status, foreign) = execute(json!({
        "content": "ancien outil", "components": [{ "type": 1, "components": [] }], "flags": 4
    }))
    .await;
    assert_eq!(status, StatusCode::OK, "{foreign}");
    assert!(foreign.get("flags").is_none(), "{foreign}");
    assert!(foreign["app"].get("components").is_none(), "{foreign}");
}

#[tokio::test]
async fn a_robot_without_the_content_right_receives_no_tree() {
    let scene = scene("discrete").await;
    let (other, reader) = scene
        .server
        .application(&scene.alice, "Lecteur discret")
        .await;
    scene
        .server
        .made(
            Method::POST,
            &format!("/applications/{other}/install"),
            &scene.alice,
            json!({ "guild_id": scene.guild, "permissions": ROBOT_RIGHTS.bits() }),
        )
        .await;
    let mut listening = scene.server.connect(&reader, INTENTS).await;
    let posted = scene
        .posted(json!([section("Secret du salon", button("Clé", "cle"))]))
        .await;
    let live = event(&mut listening, "MESSAGE_CREATE", |data| {
        data["id"] == posted["id"]
    })
    .await;
    let listed = scene.history(&reader).await;
    for seen in [&live, &listed[0]] {
        assert_eq!(seen["content"], "");
        assert!(seen["app"].get("layout").is_none(), "{seen}");
        assert!(!seen.to_string().contains("Secret"), "{seen}");
    }
}

#[tokio::test]
async fn a_personal_answer_follows_the_person_and_only_they_click() {
    let scene = scene("personne").await;
    let (card, translate) = scene.commands(&["guild_install", "user_install"]).await;
    scene
        .server
        .made(
            Method::POST,
            "/guilds",
            &scene.bob,
            json!({ "name": "Chez Bob" }),
        )
        .await;
    scene.installed_for_bob_alone().await;
    let mut robot = scene
        .server
        .connect(&scene.robot, INTENTS | MESSAGE_CONTENT)
        .await;
    let received = scene.runs(&scene.bob, &mut robot, card).await;
    assert_eq!(received["integration_type"], "user_install");
    let tree = json!([section("Bonjour @alice_personne", button("Suite", "suite"))]);
    let (status, receipt) = scene.answer(&received, laid(tree.clone())).await;
    assert_eq!(status, StatusCode::OK, "{receipt}");
    assert_eq!(receipt["flags"], V2);
    assert_eq!(receipt["app"]["layout"], tree);
    let stored = scene.stored(&receipt).await;
    assert_eq!(stored["app"]["layout"], tree);
    assert_eq!(stored["mentions"], json!([]));
    let (status, reserved) = scene
        .server
        .send(
            Method::POST,
            "/interactions",
            &scene.alice,
            scene.press(&receipt, "suite"),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{reserved}");
    assert_eq!(reserved["code"], CONTROLS_RESERVED);
    let pressed = scene
        .asks(&scene.bob, &mut robot, scene.press(&receipt, "suite"))
        .await;
    assert_eq!(pressed["message"]["app"]["layout"], tree);
    let (status, rewritten) = scene
        .token(
            Method::PATCH,
            &received,
            "messages/@original",
            json!({ "content": "du texte" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{rewritten}");
    assert_eq!(rewritten["code"], LAYOUT_LOCKED);

    let target = json!({ "type": "message_command", "channel_id": scene.room,
                         "command_id": translate, "target_id": receipt["id"] });
    let chosen = scene.asks(&scene.bob, &mut robot, target).await;
    let messages = &chosen["data"]["resolved"]["messages"];
    let sent = &messages[receipt["id"].as_str().expect("id")];
    assert_eq!(sent["content"], "Bonjour @alice_personne");
    assert!(sent.get("app").is_none(), "{sent}");
    assert!(sent.get("flags").is_none(), "{sent}");

    let opened = scene.conversation().await;
    let letters = format!("/dms/{}/messages", id_of(&opened["id"]));
    let request = json!({ "type": "command", "channel_id": opened["id"],
                          "command_id": card, "options": [] });
    let received = scene.asks(&scene.bob, &mut robot, request).await;
    let (status, sent) = scene
        .answer(&received, laid(json!([text("Boussole privée")])))
        .await;
    assert_eq!(status, StatusCode::OK, "{sent}");
    let read = scene.server.read(&letters, &scene.alice).await;
    assert_eq!(read[0]["flags"], V2);
    assert_eq!(read[0]["content"], "Boussole privée");
    let (status, moved) = scene
        .token(
            Method::PATCH,
            &received,
            "messages/@original",
            laid(json!([text("Lanterne privée")])),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{moved}");
    let read = scene.server.read(&letters, &scene.alice).await;
    assert_eq!(read[0]["app"]["layout"], json!([text("Lanterne privée")]));
    for (word, total) in [("boussole", 0), ("lanterne", 1)] {
        let hits = scene
            .server
            .read(&format!("/dms/search?q={word}"), &scene.alice)
            .await;
        assert_eq!(hits["total"], total, "{word}: {hits}");
    }

    let export = scene
        .server
        .read("/users/@me/export", &scene.bob)
        .await
        .to_string();
    for written in ["Bonjour @alice_personne", "Lanterne privée"] {
        assert!(export.contains(written), "{written} in {export}");
    }
}

#[tokio::test]
async fn an_answer_keeps_the_file_its_layout_still_cites() {
    let scene = scene("garde").await;
    let (card, _) = scene.commands(&["guild_install", "user_install"]).await;
    scene.installed_for_bob_alone().await;
    let mut robot = scene
        .server
        .connect(&scene.robot, INTENTS | MESSAGE_CONTENT)
        .await;
    let opened = scene.conversation().await;
    let rooms = [
        (
            json!(scene.room),
            format!("/channels/{}/messages", scene.room),
        ),
        (
            opened["id"].clone(),
            format!("/dms/{}/messages", id_of(&opened["id"])),
        ),
    ];
    for (place, path) in rooms {
        let request = json!({ "type": "command", "channel_id": place,
                              "command_id": card, "options": [] });
        let received = scene.asks(&scene.bob, &mut robot, request).await;
        let (status, sent) = scene
            .server
            .upload(
                Method::POST,
                &format!(
                    "/interactions/{}/{}/callback",
                    received["id"].as_str().expect("id"),
                    received["token"].as_str().expect("token")
                ),
                None,
                json!({ "type": "channel_message",
                        "data": laid(json!([text("Avant"), gallery("attachment://chat.png")])) }),
                &[picture("chat.png")],
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{path}: {sent}");
        let tree = json!([text("Après"), gallery("attachment://chat.png")]);
        let (status, moved) = scene
            .token(
                Method::PATCH,
                &received,
                "messages/@original",
                laid(tree.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{path}: {moved}");
        let (status, absent) = scene
            .token(
                Method::PATCH,
                &received,
                "messages/@original",
                laid(json!([gallery("attachment://chien.png")])),
            )
            .await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}: {absent}");
        assert_eq!(absent["code"], MEDIA_REFUSED);
        let read = scene.server.read(&path, &scene.alice).await;
        assert_eq!(read[0]["app"]["layout"], tree, "{path}");
        assert_eq!(read[0]["attachments"][0]["filename"], "chat.png", "{path}");
    }
}

#[tokio::test]
async fn a_private_layout_stays_private_and_carries_no_file() {
    let scene = scene("prive").await;
    let (card, _) = scene.commands(&["guild_install", "user_install"]).await;
    let mut robot = scene
        .server
        .connect(&scene.robot, INTENTS | MESSAGE_CONTENT)
        .await;
    let mut bob = scene.server.connect(&scene.bob, 0).await;
    let received = scene.runs(&scene.bob, &mut robot, card).await;
    let (status, refused) = scene
        .server
        .upload(
            Method::POST,
            &format!(
                "/interactions/{}/{}/callback",
                received["id"].as_str().expect("id"),
                received["token"].as_str().expect("token")
            ),
            None,
            json!({ "type": "channel_message",
                    "data": private(laid(json!([gallery("attachment://chat.png")]))) }),
            &[picture("chat.png")],
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], EPHEMERAL_FILES);
    let received = scene.runs(&scene.bob, &mut robot, card).await;
    let tree = json!([section("Pour vous seul", button("Suite", "suite"))]);
    let (status, answer) = scene.answer(&received, private(laid(tree.clone()))).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let shown = event(&mut bob, "MESSAGE_CREATE", |data| {
        data["app"]["ephemeral"] == true
    })
    .await;
    assert_eq!(
        (&shown["flags"], &shown["app"]["layout"]),
        (&json!(V2), &tree)
    );
    assert_eq!(shown["content"], "Pour vous seul");
    assert!(scene.history(&scene.bob).await.is_empty());
    let pressed = scene
        .asks(&scene.bob, &mut robot, scene.press(&shown, "suite"))
        .await;
    let (status, locked) = scene
        .token(
            Method::POST,
            &pressed,
            "callback",
            json!({ "type": "update_message", "data": { "content": "du texte" } }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{locked}");
    assert_eq!(locked["code"], LAYOUT_LOCKED);
}

#[tokio::test]
async fn a_public_page_shows_nothing_of_a_layout() {
    let scene = scene("publique").await;
    let web = format!("/guilds/{}/public-web", scene.guild);
    let known = scene.server.read(&web, &scene.alice).await;
    scene
        .server
        .made(
            Method::PUT,
            &web,
            &scene.alice,
            json!({ "enabled": true, "updated_at": known["updated_at"] }),
        )
        .await;
    let known = scene.server.read(&web, &scene.alice).await;
    scene
        .server
        .made(
            Method::PUT,
            &format!("{web}/channels/{}", scene.room),
            &scene.alice,
            json!({ "open": true, "updated_at": known["updated_at"] }),
        )
        .await;
    scene
        .server
        .made(
            Method::POST,
            &scene.messages(),
            &scene.bob,
            json!({ "content": "phrase publique", "public_web": true }),
        )
        .await;
    let mut offered = laid(json!([
        section("page du robot", button("Suite", "identifiant-secret")),
        gallery("attachment://chat.png")
    ]));
    offered["public_web"] = json!(true);
    let (status, posted) = scene.with_files(offered, &[picture("chat.png")]).await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    let path = format!("/public/g/{}/c/{}", scene.guild, scene.room);
    let page = scene
        .server
        .client
        .get(format!("{}{path}", scene.server.http))
        .send()
        .await
        .expect("public page")
        .text()
        .await
        .expect("public body");
    assert!(page.contains("phrase publique"), "{page}");
    for hidden in ["page du robot", "identifiant-secret", "chat.png", "<button"] {
        assert!(!page.contains(hidden), "{hidden} in {page}");
    }
}
