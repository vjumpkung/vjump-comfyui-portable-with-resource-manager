//! `features/custom-nodes`: the installed nodes, the Comfy Registry, and every change to
//! them behind a reviewed plan.

mod actions;
mod chips;
mod details;
mod dialogs;
mod failure;
mod install;
mod model;
mod operations;
mod page;
mod progress;
mod registry;
mod review;
mod table;
mod update;
mod update_all;

use gpui_kit::SharedString;
use presentation::ipc::{
    comfy_dto::StartResultDto,
    node_dto::{CommitInput, PlanReviewDto},
};

use crate::shared::callbacks::{Action, Callback, Callback1};

pub use page::CustomNodesPage;
pub use review::review_dialog;

#[derive(Clone)]
pub struct CustomNodesPageProps {
    /// Opens the environment Repair flow.
    pub on_repair: Callback,
    pub on_stop_comfy: Action<()>,
    pub on_restart_comfy: Action<StartResultDto>,
    /// Opens the ComfyUI page, where launch options are resolved.
    pub on_open_comfy: Callback,
}

/// `review-dialog.tsx`: where all consent for running custom node code is given. The setup
/// wizard shows it too, through the callback the app hands it.
#[derive(Clone)]
pub struct ReviewDialogProps {
    pub title: SharedString,
    pub commit_label: SharedString,
    pub close_label: SharedString,
    /// Setup offers no "remember this source".
    pub allow_remember_source: bool,
    pub plans: Vec<PlanReviewDto>,
    pub busy: bool,
    pub on_commit: Callback1<Vec<CommitInput>>,
    pub on_close: Callback,
    pub on_cancel: Option<Callback>,
    /// A failure to show inside the dialog, because the page behind it is not reachable.
    pub notice: Option<SharedString>,
}
