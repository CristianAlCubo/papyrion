use papyrion_core::{ApiError, DocumentPayload, FileNode, ProjectSummary};
use papyrion_storage::CreatedBoard;
use tauri::State;

use crate::state::{to_ipc, DesktopState, RenameOrMoveResult};

#[tauri::command]
pub fn list_projects(state: State<'_, DesktopState>) -> Result<Vec<ProjectSummary>, ApiError> {
    to_ipc(state.list_projects())
}

#[tauri::command]
pub fn create_local_project(
    state: State<'_, DesktopState>,
    name: String,
    root_path: String,
) -> Result<ProjectSummary, ApiError> {
    to_ipc(state.create_local_project(&name, &root_path))
}

#[tauri::command]
pub fn open_local_project(
    state: State<'_, DesktopState>,
    root_path: String,
) -> Result<ProjectSummary, ApiError> {
    to_ipc(state.open_local_project(&root_path))
}

#[tauri::command]
pub fn remove_project_from_registry(
    state: State<'_, DesktopState>,
    project_id: String,
) -> Result<(), ApiError> {
    to_ipc(state.remove_project_from_registry(&project_id))
}

#[tauri::command]
pub fn list_project_tree(
    state: State<'_, DesktopState>,
    project_id: String,
) -> Result<Vec<FileNode>, ApiError> {
    to_ipc(state.list_project_tree(&project_id))
}

#[tauri::command]
pub fn create_folder(
    state: State<'_, DesktopState>,
    project_id: String,
    path: String,
) -> Result<FileNode, ApiError> {
    to_ipc(state.create_folder(&project_id, &path))
}

#[tauri::command]
pub fn create_document(
    state: State<'_, DesktopState>,
    project_id: String,
    path: String,
    title: Option<String>,
) -> Result<DocumentPayload, ApiError> {
    to_ipc(state.create_document(&project_id, &path, title.as_deref()))
}

#[tauri::command]
pub fn create_note(
    state: State<'_, DesktopState>,
    project_id: String,
    folder: String,
    title: String,
) -> Result<DocumentPayload, ApiError> {
    to_ipc(state.create_note(&project_id, &folder, &title))
}

#[tauri::command]
pub fn create_board(
    state: State<'_, DesktopState>,
    project_id: String,
    path: String,
) -> Result<CreatedBoard, ApiError> {
    to_ipc(state.create_board(&project_id, &path))
}

#[tauri::command]
pub fn rename_or_move_entry(
    state: State<'_, DesktopState>,
    project_id: String,
    from_path: String,
    to_path: String,
    update_references: bool,
) -> Result<RenameOrMoveResult, ApiError> {
    to_ipc(state.rename_or_move_entry(&project_id, &from_path, &to_path, update_references))
}

#[tauri::command]
pub fn delete_entry(
    state: State<'_, DesktopState>,
    project_id: String,
    path: String,
) -> Result<(), ApiError> {
    to_ipc(state.delete_entry(&project_id, &path))
}
