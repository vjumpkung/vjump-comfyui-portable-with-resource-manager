//! `toggle.tsx` and `toggle-group.tsx`: pills that stay pressed.

use std::{rc::Rc, sync::Arc};

use gpui_kit::base::{Toggle as BaseToggle, ToggleGroup as BaseToggleGroup};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ElementId, FontWeight, SharedString, StyleRefinement, Window, px, transparent_black,
};

use super::{Lucide, icon};
use crate::shared::theme::{PaletteExt as _, RADIUS_FULL, focus_ring};

type ToggleHandler = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type GroupHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToggleVariant {
    #[default]
    Default,
    Outline,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ToggleSize {
    /// 40px tall.
    #[default]
    Default,
    /// 32px.
    Sm,
    /// 44px.
    Lg,
}

/// ```ignore
/// Toggle::new("wrap").label(text).pressed(on).on_change(|on, window, cx| {})
/// ```
#[derive(IntoElement)]
pub struct Toggle {
    id: ElementId,
    variant: ToggleVariant,
    size: ToggleSize,
    label: Option<SharedString>,
    icon: Option<Lucide>,
    pressed: bool,
    disabled: bool,
    on_change: Option<ToggleHandler>,
}

impl Toggle {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            variant: ToggleVariant::default(),
            size: ToggleSize::default(),
            label: None,
            icon: None,
            pressed: false,
            disabled: false,
            on_change: None,
        }
    }

    pub fn variant(mut self, variant: ToggleVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: ToggleSize) -> Self {
        self.size = size;
        self
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn pressed(mut self, pressed: bool) -> Self {
        self.pressed = pressed;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, handler: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Toggle {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let focus = window
            .use_keyed_state(
                ElementId::NamedChild(Arc::new(self.id.clone()), "focus".into()),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();
        let focus_visible =
            !self.disabled && focus.is_focused(window) && window.last_input_was_keyboard();
        let (height, padding) = match self.size {
            ToggleSize::Default => (px(40.), px(16.)),
            ToggleSize::Sm => (px(32.), px(12.)),
            ToggleSize::Lg => (px(44.), px(20.)),
        };
        let outline = self.variant == ToggleVariant::Outline;
        let pressed = self.pressed;
        let mut toggle = BaseToggle::new(self.id)
            .track_focus(&focus)
            .pressed(pressed)
            .disabled(self.disabled)
            .relative()
            .flex_shrink_0()
            .gap_1()
            .h(height)
            .min_w(height)
            .px(padding)
            .rounded(RADIUS_FULL)
            .border_1()
            .border_color(if outline {
                p.input
            } else {
                transparent_black()
            })
            .when(outline, |this| this.bg(p.card))
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .whitespace_nowrap()
            .when(self.disabled, |this| this.opacity(0.5));
        toggle = if pressed {
            toggle
                .border_color(p.fill_edge)
                .bg(p.primary)
                .text_color(p.primary_foreground)
        } else {
            toggle
        };
        if !self.disabled {
            toggle = toggle.hover(move |style| match pressed {
                true => style.bg(p.primary.opacity(0.85)),
                false => style.bg(p.muted).text_color(p.foreground),
            });
        }
        if let Some(on_change) = self.on_change {
            toggle = toggle.on_change(move |pressed, _, window, cx| on_change(pressed, window, cx));
        }
        toggle
            .when_some(self.icon, |this, name| this.child(icon(name)))
            .children(self.label)
            .when(focus_visible, |this| {
                this.child(focus_ring(RADIUS_FULL, px(1.), cx))
            })
    }
}

/// A row of toggles of which exactly the one matching `value` is pressed.
///
/// ```ignore
/// ToggleGroup::new("area")
///     .variant(ToggleVariant::Outline)
///     .item("input", t(cx, "gallery.area.input"))
///     .item("output", t(cx, "gallery.area.output"))
///     .value(area)
///     .on_change(|value, window, cx| {})
/// ```
#[derive(IntoElement)]
pub struct ToggleGroup {
    id: ElementId,
    variant: ToggleVariant,
    size: ToggleSize,
    value: SharedString,
    items: Vec<(SharedString, SharedString, bool)>,
    disabled: bool,
    on_change: Option<GroupHandler>,
    style: StyleRefinement,
}

impl ToggleGroup {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            variant: ToggleVariant::default(),
            size: ToggleSize::default(),
            value: SharedString::default(),
            items: Vec::new(),
            disabled: false,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn variant(mut self, variant: ToggleVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn size(mut self, size: ToggleSize) -> Self {
        self.size = size;
        self
    }

    /// The pressed item's value.
    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }

    pub fn item(self, value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        self.item_disabled(value, label, false)
    }

    pub fn item_disabled(
        mut self,
        value: impl Into<SharedString>,
        label: impl Into<SharedString>,
        disabled: bool,
    ) -> Self {
        self.items.push((value.into(), label.into(), disabled));
        self
    }

    /// Disables every item.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// Receives the value of a newly pressed item. Pressing the pressed item
    /// again changes nothing.
    pub fn on_change(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

impl Styled for ToggleGroup {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for ToggleGroup {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let group_id = self.id.clone();
        let mut group = BaseToggleGroup::new(self.id)
            .flex()
            .flex_row()
            .items_center()
            .gap_2();
        group.style().refine(&self.style);
        group.children(self.items.into_iter().map(|(value, label, disabled)| {
            let on_change = self.on_change.clone();
            Toggle::new(ElementId::NamedChild(
                Arc::new(group_id.clone()),
                value.clone(),
            ))
            .variant(self.variant)
            .size(self.size)
            .label(label)
            .pressed(value == self.value)
            .disabled(self.disabled || disabled)
            .on_change(move |pressed, window, cx| {
                if pressed && let Some(on_change) = &on_change {
                    on_change(&value, window, cx);
                }
            })
        }))
    }
}
