use crate::error::{AppError, AppResult};
use crate::middleware::client_ip::ClientIp;
use crate::state::AppState;
use axum::extract::{Request, State};
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE, WWW_AUTHENTICATE};
use axum::http::{HeaderMap, HeaderValue};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rcord_db::repos::{instance, sessions};
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};

const PROMETHEUS_TEXT: &str = "text/plain; version=0.0.4; charset=utf-8";
const METRICS_CHALLENGE: &str = "Bearer realm=\"metrics\"";

static HTTP_REQUESTS_TOTAL: AtomicU64 = AtomicU64::new(0);
static WS_CONNECTIONS_ACTIVE: AtomicU64 = AtomicU64::new(0);
static MESSAGES_DISPATCHED_TOTAL: AtomicU64 = AtomicU64::new(0);
static VOICE_JOIN_TOTAL: AtomicU64 = AtomicU64::new(0);
static GATEWAY_SESSIONS_LAGGED_TOTAL: AtomicU64 = AtomicU64::new(0);
static GATEWAY_HEARTBEAT_TIMEOUTS_TOTAL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub http_requests_total: u64,
    pub ws_connections_active: u64,
    pub messages_dispatched_total: u64,
    pub voice_join_total: u64,
    pub gateway_sessions_lagged_total: u64,
    pub gateway_heartbeat_timeouts_total: u64,
}

pub struct WsConnectionGuard(());

impl Drop for WsConnectionGuard {
    fn drop(&mut self) {
        let _ = WS_CONNECTIONS_ACTIVE.try_update(Ordering::Relaxed, Ordering::Relaxed, |active| {
            Some(active.saturating_sub(1))
        });
    }
}

pub fn ws_connection_opened() -> WsConnectionGuard {
    WS_CONNECTIONS_ACTIVE.fetch_add(1, Ordering::Relaxed);
    WsConnectionGuard(())
}

pub fn http_request() {
    HTTP_REQUESTS_TOTAL.fetch_add(1, Ordering::Relaxed);
}

pub fn message_dispatched() {
    MESSAGES_DISPATCHED_TOTAL.fetch_add(1, Ordering::Relaxed);
}

pub fn voice_join_total() {
    VOICE_JOIN_TOTAL.fetch_add(1, Ordering::Relaxed);
}

pub fn gateway_session_lagged() {
    GATEWAY_SESSIONS_LAGGED_TOTAL.fetch_add(1, Ordering::Relaxed);
}

pub fn gateway_heartbeat_timeout() {
    GATEWAY_HEARTBEAT_TIMEOUTS_TOTAL.fetch_add(1, Ordering::Relaxed);
}

pub fn snapshot() -> Snapshot {
    Snapshot {
        http_requests_total: HTTP_REQUESTS_TOTAL.load(Ordering::Relaxed),
        ws_connections_active: WS_CONNECTIONS_ACTIVE.load(Ordering::Relaxed),
        messages_dispatched_total: MESSAGES_DISPATCHED_TOTAL.load(Ordering::Relaxed),
        voice_join_total: VOICE_JOIN_TOTAL.load(Ordering::Relaxed),
        gateway_sessions_lagged_total: GATEWAY_SESSIONS_LAGGED_TOTAL.load(Ordering::Relaxed),
        gateway_heartbeat_timeouts_total: GATEWAY_HEARTBEAT_TIMEOUTS_TOTAL.load(Ordering::Relaxed),
    }
}

fn write_metric(out: &mut String, name: &str, kind: &str, help: &str, value: u64) {
    out.push_str(&format!(
        "# HELP {name} {help}\n# TYPE {name} {kind}\n{name} {value}\n"
    ));
}

pub fn render() -> String {
    let current = snapshot();
    let mut out = String::with_capacity(512);
    write_metric(
        &mut out,
        "http_requests_total",
        "counter",
        "Total number of HTTP requests received.",
        current.http_requests_total,
    );
    write_metric(
        &mut out,
        "ws_connections_active",
        "gauge",
        "Number of open gateway WebSocket connections.",
        current.ws_connections_active,
    );
    write_metric(
        &mut out,
        "messages_dispatched_total",
        "counter",
        "Total number of gateway dispatch frames sent to clients.",
        current.messages_dispatched_total,
    );
    write_metric(
        &mut out,
        "voice_join_total",
        "counter",
        "Total number of voice tokens issued.",
        current.voice_join_total,
    );
    write_metric(
        &mut out,
        "gateway_sessions_lagged_total",
        "counter",
        "Total number of gateway sessions closed because they fell behind the event stream.",
        current.gateway_sessions_lagged_total,
    );
    write_metric(
        &mut out,
        "gateway_heartbeat_timeouts_total",
        "counter",
        "Total number of gateway connections closed for missing heartbeats.",
        current.gateway_heartbeat_timeouts_total,
    );
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetricsAccess {
    Granted,
    Unauthorized,
    Forbidden,
}

pub fn from_loopback(client: Option<IpAddr>) -> bool {
    client.is_some_and(|ip| ip.to_canonical().is_loopback())
}

fn bearer_of(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
        .filter(|token| !token.is_empty())
}

pub async fn authorize(
    state: &AppState,
    client: Option<IpAddr>,
    bearer: Option<&str>,
) -> AppResult<MetricsAccess> {
    if from_loopback(client) {
        return Ok(MetricsAccess::Granted);
    }
    let Some(token) = bearer else {
        return Ok(MetricsAccess::Unauthorized);
    };
    let dedicated = state
        .http
        .metrics_token
        .as_ref()
        .is_some_and(|expected| expected.matches(token));
    if dedicated {
        return Ok(MetricsAccess::Granted);
    }
    let Some(session) = sessions::authenticate(&state.db.pool, token).await? else {
        return Ok(MetricsAccess::Unauthorized);
    };
    let administrator = instance::account(&state.db.pool, session.user_id)
        .await?
        .is_some_and(|flags| flags.is_instance_admin);
    Ok(if administrator {
        MetricsAccess::Granted
    } else {
        MetricsAccess::Forbidden
    })
}

pub async fn handler(State(state): State<AppState>, request: Request) -> Response {
    let client = request
        .extensions()
        .get::<ClientIp>()
        .and_then(|client| client.0);
    let access = match authorize(&state, client, bearer_of(request.headers())).await {
        Ok(access) => access,
        Err(error) => return error.into_response(),
    };
    match access {
        MetricsAccess::Granted => (
            [
                (CONTENT_TYPE, HeaderValue::from_static(PROMETHEUS_TEXT)),
                (CACHE_CONTROL, HeaderValue::from_static("no-store")),
            ],
            render(),
        )
            .into_response(),
        MetricsAccess::Unauthorized => {
            let mut response = AppError::Unauthorized.into_response();
            response.headers_mut().insert(
                WWW_AUTHENTICATE,
                HeaderValue::from_static(METRICS_CHALLENGE),
            );
            response
        }
        MetricsAccess::Forbidden => AppError::Forbidden.into_response(),
    }
}

pub async fn track_requests(req: Request, next: Next) -> Response {
    http_request();
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counters_only_grow() {
        let before = snapshot();
        http_request();
        message_dispatched();
        message_dispatched();
        voice_join_total();
        gateway_session_lagged();
        gateway_heartbeat_timeout();
        let after = snapshot();
        assert!(after.http_requests_total > before.http_requests_total);
        assert!(after.messages_dispatched_total >= before.messages_dispatched_total + 2);
        assert!(after.voice_join_total > before.voice_join_total);
        assert!(after.gateway_sessions_lagged_total > before.gateway_sessions_lagged_total);
        assert!(after.gateway_heartbeat_timeouts_total > before.gateway_heartbeat_timeouts_total);
    }

    #[test]
    fn connection_guard_tracks_open_sockets() {
        let before = snapshot().ws_connections_active;
        let first = ws_connection_opened();
        let second = ws_connection_opened();
        assert_eq!(snapshot().ws_connections_active, before + 2);
        drop(first);
        assert_eq!(snapshot().ws_connections_active, before + 1);
        drop(second);
        assert_eq!(snapshot().ws_connections_active, before);
    }

    #[test]
    fn renders_prometheus_text_format() {
        let text = render();
        for (name, kind) in [
            ("http_requests_total", "counter"),
            ("ws_connections_active", "gauge"),
            ("messages_dispatched_total", "counter"),
            ("voice_join_total", "counter"),
            ("gateway_sessions_lagged_total", "counter"),
            ("gateway_heartbeat_timeouts_total", "counter"),
        ] {
            assert!(text.contains(&format!("# TYPE {name} {kind}\n")), "{name}");
            assert!(text.contains(&format!("# HELP {name} ")), "{name}");
            let sample = text
                .lines()
                .find(|line| line.starts_with(&format!("{name} ")))
                .and_then(|line| line.rsplit(' ').next())
                .and_then(|value| value.parse::<u64>().ok());
            assert!(sample.is_some(), "{name}");
        }
        assert!(text.ends_with('\n'));
    }

    #[test]
    fn only_loopback_clients_skip_the_metrics_token() {
        for local in ["127.0.0.1", "127.8.9.10", "::1", "::ffff:127.0.0.1"] {
            assert!(from_loopback(Some(local.parse().expect("ip"))), "{local}");
        }
        for remote in [
            "192.168.1.20",
            "10.0.0.1",
            "2001:db8::1",
            "::ffff:203.0.113.4",
        ] {
            assert!(
                !from_loopback(Some(remote.parse().expect("ip"))),
                "{remote}"
            );
        }
        assert!(!from_loopback(None));
        let mut headers = HeaderMap::new();
        assert_eq!(bearer_of(&headers), None);
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer  abc "));
        assert_eq!(bearer_of(&headers), Some("abc"));
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Basic abc"));
        assert_eq!(bearer_of(&headers), None);
        headers.insert(AUTHORIZATION, HeaderValue::from_static("Bearer "));
        assert_eq!(bearer_of(&headers), None);
    }
}
