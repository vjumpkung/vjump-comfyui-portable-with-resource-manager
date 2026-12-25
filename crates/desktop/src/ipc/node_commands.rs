//! The IPC commands of custom nodes. The bodies are in `presentation::commands::nodes`.

use presentation::commands::nodes;
use tauri::{State, ipc::Channel};

use super::{
    channel::sink,
    error::IpcError,
    node_dto::{
        BatchOutcomeDto, CommitInput, NodeEventDto, NodeGitStatusDto, NodeIdInput, NodeListDto,
        NodeOutcomeDto, OperationDto, PlanReviewDto, PrepareGitInput, PrepareRegistryInput,
        PrepareRetryInput, PrepareUpdateInput, RegistryPageDto, RegistrySearchInput,
        SetEnabledInput, UpdateAllInput,
    },
};
use crate::state::AppState;

/// Opens a validated repository in the system browser. Manager links use this command
/// because automatic webview link opening is disabled.
#[tauri::command]
#[specta::specta]
pub async fn node_open_repository(
    state: State<'_, AppState>,
    repository: String,
) -> Result<(), IpcError> {
    nodes::node_open_repository(&state, repository).await
}

/// Shows the node in the system file manager, or the custom nodes folder when no id is given.
#[tauri::command]
#[specta::specta]
pub async fn node_reveal(state: State<'_, AppState>, id: Option<String>) -> Result<(), IpcError> {
    nodes::node_reveal(&state, id).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_registry_search(
    state: State<'_, AppState>,
    input: RegistrySearchInput,
) -> Result<RegistryPageDto, IpcError> {
    nodes::node_registry_search(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_list(state: State<'_, AppState>) -> Result<NodeListDto, IpcError> {
    nodes::node_list(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_git_status(
    state: State<'_, AppState>,
    input: NodeIdInput,
) -> Result<NodeGitStatusDto, IpcError> {
    nodes::node_git_status(&state, input).await
}

/// Reads the folders again, settling interrupted operations first when ComfyUI is verified
/// stopped. Also runs in the background after every ComfyUI stop, restart or update, because
/// Manager or the user may have changed the folders meanwhile.
#[tauri::command]
#[specta::specta]
pub async fn node_rescan(state: State<'_, AppState>) -> Result<NodeListDto, IpcError> {
    nodes::node_rescan(&state).await
}

/// Closes an interrupted operation that recovery cannot resolve and keeps every file as it is,
/// then reads the folders again. The closure stands even when the following scan fails.
#[tauri::command]
#[specta::specta]
pub async fn node_resolve_operation(
    state: State<'_, AppState>,
    operation_id: String,
) -> Result<NodeListDto, IpcError> {
    nodes::node_resolve_operation(&state, operation_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_prepare_registry(
    state: State<'_, AppState>,
    input: PrepareRegistryInput,
) -> Result<PlanReviewDto, IpcError> {
    nodes::node_prepare_registry(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_prepare_git(
    state: State<'_, AppState>,
    input: PrepareGitInput,
) -> Result<PlanReviewDto, IpcError> {
    nodes::node_prepare_git(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_prepare_update(
    state: State<'_, AppState>,
    input: PrepareUpdateInput,
) -> Result<PlanReviewDto, IpcError> {
    nodes::node_prepare_update(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_prepare_retry_deps(
    state: State<'_, AppState>,
    input: PrepareRetryInput,
) -> Result<PlanReviewDto, IpcError> {
    nodes::node_prepare_retry_deps(&state, input).await
}

/// Executes a reviewed plan with the user's consent. A stale plan is rejected, never re-resolved.
#[tauri::command]
#[specta::specta]
pub async fn node_commit(
    state: State<'_, AppState>,
    input: CommitInput,
) -> Result<NodeOutcomeDto, IpcError> {
    nodes::node_commit(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_set_enabled(
    state: State<'_, AppState>,
    input: SetEnabledInput,
) -> Result<NodeOutcomeDto, IpcError> {
    nodes::node_set_enabled(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_uninstall(
    state: State<'_, AppState>,
    input: NodeIdInput,
) -> Result<NodeOutcomeDto, IpcError> {
    nodes::node_uninstall(&state, input).await
}

/// Runs reviewed update plans one after another under one maintenance lease, reporting every
/// node's outcome. The batch stops when a dependency failure damages the environment.
#[tauri::command]
#[specta::specta]
pub async fn node_update_all(
    state: State<'_, AppState>,
    input: UpdateAllInput,
) -> Result<BatchOutcomeDto, IpcError> {
    nodes::node_update_all(&state, input).await
}

/// Cancels a running preparation or commit by its key, or discards a reviewed plan by its ID.
/// Cancelling after dependency mutation began leaves the environment needing repair.
#[tauri::command]
#[specta::specta]
pub async fn node_cancel(state: State<'_, AppState>, key: String) -> Result<(), IpcError> {
    nodes::node_cancel(&state, key).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_operation_status(
    state: State<'_, AppState>,
    operation_id: String,
) -> Result<OperationDto, IpcError> {
    nodes::node_operation_status(&state, operation_id).await
}

/// Registers a per-subscription channel: an initial snapshot marker with the current sequence,
/// then ordered events. A slow subscriber receives `gap` and must refetch the list.
#[tauri::command]
#[specta::specta]
pub async fn node_subscribe(
    state: State<'_, AppState>,
    on_event: Channel<NodeEventDto>,
) -> Result<u32, IpcError> {
    nodes::node_subscribe(&state, sink(on_event)).await
}

#[tauri::command]
#[specta::specta]
pub async fn node_unsubscribe(
    state: State<'_, AppState>,
    subscription_id: u32,
) -> Result<(), IpcError> {
    nodes::node_unsubscribe(&state, subscription_id).await
}
