use super::generate_token;
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::FromRequestParts;
use axum::http::header::{AUTHORIZATION, CACHE_CONTROL, PRAGMA, RETRY_AFTER, WWW_AUTHENTICATE};
use axum::http::request::Parts;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_db::repos::{oauth, sessions};
use rcord_proto::e2ee::encode_base64url;
use rcord_proto::ids::UserId;
use rcord_proto::oauth::{
    is_oauth_token, OauthFailure, OauthScope, OauthScopes, OAUTH_ACCESS_PREFIX,
    OAUTH_REFRESH_PREFIX, OAUTH_SECRET_PREFIX,
};
use sha2::{Digest, Sha256};
use std::time::Duration;

const FAMILY_CHARS: usize = 32;
const SECRET_CHARS: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OauthError {
    pub status: StatusCode,
    pub error: &'static str,
    pub description: &'static str,
    challenge: Option<&'static str>,
    retry_after: Option<u64>,
}

impl OauthError {
    pub const fn new(status: StatusCode, error: &'static str, description: &'static str) -> Self {
        Self {
            status,
            error,
            description,
            challenge: None,
            retry_after: None,
        }
    }

    pub const fn request(description: &'static str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "invalid_request", description)
    }

    pub const fn grant() -> Self {
        Self::new(
            StatusCode::BAD_REQUEST,
            "invalid_grant",
            "the code or the refresh token is unknown, expired, already used, or was given for another request",
        )
    }

    pub const fn client() -> Self {
        Self {
            challenge: Some("Basic realm=\"rcord\""),
            ..Self::new(
                StatusCode::UNAUTHORIZED,
                "invalid_client",
                "unknown client or wrong client authentication",
            )
        }
    }

    pub const fn token() -> Self {
        Self {
            challenge: Some("Bearer realm=\"rcord\", error=\"invalid_token\""),
            ..Self::new(
                StatusCode::UNAUTHORIZED,
                "invalid_token",
                "the access token is unknown, expired or revoked",
            )
        }
    }

    pub const fn scope() -> Self {
        Self {
            challenge: Some("Bearer realm=\"rcord\", error=\"insufficient_scope\""),
            ..Self::new(
                StatusCode::FORBIDDEN,
                "insufficient_scope",
                "this access does not include that right",
            )
        }
    }

    pub fn paced(wait: Duration) -> Self {
        Self {
            retry_after: Some(wait.as_secs().saturating_add(1)),
            ..Self::new(
                StatusCode::TOO_MANY_REQUESTS,
                "temporarily_unavailable",
                "too many failed attempts from this address for this client",
            )
        }
    }
}

impl From<sqlx::Error> for OauthError {
    fn from(error: sqlx::Error) -> Self {
        tracing::error!(%error, "authorization server unavailable");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "server_error",
            "the request could not be handled",
        )
    }
}

impl IntoResponse for OauthError {
    fn into_response(self) -> Response {
        let mut response = (
            self.status,
            Json(OauthFailure {
                error: self.error.to_string(),
                error_description: self.description.to_string(),
            }),
        )
            .into_response();
        let headers = response.headers_mut();
        never_stored(headers);
        if let Some(challenge) = self.challenge {
            headers.insert(WWW_AUTHENTICATE, HeaderValue::from_static(challenge));
        }
        if let Some(seconds) = self.retry_after {
            headers.insert(RETRY_AFTER, HeaderValue::from(seconds));
        }
        response
    }
}

pub fn never_stored(headers: &mut HeaderMap) {
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(PRAGMA, HeaderValue::from_static("no-cache"));
}

pub struct FreshTokens {
    pub access: String,
    pub refresh: String,
    pub access_hash: String,
    pub refresh_hash: String,
    pub family_hash: String,
}

impl FreshTokens {
    pub fn issue() -> Self {
        Self::within(&generate_token()[..FAMILY_CHARS])
    }

    pub fn within(family: &str) -> Self {
        let access = format!("{OAUTH_ACCESS_PREFIX}{}", generate_token());
        let refresh = format!("{OAUTH_REFRESH_PREFIX}{family}{}", generate_token());
        Self {
            access_hash: sessions::token_hash(&access),
            refresh_hash: sessions::token_hash(&refresh),
            family_hash: sessions::token_hash(family),
            access,
            refresh,
        }
    }
}

pub fn family_of(refresh: &str) -> Option<&str> {
    let body = refresh.strip_prefix(OAUTH_REFRESH_PREFIX)?;
    let whole = body.len() == FAMILY_CHARS + SECRET_CHARS
        && body.bytes().all(|byte| byte.is_ascii_hexdigit());
    whole.then(|| &body[..FAMILY_CHARS])
}

pub fn fresh_client_secret() -> String {
    format!("{OAUTH_SECRET_PREFIX}{}", generate_token())
}

pub fn challenge_of(verifier: &str) -> String {
    encode_base64url(&Sha256::digest(verifier.as_bytes()))
}

fn now() -> i64 {
    i64::try_from(AppState::now_secs()).unwrap_or(i64::MAX)
}

pub async fn refusal(state: &AppState, token: &str) -> Result<Option<AppError>, AppError> {
    if !is_oauth_token(token) {
        return Ok(None);
    }
    let presented = sessions::token_hash(token);
    let family = family_of(token).map(sessions::token_hash);
    let refresh = family.as_deref().map(|family| (family, presented.as_str()));
    let alive = oauth::is_alive(&state.db.pool, &presented, refresh, now()).await?;
    Ok(Some(if alive {
        AppError::Forbidden
    } else {
        AppError::Unauthorized
    }))
}

#[derive(Clone, Debug)]
pub struct OauthCaller {
    pub user_id: UserId,
    pub scopes: OauthScopes,
    pub email: Option<String>,
}

impl OauthCaller {
    pub fn require(&self, scope: OauthScope) -> Result<(), OauthError> {
        if self.scopes.has(scope) {
            Ok(())
        } else {
            Err(OauthError::scope())
        }
    }
}

impl FromRequestParts<AppState> for OauthCaller {
    type Rejection = OauthError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .filter(|token| token.starts_with(OAUTH_ACCESS_PREFIX))
            .ok_or_else(OauthError::token)?;
        let access = oauth::access(&state.db.pool, &sessions::token_hash(token), now())
            .await?
            .ok_or_else(OauthError::token)?;
        Ok(Self {
            user_id: access.user_id,
            scopes: access.scopes,
            email: access.email,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_carry_their_kind_and_only_a_refresh_token_names_its_family() {
        let first = FreshTokens::issue();
        let family = family_of(&first.refresh).expect("family").to_string();
        let second = FreshTokens::within(&family);
        assert_eq!(first.family_hash, second.family_hash);
        assert_ne!(first.refresh, second.refresh);
        assert_ne!(first.access, second.access);
        assert_eq!(first.access_hash, sessions::token_hash(&first.access));
        assert_eq!(second.refresh_hash, sessions::token_hash(&second.refresh));
        assert!(is_oauth_token(&first.access) && is_oauth_token(&first.refresh));
        assert_eq!(family_of(&first.access), None);
        assert_eq!(family_of(&first.refresh[..first.refresh.len() - 1]), None);
        assert_eq!(family_of("rcord_ort_é"), None);
        assert!(!is_oauth_token(&fresh_client_secret()));
    }

    #[test]
    fn the_challenge_is_the_one_of_rfc_7636() {
        assert_eq!(
            challenge_of("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }
}
