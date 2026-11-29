use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;

/// Errors rendered as `{ "error": { "code", "message" } }` per API contract.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("not found")]
    NotFound,
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden")]
    Forbidden,
    #[error("{1}")]
    ForbiddenCode(&'static str, String),
    #[error("{1}")]
    BadRequest(&'static str, String),
    #[error("{1}")]
    Unprocessable(&'static str, String),
    #[error("{1}")]
    Conflict(&'static str, String),
    #[error("too many requests")]
    TooMany,
    /// 503 — e.g. the store is paused (PLAN 66).
    #[error("{1}")]
    Unavailable(&'static str, String),
    #[error(transparent)]
    Db(#[from] sqlx::Error),
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

pub type AppResult<T> = Result<T, AppError>;

impl AppError {
    pub fn bad(code: &'static str, msg: impl Into<String>) -> Self {
        Self::BadRequest(code, msg.into())
    }
    pub fn unprocessable(code: &'static str, msg: impl Into<String>) -> Self {
        Self::Unprocessable(code, msg.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, message) = match &self {
            AppError::NotFound => (StatusCode::NOT_FOUND, "not_found", "Not found".to_string()),
            AppError::Unauthorized => (StatusCode::UNAUTHORIZED, "unauthorized", "Sign in required".into()),
            AppError::Forbidden => (StatusCode::FORBIDDEN, "forbidden", "Not allowed".into()),
            AppError::ForbiddenCode(c, m) => (StatusCode::FORBIDDEN, *c, m.clone()),
            AppError::BadRequest(c, m) => (StatusCode::BAD_REQUEST, *c, m.clone()),
            AppError::Unprocessable(c, m) => (StatusCode::UNPROCESSABLE_ENTITY, *c, m.clone()),
            AppError::Conflict(c, m) => (StatusCode::CONFLICT, *c, m.clone()),
            AppError::Unavailable(c, m) => (StatusCode::SERVICE_UNAVAILABLE, *c, m.clone()),
            AppError::TooMany => {
                (StatusCode::TOO_MANY_REQUESTS, "rate_limited", "Too many attempts, try again shortly".into())
            }
            AppError::Db(sqlx::Error::RowNotFound) => (StatusCode::NOT_FOUND, "not_found", "Not found".into()),
            AppError::Db(sqlx::Error::Database(d)) if d.code().as_deref() == Some("23505") => {
                (StatusCode::CONFLICT, "duplicate", "Already exists".into())
            }
            AppError::Db(e) => {
                tracing::error!(error = %e, "database error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong".into())
            }
            AppError::Other(e) => {
                tracing::error!(error = %e, "internal error");
                (StatusCode::INTERNAL_SERVER_ERROR, "internal", "Something went wrong".into())
            }
        };
        (status, Json(json!({"error": {"code": code, "message": message}}))).into_response()
    }
}
