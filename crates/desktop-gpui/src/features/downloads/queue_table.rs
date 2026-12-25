//! `queue-table.tsx`: the queue and history, with its remove and resume-conflict
//! dialogs. Only the rows in view are drawn, and past 200 rows the table also scrolls on
//! its own.

use std::rc::Rc;

use gpui_kit::base::{A11yDisabledExt as _, Progress, ScrollBounce};
use gpui_kit::component::{WindowExt as _, dialog::DialogId};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Context, Entity, FontWeight, Hsla, KeyDownEvent, ScrollStrategy, SharedString,
    Window, div, px, relative, uniform_list,
};
use presentation::{
    commands::downloads::{dl_cancel, dl_pause, dl_remove, dl_resume, dl_retry},
    ipc::download_dto::*,
};

use super::{
    DialogBody, DownloadsPage,
    choice_dialog::{Choice, choice_body, choice_target},
    dialog_body, dialog_footer,
    format::{active, needs_token, percent, progress_text},
    open_dialog,
    status_chip::{integrity_chip, status_chip},
};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    stores::DownloadsStore,
    theme::{MONO_FONT, PaletteExt as _, RADIUS_FULL},
    ui::*,
};

const ROW_HEIGHT: f32 = 92.;
const WINDOW_AFTER: usize = 200;

#[derive(Clone, Copy)]
enum JobAction {
    Pause,
    Resume,
    Retry,
    Cancel,
}

fn bar(id: SharedString, value: f32, fill: Hsla, label: SharedString, cx: &App) -> Progress {
    Progress::new(id)
        .value(value)
        .accessibility_label(label)
        .h(px(6.))
        .w_full()
        .overflow_hidden()
        .rounded(RADIUS_FULL)
        .bg(cx.palette().muted)
        .child(
            div()
                .h_full()
                .w(relative(value / 100.))
                .rounded(RADIUS_FULL)
                .bg(fill),
        )
}

/// A 12px line that ends in an ellipsis and shows itself in full on hover.
fn line(id: String, text: String) -> impl IntoElement {
    div()
        .id(SharedString::from(id))
        .w_full()
        .truncate()
        .font_family(MONO_FONT)
        .text_xs()
        .line_height(px(16.))
        .tooltip(tooltip(text.clone()))
        .child(text)
}

impl DownloadsPage {
    pub(super) fn queue_table(
        &mut self,
        ids: Rc<[String]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.focus.retain(|id, _| ids.contains(id));
        for id in ids.iter() {
            self.focus
                .entry(id.clone())
                .or_insert_with(|| cx.focus_handle().tab_stop(true));
        }
        let columns: Rc<[Column]> = vec![
            Column::new(t(cx, "common.download")).top(),
            Column::new(t(cx, "common.status")).width(px(176.)).top(),
            Column::new(t(cx, "common.progress")).top(),
            Column::new(t(cx, "common.actions"))
                .width(px(144.))
                .end()
                .top(),
        ]
        .into();
        let count = ids.len();
        let body = if count > WINDOW_AFTER {
            let height = px(ROW_HEIGHT * count as f32).min(window.viewport_size().height * 0.7);
            let columns = columns.clone();
            let list = uniform_list(
                "download-queue",
                count,
                cx.processor(move |page, range: std::ops::Range<usize>, window, cx| {
                    range
                        .map(|index| {
                            div()
                                .h(px(ROW_HEIGHT))
                                .overflow_hidden()
                                .child(page.row(index, &ids, &columns, window, cx))
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .w_full()
            .h(height);
            // Claims the wheel ahead of the scrolling page.
            ScrollBounce::new("download-queue-wheel", &self.scroll, list).into_any_element()
        } else {
            // A long error can need more height in a narrow window, and the last row has
            // no rule. These few keep their own height.
            let store = self.store.read(cx);
            let own_height: Vec<usize> = (0..count)
                .filter(|&index| {
                    index + 1 == count
                        || store
                            .job(&ids[index])
                            .is_some_and(|job| active(job.state) && job.error.is_some())
                })
                .collect();
            let focused = ids
                .iter()
                .position(|id| self.focus[id].contains_focused(window, cx));
            let mut body = div();
            let mut next = 0;
            for index in own_height {
                let row = cx.processor({
                    let (ids, columns) = (ids.clone(), columns.clone());
                    move |page, index: usize, window, cx| {
                        page.row(index, &ids, &columns, window, cx)
                    }
                });
                body = body
                    .child(visible_rows(next..index, px(ROW_HEIGHT), focused, row))
                    .child(self.row(index, &ids, &columns, window, cx));
                next = index + 1;
            }
            body.into_any_element()
        };
        table_frame(cx)
            .child(TableHeader::new(&columns))
            .child(body)
            .into_any_element()
    }

    fn row(
        &self,
        index: usize,
        ids: &Rc<[String]>,
        columns: &Rc<[Column]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use DownloadStateDto::*;
        let p = *cx.palette();
        let id = ids[index].clone();
        let store = self.store.read(cx);
        let (Some(job), Some(focus)) = (store.job(&id), self.focus.get(&id)) else {
            return div().into_any_element();
        };
        let sample = store.progress(&id);
        let name: SharedString = job.destination.filename.clone().into();
        let state = job.state;

        let download = div()
            .h(px(ROW_HEIGHT - 21.))
            .w_full()
            .min_w_0()
            .child(
                div()
                    .id(SharedString::from(format!("name-{id}")))
                    .w_full()
                    .truncate()
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(20.))
                    .tooltip(tooltip(name.clone()))
                    .child(name.clone()),
            )
            .child(
                div()
                    .text_color(p.muted_foreground)
                    .child(line(
                        format!("path-{id}"),
                        job.destination.relative_path.clone(),
                    ))
                    .child(line(format!("label-{id}"), job.label.clone())),
            );

        let status = div()
            .flex()
            .flex_col()
            .items_start()
            .gap_1()
            .child(status_chip(cx, state))
            .when(state == Completed, |this| {
                this.child(integrity_chip(cx, job.verified))
            });

        // `py-2`: two pixels above the other cells.
        let mut progress = div()
            .w_full()
            .min_w_0()
            .mt(px(-2.))
            .whitespace_normal()
            .text_xs()
            .line_height(px(16.));
        if matches!(state, Downloading | Verifying | Paused) {
            let done = sample.map_or(job.bytes_done, |sample| sample.bytes);
            let total = sample.map_or(&job.size, |sample| &sample.total);
            let fill = if state == Paused {
                p.accent
            } else {
                p.secondary
            };
            let text: SharedString = if job.finalizing {
                t(cx, "downloads.finalizing")
            } else {
                progress_text(cx, job, sample).into()
            };
            progress = progress.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(bar(
                        format!("progress-{id}").into(),
                        percent(done, total),
                        fill,
                        tf(cx, "downloads.progressOf", &[("filename", (&name).into())]),
                        cx,
                    ))
                    .child(div().text_color(p.muted_foreground).child(text)),
            );
        }
        if state == Queued && job.retry_count > 0 {
            progress = progress.child(div().text_color(p.muted_foreground).child(tf(
                cx,
                "downloads.retryAttempt",
                &[("attempt", (job.retry_count + 1).into())],
            )));
        }
        if let Some(error) = &job.error
            && state != Completed
        {
            let message: SharedString = error.message.clone().into();
            let open = self.props.on_open_settings.clone();
            progress = progress.child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_1()
                    .child(
                        div()
                            .id(SharedString::from(format!("error-{id}")))
                            .w_full()
                            .text_ellipsis()
                            .line_clamp(2)
                            .text_color(p.destructive_ink)
                            .tooltip(tooltip(message.clone()))
                            .child(message),
                    )
                    .when(needs_token(&error.code), |this| {
                        this.child(
                            Button::new(SharedString::from(format!("settings-{id}")))
                                .outline()
                                .sm()
                                .label(t(cx, "common.openSettings"))
                                .on_click(move |_, window, cx| open(window, cx)),
                        )
                    }),
            );
        }
        if state == Paused && job.restarts_from_zero && !job.finalizing {
            progress = progress.child(
                div()
                    .text_color(p.muted_foreground)
                    .child(t(cx, "downloads.resumeRestartHint")),
            );
        }

        let busy = self.pending.contains(&id);
        let action =
            |kind: &str,
             icon: Lucide,
             label: SharedString,
             title: SharedString,
             action: JobAction| {
                let job = id.clone();
                Button::new(SharedString::from(format!("{kind}-{id}")))
                    .ghost()
                    .size(ButtonSize::IconSm)
                    .icon(icon)
                    .accessibility_label(label)
                    .tooltip(title)
                    .disabled(busy)
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.act(job.clone(), action, window, cx)
                    }))
            };
        let file = |key: &'static str| tf(cx, key, &[("filename", (&name).into())]);
        let mut buttons = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap_1()
            .w_full();
        if matches!(state, Queued | Resolving | Downloading) {
            let title = if job.restarts_from_zero {
                "downloads.pauseRestart"
            } else {
                "common.pause"
            };
            buttons = buttons.child(action(
                "pause",
                Lucide::Pause,
                file("downloads.pauseFile"),
                t(cx, title),
                JobAction::Pause,
            ));
        }
        if state == Paused {
            if job.decision_id.is_some() {
                let job = id.clone();
                buttons = buttons.child(
                    Button::new(SharedString::from(format!("resolve-{id}")))
                        .outline()
                        .sm()
                        .px_2()
                        .text_xs()
                        .label(t(cx, "downloads.resolveConflict"))
                        .disabled(busy)
                        .on_click(cx.listener(move |page, _, window, cx| {
                            page.open_conflict(job.clone(), window, cx)
                        })),
                );
            } else {
                let title = if job.restarts_from_zero {
                    "downloads.resumeRestart"
                } else {
                    "common.resume"
                };
                buttons = buttons.child(action(
                    "resume",
                    Lucide::Play,
                    file("downloads.resumeFile"),
                    t(cx, title),
                    JobAction::Resume,
                ));
            }
        }
        if state == Failed {
            buttons = buttons.child(action(
                "retry",
                Lucide::RotateCw,
                file("downloads.retryFile"),
                t(cx, "common.retry"),
                JobAction::Retry,
            ));
        }
        if active(state) && !job.finalizing {
            buttons = buttons.child(action(
                "cancel",
                Lucide::X,
                file("downloads.cancelFile"),
                t(cx, "common.cancel"),
                JobAction::Cancel,
            ));
        }
        if !active(state) && (!job.finalizing || state == Completed) {
            let job_id = id.clone();
            let generation = job.generation;
            buttons = buttons.child(
                Button::new(SharedString::from(format!("remove-{id}")))
                    .ghost()
                    .size(ButtonSize::IconSm)
                    .icon(Lucide::Trash2)
                    .tooltip(t(cx, "downloads.removeFromList"))
                    .disabled(busy)
                    .on_click(cx.listener(move |_, _, window, cx| {
                        let view = cx.new(|_| RemoveConfirm::new(job_id.clone(), generation));
                        open_dialog(&view, 448., window, cx);
                    })),
            );
        }

        let focused = focus.is_focused(window) && window.last_input_was_keyboard();
        let row = TableRow::new(SharedString::from(format!("job-{id}")), columns)
            .index(index)
            .last(index + 1 == ids.len())
            .selected(focused)
            .cell(download)
            .cell(status)
            .cell(progress)
            .cell(buttons);
        let handle = focus.clone();
        let ids = ids.clone();
        div()
            .id(SharedString::from(format!("row-{id}")))
            .relative()
            .track_focus(focus)
            // The arrows move between rows only while the row itself has focus.
            .on_key_down(cx.listener(move |page, event: &KeyDownEvent, window, cx| {
                if !handle.is_focused(window) {
                    return;
                }
                let next = match event.keystroke.key.as_str() {
                    "down" => index + 1,
                    "up" if index > 0 => index - 1,
                    _ => return,
                };
                let Some(focus) = ids.get(next).and_then(|id| page.focus.get(id)) else {
                    return;
                };
                window.focus(focus, cx);
                page.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                cx.stop_propagation();
                cx.notify();
            }))
            .child(row)
            .when(focused, |this| {
                this.child(div().absolute().inset_0().border_2().border_color(p.ring))
            })
            // Registers the row as a control, so the page scrolls to it when the keyboard
            // moves there.
            .a11y_disabled(false)
            .into_any_element()
    }

    fn act(&mut self, id: String, action: JobAction, window: &mut Window, cx: &mut Context<Self>) {
        if !self.pending.insert(id.clone()) {
            return;
        }
        cx.notify();
        let job = id.clone();
        let task = Backend::call(cx, move |s| async move {
            match action {
                JobAction::Pause => dl_pause(&s, job).await.map(drop),
                JobAction::Resume => dl_resume(&s, job, None).await.map(drop),
                JobAction::Retry => dl_retry(&s, job).await.map(drop),
                JobAction::Cancel => dl_cancel(&s, job).await.map(drop),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |page, window, cx| {
                page.pending.remove(&id);
                if let Err(error) = result {
                    let message = error_message(cx, &error);
                    toast::error(window, cx, message);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_conflict(&mut self, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.store.clone();
        let view = cx.new(|cx| ResumeConflict::new(store, id, window, cx));
        open_dialog(&view, 448., window, cx);
    }
}

struct RemoveConfirm {
    job: String,
    generation: f64,
    pending: bool,
    dialog: Option<DialogId>,
}

impl RemoveConfirm {
    fn new(job: String, generation: f64) -> Self {
        Self {
            job,
            generation,
            pending: false,
            dialog: None,
        }
    }

    fn remove(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        self.pending = true;
        cx.notify();
        let (job, generation) = (self.job.clone(), self.generation);
        let task = Backend::call(
            cx,
            move |s| async move { dl_remove(&s, job, generation).await },
        );
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| {
                view.pending = false;
                match result {
                    Ok(()) => {
                        if let Some(id) = view.dialog {
                            window.close_dialog_by_id(id, cx);
                        }
                    }
                    Err(error) => {
                        let message = error_message(cx, &error);
                        toast::error(window, cx, message);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl DialogBody for RemoveConfirm {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "downloads.removeTitle")
    }

    fn locked(&self) -> bool {
        self.pending
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }
}

impl Render for RemoveConfirm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        dialog_body(cx, t(cx, "downloads.removeDescription")).child(
            dialog_footer()
                .child(
                    Button::new("remove-keep")
                        .outline()
                        .label(t(cx, "common.cancel"))
                        .disabled(self.pending)
                        .on_click(cx.listener(|view, _, window, cx| {
                            if let Some(id) = view.dialog {
                                window.close_dialog_by_id(id, cx);
                            }
                        })),
                )
                .child(
                    Button::new("remove-confirm")
                        .destructive()
                        .label(t(cx, "downloads.remove"))
                        .disabled(self.pending)
                        .on_click(cx.listener(|view, _, window, cx| view.remove(window, cx))),
                ),
        )
    }
}

/// A finished download that found its destination taken. It reads the live job, so a
/// refreshed prompt carries the newest observed identity.
struct ResumeConflict {
    store: Entity<DownloadsStore>,
    job: String,
    busy: bool,
    dialog: Option<DialogId>,
}

impl ResumeConflict {
    fn new(
        store: Entity<DownloadsStore>,
        job: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.observe_in(&store, window, |view, store, window, cx| {
            if store.read(cx).job(&view.job).is_none() {
                view.close(window, cx);
            }
            cx.notify();
        })
        .detach();
        Self {
            store,
            job,
            busy: false,
            dialog: None,
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn choose(&mut self, choice: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(job) = self.store.read(cx).job(&self.job) else {
            return;
        };
        if self.busy {
            return;
        }
        let id = self.job.clone();
        let abandon = choice == "cancel";
        let resume = if abandon {
            None
        } else {
            let Some(choice) = choice_target(choice == "overwrite", &job.conflict_current) else {
                return;
            };
            Some(ResumeDecisionDto {
                decision_id: job.decision_id.clone().unwrap_or_default(),
                choice,
            })
        };
        self.busy = true;
        cx.notify();
        let task = Backend::call(cx, move |s| async move {
            match resume {
                Some(decision) => dl_resume(&s, id, Some(decision)).await.map(drop),
                None => dl_cancel(&s, id).await.map(drop),
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |view, window, cx| {
                view.busy = false;
                // A stale decision keeps the dialog open: the job now carries a fresh prompt.
                let failed = result.is_err();
                if let Err(error) = result {
                    let message = error_message(cx, &error);
                    toast::error(window, cx, message);
                }
                if abandon || !failed {
                    view.close(window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl DialogBody for ResumeConflict {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "downloads.fileAppeared")
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }

    fn dismiss(&mut self, _: &mut Context<Self>) -> bool {
        self.dialog = None;
        true
    }
}

impl Render for ResumeConflict {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(job) = self.store.read(cx).job(&self.job) else {
            return div();
        };
        let identified = job.conflict_current.is_some();
        let path: SharedString = job.destination.relative_path.clone().into();
        let description = tf(
            cx,
            "downloads.finishedConflict",
            &[("path", (&path).into())],
        );
        let choice = |id, key, variant, disabled| Choice {
            id,
            label: t(cx, key),
            variant,
            disabled,
        };
        let choices = vec![
            choice(
                "cancel",
                "downloads.cancelDownload",
                ButtonVariant::Outline,
                false,
            ),
            choice(
                "keep_both",
                "downloads.keepBoth",
                ButtonVariant::Outline,
                false,
            ),
            choice(
                "overwrite",
                "downloads.overwrite",
                ButtonVariant::Destructive,
                !identified,
            ),
        ];
        let note = Some(t(cx, "downloads.overwriteDisclosure"));
        choice_body(description, note, choices, self.busy, Self::choose, cx)
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, Entity, Pixels, PlatformInput, ScrollDelta, ScrollEvent, Size,
        TestAppContext, Window, point, px, size,
    };
    use presentation::ipc::download_dto::*;

    use super::super::{DownloadsPage, DownloadsPageProps};
    use crate::features::comfy_runtime::test_support::{act, offline, open_page};
    use crate::shared::stores::{
        Stores,
        downloads_tests::{fill, job},
    };

    fn queued(i: usize) -> DownloadJobDto {
        job(&format!("j{i}"), DownloadStateDto::Queued, 1.)
    }

    fn open(
        cx: &mut TestAppContext,
        window: Size<Pixels>,
        jobs: Vec<DownloadJobDto>,
    ) -> (Entity<DownloadsPage>, AnyWindowHandle) {
        offline(cx);
        cx.update(|cx| {
            let store = Stores::global(cx).downloads.clone();
            store.update(cx, |store, _| fill(store, jobs));
        });
        let props = DownloadsPageProps {
            on_open_settings: Rc::new(|_, _| {}),
        };
        open_page(cx, window, |window, cx| {
            DownloadsPage::new(props, window, cx)
        })
    }

    /// Presses an arrow key; row `n` then has the focus and is in view.
    fn arrow(
        cx: &mut TestAppContext,
        window: AnyWindowHandle,
        page: &Entity<DownloadsPage>,
        key: &str,
        n: usize,
    ) {
        act(cx, window, |window, cx| window.press(key, cx));
        act(cx, window, |window, cx| {
            let focus = &page.read(cx).focus[&format!("j{n}")];
            assert!(focus.is_focused(window), "{key} to j{n}");
            assert!(focus.is_rendered(window), "{key} to j{n}");
            let cancel = window.find(format!("cancel-j{n}"));
            assert!(cancel.visible(), "{key} to j{n}");
        });
    }

    #[gpui_kit::test]
    fn a_queue_mounts_the_rows_in_view_and_around_the_focused_one(cx: &mut TestAppContext) {
        let jobs = (0..150).map(queued).collect();
        let (page, window) = open(cx, size(px(1200.), px(600.)), jobs);
        let mounted = act(cx, window, |window, _| {
            (0..150)
                .filter(|i| window.try_find(format!("cancel-j{i}")).is_some())
                .collect::<Vec<_>>()
        });
        assert!(mounted.len() < 15, "{mounted:?}");
        assert!(
            mounted.contains(&0) && mounted.contains(&149),
            "{mounted:?}"
        );
        // Three header buttons, then the first row.
        for _ in 0..4 {
            act(cx, window, |window, cx| window.press("tab", cx));
        }
        act(cx, window, |window, cx| {
            window.scroll(
                "cancel-j2",
                ScrollDelta::Pixels(point(px(0.), px(-5000.))),
                cx,
            );
        });
        act(cx, window, |window, _| {
            assert!(window.try_find("cancel-j55").is_some());
            assert!(window.try_find("cancel-j20").is_none());
            // The focused row is still mounted, but out of view.
            assert!(!window.find("cancel-j0").visible());
            let y = |id: &'static str| window.find(id).bounds().top();
            assert_eq!(y("cancel-j60") - y("cancel-j55"), px(5. * 92.));
        });
        // The arrows go on from the focused row, and the page follows them.
        for n in 1..=12 {
            arrow(cx, window, &page, "down", n);
        }
        // The rows passed the bottom edge of the window, so this one sits at it.
        act(cx, window, |window, _| {
            assert!(window.find("cancel-j12").bounds().top() > px(500.));
        });
        act(cx, window, |window, cx| window.press("tab", cx));
        act(cx, window, |window, _| {
            let pause = window.find("pause-j12");
            assert_eq!(pause.focused(), Some(true));
            assert!(pause.visible());
        });
        // Back on the row, then up past the top edge.
        act(cx, window, |window, cx| window.press("shift-tab", cx));
        for n in (0..12).rev() {
            arrow(cx, window, &page, "up", n);
        }
        act(cx, window, |window, _| {
            assert!(window.find("cancel-j0").bounds().top() < px(100.));
        });
    }

    #[gpui_kit::test]
    fn the_arrows_keep_the_row_of_a_long_queue_in_view(cx: &mut TestAppContext) {
        let jobs = (0..250).map(queued).collect();
        let (page, window) = open(cx, size(px(1200.), px(600.)), jobs);
        // Three header buttons, then the first row.
        for _ in 0..4 {
            act(cx, window, |window, cx| window.press("tab", cx));
        }
        for n in 1..=12 {
            arrow(cx, window, &page, "down", n);
        }
        // The list scrolled on its own, past its bottom edge.
        act(cx, window, |window, _| {
            assert!(window.try_find("cancel-j0").is_none());
        });
    }

    #[gpui_kit::test]
    fn tab_walks_every_stop_of_the_queue_both_ways(cx: &mut TestAppContext) {
        // The first twenty jobs are being finalized, so their rows have no buttons.
        let jobs = (0..40)
            .map(|i| {
                let mut job = queued(i);
                if i < 20 {
                    job.state = DownloadStateDto::Verifying;
                    job.finalizing = true;
                }
                job
            })
            .collect();
        let (page, window) = open(cx, size(px(1200.), px(400.)), jobs);
        // Each row, then the buttons of the rows that have them.
        let stops: Vec<(usize, Option<&str>)> = (0..40)
            .flat_map(|i| {
                let buttons: &[&str] = if i < 20 { &[] } else { &["pause", "cancel"] };
                std::iter::once((i, None))
                    .chain(buttons.iter().map(move |button| (i, Some(*button))))
            })
            .collect();
        // Past the three header buttons.
        for _ in 0..3 {
            act(cx, window, |window, cx| window.press("tab", cx));
        }
        let mut step = |key: &str, (i, button): (usize, Option<&str>)| {
            act(cx, window, |window, cx| window.press(key, cx));
            act(cx, window, |window, cx| match button {
                None => {
                    let focus = &page.read(cx).focus[&format!("j{i}")];
                    assert!(focus.is_focused(window), "{key} to row j{i}");
                }
                Some(button) => {
                    let id = format!("{button}-j{i}");
                    let target = window.find(id.clone());
                    assert_eq!(target.focused(), Some(true), "{key} to {id}");
                    assert!(target.visible(), "{key} to {id}");
                }
            });
        };
        for &stop in &stops {
            step("tab", stop);
        }
        for &stop in stops.iter().rev().skip(1) {
            step("shift-tab", stop);
        }
        // Down to j5, a row without buttons.
        for &stop in &stops[1..=5] {
            step("tab", stop);
        }
        // Every row above the last is 92px tall and the last one is always built, so its
        // button tells where row `i` starts.
        let row_top = |window: &Window, i: usize| {
            window.find("cancel-j39").bounds().top() - px(10. + 92. * (39 - i) as f32)
        };
        for (from, key, to) in [(5, "tab", 6), (6, "shift-tab", 5)] {
            act(cx, window, |window, cx| {
                let wheel = ScrollEvent {
                    position: point(px(600.), px(200.)),
                    delta: ScrollDelta::Pixels(point(px(0.), px(-2500.))),
                    ..Default::default()
                };
                window.dispatch_event(PlatformInput::Scroll(wheel), cx);
            });
            act(cx, window, |window, _| {
                // Far above the view, beyond the rows drawn past its edge.
                let top = row_top(window, from);
                assert!(top < px(-5. * 92.), "j{from}: {top:?}");
            });
            act(cx, window, |window, cx| window.press(key, cx));
            act(cx, window, |window, cx| {
                let focus = &page.read(cx).focus[&format!("j{to}")];
                assert!(focus.is_focused(window), "{key} to row j{to}");
                let top = row_top(window, to);
                assert!(
                    top >= px(0.) && top + px(92.) <= px(400.),
                    "{key} to row j{to}: {top:?}"
                );
            });
        }
    }

    #[gpui_kit::test]
    fn a_row_with_a_long_error_keeps_its_own_height(cx: &mut TestAppContext) {
        let mut paused = queued(0);
        paused.state = DownloadStateDto::Paused;
        paused.restarts_from_zero = true;
        paused.error = Some(DownloadErrorDto {
            code: "network".into(),
            message: "The network connection failed.".into(),
        });
        let jobs = std::iter::once(paused).chain((1..4).map(queued)).collect();
        let (_, window) = open(cx, size(px(640.), px(600.)), jobs);
        act(cx, window, |window, _| {
            let top = |id: &'static str| window.find(id).bounds().top();
            assert!(top("cancel-j1") - top("cancel-j0") > px(92.));
            assert_eq!(top("cancel-j2") - top("cancel-j1"), px(92.));
        });
    }
}
