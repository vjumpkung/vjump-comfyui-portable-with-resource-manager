//! `card.tsx`: header, content and footer on a flat 14px-radius surface.

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, FontWeight, SharedString, StyleRefinement, Window, div, px};

use crate::shared::theme::{PaletteExt as _, RADIUS_XL};

/// ```ignore
/// Card::new()
///     .title(t(cx, "runtime.log"))
///     .description(t(cx, "runtime.logHint"))
///     .action(Button::new("refresh").sm().label(t(cx, "common.refresh")))
///     .child(content)
///     .footer(buttons)
/// ```
#[derive(IntoElement, Default)]
pub struct Card {
    small: bool,
    title: Option<SharedString>,
    description: Option<SharedString>,
    action: Option<AnyElement>,
    header: Option<AnyElement>,
    footer: Option<AnyElement>,
    footer_divider: bool,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Card {
    pub fn new() -> Self {
        Self::default()
    }

    /// `size="sm"`: 20px spacing and a 14px title.
    pub fn sm(mut self) -> Self {
        self.small = true;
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

    /// Sits at the top right of the header.
    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
        self
    }

    /// Replaces the title and description with custom header content.
    pub fn header(mut self, header: impl IntoElement) -> Self {
        self.header = Some(header.into_any_element());
        self
    }

    /// A row below the content.
    pub fn footer(mut self, footer: impl IntoElement) -> Self {
        self.footer = Some(footer.into_any_element());
        self
    }

    /// Rules the footer off from the content.
    pub fn footer_divider(mut self) -> Self {
        self.footer_divider = true;
        self
    }
}

impl Styled for Card {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Card {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Card {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let spacing = px(if self.small { 20. } else { 24. });
        let has_header = self.header.is_some()
            || self.title.is_some()
            || self.description.is_some()
            || self.action.is_some();
        let header = has_header.then(|| {
            let text = div().flex().flex_col().gap_1().flex_1().min_w_0();
            let text = match self.header {
                Some(header) => text.child(header),
                None => text
                    .when_some(self.title, |this, title| {
                        this.child(
                            div()
                                .font_weight(FontWeight::BOLD)
                                .map(|this| match self.small {
                                    true => this.text_size(px(14.)).line_height(px(20.)),
                                    false => this.text_size(px(20.)).line_height(px(28.)),
                                })
                                .child(title),
                        )
                    })
                    .when_some(self.description, |this, description| {
                        this.child(div().text_color(p.muted_foreground).child(description))
                    }),
            };
            div()
                .flex()
                .items_start()
                .gap_1()
                .px(spacing)
                .child(text)
                .children(self.action)
        });

        let mut card = div()
            .flex()
            .flex_col()
            .gap(spacing)
            .rounded(RADIUS_XL)
            .border_1()
            .border_color(p.border)
            .bg(p.card)
            .py(spacing)
            .text_sm()
            .line_height(px(20.))
            .text_color(p.card_foreground)
            .children(header)
            .when(!self.children.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .px(spacing)
                        .children(self.children),
                )
            })
            .when_some(self.footer, |this, footer| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .px(spacing)
                        .when(self.footer_divider, |this| {
                            this.border_t_1().border_color(p.border).pt(spacing)
                        })
                        .child(footer),
                )
            });
        card.style().refine(&self.style);
        card
    }
}
