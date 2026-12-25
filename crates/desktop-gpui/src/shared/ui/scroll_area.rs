//! Scrolling inside a page. The scrolling page takes the mouse wheel before the elements
//! in it see it, so an area with its own scrolling has to claim the wheel first.

use gpui_kit::base::ScrollBounce;
use gpui_kit::prelude::*;
use gpui_kit::{App, Div, ElementId, ScrollHandle, Stateful, Window};

/// See [`ScrollY::scroll_y`].
#[derive(IntoElement)]
pub struct ScrollArea(Stateful<Div>);

pub trait ScrollY {
    /// `overflow_y_scroll` that also works inside a scrolling page or dialog. Call it last.
    fn scroll_y(self) -> ScrollArea;
}

impl ScrollY for Stateful<Div> {
    fn scroll_y(self) -> ScrollArea {
        ScrollArea(self)
    }
}

impl RenderOnce for ScrollArea {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.0.interactivity().element_id.clone();
        let id = id.unwrap_or_else(|| ElementId::from("scroll-area"));
        let handle = window
            .use_keyed_state((id.clone(), "scroll"), cx, |_, _| ScrollHandle::new())
            .read(cx)
            .clone();
        let area = self.0.overflow_y_scroll().track_scroll(&handle);
        ScrollBounce::new((id, "wheel"), &handle, area)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::scroll::ScrollableElement as _;
    use gpui_kit::prelude::*;
    use gpui_kit::{
        Context, Modifiers, ScrollDelta, ScrollEvent, TestAppContext, Window, div, point, px, size,
    };

    use super::ScrollY as _;

    struct Page;

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size(px(200.)).overflow_y_scrollbar().child(
                div()
                    .child(
                        div()
                            .id("inner")
                            .h(px(100.))
                            .child(div().h(px(300.)).debug_selector(|| "inner-content".into()))
                            .scroll_y(),
                    )
                    .child(div().h(px(1000.)).debug_selector(|| "below".into())),
            )
        }
    }

    #[gpui_kit::test]
    fn the_inner_area_scrolls_before_the_page(cx: &mut TestAppContext) {
        cx.update(gpui_kit::component::init);
        let (_, cx) = cx.add_window_view(|_, _| Page);
        cx.simulate_resize(size(px(200.), px(200.)));
        let top = |cx: &mut gpui_kit::VisualTestContext, name| {
            cx.run_until_parked();
            cx.debug_bounds(name).expect("drawn").top()
        };
        let wheel = |cx: &mut gpui_kit::VisualTestContext| {
            cx.simulate_event(ScrollEvent {
                position: point(px(50.), px(50.)),
                delta: ScrollDelta::Lines(point(0., -30.)),
                modifiers: Modifiers::default(),
                ..Default::default()
            });
        };
        let (inner, below) = (top(cx, "inner-content"), top(cx, "below"));

        wheel(cx);
        assert!(top(cx, "inner-content") < inner, "the area did not scroll");
        assert_eq!(top(cx, "below"), below, "the page moved too");

        // At its end the area hands the wheel to the page.
        wheel(cx);
        assert!(top(cx, "below") < below, "the page did not scroll");
    }
}
