use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use papyrion_core::{DomainError, RelPath, SnapshotKind, VersionSnapshot};
use serde::{Deserialize, Serialize};

use crate::atomic::{atomic_write_bytes, sha256_bytes};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionIndex {
    schema_version: u32,
    doc_path: String,
    snapshots: Vec<VersionSnapshot>,
}

/// Retention limits for snapshots (checkpoints are never pruned).
#[derive(Debug, Clone, Copy)]
pub struct RetentionPolicy {
    pub max_auto_snapshots: usize,
    pub max_pre_restore: usize,
    pub max_recovery: usize,
}

impl Default for RetentionPolicy {
    fn default() -> Self {
        Self {
            max_auto_snapshots: 30,
            max_pre_restore: 20,
            max_recovery: 20,
        }
    }
}

/// Local version history manager rooted at `.papyrion/versions/`.
#[derive(Debug, Clone)]
pub struct VersionManager {
    root: PathBuf,
    policy: RetentionPolicy,
}

impl VersionManager {
    pub fn new(project_root: &Path) -> Self {
        Self::with_policy(project_root, RetentionPolicy::default())
    }

    pub fn with_policy(project_root: &Path, policy: RetentionPolicy) -> Self {
        Self {
            root: project_root.to_path_buf(),
            policy,
        }
    }

    fn versions_root(&self) -> PathBuf {
        self.root.join(".papyrion").join("versions")
    }

    fn doc_dir(&self, doc_path: &RelPath) -> PathBuf {
        let key = sha256_bytes(doc_path.as_str().as_bytes());
        self.versions_root().join(key)
    }

    fn index_path(&self, doc_path: &RelPath) -> PathBuf {
        self.doc_dir(doc_path).join("index.json")
    }

    fn blob_path(&self, doc_path: &RelPath, content_sha256: &str) -> PathBuf {
        self.doc_dir(doc_path)
            .join("blobs")
            .join(format!("{content_sha256}.zst"))
    }

    fn load_index(&self, doc_path: &RelPath) -> Result<VersionIndex, DomainError> {
        let path = self.index_path(doc_path);
        if !path.exists() {
            return Ok(VersionIndex {
                schema_version: 1,
                doc_path: doc_path.as_str().to_string(),
                snapshots: Vec::new(),
            });
        }
        let raw = fs::read_to_string(&path)
            .map_err(|e| DomainError::io(format!("read {}", path.display()), e))?;
        serde_json::from_str(&raw).map_err(|e| {
            DomainError::Internal(format!("corrupted version index {}: {e}", path.display()))
        })
    }

    fn save_index(&self, doc_path: &RelPath, index: &VersionIndex) -> Result<(), DomainError> {
        let path = self.index_path(doc_path);
        let json = serde_json::to_vec_pretty(index)
            .map_err(|e| DomainError::Internal(format!("serialize version index: {e}")))?;
        atomic_write_bytes(&path, &json)
    }

    fn write_blob(
        &self,
        doc_path: &RelPath,
        content_sha256: &str,
        content: &str,
    ) -> Result<(), DomainError> {
        let blob_path = self.blob_path(doc_path, content_sha256);
        if blob_path.exists() {
            return Ok(());
        }
        let compressed = zstd::encode_all(content.as_bytes(), 3)
            .map_err(|e| DomainError::Internal(format!("zstd compress failure: {e}")))?;
        atomic_write_bytes(&blob_path, &compressed)
    }

    /// Creates a new snapshot (content-addressed, deduplicated blob) and prunes
    /// according to retention policy.
    pub fn create_snapshot(
        &self,
        doc_path: &RelPath,
        kind: SnapshotKind,
        label: Option<String>,
        content: &str,
    ) -> Result<VersionSnapshot, DomainError> {
        let content_sha256 = sha256_bytes(content.as_bytes());
        self.write_blob(doc_path, &content_sha256, content)?;
        let mut index = self.load_index(doc_path)?;
        let snapshot = VersionSnapshot {
            id: papyrion_core::new_id(),
            doc_path: doc_path.as_str().to_string(),
            kind,
            label,
            content_sha256,
            byte_size: content.len() as u64,
            created_at: Utc::now(),
        };
        index.snapshots.push(snapshot.clone());
        self.prune_snapshots(&mut index);
        self.save_index(doc_path, &index)?;
        self.garbage_collect_blobs(doc_path, &index)?;
        Ok(snapshot)
    }

    /// Creates an automatic interval snapshot during document save.
    /// Returns `true` when a new snapshot was created.
    pub fn maybe_create_auto_snapshot(
        &self,
        doc_path: &RelPath,
        content: &str,
        interval_seconds: u64,
    ) -> Result<bool, DomainError> {
        let content_sha256 = sha256_bytes(content.as_bytes());
        let mut index = self.load_index(doc_path)?;
        if let Some(last) = index.snapshots.last() {
            if last.content_sha256 == content_sha256 {
                return Ok(false);
            }
        }
        let last_auto = index
            .snapshots
            .iter()
            .filter(|s| s.kind == SnapshotKind::AutoInterval)
            .max_by_key(|s| s.created_at);
        let now = Utc::now();
        if let Some(last) = last_auto {
            let elapsed = now.signed_duration_since(last.created_at).num_seconds();
            if elapsed >= 0 && (elapsed as u64) < interval_seconds {
                return Ok(false);
            }
        }
        self.write_blob(doc_path, &content_sha256, content)?;
        let snapshot = VersionSnapshot {
            id: papyrion_core::new_id(),
            doc_path: doc_path.as_str().to_string(),
            kind: SnapshotKind::AutoInterval,
            label: None,
            content_sha256,
            byte_size: content.len() as u64,
            created_at: now,
        };
        index.snapshots.push(snapshot);
        self.prune_snapshots(&mut index);
        self.save_index(doc_path, &index)?;
        self.garbage_collect_blobs(doc_path, &index)?;
        Ok(true)
    }

    fn prune_snapshots(&self, index: &mut VersionIndex) {
        prune_kind(
            &mut index.snapshots,
            SnapshotKind::AutoInterval,
            self.policy.max_auto_snapshots,
        );
        prune_kind(
            &mut index.snapshots,
            SnapshotKind::PreRestore,
            self.policy.max_pre_restore,
        );
        prune_kind(
            &mut index.snapshots,
            SnapshotKind::Recovery,
            self.policy.max_recovery,
        );
        // Checkpoint snapshots are never pruned.
    }

    fn garbage_collect_blobs(
        &self,
        doc_path: &RelPath,
        index: &VersionIndex,
    ) -> Result<(), DomainError> {
        let blobs_dir = self.doc_dir(doc_path).join("blobs");
        if !blobs_dir.exists() {
            return Ok(());
        }
        let live: std::collections::HashSet<&str> = index
            .snapshots
            .iter()
            .map(|s| s.content_sha256.as_str())
            .collect();
        for entry in fs::read_dir(&blobs_dir)
            .map_err(|e| DomainError::io(format!("read_dir {}", blobs_dir.display()), e))?
        {
            let entry = entry.map_err(|e| DomainError::io("read blob entry", e))?;
            let path = entry.path();
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if let Some(sha) = name.strip_suffix(".zst") {
                    if !live.contains(sha) {
                        let _ = fs::remove_file(&path);
                    }
                }
            }
        }
        Ok(())
    }

    /// Lists snapshots for a document, newest first.
    pub fn list_versions(&self, doc_path: &RelPath) -> Result<Vec<VersionSnapshot>, DomainError> {
        let mut snapshots = self.load_index(doc_path)?.snapshots;
        snapshots.sort_by(|a, b| {
            b.created_at
                .cmp(&a.created_at)
                .then_with(|| b.id.cmp(&a.id))
        });
        Ok(snapshots)
    }

    /// Reads and verifies a snapshot's decompressed content.
    pub fn read_version_content(
        &self,
        doc_path: &RelPath,
        snapshot_id: &str,
    ) -> Result<(VersionSnapshot, String), DomainError> {
        let index = self.load_index(doc_path)?;
        let snapshot = index
            .snapshots
            .into_iter()
            .find(|s| s.id == snapshot_id)
            .ok_or_else(|| DomainError::NotFound(format!("snapshot {snapshot_id} not found")))?;
        let blob_path = self.blob_path(doc_path, &snapshot.content_sha256);
        let compressed = fs::read(&blob_path)
            .map_err(|e| DomainError::io(format!("read blob {}", blob_path.display()), e))?;
        let decompressed = zstd::decode_all(compressed.as_slice())
            .map_err(|e| DomainError::Internal(format!("zstd decode failure: {e}")))?;
        let actual = sha256_bytes(&decompressed);
        if actual != snapshot.content_sha256 {
            return Err(DomainError::Internal(format!(
                "snapshot blob integrity mismatch: expected {}, got {}",
                snapshot.content_sha256, actual
            )));
        }
        let content = String::from_utf8(decompressed)
            .map_err(|e| DomainError::Internal(format!("snapshot is not valid UTF-8: {e}")))?;
        Ok((snapshot, content))
    }

    /// Non-destructive restore (`docs/STORAGE_AND_RECOVERY.md §5`):
    /// 1. snapshot current disk content as `PreRestore`
    /// 2. verify target blob SHA-256
    /// 3. atomically write restored bytes to the document path
    ///
    /// Returns the restored content.
    pub fn restore_version(
        &self,
        doc_path: &RelPath,
        snapshot_id: &str,
    ) -> Result<String, DomainError> {
        let (snapshot, restored_content) = self.read_version_content(doc_path, snapshot_id)?;

        // Persist current disk content as PreRestore safety snapshot.
        let disk_path = self.root.join(doc_path.as_str());
        if disk_path.exists() {
            let current = fs::read_to_string(&disk_path).map_err(|e| {
                DomainError::io(format!("read current document {}", disk_path.display()), e)
            })?;
            let label = format!(
                "Auto-saved before restoring version {}",
                snapshot.created_at.format("%Y-%m-%d %H:%M:%S UTC")
            );
            self.create_snapshot(doc_path, SnapshotKind::PreRestore, Some(label), &current)?;
        }

        if let Some(parent) = disk_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }
        atomic_write_bytes(&disk_path, restored_content.as_bytes())?;
        Ok(restored_content)
    }

    /// Total bytes stored in the project's version blobs (best effort).
    pub fn storage_usage_bytes(&self) -> u64 {
        let mut total = 0u64;
        let root = self.versions_root();
        if !root.exists() {
            return 0;
        }
        for entry in walkdir::WalkDir::new(&root).into_iter().flatten() {
            if entry.file_type().is_file() {
                if let Ok(meta) = entry.metadata() {
                    total += meta.len();
                }
            }
        }
        total
    }
}

fn prune_kind(snapshots: &mut Vec<VersionSnapshot>, kind: SnapshotKind, max: usize) {
    let mut matching: Vec<(DateTime<Utc>, String)> = snapshots
        .iter()
        .filter(|s| s.kind == kind)
        .map(|s| (s.created_at, s.id.clone()))
        .collect();
    if matching.len() <= max {
        return;
    }
    matching.sort_by_key(|a| a.0);
    let remove_count = matching.len() - max;
    let to_remove: std::collections::HashSet<String> = matching
        .into_iter()
        .take(remove_count)
        .map(|(_, id)| id)
        .collect();
    snapshots.retain(|s| !(s.kind == kind && to_remove.contains(&s.id)));
}
