//! `sidebar.tsx`: icons only below 768px of window width.

use gpui_kit::prelude::*;
use gpui_kit::{App, FontWeight, Role, Window, div, px};

use super::nav::{NAV, NavId};
use crate::shared::{
    i18n::{t, without_breaks},
    theme::PaletteExt as _,
    ui::{Button, ButtonVariant},
};

/// The window width below which only the icons show.
pub const NARROW_BELOW: f32 = 768.;

pub fn sidebar(
    active: NavId,
    narrow: bool,
    on_select: impl Fn(NavId, &mut Window, &mut App) + Clone + 'static,
    cx: &App,
) -> impl IntoElement {
    let p = *cx.palette();
    let items = NAV.map(|nav| {
        let label = t(cx, nav.label_key());
        let on_select = on_select.clone();
        let button = Button::new(nav.id())
            .variant(if nav == active {
                ButtonVariant::Default
            } else {
                ButtonVariant::Ghost
            })
            .icon(nav.icon())
            .accessibility_label(without_breaks(&label))
            .h(px(40.))
            .w_full()
            .gap(px(12.))
            .when(nav == active, |button| {
                button.font_weight(FontWeight::SEMIBOLD)
            })
            .on_click(move |_, window, cx| on_select(nav, window, cx));
        if narrow {
            button.px_0().justify_center()
        } else {
            button.label(label).justify_start().px(px(12.))
        }
    });
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .w(px(if narrow { 64. } else { 224. }))
        .h_full()
        .border_r_1()
        .border_color(p.border)
        .bg(p.card)
        .child(
            div()
                .flex()
                .flex_shrink_0()
                .items_center()
                .h(px(56.))
                .px_4()
                .border_b_1()
                .border_color(p.border)
                .text_sm()
                .font_weight(FontWeight::BOLD)
                .child(if narrow { "VC" } else { "vjumpkung ComfyUI" }),
        )
        .child(
            div()
                .id("main-nav")
                .role(Role::Navigation)
                .aria_label(without_breaks(&t(cx, "shell.main")))
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .children(items),
        )
}
