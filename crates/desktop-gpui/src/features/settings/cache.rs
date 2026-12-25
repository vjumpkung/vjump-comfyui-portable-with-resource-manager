//! `cache-panel.tsx`: deleting the download and registry caches, after a second click.
use super::*;

impl SettingsPage {
    fn clear_cache(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.maintenance_busy(cx) || self.clearing {
            return;
        }
        self.confirm_clear = false;
        self.clearing = true;
        let task = Backend::call(cx, |s| async move { settings::cache_clear(&s).await });
        self.watch(task, w, cx, |s, result, _, _| {
            s.clearing = false;
            s.cleared = Some(result)
        });
    }
    pub(super) fn cache(&self, cx: &Context<Self>) -> Card {
        let busy = self.maintenance_busy(cx);
        let mut body = column(12.).items_start();
        if self.confirm_clear {
            body = body.child(t(cx, "settings.cache.confirm")).child(
                row()
                    .child(
                        Button::new("cache-cancel")
                            .outline()
                            .label(t(cx, "common.cancel"))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.confirm_clear = false;
                                cx.notify()
                            })),
                    )
                    .child(
                        Button::new("cache-delete")
                            .destructive()
                            .label(t(cx, "settings.cache.delete"))
                            .disabled(busy)
                            .on_click(cx.listener(|s, _, w, cx| s.clear_cache(w, cx))),
                    ),
            )
        } else {
            body = body.child(
                Button::new("clear-cache")
                    .outline()
                    .label(t(
                        cx,
                        if self.clearing {
                            "settings.cache.pending"
                        } else {
                            "settings.cache.clear"
                        },
                    ))
                    .disabled(busy || self.clearing)
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.cleared = None;
                        s.confirm_clear = true;
                        cx.notify()
                    })),
            )
        }
        match &self.cleared {
            Some(Ok(())) => body = body.child(t(cx, "settings.cache.done")),
            Some(Err(e)) => {
                body = body.child(
                    div()
                        .text_color(cx.palette().destructive)
                        .child(error_message(cx, e)),
                )
            }
            None => {}
        }
        Card::new()
            .title(t(cx, "settings.cache.title"))
            .description(t(cx, "settings.cache.hint"))
            .child(body)
    }
}
