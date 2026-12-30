//! `papyrion-api` — shared HTTP/IPC request & response DTOs and error helpers.
//!
//! All DTOs serialize with `camelCase` field names per `docs/CONTRACTS.md`.
//! The canonical error envelope re-exported here is `papyrion_core::ApiError`:
//! `{ code, message, details?, retryable }`.

pub mod auth;
pub mod error;
pub mod project;
pub mod sync;

pub use auth::{LoginRequest, LoginResponse, RegisterRequest, UserProfile};
pub use error::{
    conflict, conflict_with_details, error_json, forbidden, http_status_for_code, internal,
    not_found, status_for_code, unauthorized, validation, ApiError, ApiErrorExt, DomainError,
    ErrorCode,
};
pub use project::{
    CreateRemoteProjectRequest, FileDeleteResponse, MoveEntryRequest, MoveEntryResponse,
    MovedFileInfo, ProjectTreeResponse, RemoteProjectInfo,
};
pub use sync::{
    BatchPushApplied, BatchPushChange, BatchPushConflict, BatchPushRequest, BatchPushResponse,
    ChangeAction, ChangeLogEntry, ChangesResponse, CommitUploadResponse, FileWriteResponse,
    InitUploadRequest, InitUploadResponse, ServerManifestResponse, UploadStatusResponse,
};
