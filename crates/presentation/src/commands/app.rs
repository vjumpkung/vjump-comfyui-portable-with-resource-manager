//! Application-level commands: signed self-update and diagnostics. Plugin access stays on the
//! Rust side; no capability grants the updater or clipboard plugin commands to a webview.

use std::sync::Arc;

use application::settings::updates::{UpdateProgress, UpdateProgressSink};

use crate::{
    EventSink,
    diagnostics::{collect_report, copy_report},
    ipc::{
        app_dto::{CopyDiagnosticsDto, UpdateOfferDto, UpdateProgressDto, UpdateStatusDto},
        dto::AppInfoDto,
        error::IpcError,
    },
    state::AppState,
};

/// Forwards progress to the UI. A channel the UI has lost drops events: the installation goes on.
struct ChannelSink(Arc<dyn EventSink<UpdateProgressDto>>);

impl UpdateProgressSink for ChannelSink {
    fn report(&self, progress: UpdateProgress) {
        let _ = self.0.send(UpdateProgressDto::from(progress));
    }
}

pub async fn app_info(state: &AppState) -> Result<AppInfoDto, IpcError> {
    Ok(AppInfoDto {
        version: crate::identity::version().to_owned(),
        data_dir: state.data_dir.display().to_string(),
        credential_backend: state.credentials.backend().into(),
    })
}

pub async fn app_update_status(state: &AppState) -> Result<UpdateStatusDto, IpcError> {
    Ok(UpdateStatusDto {
        configured: state.updater().configured(),
        current_version: crate::identity::version().to_owned(),
    })
}

/// Looks for a newer signed release. The offer it returns replaces every earlier one.
pub async fn app_update_check(state: &AppState) -> Result<Option<UpdateOfferDto>, IpcError> {
    let offer = state.updater().check().await?;
    Ok(offer.map(UpdateOfferDto::from))
}

/// Installs the release the user reviewed, named by the `update_id` of its offer. Success means
/// the application is restarting.
pub async fn app_update_install(
    state: &AppState,
    update_id: String,
    on_event: Arc<dyn EventSink<UpdateProgressDto>>,
) -> Result<(), IpcError> {
    let services = state.services()?;
    let updater = state.updater();
    services
        .install_update
        .execute(
            updater.as_ref(),
            &update_id,
            Arc::new(ChannelSink(on_event)),
        )
        .await?;
    Ok(())
}

/// Collects the redacted report, puts it on the clipboard and returns it, so the UI can
/// offer it for manual selection when the clipboard is unavailable.
pub async fn app_copy_diagnostics(state: &AppState) -> Result<CopyDiagnosticsDto, IpcError> {
    let text = collect_report(state).await;
    let outcome = copy_report(state.clipboard(), text).await;
    Ok(CopyDiagnosticsDto {
        text: outcome.text,
        copied: outcome.copied,
    })
}
