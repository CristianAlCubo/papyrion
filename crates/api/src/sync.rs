//! Sync, file-write and resumable-upload DTOs (`docs/SYNC_PROTOCOL.md`).

use chrono::{DateTime, Utc};
use papyrion_core::FileManifestEntry;
use serde::{Deserialize, Serialize};

/// Response of `GET /api/v1/projects/:id/sync/manifest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerManifestResponse {
    pub server_rev: u64,
    pub files: Vec<FileManifestEntry>,
}

/// Kind of mutation recorded in the project change log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeAction {
    Upsert,
    Delete,
}

impl ChangeAction {
    pub fn as_str(self) -> &'static str {
        match self {
            ChangeAction::Upsert => "upsert",
            ChangeAction::Delete => "delete",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "upsert" => Some(ChangeAction::Upsert),
            "delete" => Some(ChangeAction::Delete),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeLogEntry {
    pub rev: u64,
    pub path: String,
    pub action: ChangeAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub size_bytes: u64,
    pub updated_at: DateTime<Utc>,
}

/// Response of `GET /api/v1/projects/:id/sync/changes?sinceRev=N`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangesResponse {
    pub server_rev: u64,
    pub changes: Vec<ChangeLogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitUploadRequest {
    pub path: String,
    pub total_bytes: u64,
    pub expected_sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_base_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitUploadResponse {
    pub upload_id: String,
    pub chunk_size: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UploadStatusResponse {
    pub upload_id: String,
    pub path: String,
    pub total_bytes: u64,
    pub received_bytes: u64,
    pub chunk_size: u64,
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CommitUploadResponse {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub rev: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileWriteResponse {
    pub path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub rev: u64,
    pub modified_at: DateTime<Utc>,
}

/// A single change inside a `POST /sync/batch` request.
///
/// `upsert` requires `contentBase64` (standard base64 of the raw file bytes).
/// `delete` ignores `contentBase64`. Both optionally carry `expectedBaseSha256`
/// for optimistic concurrency (matching `If-Match` semantics; use the empty
/// string to mean "file must not exist yet").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPushChange {
    pub path: String,
    pub action: ChangeAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_base64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_base_sha256: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPushRequest {
    pub changes: Vec<BatchPushChange>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPushConflict {
    pub path: String,
    pub expected_sha256: String,
    pub actual_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPushApplied {
    pub path: String,
    pub action: ChangeAction,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub size_bytes: u64,
    pub rev: u64,
}

/// Response of `POST /api/v1/projects/:id/sync/batch`.
///
/// If any change in the batch conflicts, the server applies **none** of them and
/// returns HTTP `409 Conflict` with `code = CONFLICT` and
/// `details.conflicts = [{ path, expectedSha256, actualSha256 }]`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BatchPushResponse {
    pub server_rev: u64,
    pub applied: Vec<BatchPushApplied>,
    pub conflicts: Vec<BatchPushConflict>,
}
