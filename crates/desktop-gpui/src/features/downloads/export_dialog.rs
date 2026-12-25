//! `export-dialog.tsx`: completed downloads as `resource_list` JSON, to copy or save.

use gpui_kit::component::{
    WindowExt as _,
    dialog::DialogId,
    input::{Textarea, TextareaState},
};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClipboardItem, Context, Entity, SharedString, Window, div, px};
use presentation::{commands::downloads::dl_export, ipc::download_dto::*};

use super::{DialogBody, dialog_body, dialog_footer};
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    theme::{MONO_FONT, PaletteExt as _, RADIUS_LG},
    ui::*,
};

pub(super) struct ExportDialog {
    json: Entity<TextareaState>,
    data: Option<PackExportDto>,
    error: Option<SharedString>,
    saving: bool,
    dialog: Option<DialogId>,
}

impl ExportDialog {
    pub(super) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let json = cx.new(|cx| TextareaState::new(window, cx));
        let task = Backend::call(cx, |s| async move {
            dl_export(&s, ExportInput { job_ids: None }).await
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            this.update_in(cx, |this, window, cx| {
                match result {
                    Ok(data) => {
                        let text = data.json.clone();
                        this.json
                            .update(cx, |input, cx| input.set_value(text, window, cx));
                        this.data = Some(data);
                    }
                    Err(error) => this.error = Some(error_message(cx, &error)),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        Self {
            json,
            data: None,
            error: None,
            saving: false,
            dialog: None,
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(json) = self.data.as_ref().map(|data| data.json.clone()) else {
            return;
        };
        if self.saving {
            return;
        }
        self.saving = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let dialog = rfd::AsyncFileDialog::new()
                .add_filter("JSON", &["json"])
                .set_file_name("resource_list.json");
            let result = match dialog.save_file().await {
                Some(file) => file.write(json.as_bytes()).await,
                None => Ok(()),
            };
            this.update_in(cx, |this, window, cx| {
                this.saving = false;
                if let Err(error) = result {
                    toast::error(window, cx, error.to_string());
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl DialogBody for ExportDialog {
    fn title(&self, cx: &App) -> SharedString {
        t(cx, "downloads.exportTitle")
    }

    fn opened(&mut self, id: DialogId) {
        self.dialog = Some(id);
    }
}

impl Render for ExportDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let ready = self.data.is_some();
        let mut body = dialog_body(cx, t(cx, "downloads.exportHint"));
        if let Some(error) = &self.error {
            body = body.child(Alert::destructive().description(error.clone()));
        }
        if let Some(data) = &self.data {
            body = body.child(
                Textarea::new(&self.json)
                    .readonly(true)
                    .h(px(256.))
                    .aria_label(t(cx, "downloads.resourceJson"))
                    .rounded(RADIUS_LG)
                    .bg(p.card)
                    .font_family(MONO_FONT)
                    .text_xs()
                    .line_height(px(16.)),
            );
            if !data.excluded.is_empty() {
                body = body.child(div().text_xs().text_color(p.muted_foreground).child(tf(
                    cx,
                    "downloads.excluded",
                    &[("count", data.excluded.len().into())],
                )));
            }
        }
        body.child(
            dialog_footer()
                .child(
                    Button::new("export-close")
                        .outline()
                        .label(t(cx, "common.close"))
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(id) = this.dialog.take() {
                                window.close_dialog_by_id(id, cx);
                            }
                        })),
                )
                .child(
                    Button::new("export-copy")
                        .outline()
                        .icon(Lucide::Copy)
                        .label(t(cx, "common.copy"))
                        .disabled(!ready)
                        .on_click(cx.listener(|this, _, window, cx| {
                            let Some(data) = &this.data else {
                                return;
                            };
                            cx.write_to_clipboard(ClipboardItem::new_string(data.json.clone()));
                            let message = t(cx, "downloads.copied");
                            toast::success(window, cx, message);
                        })),
                )
                .child(
                    Button::new("export-save")
                        .label(t(cx, "downloads.saveFile"))
                        .disabled(!ready || self.saving)
                        .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
                ),
        )
    }
}
