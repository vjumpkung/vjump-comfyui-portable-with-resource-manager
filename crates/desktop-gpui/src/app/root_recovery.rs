//! `RootRecovery` of `App.tsx`: locate or create an install when the recorded one is gone.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, SharedString, Window, div, px};
use presentation::{commands::env, ipc::error::IpcError};

use crate::shared::{
    backend::Backend,
    i18n::{t, tf, without_breaks},
    stores::SetupStatusStore,
    theme::MONO_FONT,
    ui::{Alert, Button, error_message},
};

#[derive(Clone, Copy)]
enum Choice {
    Existing,
    New,
}

impl Choice {
    fn picker_title(self) -> &'static str {
        match self {
            Self::Existing => "app.locateInstall",
            Self::New => "app.chooseNewFolder",
        }
    }
}

/// The message key of a selection failure.
fn selection_error_key(code: &str) -> &'static str {
    match code {
        "root_missing" => "app.rootMissing",
        "root_invalid" => "app.rootInvalid",
        "root_fixed_by_override" => "app.rootFixed",
        "root_switch_failed" => "app.rootSwitchFailed",
        "comfyui_running" => "app.comfyRunning",
        "comfyui_state_unknown" => "app.comfyUnknown",
        "maintenance_busy" => "app.maintenanceBusy",
        "relocation_recovery_required" => "app.relocationRecovery",
        _ => "app.selectionError",
    }
}

pub struct RootRecovery {
    status: Entity<SetupStatusStore>,
    /// A selection is in progress; only one runs at a time.
    pending: bool,
    restarting: bool,
    error: Option<IpcError>,
}

impl RootRecovery {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            status: SetupStatusStore::acquire(cx),
            pending: false,
            restarting: false,
            error: None,
        }
    }

    fn busy(&self) -> bool {
        self.pending || self.restarting
    }

    fn choose(&mut self, choice: Choice, cx: &mut Context<Self>) {
        if self.busy() {
            return;
        }
        self.pending = true;
        self.error = None;
        let title = without_breaks(&t(cx, choice.picker_title()));
        let selected = Backend::call(cx, move |state| async move {
            let Some(path) = env::pick_folder(&state, Some(title)).await? else {
                return Ok(None);
            };
            match choice {
                Choice::Existing => env::setup_open_install(&state, path).await,
                Choice::New => env::setup_new_install(&state, path).await,
            }
            .map(Some)
        });
        cx.spawn(async move |this, cx| {
            let result = selected.await;
            this.update(cx, |this, cx| {
                this.pending = false;
                match result {
                    Ok(selection) => {
                        this.restarting =
                            selection.is_some_and(|selection| selection.restart_required);
                    }
                    Err(error) => this.error = Some(error),
                }
                cx.notify();
            })
        })
        .detach_and_log_err(cx);
        cx.notify();
    }
}

impl Render for RootRecovery {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(status) = self.status.read(cx).data() else {
            return Alert::destructive().title(t(cx, "app.recoveryRequired"));
        };
        let code = status
            .recovery
            .as_ref()
            .map(|recovery| recovery.code.clone());
        let message = status
            .recovery
            .as_ref()
            .map(|recovery| SharedString::from(recovery.message.clone()));
        let location = format!(
            "{} · {}",
            code.as_deref().unwrap_or_default(),
            tf(
                cx,
                "app.recordedRoot",
                &[("root", status.install_root.as_str().into())]
            )
        );
        let busy = self.busy();
        let failure = self.error.as_ref().map(|error| {
            div()
                .child(t(cx, selection_error_key(&error.code)))
                .child(format!("{}: {}", error.code, error_message(cx, error)))
        });
        let buttons = div()
            .mt_3()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                Button::new("locate-install")
                    .sm()
                    .label(t(cx, "app.locateInstall"))
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.choose(Choice::Existing, cx))),
            )
            .child(
                Button::new("create-install")
                    .sm()
                    .label(t(cx, "app.createInstall"))
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| this.choose(Choice::New, cx))),
            )
            .child(
                Button::new("recheck-install")
                    .outline()
                    .sm()
                    .label(t(cx, "app.recheckInstall"))
                    .disabled(busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.status.update(cx, |store, cx| store.refresh(cx));
                    })),
            );
        Alert::destructive()
            .title(t(cx, "app.recoveryRequired"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .w_full()
                    .min_w(px(0.))
                    .children(message)
                    .child(div().font_family(MONO_FONT).text_xs().child(location))
                    .when(code.as_deref() == Some("root_inaccessible"), |body| {
                        body.child(t(cx, "app.rootAccessHint"))
                    })
                    .child(t(cx, "app.selectInstallHint"))
                    .child(t(cx, "app.recheckHint"))
                    .when(self.restarting, |body| {
                        body.child(t(cx, "app.restartingRoot"))
                    })
                    .children(failure)
                    .child(buttons),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::selection_error_key;

    #[test]
    fn known_selection_failures_have_their_own_message() {
        assert_eq!(selection_error_key("root_invalid"), "app.rootInvalid");
        assert_eq!(
            selection_error_key("maintenance_busy"),
            "app.maintenanceBusy"
        );
        assert_eq!(selection_error_key("anything_else"), "app.selectionError");
    }
}
