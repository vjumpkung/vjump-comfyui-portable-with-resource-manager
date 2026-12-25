//! What both desktop editions share above the application layer: the composition root, the
//! transfer objects, the command bodies and the framework-independent parts of the window
//! lifecycle. It depends on no UI framework.

pub mod commands;
pub mod diagnostics;
pub mod gallery_media;
pub mod identity;
pub mod ipc;
pub mod lifecycle;
pub mod navigation;
pub mod picker;
pub mod runtime;
pub mod startup;
pub mod state;
pub mod updates;
pub mod windows;

/// The receiver of an event stream is gone; the producer stops sending.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SinkClosed;

/// Where a command streams its events to: an IPC channel, or a queue in the same process.
pub trait EventSink<T>: Send + Sync + 'static {
    fn send(&self, event: T) -> Result<(), SinkClosed>;
}
