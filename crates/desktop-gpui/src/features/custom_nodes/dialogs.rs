//! The page's dialogs. React renders a dialog while its state is set; here the open dialog
//! layers are kept matching that state, and each one reads the page as it draws.

use std::rc::Rc;

use gpui_kit::component::{
    WindowExt as _,
    dialog::{Dialog, DialogDescription, DialogFooter, DialogId},
};
use gpui_kit::{
    AnyElement, App, Context, Entity, Pixels, SharedString, Subscription, WeakEntity, Window, div,
    prelude::*, px,
};
use presentation::ipc::node_dto::*;

use super::actions::{Busy, Change};
use super::operations::{kind_key, trash_name};
use super::progress::{Progress, progress_content, update_result};
use super::update_all::Phase;
use super::{ReviewDialogProps, install, page::CustomNodesPage, review, update};
use crate::shared::{
    callbacks::Callback,
    i18n::{t, tf},
    theme::PaletteExt as _,
    ui::{Button, dialogs},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Detail,
    Resolve,
    Install,
    Update,
    Confirm,
    Review,
    /// Installing, updating or the outcome of one update.
    Progress,
    UpdateAll,
    /// The batch being applied, above its review.
    BatchProgress,
}

/// What a dialog layer looks like now.
struct Frame {
    width: Pixels,
    title: Option<SharedString>,
    /// Escape, the overlay and the close button.
    dismissible: bool,
    close_button: bool,
    /// Enter closes: only a finished progress dialog, whose Close button is the answer.
    enter_closes: bool,
}

/// Draws one dialog's content from the page's state.
pub(super) struct Host {
    page: WeakEntity<CustomNodesPage>,
    kind: Kind,
    _observe: Subscription,
}

impl Render for Host {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        self.page
            .update(cx, |page, cx| page.dialog_content(kind, window, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

impl CustomNodesPage {
    /// The dialogs the state asks for, bottom first.
    fn wanted(&self, cx: &App) -> Vec<Kind> {
        let mut wanted = Vec::new();
        let actions = &self.actions;
        if self.detail.is_some() {
            wanted.push(Kind::Detail);
        }
        if self.keep_files.is_some() {
            wanted.push(Kind::Resolve);
        }
        if self.install_dialog.is_some() {
            wanted.push(Kind::Install);
        }
        if self.update_dialog.is_some() {
            wanted.push(Kind::Update);
        }
        if self.confirm.is_some() {
            wanted.push(Kind::Confirm);
        }
        let installing = actions.installing();
        if !installing && actions.review.is_some() {
            wanted.push(Kind::Review);
        }
        if installing || self.updating() || self.finished_update() {
            wanted.push(Kind::Progress);
        }
        if let Some(all) = &self.update_all {
            wanted.push(Kind::UpdateAll);
            if all.read(cx).applying {
                wanted.push(Kind::BatchProgress);
            }
        }
        wanted
    }

    fn updating(&self) -> bool {
        matches!(self.actions.busy, Some(Busy::Commit { .. }))
            && self
                .actions
                .review
                .as_ref()
                .and_then(|plans| plans.first())
                .is_some_and(|plan| plan.kind == OperationKindDto::Update)
    }

    fn finished_update(&self) -> bool {
        !self.updating()
            && self
                .actions
                .finished
                .as_ref()
                .is_some_and(|finished| finished.kind == OperationKindDto::Update)
    }

    /// Opens and closes dialog layers until they match the state.
    pub(super) fn sync_dialogs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let wanted = self.wanted(cx);
        let mut index = 0;
        while index < self.shown.len() {
            let (kind, id) = self.shown[index];
            if wanted.contains(&kind) {
                index += 1;
            } else {
                window.close_dialog_by_id(id, cx);
                self.shown.remove(index);
            }
        }
        for kind in wanted {
            if !self.shown.iter().any(|(shown, _)| *shown == kind) {
                let id = self.open(kind, window, cx);
                self.shown.push((kind, id));
            }
        }
    }

    /// Closes every layer before leaving the page.
    pub(super) fn close_dialogs(&mut self, window: &mut Window, cx: &mut App) {
        for (_, id) in self.shown.drain(..) {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn open(&mut self, kind: Kind, window: &mut Window, cx: &mut Context<Self>) -> DialogId {
        let page = cx.entity();
        let host = cx.new(|cx| Host {
            _observe: cx.observe(&page, |_, _, cx| cx.notify()),
            page: page.downgrade(),
            kind,
        });
        let page = page.downgrade();
        dialogs::open(window, cx, move |dialog, _, cx| {
            build(dialog, kind, &page, &host, cx)
        })
    }

    fn frame(&self, kind: Kind, cx: &App) -> Frame {
        let mut frame = Frame {
            width: px(448.),
            title: None,
            dismissible: true,
            close_button: true,
            enter_closes: false,
        };
        let locked = |frame: &mut Frame, busy: bool| {
            frame.dismissible = !busy;
            frame.close_button = !busy;
        };
        match kind {
            Kind::Detail => {
                frame.width = px(768.);
                frame.title = Some(t(cx, "customNodes.operation.selected"));
            }
            Kind::Resolve => {
                if let Some(operation) = &self.keep_files {
                    let action = t(cx, kind_key(&operation.kind)).to_lowercase();
                    frame.title = Some(tf(
                        cx,
                        "customNodes.resolve.title",
                        &[
                            ("action", action.into()),
                            ("name", (&operation.node_name).into()),
                        ],
                    ));
                }
                locked(&mut frame, self.actions.resolving);
            }
            Kind::Install => {
                frame.width = px(512.);
                if let Some(dialog) = &self.install_dialog {
                    frame.title = Some(install::title(dialog.read(cx).node.as_deref(), cx));
                }
            }
            Kind::Update => {
                frame.width = px(512.);
                if let Some(dialog) = &self.update_dialog {
                    frame.title = Some(update::title(&dialog.read(cx).node, cx));
                }
            }
            Kind::Confirm => {
                if let Some((change, node)) = &self.confirm {
                    let key = match change {
                        Change::Enable => "customNodes.confirm.enableTitle",
                        Change::Disable => "customNodes.confirm.disableTitle",
                        Change::Uninstall => "customNodes.confirm.uninstallTitle",
                    };
                    frame.title = Some(tf(cx, key, &[("name", (&node.name).into())]));
                }
                locked(
                    &mut frame,
                    matches!(self.actions.busy, Some(Busy::Direct { .. })),
                );
            }
            Kind::Review => {
                frame.width = px(672.);
                let plans = self.actions.review.as_ref().map_or(0, Vec::len);
                frame.title = Some(if plans > 1 {
                    tf(cx, "customNodes.review.updates", &[("count", plans.into())])
                } else {
                    t(cx, "customNodes.review.plan")
                });
                locked(
                    &mut frame,
                    matches!(self.actions.busy, Some(Busy::Commit { .. })),
                );
            }
            Kind::Progress => {
                frame.width = px(672.);
                frame.close_button = false;
                let done = self.finished_update() && !self.actions.installing();
                frame.dismissible = done;
                frame.enter_closes = done;
            }
            Kind::UpdateAll => {
                if let Some(all) = &self.update_all {
                    let all = all.read(cx);
                    frame.width = px(if all.phase == Phase::Review {
                        672.
                    } else {
                        768.
                    });
                    frame.title = Some(all.title(cx));
                    locked(&mut frame, all.phase == Phase::Preparing || all.applying);
                }
            }
            Kind::BatchProgress => {
                frame.width = px(672.);
                frame.dismissible = false;
                frame.close_button = false;
            }
        }
        frame
    }

    /// The user closed a layer with Escape, the overlay or its close button.
    fn dismissed(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.shown.retain(|(shown, _)| *shown != kind);
        match kind {
            Kind::Detail => self.detail = None,
            Kind::Resolve => self.keep_files = None,
            Kind::Install => self.install_dialog = None,
            Kind::Update => self.update_dialog = None,
            Kind::Confirm => self.confirm = None,
            Kind::Review => self.discard(cx),
            Kind::Progress => self.actions.finished = None,
            Kind::UpdateAll => {
                if let Some(all) = self.update_all.clone() {
                    // Deferred: the dismissal may release the dialog's own entity.
                    cx.defer(move |cx| all.update(cx, |all, cx| all.dismiss(cx)));
                }
            }
            Kind::BatchProgress => {}
        }
        cx.notify();
    }

    fn dialog_content(
        &mut self,
        kind: Kind,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let empty = || div().into_any_element();
        match kind {
            Kind::Detail => self.detail_content(cx),
            Kind::Resolve => self.resolve_content(cx),
            Kind::Install => self
                .install_dialog
                .clone()
                .map_or_else(empty, |dialog| dialog.into_any_element()),
            Kind::Update => self
                .update_dialog
                .clone()
                .map_or_else(empty, |dialog| dialog.into_any_element()),
            Kind::Confirm => self.confirm_content(cx),
            Kind::Review => self.review_content(window, cx),
            Kind::Progress => self.progress_dialog(window, cx),
            Kind::UpdateAll => self
                .update_all
                .clone()
                .map_or_else(empty, |all| all.into_any_element()),
            Kind::BatchProgress => {
                let Some(all) = self.update_all.clone() else {
                    return empty();
                };
                let progress = all.read(cx).progress(cx);
                progress_content(
                    progress,
                    move |_, cx| all.update(cx, |all, cx| all.cancel_apply(cx)),
                    |_, _| {},
                    window,
                    cx,
                )
            }
        }
    }

    fn resolve_content(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.actions.resolving;
        confirmation(
            t(cx, "customNodes.resolve.body"),
            Button::new("resolve-cancel")
                .outline()
                .label(t(cx, "common.cancel"))
                .disabled(busy)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.keep_files = None;
                    cx.notify();
                })),
            Button::new("resolve-confirm")
                .label(t(
                    cx,
                    if busy {
                        "customNodes.resolve.working"
                    } else {
                        "customNodes.resolve.confirm"
                    },
                ))
                .disabled(busy)
                .on_click(cx.listener(|page, _, _, cx| page.resolve(cx))),
            cx,
        )
    }

    fn confirm_content(&self, cx: &mut Context<Self>) -> AnyElement {
        let Some((change, node)) = self.confirm.clone() else {
            return div().into_any_element();
        };
        let busy = matches!(self.actions.busy, Some(Busy::Direct { .. }));
        let (body, label) = match change {
            Change::Enable => (
                t(cx, "customNodes.confirm.enableBody"),
                "customNodes.confirm.enable",
            ),
            Change::Disable => (
                t(cx, "customNodes.confirm.disableBody"),
                "customNodes.confirm.disable",
            ),
            Change::Uninstall => (
                tf(
                    cx,
                    "customNodes.confirm.uninstallBody",
                    &[("trash", trash_name(cx).into())],
                ),
                "customNodes.confirm.uninstall",
            ),
        };
        let confirm = Button::new("node-confirm")
            .label(t(
                cx,
                if busy {
                    "customNodes.confirm.working"
                } else {
                    label
                },
            ))
            .disabled(busy)
            .on_click(cx.listener(move |page, _, _, cx| page.change(change, node.clone(), cx)));
        confirmation(
            body,
            Button::new("node-confirm-cancel")
                .outline()
                .label(t(cx, "common.cancel"))
                .disabled(busy)
                .on_click(cx.listener(|page, _, _, cx| {
                    page.confirm = None;
                    cx.notify();
                })),
            if change == Change::Uninstall {
                confirm.destructive()
            } else {
                confirm
            },
            cx,
        )
    }

    fn review_content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(plans) = self.actions.review.clone() else {
            return div().into_any_element();
        };
        let busy = matches!(self.actions.busy, Some(Busy::Commit { .. }));
        let notice = self.failure_notice(cx);
        let (commit, close, cancel) = (cx.weak_entity(), cx.weak_entity(), cx.weak_entity());
        review::review_body(
            ReviewDialogProps {
                title: SharedString::default(),
                commit_label: t(cx, "customNodes.review.apply"),
                close_label: t(cx, "customNodes.review.discard"),
                allow_remember_source: true,
                plans,
                busy,
                on_commit: Rc::new(move |items, _, cx| {
                    let _ = commit.update(cx, |page, cx| page.commit(items, cx));
                }),
                on_close: Rc::new(move |_, cx| {
                    let _ = close.update(cx, |page, cx| {
                        page.discard(cx);
                        cx.notify();
                    });
                }),
                on_cancel: busy.then(|| {
                    Rc::new(move |_: &mut Window, cx: &mut App| {
                        let _ = cancel.update(cx, |page, cx| page.request_cancel(cx));
                    }) as Callback
                }),
                notice: None,
            },
            notice,
            window,
            cx,
        )
    }

    fn progress_dialog(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let actions = &self.actions;
        let reviewed = actions.review.as_ref().and_then(|plans| plans.first());
        let names = || -> Vec<SharedString> {
            actions
                .review
                .iter()
                .flatten()
                .map(|plan| plan.name.clone().into())
                .collect()
        };
        let progress = if actions.installing() {
            let Some(busy) = &actions.busy else {
                return div().into_any_element();
            };
            let (preparing, nodes) = match busy {
                Busy::Prepare { preparation, .. } => (true, vec![preparation.label(cx)]),
                _ => (false, names()),
            };
            Progress {
                title: busy.context().label(cx),
                description: t(
                    cx,
                    if preparing {
                        "customNodes.install.checking"
                    } else {
                        "customNodes.install.verifying"
                    },
                ),
                nodes,
                preparing,
                cancel_requested: actions.cancel_requested,
                result: None,
            }
        } else {
            let finished = actions.finished.as_ref().filter(|_| self.finished_update());
            let name = reviewed.map_or("", |plan| plan.name.as_str());
            Progress {
                title: tf(
                    cx,
                    "customNodes.updateProgress.title",
                    &[("name", name.into())],
                ),
                description: t(cx, "customNodes.updateProgress.running"),
                nodes: match finished {
                    Some(finished) => vec![finished.name.clone().into()],
                    None => names(),
                },
                preparing: false,
                cancel_requested: actions.cancel_requested,
                result: finished.map(|finished| update_result(finished, cx)),
            }
        };
        let (cancel, close) = (cx.weak_entity(), cx.weak_entity());
        progress_content(
            progress,
            move |_, cx| {
                let _ = cancel.update(cx, |page, cx| page.request_cancel(cx));
            },
            move |_, cx| {
                let _ = close.update(cx, |page, cx| {
                    page.actions.finished = None;
                    cx.notify();
                });
            },
            window,
            cx,
        )
    }
}

/// A description and two answers.
fn confirmation(body: SharedString, cancel: Button, confirm: Button, cx: &App) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_6()
        .child(
            div()
                .line_height(px(20.))
                .text_color(cx.palette().muted_foreground)
                .child(DialogDescription::new().child(body)),
        )
        .child(DialogFooter::new().child(cancel).child(confirm))
        .into_any_element()
}

fn build(
    dialog: Dialog,
    kind: Kind,
    page: &WeakEntity<CustomNodesPage>,
    host: &Entity<Host>,
    cx: &mut App,
) -> Dialog {
    let Some(entity) = page.upgrade() else {
        return dialog;
    };
    let frame = entity.read(cx).frame(kind, cx);
    let page = page.clone();
    let mut dialog = dialog
        .w(frame.width)
        .close_button(frame.close_button)
        .keyboard(frame.dismissible)
        .overlay_closable(frame.dismissible)
        .on_ok({
            let closes = frame.enter_closes;
            move |_, _, _| closes
        })
        .on_close(move |_, _, cx| {
            let _ = page.update(cx, |page, cx| page.dismissed(kind, cx));
        })
        .child(host.clone());
    if let Some(title) = frame.title {
        dialog = dialog.title(title);
    }
    dialog
}
