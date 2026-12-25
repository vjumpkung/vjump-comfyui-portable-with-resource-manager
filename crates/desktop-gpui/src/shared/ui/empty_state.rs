//! `empty-state.tsx`: a dashed, centred placeholder.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, FontWeight, SharedString, StyleRefinement, TextAlign, Window, div, px,
};

use super::{Lucide, sized_icon};
use crate::shared::theme::{PaletteExt as _, RADIUS_XL};

/// ```ignore
/// EmptyState::new(title).icon(Lucide::Boxes).description(hint)
/// ```
#[derive(IntoElement)]
pub struct EmptyState {
    title: SharedString,
    icon: Option<Lucide>,
    description: Option<SharedString>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl EmptyState {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            icon: None,
            description: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }
}

impl Styled for EmptyState {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Actions below the description.
impl ParentElement for EmptyState {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let mut state = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_2()
            .rounded(RADIUS_XL)
            .border_1()
            .border_dashed()
            .border_color(p.border)
            .p(px(48.))
            .text_sm()
            .line_height(px(20.))
            .text_color(p.muted_foreground)
            .when_some(self.icon, |this, icon| {
                this.child(sized_icon(icon, px(24.)))
            })
            .child(
                div()
                    .text_base()
                    .line_height(px(24.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.foreground)
                    .text_align(TextAlign::Center)
                    .child(self.title),
            )
            .when_some(self.description, |this, description| {
                this.child(div().text_align(TextAlign::Center).child(description))
            })
            .children(self.children);
        state.style().refine(&self.style);
        state
    }
}
