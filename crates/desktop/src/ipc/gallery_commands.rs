//! The IPC commands of the gallery. The bodies are in `presentation::commands::gallery`.

use presentation::commands::gallery;
use tauri::State;

use super::{
    error::IpcError,
    gallery_dto::{
        GalleryBatchReportDto, GalleryDeletePlanDto, GalleryEntryRefDto, GalleryListingDto,
        GalleryLocationDto, GalleryRenameInput, GalleryTransferInput,
    },
};
use crate::state::AppState;

#[tauri::command]
#[specta::specta]
pub async fn gallery_list(
    state: State<'_, AppState>,
    directory: GalleryLocationDto,
) -> Result<GalleryListingDto, IpcError> {
    gallery::gallery_list(&state, directory).await
}

/// Renames inside the same folder; the answer is the new location.
#[tauri::command]
#[specta::specta]
pub async fn gallery_rename(
    state: State<'_, AppState>,
    input: GalleryRenameInput,
) -> Result<GalleryLocationDto, IpcError> {
    gallery::gallery_rename(&state, input).await
}

/// Moves every entry into an existing folder, reporting each one separately.
#[tauri::command]
#[specta::specta]
pub async fn gallery_move(
    state: State<'_, AppState>,
    input: GalleryTransferInput,
) -> Result<GalleryBatchReportDto, IpcError> {
    gallery::gallery_move(&state, input).await
}

/// Copies every entry into an existing folder, reporting each one separately.
#[tauri::command]
#[specta::specta]
pub async fn gallery_copy(
    state: State<'_, AppState>,
    input: GalleryTransferInput,
) -> Result<GalleryBatchReportDto, IpcError> {
    gallery::gallery_copy(&state, input).await
}

/// Builds the confirmation (entries and total size) a delete must be bound to.
#[tauri::command]
#[specta::specta]
pub async fn gallery_delete_plan(
    state: State<'_, AppState>,
    items: Vec<GalleryEntryRefDto>,
) -> Result<GalleryDeletePlanDto, IpcError> {
    gallery::gallery_delete_plan(&state, items).await
}

/// Moves the planned entries to the Recycle Bin or Trash, reporting every entry separately.
#[tauri::command]
#[specta::specta]
pub async fn gallery_delete(
    state: State<'_, AppState>,
    plan_id: String,
) -> Result<GalleryBatchReportDto, IpcError> {
    gallery::gallery_delete(&state, plan_id).await
}

/// Shows the entry in the system file manager: a folder opens, a file is selected in its folder.
#[tauri::command]
#[specta::specta]
pub async fn gallery_reveal(
    state: State<'_, AppState>,
    location: GalleryLocationDto,
) -> Result<(), IpcError> {
    gallery::gallery_reveal(&state, location).await
}
