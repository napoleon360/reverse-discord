use futures_util::{SinkExt, StreamExt};
use rcord_server::auth::totp::{base32_decode, code_for_step, step_of};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::net::TcpStream;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::handshake::client::Response;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

pub const GATEWAY_BEAT: Duration = Duration::from_secs(2);
const OP_HEARTBEAT: u64 = 1;
const OP_HEARTBEAT_ACK: u64 = 11;

pub type WsResult<T> = Result<T, Box<WsError>>;

pub struct GatewaySocket {
    inner: WebSocketStream<MaybeTlsStream<TcpStream>>,
    due: Instant,
    seq: Option<u64>,
    beats: u64,
}

pub async fn connect_async(url: &str) -> WsResult<(GatewaySocket, Response)> {
    let (inner, response) = tokio_tungstenite::connect_async(url)
        .await
        .map_err(Box::new)?;
    Ok((
        GatewaySocket {
            inner,
            due: Instant::now() + GATEWAY_BEAT,
            seq: None,
            beats: 0,
        },
        response,
    ))
}

impl GatewaySocket {
    async fn beat(&mut self) -> WsResult<()> {
        self.due = Instant::now() + GATEWAY_BEAT;
        self.beats += 1;
        let frame = json!({ "op": OP_HEARTBEAT, "d": self.seq });
        self.inner
            .send(Message::Text(frame.to_string().into()))
            .await
            .map_err(Box::new)
    }

    fn acknowledged(&mut self, message: &Message) -> bool {
        let Message::Text(text) = message else {
            return false;
        };
        let Ok(frame) = serde_json::from_str::<Value>(text) else {
            return false;
        };
        if let Some(seq) = frame["s"].as_u64() {
            self.seq = Some(self.seq.map_or(seq, |seen| seen.max(seq)));
        }
        frame["op"] == OP_HEARTBEAT_ACK
    }

    pub fn beats(&self) -> u64 {
        self.beats
    }

    pub async fn next(&mut self) -> Option<Result<Message, WsError>> {
        loop {
            if Instant::now() >= self.due {
                if let Err(error) = self.beat().await {
                    return Some(Err(*error));
                }
            }
            let due = self.due;
            tokio::select! {
                incoming = self.inner.next() => {
                    match incoming {
                        Some(Ok(message)) if self.acknowledged(&message) => continue,
                        other => return other,
                    }
                }
                () = tokio::time::sleep_until(due) => continue,
            }
        }
    }

    pub async fn send(&mut self, message: Message) -> WsResult<()> {
        self.inner.send(message).await.map_err(Box::new)
    }

    pub async fn close(&mut self, frame: Option<CloseFrame>) -> WsResult<()> {
        self.inner.close(frame).await.map_err(Box::new)
    }
}

const FIRST_WORKER: usize = 32;
const WORKER_SPAN: usize = 224;

pub fn next_worker() -> u8 {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let slot = NEXT.fetch_add(1, Ordering::Relaxed) % WORKER_SPAN;
    u8::try_from(FIRST_WORKER + slot).expect("worker ids stay below 256")
}

pub async fn admit_guild_members(pool: &sqlx::SqlitePool) {
    sqlx::raw_sql(
        "CREATE TRIGGER accounts_from_before_message_requests AFTER INSERT ON users
         WHEN NEW.is_system = 0 AND NEW.is_bot = 0
         BEGIN
             INSERT OR IGNORE INTO user_ui_preferences (user_id, dm_requests, updated_at)
             VALUES (NEW.id, 0, 0);
         END",
    )
    .execute(pool)
    .await
    .expect("accounts that admit the members of their guilds");
}

pub fn current_code(secret: &str) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or_default();
    let key = base32_decode(secret).expect("base32 secret");
    code_for_step(&key, step_of(now))
}

async fn post(
    client: &Client,
    api: &str,
    token: &str,
    path: &str,
    body: Value,
) -> (StatusCode, Value) {
    let response = client
        .post(format!("{api}{path}"))
        .bearer_auth(token)
        .json(&body)
        .send()
        .await
        .expect("request");
    let status = response.status();
    let text = response.text().await.expect("body");
    (
        status,
        serde_json::from_str(&text).unwrap_or(Value::String(text)),
    )
}

pub async fn arm_admin(client: &Client, api: &str, token: &str, password: &str) -> String {
    let (status, setup) = post(
        client,
        api,
        token,
        "/auth/totp/setup",
        json!({ "password": password }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "totp setup: {setup}");
    let secret = setup["secret"].as_str().expect("totp secret").to_string();
    let (status, enabled) = post(
        client,
        api,
        token,
        "/auth/totp/enable",
        json!({ "code": current_code(&secret) }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "totp enable: {enabled}");
    let (status, sudo) = post(
        client,
        api,
        token,
        "/auth/sudo",
        json!({ "password": password }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "sudo: {sudo}");
    secret
}
