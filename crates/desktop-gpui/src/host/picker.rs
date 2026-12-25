//! The native file and folder pickers, over the manager window.

use std::path::PathBuf;

use async_trait::async_trait;
use gpui_kit::{AnyWindowHandle, App, Window};
use presentation::picker::FilePicker;
use tokio::sync::oneshot;

use super::{HostRequest, Requests};

/// Asks the UI thread for a dialog and waits for the choice.
pub struct RequestPicker {
    requests: Requests,
}

impl RequestPicker {
    pub fn new(requests: Requests) -> Self {
        Self { requests }
    }
}

#[async_trait]
impl FilePicker for RequestPicker {
    async fn pick_folder(&self, title: Option<String>) -> Option<PathBuf> {
        let (reply, chosen) = oneshot::channel();
        self.requests
            .send(HostRequest::PickFolder { title, reply })
            .ok()?;
        chosen.await.ok().flatten()
    }

    async fn pick_file(&self, title: Option<String>, extensions: Vec<String>) -> Option<PathBuf> {
        let (reply, chosen) = oneshot::channel();
        self.requests
            .send(HostRequest::PickFile {
                title,
                extensions,
                reply,
            })
            .ok()?;
        chosen.await.ok().flatten()
    }
}

/// A dialog owned by `parent`, when there is one.
pub fn dialog(parent: Option<AnyWindowHandle>, cx: &mut App) -> rfd::AsyncFileDialog {
    let dialog = rfd::AsyncFileDialog::new();
    let owned = parent.and_then(|parent| {
        parent
            .update(cx, |_, window, _| with_parent(dialog.clone(), window))
            .ok()
    });
    owned.unwrap_or(dialog)
}

fn with_parent(dialog: rfd::AsyncFileDialog, window: &Window) -> rfd::AsyncFileDialog {
    dialog.set_parent(window)
}

pub fn pick_folder(
    title: Option<String>,
    reply: oneshot::Sender<Option<PathBuf>>,
    parent: Option<AnyWindowHandle>,
    cx: &mut App,
) {
    let mut dialog = dialog(parent, cx);
    if let Some(title) = title {
        dialog = dialog.set_title(title);
    }
    let chosen = dialog.pick_folder();
    cx.foreground_executor()
        .spawn(async move {
            let _ = reply.send(chosen.await.map(|folder| folder.path().to_path_buf()));
        })
        .detach();
}

pub fn pick_file(
    title: Option<String>,
    extensions: Vec<String>,
    reply: oneshot::Sender<Option<PathBuf>>,
    parent: Option<AnyWindowHandle>,
    cx: &mut App,
) {
    let mut dialog = dialog(parent, cx);
    if let Some(title) = title {
        dialog = dialog.set_title(title);
    }
    if !extensions.is_empty() {
        dialog = dialog.add_filter("Files", &extensions);
    }
    let chosen = dialog.pick_file();
    cx.foreground_executor()
        .spawn(async move {
            let _ = reply.send(chosen.await.map(|file| file.path().to_path_buf()));
        })
        .detach();
}
