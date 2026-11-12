use crate::middleware::client_ip::{approximate, ClientIp};
use axum::extract::FromRequestParts;
use axum::http::header::USER_AGENT;
use axum::http::request::Parts;
use std::convert::Infallible;

const USER_AGENT_MAX_CHARS: usize = 256;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SessionContext {
    pub user_agent: Option<String>,
    pub ip_addr: Option<String>,
}

pub fn clean_user_agent(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|c| !c.is_control())
        .take(USER_AGENT_MAX_CHARS)
        .collect();
    let cleaned = cleaned.trim();
    (!cleaned.is_empty()).then(|| cleaned.to_string())
}

impl<S: Send + Sync> FromRequestParts<S> for SessionContext {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        let user_agent = parts
            .headers
            .get(USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .and_then(clean_user_agent);
        let ip_addr = parts
            .extensions
            .get::<ClientIp>()
            .and_then(|ClientIp(ip)| *ip)
            .map(approximate);
        Ok(Self {
            user_agent,
            ip_addr,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::http::Request;

    #[tokio::test]
    async fn the_context_keeps_a_bounded_agent_and_an_approximate_address() {
        let request = Request::builder()
            .header(USER_AGENT, format!("Mozilla/5.0\t{}", "x".repeat(400)))
            .body(())
            .expect("request");
        let (mut parts, ()) = request.into_parts();
        parts
            .extensions
            .insert(ClientIp(Some("198.51.100.77".parse().expect("ip"))));
        let context = SessionContext::from_request_parts(&mut parts, &())
            .await
            .expect("infallible");
        let agent = context.user_agent.expect("agent");
        assert!(agent.starts_with("Mozilla/5.0x"));
        assert_eq!(agent.chars().count(), USER_AGENT_MAX_CHARS);
        assert_eq!(context.ip_addr.as_deref(), Some("198.51.100.0/24"));

        let (mut bare, ()) = Request::builder().body(()).expect("request").into_parts();
        assert_eq!(
            SessionContext::from_request_parts(&mut bare, &())
                .await
                .expect("infallible"),
            SessionContext::default()
        );
        assert_eq!(clean_user_agent("  \u{7}  "), None);
    }
}
