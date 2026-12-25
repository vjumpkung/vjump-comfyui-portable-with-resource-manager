//! The window, browser and file manager actions the commands ask for. They are called on
//! backend threads and carried out by the UI thread.

use std::time::Duration;

use application::comfy_runtime::CloseAction;
use presentation::{
    ipc::error::IpcError,
    lifecycle::{ExplorerTarget, ShellActions},
    runtime,
};
use url::Url;

use super::{HostRequest, Requests, opener};

/// How long a command waits for the window it asked for.
const WINDOW_WAIT: Duration = Duration::from_secs(30);

pub struct GpuiShell {
    requests: Requests,
}

impl GpuiShell {
    pub fn new(requests: Requests) -> Self {
        Self { requests }
    }
}

impl ShellActions for GpuiShell {
    fn open_comfy_window(&self, url: Url) -> Result<(), IpcError> {
        let (reply, opened) = std::sync::mpsc::channel();
        self.requests
            .send(HostRequest::OpenComfy { url, reply })
            .map_err(|_| window_unavailable())?;
        opened
            .recv_timeout(WINDOW_WAIT)
            .map_err(|_| window_unavailable())?
    }

    fn open_browser(&self, url: Url) {
        runtime::spawn_blocking(move || opener::open_url(&url));
    }

    fn perform(&self, action: CloseAction) {
        let _ = self.requests.send(HostRequest::Perform(action));
    }

    fn request_restart(&self) {
        let _ = self.requests.send(HostRequest::Restart);
    }

    fn open_explorer(&self, target: ExplorerTarget) -> Result<(), IpcError> {
        opener::open_explorer(target)
    }
}

pub fn window_unavailable() -> IpcError {
    IpcError::new(
        "window_unavailable",
        "The ComfyUI window could not be opened.",
    )
}
