//! `rename-dialog.tsx`: renames within the same folder. Only the backend decides which names
//! are acceptable.

use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, SharedString, Subscription, WeakEntity, Window, div, px};
use presentation::{
    commands::gallery::gallery_rename,
    ipc::gallery_dto::{GalleryEntryDto, GalleryEntryKindDto, GalleryRenameInput},
};

use super::{GalleryPage, actions, format};
use crate::shared::{
    backend::Backend,
    i18n::t,
    theme::PaletteExt as _,
    ui::{Button, InputEvent, InputState, TextInput, dialogs, label},
};

pub struct Rename {
    page: WeakEntity<GalleryPage>,
    entry: GalleryEntryDto,
    input: Entity<InputState>,
    pending: bool,
    error: Option<SharedString>,
    _changes: Subscription,
}

pub(super) fn open(entry: GalleryEntryDto, window: &mut Window, cx: &mut Context<GalleryPage>) {
    let page = cx.weak_entity();
    let input = cx.new(|cx| InputState::new(window, cx).default_value(entry.name.clone()));
    let extension = match entry.kind {
        GalleryEntryKindDto::File => format::extension_of(&entry.name).len(),
        GalleryEntryKindDto::Directory => 0,
    };
    let stem = entry.name.len() - extension;
    let rename = cx.new(|cx| {
        let changes = cx.subscribe(&input, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Rename {
            page,
            entry,
            input: input.clone(),
            pending: false,
            error: None,
            _changes: changes,
        }
    });
    dialogs::open(window, cx, move |dialog, _, cx| {
        let cancel = rename.clone();
        let submit = rename.clone();
        dialog
            .title(t(cx, "common.rename"))
            .on_cancel(move |_, _, cx| !cancel.read(cx).pending)
            .on_ok(move |_, window, cx| {
                submit.update(cx, |rename, cx| rename.submit(window, cx));
                false
            })
            .child(rename.clone())
    });
    // The name without its extension is ready to be typed over.
    input.update(cx, |input, cx| {
        input.set_selected_range(0..stem, cx);
        input.focus(window, cx);
    });
}

impl Rename {
    fn ready(&self, cx: &gpui_kit::App) -> Option<String> {
        let name = self.input.read(cx).value().trim().to_owned();
        (!name.is_empty() && name != self.entry.name).then_some(name)
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(new_name) = self.ready(cx).filter(|_| !self.pending) else {
            return;
        };
        self.pending = true;
        self.error = None;
        cx.notify();
        let input = GalleryRenameInput {
            entry: format::entry_refs(std::slice::from_ref(&self.entry)).remove(0),
            new_name,
        };
        let task = Backend::call(cx, move |state| async move {
            gallery_rename(&state, input).await
        });
        let this = cx.weak_entity();
        actions::mutate(
            task,
            self.page.clone(),
            window,
            cx,
            move |result, window, cx| match result {
                Ok(_) => window.close_dialog(cx),
                Err(error) => {
                    let _ = this.update(cx, |this, cx| {
                        this.pending = false;
                        this.error =
                            (!actions::is_busy(&error)).then(|| actions::message(cx, &error));
                        cx.notify();
                    });
                }
            },
        );
    }
}

impl Render for Rename {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let new_name = t(cx, "gallery.rename.newName");
        let ready = self.ready(cx).is_some();
        div()
            .flex()
            .flex_col()
            .gap_6()
            .child(
                div()
                    .line_height(px(20.))
                    .text_color(p.muted_foreground)
                    .child(t(cx, "gallery.rename.hint")),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(label(new_name.clone()))
                            .child(
                                TextInput::new(&self.input)
                                    .invalid(self.error.is_some())
                                    .accessibility_label(new_name),
                            )
                            .when_some(self.error.clone(), |this, error| {
                                this.child(
                                    div()
                                        .line_height(px(20.))
                                        .text_color(p.destructive_ink)
                                        .child(error),
                                )
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("gallery-rename-cancel")
                                    .outline()
                                    .disabled(self.pending)
                                    .label(t(cx, "common.cancel"))
                                    .on_click(|_, window, cx| window.close_dialog(cx)),
                            )
                            .child(
                                Button::new("gallery-rename-submit")
                                    .disabled(!ready || self.pending)
                                    .label(t(cx, "common.rename"))
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.submit(window, cx)),
                                    ),
                            ),
                    ),
            )
    }
}
