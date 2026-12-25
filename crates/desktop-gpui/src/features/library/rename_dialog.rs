//! `rename-dialog.tsx`: renames within the same folder; a changed extension needs an
//! explicit acknowledgement.

use gpui_kit::component::{WindowExt as _, dialog::DialogId};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, SharedString, WeakEntity, Window, div};
use presentation::ipc::library_dto::{ModelEntryDto, RenameInput};

use super::{
    DialogBody, LibraryPage, dialog_body, dialog_footer,
    guard::{Guarded, Origin},
    model_list::extension,
};
use crate::shared::{i18n::t, ui::*};

pub(super) struct RenameModel {
    page: WeakEntity<LibraryPage>,
    model: ModelEntryDto,
    input: Entity<InputState>,
    acknowledged: bool,
    busy: bool,
    dialog: Option<DialogId>,
}

impl RenameModel {
    pub(super) fn new(
        page: WeakEntity<LibraryPage>,
        model: ModelEntryDto,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let name = model.name.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(name));
        cx.subscribe_in(
            &input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                _ => {}
            },
        )
        .detach();
        Self {
            page,
            model,
            input,
            acknowledged: false,
            busy: false,
            dialog: None,
        }
    }

    /// The trimmed name, whether its extension changed, and whether it may be sent.
    fn proposal(&self, cx: &App) -> (String, bool, bool) {
        let name = self.input.read(cx).value().trim().to_string();
        let changed = extension(&name) != extension(&self.model.name);
        let ready = !name.is_empty() && name != self.model.name && (!changed || self.acknowledged);
        (name, changed, ready)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (new_name, changed, ready) = self.proposal(cx);
        if !ready || self.busy {
            return;
        }
        let operation = Guarded::Rename(RenameInput {
            location: self.model.location.clone(),
            new_name,
            allow_extension_change: changed && self.acknowledged,
        });
        let origin = Origin {
            dialog: self.dialog,
            locked: None,
        };
        let Ok(task) = self
            .page
            .update(cx, |page, cx| page.run(operation, origin, window, cx))
        else {
            return;
        };
        self.busy = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            task.await;
            this.update(cx, |this, cx| {
                this.busy = false;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl DialogBody for RenameModel {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "library.rename.title")
    }

    fn locked(&self) -> bool {
        self.busy
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }

    /// The stem starts selected, so typing keeps the extension.
    fn focus_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let stem = self.model.name.len() - extension(&self.model.name).len();
        self.input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.set_selected_range(0..stem, cx);
        });
    }
}

impl Render for RenameModel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (name, changed, ready) = self.proposal(cx);
        let weak = cx.weak_entity();
        let mut form = div().flex().flex_col().gap_4().child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(label(t(cx, "library.rename.newName")))
                .child(
                    TextInput::new(&self.input)
                        .accessibility_label(t(cx, "library.rename.newName"))
                        .disabled(self.busy),
                ),
        );
        if changed && !name.is_empty() {
            form = form.child(
                Alert::destructive()
                    .icon(Lucide::TriangleAlert)
                    .title(t(cx, "library.rename.extensionTitle"))
                    .description(t(cx, "library.rename.extensionHint"))
                    .child(
                        div().mt_2().child(
                            Checkbox::new("rename-extension-ack")
                                .label(t(cx, "library.rename.extensionAck"))
                                .checked(self.acknowledged)
                                .on_change(move |on, _, _, cx| {
                                    weak.update(cx, |this, cx| {
                                        this.acknowledged = on;
                                        cx.notify();
                                    })
                                    .ok();
                                }),
                        ),
                    ),
            );
        }
        dialog_body(cx, t(cx, "library.rename.hint")).child(
            form.child(
                dialog_footer()
                    .child(
                        Button::new("rename-cancel")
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
                        Button::new("rename-submit")
                            .label(t(cx, "common.rename"))
                            .disabled(!ready || self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            ),
        )
    }
}
