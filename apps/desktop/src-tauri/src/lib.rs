pub mod asset_protocol;
pub mod commands;
pub mod credentials;
pub mod state;

use tauri::http::Response;
use tauri::{Emitter, Manager, WindowEvent};
use tracing::warn;

use crate::asset_protocol::{resolve_asset_request, AssetResponse};
use crate::state::DesktopState;

const FLUSH_BEFORE_CLOSE_EVENT: &str = "papyrion://flush-before-close";

fn init_tracing() {
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("papyrion=info,warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .try_init();
}

fn to_http_response(resp: AssetResponse) -> Response<Vec<u8>> {
    let mut builder = Response::builder().status(resp.status);
    for (name, value) in resp.headers {
        builder = builder.header(name, value);
    }
    match builder.body(resp.body) {
        Ok(response) => response,
        Err(_) => Response::builder()
            .status(500)
            .body(Vec::new())
            .unwrap_or_else(|_| Response::new(Vec::new())),
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> Result<(), Box<dyn std::error::Error>> {
    init_tracing();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .register_uri_scheme_protocol("papyrion-asset", |ctx, request| {
            let app = ctx.app_handle();
            let range = request
                .headers()
                .get("range")
                .and_then(|value| value.to_str().ok());
            let path = request.uri().path().to_string();
            match app.try_state::<DesktopState>() {
                Some(state) => to_http_response(resolve_asset_request(&state, &path, range)),
                None => to_http_response(AssetResponse::error(500, "desktop state unavailable")),
            }
        })
        .setup(|app| {
            let state = DesktopState::from_default_config_dir()
                .map_err(|e| format!("failed to initialize Papyrion desktop state: {e}"))?;
            app.manage(state);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let state = window.app_handle().try_state::<DesktopState>();
                let confirmed = state
                    .as_ref()
                    .map(|s| s.is_close_confirmed())
                    .unwrap_or(false);
                if !confirmed {
                    api.prevent_close();
                    if let Err(err) = window.emit(FLUSH_BEFORE_CLOSE_EVENT, ()) {
                        warn!(error = %err, "failed to emit flush-before-close event");
                        // If we cannot reach the frontend, allow the close to
                        // avoid trapping the user in an unclosable window.
                        if let Some(state) = window.app_handle().try_state::<DesktopState>() {
                            state.mark_close_confirmed();
                        }
                        let _ = window.close();
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::projects::list_projects,
            commands::projects::create_local_project,
            commands::projects::open_local_project,
            commands::projects::remove_project_from_registry,
            commands::projects::list_project_tree,
            commands::projects::create_folder,
            commands::projects::create_document,
            commands::projects::create_note,
            commands::projects::create_board,
            commands::projects::rename_or_move_entry,
            commands::projects::delete_entry,
            commands::documents::read_document,
            commands::documents::write_document,
            commands::documents::patch_document_frontmatter,
            commands::documents::read_board,
            commands::documents::write_board,
            commands::recovery::write_recovery_journal,
            commands::recovery::clear_recovery_journal,
            commands::recovery::scan_recovery_entries,
            commands::recovery::resolve_recovery,
            commands::versions::list_versions,
            commands::versions::read_version_content,
            commands::versions::create_checkpoint,
            commands::versions::restore_version,
            commands::assets::import_asset,
            commands::links::get_document_links,
            commands::links::list_broken_links,
            commands::links::list_note_completions,
            commands::search::list_metadata_facets,
            commands::search::search_documents,
            commands::search::rebuild_project_index,
            commands::settings::get_app_settings,
            commands::settings::save_app_settings,
            commands::settings::confirm_app_close,
            commands::export::export_artifact,
            commands::sync::connect_remote_project,
            commands::sync::sync_project_now,
            commands::sync::get_sync_status,
            commands::sync::resolve_sync_conflict,
        ])
        .run(tauri::generate_context!())?;

    Ok(())
}

/// Helper used by the close-hook integration to decide whether a close request
/// must be deferred while frontend flushing is in progress.
pub fn should_defer_close(state: &DesktopState) -> bool {
    !state.is_close_confirmed()
}
