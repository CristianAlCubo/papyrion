//! Remote project request/response DTOs (`docs/CONTRACTS.md §3`).

use chrono::{DateTime, Utc};
use papyrion_core::FileNode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRemoteProjectRequest {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteProjectInfo {
    pub id: String,
    pub name: String,
    pub owner_user_id: String,
    pub current_rev: u64,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveEntryRequest {
    pub from_path: String,
    pub to_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MovedFileInfo {
    pub from_path: String,
    pub to_path: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub delete_rev: u64,
    pub upsert_rev: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MoveEntryResponse {
    pub server_rev: u64,
    pub from_path: String,
    pub to_path: String,
    pub moved_files: Vec<MovedFileInfo>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDeleteResponse {
    pub server_rev: u64,
    pub deleted_paths: Vec<String>,
}

/// `GET /api/v1/projects/:id/tree` returns the `FileNode` tree directly.
pub type ProjectTreeResponse = Vec<FileNode>;
