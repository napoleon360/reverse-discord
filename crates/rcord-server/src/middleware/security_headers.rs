use crate::config::HttpPolicy;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::{
    AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY,
    RETRY_AFTER, STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::{HeaderValue, Method};
use axum::middleware::Next;
use axum::response::Response;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tower_http::cors::{AllowOrigin, CorsLayer};

pub const CONTENT_POLICY: &str = "default-src 'self'; script-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";
pub const TRANSPORT_POLICY: &str = "max-age=31536000";
const PREFLIGHT_MAX_AGE: Duration = Duration::from_secs(600);
const MAX_ORIGINS: usize = 32;
const ORIGIN_MAX_CHARS: usize = 255;
const LOOPBACK_HOSTS: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];
const DESKTOP_ORIGINS: [&str; 3] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AllowedOrigins {
    #[default]
    Loopback,
    Listed(Vec<String>),
}

fn split_origin(origin: &str) -> Option<(&str, &str, Option<u16>)> {
    let (scheme, rest) = origin.split_once("://")?;
    if rest.is_empty() || rest.contains(['/', '?', '#', '@']) {
        return None;
    }
    let (host, port) = match rest.rsplit_once(':') {
        Some((host, port)) if !host.is_empty() && !port.contains(']') => {
            (host, Some(port.parse::<u16>().ok()?))
        }
        _ => (rest, None),
    };
    Some((scheme, host, port))
}

fn normalized_origin(raw: &str) -> Option<String> {
    let origin = raw.trim().trim_end_matches('/').to_ascii_lowercase();
    let printable = origin.chars().all(|c| c.is_ascii_graphic());
    if origin.is_empty() || origin.len() > ORIGIN_MAX_CHARS || !printable {
        return None;
    }
    let (scheme, host, _) = split_origin(&origin)?;
    let known_scheme = matches!(scheme, "http" | "https" | "tauri");
    let valid_host = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '[' | ']' | ':'));
    (known_scheme && valid_host).then_some(origin)
}

fn loopback_origin(origin: &str) -> bool {
    if DESKTOP_ORIGINS.contains(&origin) {
        return true;
    }
    split_origin(origin).is_some_and(|(scheme, host, _)| {
        matches!(scheme, "http" | "https") && LOOPBACK_HOSTS.contains(&host)
    })
}

impl AllowedOrigins {
    pub fn parse(raw: &str) -> anyhow::Result<Self> {
        let mut listed = Vec::new();
        for entry in raw
            .split(',')
            .map(str::trim)
            .filter(|entry| !entry.is_empty())
        {
            let origin = normalized_origin(entry).ok_or_else(|| {
                anyhow::anyhow!(
                    "RCORD_ALLOWED_ORIGINS entries must look like https://host[:port], got {entry:?}"
                )
            })?;
            if !listed.contains(&origin) {
                listed.push(origin);
            }
        }
        anyhow::ensure!(
            listed.len() <= MAX_ORIGINS,
            "RCORD_ALLOWED_ORIGINS accepts at most {MAX_ORIGINS} origins"
        );
        Ok(if listed.is_empty() {
            Self::Loopback
        } else {
            Self::Listed(listed)
        })
    }

    pub fn allows(&self, origin: &str) -> bool {
        let origin = origin.to_ascii_lowercase();
        match self {
            Self::Loopback => loopback_origin(&origin),
            Self::Listed(listed) => {
                listed.contains(&origin) || DESKTOP_ORIGINS.contains(&origin.as_str())
            }
        }
    }
}

pub fn cors_layer(policy: &Arc<HttpPolicy>) -> CorsLayer {
    let policy = Arc::clone(policy);
    CorsLayer::new()
        .allow_origin(AllowOrigin::predicate(move |origin: &HeaderValue, _| {
            origin
                .to_str()
                .is_ok_and(|origin| policy.allowed_origins.allows(origin))
        }))
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
        ])
        .allow_headers([AUTHORIZATION, CONTENT_TYPE])
        .expose_headers([CONTENT_DISPOSITION, RETRY_AFTER])
        .max_age(PREFLIGHT_MAX_AGE)
}

pub async fn apply(State(policy): State<Arc<HttpPolicy>>, req: Request, next: Next) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip());
    let https = policy.trusted_proxies.forwarded_https(peer, req.headers());
    let mut response = next.run(req).await;
    let headers = response.headers_mut();
    headers
        .entry(CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(CONTENT_POLICY));
    headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    headers.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    headers
        .entry(X_FRAME_OPTIONS)
        .or_insert(HeaderValue::from_static("DENY"));
    if https {
        headers.insert(
            STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static(TRANSPORT_POLICY),
        );
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_admits_only_local_and_desktop_origins() {
        let origins = AllowedOrigins::default();
        for allowed in [
            "http://127.0.0.1:4173",
            "http://localhost:1420",
            "HTTP://LOCALHOST",
            "https://127.0.0.1",
            "http://[::1]:5173",
            "tauri://localhost",
            "http://tauri.localhost",
        ] {
            assert!(origins.allows(allowed), "{allowed}");
        }
        for refused in [
            "https://evil.example",
            "http://127.0.0.1.evil.example",
            "http://localhost.evil.example:80",
            "http://192.168.1.127:4173",
            "null",
            "file://",
            "http://localhost:4173/path",
            "http://user@localhost",
        ] {
            assert!(!origins.allows(refused), "{refused}");
        }
    }

    #[test]
    fn listed_origins_replace_the_default() {
        let origins = AllowedOrigins::parse(
            " https://Chat.Example.org/ ,https://chat.example.org,http://10.0.0.5:8080",
        )
        .expect("origins");
        assert_eq!(
            origins,
            AllowedOrigins::Listed(vec![
                "https://chat.example.org".into(),
                "http://10.0.0.5:8080".into()
            ])
        );
        assert!(origins.allows("https://chat.example.org"));
        assert!(origins.allows("HTTPS://CHAT.EXAMPLE.ORG"));
        assert!(!origins.allows("http://127.0.0.1:4173"));
        assert!(!origins.allows("https://chat.example.org:444"));
        for desktop in [
            "http://tauri.localhost",
            "https://tauri.localhost",
            "tauri://localhost",
        ] {
            assert!(origins.allows(desktop), "{desktop}");
        }
        assert!(!origins.allows("http://tauri.localhost:8080"));
        assert!(!origins.allows("http://evil.tauri.localhost"));
        assert_eq!(
            AllowedOrigins::parse(" , ").expect("empty"),
            AllowedOrigins::Loopback
        );
        for invalid in [
            "chat.example.org",
            "ftp://chat.example.org",
            "https://chat.example.org/app",
            "https://chat example.org",
            "https://chat.example.org:99999",
            "*",
        ] {
            assert!(AllowedOrigins::parse(invalid).is_err(), "{invalid}");
        }
    }
}
