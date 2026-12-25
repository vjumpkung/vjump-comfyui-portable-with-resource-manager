//! Window and exit handling around the ComfyUI runtime. The close policy lives in the
//! application layer; this module only performs the window and exit actions.
//!
//! Keep-running-headless closes every visible window while the Rust core, the supervisor, the
//! Job Object/process-group ownership and the log readers stay alive. Reopening the app
//! (a second launch) recreates the manager window.

use std::sync::Arc;

use application::{
    comfy_runtime::{CloseAction, RuntimeEvent},
    shared::ExplorerTarget,
};
use domain::comfy_runtime::Lifecycle;
use presentation::lifecycle::{self, explorer_failed, refusal_message, without_verbatim_prefix};
use tauri::{AppHandle, Manager, Runtime, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_opener::OpenerExt;

use crate::{MANAGER_WINDOW, comfy_window::COMFYUI_WINDOW, ipc::error::IpcError, state::AppState};

pub use presentation::lifecycle::{CloseCoordinator, ShellActions};

pub struct TauriShell<R: Runtime>(pub AppHandle<R>);

impl<R: Runtime> ShellActions for TauriShell<R> {
    fn open_comfy_window(&self, url: tauri::Url) -> Result<(), IpcError> {
        crate::comfy_window::open_comfyui_window(&self.0, url)
            .map(|_| ())
            .map_err(|_| {
                IpcError::new(
                    "window_unavailable",
                    "The ComfyUI window could not be opened.",
                )
            })
    }

    fn open_browser(&self, url: tauri::Url) {
        crate::comfy_window::open_in_browser(&self.0, url);
    }

    fn perform(&self, action: CloseAction) {
        tauri::async_runtime::spawn(perform(self.0.clone(), action));
    }

    fn request_restart(&self) {
        let app = self.0.clone();
        tauri::async_runtime::spawn(async move {
            // Quiesce only once the restart is certain: a failed rebuild or refused switch keeps
            // the session's workers running. `AppHandle::restart` skips the `RunEvent::Exit`
            // handler that would otherwise stop them.
            let state = app.state::<AppState>();
            state.shutdown_downloads().await;
            state.shutdown_library().await;
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            app.restart();
        });
    }

    fn open_explorer(&self, target: ExplorerTarget) -> Result<(), IpcError> {
        let opener = self.0.opener();
        let result = match target {
            ExplorerTarget::OpenFolder(path) => opener.open_path(
                without_verbatim_prefix(&path).to_string_lossy(),
                None::<&str>,
            ),
            ExplorerTarget::RevealItem(path) => {
                opener.reveal_item_in_dir(without_verbatim_prefix(&path))
            }
        };
        result.map_err(|_| {
            tracing::warn!("the file manager could not be opened");
            explorer_failed()
        })
    }
}

/// True while the core must outlive its last window.
pub fn keep_core_alive<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.try_state::<AppState>()
        .is_some_and(|state| lifecycle::keep_core_alive(&state))
}

/// Defers close decisions once ready; startup close hides the window until composition ends.
pub fn on_manager_close_requested<R: Runtime>(app: &AppHandle<R>, api: &tauri::CloseRequestApi) {
    if let Some(gate) = app.try_state::<Arc<crate::startup::StartupGate>>()
        && gate.begin_exit()
    {
        api.prevent_close();
        if let Some(window) = app.get_webview_window(MANAGER_WINDOW) {
            let _ = window.hide();
        }
        return;
    }
    api.prevent_close();
    if app.try_state::<AppState>().is_none() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let action = lifecycle::decide(&app.state::<AppState>()).await;
        perform(app, action).await;
    });
}

pub async fn perform<R: Runtime>(app: AppHandle<R>, action: CloseAction) {
    let state = app.state::<AppState>();
    let prepared = if let Ok(services) = state.services() {
        state
            .close
            .prepare(
                action,
                services.gate.as_ref(),
                services.nodes.service.scans(),
                services.comfy.supervisor.as_ref(),
                &services.root.root,
                services.comfy.stop.execute(),
            )
            .await
    } else {
        state.close.prepare_recovery(state.gate.as_ref()).await
    };
    let action = match prepared {
        Ok(action) => action,
        Err(error) => {
            tracing::warn!(%error, "close refused; staying open");
            restore_manager(&app);
            let message = refusal_message(&error);
            app.dialog()
                .message(message)
                .kind(MessageDialogKind::Info)
                .show(|_| {});
            return;
        }
    };
    match action {
        CloseAction::Exit => app.exit(0),
        CloseAction::StopThenExit => unreachable!("prepare resolves stop before exit"),
        CloseAction::KeepRunningHeadless => {
            state.close.set_headless(true);
            for label in [COMFYUI_WINDOW, MANAGER_WINDOW] {
                if let Some(window) = app.get_webview_window(label) {
                    let _ = window.destroy();
                }
            }
        }
        CloseAction::Ask => {
            state.close.open_request();
            if let Some(window) = app.get_webview_window(MANAGER_WINDOW) {
                let _ = window.unminimize();
                let _ = window.show();
                let _ = window.set_focus();
            }
        }
    }
}

/// Second launch: restores the manager window, which is absent in background mode.
pub fn restore_manager<R: Runtime>(app: &AppHandle<R>) {
    if let Some(gate) = app.try_state::<Arc<crate::startup::StartupGate>>()
        && gate.is_exiting()
    {
        return;
    }
    if let Some(window) = app.get_webview_window(MANAGER_WINDOW) {
        if let Some(state) = app.try_state::<AppState>() {
            state.close.set_headless(false);
        }
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
        return;
    }
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let close = state.close.clone();
    let app = app.clone();
    // Windows are created outside synchronous event handlers to avoid a deadlock.
    tauri::async_runtime::spawn(async move {
        let Some(config) = app
            .config()
            .app
            .windows
            .iter()
            .find(|window| window.label == MANAGER_WINDOW)
            .cloned()
        else {
            return;
        };
        match WebviewWindowBuilder::from_config(&app, &config).and_then(|builder| builder.build()) {
            Ok(window) => {
                close.set_headless(false);
                let _ = window.set_focus();
            }
            Err(error) => tracing::error!(%error, "the manager window could not be recreated"),
        }
    });
}

/// Keeps the ComfyUI window consistent with the runtime and ends background mode when the
/// runtime stops. The subscription is retaken when the hub reports a gap.
pub fn spawn_runtime_watch<R: Runtime>(app: AppHandle<R>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let subscription = {
                let state = app.state::<AppState>();
                let Ok(services) = state.services() else {
                    return;
                };
                services.comfy.events.subscribe(None)
            };
            let mut receiver = subscription.receiver;
            while let Some(event) = receiver.next().await {
                let status = match event {
                    RuntimeEvent::Snapshot { status, .. } | RuntimeEvent::State { status, .. } => {
                        status
                    }
                    RuntimeEvent::Log(_) => continue,
                    RuntimeEvent::Gap { .. } => break,
                };
                reconcile(&app, &status);
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    });
}

fn reconcile<R: Runtime>(app: &AppHandle<R>, status: &application::comfy_runtime::RuntimeStatus) {
    match status.origin().and_then(|origin| origin.parse().ok()) {
        Some(url) => {
            if let Some(window) = app.get_webview_window(COMFYUI_WINDOW) {
                // Only an origin change navigates; repeated Running updates must not reload it.
                let same = window
                    .url()
                    .is_ok_and(|current| current.origin() == tauri::Url::origin(&url));
                if !same {
                    let _ = crate::comfy_window::open_comfyui_window(app, url);
                }
            }
        }
        None => {
            if let Some(window) = app.get_webview_window(COMFYUI_WINDOW) {
                let _ = window.destroy();
            }
            if matches!(status.lifecycle, Lifecycle::Stopped | Lifecycle::Crashed)
                && app.state::<AppState>().close.headless()
            {
                let app = app.clone();
                tauri::async_runtime::spawn(perform(app, CloseAction::Exit));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restore_manager_before_setup_is_safe_with_or_without_a_window() {
        let app = tauri::test::mock_app();
        assert!(app.try_state::<AppState>().is_none());
        restore_manager(app.handle());
        assert!(app.webview_windows().is_empty());

        WebviewWindowBuilder::new(&app, MANAGER_WINDOW, Default::default())
            .build()
            .unwrap();
        restore_manager(app.handle());
        assert_eq!(app.webview_windows().len(), 1);
        assert!(app.try_state::<AppState>().is_none());
    }

    #[test]
    fn keep_core_alive_before_setup_is_false() {
        let app = tauri::test::mock_app();
        assert!(app.try_state::<AppState>().is_none());
        assert!(!keep_core_alive(app.handle()));
    }
}
