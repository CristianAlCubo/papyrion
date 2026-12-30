use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use chrono::Utc;
use papyrion_core::{
    DomainError, FileManifestEntry, RelPath, SnapshotKind, SyncAction, SyncConflict,
    SyncConflictKind, SyncRunSummary, SyncStateStatus, SyncStatusPayload,
};
use papyrion_storage::atomic::atomic_write_bytes;
use papyrion_storage::VersionManager;
use reqwest::{Client, Method, StatusCode};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::conflict::{apply_conflict_resolution, ResolutionOutcome, SyncResolutionStrategy};
use crate::diff::compute_three_way_diff;
use crate::manifest::{scan_local_files, FileMeta};
use crate::state::{
    ensure_sync_dirs, list_pending, load_pending, load_state, load_status_file, pending_part_path,
    remove_pending, save_pending, save_state, save_status_file, write_conflict_remote,
    BaseFileState, PendingUpload, SyncState,
};

const CHUNK_THRESHOLD_BYTES: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone)]
pub struct SyncConfig {
    pub server_url: String,
    pub token: String,
    pub remote_project_id: String,
}

struct Failure {
    err: DomainError,
    offline: bool,
}

impl Failure {
    fn offline(context: &str, err: impl std::fmt::Display) -> Self {
        Self {
            err: DomainError::Sync(format!("{context}: {err}")),
            offline: true,
        }
    }

    fn domain(err: DomainError) -> Self {
        Self {
            err,
            offline: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestResponse {
    #[serde(default)]
    server_rev: u64,
    #[serde(default)]
    files: Vec<ManifestFileEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ManifestFileEntry {
    path: String,
    sha256: String,
    #[serde(default)]
    size_bytes: u64,
    #[serde(default)]
    rev: u64,
}

impl From<ManifestFileEntry> for FileManifestEntry {
    fn from(e: ManifestFileEntry) -> Self {
        FileManifestEntry {
            path: e.path,
            sha256: e.sha256,
            size_bytes: e.size_bytes,
            rev: e.rev,
            updated_at: None,
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InitUploadRequest<'a> {
    path: &'a str,
    total_bytes: u64,
    expected_sha256: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    expected_base_sha256: Option<&'a str>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InitUploadResponse {
    upload_id: String,
    #[serde(default = "default_chunk_size")]
    chunk_size: u64,
}

fn default_chunk_size() -> u64 {
    1024 * 1024
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct UploadStatusResponse {
    #[serde(default)]
    received_bytes: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CommitUploadResponse {
    #[serde(default)]
    sha256: String,
    #[serde(default)]
    size_bytes: u64,
    #[serde(default)]
    rev: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct FileWriteResponse {
    #[serde(default)]
    sha256: Option<String>,
    #[serde(default)]
    size_bytes: Option<u64>,
    #[serde(default)]
    rev: Option<u64>,
}

enum PushResult {
    Uploaded {
        sha256: String,
        size_bytes: u64,
        rev: u64,
    },
    Conflict,
}

enum DeleteResult {
    Deleted,
    NotFound,
    Conflict,
}

struct ConflictCandidate {
    path: String,
    kind: SyncConflictKind,
    base_sha256: Option<String>,
    local_sha256: Option<String>,
    remote_sha256: Option<String>,
    remote_size: Option<u64>,
}

/// File-level synchronization engine backed by the Papyrion HTTP API.
pub struct SyncEngine {
    http: Client,
    base_url: String,
    token: String,
    remote_project_id: String,
    root: PathBuf,
    project_id: String,
}

impl SyncEngine {
    pub fn new(root: &Path, project_id: &str, config: SyncConfig) -> Result<Self, DomainError> {
        let canonical = root
            .canonicalize()
            .map_err(|e| DomainError::io(format!("canonicalize {}", root.display()), e))?;
        let http = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .map_err(|e| DomainError::Sync(format!("build http client: {e}")))?;
        Ok(Self {
            http,
            base_url: config.server_url.trim_end_matches('/').to_string(),
            token: config.token,
            remote_project_id: config.remote_project_id,
            root: canonical,
            project_id: project_id.to_string(),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn project_base(&self) -> String {
        format!(
            "{}/api/v1/projects/{}",
            self.base_url,
            encode_segment(&self.remote_project_id)
        )
    }

    fn file_url(&self, rel_path: &str) -> String {
        format!("{}/files/{}", self.project_base(), encode_path(rel_path))
    }

    fn manifest_url(&self) -> String {
        format!("{}/sync/manifest", self.project_base())
    }

    fn uploads_url(&self) -> String {
        format!("{}/uploads", self.project_base())
    }

    fn upload_url(&self, upload_id: &str) -> String {
        format!(
            "{}/uploads/{}",
            self.project_base(),
            encode_segment(upload_id)
        )
    }

    fn request(&self, method: Method, url: &str) -> reqwest::RequestBuilder {
        self.http.request(method, url).bearer_auth(&self.token)
    }

    fn load_or_create_state(&self) -> Result<SyncState, DomainError> {
        ensure_sync_dirs(&self.root)?;
        let mut state = match load_state(&self.root)? {
            Some(s) => s,
            None => SyncState::new(&self.base_url, &self.remote_project_id),
        };
        state.server_url = self.base_url.clone();
        state.remote_project_id = self.remote_project_id.clone();
        if state.device_id.trim().is_empty() {
            state.device_id = format!("desktop-{}", uuid::Uuid::now_v7());
        }
        Ok(state)
    }

    /// Initializes a local working copy for a remote project by fetching the
    /// portable project skeleton (`.papyrion/config.json` and `.gitignore`)
    /// before the first sync, so multiple clients share the same project config
    /// and never conflict on it. Missing optional files (404) are ignored.
    pub async fn initialize_working_copy(&self) -> Result<(), DomainError> {
        fs::create_dir_all(&self.root)
            .map_err(|e| DomainError::io(format!("create root {}", self.root.display()), e))?;
        for rel in [".papyrion/config.json", ".gitignore"] {
            let resp = self
                .request(Method::GET, &self.file_url(rel))
                .send()
                .await
                .map_err(|e| DomainError::Sync(format!("initialize working copy {rel}: {e}")))?;
            let status = resp.status();
            if status == StatusCode::NOT_FOUND {
                continue;
            }
            if !status.is_success() {
                let text = resp.text().await.unwrap_or_default();
                return Err(DomainError::Sync(format!(
                    "initialize working copy {rel} failed ({status}): {}",
                    api_message(&text)
                )));
            }
            let bytes = resp
                .bytes()
                .await
                .map_err(|e| DomainError::Sync(format!("read working copy {rel}: {e}")))?;
            let full = self.root.join(rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
            }
            atomic_write_bytes(&full, &bytes)?;
        }
        Ok(())
    }

    /// Runs a complete sync cycle: manifest pull, 3-way diff, downloads,
    /// uploads (resumable for >= 2 MB), and conflict detection.
    ///
    /// Network/offline errors do NOT fail the call: they return a summary with
    /// `status = Offline`, preserve pending upload bookmarks, and leave all
    /// local edits intact.
    pub async fn sync_once(&self) -> Result<SyncRunSummary, DomainError> {
        match self.sync_inner().await {
            Ok(summary) => Ok(summary),
            Err(failure) if failure.offline => {
                let message = failure.err.to_string();
                let state = self
                    .load_or_create_state()
                    .unwrap_or_else(|_| SyncState::new(&self.base_url, &self.remote_project_id));
                let _ = save_state(&self.root, &state);
                let _ =
                    save_status_file(&self.root, SyncStateStatus::Offline, Some(message.clone()));
                Ok(SyncRunSummary {
                    status: if state.unresolved_conflicts.is_empty() {
                        SyncStateStatus::Offline
                    } else {
                        SyncStateStatus::Conflicts
                    },
                    pulled: 0,
                    pushed: 0,
                    deleted_local: 0,
                    deleted_remote: 0,
                    conflicts: state.unresolved_conflicts.len(),
                    bytes_transferred: 0,
                    last_synced_rev: state.last_synced_rev,
                    completed_at: Utc::now(),
                    message: Some(message),
                })
            }
            Err(failure) => Err(failure.err),
        }
    }

    async fn sync_inner(&self) -> Result<SyncRunSummary, Failure> {
        let mut state = self.load_or_create_state().map_err(Failure::domain)?;
        save_state(&self.root, &state).map_err(Failure::domain)?;

        let manifest = self.fetch_manifest().await?;
        let local_files = scan_local_files(&self.root).map_err(Failure::domain)?;
        let local_map: BTreeMap<String, FileMeta> = local_files
            .iter()
            .map(|f| {
                (
                    f.rel_path.clone(),
                    FileMeta {
                        sha256: f.sha256.clone(),
                        size_bytes: f.size_bytes,
                    },
                )
            })
            .collect();
        let remote_map: BTreeMap<String, FileMeta> = manifest
            .files
            .iter()
            .map(|f| {
                (
                    f.path.clone(),
                    FileMeta {
                        sha256: f.sha256.clone(),
                        size_bytes: f.size_bytes,
                    },
                )
            })
            .collect();
        let base_map: BTreeMap<String, FileMeta> = state
            .base_files
            .iter()
            .map(|(p, b)| {
                (
                    p.clone(),
                    FileMeta {
                        sha256: b.sha256.clone(),
                        size_bytes: b.size_bytes,
                    },
                )
            })
            .collect();

        let decisions = compute_three_way_diff(&base_map, &local_map, &remote_map);

        let mut pulled = 0usize;
        let mut pushed = 0usize;
        let mut deleted_local = 0usize;
        let mut deleted_remote = 0usize;
        let mut conflict_count = 0usize;
        let mut bytes_transferred = 0u64;
        let mut docs_changed = false;

        for decision in decisions {
            let path = decision.path.clone();
            match decision.action {
                SyncAction::NoOp => {
                    if let Some(local) = local_map.get(&path) {
                        let rev = remote_map
                            .get(&path)
                            .and_then(|_| manifest.files.iter().find(|f| f.path == path))
                            .map(|f| f.rev)
                            .or_else(|| state.base_files.get(&path).map(|b| b.rev))
                            .unwrap_or(0);
                        state.base_files.insert(
                            path.clone(),
                            BaseFileState {
                                sha256: local.sha256.clone(),
                                size_bytes: local.size_bytes,
                                rev,
                            },
                        );
                    } else {
                        state.base_files.remove(&path);
                    }
                }
                SyncAction::PullUpsert => {
                    let remote_entry = manifest
                        .files
                        .iter()
                        .find(|f| f.path == path)
                        .cloned()
                        .ok_or_else(|| {
                            Failure::domain(DomainError::Sync(format!(
                                "remote manifest missing entry for {path}"
                            )))
                        })?;
                    let bytes = self.download_file(&path, remote_entry.size_bytes).await?;
                    let actual_sha = sha256_hex(&bytes);
                    if actual_sha != remote_entry.sha256 {
                        return Err(Failure::domain(DomainError::Sync(format!(
                            "downloaded {path} checksum mismatch: expected {}, got {actual_sha}",
                            remote_entry.sha256
                        ))));
                    }
                    self.write_local_bytes(&path, &bytes)
                        .await
                        .map_err(Failure::domain)?;
                    if is_markdown_path(&path) {
                        docs_changed = true;
                    }
                    state.base_files.insert(
                        path.clone(),
                        BaseFileState {
                            sha256: remote_entry.sha256.clone(),
                            size_bytes: bytes.len() as u64,
                            rev: remote_entry.rev,
                        },
                    );
                    pulled += 1;
                    bytes_transferred += bytes.len() as u64;
                }
                SyncAction::PullDelete => {
                    let full = self.root.join(&path);
                    if full.is_file() {
                        if is_markdown_path(&path) {
                            if let Ok(content) = fs::read_to_string(&full) {
                                let rel = RelPath::parse(&path).map_err(Failure::domain)?;
                                let versions = VersionManager::new(&self.root);
                                // Archive before deleting so remote deletion is non-destructive.
                                let _ = versions.create_snapshot(
                                    &rel,
                                    SnapshotKind::Recovery,
                                    Some("Remote delete sync archive".to_string()),
                                    &content,
                                );
                            }
                        }
                        fs::remove_file(&full).map_err(|e| {
                            Failure::domain(DomainError::io(format!("remove local file {path}"), e))
                        })?;
                        if is_markdown_path(&path) {
                            docs_changed = true;
                        }
                        deleted_local += 1;
                    }
                    state.base_files.remove(&path);
                }
                SyncAction::PushUpsert => {
                    let local = local_map.get(&path).ok_or_else(|| {
                        Failure::domain(DomainError::Sync(format!("local file missing: {path}")))
                    })?;
                    let bytes = fs::read(self.root.join(&path)).map_err(|e| {
                        Failure::domain(DomainError::io(format!("read local {path}"), e))
                    })?;
                    let base_sha = state.base_files.get(&path).map(|b| b.sha256.clone());
                    match self.push_file(&path, &bytes, base_sha.as_deref()).await? {
                        PushResult::Uploaded {
                            sha256,
                            size_bytes,
                            rev,
                        } => {
                            state.base_files.insert(
                                path.clone(),
                                BaseFileState {
                                    sha256: if sha256.is_empty() {
                                        local.sha256.clone()
                                    } else {
                                        sha256
                                    },
                                    size_bytes: if size_bytes == 0 {
                                        bytes.len() as u64
                                    } else {
                                        size_bytes
                                    },
                                    rev,
                                },
                            );
                            pushed += 1;
                            bytes_transferred += bytes.len() as u64;
                        }
                        PushResult::Conflict => {
                            let remote_sha = decision.remote_sha256.clone();
                            let remote_entry = manifest.files.iter().find(|f| f.path == path);
                            self.record_conflict(
                                &mut state,
                                ConflictCandidate {
                                    path: path.clone(),
                                    kind: SyncConflictKind::BothModified,
                                    base_sha256: base_sha.clone(),
                                    local_sha256: Some(local.sha256.clone()),
                                    remote_sha256: remote_sha.clone(),
                                    remote_size: remote_entry.map(|e| e.size_bytes),
                                },
                            )
                            .await?;
                            conflict_count += 1;
                        }
                    }
                }
                SyncAction::PushDelete => {
                    let base_sha = state.base_files.get(&path).map(|b| b.sha256.clone());
                    match self.delete_file(&path, base_sha.as_deref()).await? {
                        DeleteResult::Deleted => {
                            state.base_files.remove(&path);
                            deleted_remote += 1;
                        }
                        DeleteResult::NotFound => {
                            state.base_files.remove(&path);
                        }
                        DeleteResult::Conflict => {
                            let remote_entry = manifest.files.iter().find(|f| f.path == path);
                            self.record_conflict(
                                &mut state,
                                ConflictCandidate {
                                    path: path.clone(),
                                    kind: SyncConflictKind::LocalDeletedRemoteModified,
                                    base_sha256: base_sha.clone(),
                                    local_sha256: None,
                                    remote_sha256: decision.remote_sha256.clone(),
                                    remote_size: remote_entry.map(|e| e.size_bytes),
                                },
                            )
                            .await?;
                            conflict_count += 1;
                        }
                    }
                }
                SyncAction::Conflict => {
                    let kind = decision
                        .conflict_kind
                        .unwrap_or(SyncConflictKind::BothModified);
                    let remote_entry = manifest.files.iter().find(|f| f.path == path);
                    self.record_conflict(
                        &mut state,
                        ConflictCandidate {
                            path: path.clone(),
                            kind,
                            base_sha256: decision.base_sha256.clone(),
                            local_sha256: decision.local_sha256.clone(),
                            remote_sha256: decision.remote_sha256.clone(),
                            remote_size: remote_entry.map(|e| e.size_bytes),
                        },
                    )
                    .await?;
                    conflict_count += 1;
                }
            }
        }

        state.last_synced_rev = manifest.server_rev;
        state.last_synced_at = Some(Utc::now());
        save_state(&self.root, &state).map_err(Failure::domain)?;

        if docs_changed {
            if let Ok(backend) = papyrion_storage::LocalStorageBackend::open_project(&self.root) {
                if let Err(e) = backend.rebuild_project_index() {
                    tracing::warn!(error = %e, "index rebuild after sync failed");
                }
            }
        }

        let status = if !state.unresolved_conflicts.is_empty() || conflict_count > 0 {
            SyncStateStatus::Conflicts
        } else {
            SyncStateStatus::Synced
        };
        save_status_file(&self.root, status, None).map_err(Failure::domain)?;

        Ok(SyncRunSummary {
            status,
            pulled,
            pushed,
            deleted_local,
            deleted_remote,
            conflicts: conflict_count.max(state.unresolved_conflicts.len()),
            bytes_transferred,
            last_synced_rev: manifest.server_rev,
            completed_at: Utc::now(),
            message: None,
        })
    }

    async fn record_conflict(
        &self,
        state: &mut SyncState,
        input: ConflictCandidate,
    ) -> Result<(), Failure> {
        let ConflictCandidate {
            path,
            kind,
            base_sha256,
            local_sha256,
            remote_sha256,
            remote_size,
        } = input;
        // De-duplicate identical unresolved conflicts across repeated sync runs.
        if state.unresolved_conflicts.iter().any(|c| {
            c.path == path
                && c.kind == kind
                && c.base_sha256 == base_sha256
                && c.local_sha256 == local_sha256
                && c.remote_sha256 == remote_sha256
        }) {
            return Ok(());
        }

        if let Some(remote_sha) = &remote_sha256 {
            let bytes = self.download_file(&path, remote_size.unwrap_or(0)).await?;
            let actual = sha256_hex(&bytes);
            if &actual != remote_sha && remote_size.is_some() {
                // Remote changed since manifest; still keep the downloaded copy.
                tracing::warn!(path = %path, "conflict remote copy differs from manifest hash");
            }
            let remote_content = String::from_utf8(bytes.clone()).ok();
            let conflict_id = uuid::Uuid::now_v7().to_string();
            write_conflict_remote(&self.root, &conflict_id, &bytes).map_err(Failure::domain)?;
            state.unresolved_conflicts.push(SyncConflict {
                id: conflict_id,
                path,
                kind,
                base_sha256,
                local_sha256,
                remote_sha256,
                remote_content,
                detected_at: Utc::now(),
                resolved: false,
            });
            return Ok(());
        }

        let conflict_id = uuid::Uuid::now_v7().to_string();
        state.unresolved_conflicts.push(SyncConflict {
            id: conflict_id,
            path,
            kind,
            base_sha256,
            local_sha256,
            remote_sha256,
            remote_content: None,
            detected_at: Utc::now(),
            resolved: false,
        });
        Ok(())
    }

    async fn fetch_manifest(&self) -> Result<ManifestResponse, Failure> {
        let resp = self
            .request(Method::GET, &self.manifest_url())
            .send()
            .await
            .map_err(|e| Failure::offline("fetch manifest", e))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| Failure::offline("read manifest body", e))?;
        if !status.is_success() {
            return Err(Failure::domain(DomainError::Sync(format!(
                "manifest request failed ({status}): {}",
                api_message(&text)
            ))));
        }
        serde_json::from_str::<ManifestResponse>(&text)
            .map_err(|e| Failure::domain(DomainError::Sync(format!("parse manifest: {e}"))))
    }

    async fn write_local_bytes(&self, rel_path: &str, bytes: &[u8]) -> Result<(), DomainError> {
        let rel = RelPath::parse(rel_path)?;
        if rel.is_internal_papyrion() && !rel.is_project_config() {
            return Err(DomainError::Validation(format!(
                "refusing to sync internal path {rel_path}"
            )));
        }
        let full = self.root.join(rel.as_str());
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }
        atomic_write_bytes(&full, bytes)
    }

    async fn download_file(&self, rel_path: &str, expected_size: u64) -> Result<Vec<u8>, Failure> {
        if expected_size >= CHUNK_THRESHOLD_BYTES as u64 {
            ensure_sync_dirs(&self.root).map_err(Failure::domain)?;
            let part = pending_part_path(&self.root, rel_path);
            let existing_len = fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            if existing_len >= expected_size && existing_len > 0 {
                let bytes = fs::read(&part)
                    .map_err(|e| Failure::domain(DomainError::io("read partial download", e)))?;
                let _ = fs::remove_file(&part);
                return Ok(bytes);
            }
            let mut req = self.request(Method::GET, &self.file_url(rel_path));
            if existing_len > 0 {
                req = req.header("Range", format!("bytes={existing_len}-"));
            }
            let resp = req
                .send()
                .await
                .map_err(|e| Failure::offline("download file", e))?;
            let status = resp.status();
            if status == StatusCode::RANGE_NOT_SATISFIABLE {
                let _ = fs::remove_file(&part);
                // Fall back to a fresh full download.
                let resp = self
                    .request(Method::GET, &self.file_url(rel_path))
                    .send()
                    .await
                    .map_err(|e| Failure::offline("download file", e))?;
                let status = resp.status();
                let bytes = resp
                    .bytes()
                    .await
                    .map_err(|e| Failure::offline("read download body", e))?;
                if !status.is_success() {
                    return Err(Failure::domain(DomainError::Sync(format!(
                        "download {rel_path} failed ({status})"
                    ))));
                }
                return Ok(bytes.to_vec());
            }
            let bytes = resp
                .bytes()
                .await
                .map_err(|e| Failure::offline("read download body", e))?;
            if !status.is_success() {
                return Err(Failure::domain(DomainError::Sync(format!(
                    "download {rel_path} failed ({status})"
                ))));
            }
            if status == StatusCode::PARTIAL_CONTENT && existing_len > 0 {
                use std::io::Write;
                let mut file = fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(&part)
                    .map_err(|e| Failure::domain(DomainError::io("open partial download", e)))?;
                file.write_all(&bytes)
                    .map_err(|e| Failure::domain(DomainError::io("append partial download", e)))?;
                let _ = file.sync_all();
                drop(file);
                let full = fs::read(&part)
                    .map_err(|e| Failure::domain(DomainError::io("read partial download", e)))?;
                let _ = fs::remove_file(&part);
                return Ok(full);
            }
            let _ = fs::remove_file(&part);
            return Ok(bytes.to_vec());
        }

        let resp = self
            .request(Method::GET, &self.file_url(rel_path))
            .send()
            .await
            .map_err(|e| Failure::offline("download file", e))?;
        let status = resp.status();
        let bytes = resp
            .bytes()
            .await
            .map_err(|e| Failure::offline("read download body", e))?;
        if !status.is_success() {
            return Err(Failure::domain(DomainError::Sync(format!(
                "download {rel_path} failed ({status})"
            ))));
        }
        Ok(bytes.to_vec())
    }

    async fn push_file(
        &self,
        rel_path: &str,
        bytes: &[u8],
        base_sha256: Option<&str>,
    ) -> Result<PushResult, Failure> {
        if bytes.len() >= CHUNK_THRESHOLD_BYTES {
            return self.chunked_upload(rel_path, bytes, base_sha256).await;
        }
        let mut req = self
            .request(Method::PUT, &self.file_url(rel_path))
            .header("Content-Type", "application/octet-stream")
            .body(bytes.to_vec());
        if let Some(base) = base_sha256 {
            req = req.header("If-Match", format!("\"{base}\""));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| Failure::offline("upload file", e))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| Failure::offline("read upload response", e))?;
        if status == StatusCode::CONFLICT {
            return Ok(PushResult::Conflict);
        }
        if !status.is_success() {
            return Err(Failure::domain(DomainError::Sync(format!(
                "upload {rel_path} failed ({status}): {}",
                api_message(&text)
            ))));
        }
        let parsed =
            serde_json::from_str::<FileWriteResponse>(&text).unwrap_or(FileWriteResponse {
                sha256: None,
                size_bytes: None,
                rev: None,
            });
        Ok(PushResult::Uploaded {
            sha256: parsed.sha256.unwrap_or_default(),
            size_bytes: parsed.size_bytes.unwrap_or(bytes.len() as u64),
            rev: parsed.rev.unwrap_or(0),
        })
    }

    async fn chunked_upload(
        &self,
        rel_path: &str,
        bytes: &[u8],
        base_sha256: Option<&str>,
    ) -> Result<PushResult, Failure> {
        ensure_sync_dirs(&self.root).map_err(Failure::domain)?;
        let total = bytes.len() as u64;
        let expected_sha = sha256_hex(bytes);

        let mut upload_id: Option<String> = None;
        let mut chunk_size: u64 = default_chunk_size();
        let mut offset: u64 = 0;

        if let Ok(Some(pending)) = load_pending(&self.root, rel_path) {
            if pending.expected_sha256 == expected_sha && pending.total_bytes == total {
                // Query server for already-received bytes and resume from there.
                match self.query_upload_status(&pending.upload_id).await {
                    Ok(Some(received)) => {
                        upload_id = Some(pending.upload_id.clone());
                        chunk_size = pending.chunk_size.max(1);
                        offset = received.min(total);
                    }
                    Ok(None) => {
                        let _ = remove_pending(&self.root, rel_path);
                    }
                    Err(f) if f.offline => return Err(f),
                    Err(_) => {
                        let _ = remove_pending(&self.root, rel_path);
                    }
                }
            } else {
                let _ = remove_pending(&self.root, rel_path);
            }
        }

        if upload_id.is_none() {
            let init_body = InitUploadRequest {
                path: rel_path,
                total_bytes: total,
                expected_sha256: &expected_sha,
                expected_base_sha256: base_sha256,
            };
            let resp = self
                .request(Method::POST, &self.uploads_url())
                .json(&init_body)
                .send()
                .await
                .map_err(|e| Failure::offline("init upload", e))?;
            let status = resp.status();
            let text = resp
                .text()
                .await
                .map_err(|e| Failure::offline("read init upload response", e))?;
            if status == StatusCode::CONFLICT {
                return Ok(PushResult::Conflict);
            }
            if !status.is_success() {
                return Err(Failure::domain(DomainError::Sync(format!(
                    "init upload {rel_path} failed ({status}): {}",
                    api_message(&text)
                ))));
            }
            let parsed: InitUploadResponse = serde_json::from_str(&text).map_err(|e| {
                Failure::domain(DomainError::Sync(format!("parse init upload: {e}")))
            })?;
            upload_id = Some(parsed.upload_id);
            chunk_size = parsed.chunk_size.max(1);
            offset = 0;
        }

        let upload_id = upload_id
            .ok_or_else(|| Failure::domain(DomainError::Sync("missing upload id".to_string())))?;

        loop {
            if offset >= total {
                break;
            }
            let bookmark = PendingUpload {
                upload_id: upload_id.clone(),
                path: rel_path.to_string(),
                total_bytes: total,
                next_offset: offset,
                expected_sha256: expected_sha.clone(),
                chunk_size,
            };
            save_pending(&self.root, &bookmark).map_err(Failure::domain)?;

            let start = offset as usize;
            let end_exclusive = (offset + chunk_size).min(total) as usize;
            let end_inclusive = end_exclusive.saturating_sub(1);
            let chunk = &bytes[start..end_exclusive];
            let range_header = format!("bytes {start}-{end_inclusive}/{total}");
            let resp = self
                .request(Method::PUT, &self.upload_url(&upload_id))
                .header("Content-Range", range_header)
                .header("Content-Type", "application/octet-stream")
                .body(chunk.to_vec())
                .send();
            let resp = match resp.await {
                Ok(r) => r,
                Err(e) => {
                    let _ = save_pending(
                        &self.root,
                        &PendingUpload {
                            upload_id,
                            path: rel_path.to_string(),
                            total_bytes: total,
                            next_offset: offset,
                            expected_sha256: expected_sha,
                            chunk_size,
                        },
                    );
                    return Err(Failure::offline("upload chunk", e));
                }
            };
            let status = resp.status();
            let text = resp
                .text()
                .await
                .map_err(|e| Failure::offline("read chunk response", e))?;
            if status == StatusCode::CONFLICT {
                return Ok(PushResult::Conflict);
            }
            if !status.is_success() {
                return Err(Failure::domain(DomainError::Sync(format!(
                    "upload chunk for {rel_path} failed ({status}): {}",
                    api_message(&text)
                ))));
            }
            offset = end_exclusive as u64;
            save_pending(
                &self.root,
                &PendingUpload {
                    upload_id: upload_id.clone(),
                    path: rel_path.to_string(),
                    total_bytes: total,
                    next_offset: offset,
                    expected_sha256: expected_sha.clone(),
                    chunk_size,
                },
            )
            .map_err(Failure::domain)?;
        }

        let resp = self
            .request(
                Method::POST,
                &format!("{}/commit", self.upload_url(&upload_id)),
            )
            .send()
            .await
            .map_err(|e| Failure::offline("commit upload", e))?;
        let status = resp.status();
        let text = resp
            .text()
            .await
            .map_err(|e| Failure::offline("read commit response", e))?;
        if status == StatusCode::CONFLICT {
            return Ok(PushResult::Conflict);
        }
        if !status.is_success() {
            return Err(Failure::domain(DomainError::Sync(format!(
                "commit upload {rel_path} failed ({status}): {}",
                api_message(&text)
            ))));
        }
        let parsed: CommitUploadResponse = serde_json::from_str(&text)
            .map_err(|e| Failure::domain(DomainError::Sync(format!("parse commit upload: {e}"))))?;
        let _ = remove_pending(&self.root, rel_path);
        Ok(PushResult::Uploaded {
            sha256: if parsed.sha256.is_empty() {
                expected_sha
            } else {
                parsed.sha256
            },
            size_bytes: if parsed.size_bytes == 0 {
                total
            } else {
                parsed.size_bytes
            },
            rev: parsed.rev,
        })
    }

    /// Returns `Ok(Some(receivedBytes))`, `Ok(None)` if the upload session no
    /// longer exists, or an offline/domain error.
    async fn query_upload_status(&self, upload_id: &str) -> Result<Option<u64>, Failure> {
        let resp = self
            .request(Method::GET, &self.upload_url(upload_id))
            .send()
            .await
            .map_err(|e| Failure::offline("query upload status", e))?;
        let status = resp.status();
        if status == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        let text = resp
            .text()
            .await
            .map_err(|e| Failure::offline("read upload status", e))?;
        if !status.is_success() {
            return Ok(None);
        }
        let parsed: UploadStatusResponse = serde_json::from_str(&text)
            .map_err(|e| Failure::domain(DomainError::Sync(format!("parse upload status: {e}"))))?;
        Ok(Some(parsed.received_bytes))
    }

    async fn delete_file(
        &self,
        rel_path: &str,
        base_sha256: Option<&str>,
    ) -> Result<DeleteResult, Failure> {
        let mut req = self.request(Method::DELETE, &self.file_url(rel_path));
        if let Some(base) = base_sha256 {
            req = req.header("If-Match", format!("\"{base}\""));
        }
        let resp = req
            .send()
            .await
            .map_err(|e| Failure::offline("delete remote file", e))?;
        let status = resp.status();
        if status == StatusCode::CONFLICT {
            return Ok(DeleteResult::Conflict);
        }
        if status == StatusCode::NOT_FOUND {
            return Ok(DeleteResult::NotFound);
        }
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            return Err(Failure::domain(DomainError::Sync(format!(
                "delete {rel_path} failed ({status}): {}",
                api_message(&text)
            ))));
        }
        Ok(DeleteResult::Deleted)
    }

    /// Resolves a conflict non-destructively and pushes the outcome so both
    /// clients converge.
    pub async fn resolve_conflict(
        &self,
        conflict_id: &str,
        strategy: SyncResolutionStrategy,
        merged_content: Option<&str>,
    ) -> Result<(), DomainError> {
        let mut state = self.load_or_create_state()?;
        let outcome: ResolutionOutcome = apply_conflict_resolution(
            &self.root,
            &mut state,
            conflict_id,
            strategy,
            merged_content,
        )?;
        save_state(&self.root, &state)?;

        if is_markdown_path(&outcome.path) {
            if let Ok(backend) = papyrion_storage::LocalStorageBackend::open_project(&self.root) {
                let _ = backend.rebuild_project_index();
            }
        }

        for rel_path in &outcome.files_to_delete {
            match self.delete_file(rel_path, None).await.map_err(|f| f.err)? {
                DeleteResult::Deleted | DeleteResult::NotFound => {
                    state.base_files.remove(rel_path);
                }
                DeleteResult::Conflict => {
                    return Err(DomainError::Sync(format!(
                        "server reported an unexpected conflict while deleting resolved file {rel_path}"
                    )));
                }
            }
        }

        for rel_path in &outcome.files_to_push {
            let full = self.root.join(rel_path);
            if !full.is_file() {
                continue;
            }
            let bytes = fs::read(&full)
                .map_err(|e| DomainError::io(format!("read resolved file {rel_path}"), e))?;
            match self
                .push_file(rel_path, &bytes, None)
                .await
                .map_err(|f| f.err)?
            {
                PushResult::Uploaded {
                    sha256,
                    size_bytes,
                    rev,
                } => {
                    state.base_files.insert(
                        rel_path.clone(),
                        BaseFileState {
                            sha256: if sha256.is_empty() {
                                sha256_hex(&bytes)
                            } else {
                                sha256
                            },
                            size_bytes: if size_bytes == 0 {
                                bytes.len() as u64
                            } else {
                                size_bytes
                            },
                            rev,
                        },
                    );
                }
                PushResult::Conflict => {
                    return Err(DomainError::Sync(format!(
                        "server reported an unexpected conflict while pushing resolved file {rel_path}"
                    )));
                }
            }
        }
        save_state(&self.root, &state)?;
        let status = if state.unresolved_conflicts.is_empty() {
            SyncStateStatus::Synced
        } else {
            SyncStateStatus::Conflicts
        };
        save_status_file(&self.root, status, None)?;
        Ok(())
    }

    /// Reads local sync status for UI display without performing network I/O.
    pub fn load_status(&self) -> Result<SyncStatusPayload, DomainError> {
        let state = load_state(&self.root)?
            .unwrap_or_else(|| SyncState::new(&self.base_url, &self.remote_project_id));
        let pending_uploads = list_pending(&self.root)?.len();
        let status_file = load_status_file(&self.root);
        let status = if !state.unresolved_conflicts.is_empty() {
            SyncStateStatus::Conflicts
        } else {
            status_file
                .as_ref()
                .map(|s| s.status)
                .unwrap_or(if state.last_synced_at.is_some() {
                    SyncStateStatus::Synced
                } else {
                    SyncStateStatus::LocalOnly
                })
        };
        Ok(SyncStatusPayload {
            project_id: self.project_id.clone(),
            status,
            last_synced_at: state.last_synced_at,
            last_synced_rev: if state.last_synced_at.is_some() {
                Some(state.last_synced_rev)
            } else {
                None
            },
            conflict_count: state.unresolved_conflicts.len(),
            conflicts: state.unresolved_conflicts.clone(),
            pending_uploads,
            message: status_file.and_then(|s| s.message),
        })
    }
}

fn is_markdown_path(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

fn sha256_hex(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

fn encode_path(path: &str) -> String {
    path.split('/')
        .map(encode_segment)
        .collect::<Vec<_>>()
        .join("/")
}

fn encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for b in segment.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn api_message(body: &str) -> String {
    if let Ok(value) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(msg) = value.get("message").and_then(|m| m.as_str()) {
            return msg.to_string();
        }
    }
    let trimmed = body.trim();
    if trimmed.len() > 200 {
        format!("{}…", &trimmed[..200])
    } else {
        trimmed.to_string()
    }
}

/// Helper used by tests / callers to build a manifest map from core entries.
pub fn manifest_entries_to_map(files: &[FileManifestEntry]) -> BTreeMap<String, FileMeta> {
    files
        .iter()
        .map(|f| {
            (
                f.path.clone(),
                FileMeta {
                    sha256: f.sha256.clone(),
                    size_bytes: f.size_bytes,
                },
            )
        })
        .collect()
}
