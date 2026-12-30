use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

use chrono::{DateTime, Utc};
use papyrion_core::{
    BacklinkEntry, BrokenLinkEntry, DocumentMetadata, DocumentPayload, DomainError, FileKind,
    FileNode, FrontmatterPatch, FrontmatterValue, RelPath, SaveDocumentResult, SearchHit,
    SearchQuery, VersionSnapshot,
};
use papyrion_markdown::{parse_document_metadata, patch_frontmatter};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::assets::{import_asset_bytes, import_asset_from_file, AssetImportResult};
use crate::atomic::{atomic_write_bytes_with_hash, sha256_file};
use crate::backend::StorageBackend;
use crate::index::{MetadataFacets, NoteCompletion, ProjectIndex};
use crate::recovery::RecoveryManager;
use crate::versions::{RetentionPolicy, VersionManager};

const DEFAULT_BOARD_JSON: &str = r##"{
  "type": "excalidraw",
  "version": 2,
  "source": "https://excalidraw.com",
  "elements": [],
  "appState": {
    "gridSize": null,
    "viewBackgroundColor": "#FAF7F0"
  },
  "files": {}
}"##;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoardPayload {
    pub path: String,
    pub json_content: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreatedBoard {
    pub path: String,
    pub content: String,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RebuildIndexResult {
    pub indexed_docs: usize,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DocumentLinksResult {
    pub outgoing: Vec<papyrion_core::InternalLinkRef>,
    pub backlinks: Vec<BacklinkEntry>,
}

/// Local filesystem storage backend (`docs/ARCHITECTURE.md`, `docs/STORAGE_AND_RECOVERY.md`).
pub struct LocalStorageBackend {
    root: PathBuf,
    canonical_root: PathBuf,
    config: papyrion_core::ProjectConfig,
    index: ProjectIndex,
    versions: VersionManager,
    recovery: RecoveryManager,
}

impl LocalStorageBackend {
    /// Creates a brand-new project at `root`. Fails with `AlreadyExists` if a
    /// Papyrion config already exists in that folder.
    pub fn create_project(root: &Path, name: &str) -> Result<Self, DomainError> {
        let config_path = root.join(".papyrion").join("config.json");
        if config_path.exists() {
            return Err(DomainError::AlreadyExists(format!(
                "project already exists at {}",
                root.display()
            )));
        }
        Self::init_at(root, Some(name))
    }

    /// Opens an existing project (or adopts an ordinary folder by creating its
    /// `.papyrion/config.json` when missing).
    pub fn open_project(root: &Path) -> Result<Self, DomainError> {
        let folder_name = root
            .file_name()
            .and_then(|n| n.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("Papyrion Project")
            .to_string();
        Self::init_at(root, Some(&folder_name))
    }

    fn init_at(root: &Path, name: Option<&str>) -> Result<Self, DomainError> {
        fs::create_dir_all(root)
            .map_err(|e| DomainError::io(format!("create root {}", root.display()), e))?;
        let canonical_root = root
            .canonicalize()
            .map_err(|e| DomainError::io(format!("canonicalize {}", root.display()), e))?;

        let papyrion_dir = canonical_root.join(".papyrion");
        fs::create_dir_all(&papyrion_dir).map_err(|e| DomainError::io("create .papyrion", e))?;

        let config_path = papyrion_dir.join("config.json");
        let config: papyrion_core::ProjectConfig = if config_path.exists() {
            let raw = fs::read_to_string(&config_path)
                .map_err(|e| DomainError::io("read config.json", e))?;
            serde_json::from_str(&raw).map_err(|e| {
                DomainError::Validation(format!("invalid .papyrion/config.json: {e}"))
            })?
        } else {
            let cfg = papyrion_core::ProjectConfig::new(
                papyrion_core::new_id(),
                name.unwrap_or("Papyrion Project"),
                Utc::now(),
            );
            let bytes = serde_json::to_vec_pretty(&cfg)
                .map_err(|e| DomainError::Internal(format!("serialize config: {e}")))?;
            atomic_write_bytes_with_hash(&config_path, &bytes)?;
            cfg
        };

        // Standard directories.
        let assets_dir = config.assets_dir.clone();
        for dir in [
            "Assets/Images".to_string(),
            "Assets/Videos".to_string(),
            "Assets/Audio".to_string(),
            "Assets/Attachments".to_string(),
            format!("{assets_dir}/Images"),
            format!("{assets_dir}/Videos"),
            format!("{assets_dir}/Audio"),
            format!("{assets_dir}/Attachments"),
            config.boards_dir.clone(),
            "Notes".to_string(),
        ] {
            let dir_path = canonical_root.join(&dir);
            fs::create_dir_all(&dir_path)
                .map_err(|e| DomainError::io(format!("create dir {dir}"), e))?;
        }

        // Default .gitignore — never overwrite an existing one.
        let gitignore_path = canonical_root.join(".gitignore");
        if !gitignore_path.exists() {
            atomic_write_bytes_with_hash(
                &gitignore_path,
                papyrion_core::DEFAULT_PROJECT_GITIGNORE.as_bytes(),
            )?;
        }

        let policy = RetentionPolicy {
            max_auto_snapshots: config.version_history.max_auto_snapshots_per_doc as usize,
            ..RetentionPolicy::default()
        };
        let versions = VersionManager::with_policy(&canonical_root, policy);
        let recovery = RecoveryManager::new(&canonical_root, config.id.clone());
        let index = ProjectIndex::open(&canonical_root, &config.id)?;
        index.ensure_fresh()?;

        Ok(Self {
            root: canonical_root.clone(),
            canonical_root,
            config,
            index,
            versions,
            recovery,
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn config(&self) -> &papyrion_core::ProjectConfig {
        &self.config
    }

    pub fn versions(&self) -> &VersionManager {
        &self.versions
    }

    pub fn recovery(&self) -> &RecoveryManager {
        &self.recovery
    }

    // ---------------------------------------------------------------------
    // Path validation & confinement
    // ---------------------------------------------------------------------

    /// Parses and validates a public (non-`.papyrion`) relative path.
    pub fn validate_public_path(&self, raw: &str) -> Result<RelPath, DomainError> {
        let rel = RelPath::parse(raw)?;
        if rel.is_internal_papyrion() {
            return Err(DomainError::Validation(format!(
                "path inside .papyrion is not allowed: {raw}"
            )));
        }
        Ok(rel)
    }

    /// Validates `rel` (must be public) and resolves it safely inside root,
    /// rejecting symlink escapes with `PathOutsideProject`.
    pub fn resolve_safe_path(&self, rel: &RelPath) -> Result<PathBuf, DomainError> {
        let candidate = self.canonical_root.join(rel.as_str());

        // Find nearest existing ancestor and verify it canonicalizes inside root.
        let mut ancestor: &Path = &candidate;
        loop {
            if ancestor.symlink_metadata().is_ok() {
                break;
            }
            match ancestor.parent() {
                Some(parent) => ancestor = parent,
                None => {
                    return Err(DomainError::PathOutsideProject(format!(
                        "path cannot be resolved inside project: {}",
                        rel
                    )));
                }
            }
        }
        let canonical_ancestor = ancestor.canonicalize().map_err(|e| {
            DomainError::PathOutsideProject(format!(
                "cannot canonicalize {}: {e}",
                ancestor.display()
            ))
        })?;
        if !canonical_ancestor.starts_with(&self.canonical_root) {
            return Err(DomainError::PathOutsideProject(format!(
                "path escapes project root via symlink: {}",
                rel
            )));
        }
        if candidate.symlink_metadata().is_ok() {
            let canonical_candidate = candidate.canonicalize().map_err(|e| {
                DomainError::PathOutsideProject(format!(
                    "cannot canonicalize {}: {e}",
                    candidate.display()
                ))
            })?;
            if !canonical_candidate.starts_with(&self.canonical_root) {
                return Err(DomainError::PathOutsideProject(format!(
                    "symlink target escapes project root: {}",
                    rel
                )));
            }
        }
        Ok(candidate)
    }

    fn resolve_public_str(&self, raw: &str) -> Result<(RelPath, PathBuf), DomainError> {
        let rel = self.validate_public_path(raw)?;
        let path = self.resolve_safe_path(&rel)?;
        Ok((rel, path))
    }

    fn check_expected_sha(
        &self,
        rel: &RelPath,
        path: &Path,
        expected: Option<&str>,
    ) -> Result<(), DomainError> {
        let Some(expected) = expected else {
            return Ok(());
        };
        let actual = if path.is_file() {
            sha256_file(path)?
        } else {
            String::new()
        };
        if actual != expected {
            return Err(DomainError::Conflict {
                path: rel.as_str().to_string(),
                expected_sha256: expected.to_string(),
                actual_sha256: actual,
            });
        }
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Tree & file management
    // ---------------------------------------------------------------------

    pub fn list_tree(&self) -> Result<Vec<FileNode>, DomainError> {
        self.build_children(&self.root, "")
    }

    fn build_children(&self, dir: &Path, rel_prefix: &str) -> Result<Vec<FileNode>, DomainError> {
        let mut nodes = Vec::new();
        let read_dir = match fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(nodes),
            Err(e) => return Err(DomainError::io(format!("read_dir {}", dir.display()), e)),
        };
        for entry in read_dir {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            let name = entry.file_name().to_string_lossy().to_string();
            if name == ".papyrion"
                || name == ".git"
                || name == "node_modules"
                || name == ".DS_Store"
            {
                continue;
            }
            if name.ends_with(".papyrion.tmp") || name.ends_with(".papyrion.partial") {
                continue;
            }
            let path = entry.path();
            let rel_str = if rel_prefix.is_empty() {
                name.clone()
            } else {
                format!("{rel_prefix}/{name}")
            };
            let Ok(rel) = RelPath::parse(&rel_str) else {
                continue;
            };
            let Ok(sym_meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if sym_meta.file_type().is_symlink() {
                // Include only symlinks that resolve inside the project root.
                match path.canonicalize() {
                    Ok(canon) if canon.starts_with(&self.canonical_root) && canon.is_file() => {}
                    _ => continue,
                }
            }
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let modified_at = meta
                .modified()
                .ok()
                .map(DateTime::<Utc>::from)
                .unwrap_or_else(Utc::now);
            if meta.is_dir() {
                let children = self.build_children(&path, &rel_str)?;
                nodes.push(FileNode {
                    name,
                    path: rel_str,
                    kind: FileKind::Folder,
                    size_bytes: None,
                    modified_at: Some(modified_at),
                    children: Some(children),
                });
            } else if meta.is_file() {
                let kind = FileKind::from_path(&rel);
                nodes.push(FileNode {
                    name,
                    path: rel_str,
                    kind,
                    size_bytes: Some(meta.len()),
                    modified_at: Some(modified_at),
                    children: None,
                });
            }
        }
        nodes.sort_by(|a, b| {
            let a_folder = a.kind == FileKind::Folder;
            let b_folder = b.kind == FileKind::Folder;
            b_folder
                .cmp(&a_folder)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Ok(nodes)
    }

    pub fn create_folder(&self, path: &str) -> Result<FileNode, DomainError> {
        let (rel, full) = self.resolve_public_str(path)?;
        if full.exists() {
            return Err(DomainError::AlreadyExists(rel.as_str().to_string()));
        }
        fs::create_dir_all(&full)
            .map_err(|e| DomainError::io(format!("create folder {}", full.display()), e))?;
        let meta = fs::metadata(&full).map_err(|e| DomainError::io("metadata", e))?;
        Ok(FileNode {
            name: rel.file_name().to_string(),
            path: rel.as_str().to_string(),
            kind: FileKind::Folder,
            size_bytes: None,
            modified_at: meta.modified().ok().map(DateTime::<Utc>::from),
            children: Some(Vec::new()),
        })
    }

    pub fn create_document(
        &self,
        path: &str,
        title: Option<&str>,
    ) -> Result<DocumentPayload, DomainError> {
        let mut rel = self.validate_public_path(path)?;
        if rel.extension().is_none() {
            rel = rel.with_file_name(&format!("{}.md", rel.file_name()))?;
        }
        let full = self.resolve_safe_path(&rel)?;
        if full.exists() {
            return Err(DomainError::AlreadyExists(rel.as_str().to_string()));
        }
        let stem = rel.stem().to_string();
        let title_str = title
            .map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .unwrap_or(stem.as_str());
        let mut patch = FrontmatterPatch::new();
        patch.set.push((
            "title".to_string(),
            FrontmatterValue::String(title_str.to_string()),
        ));
        patch.set.push((
            "created".to_string(),
            FrontmatterValue::String(Utc::now().format("%Y-%m-%d").to_string()),
        ));
        patch.set.push((
            "status".to_string(),
            FrontmatterValue::String(self.config.default_status.clone()),
        ));
        patch
            .set
            .push(("tags".to_string(), FrontmatterValue::Array(Vec::new())));
        let content = patch_frontmatter("", &patch)?;

        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }
        let outcome = atomic_write_bytes_with_hash(&full, content.as_bytes())?;
        if let Err(e) = self.index.upsert_document(
            &rel,
            &content,
            &outcome.sha256,
            system_time_epoch(&full),
            content.len() as i64,
        ) {
            warn!(error = %e, "failed index update after create_document");
        }
        let _ = self.index.rebuild_links_all();
        self.read_document(&rel)
    }

    /// Creates a note in `folder` (`""` is the project root), naming the file
    /// after its title and adding `_2`, `_3`… when that name is taken.
    pub fn create_note(&self, folder: &str, title: &str) -> Result<DocumentPayload, DomainError> {
        let title = title.trim();
        if title.is_empty() {
            return Err(DomainError::Validation(
                "note title must not be empty".to_string(),
            ));
        }
        let folder = folder.trim_end_matches('/');
        let stem = papyrion_core::note_file_stem(title);
        let mut suffix = 1u32;
        loop {
            let name = if suffix == 1 {
                format!("{stem}.md")
            } else {
                format!("{stem}_{suffix}.md")
            };
            let path = if folder.is_empty() {
                name
            } else {
                format!("{folder}/{name}")
            };
            match self.create_document(&path, Some(title)) {
                Err(DomainError::AlreadyExists(_)) => suffix += 1,
                other => return other,
            }
        }
    }

    pub fn create_board(&self, path: &str) -> Result<CreatedBoard, DomainError> {
        let mut rel = self.validate_public_path(path)?;
        if rel.extension().is_none() {
            rel = rel.with_file_name(&format!("{}.excalidraw", rel.file_name()))?;
        }
        let full = self.resolve_safe_path(&rel)?;
        if full.exists() {
            return Err(DomainError::AlreadyExists(rel.as_str().to_string()));
        }
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }
        let outcome = atomic_write_bytes_with_hash(&full, DEFAULT_BOARD_JSON.as_bytes())?;
        Ok(CreatedBoard {
            path: rel.as_str().to_string(),
            content: DEFAULT_BOARD_JSON.to_string(),
            sha256: outcome.sha256,
        })
    }

    pub fn read_document(&self, path: &RelPath) -> Result<DocumentPayload, DomainError> {
        if path.is_internal_papyrion() {
            return Err(DomainError::Validation(format!(
                "path inside .papyrion is not allowed: {path}"
            )));
        }
        let full = self.resolve_safe_path(path)?;
        if !full.is_file() {
            return Err(DomainError::NotFound(path.as_str().to_string()));
        }
        let bytes =
            fs::read(&full).map_err(|e| DomainError::io(format!("read {}", full.display()), e))?;
        let sha256 = crate::atomic::sha256_bytes(&bytes);
        let raw_content = String::from_utf8(bytes.clone()).map_err(|e| {
            DomainError::Validation(format!("document is not valid UTF-8: {} ({e})", path))
        })?;
        let (metadata, body_content) = parse_document_metadata(&raw_content);
        let meta = fs::metadata(&full).map_err(|e| DomainError::io("metadata", e))?;
        let modified_at = meta
            .modified()
            .ok()
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);
        Ok(DocumentPayload {
            project_id: self.config.id.clone(),
            path: path.as_str().to_string(),
            raw_content,
            body_content,
            metadata,
            sha256,
            modified_at,
            size_bytes: meta.len(),
        })
    }

    pub fn write_document(
        &self,
        path: &RelPath,
        content: &str,
        expected_sha256: Option<&str>,
    ) -> Result<SaveDocumentResult, DomainError> {
        if path.is_internal_papyrion() {
            return Err(DomainError::Validation(format!(
                "path inside .papyrion is not allowed: {path}"
            )));
        }
        let full = self.resolve_safe_path(path)?;
        let existed_before = full.exists();
        self.check_expected_sha(path, &full, expected_sha256)?;
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }
        let outcome = atomic_write_bytes_with_hash(&full, content.as_bytes())?;

        let mut auto_snapshot_created = false;
        match self.versions.maybe_create_auto_snapshot(
            path,
            content,
            self.config.version_history.auto_interval_seconds,
        ) {
            Ok(created) => auto_snapshot_created = created,
            Err(e) => warn!(error = %e, path = %path, "auto snapshot failed"),
        }

        let mtime = system_time_epoch_from_path(&full);
        if let Err(e) =
            self.index
                .upsert_document(path, content, &outcome.sha256, mtime, content.len() as i64)
        {
            warn!(error = %e, path = %path, "index update failed after write_document");
        } else if !existed_before {
            // A newly added note may resolve links that were previously broken
            // in other documents.
            if let Err(e) = self.index.rebuild_links_all() {
                warn!(error = %e, "link re-resolution failed after new document");
            }
        }

        let modified_at = fs::metadata(&full)
            .ok()
            .and_then(|m| m.modified().ok())
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);
        Ok(SaveDocumentResult {
            path: path.as_str().to_string(),
            sha256: outcome.sha256,
            modified_at,
            size_bytes: outcome.size_bytes,
            auto_snapshot_created,
        })
    }

    pub fn read_binary(&self, path: &RelPath) -> Result<Vec<u8>, DomainError> {
        if path.is_internal_papyrion() {
            return Err(DomainError::Validation(format!(
                "path inside .papyrion is not allowed: {path}"
            )));
        }
        let full = self.resolve_safe_path(path)?;
        if !full.is_file() {
            return Err(DomainError::NotFound(path.as_str().to_string()));
        }
        fs::read(&full).map_err(|e| DomainError::io(format!("read {}", full.display()), e))
    }

    pub fn write_binary(
        &self,
        path: &RelPath,
        bytes: &[u8],
        expected_sha256: Option<&str>,
    ) -> Result<String, DomainError> {
        if path.is_internal_papyrion() {
            return Err(DomainError::Validation(format!(
                "path inside .papyrion is not allowed: {path}"
            )));
        }
        let full = self.resolve_safe_path(path)?;
        self.check_expected_sha(path, &full, expected_sha256)?;
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }
        let outcome = atomic_write_bytes_with_hash(&full, bytes)?;
        Ok(outcome.sha256)
    }

    pub fn read_board(&self, path: &RelPath) -> Result<BoardPayload, DomainError> {
        let full = self.resolve_safe_path(path)?;
        if !full.is_file() {
            return Err(DomainError::NotFound(path.as_str().to_string()));
        }
        let bytes =
            fs::read(&full).map_err(|e| DomainError::io(format!("read {}", full.display()), e))?;
        let sha256 = crate::atomic::sha256_bytes(&bytes);
        let json_content = String::from_utf8(bytes)
            .map_err(|e| DomainError::Validation(format!("board is not valid UTF-8: {e}")))?;
        Ok(BoardPayload {
            path: path.as_str().to_string(),
            json_content,
            sha256,
        })
    }

    pub fn write_board(
        &self,
        path: &RelPath,
        json_content: &str,
        expected_sha256: Option<&str>,
    ) -> Result<SaveDocumentResult, DomainError> {
        serde_json::from_str::<serde_json::Value>(json_content).map_err(|e| {
            DomainError::Validation(format!("board content is not valid JSON: {e}"))
        })?;
        let full = self.resolve_safe_path(path)?;
        self.check_expected_sha(path, &full, expected_sha256)?;
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }
        let outcome = atomic_write_bytes_with_hash(&full, json_content.as_bytes())?;
        let modified_at = fs::metadata(&full)
            .ok()
            .and_then(|m| m.modified().ok())
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);
        Ok(SaveDocumentResult {
            path: path.as_str().to_string(),
            sha256: outcome.sha256,
            modified_at,
            size_bytes: outcome.size_bytes,
            auto_snapshot_created: false,
        })
    }

    pub fn rename_or_move(
        &self,
        from_path: &str,
        to_path: &str,
        update_references: bool,
    ) -> Result<Vec<String>, DomainError> {
        let from = self.validate_public_path(from_path)?;
        let to = self.validate_public_path(to_path)?;
        let from_full = self.resolve_safe_path(&from)?;
        let to_full = self.resolve_safe_path(&to)?;
        if !from_full.exists() {
            return Err(DomainError::NotFound(from.as_str().to_string()));
        }
        if to_full.exists() {
            return Err(DomainError::AlreadyExists(to.as_str().to_string()));
        }
        if let Some(parent) = to_full.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
        }

        // Compute file-level move mapping before renaming.
        let mut mapping: Vec<(String, String)> = Vec::new();
        if from_full.is_dir() {
            for entry in walkdir::WalkDir::new(&from_full).into_iter().flatten() {
                if !entry.file_type().is_file() {
                    continue;
                }
                if let Ok(rel_inside) = entry.path().strip_prefix(&from_full) {
                    mapping.push((
                        format!(
                            "{}/{}",
                            from.as_str(),
                            rel_inside.to_string_lossy().replace('\\', "/")
                        ),
                        format!(
                            "{}/{}",
                            to.as_str(),
                            rel_inside.to_string_lossy().replace('\\', "/")
                        ),
                    ));
                }
            }
        } else {
            mapping.push((from.as_str().to_string(), to.as_str().to_string()));
        }

        fs::rename(&from_full, &to_full).map_err(|e| {
            DomainError::io(
                format!("rename {} -> {}", from_full.display(), to_full.display()),
                e,
            )
        })?;

        let mut updated_files: Vec<String> = Vec::new();
        if update_references {
            let mut docs: Vec<(RelPath, String)> = Vec::new();
            for entry in walkdir::WalkDir::new(&self.root)
                .into_iter()
                .filter_entry(|e| {
                    let name = e.file_name().to_string_lossy();
                    !(e.file_type().is_dir()
                        && (name == ".papyrion" || name == ".git" || name == "node_modules"))
                })
                .flatten()
            {
                if !entry.file_type().is_file() {
                    continue;
                }
                let path = entry.path();
                let is_md = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.eq_ignore_ascii_case("md"))
                    .unwrap_or(false);
                if !is_md {
                    continue;
                }
                let Ok(rel_raw) = path.strip_prefix(&self.root) else {
                    continue;
                };
                let rel_str = rel_raw.to_string_lossy().replace('\\', "/");
                let Ok(rel) = RelPath::parse(&rel_str) else {
                    continue;
                };
                if rel.is_internal_papyrion() {
                    continue;
                }
                if let Ok(raw) = fs::read_to_string(path) {
                    docs.push((rel, raw));
                }
            }

            for (doc_rel, raw) in docs {
                let mut current = raw;
                let mut changed = false;
                for (old_target, new_target) in &mapping {
                    let (rewritten, did_change) = papyrion_markdown::rewrite_links_on_move(
                        doc_rel.as_str(),
                        &current,
                        old_target,
                        new_target,
                        None,
                    );
                    if did_change {
                        current = rewritten;
                        changed = true;
                    }
                }
                if changed {
                    let doc_full = self.root.join(doc_rel.as_str());
                    if atomic_write_bytes_with_hash(&doc_full, current.as_bytes()).is_ok() {
                        updated_files.push(doc_rel.as_str().to_string());
                    }
                }
            }
            updated_files.sort();
            updated_files.dedup();
        }

        if let Err(e) = self.index.rebuild_all() {
            warn!(error = %e, "index rebuild after move failed");
        }
        Ok(updated_files)
    }

    pub fn delete_entry(&self, path: &str) -> Result<(), DomainError> {
        let rel = self.validate_public_path(path)?;
        let full = self.resolve_safe_path(&rel)?;
        if !full.exists() {
            return Err(DomainError::NotFound(rel.as_str().to_string()));
        }
        if full.is_dir() {
            fs::remove_dir_all(&full)
                .map_err(|e| DomainError::io(format!("remove dir {}", full.display()), e))?;
        } else {
            fs::remove_file(&full)
                .map_err(|e| DomainError::io(format!("remove file {}", full.display()), e))?;
        }
        let _ = self.recovery.clear_journal(&rel);
        if let Err(e) = self.index.rebuild_all() {
            warn!(error = %e, "index rebuild after delete failed");
        }
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Frontmatter, assets, links
    // ---------------------------------------------------------------------

    pub fn patch_document_frontmatter(
        &self,
        raw_content: &str,
        patch: &FrontmatterPatch,
    ) -> Result<(String, String, DocumentMetadata), DomainError> {
        let patched = patch_frontmatter(raw_content, patch)?;
        let (metadata, body) = parse_document_metadata(&patched);
        Ok((patched, body, metadata))
    }

    pub fn import_asset_bytes(
        &self,
        source_doc_path: &RelPath,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<AssetImportResult, DomainError> {
        if source_doc_path.is_internal_papyrion() {
            return Err(DomainError::Validation(
                "cannot import asset from internal path".to_string(),
            ));
        }
        // Reject symlinked source document folders that escape the project root.
        let _ = self.resolve_safe_path(source_doc_path)?;
        import_asset_bytes(&self.root, source_doc_path, file_name, bytes)
    }

    pub fn import_asset_from_file(
        &self,
        source_doc_path: &RelPath,
        source_file_path: &Path,
    ) -> Result<AssetImportResult, DomainError> {
        if source_doc_path.is_internal_papyrion() {
            return Err(DomainError::Validation(
                "cannot import asset from internal path".to_string(),
            ));
        }
        let _ = self.resolve_safe_path(source_doc_path)?;
        import_asset_from_file(&self.root, source_doc_path, source_file_path)
    }

    pub fn resolve_asset_file(&self, raw_path: &str) -> Result<(PathBuf, String), DomainError> {
        let (_, full) = self.resolve_public_str(raw_path)?;
        if !full.is_file() {
            return Err(DomainError::NotFound(raw_path.to_string()));
        }
        let mime = mime_guess::from_path(&full)
            .first_or_octet_stream()
            .to_string();
        Ok((full, mime))
    }

    pub fn get_document_links(
        &self,
        doc_path: &RelPath,
    ) -> Result<DocumentLinksResult, DomainError> {
        let outgoing = self.index.get_outgoing_links(doc_path)?;
        let backlinks = self.index.get_backlinks(doc_path)?;
        Ok(DocumentLinksResult {
            outgoing,
            backlinks,
        })
    }

    pub fn list_broken_links(&self) -> Result<Vec<BrokenLinkEntry>, DomainError> {
        self.index.list_broken_links()
    }

    pub fn list_note_completions(&self, query: &str) -> Result<Vec<NoteCompletion>, DomainError> {
        self.index.list_note_completions(query)
    }

    pub fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, DomainError> {
        let mut hits = self.index.search(query)?;
        crate::index::attach_project_meta(&mut hits, &self.config.id, &self.config.name);
        Ok(hits)
    }

    pub fn list_metadata_facets(&self) -> Result<MetadataFacets, DomainError> {
        self.index.metadata_facets()
    }

    pub fn rebuild_project_index(&self) -> Result<RebuildIndexResult, DomainError> {
        let start = Instant::now();
        self.index.rebuild_all()?;
        let indexed_docs = self.index.count_documents()?;
        Ok(RebuildIndexResult {
            indexed_docs,
            duration_ms: start.elapsed().as_millis() as u64,
        })
    }

    // ---------------------------------------------------------------------
    // Recovery & version history
    // ---------------------------------------------------------------------

    pub fn write_recovery_journal(
        &self,
        doc_path: &RelPath,
        content: &str,
        base_sha256: Option<&str>,
    ) -> Result<(), DomainError> {
        if doc_path.is_internal_papyrion() {
            return Err(DomainError::Validation(
                "cannot write recovery journal for internal path".to_string(),
            ));
        }
        self.recovery.write_journal(doc_path, content, base_sha256)
    }

    pub fn clear_recovery_journal(&self, doc_path: &RelPath) -> Result<(), DomainError> {
        self.recovery.clear_journal(doc_path)
    }

    pub fn scan_recovery_entries(&self) -> Result<Vec<papyrion_core::RecoveryEntry>, DomainError> {
        self.recovery.scan_entries()
    }

    pub fn resolve_recovery(
        &self,
        entry_id: &str,
        resolution: papyrion_core::RecoveryResolution,
    ) -> Result<String, DomainError> {
        let resolved_path = self.recovery.resolve_recovery(entry_id, resolution)?;
        if let Err(e) = self.index.rebuild_all() {
            warn!(error = %e, "index rebuild after recovery resolution failed");
        }
        Ok(resolved_path)
    }

    pub fn list_versions(&self, doc_path: &RelPath) -> Result<Vec<VersionSnapshot>, DomainError> {
        if doc_path.is_internal_papyrion() {
            return Err(DomainError::Validation("invalid document path".to_string()));
        }
        self.versions.list_versions(doc_path)
    }

    pub fn read_version_content(
        &self,
        doc_path: &RelPath,
        snapshot_id: &str,
    ) -> Result<(VersionSnapshot, String), DomainError> {
        self.versions.read_version_content(doc_path, snapshot_id)
    }

    pub fn create_checkpoint(
        &self,
        doc_path: &RelPath,
        label: Option<&str>,
    ) -> Result<VersionSnapshot, DomainError> {
        let full = self.resolve_safe_path(doc_path)?;
        if !full.is_file() {
            return Err(DomainError::NotFound(doc_path.as_str().to_string()));
        }
        let content = fs::read_to_string(&full)
            .map_err(|e| DomainError::io(format!("read {}", full.display()), e))?;
        self.versions.create_snapshot(
            doc_path,
            papyrion_core::SnapshotKind::Checkpoint,
            label.map(|s| s.to_string()),
            &content,
        )
    }

    pub fn restore_version(
        &self,
        doc_path: &RelPath,
        snapshot_id: &str,
    ) -> Result<DocumentPayload, DomainError> {
        let _restored = self.versions.restore_version(doc_path, snapshot_id)?;
        if let Err(e) = self.index.rebuild_all() {
            warn!(error = %e, "index rebuild after version restore failed");
        }
        self.read_document(doc_path)
    }

    pub fn resolve_safe_path_for_tests(&self, rel: &RelPath) -> Result<PathBuf, DomainError> {
        self.resolve_safe_path(rel)
    }
}

fn system_time_epoch(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn system_time_epoch_from_path(path: &Path) -> i64 {
    system_time_epoch(path)
}

#[async_trait::async_trait]
impl StorageBackend for LocalStorageBackend {
    fn project_id(&self) -> &str {
        &self.config.id
    }

    fn root_path(&self) -> &Path {
        &self.root
    }

    async fn list_tree(&self) -> Result<Vec<FileNode>, DomainError> {
        LocalStorageBackend::list_tree(self)
    }

    async fn read_document(&self, path: &RelPath) -> Result<DocumentPayload, DomainError> {
        LocalStorageBackend::read_document(self, path)
    }

    async fn write_document(
        &self,
        path: &RelPath,
        content: &str,
        expected_sha256: Option<&str>,
    ) -> Result<SaveDocumentResult, DomainError> {
        LocalStorageBackend::write_document(self, path, content, expected_sha256)
    }

    async fn read_binary(&self, path: &RelPath) -> Result<Vec<u8>, DomainError> {
        LocalStorageBackend::read_binary(self, path)
    }

    async fn write_binary(
        &self,
        path: &RelPath,
        bytes: &[u8],
        expected_sha256: Option<&str>,
    ) -> Result<String, DomainError> {
        LocalStorageBackend::write_binary(self, path, bytes, expected_sha256)
    }

    async fn create_folder(&self, path: &RelPath) -> Result<FileNode, DomainError> {
        LocalStorageBackend::create_folder(self, path.as_str())
    }

    async fn rename_or_move(
        &self,
        from: &RelPath,
        to: &RelPath,
        update_references: bool,
    ) -> Result<Vec<String>, DomainError> {
        LocalStorageBackend::rename_or_move(self, from.as_str(), to.as_str(), update_references)
    }

    async fn delete_entry(&self, path: &RelPath) -> Result<(), DomainError> {
        LocalStorageBackend::delete_entry(self, path.as_str())
    }

    async fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, DomainError> {
        LocalStorageBackend::search(self, query)
    }

    async fn get_backlinks(&self, path: &RelPath) -> Result<Vec<BacklinkEntry>, DomainError> {
        self.index.get_backlinks(path)
    }

    async fn list_broken_links(&self) -> Result<Vec<BrokenLinkEntry>, DomainError> {
        LocalStorageBackend::list_broken_links(self)
    }
}
