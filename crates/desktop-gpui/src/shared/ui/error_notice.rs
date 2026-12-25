//! `ErrorNotice` of `feedback.tsx`. The caller supplies the message; turning an
//! IPC error into one belongs to the backend layer.

use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{App, ElementId, SharedString, Window, div, px};

use super::{Alert, Button, Lucide};
use crate::shared::i18n::t;

type RetryHandler = Rc<dyn Fn(&mut Window, &mut App)>;

/// ```ignore
/// ErrorNotice::new("library-error", message).on_retry(|window, cx| {})
/// ```
#[derive(IntoElement)]
pub struct ErrorNotice {
    id: ElementId,
    message: SharedString,
    retry: Option<RetryHandler>,
}

impl ErrorNotice {
    pub fn new(id: impl Into<ElementId>, message: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            message: message.into(),
            retry: None,
        }
    }

    pub fn on_retry(mut self, retry: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.retry = Some(Rc::new(retry));
        self
    }
}

impl RenderOnce for ErrorNotice {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let id = self.id;
        let retry_label = t(cx, "common.tryAgain");
        Alert::destructive()
            .icon(Lucide::TriangleAlert)
            .title(t(cx, "common.requestError"))
            .description(self.message)
            .when_some(self.retry, |alert, retry| {
                alert.child(
                    div().flex().mt(px(12.)).child(
                        Button::new(id)
                            .outline()
                            .sm()
                            .label(retry_label)
                            .on_click(move |_, window, cx| retry(window, cx)),
                    ),
                )
            })
    }
}
