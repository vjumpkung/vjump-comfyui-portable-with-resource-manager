//! `use-enqueue.tsx`: queues items, then walks through the already-downloaded and
//! name-conflict outcomes. Every decision queues exactly the affected item again.

use std::collections::VecDeque;

use gpui_kit::component::{
    WindowExt as _, button::Button as NoticeButton, dialog::DialogId, notification::Notification,
};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, SharedString, Window};
use presentation::{
    commands::downloads::dl_enqueue,
    ipc::{download_dto::*, error::IpcError},
};

use super::{
    DialogBody,
    choice_dialog::{Choice, choice_body, choice_target},
    format::needs_token,
    open_dialog,
};
use crate::shared::{
    backend::Backend,
    callbacks::Callback,
    i18n::{t, tf},
    theme::RADIUS_LG,
    ui::*,
};

enum Prompt {
    Again(EnqueueItemInput, String),
    Conflict(EnqueueItemInput, String, Option<FileIdentityDto>),
}

/// What happens to the screen once a submission has an answer.
#[derive(Clone, Copy)]
pub(super) enum Then {
    /// Close the dialog the items came from.
    Close(Option<DialogId>),
    /// The first question has been answered.
    Settle,
}

pub(super) struct Enqueue {
    on_open_settings: Callback,
    prompts: VecDeque<Prompt>,
    busy: bool,
    dialog: Option<DialogId>,
}

impl Enqueue {
    pub(super) fn new(on_open_settings: Callback) -> Self {
        Self {
            on_open_settings,
            prompts: VecDeque::new(),
            busy: false,
            dialog: None,
        }
    }

    /// Runs to its end even when the dialog that asked for it has been closed.
    pub(super) fn submit(
        this: &Entity<Self>,
        items: Vec<EnqueueItemInput>,
        then: Then,
        window: &mut Window,
        cx: &mut App,
    ) {
        let queued = items.clone();
        let task = Backend::call(cx, move |s| async move { dl_enqueue(&s, queued).await });
        let this = this.clone();
        window
            .spawn(cx, async move |cx| {
                let result = task.await;
                cx.update(|window, cx| {
                    if let Then::Close(Some(origin)) = then {
                        window.close_dialog_by_id(origin, cx);
                    }
                    let (open, close) = this.update(cx, |this, cx| {
                        this.answered(items, result, window, cx);
                        if matches!(then, Then::Settle) {
                            this.busy = false;
                            this.prompts.pop_front();
                        }
                        cx.notify();
                        let close = if this.prompts.is_empty() {
                            this.dialog.take()
                        } else {
                            None
                        };
                        (!this.prompts.is_empty() && this.dialog.is_none(), close)
                    });
                    if let Some(id) = close {
                        window.close_dialog_by_id(id, cx);
                    }
                    if open {
                        open_dialog(&this, 448., window, cx);
                    }
                })
                .ok();
            })
            .detach();
    }

    fn answered(
        &mut self,
        items: Vec<EnqueueItemInput>,
        result: Result<Vec<EnqueueOutcomeDto>, IpcError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let outcomes = match result {
            Ok(outcomes) => outcomes,
            Err(error) => {
                let message = error_message(cx, &error);
                toast::error(window, cx, message);
                return;
            }
        };
        let mut queued = 0usize;
        for (item, outcome) in items.into_iter().zip(outcomes) {
            use EnqueueOutcomeDto::*;
            match outcome {
                Queued { .. } => queued += 1,
                Duplicate { .. } => {
                    let message = t(cx, "downloads.duplicate");
                    toast::info(window, cx, message);
                }
                AlreadyDownloaded { destination } => self
                    .prompts
                    .push_back(Prompt::Again(item, destination.relative_path)),
                Conflict {
                    destination,
                    current,
                } => self.prompts.push_back(Prompt::Conflict(
                    item,
                    destination.relative_path,
                    current,
                )),
                Invalid { error } if needs_token(&error.code) => settings_toast(
                    error.message.into(),
                    self.on_open_settings.clone(),
                    window,
                    cx,
                ),
                Invalid { error } => toast::error(window, cx, error.message),
                Skipped => {}
            }
        }
        if queued > 0 {
            let message = tf(cx, "downloads.queued", &[("count", queued.into())]);
            toast::success(window, cx, message);
        }
    }

    fn choose(&mut self, id: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let item = match (self.prompts.front(), id) {
            (Some(Prompt::Again(item, _)), "again") => {
                let mut item = item.clone();
                item.force = true;
                Some(item)
            }
            (Some(Prompt::Conflict(item, _, current)), "keep_both" | "overwrite") => {
                let Some(choice) = choice_target(id == "overwrite", current) else {
                    return;
                };
                let mut item = item.clone();
                item.conflict = Some(choice);
                Some(item)
            }
            _ => None,
        };
        match item {
            Some(item) => {
                self.busy = true;
                cx.notify();
                let this = cx.entity();
                // Outside this update, which `submit` needs to start its own.
                window.defer(cx, move |window, cx| {
                    Self::submit(&this, vec![item], Then::Settle, window, cx)
                });
            }
            None => {
                self.prompts.pop_front();
                if self.prompts.is_empty()
                    && let Some(id) = self.dialog.take()
                {
                    window.close_dialog_by_id(id, cx);
                }
                cx.notify();
            }
        }
    }
}

/// A failed item whose fix is a token in Settings.
fn settings_toast(message: SharedString, open: Callback, window: &mut Window, cx: &mut App) {
    let label = t(cx, "common.openSettings");
    let note = Notification::new()
        .message(message)
        .icon(icon(Lucide::OctagonX))
        .rounded(RADIUS_LG)
        .action(move |_, _, cx| {
            let open = open.clone();
            NoticeButton::new("open-settings")
                .label(label.clone())
                .on_click(cx.listener(move |note, _, window, cx| {
                    note.dismiss(window, cx);
                    open(window, cx);
                }))
        })
        .autohide(true);
    window.push_notification(note, cx);
}

impl DialogBody for Enqueue {
    fn title(&self, cx: &App) -> SharedString {
        match self.prompts.front() {
            Some(Prompt::Again(..)) => t(cx, "downloads.alreadyDownloaded"),
            Some(Prompt::Conflict(..)) => t(cx, "downloads.nameExists"),
            None => SharedString::default(),
        }
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }

    /// Dismissing skips the first question; it never counts as a destructive choice.
    fn dismiss(&mut self, cx: &mut Context<Self>) -> bool {
        if self.busy {
            return false;
        }
        self.prompts.pop_front();
        cx.notify();
        let done = self.prompts.is_empty();
        if done {
            self.dialog = None;
        }
        done
    }
}

impl Render for Enqueue {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let skip = Choice {
            id: "skip",
            label: t(cx, "common.skip"),
            variant: ButtonVariant::Outline,
            disabled: false,
        };
        let (description, note, choices) = match self.prompts.front() {
            Some(Prompt::Again(_, path)) => (
                tf(cx, "downloads.sameChecksum", &[("path", path.into())]),
                None,
                vec![
                    skip,
                    Choice {
                        id: "again",
                        label: t(cx, "downloads.again"),
                        variant: ButtonVariant::Default,
                        disabled: false,
                    },
                ],
            ),
            Some(Prompt::Conflict(_, path, current)) => (
                tf(cx, "downloads.pathExists", &[("path", path.into())]),
                Some(t(
                    cx,
                    if current.is_some() {
                        "downloads.overwriteDisclosure"
                    } else {
                        "downloads.nameInUse"
                    },
                )),
                vec![
                    skip,
                    Choice {
                        id: "keep_both",
                        label: t(cx, "downloads.keepBoth"),
                        variant: ButtonVariant::Outline,
                        disabled: false,
                    },
                    Choice {
                        id: "overwrite",
                        label: t(cx, "downloads.overwrite"),
                        variant: ButtonVariant::Destructive,
                        disabled: current.is_none(),
                    },
                ],
            ),
            None => return gpui_kit::div(),
        };
        choice_body(description, note, choices, self.busy, Self::choose, cx)
    }
}
