use axum::extract::Request;
use axum::http::Uri;
use axum::middleware::Next;
use axum::response::Response;
use tracing::{info, Span};

pub const REDACTED: &str = "[REDACTED]";
const SECRET_AFTER: [&str; 2] = ["invites", "invite"];

pub fn redacted_path(uri: &Uri) -> String {
    let mut previous = "";
    let segments: Vec<&str> = uri
        .path()
        .split('/')
        .map(|segment| {
            let shown = if SECRET_AFTER.contains(&previous) && !segment.is_empty() {
                REDACTED
            } else {
                segment
            };
            previous = segment;
            shown
        })
        .collect();
    let mut path = segments.join("/");
    if uri.query().is_some() {
        path.push('?');
        path.push_str(REDACTED);
    }
    path
}

pub fn request_span<B>(req: &axum::http::Request<B>) -> Span {
    tracing::debug_span!(
        "request",
        method = %req.method(),
        path = %redacted_path(req.uri()),
    )
}

pub async fn log_requests(req: Request, next: Next) -> Response {
    let method = req.method().clone();
    let path = redacted_path(req.uri());
    let response = next.run(req).await;
    info!(%method, %path, status = %response.status(), "request");
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn redact(raw: &str) -> String {
        redacted_path(&raw.parse::<Uri>().expect("uri"))
    }

    #[test]
    fn invite_codes_queries_and_signatures_never_reach_the_logs() {
        assert_eq!(
            redact("/api/v1/invites/k3yC0de"),
            "/api/v1/invites/[REDACTED]"
        );
        assert_eq!(
            redact("/api/v1/invites/k3yC0de/accept"),
            "/api/v1/invites/[REDACTED]/accept"
        );
        assert_eq!(
            redact("/api/v1/guilds/12/invites/k3yC0de"),
            "/api/v1/guilds/12/invites/[REDACTED]"
        );
        assert_eq!(
            redact("/api/v1/guilds/12/invites"),
            "/api/v1/guilds/12/invites"
        );
        assert_eq!(redact("/invite/k3yC0de"), "/invite/[REDACTED]");
        assert_eq!(redact("/invite/"), "/invite/");
        assert_eq!(
            redact("/api/v1/admin/invites/abcdef"),
            "/api/v1/admin/invites/[REDACTED]"
        );
        assert_eq!(
            redact("/api/v1/guilds/12/search?q=secret+plans&sort=date"),
            "/api/v1/guilds/12/search?[REDACTED]"
        );
        assert_eq!(
            redact("/api/v1/attachments/9/download?exp=1&sig=abcd"),
            "/api/v1/attachments/9/download?[REDACTED]"
        );
        assert_eq!(redact("/gateway?v=1"), "/gateway?[REDACTED]");
        assert_eq!(
            redact("/api/v1/channels/5/messages"),
            "/api/v1/channels/5/messages"
        );
        assert_eq!(redact("/health"), "/health");
        assert_eq!(redact("/"), "/");
    }
}
