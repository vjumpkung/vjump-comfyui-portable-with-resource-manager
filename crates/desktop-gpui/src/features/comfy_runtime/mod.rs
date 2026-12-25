//! `comfy-page.tsx`: status, start and stop, the log, launch options, versions and model paths.
use crate::shared::{
    backend::Backend,
    i18n::{t, tf},
    stores::{PendingActions, RuntimeStore, SettingsStore},
    theme::{MONO_FONT, PaletteExt as _},
    ui::*,
};
use gpui_kit::{
    App, Context, Div, Entity, FontWeight, SharedString, Task, Window,
    component::{
        WindowExt as _,
        dialog::{DialogFooter, DialogId},
        input::{Textarea, TextareaState},
    },
    div,
    prelude::*,
    px,
};
use presentation::{
    commands::{app, comfy::*, env},
    ipc::{comfy_dto::*, error::IpcError},
};
mod close_request_dialog;
mod launch;
mod lifecycle_badge;
mod paths;
mod runtime_controls;
mod status;
#[cfg(test)]
pub(crate) mod test_support;
#[cfg(test)]
mod tests;
mod versions;
pub use close_request_dialog::CloseRequestDialog;
pub use lifecycle_badge::{lifecycle_badge, lifecycle_label};
pub use runtime_controls::RuntimeControls;
#[derive(Clone, Default)]
pub struct ComfyPageProps {}
type Response<T> = Result<T, IpcError>;
pub struct ComfyPage {
    runtime: Entity<RuntimeStore>,
    settings: Entity<SettingsStore>,
    log: Entity<LogView>,
    generation: u64,
    report: Option<Entity<TextareaState>>,
    opening: [bool; 3],
    /// The port dialog is saving the suggested port and starting on it.
    accepting: bool,
    conflict_dialog: Option<DialogId>,
    saving: bool,
    port: Entity<InputState>,
    port_invalid: bool,
    args: Entity<TextareaState>,
    draft: Option<Response<LaunchOptionsDto>>,
    /// Whether the saved options already listen on the network.
    lan: bool,
    ack: Option<bool>,
    versions: Option<Response<VersionListDto>>,
    tag: String,
    request: Option<UpdateInput>,
    version_dialog: Option<DialogId>,
    updating: bool,
    refused: Option<(String, String)>,
    roots: Option<Response<Vec<ModelRootDto>>>,
    base: Entity<InputState>,
    changing: bool,
    browsing: bool,
    path_error: Option<IpcError>,
    /// The model paths changed while the running ComfyUI has not read them yet.
    changed: bool,
}
fn column(gap: f32) -> Div {
    div().flex().flex_col().gap(px(gap)).min_w_0()
}
fn row() -> Div {
    div().flex().flex_wrap().items_center().gap_2()
}
/// `text-xs text-muted-foreground`.
fn hint(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .line_height(px(16.))
        .text_color(cx.palette().muted_foreground)
        .child(text.into())
}

impl ComfyPage {
    pub fn new(_: ComfyPageProps, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let runtime = RuntimeStore::acquire(cx);
        cx.observe_in(&runtime, w, |this, _, w, cx| this.sync(w, cx))
            .detach();
        let base = cx.new(|cx| InputState::new(w, cx).placeholder("D:\\ComfyModels"));
        let port = cx.new(|cx| InputState::new(w, cx));
        cx.subscribe(&base, |_, _, _: &InputEvent, cx| cx.notify())
            .detach();
        cx.subscribe_in(&port, w, |this, _, event: &InputEvent, w, cx| match event {
            InputEvent::PressEnter { .. } => this.save_launch(w, cx),
            _ => cx.notify(),
        })
        .detach();
        let mut page = Self {
            runtime,
            settings: SettingsStore::acquire(cx),
            log: cx.new(|cx| LogView::stream("runtime.comfyLog", w, cx)),
            generation: u64::MAX,
            report: None,
            opening: [false; 3],
            accepting: false,
            conflict_dialog: None,
            saving: false,
            port,
            port_invalid: false,
            args: cx.new(|cx| TextareaState::new(w, cx)),
            draft: None,
            lan: false,
            ack: None,
            versions: None,
            tag: String::new(),
            request: None,
            version_dialog: None,
            updating: false,
            refused: None,
            roots: None,
            base,
            changing: false,
            browsing: false,
            path_error: None,
            changed: false,
        };
        page.sync(w, cx);
        page.load_versions(w, cx);
        page.load_paths(w, cx);
        page.load_options(w, cx);
        page
    }
    fn finish<T: 'static>(
        task: Task<Response<T>>,
        w: &mut Window,
        cx: &mut Context<Self>,
        done: impl FnOnce(&mut Self, Response<T>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.spawn_in(w, async move |this, cx| {
            let r = task.await;
            let _ = this.update_in(cx, |this, w, cx| {
                done(this, r, w, cx);
                cx.notify()
            });
        })
        .detach();
    }
    fn toast_error(error: &IpcError, w: &mut Window, cx: &mut Context<Self>) {
        let message = error_message(cx, error);
        toast::error(w, cx, message)
    }
    fn sync(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let runtime = self.runtime.clone();
        self.log.update(cx, |log, cx| {
            let r = runtime.read(cx);
            if self.generation != r.log_generation() {
                self.generation = r.log_generation();
                log.clear(w, cx)
            }
            let r = runtime.read(cx);
            let end = r.log_end();
            let text = r.log().to_owned();
            log.set_stream(&text, end, w, cx);
        });
    }
    fn open(&mut self, index: usize, w: &mut Window, cx: &mut Context<Self>) {
        self.opening[index] = true;
        cx.notify();
        let task = Backend::call(cx, move |s| async move {
            match index {
                0 => comfy_open_window(&s).await.map(|_| None),
                1 => comfy_open_browser(&s).await.map(|_| None),
                _ => app::app_copy_diagnostics(&s).await.map(Some),
            }
        });
        Self::finish(task, w, cx, move |this, r, w, cx| {
            this.opening[index] = false;
            match r {
                Err(e) => Self::toast_error(&e, w, cx),
                Ok(None) => {}
                Ok(Some(d)) => {
                    if d.copied {
                        this.report = None;
                        let message = t(cx, "runtime.diagnosticsCopied");
                        toast::success(w, cx, message)
                    } else {
                        this.report =
                            Some(cx.new(|cx| TextareaState::new(w, cx).default_value(d.text)));
                        let message = t(cx, "runtime.clipboardUnavailable");
                        toast::error(w, cx, message)
                    }
                }
            }
        });
    }
    fn log_card(&self, cx: &Context<Self>) -> Card {
        let mut body = column(12.).child(self.log.clone()).child(
            row()
                .child(
                    Button::new("clear")
                        .outline()
                        .sm()
                        .label(t(cx, "runtime.clearView"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.runtime.update(cx, |s, cx| s.clear_log(cx))
                        })),
                )
                .child(
                    Button::new("runtime.copyDiagnostics")
                        .outline()
                        .sm()
                        .label(t(cx, "runtime.copyDiagnostics"))
                        .disabled(self.opening[2])
                        .on_click(cx.listener(|this, _, w, cx| this.open(2, w, cx))),
                ),
        );
        if let Some(report) = &self.report {
            body = body.child(
                Textarea::new(report)
                    .readonly(true)
                    .aria_label(t(cx, "runtime.diagnosticsReport"))
                    .h(px(218.))
                    .font_family(MONO_FONT)
                    .text_xs()
                    .line_height(px(16.)),
            )
        }
        Card::new()
            .title(t(cx, "runtime.log"))
            .description(t(cx, "runtime.logHint"))
            .child(body)
    }
}
impl Render for ComfyPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = self.runtime.read(cx).status();
        let active = matches!(
            status.map(|s| s.lifecycle),
            Some(LifecycleDto::Starting | LifecycleDto::Running)
        );
        let session = status.and_then(|s| s.session.clone());
        // The restart hint ends with the running session.
        if !active {
            self.changed = false;
        }
        column(24.)
            .child(
                column(4.)
                    .child(div().type_page_title().child("ComfyUI"))
                    .child(
                        div()
                            .text_size(px(15.))
                            .line_height(px(25.))
                            .text_color(cx.palette().muted_foreground)
                            .child(t(cx, "runtime.description")),
                    ),
            )
            .child(self.status_card(cx))
            .child(self.log_card(cx))
            .child(self.launch(session.as_ref(), cx))
            .child(self.version_card(cx))
            .child(self.paths(active, cx))
    }
}
