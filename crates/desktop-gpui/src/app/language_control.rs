//! The language field `setup-wizard-preferences.tsx` adds to the wizard.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{App, SharedString, Window};
use presentation::ipc::dto::LanguageDto;

use crate::{
    features::setup::LanguageControl,
    shared::{
        i18n::{LANGUAGES, Language, language, t, without_breaks},
        stores::Stores,
        ui::{Field, OptionsSelect, SelectOption, error_message, toast},
    },
};

pub fn language_control() -> LanguageControl {
    Rc::new(|disabled, _, cx| {
        let settings = Stores::global(cx).settings.read(cx);
        let unavailable = disabled || settings.saving() || settings.data().is_none();
        let label = t(cx, "setup.language");
        Field::new()
            .label(label.clone())
            .description(t(cx, "setup.languageHint"))
            .child(
                OptionsSelect::new("setup-language")
                    .options(
                        LANGUAGES.map(|(language, name)| SelectOption::new(language.code(), name)),
                    )
                    .value(language(cx).code())
                    .accessibility_label(without_breaks(&label))
                    .disabled(unavailable)
                    .on_change(change_language),
            )
            .into_any_element()
    })
}

/// Saves the language. The workspace applies it, and takes it back if the save fails, by
/// following the settings store.
fn change_language(value: &SharedString, window: &mut Window, cx: &mut App) {
    let Some(language) = Language::from_code(value) else {
        return;
    };
    let store = Stores::global(cx).settings.clone();
    let Some(mut next) = store.read(cx).data().cloned() else {
        return;
    };
    next.language = match language {
        Language::En => LanguageDto::En,
        Language::Th => LanguageDto::Th,
    };
    let saved = store.update(cx, |store, cx| store.update(next, cx));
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
