//! `button.tsx`: pills with six variants and eight sizes.

use std::{rc::Rc, sync::Arc};

use gpui_kit::base::Button as BaseButton;
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, ElementId, FontWeight, Pixels, SharedString, StyleRefinement,
    Window, px,
};

use super::{Lucide, sized_icon, spinner, tooltip::tooltip};
use crate::shared::theme::{PaletteExt as _, RADIUS_FULL, focus_ring};

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonVariant {
    #[default]
    Default,
    Outline,
    Secondary,
    Ghost,
    Destructive,
    Link,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSize {
    /// 40px tall.
    #[default]
    Default,
    /// 24px.
    Xs,
    /// 32px.
    Sm,
    /// 44px.
    Lg,
    /// 40px square.
    Icon,
    /// 24px square.
    IconXs,
    /// 32px square.
    IconSm,
    /// 44px square.
    IconLg,
}

struct Metrics {
    height: Pixels,
    gap: Pixels,
    /// Horizontal padding; `None` makes the button square.
    padding: Option<Pixels>,
    /// Padding on the side that has an icon.
    icon_padding: Option<Pixels>,
    icon: Pixels,
}

impl ButtonSize {
    fn metrics(self) -> Metrics {
        let text = |height, gap, padding, icon_padding, icon| Metrics {
            height: px(height),
            gap: px(gap),
            padding: Some(px(padding)),
            icon_padding: Some(px(icon_padding)),
            icon: px(icon),
        };
        let square = |height, icon| Metrics {
            height: px(height),
            gap: px(0.),
            padding: None,
            icon_padding: None,
            icon: px(icon),
        };
        match self {
            Self::Default => text(40., 6., 16., 12., 16.),
            Self::Xs => text(24., 4., 10., 10., 12.),
            Self::Sm => text(32., 4., 12., 10., 16.),
            Self::Lg => text(44., 6., 20., 20., 16.),
            Self::Icon => square(40., 16.),
            Self::IconXs => square(24., 12.),
            Self::IconSm => square(32., 16.),
            Self::IconLg => square(44., 16.),
        }
    }
}

/// A pill button.
///
/// ```ignore
/// Button::new("save").label(t(cx, "common.done")).on_click(|_, window, cx| {})
/// ```
#[derive(IntoElement)]
pub struct Button {
    id: ElementId,
    variant: ButtonVariant,
    size: ButtonSize,
    label: Option<SharedString>,
    icon: Option<Lucide>,
    icon_end: Option<Lucide>,
    loading: bool,
    disabled: bool,
    tooltip: Option<SharedString>,
    accessibility_label: Option<SharedString>,
    on_click: Option<ClickHandler>,
    style: StyleRefinement,
    children: Vec<AnyElement>,
}

impl Button {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            variant: ButtonVariant::default(),
            size: ButtonSize::default(),
            label: None,
            icon: None,
            icon_end: None,
            loading: false,
            disabled: false,
            tooltip: None,
            accessibility_label: None,
            on_click: None,
            style: StyleRefinement::default(),
            children: Vec::new(),
        }
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn outline(self) -> Self {
        self.variant(ButtonVariant::Outline)
    }

    pub fn secondary(self) -> Self {
        self.variant(ButtonVariant::Secondary)
    }

    pub fn ghost(self) -> Self {
        self.variant(ButtonVariant::Ghost)
    }

    pub fn destructive(self) -> Self {
        self.variant(ButtonVariant::Destructive)
    }

    pub fn link(self) -> Self {
        self.variant(ButtonVariant::Link)
    }

    pub fn size(mut self, size: ButtonSize) -> Self {
        self.size = size;
        self
    }

    pub fn xs(self) -> Self {
        self.size(ButtonSize::Xs)
    }

    pub fn sm(self) -> Self {
        self.size(ButtonSize::Sm)
    }

    pub fn lg(self) -> Self {
        self.size(ButtonSize::Lg)
    }

    pub fn label(mut self, label: impl Into<SharedString>) -> Self {
        self.label = Some(label.into());
        self
    }

    /// An icon before the label.
    pub fn icon(mut self, icon: Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    /// An icon after the label.
    pub fn icon_end(mut self, icon: Lucide) -> Self {
        self.icon_end = Some(icon);
        self
    }

    /// Shows a spinner in place of the leading icon. It does not disable the button.
    pub fn loading(mut self, loading: bool) -> Self {
        self.loading = loading;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn tooltip(mut self, text: impl Into<SharedString>) -> Self {
        self.tooltip = Some(text.into());
        self
    }

    /// The accessible name, when it differs from the text label or tooltip.
    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }
}

impl Styled for Button {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl ParentElement for Button {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Button {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let metrics = self.size.metrics();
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
        let square = metrics.padding.is_none();
        let leading = self.loading || self.icon.is_some();

        let mut button = BaseButton::new(self.id)
            .track_focus(&focus)
            .disabled(self.disabled)
            .relative()
            .flex_shrink_0()
            .h(metrics.height)
            .gap(metrics.gap)
            .rounded(RADIUS_FULL)
            .border_1()
            .border_color(gpui_kit::transparent_black())
            .whitespace_nowrap()
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .styles(|styles| styles.disabled(|style| style.opacity(0.5)))
            .active(|style| style.top(px(1.)));

        button = match (metrics.padding, metrics.icon_padding) {
            (Some(padding), Some(icon_padding)) => button
                .pl(if leading { icon_padding } else { padding })
                .pr(if self.icon_end.is_some() {
                    icon_padding
                } else {
                    padding
                }),
            _ => button.w(metrics.height),
        };
        if self.size == ButtonSize::Xs {
            button = button.text_xs();
        }

        button = match self.variant {
            ButtonVariant::Default => button
                .border_color(p.fill_edge)
                .bg(p.primary)
                .text_color(p.primary_foreground)
                .hover(move |style| style.bg(p.primary.opacity(0.85))),
            ButtonVariant::Outline => button
                .border_color(p.input)
                .bg(p.card)
                .text_color(p.foreground)
                .hover(move |style| style.bg(p.muted)),
            ButtonVariant::Secondary => button
                .border_color(p.fill_edge)
                .bg(p.secondary)
                .text_color(p.secondary_foreground)
                .hover(move |style| style.bg(p.secondary.opacity(0.85))),
            ButtonVariant::Ghost => {
                button
                    .text_color(p.muted_foreground)
                    .hover(move |style| match square {
                        true => style.bg(p.primary).text_color(p.primary_foreground),
                        false => style.bg(p.muted).text_color(p.foreground),
                    })
            }
            ButtonVariant::Destructive => button
                .bg(p.destructive)
                .text_color(p.destructive_foreground)
                .hover(move |style| style.bg(p.destructive_hover)),
            ButtonVariant::Link => button
                .text_color(p.foreground)
                .underline()
                .text_decoration_color(p.pink_ink)
                .text_decoration_1()
                .hover(|style| style.text_decoration_2()),
        };

        if let Some(label) = self
            .accessibility_label
            .or_else(|| self.label.clone())
            .or_else(|| self.tooltip.clone())
        {
            button = button.accessibility_label(label);
        }
        if let Some(on_click) = self.on_click {
            button = button.on_click(move |event, window, cx| on_click(event, window, cx));
        }
        if let Some(text) = self.tooltip {
            button = button
                .tooltip(tooltip(text))
                .tooltip_show_delay(Default::default());
        }

        let icon_size = metrics.icon;
        button
            .map(|button| match (self.loading, self.icon) {
                (true, _) => button.child(spinner().with_size(icon_size)),
                (false, Some(icon)) => button.child(sized_icon(icon, icon_size)),
                (false, None) => button,
            })
            .children(self.label)
            .children(self.children)
            .when_some(self.icon_end, |button, icon| {
                button.child(sized_icon(icon, icon_size))
            })
            .map(|mut button| {
                button.style().refine(&self.style);
                button
            })
            .when(focus_visible, |button| {
                button.child(focus_ring(RADIUS_FULL, px(1.), cx))
            })
    }
}
