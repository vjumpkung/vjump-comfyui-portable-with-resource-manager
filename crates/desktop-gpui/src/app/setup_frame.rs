//! `SetupFrame` of `App.tsx`: the header and column around the screens before the shell.

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, FontWeight, div, px};

use crate::shared::{
    i18n::t,
    theme::{PaletteExt as _, body},
};

pub fn setup_frame(
    theme_toggle: Option<AnyElement>,
    children: impl IntoIterator<Item = AnyElement>,
    cx: &App,
) -> impl IntoElement {
    body(cx)
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .justify_between()
                .h(px(56.))
                .px_6()
                .border_b_1()
                .border_color(cx.palette().border)
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(t(cx, "app.setupTitle")),
                )
                .children(theme_toggle),
        )
        .child(
            div()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(div().flex().flex_col().gap_6().p_6().children(children)),
        )
}
