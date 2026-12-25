//! `sonner.tsx` over GPUI Component's notifications, bottom right.

use gpui_kit::component::{Icon, WindowExt as _, notification::Notification};
use gpui_kit::{App, SharedString, Styled as _, Window};

use super::{Lucide, icon};
use crate::shared::theme::RADIUS_LG;

fn push(window: &mut Window, cx: &mut App, icon: Icon, message: SharedString) {
    let note = Notification::new()
        .message(message)
        .icon(icon)
        .rounded(RADIUS_LG);
    window.push_notification(note, cx);
}

/// ```ignore
/// toast::success(window, cx, t(cx, "runtime.diagnosticsCopied"));
/// ```
pub fn success(window: &mut Window, cx: &mut App, message: impl Into<SharedString>) {
    push(window, cx, icon(Lucide::CircleCheck), message.into());
}

pub fn error(window: &mut Window, cx: &mut App, message: impl Into<SharedString>) {
    push(window, cx, icon(Lucide::OctagonX), message.into());
}

pub fn info(window: &mut Window, cx: &mut App, message: impl Into<SharedString>) {
    push(window, cx, icon(Lucide::Info), message.into());
}
