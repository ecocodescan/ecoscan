//! Centralized typed error definitions mapped cleanly to JSON responses.
//!
//! Error bodies expose `{ code, message, status, requestId }` so both the
//! frontend `EcoScanApiClient` (`ApiError`) and Schemathesis contract checks
//! receive consistent, non-leaking `application/json` payloads.

use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tracing::{error, warn};
use utoipa::ToSchema;

tokio::task_local! {pub static REQUEST_ID:String;}

/// Standard JSON error payload returned by all API endpoints.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ErrorResponse {
    /// Machine-readable error code (e.g. `VALIDATION_ERROR`, `NOT_FOUND`, `UNAUTHORIZED`).
    pub code: String,
    /// Human-readable diagnostic summary safe for client display.
    pub message: String,
    /// HTTP status code echoed for convenience.
    pub status: u16,
    /// Correlation trace/request ID propagated via `X-Request-Id` / Cloud Trace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

/// Domain, validation, security, and infrastructure error variants.
#[derive(Debug, Error)]
pub enum AppError {
    #[error("validation failed: {0}")]
    Validation(String),

    #[error("bad request: {0}")]
    BadRequest(String),

    #[error("authentication required: {0}")]
    Unauthorized(String),

    #[error("access forbidden: {0}")]
    Forbidden(String),

    #[error("resource not found: {0}")]
    NotFound(String),

    #[error("conflict: {0}")]
    Conflict(String),

    #[error("rate limit exceeded")]
    RateLimited,

    #[error("service overloaded or queue full")]
    ServiceUnavailable(String),

    #[error("internal database error")]
    Database(#[from] sqlx::Error),

    #[error("internal server error")]
    Internal(String),
}

impl AppError {
    /// Maps this error to its HTTP status code, stable code string, and safe client message.
    pub fn to_http_parts(&self) -> (StatusCode, &'static str, String) {
        match self {
            Self::Validation(msg) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                "VALIDATION_ERROR",
                msg.clone(),
            ),
            Self::BadRequest(msg) => (StatusCode::BAD_REQUEST, "BAD_REQUEST", msg.clone()),
            Self::Unauthorized(msg) => (StatusCode::UNAUTHORIZED, "UNAUTHORIZED", msg.clone()),
            Self::Forbidden(msg) => (StatusCode::FORBIDDEN, "FORBIDDEN", msg.clone()),
            Self::NotFound(msg) => (StatusCode::NOT_FOUND, "NOT_FOUND", msg.clone()),
            Self::Conflict(msg) => (StatusCode::CONFLICT, "CONFLICT", msg.clone()),
            Self::RateLimited => (
                StatusCode::TOO_MANY_REQUESTS,
                "RATE_LIMITED",
                "Too many requests; retry after backoff".to_string(),
            ),
            Self::ServiceUnavailable(msg) => (
                StatusCode::SERVICE_UNAVAILABLE,
                "SERVICE_UNAVAILABLE",
                msg.clone(),
            ),
            Self::Database(err) => {
                // Map well-known Postgres SQLSTATEs cleanly instead of returning 500
                if let Some(db_err) = err.as_database_error() {
                    if let Some(code) = db_err.code() {
                        match code.as_ref() {
                            "23505" => {
                                return (
                                    StatusCode::CONFLICT,
                                    "CONFLICT",
                                    "Resource with identical unique key already exists".to_string(),
                                );
                            }
                            "23503" | "23514" | "22001" | "22P02" => {
                                return (
                                    StatusCode::BAD_REQUEST,
                                    "BAD_REQUEST",
                                    "Request violates schema reference or domain constraint"
                                        .to_string(),
                                );
                            }
                            "57014" => {
                                return (
                                    StatusCode::SERVICE_UNAVAILABLE,
                                    "QUERY_TIMEOUT",
                                    "Database query exceeded statement timeout".to_string(),
                                );
                            }
                            _ => {}
                        }
                    }
                }
                error!(sqlstate=?err.as_database_error().and_then(|e|e.code()), "PostgreSQL execution failure");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "DATABASE_ERROR",
                    "Internal persistence error".to_string(),
                )
            }
            Self::Internal(_) => {
                error!("Internal application error");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "Internal server error".to_string(),
                )
            }
        }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let (status, code, message) = self.to_http_parts();
        if status.is_client_error() {
            warn!(status = status.as_u16(), code, "Client request rejected");
        }
        let payload = ErrorResponse {
            code: code.to_string(),
            message,
            status: status.as_u16(),
            request_id: REQUEST_ID.try_with(Clone::clone).ok(),
        };
        (status, Json(payload)).into_response()
    }
}

/// Convenience result alias used across services and handlers.
pub type AppResult<T> = Result<T, AppError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_errors_to_expected_http_codes_without_leaking_internals() {
        let (st, code, msg) = AppError::NotFound("Team 99 missing".into()).to_http_parts();
        assert_eq!(st, StatusCode::NOT_FOUND);
        assert_eq!(code, "NOT_FOUND");
        assert_eq!(msg, "Team 99 missing");

        let (st, code, msg) = AppError::Internal("secret stack trace".into()).to_http_parts();
        assert_eq!(st, StatusCode::INTERNAL_SERVER_ERROR);
        assert_eq!(code, "INTERNAL_ERROR");
        assert_eq!(msg, "Internal server error");
    }
}
