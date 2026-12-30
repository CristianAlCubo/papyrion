//! HTTP router and shared route helpers (`docs/CONTRACTS.md §3`).

pub mod auth;
pub mod files;
pub mod health;
pub mod projects;
pub mod sync;
pub mod uploads;

use std::sync::{Arc, MutexGuard};

use axum::body::Body;
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Json, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::Router;
use chrono::{DateTime, Utc};
use papyrion_api::error::ApiErrorExt;
use papyrion_api::{ApiError, DomainError};
use papyrion_core::RelPath;
use papyrion_storage::LocalStorageBackend;
use rusqlite::OptionalExtension;
use serde::de::DeserializeOwned;
use tower_http::cors::CorsLayer;
use tower_http::trace::TraceLayer;

use crate::auth::AuthUser;
use crate::db;
use crate::state::ServerState;

/// Maximum size of a normal API request body (8 MiB).
pub const MAX_BODY_BYTES: usize = 8 * 1024 * 1024;

/// Structured error returned by every route handler. Serializes the canonical
/// `ApiError` envelope (`{ code, message, details?, retryable }`) with the
/// matching HTTP status code.
#[derive(Debug, Clone)]
pub struct AppError {
    pub status: StatusCode,
    pub error: ApiError,
}

impl AppError {
    pub fn from_api(error: ApiError) -> Self {
        let status =
            StatusCode::from_u16(error.http_status()).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        Self { status, error }
    }

    pub fn with_status(mut self, status: StatusCode) -> Self {
        self.status = status;
        self
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::from_api(papyrion_api::validation(message))
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::from_api(papyrion_api::not_found(message))
    }

    pub fn unauthorized(message: impl Into<String>) -> Self {
        Self::from_api(papyrion_api::unauthorized(message))
    }

    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::from_api(papyrion_api::forbidden(message))
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::from_api(papyrion_api::internal(message))
    }

    pub fn conflict(path: &str, expected_sha256: String, actual_sha256: String) -> Self {
        Self::from(DomainError::Conflict {
            path: path.to_string(),
            expected_sha256,
            actual_sha256,
        })
    }
}

impl From<DomainError> for AppError {
    fn from(err: DomainError) -> Self {
        Self::from_api(ApiError::from(err))
    }
}

impl From<ApiError> for AppError {
    fn from(err: ApiError) -> Self {
        Self::from_api(err)
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(err: rusqlite::Error) -> Self {
        Self::internal(format!("database error: {err}"))
    }
}

impl From<serde_json::Error> for AppError {
    fn from(err: serde_json::Error) -> Self {
        Self::internal(format!("JSON serialization error: {err}"))
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let body = serde_json::to_vec(&self.error).unwrap_or_else(|_| {
            br#"{"code":"INTERNAL_ERROR","message":"failed to serialize error","retryable":false}"#
                .to_vec()
        });
        Response::builder()
            .status(self.status)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(body))
            .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
    }
}

/// A project row loaded during authorization checks.
#[derive(Debug, Clone)]
pub struct ProjectRow {
    pub id: String,
    pub owner_user_id: String,
    pub name: String,
    pub current_rev: u64,
    pub created_at: DateTime<Utc>,
}

/// Locks the shared SQLite connection, mapping poison errors to 500.
pub fn lock_db(state: &ServerState) -> Result<MutexGuard<'_, rusqlite::Connection>, AppError> {
    state
        .db
        .lock()
        .map_err(|_| AppError::internal("database mutex poisoned"))
}

/// Loads `project_id` and verifies it belongs to `user`.
///
/// Missing projects return `404 NOT_FOUND`; projects owned by another user
/// return `403 FORBIDDEN`.
pub fn require_project(
    state: &ServerState,
    user: &AuthUser,
    project_id: &str,
) -> Result<ProjectRow, AppError> {
    let conn = lock_db(state)?;
    let row: Option<(String, String, String, i64, String)> = conn
        .query_row(
            "SELECT id, owner_user_id, name, current_rev, created_at \
             FROM projects WHERE id = ?1",
            rusqlite::params![project_id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)?,
                    row.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?;
    let Some((id, owner_user_id, name, current_rev, created_at_raw)) = row else {
        return Err(AppError::not_found(format!(
            "project not found: {project_id}"
        )));
    };
    if owner_user_id != user.id {
        return Err(AppError::forbidden("not allowed to access this project"));
    }
    let created_at = db::parse_timestamp(&created_at_raw)
        .ok_or_else(|| AppError::internal("malformed project timestamp"))?;
    Ok(ProjectRow {
        id,
        owner_user_id,
        name,
        current_rev: current_rev.max(0) as u64,
        created_at,
    })
}

/// Parses a raw relative path (rejecting traversal/absolute paths).
pub fn validate_any_path(raw: &str) -> Result<RelPath, AppError> {
    RelPath::parse(raw).map_err(AppError::from)
}

/// Validates a path for read access: user paths and `.papyrion/config.json`
/// are allowed; every other `.papyrion/*` internal path is forbidden.
pub fn validate_readable_path(raw: &str) -> Result<RelPath, AppError> {
    let rel = validate_any_path(raw)?;
    if rel.is_internal_papyrion() && !rel.is_project_config() {
        return Err(AppError::forbidden(format!(
            "internal path is not accessible: {}",
            rel.as_str()
        )));
    }
    Ok(rel)
}

/// Validates a path for mutation: `.papyrion/config.json` and normal user
/// paths are allowed; every other `.papyrion/*` internal path is rejected.
pub fn validate_writable_path(raw: &str) -> Result<RelPath, AppError> {
    let rel = validate_any_path(raw)?;
    if rel.is_internal_papyrion() && !rel.is_project_config() {
        return Err(AppError::forbidden(format!(
            "internal path is not modifiable: {}",
            rel.as_str()
        )));
    }
    Ok(rel)
}

/// Parsed `If-Match` precondition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IfMatch {
    AnyExisting,
    Tags(Vec<String>),
}

/// Parses an `If-Match` header, stripping weak prefixes and quotes and
/// supporting `*` or a comma-separated list of entity tags.
pub fn parse_if_match_raw(raw: &str) -> Result<IfMatch, AppError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AppError::validation("empty If-Match header"));
    }
    if trimmed == "*" {
        return Ok(IfMatch::AnyExisting);
    }
    let mut tags = Vec::new();
    for part in trimmed.split(',') {
        let piece = part.trim();
        if piece.is_empty() {
            continue;
        }
        if piece == "*" {
            return Ok(IfMatch::AnyExisting);
        }
        let unweak = piece.strip_prefix("W/").unwrap_or(piece).trim();
        let unquoted = unweak
            .strip_prefix('"')
            .and_then(|inner| inner.strip_suffix('"'))
            .unwrap_or(unweak);
        if unquoted.is_empty() {
            return Err(AppError::validation("invalid If-Match header"));
        }
        tags.push(unquoted.to_string());
    }
    if tags.is_empty() {
        return Err(AppError::validation("invalid If-Match header"));
    }
    Ok(IfMatch::Tags(tags))
}

/// Parses the optional `If-Match` request header.
pub fn optional_if_match(headers: &axum::http::HeaderMap) -> Result<Option<IfMatch>, AppError> {
    match headers.get(header::IF_MATCH) {
        None => Ok(None),
        Some(value) => {
            let raw = value
                .to_str()
                .map_err(|_| AppError::validation("invalid If-Match header encoding"))?;
            parse_if_match_raw(raw).map(Some)
        }
    }
}

/// Checks `If-Match` against the current file state (`actual_sha256` is `None`
/// when the file does not exist). Returns `409 CONFLICT` on mismatch.
pub fn check_if_match(
    rel: &RelPath,
    actual_sha256: Option<&str>,
    if_match: Option<&IfMatch>,
) -> Result<(), AppError> {
    let Some(condition) = if_match else {
        return Ok(());
    };
    match condition {
        IfMatch::AnyExisting => {
            if actual_sha256.is_none() {
                return Err(AppError::conflict(
                    rel.as_str(),
                    "*".to_string(),
                    String::new(),
                ));
            }
            Ok(())
        }
        IfMatch::Tags(tags) => {
            let actual = actual_sha256.unwrap_or("");
            if tags.iter().any(|tag| tag == actual) {
                Ok(())
            } else {
                let expected = tags.first().cloned().unwrap_or_default();
                Err(AppError::conflict(
                    rel.as_str(),
                    expected,
                    actual.to_string(),
                ))
            }
        }
    }
}

/// Returns the SHA-256 of the file on disk (`None` if absent). Directories are
/// rejected with a validation error.
pub fn disk_file_sha(
    backend: &LocalStorageBackend,
    rel: &RelPath,
) -> Result<Option<String>, AppError> {
    let full = backend.resolve_safe_path(rel)?;
    if full.is_file() {
        Ok(Some(papyrion_storage::sha256_file(&full)?))
    } else if full.exists() {
        Err(AppError::validation(format!(
            "path is not a regular file: {}",
            rel.as_str()
        )))
    } else {
        Ok(None)
    }
}

/// Appends one `upsert` revision: increments `projects.current_rev`, upserts
/// `file_revisions`, and inserts a `change_log` row. Caller owns the SQLite
/// transaction.
pub fn record_upsert(
    conn: &rusqlite::Connection,
    project_id: &str,
    path: &str,
    sha256: &str,
    size_bytes: u64,
    updated_at: &str,
) -> Result<u64, AppError> {
    let current: Option<i64> = conn
        .query_row(
            "SELECT current_rev FROM projects WHERE id = ?1",
            rusqlite::params![project_id],
            |row| row.get(0),
        )
        .optional()?;
    let current =
        current.ok_or_else(|| AppError::not_found(format!("project not found: {project_id}")))?;
    let rev = current + 1;
    conn.execute(
        "UPDATE projects SET current_rev = ?1 WHERE id = ?2",
        rusqlite::params![rev, project_id],
    )?;
    conn.execute(
        "INSERT INTO file_revisions (project_id, path, sha256, size_bytes, rev, deleted, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6) \
         ON CONFLICT(project_id, path) DO UPDATE SET \
            sha256 = excluded.sha256, size_bytes = excluded.size_bytes, \
            rev = excluded.rev, deleted = 0, updated_at = excluded.updated_at",
        rusqlite::params![
            project_id,
            path,
            sha256,
            size_bytes as i64,
            rev,
            updated_at
        ],
    )?;
    conn.execute(
        "INSERT INTO change_log (project_id, rev, path, action, sha256, size_bytes, updated_at) \
         VALUES (?1, ?2, ?3, 'upsert', ?4, ?5, ?6)",
        rusqlite::params![project_id, rev, path, sha256, size_bytes as i64, updated_at],
    )?;
    Ok(rev as u64)
}

/// Appends one `delete` revision (tombstone) to `file_revisions` and
/// `change_log`. Caller owns the SQLite transaction.
pub fn record_delete(
    conn: &rusqlite::Connection,
    project_id: &str,
    path: &str,
    updated_at: &str,
) -> Result<u64, AppError> {
    let current: Option<i64> = conn
        .query_row(
            "SELECT current_rev FROM projects WHERE id = ?1",
            rusqlite::params![project_id],
            |row| row.get(0),
        )
        .optional()?;
    let current =
        current.ok_or_else(|| AppError::not_found(format!("project not found: {project_id}")))?;
    let rev = current + 1;
    conn.execute(
        "UPDATE projects SET current_rev = ?1 WHERE id = ?2",
        rusqlite::params![rev, project_id],
    )?;
    conn.execute(
        "INSERT INTO file_revisions (project_id, path, sha256, size_bytes, rev, deleted, updated_at) \
         VALUES (?1, ?2, NULL, 0, ?3, 1, ?4) \
         ON CONFLICT(project_id, path) DO UPDATE SET \
            sha256 = NULL, size_bytes = 0, rev = excluded.rev, \
            deleted = 1, updated_at = excluded.updated_at",
        rusqlite::params![project_id, path, rev, updated_at],
    )?;
    conn.execute(
        "INSERT INTO change_log (project_id, rev, path, action, sha256, size_bytes, updated_at) \
         VALUES (?1, ?2, ?3, 'delete', NULL, 0, ?4)",
        rusqlite::params![project_id, rev, path, updated_at],
    )?;
    Ok(rev as u64)
}

/// Reads the current `projects.current_rev`.
pub fn current_project_rev(conn: &rusqlite::Connection, project_id: &str) -> Result<u64, AppError> {
    let rev: Option<i64> = conn
        .query_row(
            "SELECT current_rev FROM projects WHERE id = ?1",
            rusqlite::params![project_id],
            |row| row.get(0),
        )
        .optional()?;
    Ok(rev.unwrap_or(0).max(0) as u64)
}

/// Extracts a JSON body or maps Axum's rejection to a `400 VALIDATION_ERROR`.
pub fn json_body<T: DeserializeOwned>(
    payload: Result<Json<T>, JsonRejection>,
) -> Result<T, AppError> {
    payload
        .map(|Json(value)| value)
        .map_err(|rejection| AppError::validation(format!("invalid JSON body: {rejection}")))
}

/// Extracts query parameters or maps Axum's rejection to a `400 VALIDATION_ERROR`.
pub fn query_params<T: DeserializeOwned>(
    payload: Result<Query<T>, QueryRejection>,
) -> Result<T, AppError> {
    payload
        .map(|Query(value)| value)
        .map_err(|rejection| AppError::validation(format!("invalid query parameters: {rejection}")))
}

/// Builds the complete `/api/v1` router around the shared [`ServerState`].
pub fn build_router(state: Arc<ServerState>) -> Router {
    Router::new()
        .route("/api/v1/health", get(health::health))
        .route("/api/v1/auth/register", post(auth::register))
        .route("/api/v1/auth/login", post(auth::login))
        .route("/api/v1/auth/logout", post(auth::logout))
        .route(
            "/api/v1/projects",
            get(projects::list_projects).post(projects::create_project),
        )
        .route("/api/v1/projects/{id}/tree", get(projects::get_tree))
        .route(
            "/api/v1/projects/{id}/search",
            get(projects::search_project),
        )
        .route(
            "/api/v1/projects/{id}/files/{*path}",
            get(files::get_file)
                .put(files::put_file)
                .delete(files::delete_file),
        )
        .route("/api/v1/projects/{id}/move", post(files::move_entry))
        .route(
            "/api/v1/projects/{id}/sync/manifest",
            get(sync::get_manifest),
        )
        .route("/api/v1/projects/{id}/sync/changes", get(sync::get_changes))
        .route("/api/v1/projects/{id}/sync/batch", post(sync::post_batch))
        .route("/api/v1/projects/{id}/uploads", post(uploads::init_upload))
        .route(
            "/api/v1/projects/{id}/uploads/{upload_id}",
            get(uploads::get_upload_status).put(uploads::put_chunk),
        )
        .route(
            "/api/v1/projects/{id}/uploads/{upload_id}/commit",
            post(uploads::commit_upload),
        )
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Type alias used by handlers that need `State`.
pub type AppState = State<Arc<ServerState>>;
