//! The IPC commands of the environment. The bodies are in `presentation::commands::env`.

use presentation::commands::env;
use tauri::{State, ipc::Channel};

use super::{
    channel::sink,
    env_dto::{
        CuratedNodeDto, EnvironmentInfoDto, HardwareDto, PackageDto, PipApplyInput,
        PipApplyResultDto, PipOperationDto, PipPlanDto, ProfileDto, PythonSourceDto,
        PythonValidationDto, RootSelectionDto, SetupActionDto, SetupEventDto, SetupStartedDto,
        SetupStatusDto,
    },
    error::IpcError,
};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub async fn setup_status(state: State<'_, AppState>) -> Result<SetupStatusDto, IpcError> {
    env::setup_status(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_list_curated_nodes(
    state: State<'_, AppState>,
) -> Result<Vec<CuratedNodeDto>, IpcError> {
    env::setup_list_curated_nodes(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_detect_hardware(
    state: State<'_, AppState>,
    candidate_root: Option<String>,
    env_path: Option<String>,
) -> Result<HardwareDto, IpcError> {
    env::setup_detect_hardware(&state, candidate_root, env_path).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_list_profiles(
    state: State<'_, AppState>,
    candidate_root: Option<String>,
    env_path: Option<String>,
) -> Result<Vec<ProfileDto>, IpcError> {
    env::setup_list_profiles(&state, candidate_root, env_path).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_validate_python(
    state: State<'_, AppState>,
    source: PythonSourceDto,
) -> Result<PythonValidationDto, IpcError> {
    env::setup_validate_python(&state, source).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_select_root(
    state: State<'_, AppState>,
    path: String,
    draft: Option<String>,
) -> Result<RootSelectionDto, IpcError> {
    env::setup_select_root(&state, path, draft).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_run(
    state: State<'_, AppState>,
    action: SetupActionDto,
    on_event: Channel<SetupEventDto>,
) -> Result<SetupStartedDto, IpcError> {
    env::setup_run(&state, action, sink(on_event)).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_cancel(state: State<'_, AppState>, run_id: String) -> Result<(), IpcError> {
    env::setup_cancel(&state, run_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_open_install(
    state: State<'_, AppState>,
    path: String,
) -> Result<RootSelectionDto, IpcError> {
    env::setup_open_install(&state, path).await
}

#[tauri::command]
#[specta::specta]
pub async fn setup_new_install(
    state: State<'_, AppState>,
    path: String,
) -> Result<RootSelectionDto, IpcError> {
    env::setup_new_install(&state, path).await
}

/// Applies a saved install-root change: the new root's database and logging open at startup.
#[tauri::command]
#[specta::specta]
pub async fn setup_restart(state: State<'_, AppState>) -> Result<(), IpcError> {
    env::setup_restart(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn env_info(state: State<'_, AppState>) -> Result<EnvironmentInfoDto, IpcError> {
    env::env_info(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn env_packages(state: State<'_, AppState>) -> Result<Vec<PackageDto>, IpcError> {
    env::env_packages(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn env_pip_preview(
    state: State<'_, AppState>,
    operation: PipOperationDto,
) -> Result<PipPlanDto, IpcError> {
    env::env_pip_preview(&state, operation).await
}

#[tauri::command]
#[specta::specta]
pub async fn env_pip_apply(
    state: State<'_, AppState>,
    input: PipApplyInput,
) -> Result<PipApplyResultDto, IpcError> {
    env::env_pip_apply(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn env_delete(state: State<'_, AppState>, env_id: String) -> Result<(), IpcError> {
    env::env_delete(&state, env_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn pick_folder(
    state: State<'_, AppState>,
    title: Option<String>,
) -> Result<Option<String>, IpcError> {
    env::pick_folder(&state, title).await
}

#[tauri::command]
#[specta::specta]
pub async fn pick_file(
    state: State<'_, AppState>,
    title: Option<String>,
    extensions: Vec<String>,
) -> Result<Option<String>, IpcError> {
    env::pick_file(&state, title, extensions).await
}
