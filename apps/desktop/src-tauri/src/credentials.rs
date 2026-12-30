//! App-level secure credential storage for remote sync tokens.
//!
//! Tokens are stored ONLY in `<app_config_dir>/credentials.json` with file
//! mode `0600` on Unix — never inside project folders (`.papyrion/config.json`
//! is portable and Git-tracked). Entries are keyed by
//! `(normalized_server_url, remote_project_id)`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use papyrion_core::DomainError;
use serde::{Deserialize, Serialize};

fn default_schema_version() -> u32 {
    1
}

/// Canonicalizes a server URL for credential lookups (trims whitespace and
/// trailing slashes).
pub fn normalize_server_url(server_url: &str) -> String {
    server_url.trim().trim_end_matches('/').to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CredentialEntry {
    server_url: String,
    remote_project_id: String,
    token: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CredentialFile {
    #[serde(default = "default_schema_version")]
    schema_version: u32,
    #[serde(default)]
    entries: Vec<CredentialEntry>,
}

impl Default for CredentialFile {
    fn default() -> Self {
        Self {
            schema_version: 1,
            entries: Vec::new(),
        }
    }
}

/// Persistent app-level credential store for remote project auth tokens.
pub struct CredentialStore {
    path: PathBuf,
    inner: Mutex<CredentialFile>,
}

impl CredentialStore {
    /// Opens (or initializes) the credential store at `path`.
    pub fn open(path: &Path) -> Result<Self, DomainError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                DomainError::io(format!("create config dir {}", parent.display()), e)
            })?;
        }
        let data = if path.exists() {
            match fs::read_to_string(path) {
                Ok(raw) => serde_json::from_str::<CredentialFile>(&raw).unwrap_or_else(|e| {
                    tracing::warn!(error = %e, "corrupt credentials.json; starting fresh");
                    CredentialFile::default()
                }),
                Err(_) => CredentialFile::default(),
            }
        } else {
            CredentialFile::default()
        };
        Ok(Self {
            path: path.to_path_buf(),
            inner: Mutex::new(data),
        })
    }

    /// Default app-level path (`<config_dir>/credentials.json`).
    pub fn default_path() -> Result<PathBuf, DomainError> {
        let dirs =
            directories::ProjectDirs::from("com", "Papyrion", "Papyrion").ok_or_else(|| {
                DomainError::Internal("cannot determine OS app config directory".to_string())
            })?;
        Ok(dirs.config_dir().join("credentials.json"))
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn lock(&self) -> Result<std::sync::MutexGuard<'_, CredentialFile>, DomainError> {
        self.inner
            .lock()
            .map_err(|_| DomainError::Internal("credentials mutex poisoned".to_string()))
    }

    fn persist(&self, data: &CredentialFile) -> Result<(), DomainError> {
        let bytes = serde_json::to_vec_pretty(data)
            .map_err(|e| DomainError::Internal(format!("serialize credentials: {e}")))?;
        atomic_write_private(&self.path, &bytes)
    }

    pub fn save_token(
        &self,
        server_url: &str,
        remote_project_id: &str,
        token: &str,
    ) -> Result<(), DomainError> {
        let server = normalize_server_url(server_url);
        let remote_id = remote_project_id.trim().to_string();
        let token = token.trim().to_string();
        if server.is_empty() || remote_id.is_empty() || token.is_empty() {
            return Err(DomainError::Validation(
                "serverUrl, remoteProjectId, and token must not be empty".to_string(),
            ));
        }
        let mut guard = self.lock()?;
        guard.schema_version = 1;
        if let Some(entry) = guard
            .entries
            .iter_mut()
            .find(|entry| entry.server_url == server && entry.remote_project_id == remote_id)
        {
            entry.token = token;
        } else {
            guard.entries.push(CredentialEntry {
                server_url: server,
                remote_project_id: remote_id,
                token,
            });
        }
        self.persist(&guard)
    }

    pub fn load_token(
        &self,
        server_url: &str,
        remote_project_id: &str,
    ) -> Result<Option<String>, DomainError> {
        let server = normalize_server_url(server_url);
        let remote_id = remote_project_id.trim();
        let guard = self.lock()?;
        Ok(guard
            .entries
            .iter()
            .find(|entry| entry.server_url == server && entry.remote_project_id == remote_id)
            .map(|entry| entry.token.clone()))
    }

    pub fn remove_token(
        &self,
        server_url: &str,
        remote_project_id: &str,
    ) -> Result<(), DomainError> {
        let server = normalize_server_url(server_url);
        let remote_id = remote_project_id.trim();
        let mut guard = self.lock()?;
        let before = guard.entries.len();
        guard
            .entries
            .retain(|entry| !(entry.server_url == server && entry.remote_project_id == remote_id));
        if guard.entries.len() != before {
            self.persist(&guard)?;
        }
        Ok(())
    }
}

/// Atomically writes `bytes` with owner-only permissions on Unix (`0600`).
fn atomic_write_private(target_path: &Path, bytes: &[u8]) -> Result<(), DomainError> {
    let parent = target_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;
    let file_name = target_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            DomainError::Validation(format!(
                "invalid credentials path: {}",
                target_path.display()
            ))
        })?;
    let tmp_path = parent.join(format!(
        ".{file_name}.{}.papyrion.tmp",
        uuid::Uuid::now_v7()
    ));

    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let write_result = (|| -> Result<(), std::io::Error> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&tmp_path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp_path, target_path)?;
            fs::set_permissions(target_path, fs::Permissions::from_mode(0o600))?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(DomainError::io(
                format!("write credentials {}", target_path.display()),
                err,
            ));
        }
        if let Ok(dir) = fs::File::open(parent) {
            let _ = dir.sync_all();
        }
        Ok(())
    }

    #[cfg(not(unix))]
    {
        let write_result = (|| -> Result<(), std::io::Error> {
            let mut file = OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp_path)?;
            file.write_all(bytes)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp_path, target_path)?;
            Ok(())
        })();
        if let Err(err) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(DomainError::io(
                format!("write credentials {}", target_path.display()),
                err,
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credentials_round_trip_private_permissions_and_outside_project() {
        let tmp = tempfile::TempDir::new().expect("temp dir");
        let config_dir = tmp.path().join("config");
        let project_dir = tmp.path().join("project");
        fs::create_dir_all(&project_dir).expect("project dir");

        let store_path = config_dir.join("credentials.json");
        let store = CredentialStore::open(&store_path).expect("open store");
        assert_eq!(
            store
                .load_token("https://notes.example.com", "proj-1")
                .expect("load missing"),
            None
        );

        store
            .save_token("https://notes.example.com/", "proj-1", "secret-token-1")
            .expect("save first");
        store
            .save_token("https://notes.example.com", "proj-2", "secret-token-2")
            .expect("save second");
        // Upsert replaces the token for the same normalized key.
        store
            .save_token(" https://notes.example.com/ ", "proj-1", "secret-token-1b")
            .expect("update first");

        let reloaded = CredentialStore::open(&store_path).expect("reopen store");
        assert_eq!(
            reloaded
                .load_token("https://notes.example.com", "proj-1")
                .expect("load first")
                .as_deref(),
            Some("secret-token-1b")
        );
        assert_eq!(
            reloaded
                .load_token("https://notes.example.com/", "proj-2")
                .expect("load second")
                .as_deref(),
            Some("secret-token-2")
        );
        assert_eq!(
            reloaded
                .load_token("https://notes.example.com", "missing")
                .expect("load missing"),
            None
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&store_path)
                .expect("metadata")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "credentials.json must be owner-only");
        }

        // Credentials must never be written inside the project folder.
        assert!(!project_dir.join("credentials.json").exists());
        assert!(!project_dir.join(".papyrion").exists());
        assert!(!project_dir
            .join(".papyrion")
            .join("credentials.json")
            .exists());
        assert!(store_path.starts_with(&config_dir));

        let raw = fs::read_to_string(&store_path).expect("read credentials");
        assert!(raw.contains("secret-token-1b"));

        reloaded
            .remove_token("https://notes.example.com/", "proj-1")
            .expect("remove first");
        let after_remove = CredentialStore::open(&store_path).expect("reopen after remove");
        assert_eq!(
            after_remove
                .load_token("https://notes.example.com", "proj-1")
                .expect("load removed"),
            None
        );
        assert_eq!(
            after_remove
                .load_token("https://notes.example.com", "proj-2")
                .expect("load remaining")
                .as_deref(),
            Some("secret-token-2")
        );
    }
}
