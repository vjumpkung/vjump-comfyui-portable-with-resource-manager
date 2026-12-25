//! The IPC commands of the ComfyUI runtime. The bodies are in `presentation::commands::comfy`.

use presentation::commands::comfy;
use tauri::{State, ipc::Channel};

use super::{
    channel::sink,
    comfy_dto::{
        CloseChoiceDto, ComfyEventDto, ComfyStatusDto, LaunchOptionsDto, ModelRootDto,
        StartResultDto, UpdateInput, UpdateResultDto, VersionListDto,
    },
    error::IpcError,
};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub async fn comfy_status(state: State<'_, AppState>) -> Result<ComfyStatusDto, IpcError> {
    comfy::comfy_status(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_start(state: State<'_, AppState>) -> Result<StartResultDto, IpcError> {
    comfy::comfy_start(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_stop(state: State<'_, AppState>) -> Result<ComfyStatusDto, IpcError> {
    comfy::comfy_stop(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_restart(state: State<'_, AppState>) -> Result<StartResultDto, IpcError> {
    comfy::comfy_restart(&state).await
}

/// Registers a per-subscription channel. The first event is an authoritative snapshot with a
/// replay of the retained log; closing the channel or reloading the UI never stops ComfyUI.
#[tauri::command]
#[specta::specta]
pub async fn comfy_subscribe(
    state: State<'_, AppState>,
    after_cursor: Option<f64>,
    on_event: Channel<ComfyEventDto>,
) -> Result<u32, IpcError> {
    comfy::comfy_subscribe(&state, after_cursor, sink(on_event)).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_unsubscribe(
    state: State<'_, AppState>,
    subscription_id: u32,
) -> Result<(), IpcError> {
    comfy::comfy_unsubscribe(&state, subscription_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_get_launch_options(
    state: State<'_, AppState>,
) -> Result<LaunchOptionsDto, IpcError> {
    comfy::comfy_get_launch_options(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_set_launch_options(
    state: State<'_, AppState>,
    options: LaunchOptionsDto,
) -> Result<LaunchOptionsDto, IpcError> {
    comfy::comfy_set_launch_options(&state, options).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_list_versions(state: State<'_, AppState>) -> Result<VersionListDto, IpcError> {
    comfy::comfy_list_versions(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_update(
    state: State<'_, AppState>,
    input: UpdateInput,
) -> Result<UpdateResultDto, IpcError> {
    comfy::comfy_update(&state, input).await
}

/// Opens the one ComfyUI window. The URL comes from the validated runtime state only.
#[tauri::command]
#[specta::specta]
pub async fn comfy_open_window(state: State<'_, AppState>) -> Result<(), IpcError> {
    comfy::comfy_open_window(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_open_browser(state: State<'_, AppState>) -> Result<(), IpcError> {
    comfy::comfy_open_browser(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn comfy_read_extra_model_paths(
    state: State<'_, AppState>,
) -> Result<Vec<ModelRootDto>, IpcError> {
    comfy::comfy_read_extra_model_paths(&state).await
}

/// Writes the app's `extra_model_paths.yaml` section for the chosen base folder, then rescans
/// the library so it sees the new roots. A failed rescan never fails the write.
#[tauri::command]
#[specta::specta]
pub async fn comfy_generate_extra_model_paths(
    state: State<'_, AppState>,
    base_path: String,
) -> Result<(), IpcError> {
    comfy::comfy_generate_extra_model_paths(&state, base_path).await
}

/// Removes the app's section only, then rescans the library.
#[tauri::command]
#[specta::specta]
pub async fn comfy_remove_extra_model_paths(state: State<'_, AppState>) -> Result<(), IpcError> {
    comfy::comfy_remove_extra_model_paths(&state).await
}

/// Answers a pending manager close request.
#[tauri::command]
#[specta::specta]
pub async fn app_close_decide(
    state: State<'_, AppState>,
    request_id: String,
    choice: CloseChoiceDto,
) -> Result<(), IpcError> {
    comfy::app_close_decide(&state, request_id, choice).await
}
