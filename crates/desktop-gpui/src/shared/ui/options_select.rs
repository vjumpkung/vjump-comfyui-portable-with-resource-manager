//! `options-select.tsx` and the trigger and list of `select.tsx`.

use std::{rc::Rc, sync::Arc};

use gpui_kit::base::{Button as BaseButton, Popover};
use gpui_kit::prelude::*;
use gpui_kit::{
    App, ElementId, Entity, FocusHandle, KeyBinding, Pixels, ScrollHandle, SharedString,
    StyleRefinement, Window, actions, div, px,
};

use super::{Lucide, icon};
use crate::shared::theme::{
    PaletteExt as _, RADIUS_LG, RADIUS_MD, RADIUS_XL, focus_ring, overlay_shadow,
};

actions!(vj_select, [Previous, Next, First, Last, Commit, OpenList]);

const TRIGGER_CONTEXT: &str = "VjSelectTrigger";
const LIST_CONTEXT: &str = "VjSelectList";

pub(super) fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("up", OpenList, Some(TRIGGER_CONTEXT)),
        KeyBinding::new("down", OpenList, Some(TRIGGER_CONTEXT)),
        KeyBinding::new("up", Previous, Some(LIST_CONTEXT)),
        KeyBinding::new("down", Next, Some(LIST_CONTEXT)),
        KeyBinding::new("home", First, Some(LIST_CONTEXT)),
        KeyBinding::new("end", Last, Some(LIST_CONTEXT)),
        KeyBinding::new("enter", Commit, Some(LIST_CONTEXT)),
        KeyBinding::new("space", Commit, Some(LIST_CONTEXT)),
    ]);
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SelectOption {
    pub value: SharedString,
    pub label: SharedString,
}

impl SelectOption {
    pub fn new(value: impl Into<SharedString>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SelectSize {
    /// 40px tall.
    #[default]
    Default,
    /// 32px.
    Sm,
}

type ChangeHandler = Rc<dyn Fn(&SharedString, &mut Window, &mut App)>;

struct SelectState {
    open: bool,
    highlighted: usize,
    width: Pixels,
    list: FocusHandle,
    scroll: ScrollHandle,
}

/// A controlled dropdown. An empty `value` shows the placeholder.
///
/// ```ignore
/// OptionsSelect::new("language")
///     .options([SelectOption::new("en", "English"), SelectOption::new("th", "ไทย")])
///     .value("en")
///     .on_change(|value, window, cx| {})
/// ```
#[derive(IntoElement)]
pub struct OptionsSelect {
    id: ElementId,
    value: SharedString,
    options: Vec<SelectOption>,
    placeholder: SharedString,
    disabled: bool,
    size: SelectSize,
    accessibility_label: Option<SharedString>,
    on_change: Option<ChangeHandler>,
    style: StyleRefinement,
}

impl OptionsSelect {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            value: SharedString::default(),
            options: Vec::new(),
            placeholder: SharedString::default(),
            disabled: false,
            size: SelectSize::default(),
            accessibility_label: None,
            on_change: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn options(mut self, options: impl IntoIterator<Item = SelectOption>) -> Self {
        self.options = options.into_iter().collect();
        self
    }

    pub fn value(mut self, value: impl Into<SharedString>) -> Self {
        self.value = value.into();
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn size(mut self, size: SelectSize) -> Self {
        self.size = size;
        self
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }

    pub fn on_change(
        mut self,
        handler: impl Fn(&SharedString, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_change = Some(Rc::new(handler));
        self
    }
}

/// Sizes the trigger's container; the trigger fills it.
impl Styled for OptionsSelect {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

fn set_open(state: &Entity<SelectState>, open: bool, selected: usize, cx: &mut App) {
    state.update(cx, |state, cx| {
        if state.open != open {
            state.open = open;
            if open {
                state.highlighted = selected;
                state.scroll.scroll_to_item(selected);
            }
            cx.notify();
        }
    });
}

fn highlight(state: &Entity<SelectState>, index: usize, cx: &mut App) {
    state.update(cx, |state, cx| {
        state.highlighted = index;
        state.scroll.scroll_to_item(index);
        cx.notify();
    });
}

fn commit(
    state: &Entity<SelectState>,
    value: &SharedString,
    on_change: Option<&ChangeHandler>,
    window: &mut Window,
    cx: &mut App,
) {
    set_open(state, false, 0, cx);
    if let Some(on_change) = on_change {
        on_change(value, window, cx);
    }
}

impl RenderOnce for OptionsSelect {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let state = window.use_keyed_state(
            ElementId::NamedChild(Arc::new(self.id.clone()), "state".into()),
            cx,
            |_, cx| SelectState {
                open: false,
                highlighted: 0,
                width: px(0.),
                list: cx.focus_handle(),
                scroll: ScrollHandle::new(),
            },
        );
        let trigger_focus = window
            .use_keyed_state(
                ElementId::NamedChild(Arc::new(self.id.clone()), "focus".into()),
                cx,
                |_, cx| cx.focus_handle(),
            )
            .read(cx)
            .clone();
        let (open, width, list_focus) = {
            let state = state.read(cx);
            (
                state.open && !self.disabled,
                state.width,
                state.list.clone(),
            )
        };
        let selected = self
            .options
            .iter()
            .position(|option| option.value == self.value);
        let text = selected.map(|index| self.options[index].label.clone());
        let selected = selected.unwrap_or(0);
        let focused = !self.disabled && trigger_focus.is_focused(window);
        let ringed = focused && window.last_input_was_keyboard();
        let (height, padding) = match self.size {
            SelectSize::Default => (px(40.), px(12.)),
            SelectSize::Sm => (px(32.), px(10.)),
        };

        let mut trigger = BaseButton::new(ElementId::NamedChild(
            Arc::new(self.id.clone()),
            "trigger".into(),
        ))
        .track_focus(&trigger_focus)
        .disabled(self.disabled)
        .relative()
        .justify_between()
        .gap_1p5()
        .w_full()
        .h(height)
        .px(padding)
        .rounded(RADIUS_LG)
        .border_1()
        .border_color(if focused || open { p.ring } else { p.input })
        .bg(p.card)
        .text_sm()
        .text_color(p.foreground)
        .whitespace_nowrap()
        .styles(|styles| styles.disabled(|style| style.opacity(0.5)))
        .hover(move |style| style.bg(p.muted))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .line_height(px(20.))
                .when(text.is_none(), |this| this.text_color(p.muted_foreground))
                .child(text.unwrap_or_else(|| self.placeholder.clone())),
        )
        .child(icon(Lucide::ChevronDown).text_color(p.muted_foreground))
        .when(ringed, |this| this.child(focus_ring(RADIUS_LG, px(1.), cx)));
        if let Some(label) = self.accessibility_label {
            trigger = trigger.accessibility_label(label);
        }

        let options = Rc::new(self.options);
        let on_change = self.on_change;
        let content_state = state.clone();
        let popover = Popover::new(ElementId::NamedChild(
            Arc::new(self.id.clone()),
            "popover".into(),
        ))
        .open(open)
        .offset(px(4.))
        .track_focus(&list_focus)
        .on_open_change({
            let state = state.clone();
            move |open, _, cx| set_open(&state, *open, selected, cx)
        })
        .trigger(trigger)
        .content(move |_, _, cx| {
            let (highlighted, scroll, list_focus) = {
                let state = content_state.read(cx);
                (state.highlighted, state.scroll.clone(), state.list.clone())
            };
            let count = options.len();
            let move_to = |index: usize| {
                let state = content_state.clone();
                move |cx: &mut App| highlight(&state, index, cx)
            };
            let previous = move_to(highlighted.saturating_sub(1));
            let next = move_to((highlighted + 1).min(count.saturating_sub(1)));
            let first = move_to(0);
            let last = move_to(count.saturating_sub(1));
            div()
                .id("list")
                .key_context(LIST_CONTEXT)
                .track_focus(&list_focus)
                .on_action(move |_: &Previous, _, cx| previous(cx))
                .on_action(move |_: &Next, _, cx| next(cx))
                .on_action(move |_: &First, _, cx| first(cx))
                .on_action(move |_: &Last, _, cx| last(cx))
                .on_action({
                    let options = options.clone();
                    let state = content_state.clone();
                    let on_change = on_change.clone();
                    move |_: &Commit, window, cx| {
                        if let Some(option) = options.get(highlighted) {
                            commit(&state, &option.value, on_change.as_ref(), window, cx);
                        }
                    }
                })
                .flex()
                .flex_col()
                .min_w(width)
                .max_h(px(320.))
                .overflow_y_scroll()
                .track_scroll(&scroll)
                .p_1()
                .rounded(RADIUS_XL)
                .border_1()
                .border_color(p.border)
                .bg(p.popover)
                .text_color(p.popover_foreground)
                .shadow(overlay_shadow())
                .children(options.iter().enumerate().map(|(index, option)| {
                    let value = option.value.clone();
                    let state = content_state.clone();
                    let hover_state = content_state.clone();
                    let on_change = on_change.clone();
                    div()
                        .id(("option", index))
                        .relative()
                        .flex_shrink_0()
                        .py_2()
                        .pl_3()
                        .pr_8()
                        .rounded(RADIUS_MD)
                        .text_sm()
                        .line_height(px(20.))
                        .when(index == highlighted, |this| this.bg(p.muted))
                        .on_mouse_move(move |_, _, cx| {
                            if hover_state.read(cx).highlighted != index {
                                hover_state.update(cx, |state, cx| {
                                    state.highlighted = index;
                                    cx.notify();
                                });
                            }
                        })
                        .on_click(move |_, window, cx| {
                            commit(&state, &value, on_change.as_ref(), window, cx);
                        })
                        .child(option.label.clone())
                        .when(index == selected, |this| {
                            this.child(
                                div()
                                    .absolute()
                                    .right(px(8.))
                                    .top(px(10.))
                                    .child(icon(Lucide::Check)),
                            )
                        })
                }))
        });

        let width_state = state.clone();
        let open_state = state.clone();
        let mut root = div()
            .key_context(TRIGGER_CONTEXT)
            .on_action(move |_: &OpenList, _, cx| set_open(&open_state, true, selected, cx))
            .w_full()
            // The list is as wide as the trigger.
            .on_children_prepainted(move |bounds, window, cx| {
                let Some(width) = bounds.first().map(|bounds| bounds.size.width) else {
                    return;
                };
                if width_state.read(cx).width != width {
                    width_state.update(cx, |state, _| state.width = width);
                    window.refresh();
                }
            })
            .child(popover);
        root.style().refine(&self.style);
        root
    }
}
