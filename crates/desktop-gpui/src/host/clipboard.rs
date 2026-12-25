//! The system clipboard, for Copy diagnostics.

use std::sync::Mutex;

use presentation::diagnostics::{Clipboard, ClipboardError};

/// Opened on the first copy and kept: on Linux the content lives as long as its owner.
#[derive(Default)]
pub struct SystemClipboard(Mutex<Option<arboard::Clipboard>>);

impl Clipboard for SystemClipboard {
    fn write_text(&self, text: &str) -> Result<(), ClipboardError> {
        let mut slot = self
            .0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if slot.is_none() {
            *slot = Some(arboard::Clipboard::new().map_err(|_| ClipboardError)?);
        }
        slot.as_mut()
            .ok_or(ClipboardError)?
            .set_text(text)
            .map_err(|_| ClipboardError)
    }
}
