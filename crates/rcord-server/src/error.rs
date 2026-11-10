use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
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
    #[error("not found")]
    NotFound,
    #[error(transparent)]
    Anyhow(#[from] anyhow::Error),
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, err) = match &self {
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, ProtoError::unauthorized()),
            AppError::NotFound => (StatusCode::NOT_FOUND, ProtoError::not_found()),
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
