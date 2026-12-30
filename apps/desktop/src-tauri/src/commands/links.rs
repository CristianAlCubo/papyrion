use papyrion_core::{ApiError, BrokenLinkEntry};
use papyrion_storage::{DocumentLinksResult, NoteCompletion};
use tauri::State;

use crate::state::{to_ipc, DesktopState};

pub mod links_api_types {
    use papyrion_core::InternalLinkRef;
    use serde::{Deserialize, Serialize};

    /// Mirrors the `DocumentLinksResult` storage DTO for IPC responses.
    #[derive(Debug, Clone, Serialize, Deserialize)]
    #[serde(rename_all = "camelCase")]
    pub struct DocumentLinksPayload {
        pub outgoing: Vec<InternalLinkRef>,
        pub backlinks: Vec<papyrion_core::BacklinkEntry>,
    }
}

#[tauri::command]
pub fn get_document_links(
    state: State<'_, DesktopState>,
    project_id: String,
    doc_path: String,
) -> Result<DocumentLinksResult, ApiError> {
    to_ipc(state.get_document_links(&project_id, &doc_path))
}

#[tauri::command]
pub fn list_broken_links(
    state: State<'_, DesktopState>,
    project_id: String,
) -> Result<Vec<BrokenLinkEntry>, ApiError> {
    to_ipc(state.list_broken_links(&project_id))
}

#[tauri::command]
pub fn list_note_completions(
    state: State<'_, DesktopState>,
    project_id: String,
    query: String,
) -> Result<Vec<NoteCompletion>, ApiError> {
    to_ipc(state.list_note_completions(&project_id, &query))
}
