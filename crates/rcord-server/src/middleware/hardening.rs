use super::client_ip::{rate_network, ClientIp};
use super::request_log::redacted_path;
use crate::auth::session::clean_user_agent;
use crate::config::HttpPolicy;
use crate::error::AppError;
use crate::middleware::security_headers::origin_admitted;
use crate::state::AppState;
use axum::body::{to_bytes, Body};
use axum::extract::{OriginalUri, Request, State};
use axum::http::header::{AUTHORIZATION, CONTENT_TYPE, USER_AGENT};
use axum::http::{Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_db::repos::{security_log, sessions};
use rcord_proto::hardening::{
    privileged_field, SecurityLogOutcome, ORIGIN_REFUSED, ORIGIN_REFUSED_CODE,
    PRIVILEGED_FIELD_CODE, PRIVILEGED_FIELD_MESSAGE,
};
use rcord_proto::ProtoError;
use std::sync::Arc;
use std::time::Duration;
use tracing::Instrument;

pub const JSON_INSPECTION_LIMIT: usize = 8 * 1024 * 1024;
const DENIED_LOG_LIMIT: u32 = 30;
const DENIED_LOG_WINDOW: Duration = Duration::from_secs(60);
const DENIED_LOG_INSTANCE_LIMIT: u32 = 300;
const ADMIN_PREFIX: &str = "/admin";

fn mutating(method: &Method) -> bool {
    matches!(
        *method,
        Method::POST | Method::PUT | Method::PATCH | Method::DELETE
    )
}

fn is_json(req: &Request) -> bool {
    req.headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            let essence = value.split(';').next().unwrap_or_default().trim();
            essence.eq_ignore_ascii_case("application/json") || essence.ends_with("+json")
        })
}

fn refusal(status: StatusCode, code: i32, message: &str) -> Response {
    (status, Json(ProtoError::new(code, message))).into_response()
}

pub async fn refuse_privileged_fields(req: Request, next: Next) -> Response {
    if !mutating(req.method()) || !is_json(&req) {
        return next.run(req).await;
    }
    let (parts, body) = req.into_parts();
    let bytes = match to_bytes(body, JSON_INSPECTION_LIMIT).await {
        Ok(bytes) => bytes,
        Err(_) => {
            return refusal(
                StatusCode::PAYLOAD_TOO_LARGE,
                rcord_proto::error::PAYLOAD_TOO_LARGE_CODE,
                "payload too large",
            )
        }
    };
    if let Ok(value) = serde_json::from_slice::<serde_json::Value>(&bytes) {
        if let Some(field) = privileged_field(&value) {
            tracing::warn!(field, path = %parts.uri.path(), "privileged field refused in a request body");
            return refusal(
                StatusCode::FORBIDDEN,
                PRIVILEGED_FIELD_CODE,
                PRIVILEGED_FIELD_MESSAGE,
            );
        }
    }
    next.run(Request::from_parts(parts, Body::from(bytes)))
        .await
}

pub async fn require_allowed_origin(
    State(policy): State<Arc<HttpPolicy>>,
    req: Request,
    next: Next,
) -> Response {
    if mutating(req.method()) && !origin_admitted(&policy, req.headers()) {
        return refusal(StatusCode::FORBIDDEN, ORIGIN_REFUSED_CODE, ORIGIN_REFUSED);
    }
    next.run(req).await
}

pub async fn finish_mutations(req: Request, next: Next) -> Response {
    if !mutating(req.method()) {
        return next.run(req).await;
    }
    let work = next.run(req).instrument(tracing::Span::current());
    match tokio::spawn(work).await {
        Ok(response) => response,
        Err(error) => AppError::Anyhow(error.into()).into_response(),
    }
}

fn bearer(req: &Request) -> Option<String> {
    req.headers()
        .get(AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .map(str::to_string)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditDetail(pub String);

pub async fn audit_admin_routes(
    State(state): State<AppState>,
    req: Request,
    next: Next,
) -> Response {
    if !req.uri().path().starts_with(ADMIN_PREFIX) {
        return next.run(req).await;
    }
    let method = req.method().clone();
    let route = match req.extensions().get::<OriginalUri>() {
        Some(OriginalUri(original)) => redacted_path(original),
        None => redacted_path(req.uri()),
    };
    let client = req
        .extensions()
        .get::<ClientIp>()
        .and_then(|ClientIp(ip)| *ip);
    let agent = req
        .headers()
        .get(USER_AGENT)
        .and_then(|value| value.to_str().ok())
        .and_then(clean_user_agent);
    let token = bearer(&req);
    let response = next.run(req).await;
    let status = response.status();
    let outcome = if status == StatusCode::UNAUTHORIZED || status == StatusCode::FORBIDDEN {
        let key = format!(
            "admin-denied-log:{}",
            client.map_or_else(|| "unknown".to_string(), rate_network)
        );
        let logged = state
            .rate_limiter
            .allow(&key, DENIED_LOG_LIMIT, DENIED_LOG_WINDOW)
            && state.rate_limiter.allow(
                "admin-denied-log:instance",
                DENIED_LOG_INSTANCE_LIMIT,
                DENIED_LOG_WINDOW,
            );
        if !logged {
            return response;
        }
        SecurityLogOutcome::Denied
    } else if status.is_success() && method != Method::GET {
        SecurityLogOutcome::Allowed
    } else {
        return response;
    };
    let user_id = match token {
        Some(token) => sessions::authenticate(&state.db.pool, &token)
            .await
            .ok()
            .flatten()
            .map(|session| session.user_id),
        None => None,
    };
    let address = client.map(|ip| ip.to_string());
    let detail = response
        .extensions()
        .get::<AuditDetail>()
        .map(|AuditDetail(detail)| detail.clone());
    let entry = security_log::NewEntry {
        created_at: AppState::now_secs() as i64,
        user_id,
        ip_addr: address.as_deref(),
        user_agent: agent.as_deref(),
        method: method.as_str(),
        route: &route,
        status: status.as_u16(),
        outcome,
        detail: detail.as_deref(),
    };
    if let Err(error) = security_log::record(&state.db.pool, &entry).await {
        tracing::warn!(%error, "administration audit entry not recorded");
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::routing::post;
    use axum::Router;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tokio::io::AsyncWriteExt;
    use tokio::sync::Semaphore;
    use tower::ServiceExt;

    fn request(method: Method) -> Request {
        Request::builder()
            .method(method)
            .uri("/")
            .body(Body::empty())
            .expect("request")
    }

    #[tokio::test]
    async fn a_started_mutation_goes_to_its_end_even_when_its_request_is_cut() {
        for (method, finished) in [
            (Method::POST, 1),
            (Method::PUT, 1),
            (Method::PATCH, 1),
            (Method::DELETE, 1),
            (Method::GET, 0),
        ] {
            let gate = Arc::new(Semaphore::new(0));
            let started = Arc::new(AtomicUsize::new(0));
            let ended = Arc::new(AtomicUsize::new(0));
            let (held, begun, done) = (gate.clone(), started.clone(), ended.clone());
            let work = move || async move {
                begun.fetch_add(1, Ordering::SeqCst);
                let _pass = held.acquire().await;
                done.fetch_add(1, Ordering::SeqCst);
            };
            let app = Router::new()
                .route(
                    "/",
                    post(work.clone())
                        .put(work.clone())
                        .patch(work.clone())
                        .delete(work.clone())
                        .get(work),
                )
                .layer(axum::middleware::from_fn(finish_mutations));
            let cut = tokio::time::timeout(
                Duration::from_millis(50),
                app.oneshot(request(method.clone())),
            )
            .await;
            assert!(cut.is_err(), "{method}");
            assert_eq!(started.load(Ordering::SeqCst), 1, "{method}");
            gate.add_permits(1);
            tokio::time::sleep(Duration::from_millis(50)).await;
            assert_eq!(ended.load(Ordering::SeqCst), finished, "{method}");
        }
    }

    #[tokio::test]
    async fn a_body_cut_halfway_ends_its_mutation() {
        let (ended, mut outcome) = tokio::sync::mpsc::unbounded_channel();
        let app = Router::new()
            .route(
                "/",
                post(move |body: Body| async move {
                    let _ = ended.send(to_bytes(body, usize::MAX).await.is_ok());
                }),
            )
            .layer(axum::middleware::from_fn(finish_mutations));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("listener");
        let address = listener.local_addr().expect("address");
        let server = tokio::spawn(async move { axum::serve(listener, app).await });
        let mut client = tokio::net::TcpStream::connect(address)
            .await
            .expect("client");
        client
            .write_all(b"POST / HTTP/1.1\r\nhost: rcord\r\ncontent-length: 1000\r\n\r\nhalf")
            .await
            .expect("half a request");
        assert!(
            tokio::time::timeout(Duration::from_millis(100), outcome.recv())
                .await
                .is_err()
        );
        drop(client);
        let read = tokio::time::timeout(Duration::from_secs(5), outcome.recv())
            .await
            .expect("the mutation ends");
        assert_eq!(read, Some(false));
        server.abort();
    }

    #[tokio::test]
    async fn a_mutation_that_panics_answers_an_internal_error() {
        async fn broken() -> StatusCode {
            StatusCode::from_bytes(b"broken").expect("a status")
        }
        let app = Router::new()
            .route("/", post(broken))
            .layer(axum::middleware::from_fn(finish_mutations));
        let response = app
            .oneshot(request(Method::POST))
            .await
            .expect("a response");
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }
}
