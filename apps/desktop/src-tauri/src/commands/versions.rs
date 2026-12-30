use papyrion_core::{ApiError, DocumentPayload, VersionSnapshot};
use tauri::State;

use crate::state::{to_ipc, DesktopState};

/// Local DTO matching the contract `{ snapshot, content }`.
pub mod papyrion_api_types {
    use papyrion_core::VersionSnapshot;
    use serde::{Deserialize, Serialize};

    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct VersionContent {
        pub snapshot: VersionSnapshot,
        pub content: String,
    }
}

#[tauri::command]
pub fn list_versions(
    state: State<'_, DesktopState>,
    project_id: String,
    doc_path: String,
) -> Result<Vec<VersionSnapshot>, ApiError> {
    to_ipc(state.list_versions(&project_id, &doc_path))
}

#[tauri::command]
pub fn read_version_content(
    state: State<'_, DesktopState>,
    project_id: String,
    doc_path: String,
    snapshot_id: String,
) -> Result<papyrion_api_types::VersionContent, ApiError> {
    let (snapshot, content) =
        to_ipc(state.read_version_content(&project_id, &doc_path, &snapshot_id))?;
    Ok(papyrion_api_types::VersionContent { snapshot, content })
}

#[tauri::command]
pub fn create_checkpoint(
    state: State<'_, DesktopState>,
    project_id: String,
    doc_path: String,
    label: Option<String>,
) -> Result<VersionSnapshot, ApiError> {
    to_ipc(state.create_checkpoint(&project_id, &doc_path, label.as_deref()))
}

#[tauri::command]
pub fn restore_version(
    state: State<'_, DesktopState>,
    project_id: String,
    doc_path: String,
    snapshot_id: String,
) -> Result<DocumentPayload, ApiError> {
    to_ipc(state.restore_version(&project_id, &doc_path, &snapshot_id))
}
