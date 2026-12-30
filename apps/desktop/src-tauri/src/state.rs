use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use chrono::Utc;
use papyrion_core::{
    ApiError, AppSettings, BrokenLinkEntry, DocumentMetadata, DocumentPayload, DomainError,
    FileNode, FrontmatterPatch, FrontmatterValue, ProjectMode, ProjectSummary, RecoveryEntry,
    RecoveryResolution, RelPath, SaveDocumentResult, SearchHit, SearchQuery, VersionSnapshot,
};
use papyrion_storage::{
    AssetImportResult, BoardPayload, CreatedBoard, DocumentLinksResult, LocalStorageBackend,
    MetadataFacets, NoteCompletion, ProjectRegistry, RebuildIndexResult, SettingsStore,
};
use serde::{Deserialize, Serialize};

use crate::credentials::CredentialStore;

/// Result of `patch_document_frontmatter` (`docs/CONTRACTS.md §2`).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PatchedFrontmatter {
    pub raw_content: String,
    pub body_content: String,
    pub metadata: DocumentMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenameOrMoveResult {
    pub updated_referencing_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolveRecoveryResult {
    pub resolved_path: String,
}

/// Shared desktop application state managed by Tauri.
///
/// All filesystem/business logic lives in `papyrion-storage`; this type only
/// caches open `LocalStorageBackend` instances and coordinates app-level stores.
pub struct DesktopState {
    config_dir: std::path::PathBuf,
    backends: Mutex<HashMap<String, Arc<LocalStorageBackend>>>,
    registry: ProjectRegistry,
    settings: SettingsStore,
    credentials: CredentialStore,
    close_confirmed: AtomicBool,
}

impl DesktopState {
    /// Creates state rooted at an explicit config directory (used by tests).
    pub fn new(config_dir: &Path) -> Result<Self, DomainError> {
        fs::create_dir_all(config_dir).map_err(|e| {
            DomainError::io(format!("create config dir {}", config_dir.display()), e)
        })?;
        let registry = ProjectRegistry::open(&config_dir.join("projects.json"))?;
        let settings = SettingsStore::open(&config_dir.join("settings.json"))?;
        let credentials = CredentialStore::open(&config_dir.join("credentials.json"))?;
        Ok(Self {
            config_dir: config_dir.to_path_buf(),
            backends: Mutex::new(HashMap::new()),
            registry,
            settings,
            credentials,
            close_confirmed: AtomicBool::new(false),
        })
    }

    /// Creates state rooted at the OS application config directory.
    pub fn from_default_config_dir() -> Result<Self, DomainError> {
        let dirs =
            directories::ProjectDirs::from("com", "Papyrion", "Papyrion").ok_or_else(|| {
                DomainError::Internal("cannot determine OS app config directory".to_string())
            })?;
        Self::new(dirs.config_dir())
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    fn lock_backends(
        &self,
    ) -> Result<std::sync::MutexGuard<'_, HashMap<String, Arc<LocalStorageBackend>>>, DomainError>
    {
        self.backends
            .lock()
            .map_err(|_| DomainError::Internal("backend cache mutex poisoned".to_string()))
    }

    fn cache_backend(&self, backend: Arc<LocalStorageBackend>) -> Result<(), DomainError> {
        let id = backend.config().id.clone();
        let mut map = self.lock_backends()?;
        map.insert(id, backend);
        Ok(())
    }

    /// Returns the open backend for `project_id`, lazily reopening local
    /// projects from the registry.
    pub fn backend_for(&self, project_id: &str) -> Result<Arc<LocalStorageBackend>, DomainError> {
        {
            let map = self.lock_backends()?;
            if let Some(backend) = map.get(project_id) {
                return Ok(backend.clone());
            }
        }
        let summary = self
            .registry
            .get(project_id)?
            .ok_or_else(|| DomainError::NotFound(format!("project {project_id}")))?;
        let backend = Arc::new(LocalStorageBackend::open_project(Path::new(
            &summary.root_path,
        ))?);
        self.cache_backend(backend.clone())?;
        Ok(backend)
    }

    fn summary_for_backend(backend: &LocalStorageBackend, touched: bool) -> ProjectSummary {
        let cfg = backend.config();
        ProjectSummary {
            id: cfg.id.clone(),
            name: cfg.name.clone(),
            mode: ProjectMode::Local,
            root_path: backend.root().to_string_lossy().to_string(),
            remote_url: None,
            remote_project_id: None,
            last_opened_at: if touched { Some(Utc::now()) } else { None },
            created_at: cfg.created_at,
        }
    }

    // ------------------------------------------------------------------
    // Projects & explorer
    // ------------------------------------------------------------------

    pub fn list_projects(&self) -> Result<Vec<ProjectSummary>, DomainError> {
        self.registry.list()
    }

    /// Returns a registered project summary or `NotFound`.
    pub fn project_summary(&self, project_id: &str) -> Result<ProjectSummary, DomainError> {
        self.registry
            .get(project_id)?
            .ok_or_else(|| DomainError::NotFound(format!("project {project_id}")))
    }

    /// Inserts or updates a project summary in the registry (used for remote
    /// working copies while preserving their `remote` mode).
    pub fn upsert_project_summary(
        &self,
        summary: ProjectSummary,
    ) -> Result<ProjectSummary, DomainError> {
        self.registry.upsert(summary)
    }

    /// Caches an already-open backend for faster subsequent access.
    pub fn register_backend(&self, backend: Arc<LocalStorageBackend>) -> Result<(), DomainError> {
        self.cache_backend(backend)
    }

    // ------------------------------------------------------------------
    // Remote sync credentials (app-level config dir, never inside projects)
    // ------------------------------------------------------------------

    pub fn save_credential_token(
        &self,
        server_url: &str,
        remote_project_id: &str,
        token: &str,
    ) -> Result<(), DomainError> {
        self.credentials
            .save_token(server_url, remote_project_id, token)
    }

    pub fn load_credential_token(
        &self,
        server_url: &str,
        remote_project_id: &str,
    ) -> Result<Option<String>, DomainError> {
        self.credentials.load_token(server_url, remote_project_id)
    }

    pub fn remove_credential_token(
        &self,
        server_url: &str,
        remote_project_id: &str,
    ) -> Result<(), DomainError> {
        self.credentials.remove_token(server_url, remote_project_id)
    }

    pub fn create_local_project(
        &self,
        name: &str,
        root_path: &str,
    ) -> Result<ProjectSummary, DomainError> {
        let trimmed_name = name.trim();
        if trimmed_name.is_empty() {
            return Err(DomainError::Validation(
                "project name cannot be empty".to_string(),
            ));
        }
        if root_path.trim().is_empty() {
            return Err(DomainError::Validation(
                "project folder path cannot be empty".to_string(),
            ));
        }
        let backend = Arc::new(LocalStorageBackend::create_project(
            Path::new(root_path.trim()),
            trimmed_name,
        )?);
        let mut summary = Self::summary_for_backend(&backend, true);
        summary.last_opened_at = Some(Utc::now());
        self.cache_backend(backend)?;
        self.registry.register_local(summary)
    }

    pub fn open_local_project(&self, root_path: &str) -> Result<ProjectSummary, DomainError> {
        if root_path.trim().is_empty() {
            return Err(DomainError::Validation(
                "project folder path cannot be empty".to_string(),
            ));
        }
        let backend = Arc::new(LocalStorageBackend::open_project(Path::new(
            root_path.trim(),
        ))?);
        let mut summary = Self::summary_for_backend(&backend, true);
        summary.last_opened_at = Some(Utc::now());
        self.cache_backend(backend)?;
        self.registry.register_local(summary)
    }

    pub fn remove_project_from_registry(&self, project_id: &str) -> Result<(), DomainError> {
        let removed = self.registry.remove(project_id)?;
        {
            let mut map = self.lock_backends()?;
            map.remove(project_id);
        }
        if !removed {
            return Err(DomainError::NotFound(format!("project {project_id}")));
        }
        Ok(())
    }

    pub fn list_project_tree(&self, project_id: &str) -> Result<Vec<FileNode>, DomainError> {
        self.backend_for(project_id)?.list_tree()
    }

    pub fn create_folder(&self, project_id: &str, path: &str) -> Result<FileNode, DomainError> {
        self.backend_for(project_id)?.create_folder(path)
    }

    pub fn create_document(
        &self,
        project_id: &str,
        path: &str,
        title: Option<&str>,
    ) -> Result<DocumentPayload, DomainError> {
        self.backend_for(project_id)?.create_document(path, title)
    }

    pub fn create_note(
        &self,
        project_id: &str,
        folder: &str,
        title: &str,
    ) -> Result<DocumentPayload, DomainError> {
        self.backend_for(project_id)?.create_note(folder, title)
    }

    pub fn create_board(&self, project_id: &str, path: &str) -> Result<CreatedBoard, DomainError> {
        self.backend_for(project_id)?.create_board(path)
    }

    pub fn rename_or_move_entry(
        &self,
        project_id: &str,
        from_path: &str,
        to_path: &str,
        update_references: bool,
    ) -> Result<RenameOrMoveResult, DomainError> {
        let updated =
            self.backend_for(project_id)?
                .rename_or_move(from_path, to_path, update_references)?;
        Ok(RenameOrMoveResult {
            updated_referencing_files: updated,
        })
    }

    pub fn delete_entry(&self, project_id: &str, path: &str) -> Result<(), DomainError> {
        self.backend_for(project_id)?.delete_entry(path)
    }

    // ------------------------------------------------------------------
    // Documents & boards
    // ------------------------------------------------------------------

    pub fn read_document(
        &self,
        project_id: &str,
        path: &str,
    ) -> Result<DocumentPayload, DomainError> {
        let rel = RelPath::parse(path)?;
        self.backend_for(project_id)?.read_document(&rel)
    }

    pub fn write_document(
        &self,
        project_id: &str,
        path: &str,
        content: &str,
        expected_sha256: Option<&str>,
    ) -> Result<SaveDocumentResult, DomainError> {
        let rel = RelPath::parse(path)?;
        self.backend_for(project_id)?
            .write_document(&rel, content, expected_sha256)
    }

    /// Pure frontmatter round-trip; applies the same YAML engine used by storage.
    pub fn patch_document_frontmatter(
        &self,
        raw_content: &str,
        patch: &FrontmatterPatch,
    ) -> Result<PatchedFrontmatter, DomainError> {
        let patched = papyrion_markdown::patch_frontmatter(raw_content, patch)?;
        let (metadata, body) = papyrion_markdown::parse_document_metadata(&patched);
        Ok(PatchedFrontmatter {
            raw_content: patched,
            body_content: body,
            metadata,
        })
    }

    pub fn read_board(&self, project_id: &str, path: &str) -> Result<BoardPayload, DomainError> {
        let rel = RelPath::parse(path)?;
        self.backend_for(project_id)?.read_board(&rel)
    }

    pub fn write_board(
        &self,
        project_id: &str,
        path: &str,
        json_content: &str,
        expected_sha256: Option<&str>,
    ) -> Result<SaveDocumentResult, DomainError> {
        let rel = RelPath::parse(path)?;
        self.backend_for(project_id)?
            .write_board(&rel, json_content, expected_sha256)
    }

    // ------------------------------------------------------------------
    // Recovery journals
    // ------------------------------------------------------------------

    pub fn write_recovery_journal(
        &self,
        project_id: &str,
        doc_path: &str,
        content: &str,
        base_sha256: Option<&str>,
    ) -> Result<(), DomainError> {
        let rel = RelPath::parse(doc_path)?;
        self.backend_for(project_id)?
            .write_recovery_journal(&rel, content, base_sha256)
    }

    pub fn clear_recovery_journal(
        &self,
        project_id: &str,
        doc_path: &str,
    ) -> Result<(), DomainError> {
        let rel = RelPath::parse(doc_path)?;
        self.backend_for(project_id)?.clear_recovery_journal(&rel)
    }

    pub fn scan_recovery_entries(
        &self,
        project_id: &str,
    ) -> Result<Vec<RecoveryEntry>, DomainError> {
        self.backend_for(project_id)?.scan_recovery_entries()
    }

    pub fn resolve_recovery(
        &self,
        project_id: &str,
        entry_id: &str,
        resolution: RecoveryResolution,
    ) -> Result<ResolveRecoveryResult, DomainError> {
        let resolved_path = self
            .backend_for(project_id)?
            .resolve_recovery(entry_id, resolution)?;
        Ok(ResolveRecoveryResult { resolved_path })
    }

    // ------------------------------------------------------------------
    // Versions (wired now for later phases; storage already owns the logic)
    // ------------------------------------------------------------------

    pub fn list_versions(
        &self,
        project_id: &str,
        doc_path: &str,
    ) -> Result<Vec<VersionSnapshot>, DomainError> {
        let rel = RelPath::parse(doc_path)?;
        self.backend_for(project_id)?.list_versions(&rel)
    }

    pub fn read_version_content(
        &self,
        project_id: &str,
        doc_path: &str,
        snapshot_id: &str,
    ) -> Result<(VersionSnapshot, String), DomainError> {
        let rel = RelPath::parse(doc_path)?;
        self.backend_for(project_id)?
            .read_version_content(&rel, snapshot_id)
    }

    pub fn create_checkpoint(
        &self,
        project_id: &str,
        doc_path: &str,
        label: Option<&str>,
    ) -> Result<VersionSnapshot, DomainError> {
        let rel = RelPath::parse(doc_path)?;
        self.backend_for(project_id)?.create_checkpoint(&rel, label)
    }

    pub fn restore_version(
        &self,
        project_id: &str,
        doc_path: &str,
        snapshot_id: &str,
    ) -> Result<DocumentPayload, DomainError> {
        let rel = RelPath::parse(doc_path)?;
        self.backend_for(project_id)?
            .restore_version(&rel, snapshot_id)
    }

    // ------------------------------------------------------------------
    // Links, search & metadata
    // ------------------------------------------------------------------

    pub fn get_document_links(
        &self,
        project_id: &str,
        doc_path: &str,
    ) -> Result<DocumentLinksResult, DomainError> {
        let rel = RelPath::parse(doc_path)?;
        self.backend_for(project_id)?.get_document_links(&rel)
    }

    pub fn list_broken_links(&self, project_id: &str) -> Result<Vec<BrokenLinkEntry>, DomainError> {
        self.backend_for(project_id)?.list_broken_links()
    }

    pub fn list_note_completions(
        &self,
        project_id: &str,
        query: &str,
    ) -> Result<Vec<NoteCompletion>, DomainError> {
        self.backend_for(project_id)?.list_note_completions(query)
    }

    pub fn list_metadata_facets(&self, project_id: &str) -> Result<MetadataFacets, DomainError> {
        self.backend_for(project_id)?.list_metadata_facets()
    }

    pub fn rebuild_project_index(
        &self,
        project_id: &str,
    ) -> Result<RebuildIndexResult, DomainError> {
        self.backend_for(project_id)?.rebuild_project_index()
    }

    /// Resolves the target project ids for a search query.
    /// - `None` / empty => active (last opened) project; falls back to the sole
    ///   registered project when no active project is known.
    /// - `['*']` => every registered project.
    /// - explicit list => those projects.
    fn resolve_search_project_ids(
        &self,
        filter_ids: Option<&Vec<String>>,
    ) -> Result<Vec<String>, DomainError> {
        match filter_ids {
            Some(ids) if ids.len() == 1 && ids[0] == "*" => {
                let projects = self.registry.list()?;
                Ok(projects.into_iter().map(|p| p.id).collect())
            }
            Some(ids) if !ids.is_empty() => Ok(ids.clone()),
            _ => {
                if let Ok(settings) = self.settings.load() {
                    if let Some(active) = settings.last_active_project_id {
                        if self.registry.get(&active)?.is_some() {
                            return Ok(vec![active]);
                        }
                    }
                }
                let projects = self.registry.list()?;
                if projects.len() == 1 {
                    Ok(projects.into_iter().map(|p| p.id).collect())
                } else {
                    // Prefer the most recently opened project if present.
                    let mut sorted = projects;
                    sorted.sort_by_key(|a| std::cmp::Reverse(a.last_opened_at));
                    Ok(sorted.into_iter().take(1).map(|p| p.id).collect())
                }
            }
        }
    }

    /// Searches one project (`projectIds` None/empty), all registered projects
    /// (`['*']`), or an explicit project list. Hits are merged and ranked by
    /// descending score, then path, and truncated to `limit` (default 50).
    pub fn search_documents(&self, query: &SearchQuery) -> Result<Vec<SearchHit>, DomainError> {
        let limit = query.limit.unwrap_or(50).clamp(1, 500);
        let target_ids = self.resolve_search_project_ids(
            query.filter.as_ref().and_then(|f| f.project_ids.as_ref()),
        )?;

        let mut merged: Vec<SearchHit> = Vec::new();
        for project_id in target_ids {
            let backend = match self.backend_for(&project_id) {
                Ok(backend) => backend,
                Err(err) => {
                    tracing::warn!(project_id = %project_id, error = %err, "skipping project during search");
                    continue;
                }
            };
            let mut fanout_query = query.clone();
            fanout_query.limit = Some(limit);
            if let Some(filter) = fanout_query.filter.as_mut() {
                filter.project_ids = None;
            }
            match backend.search(&fanout_query) {
                Ok(hits) => merged.extend(hits),
                Err(err) => {
                    tracing::warn!(project_id = %project_id, error = %err, "project search failed");
                }
            }
        }

        merged.sort_by(|a, b| {
            b.score
                .partial_cmp(&a.score)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| a.path.cmp(&b.path))
                .then_with(|| a.project_id.cmp(&b.project_id))
        });
        merged.truncate(limit);
        Ok(merged)
    }

    // ------------------------------------------------------------------
    // Assets
    // ------------------------------------------------------------------

    pub fn import_asset_bytes(
        &self,
        project_id: &str,
        target_doc_path: &str,
        file_name: &str,
        bytes: &[u8],
    ) -> Result<AssetImportResult, DomainError> {
        let rel = RelPath::parse(target_doc_path)?;
        self.backend_for(project_id)?
            .import_asset_bytes(&rel, file_name, bytes)
    }

    pub fn import_asset_from_file(
        &self,
        project_id: &str,
        target_doc_path: &str,
        source_file_path: &str,
    ) -> Result<AssetImportResult, DomainError> {
        let rel = RelPath::parse(target_doc_path)?;
        self.backend_for(project_id)?
            .import_asset_from_file(&rel, Path::new(source_file_path))
    }

    /// Resolves a public asset path inside a project for the custom URI
    /// protocol, returning `(canonical_path, mime)`.
    pub fn resolve_asset_file(
        &self,
        project_id: &str,
        raw_path: &str,
    ) -> Result<(std::path::PathBuf, String), DomainError> {
        self.backend_for(project_id)?.resolve_asset_file(raw_path)
    }

    // ------------------------------------------------------------------
    // Settings & window close coordination
    // ------------------------------------------------------------------

    pub fn get_app_settings(&self) -> Result<AppSettings, DomainError> {
        self.settings.load()
    }

    pub fn save_app_settings(&self, settings: AppSettings) -> Result<AppSettings, DomainError> {
        self.settings.save(settings)
    }

    pub fn mark_close_confirmed(&self) {
        self.close_confirmed.store(true, Ordering::SeqCst);
    }

    pub fn is_close_confirmed(&self) -> bool {
        self.close_confirmed.load(Ordering::SeqCst)
    }
}

/// Convenience for converting helper results into IPC responses.
pub fn to_ipc<T>(result: Result<T, DomainError>) -> Result<T, ApiError> {
    result.map_err(ApiError::from)
}

/// Helper for tests/commands constructing a frontmatter patch from tuples.
pub fn frontmatter_patch_from_pairs(
    set: Vec<(String, FrontmatterValue)>,
    remove: Vec<String>,
) -> FrontmatterPatch {
    FrontmatterPatch { set, remove }
}
