//! `delete-dialog.tsx`: a confirmation with the total size, per-file results, and a
//! separate permanent-delete confirmation for files the trash refused.

use std::collections::HashMap;

use gpui_kit::component::{WindowExt as _, dialog::DialogId};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Div, SharedString, WeakEntity, Window, div, px};
use presentation::{
    commands::library::{model_delete, model_delete_permanently, model_delete_plan},
    ipc::library_dto::*,
};

use super::{
    DialogBody, LibraryPage, dialog_body, dialog_footer,
    model_list::{key, size, trash_name},
};
use crate::shared::{
    backend::{Backend, internal_error},
    callbacks::Action,
    i18n::{t, tf},
    theme::PaletteExt as _,
    ui::*,
};

enum Stage {
    Planning,
    Confirm(DeletePlanDto),
    Running { permanent: bool },
    Report(DeleteReportDto),
    ConfirmPermanent(DeletePlanDto),
    Error(SharedString),
}

pub(super) struct DeleteFlow {
    page: WeakEntity<LibraryPage>,
    stop: Action<()>,
    stage: Stage,
    acknowledged: bool,
    /// A retry of the locked files is under way.
    busy: bool,
    /// The names of the planned files, for the report.
    names: HashMap<String, String>,
    dialog: Option<DialogId>,
}

impl DeleteFlow {
    pub(super) fn new(
        page: WeakEntity<LibraryPage>,
        stop: Action<()>,
        locations: Vec<ModelLocationDto>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let task = Backend::call(cx, move |s| async move {
            model_delete_plan(&s, locations).await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(plan) => {
                        this.remember(&plan);
                        this.stage = Stage::Confirm(plan);
                    }
                    Err(error) => this.stage = Stage::Error(error_message(cx, &error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            page,
            stop,
            stage: Stage::Planning,
            acknowledged: false,
            busy: false,
            names: HashMap::new(),
            dialog: None,
        }
    }

    fn remember(&mut self, plan: &DeletePlanDto) {
        self.names.extend(
            plan.items
                .iter()
                .map(|item| (key(&item.location), item.name.clone())),
        );
    }

    /// Runs the plan of the confirmation on screen.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Stage::Confirm(plan) | Stage::ConfirmPermanent(plan)) = &self.stage else {
            return;
        };
        if plan.permanent && !self.acknowledged {
            return;
        }
        let plan = plan.clone();
        self.execute(plan, window, cx);
    }

    fn execute(&mut self, plan: DeletePlanDto, window: &mut Window, cx: &mut Context<Self>) {
        let permanent = plan.permanent;
        self.stage = Stage::Running { permanent };
        cx.notify();
        let task = Backend::call(cx, move |s| async move {
            if permanent {
                model_delete_permanently(&s, plan.id).await
            } else {
                model_delete(&s, plan.id).await
            }
        });
        let page = self.page.clone();
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            // Files may have changed either way, so the list is read again.
            cx.update(|_, cx| {
                page.update(cx, |page, cx| {
                    page.selected.clear();
                    page.store.update(cx, |store, cx| store.refresh(cx));
                    cx.notify();
                })
            })
            .ok();
            this.update(cx, |this, cx| {
                this.stage = match result {
                    Ok(report) => Stage::Report(report),
                    Err(error) => Stage::Error(error_message(cx, &error)),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Plans the locked files afresh and deletes them without a second confirmation.
    fn retry_locked(&mut self, stop_first: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Report(report) = &self.stage else {
            return;
        };
        if self.busy {
            return;
        }
        let locked: Vec<_> = report
            .results
            .iter()
            .filter(|r| matches!(r.outcome, DeleteOutcomeDto::Locked))
            .map(|r| r.location.clone())
            .collect();
        self.busy = true;
        cx.notify();
        let stopping = stop_first.then(|| (self.stop)(cx));
        cx.spawn_in(window, async move |this, cx| {
            let planned = async {
                if let Some(task) = stopping {
                    task.await?;
                }
                let planning = cx
                    .update(|_, cx| {
                        Backend::call(
                            cx,
                            move |s| async move { model_delete_plan(&s, locked).await },
                        )
                    })
                    .map_err(|_| internal_error())?;
                planning.await
            }
            .await;
            this.update_in(cx, |this, window, cx| {
                this.busy = false;
                match planned {
                    Ok(plan) => {
                        this.remember(&plan);
                        this.execute(plan, window, cx);
                    }
                    Err(error) => this.stage = Stage::Error(error_message(cx, &error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn close_button(
        &self,
        id: &'static str,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> Button {
        Button::new(id)
            .label(t(cx, label))
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
    }

    fn file_list(plan: &DeletePlanDto, cx: &App) -> AnyElement {
        let muted = cx.palette().muted_foreground;
        let more = plan.items.len().saturating_sub(8);
        div()
            .id("delete-files")
            .flex()
            .flex_col()
            .gap_1()
            .max_h(px(192.))
            .children(plan.items.iter().take(8).map(|item| {
                div()
                    .flex()
                    .flex_shrink_0()
                    .justify_between()
                    .gap_3()
                    .child(div().min_w_0().truncate().child(item.name.clone()))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .line_height(px(16.))
                            .text_color(muted)
                            .child(size(item.size)),
                    )
            }))
            .when(more > 0, |this| {
                this.child(div().text_color(muted).child(tf(
                    cx,
                    "library.delete.more",
                    &[("count", more.into())],
                )))
            })
            .scroll_y()
            .into_any_element()
    }

    fn report(&self, report: &DeleteReportDto, cx: &mut Context<Self>) -> Div {
        let p = *cx.palette();
        let rows: Vec<_> = report
            .results
            .iter()
            .map(|result| {
                use DeleteOutcomeDto::*;
                let outcome = match &result.outcome {
                    Deleted => "library.delete.outcome.deleted",
                    Locked => "library.delete.outcome.locked",
                    TrashFailed => "library.delete.outcome.trashFailed",
                    Stale => "library.delete.outcome.stale",
                    Missing => "library.delete.outcome.missing",
                    Busy => "library.delete.outcome.busy",
                    Failed { error } if error.code == "model_repository_file" => {
                        "common.repositoryFile"
                    }
                    Failed { .. } => "common.failed",
                };
                let mark = if matches!(result.outcome, Deleted) {
                    icon(Lucide::Check)
                } else {
                    icon(Lucide::CircleX).text_color(p.destructive)
                };
                let name = self
                    .names
                    .get(&key(&result.location))
                    .unwrap_or(&result.location.path)
                    .clone();
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_start()
                    .gap_2()
                    .child(div().mt(px(2.)).child(mark))
                    .child(
                        div().flex_1().min_w_0().child(name).child(
                            div()
                                .text_xs()
                                .text_color(p.muted_foreground)
                                .child(t(cx, outcome)),
                        ),
                    )
            })
            .collect();
        let locked = report
            .results
            .iter()
            .any(|r| matches!(r.outcome, DeleteOutcomeDto::Locked));
        let mut body = dialog_body(cx, t(cx, "library.delete.reportHint")).child(
            div()
                .id("delete-results")
                .flex()
                .flex_col()
                .gap_1p5()
                .max_h(px(224.))
                .children(rows)
                .scroll_y(),
        );
        let mut footer = dialog_footer();
        if locked {
            footer = footer
                .child(
                    Button::new("delete-retry")
                        .outline()
                        .label(t(cx, "common.retry"))
                        .disabled(self.busy)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.retry_locked(false, window, cx)),
                        ),
                )
                .child(
                    Button::new("delete-stop-retry")
                        .outline()
                        .label(t(cx, "common.stopRetry"))
                        .disabled(self.busy)
                        .on_click(
                            cx.listener(|this, _, window, cx| this.retry_locked(true, window, cx)),
                        ),
                );
        }
        if let Some(plan) = &report.permanent_plan {
            body = body.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(tf(
                        cx,
                        "library.delete.trashFailed",
                        &[
                            ("count", plan.items.len().into()),
                            ("trash", trash_name(cx).into()),
                        ],
                    ))
                    .description(t(cx, "library.delete.retryHint")),
            );
            let plan = plan.clone();
            footer = footer.child(
                Button::new("delete-review")
                    .destructive()
                    .label(t(cx, "library.delete.reviewPermanent"))
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.acknowledged = false;
                        this.stage = Stage::ConfirmPermanent(plan.clone());
                        cx.notify();
                    })),
            );
        }
        body.child(
            footer.child(
                self.close_button("delete-done", "common.done", cx)
                    .disabled(self.busy),
            ),
        )
    }
}

impl DialogBody for DeleteFlow {
    fn title(&self, cx: &App) -> SharedString {
        match &self.stage {
            Stage::Planning => t(cx, "library.delete.title"),
            Stage::Confirm(plan) => tf(
                cx,
                "library.delete.confirm",
                &[("count", plan.items.len().into())],
            ),
            Stage::Running { permanent: true } => t(cx, "library.delete.permanently"),
            Stage::Running { permanent: false } => tf(
                cx,
                "library.delete.moving",
                &[("trash", trash_name(cx).into())],
            ),
            Stage::Report(report) => {
                let deleted = report
                    .results
                    .iter()
                    .filter(|r| matches!(r.outcome, DeleteOutcomeDto::Deleted))
                    .count();
                tf(
                    cx,
                    "library.delete.summary",
                    &[
                        ("deleted", deleted.into()),
                        ("count", report.results.len().into()),
                    ],
                )
            }
            Stage::ConfirmPermanent(plan) => tf(
                cx,
                "library.delete.confirmPermanent",
                &[("count", plan.items.len().into())],
            ),
            Stage::Error(_) => t(cx, "library.delete.failed"),
        }
    }

    fn locked(&self) -> bool {
        matches!(self.stage, Stage::Running { .. })
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }
}

impl Render for DeleteFlow {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let trash = trash_name(cx);
        let working = |text: &'static str, cx: &App| dialog_body(cx, t(cx, text)).child(spinner());
        match &self.stage {
            Stage::Planning => working("library.delete.checking", cx),
            Stage::Running { .. } => working("library.delete.largeFiles", cx),
            Stage::Confirm(plan) => {
                let move_them = tf(
                    cx,
                    "library.delete.move",
                    &[
                        ("count", plan.items.len().into()),
                        ("size", size(plan.total_bytes).into()),
                        ("trash", (&trash).into()),
                    ],
                );
                let disclosure = tf(
                    cx,
                    "library.delete.disclosure",
                    &[("trash", (&trash).into())],
                );
                let files = Self::file_list(plan, cx);
                dialog_body(cx, disclosure).child(files).child(
                    dialog_footer()
                        .child(
                            self.close_button("delete-cancel", "common.cancel", cx)
                                .outline(),
                        )
                        .child(
                            Button::new("delete-move")
                                .destructive()
                                .label(move_them)
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.confirm(window, cx)),
                                ),
                        ),
                )
            }
            Stage::ConfirmPermanent(plan) => {
                let bytes: SharedString = size(plan.total_bytes).into();
                let hint = tf(
                    cx,
                    "library.delete.permanentHint",
                    &[("trash", (&trash).into()), ("size", (&bytes).into())],
                );
                let action = tf(
                    cx,
                    "library.delete.permanentAction",
                    &[("size", (&bytes).into())],
                );
                let files = Self::file_list(plan, cx);
                let weak = cx.weak_entity();
                dialog_body(cx, hint)
                    .child(files)
                    .child(
                        Checkbox::new("delete-acknowledge")
                            .label(t(cx, "library.delete.acknowledge"))
                            .checked(self.acknowledged)
                            .on_change(move |on, _, _, cx| {
                                weak.update(cx, |this, cx| {
                                    this.acknowledged = on;
                                    cx.notify();
                                })
                                .ok();
                            }),
                    )
                    .child(
                        dialog_footer()
                            .child(
                                self.close_button("delete-keep", "library.delete.keep", cx)
                                    .outline(),
                            )
                            .child(
                                Button::new("delete-permanently")
                                    .destructive()
                                    .label(action)
                                    .disabled(!self.acknowledged)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.confirm(window, cx)),
                                    ),
                            ),
                    )
            }
            Stage::Report(report) => {
                let report = report.clone();
                self.report(&report, cx)
            }
            Stage::Error(message) => dialog_body(cx, message.clone()).child(
                dialog_footer().child(
                    self.close_button("delete-close", "common.close", cx)
                        .outline(),
                ),
            ),
        }
    }
}
