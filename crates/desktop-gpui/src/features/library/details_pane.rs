//! `details-pane.tsx`: the selected model's preview, facts, CivitAI details and actions.

use gpui_kit::prelude::*;
use gpui_kit::{Context, Div, FontWeight, ObjectFit, Role, SharedString, Window, div, img, px};
use presentation::ipc::library_dto::ModelEntryDto;

use super::{
    LibraryPage,
    model_list::{formatted_modified, size, source_label, trash_name},
};
use crate::shared::{
    i18n::{t, tf},
    theme::{MONO_FONT, PaletteExt as _, RADIUS_LG},
    ui::*,
};

impl LibraryPage {
    pub(super) fn details_pane(&self, model: &ModelEntryDto, cx: &mut Context<Self>) -> Card {
        let p = *cx.palette();
        let name: SharedString = model.name.clone().into();
        let field = |label: SharedString, value: Div| {
            div()
                .flex()
                .gap_2()
                .child(
                    div()
                        .w(px(104.))
                        .flex_shrink_0()
                        .text_color(p.muted_foreground)
                        .child(label),
                )
                .child(value.flex_1().min_w_0())
        };
        let plain = |text: SharedString| div().child(text);
        let mono = |text: String| {
            div()
                .font_family(MONO_FONT)
                .text_xs()
                .line_height(px(16.))
                .child(text)
        };

        let preview = match &self.preview {
            Some(image) => div()
                .id("library-preview")
                .role(Role::Image)
                .aria_label(tf(
                    cx,
                    "library.details.previewOf",
                    &[("name", (&name).into())],
                ))
                .w_full()
                .rounded(RADIUS_LG)
                .border_1()
                .border_color(p.border)
                .flex()
                .justify_center()
                .child(
                    img(image.clone())
                        .max_w_full()
                        .max_h(px(256.))
                        .rounded(RADIUS_LG)
                        .object_fit(ObjectFit::Contain),
                )
                .into_any_element(),
            None => div()
                .flex()
                .items_center()
                .justify_center()
                .gap_2()
                .h(px(112.))
                .rounded(RADIUS_LG)
                .border_1()
                .border_dashed()
                .border_color(p.border)
                .text_color(p.muted_foreground)
                .child(icon(Lucide::ImageOff))
                .child(t(cx, "library.details.noPreview"))
                .into_any_element(),
        };

        let hash = match &model.sha256 {
            Some(hash) => mono(hash.clone()),
            None => plain(t(cx, "library.details.notHashed")).text_color(p.muted_foreground),
        };
        let facts = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(field(
                t(cx, "common.category"),
                plain(model.category.clone().into()),
            ))
            .child(field(
                t(cx, "library.details.folder"),
                mono(model.location.path.clone()),
            ))
            .child(field(t(cx, "common.size"), plain(size(model.size).into())))
            .child(field(
                t(cx, "library.modified"),
                plain(formatted_modified(cx, model.modified_ms)),
            ))
            .child(field(
                t(cx, "common.source"),
                plain(source_label(cx, model)),
            ))
            .child(field("SHA-256".into(), hash));

        let civitai = self.civitai.as_ref().map(|info| {
            let version = if info.version_name.is_empty() {
                "-".into()
            } else {
                info.version_name.clone().into()
            };
            let base = info
                .base_model
                .clone()
                .map_or_else(|| t(cx, "common.unknownValue"), Into::into);
            let words = if info.trigger_words.is_empty() {
                plain(t(cx, "common.none")).text_color(p.muted_foreground)
            } else {
                div().flex().flex_wrap().gap_1().children(
                    info.trigger_words
                        .iter()
                        .map(|word| Badge::new(word.clone()).variant(BadgeVariant::Secondary)),
                )
            };
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().font_weight(FontWeight::SEMIBOLD).child("CivitAI"))
                .child(field(
                    t(cx, "library.details.model"),
                    plain(info.model_name.clone().into()),
                ))
                .child(field(t(cx, "common.version"), plain(version)))
                .child(field(t(cx, "library.details.baseModel"), plain(base)))
                .child(field(t(cx, "library.details.triggerWords"), words))
        });

        let action = |id: &'static str, icon: Lucide, label: SharedString| {
            Button::new(id).outline().icon(icon).label(label)
        };
        let (identify, rename, relocate) = (model.clone(), model.clone(), model.clone());
        let (reveal, delete) = (model.location.clone(), model.location.clone());
        let actions = div()
            .flex()
            .flex_wrap()
            .gap_2()
            .child(
                action(
                    "details-identify",
                    Lucide::Fingerprint,
                    t(cx, "library.details.identify"),
                )
                .loading(self.identifying)
                .disabled(self.identifying)
                .on_click(cx.listener(move |page, _, window, cx| {
                    page.identify(
                        identify.location.clone(),
                        identify.name.clone(),
                        false,
                        window,
                        cx,
                    )
                })),
            )
            .child(
                action("details-rename", Lucide::Pencil, t(cx, "common.rename")).on_click(
                    cx.listener(move |page, _, window, cx| {
                        page.open_rename(rename.clone(), window, cx)
                    }),
                ),
            )
            .child(
                action("details-move", Lucide::FolderInput, t(cx, "common.move")).on_click(
                    cx.listener(move |page, _, window, cx| {
                        page.open_move(relocate.clone(), window, cx)
                    }),
                ),
            )
            .child(
                action(
                    "details-reveal",
                    Lucide::FolderOpen,
                    t(cx, "common.showInExplorer"),
                )
                .on_click(cx.listener(move |page, _, window: &mut Window, cx| {
                    page.reveal(Some(reveal.clone()), window, cx)
                })),
            )
            .child(
                action("details-delete", Lucide::Trash2, t(cx, "common.delete")).on_click(
                    cx.listener(move |page, _, window, cx| {
                        page.open_delete(vec![delete.clone()], window, cx)
                    }),
                ),
            );

        Card::new().title(name).child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(preview)
                .child(facts)
                .children(civitai)
                .child(actions)
                .child(
                    div()
                        .text_xs()
                        .line_height(px(16.))
                        .text_color(p.muted_foreground)
                        .child(tf(
                            cx,
                            "library.details.deleteHint",
                            &[("trash", trash_name(cx).into())],
                        )),
                ),
        )
    }
}
