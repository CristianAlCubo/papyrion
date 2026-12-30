use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use chrono::Utc;
use papyrion_core::{
    ApiError, DomainError, ErrorCode, ProjectMode, ProjectSummary, SyncRunSummary, SyncStateStatus,
    SyncStatusPayload,
};
use papyrion_storage::LocalStorageBackend;
use papyrion_sync::{SyncConfig, SyncEngine, SyncResolutionStrategy};
use tauri::{AppHandle, Emitter, State};

use crate::credentials::normalize_server_url;
use crate::state::DesktopState;

pub const SYNC_CONFLICTS_EVENT: &str = "papyrion://sync-conflicts-changed";

fn validation_error(message: impl Into<String>) -> ApiError {
    ApiError::new(ErrorCode::ValidationError, message.into(), false)
}

fn local_only_status(project_id: &str) -> SyncStatusPayload {
    SyncStatusPayload {
        project_id: project_id.to_string(),
        status: SyncStateStatus::LocalOnly,
        last_synced_at: None,
        last_synced_rev: None,
        conflict_count: 0,
        conflicts: Vec::new(),
        pending_uploads: 0,
        message: None,
    }
}

fn remote_target(summary: &ProjectSummary) -> Result<(String, String), ApiError> {
    let remote_url = summary.remote_url.clone().ok_or_else(|| {
        ApiError::new(
            ErrorCode::SyncError,
            "remote project is missing its server URL".to_string(),
            false,
        )
    })?;
    let remote_project_id = summary.remote_project_id.clone().ok_or_else(|| {
        ApiError::new(
            ErrorCode::SyncError,
            "remote project is missing its remote project id".to_string(),
            false,
        )
    })?;
    Ok((remote_url, remote_project_id))
}

fn require_token(
    state: &DesktopState,
    remote_url: &str,
    remote_project_id: &str,
) -> Result<String, ApiError> {
    state
        .load_credential_token(remote_url, remote_project_id)
        .map_err(ApiError::from)?
        .filter(|token| !token.trim().is_empty())
        .ok_or_else(|| {
            ApiError::new(
                ErrorCode::Unauthorized,
                "No stored credentials for this remote project. Connect or reconnect to sign in."
                    .to_string(),
                false,
            )
        })
}

fn sync_engine_for(
    summary: &ProjectSummary,
    token: String,
) -> Result<(SyncEngine, String), ApiError> {
    let (remote_url, remote_project_id) = remote_target(summary)?;
    let root = PathBuf::from(&summary.root_path);
    let engine = SyncEngine::new(
        &root,
        &summary.id,
        SyncConfig {
            server_url: remote_url.clone(),
            token,
            remote_project_id: remote_project_id.clone(),
        },
    )
    .map_err(ApiError::from)?;
    Ok((engine, remote_url))
}

/// Connects (or reconnects) a remote Papyrion server project into a local
/// working-copy folder, runs an initial sync, stores the auth token securely
/// in the app config directory, and registers the project.
#[tauri::command]
pub async fn connect_remote_project(
    state: State<'_, DesktopState>,
    server_url: String,
    token: String,
    remote_project_id: String,
    local_cache_path: String,
) -> Result<ProjectSummary, ApiError> {
    let server_url = normalize_server_url(&server_url);
    let token = token.trim().to_string();
    let remote_project_id = remote_project_id.trim().to_string();
    let local_cache_path = local_cache_path.trim().to_string();

    if server_url.is_empty() {
        return Err(validation_error("serverUrl must not be empty"));
    }
    if !(server_url.starts_with("http://") || server_url.starts_with("https://")) {
        return Err(validation_error(
            "serverUrl must start with http:// or https://",
        ));
    }
    if token.is_empty() {
        return Err(validation_error("token must not be empty"));
    }
    if remote_project_id.is_empty() {
        return Err(validation_error("remoteProjectId must not be empty"));
    }
    if local_cache_path.is_empty() {
        return Err(validation_error("localCachePath must not be empty"));
    }

    let root = PathBuf::from(&local_cache_path);
    fs::create_dir_all(&root).map_err(|err| {
        ApiError::from(DomainError::io(
            format!("create local cache dir {}", root.display()),
            err,
        ))
    })?;

    // The engine canonicalizes its root, so the directory must exist first.
    let preliminary = SyncEngine::new(
        &root,
        &remote_project_id,
        SyncConfig {
            server_url: server_url.clone(),
            token: token.clone(),
            remote_project_id: remote_project_id.clone(),
        },
    )
    .map_err(ApiError::from)?;
    preliminary
        .initialize_working_copy()
        .await
        .map_err(ApiError::from)?;

    let backend = Arc::new(LocalStorageBackend::open_project(&root).map_err(ApiError::from)?);
    let cfg = backend.config().clone();
    let project_id = cfg.id.clone();

    let engine = SyncEngine::new(
        &root,
        &project_id,
        SyncConfig {
            server_url: server_url.clone(),
            token: token.clone(),
            remote_project_id: remote_project_id.clone(),
        },
    )
    .map_err(ApiError::from)?;
    // Offline initial sync returns Ok(summary with status Offline); still
    // register the project so offline editing works. Domain/auth errors
    // propagate explicitly.
    let _initial = engine.sync_once().await.map_err(ApiError::from)?;

    state
        .save_credential_token(&server_url, &remote_project_id, &token)
        .map_err(ApiError::from)?;

    let summary = ProjectSummary {
        id: project_id,
        name: cfg.name,
        mode: ProjectMode::Remote,
        root_path: backend.root().to_string_lossy().to_string(),
        remote_url: Some(server_url),
        remote_project_id: Some(remote_project_id),
        last_opened_at: Some(Utc::now()),
        created_at: cfg.created_at,
    };
    let registered = state
        .upsert_project_summary(summary)
        .map_err(ApiError::from)?;
    state.register_backend(backend).map_err(ApiError::from)?;
    Ok(registered)
}

/// Runs a manual sync cycle for the given project. Local-only projects return
/// a benign `local_only` summary.
#[tauri::command]
pub async fn sync_project_now(
    app: AppHandle,
    state: State<'_, DesktopState>,
    project_id: String,
) -> Result<SyncRunSummary, ApiError> {
    let summary = state.project_summary(&project_id).map_err(ApiError::from)?;
    if summary.mode != ProjectMode::Remote {
        return Ok(SyncRunSummary {
            status: SyncStateStatus::LocalOnly,
            pulled: 0,
            pushed: 0,
            deleted_local: 0,
            deleted_remote: 0,
            conflicts: 0,
            bytes_transferred: 0,
            last_synced_rev: 0,
            completed_at: Utc::now(),
            message: Some("Local projects do not synchronize".to_string()),
        });
    }

    let (remote_url, remote_project_id) = remote_target(&summary)?;
    let token = require_token(&state, &remote_url, &remote_project_id)?;
    let (engine, _) = sync_engine_for(&summary, token)?;

    let conflicts_before = engine
        .load_status()
        .map(|status| status.conflict_count)
        .unwrap_or(0);
    let run_summary = engine.sync_once().await.map_err(ApiError::from)?;
    let conflicts_after = engine
        .load_status()
        .map(|status| status.conflict_count)
        .unwrap_or(run_summary.conflicts);
    if conflicts_after != conflicts_before || run_summary.status == SyncStateStatus::Conflicts {
        let _ = app.emit(SYNC_CONFLICTS_EVENT, &project_id);
    }
    Ok(run_summary)
}

/// Returns the locally persisted sync status for a project (never performs
/// network I/O).
#[tauri::command]
pub fn get_sync_status(
    state: State<'_, DesktopState>,
    project_id: String,
) -> Result<SyncStatusPayload, ApiError> {
    let summary = state.project_summary(&project_id).map_err(ApiError::from)?;
    if summary.mode != ProjectMode::Remote {
        return Ok(local_only_status(&summary.id));
    }

    let (remote_url, remote_project_id) = remote_target(&summary)?;
    let token = state
        .load_credential_token(&remote_url, &remote_project_id)
        .map_err(ApiError::from)?
        .unwrap_or_default();
    let (engine, _) = sync_engine_for(&summary, token)?;
    engine.load_status().map_err(ApiError::from)
}

/// Resolves a recorded sync conflict non-destructively.
#[tauri::command]
pub async fn resolve_sync_conflict(
    state: State<'_, DesktopState>,
    project_id: String,
    conflict_id: String,
    strategy: SyncResolutionStrategy,
    merged_content: Option<String>,
) -> Result<(), ApiError> {
    if conflict_id.trim().is_empty() {
        return Err(validation_error("conflictId must not be empty"));
    }
    if strategy == SyncResolutionStrategy::Manual && merged_content.is_none() {
        return Err(validation_error(
            "mergedContent is required for manual conflict resolution",
        ));
    }

    let summary = state.project_summary(&project_id).map_err(ApiError::from)?;
    if summary.mode != ProjectMode::Remote {
        return Err(validation_error(
            "sync conflicts can only be resolved for remote projects",
        ));
    }
    let (remote_url, remote_project_id) = remote_target(&summary)?;
    let token = require_token(&state, &remote_url, &remote_project_id)?;
    let (engine, _) = sync_engine_for(&summary, token)?;
    engine
        .resolve_conflict(&conflict_id, strategy, merged_content.as_deref())
        .await
        .map_err(ApiError::from)?;
    Ok(())
}
