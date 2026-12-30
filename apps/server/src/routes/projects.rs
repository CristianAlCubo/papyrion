//! Project management, tree listing, and server-side search.

use std::fs;
use std::sync::Arc;

use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{Json, Path, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use chrono::Utc;
use papyrion_api::{CreateRemoteProjectRequest, ProjectTreeResponse, RemoteProjectInfo};
use papyrion_core::{SearchHit, SearchQuery};
use papyrion_storage::{atomic_write_bytes, LocalStorageBackend};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;

use crate::auth::AuthUser;
use crate::db;
use crate::routes::{json_body, lock_db, query_params, require_project, AppError};
use crate::state::ServerState;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchParams {
    pub q: String,
    #[serde(default)]
    pub limit: Option<usize>,
}

fn slugify_base(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str("project");
    }
    out.truncate(40);
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str("project");
    }
    out
}

fn short_project_suffix(project_id: &str) -> String {
    let compact: String = project_id
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let mut suffix: Vec<char> = compact.chars().rev().take(10).collect();
    suffix.reverse();
    suffix.into_iter().collect()
}

fn unique_slug(conn: &Connection, name: &str, project_id: &str) -> Result<String, AppError> {
    let base = slugify_base(name);
    let suffix = short_project_suffix(project_id);
    let mut candidate = format!("{base}-{suffix}");
    for attempt in 0..8 {
        let exists: Option<i64> = conn
            .query_row(
                "SELECT 1 FROM projects WHERE slug = ?1",
                params![candidate],
                |row| row.get(0),
            )
            .optional()?;
        if exists.is_none() {
            return Ok(candidate);
        }
        candidate = format!("{base}-{suffix}-{attempt}");
    }
    Ok(format!("{base}-{suffix}-{}", papyrion_core::new_id()))
}

/// `GET /api/v1/projects` — lists projects owned by the caller.
pub async fn list_projects(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
) -> Result<Json<Vec<RemoteProjectInfo>>, AppError> {
    let conn = lock_db(&state)?;
    let mut stmt = conn.prepare(
        "SELECT p.id, p.name, p.owner_user_id, p.current_rev, p.created_at, \
            (SELECT MAX(c.updated_at) FROM change_log c WHERE c.project_id = p.id) AS updated_at \
         FROM projects p WHERE p.owner_user_id = ?1 ORDER BY p.created_at ASC",
    )?;
    let rows = stmt.query_map(params![user.id], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, i64>(3)?,
            row.get::<_, String>(4)?,
            row.get::<_, Option<String>>(5)?,
        ))
    })?;
    let mut out = Vec::new();
    for row in rows {
        let (id, name, owner_user_id, current_rev, created_raw, updated_raw) = row?;
        let created_at = db::parse_timestamp(&created_raw)
            .ok_or_else(|| AppError::internal("malformed project timestamp"))?;
        let updated_at = updated_raw.and_then(|raw| db::parse_timestamp(&raw));
        out.push(RemoteProjectInfo {
            id,
            name,
            owner_user_id,
            current_rev: current_rev.max(0) as u64,
            created_at,
            updated_at,
        });
    }
    Ok(Json(out))
}

/// `POST /api/v1/projects` — creates a portable project on disk and registers it.
pub async fn create_project(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    payload: Result<Json<CreateRemoteProjectRequest>, JsonRejection>,
) -> Result<impl IntoResponse, AppError> {
    let req = json_body(payload)?;
    let name = req.name.trim().to_string();
    if name.is_empty() {
        return Err(AppError::validation("project name must not be empty"));
    }
    if name.chars().count() > 200 {
        return Err(AppError::validation(
            "project name must be at most 200 characters",
        ));
    }

    let project_id = papyrion_core::new_id();
    let dir = state.projects_root().join(&project_id);

    // `LocalStorageBackend::create_project` generates its own config id; rewrite
    // the config so the on-disk project id matches the server project id, then
    // reopen the backend to ensure the index is bound to the final id.
    let mut config = {
        let backend = LocalStorageBackend::create_project(&dir, &name)?;
        backend.config().clone()
    };
    config.id = project_id.clone();
    let cfg_path = dir.join(".papyrion").join("config.json");
    let cfg_bytes = serde_json::to_vec_pretty(&config)
        .map_err(|err| AppError::internal(format!("serialize config: {err}")))?;
    if let Err(err) = atomic_write_bytes(&cfg_path, &cfg_bytes) {
        let _ = fs::remove_dir_all(&dir);
        return Err(AppError::from(err));
    }
    let backend = match LocalStorageBackend::open_project(&dir) {
        Ok(backend) => backend,
        Err(err) => {
            let _ = fs::remove_dir_all(&dir);
            return Err(AppError::from(err));
        }
    };
    if backend.config().id != project_id {
        let _ = fs::remove_dir_all(&dir);
        return Err(AppError::internal(
            "project id mismatch after initialization",
        ));
    }

    let now = Utc::now();
    let now_str = db::format_timestamp(now);
    let insert_result: Result<(), AppError> = (|| {
        let conn = lock_db(&state)?;
        let slug = unique_slug(&conn, &name, &project_id)?;
        conn.execute(
            "INSERT INTO projects (id, owner_user_id, name, slug, current_rev, created_at) \
             VALUES (?1, ?2, ?3, ?4, 0, ?5)",
            params![project_id, user.id, name, slug, now_str],
        )?;
        Ok(())
    })();
    if let Err(err) = insert_result {
        let _ = fs::remove_dir_all(&dir);
        return Err(err);
    }

    state.register_backend(&project_id, Arc::new(backend));

    Ok((
        StatusCode::CREATED,
        Json(RemoteProjectInfo {
            id: project_id,
            name,
            owner_user_id: user.id,
            current_rev: 0,
            created_at: now,
            updated_at: None,
        }),
    ))
}

/// `GET /api/v1/projects/:id/tree`
pub async fn get_tree(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path(project_id): Path<String>,
) -> Result<Json<ProjectTreeResponse>, AppError> {
    require_project(&state, &user, &project_id)?;
    let backend = state.backend_for(&project_id)?;
    let tree = backend.list_tree()?;
    Ok(Json(tree))
}

/// `GET /api/v1/projects/:id/search?q=...&limit=...`
pub async fn search_project(
    State(state): State<Arc<ServerState>>,
    user: AuthUser,
    Path(project_id): Path<String>,
    params: Result<axum::extract::Query<SearchParams>, QueryRejection>,
) -> Result<Json<Vec<SearchHit>>, AppError> {
    require_project(&state, &user, &project_id)?;
    let params = query_params(params)?;
    let text = params.q.trim().to_string();
    if text.is_empty() {
        return Ok(Json(Vec::new()));
    }
    let limit = params.limit.unwrap_or(50).clamp(1, 500);
    let backend = state.backend_for(&project_id)?;
    let hits = backend.search(&SearchQuery {
        text,
        filter: None,
        limit: Some(limit),
    })?;
    Ok(Json(hits))
}
