use papyrion_core::{ApiError, DocumentPayload, FrontmatterPatch, SaveDocumentResult};
use papyrion_storage::BoardPayload;
use tauri::State;

use crate::state::{to_ipc, DesktopState, PatchedFrontmatter};

#[tauri::command]
pub fn read_document(
    state: State<'_, DesktopState>,
    project_id: String,
    path: String,
) -> Result<DocumentPayload, ApiError> {
    to_ipc(state.read_document(&project_id, &path))
}

#[tauri::command]
pub fn write_document(
    state: State<'_, DesktopState>,
    project_id: String,
    path: String,
    content: String,
    expected_sha256: Option<String>,
) -> Result<SaveDocumentResult, ApiError> {
    to_ipc(state.write_document(&project_id, &path, &content, expected_sha256.as_deref()))
}

#[tauri::command]
pub fn patch_document_frontmatter(
    state: State<'_, DesktopState>,
    raw_content: String,
    patch: FrontmatterPatch,
) -> Result<PatchedFrontmatter, ApiError> {
    to_ipc(state.patch_document_frontmatter(&raw_content, &patch))
}

#[tauri::command]
pub fn read_board(
    state: State<'_, DesktopState>,
    project_id: String,
    path: String,
) -> Result<BoardPayload, ApiError> {
    to_ipc(state.read_board(&project_id, &path))
}

#[tauri::command]
pub fn write_board(
    state: State<'_, DesktopState>,
    project_id: String,
    path: String,
    json_content: String,
    expected_sha256: Option<String>,
) -> Result<SaveDocumentResult, ApiError> {
    to_ipc(state.write_board(
        &project_id,
        &path,
        &json_content,
        expected_sha256.as_deref(),
    ))
}
