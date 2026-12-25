//! `progress.tsx`: a 6px cyan bar.

use gpui_kit::base::Progress as BaseProgress;
use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, SharedString, StyleRefinement, Window, div, px, relative};

use crate::shared::theme::{PaletteExt as _, RADIUS_FULL};

/// ```ignore
/// Progress::new("download", percent).accessibility_label(name)
/// ```
#[derive(IntoElement)]
pub struct Progress {
    id: ElementId,
    value: f32,
    accessibility_label: Option<SharedString>,
    style: StyleRefinement,
}

impl Progress {
    /// `value` is a percentage, clamped to 0 through 100.
    pub fn new(id: impl Into<ElementId>, value: f32) -> Self {
        Self {
            id: id.into(),
            value: if value.is_nan() {
                0.
            } else {
                value.clamp(0., 100.)
            },
            accessibility_label: None,
            style: StyleRefinement::default(),
        }
    }

    pub fn accessibility_label(mut self, label: impl Into<SharedString>) -> Self {
        self.accessibility_label = Some(label.into());
        self
    }
}

impl Styled for Progress {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for Progress {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let mut progress = BaseProgress::new(self.id)
            .value(self.value)
            .h(px(6.))
            .w_full()
            .overflow_hidden()
            .rounded(RADIUS_FULL)
            .bg(p.muted)
            .child(
                div()
                    .h_full()
                    .w(relative(self.value / 100.))
                    .rounded(RADIUS_FULL)
                    .bg(p.secondary),
            );
        if let Some(label) = self.accessibility_label {
            progress = progress.accessibility_label(label);
        }
        progress.style().refine(&self.style);
        progress
    }
}
