//! The `field.tsx` pieces and list rows the setup views share, with their exact spacing.

use super::*;

pub(super) fn column() -> Div {
    div().flex().flex_col().w_full().min_w_0()
}

/// A column that is content of a card or page: 12px between children.
pub(super) fn stack() -> Div {
    column().gap_3()
}

/// `FieldGroup`: fields 28px apart.
pub(super) fn field_group() -> Div {
    column().gap(px(28.))
}

/// `Field`: label, control and description 12px apart.
pub(super) fn field() -> Div {
    column().gap_3()
}

/// `FieldLabel`: 14px medium.
pub(super) fn field_label(text: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .line_height(px(19.25))
        .font_weight(FontWeight::MEDIUM)
        .child(text.into())
}

/// `FieldLegend` over its description, which sits 6px under it.
pub(super) fn legend_block(
    legend: SharedString,
    description_text: Option<SharedString>,
    cx: &App,
) -> Div {
    column()
        .gap(px(6.))
        .child(
            div()
                .text_base()
                .line_height(px(24.))
                .font_weight(FontWeight::MEDIUM)
                .child(legend),
        )
        .children(description_text.map(|text| description(text, cx)))
}

/// `FieldDescription`: muted 14px at a 21px line.
pub(super) fn description(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_sm()
        .line_height(px(21.))
        .text_color(cx.palette().muted_foreground)
        .child(text.into())
}

/// A `type-label` term over its value.
pub(super) fn term(label: SharedString, value: Div, cx: &App) -> Div {
    column()
        .child(
            div()
                .type_label()
                .text_color(cx.palette().muted_foreground)
                .child(label),
        )
        .child(value)
}

/// `grid grid-cols-2 gap-3 text-sm`.
pub(super) fn term_grid(terms: Vec<Div>) -> Div {
    div().grid().grid_cols(2).gap_3().w_full().children(terms)
}

pub(super) fn value_text(text: impl Into<SharedString>) -> Div {
    div().min_w_0().child(text.into())
}

pub(super) fn mono_text(text: impl Into<SharedString>) -> Div {
    value_text(text).font_family(MONO_FONT)
}

/// A horizontal `Field`: a checkbox and its clickable label, 12px apart.
pub(super) fn check_row(
    id: impl Into<SharedString>,
    label: SharedString,
    checked: bool,
    disabled: bool,
    on_change: impl Fn(bool, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let id = id.into();
    let click = on_change.clone();
    div()
        .flex()
        .items_center()
        .gap_3()
        .w_full()
        .child(
            Checkbox::new(id.clone())
                .checked(checked)
                .disabled(disabled)
                .accessibility_label(without_breaks(&label))
                .on_change(move |yes, _, window, cx| on_change(yes, window, cx)),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id}-label")))
                .flex_1()
                .min_w_0()
                .text_sm()
                .line_height(px(19.25))
                .font_weight(FontWeight::MEDIUM)
                .when(disabled, |this| this.opacity(0.5))
                .when(!disabled, |this| {
                    this.on_click(move |_, window, cx| click(!checked, window, cx))
                })
                .child(label),
        )
}

pub(super) fn notice(id: &'static str, error: &IpcError, cx: &App) -> ErrorNotice {
    ErrorNotice::new(id, error_message(cx, error))
}

/// A paragraph the web marks `role="status"`.
pub(super) fn status_line(id: &'static str, text: SharedString) -> AnyElement {
    div()
        .id(id)
        .role(Role::Status)
        .aria_label(without_breaks(&text))
        .test_support()
        .child(text)
        .into_any_element()
}

pub(super) fn action(id: &'static str, label: SharedString, callback: Callback) -> Button {
    Button::new(id)
        .label(label)
        .outline()
        .on_click(move |_, window, cx| callback(window, cx))
}
