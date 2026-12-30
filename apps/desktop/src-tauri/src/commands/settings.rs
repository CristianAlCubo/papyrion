use papyrion_core::{ApiError, AppSettings, ErrorCode};
use tauri::{AppHandle, Manager, State};

use crate::state::{to_ipc, DesktopState};

#[tauri::command]
pub fn get_app_settings(state: State<'_, DesktopState>) -> Result<AppSettings, ApiError> {
    to_ipc(state.get_app_settings())
}

#[tauri::command]
pub fn save_app_settings(
    state: State<'_, DesktopState>,
    settings: AppSettings,
) -> Result<AppSettings, ApiError> {
    to_ipc(state.save_app_settings(settings))
}

#[tauri::command]
pub fn confirm_app_close(app: AppHandle, state: State<'_, DesktopState>) -> Result<(), ApiError> {
    state.mark_close_confirmed();
    if let Some(window) = app.get_webview_window("main") {
        window.close().map_err(|e| {
            ApiError::new(
                ErrorCode::InternalError,
                format!("failed to close window: {e}"),
                false,
            )
        })?;
    }
    Ok(())
}
