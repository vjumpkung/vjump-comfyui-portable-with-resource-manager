//! Composes the application on a worker thread, as the Tauri edition does.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
};

use application::comfy_runtime::RuntimeEvent;
use infrastructure::shared::{logging, paths::resolve_root};
use presentation::{
    picker::FilePicker,
    runtime::{self, WORKER_STACK_BYTES},
    startup::StartupGate,
    state::{AppState, RecoveryInfo, startup_logs_dir},
    updates::SignedUpdater,
};

use super::{
    HostRequest, Requests, clipboard::SystemClipboard, picker::RequestPicker, shell::GpuiShell,
};

type Logging = Arc<Mutex<Option<logging::LoggingGuard>>>;

pub fn spawn(
    gate: Arc<StartupGate>,
    requests: Requests,
    logging: Logging,
) -> std::io::Result<JoinHandle<()>> {
    thread::Builder::new()
        .name("startup".into())
        .stack_size(WORKER_STACK_BYTES)
        .spawn(move || {
            let composed = catch_unwind(AssertUnwindSafe(|| {
                compose(&requests, &logging).map_err(|error| error.to_string())
            }));
            match composed {
                Ok(Ok(state)) => publish(&gate, state, requests),
                Ok(Err(error)) => {
                    tracing::error!(%error, "application setup failed");
                    gate.begin_exit();
                    let _ = requests.send(HostRequest::Exit(1));
                }
                Err(_) => {
                    tracing::error!("application setup panicked");
                    gate.begin_exit();
                    let _ = requests.send(HostRequest::Exit(1));
                }
            }
        })
}

fn publish(gate: &StartupGate, state: AppState, requests: Requests) {
    let mut published = None;
    match gate.publish(state, |state| {
        let state = Arc::new(state);
        // Queued before anything can ask to close: a close is judged with the state.
        let _ = requests.send(HostRequest::Ready(state.clone()));
        published = Some(state);
    }) {
        Ok(()) => {
            if let Some(state) = published {
                watch_runtime(state.clone(), requests);
                state.start_services();
                tracing::info!("application setup finished");
            }
        }
        Err(state) => {
            tracing::info!("startup state discarded after exit began");
            drop(state);
            let _ = requests.send(HostRequest::Exit(0));
        }
    }
}

fn compose(
    requests: &Requests,
    logging_slot: &Logging,
) -> Result<AppState, Box<dyn std::error::Error>> {
    let picker: Arc<dyn FilePicker> = Arc::new(RequestPicker::new(requests.clone()));
    // The install root is resolved before anything is opened: debug override, the bootstrap
    // pointer, then the platform default. An unusable pointer never falls back to another
    // root; the app starts in recovery mode instead.
    let state = match resolve_root() {
        Ok(resolved) => {
            // Before composing, so the reconciliation report and any failure to open the
            // root are logged. A missing root is not created just to hold logs.
            if let Some(logs_dir) = startup_logs_dir(&resolved)
                && let Ok(guard) = logging::init(&logs_dir)
            {
                *super::lock(logging_slot) = Some(guard);
                tracing::info!(
                    source = resolved.source.as_str(),
                    "starting vjumpkung-comfyui-desktop-gpui"
                );
            }
            match runtime::block_on(AppState::compose(&resolved, picker.clone())) {
                Ok(state) => state,
                Err(error) => {
                    tracing::error!(%error, "the app could not open its install root");
                    runtime::block_on(AppState::compose_recovery(
                        RecoveryInfo::startup_failed_for(&resolved),
                        picker,
                    ))?
                }
            }
        }
        Err(error) => runtime::block_on(AppState::compose_recovery(
            RecoveryInfo::from_root_error(&error),
            picker,
        ))?,
    };
    state.install_shell(Arc::new(GpuiShell::new(requests.clone())));
    state.install_clipboard(Arc::new(SystemClipboard::default()));
    state.install_updater(Arc::new(SignedUpdater::disabled()));
    Ok(state)
}

/// Reports runtime changes to the UI thread. The subscription is retaken when the hub
/// reports a gap.
fn watch_runtime(state: Arc<AppState>, requests: Requests) {
    runtime::spawn(async move {
        loop {
            let subscription = {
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
                let changed = HostRequest::Runtime {
                    lifecycle: status.lifecycle,
                    origin: status.origin(),
                };
                if requests.send(changed).is_err() {
                    return;
                }
            }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    });
}
