use papyrion_core::{ApiError, RecoveryEntry, RecoveryResolution};
use tauri::State;

use crate::state::{to_ipc, DesktopState, ResolveRecoveryResult};

#[tauri::command]
pub fn write_recovery_journal(
    state: State<'_, DesktopState>,
    project_id: String,
    doc_path: String,
    content: String,
    base_sha256: Option<String>,
) -> Result<(), ApiError> {
    to_ipc(state.write_recovery_journal(&project_id, &doc_path, &content, base_sha256.as_deref()))
}

#[tauri::command]
pub fn clear_recovery_journal(
    state: State<'_, DesktopState>,
    project_id: String,
    doc_path: String,
) -> Result<(), ApiError> {
    to_ipc(state.clear_recovery_journal(&project_id, &doc_path))
}

#[tauri::command]
pub fn scan_recovery_entries(
    state: State<'_, DesktopState>,
    project_id: String,
) -> Result<Vec<RecoveryEntry>, ApiError> {
    to_ipc(state.scan_recovery_entries(&project_id))
}

#[tauri::command]
pub fn resolve_recovery(
    state: State<'_, DesktopState>,
    project_id: String,
    entry_id: String,
    resolution: RecoveryResolution,
) -> Result<ResolveRecoveryResult, ApiError> {
    to_ipc(state.resolve_recovery(&project_id, &entry_id, resolution))
}
