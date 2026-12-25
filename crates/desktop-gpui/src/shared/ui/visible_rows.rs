//! A long list in a scrolling page: it takes its full height, but only the rows in view
//! are built.

use std::ops::Range;

use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Pixels, Window, canvas, point, px, size};

/// Rows drawn beyond each edge of the view, so that Tab reaches the next one.
const OVERSCAN: usize = 2;

/// The rows to draw while the view shows the list from `top` to `bottom`, measured from
/// the list's own top. Out of view, the rows at the nearer end stay, for Tab.
fn visible(top: Pixels, bottom: Pixels, height: Pixels, count: usize) -> Range<usize> {
    // The casts turn a negative position into 0.
    let first = ((top / height).floor() as usize).min(count);
    let last = ((bottom / height).ceil() as usize).clamp(first, count);
    first.saturating_sub(OVERSCAN)..(last + OVERSCAN).min(count)
}

/// `rows`, each `height` tall. The `focused` row and its neighbours are drawn wherever the
/// view is, so that the arrows and Tab go on from there.
pub fn visible_rows(
    rows: Range<usize>,
    height: Pixels,
    focused: Option<usize>,
    row: impl Fn(usize, &mut Window, &mut App) -> AnyElement + 'static,
) -> impl IntoElement {
    let count = rows.len();
    canvas(
        move |bounds, window, cx| {
            let view = window.content_mask().bounds;
            let drawn = visible(
                view.top() - bounds.top(),
                view.bottom() - bounds.top(),
                height,
                count,
            );
            let space = size(bounds.size.width, height);
            rows.enumerate()
                .filter(|(slot, index)| {
                    drawn.contains(slot) || focused.is_some_and(|f| f.abs_diff(*index) <= 1)
                })
                .map(|(slot, index)| {
                    let origin = bounds.origin + point(px(0.), height * slot as f32);
                    let mut element = row(index, window, cx);
                    element.prepaint_as_root(origin, space.into(), window, cx);
                    element
                })
                .collect::<Vec<_>>()
        },
        |_, mut rows: Vec<AnyElement>, window, cx| {
            for row in &mut rows {
                row.paint(window, cx);
            }
        },
    )
    .w_full()
    .h(height * count as f32)
}

#[cfg(test)]
mod tests {
    use gpui_kit::px;

    use super::visible;

    #[test]
    fn only_rows_near_the_view_are_drawn() {
        let rows = |top, bottom, count| visible(px(top), px(bottom), px(56.), count);
        assert_eq!(rows(-44., 500., 150), 0..11);
        assert_eq!(rows(2800., 3360., 150), 48..62);
        assert_eq!(rows(8200., 9000., 150), 144..150);
        // Out of view: the nearer end stays.
        assert_eq!(rows(-900., -900., 150), 0..2);
        assert_eq!(rows(9000., 9000., 150), 148..150);
        assert_eq!(rows(9000., 9000., 1), 0..1);
        assert_eq!(rows(0., 500., 0), 0..0);
    }
}
