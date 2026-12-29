use serde_json::json;
use topcoat::context::Cx;
use topcoat::router::StatusCode;
use topcoat::router::content::Json;
use topcoat::router::response::{IntoResponse, Response};

/// Errors that can cross the async/blocking boundary.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    #[error("{0}")]
    BadRequest(String),
    #[error("content exceeds {max} characters")]
    PayloadTooLarge { max: usize },
    #[error("not found")]
    NotFound,
    #[error("database error: {0}")]
    Db(String),
    #[error("telegram error: {0}")]
    Telegram(String),
    #[error("a paste with identical content already exists: {0}")]
    Duplicate(String),
    #[error("internal error: {0}")]
    Internal(String),
}

impl AppError {
    pub fn status(&self) -> StatusCode {
        match self {
            AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
            AppError::PayloadTooLarge { .. } => StatusCode::PAYLOAD_TOO_LARGE,
            AppError::NotFound => StatusCode::NOT_FOUND,
            AppError::Duplicate(_) => StatusCode::CONFLICT,
            AppError::Db(_) | AppError::Telegram(_) | AppError::Internal(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
        }
    }

    pub fn log_if_internal(&self) {
        if self.status() == StatusCode::INTERNAL_SERVER_ERROR {
            tracing::error!(error = %self, "internal error");
        }
    }
}

impl From<teloxide::RequestError> for AppError {
    fn from(e: teloxide::RequestError) -> Self {
        AppError::Telegram(e.to_string())
    }
}

impl From<reqwest::Error> for AppError {
    fn from(e: reqwest::Error) -> Self {
        AppError::Telegram(e.to_string())
    }
}

impl From<redb::DatabaseError> for AppError {
    fn from(e: redb::DatabaseError) -> Self {
        AppError::Db(e.to_string())
    }
}

impl From<redb::TransactionError> for AppError {
    fn from(e: redb::TransactionError) -> Self {
        AppError::Db(e.to_string())
    }
}

impl From<redb::TableError> for AppError {
    fn from(e: redb::TableError) -> Self {
        AppError::Db(e.to_string())
    }
}

impl From<redb::StorageError> for AppError {
    fn from(e: redb::StorageError) -> Self {
        AppError::Db(e.to_string())
    }
}

impl From<redb::CommitError> for AppError {
    fn from(e: redb::CommitError) -> Self {
        AppError::Db(e.to_string())
    }
}

impl From<serde_json::Error> for AppError {
    fn from(e: serde_json::Error) -> Self {
        AppError::Db(e.to_string())
    }
}

/// Plain-text rendering, used by `/p/{id}` and the webhook.
impl IntoResponse for AppError {
    fn into_response(self, cx: &Cx) -> topcoat::Result<Response> {
        self.log_if_internal();
        let status = self.status();
        (status, self.to_string()).into_response(cx)
    }
}

/// JSON rendering, used by `/api/*`.
pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        ApiError(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self, cx: &Cx) -> topcoat::Result<Response> {
        self.0.log_if_internal();
        let status = self.0.status();
        (status, Json(json!({ "error": self.0.to_string() }))).into_response(cx)
    }
}
