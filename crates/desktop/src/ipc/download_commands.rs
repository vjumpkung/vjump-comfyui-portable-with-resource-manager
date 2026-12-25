//! The IPC commands of model acquisition. The bodies are in `presentation::commands::downloads`.

use presentation::commands::downloads;
use tauri::{State, ipc::Channel};

use super::{
    channel::sink,
    download_dto::{
        CredentialTestDto, DownloadCursorDto, DownloadEventDto, DownloadJobDto, EnqueueItemInput,
        EnqueueOutcomeDto, ExportInput, ImportPackInput, PackExportDto, PackPreviewRowDto,
        ResolutionDto, ResolveInput, ResumeDecisionDto,
    },
    dto::CredentialKindDto,
    error::IpcError,
};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub async fn dl_resolve(
    state: State<'_, AppState>,
    input: ResolveInput,
) -> Result<ResolutionDto, IpcError> {
    downloads::dl_resolve(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_enqueue(
    state: State<'_, AppState>,
    items: Vec<EnqueueItemInput>,
) -> Result<Vec<EnqueueOutcomeDto>, IpcError> {
    downloads::dl_enqueue(&state, items).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_pause(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<DownloadJobDto, IpcError> {
    downloads::dl_pause(&state, job_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_cancel(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<DownloadJobDto, IpcError> {
    downloads::dl_cancel(&state, job_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_resume(
    state: State<'_, AppState>,
    job_id: String,
    decision: Option<ResumeDecisionDto>,
) -> Result<DownloadJobDto, IpcError> {
    downloads::dl_resume(&state, job_id, decision).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_retry(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<DownloadJobDto, IpcError> {
    downloads::dl_retry(&state, job_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_remove(
    state: State<'_, AppState>,
    id: String,
    generation: f64,
) -> Result<(), IpcError> {
    downloads::dl_remove(&state, id, generation).await
}

/// Registers a per-subscription channel. The first event is an authoritative snapshot; closing
/// the channel or reloading the UI never stops a download.
#[tauri::command]
#[specta::specta]
pub async fn dl_subscribe(
    state: State<'_, AppState>,
    after_cursor: Option<DownloadCursorDto>,
    on_event: Channel<DownloadEventDto>,
) -> Result<u32, IpcError> {
    downloads::dl_subscribe(&state, after_cursor, sink(on_event)).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_unsubscribe(
    state: State<'_, AppState>,
    subscription_id: u32,
) -> Result<(), IpcError> {
    downloads::dl_unsubscribe(&state, subscription_id).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_import_pack(
    state: State<'_, AppState>,
    input: ImportPackInput,
) -> Result<Vec<PackPreviewRowDto>, IpcError> {
    downloads::dl_import_pack(&state, input).await
}

#[tauri::command]
#[specta::specta]
pub async fn dl_export(
    state: State<'_, AppState>,
    input: ExportInput,
) -> Result<PackExportDto, IpcError> {
    downloads::dl_export(&state, input).await
}

/// Tests the saved token against the provider. The result carries no profile data.
#[tauri::command]
#[specta::specta]
pub async fn secret_test(
    state: State<'_, AppState>,
    kind: CredentialKindDto,
) -> Result<CredentialTestDto, IpcError> {
    downloads::secret_test(&state, kind).await
}
