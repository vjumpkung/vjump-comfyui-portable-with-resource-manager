//! `category-fields.tsx`: the `models/` folder plus an optional sub-folder.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, SharedString, Window, div};

use super::{add_dialog::AddDownload, format::CATEGORIES};
use crate::shared::{
    i18n::{t, tf},
    ui::*,
};

const CUSTOM: &str = "__custom";

fn column() -> Div {
    div().flex().flex_col().flex_1().min_w_0().gap_1p5()
}

impl AddDownload {
    pub(super) fn category_fields(&self, suggested: Option<String>, cx: &mut Context<Self>) -> Div {
        let value = match self.category.as_str() {
            "" => "",
            category if CATEGORIES.contains(&category) => category,
            _ => CUSTOM,
        };
        let options: Vec<_> = CATEGORIES
            .iter()
            .map(|name| {
                let text: SharedString = if suggested.as_deref() == Some(*name) {
                    tf(
                        cx,
                        "downloads.suggestedFolder",
                        &[("folder", (*name).into())],
                    )
                } else {
                    (*name).into()
                };
                SelectOption::new(*name, text)
            })
            .chain([SelectOption::new(CUSTOM, t(cx, "downloads.otherFolder"))])
            .collect();
        let unknown = suggested.filter(|s| !s.is_empty() && !CATEGORIES.contains(&s.as_str()));
        div()
            .flex()
            .items_start()
            .gap_4()
            .child(
                column()
                    .child(label(t(cx, "downloads.modelFolder")))
                    .child(
                        OptionsSelect::new("add-folder")
                            .value(value.to_string())
                            .placeholder(t(cx, "downloads.chooseFolder"))
                            .accessibility_label(t(cx, "downloads.modelFolder"))
                            .options(options)
                            .on_change(cx.listener(|this, value: &SharedString, window, cx| {
                                let category = if value.as_ref() == CUSTOM {
                                    " ".to_string()
                                } else {
                                    value.to_string()
                                };
                                this.choose_folder(category, window, cx);
                            })),
                    )
                    .when(value == CUSTOM, |this| {
                        this.child(
                            TextInput::new(&self.custom)
                                .accessibility_label(t(cx, "downloads.customFolder")),
                        )
                    })
                    .children(unknown.map(|folder| {
                        let text = tf(
                            cx,
                            "downloads.useSuggestedFolder",
                            &[("folder", (&folder).into())],
                        );
                        Button::new("add-use-suggested")
                            .link()
                            .h_auto()
                            .px_0()
                            .text_xs()
                            .self_start()
                            .label(text)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.choose_folder(folder.clone(), window, cx)
                            }))
                    })),
            )
            .child(column().child(label(t(cx, "downloads.subfolder"))).child(
                TextInput::new(&self.subfolder).accessibility_label(t(cx, "downloads.subfolder")),
            ))
    }

    fn choose_folder(&mut self, category: String, window: &mut Window, cx: &mut Context<Self>) {
        let custom = if CATEGORIES.contains(&category.as_str()) {
            String::new()
        } else {
            category.trim().to_string()
        };
        self.custom
            .update(cx, |input, cx| input.set_value(custom, window, cx));
        self.category = category;
        cx.notify();
    }
}
