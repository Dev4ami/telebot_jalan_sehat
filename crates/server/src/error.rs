//! HTTP error mapping.
//!
//! Wraps [`RepoError`] (and a couple of app-level cases) into an axum response
//! with a sensible status code and a small JSON body `{ "error": "..." }`.

use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use jalan_sehat_core::RepoError;
use serde_json::json;

/// Error type returned by handlers.
#[derive(Debug)]
pub enum ApiError {
    Repo(RepoError),
    /// Client sent something invalid (bad batch input, empty field, ...).
    BadRequest(String),
}

impl From<RepoError> for ApiError {
    fn from(e: RepoError) -> Self {
        ApiError::Repo(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self {
            ApiError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            ApiError::Repo(e) => match e {
                RepoError::EventNotFound(_)
                | RepoError::WinNotFound(_)
                | RepoError::HolderNotFound(_)
                | RepoError::TicketByIdNotFound(_)
                | RepoError::TicketNotFound { .. } => (StatusCode::NOT_FOUND, e.to_string()),
                RepoError::DuplicateTicket { .. }
                | RepoError::DuplicateWin { .. }
                | RepoError::HolderInUse(_) => (StatusCode::CONFLICT, e.to_string()),
                RepoError::Backend(_) => {
                    // Don't leak backend internals verbatim in status text, but
                    // do include the message — this dashboard is single-user.
                    (StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
                }
            },
        };
        (status, Json(json!({ "error": msg }))).into_response()
    }
}

/// Handler result alias.
pub type ApiResult<T> = Result<T, ApiError>;
