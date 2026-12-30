use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_proto::error::{
    BAD_REQUEST_CODE, INTERNAL_CODE, PAYLOAD_TOO_LARGE_CODE, UNAVAILABLE_CODE,
    VOICE_RIGHTS_UNREADABLE, VOICE_RIGHTS_UNREADABLE_CODE, VOICE_SEAT_ENDED, VOICE_SEAT_ENDED_CODE,
};
use rcord_proto::hardening::{
    HASHING_BUSY, HASHING_BUSY_CODE, INVALID_CREDENTIALS, INVALID_CREDENTIALS_CODE, LOGIN_LOCKED,
    LOGIN_LOCKED_CODE, STORAGE_QUOTA_CODE,
};
use rcord_proto::moderation::{TIMED_OUT, TIMED_OUT_CODE};
use rcord_proto::rest::{SlowmodeNotice, VOICE_CHANNEL_FULL, VOICE_CHANNEL_FULL_CODE};
use rcord_proto::security::{MFA_INVALID, MFA_INVALID_CODE, MFA_REQUIRED, MFA_REQUIRED_CODE};
use rcord_proto::ProtoError;

const BUSY_RETRY_SECS: u64 = 2;

#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error(transparent)]
    Proto(#[from] ProtoError),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error("{0}")]
    BadRequest(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("second factor required")]
    MfaRequired,
    #[error("invalid second factor")]
    MfaInvalid,
    #[error("forbidden")]
    Forbidden,
    #[error(transparent)]
    Refused(ProtoError),
    #[error("not found")]
    NotFound,
    #[error("payload too large")]
    PayloadTooLarge,
    #[error("too many requests")]
    TooManyRequests,
    #[error("slowmode, retry in {0} s")]
    Slowmode(u64),
    #[error("too many deletions, retry in {0} s")]
    DeletionsPaced(u64),
    #[error("voice channel is full")]
    VoiceChannelFull,
    #[error("voice seat ended")]
    VoiceSeatEnded,
    #[error("timed out until {0}")]
    TimedOut(i64),
    #[error("service unavailable")]
    Unavailable,
    #[error("voice rights unreadable")]
    VoiceRightsUnreadable,
    #[error("authentication busy")]
    Busy,
    #[error("invalid credentials")]
    InvalidCredentials,
    #[error("locked for {0} s")]
    Locked(i64),
    #[error("{0}")]
    StorageFull(&'static str),
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}

impl AppError {
    pub fn is_failure(&self) -> bool {
        match self {
            AppError::Sqlx(error) => !matches!(error, sqlx::Error::RowNotFound),
            AppError::Anyhow(_)
            | AppError::Unavailable
            | AppError::VoiceRightsUnreadable
            | AppError::Busy => true,
            _ => false,
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        if let AppError::Locked(retry_after) = self {
            let wait = u64::try_from(retry_after.max(1)).unwrap_or(1);
            let mut response = (
                StatusCode::TOO_MANY_REQUESTS,
                Json(ProtoError::new(LOGIN_LOCKED_CODE, LOGIN_LOCKED)),
            )
                .into_response();
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(wait));
            return response;
        }
        let retryable = match &self {
            AppError::Busy => Some((HASHING_BUSY_CODE, HASHING_BUSY)),
            AppError::VoiceRightsUnreadable => {
                Some((VOICE_RIGHTS_UNREADABLE_CODE, VOICE_RIGHTS_UNREADABLE))
            }
            _ => None,
        };
        if let Some((code, message)) = retryable {
            let mut response = (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(ProtoError::new(code, message)),
            )
                .into_response();
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(BUSY_RETRY_SECS));
            return response;
        }
        let paced = match self {
            AppError::Slowmode(retry_after) => Some(SlowmodeNotice::new(retry_after)),
            AppError::DeletionsPaced(retry_after) => Some(SlowmodeNotice::deletions(retry_after)),
            _ => None,
        };
        if let Some(notice) = paced {
            let retry_after = notice.retry_after;
            let mut response = (StatusCode::TOO_MANY_REQUESTS, Json(notice)).into_response();
            response
                .headers_mut()
                .insert(RETRY_AFTER, HeaderValue::from(retry_after));
            return response;
        }
        let (status, err) = match &self {
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, ProtoError::unauthorized()),
            AppError::MfaRequired => (
                StatusCode::UNAUTHORIZED,
                ProtoError::new(MFA_REQUIRED_CODE, MFA_REQUIRED),
            ),
            AppError::MfaInvalid => (
                StatusCode::UNAUTHORIZED,
                ProtoError::new(MFA_INVALID_CODE, MFA_INVALID),
            ),
            AppError::Forbidden => (StatusCode::FORBIDDEN, ProtoError::forbidden()),
            AppError::Refused(e) => (StatusCode::FORBIDDEN, e.clone()),
            AppError::VoiceChannelFull => (
                StatusCode::FORBIDDEN,
                ProtoError::new(VOICE_CHANNEL_FULL_CODE, VOICE_CHANNEL_FULL),
            ),
            AppError::VoiceSeatEnded => (
                StatusCode::CONFLICT,
                ProtoError::new(VOICE_SEAT_ENDED_CODE, VOICE_SEAT_ENDED),
            ),
            AppError::TimedOut(until) => (
                StatusCode::FORBIDDEN,
                ProtoError::new(TIMED_OUT_CODE, format!("{TIMED_OUT} until {until}")),
            ),
            AppError::NotFound => (StatusCode::NOT_FOUND, ProtoError::not_found()),
            AppError::PayloadTooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                ProtoError::new(PAYLOAD_TOO_LARGE_CODE, "payload too large"),
            ),
            AppError::TooManyRequests => {
                (StatusCode::TOO_MANY_REQUESTS, ProtoError::rate_limited())
            }
            AppError::InvalidCredentials => (
                StatusCode::UNAUTHORIZED,
                ProtoError::new(INVALID_CREDENTIALS_CODE, INVALID_CREDENTIALS),
            ),
            AppError::StorageFull(message) => (
                StatusCode::PAYLOAD_TOO_LARGE,
                ProtoError::new(STORAGE_QUOTA_CODE, *message),
            ),
            AppError::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                ProtoError::new(UNAVAILABLE_CODE, "service unavailable"),
            ),
            AppError::Proto(e) => (StatusCode::BAD_REQUEST, e.clone()),
            AppError::BadRequest(msg) => (
                StatusCode::BAD_REQUEST,
                ProtoError::new(BAD_REQUEST_CODE, msg),
            ),
            AppError::Sqlx(sqlx::Error::RowNotFound) => {
                (StatusCode::NOT_FOUND, ProtoError::not_found())
            }
            _ => {
                crate::metrics::server_error();
                tracing::error!(error = %self, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ProtoError::new(INTERNAL_CODE, "internal error"),
                )
            }
        };
        (status, Json(err)).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;
    use rcord_proto::rest::SLOWMODE_CODE;

    #[tokio::test]
    async fn slowmode_answers_429_with_the_wait_in_the_body_and_the_header() {
        let response = AppError::Slowmode(7).into_response();
        assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
        assert_eq!(
            response
                .headers()
                .get(RETRY_AFTER)
                .map(HeaderValue::as_bytes),
            Some(b"7".as_slice())
        );
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .expect("body");
        let notice: SlowmodeNotice = serde_json::from_slice(&body).expect("slowmode notice");
        assert_eq!(notice.code, SLOWMODE_CODE);
        assert_eq!(notice.retry_after, 7);
    }

    #[tokio::test]
    async fn a_full_voice_channel_is_a_403_with_its_own_code() {
        let response = AppError::VoiceChannelFull.into_response();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .expect("body");
        let error: ProtoError = serde_json::from_slice(&body).expect("error");
        assert_eq!(error.code, VOICE_CHANNEL_FULL_CODE);
    }

    #[tokio::test]
    async fn rights_that_cannot_be_read_are_a_503_to_retry_and_never_a_refusal() {
        let failure = AppError::VoiceRightsUnreadable;
        assert!(failure.is_failure());
        let response = failure.into_response();
        assert_eq!(response.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert!(response.headers().contains_key(RETRY_AFTER));
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .expect("body");
        let error: ProtoError = serde_json::from_slice(&body).expect("error");
        assert_eq!(error.code, VOICE_RIGHTS_UNREADABLE_CODE);
    }

    #[tokio::test]
    async fn a_timed_out_member_gets_a_403_naming_the_end_of_the_timeout() {
        let response = AppError::TimedOut(1_900_000_000).into_response();
        assert_eq!(response.status(), StatusCode::FORBIDDEN);
        let body = axum::body::to_bytes(response.into_body(), 1024)
            .await
            .expect("body");
        let error: ProtoError = serde_json::from_slice(&body).expect("error");
        assert_eq!(error.code, TIMED_OUT_CODE);
        assert!(error.message.ends_with("1900000000"));
    }
}
