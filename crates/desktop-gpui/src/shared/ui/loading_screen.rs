//! `loading-screen.tsx`. The web spinner is a ring with one coloured edge; GPUI
//! borders take a single colour, so this turns `LoaderCircle` instead.

use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::*;
use gpui_kit::{App, FontWeight, Window, px};

use super::spinner;
use crate::shared::i18n::t;
use crate::shared::theme::{PaletteExt as _, body};

/// ```ignore
/// LoadingScreen
/// ```
#[derive(IntoElement)]
pub struct LoadingScreen;

impl RenderOnce for LoadingScreen {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        body(cx)
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_4()
            .child(spinner().with_size(px(32.)).color(p.pink_ink))
            .child(
                gpui_kit::div()
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("vjumpkung ComfyUI"),
            )
            .child(
                gpui_kit::div()
                    .text_sm()
                    .text_color(p.muted_foreground)
                    .child(t(cx, "app.starting")),
            )
    }
}
