//! Smooth mouse wheel scrolling: a notch moves by several lines at once, so
//! [`SmoothWheel`] hands the same distance out over the next frames.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::prelude::*;
use gpui_kit::{
    App, MouseDownEvent, PlatformInput, Point, ScrollDelta, ScrollEvent, TouchPhase, Window, canvas,
};

/// 63% of the distance is covered after this long, 95% after three times as long.
const GLIDE: Duration = Duration::from_millis(60);
/// With fewer lines than this left, the rest goes out at once and the glide ends.
const REST: f32 = 0.02;

/// Make it the first child of the window's view, one value per window. Listeners run
/// in paint order, so it sees the wheel before every scroll area.
#[derive(Clone, Default, IntoElement)]
pub struct SmoothWheel(Rc<Glide>);

#[derive(Default)]
struct Glide {
    /// Lines not scrolled yet.
    left: Cell<Point<f32>>,
    /// `None` while nothing moves.
    stepped_at: Cell<Option<Instant>>,
    /// A step is being dispatched.
    stepping: Cell<bool>,
}

/// What to scroll now, and what stays for later.
fn split(left: Point<f32>, elapsed: Duration) -> (Point<f32>, Point<f32>) {
    let later = left * (-elapsed.as_secs_f32() / GLIDE.as_secs_f32()).exp();
    if later.x.abs().max(later.y.abs()) < REST {
        (left, Point::default())
    } else {
        (left - later, later)
    }
}

impl Glide {
    fn take(self: &Rc<Self>, event: &ScrollEvent, window: &mut Window, cx: &mut App) {
        if self.stepping.get() {
            return;
        }
        let ScrollDelta::Lines(lines) = event.delta else {
            self.left.set(Point::default()); // a touchpad takes over
            return;
        };
        if cx.reduce_motion() || lines == Point::default() {
            self.left.set(Point::default());
            return;
        }
        cx.stop_propagation();
        let left = self.left.get();
        // Turning back, or to the other axis, drops what is left.
        let onward = left.x * lines.x + left.y * lines.y > 0.;
        self.left.set(if onward { left + lines } else { lines });
        if self.stepped_at.get().is_none() {
            self.stepped_at.set(Some(cx.background_executor().now()));
            self.schedule(window);
        }
    }

    fn schedule(self: &Rc<Self>, window: &Window) {
        let glide = self.clone();
        window.on_next_frame(move |window, cx| glide.step(window, cx));
    }

    fn step(self: &Rc<Self>, window: &mut Window, cx: &mut App) {
        let now = cx.background_executor().now();
        let before = self.stepped_at.replace(Some(now)).unwrap_or(now);
        let (step, later) = split(self.left.get(), now.saturating_duration_since(before));
        self.left.set(later);
        // A zero step would read as the end of a gesture.
        if step != Point::default() {
            self.stepping.set(true);
            window.dispatch_event(
                PlatformInput::Scroll(ScrollEvent {
                    position: window.mouse_position(),
                    delta: ScrollDelta::Lines(step),
                    modifiers: window.modifiers(),
                    touch_phase: TouchPhase::Moved,
                    ..Default::default()
                }),
                cx,
            );
            self.stepping.set(false);
        }
        if later == Point::default() {
            self.stepped_at.set(None);
        } else {
            self.schedule(window);
        }
    }
}

impl RenderOnce for SmoothWheel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let glide = self.0;
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                window.on_mouse_event({
                    let glide = glide.clone();
                    move |event: &ScrollEvent, phase, window, cx| {
                        if phase.capture() {
                            glide.take(event, window, cx);
                        }
                    }
                });
                // A pressed scrollbar or button must not keep moving.
                window.on_mouse_event(move |_: &MouseDownEvent, phase, _, _| {
                    if phase.capture() {
                        glide.left.set(Point::default());
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use gpui_kit::component::scroll::ScrollableElement as _;
    use gpui_kit::prelude::*;
    use gpui_kit::{
        Context, Modifiers, MouseButton, Pixels, Point, ScrollDelta, ScrollEvent, TestAppContext,
        VisualTestContext, Window, div, point, px, size,
    };

    use super::{SmoothWheel, split};

    struct Page(SmoothWheel);

    impl Render for Page {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(self.0.clone()).child(
                div()
                    .size(px(200.))
                    .overflow_y_scrollbar()
                    .child(div().h(px(2000.)).debug_selector(|| "content".into())),
            )
        }
    }

    fn open(cx: &mut TestAppContext) -> &mut VisualTestContext {
        cx.update(gpui_kit::component::init);
        let (_, cx) = cx.add_window_view(|_, _| Page(SmoothWheel::default()));
        cx.simulate_resize(size(px(200.), px(200.)));
        cx.run_until_parked();
        cx
    }

    fn top(cx: &mut VisualTestContext) -> Pixels {
        cx.run_until_parked();
        cx.debug_bounds("content").expect("drawn").top()
    }

    fn wheel(cx: &mut VisualTestContext, delta: ScrollDelta) {
        cx.simulate_event(ScrollEvent {
            position: point(px(50.), px(50.)),
            delta,
            modifiers: Modifiers::default(),
            ..Default::default()
        });
    }

    fn lines(y: f32) -> ScrollDelta {
        ScrollDelta::Lines(point(0., y))
    }

    /// The distance `count` lines cover.
    fn distance(cx: &mut VisualTestContext, count: f32) -> Pixels {
        cx.update(|window, _| window.line_height()) * count
    }

    /// One 60 Hz frame.
    fn frame(cx: &mut VisualTestContext) {
        cx.executor().advance_clock(Duration::from_millis(16));
        cx.update(|window, cx| window.simulate_next_frame(cx));
        cx.run_until_parked();
    }

    /// A second of frames, far longer than any glide here.
    fn settle(cx: &mut VisualTestContext) {
        for _ in 0..60 {
            frame(cx);
        }
    }

    #[track_caller]
    fn assert_near(actual: Pixels, expected: Pixels) {
        assert!(
            (actual - expected).abs() <= px(1.),
            "got {actual:?}, expected {expected:?}"
        );
    }

    #[gpui_kit::test]
    fn a_notch_glides_the_whole_distance(cx: &mut TestAppContext) {
        let cx = open(cx);
        let start = top(cx);
        let whole = distance(cx, 3.);

        wheel(cx, lines(-3.));
        assert_eq!(top(cx), start, "moved at once");

        frame(cx);
        let part = start - top(cx);
        assert!(part > px(0.) && part < whole, "moved {part:?} of {whole:?}");

        settle(cx);
        assert_near(start - top(cx), whole);
    }

    #[gpui_kit::test]
    fn turning_back_drops_what_is_left(cx: &mut TestAppContext) {
        let cx = open(cx);
        wheel(cx, lines(-30.));
        settle(cx);

        wheel(cx, lines(-3.));
        frame(cx);
        let turn = top(cx);
        wheel(cx, lines(3.));
        settle(cx);

        let back = distance(cx, 3.);
        assert_near(top(cx) - turn, back);
    }

    #[gpui_kit::test]
    fn a_mouse_press_stops_the_glide(cx: &mut TestAppContext) {
        let cx = open(cx);
        let start = top(cx);
        wheel(cx, lines(-30.));
        frame(cx);
        let pressed_at = top(cx);
        assert!(pressed_at < start, "the glide did not start");

        cx.simulate_mouse_down(
            point(px(50.), px(50.)),
            MouseButton::Left,
            Modifiers::default(),
        );
        settle(cx);
        assert_eq!(top(cx), pressed_at);
    }

    #[gpui_kit::test]
    fn a_touchpad_and_reduced_motion_move_at_once(cx: &mut TestAppContext) {
        let cx = open(cx);
        let start = top(cx);
        wheel(cx, ScrollDelta::Pixels(point(px(0.), px(-40.))));
        assert_near(start - top(cx), px(40.));
        settle(cx);
        assert_near(start - top(cx), px(40.));

        cx.update(|_, cx| cx.set_reduce_motion(true));
        let start = top(cx);
        let whole = distance(cx, 3.);
        wheel(cx, lines(-3.));
        assert_near(start - top(cx), whole);
        settle(cx);
        assert_near(start - top(cx), whole);
    }

    #[test]
    fn the_steps_add_up_to_the_distance() {
        let whole = point(1.5, -3.);
        assert_eq!(split(whole, Duration::ZERO), (Point::default(), whole));

        let (mut left, mut sum) = (whole, Point::<f32>::default());
        for _ in 0..60 {
            let (step, later) = split(left, Duration::from_millis(16));
            sum += step;
            left = later;
        }
        assert_eq!(left, Point::default());
        assert!(
            (sum.x - whole.x).abs() < 1e-4 && (sum.y - whole.y).abs() < 1e-4,
            "{sum:?}"
        );
    }
}
