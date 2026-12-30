use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

/// Stable error codes shared across Tauri IPC and HTTP APIs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ErrorCode {
    ValidationError,
    PathOutsideProject,
    NotFound,
    AlreadyExists,
    Conflict,
    InvalidFrontmatter,
    Unauthorized,
    Forbidden,
    StorageIoError,
    ExportError,
    SyncError,
    InternalError,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorCode::ValidationError => "VALIDATION_ERROR",
            ErrorCode::PathOutsideProject => "PATH_OUTSIDE_PROJECT",
            ErrorCode::NotFound => "NOT_FOUND",
            ErrorCode::AlreadyExists => "ALREADY_EXISTS",
            ErrorCode::Conflict => "CONFLICT",
            ErrorCode::InvalidFrontmatter => "INVALID_FRONTMATTER",
            ErrorCode::Unauthorized => "UNAUTHORIZED",
            ErrorCode::Forbidden => "FORBIDDEN",
            ErrorCode::StorageIoError => "STORAGE_IO_ERROR",
            ErrorCode::ExportError => "EXPORT_ERROR",
            ErrorCode::SyncError => "SYNC_ERROR",
            ErrorCode::InternalError => "INTERNAL_ERROR",
        }
    }

    pub fn is_retryable(self) -> bool {
        matches!(
            self,
            ErrorCode::StorageIoError | ErrorCode::SyncError | ErrorCode::InternalError
        )
    }
}

/// Domain-level error used inside every Rust crate.
#[derive(Debug, Clone, Error)]
pub enum DomainError {
    #[error("validation error: {0}")]
    Validation(String),

    #[error("path outside project: {0}")]
    PathOutsideProject(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("already exists: {0}")]
    AlreadyExists(String),

    #[error("conflict on {path}: expected {expected_sha256}, found {actual_sha256}")]
    Conflict {
        path: String,
        expected_sha256: String,
        actual_sha256: String,
    },

    #[error("invalid frontmatter: {0}")]
    InvalidFrontmatter(String),

    #[error("unauthorized: {0}")]
    Unauthorized(String),

    #[error("forbidden: {0}")]
    Forbidden(String),

    #[error("storage I/O error: {0}")]
    Io(String),

    #[error("export error: {0}")]
    Export(String),

    #[error("sync error: {0}")]
    Sync(String),

    #[error("internal error: {0}")]
    Internal(String),
}

impl DomainError {
    pub fn code(&self) -> ErrorCode {
        match self {
            DomainError::Validation(_) => ErrorCode::ValidationError,
            DomainError::PathOutsideProject(_) => ErrorCode::PathOutsideProject,
            DomainError::NotFound(_) => ErrorCode::NotFound,
            DomainError::AlreadyExists(_) => ErrorCode::AlreadyExists,
            DomainError::Conflict { .. } => ErrorCode::Conflict,
            DomainError::InvalidFrontmatter(_) => ErrorCode::InvalidFrontmatter,
            DomainError::Unauthorized(_) => ErrorCode::Unauthorized,
            DomainError::Forbidden(_) => ErrorCode::Forbidden,
            DomainError::Io(_) => ErrorCode::StorageIoError,
            DomainError::Export(_) => ErrorCode::ExportError,
            DomainError::Sync(_) => ErrorCode::SyncError,
            DomainError::Internal(_) => ErrorCode::InternalError,
        }
    }

    pub fn retryable(&self) -> bool {
        self.code().is_retryable()
    }

    pub fn details(&self) -> Option<Map<String, Value>> {
        match self {
            DomainError::Conflict {
                path,
                expected_sha256,
                actual_sha256,
            } => {
                let mut map = Map::new();
                map.insert("path".to_string(), Value::String(path.clone()));
                map.insert(
                    "expectedSha256".to_string(),
                    Value::String(expected_sha256.clone()),
                );
                map.insert(
                    "actualSha256".to_string(),
                    Value::String(actual_sha256.clone()),
                );
                Some(map)
            }
            _ => None,
        }
    }

    pub fn io(context: impl AsRef<str>, err: std::io::Error) -> Self {
        DomainError::Io(format!("{}: {err}", context.as_ref()))
    }
}

impl From<std::io::Error> for DomainError {
    fn from(err: std::io::Error) -> Self {
        DomainError::Io(err.to_string())
    }
}

/// Unified API / IPC error envelope (`docs/CONTRACTS.md §1.7`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Map<String, Value>>,
    pub retryable: bool,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>, retryable: bool) -> Self {
        Self {
            code,
            message: message.into(),
            details: None,
            retryable,
        }
    }

    pub fn with_details(mut self, details: Map<String, Value>) -> Self {
        self.details = Some(details);
        self
    }
}

impl From<DomainError> for ApiError {
    fn from(err: DomainError) -> Self {
        Self {
            code: err.code(),
            message: err.to_string(),
            details: err.details(),
            retryable: err.retryable(),
        }
    }
}
