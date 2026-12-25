//! `update-progress-dialog.tsx` and `node-progress-table.tsx`.

use gpui_kit::component::{Sizable as _, dialog::DialogFooter};
use gpui_kit::{AnyElement, App, FontWeight, Role, SharedString, Window, div, prelude::*, px};

use super::actions::Finished;
use super::model::FailureKind;
use crate::shared::{
    i18n::{t, tf},
    theme::{PaletteExt as _, RADIUS_LG},
    ui::{Button, INNER_RADIUS, Lucide, ScrollY as _, sized_icon, spinner},
};

/// One row of the progress table.
pub(super) struct ProgressRow {
    pub name: SharedString,
    pub note: Option<SharedString>,
    pub status: AnyElement,
}

pub(super) fn progress_table(rows: Vec<ProgressRow>, window: &Window, cx: &App) -> AnyElement {
    let p = *cx.palette();
    let status = || div().w(px(192.)).flex_shrink_0().px_3();
    let header = div()
        .flex()
        .w_full()
        .py_2()
        .bg(p.muted)
        .rounded_t(INNER_RADIUS)
        .text_xs()
        .line_height(px(16.))
        .text_color(p.muted_foreground)
        .font_weight(FontWeight::MEDIUM)
        .child(div().flex_1().min_w_0().px_3().child(t(cx, "common.name")))
        .child(status().child(t(cx, "common.status")));
    div()
        .flex()
        .flex_col()
        .min_w_0()
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(p.border)
        .overflow_hidden()
        .text_sm()
        .line_height(px(20.))
        .child(header)
        .child(
            div()
                .id("progress-rows")
                .role(Role::Table)
                .aria_label(t(cx, "customNodes.updateProgress.nodes"))
                .flex()
                .flex_col()
                .max_h(window.viewport_size().height * 0.45)
                .children(rows.into_iter().map(|row| {
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .w_full()
                        .py_1p5()
                        .border_t_1()
                        .border_color(p.border)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .px_3()
                                .child(
                                    div()
                                        .truncate()
                                        .font_weight(FontWeight::MEDIUM)
                                        .child(row.name),
                                )
                                .when_some(row.note, |cell, note| {
                                    cell.child(
                                        div()
                                            .truncate()
                                            .text_xs()
                                            .text_color(p.muted_foreground)
                                            .child(note),
                                    )
                                }),
                        )
                        .child(status().flex().child(row.status))
                }))
                .scroll_y(),
        )
        .into_any_element()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tone {
    Success,
    Failed,
    Cancelled,
}

/// What a finished update shows in place of the running state.
pub(super) struct ProgressResult {
    pub tone: Tone,
    pub title: SharedString,
    pub message: SharedString,
}

pub(super) fn update_result(finished: &Finished, cx: &App) -> ProgressResult {
    let name: SharedString = finished.name.clone().into();
    match &finished.failure {
        None => ProgressResult {
            tone: Tone::Success,
            title: tf(
                cx,
                "customNodes.updateProgress.succeeded",
                &[("name", name.into())],
            ),
            message: t(
                cx,
                if finished.cleanup_pending {
                    "customNodes.cleanupHint"
                } else {
                    "customNodes.updateProgress.succeededHint"
                },
            ),
        },
        Some(failure) => {
            let cancelled = failure.kind == FailureKind::Cancelled;
            ProgressResult {
                tone: if cancelled {
                    Tone::Cancelled
                } else {
                    Tone::Failed
                },
                title: tf(
                    cx,
                    if cancelled {
                        "customNodes.updateProgress.cancelled"
                    } else {
                        "customNodes.updateProgress.failed"
                    },
                    &[("name", name.into())],
                ),
                message: format!(
                    "{} {}",
                    failure.message.get(cx),
                    t(cx, "customNodes.updateProgress.nextStep")
                )
                .into(),
            }
        }
    }
}

pub(super) struct Progress {
    pub title: SharedString,
    pub description: SharedString,
    pub nodes: Vec<SharedString>,
    pub preparing: bool,
    pub cancel_requested: bool,
    pub result: Option<ProgressResult>,
}

/// The whole dialog body: one title, what is happening and each node's state.
pub(super) fn progress_content(
    progress: Progress,
    on_cancel: impl Fn(&mut Window, &mut App) + 'static,
    on_close: impl Fn(&mut Window, &mut App) + 'static,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let p = *cx.palette();
    let tone = progress.result.as_ref().map(|result| result.tone);
    let status_key = match tone {
        Some(Tone::Success) => "common.completed",
        Some(Tone::Cancelled) => "common.cancelled",
        Some(Tone::Failed) => "common.failed",
        None if progress.preparing => "customNodes.batch.status.preparing",
        None => "customNodes.batch.status.applying",
    };
    let icon = match tone {
        Some(Tone::Success) => div()
            .text_color(p.primary)
            .child(sized_icon(Lucide::Check, px(20.)))
            .into_any_element(),
        Some(_) => div()
            .text_color(p.destructive_ink)
            .child(sized_icon(Lucide::CircleX, px(20.)))
            .into_any_element(),
        None => div()
            .text_color(p.primary)
            .child(spinner().with_size(px(20.)))
            .into_any_element(),
    };
    let (title, description) = match &progress.result {
        Some(result) => (result.title.clone(), result.message.clone()),
        None if progress.cancel_requested => (progress.title, t(cx, "customNodes.cancelRequested")),
        None => (progress.title, progress.description),
    };
    let rows = progress
        .nodes
        .into_iter()
        .map(|name| ProgressRow {
            name,
            note: None,
            status: div().child(t(cx, status_key)).into_any_element(),
        })
        .collect();
    let footer = if tone.is_some() {
        Button::new("progress-close")
            .label(t(cx, "common.close"))
            .on_click(move |_, window, cx| on_close(window, cx))
    } else {
        Button::new("progress-cancel")
            .outline()
            .label(t(
                cx,
                if progress.preparing {
                    "customNodes.cancelPreparation"
                } else {
                    "customNodes.review.requestCancel"
                },
            ))
            .disabled(progress.cancel_requested)
            .on_click(move |_, window, cx| on_cancel(window, cx))
    };
    div()
        .flex()
        .flex_col()
        .gap_4()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_start()
                .gap_3()
                .min_w_0()
                .child(div().mt_1().flex_shrink_0().child(icon))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .gap_2()
                        .min_w_0()
                        .child(
                            div()
                                .truncate()
                                .text_base()
                                .line_height(px(24.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(title),
                        )
                        .child(
                            div()
                                .line_clamp(4)
                                .text_sm()
                                .line_height(px(20.))
                                .text_color(p.muted_foreground)
                                .child(description),
                        ),
                ),
        )
        .child(progress_table(rows, window, cx))
        .child(DialogFooter::new().child(footer))
        .into_any_element()
}
