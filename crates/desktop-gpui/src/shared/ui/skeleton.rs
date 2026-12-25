//! `skeleton.tsx`, `separator.tsx` and the busy spinner.

use std::time::Duration;

use gpui_kit::component::{Sizable as _, spinner::Spinner};
use gpui_kit::prelude::*;
use gpui_kit::{
    Animation, AnimationExt as _, App, Div, ElementId, StyleRefinement, Window, div,
    pulsating_between, px,
};

use super::Lucide;
use crate::shared::theme::{PaletteExt as _, RADIUS_MD};

#[derive(IntoElement)]
pub struct Skeleton {
    id: ElementId,
    style: StyleRefinement,
}

/// A pulsing placeholder; give it a size.
///
/// ```ignore
/// skeleton("models-loading").h(px(320.)).w_full()
/// ```
pub fn skeleton(id: impl Into<ElementId>) -> Skeleton {
    Skeleton {
        id: id.into(),
        style: StyleRefinement::default(),
    }
}

impl Styled for Skeleton {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Skeleton {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let mut block = div().rounded(RADIUS_MD).bg(cx.palette().muted);
        block.style().refine(&self.style);
        if cx.reduce_motion() {
            return block.into_any_element();
        }
        block
            .with_animation(
                self.id,
                Animation::new(Duration::from_secs(2))
                    .repeat()
                    .with_easing(pulsating_between(0.5, 1.)),
                |block, opacity| block.opacity(opacity),
            )
            .into_any_element()
    }
}

/// A 1px horizontal rule.
pub fn separator(cx: &App) -> Div {
    div()
        .h(px(1.))
        .w_full()
        .flex_shrink_0()
        .bg(cx.palette().border)
}

/// The turning `LoaderCircle` at 16px, in the surrounding text colour.
pub fn spinner() -> Spinner {
    Spinner::new()
        .icon(gpui_kit::component::Icon::new(Lucide::LoaderCircle))
        .with_size(px(16.))
}
