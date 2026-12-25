//! `diagnostics-panel.tsx`: the redacted report, on the clipboard or to select by hand.
use super::*;

impl SettingsPage {
    fn copy(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.copying {
            return;
        }
        self.copying = true;
        let task = Backend::call(cx, |s| async move { app::app_copy_diagnostics(&s).await });
        self.watch(task, w, cx, |s, result, w, cx| {
            s.copying = false;
            s.copied(result.map(|r| (r.copied, r.text)), w, cx)
        });
    }
    /// The report stays on screen only when the clipboard could not take it.
    pub(super) fn copied(
        &mut self,
        result: Result<(bool, String), IpcError>,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok((true, _)) => {
                self.report = None;
                let message = t(cx, "settings.diagnostics.copied");
                toast::success(w, cx, message)
            }
            Ok((false, text)) => {
                self.report = Some(cx.new(|cx| TextareaState::new(w, cx).default_value(text)));
                let message = t(cx, "settings.diagnostics.clipboardError");
                toast::error(w, cx, message)
            }
            Err(e) => Self::toast_error(&e, w, cx),
        }
    }
    pub(super) fn diagnostics(&self, cx: &Context<Self>) -> Card {
        let mut body = column(12.).child(
            row().child(
                Button::new("copy-diagnostics")
                    .outline()
                    .icon(Lucide::ClipboardCopy)
                    .disabled(self.copying)
                    .label(t(cx, "settings.diagnostics.copy"))
                    .on_click(cx.listener(|s, _, w, cx| s.copy(w, cx))),
            ),
        );
        if let Some(report) = &self.report {
            body = body.child(
                Textarea::new(report)
                    .readonly(true)
                    .aria_label(t(cx, "settings.diagnostics.report"))
                    .h(px(218.))
                    .font_family(MONO_FONT)
                    .text_xs()
                    .line_height(px(16.)),
            )
        }
        Card::new()
            .title(t(cx, "settings.diagnostics.title"))
            .description(t(cx, "settings.diagnostics.hint"))
            .child(body)
    }
}
