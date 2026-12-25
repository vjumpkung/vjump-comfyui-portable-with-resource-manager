//! `dialog.tsx` over GPUI Component's dialog layer.

use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::{Dialog, DialogFooter, DialogId};
use gpui_kit::prelude::*;
use gpui_kit::{App, SharedString, Window, div, px};

use super::{Button, ButtonVariant};
use crate::shared::i18n::t;
use crate::shared::theme::{PaletteExt as _, RADIUS_XL};

/// Opens a centred 448px dialog. `build` runs again while the dialog is open,
/// so create entities before calling this and only clone handles inside it.
/// Compose with `.title(..)`, `.child(..)` and `.footer(DialogFooter::new()..)`.
///
/// ```ignore
/// dialogs::open(window, cx, move |dialog, _, _| dialog.title(title.clone()).child(form.clone()));
/// ```
pub fn open(
    window: &mut Window,
    cx: &mut App,
    build: impl Fn(Dialog, &mut Window, &mut App) -> Dialog + 'static,
) -> DialogId {
    window.open_dialog(cx, move |dialog, window, cx| {
        let p = *cx.palette();
        let dialog = dialog
            .centered()
            .w(px(448.))
            .p_6()
            .rounded(RADIUS_XL)
            .bg(p.popover)
            .text_color(p.popover_foreground)
            .text_sm();
        build(dialog, window, cx)
    })
}

#[derive(Clone, Debug)]
pub struct ConfirmProps {
    pub title: SharedString,
    pub body: SharedString,
    /// The label of the confirming button.
    pub confirm: SharedString,
    pub destructive: bool,
}

/// Asks before an action. The dialog closes, then `on_confirm` runs.
///
/// ```ignore
/// dialogs::confirm(window, cx, ConfirmProps { title, body, confirm, destructive: true }, |w, cx| {});
/// ```
pub fn confirm(
    window: &mut Window,
    cx: &mut App,
    props: ConfirmProps,
    on_confirm: impl Fn(&mut Window, &mut App) + 'static,
) {
    let on_confirm = Rc::new(on_confirm);
    open(window, cx, move |dialog, _, cx| {
        let on_confirm = on_confirm.clone();
        let variant = if props.destructive {
            ButtonVariant::Destructive
        } else {
            ButtonVariant::Default
        };
        dialog
            .title(props.title.clone())
            // Enter acts on the focused button only.
            .on_ok(|_, _, _| false)
            .child(
                div()
                    .line_height(px(20.))
                    .text_color(cx.palette().muted_foreground)
                    .child(props.body.clone()),
            )
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel")
                            .outline()
                            .label(t(cx, "common.cancel"))
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm")
                            .variant(variant)
                            .label(props.confirm.clone())
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                on_confirm(window, cx);
                            }),
                    ),
            )
    });
}
