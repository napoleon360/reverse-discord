use super::client_ip::{rate_network, ClientIp};
use super::request_log::redacted_path;
use crate::auth::session::clean_user_agent;
use crate::config::HttpPolicy;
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
