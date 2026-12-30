use std::path::PathBuf;

use papyrion_core::{ApiError, ErrorCode, ExportFormat, ExportRequest, ExportResult};
use papyrion_export::ChromiumPdfEngine;
use tauri::State;

use crate::state::DesktopState;

/// Exports Markdown, HTML, PDF or a complete Project ZIP for the active
/// project, honoring an optional user-configured Chromium executable override
/// for PDF rendering.
#[tauri::command]
pub async fn export_artifact(
    state: State<'_, DesktopState>,
    request: ExportRequest,
) -> Result<ExportResult, ApiError> {
    if request.output_path.trim().is_empty() {
        return Err(ApiError::new(
            ErrorCode::ValidationError,
            "outputPath must not be empty".to_string(),
            false,
        ));
    }
    if request.format != ExportFormat::ProjectZip {
        let has_doc_path = request
            .doc_path
            .as_deref()
            .map(str::trim)
            .is_some_and(|path| !path.is_empty());
        if !has_doc_path {
            return Err(ApiError::new(
                ErrorCode::ValidationError,
                "docPath is required for Markdown, HTML, and PDF exports".to_string(),
                false,
            ));
        }
    }

    let backend = state
        .backend_for(&request.project_id)
        .map_err(ApiError::from)?;

    if request.format == ExportFormat::Pdf {
        let chromium_override = state
            .get_app_settings()
            .ok()
            .and_then(|settings| settings.chromium_path)
            .map(|path| path.trim().to_string())
            .filter(|path| !path.is_empty());
        if let Some(path) = chromium_override {
            let engine = ChromiumPdfEngine::new(Some(PathBuf::from(path)));
            if engine.executable().is_some() {
                return papyrion_export::export_artifact_with_pdf_engine(
                    backend.as_ref(),
                    request,
                    &engine,
                )
                .await
                .map_err(ApiError::from);
            }
        }
    }

    papyrion_export::export_artifact(backend.as_ref(), request)
        .await
        .map_err(ApiError::from)
}
