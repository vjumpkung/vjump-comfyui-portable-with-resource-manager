//! The system clipboard behind the shared diagnostics report.

use tauri::{AppHandle, Runtime};
use tauri_plugin_clipboard_manager::ClipboardExt;

pub use presentation::diagnostics::{
    Clipboard, ClipboardError, CopyOutcome, UnavailableClipboard, finalize,
};

/// The clipboard plugin, used from Rust only; no webview holds its permissions.
pub struct TauriClipboard<R: Runtime>(AppHandle<R>);

impl<R: Runtime> TauriClipboard<R> {
    pub fn new(app: AppHandle<R>) -> Self {
        Self(app)
    }
}

impl<R: Runtime> Clipboard for TauriClipboard<R> {
    fn write_text(&self, text: &str) -> Result<(), ClipboardError> {
        self.0
            .clipboard()
            .write_text(text.to_owned())
            .map_err(|_| ClipboardError)
    }
}
