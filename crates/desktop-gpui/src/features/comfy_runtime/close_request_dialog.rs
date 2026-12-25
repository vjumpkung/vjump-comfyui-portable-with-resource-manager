//! `close-request-dialog.tsx`: asked when the manager window is closed while ComfyUI runs
//! and the setting is "ask".

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, WeakEntity, Window, div, px};
use presentation::{commands::comfy, ipc::comfy_dto::CloseChoiceDto};

use crate::shared::{
    backend::Backend,
    i18n::t,
    stores::RuntimeStore,
    theme::PaletteExt as _,
    ui::{Button, dialogs, error_message, toast},
};

/// Shows and hides the dialog as the close request comes and goes. It draws nothing
/// itself; keep the entity alive as long as the dialog may show.
pub struct CloseRequestDialog {
    runtime: Entity<RuntimeStore>,
    shown: Option<DialogId>,
    pending: bool,
}

impl CloseRequestDialog {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let runtime = RuntimeStore::acquire(cx);
        cx.observe_in(&runtime, window, |this, _, window, cx| {
            this.sync(window, cx)
        })
        .detach();
        cx.defer_in(window, |this, window, cx| this.sync(window, cx));
        Self {
            runtime,
            shown: None,
            pending: false,
        }
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let requested = self.runtime.read(cx).close_request().is_some();
        match (requested, self.shown) {
            (true, None) => self.shown = Some(open(cx.weak_entity(), window, cx)),
            (false, Some(id)) => {
                window.close_dialog_by_id(id, cx);
                self.shown = None;
            }
            _ => {}
        }
    }

    fn decide(&mut self, choice: CloseChoiceDto, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        let Some(request) = self.runtime.read(cx).close_request().map(str::to_owned) else {
            return;
        };
        self.pending = true;
        let decided = Backend::call(cx, move |state| async move {
            comfy::app_close_decide(&state, request, choice).await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = decided.await;
            // Keeping ComfyUI running or exiting closes the window, and this view with it.
            this.update_in(cx, |this, window, cx| {
                this.pending = false;
                if let Err(error) = result {
                    let message = error_message(cx, &error);
                    toast::error(window, cx, message);
                }
                window.refresh();
            })
        })
        .detach();
    }
}

/// The dialog closes only when the store drops the request, so Escape, the backdrop and
/// the close button answer "cancel" and leave it open until the backend agrees.
fn open(
    this: WeakEntity<CloseRequestDialog>,
    window: &mut Window,
    cx: &mut Context<CloseRequestDialog>,
) -> DialogId {
    dialogs::open(window, cx, move |dialog, _, cx| {
        let pending = this.upgrade().is_some_and(|this| this.read(cx).pending);
        let choose = |choice: CloseChoiceDto| {
            let this = this.clone();
            move |_: &gpui_kit::ClickEvent, window: &mut Window, cx: &mut gpui_kit::App| {
                let _ = this.update(cx, |this, cx| this.decide(choice, window, cx));
            }
        };
        let cancel = choose(CloseChoiceDto::Cancel);
        dialog
            .w(px(576.))
            .title(t(cx, "runtime.close.title"))
            .on_ok(|_, _, _| false)
            .on_cancel(move |event, window, cx| {
                cancel(event, window, cx);
                false
            })
            .child(
                div()
                    .line_height(px(20.))
                    .text_color(cx.palette().muted_foreground)
                    .child(t(cx, "runtime.close.hint")),
            )
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("close-cancel")
                            .outline()
                            .label(t(cx, "common.cancel"))
                            .disabled(pending)
                            .on_click(choose(CloseChoiceDto::Cancel)),
                    )
                    .child(
                        Button::new("close-keep-running")
                            .outline()
                            .label(t(cx, "runtime.close.background"))
                            .disabled(pending)
                            .on_click(choose(CloseChoiceDto::KeepRunning)),
                    )
                    .child(
                        Button::new("close-stop-and-exit")
                            .label(t(cx, "runtime.close.exit"))
                            .disabled(pending)
                            .on_click(choose(CloseChoiceDto::StopAndExit)),
                    ),
            )
    })
}
