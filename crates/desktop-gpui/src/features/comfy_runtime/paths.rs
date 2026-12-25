//! `extra-model-paths-card.tsx`: the models folder shared with `extra_model_paths.yaml`.
use super::*;

/// The section of `extra_model_paths.yaml` that the app writes and removes.
const APP_SECTION: &str = "vjumpkung_desktop";

impl ComfyPage {
    pub(super) fn load_paths(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let task = Backend::call(
            cx,
            |s| async move { comfy_read_extra_model_paths(&s).await },
        );
        Self::finish(task, w, cx, |this, r, _, _| this.roots = Some(r));
    }
    fn change_paths(&mut self, remove: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.changing {
            return;
        }
        self.changing = true;
        cx.notify();
        let path = self.base.read(cx).value().trim().to_owned();
        let task = Backend::call(cx, move |s| async move {
            if remove {
                comfy_remove_extra_model_paths(&s).await
            } else {
                comfy_generate_extra_model_paths(&s, path).await
            }
        });
        Self::finish(task, w, cx, |this, r, w, cx| {
            this.changing = false;
            this.paths_changed(r);
            // The backend rescans the library after a write, whether or not it succeeded.
            this.load_paths(w, cx)
        });
    }
    pub(super) fn paths_changed(&mut self, result: Response<()>) {
        match result {
            Ok(()) => {
                self.path_error = None;
                self.changed = true;
            }
            Err(e) => self.path_error = Some(e),
        }
    }
    fn browse_paths(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.browsing {
            return;
        }
        let title = t(cx, "runtime.paths.choose").to_string();
        self.browsing = true;
        cx.notify();
        let task = Backend::call(cx, move |s| async move {
            env::pick_folder(&s, Some(title)).await
        });
        Self::finish(task, w, cx, |this, r, w, cx| {
            this.browsing = false;
            match r {
                Ok(Some(path)) => this.base.update(cx, |i, cx| i.set_value(path, w, cx)),
                Ok(None) => {}
                Err(e) => this.path_error = Some(e),
            }
        });
    }
    pub(super) fn paths(&self, active: bool, cx: &Context<Self>) -> Card {
        let roots = self.roots.as_ref().and_then(|r| r.as_ref().ok());
        let owned = roots.is_some_and(|v| v.iter().any(|r| r.section == APP_SECTION));
        let muted = cx.palette().muted_foreground;
        let mut body = column(16.)
            .child(
                column(6.).child(label(t(cx, "runtime.paths.base"))).child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            div().flex_1().min_w_0().child(
                                TextInput::new(&self.base)
                                    .accessibility_label(t(cx, "runtime.paths.base")),
                            ),
                        )
                        .child(
                            Button::new("browse")
                                .outline()
                                .label(t(cx, "common.browse"))
                                .disabled(self.browsing)
                                .on_click(cx.listener(|this, _, w, cx| this.browse_paths(w, cx))),
                        ),
                ),
            )
            .child(
                row()
                    .child(
                        Button::new("generate")
                            .label(t(cx, "runtime.paths.generate"))
                            .disabled(self.changing || self.base.read(cx).value().trim().is_empty())
                            .on_click(
                                cx.listener(|this, _, w, cx| this.change_paths(false, w, cx)),
                            ),
                    )
                    .child(
                        Button::new("remove")
                            .outline()
                            .label(t(cx, "runtime.paths.remove"))
                            .disabled(self.changing || !owned)
                            .on_click(cx.listener(|this, _, w, cx| this.change_paths(true, w, cx))),
                    ),
            );
        if let Some(e) = &self.path_error {
            body = body.child(
                div()
                    .text_color(cx.palette().destructive_ink)
                    .child(error_message(cx, e)),
            )
        }
        if active && self.changed {
            body = body.child(
                div()
                    .text_color(muted)
                    .child(t(cx, "runtime.paths.restart")),
            )
        }
        body = body.child(hint(t(cx, "runtime.paths.readFrom"), cx));
        body = match &self.roots {
            Some(Ok(items)) if !items.is_empty() => {
                let cols: std::rc::Rc<[Column]> = std::rc::Rc::from([
                    Column::new(t(cx, "runtime.paths.section")).width(px(176.)),
                    Column::new(t(cx, "common.category")).width(px(136.)),
                    Column::new(t(cx, "common.path")),
                ]);
                body.child(Table::new("roots", &cols).rows(items.iter().map(|r| {
                    TableRow::new(
                        SharedString::from(format!("{}:{}:{}", r.section, r.category, r.path)),
                        &cols,
                    )
                    .cell(div().min_w_0().whitespace_normal().child(if r.is_default {
                        tf(
                            cx,
                            "runtime.paths.defaultSection",
                            &[("section", (&r.section).into())],
                        )
                    } else {
                        SharedString::from(r.section.clone())
                    }))
                    .cell(
                        div()
                            .min_w_0()
                            .whitespace_normal()
                            .child(r.category.clone()),
                    )
                    .cell(
                        // A long path wraps inside its column; it is never cut off.
                        div()
                            .whitespace_normal()
                            .min_w_0()
                            .font_family(MONO_FONT)
                            .text_xs()
                            .line_height(px(16.))
                            .child(r.path.clone()),
                    )
                })))
            }
            Some(Err(e)) => body.child(
                div()
                    .text_color(cx.palette().destructive_ink)
                    .child(error_message(cx, e)),
            ),
            roots => body.child(div().text_color(muted).child(t(
                cx,
                if roots.is_none() {
                    "common.loading"
                } else {
                    "runtime.paths.empty"
                },
            ))),
        };
        Card::new()
            .title(t(cx, "runtime.paths.title"))
            .description(t(cx, "runtime.paths.hint"))
            .child(body)
    }
}
