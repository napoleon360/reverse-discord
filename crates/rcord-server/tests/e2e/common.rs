use rcord_server::auth::totp::{base32_decode, code_for_step, step_of};
use reqwest::{Client, StatusCode};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const FIRST_WORKER: usize = 32;
const WORKER_SPAN: usize = 224;

pub fn next_worker() -> u8 {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let slot = NEXT.fetch_add(1, Ordering::Relaxed) % WORKER_SPAN;
    u8::try_from(FIRST_WORKER + slot).expect("worker ids stay below 256")
}

fn current_code(secret: &str) -> String {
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
