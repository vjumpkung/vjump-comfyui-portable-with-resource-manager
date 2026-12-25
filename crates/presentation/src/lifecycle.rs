//! The framework-independent half of window and exit handling: the actions an edition's shell
//! performs, when a close may go through, and what the user is told when it is refused.

use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

use application::{
    comfy_runtime::{
        CloseAction, InventoryState, RuntimeError, RuntimeStatus, RuntimeSupervisor, close_action,
    },
    custom_nodes::ScanControl,
    shared::{MaintenanceGate, MaintenanceLease},
};
use domain::comfy_runtime::{FailureKind, Lifecycle};
use tokio::sync::watch;
use url::Url;

use crate::{ipc::error::IpcError, state::AppState};

pub use application::shared::ExplorerTarget;

// Allow cooperative observation to leave the maintenance gate before refusing close.
const SCAN_STOP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Window and browser actions behind a runtime-independent interface, so the commands stay
/// non-generic. Installed once the application handle exists.
pub trait ShellActions: Send + Sync {
    fn open_comfy_window(&self, url: Url) -> Result<(), IpcError>;
    fn open_browser(&self, url: Url);
    fn perform(&self, action: CloseAction);
    fn request_restart(&self);
    /// Shows a folder, or a folder with one item selected, in the system file manager. Blocks
    /// until the launch returns, so callers run it off the async worker threads.
    fn open_explorer(&self, target: ExplorerTarget) -> Result<(), IpcError>;
}

pub fn explorer_failed() -> IpcError {
    IpcError::new("explorer_failed", "The file manager could not be opened.")
}

/// Pinned model roots are canonical, so their paths carry the Windows verbatim prefix. The file
/// manager only understands plain drive and UNC paths.
pub fn without_verbatim_prefix(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Hands the target to the shell on a blocking thread.
pub(crate) async fn open_explorer(
    state: &AppState,
    target: ExplorerTarget,
) -> Result<(), IpcError> {
    let shell = Arc::clone(state.shell()?);
    crate::runtime::spawn_blocking(move || shell.open_explorer(target))
        .await
        .map_err(|_| explorer_failed())?
}

/// Tracks the pending manager close request and whether the app runs without windows.
pub struct CloseCoordinator {
    exit_lease: Mutex<Option<Box<dyn MaintenanceLease>>>,
    pending: Mutex<Option<String>>,
    counter: AtomicU64,
    headless: AtomicBool,
    changes: watch::Sender<Option<String>>,
}

impl Default for CloseCoordinator {
    fn default() -> Self {
        Self {
            exit_lease: Mutex::new(None),
            pending: Mutex::new(None),
            counter: AtomicU64::new(0),
            headless: AtomicBool::new(false),
            changes: watch::channel(None).0,
        }
    }
}

impl CloseCoordinator {
    pub async fn prepare_recovery(
        &self,
        gate: &dyn MaintenanceGate,
    ) -> Result<CloseAction, RuntimeError> {
        if self
            .exit_lease
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
        {
            return Ok(CloseAction::Exit);
        }
        let lease = gate.try_acquire().await.map_err(|_| RuntimeError::Busy)?;
        *self.exit_lease.lock().unwrap_or_else(|p| p.into_inner()) = Some(lease);
        Ok(CloseAction::Exit)
    }
    async fn guard_exit(
        &self,
        gate: &dyn MaintenanceGate,
        scans: &Arc<ScanControl>,
        supervisor: &dyn RuntimeSupervisor,
        root: &Path,
    ) -> Result<CloseAction, RuntimeError> {
        let pause = scans.pause();
        let lease = if pause.stopped_scan() {
            tokio::time::timeout(SCAN_STOP_WAIT, gate.acquire())
                .await
                .map_err(|_| RuntimeError::Busy)
                .and_then(|result| result.map_err(|_| RuntimeError::Busy))
        } else {
            gate.try_acquire().await.map_err(|_| RuntimeError::Busy)
        };
        let lease = match lease {
            Ok(lease) => lease,
            Err(RuntimeError::Busy)
                if self
                    .exit_lease
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .is_some() =>
            {
                return Ok(CloseAction::Exit);
            }
            Err(error) => return Err(error),
        };
        let inventory = supervisor.inventory(root).await?;
        let status = supervisor.status().await;
        if matches!(
            inventory,
            InventoryState::OwnedRunning | InventoryState::VerifiedSurvivor(_)
        ) || !matches!(status.lifecycle, Lifecycle::Stopped | Lifecycle::Crashed)
            || status
                .failure
                .is_some_and(|failure| failure.kind == FailureKind::Termination)
        {
            return Err(RuntimeError::NeedsStop);
        }
        if let InventoryState::Unknown(reason) = inventory {
            tracing::warn!(%reason, "exiting while a process this app does not own uses the installation");
        }
        *self.exit_lease.lock().unwrap_or_else(|p| p.into_inner()) = Some(lease);
        pause.keep();
        Ok(CloseAction::Exit)
    }

    pub async fn prepare(
        &self,
        action: CloseAction,
        gate: &dyn MaintenanceGate,
        scans: &Arc<ScanControl>,
        supervisor: &dyn RuntimeSupervisor,
        root: &Path,
        stop: impl Future<Output = Result<RuntimeStatus, RuntimeError>>,
    ) -> Result<CloseAction, RuntimeError> {
        if self
            .exit_lease
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some()
        {
            return Ok(CloseAction::Exit);
        }
        if matches!(
            supervisor.status().await.lifecycle,
            Lifecycle::Stopped | Lifecycle::Crashed
        ) {
            return self.guard_exit(gate, scans, supervisor, root).await;
        }
        match action {
            CloseAction::StopThenExit => {
                let _pause = scans.pause();
                stop.await?;
                self.guard_exit(gate, scans, supervisor, root).await
            }
            CloseAction::KeepRunningHeadless => {
                if matches!(
                    supervisor.inventory(root).await?,
                    InventoryState::OwnedRunning
                ) && !matches!(
                    supervisor.status().await.lifecycle,
                    Lifecycle::Stopped | Lifecycle::Crashed
                ) {
                    Ok(action)
                } else {
                    // A stale keep-running response must use the same guarded stop check.
                    self.guard_exit(gate, scans, supervisor, root).await
                }
            }
            CloseAction::Exit => self.guard_exit(gate, scans, supervisor, root).await,
            CloseAction::Ask => Ok(action),
        }
    }

    pub fn pending(&self) -> Option<String> {
        self.pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub fn watch(&self) -> watch::Receiver<Option<String>> {
        self.changes.subscribe()
    }

    pub fn headless(&self) -> bool {
        self.headless.load(Ordering::SeqCst)
    }

    pub fn set_headless(&self, value: bool) {
        self.headless.store(value, Ordering::SeqCst);
    }

    /// The pending request, or a new one. Subscribers are notified of a new request only.
    pub fn open_request(&self) -> String {
        let mut pending = self
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(existing) = pending.as_ref() {
            return existing.clone();
        }
        let id = format!("close-{}", self.counter.fetch_add(1, Ordering::SeqCst) + 1);
        *pending = Some(id.clone());
        self.changes.send_replace(Some(id.clone()));
        id
    }

    /// Resolves the pending request. False when `id` is not the pending one.
    pub fn resolve(&self, id: &str) -> bool {
        let mut pending = self
            .pending
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if pending.as_deref() != Some(id) {
            return false;
        }
        *pending = None;
        self.changes.send_replace(None);
        true
    }
}

const MAINTENANCE_MESSAGE: &str =
    "Maintenance is in progress. Wait for it to finish or cancel it before closing.";

/// What the user is told when a close is refused.
pub fn refusal_message(error: &RuntimeError) -> String {
    match error {
        RuntimeError::Busy => MAINTENANCE_MESSAGE.to_owned(),
        RuntimeError::NeedsStop => {
            "ComfyUI from this installation is still running. Stop it, then close again.".to_owned()
        }
        _ => format!("The application could not close: {error}"),
    }
}

fn lifecycle_of(state: &AppState) -> Option<Lifecycle> {
    state
        .services()
        .ok()
        .map(|services| services.comfy.hub.status().lifecycle)
}

/// True while the core must outlive its last window.
pub fn keep_core_alive(state: &AppState) -> bool {
    state.close.headless()
        && !matches!(
            lifecycle_of(state),
            None | Some(Lifecycle::Stopped | Lifecycle::Crashed)
        )
}

/// What a close request does now, from the saved setting and the runtime state.
pub async fn decide(state: &AppState) -> CloseAction {
    let Ok(services) = state.services() else {
        return CloseAction::Exit;
    };
    let lifecycle = services.comfy.hub.status().lifecycle;
    let behavior = match services.get_settings.execute().await {
        Ok(settings) => settings.close_behavior,
        Err(error) => {
            tracing::warn!(%error, "close behavior unavailable; asking");
            domain::settings::CloseBehavior::Ask
        }
    };
    close_action(behavior, lifecycle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use application::{
        comfy_runtime::{RuntimeBlock, RuntimeMaintenance, RuntimeSession},
        shared::GateError,
    };
    use infrastructure::shared::gate::TokioMaintenanceGate;
    use std::sync::{Arc, atomic::AtomicUsize};

    struct Supervisor {
        gate: TokioMaintenanceGate,
        lifecycle: Mutex<Lifecycle>,
        failure: Mutex<Option<domain::comfy_runtime::RuntimeFailure>>,
        inventory: Mutex<Result<InventoryState, RuntimeError>>,
        inspections: AtomicUsize,
        require_gate: AtomicBool,
    }

    impl Supervisor {
        fn new(gate: &TokioMaintenanceGate, lifecycle: Lifecycle) -> Self {
            Self {
                gate: gate.clone(),
                lifecycle: Mutex::new(lifecycle),
                failure: Mutex::new(None),
                inventory: Mutex::new(Ok(InventoryState::Stopped)),
                inspections: AtomicUsize::new(0),
                require_gate: AtomicBool::new(true),
            }
        }
        async fn stopped(
            &self,
            result: Result<(), RuntimeError>,
        ) -> Result<RuntimeStatus, RuntimeError> {
            *self.lifecycle.lock().unwrap() = Lifecycle::Stopped;
            result?;
            Ok(self.status().await)
        }
    }

    #[async_trait::async_trait]
    impl RuntimeMaintenance for Supervisor {
        async fn ensure_stopped(&self, _: &Path) -> Result<(), RuntimeBlock> {
            unreachable!()
        }
    }

    #[async_trait::async_trait]
    impl RuntimeSupervisor for Supervisor {
        async fn status(&self) -> RuntimeStatus {
            RuntimeStatus {
                lifecycle: *self.lifecycle.lock().unwrap(),
                failure: self.failure.lock().unwrap().clone(),
                ..Default::default()
            }
        }
        async fn inventory(&self, _: &Path) -> Result<InventoryState, RuntimeError> {
            if self.require_gate.load(Ordering::SeqCst) {
                assert_eq!(
                    self.gate.try_acquire().await.err(),
                    Some(GateError::Busy),
                    "exit inspection must hold the shared gate"
                );
            }
            self.inspections.fetch_add(1, Ordering::SeqCst);
            self.inventory.lock().unwrap().clone()
        }
        async fn start(
            &self,
            _: RuntimeSession,
            _: Vec<String>,
            _: Box<dyn MaintenanceLease>,
        ) -> Result<RuntimeStatus, RuntimeError> {
            unreachable!()
        }
        async fn stop(&self) -> Result<RuntimeStatus, RuntimeError> {
            unreachable!()
        }
    }

    #[tokio::test]
    async fn stop_then_exit_needs_a_verified_stop() {
        for result in [
            Ok(()),
            Err(RuntimeError::Failed("termination failed".into())),
            Err(RuntimeError::RecoveryRequired("ownership unknown".into())),
            Err(RuntimeError::Storage),
            Err(RuntimeError::Busy),
        ] {
            let gate = TokioMaintenanceGate::new();
            let supervisor = Supervisor::new(&gate, Lifecycle::Running);
            let close = CloseCoordinator::default();
            let allowed = result.is_ok();
            let action = close
                .prepare(
                    CloseAction::StopThenExit,
                    &gate,
                    &Arc::new(ScanControl::default()),
                    &supervisor,
                    Path::new("root"),
                    supervisor.stopped(result),
                )
                .await;
            assert_eq!(action.is_ok(), allowed);
            assert_eq!(
                supervisor.inspections.load(Ordering::SeqCst),
                usize::from(allowed)
            );
            assert_eq!(close.exit_lease.lock().unwrap().is_some(), allowed);
        }
        for inventory in [
            Ok(InventoryState::OwnedRunning),
            Ok(InventoryState::VerifiedSurvivor(
                application::comfy_runtime::ProcessIdentity {
                    pid: 1,
                    created: "t".into(),
                    scope: "scope".into(),
                },
            )),
            Err(RuntimeError::Storage),
        ] {
            let gate = TokioMaintenanceGate::new();
            let supervisor = Supervisor::new(&gate, Lifecycle::Running);
            *supervisor.inventory.lock().unwrap() = inventory;
            let close = CloseCoordinator::default();
            assert!(
                close
                    .prepare(
                        CloseAction::StopThenExit,
                        &gate,
                        &Arc::new(ScanControl::default()),
                        &supervisor,
                        Path::new("root"),
                        supervisor.stopped(Ok(()))
                    )
                    .await
                    .is_err()
            );
            assert!(close.exit_lease.lock().unwrap().is_none());
            assert!(gate.try_acquire().await.is_ok());
        }
        for lifecycle in [Lifecycle::Stopped, Lifecycle::Crashed] {
            let gate = TokioMaintenanceGate::new();
            let supervisor = Supervisor::new(&gate, lifecycle);
            *supervisor.inventory.lock().unwrap() = Ok(InventoryState::Unknown(
                "a process is using this installation; ownership is unknown".into(),
            ));
            let close = CloseCoordinator::default();
            assert_eq!(
                close
                    .prepare(
                        CloseAction::Exit,
                        &gate,
                        &Arc::new(ScanControl::default()),
                        &supervisor,
                        Path::new("root"),
                        async { unreachable!() }
                    )
                    .await,
                Ok(CloseAction::Exit)
            );
            assert!(close.exit_lease.lock().unwrap().is_some());
            assert_eq!(gate.try_acquire().await.err(), Some(GateError::Busy));
        }
        for inventory in [
            InventoryState::Stopped,
            InventoryState::Unknown("a process is using this installation".into()),
        ] {
            for lifecycle in [Lifecycle::Stopped, Lifecycle::Crashed] {
                let gate = TokioMaintenanceGate::new();
                let supervisor = Supervisor::new(&gate, lifecycle);
                *supervisor.inventory.lock().unwrap() = Ok(inventory.clone());
                *supervisor.failure.lock().unwrap() = Some(domain::comfy_runtime::RuntimeFailure {
                    kind: FailureKind::Termination,
                    exit_code: None,
                    message: "termination could not be verified".into(),
                });
                let close = CloseCoordinator::default();
                assert_eq!(
                    close
                        .prepare(
                            CloseAction::Exit,
                            &gate,
                            &Arc::new(ScanControl::default()),
                            &supervisor,
                            Path::new("root"),
                            async { unreachable!() }
                        )
                        .await,
                    Err(RuntimeError::NeedsStop)
                );
                assert!(close.exit_lease.lock().unwrap().is_none());
                assert!(gate.try_acquire().await.is_ok());
            }
        }
        // A successful Stop response alone cannot authorize exit while still running.
        let gate = TokioMaintenanceGate::new();
        let supervisor = Supervisor::new(&gate, Lifecycle::Running);
        assert!(
            CloseCoordinator::default()
                .prepare(
                    CloseAction::StopThenExit,
                    &gate,
                    &Arc::new(ScanControl::default()),
                    &supervisor,
                    Path::new("root"),
                    async { Ok(RuntimeStatus::default()) }
                )
                .await
                .is_err()
        );
        // Maintenance can win the interval between Stop and the final check.
        let close = CloseCoordinator::default();
        let maintenance = Mutex::new(None);
        let action = close
            .prepare(
                CloseAction::StopThenExit,
                &gate,
                &Arc::new(ScanControl::default()),
                &supervisor,
                Path::new("root"),
                async {
                    let lease = gate.acquire().await.unwrap();
                    *maintenance.lock().unwrap() = Some(lease);
                    supervisor.stopped(Ok(())).await
                },
            )
            .await;
        assert_eq!(action, Err(RuntimeError::Busy));
        assert!(close.exit_lease.lock().unwrap().is_none());
        assert_eq!(gate.try_acquire().await.err(), Some(GateError::Busy));
    }

    #[tokio::test]
    async fn close_during_maintenance_keeps_the_manager_open() {
        for work in [
            "node preparation",
            "hook",
            "environment work",
            "retained cleanup failure",
        ] {
            let gate = TokioMaintenanceGate::new();
            let lease = gate.acquire().await.unwrap();
            let retained = lease.retained();
            let lease = if work == "retained cleanup failure" {
                drop(lease);
                None
            } else {
                Some(lease)
            };
            let close = CloseCoordinator::default();
            let supervisor = Supervisor::new(&gate, Lifecycle::Stopped);
            let action = close
                .prepare(
                    CloseAction::Exit,
                    &gate,
                    &Arc::new(ScanControl::default()),
                    &supervisor,
                    Path::new("root"),
                    async { panic!("close must not stop/cancel {work}") },
                )
                .await;
            assert!(matches!(action, Err(RuntimeError::Busy)), "{work}");
            assert_eq!(
                MAINTENANCE_MESSAGE,
                "Maintenance is in progress. Wait for it to finish or cancel it before closing."
            );
            assert!(!close.headless(), "no window destruction for {work}");
            assert!(
                close.exit_lease.lock().unwrap().is_none(),
                "no exit for {work}"
            );
            assert_eq!(supervisor.inspections.load(Ordering::SeqCst), 0);
            drop(retained);
            drop(lease);
            assert!(
                gate.try_acquire().await.is_ok(),
                "refused close must not queue an exit"
            );
            assert!(close.exit_lease.lock().unwrap().is_none());
        }
    }

    #[tokio::test]
    async fn close_stops_an_active_scan_and_keeps_the_exit_lease_and_pause() {
        let gate = TokioMaintenanceGate::new();
        let scans = Arc::new(ScanControl::default());
        let lease = gate.acquire().await.unwrap();
        let activity = scans.begin(lease.as_ref()).unwrap();
        let token = activity.token().clone();
        let close = CloseCoordinator::default();
        let supervisor = Supervisor::new(&gate, Lifecycle::Stopped);

        let (action, scan) = tokio::join!(
            close.prepare(
                CloseAction::Exit,
                &gate,
                &scans,
                &supervisor,
                Path::new("root"),
                async { unreachable!() },
            ),
            async {
                while !token.is_cancelled() {
                    tokio::task::yield_now().await;
                }
                let result =
                    activity.finish::<()>(Err(application::custom_nodes::NodeAppError::Cancelled));
                drop(lease);
                result
            }
        );

        assert_eq!(action, Ok(CloseAction::Exit));
        assert!(matches!(
            scan,
            Err(application::custom_nodes::NodeAppError::Cancelled)
        ));
        assert!(token.is_cancelled());
        assert!(scans.closing());
        assert!(close.exit_lease.lock().unwrap().is_some());
        assert_eq!(gate.try_acquire().await.err(), Some(GateError::Busy));
    }

    #[tokio::test]
    async fn maintenance_with_a_queued_scan_refuses_close_without_waiting() {
        let gate = TokioMaintenanceGate::new();
        let scans = Arc::new(ScanControl::default());
        let maintenance = gate.acquire().await.unwrap();
        let (queued, waiting) = tokio::sync::oneshot::channel();
        let scan = {
            let gate = gate.clone();
            let scans = Arc::clone(&scans);
            tokio::spawn(async move {
                queued.send(()).unwrap();
                let lease = gate.acquire().await.unwrap();
                let activity = scans.begin(lease.as_ref()).unwrap();
                assert!(!activity.token().is_cancelled());
                activity.finish(Ok(())).unwrap();
            })
        };
        waiting.await.unwrap();
        let close = CloseCoordinator::default();
        let supervisor = Supervisor::new(&gate, Lifecycle::Stopped);
        let began = std::time::Instant::now();

        let action = close
            .prepare(
                CloseAction::Exit,
                &gate,
                &scans,
                &supervisor,
                Path::new("root"),
                async { unreachable!() },
            )
            .await;

        assert_eq!(action, Err(RuntimeError::Busy));
        assert!(began.elapsed() < SCAN_STOP_WAIT / 2);
        assert!(!scans.closing());
        assert!(!scan.is_finished());
        assert!(close.exit_lease.lock().unwrap().is_none());
        drop(maintenance);
        scan.await.unwrap();
        assert!(gate.try_acquire().await.is_ok());
    }

    #[tokio::test]
    async fn a_scan_that_cannot_finish_in_time_refuses_close_and_resumes_scans() {
        let gate = TokioMaintenanceGate::new();
        let scans = Arc::new(ScanControl::default());
        let lease = gate.acquire().await.unwrap();
        let activity = scans.begin(lease.as_ref()).unwrap();
        let token = activity.token().clone();
        let close = CloseCoordinator::default();
        let supervisor = Supervisor::new(&gate, Lifecycle::Stopped);
        let began = std::time::Instant::now();

        let action = close
            .prepare(
                CloseAction::Exit,
                &gate,
                &scans,
                &supervisor,
                Path::new("root"),
                async { unreachable!() },
            )
            .await;

        assert_eq!(action, Err(RuntimeError::Busy));
        assert!(began.elapsed() >= SCAN_STOP_WAIT);
        assert!(token.is_cancelled());
        assert!(!scans.closing());
        assert!(close.exit_lease.lock().unwrap().is_none());
        assert_eq!(supervisor.inspections.load(Ordering::SeqCst), 0);
        assert!(matches!(
            activity.finish::<()>(Err(application::custom_nodes::NodeAppError::Cancelled)),
            Err(application::custom_nodes::NodeAppError::Cancelled)
        ));
        drop(lease);
        let lease = gate.acquire().await.unwrap();
        let next = scans.begin(lease.as_ref()).unwrap();
        assert!(!next.token().is_cancelled());
        assert!(token.is_cancelled());
        next.finish(Ok(())).unwrap();
    }

    #[tokio::test]
    async fn a_runtime_refusal_leaves_later_scans_working() {
        let gate = TokioMaintenanceGate::new();
        let scans = Arc::new(ScanControl::default());
        let supervisor = Supervisor::new(&gate, Lifecycle::Stopped);
        *supervisor.inventory.lock().unwrap() = Ok(InventoryState::OwnedRunning);
        let close = CloseCoordinator::default();

        assert_eq!(
            close
                .prepare(
                    CloseAction::Exit,
                    &gate,
                    &scans,
                    &supervisor,
                    Path::new("root"),
                    async { unreachable!() },
                )
                .await,
            Err(RuntimeError::NeedsStop)
        );

        assert!(!scans.closing());
        let lease = gate.acquire().await.unwrap();
        let activity = scans.begin(lease.as_ref()).unwrap();
        assert!(!activity.token().is_cancelled());
        activity.finish(Ok(())).unwrap();
    }

    #[tokio::test]
    async fn a_concurrent_close_returns_exit_when_the_other_close_reserved_it() {
        struct DelayedGate {
            gate: TokioMaintenanceGate,
            entered: tokio::sync::Notify,
            resume: tokio::sync::Notify,
        }

        #[async_trait::async_trait]
        impl MaintenanceGate for DelayedGate {
            async fn acquire(&self) -> Result<Box<dyn MaintenanceLease>, GateError> {
                self.gate.acquire().await
            }

            async fn try_acquire(&self) -> Result<Box<dyn MaintenanceLease>, GateError> {
                self.entered.notify_one();
                self.resume.notified().await;
                self.gate.try_acquire().await
            }

            async fn acquire_within(
                &self,
                wait: std::time::Duration,
            ) -> Result<Box<dyn MaintenanceLease>, GateError> {
                self.gate.acquire_within(wait).await
            }
        }

        let gate = TokioMaintenanceGate::new();
        let delayed = DelayedGate {
            gate: gate.clone(),
            entered: tokio::sync::Notify::new(),
            resume: tokio::sync::Notify::new(),
        };
        let scans = Arc::new(ScanControl::default());
        let supervisor = Supervisor::new(&gate, Lifecycle::Stopped);
        let close = CloseCoordinator::default();
        let (first, second) = tokio::join!(
            async {
                delayed.entered.notified().await;
                let result = close
                    .prepare(
                        CloseAction::Exit,
                        &gate,
                        &scans,
                        &supervisor,
                        Path::new("root"),
                        async { unreachable!() },
                    )
                    .await;
                delayed.resume.notify_one();
                result
            },
            close.prepare(
                CloseAction::Exit,
                &delayed,
                &scans,
                &supervisor,
                Path::new("root"),
                async { unreachable!() },
            )
        );

        assert_eq!(first, Ok(CloseAction::Exit));
        assert_eq!(second, Ok(CloseAction::Exit));
        assert!(scans.closing());
        assert!(close.exit_lease.lock().unwrap().is_some());
        assert_eq!(supervisor.inspections.load(Ordering::SeqCst), 1);
        assert_eq!(gate.try_acquire().await.err(), Some(GateError::Busy));
    }

    #[tokio::test]
    async fn stop_then_exit_pauses_scans_before_stopping_without_holding_the_gate() {
        let gate = TokioMaintenanceGate::new();
        let scans = Arc::new(ScanControl::default());
        let supervisor = Supervisor::new(&gate, Lifecycle::Running);
        let close = CloseCoordinator::default();

        let action = close
            .prepare(
                CloseAction::StopThenExit,
                &gate,
                &scans,
                &supervisor,
                Path::new("root"),
                async {
                    assert!(scans.closing());
                    let lease = gate.acquire().await.unwrap();
                    assert!(scans.begin(lease.as_ref()).is_none());
                    drop(lease);
                    supervisor.stopped(Ok(())).await
                },
            )
            .await;

        assert_eq!(action, Ok(CloseAction::Exit));
        assert!(scans.closing());
        assert!(close.exit_lease.lock().unwrap().is_some());
    }

    #[tokio::test]
    async fn asking_and_keeping_the_runtime_headless_leave_scans_unpaused() {
        for action in [CloseAction::Ask, CloseAction::KeepRunningHeadless] {
            let gate = TokioMaintenanceGate::new();
            let scans = Arc::new(ScanControl::default());
            let supervisor = Supervisor::new(&gate, Lifecycle::Running);
            *supervisor.inventory.lock().unwrap() = Ok(InventoryState::OwnedRunning);
            supervisor.require_gate.store(false, Ordering::SeqCst);

            assert_eq!(
                CloseCoordinator::default()
                    .prepare(
                        action,
                        &gate,
                        &scans,
                        &supervisor,
                        Path::new("root"),
                        async { unreachable!() },
                    )
                    .await,
                Ok(action)
            );
            assert!(!scans.closing());
        }
    }

    #[tokio::test]
    async fn exit_lease_prevents_new_maintenance_before_process_exit() {
        let gate = TokioMaintenanceGate::new();
        let supervisor = Supervisor::new(&gate, Lifecycle::Stopped);
        let close = Arc::new(CloseCoordinator::default());
        assert_eq!(
            close
                .prepare(
                    CloseAction::Exit,
                    &gate,
                    &Arc::new(ScanControl::default()),
                    &supervisor,
                    Path::new("root"),
                    async { unreachable!() }
                )
                .await
                .unwrap(),
            CloseAction::Exit
        );
        assert_eq!(gate.try_acquire().await.err(), Some(GateError::Busy));
        assert!(
            tokio::time::timeout(std::time::Duration::from_millis(30), gate.acquire())
                .await
                .is_err()
        );
        // Repeated exit events keep the original lease through actual process teardown.
        assert_eq!(
            close
                .prepare(
                    CloseAction::Exit,
                    &gate,
                    &Arc::new(ScanControl::default()),
                    &supervisor,
                    Path::new("root"),
                    async { unreachable!() }
                )
                .await
                .unwrap(),
            CloseAction::Exit
        );
        assert_eq!(gate.try_acquire().await.err(), Some(GateError::Busy));
        drop(close);
        assert!(gate.try_acquire().await.is_ok());
    }

    #[tokio::test]
    async fn stale_close_choice_cannot_bypass_maintenance() {
        for action in [CloseAction::StopThenExit, CloseAction::KeepRunningHeadless] {
            let gate = TokioMaintenanceGate::new();
            let supervisor = Supervisor::new(&gate, Lifecycle::Running);
            let close = CloseCoordinator::default();
            let request = close.open_request();
            // The runtime stopped and maintenance began while the dialog was open.
            *supervisor.lifecycle.lock().unwrap() = Lifecycle::Stopped;
            let lease = gate.acquire().await.unwrap();
            assert!(close.resolve(&request));
            assert!(matches!(
                close
                    .prepare(
                        action,
                        &gate,
                        &Arc::new(ScanControl::default()),
                        &supervisor,
                        Path::new("root"),
                        async { panic!("stale response must not stop maintenance") }
                    )
                    .await,
                Err(RuntimeError::Busy)
            ));
            assert!(!close.headless());
            assert!(close.exit_lease.lock().unwrap().is_none());
            drop(lease);
        }
        // The headless-stop exit uses the same guard and restores the manager on refusal.
        let gate = TokioMaintenanceGate::new();
        let supervisor = Supervisor::new(&gate, Lifecycle::Stopped);
        let close = CloseCoordinator::default();
        close.set_headless(true);
        let _lease = gate.acquire().await.unwrap();
        assert!(matches!(
            close
                .prepare(
                    CloseAction::Exit,
                    &gate,
                    &Arc::new(ScanControl::default()),
                    &supervisor,
                    Path::new("root"),
                    async { unreachable!() }
                )
                .await,
            Err(RuntimeError::Busy)
        ));
        assert!(close.exit_lease.lock().unwrap().is_none());
    }

    #[tokio::test]
    async fn a_supervised_running_runtime_keeps_the_headless_behavior() {
        let gate = TokioMaintenanceGate::new();
        let supervisor = Supervisor::new(&gate, Lifecycle::Running);
        *supervisor.inventory.lock().unwrap() = Ok(InventoryState::OwnedRunning);
        supervisor.require_gate.store(false, Ordering::SeqCst);
        assert_eq!(
            CloseCoordinator::default()
                .prepare(
                    CloseAction::KeepRunningHeadless,
                    &gate,
                    &Arc::new(ScanControl::default()),
                    &supervisor,
                    Path::new("root"),
                    async { unreachable!() }
                )
                .await
                .unwrap(),
            CloseAction::KeepRunningHeadless
        );
    }

    #[tokio::test]
    async fn recovery_close_holds_the_same_gate_through_exit() {
        let gate = TokioMaintenanceGate::new();
        let close = CloseCoordinator::default();
        let lease = gate.acquire().await.unwrap();
        assert_eq!(close.prepare_recovery(&gate).await, Err(RuntimeError::Busy));
        assert!(close.exit_lease.lock().unwrap().is_none());
        drop(lease);
        assert_eq!(close.prepare_recovery(&gate).await, Ok(CloseAction::Exit));
        assert_eq!(gate.try_acquire().await.err(), Some(GateError::Busy));
        assert_eq!(close.prepare_recovery(&gate).await, Ok(CloseAction::Exit));
    }

    #[test]
    fn the_verbatim_prefix_is_stripped_before_the_file_manager_opens_a_path() {
        for (path, expected) in [
            (
                r"\\?\C:\Users\me\ComfyUI\output",
                r"C:\Users\me\ComfyUI\output",
            ),
            (r"\\?\UNC\server\share\ComfyUI", r"\\server\share\ComfyUI"),
            (r"C:\Users\me\ComfyUI", r"C:\Users\me\ComfyUI"),
            (r"\\server\share\ComfyUI", r"\\server\share\ComfyUI"),
            ("/home/me/ComfyUI/output", "/home/me/ComfyUI/output"),
        ] {
            assert_eq!(
                without_verbatim_prefix(Path::new(path)),
                PathBuf::from(expected),
                "{path}"
            );
        }
    }
}
