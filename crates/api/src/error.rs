//! Unified API error envelope helpers (`docs/CONTRACTS.md §1.7`).
//!
//! The canonical struct is `papyrion_core::ApiError` and is re-exported here so
//! that Rust callers have a single type across IPC and HTTP boundaries. Because
//! inherent methods cannot be added to a foreign type, HTTP status mapping and
//! convenience constructors are exposed via [`ApiErrorExt`] and free functions.

use serde_json::{Map, Value};

pub use papyrion_core::{ApiError, DomainError, ErrorCode};

/// Maps a stable [`ErrorCode`] to its HTTP status code.
pub fn http_status_for_code(code: ErrorCode) -> u16 {
    match code {
        ErrorCode::ValidationError => 400,
        ErrorCode::PathOutsideProject => 400,
        ErrorCode::NotFound => 404,
        ErrorCode::AlreadyExists => 409,
        ErrorCode::Conflict => 409,
        ErrorCode::InvalidFrontmatter => 400,
        ErrorCode::Unauthorized => 401,
        ErrorCode::Forbidden => 403,
        ErrorCode::StorageIoError => 500,
        ErrorCode::ExportError => 500,
        ErrorCode::SyncError => 500,
        ErrorCode::InternalError => 500,
    }
}

/// Alias for [`http_status_for_code`].
pub fn status_for_code(code: ErrorCode) -> u16 {
    http_status_for_code(code)
}

/// Extension helpers for the re-exported [`ApiError`].
pub trait ApiErrorExt {
    /// HTTP status code corresponding to this error's [`ErrorCode`].
    fn http_status(&self) -> u16;
    /// Serializes the error envelope `{ code, message, details?, retryable }`.
    fn to_json_value(&self) -> Value;
    /// Serializes the error envelope as a JSON string.
    fn to_json_string(&self) -> String;
}

impl ApiErrorExt for ApiError {
    fn http_status(&self) -> u16 {
        http_status_for_code(self.code)
    }

    fn to_json_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or_else(|_| {
            let mut map = Map::new();
            map.insert(
                "code".to_string(),
                Value::String(self.code.as_str().to_string()),
            );
            map.insert("message".to_string(), Value::String(self.message.clone()));
            map.insert("retryable".to_string(), Value::Bool(self.retryable));
            Value::Object(map)
        })
    }

    fn to_json_string(&self) -> String {
        serde_json::to_string(self).unwrap_or_else(|_| {
            format!(
                "{{\"code\":\"{}\",\"message\":\"serialization error\",\"retryable\":{}}}",
                self.code.as_str(),
                self.retryable
            )
        })
    }
}

fn make(code: ErrorCode, message: impl Into<String>) -> ApiError {
    ApiError::new(code, message, code.is_retryable())
}

/// `VALIDATION_ERROR` (HTTP 400).
pub fn validation(message: impl Into<String>) -> ApiError {
    make(ErrorCode::ValidationError, message)
}

/// `NOT_FOUND` (HTTP 404).
pub fn not_found(message: impl Into<String>) -> ApiError {
    make(ErrorCode::NotFound, message)
}

/// `UNAUTHORIZED` (HTTP 401).
pub fn unauthorized(message: impl Into<String>) -> ApiError {
    make(ErrorCode::Unauthorized, message)
}

/// `FORBIDDEN` (HTTP 403).
pub fn forbidden(message: impl Into<String>) -> ApiError {
    make(ErrorCode::Forbidden, message)
}

/// `CONFLICT` (HTTP 409) without details.
pub fn conflict(message: impl Into<String>) -> ApiError {
    make(ErrorCode::Conflict, message)
}

/// `CONFLICT` (HTTP 409) with arbitrary structured details.
pub fn conflict_with_details(message: impl Into<String>, details: Map<String, Value>) -> ApiError {
    make(ErrorCode::Conflict, message).with_details(details)
}

/// `INTERNAL_ERROR` (HTTP 500).
pub fn internal(message: impl Into<String>) -> ApiError {
    make(ErrorCode::InternalError, message)
}

/// Serializes an [`ApiError`] into the canonical JSON error envelope string.
pub fn error_json(err: &ApiError) -> String {
    err.to_json_string()
}
