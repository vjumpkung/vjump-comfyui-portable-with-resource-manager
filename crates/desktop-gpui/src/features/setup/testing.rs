//! Composition and fixtures for the setup view tests: a backend in recovery mode, which refuses
//! every setup command, and a status the test chooses.

use std::{path::PathBuf, sync::Arc, time::Duration};

use application::settings::{
    CredentialBackend, CredentialPresence, CredentialStore, CredentialStoreError,
    PendingCredentialRef,
};
use async_trait::async_trait;
use domain::settings::CredentialKind;
use gpui_kit::{Global, TestAppContext, WindowHandle, base::Root, size, test::TestWindowExt as _};
use presentation::{
    picker::FilePicker,
    state::{AppState, RecoveryInfo},
};

use super::*;

struct Offline;

#[async_trait]
impl FilePicker for Offline {
    async fn pick_folder(&self, _: Option<String>) -> Option<PathBuf> {
        unreachable!("tests never open a native dialog")
    }
    async fn pick_file(&self, _: Option<String>, _: Vec<String>) -> Option<PathBuf> {
        unreachable!("tests never open a native dialog")
    }
}

#[async_trait]
impl CredentialStore for Offline {
    async fn commit(
        &self,
        _: CredentialKind,
        _: PendingCredentialRef,
    ) -> Result<(), CredentialStoreError> {
        unreachable!()
    }
    async fn clear(&self, _: CredentialKind) -> Result<(), CredentialStoreError> {
        unreachable!()
    }
    async fn status(&self, _: CredentialKind) -> Result<CredentialPresence, CredentialStoreError> {
        Ok(CredentialPresence::NotSet)
    }
    fn backend(&self) -> CredentialBackend {
        CredentialBackend::SessionMemory
    }
}

/// Keeps the status store polling for the whole test, so that no view restarts it.
struct Consumer;

struct Held(#[allow(dead_code)] Entity<Consumer>);

impl Global for Held {}

/// Installs the app with `status` as what the status store shows.
pub(super) fn install(cx: &mut TestAppContext, status: SetupStatusDto) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        crate::init(cx);
        let state = AppState::new(
            Err(RecoveryInfo {
                code: "root_missing".into(),
                message: "offline".into(),
                root: None,
            }),
            Arc::new(Offline),
            Default::default(),
            Arc::new(Offline),
            PathBuf::new(),
        );
        Backend::install(Arc::new(state), cx);
        Stores::install(cx);
    });
    let consumer = cx.new(|cx| {
        SetupStatusStore::acquire(cx);
        Consumer
    });
    cx.update(|cx| cx.set_global(Held(consumer)));
    // The first answer of the offline backend must arrive before the fixture replaces it.
    for _ in 0..400 {
        cx.run_until_parked();
        if cx.read(|cx| Stores::global(cx).setup_status.read(cx).data().is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    replace(cx, status);
}

/// Shows a new status, as a command or the next poll would.
pub(super) fn replace(cx: &mut TestAppContext, status: SetupStatusDto) {
    cx.update(|cx| {
        let store = Stores::global(cx).setup_status.clone();
        store.update(cx, |store, cx| store.replace(status, cx));
    });
    cx.run_until_parked();
}

/// A window tall enough that nothing in the view needs scrolling.
pub(super) fn open<V: Render>(
    cx: &mut TestAppContext,
    build: impl FnOnce(&mut Window, &mut Context<V>) -> V,
) -> (WindowHandle<Root>, Entity<V>) {
    let mut view = None;
    let window = cx.add_window(|w, cx| {
        let entity = cx.new(|cx| build(w, cx));
        view = Some(entity.clone());
        Root::new(entity, w, cx)
    });
    cx.simulate_window_resize(window.into(), size(px(1200.), px(2600.)));
    cx.run_until_parked();
    (window, view.expect("the window built its view"))
}

/// Runs `f` against a freshly drawn frame.
pub(super) fn frame<R>(
    cx: &mut TestAppContext,
    window: WindowHandle<Root>,
    f: impl FnOnce(&mut Window, &mut App) -> R,
) -> R {
    cx.run_until_parked();
    cx.update_window(window.into(), |_, w, cx| {
        w.render_frame(cx);
        f(w, cx)
    })
    .expect("the test window is open")
}

pub(super) fn refresh() -> Callback {
    Rc::new(|_, _| {})
}

pub(super) fn setup_status() -> SetupStatusDto {
    SetupStatusDto {
        phase: SetupPhaseDto::NeedsSetup,
        recovery: None,
        install_root: "D:/Comfy".into(),
        root_source: RootSourceDto::Default,
        active_env: None,
        run: None,
        draft: None,
    }
}

pub(super) fn environment() -> EnvironmentSummaryDto {
    EnvironmentSummaryDto {
        id: "env-selected".into(),
        path: "D:/Comfy/envs/selected".into(),
        ownership: OwnershipDto::AppOwned,
        source: PythonSourceKindDto::Managed,
        python_version: "3.13.16".into(),
        profile_id: "default".into(),
        profile_revision: 1,
        state: EnvStateDto::Verified,
        pins: vec![],
        verification: None,
    }
}

pub(super) fn profile(id: &str) -> ProfileDto {
    ProfileDto {
        id: id.into(),
        revision: 1,
        label: format!("Python 3.13 / {id}"),
        status: ProfileStatusDto::Stable,
        recommended: true,
        os: OsDto::Windows,
        python: "3.13.16".into(),
        torch: TorchDto {
            torch: "2.14.1".into(),
            torchvision: "0.29.1".into(),
            torchaudio: Some("2.14.1".into()),
            cuda: "cu130".into(),
        },
        triton: "triton-windows==3.8.0".into(),
        min_driver_cuda: "13.0".into(),
        min_compute_capability: "8.0".into(),
        estimated_install_bytes: 20. * 1024. * 1024. * 1024.,
        estimate_calibrated: true,
        enabled: true,
        reasons: vec![],
        provenance: vec!["Verified fixture".into()],
        accelerators: vec![],
    }
}

pub(super) fn hardware() -> HardwareDto {
    HardwareDto {
        gpu_status: GpuStatusDto::Detected,
        gpus: vec![],
        driver_version: Some("591".into()),
        driver_cuda: Some("13.1".into()),
        os: OsDto::Windows,
        os_version: "11".into(),
        install_volume_free_bytes: None,
        env_volume_free_bytes: None,
        env_on_separate_volume: false,
        long_paths_enabled: Some(true),
    }
}

pub(super) fn node(id: &str, unavailable: Option<&str>) -> CuratedNodeDto {
    CuratedNodeDto {
        id: id.into(),
        name: format!("Fixture {id}"),
        repository: format!("https://example.com/{id}.git"),
        provenance: "Fixture".into(),
        unavailable: unavailable.map(Into::into),
    }
}

pub(super) fn run_snapshot(status: RunStatusDto) -> RunSnapshotDto {
    RunSnapshotDto {
        id: "run-1".into(),
        mode: SetupModeDto::FirstRun,
        status,
        profile_id: "default".into(),
        target_env_id: "env-candidate".into(),
        steps: vec![StepDto {
            step: "manager".into(),
            number: 10,
            label: "Install Manager".into(),
            policy: StepPolicyDto::Optional,
            status: StepStatusDto::Failed,
            attempts: 1,
            message: None,
        }],
        failure: None,
        cancel_requested: false,
        activation_phase: "none".into(),
        curated: vec![],
        curated_reviews: vec![],
        created_at: "now".into(),
        updated_at: "now".into(),
    }
}

pub(super) fn failure(commit: Option<char>) -> StepFailureDto {
    StepFailureDto {
        step: "manager".into(),
        kind: FailureKindDto::ConsentRequired,
        message: "Source consent required".into(),
        command: None,
        exit_code: None,
        tail: vec!["sanitized tail".into()],
        consent: commit.map(|c| ConsentDto {
            source: "https://github.com/Comfy-Org/ComfyUI-Manager.git".into(),
            commit: c.to_string().repeat(40),
        }),
        can_skip: true,
    }
}
