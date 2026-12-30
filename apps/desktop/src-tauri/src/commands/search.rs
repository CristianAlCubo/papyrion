use papyrion_core::{ApiError, SearchHit, SearchQuery};
use papyrion_storage::{MetadataFacets, RebuildIndexResult};
use tauri::State;

use crate::state::{to_ipc, DesktopState};

#[tauri::command]
pub fn list_metadata_facets(
    state: State<'_, DesktopState>,
    project_id: String,
) -> Result<MetadataFacets, ApiError> {
    to_ipc(state.list_metadata_facets(&project_id))
}

#[tauri::command]
pub fn search_documents(
    state: State<'_, DesktopState>,
    query: SearchQuery,
) -> Result<Vec<SearchHit>, ApiError> {
    to_ipc(state.search_documents(&query))
}

#[tauri::command]
pub fn rebuild_project_index(
    state: State<'_, DesktopState>,
    project_id: String,
) -> Result<RebuildIndexResult, ApiError> {
    to_ipc(state.rebuild_project_index(&project_id))
}
