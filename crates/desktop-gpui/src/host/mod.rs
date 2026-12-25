//! The process around the UI: one instance, the startup worker, the windows and the exit.
//!
//! Backend threads never touch GPUI. They send a [`HostRequest`], and one task on the UI
//! thread carries it out.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use application::comfy_runtime::CloseAction;
use domain::comfy_runtime::Lifecycle;
use presentation::{ipc::error::IpcError, startup::StartupGate, state::AppState};
use tokio::sync::{mpsc, oneshot};
use url::Url;

mod clipboard;
pub(crate) mod comfy_window;
mod lifecycle;
mod opener;
mod picker;
mod shell;
mod single_instance;
mod startup;

use single_instance::Acquired;

/// The title of the manager window.
pub const WINDOW_TITLE: &str = "vjumpkung ComfyUI (GPUI)";

/// The version this edition shows.
pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), "-gpui");

/// What the backend asks the UI thread to do.
pub enum HostRequest {
    /// A second launch: show the manager.
    Activate,
    /// The startup worker composed the application.
    Ready(Arc<AppState>),
    /// End the process with this code, after the orderly shutdown.
    Exit(i32),
    Perform(CloseAction),
    Restart,
    OpenComfy {
        url: Url,
        reply: std::sync::mpsc::Sender<Result<(), IpcError>>,
    },
    /// The runtime changed state.
    Runtime {
        lifecycle: Lifecycle,
        origin: Option<String>,
    },
    PickFolder {
        title: Option<String>,
        reply: oneshot::Sender<Option<PathBuf>>,
    },
    PickFile {
        title: Option<String>,
        extensions: Vec<String>,
        reply: oneshot::Sender<Option<PathBuf>>,
    },
}

pub type Requests = mpsc::UnboundedSender<HostRequest>;

/// Runs the application until it exits, and ends the process.
pub fn run() -> ! {
    // Before any worker starts. A failure does not stop the app: every tool launch repeats
    // the initialization and is refused for as long as it fails.
    let _ = infrastructure::shared::process::initialize_tool_policy();
    presentation::identity::set_version(VERSION);
    let (requests, incoming) = mpsc::unbounded_channel();

    // Before the root is resolved: two processes must never open one root.
    let activate = requests.clone();
    let instance = match single_instance::acquire(move || {
        let _ = activate.send(HostRequest::Activate);
    }) {
        Acquired::Primary(instance) => instance,
        Acquired::Secondary => std::process::exit(0),
        Acquired::Unresponsive => {
            already_running();
            std::process::exit(1);
        }
    };

    let gate = Arc::new(StartupGate::default());
    let outcome = lifecycle::Outcome::default();
    let logging = Arc::new(Mutex::new(None));
    let worker = Arc::new(Mutex::new(None));
    {
        let (gate, outcome, logging, worker) = (
            gate.clone(),
            outcome.clone(),
            logging.clone(),
            worker.clone(),
        );
        application().run(move |cx| {
            crate::init(cx);
            lifecycle::install(gate.clone(), outcome, incoming, cx);
            lifecycle::open_manager(cx);
            match startup::spawn(gate.clone(), requests, logging) {
                Ok(thread) => *lock(&worker) = Some(thread),
                Err(error) => {
                    tracing::error!(%error, "application setup failed");
                    gate.begin_exit();
                    lifecycle::exit(1, cx);
                }
            }
        });
    }

    if let Some(worker) = lock(&worker).take()
        && worker.join().is_err()
    {
        tracing::error!("startup worker panicked");
    }
    // Dropping the guard flushes the non-blocking log writer.
    drop(lock(&logging).take());
    // Released before a restart, so that the new process becomes the instance.
    drop(instance);
    if outcome.restart() {
        restart_process();
    }
    std::process::exit(outcome.code());
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn application() -> gpui_kit::Application {
    // The ComfyUI webview needs an X11 window; on Wayland this is XWayland.
    #[cfg(target_os = "linux")]
    let application = gpui_kit::platform::linux(gpui_kit::WindowingModes::X11);
    #[cfg(not(target_os = "linux"))]
    let application = gpui_kit::application();
    application
        .with_assets(crate::AppAssets)
        // Background mode has no window, and the shutdown must run before the loop ends.
        .with_quit_mode(gpui_kit::QuitMode::Explicit)
}

fn already_running() {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title(WINDOW_TITLE)
        .set_description(
            "vjumpkung ComfyUI is already running but does not respond. Close it, then start \
             the app again.",
        )
        .show();
}

fn restart_process() {
    let spawned = std::env::current_exe().and_then(|exe| {
        std::process::Command::new(exe)
            .args(std::env::args_os().skip(1))
            .spawn()
    });
    if let Err(error) = spawned {
        eprintln!("vjumpkung ComfyUI could not restart: {error}");
    }
}
