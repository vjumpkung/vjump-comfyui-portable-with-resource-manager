//! `installed-table.tsx`: the installed nodes as a grid. Only the rows in view are drawn,
//! and past 200 rows the table also scrolls on its own. Rows are keyed by node ID, so
//! selection survives scrolling and filtering. The other actions live beside the table.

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
    ui::{Badge, BadgeVariant, Checkbox, INNER_RADIUS, visible_rows},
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
        let last = index + 1 == self.nodes.len();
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

        let outline = || {
            div()
                .absolute()
                .inset_0()
                .when(last, |o| o.rounded_b(INNER_RADIUS))
        };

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
            .when(!last, |row| row.border_b_1().border_color(p.border))
            .when(last, |row| row.rounded_b(INNER_RADIUS))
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
                row.child(outline().border_1().border_color(p.input))
            })
            .when(ringed, |row| {
                // `focus-inset`: the outline sits inside, where the table does not clip it.
                row.child(outline().border_2().border_color(p.ring))
            })
            .into_any_element()
    }

    /// All rows at their full height for a scrolling page; only those in view are built.
    fn body(self) -> impl IntoElement {
        visible_rows(
            0..self.nodes.len(),
            px(ROW_HEIGHT),
            None,
            move |index, window, cx| self.row(index, window, cx),
        )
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
            .rounded_t(INNER_RADIUS)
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
            let list = uniform_list("installed-virtual", count, move |range, window, cx| {
                range.map(|i| rows.row(i, window, cx)).collect()
            })
            .track_scroll(&self.table.list)
            .h(height)
            .w_full();
            // Claims the wheel ahead of the scrolling page.
            ScrollBounce::new("installed-wheel", &self.table.list, list).into_any_element()
        } else {
            rows.body().into_any_element()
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
    use std::rc::Rc;

    use gpui_kit::component::scroll::ScrollableElement as _;
    use gpui_kit::prelude::*;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        AnyWindowHandle, Context, FocusHandle, ScrollDelta, TestAppContext, WeakEntity, Window,
        base::Root, div, point, px, size,
    };
    use presentation::ipc::node_dto::*;

    use super::{Rows, VIRTUALIZE_AFTER, moved};
    use crate::features::comfy_runtime::test_support::act;
    use crate::shared::ui::Checkbox;

    /// The rows between two controls in a scrolling page, clipped as in the real table.
    struct Page {
        nodes: Rc<[InstalledNodeDto]>,
        focus: FocusHandle,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let rows = Rows {
                page: WeakEntity::new_invalid(),
                nodes: self.nodes.clone(),
                selected: Rc::default(),
                active: 0,
                focus: self.focus.clone(),
                thai: false,
            };
            div()
                .size_full()
                .overflow_y_scrollbar()
                .child(div().child(Checkbox::new("before")))
                .child(
                    div()
                        .id("wide")
                        .w_full()
                        .overflow_x_scroll()
                        .restrict_scroll_to_axis()
                        .child(div().overflow_hidden().child(rows.body())),
                )
                .child(div().child(Checkbox::new("after")))
        }
    }

    fn open(cx: &mut TestAppContext, count: usize, height: f32) -> AnyWindowHandle {
        cx.update(crate::init);
        let nodes = (0..count)
            .map(|i| InstalledNodeDto {
                id: format!("n{i}"),
                name: format!("Node {i}"),
                enabled: true,
                single_file: false,
                source: NodeSourceDto::Manual,
                origin: OriginDto::App,
                dependencies: DependencyStateDto::Ok,
                conflict: false,
                dirty: None,
            })
            .collect();
        cx.open_window(size(px(1200.), px(height)), |window, cx| {
            let view = cx.new(|cx| Page {
                nodes,
                focus: cx.focus_handle(),
            });
            Root::new(view, window, cx)
        })
        .into()
    }

    #[gpui_kit::test]
    fn a_page_mounts_only_the_rows_in_view(cx: &mut TestAppContext) {
        let window = open(cx, 150, 600.);
        // The mounted rows, and the height between the controls around the table.
        let look = |cx: &mut TestAppContext| {
            act(cx, window, |window, _| {
                let rows: Vec<usize> = (0..150)
                    .filter(|i| window.try_find(format!("select-n{i}")).is_some())
                    .collect();
                let height =
                    window.find("after").bounds().top() - window.find("before").bounds().bottom();
                (rows, height)
            })
        };
        let (rows, height) = look(cx);
        assert!(rows.contains(&0) && rows.contains(&10), "{rows:?}");
        assert!(rows.len() < 20, "{rows:?}");
        assert_eq!(height, px(150. * 56.));
        act(cx, window, |window, cx| {
            window.scroll(
                "select-n2",
                ScrollDelta::Pixels(point(px(0.), px(-2800.))),
                cx,
            );
        });
        let (rows, height) = look(cx);
        assert!((50..60).all(|i| rows.contains(&i)), "{rows:?}");
        assert!(!rows.contains(&0) && rows.len() < 20, "{rows:?}");
        assert_eq!(height, px(150. * 56.));
        act(cx, window, |window, _| {
            let y = |id: &'static str| window.find(id).bounds().center().y;
            assert_eq!(y("select-n55") - y("select-n50"), px(5. * 56.));
        });
    }

    #[gpui_kit::test]
    fn tab_walks_through_rows_that_were_not_mounted(cx: &mut TestAppContext) {
        let window = open(cx, 40, 300.);
        let mut step = |key: &str, id: String| {
            act(cx, window, |window, cx| window.press(key, cx));
            act(cx, window, |window, _| {
                let target = window.find(id.clone());
                assert_eq!(target.focused(), Some(true), "{id}");
                assert!(target.visible(), "{id}");
            });
        };
        step("tab", "before".into());
        for i in 0..40 {
            step("tab", format!("select-n{i}"));
        }
        step("tab", "after".into());
        for i in (0..40).rev() {
            step("shift-tab", format!("select-n{i}"));
        }
    }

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
