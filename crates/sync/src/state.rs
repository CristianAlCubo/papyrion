use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use papyrion_core::{DomainError, SyncConflict, SyncStateStatus};
use papyrion_storage::atomic_write_bytes;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

fn default_schema_version() -> u32 {
    1
}

/// Base manifest entry persisted for each synced path (`docs/SYNC_PROTOCOL.md §3`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BaseFileState {
    pub sha256: String,
    pub size_bytes: u64,
    #[serde(default)]
    pub rev: u64,
}

/// Persistent local sync state stored at `.papyrion/sync/state.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncState {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub server_url: String,
    #[serde(default)]
    pub remote_project_id: String,
    #[serde(default)]
    pub device_id: String,
    #[serde(default)]
    pub last_synced_rev: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_synced_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub base_files: BTreeMap<String, BaseFileState>,
    #[serde(default)]
    pub unresolved_conflicts: Vec<SyncConflict>,
}

impl SyncState {
    pub fn new(server_url: &str, remote_project_id: &str) -> Self {
        Self {
            schema_version: 1,
            server_url: server_url.to_string(),
            remote_project_id: remote_project_id.to_string(),
            device_id: format!("desktop-{}", uuid::Uuid::now_v7()),
            last_synced_rev: 0,
            last_synced_at: None,
            base_files: BTreeMap::new(),
            unresolved_conflicts: Vec::new(),
        }
    }
}

/// Resumable chunked upload bookmark stored at
/// `.papyrion/sync/pending/<sha256(path)>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingUpload {
    pub upload_id: String,
    pub path: String,
    pub total_bytes: u64,
    pub next_offset: u64,
    pub expected_sha256: String,
    pub chunk_size: u64,
}

/// Last sync run status persisted separately from the portable state file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusFile {
    pub status: SyncStateStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    pub updated_at: DateTime<Utc>,
}

pub fn sync_dir(root: &Path) -> PathBuf {
    root.join(".papyrion").join("sync")
}

pub fn state_path(root: &Path) -> PathBuf {
    sync_dir(root).join("state.json")
}

pub fn pending_dir(root: &Path) -> PathBuf {
    sync_dir(root).join("pending")
}

pub fn conflicts_dir(root: &Path) -> PathBuf {
    sync_dir(root).join("conflicts")
}

fn status_path(root: &Path) -> PathBuf {
    sync_dir(root).join("status.json")
}

pub fn ensure_sync_dirs(root: &Path) -> Result<(), DomainError> {
    for dir in [sync_dir(root), pending_dir(root), conflicts_dir(root)] {
        fs::create_dir_all(&dir)
            .map_err(|e| DomainError::io(format!("create sync dir {}", dir.display()), e))?;
    }
    Ok(())
}

pub fn load_state(root: &Path) -> Result<Option<SyncState>, DomainError> {
    let path = state_path(root);
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .map_err(|e| DomainError::io(format!("read {}", path.display()), e))?;
    let state = serde_json::from_str(&raw)
        .map_err(|e| DomainError::Sync(format!("invalid sync state.json: {e}")))?;
    Ok(Some(state))
}

pub fn save_state(root: &Path, state: &SyncState) -> Result<(), DomainError> {
    ensure_sync_dirs(root)?;
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|e| DomainError::Internal(format!("serialize sync state: {e}")))?;
    atomic_write_bytes(&state_path(root), &bytes)
}

pub fn save_status_file(
    root: &Path,
    status: SyncStateStatus,
    message: Option<String>,
) -> Result<(), DomainError> {
    ensure_sync_dirs(root)?;
    let file = SyncStatusFile {
        status,
        message,
        updated_at: Utc::now(),
    };
    let bytes = serde_json::to_vec_pretty(&file)
        .map_err(|e| DomainError::Internal(format!("serialize sync status: {e}")))?;
    atomic_write_bytes(&status_path(root), &bytes)
}

pub fn load_status_file(root: &Path) -> Option<SyncStatusFile> {
    let raw = fs::read_to_string(status_path(root)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn pending_file_path(root: &Path, rel_path: &str) -> PathBuf {
    let key = hex::encode(Sha256::digest(rel_path.as_bytes()));
    pending_dir(root).join(format!("{key}.json"))
}

pub fn save_pending(root: &Path, pending: &PendingUpload) -> Result<(), DomainError> {
    ensure_sync_dirs(root)?;
    let bytes = serde_json::to_vec_pretty(pending)
        .map_err(|e| DomainError::Internal(format!("serialize pending upload: {e}")))?;
    atomic_write_bytes(&pending_file_path(root, &pending.path), &bytes)
}

pub fn load_pending(root: &Path, rel_path: &str) -> Result<Option<PendingUpload>, DomainError> {
    let path = pending_file_path(root, rel_path);
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path)
        .map_err(|e| DomainError::io(format!("read {}", path.display()), e))?;
    match serde_json::from_str::<PendingUpload>(&raw) {
        Ok(p) => Ok(Some(p)),
        Err(_) => {
            let _ = fs::remove_file(&path);
            Ok(None)
        }
    }
}

pub fn remove_pending(root: &Path, rel_path: &str) -> Result<(), DomainError> {
    let path = pending_file_path(root, rel_path);
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|e| DomainError::io(format!("remove {}", path.display()), e))?;
    }
    Ok(())
}

pub fn list_pending(root: &Path) -> Result<Vec<PendingUpload>, DomainError> {
    let dir = pending_dir(root);
    if !dir.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let read_dir = fs::read_dir(&dir)
        .map_err(|e| DomainError::io(format!("read_dir {}", dir.display()), e))?;
    for entry in read_dir.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(p) = serde_json::from_str::<PendingUpload>(&raw) {
                out.push(p);
            }
        }
    }
    Ok(out)
}

pub fn conflict_remote_path(root: &Path, conflict_id: &str) -> PathBuf {
    conflicts_dir(root).join(format!("{conflict_id}.remote"))
}

pub fn write_conflict_remote(
    root: &Path,
    conflict_id: &str,
    bytes: &[u8],
) -> Result<PathBuf, DomainError> {
    ensure_sync_dirs(root)?;
    let path = conflict_remote_path(root, conflict_id);
    atomic_write_bytes(&path, bytes)?;
    Ok(path)
}

pub fn read_conflict_remote(root: &Path, conflict_id: &str) -> Option<Vec<u8>> {
    fs::read(conflict_remote_path(root, conflict_id)).ok()
}

pub fn remove_conflict_remote(root: &Path, conflict_id: &str) {
    let _ = fs::remove_file(conflict_remote_path(root, conflict_id));
}

pub fn pending_part_path(root: &Path, rel_path: &str) -> PathBuf {
    let key = hex::encode(Sha256::digest(rel_path.as_bytes()));
    pending_dir(root).join(format!("{key}.part"))
}
