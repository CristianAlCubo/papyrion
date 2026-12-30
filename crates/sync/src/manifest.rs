use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use papyrion_core::DomainError;
use sha2::{Digest, Sha256};

/// Lightweight metadata used by the 3-way diff algorithm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileMeta {
    pub sha256: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalFile {
    pub rel_path: String,
    pub abs_path: std::path::PathBuf,
    pub sha256: String,
    pub size_bytes: u64,
}

fn has_excluded_suffix(name: &str) -> bool {
    name.ends_with(".papyrion.tmp")
        || name.ends_with(".papyrion.partial")
        || name == ".DS_Store"
        || name == "Thumbs.db"
        || name == "desktop.ini"
}

/// Returns true if a project-relative path is excluded from sync.
pub fn is_excluded_path(rel_path: &str) -> bool {
    if rel_path == ".papyrion/config.json" {
        return false;
    }
    if rel_path == ".papyrion" || rel_path.starts_with(".papyrion/") {
        return true;
    }
    if rel_path == ".git" || rel_path.starts_with(".git/") {
        return true;
    }
    if rel_path == "node_modules" || rel_path.starts_with("node_modules/") {
        return true;
    }
    let last = rel_path.rsplit('/').next().unwrap_or(rel_path);
    has_excluded_suffix(last)
}

/// Scans all sync-eligible files on disk (`docs/SYNC_PROTOCOL.md §1`).
pub fn scan_local_files(root: &Path) -> Result<Vec<LocalFile>, DomainError> {
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            let is_dir = e.file_type().is_dir();
            if !is_dir {
                return true;
            }
            if name == ".git" || name == "node_modules" {
                return false;
            }
            if name == ".papyrion" {
                return true;
            }
            true
        })
        .flatten()
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry.path();
        let Ok(rel_raw) = path.strip_prefix(root) else {
            continue;
        };
        let rel_path = rel_raw.to_string_lossy().replace('\\', "/");
        if is_excluded_path(&rel_path) {
            continue;
        }
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let sha256 = hex::encode(Sha256::digest(&bytes));
        files.push(LocalFile {
            rel_path,
            abs_path: path.to_path_buf(),
            sha256,
            size_bytes: bytes.len() as u64,
        });
    }
    files.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    Ok(files)
}

/// Returns a map of relative path -> metadata for the local project.
pub fn scan_local_map(root: &Path) -> Result<BTreeMap<String, FileMeta>, DomainError> {
    let files = scan_local_files(root)?;
    Ok(files
        .into_iter()
        .map(|f| {
            (
                f.rel_path,
                FileMeta {
                    sha256: f.sha256,
                    size_bytes: f.size_bytes,
                },
            )
        })
        .collect())
}
