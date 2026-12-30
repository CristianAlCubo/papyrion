//! File CRUD (`GET`/`PUT`/`DELETE`) with `ETag`/`If-Match` optimistic
//! concurrency and HTTP `Range` streaming, plus `POST /move`.

use std::io::SeekFrom;
use std::sync::Arc;

use axum::body::{Body, Bytes};
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{Json, Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use chrono::{DateTime, Utc};
use papyrion_api::{
    FileDeleteResponse, FileWriteResponse, MoveEntryRequest, MoveEntryResponse, MovedFileInfo,
};
use papyrion_core::{DomainError, RelPath};
use papyrion_storage::LocalStorageBackend;
use rusqlite::params;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

use crate::auth::AuthUser;
use crate::db;
use crate::routes::{
    check_if_match, current_project_rev, disk_file_sha, json_body, lock_db, optional_if_match,
    record_delete, record_upsert, require_project, validate_readable_path, validate_writable_path,
    AppError,
};
use crate::state::ServerState;

fn wildcard_path(raw: &str) -> &str {
    raw.trim_start_matches('/')
}

fn map_body_error(rejection: BytesRejection) -> AppError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::validation("request body exceeds maximum allowed size")
            .with_status(StatusCode::PAYLOAD_TOO_LARGE)
    } else {
        AppError::validation(format!("failed to read request body: {rejection}"))
    }
}

fn range_not_satisfiable(total: u64, message: impl Into<String>) -> Response {
    let mut response = AppError::validation(message)
        .with_status(StatusCode::RANGE_NOT_SATISFIABLE)
        .into_response();
    if let Ok(value) = HeaderValue::from_str(&format!("bytes */{total}")) {
        response.headers_mut().insert(header::CONTENT_RANGE, value);
    }
    response
}

/// Parses a single `Range: bytes=start-end` / `bytes=start-` / `bytes=-suffix`
/// header against a file of `total` bytes. Returns inclusive `(start, end)`.
fn parse_range_header(raw: &str, total: u64) -> Result<(u64, u64), String> {
    let trimmed = raw.trim();
    let rest = trimmed
        .strip_prefix("bytes=")
        .ok_or_else(|| "Range header must start with 'bytes='".to_string())?;
    if rest.contains(',') {
        return Err("multipart byte ranges are not supported".to_string());
    }
    let (start_raw, end_raw) = rest
        .split_once('-')
        .ok_or_else(|| "malformed Range header".to_string())?;
    let start_raw = start_raw.trim();
    let end_raw = end_raw.trim();
    if total == 0 {
        return Err("empty file has no satisfiable byte range".to_string());
    }
    if start_raw.is_empty() {
        let suffix: u64 = end_raw
            .parse()
            .map_err(|_| "invalid suffix byte range".to_string())?;
        if suffix == 0 {
            return Err("zero-length suffix byte range".to_string());
        }
        let start = total.saturating_sub(suffix);
        return Ok((start, total - 1));
    }
    let start: u64 = start_raw
        .parse()
        .map_err(|_| "invalid byte range start".to_string())?;
    if start >= total {
        return Err("byte range start is beyond end of file".to_string());
    }
    let end = if end_raw.is_empty() {
        total - 1
    } else {
        let parsed: u64 = end_raw
            .parse()
            .map_err(|_| "invalid byte range end".to_string())?;
        if parsed < start {
            return Err("byte range end is before start".to_string());
        }
        parsed.min(total - 1)
    };
    Ok((start, end))
}

/// `GET /api/v1/projects/:id/files/*path`
pub async fn get_file(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path((project_id, raw_path)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    require_project(&state, &user, &project_id)?;
    let rel = validate_readable_path(wildcard_path(&raw_path))?;
    let backend = state.backend_for(&project_id)?;
    let full = backend.resolve_safe_path(&rel)?;

    // Hold a read lock while hashing + opening the file so the ETag always
    // matches the streamed body; the open file descriptor remains valid after
    // the lock is released even if a later atomic rename replaces the path.
    let lock = state.project_lock(&project_id);
    let guard = lock.read().await;

    let metadata = tokio::fs::metadata(&full).await.map_err(|err| {
        if err.kind() == std::io::ErrorKind::NotFound {
            AppError::not_found(format!("file not found: {}", rel.as_str()))
        } else {
            AppError::internal(format!("stat {}: {err}", full.display()))
        }
    })?;
    if !metadata.is_file() {
        return Err(AppError::not_found(format!(
            "file not found: {}",
            rel.as_str()
        )));
    }
    let total = metadata.len();
    let sha256 = papyrion_storage::sha256_file(&full)?;
    let etag = format!("\"{sha256}\"");
    let mime = mime_guess::from_path(&full)
        .first_or_octet_stream()
        .to_string();

    let range_header = headers
        .get(header::RANGE)
        .and_then(|value| value.to_str().ok());
    let parsed_range = match range_header {
        Some(raw) => match parse_range_header(raw, total) {
            Ok(range) => Some(range),
            Err(message) => return Ok(range_not_satisfiable(total, message)),
        },
        None => None,
    };

    let status = if parsed_range.is_some() {
        StatusCode::PARTIAL_CONTENT
    } else {
        StatusCode::OK
    };
    let (start, end) = parsed_range.unwrap_or((0, total.saturating_sub(1)));
    let content_length = if total == 0 { 0 } else { end - start + 1 };

    let mut file = tokio::fs::File::open(&full)
        .await
        .map_err(|err| AppError::internal(format!("open {}: {err}", full.display())))?;
    if start > 0 {
        file.seek(SeekFrom::Start(start))
            .await
            .map_err(|err| AppError::internal(format!("seek {}: {err}", full.display())))?;
    }
    drop(guard);
    let stream = ReaderStream::new(file.take(content_length));
    let body = Body::from_stream(stream);

    let mut builder = Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CONTENT_LENGTH, content_length.to_string())
        .header(header::ETAG, etag)
        .header(header::ACCEPT_RANGES, "bytes");
    if parsed_range.is_some() {
        builder = builder.header(
            header::CONTENT_RANGE,
            format!("bytes {start}-{end}/{total}"),
        );
    }
    builder
        .body(body)
        .map_err(|err| AppError::internal(format!("build response: {err}")))
}

/// `PUT /api/v1/projects/:id/files/*path`
pub async fn put_file(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path((project_id, raw_path)): Path<(String, String)>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Response, AppError> {
    let rel = validate_writable_path(wildcard_path(&raw_path))?;
    require_project(&state, &user, &project_id)?;
    let bytes = body.map_err(map_body_error)?;
    let if_match = optional_if_match(&headers)?;
    let backend = state.backend_for(&project_id)?;
    let full = backend.resolve_safe_path(&rel)?;
    if full.exists() && full.is_dir() {
        return Err(AppError::validation(format!(
            "cannot write a file at directory path: {}",
            rel.as_str()
        )));
    }

    let lock = state.project_lock(&project_id);
    let _guard = lock.write().await;

    let actual = disk_file_sha(&backend, &rel)?;
    check_if_match(&rel, actual.as_deref(), if_match.as_ref())?;

    let (sha256, size_bytes, modified_at) = if rel.is_markdown() {
        let content = std::str::from_utf8(&bytes).map_err(|err| {
            AppError::validation(format!("markdown file must be valid UTF-8: {err}"))
        })?;
        let saved = backend.write_document(&rel, content, None)?;
        (saved.sha256, saved.size_bytes, saved.modified_at)
    } else if rel.is_project_config() {
        // Portable project config lives under `.papyrion/` and is the only
        // internal path writable over the API.
        papyrion_storage::atomic_write_bytes(&full, &bytes)?;
        let modified_at = std::fs::metadata(&full)
            .ok()
            .and_then(|meta| meta.modified().ok())
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);
        (
            papyrion_storage::sha256_bytes(&bytes),
            bytes.len() as u64,
            modified_at,
        )
    } else {
        let sha256 = backend.write_binary(&rel, &bytes, None)?;
        let modified_at = std::fs::metadata(&full)
            .ok()
            .and_then(|meta| meta.modified().ok())
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(Utc::now);
        (sha256, bytes.len() as u64, modified_at)
    };

    let now_str = db::now_string();
    let rev = {
        let mut conn = lock_db(&state)?;
        let tx = conn.transaction()?;
        let rev = record_upsert(
            &tx,
            &project_id,
            rel.as_str(),
            &sha256,
            size_bytes,
            &now_str,
        )?;
        tx.commit()?;
        rev
    };

    let payload = FileWriteResponse {
        path: rel.as_str().to_string(),
        sha256: sha256.clone(),
        size_bytes,
        rev,
        modified_at,
    };
    let mut response = Json(payload).into_response();
    let etag = HeaderValue::from_str(&format!("\"{sha256}\""))
        .map_err(|err| AppError::internal(format!("invalid ETag header: {err}")))?;
    response.headers_mut().insert(header::ETAG, etag);
    Ok(response)
}

fn collect_files_under(
    backend: &LocalStorageBackend,
    rel: &RelPath,
    out: &mut Vec<String>,
) -> Result<(), AppError> {
    let full = backend.resolve_safe_path(rel)?;
    if full.is_file() {
        out.push(rel.as_str().to_string());
        return Ok(());
    }
    if !full.is_dir() {
        return Ok(());
    }
    let mut stack = vec![(full, rel.as_str().to_string())];
    while let Some((dir, prefix)) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .map_err(|err| AppError::internal(format!("read_dir {}: {err}", dir.display())))?;
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => continue,
            };
            let name = entry.file_name().to_string_lossy().to_string();
            let child_raw = format!("{prefix}/{name}");
            let child_full = entry.path();
            let meta = match std::fs::symlink_metadata(&child_full) {
                Ok(meta) => meta,
                Err(_) => continue,
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                stack.push((child_full, child_raw));
            } else if meta.is_file() {
                if let Ok(child_rel) = RelPath::parse(&child_raw) {
                    out.push(child_rel.as_str().to_string());
                }
            }
        }
    }
    Ok(())
}

/// `DELETE /api/v1/projects/:id/files/*path`
pub async fn delete_file(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path((project_id, raw_path)): Path<(String, String)>,
    headers: HeaderMap,
) -> Result<Json<FileDeleteResponse>, AppError> {
    let rel = validate_writable_path(wildcard_path(&raw_path))?;
    require_project(&state, &user, &project_id)?;
    let if_match = optional_if_match(&headers)?;
    let backend = state.backend_for(&project_id)?;

    let lock = state.project_lock(&project_id);
    let _guard = lock.write().await;

    let full = backend.resolve_safe_path(&rel)?;
    if !full.exists() {
        return Err(AppError::not_found(format!(
            "file or folder not found: {}",
            rel.as_str()
        )));
    }

    let mut affected: Vec<String> = Vec::new();
    if full.is_dir() {
        if if_match.is_some() {
            return Err(AppError::validation(
                "If-Match is not supported when deleting a folder",
            ));
        }
        collect_files_under(&backend, &rel, &mut affected)?;
        let prefix = format!("{}/", rel.as_str());
        {
            let conn = lock_db(&state)?;
            let mut stmt = conn
                .prepare("SELECT path FROM file_revisions WHERE project_id = ?1 AND deleted = 0")?;
            let rows = stmt.query_map(params![project_id], |row| row.get::<_, String>(0))?;
            for row in rows {
                let stored = row?;
                if stored.starts_with(&prefix) && !affected.contains(&stored) {
                    affected.push(stored);
                }
            }
        }
    } else {
        let actual = papyrion_storage::sha256_file(&full)?;
        check_if_match(&rel, Some(&actual), if_match.as_ref())?;
        affected.push(rel.as_str().to_string());
    }

    backend.delete_entry(rel.as_str())?;
    affected.sort();
    affected.dedup();

    let now_str = db::now_string();
    let server_rev = {
        let mut conn = lock_db(&state)?;
        let tx = conn.transaction()?;
        let mut last_rev = current_project_rev(&tx, &project_id)?;
        for path in &affected {
            last_rev = record_delete(&tx, &project_id, path, &now_str)?;
        }
        tx.commit()?;
        last_rev
    };

    Ok(Json(FileDeleteResponse {
        server_rev,
        deleted_paths: affected,
    }))
}

/// `POST /api/v1/projects/:id/move`
pub async fn move_entry(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path(project_id): Path<String>,
    payload: Result<Json<MoveEntryRequest>, JsonRejection>,
) -> Result<Json<MoveEntryResponse>, AppError> {
    let req = json_body(payload)?;
    let from_rel = validate_writable_path(&req.from_path)?;
    let to_rel = validate_writable_path(&req.to_path)?;
    require_project(&state, &user, &project_id)?;
    if from_rel == to_rel {
        return Err(AppError::validation(
            "source and destination paths are identical",
        ));
    }
    let backend = state.backend_for(&project_id)?;

    let lock = state.project_lock(&project_id);
    let _guard = lock.write().await;

    let from_full = backend.resolve_safe_path(&from_rel)?;
    let to_full = backend.resolve_safe_path(&to_rel)?;
    if !from_full.exists() {
        return Err(AppError::not_found(format!(
            "source not found: {}",
            from_rel.as_str()
        )));
    }
    if to_full.exists() {
        return Err(AppError::from(DomainError::AlreadyExists(format!(
            "destination already exists: {}",
            to_rel.as_str()
        ))));
    }

    let mut mapping: Vec<(String, String)> = Vec::new();
    if from_full.is_dir() {
        let prefix = format!("{}/", from_rel.as_str());
        let mut old_paths: Vec<String> = Vec::new();
        collect_files_under(&backend, &from_rel, &mut old_paths)?;
        {
            let conn = lock_db(&state)?;
            let mut stmt = conn
                .prepare("SELECT path FROM file_revisions WHERE project_id = ?1 AND deleted = 0")?;
            let rows = stmt.query_map(params![project_id], |row| row.get::<_, String>(0))?;
            for row in rows {
                let stored = row?;
                if !stored.starts_with(&prefix) || old_paths.contains(&stored) {
                    continue;
                }
                let stored_rel = RelPath::parse(&stored)?;
                let stored_full = backend.resolve_safe_path(&stored_rel)?;
                if stored_full.exists() {
                    old_paths.push(stored);
                }
            }
        }
        old_paths.sort();
        for old in old_paths {
            if let Some(rest) = old.strip_prefix(&prefix) {
                mapping.push((old.clone(), format!("{}/{}", to_rel.as_str(), rest)));
            }
        }
    } else {
        mapping.push((from_rel.as_str().to_string(), to_rel.as_str().to_string()));
    }

    // Capture content hashes/sizes before the rename; `update_references` is
    // false on the server so moved file bytes (and hashes) remain identical.
    let mut prepared: Vec<(String, String, String, u64)> = Vec::new();
    for (old, new) in &mapping {
        let old_rel = RelPath::parse(old)?;
        let old_full = backend.resolve_safe_path(&old_rel)?;
        let sha256 = papyrion_storage::sha256_file(&old_full)?;
        let size_bytes = std::fs::metadata(&old_full)
            .map(|meta| meta.len())
            .unwrap_or(0);
        prepared.push((old.clone(), new.clone(), sha256, size_bytes));
    }
    prepared.sort_by(|a, b| a.0.cmp(&b.0));

    backend.rename_or_move(from_rel.as_str(), to_rel.as_str(), false)?;

    let now_str = db::now_string();
    let (server_rev, moved_files) = {
        let mut conn = lock_db(&state)?;
        let tx = conn.transaction()?;
        let mut moved = Vec::new();
        for (old, new, sha256, size_bytes) in &prepared {
            let delete_rev = record_delete(&tx, &project_id, old, &now_str)?;
            let upsert_rev = record_upsert(&tx, &project_id, new, sha256, *size_bytes, &now_str)?;
            moved.push(MovedFileInfo {
                from_path: old.clone(),
                to_path: new.clone(),
                sha256: sha256.clone(),
                size_bytes: *size_bytes,
                delete_rev,
                upsert_rev,
            });
        }
        let server_rev = match moved.last() {
            Some(last) => last.upsert_rev,
            None => current_project_rev(&tx, &project_id)?,
        };
        tx.commit()?;
        (server_rev, moved)
    };

    Ok(Json(MoveEntryResponse {
        server_rev,
        from_path: from_rel.as_str().to_string(),
        to_path: to_rel.as_str().to_string(),
        moved_files,
    }))
}
