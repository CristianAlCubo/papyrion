use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use chrono::Utc;
use papyrion_core::{DomainError, ProjectMode, ProjectSummary};
use serde::{Deserialize, Serialize};

use crate::atomic::atomic_write_bytes;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegistryFile {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default)]
    projects: Vec<ProjectSummary>,
}

fn default_schema_version() -> u32 {
    1
}

/// App-level registry of known local & remote projects (`projects.json`).
pub struct ProjectRegistry {
    path: PathBuf,
    inner: Mutex<RegistryFile>,
}

impl ProjectRegistry {
    /// Opens the registry file, creating an empty in-memory registry if absent.
    pub fn open(path: &Path) -> Result<Self, DomainError> {
        let data = if path.exists() {
            let raw = fs::read_to_string(path)
                .map_err(|e| DomainError::io(format!("read {}", path.display()), e))?;
            serde_json::from_str::<RegistryFile>(&raw).unwrap_or_else(|e| {
                tracing::warn!(error = %e, "corrupt projects registry; starting fresh");
                RegistryFile {
                    schema_version: 1,
                    projects: Vec::new(),
                }
            })
        } else {
            RegistryFile {
                schema_version: 1,
                projects: Vec::new(),
            }
        };
        Ok(Self {
            path: path.to_path_buf(),
            inner: Mutex::new(data),
        })
    }

    /// Default OS app config path for `projects.json`.
    pub fn default_path() -> Result<PathBuf, DomainError> {
        let dirs =
            directories::ProjectDirs::from("com", "Papyrion", "Papyrion").ok_or_else(|| {
                DomainError::Internal("cannot determine OS config directory".to_string())
            })?;
        Ok(dirs.config_dir().join("projects.json"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, RegistryFile>, DomainError> {
        self.inner
            .lock()
            .map_err(|_| DomainError::Internal("registry mutex poisoned".to_string()))
    }

    fn persist(&self, data: &RegistryFile) -> Result<(), DomainError> {
        let bytes = serde_json::to_vec_pretty(data)
            .map_err(|e| DomainError::Internal(format!("serialize registry: {e}")))?;
        atomic_write_bytes(&self.path, &bytes)
    }

    pub fn list(&self) -> Result<Vec<ProjectSummary>, DomainError> {
        let data = self.lock()?;
        let mut projects = data.projects.clone();
        projects.sort_by_key(|p| std::cmp::Reverse(p.last_opened_at));
        Ok(projects)
    }

    pub fn get(&self, project_id: &str) -> Result<Option<ProjectSummary>, DomainError> {
        let data = self.lock()?;
        Ok(data.projects.iter().find(|p| p.id == project_id).cloned())
    }

    pub fn find_by_root(&self, root_path: &str) -> Result<Option<ProjectSummary>, DomainError> {
        let data = self.lock()?;
        Ok(data
            .projects
            .iter()
            .find(|p| p.root_path == root_path)
            .cloned())
    }

    pub fn upsert(&self, summary: ProjectSummary) -> Result<ProjectSummary, DomainError> {
        let mut data = self.lock()?;
        if let Some(existing) = data.projects.iter_mut().find(|p| p.id == summary.id) {
            *existing = summary.clone();
        } else {
            data.projects.push(summary.clone());
        }
        self.persist(&data)?;
        Ok(summary)
    }

    pub fn register_local(&self, summary: ProjectSummary) -> Result<ProjectSummary, DomainError> {
        let mut data = self.lock()?;
        let mut summary = summary;
        summary.mode = ProjectMode::Local;
        summary.remote_url = None;
        summary.remote_project_id = None;
        // Replace any previous entry pointing to the same root.
        data.projects
            .retain(|p| p.root_path != summary.root_path || p.id == summary.id);
        if let Some(existing) = data.projects.iter_mut().find(|p| p.id == summary.id) {
            *existing = summary.clone();
        } else {
            data.projects.push(summary.clone());
        }
        self.persist(&data)?;
        Ok(summary)
    }

    pub fn remove(&self, project_id: &str) -> Result<bool, DomainError> {
        let mut data = self.lock()?;
        let before = data.projects.len();
        data.projects.retain(|p| p.id != project_id);
        let removed = data.projects.len() != before;
        if removed {
            self.persist(&data)?;
        }
        Ok(removed)
    }

    pub fn touch_last_opened(&self, project_id: &str) -> Result<(), DomainError> {
        let mut data = self.lock()?;
        if let Some(p) = data.projects.iter_mut().find(|p| p.id == project_id) {
            p.last_opened_at = Some(Utc::now());
            self.persist(&data)?;
        }
        Ok(())
    }
}
