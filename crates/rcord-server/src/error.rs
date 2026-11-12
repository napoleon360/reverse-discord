use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use rcord_proto::security::{MFA_INVALID, MFA_INVALID_CODE, MFA_REQUIRED, MFA_REQUIRED_CODE};
use rcord_proto::ProtoError;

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
    #[error("not found")]
    NotFound,
    #[error("payload too large")]
    PayloadTooLarge,
    #[error("too many requests")]
    TooManyRequests,
    #[error("service unavailable")]
    Unavailable,
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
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
            AppError::NotFound => (StatusCode::NOT_FOUND, ProtoError::not_found()),
            AppError::PayloadTooLarge => (
                StatusCode::PAYLOAD_TOO_LARGE,
                ProtoError::new(40013, "payload too large"),
            ),
            AppError::TooManyRequests => {
                (StatusCode::TOO_MANY_REQUESTS, ProtoError::rate_limited())
            }
            AppError::Unavailable => (
                StatusCode::SERVICE_UNAVAILABLE,
                ProtoError::new(50003, "service unavailable"),
            ),
            AppError::Proto(e) => (StatusCode::BAD_REQUEST, e.clone()),
            AppError::BadRequest(msg) => (StatusCode::BAD_REQUEST, ProtoError::new(40000, msg)),
            AppError::Sqlx(sqlx::Error::RowNotFound) => {
                (StatusCode::NOT_FOUND, ProtoError::not_found())
            }
            _ => {
                tracing::error!(error = %self, "internal error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    ProtoError::new(50000, "internal error"),
                )
            }
        };
        (status, Json(err)).into_response()
    }
}

pub type AppResult<T> = Result<T, AppError>;
