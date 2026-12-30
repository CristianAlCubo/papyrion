use std::fs;
use std::path::Path;

use papyrion_core::{DomainError, RelPath, SnapshotKind};
use papyrion_storage::atomic_write_bytes;
use papyrion_storage::VersionManager;
use serde::{Deserialize, Serialize};

use crate::state::{read_conflict_remote, remove_conflict_remote, BaseFileState, SyncState};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncResolutionStrategy {
    KeepLocal,
    KeepRemote,
    KeepBoth,
    Manual,
}

/// Result of applying a conflict resolution locally (before network push).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolutionOutcome {
    /// Project-relative paths whose current local content must be pushed to the
    /// server to complete the resolution.
    pub files_to_push: Vec<String>,
    /// Project-relative paths that must be deleted on the server (e.g.
    /// `keep_local` on a `local_deleted_remote_modified` conflict).
    pub files_to_delete: Vec<String>,
    /// Primary path affected by the resolution.
    pub path: String,
}

/// Applies a non-destructive conflict resolution to the local working copy and
/// removes the conflict from `state.unresolved_conflicts`.
///
/// See `docs/SYNC_PROTOCOL.md §5`:
/// - `keep_local`: keep local file; push local version overriding remote.
/// - `keep_remote`: snapshot local as `PreRestore`, replace with remote copy.
/// - `keep_both`: keep local at path; write remote to `<stem>.conflict-<ts>.<ext>`;
///   push both files so all devices converge.
/// - `manual`: snapshot local as `PreRestore`, write merged content, push it.
pub fn apply_conflict_resolution(
    root: &Path,
    state: &mut SyncState,
    conflict_id: &str,
    strategy: SyncResolutionStrategy,
    merged_content: Option<&str>,
) -> Result<ResolutionOutcome, DomainError> {
    let idx = state
        .unresolved_conflicts
        .iter()
        .position(|c| c.id == conflict_id)
        .ok_or_else(|| DomainError::NotFound(format!("sync conflict {conflict_id} not found")))?;
    let conflict = state.unresolved_conflicts[idx].clone();
    let rel = RelPath::parse(&conflict.path)?;
    if rel.is_internal_papyrion() {
        return Err(DomainError::Validation(
            "sync conflict path cannot be internal".to_string(),
        ));
    }
    let full_path = root.join(rel.as_str());

    let remote_bytes: Option<Vec<u8>> = match &conflict.remote_content {
        Some(text) => Some(text.as_bytes().to_vec()),
        None => read_conflict_remote(root, conflict_id),
    };
    let versions = VersionManager::new(root);
    let mut files_to_push: Vec<String> = Vec::new();
    let mut files_to_delete: Vec<String> = Vec::new();
    let local_exists = full_path.is_file();

    match strategy {
        SyncResolutionStrategy::KeepLocal => {
            if local_exists {
                // Local file remains untouched; push it to override the remote.
                files_to_push.push(conflict.path.clone());
            } else {
                // Local deletion wins; delete the remote file too.
                files_to_delete.push(conflict.path.clone());
                state.base_files.remove(&conflict.path);
            }
        }
        SyncResolutionStrategy::KeepRemote => {
            if let Some(bytes) = &remote_bytes {
                // Preserve current local version before overwriting.
                if full_path.is_file() {
                    if let Ok(local_content) = fs::read_to_string(&full_path) {
                        versions.create_snapshot(
                            &rel,
                            SnapshotKind::PreRestore,
                            Some(
                                "Auto-saved before resolving sync conflict (keep remote)"
                                    .to_string(),
                            ),
                            &local_content,
                        )?;
                    }
                }
                if let Some(parent) = full_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| DomainError::io("create parent dir", e))?;
                }
                atomic_write_bytes(&full_path, bytes)?;
                let sha = conflict
                    .remote_sha256
                    .clone()
                    .unwrap_or_else(|| papyrion_storage::sha256_bytes(bytes));
                state.base_files.insert(
                    conflict.path.clone(),
                    BaseFileState {
                        sha256: sha,
                        size_bytes: bytes.len() as u64,
                        rev: state
                            .base_files
                            .get(&conflict.path)
                            .map(|b| b.rev)
                            .unwrap_or(0),
                    },
                );
            } else {
                // Remote side deleted the file; accept deletion non-destructively.
                if full_path.is_file() {
                    if let Ok(local_content) = fs::read_to_string(&full_path) {
                        versions.create_snapshot(
                            &rel,
                            SnapshotKind::Recovery,
                            Some("Archived before accepting remote deletion".to_string()),
                            &local_content,
                        )?;
                    }
                    fs::remove_file(&full_path)
                        .map_err(|e| DomainError::io("remove local file for keep_remote", e))?;
                }
                state.base_files.remove(&conflict.path);
            }
        }
        SyncResolutionStrategy::KeepBoth => {
            if local_exists {
                files_to_push.push(conflict.path.clone());
            } else {
                // Local side deleted the file; preserve remote content as a copy
                // and accept the local deletion at the original path.
                files_to_delete.push(conflict.path.clone());
                state.base_files.remove(&conflict.path);
            }
            if let Some(bytes) = &remote_bytes {
                let copy_rel = unique_conflict_copy_rel(root, &rel, &conflict);
                let copy_full = root.join(copy_rel.as_str());
                if let Some(parent) = copy_full.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| DomainError::io("create parent dir", e))?;
                }
                atomic_write_bytes(&copy_full, bytes)?;
                files_to_push.push(copy_rel.as_str().to_string());
            }
        }
        SyncResolutionStrategy::Manual => {
            let merged = merged_content.ok_or_else(|| {
                DomainError::Validation(
                    "mergedContent is required for manual conflict resolution".to_string(),
                )
            })?;
            if full_path.is_file() {
                if let Ok(local_content) = fs::read_to_string(&full_path) {
                    versions.create_snapshot(
                        &rel,
                        SnapshotKind::PreRestore,
                        Some("Auto-saved before manual conflict merge".to_string()),
                        &local_content,
                    )?;
                }
            }
            if let Some(parent) = full_path.parent() {
                fs::create_dir_all(parent).map_err(|e| DomainError::io("create parent dir", e))?;
            }
            atomic_write_bytes(&full_path, merged.as_bytes())?;
            files_to_push.push(conflict.path.clone());
        }
    }

    state.unresolved_conflicts.remove(idx);
    remove_conflict_remote(root, conflict_id);

    Ok(ResolutionOutcome {
        files_to_push,
        files_to_delete,
        path: conflict.path,
    })
}

fn unique_conflict_copy_rel(
    root: &Path,
    rel: &RelPath,
    conflict: &papyrion_core::SyncConflict,
) -> RelPath {
    let stem = rel.stem();
    let ext = rel.extension().unwrap_or("md");
    let stamp = conflict.detected_at.format("%Y%m%d-%H%M%S").to_string();
    let parent = rel.parent();
    let mut counter = 1u32;
    loop {
        let suffix = if counter == 1 {
            format!("{stem}.conflict-{stamp}.{ext}")
        } else {
            format!("{stem}.conflict-{stamp}-{counter}.{ext}")
        };
        let name = match &parent {
            Some(p) => format!("{}/{suffix}", p.as_str()),
            None => suffix,
        };
        if let Ok(candidate) = RelPath::parse(&name) {
            if !root.join(candidate.as_str()).exists() {
                return candidate;
            }
        }
        counter += 1;
    }
}
