//! The IPC commands for self-update and diagnostics. The bodies are in `presentation::commands::app`.

use presentation::commands::app;
use tauri::{State, ipc::Channel};

use super::{
    app_dto::{CopyDiagnosticsDto, UpdateOfferDto, UpdateProgressDto, UpdateStatusDto},
    channel::sink,
    error::IpcError,
};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub async fn app_update_status(state: State<'_, AppState>) -> Result<UpdateStatusDto, IpcError> {
    app::app_update_status(&state).await
}

/// Looks for a newer signed release. The offer it returns replaces every earlier one.
#[tauri::command]
#[specta::specta]
pub async fn app_update_check(
    state: State<'_, AppState>,
) -> Result<Option<UpdateOfferDto>, IpcError> {
    app::app_update_check(&state).await
}

/// Installs the release the user reviewed, named by the `update_id` of its offer. Success means
/// the application is restarting.
#[tauri::command]
#[specta::specta]
pub async fn app_update_install(
    state: State<'_, AppState>,
    update_id: String,
    on_event: Channel<UpdateProgressDto>,
) -> Result<(), IpcError> {
    app::app_update_install(&state, update_id, sink(on_event)).await
}

/// Collects the redacted report, puts it on the clipboard and returns it, so the UI can
/// offer it for manual selection when the clipboard is unavailable.
#[tauri::command]
#[specta::specta]
pub async fn app_copy_diagnostics(
    state: State<'_, AppState>,
) -> Result<CopyDiagnosticsDto, IpcError> {
    app::app_copy_diagnostics(&state).await
}
