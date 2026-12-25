//! `theme-toggle.tsx`.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, Window};
use presentation::ipc::dto::ThemeDto;

use crate::shared::{
    i18n::{t, without_breaks},
    stores::SettingsStore,
    theme,
    ui::{Button, ButtonSize, Lucide, error_message, toast},
};

pub struct ThemeToggle {
    settings: Entity<SettingsStore>,
}

impl ThemeToggle {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            settings: SettingsStore::acquire(cx),
        }
    }

    /// Saves the other theme. The workspace applies it, and takes it back if the save
    /// fails, by following the settings store.
    fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let store = self.settings.read(cx);
        if store.saving() {
            return;
        }
        let Some(mut next) = store.data().cloned() else {
            return;
        };
        next.theme = if theme::is_dark(cx) {
            ThemeDto::Light
        } else {
            ThemeDto::Dark
        };
        let saved = self.settings.update(cx, |store, cx| store.update(next, cx));
        window
            .spawn(cx, async move |cx| {
                let result = saved.await;
                cx.update(|window, cx| {
                    if let Err(error) = result {
                        toast::error(window, cx, error_message(cx, &error));
                    }
                })
            })
            .detach_and_log_err(cx);
    }
}

impl Render for ThemeToggle {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = theme::is_dark(cx);
        let label = t(
            cx,
            if dark {
                "shell.switchToLight"
            } else {
                "shell.switchToDark"
            },
        );
        let settings = self.settings.read(cx);
        Button::new("theme-toggle")
            .outline()
            .size(ButtonSize::Icon)
            .icon(if dark { Lucide::Sun } else { Lucide::Moon })
            .accessibility_label(without_breaks(&label))
            .tooltip(label)
            .disabled(settings.data().is_none() || settings.saving())
            .on_click(cx.listener(|this, _, window, cx| this.toggle(window, cx)))
    }
}
