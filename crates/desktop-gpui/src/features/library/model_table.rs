//! `model-table.tsx`: the model list as a grid. Only the rows in view are drawn, and
//! past 200 rows the table also scrolls on its own.

use std::{rc::Rc, sync::Arc};

use gpui_kit::base::ScrollBounce;
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, Context, Div, FontWeight, KeyDownEvent, Role, ScrollStrategy, SharedString, Window,
    div, px, uniform_list,
};
use presentation::ipc::library_dto::LibrarySnapshotDto;

use super::{
    LibraryPage,
    model_list::{destination, formatted_modified, key, size, source_label},
};
use crate::shared::{
    i18n::{t, tf},
    theme::{MONO_FONT, PaletteExt as _, RADIUS_LG},
    ui::*,
};

const ROW_HEIGHT: f32 = 40.;
const VIRTUALIZE_AFTER: usize = 200;

fn fixed(width: f32) -> Div {
    div().w(px(width)).flex_shrink_0()
}

/// A `minmax(min, grow fr)` column.
fn flexible(grow: f32, min: f32) -> Div {
    let mut cell = div().min_w(px(min));
    let style = cell.style();
    style.flex_grow = Some(grow);
    style.flex_shrink = Some(1.);
    style.flex_basis = Some(px(0.).into());
    cell
}

/// Select, name, category, sub-folder, size, modified and source.
fn cells() -> [Div; 7] {
    [
        fixed(36.),
        flexible(3., 192.),
        fixed(168.),
        flexible(1.5, 80.),
        fixed(88.),
        fixed(168.),
        fixed(128.),
    ]
}

impl LibraryPage {
    pub(super) fn model_table(
        &mut self,
        snapshot: &Arc<LibrarySnapshotDto>,
        shown: Rc<[usize]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *cx.palette();
        let count = shown.len();
        let keys: Vec<String> = shown
            .iter()
            .map(|&i| key(&snapshot.models[i].location))
            .collect();
        let all = keys.iter().all(|key| self.selected.contains(key));
        // The keyboard is on the active row, or on the first one without it.
        let current = keys
            .iter()
            .position(|key| Some(key) == self.active_key.as_ref())
            .unwrap_or(0);
        let ringed = (self.list_focus.is_focused(window) && window.last_input_was_keyboard())
            .then_some(current);

        let weak = cx.weak_entity();
        let [check, name, category, subfolder, bytes, modified, source] = cells();
        let header = div()
            .flex()
            .items_center()
            .gap_2()
            .px_2()
            .py_3()
            .rounded_t(px(9.))
            .border_b_1()
            .border_color(p.ink.opacity(0.15))
            .bg(p.secondary)
            .text_sm()
            .line_height(px(20.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.secondary_foreground)
            .child(
                check.child(
                    Checkbox::new("library-select-all")
                        .accessibility_label(t(cx, "common.selectAll"))
                        .checked(all)
                        .on_change(move |_, _, _, cx| {
                            weak.update(cx, |page, cx| {
                                page.selected = if all {
                                    Default::default()
                                } else {
                                    keys.iter().cloned().collect()
                                };
                                cx.notify();
                            })
                            .ok();
                        }),
                ),
            )
            .child(name.child(t(cx, "common.name")))
            .child(category.child(t(cx, "common.category")))
            .child(subfolder.child(t(cx, "library.table.subfolder")))
            .child(bytes.child(t(cx, "common.size")))
            .child(modified.child(t(cx, "library.modified")))
            .child(source.child(t(cx, "common.source")));

        let body = if count > VIRTUALIZE_AFTER {
            let height = px(ROW_HEIGHT * count as f32).min(window.viewport_size().height * 0.6);
            let (snapshot, shown) = (snapshot.clone(), shown.clone());
            let list = uniform_list(
                "library-models",
                count,
                cx.processor(move |page, range: std::ops::Range<usize>, _, cx| {
                    range
                        .map(|position| {
                            let model = shown[position];
                            page.model_row(&snapshot, model, ringed == Some(position), cx)
                        })
                        .collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .w_full()
            .h(height);
            // Claims the wheel ahead of the scrolling page.
            ScrollBounce::new("library-models-wheel", &self.scroll, list).into_any_element()
        } else {
            let (snapshot, shown) = (snapshot.clone(), shown.clone());
            let row = cx.processor(move |page, position: usize, _, cx| {
                page.model_row(&snapshot, shown[position], ringed == Some(position), cx)
            });
            visible_rows(0..count, px(ROW_HEIGHT), None, row).into_any_element()
        };

        let snapshot = snapshot.clone();
        div()
            .id("library-table")
            .track_focus(&self.list_focus)
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(p.border)
            .bg(p.card)
            .on_key_down(cx.listener(move |page, event: &KeyDownEvent, window, cx| {
                if !page.list_focus.is_focused(window) {
                    return;
                }
                let pressed = event.keystroke.key.as_str();
                let location = |position: usize| &snapshot.models[shown[position]].location;
                if let Some(next) = destination(pressed, current, count) {
                    page.scroll.scroll_to_item(next, ScrollStrategy::Nearest);
                    page.activate(location(next), cx);
                } else if pressed == "space" && current < count {
                    let id = key(location(current));
                    if !page.selected.remove(&id) {
                        page.selected.insert(id);
                    }
                    cx.notify();
                } else if pressed == "delete" {
                    page.ask_delete(window, cx);
                } else {
                    return;
                }
                cx.stop_propagation();
            }))
            .child(header)
            .child(body)
            .into_any_element()
    }

    fn model_row(
        &self,
        snapshot: &LibrarySnapshotDto,
        index: usize,
        ringed: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *cx.palette();
        let model = &snapshot.models[index];
        let id = key(&model.location);
        let active = self.active_key.as_ref() == Some(&id);
        let checked = self.selected.contains(&id);
        let name: SharedString = model.name.clone().into();
        let [check, title, category, subfolder, bytes, modified, source] = cells();

        let weak = cx.weak_entity();
        let toggled = id.clone();
        let checkbox = div()
            .id(SharedString::from(format!("check-{id}")))
            .on_click(|_, _, cx| cx.stop_propagation())
            .child(
                Checkbox::new(SharedString::from(format!("select-{id}")))
                    .accessibility_label(tf(
                        cx,
                        "library.table.select",
                        &[("name", (&name).into())],
                    ))
                    .checked(checked)
                    .on_change(move |on, _, _, cx| {
                        weak.update(cx, |page, cx| {
                            if on {
                                page.selected.insert(toggled.clone());
                            } else {
                                page.selected.remove(&toggled);
                            }
                            cx.notify();
                        })
                        .ok();
                    }),
            );
        let title = title
            .flex()
            .items_center()
            .gap_1p5()
            .child(
                div()
                    .id(SharedString::from(format!("name-{id}")))
                    .min_w_0()
                    .truncate()
                    .font_weight(FontWeight::MEDIUM)
                    .tooltip(tooltip(name.clone()))
                    .child(name.clone()),
            )
            .when(model.sidecars.preview, |this| {
                this.child(
                    div()
                        .id(SharedString::from(format!("preview-{id}")))
                        .role(Role::Image)
                        .aria_label(t(cx, "library.table.preview"))
                        .flex_shrink_0()
                        .text_color(p.muted_foreground)
                        .child(sized_icon(Lucide::Image, px(14.))),
                )
            });
        let small = |cell: Div| cell.text_xs().line_height(px(16.)).truncate();
        let location = model.location.clone();

        div()
            .id(SharedString::from(format!("model-{id}")))
            .relative()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .px_2()
            .h(px(ROW_HEIGHT))
            .w_full()
            .border_b_1()
            .border_color(p.border)
            .text_sm()
            .line_height(px(20.))
            .map(|row| {
                if active {
                    row.bg(p.muted)
                } else if checked {
                    row.bg(p.muted.opacity(0.6))
                } else {
                    row.hover(move |style| style.bg(p.muted.opacity(0.5)))
                }
            })
            .on_click(cx.listener(move |page, _, window, cx| {
                window.focus(&page.list_focus, cx);
                page.activate(&location, cx);
            }))
            .child(check.child(checkbox))
            .child(title)
            .child(
                category.flex().child(
                    Badge::new(model.category.clone())
                        .variant(BadgeVariant::Outline)
                        .max_w_full()
                        .overflow_hidden()
                        .text_ellipsis(),
                ),
            )
            .child(
                small(subfolder)
                    .font_family(MONO_FONT)
                    .text_color(p.muted_foreground)
                    .child(if model.subfolder.is_empty() {
                        "-".to_string()
                    } else {
                        model.subfolder.clone()
                    }),
            )
            .child(small(bytes).child(size(model.size)))
            .child(
                small(modified)
                    .text_color(p.muted_foreground)
                    .child(formatted_modified(cx, model.modified_ms)),
            )
            .child(small(source).child(source_label(cx, model)))
            .when(active, |row| {
                row.child(div().absolute().inset_0().border_1().border_color(p.input))
            })
            .when(ringed, |row| {
                row.child(div().absolute().inset_0().border_2().border_color(p.ring))
            })
            .into_any_element()
    }
}
