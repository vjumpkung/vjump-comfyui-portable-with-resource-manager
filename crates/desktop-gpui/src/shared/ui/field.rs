//! `field.tsx` and `label.tsx`: labelled form rows and their groups.

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, FontWeight, SharedString, StyleRefinement, Window, div, px, relative,
};

use crate::shared::theme::PaletteExt as _;

/// A 14px medium form label.
pub fn label(text: impl Into<SharedString>) -> impl IntoElement + Styled {
    div()
        .text_sm()
        .line_height(relative(1.))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

/// A label, control, description and error. Vertical by default.
///
/// ```ignore
/// Field::new().label(label).description(hint).error(error).child(TextInput::new(&state))
/// ```
#[derive(IntoElement, Default)]
pub struct Field {
    label: Option<SharedString>,
    description: Option<SharedString>,
    error: Option<SharedString>,
    horizontal: bool,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Field {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// A message under the control; it also turns the label destructive.
    pub fn error(mut self, error: Option<impl Into<SharedString>>) -> Self {
        self.error = error.map(Into::into);
        self
    }

    /// Puts the control first and the text beside it.
    pub fn horizontal(mut self) -> Self {
        self.horizontal = true;
        self
    }
}

impl Styled for Field {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

/// The controls of the field.
impl ParentElement for Field {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Field {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let invalid = self.error.is_some();
        let title = self.label.map(|text| {
            div()
                .text_sm()
                .line_height(px(19.))
                .font_weight(FontWeight::MEDIUM)
                .when(invalid, |this| this.text_color(p.destructive_ink))
                .child(text)
        });
        let description = self.description.map(|text| {
            div()
                .text_sm()
                .line_height(px(21.))
                .text_color(p.muted_foreground)
                .child(text)
        });
        let error = self.error.map(|text| {
            div()
                .text_sm()
                .line_height(px(20.))
                .text_color(p.destructive_ink)
                .child(text)
        });
        let mut field = div().flex().gap_3().w_full();
        field = if self.horizontal {
            field.items_start().children(self.children).child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .flex_1()
                    .min_w_0()
                    .children(title)
                    .children(description)
                    .children(error),
            )
        } else {
            field
                .flex_col()
                .children(title)
                .children(self.children)
                .children(description)
                .children(error)
        };
        field.style().refine(&self.style);
        field
    }
}

/// `FieldGroup`: fields 28px apart.
#[derive(IntoElement, Default)]
pub struct FieldGroup {
    children: Vec<AnyElement>,
}

impl FieldGroup {
    pub fn new() -> Self {
        Self::default()
    }
}

impl ParentElement for FieldGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for FieldGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap(px(28.))
            .w_full()
            .children(self.children)
    }
}

/// `FieldSet` with its legend: a titled set of fields 24px apart.
#[derive(IntoElement, Default)]
pub struct FieldSet {
    legend: Option<SharedString>,
    children: Vec<AnyElement>,
}

impl FieldSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn legend(mut self, legend: impl Into<SharedString>) -> Self {
        self.legend = Some(legend.into());
        self
    }
}

impl ParentElement for FieldSet {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for FieldSet {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .gap_6()
            .w_full()
            .when_some(self.legend, |this, legend| {
                // The legend sits 12px above the first field, not 24px.
                this.child(
                    div()
                        .mb(px(-12.))
                        .text_base()
                        .line_height(px(24.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(legend),
                )
            })
            .children(self.children)
    }
}
