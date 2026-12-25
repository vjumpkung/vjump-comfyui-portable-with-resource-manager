//! `input.tsx` around GPUI Component's text engine.

use gpui_kit::component::input::Input;
use gpui_kit::prelude::*;
use gpui_kit::{App, Entity, Focusable as _, SharedString, StyleRefinement, Window, div, px};

pub use gpui_kit::component::input::{InputEvent, InputState};

use crate::shared::theme::{PaletteExt as _, RADIUS_LG, focus_ring};

/// A 40px text field. Create the [`InputState`] once, in the page, never in
/// `render` or a dialog builder; read `state.read(cx).value()` and subscribe to
/// [`InputEvent`].
///
/// ```ignore
/// let state = cx.new(|cx| InputState::new(window, cx).placeholder(t(cx, "common.filter")));
/// TextInput::new(&state)
/// ```
#[derive(IntoElement)]
pub struct TextInput {
    state: Entity<InputState>,
    disabled: bool,
    invalid: bool,
    accessibility_label: Option<SharedString>,
    style: StyleRefinement,
}

impl TextInput {
    pub fn new(state: &Entity<InputState>) -> Self {
        Self {
            state: state.clone(),
            disabled: false,
            invalid: false,
            accessibility_label: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn invalid(mut self, invalid: bool) -> Self {
        self.invalid = invalid;
        self
    }

    /// The accessible name, when it differs from the placeholder.
    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }
}

impl Styled for TextInput {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for TextInput {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        // Text fields show the ring however they were focused, as browsers do.
        let focused = !self.disabled && self.state.read(cx).focus_handle(cx).is_focused(window);
        let mut input = Input::new(&self.state)
            .disabled(self.disabled)
            .h_10()
            .px_3()
            .rounded(RADIUS_LG)
            .bg(p.card)
            .text_sm()
            .when(self.invalid, |this| this.border_color(p.destructive))
            // The text engine already dims disabled text, so only the frame
            // fades here; dimming the whole field would fade the text twice.
            .when(self.disabled, |this| {
                this.bg(p.card.opacity(0.5))
                    .border_color(p.input.opacity(0.5))
            });
        if let Some(label) = self.accessibility_label {
            input = input.aria_label(label);
        }
        let mut wrapper = div()
            .relative()
            .w_full()
            .child(input)
            .when(focused, |this| {
                this.child(focus_ring(RADIUS_LG, px(0.), cx))
            });
        wrapper.style().refine(&self.style);
        wrapper
    }
}
