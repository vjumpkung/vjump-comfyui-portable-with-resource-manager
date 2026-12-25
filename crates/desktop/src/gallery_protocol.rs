//! The `gallery` preview protocol: read-only access to gallery files for the manager window's
//! `<img>`, `<video>`, `<audio>` and model viewers. A request is `<scheme>/<area>/<path>`;
//! the optional query (`?v=`) only busts the webview cache.
//!
//! Custom protocols are not covered by the IPC capability ACL, so the requesting webview is
//! checked here: only the manager window may read gallery files, never the ComfyUI window. Files
//! are opened through the same pinned, non-following adapter the commands use, and every answer
//! is bodiless on failure and free of paths.

use presentation::gallery_media::empty;
use tauri::{
    Manager, Runtime, UriSchemeContext, UriSchemeResponder,
    http::{self, StatusCode},
};

use crate::state::AppState;

pub use presentation::gallery_media::serve;

/// Answers one request on the async runtime. Recovery mode has no gallery services, so it answers
/// 503.
pub fn handle<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: http::Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let label = context.webview_label().to_owned();
    let app = context.app_handle().clone();
    tauri::async_runtime::spawn(async move {
        let response = match app.try_state::<AppState>() {
            Some(state) => match state.services() {
                Ok(services) => serve(&services.gallery.open_media, &label, &request).await,
                Err(_) => empty(StatusCode::SERVICE_UNAVAILABLE),
            },
            None => empty(StatusCode::SERVICE_UNAVAILABLE),
        };
        responder.respond(response);
    });
}
