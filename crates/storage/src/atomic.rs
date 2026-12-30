use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use papyrion_core::DomainError;
use rand::RngCore;
use sha2::{Digest, Sha256};

/// Hex-encoded SHA-256 of a byte slice.
pub fn sha256_bytes(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Hex-encoded SHA-256 of a file on disk (streamed).
pub fn sha256_file(path: &Path) -> Result<String, DomainError> {
    let mut file =
        File::open(path).map_err(|e| DomainError::io(format!("open {}", path.display()), e))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file
            .read(&mut buf)
            .map_err(|e| DomainError::io(format!("read {}", path.display()), e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

fn random_suffix() -> String {
    let mut bytes = [0u8; 8];
    rand::thread_rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// Result of an atomic write operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AtomicWriteOutcome {
    pub sha256: String,
    pub size_bytes: u64,
}

/// Atomically writes `bytes` to `target_path` following
/// `docs/STORAGE_AND_RECOVERY.md §2`:
/// sibling temp file -> write_all -> fsync -> rename -> directory fsync.
///
/// On any failure before the rename, the previous file at `target_path` remains
/// untouched and the temp file is cleaned up best-effort.
pub fn atomic_write_bytes(target_path: &Path, bytes: &[u8]) -> Result<(), DomainError> {
    atomic_write_bytes_with_hash(target_path, bytes).map(|_| ())
}

/// Same as [`atomic_write_bytes`], returning the SHA-256 and byte count.
pub fn atomic_write_bytes_with_hash(
    target_path: &Path,
    bytes: &[u8],
) -> Result<AtomicWriteOutcome, DomainError> {
    let parent = target_path.parent().ok_or_else(|| {
        DomainError::Validation(format!(
            "target path has no parent directory: {}",
            target_path.display()
        ))
    })?;
    fs::create_dir_all(parent)
        .map_err(|e| DomainError::io(format!("create dir {}", parent.display()), e))?;

    let file_name = target_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| {
            DomainError::Validation(format!(
                "invalid target file name: {}",
                target_path.display()
            ))
        })?;

    let tmp_name = format!(".{file_name}.{}.papyrion.tmp", random_suffix());
    let tmp_path: PathBuf = parent.join(tmp_name);

    let write_result = (|| -> Result<(), DomainError> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .map_err(|e| DomainError::io(format!("create temp {}", tmp_path.display()), e))?;
        file.write_all(bytes)
            .map_err(|e| DomainError::io(format!("write temp {}", tmp_path.display()), e))?;
        file.sync_all()
            .map_err(|e| DomainError::io(format!("fsync temp {}", tmp_path.display()), e))?;
        drop(file);
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = rename_with_retry(&tmp_path, target_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    // Persist directory entry on Unix (best effort; ignore failure on platforms
    // where directories cannot be fsynced).
    #[cfg(unix)]
    {
        if let Ok(dir) = File::open(parent) {
            let _ = dir.sync_all();
        }
    }

    Ok(AtomicWriteOutcome {
        sha256: sha256_bytes(bytes),
        size_bytes: bytes.len() as u64,
    })
}

fn rename_with_retry(from: &Path, to: &Path) -> Result<(), DomainError> {
    let delays_ms = [0u64, 25, 50, 100];
    let mut last_err = None;
    for (idx, delay) in delays_ms.iter().enumerate() {
        if *delay > 0 {
            std::thread::sleep(Duration::from_millis(*delay));
        }
        match fs::rename(from, to) {
            Ok(()) => return Ok(()),
            Err(err) => {
                last_err = Some(err);
                if idx == delays_ms.len() - 1 {
                    break;
                }
            }
        }
    }
    Err(DomainError::io(
        format!("rename {} -> {}", from.display(), to.display()),
        last_err.unwrap_or_else(|| std::io::Error::other("rename failed")),
    ))
}
