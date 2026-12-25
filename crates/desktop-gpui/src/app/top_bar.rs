//! `top-bar.tsx`.

use gpui_kit::prelude::*;
use gpui_kit::{App, Entity, div, px};

use super::theme_toggle::ThemeToggle;
use crate::{features::comfy_runtime::RuntimeControls, shared::theme::PaletteExt as _};

pub fn top_bar(
    controls: Entity<RuntimeControls>,
    theme_toggle: Entity<ThemeToggle>,
    cx: &App,
) -> impl IntoElement {
    let p = cx.palette();
    div()
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h(px(56.))
        .px_6()
        .border_b_1()
        .border_color(p.border)
        .bg(p.background)
        .child(controls)
        .child(theme_toggle)
}
