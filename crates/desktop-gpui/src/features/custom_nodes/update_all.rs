//! `update-all-dialog.tsx`: prepares each eligible node one at a time, shows every exact
//! plan in the shared review, and applies it through one batch command. More than 128
//! targets run as successive reviewed groups. A partly executed batch is never replayed.

use std::{
    collections::{HashMap, VecDeque},
    rc::Rc,
};

use gpui_kit::{
    AnyElement, App, Context, SharedString, WeakEntity, Window,
    component::dialog::{DialogDescription, DialogFooter},
    div,
    prelude::*,
};
use presentation::{
    commands::nodes,
    ipc::{error::IpcError, node_dto::*},
};

use super::ReviewDialogProps;
use super::model::{FailureKind, MAX_BATCH, git_refusals, needs_reference, update_unavailable};
use super::progress::{Progress, ProgressRow, progress_table};
use super::{actions, chips, page::CustomNodesPage, review};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    theme::PaletteExt as _,
    ui::{Alert, BadgeVariant, Button, Lucide},
};

/// The cancellation key of a batch execution.
const UPDATE_ALL_KEY: &str = "update-all";
const NEEDS_TARGET: &str = "customNodes.reason.needsTarget";

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    #[default]
    Waiting,
    Preparing,
    Prepared,
    Applying,
    Skipped,
    PrepareFailed,
    Updated,
    Current,
    Failed,
    Cancelled,
    Discarded,
    NotRun,
}

impl Stage {
    /// Targets worth preparing again.
    fn retry(self) -> bool {
        !matches!(
            self,
            Self::Current | Self::Updated | Self::Skipped | Self::Applying
        )
    }

    fn unfinished(self) -> bool {
        matches!(self, Self::Waiting | Self::Preparing | Self::Prepared)
    }

    fn error(code: &str) -> Self {
        match code {
            "node_up_to_date" => Self::Current,
            "cancelled" => Self::Cancelled,
            _ => Self::Failed,
        }
    }

    fn chip(self, cx: &App) -> AnyElement {
        use BadgeVariant::{Accent, Default, Destructive, Muted};
        let (icon, variant, key) = match self {
            Self::Preparing => {
                return chips::spin_chip(t(cx, "customNodes.batch.status.preparing"), cx);
            }
            Self::Applying => {
                return chips::spin_chip(t(cx, "customNodes.batch.status.applying"), cx);
            }
            Self::Waiting => (Lucide::Clock, Muted, "customNodes.batch.status.waiting"),
            Self::Prepared => (Lucide::Clock, Muted, "common.prepared"),
            Self::Skipped => (Lucide::Ban, Muted, "common.skipped"),
            Self::PrepareFailed => (
                Lucide::CircleX,
                Destructive,
                "customNodes.batch.status.prepareFailed",
            ),
            Self::Updated => (Lucide::Check, Default, "customNodes.batch.status.updated"),
            Self::Current => (Lucide::Check, Muted, "customNodes.batch.status.upToDate"),
            Self::Failed => (Lucide::CircleX, Destructive, "common.failed"),
            Self::Cancelled => (Lucide::Square, Accent, "common.cancelled"),
            Self::Discarded => (Lucide::Trash2, Muted, "customNodes.batch.status.discarded"),
            Self::NotRun => (Lucide::Clock, Muted, "customNodes.batch.status.notRun"),
        };
        chips::chip(icon, variant, t(cx, key)).into_any_element()
    }
}

/// Stages by node, and which node each prepared plan belongs to.
#[derive(Default)]
struct Batch {
    stages: HashMap<String, Stage>,
    plans: HashMap<String, String>,
    repair: bool,
}

impl Batch {
    fn stage(&self, node: &str) -> Stage {
        self.stages.get(node).copied().unwrap_or_default()
    }

    /// A step that is not an outcome: the plan stays assigned.
    fn progress(&mut self, plan: &str, stage: Stage) {
        if let Some(node) = self.plans.get(plan) {
            self.stages.insert(node.clone(), stage);
        }
    }

    /// An outcome is taken once, by plan ID.
    fn result(&mut self, plan: &str, stage: Stage) -> Option<String> {
        let node = self.plans.remove(plan)?;
        self.stages.insert(node.clone(), stage);
        Some(node)
    }
}

/// Why a node ended up where it did.
enum Note {
    Skipped(Vec<&'static str>),
    Failed(actions::Text),
    Uncertain(actions::Text),
    CleanupPending,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Phase {
    Intro,
    Preparing,
    Review,
    Result,
}

/// Failures that would refuse every remaining node the same way.
fn global_refusal(code: &str) -> bool {
    matches!(
        code,
        "comfyui_running"
            | "maintenance_busy"
            | "node_operation_running"
            | "node_recovery_required"
            | "environment_not_usable"
            | "transport"
    )
}

/// Refused before anything ran: the review stays open so the same batch can be applied again.
fn before_run(code: &str) -> bool {
    FailureKind::of(code).keeps_review()
}

pub(super) struct UpdateAll {
    page: WeakEntity<CustomNodesPage>,
    nodes: Vec<InstalledNodeDto>,
    pub phase: Phase,
    batch: Batch,
    notes: HashMap<String, Note>,
    plans: Vec<PlanReviewDto>,
    groups: VecDeque<Vec<InstalledNodeDto>>,
    pub applying: bool,
    /// Position, group size and name of the node being prepared.
    preparing: Option<(usize, usize, String)>,
    stop_reason: Option<actions::Text>,
    refusal: Option<IpcError>,
    stopping_comfy: bool,
    cancel_requested: bool,
    stop_requested: bool,
    user_cancelled: bool,
    request_id: Option<String>,
    updated: usize,
}

impl UpdateAll {
    pub fn new(page: WeakEntity<CustomNodesPage>, nodes: Vec<InstalledNodeDto>) -> Self {
        Self {
            page,
            nodes,
            phase: Phase::Intro,
            batch: Batch::default(),
            notes: HashMap::new(),
            plans: Vec::new(),
            groups: VecDeque::new(),
            applying: false,
            preparing: None,
            stop_reason: None,
            refusal: None,
            stopping_comfy: false,
            cancel_requested: false,
            stop_requested: false,
            user_cancelled: false,
            request_id: None,
            updated: 0,
        }
    }

    fn set(&mut self, node: &str, stage: Stage, note: Option<Note>) {
        self.batch.stages.insert(node.to_string(), stage);
        match note {
            Some(note) => self.notes.insert(node.to_string(), note),
            None => self.notes.remove(node),
        };
    }

    fn mark_not_run(&mut self, targets: &[InstalledNodeDto]) {
        for node in targets {
            if self.batch.stage(&node.id).unfinished() {
                self.set(&node.id, Stage::NotRun, None);
            }
        }
    }

    fn stop_with(&mut self, message: actions::Text) {
        self.stop_requested = true;
        self.stop_reason = Some(message);
    }

    fn start(&mut self, targets: Vec<InstalledNodeDto>, cx: &mut Context<Self>) {
        if self.phase == Phase::Preparing || self.applying {
            return;
        }
        self.stop_requested = false;
        self.user_cancelled = false;
        self.stop_reason = None;
        self.batch.repair = false;
        self.batch.plans.clear();
        let mut eligible = Vec::new();
        for node in targets {
            match update_unavailable(&node, false) {
                Some(reason) => {
                    self.set(&node.id, Stage::Skipped, Some(Note::Skipped(vec![reason])))
                }
                None => {
                    self.set(&node.id, Stage::Waiting, None);
                    eligible.push(node);
                }
            }
        }
        self.groups = eligible.chunks(MAX_BATCH).map(<[_]>::to_vec).collect();
        self.next_group(cx);
    }

    fn next_group(&mut self, cx: &mut Context<Self>) {
        if self.stop_requested {
            let rest: Vec<_> = self.groups.drain(..).flatten().collect();
            self.mark_not_run(&rest);
        }
        let Some(group) = self.groups.pop_front() else {
            return self.finish(cx);
        };
        self.phase = Phase::Preparing;
        self.preparing = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let mut prepared = Vec::new();
            for (index, node) in group.iter().enumerate() {
                let Ok(status) = this.update(cx, |all, cx| {
                    if all.stop_requested {
                        all.mark_not_run(&group[index..]);
                        return None;
                    }
                    if !all.user_cancelled {
                        all.preparing = Some((index + 1, group.len(), node.name.clone()));
                    }
                    all.set(&node.id, Stage::Preparing, None);
                    cx.notify();
                    let node_id = node.id.clone();
                    Some(matches!(node.source, NodeSourceDto::Git { .. }).then(|| {
                        Backend::call(cx, move |s| async move {
                            nodes::node_git_status(&s, NodeIdInput { node_id }).await
                        })
                    }))
                }) else {
                    return;
                };
                let Some(status) = status else {
                    break;
                };
                if let Some(status) = status {
                    let status = status.await;
                    let Ok(proceed) = this.update(cx, |all, cx| {
                        cx.notify();
                        match status {
                            Ok(status) => {
                                let mut reasons = git_refusals(&status);
                                if reasons.is_empty() && needs_reference(&status) {
                                    reasons.push(NEEDS_TARGET);
                                }
                                let proceed = reasons.is_empty();
                                if !proceed {
                                    all.set(&node.id, Stage::Skipped, Some(Note::Skipped(reasons)));
                                }
                                proceed
                            }
                            Err(error) => {
                                let message = actions::Text::of(&error);
                                all.set(
                                    &node.id,
                                    Stage::PrepareFailed,
                                    Some(Note::Failed(message.clone())),
                                );
                                if global_refusal(&error.code) {
                                    all.stop_with(message);
                                }
                                false
                            }
                        }
                    }) else {
                        return;
                    };
                    if !proceed {
                        continue;
                    }
                }
                let Ok(task) = this.update(cx, |all, cx| {
                    let request_id = actions::request_id();
                    all.request_id = Some(request_id.clone());
                    let node_id = node.id.clone();
                    Backend::call(cx, move |s| async move {
                        nodes::node_prepare_update(
                            &s,
                            PrepareUpdateInput {
                                request_id,
                                node_id,
                                reference: None,
                            },
                        )
                        .await
                    })
                }) else {
                    return;
                };
                let result = task.await;
                let Ok(discard) = this.update(cx, |all, cx| {
                    all.request_id = None;
                    cx.notify();
                    match result {
                        Ok(plan) if all.stop_requested => {
                            all.set(&node.id, Stage::Cancelled, None);
                            Some(actions::cancel(plan.id, cx))
                        }
                        Ok(plan) => {
                            all.batch.plans.insert(plan.id.clone(), node.id.clone());
                            all.set(&node.id, Stage::Prepared, None);
                            prepared.push(plan);
                            None
                        }
                        Err(error) => {
                            let message = actions::Text::of(&error);
                            match Stage::error(&error.code) {
                                Stage::Current => all.set(&node.id, Stage::Current, None),
                                Stage::Cancelled => {
                                    all.set(&node.id, Stage::Cancelled, None);
                                    all.stop_requested = true;
                                }
                                _ => {
                                    all.set(
                                        &node.id,
                                        Stage::PrepareFailed,
                                        Some(Note::Failed(message.clone())),
                                    );
                                    if global_refusal(&error.code) {
                                        all.stop_with(message);
                                    }
                                }
                            }
                            None
                        }
                    }
                }) else {
                    return;
                };
                if let Some(discard) = discard {
                    let _ = discard.await;
                }
            }
            let _ = this.update(cx, |all, cx| {
                if all.user_cancelled {
                    all.discard_plans(prepared, cx);
                } else if prepared.is_empty() {
                    all.next_group(cx);
                } else {
                    all.plans = prepared;
                    all.refusal = None;
                    all.phase = Phase::Review;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Explicit discard of reviewed plans: nothing was applied, so the run ends here.
    fn discard_plans(&mut self, plans: Vec<PlanReviewDto>, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            for plan in &plans {
                let Ok(task) = this.update(cx, |_, cx| actions::cancel(plan.id.clone(), cx)) else {
                    return;
                };
                let _ = task.await;
            }
            let _ = this.update(cx, |all, cx| {
                for plan in &plans {
                    all.batch.result(&plan.id, Stage::Discarded);
                }
                all.stop_requested = true;
                all.next_group(cx);
            });
        })
        .detach();
    }

    fn discard(&mut self, cx: &mut Context<Self>) {
        if self.applying || self.phase != Phase::Review {
            return;
        }
        let plans = std::mem::take(&mut self.plans);
        cx.notify();
        self.discard_plans(plans, cx);
    }

    fn finish(&mut self, cx: &mut Context<Self>) {
        self.phase = Phase::Result;
        cx.notify();
        let updated = self.updated;
        let page = self.page.clone();
        // The page is not borrowed here: this entity is only updated from its own events.
        cx.defer(move |cx| {
            let _ = page.update(cx, |page, cx| {
                page.nodes.update(cx, |s, cx| s.refresh_state(cx));
                if updated > 0 {
                    page.note_result(updated, cx);
                    page.selected.clear();
                }
                cx.notify();
            });
        });
    }

    fn cancel_preparation(&mut self, cx: &mut Context<Self>) {
        self.stop_requested = true;
        self.user_cancelled = true;
        self.preparing = None;
        if let Some(request_id) = self.request_id.clone() {
            actions::cancel(request_id, cx).detach();
        }
        cx.notify();
    }

    fn request_cancel_apply(&mut self, cx: &mut Context<Self>) {
        self.stop_requested = true;
        self.cancel_requested = true;
        actions::cancel(UPDATE_ALL_KEY.into(), cx).detach();
        cx.notify();
    }

    fn commit(&mut self, items: Vec<CommitInput>, cx: &mut Context<Self>) {
        // Only the exact reviewed bindings, all of them, may be applied.
        if self.applying
            || items.is_empty()
            || items.len() != self.plans.len()
            || items
                .iter()
                .zip(&self.plans)
                .any(|(i, p)| i.binding != p.binding || i.plan_id != p.id)
        {
            return;
        }
        self.cancel_requested = false;
        self.applying = true;
        self.refusal = None;
        for plan in &self.plans {
            self.batch.progress(&plan.id, Stage::Applying);
        }
        cx.notify();
        let task = Backend::call(cx, move |s| async move {
            nodes::node_update_all(&s, UpdateAllInput { items }).await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |all, cx| {
                all.applying = false;
                cx.notify();
                match result {
                    Ok(batch) => all.applied(batch),
                    Err(error) if before_run(&error.code) => {
                        for plan in &all.plans {
                            all.batch.progress(&plan.id, Stage::Prepared);
                        }
                        all.refusal = Some(error);
                        return;
                    }
                    // The outcome is uncertain: never replay, prepare again after a refresh.
                    Err(error) => {
                        let message = actions::Text::of(&error);
                        for plan in std::mem::take(&mut all.plans) {
                            if let Some(node) = all.batch.result(&plan.id, Stage::Failed) {
                                all.notes.insert(node, Note::Uncertain(message.clone()));
                            }
                        }
                        all.stop_with(message);
                    }
                }
                all.next_group(cx);
            });
        })
        .detach();
    }

    fn applied(&mut self, batch: BatchOutcomeDto) {
        for item in batch.items {
            match (item.outcome, item.error) {
                (Some(outcome), _) => {
                    if let Some(node) = self.batch.result(&item.plan_id, Stage::Updated) {
                        self.updated += 1;
                        if outcome.cleanup_pending {
                            self.notes.insert(node, Note::CleanupPending);
                        }
                    }
                }
                (None, error) => {
                    let code = error.as_ref().map_or("", |e| e.code.as_str());
                    let stage = Stage::error(code);
                    if let Some(node) = self.batch.result(&item.plan_id, stage) {
                        if stage == Stage::Cancelled {
                            self.stop_requested = true;
                        }
                        if stage == Stage::Failed {
                            let message = error.as_ref().map_or(
                                actions::Text::Key("customNodes.batch.incomplete"),
                                actions::Text::of,
                            );
                            self.notes.insert(node, Note::Failed(message));
                        }
                    }
                }
            }
        }
        for plan in std::mem::take(&mut self.plans) {
            self.batch.result(&plan.id, Stage::NotRun);
        }
        if batch.stopped_for_repair {
            self.batch.repair = true;
            self.stop_with(actions::Text::Key("customNodes.batch.repairStop"));
        }
    }

    fn stop_comfy(&mut self, cx: &mut Context<Self>) {
        let Ok(stop) = self
            .page
            .read_with(cx, |page, _| page.props.on_stop_comfy.clone())
        else {
            return;
        };
        self.stopping_comfy = true;
        let task = stop(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |all, cx| {
                all.stopping_comfy = false;
                all.refusal = result.err();
                cx.notify();
            });
        })
        .detach();
    }

    pub fn title(&self, cx: &App) -> SharedString {
        match self.phase {
            Phase::Result => t(cx, "customNodes.batch.results"),
            Phase::Review if self.plans.len() > 1 => tf(
                cx,
                "customNodes.review.updates",
                &[("count", self.plans.len().into())],
            ),
            Phase::Review => t(cx, "customNodes.review.plan"),
            _ => t(cx, "customNodes.batch.title"),
        }
    }

    /// The second dialog, on top of the review while the batch is applied.
    pub fn progress(&self, cx: &App) -> Progress {
        Progress {
            title: tf(
                cx,
                "customNodes.updateProgress.batchTitle",
                &[("count", self.plans.len().into())],
            ),
            description: t(cx, "customNodes.updateProgress.batchRunning"),
            nodes: self.plans.iter().map(|p| p.name.clone().into()).collect(),
            preparing: false,
            cancel_requested: self.cancel_requested,
            result: None,
        }
    }

    pub fn cancel_apply(&mut self, cx: &mut Context<Self>) {
        self.request_cancel_apply(cx);
    }

    /// Dismissal of the dialog by the user.
    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Review => self.discard(cx),
            Phase::Intro | Phase::Result => {
                let _ = self.page.update(cx, |page, cx| {
                    page.update_all = None;
                    cx.notify();
                });
            }
            Phase::Preparing => {}
        }
    }

    fn describe(&self, node: &str, stage: Stage, cx: &App) -> Option<SharedString> {
        let note = self.notes.get(node);
        match (stage, note) {
            (Stage::Skipped, Some(Note::Skipped(reasons))) => Some(
                reasons
                    .iter()
                    .map(|key| t(cx, key).to_string())
                    .collect::<Vec<_>>()
                    .join(" ")
                    .into(),
            ),
            (Stage::PrepareFailed | Stage::Failed, Some(Note::Failed(message))) => {
                Some(message.get(cx))
            }
            (Stage::Failed, Some(Note::Uncertain(message))) => Some(tf(
                cx,
                "customNodes.batch.uncertain",
                &[("error", message.get(cx).into())],
            )),
            (Stage::Updated, Some(Note::CleanupPending)) => {
                Some(t(cx, "customNodes.batch.cleanupHint"))
            }
            (Stage::Current, _) => Some(t(cx, "customNodes.batch.upToDateHint")),
            (Stage::Cancelled, _) => Some(t(cx, "customNodes.batch.cancelledHint")),
            (Stage::Discarded, _) => Some(t(cx, "customNodes.batch.discardedHint")),
            (Stage::NotRun, _) => Some(t(cx, "customNodes.batch.notRunHint")),
            _ => None,
        }
    }

    fn count(&self, stage: Stage) -> usize {
        self.nodes
            .iter()
            .filter(|n| self.batch.stage(&n.id) == stage)
            .count()
    }

    fn review_content(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let notice = self.refusal.as_ref().map(|error| {
            let stopping = self.stopping_comfy;
            let mut alert = Alert::destructive()
                .title(t(cx, "customNodes.batch.refusedTitle"))
                .child(actions::Text::of(error).get(cx))
                .child(t(cx, "customNodes.batch.retryHint"));
            if FailureKind::of(&error.code) == FailureKind::ComfyuiRunning {
                alert = alert.child(
                    div().mt_3().flex().child(
                        Button::new("batch-stop-comfy")
                            .sm()
                            .label(t(
                                cx,
                                if stopping {
                                    "customNodes.stoppingComfy"
                                } else {
                                    "customNodes.stopComfy"
                                },
                            ))
                            .disabled(stopping)
                            .on_click(cx.listener(|all, _, _, cx| all.stop_comfy(cx))),
                    ),
                );
            }
            alert.into_any_element()
        });
        let (commit, close, cancel) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        review::review_body(
            ReviewDialogProps {
                title: self.title(cx),
                commit_label: t(cx, "customNodes.review.apply"),
                close_label: t(cx, "customNodes.review.discard"),
                allow_remember_source: true,
                plans: self.plans.clone(),
                busy: self.applying,
                on_commit: Rc::new(move |items, _, cx| {
                    let _ = commit.update(cx, |all, cx| all.commit(items, cx));
                }),
                on_close: Rc::new(move |_, cx| {
                    let _ = close.update(cx, |all, cx| all.discard(cx));
                }),
                on_cancel: self.applying.then(|| {
                    Rc::new(move |_: &mut Window, cx: &mut App| {
                        let _ = cancel.update(cx, |all, cx| all.request_cancel_apply(cx));
                    }) as crate::shared::callbacks::Callback
                }),
                notice: None,
            },
            notice,
            window,
            cx,
        )
    }
}

impl Render for UpdateAll {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.phase == Phase::Review {
            return self.review_content(window, cx);
        }
        let p = *cx.palette();
        let eligible = self
            .nodes
            .iter()
            .filter(|n| update_unavailable(n, false).is_none())
            .count();
        let description: SharedString = match self.phase {
            Phase::Intro => tf(
                cx,
                if eligible > MAX_BATCH {
                    "customNodes.batch.introGroups"
                } else {
                    "customNodes.batch.intro"
                },
                &[
                    ("count", eligible.into()),
                    ("total", self.nodes.len().into()),
                    ("max", MAX_BATCH.into()),
                ],
            ),
            Phase::Preparing if self.user_cancelled => t(cx, "customNodes.batch.cancelling"),
            Phase::Preparing => match &self.preparing {
                Some((current, total, name)) => tf(
                    cx,
                    "customNodes.batch.preparingProgress",
                    &[
                        ("current", (*current).into()),
                        ("total", (*total).into()),
                        ("name", name.into()),
                    ],
                ),
                None => SharedString::default(),
            },
            _ => t(cx, "customNodes.batch.resultHint"),
        };

        let mut body = div()
            .flex()
            .flex_col()
            .gap_3()
            .min_w_0()
            .text_sm()
            .child(DialogDescription::new().child(description));
        if self.phase == Phase::Result
            && let Some(reason) = &self.stop_reason
        {
            body = body.child(
                Alert::new()
                    .title(t(cx, "customNodes.batch.earlyStop"))
                    .description(reason.get(cx)),
            );
        }
        if self.phase != Phase::Intro {
            let rows = self
                .nodes
                .iter()
                .map(|node| {
                    let stage = self.batch.stage(&node.id);
                    ProgressRow {
                        name: node.name.clone().into(),
                        note: self.describe(&node.id, stage, cx),
                        status: stage.chip(cx),
                    }
                })
                .collect();
            body = body.child(progress_table(rows, window, cx));
        }
        if self.phase == Phase::Result {
            body = body.child(div().text_color(p.muted_foreground).child(tf(
                cx,
                "customNodes.batch.summary",
                &[
                    ("updated", self.count(Stage::Updated).into()),
                    ("current", self.count(Stage::Current).into()),
                    ("skipped", self.count(Stage::Skipped).into()),
                    (
                        "failed",
                        (self.count(Stage::PrepareFailed) + self.count(Stage::Failed)).into(),
                    ),
                    ("notRun", self.count(Stage::NotRun).into()),
                ],
            )));
        }

        let close = |id: &'static str, key: &'static str, cx: &mut Context<Self>| {
            Button::new(id)
                .label(t(cx, key))
                .on_click(cx.listener(|all, _, _, cx| all.dismiss(cx)))
        };
        let mut footer = DialogFooter::new();
        match self.phase {
            Phase::Intro => {
                footer = footer
                    .child(close("batch-cancel", "common.cancel", cx).outline())
                    .child(
                        Button::new("batch-prepare")
                            .label(tf(
                                cx,
                                "customNodes.batch.prepareCount",
                                &[("count", eligible.into())],
                            ))
                            .disabled(eligible == 0)
                            .on_click(cx.listener(|all, _, _, cx| {
                                let targets = all.nodes.clone();
                                all.start(targets, cx)
                            })),
                    );
            }
            Phase::Preparing => {
                footer = footer.child(
                    Button::new("batch-cancel-preparation")
                        .outline()
                        .label(t(cx, "customNodes.cancelPreparation"))
                        .on_click(cx.listener(|all, _, _, cx| all.cancel_preparation(cx))),
                );
            }
            _ => {
                let retry: Vec<_> = self
                    .nodes
                    .iter()
                    .filter(|n| {
                        self.batch.stages.contains_key(&n.id) && self.batch.stage(&n.id).retry()
                    })
                    .cloned()
                    .collect();
                if !retry.is_empty() {
                    let blocked = self.batch.repair
                        || self
                            .page
                            .read_with(cx, |page, cx| {
                                page.nodes.read(cx).list().is_none_or(|l| {
                                    l.repair_required || l.scanning || !l.pending_reviews.is_empty()
                                })
                            })
                            .unwrap_or(true);
                    footer = footer.child(
                        Button::new("batch-retry")
                            .outline()
                            .label(tf(
                                cx,
                                "customNodes.batch.prepareAgain",
                                &[("count", retry.len().into())],
                            ))
                            .disabled(blocked)
                            .on_click(
                                cx.listener(move |all, _, _, cx| all.start(retry.clone(), cx)),
                            ),
                    );
                }
                footer = footer.child(close("batch-close", "common.close", cx));
            }
        }
        body.child(footer).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_only_reprepares_unfinished_or_failed_updates() {
        for stage in [Stage::Current, Stage::Updated, Stage::Skipped] {
            assert!(!stage.retry())
        }
        for stage in [
            Stage::Waiting,
            Stage::Prepared,
            Stage::Failed,
            Stage::Cancelled,
            Stage::Discarded,
        ] {
            assert!(stage.retry())
        }
        assert!(!Stage::error("node_up_to_date").retry());
    }

    #[test]
    fn outcomes_use_plan_id_and_do_not_reassign_completed_nodes() {
        let mut batch = Batch::default();
        batch.plans.insert("plan".into(), "node".into());
        batch.result("plan", Stage::Updated);
        batch.result("plan", Stage::Failed);
        assert!(batch.stages["node"] == Stage::Updated);
    }

    #[test]
    fn only_refusals_before_anything_ran_keep_the_batch_review() {
        for code in [
            "comfyui_running",
            "environment_process_running",
            "maintenance_busy",
            "node_operation_running",
            "node_consent_required",
        ] {
            assert!(before_run(code), "{code}");
        }
        for code in ["node_plan_stale", "transport", "cancelled", "other"] {
            assert!(!before_run(code), "{code}");
        }
    }
}
