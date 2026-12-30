//! Streaming portable Project ZIP archiver and atomic ZIP writer helper.

use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use papyrion_core::{DomainError, ExportFormat, ExportRequest, ExportResult, ProjectZipOptions};
use papyrion_storage::LocalStorageBackend;
use walkdir::WalkDir;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn rename_with_retry(from: &Path, to: &Path) -> Result<(), DomainError> {
    let delays_ms = [0u64, 25, 50, 100];
    let mut last_err = None;
    for delay in delays_ms {
        if delay > 0 {
            std::thread::sleep(Duration::from_millis(delay));
        }
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err) => last_err = Some(err),
        }
    }
    Err(DomainError::Io(format!(
        "rename {} -> {}: {}",
        from.display(),
        to.display(),
        last_err
            .map(|e| e.to_string())
            .unwrap_or_else(|| "unknown error".to_string())
    )))
}

/// Streams a ZIP archive into a sibling temp file, fsyncs, then atomically
/// renames it into `target_path`. Previous output is preserved on failure and
/// temp files are cleaned up best-effort.
pub(crate) fn atomic_write_zip<F>(target_path: &Path, build: F) -> Result<u64, DomainError>
where
    F: FnOnce(&mut ZipWriter<File>) -> Result<(), DomainError>,
{
    let parent = target_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;

    let named = tempfile::Builder::new()
        .prefix(".papyrion-export-")
        .suffix(".papyrion.tmp")
        .tempfile_in(parent)
        .map_err(|e| DomainError::io(format!("create temp zip in {}", parent.display()), e))?;
    let (file, tmp_path) = named
        .keep()
        .map_err(|e| DomainError::Export(format!("persist temp zip: {}", e.error)))?;

    let result = (|| -> Result<u64, DomainError> {
        let mut writer = ZipWriter::new(file);
        build(&mut writer)?;
        let file = writer
            .finish()
            .map_err(|e| DomainError::Export(format!("finish zip: {e}")))?;
        file.sync_all()
            .map_err(|e| DomainError::io(format!("fsync zip {}", tmp_path.display()), e))?;
        drop(file);
        let size = fs::metadata(&tmp_path)
            .map_err(|e| DomainError::io(format!("stat zip {}", tmp_path.display()), e))?
            .len();
        rename_with_retry(&tmp_path, target_path)?;
        #[cfg(unix)]
        {
            if let Ok(dir) = File::open(parent) {
                let _ = dir.sync_all();
            }
        }
        Ok(size)
    })();

    if result.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    result
}

fn is_excluded_dir(rel: &str, options: &ProjectZipOptions) -> bool {
    if rel == ".git" || rel.starts_with(".git/") {
        return !options.include_git_folder;
    }
    let always_excluded = [
        ".papyrion/cache",
        ".papyrion/recovery",
        ".papyrion/sync",
        ".papyrion/logs",
    ];
    for excluded in always_excluded {
        if rel == excluded || rel.starts_with(&format!("{excluded}/")) {
            return true;
        }
    }
    if !options.include_version_history
        && (rel == ".papyrion/versions" || rel.starts_with(".papyrion/versions/"))
    {
        return true;
    }
    false
}

fn is_excluded_file(rel: &str) -> bool {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    name.ends_with(".papyrion.tmp") || name.ends_with(".papyrion.partial")
}

enum ZipEntryKind {
    Dir,
    File(PathBuf),
}

/// Exports the entire project as a portable ZIP archive.
pub(crate) async fn export_project_zip(
    store: &LocalStorageBackend,
    request: &ExportRequest,
    warnings: &mut Vec<String>,
) -> Result<ExportResult, DomainError> {
    let options = request.project_zip.clone().unwrap_or_default();
    let root = store.root().to_path_buf();
    let output_path = PathBuf::from(&request.output_path);
    let canonical_output = output_path.canonicalize().ok().filter(|p| p.is_file());

    let mut entries: Vec<(String, ZipEntryKind)> = Vec::new();
    for entry in WalkDir::new(&root)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|entry| {
            if entry.depth() == 0 {
                return true;
            }
            let Ok(rel_raw) = entry.path().strip_prefix(&root) else {
                return false;
            };
            let rel = rel_raw.to_string_lossy().replace('\\', "/");
            if entry.file_type().is_dir() {
                !is_excluded_dir(&rel, &options)
            } else {
                !is_excluded_file(&rel)
            }
        })
        .flatten()
    {
        if entry.depth() == 0 {
            continue;
        }
        let Ok(rel_raw) = entry.path().strip_prefix(&root) else {
            continue;
        };
        let rel = rel_raw.to_string_lossy().replace('\\', "/");
        if rel.is_empty() || is_excluded_file(&rel) {
            continue;
        }
        if entry.path_is_symlink() {
            continue;
        }
        if entry.file_type().is_dir() {
            if is_excluded_dir(&rel, &options) {
                continue;
            }
            entries.push((rel, ZipEntryKind::Dir));
        } else if entry.file_type().is_file() {
            let path = entry.path();
            if let Some(out_canon) = &canonical_output {
                if path.canonicalize().ok().as_ref() == Some(out_canon) {
                    warnings.push(format!(
                        "Excluded destination archive from project ZIP: {rel}"
                    ));
                    continue;
                }
            }
            entries.push((rel, ZipEntryKind::File(path.to_path_buf())));
        }
    }

    let bytes_written = atomic_write_zip(&output_path, move |zip| {
        let file_options =
            SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        for (rel, kind) in entries {
            match kind {
                ZipEntryKind::Dir => {
                    let dir_name = format!("{rel}/");
                    zip.add_directory(dir_name.as_str(), file_options)
                        .map_err(|e| DomainError::Export(format!("add dir {rel}: {e}")))?;
                }
                ZipEntryKind::File(path) => {
                    let file = File::open(&path)
                        .map_err(|e| DomainError::io(format!("open {}", path.display()), e))?;
                    zip.start_file(rel.as_str(), file_options)
                        .map_err(|e| DomainError::Export(format!("start zip entry {rel}: {e}")))?;
                    let mut reader = BufReader::new(file);
                    std::io::copy(&mut reader, zip)
                        .map_err(|e| DomainError::Export(format!("write zip entry {rel}: {e}")))?;
                    zip.flush()
                        .map_err(|e| DomainError::Export(format!("flush zip entry {rel}: {e}")))?;
                }
            }
        }
        Ok(())
    })?;

    Ok(ExportResult {
        output_path: request.output_path.clone(),
        format: ExportFormat::ProjectZip,
        bytes_written,
        warnings: std::mem::take(warnings),
        fallback_print_html_path: None,
    })
}
