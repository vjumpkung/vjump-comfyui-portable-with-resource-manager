//! `Workspace` of `App.tsx`: the setup status decides which screen the window shows.

use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Context, Entity, WeakEntity, Window, div};
use presentation::ipc::{
    dto::{LanguageDto, ThemeDto},
    env_dto::{RunStatusDto, SetupModeDto, SetupPhaseDto, SetupStatusDto},
};

use super::{
    curated_review::curated_review, language_control::language_control,
    root_recovery::RootRecovery, setup_frame::setup_frame, shell::Shell, theme_toggle::ThemeToggle,
};
use crate::{
    features::setup::{
        RebuildSetup, RebuildSetupProps, SetupWizard, SetupWizardProps, WizardRequest,
    },
    shared::{
        callbacks::{Callback, Callback1},
        i18n::{Language, language, set_language, t},
        stores::{SettingsStore, SetupStatusStore},
        theme::{MONO_FONT, PaletteExt as _, ThemeSetting, set_theme, theme_setting},
        ui::{Alert, Button, ErrorNotice, error_message, skeleton},
    },
};

/// The screens of `App.tsx`, in the order it decides between them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Screen {
    Pending,
    Failed,
    Recovery,
    Rebuild,
    Wizard,
    Shell,
}

/// Returns the screen and whether the rebuild route is now latched.
fn gate(
    status: Option<&SetupStatusDto>,
    rebuild_mounted: bool,
    failed: bool,
    wizard_requested: bool,
) -> (Screen, bool) {
    let Some(status) = status else {
        let screen = if failed {
            Screen::Failed
        } else {
            Screen::Pending
        };
        return (screen, rebuild_mounted);
    };
    if status.phase == SetupPhaseDto::RecoveryRequired {
        return (Screen::Recovery, rebuild_mounted);
    }
    let rebuild_entry = status.phase == SetupPhaseDto::RebuildRequired
        || status.run.as_ref().is_some_and(|run| {
            run.mode == SetupModeDto::Rebuild
                && matches!(
                    run.status,
                    RunStatusDto::Registered
                        | RunStatusDto::Running
                        | RunStatusDto::Failed
                        | RunStatusDto::Interrupted
                        | RunStatusDto::Cancelled
                )
        });
    // Once entered, retain this route through the ready poll before the restart.
    if rebuild_entry || rebuild_mounted {
        return (Screen::Rebuild, true);
    }
    let gated = status.active_env.is_none() || status.phase == SetupPhaseDto::RunInProgress;
    let screen = if gated || wizard_requested {
        Screen::Wizard
    } else {
        Screen::Shell
    };
    (screen, false)
}

/// The entities of the screen showing.
enum View {
    Plain(Screen),
    Recovery(Entity<RootRecovery>),
    Rebuild(Entity<RebuildSetup>),
    Wizard {
        request: Option<WizardRequest>,
        wizard: Entity<SetupWizard>,
        theme_toggle: Entity<ThemeToggle>,
    },
    Shell(Entity<Shell>),
}

pub struct Workspace {
    status: Entity<SetupStatusStore>,
    /// Followed once a screen that shows the stored theme and language has appeared.
    settings: Option<Entity<SettingsStore>>,
    wizard: Option<WizardRequest>,
    rebuild_mounted: bool,
    screen: Screen,
    view: View,
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let status = SetupStatusStore::acquire(cx);
        cx.observe_in(&status, window, |this, _, window, cx| this.sync(window, cx))
            .detach();
        let mut this = Self {
            status,
            settings: None,
            wizard: None,
            rebuild_mounted: false,
            screen: Screen::Pending,
            view: View::Plain(Screen::Pending),
        };
        this.sync(window, cx);
        this
    }

    /// Creates and drops the screen's entities when the decision changes.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.status.read(cx);
        let (screen, rebuild_mounted) = gate(
            store.data(),
            self.rebuild_mounted,
            store.error().is_some(),
            self.wizard.is_some(),
        );
        self.rebuild_mounted = rebuild_mounted;
        let request_changed =
            matches!(&self.view, View::Wizard { request, .. } if *request != self.wizard);
        if screen != self.screen || request_changed {
            // The dialogs of a page go with the page.
            if self.screen == Screen::Shell {
                window.close_all_dialogs(cx);
            }
            self.screen = screen;
            self.view = self.build(screen, window, cx);
            if matches!(screen, Screen::Wizard | Screen::Shell) {
                self.follow_settings(cx);
            }
        }
        cx.notify();
    }

    fn build(&mut self, screen: Screen, window: &mut Window, cx: &mut Context<Self>) -> View {
        match screen {
            Screen::Pending | Screen::Failed => View::Plain(screen),
            Screen::Recovery => View::Recovery(cx.new(RootRecovery::new)),
            Screen::Rebuild => {
                let props = RebuildSetupProps {
                    refresh: self.refresh_callback(),
                    render_curated_review: curated_review(),
                };
                View::Rebuild(cx.new(|cx| RebuildSetup::new(props, window, cx)))
            }
            Screen::Wizard => {
                let workspace = cx.weak_entity();
                let props = SetupWizardProps {
                    request: self.wizard,
                    on_close: Rc::new(move |window, cx| {
                        request_wizard(&workspace, None, window, cx)
                    }),
                    refresh: self.refresh_callback(),
                    render_curated_review: curated_review(),
                    language_control: language_control(),
                };
                View::Wizard {
                    request: self.wizard,
                    wizard: cx.new(|cx| SetupWizard::new(props, window, cx)),
                    theme_toggle: cx.new(ThemeToggle::new),
                }
            }
            Screen::Shell => {
                let workspace = cx.weak_entity();
                let on_setup: Callback1<SetupModeDto> = Rc::new(move |mode, window, cx| {
                    let request = WizardRequest {
                        mode,
                        resume: false,
                    };
                    request_wizard(&workspace, Some(request), window, cx);
                });
                let workspace = cx.weak_entity();
                let status = self.status.clone();
                let on_resume: Callback = Rc::new(move |window, cx| {
                    let run = status.read(cx).data().and_then(|data| data.run.as_ref());
                    if let Some(mode) = run.map(|run| run.mode) {
                        let request = WizardRequest { mode, resume: true };
                        request_wizard(&workspace, Some(request), window, cx);
                    }
                });
                View::Shell(cx.new(|cx| Shell::new(on_setup, on_resume, window, cx)))
            }
        }
    }

    fn refresh_callback(&self) -> Callback {
        let status = self.status.clone();
        Rc::new(move |_, cx| status.update(cx, |store, cx| store.refresh(cx)))
    }

    /// `ThemeSync` and `LanguageSync`.
    fn follow_settings(&mut self, cx: &mut Context<Self>) {
        match &self.settings {
            // A read that failed before is tried again.
            Some(settings) if settings.read(cx).data().is_none() => {
                settings.update(cx, |store, cx| store.refresh(cx));
            }
            Some(_) => {}
            None => {
                let settings = SettingsStore::acquire(cx);
                cx.observe(&settings, |_, settings, cx| {
                    apply_preferences(&settings, cx)
                })
                .detach();
                self.settings = Some(settings);
            }
        }
        if let Some(settings) = &self.settings {
            apply_preferences(settings, cx);
        }
    }

    fn pending() -> Vec<AnyElement> {
        vec![
            skeleton("setup-loading")
                .h(gpui_kit::px(256.))
                .w_full()
                .into_any_element(),
        ]
    }

    fn failed(&self, cx: &App) -> Option<AnyElement> {
        let store = self.status.read(cx);
        let error = store.error()?;
        let status = self.status.clone();
        Some(
            ErrorNotice::new("setup-error", error_message(cx, error))
                .on_retry(move |_, cx| status.update(cx, |store, cx| store.refresh(cx)))
                .into_any_element(),
        )
    }

    /// The recovery that is not about a missing root: nothing to choose, only to fix.
    fn manifest_attention(&self, status: &SetupStatusDto, cx: &App) -> AnyElement {
        let recovery = status.recovery.as_ref();
        let message = recovery.map_or_else(
            || t(cx, "app.manifestAttention"),
            |recovery| recovery.message.clone().into(),
        );
        let location = format!(
            "{} · {}",
            recovery.map_or("", |recovery| recovery.code.as_str()),
            status.install_root
        );
        let status = self.status.clone();
        Alert::destructive()
            .title(t(cx, "app.recoveryRequired"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .child(message)
                    .child(div().font_family(MONO_FONT).text_xs().child(location))
                    .child(t(cx, "app.setupBlocked"))
                    .child(
                        div().mt_3().flex().child(
                            Button::new("recheck-install")
                                .outline()
                                .sm()
                                .label(t(cx, "app.recheckInstall"))
                                .on_click(move |_, _, cx| {
                                    status.update(cx, |store, cx| store.refresh(cx))
                                }),
                        ),
                    ),
            )
            .into_any_element()
    }
}

/// Opens or closes the wizard after the caller's update has finished.
fn request_wizard(
    workspace: &WeakEntity<Workspace>,
    request: Option<WizardRequest>,
    window: &mut Window,
    cx: &mut App,
) {
    let workspace = workspace.clone();
    window.defer(cx, move |window, cx| {
        let _ = workspace.update(cx, |workspace, cx| {
            workspace.wizard = request;
            workspace.sync(window, cx);
        });
    });
}

/// Applies the stored theme and language; a no-op for those already showing.
fn apply_preferences(settings: &Entity<SettingsStore>, cx: &mut App) {
    let Some((theme, stored)) = settings
        .read(cx)
        .data()
        .map(|settings| (settings.theme, settings.language))
    else {
        return;
    };
    let theme = match theme {
        ThemeDto::System => ThemeSetting::System,
        ThemeDto::Light => ThemeSetting::Light,
        ThemeDto::Dark => ThemeSetting::Dark,
    };
    let stored = match stored {
        LanguageDto::En => Language::En,
        LanguageDto::Th => Language::Th,
    };
    if theme_setting(cx) != theme {
        set_theme(theme, cx);
    }
    if language(cx) != stored {
        set_language(stored, cx);
    }
}

impl Render for Workspace {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = match &self.view {
            View::Plain(Screen::Failed) => {
                setup_frame(None, self.failed(cx), cx).into_any_element()
            }
            View::Plain(_) => setup_frame(None, Self::pending(), cx).into_any_element(),
            View::Recovery(recovery) => {
                let rootless = self.status.read(cx).data().is_none_or(|status| {
                    status.recovery.as_ref().is_some_and(|recovery| {
                        matches!(recovery.code.as_str(), "root_missing" | "root_inaccessible")
                    })
                });
                let content = if rootless {
                    recovery.clone().into_any_element()
                } else {
                    let status = self.status.read(cx).data().expect("checked above");
                    self.manifest_attention(status, cx)
                };
                setup_frame(None, [content], cx).into_any_element()
            }
            View::Rebuild(rebuild) => {
                let content = [Some(rebuild.clone().into_any_element()), self.failed(cx)];
                setup_frame(None, content.into_iter().flatten(), cx).into_any_element()
            }
            View::Wizard {
                wizard,
                theme_toggle,
                ..
            } => setup_frame(
                Some(theme_toggle.clone().into_any_element()),
                [wizard.clone().into_any_element()],
                cx,
            )
            .into_any_element(),
            View::Shell(shell) => shell.clone().into_any_element(),
        };
        div()
            .size_full()
            .text_color(cx.palette().foreground)
            .child(screen)
    }
}

#[cfg(test)]
mod tests {
    use presentation::ipc::env_dto::{
        EnvStateDto, EnvironmentSummaryDto, OwnershipDto, PythonSourceKindDto, RootSourceDto,
        RunSnapshotDto,
    };

    use super::*;

    fn ready() -> SetupStatusDto {
        SetupStatusDto {
            phase: SetupPhaseDto::Ready,
            recovery: None,
            install_root: "root".into(),
            root_source: RootSourceDto::Default,
            active_env: Some(EnvironmentSummaryDto {
                id: "env".into(),
                path: "env".into(),
                ownership: OwnershipDto::AppOwned,
                source: PythonSourceKindDto::Managed,
                python_version: "3.12".into(),
                profile_id: "profile".into(),
                profile_revision: 1,
                state: EnvStateDto::Verified,
                pins: Vec::new(),
                verification: None,
            }),
            run: None,
            draft: None,
        }
    }

    fn run(mode: SetupModeDto, status: RunStatusDto) -> RunSnapshotDto {
        RunSnapshotDto {
            id: "run".into(),
            mode,
            status,
            profile_id: "profile".into(),
            target_env_id: "env".into(),
            steps: Vec::new(),
            failure: None,
            cancel_requested: false,
            activation_phase: "idle".into(),
            curated: Vec::new(),
            curated_reviews: Vec::new(),
            created_at: String::new(),
            updated_at: String::new(),
        }
    }

    fn screen(status: &SetupStatusDto, wizard: bool) -> Screen {
        gate(Some(status), false, false, wizard).0
    }

    #[test]
    fn nothing_shows_a_screen_before_the_status() {
        assert_eq!(gate(None, false, false, false).0, Screen::Pending);
        assert_eq!(gate(None, false, true, false).0, Screen::Failed);
    }

    #[test]
    fn a_status_read_before_a_failure_keeps_its_screen() {
        assert_eq!(gate(Some(&ready()), false, true, false).0, Screen::Shell);
    }

    #[test]
    fn recovery_wins_over_rebuild_and_setup() {
        let mut status = ready();
        status.phase = SetupPhaseDto::RecoveryRequired;
        status.active_env = None;
        status.run = Some(run(SetupModeDto::Rebuild, RunStatusDto::Failed));
        assert_eq!(screen(&status, true), Screen::Recovery);
    }

    #[test]
    fn a_rebuild_is_kept_until_the_restart() {
        let mut status = ready();
        status.run = Some(run(SetupModeDto::Rebuild, RunStatusDto::Cancelled));
        assert_eq!(
            gate(Some(&status), false, false, false),
            (Screen::Rebuild, true)
        );
        status.run = Some(run(SetupModeDto::Rebuild, RunStatusDto::Succeeded));
        assert_eq!(
            gate(Some(&status), true, false, false),
            (Screen::Rebuild, true)
        );
        assert_eq!(screen(&status, false), Screen::Shell);
        status.phase = SetupPhaseDto::RebuildRequired;
        assert_eq!(screen(&status, false), Screen::Rebuild);
    }

    #[test]
    fn the_wizard_shows_without_an_environment_during_a_run_or_on_request() {
        let mut status = ready();
        assert_eq!(screen(&status, false), Screen::Shell);
        assert_eq!(screen(&status, true), Screen::Wizard);
        status.phase = SetupPhaseDto::RunInProgress;
        assert_eq!(screen(&status, false), Screen::Wizard);
        status.phase = SetupPhaseDto::NeedsSetup;
        status.active_env = None;
        assert_eq!(screen(&status, false), Screen::Wizard);
        // A cancelled first run does not enter the rebuild route.
        status.run = Some(run(SetupModeDto::FirstRun, RunStatusDto::Cancelled));
        assert_eq!(screen(&status, false), Screen::Wizard);
    }
}
