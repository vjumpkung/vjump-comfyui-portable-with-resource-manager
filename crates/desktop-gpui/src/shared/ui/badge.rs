//! `badge.tsx`: a 12px semibold pill.

use gpui_kit::prelude::*;
use gpui_kit::{
    App, FontWeight, SharedString, StyleRefinement, Window, div, px, transparent_black,
};

use super::{Lucide, sized_icon};
use crate::shared::theme::{PaletteExt as _, RADIUS_FULL};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BadgeVariant {
    #[default]
    Default,
    Secondary,
    Accent,
    Muted,
    Destructive,
    Outline,
    Ghost,
    Link,
}

/// ```ignore
/// Badge::new("main").variant(BadgeVariant::Outline)
/// ```
#[derive(IntoElement)]
pub struct Badge {
    label: SharedString,
    variant: BadgeVariant,
    icon: Option<Lucide>,
    style: StyleRefinement,
}

impl Badge {
    pub fn new(label: impl Into<SharedString>) -> Self {
        Self {
            label: label.into(),
            variant: BadgeVariant::default(),
            icon: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn variant(mut self, variant: BadgeVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
        self
    }
}

impl Styled for Badge {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Badge {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let none = transparent_black();
        let (border, background, foreground) = match self.variant {
            BadgeVariant::Default => (p.fill_edge, p.primary, p.primary_foreground),
            BadgeVariant::Secondary => (p.fill_edge, p.secondary, p.secondary_foreground),
            BadgeVariant::Accent => (p.fill_edge, p.accent, p.accent_foreground),
            BadgeVariant::Muted => (p.border, p.muted, p.muted_foreground),
            BadgeVariant::Destructive => (none, p.destructive, p.destructive_foreground),
            BadgeVariant::Outline => (p.input, none, p.foreground),
            BadgeVariant::Ghost | BadgeVariant::Link => (none, none, p.foreground),
        };
        let mut badge = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .gap_1()
            .rounded(RADIUS_FULL)
            .border_1()
            .border_color(border)
            .bg(background)
            .px(px(10.))
            .py(px(2.))
            .text_xs()
            .line_height(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .text_color(foreground)
            .when(self.variant == BadgeVariant::Link, |this| {
                this.underline()
                    .text_decoration_1()
                    .text_decoration_color(p.pink_ink)
            })
            .when_some(self.icon, |this, icon| {
                this.child(sized_icon(icon, px(12.)))
            })
            .child(self.label);
        badge.style().refine(&self.style);
        badge
    }
}
