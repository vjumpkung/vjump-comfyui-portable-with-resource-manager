//! `alert.tsx`: a pink note, or a bordered destructive notice.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, FontWeight, SharedString, StyleRefinement, Window, div, px, transparent_black,
};

use super::{Lucide, icon};
use crate::shared::theme::{PaletteExt as _, RADIUS_XL};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AlertVariant {
    #[default]
    Default,
    Destructive,
}

/// ```ignore
/// Alert::new().icon(Lucide::Info).title(title).description(text)
/// ```
#[derive(IntoElement, Default)]
pub struct Alert {
    variant: AlertVariant,
    icon: Option<Lucide>,
    title: Option<SharedString>,
    description: Option<SharedString>,
    action: Option<AnyElement>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Alert {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn destructive() -> Self {
        Self::new().variant(AlertVariant::Destructive)
    }

    pub fn variant(mut self, variant: AlertVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Sits at the top right.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }
}

impl Styled for Alert {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// Extra content below the description.
impl ParentElement for Alert {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Alert {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let destructive = self.variant == AlertVariant::Destructive;
        let (border, background, foreground, description, icon_color) = if destructive {
            (
                p.destructive,
                p.card,
                p.destructive_ink,
                p.destructive_ink,
                p.destructive,
            )
        } else {
            (
                transparent_black(),
                p.note_bg,
                p.card_foreground,
                p.muted_foreground,
                p.card_foreground,
            )
        };

        let mut alert = div()
            .relative()
            .flex()
            .items_start()
            .gap(px(10.))
            .w_full()
            .rounded(RADIUS_XL)
            .border_1()
            .border_color(border)
            .bg(background)
            .px(px(20.))
            .py(px(16.))
            .text_sm()
            .line_height(px(20.))
            .text_color(foreground)
            .when(self.action.is_some(), |this| this.pr(px(72.)))
            .when_some(self.icon, |this, name| {
                this.child(div().mt(px(2.)).child(icon(name).text_color(icon_color)))
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .flex_1()
                    .min_w_0()
                    .when_some(self.title, |this, title| {
                        this.child(div().font_weight(FontWeight::MEDIUM).child(title))
                    })
                    .when_some(self.description, |this, text| {
                        this.child(div().text_color(description).child(text))
                    })
                    .children(self.children),
            )
            .when_some(self.action, |this, action| {
                this.child(div().absolute().top(px(10.)).right(px(12.)).child(action))
            });
        alert.style().refine(&self.style);
        alert
    }
}
