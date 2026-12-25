//! `checkbox.tsx` and `radio-group.tsx`: 16px controls with clickable labels.

use std::{rc::Rc, sync::Arc};

use gpui_kit::base::{Checkbox as BaseCheckbox, Radio as BaseRadio, RadioGroup as BaseRadioGroup};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FocusHandle, FontWeight, SharedString, Window, div, px,
    relative,
};

use super::{Lucide, sized_icon};
use crate::shared::theme::{PaletteExt as _, RADIUS_FULL, RADIUS_XS, focus_ring};

type CheckHandler = Rc<dyn Fn(bool, &ClickEvent, &mut Window, &mut App)>;
type SelectHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// The handle a control shares with its Base primitive to draw the focus ring.
fn focus_handle(id: &ElementId, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(
            ElementId::NamedChild(Arc::new(id.clone()), "focus".into()),
            cx,
            |_, cx| cx.focus_handle(),
        )
        .read(cx)
        .clone()
}

fn label_element(label: SharedString) -> impl IntoElement {
    div()
        .text_sm()
        .line_height(relative(1.25))
        .font_weight(FontWeight::MEDIUM)
        .child(label)
}

/// ```ignore
/// Checkbox::new("trust").label(text).checked(on).on_change(|on, event, window, cx| {})
/// ```
#[derive(IntoElement)]
pub struct Checkbox {
    id: ElementId,
    checked: bool,
    indeterminate: bool,
    disabled: bool,
    invalid: bool,
    label: Option<SharedString>,
    accessibility_label: Option<SharedString>,
    on_change: Option<CheckHandler>,
}

impl Checkbox {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            checked: false,
            indeterminate: false,
            disabled: false,
            invalid: false,
            label: None,
            accessibility_label: None,
            on_change: None,
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    /// Shows the mixed state of a partly selected set.
    pub fn indeterminate(mut self, indeterminate: bool) -> Self {
        self.indeterminate = indeterminate;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// The accessible name of a checkbox without a visible label.
    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    /// Receives the next checked state; the event carries the modifiers.
    pub fn on_change(
        mut self,
        handler: impl Fn(bool, &ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Checkbox {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let focus = focus_handle(&self.id, window, cx);
        let focus_visible =
            !self.disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let filled = self.checked || self.indeterminate;
        let mark = match (self.indeterminate, self.checked) {
            // A bar, as the set is neither all nor none.
            (true, _) => Some(
                div()
                    .w(px(8.))
                    .h(px(2.))
                    .bg(p.primary_foreground)
                    .into_any_element(),
            ),
            (false, true) => Some(sized_icon(Lucide::Check, px(14.)).into_any_element()),
            (false, false) => None,
        };
        let box_ = div()
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(16.))
            .rounded(RADIUS_XS)
            .border_1()
            .border_color(if self.invalid { p.destructive } else { p.input })
            .bg(p.card)
            .when(filled, |this| {
                this.border_color(p.fill_edge)
                    .bg(p.primary)
                    .text_color(p.primary_foreground)
            })
            .children(mark)
            .when(focus_visible, |this| {
                this.child(focus_ring(RADIUS_XS, px(1.), cx))
            });

        let label = self.label;
        let name = self.accessibility_label.or_else(|| label.clone());
        let mut checkbox = BaseCheckbox::new(self.id)
            .track_focus(&focus)
            .disabled(self.disabled)
            .flex()
            .items_center()
            .gap_2()
            .when(self.disabled, |this| this.opacity(0.5));
        checkbox = if self.indeterminate {
            checkbox.indeterminate(true)
        } else {
            checkbox.checked(self.checked)
        };
        if let Some(name) = name {
            checkbox = checkbox.accessibility_label(name);
        }
        if let Some(on_change) = self.on_change {
            let indeterminate = self.indeterminate;
            checkbox = checkbox.on_change(move |state, event, window, cx| {
                // A mixed checkbox always becomes checked.
                let checked = indeterminate || state == gpui_kit::base::CheckboxState::Checked;
                on_change(checked, event, window, cx);
            });
        }
        checkbox.child(box_).children(label.map(label_element))
    }
}

/// One choice of a [`RadioGroup`].
///
/// ```ignore
/// Radio::new("git").label(text).checked(on).on_select(|window, cx| {})
/// ```
#[derive(IntoElement)]
pub struct Radio {
    id: ElementId,
    checked: bool,
    disabled: bool,
    label: Option<SharedString>,
    on_select: Option<SelectHandler>,
    children: Vec<AnyElement>,
}

impl Radio {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            checked: false,
            disabled: false,
            label: None,
            on_select: None,
            children: Vec::new(),
        }
    }

    pub fn checked(mut self, checked: bool) -> Self {
        self.checked = checked;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// Called when this choice is picked by pointer or keyboard.
    pub fn on_select(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.on_select = Some(Rc::new(handler));
        self
    }
}

/// Richer label content than [`Radio::label`] allows.
impl ParentElement for Radio {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Radio {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let focus = focus_handle(&self.id, window, cx);
        let focus_visible =
            !self.disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let circle = div()
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .size(px(16.))
            .rounded(RADIUS_FULL)
            .border_1()
            .border_color(p.input)
            .bg(p.card)
            .when(self.checked, |this| {
                this.border_color(p.fill_edge).bg(p.primary).child(
                    div()
                        .size(px(8.))
                        .rounded(RADIUS_FULL)
                        .bg(p.primary_foreground),
                )
            })
            .when(focus_visible, |this| {
                this.child(focus_ring(RADIUS_FULL, px(1.), cx))
            });

        let label = self.label;
        let mut radio = BaseRadio::new(self.id)
            .track_focus(&focus)
            .checked(self.checked)
            .disabled(self.disabled)
            .flex()
            .items_center()
            .gap_2()
            .when(self.disabled, |this| this.opacity(0.5));
        if let Some(label) = label.clone() {
            radio = radio.accessibility_label(label);
        }
        if let Some(on_select) = self.on_select {
            radio = radio.on_change(move |_, _, window, cx| on_select(window, cx));
        }
        radio
            .child(circle)
            .children(label.map(label_element))
            .children(self.children)
    }
}

/// Radios 12px apart, with one tab stop and arrow-key selection.
///
/// ```ignore
/// RadioGroup::new("source").child(Radio::new("registry")).child(Radio::new("git"))
/// ```
#[derive(IntoElement)]
pub struct RadioGroup {
    id: ElementId,
    children: Vec<AnyElement>,
}

impl RadioGroup {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            children: Vec::new(),
        }
    }
}

impl ParentElement for RadioGroup {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for RadioGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        BaseRadioGroup::new(self.id)
            .flex()
            .flex_col()
            .gap_3()
            .w_full()
            .children(self.children)
    }
}
