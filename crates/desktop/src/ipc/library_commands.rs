//! The IPC commands of the model library. The bodies are in `presentation::commands::library`.

use presentation::commands::library;
use tauri::{State, ipc::Channel};

use super::{
    channel::sink,
    error::IpcError,
    library_dto::{
        DeletePlanDto, DeleteReportDto, IdentifyInput, IdentifyOutcomeDto, LibrarySnapshotDto,
        ModelDetailsDto, ModelEventDto, ModelLocationDto, MoveInput, OperationStatusDto,
        RenameInput,
    },
};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub async fn model_list(state: State<'_, AppState>) -> Result<LibrarySnapshotDto, IpcError> {
    library::model_list(&state).await
}

/// Finishes interrupted operations, then scans every root and waits for the result.
#[tauri::command]
#[specta::specta]
pub async fn model_rescan(state: State<'_, AppState>) -> Result<LibrarySnapshotDto, IpcError> {
    library::model_rescan(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn model_details(
    state: State<'_, AppState>,
    location: ModelLocationDto,
) -> Result<ModelDetailsDto, IpcError> {
    library::model_details(&state, location).await
}

#[tauri::command]
#[specta::specta]
pub async fn model_rename(
    state: State<'_, AppState>,
    input: RenameInput,
) -> Result<ModelLocationDto, IpcError> {
    library::model_rename(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn model_move(
    state: State<'_, AppState>,
    input: MoveInput,
) -> Result<ModelLocationDto, IpcError> {
    library::model_move(&state, input).await
}

/// Builds the confirmation (files and total size) a delete must be bound to.
#[tauri::command]
#[specta::specta]
pub async fn model_delete_plan(
    state: State<'_, AppState>,
    locations: Vec<ModelLocationDto>,
) -> Result<DeletePlanDto, IpcError> {
    library::model_delete_plan(&state, locations).await
}

/// Moves the planned files to the Recycle Bin or Trash, reporting every file separately.
#[tauri::command]
#[specta::specta]
pub async fn model_delete(
    state: State<'_, AppState>,
    plan_id: String,
) -> Result<DeleteReportDto, IpcError> {
    library::model_delete(&state, plan_id).await
}

/// Runs only a permanent-delete plan produced after a trash failure and confirmed separately.
#[tauri::command]
#[specta::specta]
pub async fn model_delete_permanently(
    state: State<'_, AppState>,
    plan_id: String,
) -> Result<DeleteReportDto, IpcError> {
    library::model_delete_permanently(&state, plan_id).await
}

/// Shows the model in the system file manager, or the models folder when no location is given.
#[tauri::command]
#[specta::specta]
pub async fn model_reveal(
    state: State<'_, AppState>,
    location: Option<ModelLocationDto>,
) -> Result<(), IpcError> {
    library::model_reveal(&state, location).await
}

#[tauri::command]
#[specta::specta]
pub async fn model_identify(
    state: State<'_, AppState>,
    input: IdentifyInput,
) -> Result<IdentifyOutcomeDto, IpcError> {
    library::model_identify(&state, input).await
}

/// Interrupted rename or move operations that still await recovery.
#[tauri::command]
#[specta::specta]
pub async fn model_operation_status(
    state: State<'_, AppState>,
) -> Result<Vec<OperationStatusDto>, IpcError> {
    library::model_operation_status(&state).await
}

/// Registers a per-subscription channel. The first event is the current status; every later
/// event is a coalesced change notice that tells the UI to refetch the list.
#[tauri::command]
#[specta::specta]
pub async fn model_subscribe(
    state: State<'_, AppState>,
    on_event: Channel<ModelEventDto>,
) -> Result<u32, IpcError> {
    library::model_subscribe(&state, sink(on_event)).await
}

#[tauri::command]
#[specta::specta]
pub async fn model_unsubscribe(
    state: State<'_, AppState>,
    subscription_id: u32,
) -> Result<(), IpcError> {
    library::model_unsubscribe(&state, subscription_id).await
}
