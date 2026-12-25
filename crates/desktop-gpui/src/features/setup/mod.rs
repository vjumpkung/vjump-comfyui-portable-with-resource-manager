//! `features/setup`: the setup wizard and the rebuild view. The app frames them and picks
//! which one shows; the status they display is `SetupStatusStore::data`.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Div, Entity, FontWeight, Role, SharedString, TestSupportExt as _,
    Window, div, px, relative,
};
use presentation::{
    commands::env,
    ipc::{
        env_dto::*,
        error::IpcError,
        node_dto::{CommitInput, PlanReviewDto},
    },
};
use serde_json::{Value, json};

use crate::shared::{
    backend::{Backend, channel_sink},
    callbacks::{Callback, Callback1},
    format::bytes,
    i18n::{Value as TranslationValue, t, tf, without_breaks},
    stores::{SettingsStore, SetupStatusStore, Stores},
    theme::{MONO_FONT, PaletteExt as _},
    ui::*,
};

mod parts;
mod rebuild;
mod run;
#[cfg(test)]
mod testing;
mod wizard;
use parts::*;
pub use rebuild::{RebuildSetup, RebuildSetupProps};
use run::Run;
pub use wizard::SetupWizard;

/// The curated node plans a setup run asks the user to approve.
#[derive(Clone)]
pub struct CuratedReviewProps {
    pub plans: Vec<PlanReviewDto>,
    pub busy: bool,
    pub on_commit: Callback1<Vec<CommitInput>>,
    pub on_close: Callback,
    pub on_cancel: Option<Callback>,
    pub notice: Option<SharedString>,
}

/// Renders the review; the app supplies it so that setup does not reach into custom nodes.
pub type RenderCuratedReview = Rc<dyn Fn(CuratedReviewProps, &mut Window, &mut App) -> AnyElement>;

/// Renders the language field of the wizard; the argument disables it.
pub type LanguageControl = Rc<dyn Fn(bool, &mut Window, &mut App) -> AnyElement>;

/// The wizard the user asked for. Without one it opened because setup is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WizardRequest {
    pub mode: SetupModeDto,
    pub resume: bool,
}

/// Whether a run can be picked up again.
pub fn resumable(status: &SetupStatusDto) -> bool {
    status.run.as_ref().is_some_and(|run| {
        matches!(
            run.status,
            RunStatusDto::Registered
                | RunStatusDto::Running
                | RunStatusDto::Failed
                | RunStatusDto::Interrupted
        )
    })
}

#[derive(Clone)]
pub struct SetupWizardProps {
    pub request: Option<WizardRequest>,
    pub on_close: Callback,
    pub refresh: Callback,
    pub render_curated_review: RenderCuratedReview,
    pub language_control: LanguageControl,
}

impl SetupWizardProps {
    /// The `mode` and `resume` of the web component, which follow the status while the
    /// wizard was not requested.
    pub fn mode_and_resume(&self, status: &SetupStatusDto) -> (SetupModeDto, bool) {
        if let Some(request) = self.request {
            return (request.mode, request.resume);
        }
        let resume = resumable(status);
        let mode = status
            .run
            .as_ref()
            .filter(|_| resume)
            .map_or(SetupModeDto::FirstRun, |run| run.mode);
        (mode, resume)
    }
}

fn status(cx: &App) -> SetupStatusDto {
    Stores::global(cx)
        .setup_status
        .read(cx)
        .data()
        .expect("workspace waits for setup status")
        .clone()
}

fn mode_title(mode: SetupModeDto) -> &'static str {
    match mode {
        SetupModeDto::FirstRun => "setup.mode.firstRun",
        SetupModeDto::Repair => "setup.mode.repair",
        SetupModeDto::ChangeTorch => "setup.mode.changeTorch",
        SetupModeDto::ChangePython => "setup.mode.changePython",
        SetupModeDto::SwitchVenv => "setup.mode.switchVenv",
        SetupModeDto::Rebuild => "setup.mode.rebuild",
    }
}
