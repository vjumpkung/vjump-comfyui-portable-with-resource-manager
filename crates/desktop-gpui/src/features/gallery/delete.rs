//! `delete-dialog.tsx`: plans first, then deletes exactly what was planned. The plan is bound
//! to the revisions the grid showed, so a changed folder is refused.

use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Role, SharedString, WeakEntity, Window, div, px};
use presentation::{
    commands::gallery::{gallery_delete, gallery_delete_plan},
    ipc::gallery_dto::{GalleryDeletePlanDto, GalleryEntryDto},
};

use super::{
    GalleryPage,
    actions::{self, Batch},
    format,
};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    theme::PaletteExt as _,
    ui::{Button, ScrollY as _, dialogs, spinner},
};

/// How many planned entries the dialog names.
const LISTED: usize = 8;

enum Stage {
    Planning,
    Confirm(GalleryDeletePlanDto),
    Failed(SharedString),
}

pub struct Delete {
    page: WeakEntity<GalleryPage>,
    requested: usize,
    stage: Stage,
    pending: bool,
}

pub(super) fn open(
    entries: &[GalleryEntryDto],
    window: &mut Window,
    cx: &mut Context<GalleryPage>,
) -> Entity<Delete> {
    let page = cx.weak_entity();
    let items = format::entry_refs(entries);
    let delete = cx.new(|cx| {
        let requested = items.len();
        let task = Backend::call(cx, move |state| async move {
            gallery_delete_plan(&state, items).await
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this: &mut Delete, cx| {
                match result {
                    Ok(plan) => this.stage = Stage::Confirm(plan),
                    Err(error) => {
                        this.stage = Stage::Failed(actions::message(cx, &error));
                        let _ = this.page.update(cx, |page, cx| page.load(cx));
                    }
                }
                cx.notify();
            });
        })
        .detach();
        Delete {
            page,
            requested,
            stage: Stage::Planning,
            pending: false,
        }
    });
    let state = delete.clone();
    dialogs::open(window, cx, move |dialog, _, cx| {
        let cancel = state.clone();
        let this = state.read(cx);
        let title = match &this.stage {
            Stage::Planning => actions::count(cx, "gallery.delete.title", this.requested),
            Stage::Confirm(plan) => actions::count(cx, "gallery.delete.title", plan.items.len()),
            Stage::Failed(_) => t(cx, "gallery.delete.failed"),
        };
        dialog
            .title(title)
            .on_cancel(move |_, _, cx| !cancel.read(cx).pending)
            // Deleting takes a press of the button.
            .on_ok(|_, _, _| false)
            .child(state.clone())
    });
    delete
}

impl Delete {
    fn execute(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Stage::Confirm(plan) = &self.stage else {
            return;
        };
        if self.pending {
            return;
        }
        let plan_id = plan.plan_id.clone();
        self.pending = true;
        cx.notify();
        let task = Backend::call(cx, move |state| async move {
            gallery_delete(&state, plan_id).await
        });
        let this = cx.weak_entity();
        actions::mutate(
            task,
            self.page.clone(),
            window,
            cx,
            move |result, window, cx| match result {
                Ok(report) => {
                    window.close_dialog(cx);
                    actions::report(&report, Batch::Delete, window, cx);
                }
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.pending = false;
                        // A busy backend leaves the plan in place to confirm again.
                        if !actions::is_busy(&error) {
                            this.stage = Stage::Failed(actions::message(cx, &error));
                        }
                        cx.notify();
                    });
                }
            },
        );
    }
}

impl Render for Delete {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let description = |text: SharedString| {
            div()
                .line_height(px(20.))
                .text_color(p.muted_foreground)
                .child(text)
        };
        let footer = || div().flex().justify_end().gap_2();
        let content = div().flex().flex_col().gap_6();
        match &self.stage {
            Stage::Planning => content
                .child(description(t(cx, "gallery.delete.checking")))
                .child(spinner()),
            Stage::Confirm(plan) => {
                let size = format::bytes(Some(plan.total_bytes));
                let hint = tf(cx, "gallery.delete.hint", &[("size", size.into())]);
                let mut list = div()
                    .id("gallery-delete-files")
                    .role(Role::List)
                    .aria_label(t(cx, "gallery.delete.files"))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .max_h(px(192.))
                    .line_height(px(20.));
                for item in plan.items.iter().take(LISTED) {
                    list = list.child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .justify_between()
                            .gap_3()
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .child(format::base_name(&item.entry.location.path).to_owned()),
                            )
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .text_xs()
                                    .text_color(p.muted_foreground)
                                    .child(format::bytes(Some(item.bytes))),
                            ),
                    );
                }
                if plan.items.len() > LISTED {
                    list = list.child(div().text_color(p.muted_foreground).child(actions::count(
                        cx,
                        "gallery.more",
                        plan.items.len() - LISTED,
                    )));
                }
                content
                    .child(description(hint))
                    .child(list.scroll_y())
                    .child(
                        footer()
                            .child(
                                Button::new("gallery-delete-cancel")
                                    .outline()
                                    .disabled(self.pending)
                                    .label(t(cx, "common.cancel"))
                                    .on_click(|_, window, cx| window.close_dialog(cx)),
                            )
                            .child(
                                Button::new("gallery-delete-confirm")
                                    .destructive()
                                    .loading(self.pending)
                                    .disabled(self.pending)
                                    .label(t(cx, "common.delete"))
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.execute(window, cx)),
                                    ),
                            ),
                    )
            }
            Stage::Failed(message) => content.child(description(message.clone())).child(
                footer().child(
                    Button::new("gallery-delete-close")
                        .outline()
                        .label(t(cx, "common.close"))
                        .on_click(|_, window, cx| window.close_dialog(cx)),
                ),
            ),
        }
    }
}
