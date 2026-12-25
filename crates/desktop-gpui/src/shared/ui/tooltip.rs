//! `tooltip.tsx`: inverted colours, 12px, no delay.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::*;
use gpui_kit::{AnyView, App, SharedString, Window, px};

use crate::shared::theme::{PaletteExt as _, RADIUS_MD};

/// A tooltip for any stateful element.
///
/// ```ignore
/// div().id("info").tooltip(tooltip(label)).tooltip_show_delay(Duration::ZERO)
/// ```
pub fn tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| {
        let p = *cx.palette();
        Tooltip::new(text.clone())
            .bg(p.foreground)
            .text_color(p.background)
            .border_color(p.foreground)
            .rounded(RADIUS_MD)
            .px(px(12.))
            .py(px(6.))
            .text_xs()
            .max_w(px(320.))
            .build(window, cx)
    }
}
