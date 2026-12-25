//! `settings-page.tsx`: preferences, credentials and maintenance actions.
use crate::shared::{
    backend::{Backend, channel_sink},
    callbacks::Callback1,
    i18n::{LANGUAGES, t, tf},
    stores::{SettingsStore, SetupStatusStore},
    theme::{MONO_FONT, PaletteExt as _},
    ui::*,
};
use gpui_kit::{
    App, Context, Div, Entity, FontWeight, SharedString, Task, Window,
    component::input::{Textarea, TextareaState},
    div,
    prelude::*,
    px,
};
use presentation::{
    commands::{app, downloads, settings},
    ipc::{
        app_dto::*,
        download_dto::CredentialTestResultDto as TestResult,
        dto::*,
        env_dto::{SetupModeDto, SetupPhaseDto},
        error::IpcError,
    },
};

mod cache;
mod credentials;
mod diagnostics;
mod form;
#[cfg(test)]
mod tests;
mod updates;
use credentials::Credential;
use form::Draft;
use updates::Updates;

#[derive(Clone)]
pub struct SettingsPageProps {
    pub on_setup: Callback1<SetupModeDto>,
}
pub struct SettingsPage {
    props: SettingsPageProps,
    store: Entity<SettingsStore>,
    setup: Entity<SetupStatusStore>,
    draft: Option<Draft>,
    credentials: [Credential; 2],
    updates: Updates,
    /// The cache card asks for a second click before it deletes anything.
    confirm_clear: bool,
    clearing: bool,
    cleared: Option<Result<(), IpcError>>,
    copying: bool,
    report: Option<Entity<TextareaState>>,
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
/// `text-sm text-muted-foreground`.
fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_color(cx.palette().muted_foreground)
        .child(text.into())
}

impl SettingsPage {
    pub fn new(props: SettingsPageProps, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let credentials = [
            (CredentialKindDto::CivitAi, "CivitAI"),
            (CredentialKindDto::HuggingFace, "Hugging Face"),
        ];
        let credentials = std::array::from_fn(|i| {
            let (kind, label) = credentials[i];
            Credential::new(i, kind, label, w, cx)
        });
        let mut page = Self {
            props,
            store: SettingsStore::acquire(cx),
            setup: SetupStatusStore::acquire(cx),
            draft: None,
            credentials,
            updates: Updates::default(),
            confirm_clear: false,
            clearing: false,
            cleared: None,
            copying: false,
            report: None,
        };
        page.sync(w, cx);
        cx.observe_in(&page.store, w, |s, _, w, cx| s.sync(w, cx))
            .detach();
        cx.observe(&page.setup, |_, _, cx| cx.notify()).detach();
        for i in 0..2 {
            page.refresh_token(i, w, cx)
        }
        page.load_update_status(w, cx);
        page
    }
    fn watch<T: 'static>(
        &self,
        task: Task<Result<T, IpcError>>,
        w: &mut Window,
        cx: &mut Context<Self>,
        finish: impl FnOnce(&mut Self, Result<T, IpcError>, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.spawn_in(w, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |s, w, cx| {
                finish(s, result, w, cx);
                cx.notify()
            });
        })
        .detach();
        cx.notify()
    }
    fn toast_error(error: &IpcError, w: &mut Window, cx: &mut Context<Self>) {
        let message = error_message(cx, error);
        toast::error(w, cx, message)
    }
    fn maintenance_busy(&self, cx: &App) -> bool {
        self.setup
            .read(cx)
            .data()
            .is_some_and(|s| s.phase == SetupPhaseDto::RunInProgress)
    }
    fn environment_setup(&self, cx: &Context<Self>) -> Card {
        let busy = self.maintenance_busy(cx);
        let buttons = [
            (SetupModeDto::Repair, "common.repair"),
            (SetupModeDto::ChangeTorch, "setup.mode.changeTorch"),
            (SetupModeDto::ChangePython, "setup.mode.changePython"),
            (SetupModeDto::SwitchVenv, "setup.mode.switchVenv"),
        ]
        .map(|(mode, key)| {
            let setup = self.props.on_setup.clone();
            Button::new(key)
                .outline()
                .label(t(cx, key))
                .disabled(busy)
                .on_click(move |_, w, cx| setup(mode, w, cx))
        });
        Card::new()
            .title(t(cx, "settings.environmentSetup"))
            .description(t(cx, "settings.environmentHint"))
            .child(row().children(buttons))
    }
}
impl Render for SettingsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        column(24.)
            .child(
                column(4.)
                    .child(div().type_page_title().child(t(cx, "nav.settings")))
                    .child(
                        muted(t(cx, "settings.description"), cx)
                            .text_size(px(15.))
                            .line_height(px(25.)),
                    ),
            )
            .child(self.preferences(cx))
            .child(self.tokens(cx))
            .child(self.environment_setup(cx))
            .child(self.cache(cx))
            .child(self.update_card(cx))
            .child(self.diagnostics(cx))
    }
}
