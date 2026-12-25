//! `app_lifecycle.rs` of the Tauri edition: the manager window, what closing it does, and
//! the orderly exit. The close policy lives in the application layer.
//!
//! Keep-running-headless closes every window while the core, the supervisor, the process
//! ownership and the log readers stay alive. A second launch opens the manager again.

use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicI32, Ordering},
};

use application::comfy_runtime::CloseAction;
use domain::comfy_runtime::Lifecycle;
use gpui_kit::{
    AnyWindowHandle, App, AppContext as _, BorrowAppContext as _, Global, TitlebarOptions, Window,
    WindowBounds, WindowOptions, px, size,
};
use presentation::{
    lifecycle::{self, refusal_message},
    runtime,
    startup::StartupGate,
    state::AppState,
};
use tokio::sync::mpsc::UnboundedReceiver;

use super::{HostRequest, WINDOW_TITLE, comfy_window, picker};
use crate::{app::ManagerView, shared::backend::Backend, shared::theme};

/// How the process ends, read after the event loop returns.
#[derive(Clone, Default)]
pub struct Outcome {
    code: Arc<AtomicI32>,
    restart: Arc<AtomicBool>,
}

impl Outcome {
    pub fn code(&self) -> i32 {
        self.code.load(Ordering::SeqCst)
    }

    pub fn restart(&self) -> bool {
        self.restart.load(Ordering::SeqCst)
    }
}

struct Host {
    gate: Arc<StartupGate>,
    outcome: Outcome,
    state: Option<Arc<AppState>>,
    manager: Option<AnyWindowHandle>,
    /// A window opens asynchronously; a second request must not open another.
    manager_opening: bool,
    exiting: bool,
    /// The downloads and the library are stopped.
    shut_down: bool,
}

impl Global for Host {}

pub fn install(
    gate: Arc<StartupGate>,
    outcome: Outcome,
    mut incoming: UnboundedReceiver<HostRequest>,
    cx: &mut App,
) {
    cx.set_global(Host {
        gate,
        outcome,
        state: None,
        manager: None,
        manager_opening: false,
        exiting: false,
        shut_down: false,
    });
    cx.spawn(async move |cx| {
        while let Some(request) = incoming.recv().await {
            cx.update(|cx| handle(request, cx));
        }
    })
    .detach();
    // Reached only if something else ends the loop, such as the end of the session.
    cx.on_app_quit(|cx| {
        shut_down_now(cx);
        std::future::ready(())
    })
    .detach();
}

fn handle(request: HostRequest, cx: &mut App) {
    match request {
        HostRequest::Activate => restore_manager(cx),
        HostRequest::Ready(state) => {
            cx.global_mut::<Host>().state = Some(state.clone());
            // Views that wait for the backend follow this global.
            Backend::install(state, cx);
        }
        HostRequest::Exit(code) => exit(code, cx),
        HostRequest::Perform(action) => perform(action, cx),
        HostRequest::Restart => restart(cx),
        HostRequest::OpenComfy { url, reply } => {
            let Some(state) = cx.global::<Host>().state.clone() else {
                return;
            };
            let opened = comfy_window::open(url, state.data_dir.clone(), cx);
            cx.spawn(async move |_| {
                let _ = reply.send(opened.await);
            })
            .detach();
        }
        HostRequest::Runtime { lifecycle, origin } => reconcile(lifecycle, origin, cx),
        HostRequest::PickFolder { title, reply } => {
            picker::pick_folder(title, reply, cx.global::<Host>().manager, cx)
        }
        HostRequest::PickFile {
            title,
            extensions,
            reply,
        } => picker::pick_file(title, extensions, reply, cx.global::<Host>().manager, cx),
    }
}

/// Opens the manager window, or does nothing while one is already opening.
pub fn open_manager(cx: &mut App) {
    let host = cx.global_mut::<Host>();
    if host.manager_opening || host.exiting {
        return;
    }
    host.manager_opening = true;
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(WINDOW_TITLE.into()),
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::centered(None, size(px(1200.), px(800.)), cx)),
        window_min_size: Some(size(px(960.), px(600.))),
        app_id: Some(super::single_instance::IDENTIFIER.into()),
        ..Default::default()
    };
    let opened = gpui_kit::open_window(options, cx, |window, cx| {
        theme::follow_system(window);
        window.on_window_should_close(cx, on_manager_close_requested);
        cx.new(|cx| ManagerView::new(window, cx))
    });
    cx.spawn(async move |cx| {
        let opened = opened.await;
        cx.update(|cx| match opened {
            Ok((window, _)) => {
                let host = cx.global_mut::<Host>();
                host.manager_opening = false;
                host.manager = Some(window);
                if let Some(state) = &host.state {
                    state.close.set_headless(false);
                }
                cx.activate(true);
                let _ = window.update(cx, |_, window, _| window.activate_window());
            }
            Err(error) => {
                tracing::error!(%error, "the manager window could not be opened");
                cx.global_mut::<Host>().manager_opening = false;
                if cx.global::<Host>().state.is_none() {
                    exit(1, cx);
                }
            }
        });
    })
    .detach();
}

/// Always keeps the window: the close policy decides what goes, after it has been asked.
fn on_manager_close_requested(window: &mut Window, cx: &mut App) -> bool {
    let host = cx.global::<Host>();
    if host.gate.begin_exit() {
        // Startup is still running; it ends the process when it finishes.
        cx.global_mut::<Host>().manager = None;
        window.remove_window();
        return false;
    }
    let Some(state) = host.state.clone() else {
        return false;
    };
    let decided = runtime::spawn(async move { lifecycle::decide(&state).await });
    cx.spawn(async move |cx| {
        if let Ok(action) = decided.await {
            cx.update(|cx| perform(action, cx));
        }
    })
    .detach();
    false
}

/// Carries out a close decision, unless something that must not be interrupted refuses it.
pub fn perform(action: CloseAction, cx: &mut App) {
    let Some(state) = cx.global::<Host>().state.clone() else {
        return;
    };
    let prepared = runtime::spawn(async move {
        if let Ok(services) = state.services() {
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
        }
    });
    cx.spawn(async move |cx| {
        let Ok(prepared) = prepared.await else {
            return;
        };
        cx.update(|cx| match prepared {
            Ok(action) => apply(action, cx),
            Err(error) => {
                tracing::warn!(%error, "close refused; staying open");
                restore_manager(cx);
                refuse(refusal_message(&error), cx);
            }
        });
    })
    .detach();
}

fn apply(action: CloseAction, cx: &mut App) {
    match action {
        CloseAction::Exit => exit(0, cx),
        CloseAction::StopThenExit => unreachable!("prepare resolves stop before exit"),
        CloseAction::KeepRunningHeadless => {
            if let Some(state) = &cx.global::<Host>().state {
                state.close.set_headless(true);
            }
            comfy_window::close(cx);
            crate::viewer::close(cx);
            close_manager(cx);
        }
        CloseAction::Ask => {
            if let Some(state) = &cx.global::<Host>().state {
                state.close.open_request();
            }
            if let Some(manager) = cx.global::<Host>().manager {
                cx.activate(true);
                let _ = manager.update(cx, |_, window, _| window.activate_window());
            }
        }
    }
}

fn close_manager(cx: &mut App) {
    let manager = cx.update_global::<Host, _>(|host, _| host.manager.take());
    if let Some(manager) = manager {
        let _ = manager.update(cx, |_, window, _| window.remove_window());
    }
}

/// The message of a refused close, over the manager window.
fn refuse(message: String, cx: &mut App) {
    let dialog = rfd::AsyncMessageDialog::new()
        .set_level(rfd::MessageLevel::Info)
        .set_title(WINDOW_TITLE)
        .set_description(message);
    let manager = cx.global::<Host>().manager;
    // Deferred: a window that is still opening is not there to be the parent yet.
    cx.defer(move |cx| {
        let owned = manager.and_then(|manager| {
            manager
                .update(cx, |_, window, _| {
                    dialog_with_parent(dialog.clone(), window)
                })
                .ok()
        });
        let shown = owned.unwrap_or(dialog).show();
        cx.foreground_executor()
            .spawn(async move {
                shown.await;
            })
            .detach();
    });
}

fn dialog_with_parent(dialog: rfd::AsyncMessageDialog, window: &Window) -> rfd::AsyncMessageDialog {
    dialog.set_parent(window)
}

/// A second launch: shows the manager, which is absent in background mode.
pub fn restore_manager(cx: &mut App) {
    let host = cx.global::<Host>();
    if host.gate.is_exiting() || host.exiting {
        return;
    }
    let manager = host.manager;
    let state = host.state.clone();
    if let Some(manager) = manager {
        if let Some(state) = &state {
            state.close.set_headless(false);
        }
        cx.activate(true);
        let _ = manager.update(cx, |_, window, _| window.activate_window());
    } else if state.is_some() {
        open_manager(cx);
    }
}

/// Keeps the ComfyUI window consistent with the runtime and ends background mode when the
/// runtime stops.
fn reconcile(lifecycle: Lifecycle, origin: Option<String>, cx: &mut App) {
    match origin.and_then(|origin| origin.parse::<url::Url>().ok()) {
        Some(url) => comfy_window::follow(url, cx),
        None => {
            comfy_window::close(cx);
            let headless = cx
                .global::<Host>()
                .state
                .as_ref()
                .is_some_and(|state| state.close.headless());
            if headless && matches!(lifecycle, Lifecycle::Stopped | Lifecycle::Crashed) {
                perform(CloseAction::Exit, cx);
            }
        }
    }
}

/// Stops the transfers and the library, then ends the event loop.
pub fn exit(code: i32, cx: &mut App) {
    let host = cx.global_mut::<Host>();
    if host.exiting {
        return;
    }
    host.exiting = true;
    host.outcome.code.store(code, Ordering::SeqCst);
    let state = host.state.clone();
    comfy_window::close(cx);
    crate::viewer::close(cx);
    close_manager(cx);
    let Some(state) = state else {
        cx.quit();
        return;
    };
    let stopped = runtime::spawn(async move {
        // Running transfers are paused and cleaned up before the process ends.
        state.shutdown_downloads().await;
        state.shutdown_library().await;
    });
    cx.spawn(async move |cx| {
        let _ = stopped.await;
        cx.update(|cx| {
            cx.global_mut::<Host>().shut_down = true;
            tracing::info!("application shutdown finished");
            cx.quit();
        });
    })
    .detach();
}

/// The shutdown for a quit that did not come through [`exit`].
fn shut_down_now(cx: &mut App) {
    let host = cx.global_mut::<Host>();
    if host.shut_down || host.exiting {
        return;
    }
    host.gate.begin_exit();
    let Some(state) = host.state.clone() else {
        return;
    };
    host.shut_down = true;
    runtime::block_on(async move {
        state.shutdown_downloads().await;
        state.shutdown_library().await;
    });
    tracing::info!("application shutdown finished");
}

/// Restarts after a root switch or a rebuild. Quiescing only now means that a failed switch
/// keeps the session's workers running.
fn restart(cx: &mut App) {
    let host = cx.global::<Host>();
    if host.exiting {
        return;
    }
    host.outcome.restart.store(true, Ordering::SeqCst);
    // The reply of the command that asked for the restart gets a moment to arrive.
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_millis(100))
            .await;
        cx.update(|cx| exit(0, cx));
    })
    .detach();
}
