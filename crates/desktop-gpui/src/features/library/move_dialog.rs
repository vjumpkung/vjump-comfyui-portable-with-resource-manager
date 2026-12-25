//! `move-dialog.tsx`: moves the model and its metadata files to another folder or
//! root, keeping the name.

use gpui_kit::component::{WindowExt as _, dialog::DialogId};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Entity, SharedString, WeakEntity, Window, div, px};
use presentation::ipc::library_dto::{ModelEntryDto, MoveInput, RootDto, RootStateDto};

use super::{
    DialogBody, LibraryPage, dialog_body, dialog_footer,
    guard::{Guarded, Origin},
};
use crate::shared::{
    i18n::{t, tf},
    theme::PaletteExt as _,
    ui::*,
};

fn current_directory(model: &ModelEntryDto) -> &str {
    model
        .location
        .path
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory)
}

pub(super) struct MoveModel {
    page: WeakEntity<LibraryPage>,
    model: ModelEntryDto,
    /// The roots that can receive a file.
    roots: Vec<RootDto>,
    root: String,
    directory: Entity<InputState>,
    busy: bool,
    dialog: Option<DialogId>,
}

impl MoveModel {
    pub(super) fn new(
        page: WeakEntity<LibraryPage>,
        model: ModelEntryDto,
        roots: Vec<RootDto>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let current = current_directory(&model).to_string();
        let directory = cx.new(|cx| InputState::new(window, cx).default_value(current));
        cx.subscribe_in(
            &directory,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.submit(window, cx),
                _ => {}
            },
        )
        .detach();
        let mut this = Self {
            page,
            root: model.location.root_id.clone(),
            model,
            roots: roots
                .into_iter()
                .filter(|r| r.state == RootStateDto::Ready)
                .collect(),
            directory,
            busy: false,
            dialog: None,
        };
        this.hint(window, cx);
        this
    }

    fn target(&self) -> Option<&RootDto> {
        self.roots.iter().find(|r| r.id == self.root)
    }

    /// The default root holds category folders, so a target there needs one first.
    fn needs_category(&self) -> bool {
        self.target().is_some_and(|r| r.category.is_none())
    }

    fn hint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let example = if self.needs_category() {
            "checkpoints/sdxl"
        } else {
            "sdxl"
        };
        self.directory
            .update(cx, |input, cx| input.set_placeholder(example, window, cx));
    }

    fn ready(&self, cx: &App) -> bool {
        let directory = self.directory.read(cx).value().trim().to_string();
        self.target().is_some_and(|root| {
            (!directory.is_empty() || root.category.is_some())
                && (self.root != self.model.location.root_id
                    || directory != current_directory(&self.model))
        })
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.ready(cx) || self.busy {
            return;
        }
        let operation = Guarded::Move(MoveInput {
            location: self.model.location.clone(),
            target_root_id: self.root.clone(),
            target_directory: self.directory.read(cx).value().trim().replace('\\', "/"),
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

impl DialogBody for MoveModel {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "library.move.title")
    }

    fn locked(&self) -> bool {
        self.busy
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }
}

impl Render for MoveModel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.palette().muted_foreground;
        let needs_category = self.needs_category();
        let folder = if needs_category {
            "library.move.categorySubfolder"
        } else {
            "library.move.subfolder"
        };
        let hint = if needs_category {
            t(cx, "library.move.categoryHint")
        } else {
            let category = self
                .target()
                .and_then(|r| r.category.clone())
                .unwrap_or_default();
            tf(
                cx,
                "library.move.fixedCategory",
                &[("category", category.into())],
            )
        };
        let options: Vec<_> = self
            .roots
            .iter()
            .map(|r| SelectOption::new(r.id.clone(), r.label.clone()))
            .collect();
        let field = || div().flex().flex_col().gap_2();
        let form = div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                field().child(label(t(cx, "library.modelFolder"))).child(
                    OptionsSelect::new("move-root")
                        .accessibility_label(t(cx, "library.modelFolder"))
                        .value(self.root.clone())
                        .options(options)
                        .disabled(self.busy)
                        .on_change(cx.listener(|this, value: &SharedString, window, cx| {
                            this.root = value.to_string();
                            this.hint(window, cx);
                            cx.notify();
                        })),
                ),
            )
            .child(
                field()
                    .child(label(t(cx, folder)))
                    .child(
                        TextInput::new(&self.directory)
                            .accessibility_label(t(cx, folder))
                            .disabled(self.busy),
                    )
                    .child(
                        div()
                            .text_xs()
                            .line_height(px(16.))
                            .text_color(muted)
                            .child(hint),
                    ),
            )
            .child(
                dialog_footer()
                    .child(
                        Button::new("move-cancel")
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
                        Button::new("move-submit")
                            .label(t(cx, "common.move"))
                            .disabled(!self.ready(cx) || self.busy)
                            .on_click(cx.listener(|this, _, window, cx| this.submit(window, cx))),
                    ),
            );
        let name = tf(
            cx,
            "library.move.hint",
            &[("name", (&self.model.name).into())],
        );
        dialog_body(cx, name).child(form)
    }
}
