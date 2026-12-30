use crate::config::HttpPolicy;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::{
    ACCESS_CONTROL_ALLOW_CREDENTIALS, ACCESS_CONTROL_ALLOW_HEADERS, ACCESS_CONTROL_ALLOW_METHODS,
    ACCESS_CONTROL_ALLOW_ORIGIN, ACCESS_CONTROL_EXPOSE_HEADERS, ACCESS_CONTROL_MAX_AGE,
    ACCESS_CONTROL_REQUEST_METHOD, AUTHORIZATION, CONTENT_DISPOSITION, CONTENT_SECURITY_POLICY,
    CONTENT_TYPE, COOKIE, HOST, ORIGIN, REFERRER_POLICY, RETRY_AFTER, SET_COOKIE,
    STRICT_TRANSPORT_SECURITY, X_CONTENT_TYPE_OPTIONS, X_FRAME_OPTIONS,
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_proto::activity::ACTIVITY_FRAME_ORIGINS_MAX;
use rcord_proto::transport::CLEAR_TEXT_HOSTS;
use rcord_proto::ProtoError;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tracing::warn;

static IGNORED_FORWARDING_REPORTED: AtomicBool = AtomicBool::new(false);

pub const CONTENT_POLICY: &str = "default-src 'self'; script-src 'self'; object-src 'none'; frame-ancestors 'none'; base-uri 'self'; form-action 'self'";
pub const TRANSPORT_POLICY: &str = "max-age=31536000";
pub const PERMISSIONS_POLICY: &str = "accelerometer=(), browsing-topics=(), camera=(self), display-capture=(self), geolocation=(), gyroscope=(), hid=(), idle-detection=(), magnetometer=(), microphone=(self), midi=(), payment=(), serial=(), usb=(), xr-spatial-tracking=()";
pub const OPENER_POLICY: &str = "same-origin";
pub static PERMISSIONS_POLICY_HEADER: HeaderName = HeaderName::from_static("permissions-policy");
pub static OPENER_POLICY_HEADER: HeaderName = HeaderName::from_static("cross-origin-opener-policy");
pub const HTTPS_REQUIRED_CODE: i32 = 40030;
pub const HTTPS_REQUIRED: &str =
    "this server only answers over HTTPS, or to clients on its own machine";
const PREFLIGHT_MAX_AGE: Duration = Duration::from_secs(600);
const MAX_ORIGINS: usize = 32;
const ORIGIN_MAX_CHARS: usize = 255;
const DESKTOP_ORIGINS: [&str; 3] = [
    "tauri://localhost",
    "http://tauri.localhost",
    "https://tauri.localhost",
];

const FRAME_DIRECTIVE: &str = "frame-src ";
const FRAME_HOST_MAX_CHARS: usize = 253;

pub fn frame_origin(origin: &str) -> bool {
    origin.strip_prefix("https://").is_some_and(|host| {
        host.len() <= FRAME_HOST_MAX_CHARS
            && host.contains('.')
            && host
                .rsplit('.')
                .next()
                .is_some_and(|top| top.chars().any(|c| c.is_ascii_lowercase()))
            && host.split('.').all(|label| {
                !label.is_empty()
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
            })
    })
}

pub fn ui_content_policy(base: &str, approved: &[String]) -> String {
    let mut origins: Vec<&str> = Vec::new();
    for origin in approved {
        let known = origins.contains(&origin.as_str()) || base.contains(origin.as_str());
        if origins.len() < ACTIVITY_FRAME_ORIGINS_MAX && frame_origin(origin) && !known {
            origins.push(origin);
        }
    }
    if origins.is_empty() {
        return base.to_string();
    }
    base.split("; ")
        .map(|directive| {
            if directive.starts_with(FRAME_DIRECTIVE) {
                format!("{directive} {}", origins.join(" "))
            } else {
                directive.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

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
        matches!(scheme, "http" | "https") && CLEAR_TEXT_HOSTS.contains(&host)
    })
}

impl AllowedOrigins {
    pub fn hosts(&self) -> Vec<String> {
        match self {
            Self::Loopback => Vec::new(),
            Self::Listed(origins) => origins
                .iter()
                .filter_map(|origin| split_origin(origin))
                .map(|(_, host, _)| host.trim_matches(['[', ']']).to_ascii_lowercase())
                .collect(),
        }
    }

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
            if origin.starts_with("http://") && !loopback_origin(&origin) {
                anyhow::bail!(
                    "RCORD_ALLOWED_ORIGINS must list https:// origins (http:// is only accepted for localhost and 127.0.0.1), got {entry:?}"
                );
            }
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

fn authority_of(origin: &str) -> Option<&str> {
    let (_, rest) = origin.split_once("://")?;
    (!rest.is_empty() && !rest.contains(['/', '?', '#', '@'])).then_some(rest)
}

pub fn origin_admitted(policy: &HttpPolicy, headers: &HeaderMap) -> bool {
    websocket_origin_allowed(policy, headers)
}

pub fn websocket_origin_allowed(policy: &HttpPolicy, headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(ORIGIN) else {
        return true;
    };
    let Ok(origin) = origin.to_str() else {
        return false;
    };
    if policy.allowed_origins.allows(origin) {
        return true;
    }
    let host = headers.get(HOST).and_then(|host| host.to_str().ok());
    match (authority_of(origin), host) {
        (Some(authority), Some(host)) => authority.eq_ignore_ascii_case(host.trim()),
        _ => false,
    }
}

fn https_required() -> Response {
    (
        StatusCode::FORBIDDEN,
        Json(ProtoError::new(HTTPS_REQUIRED_CODE, HTTPS_REQUIRED)),
    )
        .into_response()
}

pub async fn require_secure_transport(
    State(policy): State<Arc<HttpPolicy>>,
    req: Request,
    next: Next,
) -> Response {
    let peer = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|ConnectInfo(addr)| addr.ip());
    if policy
        .trusted_proxies
        .ignores_forwarding(peer, req.headers())
        && !IGNORED_FORWARDING_REPORTED.swap(true, Ordering::Relaxed)
    {
        warn!(
            "X-Forwarded-For and X-Forwarded-Proto were ignored: the request did not carry the proxy secret (set RCORD_PROXY_SECRET here and in the proxy, see docs/guide-admin.md)"
        );
    }
    if policy.trusted_proxies.secure_transport(peer, req.headers()) {
        next.run(req).await
    } else {
        https_required()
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
        .expose_headers([
            CONTENT_DISPOSITION,
            RETRY_AFTER,
            HeaderName::from_static("x-rcord-captured-at"),
            HeaderName::from_static(rcord_proto::marketplace::SHA256_HEADER),
        ])
        .max_age(PREFLIGHT_MAX_AGE)
}

pub fn is_open_to_every_site(path: &str) -> bool {
    const PEOPLE: &str = "/api/v1/oauth2/users/@me";
    [
        "/api/v1/oauth2/token",
        "/api/v1/oauth2/token/revoke",
        crate::api::oauth2::METADATA_ROUTE,
        PEOPLE,
    ]
    .contains(&path)
        || path
            .strip_prefix(PEOPLE)
            .is_some_and(|rest| rest.starts_with('/'))
}

pub async fn open_to_every_site(mut req: Request, next: Next) -> Response {
    if !is_open_to_every_site(req.uri().path()) {
        return next.run(req).await;
    }
    let asks_first = req.method() == Method::OPTIONS
        && req.headers().contains_key(ACCESS_CONTROL_REQUEST_METHOD);
    let mut response = if asks_first {
        let mut response = StatusCode::NO_CONTENT.into_response();
        let headers = response.headers_mut();
        headers.insert(
            ACCESS_CONTROL_ALLOW_METHODS,
            HeaderValue::from_static("GET, POST"),
        );
        headers.insert(
            ACCESS_CONTROL_ALLOW_HEADERS,
            HeaderValue::from_static("authorization, content-type"),
        );
        headers.insert(
            ACCESS_CONTROL_MAX_AGE,
            HeaderValue::from(PREFLIGHT_MAX_AGE.as_secs()),
        );
        response
    } else {
        req.headers_mut().remove(ORIGIN);
        req.headers_mut().remove(COOKIE);
        next.run(req).await
    };
    let headers = response.headers_mut();
    headers.remove(ACCESS_CONTROL_ALLOW_CREDENTIALS);
    headers.insert(ACCESS_CONTROL_ALLOW_ORIGIN, HeaderValue::from_static("*"));
    headers.insert(
        ACCESS_CONTROL_EXPOSE_HEADERS,
        HeaderValue::from_static("retry-after, www-authenticate"),
    );
    response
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
    headers
        .entry(PERMISSIONS_POLICY_HEADER.clone())
        .or_insert(HeaderValue::from_static(PERMISSIONS_POLICY));
    headers
        .entry(OPENER_POLICY_HEADER.clone())
        .or_insert(HeaderValue::from_static(OPENER_POLICY));
    if https {
        headers.insert(
            STRICT_TRANSPORT_SECURITY,
            HeaderValue::from_static(TRANSPORT_POLICY),
        );
        secure_cookies(headers);
    }
    response
}

pub fn secure_cookies(headers: &mut HeaderMap) {
    let cookies: Vec<HeaderValue> = headers.get_all(SET_COOKIE).iter().cloned().collect();
    if cookies.is_empty() {
        return;
    }
    headers.remove(SET_COOKIE);
    for cookie in cookies {
        let hardened = match cookie.to_str() {
            Ok(text) if !text.to_ascii_lowercase().contains("; secure") => {
                HeaderValue::from_str(&format!("{text}; Secure")).unwrap_or(cookie)
            }
            _ => cookie,
        };
        headers.append(SET_COOKIE, hardened);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookies_become_secure_behind_https_and_the_policies_stay_restrictive() {
        let mut headers = HeaderMap::new();
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static(
                "rcord_refresh=abc; Path=/api/v1/auth; HttpOnly; SameSite=Strict",
            ),
        );
        headers.append(SET_COOKIE, HeaderValue::from_static("other=1; Secure"));
        secure_cookies(&mut headers);
        let cookies: Vec<&str> = headers
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .collect();
        assert_eq!(cookies.len(), 2);
        assert!(cookies[0].ends_with("; Secure"));
        assert_eq!(cookies[1], "other=1; Secure");
        for denied in [
            "geolocation=()",
            "payment=()",
            "usb=()",
            "browsing-topics=()",
        ] {
            assert!(PERMISSIONS_POLICY.contains(denied), "{denied}");
        }
        for kept in [
            "microphone=(self)",
            "camera=(self)",
            "display-capture=(self)",
        ] {
            assert!(PERMISSIONS_POLICY.contains(kept), "{kept}");
        }
        assert!(!PERMISSIONS_POLICY.contains("autoplay"));
        assert!(!PERMISSIONS_POLICY.contains("fullscreen"));
        assert_eq!(OPENER_POLICY, "same-origin");
    }

    #[test]
    fn the_default_admits_only_local_and_desktop_origins() {
        let origins = AllowedOrigins::default();
        for allowed in [
            "http://127.0.0.1:4173",
            "http://localhost:1420",
            "HTTP://LOCALHOST",
            "https://127.0.0.1",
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
            "http://[::1]:5173",
            "https://[::1]:5173",
        ] {
            assert!(!origins.allows(refused), "{refused}");
        }
        assert!(AllowedOrigins::parse("http://[::1]:5173").is_err());
        assert!(AllowedOrigins::parse("https://[::1]:5173").is_ok());
    }

    #[test]
    fn listed_origins_replace_the_default() {
        let origins = AllowedOrigins::parse(
            " https://Chat.Example.org/ ,https://chat.example.org,https://pi.tailnet.ts.net:8443",
        )
        .expect("origins");
        assert_eq!(
            origins,
            AllowedOrigins::Listed(vec![
                "https://chat.example.org".into(),
                "https://pi.tailnet.ts.net:8443".into()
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
        assert!(AllowedOrigins::Loopback.hosts().is_empty());
        assert_eq!(
            AllowedOrigins::parse("https://Chat.Example.org, https://[::1]:5173")
                .expect("listed")
                .hosts(),
            vec!["chat.example.org".to_string(), "::1".to_string()]
        );
        for invalid in [
            "chat.example.org",
            "ftp://chat.example.org",
            "https://chat.example.org/app",
            "https://chat example.org",
            "https://chat.example.org:99999",
            "*",
            "http://10.0.0.5:8080",
            "http://chat.example.org",
            "https://chat.example.org,http://100.64.0.1:8080",
            "http://localhost.evil.example",
        ] {
            assert!(AllowedOrigins::parse(invalid).is_err(), "{invalid}");
        }
        assert_eq!(
            AllowedOrigins::parse(
                "https://chat.example.org,http://localhost:5173,http://127.0.0.1:4173"
            )
            .expect("local development origins"),
            AllowedOrigins::Listed(vec![
                "https://chat.example.org".into(),
                "http://localhost:5173".into(),
                "http://127.0.0.1:4173".into()
            ])
        );
    }

    fn headers_of(pairs: &[(&'static str, &'static str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, HeaderValue::from_static(value));
        }
        map
    }

    #[test]
    fn websocket_upgrades_accept_native_clients_listed_origins_and_the_same_origin() {
        let default = HttpPolicy::default();
        let listed = HttpPolicy {
            allowed_origins: AllowedOrigins::parse("https://chat.example.org").expect("origins"),
            ..HttpPolicy::default()
        };
        assert!(websocket_origin_allowed(
            &default,
            &headers_of(&[("host", "pi.lan")])
        ));
        assert!(websocket_origin_allowed(
            &default,
            &headers_of(&[
                ("origin", "http://127.0.0.1:4173"),
                ("host", "127.0.0.1:8080")
            ])
        ));
        assert!(websocket_origin_allowed(
            &default,
            &headers_of(&[
                ("origin", "https://pi.tailnet.ts.net"),
                ("host", "pi.tailnet.ts.net")
            ])
        ));
        assert!(websocket_origin_allowed(
            &default,
            &headers_of(&[
                ("origin", "http://tauri.localhost"),
                ("host", "pi.tailnet.ts.net")
            ])
        ));
        assert!(websocket_origin_allowed(
            &listed,
            &headers_of(&[
                ("origin", "https://chat.example.org"),
                ("host", "127.0.0.1:8080")
            ])
        ));
        let refused: [[(&'static str, &'static str); 2]; 4] = [
            [
                ("origin", "https://evil.example"),
                ("host", "pi.tailnet.ts.net"),
            ],
            [("origin", "null"), ("host", "pi.tailnet.ts.net")],
            [
                ("origin", "https://pi.tailnet.ts.net.evil.example"),
                ("host", "pi.tailnet.ts.net"),
            ],
            [
                ("origin", "https://user@pi.tailnet.ts.net"),
                ("host", "pi.tailnet.ts.net"),
            ],
        ];
        for pairs in refused {
            assert!(
                !websocket_origin_allowed(&default, &headers_of(&pairs)),
                "{pairs:?}"
            );
            assert!(
                !websocket_origin_allowed(&listed, &headers_of(&pairs)),
                "{pairs:?}"
            );
        }
        assert!(!websocket_origin_allowed(
            &default,
            &headers_of(&[("origin", "https://evil.example")])
        ));
    }

    #[test]
    fn approved_activity_origins_extend_frame_src_and_nothing_else() {
        let base = crate::app::UI_CONTENT_POLICY;
        assert_eq!(ui_content_policy(base, &[]), base);
        let approved = vec![
            "https://games.example.org".to_string(),
            "https://quiz.example.net".to_string(),
            "https://games.example.org".to_string(),
        ];
        let policy = ui_content_policy(base, &approved);
        assert_eq!(
            policy,
            base.replace(
                "frame-src https://www.youtube-nocookie.com 'self';",
                "frame-src https://www.youtube-nocookie.com 'self' https://games.example.org https://quiz.example.net;"
            )
        );
        assert_eq!(policy.matches("frame-src").count(), 1);
        assert_eq!(policy.split("; ").count(), base.split("; ").count());
        let hostile: Vec<String> = [
            "https:",
            "https://*",
            "https://*.example.org",
            "http://games.example.org",
            "https://games.example.org:8443",
            "https://games.example.org/play",
            "https://games.example.org; script-src *",
            "https://games.example.org 'unsafe-inline'",
            "https://Games.example.org",
            "https://127.0.0.1",
            "https://localhost",
            "https://user@games.example.org",
            "data:",
            "*",
            "",
        ]
        .into_iter()
        .map(str::to_string)
        .collect();
        assert_eq!(ui_content_policy(base, &hostile), base);
        for origin in &hostile {
            assert!(!frame_origin(origin), "{origin}");
        }
        let crowd: Vec<String> = (0..ACTIVITY_FRAME_ORIGINS_MAX + 8)
            .map(|index| format!("https://app{index}.example.org"))
            .collect();
        let crowded = ui_content_policy(base, &crowd);
        assert_eq!(
            crowded.matches(".example.org").count(),
            ACTIVITY_FRAME_ORIGINS_MAX
        );
        assert_eq!(
            ui_content_policy(base, &["https://www.youtube-nocookie.com".to_string()]),
            base
        );
    }
}
