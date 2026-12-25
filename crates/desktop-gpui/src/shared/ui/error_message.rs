//! `errorMessage` of `display.ts`: what a failed command tells the user.

use gpui_kit::{App, SharedString};
use presentation::ipc::error::IpcError;

use crate::shared::i18n::t;

/// The backend's message, except where the interface words it itself.
///
/// ```ignore
/// toast::error(window, cx, error_message(cx, &error));
/// ```
pub fn error_message(cx: &App, error: &IpcError) -> SharedString {
    match error.code.as_str() {
        "gallery_repository_file" | "model_repository_file" | "node_repository_file" => {
            t(cx, "common.repositoryFile")
        }
        _ => error.message.clone().into(),
    }
}
