//! `use-node-actions.ts`: preparation, review, commit and direct node changes for the page.
//! One request runs at a time. Releasing the page never cancels or discards backend work:
//! only an explicit action does.

use std::{
    collections::HashMap,
    sync::atomic::{AtomicU64, Ordering},
};

use gpui_kit::{App, Context, SharedString, Task, Window};
use presentation::{
    commands::nodes,
    ipc::{comfy_dto::StartResultDto, error::IpcError, node_dto::*},
};

use super::model::FailureKind;
use super::page::{CustomNodesPage, Restart};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    ui::{error_message, toast},
};

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Preparation {
    Registry {
        id: String,
        version: Option<String>,
    },
    Git {
        repository: String,
        reference: Option<String>,
    },
    Update {
        node_id: String,
        reference: Option<String>,
    },
    Retry {
        node_id: String,
    },
}

impl Preparation {
    /// Registry and Git preparations install something, shown in the progress dialog.
    pub fn installs(&self) -> bool {
        matches!(self, Self::Registry { .. } | Self::Git { .. })
    }

    pub fn node_id(&self) -> Option<&str> {
        match self {
            Self::Update { node_id, .. } | Self::Retry { node_id } => Some(node_id),
            _ => None,
        }
    }

    pub fn label(&self, cx: &App) -> SharedString {
        match self {
            Self::Registry { id, .. } => id.clone().into(),
            Self::Git { repository, .. } => repository.clone().into(),
            Self::Update { .. } => t(cx, "customNodes.preparation.update"),
            Self::Retry { .. } => t(cx, "customNodes.preparation.retry"),
        }
    }

    fn call(&self, request_id: String, cx: &App) -> Task<Result<PlanReviewDto, IpcError>> {
        match self.clone() {
            Self::Registry { id, version } => Backend::call(cx, move |s| async move {
                nodes::node_prepare_registry(
                    &s,
                    PrepareRegistryInput {
                        request_id,
                        id,
                        version,
                    },
                )
                .await
            }),
            Self::Git {
                repository,
                reference,
            } => Backend::call(cx, move |s| async move {
                nodes::node_prepare_git(
                    &s,
                    PrepareGitInput {
                        request_id,
                        repository,
                        reference,
                    },
                )
                .await
            }),
            Self::Update { node_id, reference } => Backend::call(cx, move |s| async move {
                nodes::node_prepare_update(
                    &s,
                    PrepareUpdateInput {
                        request_id,
                        node_id,
                        reference,
                    },
                )
                .await
            }),
            Self::Retry { node_id } => Backend::call(cx, move |s| async move {
                nodes::node_prepare_retry_deps(
                    &s,
                    PrepareRetryInput {
                        request_id,
                        node_id,
                    },
                )
                .await
            }),
        }
    }
}

/// A change that runs at once, after a confirmation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    Enable,
    Disable,
    Uninstall,
}

#[derive(Clone, Debug)]
pub(super) enum ActionContext {
    Prepare(Preparation),
    Apply(String),
    Change(Change, String),
    Stop,
    Restart,
}

impl ActionContext {
    pub fn label(&self, cx: &App) -> SharedString {
        let (key, name) = match self {
            Self::Prepare(preparation) => ("customNodes.action.preparing", preparation.label(cx)),
            Self::Apply(name) => ("customNodes.action.applying", name.into()),
            Self::Change(change, name) => (
                match change {
                    Change::Enable => "customNodes.action.enabling",
                    Change::Disable => "customNodes.action.disabling",
                    Change::Uninstall => "customNodes.action.uninstalling",
                },
                name.into(),
            ),
            Self::Stop => ("customNodes.action.stopping", SharedString::default()),
            Self::Restart => ("customNodes.action.restarting", SharedString::default()),
        };
        tf(cx, key, &[("name", name.into())])
    }
}

/// What is running. Every kind but `Direct` has a key that `node_cancel` accepts.
pub(super) enum Busy {
    Prepare {
        request_id: String,
        preparation: Preparation,
    },
    Commit {
        plan_id: String,
        name: String,
    },
    Direct {
        change: Change,
        name: String,
    },
}

impl Busy {
    pub fn context(&self) -> ActionContext {
        match self {
            Self::Prepare { preparation, .. } => ActionContext::Prepare(preparation.clone()),
            Self::Commit { name, .. } => ActionContext::Apply(name.clone()),
            Self::Direct { change, name } => ActionContext::Change(*change, name.clone()),
        }
    }
}

/// Exactly the refused request.
#[derive(Clone)]
pub(super) enum Retry {
    Prepare(Preparation),
    Commit(Box<CommitInput>),
    Change(Change, Box<InstalledNodeDto>),
    Restart,
}

/// A backend message, or a message the interface words itself.
#[derive(Clone)]
pub(super) enum Text {
    Backend(SharedString),
    Key(&'static str),
}

impl Text {
    pub fn of(error: &IpcError) -> Self {
        if error.code == "node_repository_file" {
            Self::Key("common.repositoryFile")
        } else {
            Self::Backend(error.message.clone().into())
        }
    }

    pub fn get(&self, cx: &App) -> SharedString {
        match self {
            Self::Backend(text) => text.clone(),
            Self::Key(key) => t(cx, key),
        }
    }
}

#[derive(Clone)]
pub(super) struct Failure {
    pub kind: FailureKind,
    pub message: Text,
    pub context: ActionContext,
    /// Set for node failures so the actual Git status can be shown.
    pub node_id: Option<String>,
    /// `None` when repeating makes no sense.
    pub retry: Option<Retry>,
    /// The original preparation, so a stale plan is prepared again from the same request.
    pub prepare: Option<Preparation>,
}

pub(super) enum NoticeText {
    Named(&'static str, String),
    Key(&'static str),
    Updated(usize),
}

pub(super) struct Notice {
    pub message: NoticeText,
    /// A retained backup could not be moved to the Recycle Bin or Trash yet.
    pub cleanup_pending: bool,
}

/// A reviewed commit that ran or whose review was cleared. A refusal before anything ran
/// keeps the review instead.
pub(super) struct Finished {
    pub kind: OperationKindDto,
    pub name: String,
    pub failure: Option<Failure>,
    pub cleanup_pending: bool,
}

#[derive(Default)]
pub(super) struct Actions {
    pub busy: Option<Busy>,
    pub cancel_requested: bool,
    pub review: Option<Vec<PlanReviewDto>>,
    pub failure: Option<Failure>,
    /// The Git status behind a refusal; `None` while it is read.
    pub refused_git: Option<Result<NodeGitStatusDto, IpcError>>,
    git_generation: u64,
    pub notice: Option<Notice>,
    pub finished: Option<Finished>,
    pub restart_offered: bool,
    pub stopping: bool,
    pub rescanning: bool,
    pub rescan_error: Option<IpcError>,
    pub resolving: bool,
    pub resolve_error: Option<IpcError>,
    preparations: HashMap<String, Preparation>,
}

impl Actions {
    pub fn working(&self) -> bool {
        self.busy.is_some() || self.stopping || self.rescanning || self.resolving
    }

    /// Preparing or applying an install: the progress dialog replaces the review.
    pub fn installing(&self) -> bool {
        match &self.busy {
            Some(Busy::Prepare { preparation, .. }) => preparation.installs(),
            Some(Busy::Commit { .. }) => self
                .review
                .as_ref()
                .and_then(|plans| plans.first())
                .is_some_and(|plan| plan.kind == OperationKindDto::Install),
            _ => false,
        }
    }
}

pub(super) fn request_id() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "gpui-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}

pub(super) fn cancel(key: String, cx: &App) -> Task<Result<(), IpcError>> {
    Backend::call(
        cx,
        move |s| async move { nodes::node_cancel(&s, key).await },
    )
}

fn result_key(kind: OperationKindDto) -> &'static str {
    match kind {
        OperationKindDto::Install => "customNodes.result.installed",
        OperationKindDto::Update => "customNodes.result.updated",
        OperationKindDto::RetryDependencies => "customNodes.result.retried",
        OperationKindDto::Enable => "customNodes.result.enabled",
        OperationKindDto::Disable => "customNodes.result.disabled",
        OperationKindDto::Uninstall => "customNodes.result.uninstalled",
    }
}

impl CustomNodesPage {
    fn begin(&mut self, busy: Busy, cx: &mut Context<Self>) -> bool {
        let actions = &mut self.actions;
        if actions.busy.is_some() {
            return false;
        }
        actions.busy = Some(busy);
        actions.cancel_requested = false;
        actions.failure = None;
        actions.notice = None;
        actions.finished = None;
        actions.restart_offered = false;
        cx.notify();
        true
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        self.nodes.update(cx, |s, cx| s.refresh_state(cx));
        cx.notify();
    }

    fn end(&mut self, cx: &mut Context<Self>) {
        self.actions.busy = None;
        self.settle(cx);
    }

    pub(super) fn report(
        &mut self,
        error: &IpcError,
        context: ActionContext,
        node_id: Option<String>,
        retry: Option<Retry>,
        prepare: Option<Preparation>,
        cx: &mut Context<Self>,
    ) -> Failure {
        let failure = Failure {
            kind: FailureKind::of(&error.code),
            message: Text::of(error),
            context,
            node_id,
            retry,
            prepare,
        };
        self.actions.git_generation += 1;
        self.actions.refused_git = None;
        if failure.kind == FailureKind::GitRefused
            && let Some(node_id) = failure.node_id.clone()
        {
            let generation = self.actions.git_generation;
            let task = Backend::call(cx, move |s| async move {
                nodes::node_git_status(&s, NodeIdInput { node_id }).await
            });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |page, cx| {
                    if page.actions.git_generation == generation {
                        page.actions.refused_git = Some(result);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.actions.failure = Some(failure.clone());
        cx.notify();
        failure
    }

    fn succeed(&mut self, key: &'static str, name: String, cleanup_pending: bool) {
        self.actions.notice = Some(Notice {
            message: NoticeText::Named(key, name),
            cleanup_pending,
        });
        self.actions.restart_offered = true;
    }

    pub(super) fn prepare(&mut self, preparation: Preparation, cx: &mut Context<Self>) {
        let request_id = request_id();
        let busy = Busy::Prepare {
            request_id: request_id.clone(),
            preparation: preparation.clone(),
        };
        if !self.begin(busy, cx) {
            return;
        }
        let task = preparation.call(request_id, cx);
        cx.spawn(async move |this, cx| {
            match task.await {
                Ok(plan) => {
                    // An explicit cancellation raced with a successful preparation:
                    // discard what came back.
                    let discard = this.update(cx, |page, cx| {
                        page.actions
                            .cancel_requested
                            .then(|| cancel(plan.id.clone(), cx))
                    });
                    match discard {
                        Ok(Some(discard)) => {
                            let _ = discard.await;
                            let _ = this.update(cx, |page, _| {
                                page.actions.notice = Some(Notice {
                                    message: NoticeText::Key(
                                        "customNodes.result.preparationCancelled",
                                    ),
                                    cleanup_pending: false,
                                });
                            });
                        }
                        Ok(None) => {
                            let _ = this.update(cx, |page, _| {
                                page.actions
                                    .preparations
                                    .insert(plan.id.clone(), preparation);
                                page.actions.review = Some(vec![plan]);
                            });
                        }
                        Err(_) => {}
                    }
                }
                Err(error) => {
                    let _ = this.update(cx, |page, cx| {
                        page.report(
                            &error,
                            ActionContext::Prepare(preparation.clone()),
                            preparation.node_id().map(str::to_string),
                            Some(Retry::Prepare(preparation.clone())),
                            Some(preparation.clone()),
                            cx,
                        );
                    });
                }
            }
            let _ = this.update(cx, |page, cx| page.end(cx));
        })
        .detach();
    }

    pub(super) fn commit(&mut self, items: Vec<CommitInput>, cx: &mut Context<Self>) {
        let [item] = items.as_slice() else {
            return;
        };
        let item = item.clone();
        // Only the exact reviewed binding may be applied.
        let Some(plan) = self
            .actions
            .review
            .iter()
            .flatten()
            .find(|plan| plan.id == item.plan_id && plan.binding == item.binding)
            .cloned()
        else {
            return;
        };
        let busy = Busy::Commit {
            plan_id: plan.id.clone(),
            name: plan.name.clone(),
        };
        if !self.begin(busy, cx) {
            return;
        }
        let input = item.clone();
        let task = Backend::call(
            cx,
            move |s| async move { nodes::node_commit(&s, input).await },
        );
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                match result {
                    Ok(outcome) => {
                        page.actions.review = None;
                        page.actions.preparations.remove(&plan.id);
                        page.succeed(
                            result_key(plan.kind.clone()),
                            plan.name.clone(),
                            outcome.cleanup_pending,
                        );
                        page.actions.finished = Some(Finished {
                            kind: plan.kind,
                            name: plan.name,
                            failure: None,
                            cleanup_pending: outcome.cleanup_pending,
                        });
                    }
                    Err(error) => {
                        let prepare = page.actions.preparations.get(&plan.id).cloned();
                        let failure = page.report(
                            &error,
                            ActionContext::Apply(plan.name.clone()),
                            None,
                            Some(Retry::Commit(Box::new(item))),
                            prepare,
                            cx,
                        );
                        if !failure.kind.keeps_review() {
                            page.actions.review = None;
                            page.actions.finished = Some(Finished {
                                kind: plan.kind,
                                name: plan.name,
                                failure: Some(failure),
                                cleanup_pending: false,
                            });
                        }
                    }
                }
                page.end(cx);
            });
        })
        .detach();
    }

    /// Idle review only: explicitly discards every plan.
    pub(super) fn discard(&mut self, cx: &mut Context<Self>) {
        let Some(plans) = self.actions.review.take() else {
            return;
        };
        for plan in &plans {
            self.actions.preparations.remove(&plan.id);
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            for plan in plans {
                let Ok(task) = this.update(cx, |_, cx| cancel(plan.id, cx)) else {
                    return;
                };
                let _ = task.await;
            }
            let _ = this.update(cx, |page, cx| page.settle(cx));
        })
        .detach();
    }

    /// Discards a plan that is waiting for review, without opening it.
    pub(super) fn discard_pending(&mut self, plan_id: String, cx: &mut Context<Self>) {
        self.actions.preparations.remove(&plan_id);
        let task = cancel(plan_id, cx);
        cx.spawn(async move |this, cx| {
            let _ = task.await;
            let _ = this.update(cx, |page, cx| page.settle(cx));
        })
        .detach();
    }

    pub(super) fn resume(&mut self, plan: PlanReviewDto, cx: &mut Context<Self>) {
        self.actions.failure = None;
        self.actions.notice = None;
        self.actions.review = Some(vec![plan]);
        cx.notify();
    }

    /// Cancellation is a request: the command's outcome is still awaited.
    pub(super) fn request_cancel(&mut self, cx: &mut Context<Self>) {
        let key = match &self.actions.busy {
            Some(Busy::Prepare { request_id, .. }) => request_id.clone(),
            Some(Busy::Commit { plan_id, .. }) => plan_id.clone(),
            _ => return,
        };
        self.actions.cancel_requested = true;
        cancel(key, cx).detach();
        cx.notify();
    }

    pub(super) fn change(
        &mut self,
        change: Change,
        node: InstalledNodeDto,
        cx: &mut Context<Self>,
    ) {
        let busy = Busy::Direct {
            change,
            name: node.name.clone(),
        };
        if !self.begin(busy, cx) {
            self.confirm = None;
            return;
        }
        let node_id = node.id.clone();
        let task = Backend::call(cx, move |s| async move {
            match change {
                Change::Uninstall => nodes::node_uninstall(&s, NodeIdInput { node_id }).await,
                _ => {
                    let enabled = change == Change::Enable;
                    nodes::node_set_enabled(&s, SetEnabledInput { node_id, enabled }).await
                }
            }
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                match result {
                    Ok(outcome) => page.succeed(
                        match change {
                            Change::Enable => "customNodes.result.enabled",
                            Change::Disable => "customNodes.result.disabled",
                            Change::Uninstall => "customNodes.result.uninstalled",
                        },
                        node.name.clone(),
                        outcome.cleanup_pending,
                    ),
                    Err(error) => {
                        page.report(
                            &error,
                            ActionContext::Change(change, node.name.clone()),
                            Some(node.id.clone()),
                            Some(Retry::Change(change, Box::new(node))),
                            None,
                            cx,
                        );
                    }
                }
                page.confirm = None;
                page.end(cx);
            });
        })
        .detach();
    }

    pub(super) fn rescan(&mut self, cx: &mut Context<Self>) {
        let actions = &self.actions;
        if actions.busy.is_some() || actions.rescanning || actions.resolving {
            return;
        }
        // A background scan is running: a second one would only be refused.
        if self.nodes.read(cx).list().is_some_and(|l| l.refreshing) {
            return;
        }
        self.actions.rescanning = true;
        self.actions.rescan_error = None;
        cx.notify();
        let task = Backend::call(cx, |s| async move { nodes::node_rescan(&s).await });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                page.actions.rescanning = false;
                match result {
                    Ok(list) => page.nodes.update(cx, |s, cx| s.set_list(list, cx)),
                    Err(error) => {
                        if FailureKind::of(&error.code) != FailureKind::Cancelled {
                            page.actions.rescan_error = Some(error);
                        }
                    }
                }
                page.settle(cx);
            });
        })
        .detach();
    }

    /// Keeps the files of the operation in the open confirmation.
    pub(super) fn resolve(&mut self, cx: &mut Context<Self>) {
        let actions = &self.actions;
        if actions.busy.is_some() || actions.rescanning || actions.resolving {
            return;
        }
        let Some(id) = self.keep_files.as_ref().map(|o| o.id.clone()) else {
            return;
        };
        self.actions.resolving = true;
        self.actions.resolve_error = None;
        cx.notify();
        let task = Backend::call(cx, move |s| async move {
            nodes::node_resolve_operation(&s, id).await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                page.actions.resolving = false;
                match result {
                    Ok(list) => {
                        page.nodes.update(cx, |s, cx| s.set_list(list, cx));
                        page.actions.rescan_error = None;
                        page.keep_files = None;
                    }
                    // The dialog stays open; the panel behind it says why.
                    Err(error) => page.actions.resolve_error = Some(error),
                }
                page.settle(cx);
            });
        })
        .detach();
    }

    pub(super) fn retry(&mut self, retry: Retry, cx: &mut Context<Self>) {
        match retry {
            Retry::Prepare(preparation) => self.prepare(preparation, cx),
            Retry::Commit(item) => self.commit(vec![*item], cx),
            Retry::Change(change, node) => self.change(change, *node, cx),
            Retry::Restart => self.restart_comfy(cx),
        }
    }

    /// Awaits the stop before repeating the refused request.
    pub(super) fn stop_and_retry(&mut self, cx: &mut Context<Self>) {
        let Some(retry) = self.actions.failure.as_ref().and_then(|f| f.retry.clone()) else {
            return;
        };
        if self.actions.stopping {
            return;
        }
        self.actions.stopping = true;
        let task = (self.props.on_stop_comfy)(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                page.actions.stopping = false;
                match result {
                    Ok(()) => page.retry(retry, cx),
                    Err(error) => {
                        page.report(&error, ActionContext::Stop, None, None, None, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn stop_running(&mut self, cx: &mut Context<Self>) {
        let task = (self.props.on_stop_comfy)(cx);
        cx.spawn(async move |this, cx| {
            if let Err(error) = task.await {
                let _ = this.update(cx, |page, cx| {
                    page.report(&error, ActionContext::Stop, None, None, None, cx);
                });
            }
        })
        .detach();
    }

    pub(super) fn restart_comfy(&mut self, cx: &mut Context<Self>) {
        self.restart = Restart::Working;
        let task = (self.props.on_restart_comfy)(cx);
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |page, cx| {
                match result {
                    Ok(StartResultDto::Started { .. }) => page.restart = Restart::Started,
                    // A conflict is never accepted silently: the launch options resolve it.
                    Ok(StartResultDto::PortConflict {
                        requested,
                        suggested,
                    }) => {
                        page.restart = Restart::PortConflict {
                            requested,
                            suggested,
                        }
                    }
                    Err(error) => {
                        page.restart = Restart::Idle;
                        page.report(
                            &error,
                            ActionContext::Restart,
                            None,
                            Some(Retry::Restart),
                            None,
                            cx,
                        );
                    }
                }
                page.settle(cx);
            });
        })
        .detach();
    }

    pub(super) fn note_result(&mut self, updated: usize, cx: &mut Context<Self>) {
        self.actions.notice = Some(Notice {
            message: NoticeText::Updated(updated),
            cleanup_pending: false,
        });
        self.actions.restart_offered = true;
        cx.notify();
    }

    pub(super) fn reveal(
        &mut self,
        id: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = Backend::call(cx, move |s| async move { nodes::node_reveal(&s, id).await });
        toast_failure(task, window, cx);
    }

    pub(super) fn open_repository(
        &mut self,
        url: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let task = Backend::call(cx, move |s| async move {
            nodes::node_open_repository(&s, url).await
        });
        toast_failure(task, window, cx);
    }
}

fn toast_failure(
    task: Task<Result<(), IpcError>>,
    window: &mut Window,
    cx: &mut Context<CustomNodesPage>,
) {
    cx.spawn_in(window, async move |_, cx| {
        if let Err(error) = task.await {
            let _ = cx.update(|window, cx| {
                let message = error_message(cx, &error);
                toast::error(window, cx, message);
            });
        }
    })
    .detach();
}
