use futures_util::future::join_all;
use futures_util::{SinkExt, StreamExt};
use p256::ecdsa::signature::Signer;
use p256::ecdsa::{Signature, SigningKey};
use rcord_db::Db;
use rcord_proto::e2ee::{decode_base64url, encode_base64url};
use rcord_proto::ids::{Snowflake, SnowflakeGenerator};
use rcord_server::config::{Config, DEFAULT_GATEWAY_EVENT_BUFFER, DEFAULT_GATEWAY_HEARTBEAT_MS};
use rcord_server::state::AppState;
use reqwest::{Client, Method, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{connect_async, MaybeTlsStream, WebSocketStream};

type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

const SECRET: &str = "0123456789abcdef0123456789abcdef";
const PASSWORD: &str = "j59b cliquet double et pre-cles";
const FRAME_TIMEOUT: Duration = Duration::from_secs(10);
const QUIET: Duration = Duration::from_millis(400);
const OP_DISPATCH: u64 = 0;
const OP_IDENTIFY: u64 = 2;
const OP_HELLO: u64 = 10;
const DEVICE_CODE: i64 = 40152;
const KEY_CODE: i64 = 40038;
const SUDO_CODE: i64 = 40058;

trait JsonId {
    fn snowflake(&self) -> Option<Snowflake>;
}

impl JsonId for Value {
    fn snowflake(&self) -> Option<Snowflake> {
        self.as_str().and_then(Snowflake::parse_decimal)
    }
}

#[derive(Clone)]
pub(crate) struct Account {
    pub(crate) token: String,
    pub(crate) id: Snowflake,
}

struct Server {
    http: String,
    gateway: String,
    client: Client,
    pool: SqlitePool,
    root: PathBuf,
}

pub(crate) struct Identity {
    pub(crate) dh: SigningKey,
    pub(crate) signing: SigningKey,
}

pub(crate) struct Device {
    pub(crate) id: String,
    jwk: Value,
}

fn scratch(label: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "rcord-e2e-j59b-{}-{label}-{}",
        std::process::id(),
        crate::common::next_worker()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("scratch folder");
    root
}

fn config_in(root: &Path) -> Config {
    Config {
        http_bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        database_url: format!(
            "sqlite://{}?mode=rwc",
            root.join("rcord.db").to_string_lossy().replace('\\', "/")
        ),
        attachment_dir: root.join("attachments"),
        data_dir: root.to_path_buf(),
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

async fn start(label: &str) -> Server {
    let root = scratch(label);
    let config = config_in(&root);
    let db = Db::connect(&config.database_url).await.expect("database");
    let pool = db.pool.clone();
    let state = AppState::new(db, config);
    crate::common::admit_guild_members(&state.db.pool).await;
    *state.ids.lock().await = SnowflakeGenerator::new(crate::common::next_worker());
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
        pool,
        root,
    }
}

impl Server {
    async fn finish(self) {
        self.pool.close().await;
        let _ = std::fs::remove_dir_all(&self.root);
    }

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
            request = request.header("Authorization", format!("Bearer {}", account.token));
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
        self.raw(Method::GET, path, Some(account), None).await
    }

    async fn post(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(Method::POST, path, Some(account), Some(body))
            .await
    }

    async fn put(&self, path: &str, account: &Account, body: Value) -> (StatusCode, Value) {
        self.raw(Method::PUT, path, Some(account), Some(body)).await
    }

    async fn delete(&self, path: &str, account: &Account) -> (StatusCode, Value) {
        self.raw(Method::DELETE, path, Some(account), None).await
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
            token: body["token"].as_str().expect("token").to_string(),
            id: body["user"]["id"].snowflake().expect("user id"),
        }
    }

    async fn share_guild(&self, owner: &Account, guests: &[&Account]) {
        let (status, guild) = self
            .post("/guilds", owner, json!({ "name": "Coffre" }))
            .await;
        assert_eq!(status, StatusCode::OK, "{guild}");
        let guild_id = guild["id"].snowflake().expect("guild id");
        let (status, invite) = self
            .post(&format!("/guilds/{guild_id}/invites"), owner, json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{invite}");
        let code = invite["code"].as_str().expect("invite code").to_string();
        for guest in guests {
            let (status, joined) = self
                .post(&format!("/invites/{code}"), guest, json!({}))
                .await;
            assert_eq!(status, StatusCode::OK, "{joined}");
        }
    }

    async fn publish_identity(&self, account: &Account, identity: &Identity) -> Value {
        let (status, key) = self
            .put(
                "/users/@me/e2ee-key",
                account,
                json!({ "public_key_jwk": jwk(&identity.dh), "signing_key_jwk": jwk(&identity.signing) }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{key}");
        key
    }

    async fn open_secret(&self, account: &Account, other: &Account) -> Snowflake {
        let (status, dm) = self
            .post(
                "/dms/secret",
                account,
                json!({ "recipient_id": other.id.to_string() }),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{dm}");
        dm["id"].snowflake().expect("dm id")
    }

    async fn list(&self, account: &Account, signed: Value) -> (StatusCode, Value) {
        self.put("/users/@me/e2ee-devices", account, signed).await
    }

    async fn prekeys(
        &self,
        account: &Account,
        device: &Device,
        body: Value,
    ) -> (StatusCode, Value) {
        self.put(
            &format!("/users/@me/e2ee-devices/{}/prekeys", device.id),
            account,
            body,
        )
        .await
    }

    async fn claim(
        &self,
        account: &Account,
        target: &Account,
        devices: &[&Device],
    ) -> (StatusCode, Value) {
        let ids: Vec<&str> = devices.iter().map(|device| device.id.as_str()).collect();
        self.post(
            &format!("/users/{}/e2ee-bundles", target.id),
            account,
            json!({ "device_ids": ids }),
        )
        .await
    }

    async fn count(&self, sql: &str) -> i64 {
        let (value,): (i64,) = sqlx::query_as(sql).fetch_one(&self.pool).await.expect(sql);
        value
    }

    async fn connect(&self, account: &Account) -> Socket {
        let (mut socket, _) = connect_async(&self.gateway).await.expect("gateway upgrade");
        assert_eq!(next_frame(&mut socket).await["op"], OP_HELLO);
        let identify = json!({ "op": OP_IDENTIFY, "d": { "token": account.token } });
        socket
            .send(Message::Text(identify.to_string().into()))
            .await
            .expect("identify");
        dispatch_where(&mut socket, "READY", |_| true).await;
        socket
    }
}

async fn next_frame(socket: &mut Socket) -> Value {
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

async fn dispatch_where(socket: &mut Socket, event: &str, check: impl Fn(&Value) -> bool) -> Value {
    loop {
        let frame = next_frame(socket).await;
        if frame["op"] == OP_DISPATCH && frame["t"] == event && check(&frame["d"]) {
            return frame["d"].clone();
        }
    }
}

async fn quiet(socket: &mut Socket, event: &str) -> bool {
    let deadline = tokio::time::Instant::now() + QUIET;
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        if remaining.is_zero() {
            return true;
        }
        match tokio::time::timeout(remaining, socket.next()).await {
            Err(_) => return true,
            Ok(Some(Ok(Message::Text(text)))) => {
                let frame: Value = serde_json::from_str(&text).expect("gateway json");
                if frame["t"] == event {
                    return false;
                }
            }
            Ok(Some(Ok(_))) => {}
            Ok(_) => return true,
        }
    }
}

fn key(seed: u8) -> SigningKey {
    SigningKey::from_slice(&[seed; 32]).expect("signing key")
}

fn point(key: &SigningKey) -> Vec<u8> {
    key.verifying_key().to_sec1_point(false).as_bytes().to_vec()
}

pub(crate) fn jwk(key: &SigningKey) -> Value {
    let point = point(key);
    json!({
        "kty": "EC",
        "crv": "P-256",
        "x": encode_base64url(&point[1..33]),
        "y": encode_base64url(&point[33..65]),
    })
}

fn key_id(key: &SigningKey) -> String {
    hex::encode(&Sha256::digest(point(key))[..8])
}

pub(crate) fn identity(seed: u8) -> Identity {
    Identity {
        dh: key(seed),
        signing: key(seed.wrapping_add(100)),
    }
}

pub(crate) fn device(seed: u8) -> Device {
    let source = key(seed);
    Device {
        id: key_id(&source),
        jwk: jwk(&source),
    }
}

fn payload(account: &Account, identity: &Identity, version: u64, devices: &[&Device]) -> Value {
    json!({
        "v": 3,
        "kind": "rcord-e2ee-devices",
        "user_id": account.id.to_string(),
        "version": version,
        "issued_at": 1_900_000_000 + version,
        "identity_key_id": key_id(&identity.dh),
        "signing_key_id": key_id(&identity.signing),
        "devices": devices
            .iter()
            .enumerate()
            .map(|(index, device)| json!({ "id": device.id, "key": device.jwk, "added_at": 1_900_000_000 + index as i64 }))
            .collect::<Vec<_>>(),
    })
}

fn signed_with(signer: &SigningKey, body: &Value) -> Value {
    let bytes = body.to_string().into_bytes();
    let signature: Signature = signer.sign(&bytes);
    json!({ "payload": encode_base64url(&bytes), "signature": encode_base64url(&signature.to_bytes()) })
}

pub(crate) fn signed_list(
    account: &Account,
    identity: &Identity,
    version: u64,
    devices: &[&Device],
) -> Value {
    signed_with(
        &identity.signing,
        &payload(account, identity, version, devices),
    )
}

pub(crate) fn signed_prekey(
    account: &Account,
    identity: &Identity,
    device: &Device,
    prekey_id: u32,
    seed: u8,
) -> Value {
    let prekey = key(seed);
    let mut statement = format!(
        "rcord-e2ee-spk-v3:{}:{}:{prekey_id}:",
        account.id, device.id
    )
    .into_bytes();
    statement.extend_from_slice(&point(&prekey));
    let signature: Signature = identity.signing.sign(&statement);
    json!({ "id": prekey_id, "public_key_jwk": jwk(&prekey), "signature": encode_base64url(&signature.to_bytes()) })
}

pub(crate) fn one_time(ids: std::ops::RangeInclusive<u32>) -> Vec<Value> {
    ids.map(
        |id| json!({ "id": id, "public_key_jwk": jwk(&key(200u8.wrapping_add((id % 50) as u8))) }),
    )
    .collect()
}

fn header(sender: &str, recipient: &str, prekey: bool) -> String {
    let mut bytes = vec![3u8, u8::from(prekey)];
    bytes.extend(hex::decode(sender).expect("sender"));
    bytes.extend(hex::decode(recipient).expect("recipient"));
    bytes.extend(point(&key(77)));
    bytes.extend(0u32.to_be_bytes());
    bytes.extend(0u32.to_be_bytes());
    if prekey {
        bytes.extend(point(&key(78)));
        bytes.extend(1u32.to_be_bytes());
        bytes.extend(0u32.to_be_bytes());
    }
    encode_base64url(&bytes)
}

pub(crate) fn sealed_v3(identity: &Identity, sender: &Device, recipients: &[&Device]) -> Value {
    json!({
        "ciphertext": encode_base64url(&[9u8; 64]),
        "nonce": encode_base64url(&[3u8; 12]),
        "sender_key_id": key_id(&identity.dh),
        "v": 3,
        "sender_device_id": sender.id,
        "keys": recipients
            .iter()
            .map(|device| json!({ "device_id": device.id, "header": header(&sender.id, &device.id, true), "key": encode_base64url(&[5u8; 48]) }))
            .collect::<Vec<_>>(),
    })
}

fn sealed_v2(identity: &Identity) -> Value {
    json!({
        "ciphertext": encode_base64url(&[9u8; 64]),
        "nonce": encode_base64url(&[3u8; 12]),
        "sender_key_id": key_id(&identity.dh),
    })
}

#[tokio::test]
async fn device_lists_are_signed_versioned_private_and_announced_to_secret_partners() {
    let server = start("lists").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    server.share_guild(&alice, &[&bob]).await;
    let alice_keys = identity(11);
    let bob_keys = identity(21);
    let published = server.publish_identity(&alice, &alice_keys).await;
    assert_eq!(published["signing_key_id"], key_id(&alice_keys.signing));
    assert_eq!(published["signing_key_jwk"], jwk(&alice_keys.signing));
    let (status, bob_dh) = server
        .put(
            "/users/@me/e2ee-key",
            &bob,
            json!({ "public_key_jwk": jwk(&bob_keys.dh) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{bob_dh}");
    assert!(bob_dh.get("signing_key_id").is_none(), "{bob_dh}");
    let (status, refused) = server
        .put(
            "/users/@me/e2ee-key",
            &bob,
            json!({ "public_key_jwk": jwk(&bob_keys.dh), "signing_key_jwk": jwk(&bob_keys.signing) }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "adding a signing key to a published identity needs sudo: {refused}"
    );
    assert_eq!(refused["code"], SUDO_CODE);
    let (status, sudo) = server
        .post("/auth/sudo", &bob, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::OK, "{sudo}");
    let bob_key = server.publish_identity(&bob, &bob_keys).await;
    assert_eq!(
        bob_key["key_id"],
        key_id(&bob_keys.dh),
        "the identity key is kept"
    );
    let (status, same_key) = server
        .put(
            "/users/@me/e2ee-key",
            &alice,
            json!({ "public_key_jwk": jwk(&alice_keys.dh), "signing_key_jwk": jwk(&alice_keys.dh) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{same_key}");
    let dm_id = server.open_secret(&alice, &bob).await;
    let mut bob_ws = server.connect(&bob).await;

    let (status, nothing) = server
        .get(&format!("/users/{}/e2ee-devices", alice.id), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{nothing}");
    assert!(nothing.is_null(), "{nothing}");
    let phone = device(31);
    let laptop = device(32);
    let forged_by = identity(99);
    let forged = signed_with(
        &forged_by.signing,
        &payload(&alice, &alice_keys, 1, &[&phone]),
    );
    let (status, refused) = server.list(&alice, forged).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(refused["code"], DEVICE_CODE, "a fake signature is refused");
    let mut tampered = signed_list(&alice, &alice_keys, 1, &[&phone]);
    let mut bytes =
        decode_base64url(tampered["payload"].as_str().expect("payload")).expect("bytes");
    let at = bytes.len() - 3;
    bytes[at] = b'9';
    tampered["payload"] = json!(encode_base64url(&bytes));
    let (status, refused) = server.list(&alice, tampered).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{refused}");
    assert_eq!(
        refused["code"], DEVICE_CODE,
        "an edited payload no longer verifies"
    );
    let mut foreign = payload(&alice, &alice_keys, 1, &[&phone]);
    foreign["identity_key_id"] = json!(key_id(&bob_keys.dh));
    let (status, refused) = server
        .list(&alice, signed_with(&alice_keys.signing, &foreign))
        .await;
    assert_eq!(
        (status, refused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{refused}"
    );
    let mut impostor = payload(&alice, &alice_keys, 1, &[&phone]);
    impostor["user_id"] = json!(bob.id.to_string());
    let (status, refused) = server
        .list(&alice, signed_with(&alice_keys.signing, &impostor))
        .await;
    assert_eq!(
        (status, refused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{refused}"
    );
    let mut renamed = payload(&alice, &alice_keys, 1, &[&phone]);
    renamed["devices"][0]["id"] = json!(laptop.id);
    let (status, refused) = server
        .list(&alice, signed_with(&alice_keys.signing, &renamed))
        .await;
    assert_eq!(
        (status, refused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{refused}"
    );
    let six: Vec<Device> = (40..46).map(device).collect();
    let crowd: Vec<&Device> = six.iter().collect();
    let (status, refused) = server
        .list(&alice, signed_list(&alice, &alice_keys, 1, &crowd))
        .await;
    assert_eq!(
        (status, refused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{refused}"
    );
    let (status, missing) = server
        .list(&carol, signed_list(&carol, &identity(51), 1, &[&phone]))
        .await;
    assert_eq!(
        (status, missing["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(KEY_CODE)),
        "{missing}"
    );
    assert_eq!(
        server.count("SELECT COUNT(*) FROM e2ee_device_lists").await,
        0
    );

    let first = signed_list(&alice, &alice_keys, 1, &[&phone]);
    let (status, stored) = server.list(&alice, first.clone()).await;
    assert_eq!(status, StatusCode::OK, "{stored}");
    assert_eq!(stored["version"], 1);
    assert_eq!(stored["payload"], first["payload"]);
    let announced = dispatch_where(&mut bob_ws, "E2EE_DEVICES_UPDATE", |data| {
        data["user_id"].snowflake() == Some(alice.id)
    })
    .await;
    assert_eq!(announced["version"], 1);
    assert_eq!(announced["dm_ids"][0].snowflake(), Some(dm_id));
    let (status, again) = server.list(&alice, first.clone()).await;
    assert_eq!(
        status,
        StatusCode::OK,
        "republishing the same list is idempotent: {again}"
    );
    assert!(
        quiet(&mut bob_ws, "E2EE_DEVICES_UPDATE").await,
        "an unchanged list is not announced again"
    );
    let (status, rollback) = server
        .list(
            &alice,
            signed_list(&alice, &alice_keys, 1, &[&phone, &laptop]),
        )
        .await;
    assert_eq!(
        (status, rollback["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{rollback}"
    );
    let (status, second) = server
        .list(
            &alice,
            signed_list(&alice, &alice_keys, 2, &[&phone, &laptop]),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{second}");
    let (status, older) = server
        .list(&alice, signed_list(&alice, &alice_keys, 1, &[&laptop]))
        .await;
    assert_eq!(
        (status, older["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "an older version is a rollback: {older}"
    );
    let (status, seen) = server
        .get(&format!("/users/{}/e2ee-devices", alice.id), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{seen}");
    assert_eq!(seen["version"], 2);
    assert_eq!(seen["signature"], second["signature"]);
    let (status, own) = server.get("/users/@me/e2ee-devices", &alice).await;
    assert_eq!((status, own["version"].as_u64()), (StatusCode::OK, Some(2)));
    let (status, hidden) = server
        .get(&format!("/users/{}/e2ee-devices", alice.id), &carol)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "a stranger does not see the device list: {hidden}"
    );
    let (status, absent) = server
        .get(&format!("/users/{}/e2ee-key", alice.id), &carol)
        .await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "same answer as the key itself: {absent}"
    );
    assert_eq!(server.count("SELECT COUNT(*) FROM e2ee_devices").await, 2);
    server.finish().await;
}

#[tokio::test]
async fn one_time_prekeys_are_claimed_once_under_concurrency_then_the_signed_prekey_stands_alone() {
    let server = start("claims").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    let dave = server.register("dave").await;
    server.share_guild(&bob, &[&alice, &carol]).await;
    let bob_keys = identity(61);
    for (account, keys) in [
        (&alice, identity(62)),
        (&bob, identity(61)),
        (&carol, identity(63)),
        (&dave, identity(64)),
    ] {
        server.publish_identity(account, &keys).await;
    }
    server.open_secret(&alice, &bob).await;
    server.open_secret(&carol, &bob).await;
    let tablet = device(71);
    let spare = device(72);
    let (status, listed) = server
        .list(&bob, signed_list(&bob, &bob_keys, 1, &[&tablet, &spare]))
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let mut bob_ws = server.connect(&bob).await;

    let forged = signed_prekey(&bob, &identity(90), &tablet, 1, 81);
    let (status, refused) = server
        .prekeys(&bob, &tablet, json!({ "signed_prekey": forged }))
        .await;
    assert_eq!(
        (status, refused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{refused}"
    );
    let wrong_device = signed_prekey(&bob, &bob_keys, &spare, 1, 81);
    let (status, refused) = server
        .prekeys(&bob, &tablet, json!({ "signed_prekey": wrong_device }))
        .await;
    assert_eq!(
        (status, refused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "a prekey signed for another device: {refused}"
    );
    let (status, too_many) = server
        .prekeys(
            &bob,
            &tablet,
            json!({ "one_time_prekeys": one_time(1..=51) }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{too_many}");
    let outsider = device(73);
    let (status, refused) = server
        .prekeys(
            &bob,
            &outsider,
            json!({ "signed_prekey": signed_prekey(&bob, &bob_keys, &outsider, 1, 81) }),
        )
        .await;
    assert_eq!(
        (status, refused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{refused}"
    );
    let (status, stock) = server
        .prekeys(
            &bob,
            &tablet,
            json!({ "signed_prekey": signed_prekey(&bob, &bob_keys, &tablet, 1, 81), "one_time_prekeys": one_time(1..=15) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{stock}");
    assert_eq!(stock["one_time_prekeys"], 15);
    assert_eq!(stock["signed_prekey_id"], 1);
    assert_eq!(stock["highest_one_time_prekey_id"], 15);
    let (status, reused) = server
        .prekeys(
            &bob,
            &tablet,
            json!({ "one_time_prekeys": one_time(10..=12) }),
        )
        .await;
    assert_eq!(
        (status, reused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{reused}"
    );

    let (status, hidden) = server.claim(&dave, &bob, &[&tablet]).await;
    assert_eq!(
        status,
        StatusCode::NOT_FOUND,
        "only a secret partner or the owner claims bundles: {hidden}"
    );
    let (status, twice) = server.claim(&alice, &bob, &[&tablet, &tablet]).await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{twice}");
    let pair = [&tablet, &spare];
    let mut requests = Vec::new();
    for claimer in [&alice, &carol, &bob] {
        for _ in 0..8 {
            requests.push(server.claim(claimer, &bob, &pair));
        }
    }
    let answers = join_all(requests).await;
    let mut handed = HashSet::new();
    let mut alone = 0;
    for (status, answer) in &answers {
        assert_eq!(*status, StatusCode::OK, "{answer}");
        assert_eq!(
            answer["missing"],
            json!([spare.id]),
            "a device without signed prekey is missing"
        );
        let bundle = &answer["bundles"][0];
        assert_eq!(bundle["device_id"], tablet.id);
        assert_eq!(bundle["device_key"], tablet.jwk);
        assert_eq!(bundle["signed_prekey"]["id"], 1);
        match bundle["one_time_prekey"]["id"].as_u64() {
            Some(id) => assert!(handed.insert(id), "one-time prekey {id} handed out twice"),
            None => {
                assert!(bundle["one_time_prekey"].is_null());
                alone += 1;
            }
        }
    }
    assert_eq!(
        handed.len(),
        15,
        "every one-time prekey is handed out exactly once"
    );
    assert_eq!(
        alone, 9,
        "the signed prekey alone answers once the stock is empty"
    );
    assert_eq!(
        server
            .count("SELECT COUNT(*) FROM e2ee_one_time_prekeys")
            .await,
        0
    );
    let low = dispatch_where(&mut bob_ws, "E2EE_PREKEYS_LOW", |data| {
        data["remaining"] == 0
    })
    .await;
    assert_eq!(low["device_id"], tablet.id);

    let (status, refilled) = server
        .prekeys(
            &bob,
            &tablet,
            json!({ "one_time_prekeys": one_time(16..=45) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{refilled}");
    assert_eq!(refilled["one_time_prekeys"], 30);
    let (status, own_stock) = server
        .get(
            &format!("/users/@me/e2ee-devices/{}/prekeys", tablet.id),
            &bob,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{own_stock}");
    assert_eq!(own_stock, refilled);
    let (status, fresh) = server.claim(&dave, &dave, &[&tablet]).await;
    assert_eq!(status, StatusCode::OK, "{fresh}");
    assert_eq!(
        fresh["bundles"],
        json!([]),
        "dave's own account has no such device"
    );
    let (status, next) = server.claim(&alice, &bob, &[&tablet]).await;
    assert_eq!(status, StatusCode::OK, "{next}");
    assert!(
        (16..=45).contains(
            &next["bundles"][0]["one_time_prekey"]["id"]
                .as_u64()
                .expect("one-time prekey")
        ),
        "{next}"
    );
    let (status, ninth_plus) = server.claim(&alice, &bob, &[&tablet]).await;
    assert_eq!(status, StatusCode::OK, "{ninth_plus}");
    let (status, limited) = server.claim(&alice, &bob, &[&tablet]).await;
    assert_eq!(
        status,
        StatusCode::TOO_MANY_REQUESTS,
        "ten claims per partner and ten minutes: {limited}"
    );
    assert_eq!(
        server
            .count("SELECT COUNT(*) FROM e2ee_one_time_prekeys")
            .await,
        28,
        "a refused claim consumes nothing"
    );
    let (status, rotated) = server
        .prekeys(
            &bob,
            &tablet,
            json!({ "signed_prekey": signed_prekey(&bob, &bob_keys, &tablet, 2, 82) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{rotated}");
    assert_eq!(rotated["signed_prekey_id"], 2);
    let (status, dropped) = server
        .list(&bob, signed_list(&bob, &bob_keys, 2, &[&spare]))
        .await;
    assert_eq!(status, StatusCode::OK, "{dropped}");
    assert_eq!(
        server
            .count("SELECT COUNT(*) FROM e2ee_one_time_prekeys")
            .await,
        0,
        "a removed device loses its prekeys"
    );
    assert_eq!(
        server
            .count("SELECT COUNT(*) FROM e2ee_signed_prekeys")
            .await,
        0
    );
    server.finish().await;
}

#[tokio::test]
async fn a_device_publishes_ids_in_any_order_once_and_an_older_client_goes_on_after_it() {
    let server = start("prekey-ids").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.share_guild(&alice, &[&bob]).await;
    let bob_keys = identity(131);
    server.publish_identity(&alice, &identity(132)).await;
    server.publish_identity(&bob, &bob_keys).await;
    server.open_secret(&alice, &bob).await;
    let phone = device(133);
    let (status, listed) = server
        .list(&bob, signed_list(&bob, &bob_keys, 1, &[&phone]))
        .await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let path = format!("/users/@me/e2ee-devices/{}/prekeys", phone.id);
    let (status, empty) = server.get(&path, &bob).await;
    assert_eq!(status, StatusCode::OK, "{empty}");
    assert_eq!(empty["unordered_ids"], true);
    assert_eq!(empty["highest_one_time_prekey_id"], 0);

    let ids = [804_221_377u32, 17, 1_002_459_113, 5_210_004];
    let scattered = |after: Value| {
        json!({
            "signed_prekey": signed_prekey(&bob, &bob_keys, &phone, 1, 134),
            "one_time_prekeys": ids.iter().flat_map(|id| one_time(*id..=*id)).collect::<Vec<Value>>(),
            "after": after,
        })
    };
    for (after, wanted) in [
        (Value::Null, "without a mark the ids must go up"),
        (json!(3), "a mark that is not the one of the server"),
    ] {
        let (status, refused) = server.prekeys(&bob, &phone, scattered(after)).await;
        assert_eq!(
            (status, refused["code"].as_i64()),
            (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
            "{wanted}: {refused}"
        );
    }
    for after in [json!(-1), json!("0"), json!(4_294_967_296u64)] {
        let (status, refused) = server.prekeys(&bob, &phone, scattered(after)).await;
        assert!(status.is_client_error(), "{status} {refused}");
    }
    let (status, stock) = server.prekeys(&bob, &phone, scattered(json!(0))).await;
    assert_eq!(status, StatusCode::OK, "{stock}");
    assert_eq!(stock["one_time_prekeys"], 4);
    assert_eq!(stock["highest_one_time_prekey_id"], 1_002_459_113);

    let mut handed = HashSet::new();
    for _ in 0..4 {
        let (status, answer) = server.claim(&alice, &bob, &[&phone]).await;
        assert_eq!(status, StatusCode::OK, "{answer}");
        assert!(handed.insert(
            answer["bundles"][0]["one_time_prekey"]["id"]
                .as_u64()
                .expect("one-time prekey") as u32
        ));
    }
    assert_eq!(handed, HashSet::from(ids));
    let (status, repeated) = server.prekeys(&bob, &phone, scattered(json!(0))).await;
    assert_eq!(
        (status, repeated["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "a request received twice does not put used prekeys back: {repeated}"
    );
    let (status, older) = server
        .prekeys(
            &bob,
            &phone,
            json!({ "one_time_prekeys": one_time(1_002_459_114..=1_002_459_143) }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{older}");
    assert_eq!(older["one_time_prekeys"], 30);
    let (status, answer) = server.claim(&alice, &bob, &[&phone]).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert!(
        (1_002_459_114..=1_002_459_143).contains(
            &answer["bundles"][0]["one_time_prekey"]["id"]
                .as_u64()
                .expect("one-time prekey")
        ),
        "{answer}"
    );
    server.finish().await;
}

#[tokio::test]
async fn secret_messages_need_a_listed_sending_device_once_the_account_has_a_device_list() {
    let server = start("messages").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    server.share_guild(&alice, &[&bob]).await;
    let alice_keys = identity(111);
    let bob_keys = identity(121);
    server.publish_identity(&alice, &alice_keys).await;
    server.publish_identity(&bob, &bob_keys).await;
    let dm_id = server.open_secret(&alice, &bob).await;
    let messages = format!("/dms/{dm_id}/messages");
    let mut bob_ws = server.connect(&bob).await;

    let (status, legacy) = server
        .post(
            &messages,
            &alice,
            json!({ "encrypted": sealed_v2(&alice_keys) }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::OK,
        "a version 2 message still goes through before any device list: {legacy}"
    );
    let desk = device(131);
    let pocket = device(132);
    let bob_phone = device(141);
    server
        .list(
            &alice,
            signed_list(&alice, &alice_keys, 1, &[&desk, &pocket]),
        )
        .await;
    server
        .list(&bob, signed_list(&bob, &bob_keys, 1, &[&bob_phone]))
        .await;
    let (status, downgrade) = server
        .post(
            &messages,
            &alice,
            json!({ "encrypted": sealed_v2(&alice_keys) }),
        )
        .await;
    assert_eq!(
        (status, downgrade["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "no silent version 2 once devices are listed: {downgrade}"
    );
    let ghost = device(133);
    let (status, unknown) = server
        .post(
            &messages,
            &alice,
            json!({ "encrypted": sealed_v3(&alice_keys, &ghost, &[&bob_phone]) }),
        )
        .await;
    assert_eq!(
        (status, unknown["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{unknown}"
    );
    let mut mismatched = sealed_v3(&alice_keys, &desk, &[&bob_phone]);
    mismatched["keys"][0]["header"] = json!(header(&pocket.id, &bob_phone.id, false));
    let (status, refused) = server
        .post(&messages, &alice, json!({ "encrypted": mismatched }))
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "a header for another sender is refused: {refused}"
    );
    let crowd: Vec<Device> = (150..161).map(device).collect();
    let crowd_refs: Vec<&Device> = crowd.iter().collect();
    let (status, refused) = server
        .post(
            &messages,
            &alice,
            json!({ "encrypted": sealed_v3(&alice_keys, &desk, &crowd_refs) }),
        )
        .await;
    assert_eq!(
        status,
        StatusCode::BAD_REQUEST,
        "at most ten recipient devices: {refused}"
    );
    let mut stale = sealed_v3(&alice_keys, &desk, &[&bob_phone]);
    stale["sender_key_id"] = json!(key_id(&bob_keys.dh));
    let (status, refused) = server
        .post(&messages, &alice, json!({ "encrypted": stale }))
        .await;
    assert_eq!(
        (status, refused["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(KEY_CODE)),
        "{refused}"
    );

    let sealed = sealed_v3(&alice_keys, &desk, &[&bob_phone, &pocket]);
    let (status, posted) = server
        .post(&messages, &alice, json!({ "encrypted": sealed }))
        .await;
    assert_eq!(status, StatusCode::OK, "{posted}");
    assert_eq!(posted["encrypted"], sealed);
    let message_id = posted["id"].snowflake().expect("message id");
    let delivered = dispatch_where(&mut bob_ws, "DM_MESSAGE_CREATE", |data| {
        data["message"]["id"].snowflake() == Some(message_id)
    })
    .await;
    assert_eq!(
        delivered["message"]["encrypted"], sealed,
        "every device key reaches the partner untouched"
    );
    let (status, history) = server.get(&messages, &bob).await;
    assert_eq!(status, StatusCode::OK, "{history}");
    let stored = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["id"].snowflake() == Some(message_id))
        .expect("stored message");
    assert_eq!(
        stored["encrypted"], sealed,
        "the envelope survives a reload"
    );
    let older = history
        .as_array()
        .expect("history")
        .iter()
        .find(|message| message["encrypted"]["v"].is_null())
        .expect("version 2 message");
    assert!(older["encrypted"].get("keys").is_none(), "{older}");
    let (status, removed) = server
        .delete(&format!("{messages}/{message_id}"), &alice)
        .await;
    assert_eq!(status, StatusCode::OK, "{removed}");
    assert_eq!(
        server
            .count(&format!("SELECT COUNT(*) FROM dm_messages WHERE id = {message_id} AND e2ee_envelope IS NULL AND ciphertext IS NULL"))
            .await,
        1
    );

    let (status, sudo) = server
        .post("/auth/sudo", &alice, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::OK, "{sudo}");
    let renewed = identity(112);
    server.publish_identity(&alice, &renewed).await;
    let (status, wiped) = server.get("/users/@me/e2ee-devices", &alice).await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        wiped.is_null(),
        "a new identity drops the list signed by the old one: {wiped}"
    );
    let rotated = dispatch_where(&mut bob_ws, "E2EE_KEY_UPDATE", |data| {
        data["user_id"].snowflake() == Some(alice.id)
    })
    .await;
    assert_eq!(rotated["key_id"], key_id(&renewed.dh));
    let (status, orphan) = server
        .post(
            &messages,
            &alice,
            json!({ "encrypted": sealed_v3(&renewed, &desk, &[&bob_phone]) }),
        )
        .await;
    assert_eq!(
        (status, orphan["code"].as_i64()),
        (StatusCode::BAD_REQUEST, Some(DEVICE_CODE)),
        "{orphan}"
    );
    server.finish().await;
}

fn dm_ids_of(event: &Value) -> Vec<Snowflake> {
    event["dm_ids"]
        .as_array()
        .expect("dm ids")
        .iter()
        .filter_map(|id| id.snowflake())
        .collect()
}

#[tokio::test]
async fn each_secret_partner_learns_only_the_secret_conversations_it_shares() {
    let server = start("partners").await;
    let alice = server.register("alice").await;
    let bob = server.register("bob").await;
    let carol = server.register("carol").await;
    server.share_guild(&alice, &[&bob, &carol]).await;
    let alice_keys = identity(13);
    server.publish_identity(&alice, &alice_keys).await;
    server.publish_identity(&bob, &identity(23)).await;
    server.publish_identity(&carol, &identity(43)).await;
    let with_bob = server.open_secret(&alice, &bob).await;
    let with_carol = server.open_secret(&alice, &carol).await;
    let mut alice_ws = server.connect(&alice).await;
    let mut bob_ws = server.connect(&bob).await;
    let mut carol_ws = server.connect(&carol).await;

    let phone = device(34);
    let (status, stored) = server
        .list(&alice, signed_list(&alice, &alice_keys, 1, &[&phone]))
        .await;
    assert_eq!(status, StatusCode::OK, "{stored}");
    let from_alice = |data: &Value| data["user_id"].snowflake() == Some(alice.id);
    let told_bob = dispatch_where(&mut bob_ws, "E2EE_DEVICES_UPDATE", from_alice).await;
    assert_eq!(
        dm_ids_of(&told_bob),
        vec![with_bob],
        "bob does not learn the conversation alice has with carol: {told_bob}"
    );
    let told_carol = dispatch_where(&mut carol_ws, "E2EE_DEVICES_UPDATE", from_alice).await;
    assert_eq!(dm_ids_of(&told_carol), vec![with_carol], "{told_carol}");
    let told_alice = dispatch_where(&mut alice_ws, "E2EE_DEVICES_UPDATE", from_alice).await;
    assert_eq!(
        dm_ids_of(&told_alice),
        vec![with_bob, with_carol],
        "{told_alice}"
    );

    let (status, sudo) = server
        .post("/auth/sudo", &alice, json!({ "password": PASSWORD }))
        .await;
    assert_eq!(status, StatusCode::OK, "{sudo}");
    server.publish_identity(&alice, &identity(113)).await;
    let rotated_bob = dispatch_where(&mut bob_ws, "E2EE_KEY_UPDATE", from_alice).await;
    assert_eq!(
        dm_ids_of(&rotated_bob),
        vec![with_bob],
        "a key change is announced the same way: {rotated_bob}"
    );
    let rotated_carol = dispatch_where(&mut carol_ws, "E2EE_KEY_UPDATE", from_alice).await;
    assert_eq!(
        dm_ids_of(&rotated_carol),
        vec![with_carol],
        "{rotated_carol}"
    );
    let rotated_alice = dispatch_where(&mut alice_ws, "E2EE_KEY_UPDATE", from_alice).await;
    assert_eq!(
        dm_ids_of(&rotated_alice),
        vec![with_bob, with_carol],
        "{rotated_alice}"
    );
    server.finish().await;
}
