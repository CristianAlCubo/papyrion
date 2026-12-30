//! Sync endpoints: manifest, incremental changes, and batch push.

use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Json, Path, Query, State};
use base64::Engine;
use papyrion_api::{
    BatchPushApplied, BatchPushChange, BatchPushConflict, BatchPushRequest, BatchPushResponse,
    ChangeAction, ChangeLogEntry, ChangesResponse, ServerManifestResponse,
};
use papyrion_core::{FileManifestEntry, RelPath};
use rusqlite::params;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::auth::AuthUser;
use crate::db;
use crate::routes::{
    current_project_rev, disk_file_sha, json_body, lock_db, query_params, record_delete,
    record_upsert, require_project, validate_writable_path, AppError,
};
use crate::state::ServerState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangesParams {
    #[serde(default)]
    pub since_rev: Option<u64>,
}

/// `GET /api/v1/projects/:id/sync/manifest`
pub async fn get_manifest(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path(project_id): Path<String>,
) -> Result<Json<ServerManifestResponse>, AppError> {
    require_project(&state, &user, &project_id)?;
    let conn = lock_db(&state)?;
    let server_rev = current_project_rev(&conn, &project_id)?;
    let mut stmt = conn.prepare(
        "SELECT path, sha256, size_bytes, rev, updated_at FROM file_revisions \
         WHERE project_id = ?1 AND deleted = 0 AND sha256 IS NOT NULL ORDER BY path ASC",
    )?;
    let rows = stmt.query_map(params![project_id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?,
            row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
        ))
    })?;
    let mut files = Vec::new();
    for row in rows {
        let (path, sha_opt, size_bytes, rev, updated_raw) = row?;
        let Some(sha256) = sha_opt else {
            continue;
        };
        files.push(FileManifestEntry {
            path,
            sha256,
            size_bytes: size_bytes.max(0) as u64,
            rev: rev.max(0) as u64,
            updated_at: db::parse_timestamp(&updated_raw),
        });
    }
    Ok(Json(ServerManifestResponse { server_rev, files }))
}

/// `GET /api/v1/projects/:id/sync/changes?sinceRev=N`
pub async fn get_changes(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path(project_id): Path<String>,
    params: Result<Query<ChangesParams>, QueryRejection>,
) -> Result<Json<ChangesResponse>, AppError> {
    require_project(&state, &user, &project_id)?;
    let params = query_params(params)?;
    let since_rev = params.since_rev.unwrap_or(0);
    let conn = lock_db(&state)?;
    let server_rev = current_project_rev(&conn, &project_id)?;
    let mut stmt = conn.prepare(
        "SELECT rev, path, action, sha256, size_bytes, updated_at FROM change_log \
         WHERE project_id = ?1 AND rev > ?2 ORDER BY rev ASC",
    )?;
    let rows = stmt.query_map(params![project_id, since_rev as i64], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Option<String>>(3)?,
            row.get::<_, i64>(4)?,
            row.get::<_, String>(5)?,
        ))
    })?;
    let mut changes = Vec::new();
    for row in rows {
        let (rev, path, action_raw, sha256, size_bytes, updated_raw) = row?;
        let action = ChangeAction::parse(&action_raw).ok_or_else(|| {
            AppError::internal(format!("invalid change action in DB: {action_raw}"))
        })?;
        let updated_at = db::parse_timestamp(&updated_raw)
            .ok_or_else(|| AppError::internal("malformed change timestamp in DB"))?;
        changes.push(ChangeLogEntry {
            rev: rev.max(0) as u64,
            path,
            action,
            sha256,
            size_bytes: size_bytes.max(0) as u64,
            updated_at,
        });
    }
    Ok(Json(ChangesResponse {
        server_rev,
        changes,
    }))
}

enum PreparedChange {
    Upsert { rel: RelPath, bytes: Vec<u8> },
    Delete { rel: RelPath },
}

/// `POST /api/v1/projects/:id/sync/batch` — applies a batch of small-file
/// upserts/deletes with all-or-nothing conflict pre-checking.
pub async fn post_batch(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path(project_id): Path<String>,
    payload: Result<Json<BatchPushRequest>, JsonRejection>,
) -> Result<Json<BatchPushResponse>, AppError> {
    let req = json_body(payload)?;
    require_project(&state, &user, &project_id)?;
    let backend = state.backend_for(&project_id)?;

    let lock = state.project_lock(&project_id);
    let _guard = lock.write().await;

    // Phase 1: validate all paths/payloads and collect any optimistic-lock
    // conflicts without touching disk.
    let mut prepared: Vec<PreparedChange> = Vec::new();
    let mut conflicts: Vec<BatchPushConflict> = Vec::new();
    for change in &req.changes {
        let BatchPushChange {
            path,
            action,
            content_base64,
            expected_base_sha256,
        } = change;
        let rel = validate_writable_path(path)?;
        match action {
            ChangeAction::Upsert => {
                let encoded = content_base64.as_deref().ok_or_else(|| {
                    AppError::validation(format!(
                        "missing contentBase64 for upsert of {}",
                        rel.as_str()
                    ))
                })?;
                let bytes = base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .map_err(|err| {
                        AppError::validation(format!(
                            "invalid base64 content for {}: {err}",
                            rel.as_str()
                        ))
                    })?;
                let current = disk_file_sha(&backend, &rel)?;
                if let Some(expected) = expected_base_sha256 {
                    let actual = current.as_deref().unwrap_or("");
                    if expected != actual {
                        conflicts.push(BatchPushConflict {
                            path: rel.as_str().to_string(),
                            expected_sha256: expected.clone(),
                            actual_sha256: actual.to_string(),
                        });
                    }
                }
                prepared.push(PreparedChange::Upsert { rel, bytes });
            }
            ChangeAction::Delete => {
                let current = disk_file_sha(&backend, &rel)?;
                if let Some(expected) = expected_base_sha256 {
                    let actual = current.as_deref().unwrap_or("");
                    if expected != actual {
                        conflicts.push(BatchPushConflict {
                            path: rel.as_str().to_string(),
                            expected_sha256: expected.clone(),
                            actual_sha256: actual.to_string(),
                        });
                    }
                }
                // Deletes of already-missing files are idempotent no-ops.
                if current.is_some() {
                    prepared.push(PreparedChange::Delete { rel });
                }
            }
        }
    }

    if !conflicts.is_empty() {
        let conflicts_value =
            serde_json::to_value(&conflicts).unwrap_or_else(|_| Value::Array(Vec::new()));
        let mut details = Map::new();
        details.insert("conflicts".to_string(), conflicts_value);
        return Err(AppError::from(papyrion_api::conflict_with_details(
            "batch contains conflicting changes",
            details,
        )));
    }

    // Phase 2: apply each change (project write lock is held throughout).
    let mut applied: Vec<BatchPushApplied> = Vec::new();
    for change in prepared {
        match change {
            PreparedChange::Upsert { rel, bytes } => {
                let (sha256, size_bytes) = if rel.is_markdown() {
                    let content = std::str::from_utf8(&bytes).map_err(|err| {
                        AppError::validation(format!(
                            "markdown file {} must be valid UTF-8: {err}",
                            rel.as_str()
                        ))
                    })?;
                    let saved = backend.write_document(&rel, content, None)?;
                    (saved.sha256, saved.size_bytes)
                } else {
                    let sha = backend.write_binary(&rel, &bytes, None)?;
                    (sha, bytes.len() as u64)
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
                applied.push(BatchPushApplied {
                    path: rel.as_str().to_string(),
                    action: ChangeAction::Upsert,
                    sha256: Some(sha256),
                    size_bytes,
                    rev,
                });
            }
            PreparedChange::Delete { rel } => {
                backend.delete_entry(rel.as_str())?;
                let now_str = db::now_string();
                let rev = {
                    let mut conn = lock_db(&state)?;
                    let tx = conn.transaction()?;
                    let rev = record_delete(&tx, &project_id, rel.as_str(), &now_str)?;
                    tx.commit()?;
                    rev
                };
                applied.push(BatchPushApplied {
                    path: rel.as_str().to_string(),
                    action: ChangeAction::Delete,
                    sha256: None,
                    size_bytes: 0,
                    rev,
                });
            }
        }
    }

    let server_rev = {
        let conn = lock_db(&state)?;
        current_project_rev(&conn, &project_id)?
    };

    Ok(Json(BatchPushResponse {
        server_rev,
        applied,
        conflicts: Vec::new(),
    }))
}
