//! `use-guarded.tsx` and the replace prompt: runs a mutating command; a locked file
//! offers Retry and "Stop ComfyUI and retry", anything else becomes a toast.

use gpui_kit::component::{WindowExt as _, dialog::DialogId};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, SharedString, Task, WeakEntity, Window};
use presentation::{
    commands::library::{model_identify, model_move, model_rename},
    ipc::{error::IpcError, library_dto::*},
};

use super::{DialogBody, LibraryPage, dialog_body, dialog_footer, model_list::key, open_dialog};
use crate::shared::{
    backend::Backend,
    callbacks::Action,
    i18n::{t, tf},
    ui::*,
};

#[derive(Clone)]
pub(super) enum Guarded {
    /// The input and the model's name, which the replace prompt quotes.
    Identify(IdentifyInput, String),
    Rename(RenameInput),
    Move(MoveInput),
}

enum Done {
    Placed(ModelLocationDto),
    Identified(IdentifyOutcomeDto),
}

/// The dialogs waiting on a command: its own, and the locked prompt retrying it.
#[derive(Clone, Copy, Default)]
pub(super) struct Origin {
    pub dialog: Option<DialogId>,
    pub locked: Option<DialogId>,
}

impl LibraryPage {
    pub(super) fn identify(
        &mut self,
        location: ModelLocationDto,
        name: String,
        replace_existing: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.identifying {
            return;
        }
        self.identifying = true;
        cx.notify();
        let input = IdentifyInput {
            location,
            replace_existing,
        };
        self.run(
            Guarded::Identify(input, name),
            Origin::default(),
            window,
            cx,
        )
        .detach();
    }

    pub(super) fn run(
        &mut self,
        operation: Guarded,
        origin: Origin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let command = operation.clone();
        let task = Backend::call(cx, move |s| async move {
            Ok(match command {
                Guarded::Identify(input, _) => Done::Identified(model_identify(&s, input).await?),
                Guarded::Rename(input) => Done::Placed(model_rename(&s, input).await?),
                Guarded::Move(input) => Done::Placed(model_move(&s, input).await?),
            })
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |page, window, cx| {
                page.finished(operation, origin, result, window, cx)
            })
            .ok();
        })
    }

    fn finished(
        &mut self,
        operation: Guarded,
        origin: Origin,
        result: Result<Done, IpcError>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(operation, Guarded::Identify(..)) {
            self.identifying = false;
        }
        cx.notify();
        let close = |dialog: Option<DialogId>, window: &mut Window, cx: &mut App| {
            if let Some(id) = dialog {
                window.close_dialog_by_id(id, cx);
            }
        };
        let done = match result {
            Ok(done) => done,
            Err(error) if error.code == "model_locked" => {
                if origin.locked.is_none() {
                    let page = cx.weak_entity();
                    let stop = self.props.on_stop_comfy.clone();
                    let view = cx.new(|_| LockedPrompt {
                        page,
                        stop,
                        operation,
                        dialog_behind: origin.dialog,
                        busy: false,
                        dialog: None,
                    });
                    open_dialog(&view, window, cx);
                }
                return;
            }
            Err(error) => {
                close(origin.locked, window, cx);
                let message = error_message(cx, &error);
                toast::error(window, cx, message);
                return;
            }
        };
        close(origin.locked, window, cx);
        match done {
            Done::Placed(location) => {
                self.active_key = Some(key(&location));
                close(origin.dialog, window, cx);
            }
            Done::Identified(outcome) => match outcome {
                IdentifyOutcomeDto::SidecarsExist { .. } => {
                    if let Guarded::Identify(input, name) = operation {
                        let page = cx.weak_entity();
                        let view = cx.new(|_| ReplaceConfirm {
                            page,
                            location: input.location,
                            name,
                            dialog: None,
                        });
                        open_dialog(&view, window, cx);
                    }
                }
                IdentifyOutcomeDto::NotIdentified { .. } => {
                    let message = t(cx, "library.notIdentified");
                    toast::info(window, cx, message);
                }
                IdentifyOutcomeDto::Identified {
                    version, preview, ..
                } => {
                    let text = if preview == PreviewDto::Written {
                        "library.identified"
                    } else {
                        "library.identifiedNoPreview"
                    };
                    let message = tf(cx, text, &[("name", version.model_name.into())]);
                    toast::success(window, cx, message);
                    // New sidecars may sit behind unchanged facts.
                    self.details_key = None;
                }
            },
        }
        self.store.update(cx, |store, cx| store.refresh(cx));
        self.sync_details(cx);
    }
}

struct LockedPrompt {
    page: WeakEntity<LibraryPage>,
    stop: Action<()>,
    operation: Guarded,
    /// The dialog that asked for the command, still open underneath.
    dialog_behind: Option<DialogId>,
    busy: bool,
    dialog: Option<DialogId>,
}

impl LockedPrompt {
    fn retry(&mut self, stop_first: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.busy = true;
        cx.notify();
        let stopping = stop_first.then(|| (self.stop)(cx));
        let operation = self.operation.clone();
        let origin = Origin {
            dialog: self.dialog_behind,
            locked: self.dialog,
        };
        let page = self.page.clone();
        cx.spawn_in(window, async move |this, cx| {
            let stopped = match stopping {
                Some(task) => task.await,
                None => Ok(()),
            };
            match stopped {
                Ok(()) => {
                    let running = cx.update(|window, cx| {
                        page.update(cx, |page, cx| page.run(operation, origin, window, cx))
                    });
                    if let Ok(Ok(task)) = running {
                        task.await;
                    }
                }
                Err(error) => {
                    cx.update(|window, cx| {
                        let message = error_message(cx, &error);
                        toast::error(window, cx, message);
                    })
                    .ok();
                }
            }
            this.update(cx, |this, cx| {
                this.busy = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl DialogBody for LockedPrompt {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "library.locked.title")
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }
}

impl Render for LockedPrompt {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        dialog_body(cx, t(cx, "library.locked.hint")).child(
            dialog_footer()
                .child(
                    Button::new("locked-cancel")
                        .outline()
                        .label(t(cx, "common.cancel"))
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(id) = this.dialog.take() {
                                window.close_dialog_by_id(id, cx);
                            }
                        })),
                )
                .child(
                    Button::new("locked-retry")
                        .outline()
                        .label(t(cx, "common.retry"))
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.retry(false, window, cx))),
                )
                .child(
                    Button::new("locked-stop-retry")
                        .label(t(cx, "common.stopRetry"))
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, window, cx| this.retry(true, window, cx))),
                ),
        )
    }
}

struct ReplaceConfirm {
    page: WeakEntity<LibraryPage>,
    location: ModelLocationDto,
    name: String,
    dialog: Option<DialogId>,
}

impl ReplaceConfirm {
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.dialog.take() {
            window.close_dialog_by_id(id, cx);
        }
    }
}

impl DialogBody for ReplaceConfirm {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "library.replace.title")
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }
}

impl Render for ReplaceConfirm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let hint = tf(cx, "library.replace.hint", &[("name", (&self.name).into())]);
        dialog_body(cx, hint).child(
            dialog_footer()
                .child(
                    Button::new("replace-keep")
                        .outline()
                        .label(t(cx, "library.replace.keep"))
                        .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
                )
                .child(
                    Button::new("replace-confirm")
                        .label(t(cx, "library.replace.replace"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.close(window, cx);
                            let (location, name) = (this.location.clone(), this.name.clone());
                            this.page
                                .update(cx, |page, cx| {
                                    page.identify(location, name, true, window, cx)
                                })
                                .ok();
                        })),
                ),
        )
    }
}
