//! `installed-table.tsx`: the installed nodes as a grid. Past 200 rows only the visible
//! window is rendered. Rows are keyed by node ID, so selection survives scrolling and
//! filtering. The other actions live beside the table.

use std::{collections::HashSet, rc::Rc};

use gpui_kit::base::ScrollBounce;
use gpui_kit::{
    AnyElement, App, Context, Div, ElementId, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    Role, ScrollHandle, ScrollStrategy, SharedString, UniformListScrollHandle, WeakEntity, Window,
    component::scroll::ScrollableElement as _, div, prelude::*, px, uniform_list,
};
use presentation::ipc::node_dto::*;

use super::model::{VIRTUALIZE_AFTER, git_health, node_branch, node_version, source_label};
use super::{chips, page::CustomNodesPage};
use crate::shared::{
    i18n::{Language, language, t, tf},
    theme::{MONO_FONT, PaletteExt as _, RADIUS_LG},
    ui::{Badge, BadgeVariant, Checkbox},
};

const ROW_HEIGHT: f32 = 56.;
/// `min-w-[68rem]`, and `73rem` in Thai.
const MIN_WIDTH: f32 = 1088.;
const MIN_WIDTH_TH: f32 = 1168.;

#[derive(Clone, Copy)]
enum Track {
    Fixed(f32),
    /// `minmax(min, grow fr)`.
    Flex(f32, f32),
}

fn tracks(thai: bool) -> [Track; 9] {
    use Track::{Fixed, Flex};
    [
        Fixed(36.),
        Flex(3., 192.),
        Fixed(88.),
        Flex(1.2, 112.),
        Flex(1., 80.),
        Fixed(if thai { 120. } else { 112. }),
        Fixed(if thai { 184. } else { 140. }),
        Fixed(88.),
        Flex(1., if thai { 184. } else { 160. }),
    ]
}

fn cell(track: Track) -> Div {
    match track {
        Track::Fixed(width) => div().w(px(width)).flex_shrink_0(),
        Track::Flex(grow, min) => div()
            .flex_grow(grow)
            .flex_shrink_0()
            .flex_basis(px(0.))
            .min_w(px(min)),
    }
}

/// What the table keeps between frames.
pub(super) struct TableState {
    focus: FocusHandle,
    list: UniformListScrollHandle,
    horizontal: ScrollHandle,
}

impl TableState {
    pub fn new(cx: &mut App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            list: UniformListScrollHandle::new(),
            horizontal: ScrollHandle::new(),
        }
    }
}

/// The row a navigation key moves to.
fn moved(key: &str, index: usize, len: usize) -> Option<usize> {
    let last = len.checked_sub(1)?;
    Some(match key {
        "down" => (index + 1).min(last),
        "up" => index.saturating_sub(1),
        "pagedown" => (index + 10).min(last),
        "pageup" => index.saturating_sub(10),
        "home" => 0,
        "end" => last,
        _ => return None,
    })
}

#[derive(Clone)]
struct Rows {
    page: WeakEntity<CustomNodesPage>,
    nodes: Rc<[InstalledNodeDto]>,
    selected: Rc<HashSet<String>>,
    active: usize,
    focus: FocusHandle,
    thai: bool,
}

impl Rows {
    fn row(&self, index: usize, window: &Window, cx: &App) -> AnyElement {
        let p = *cx.palette();
        let node = &self.nodes[index];
        let tracks = tracks(self.thai);
        let active = index == self.active;
        let selected = self.selected.contains(&node.id);
        let source: SharedString =
            source_label(&node.source, &t(cx, "customNodes.manualSource")).into();
        let version: SharedString = node_version(node).into();
        let branch: SharedString = node_branch(node, &t(cx, "customNodes.detached")).into();
        let kind = t(
            cx,
            match node.source {
                NodeSourceDto::Registry { .. } => "customNodes.source.registry",
                NodeSourceDto::Git { .. } => "customNodes.source.git",
                NodeSourceDto::Manual => "customNodes.source.manual",
            },
        );
        let origin = t(
            cx,
            if node.origin == OriginDto::App {
                "customNodes.origin.app"
            } else {
                "customNodes.origin.observed"
            },
        );
        let check = Checkbox::new(SharedString::from(format!("select-{}", node.id)))
            .checked(selected)
            .accessibility_label(tf(
                cx,
                "customNodes.selectNode",
                &[("name", (&node.name).into())],
            ))
            .on_change({
                let (page, id) = (self.page.clone(), node.id.clone());
                move |checked, _, _, cx| {
                    let _ = page.update(cx, |page, cx| {
                        if checked {
                            page.selected.insert(id.clone());
                        } else {
                            page.selected.remove(&id);
                        }
                        cx.notify();
                    });
                }
            });
        let mono = || {
            div()
                .font_family(MONO_FONT)
                .text_xs()
                .line_height(px(16.))
                .truncate()
        };
        let ringed = active && self.focus.is_focused(window) && window.last_input_was_keyboard();

        div()
            .id(ElementId::from(SharedString::from(format!(
                "node-row-{}",
                node.id
            ))))
            .role(Role::Row)
            .aria_selected(selected)
            .relative()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .h(px(ROW_HEIGHT))
            .px_2()
            .border_b_1()
            .border_color(p.border)
            .when(active, |row| row.bg(p.muted))
            .when(!active && selected, |row| row.bg(p.muted.opacity(0.6)))
            .when(!active && !selected && index % 2 == 1, |row| {
                row.bg(p.muted.opacity(0.45))
            })
            .when(!active, |row| row.hover(move |style| style.bg(p.muted)))
            .on_click({
                let (page, id, focus) = (self.page.clone(), node.id.clone(), self.focus.clone());
                move |_, window, cx| {
                    window.focus(&focus, cx);
                    let _ = page.update(cx, |page, cx| {
                        page.active = Some(id.clone());
                        cx.notify();
                    });
                }
            })
            .child(
                cell(tracks[0])
                    // The checkbox selects without making its row the active one.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(check),
            )
            .child(
                cell(tracks[1])
                    .overflow_hidden()
                    .child(
                        div()
                            .truncate()
                            .font_weight(FontWeight::MEDIUM)
                            .child(node.name.clone()),
                    )
                    .child(mono().text_color(p.muted_foreground).child(source)),
            )
            .child(
                cell(tracks[2])
                    .flex()
                    .child(Badge::new(kind).variant(BadgeVariant::Outline)),
            )
            .child(
                cell(tracks[3])
                    .overflow_hidden()
                    .child(mono().child(version)),
            )
            .child(
                cell(tracks[4])
                    .overflow_hidden()
                    .child(mono().child(branch)),
            )
            .child(
                cell(tracks[5])
                    .flex()
                    .child(chips::enabled_chip(node.enabled, cx)),
            )
            .child(
                cell(tracks[6])
                    .flex()
                    .child(chips::dependency_chip(&node.dependencies, cx)),
            )
            .child(
                cell(tracks[7])
                    .text_xs()
                    .text_color(p.muted_foreground)
                    .child(origin),
            )
            .child(
                cell(tracks[8])
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_1()
                    .child(chips::health_chip(git_health(node), cx))
                    .when(node.conflict, |cell| cell.child(chips::conflict_chip(cx))),
            )
            .when(active, |row| {
                row.child(div().absolute().inset_0().border_1().border_color(p.input))
            })
            .when(ringed, |row| {
                // `focus-inset`: the outline sits inside, where the table does not clip it.
                row.child(div().absolute().inset_0().border_2().border_color(p.ring))
            })
            .into_any_element()
    }
}

impl CustomNodesPage {
    pub(super) fn installed_table(
        &self,
        nodes: Rc<[InstalledNodeDto]>,
        active: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *cx.palette();
        let thai = language(cx) == Language::Th;
        let tracks = tracks(thai);
        let ids: Rc<[String]> = nodes.iter().map(|n| n.id.clone()).collect();
        let all = !ids.is_empty() && ids.iter().all(|id| self.selected.contains(id));
        let rows = Rows {
            page: cx.weak_entity(),
            selected: Rc::new(self.selected.clone()),
            focus: self.table.focus.clone(),
            nodes,
            active,
            thai,
        };

        let select_all = Checkbox::new("select-nodes")
            .checked(all)
            .accessibility_label(t(cx, "customNodes.selectAll"))
            .on_change({
                let (page, ids) = (cx.weak_entity(), ids.clone());
                move |_, _, _, cx| {
                    let _ = page.update(cx, |page, cx| {
                        // All visible rows selected clears; anything else selects them.
                        page.selected = if ids.iter().all(|id| page.selected.contains(id)) {
                            HashSet::new()
                        } else {
                            ids.iter().cloned().collect()
                        };
                        cx.notify();
                    });
                }
            });
        let mut header = div()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            .px_2()
            .py_3()
            .border_b_1()
            .border_color(p.ink.opacity(0.15))
            .bg(p.secondary)
            .text_color(p.secondary_foreground)
            .font_weight(FontWeight::SEMIBOLD)
            .child(cell(tracks[0]).child(select_all));
        for (index, key) in [
            "customNodes.node",
            "common.source",
            "customNodes.versionCommit",
            "customNodes.branch",
            "customNodes.state",
            "customNodes.dependencies",
            "customNodes.origin",
            "customNodes.gitHealth",
        ]
        .into_iter()
        .enumerate()
        {
            header = header.child(cell(tracks[index + 1]).child(t(cx, key)));
        }

        let count = rows.nodes.len();
        let body = if count > VIRTUALIZE_AFTER {
            let height = (window.viewport_size().height * 0.6).min(px(count as f32 * ROW_HEIGHT));
            let rows = rows.clone();
            let list = uniform_list("installed-virtual", count, move |range, window, cx| {
                range.map(|i| rows.row(i, window, cx)).collect()
            })
            .track_scroll(&self.table.list)
            .h(height)
            .w_full();
            // Claims the wheel ahead of the scrolling page.
            ScrollBounce::new("installed-wheel", &self.table.list, list).into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .children((0..count).map(|i| rows.row(i, window, cx)))
                .into_any_element()
        };

        let frame = div()
            .id("installed-table")
            .role(Role::Grid)
            .aria_label(t(cx, "customNodes.installed"))
            .track_focus(&self.table.focus)
            .on_key_down(cx.listener(move |page, event: &KeyDownEvent, window, cx| {
                // Keys on a checkbox inside the table stay with that checkbox.
                if !page.table.focus.is_focused(window) || event.keystroke.modifiers.modified() {
                    return;
                }
                let key = event.keystroke.key.as_str();
                if key == "space" {
                    if let Some(id) = ids.get(active)
                        && !page.selected.remove(id)
                    {
                        page.selected.insert(id.clone());
                    }
                } else if let Some(to) = moved(key, active, ids.len()) {
                    page.active = ids.get(to).cloned();
                    page.table.list.scroll_to_item(to, ScrollStrategy::Nearest);
                } else {
                    return;
                }
                cx.stop_propagation();
                window.prevent_default();
                cx.notify();
            }))
            .min_w(px(if thai { MIN_WIDTH_TH } else { MIN_WIDTH }))
            .w_full()
            .rounded(RADIUS_LG)
            .border_1()
            .border_color(p.border)
            .bg(p.card)
            .overflow_hidden()
            .text_sm()
            .line_height(px(20.))
            .child(header)
            .child(body);

        div()
            .id("installed-wide")
            .w_full()
            .overflow_x_scroll()
            .restrict_scroll_to_axis()
            .track_scroll(&self.table.horizontal)
            .child(frame)
            .horizontal_scrollbar(&self.table.horizontal)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{VIRTUALIZE_AFTER, moved};

    #[test]
    fn navigation_keys_stay_inside_the_list() {
        assert_eq!(moved("down", 0, 3), Some(1));
        assert_eq!(moved("down", 2, 3), Some(2));
        assert_eq!(moved("up", 0, 3), Some(0));
        assert_eq!(moved("pagedown", 1, 30), Some(11));
        assert_eq!(moved("pageup", 4, 30), Some(0));
        assert_eq!(moved("home", 7, 30), Some(0));
        assert_eq!(moved("end", 0, 500), Some(499));
        assert_eq!(moved("enter", 0, 3), None);
        assert_eq!(moved("down", 0, 0), None);
        assert_eq!(VIRTUALIZE_AFTER, 200);
    }
}
