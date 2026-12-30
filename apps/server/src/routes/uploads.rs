//! Resumable chunked uploads (`docs/SYNC_PROTOCOL.md §6`).

use std::io::{Seek, SeekFrom, Write};
use std::path::Path as FsPath;
use std::sync::Arc;

use axum::body::Bytes;
use axum::extract::rejection::{BytesRejection, JsonRejection};
use axum::extract::{Json, Path, State};
use axum::http::{header, HeaderMap, StatusCode};
use chrono::{Duration, Utc};
use papyrion_api::{
    CommitUploadResponse, InitUploadRequest, InitUploadResponse, UploadStatusResponse,
};
use papyrion_core::{new_id, ErrorCode};
use papyrion_storage::LocalStorageBackend;
use rand::RngCore;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{Map, Value};

use crate::auth::AuthUser;
use crate::db;
use crate::routes::{
    disk_file_sha, json_body, lock_db, record_upsert, require_project, validate_writable_path,
    AppError,
};
use crate::state::ServerState;

/// Chunk size advertised to clients (1 MiB).
pub const CHUNK_SIZE: u64 = 1_048_576;
/// Hard cap on total upload size (2 GiB).
pub const MAX_UPLOAD_BYTES: u64 = 2 * 1024 * 1024 * 1024;
/// Hard cap on a single uploaded chunk body (2 MiB; chunk size is 1 MiB).
pub const MAX_CHUNK_BODY_BYTES: usize = 2 * 1024 * 1024;
const UPLOAD_TTL_HOURS: i64 = 24;

#[derive(Debug, Clone)]
struct UploadSession {
    id: String,
    path: String,
    total_bytes: u64,
    received_bytes: u64,
    expected_sha256: String,
    expected_base_sha256: Option<String>,
}

fn normalize_sha256(raw: &str, field: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.len() != 64 || !trimmed.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AppError::validation(format!(
            "{field} must be a 64-character hex SHA-256 digest"
        )));
    }
    Ok(trimmed.to_ascii_lowercase())
}

fn map_body_error(rejection: BytesRejection) -> AppError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        AppError::validation("upload chunk exceeds maximum body size")
            .with_status(StatusCode::PAYLOAD_TOO_LARGE)
    } else {
        AppError::validation(format!("failed to read request body: {rejection}"))
    }
}

fn fetch_session(
    conn: &Connection,
    project_id: &str,
    upload_id: &str,
) -> Result<UploadSession, AppError> {
    let row: Option<(String, String, i64, i64, String, Option<String>)> = conn
        .query_row(
            "SELECT id, path, total_bytes, received_bytes, expected_sha256, expected_base_sha256 \
             FROM upload_sessions WHERE id = ?1 AND project_id = ?2",
            params![upload_id, project_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            },
        )
        .optional()?;
    let Some((id, path, total_bytes, received_bytes, expected_sha256, expected_base_sha256)) = row
    else {
        return Err(AppError::not_found(format!(
            "upload session not found: {upload_id}"
        )));
    };
    Ok(UploadSession {
        id,
        path,
        total_bytes: total_bytes.max(0) as u64,
        received_bytes: received_bytes.max(0) as u64,
        expected_sha256,
        expected_base_sha256,
    })
}

fn status_from_session(session: &UploadSession) -> UploadStatusResponse {
    UploadStatusResponse {
        upload_id: session.id.clone(),
        path: session.path.clone(),
        total_bytes: session.total_bytes,
        received_bytes: session.received_bytes,
        chunk_size: CHUNK_SIZE,
        completed: session.received_bytes >= session.total_bytes,
    }
}

fn parse_content_range(raw: &str) -> Result<(u64, u64, u64), AppError> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix("bytes ").ok_or_else(|| {
        AppError::validation("Content-Range must look like 'bytes start-end/total'")
    })?;
    let (range_part, total_part) = rest
        .split_once('/')
        .ok_or_else(|| AppError::validation("Content-Range missing '/total'"))?;
    let total: u64 = total_part
        .trim()
        .parse()
        .map_err(|_| AppError::validation("invalid Content-Range total"))?;
    let (start_raw, end_raw) = range_part
        .trim()
        .split_once('-')
        .ok_or_else(|| AppError::validation("invalid Content-Range byte range"))?;
    let start: u64 = start_raw
        .trim()
        .parse()
        .map_err(|_| AppError::validation("invalid Content-Range start"))?;
    let end: u64 = end_raw
        .trim()
        .parse()
        .map_err(|_| AppError::validation("invalid Content-Range end"))?;
    Ok((start, end, total))
}

/// `POST /api/v1/projects/:id/uploads`
pub async fn init_upload(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path(project_id): Path<String>,
    payload: Result<Json<InitUploadRequest>, JsonRejection>,
) -> Result<Json<InitUploadResponse>, AppError> {
    let req = json_body(payload)?;
    require_project(&state, &user, &project_id)?;
    let rel = validate_writable_path(&req.path)?;
    if req.total_bytes > MAX_UPLOAD_BYTES {
        return Err(AppError::validation(format!(
            "totalBytes {} exceeds maximum upload size of {MAX_UPLOAD_BYTES} bytes",
            req.total_bytes
        )));
    }
    let expected_sha256 = normalize_sha256(&req.expected_sha256, "expectedSha256")?;
    let expected_base = match req.expected_base_sha256.as_deref() {
        Some(raw) => Some(normalize_sha256(raw, "expectedBaseSha256")?),
        None => None,
    };
    let backend = state.backend_for(&project_id)?;
    let full = backend.resolve_safe_path(&rel)?;
    if full.exists() && full.is_dir() {
        return Err(AppError::validation(format!(
            "upload target is a directory: {}",
            rel.as_str()
        )));
    }

    let upload_id = new_id();
    let part_path = state.upload_part_path(&upload_id);
    std::fs::create_dir_all(state.uploads_dir())
        .map_err(|err| AppError::internal(format!("create uploads dir: {err}")))?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&part_path)
        .map_err(|err| AppError::internal(format!("create upload temp file: {err}")))?;

    let now = Utc::now();
    let expires_at = now + Duration::hours(UPLOAD_TTL_HOURS);
    let insert_result: Result<(), AppError> = (|| {
        let conn = lock_db(&state)?;
        conn.execute(
            "INSERT INTO upload_sessions \
             (id, project_id, path, total_bytes, received_bytes, expected_sha256, expected_base_sha256, created_at, expires_at) \
             VALUES (?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?8)",
            params![
                upload_id,
                project_id,
                rel.as_str(),
                req.total_bytes as i64,
                expected_sha256,
                expected_base,
                db::format_timestamp(now),
                db::format_timestamp(expires_at)
            ],
        )?;
        Ok(())
    })();
    if let Err(err) = insert_result {
        state.cleanup_upload_files(&upload_id);
        return Err(err);
    }

    Ok(Json(InitUploadResponse {
        upload_id,
        chunk_size: CHUNK_SIZE,
    }))
}

/// `GET /api/v1/projects/:id/uploads/:uploadId`
pub async fn get_upload_status(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path((project_id, upload_id)): Path<(String, String)>,
) -> Result<Json<UploadStatusResponse>, AppError> {
    require_project(&state, &user, &project_id)?;
    let session = {
        let conn = lock_db(&state)?;
        fetch_session(&conn, &project_id, &upload_id)?
    };
    Ok(Json(status_from_session(&session)))
}

/// `PUT /api/v1/projects/:id/uploads/:uploadId`
pub async fn put_chunk(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path((project_id, upload_id)): Path<(String, String)>,
    headers: HeaderMap,
    body: Result<Bytes, BytesRejection>,
) -> Result<Json<UploadStatusResponse>, AppError> {
    require_project(&state, &user, &project_id)?;
    let bytes = body.map_err(map_body_error)?;
    if bytes.len() > MAX_CHUNK_BODY_BYTES {
        return Err(AppError::validation(format!(
            "upload chunk size {} exceeds maximum of {MAX_CHUNK_BODY_BYTES} bytes",
            bytes.len()
        )));
    }
    if bytes.is_empty() {
        return Err(AppError::validation("upload chunk must not be empty"));
    }
    let content_range = headers
        .get(header::CONTENT_RANGE)
        .and_then(|value| value.to_str().ok())
        .ok_or_else(|| AppError::validation("missing Content-Range header"))?;
    let (start, end, total) = parse_content_range(content_range)?;

    let lock = state.project_lock(&project_id);
    let _guard = lock.write().await;

    let mut session = {
        let conn = lock_db(&state)?;
        fetch_session(&conn, &project_id, &upload_id)?
    };
    if total != session.total_bytes {
        return Err(AppError::validation(format!(
            "Content-Range total {total} does not match session totalBytes {}",
            session.total_bytes
        )));
    }
    if session.total_bytes == 0 {
        return Err(AppError::validation(
            "cannot upload chunks for a zero-byte upload",
        ));
    }
    let body_len = bytes.len() as u64;
    if end < start || end - start + 1 != body_len {
        return Err(AppError::validation(
            "Content-Range byte count does not match request body length",
        ));
    }
    if end >= session.total_bytes {
        return Err(AppError::validation(
            "Content-Range exceeds session totalBytes",
        ));
    }
    if start != session.received_bytes {
        let mut details = Map::new();
        details.insert(
            "receivedBytes".to_string(),
            Value::from(session.received_bytes),
        );
        return Err(AppError::from(papyrion_api::conflict_with_details(
            format!(
                "chunk must start at current offset {} (got {start})",
                session.received_bytes
            ),
            details,
        )));
    }
    let new_received = start + body_len;
    if new_received > session.total_bytes {
        return Err(AppError::validation(
            "chunk would exceed session totalBytes",
        ));
    }

    let part_path = state.upload_part_path(&upload_id);
    {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .open(&part_path)
            .map_err(|err| AppError::not_found(format!("upload temp file missing: {err}")))?;
        // Discard any bytes written after the last committed offset (e.g. crash
        // between file write and SQLite progress update).
        file.set_len(start)
            .map_err(|err| AppError::internal(format!("truncate upload temp: {err}")))?;
        file.seek(SeekFrom::Start(start))
            .map_err(|err| AppError::internal(format!("seek upload temp: {err}")))?;
        file.write_all(&bytes)
            .map_err(|err| AppError::internal(format!("write upload temp: {err}")))?;
        file.sync_all()
            .map_err(|err| AppError::internal(format!("fsync upload temp: {err}")))?;
    }

    {
        let conn = lock_db(&state)?;
        let changed = conn.execute(
            "UPDATE upload_sessions SET received_bytes = ?1 \
             WHERE id = ?2 AND project_id = ?3 AND received_bytes = ?4",
            params![
                new_received as i64,
                upload_id,
                project_id,
                session.received_bytes as i64
            ],
        )?;
        if changed != 1 {
            return Err(AppError::internal(
                "failed to update upload progress (concurrent modification)",
            ));
        }
    }
    session.received_bytes = new_received;
    Ok(Json(status_from_session(&session)))
}

fn atomic_promote_file(part_path: &FsPath, target_path: &FsPath) -> Result<(), AppError> {
    let parent = target_path
        .parent()
        .ok_or_else(|| AppError::internal("upload target has no parent directory"))?;
    std::fs::create_dir_all(parent)
        .map_err(|err| AppError::internal(format!("create target directory: {err}")))?;
    let file_name = target_path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| AppError::internal("invalid target file name"))?;
    let mut random = [0u8; 8];
    rand::rngs::OsRng.fill_bytes(&mut random);
    let tmp_path = parent.join(format!(".{file_name}.{}.papyrion.tmp", hex::encode(random)));

    let copy_result = (|| -> Result<(), AppError> {
        let mut src = std::fs::File::open(part_path)
            .map_err(|err| AppError::internal(format!("open upload temp: {err}")))?;
        let mut dst = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)
            .map_err(|err| AppError::internal(format!("create target temp: {err}")))?;
        std::io::copy(&mut src, &mut dst)
            .map_err(|err| AppError::internal(format!("copy upload temp: {err}")))?;
        dst.sync_all()
            .map_err(|err| AppError::internal(format!("fsync target temp: {err}")))?;
        Ok(())
    })();
    if let Err(err) = copy_result {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp_path, target_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(AppError::internal(format!(
            "atomic rename into target failed: {err}"
        )));
    }
    #[cfg(unix)]
    {
        if let Ok(dir) = std::fs::File::open(parent) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

/// `POST /api/v1/projects/:id/uploads/:uploadId/commit`
pub async fn commit_upload(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path((project_id, upload_id)): Path<(String, String)>,
) -> Result<Json<CommitUploadResponse>, AppError> {
    require_project(&state, &user, &project_id)?;
    let lock = state.project_lock(&project_id);
    let _guard = lock.write().await;

    let session = {
        let conn = lock_db(&state)?;
        fetch_session(&conn, &project_id, &upload_id)?
    };
    let rel = validate_writable_path(&session.path)?;
    let backend: Arc<LocalStorageBackend> = state.backend_for(&project_id)?;

    if session.received_bytes != session.total_bytes {
        let mut details = Map::new();
        details.insert(
            "receivedBytes".to_string(),
            Value::from(session.received_bytes),
        );
        details.insert("totalBytes".to_string(), Value::from(session.total_bytes));
        return Err(AppError::from(papyrion_api::conflict_with_details(
            "upload is not complete",
            details,
        )));
    }

    let part_path = state.upload_part_path(&upload_id);
    let part_meta = std::fs::metadata(&part_path)
        .map_err(|err| AppError::validation(format!("upload temp file missing: {err}")))?;
    if !part_meta.is_file() || part_meta.len() != session.total_bytes {
        return Err(AppError::validation(
            "upload temp file size does not match totalBytes",
        ));
    }
    let actual_sha256 = papyrion_storage::sha256_file(&part_path)?;
    if actual_sha256 != session.expected_sha256 {
        let mut details = Map::new();
        details.insert(
            "expectedSha256".to_string(),
            Value::String(session.expected_sha256.clone()),
        );
        details.insert("actualSha256".to_string(), Value::String(actual_sha256));
        let error = papyrion_api::ApiError::new(
            ErrorCode::ValidationError,
            "uploaded content SHA-256 does not match expectedSha256",
            false,
        )
        .with_details(details);
        return Err(AppError::from(error));
    }

    let target_full = backend.resolve_safe_path(&rel)?;
    if target_full.exists() && target_full.is_dir() {
        return Err(AppError::validation(format!(
            "upload target is a directory: {}",
            rel.as_str()
        )));
    }
    if let Some(expected_base) = &session.expected_base_sha256 {
        let current = disk_file_sha(&backend, &rel)?;
        let actual = current.as_deref().unwrap_or("");
        if expected_base != actual {
            return Err(AppError::conflict(
                rel.as_str(),
                expected_base.clone(),
                actual.to_string(),
            ));
        }
    }

    atomic_promote_file(&part_path, &target_full)?;

    if rel.is_markdown() {
        if let Err(err) = backend.rebuild_project_index() {
            tracing::warn!(error = %err, path = %rel, "index rebuild after upload commit failed");
        }
    }

    let now_str = db::now_string();
    let rev = {
        let mut conn = lock_db(&state)?;
        let tx = conn.transaction()?;
        let rev = record_upsert(
            &tx,
            &project_id,
            rel.as_str(),
            &actual_sha256,
            session.total_bytes,
            &now_str,
        )?;
        tx.execute(
            "DELETE FROM upload_sessions WHERE id = ?1",
            params![upload_id],
        )?;
        tx.commit()?;
        rev
    };

    state.cleanup_upload_files(&upload_id);

    Ok(Json(CommitUploadResponse {
        path: rel.as_str().to_string(),
        sha256: actual_sha256,
        size_bytes: session.total_bytes,
        rev,
    }))
}
