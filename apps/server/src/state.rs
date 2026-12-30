//! Shared server state: SQLite connection, data directories, per-project locks
//! and cached `LocalStorageBackend` instances.

use std::borrow::Borrow;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use dashmap::DashMap;
use papyrion_core::DomainError;
use papyrion_storage::LocalStorageBackend;
use rusqlite::Connection;
use tokio::sync::RwLock;

use crate::config::ServerConfig;
use crate::db;

/// Shareable server state (`docs/SYNC_PROTOCOL.md §2`).
pub struct ServerState {
    /// Synchronized connection to `<data_dir>/server.sqlite`.
    pub db: Arc<Mutex<Connection>>,
    /// Root directory containing `server.sqlite`, `projects/`, and `uploads/`.
    pub data_dir: PathBuf,
    /// Whether new user registration is allowed.
    pub allow_registration: bool,
    /// Per-project async write/read serialization locks.
    pub project_locks: DashMap<String, Arc<RwLock<()>>>,
    /// Cached storage backends keyed by project id.
    pub backends: DashMap<String, Arc<LocalStorageBackend>>,
}

impl ServerState {
    /// Initializes directories, opens/migrates the server SQLite database, and
    /// cleans up expired upload sessions. Returns `Arc<ServerState>` ready for
    /// `routes::build_router`.
    ///
    /// Accepts either an owned `ServerConfig` or a reference (`&ServerConfig`).
    pub fn new(config: impl Borrow<ServerConfig>) -> Result<Arc<Self>, DomainError> {
        let config = config.borrow();
        let data_dir = config.data_dir.clone();
        fs::create_dir_all(&data_dir)
            .map_err(|e| DomainError::io(format!("create data dir {}", data_dir.display()), e))?;
        fs::create_dir_all(data_dir.join("projects"))
            .map_err(|e| DomainError::io("create projects dir", e))?;
        fs::create_dir_all(data_dir.join("uploads"))
            .map_err(|e| DomainError::io("create uploads dir", e))?;

        let db_path = data_dir.join("server.sqlite");
        let conn = db::open(&db_path)?;

        let state = Arc::new(Self {
            db: Arc::new(Mutex::new(conn)),
            data_dir,
            allow_registration: config.allow_registration,
            project_locks: DashMap::new(),
            backends: DashMap::new(),
        });
        state.cleanup_expired_uploads();
        Ok(state)
    }

    /// `<data_dir>/projects`.
    pub fn projects_root(&self) -> PathBuf {
        self.data_dir.join("projects")
    }

    /// `<data_dir>/uploads`.
    pub fn uploads_dir(&self) -> PathBuf {
        self.data_dir.join("uploads")
    }

    /// Path to an in-flight upload temp file: `<data_dir>/uploads/<id>.part`.
    pub fn upload_part_path(&self, upload_id: &str) -> PathBuf {
        self.uploads_dir().join(format!("{upload_id}.part"))
    }

    /// Returns the per-project async lock, creating it lazily.
    pub fn project_lock(&self, project_id: &str) -> Arc<RwLock<()>> {
        if let Some(existing) = self.project_locks.get(project_id) {
            return existing.clone();
        }
        let lock = Arc::new(RwLock::new(()));
        let entry = self
            .project_locks
            .entry(project_id.to_string())
            .or_insert(lock);
        entry.clone()
    }

    /// Returns the cached `LocalStorageBackend` for `project_id`, opening it on
    /// demand from `<data_dir>/projects/<project_id>`.
    pub fn backend_for(&self, project_id: &str) -> Result<Arc<LocalStorageBackend>, DomainError> {
        if let Some(existing) = self.backends.get(project_id) {
            let backend = existing.clone();
            return Ok(backend);
        }
        let dir = self.projects_root().join(project_id);
        if !dir.join(".papyrion").join("config.json").is_file() {
            return Err(DomainError::Internal(format!(
                "project directory missing for {project_id}"
            )));
        }
        let backend = Arc::new(LocalStorageBackend::open_project(&dir)?);
        self.backends
            .insert(project_id.to_string(), backend.clone());
        Ok(backend)
    }

    /// Registers a freshly created backend in the cache.
    pub fn register_backend(&self, project_id: &str, backend: Arc<LocalStorageBackend>) {
        self.backends.insert(project_id.to_string(), backend);
    }

    /// Removes an upload session's temp file and row after commit/cleanup.
    pub fn cleanup_upload_files(&self, upload_id: &str) {
        let part = self.upload_part_path(upload_id);
        if part.exists() {
            if let Err(err) = fs::remove_file(&part) {
                tracing::warn!(error = %err, upload_id, "failed to remove upload temp file");
            }
        }
    }

    fn cleanup_expired_uploads(&self) {
        let now = db::now_string();
        let expired: Vec<String> = {
            let Ok(conn) = self.db.lock() else {
                return;
            };
            let mut stmt =
                match conn.prepare("SELECT id FROM upload_sessions WHERE expires_at < ?1") {
                    Ok(stmt) => stmt,
                    Err(err) => {
                        tracing::warn!(error = %err, "failed to prepare expired upload scan");
                        return;
                    }
                };
            let rows = stmt.query_map([&now], |row| row.get::<_, String>(0));
            match rows {
                Ok(iter) => iter.filter_map(Result::ok).collect(),
                Err(err) => {
                    tracing::warn!(error = %err, "failed to scan expired uploads");
                    return;
                }
            }
        };
        for upload_id in expired {
            self.cleanup_upload_files(&upload_id);
            if let Ok(conn) = self.db.lock() {
                if let Err(err) = conn.execute(
                    "DELETE FROM upload_sessions WHERE id = ?1",
                    rusqlite::params![upload_id],
                ) {
                    tracing::warn!(error = %err, upload_id, "failed to delete expired upload row");
                }
            }
        }
    }
}
