use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use papyrion_core::{
    DomainError, RecoveryEntry, RecoveryReason, RecoveryResolution, RelPath, SnapshotKind,
};
use serde::{Deserialize, Serialize};
use tracing::warn;

use crate::atomic::{atomic_write_bytes, sha256_bytes};
use crate::versions::VersionManager;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RecoveryJournal {
    schema_version: u32,
    project_id: String,
    doc_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    base_sha256: Option<String>,
    content_sha256: String,
    updated_at: DateTime<Utc>,
    reason: RecoveryReason,
    content: String,
}

/// Crash-recovery journal manager (`docs/STORAGE_AND_RECOVERY.md §4`).
#[derive(Debug, Clone)]
pub struct RecoveryManager {
    root: PathBuf,
    project_id: String,
}

impl RecoveryManager {
    pub fn new(project_root: &Path, project_id: impl Into<String>) -> Self {
        Self {
            root: project_root.to_path_buf(),
            project_id: project_id.into(),
        }
    }

    fn recovery_dir(&self) -> PathBuf {
        self.root.join(".papyrion").join("recovery")
    }

    fn journal_file_name(doc_path: &RelPath) -> String {
        format!(
            "{}.journal.json",
            sha256_bytes(doc_path.as_str().as_bytes())
        )
    }

    pub fn journal_path(&self, doc_path: &RelPath) -> PathBuf {
        self.recovery_dir().join(Self::journal_file_name(doc_path))
    }

    /// Writes (or overwrites) a recovery journal atomically.
    pub fn write_journal(
        &self,
        doc_path: &RelPath,
        content: &str,
        base_sha256: Option<&str>,
    ) -> Result<(), DomainError> {
        let journal = RecoveryJournal {
            schema_version: 1,
            project_id: self.project_id.clone(),
            doc_path: doc_path.as_str().to_string(),
            base_sha256: base_sha256.map(|s| s.to_string()),
            content_sha256: sha256_bytes(content.as_bytes()),
            updated_at: Utc::now(),
            reason: RecoveryReason::UnsavedJournal,
            content: content.to_string(),
        };
        let bytes = serde_json::to_vec_pretty(&journal)
            .map_err(|e| DomainError::Internal(format!("serialize recovery journal: {e}")))?;
        atomic_write_bytes(&self.journal_path(doc_path), &bytes)
    }

    /// Deletes the active recovery journal for a document (idempotent).
    pub fn clear_journal(&self, doc_path: &RelPath) -> Result<(), DomainError> {
        let path = self.journal_path(doc_path);
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|e| DomainError::io(format!("remove {}", path.display()), e))?;
        }
        Ok(())
    }

    fn disk_info(&self, doc_path: &RelPath) -> (Option<String>, Option<String>) {
        let path = self.root.join(doc_path.as_str());
        if !path.is_file() {
            return (None, None);
        }
        match fs::read(&path) {
            Ok(bytes) => {
                let sha = sha256_bytes(&bytes);
                let content = String::from_utf8(bytes).ok();
                (Some(sha), content)
            }
            Err(_) => (None, None),
        }
    }

    /// Scans journals + leftover temp files (`*.papyrion.tmp` / `.partial`).
    /// Corrupted journals are reported with `corrupted: true` and never panic.
    pub fn scan_entries(&self) -> Result<Vec<RecoveryEntry>, DomainError> {
        let mut entries = Vec::new();

        // 1. Journal files
        let dir = self.recovery_dir();
        if dir.is_dir() {
            let read_dir = fs::read_dir(&dir)
                .map_err(|e| DomainError::io(format!("read_dir {}", dir.display()), e))?;
            for dirent in read_dir {
                let dirent = match dirent {
                    Ok(d) => d,
                    Err(_) => continue,
                };
                let path = dirent.path();
                let name = match path.file_name().and_then(|n| n.to_str()) {
                    Some(n) => n.to_string(),
                    None => continue,
                };
                if !name.ends_with(".journal.json") {
                    continue;
                }
                let id = name.trim_end_matches(".journal.json").to_string();
                let raw = match fs::read_to_string(&path) {
                    Ok(r) => r,
                    Err(e) => {
                        warn!(error = %e, file = %path.display(), "failed reading recovery journal");
                        entries.push(corrupted_entry(&id, &path, &self.project_id));
                        continue;
                    }
                };
                let journal: RecoveryJournal = match serde_json::from_str(&raw) {
                    Ok(j) => j,
                    Err(e) => {
                        warn!(error = %e, file = %path.display(), "malformed recovery journal JSON");
                        entries.push(corrupted_entry(&id, &path, &self.project_id));
                        continue;
                    }
                };
                if journal.schema_version != 1 {
                    warn!(
                        schema = journal.schema_version,
                        "unsupported journal schema"
                    );
                }
                let actual_sha = sha256_bytes(journal.content.as_bytes());
                let sha_mismatch = actual_sha != journal.content_sha256;

                let doc_path = match RelPath::parse(&journal.doc_path) {
                    Ok(p) if !p.is_internal_papyrion() => p,
                    _ => {
                        warn!(doc = %journal.doc_path, "journal contains invalid doc path");
                        entries.push(corrupted_entry(&id, &path, &self.project_id));
                        continue;
                    }
                };

                let (disk_sha, disk_content) = self.disk_info(&doc_path);

                if sha_mismatch {
                    warn!(file = %path.display(), "recovery journal checksum mismatch");
                    entries.push(RecoveryEntry {
                        id,
                        project_id: self.project_id.clone(),
                        doc_path: doc_path.as_str().to_string(),
                        reason: journal.reason,
                        base_sha256: journal.base_sha256,
                        recovered_sha256: journal.content_sha256,
                        disk_sha256: disk_sha,
                        updated_at: journal.updated_at,
                        recovered_content: journal.content,
                        disk_content,
                        corrupted: true,
                    });
                    continue;
                }

                // Stale journal: disk already matches recovered content.
                if disk_sha.as_deref() == Some(journal.content_sha256.as_str()) {
                    let _ = fs::remove_file(&path);
                    continue;
                }

                entries.push(RecoveryEntry {
                    id,
                    project_id: self.project_id.clone(),
                    doc_path: doc_path.as_str().to_string(),
                    reason: journal.reason,
                    base_sha256: journal.base_sha256,
                    recovered_sha256: journal.content_sha256,
                    disk_sha256: disk_sha,
                    updated_at: journal.updated_at,
                    recovered_content: journal.content,
                    disk_content,
                    corrupted: false,
                });
            }
        }

        // 2. Leftover interrupted-write temp files anywhere in project
        self.scan_temp_files(&mut entries)?;

        entries.sort_by_key(|e| std::cmp::Reverse(e.updated_at));
        Ok(entries)
    }

    fn scan_temp_files(&self, entries: &mut Vec<RecoveryEntry>) -> Result<(), DomainError> {
        let mut leftovers: Vec<PathBuf> = Vec::new();
        for entry in walkdir::WalkDir::new(&self.root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !(e.file_type().is_dir()
                    && (name == ".git" || name == ".papyrion" || name == "node_modules"))
            })
            .flatten()
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            if name.ends_with(".papyrion.tmp") || name.ends_with(".papyrion.partial") {
                leftovers.push(entry.path().to_path_buf());
            }
        }

        for tmp_path in leftovers {
            let rel_tmp = match tmp_path.strip_prefix(&self.root) {
                Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
                Err(_) => continue,
            };
            let bytes = match fs::read(&tmp_path) {
                Ok(b) => b,
                Err(e) => {
                    warn!(error = %e, "failed reading leftover temp file");
                    continue;
                }
            };
            let content = match String::from_utf8(bytes) {
                Ok(s) if !s.trim().is_empty() => s,
                _ => {
                    // Empty or binary-corrupted temp -> quarantine and warn.
                    self.quarantine_corrupt(&tmp_path);
                    warn!(file = %tmp_path.display(), "quarantined empty/binary leftover temp file");
                    continue;
                }
            };

            let target_name = derive_target_file_name(
                tmp_path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default(),
            );
            let target_rel = match tmp_path.parent() {
                Some(parent) => match parent.strip_prefix(&self.root) {
                    Ok(rel_parent) => {
                        let joined = if rel_parent.as_os_str().is_empty() {
                            target_name
                        } else {
                            format!(
                                "{}/{}",
                                rel_parent.to_string_lossy().replace('\\', "/"),
                                target_name
                            )
                        };
                        RelPath::parse(&joined).ok()
                    }
                    Err(_) => None,
                },
                None => None,
            };
            let Some(doc_path) = target_rel else {
                continue;
            };

            let (disk_sha, disk_content) = self.disk_info(&doc_path);
            let recovered_sha = sha256_bytes(content.as_bytes());

            if disk_sha.as_deref() == Some(recovered_sha.as_str()) {
                // Temp is stale, disk already has identical content.
                let _ = fs::remove_file(&tmp_path);
                continue;
            }

            let updated_at = fs::metadata(&tmp_path)
                .ok()
                .and_then(|m| m.modified().ok())
                .map(DateTime::<Utc>::from)
                .unwrap_or_else(Utc::now);

            let id = sha256_bytes(format!("tmp:{rel_tmp}").as_bytes());
            entries.push(RecoveryEntry {
                id,
                project_id: self.project_id.clone(),
                doc_path: doc_path.as_str().to_string(),
                reason: RecoveryReason::InterruptedWrite,
                base_sha256: None,
                recovered_sha256: recovered_sha,
                disk_sha256: disk_sha,
                updated_at,
                recovered_content: content,
                disk_content,
                corrupted: false,
            });
        }
        Ok(())
    }

    fn quarantine_corrupt(&self, tmp_path: &Path) {
        let corrupt_dir = self.recovery_dir().join("corrupt");
        if fs::create_dir_all(&corrupt_dir).is_err() {
            return;
        }
        let name = tmp_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("unknown");
        let dest = corrupt_dir.join(format!("{name}.{}", Utc::now().timestamp_millis()));
        if fs::rename(tmp_path, &dest).is_err() {
            let _ = fs::copy(tmp_path, &dest);
            let _ = fs::remove_file(tmp_path);
        }
    }

    fn find_temp_for_entry(&self, entry: &RecoveryEntry) -> Option<PathBuf> {
        for walk in walkdir::WalkDir::new(&self.root)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !(e.file_type().is_dir()
                    && (name == ".git" || name == ".papyrion" || name == "node_modules"))
            })
            .flatten()
        {
            if !walk.file_type().is_file() {
                continue;
            }
            let name = walk.file_name().to_string_lossy();
            if !(name.ends_with(".papyrion.tmp") || name.ends_with(".papyrion.partial")) {
                continue;
            }
            let rel_tmp = match walk.path().strip_prefix(&self.root) {
                Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
                Err(_) => continue,
            };
            let id = sha256_bytes(format!("tmp:{rel_tmp}").as_bytes());
            if id == entry.id {
                return Some(walk.path().to_path_buf());
            }
        }
        None
    }

    /// Resolves a recovery entry non-destructively (`docs/STORAGE_AND_RECOVERY.md §4`).
    /// Returns the resolved project-relative path.
    pub fn resolve_recovery(
        &self,
        entry_id: &str,
        resolution: RecoveryResolution,
    ) -> Result<String, DomainError> {
        let entries = self.scan_entries()?;
        let entry = entries
            .into_iter()
            .find(|e| e.id == entry_id)
            .ok_or_else(|| DomainError::NotFound(format!("recovery entry {entry_id} not found")))?;
        if entry.corrupted {
            // Corrupted entries can still be archived/discarded safely, but we
            // never restore unverified bytes over the disk document.
            if matches!(resolution, RecoveryResolution::RestoreRecovered) {
                return Err(DomainError::Validation(
                    "cannot restore a corrupted recovery entry".to_string(),
                ));
            }
        }
        let doc_path = RelPath::parse(&entry.doc_path)?;
        let journal_path = self.journal_path(&doc_path);
        let tmp_path = if entry.reason == RecoveryReason::InterruptedWrite
            || entry_id.starts_with("tmp:")
            || !journal_path.exists()
        {
            self.find_temp_for_entry(&entry)
        } else {
            None
        };

        let versions = VersionManager::new(&self.root);
        let disk_path = self.root.join(doc_path.as_str());
        let resolved_rel: String = match resolution {
            RecoveryResolution::RestoreRecovered => {
                if disk_path.is_file() {
                    let disk_content = fs::read_to_string(&disk_path)
                        .map_err(|e| DomainError::io(format!("read {}", disk_path.display()), e))?;
                    versions.create_snapshot(
                        &doc_path,
                        SnapshotKind::PreRestore,
                        Some("Auto-saved before recovering unsaved edits".to_string()),
                        &disk_content,
                    )?;
                }
                if let Some(parent) = disk_path.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|e| DomainError::io("create parent dir", e))?;
                }
                atomic_write_bytes(&disk_path, entry.recovered_content.as_bytes())?;
                doc_path.as_str().to_string()
            }
            RecoveryResolution::KeepDisk => {
                if !entry.recovered_content.is_empty() {
                    versions.create_snapshot(
                        &doc_path,
                        SnapshotKind::Recovery,
                        Some("Discarded unsaved edits (kept disk version)".to_string()),
                        &entry.recovered_content,
                    )?;
                }
                doc_path.as_str().to_string()
            }
            RecoveryResolution::SaveAsCopy => {
                let stem = doc_path.stem();
                let ext = doc_path.extension().unwrap_or("md");
                let stamp = Utc::now().format("%Y%m%d-%H%M%S").to_string();
                let mut candidate_name = format!("{stem}.recovered-{stamp}.{ext}");
                let mut copy_rel = match doc_path.parent() {
                    Some(parent) => {
                        RelPath::parse(&format!("{}/{candidate_name}", parent.as_str()))?
                    }
                    None => RelPath::parse(&candidate_name)?,
                };
                let mut counter = 2;
                while self.root.join(copy_rel.as_str()).exists() {
                    candidate_name = format!("{stem}.recovered-{stamp}-{counter}.{ext}");
                    copy_rel = match doc_path.parent() {
                        Some(parent) => {
                            RelPath::parse(&format!("{}/{candidate_name}", parent.as_str()))?
                        }
                        None => RelPath::parse(&candidate_name)?,
                    };
                    counter += 1;
                }
                let copy_path = self.root.join(copy_rel.as_str());
                atomic_write_bytes(&copy_path, entry.recovered_content.as_bytes())?;
                copy_rel.as_str().to_string()
            }
        };

        // Cleanup active journal and/or temp file.
        if journal_path.exists() {
            let _ = fs::remove_file(&journal_path);
        }
        if let Some(tmp) = tmp_path {
            let _ = fs::remove_file(tmp);
        }
        Ok(resolved_rel)
    }
}

fn corrupted_entry(id: &str, path: &Path, project_id: &str) -> RecoveryEntry {
    let updated_at = fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(DateTime::<Utc>::from)
        .unwrap_or_else(Utc::now);
    RecoveryEntry {
        id: id.to_string(),
        project_id: project_id.to_string(),
        doc_path: String::new(),
        reason: RecoveryReason::UnsavedJournal,
        base_sha256: None,
        recovered_sha256: String::new(),
        disk_sha256: None,
        updated_at,
        recovered_content: String::new(),
        disk_content: None,
        corrupted: true,
    }
}

fn derive_target_file_name(temp_name: &str) -> String {
    let without_suffix = temp_name
        .strip_suffix(".papyrion.tmp")
        .or_else(|| temp_name.strip_suffix(".papyrion.partial"))
        .unwrap_or(temp_name);
    let trimmed = without_suffix.trim_start_matches('.');
    if let Some((base, suffix)) = trimmed.rsplit_once('.') {
        if suffix.len() >= 8 && suffix.chars().all(|c| c.is_ascii_hexdigit()) && !base.is_empty() {
            return base.to_string();
        }
    }
    trimmed.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_target_names_from_temp_files() {
        assert_eq!(
            derive_target_file_name(".Arch.md.0123456789abcdef.papyrion.tmp"),
            "Arch.md"
        );
        assert_eq!(
            derive_target_file_name(".photo.png.deadbeef.papyrion.partial"),
            "photo.png"
        );
        assert_eq!(derive_target_file_name(".Arch.md.papyrion.tmp"), "Arch.md");
    }
}
