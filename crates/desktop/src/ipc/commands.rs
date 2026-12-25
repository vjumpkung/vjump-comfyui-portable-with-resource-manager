//! The application and settings IPC commands. Except for `app_ready`, the bodies are in
//! `presentation::commands::{app, settings}`.

use presentation::commands::{app, settings};
use tauri::{Manager, State};

use super::{
    dto::{
        AppInfoDto, CredentialKindDto, CredentialStatusDto, SecretSetInput, SettingsDto,
        UpdateSettingsDto,
    },
    error::IpcError,
};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub fn app_ready<R: tauri::Runtime>(app: tauri::AppHandle<R>) -> bool {
    app.try_state::<std::sync::Arc<crate::startup::StartupGate>>()
        .is_some_and(|gate| gate.is_ready())
}

#[tauri::command]
#[specta::specta]
pub async fn app_info(state: State<'_, AppState>) -> Result<AppInfoDto, IpcError> {
    app::app_info(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn settings_get(state: State<'_, AppState>) -> Result<SettingsDto, IpcError> {
    settings::settings_get(&state).await
}

#[tauri::command]
#[specta::specta]
pub async fn settings_set(
    state: State<'_, AppState>,
    input: UpdateSettingsDto,
) -> Result<SettingsDto, IpcError> {
    settings::settings_set(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn secret_set(state: State<'_, AppState>, input: SecretSetInput) -> Result<(), IpcError> {
    settings::secret_set(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn secret_clear(
    state: State<'_, AppState>,
    kind: CredentialKindDto,
) -> Result<(), IpcError> {
    settings::secret_clear(&state, kind).await
}

#[tauri::command]
#[specta::specta]
pub async fn secret_status(
    state: State<'_, AppState>,
    kind: CredentialKindDto,
) -> Result<CredentialStatusDto, IpcError> {
    settings::secret_status(&state, kind).await
}

#[tauri::command]
#[specta::specta]
pub async fn cache_clear(state: State<'_, AppState>) -> Result<(), IpcError> {
    settings::cache_clear(&state).await
}
