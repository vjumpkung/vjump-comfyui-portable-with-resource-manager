//! A webview channel as the event sink the shared commands stream to.

use std::sync::Arc;

use presentation::{EventSink, SinkClosed};
use serde::Serialize;
use tauri::ipc::Channel;

struct ChannelSink<T>(Channel<T>);

impl<T: Serialize + Send + Sync + 'static> EventSink<T> for ChannelSink<T> {
    fn send(&self, event: T) -> Result<(), SinkClosed> {
        self.0.send(event).map_err(|_| SinkClosed)
    }
}

pub(super) fn sink<T: Serialize + Send + Sync + 'static>(
    channel: Channel<T>,
) -> Arc<dyn EventSink<T>> {
    Arc::new(ChannelSink(channel))
}
