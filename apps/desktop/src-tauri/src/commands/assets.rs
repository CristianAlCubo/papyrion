use base64::Engine as _;
use papyrion_core::{ApiError, ErrorCode};
use papyrion_storage::AssetImportResult;
use tauri::State;

use crate::state::{to_ipc, DesktopState};

/// Imports a local asset either from an existing path on disk or from inline
/// base64 bytes (drag/drop & clipboard paste) into `Assets/…`.
#[tauri::command]
pub fn import_asset(
    state: State<'_, DesktopState>,
    project_id: String,
    source_file_path: Option<String>,
    file_name: String,
    bytes_base64: Option<String>,
    target_doc_path: String,
) -> Result<AssetImportResult, ApiError> {
    let source = source_file_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let inline = bytes_base64.as_deref().filter(|s| !s.trim().is_empty());

    match (source, inline) {
        (None, None) => Err(ApiError::new(
            ErrorCode::ValidationError,
            "import_asset requires either sourceFilePath or bytesBase64".to_string(),
            false,
        )),
        (Some(_), Some(_)) => Err(ApiError::new(
            ErrorCode::ValidationError,
            "import_asset accepts only one of sourceFilePath or bytesBase64".to_string(),
            false,
        )),
        (Some(path), None) => {
            to_ipc(state.import_asset_from_file(&project_id, &target_doc_path, path))
        }
        (None, Some(encoded)) => {
            let bytes = base64::engine::general_purpose::STANDARD
                .decode(encoded.trim())
                .map_err(|e| {
                    ApiError::new(
                        ErrorCode::ValidationError,
                        format!("invalid base64 asset payload: {e}"),
                        false,
                    )
                })?;
            let name = if file_name.trim().is_empty() {
                "asset"
            } else {
                file_name.as_str()
            };
            to_ipc(state.import_asset_bytes(&project_id, &target_doc_path, name, &bytes))
        }
    }
}
