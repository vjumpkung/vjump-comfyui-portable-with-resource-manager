//! The pages' door to the backend. Every command runs on the presentation runtime and
//! its result comes back to the UI thread.

use std::{future::Future, sync::Arc};

use gpui_kit::{App, AppContext as _, Global, Task};
use presentation::{EventSink, SinkClosed, ipc::error::IpcError, state::AppState};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// The composed application state. Installed once the startup worker has published it.
pub struct Backend {
    state: Arc<AppState>,
}

impl Global for Backend {}

impl Backend {
    pub fn install(state: Arc<AppState>, cx: &mut App) {
        cx.set_global(Self { state });
    }

    pub fn is_installed(cx: &App) -> bool {
        cx.has_global::<Self>()
    }

    /// The application state. Panics before [`Backend::install`].
    pub fn state(cx: &App) -> Arc<AppState> {
        cx.global::<Self>().state.clone()
    }

    /// Runs a command. It starts at once and runs to its end even when the returned task
    /// is dropped; dropping the task only discards the result.
    ///
    /// ```ignore
    /// let task = Backend::call(cx, |state| async move { settings::settings_get(&state).await });
    /// cx.spawn(async move |this, cx| {
    ///     let settings = task.await;
    ///     this.update(cx, |this, cx| this.loaded(settings, cx)).ok();
    /// })
    /// .detach();
    /// ```
    pub fn call<T, F, Fut>(cx: &App, f: F) -> Task<Result<T, IpcError>>
    where
        F: FnOnce(Arc<AppState>) -> Fut + Send + 'static,
        Fut: Future<Output = Result<T, IpcError>> + Send + 'static,
        T: Send + 'static,
    {
        let state = Self::state(cx);
        run(cx, async move { f(state).await })
    }
}

/// The error of a command whose task could not finish.
pub fn internal_error() -> IpcError {
    IpcError::new("internal_error", "The operation could not be completed.")
}

fn run<T: Send + 'static>(
    cx: &App,
    command: impl Future<Output = Result<T, IpcError>> + Send + 'static,
) -> Task<Result<T, IpcError>> {
    let running = presentation::runtime::spawn(command);
    cx.background_spawn(async move { running.await.unwrap_or_else(|_| Err(internal_error())) })
}

struct ChannelSink<T>(UnboundedSender<T>);

impl<T: Send + 'static> EventSink<T> for ChannelSink<T> {
    fn send(&self, event: T) -> Result<(), SinkClosed> {
        self.0.send(event).map_err(|_| SinkClosed)
    }
}

/// The sink a subscribing command takes, and the receiver a UI task reads.
///
/// ```ignore
/// let (sink, mut events) = channel_sink();
/// let task = Backend::call(cx, |state| async move {
///     library::model_subscribe(&state, sink).await
/// });
/// while let Some(event) = events.recv().await {}
/// ```
pub fn channel_sink<T: Send + 'static>() -> (Arc<dyn EventSink<T>>, UnboundedReceiver<T>) {
    let (sender, receiver) = unbounded_channel();
    (Arc::new(ChannelSink(sender)), receiver)
}

/// Releases a backend subscription when dropped.
#[must_use]
pub struct Subscribed(Option<Box<dyn FnOnce() + Send>>);

impl Subscribed {
    /// Runs `release` on the backend runtime when the guard is dropped.
    pub fn new(release: impl Future<Output = Result<(), IpcError>> + Send + 'static) -> Self {
        Self(Some(Box::new(move || {
            presentation::runtime::spawn(release);
        })))
    }
}

impl Drop for Subscribed {
    fn drop(&mut self) {
        if let Some(release) = self.0.take() {
            release();
        }
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[gpui_kit::test]
    async fn a_command_runs_on_the_backend_runtime_and_returns_to_the_ui(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let task = cx.update(|cx| run(cx, async { Ok(tokio::runtime::Handle::current().id()) }));
        assert_eq!(task.await.unwrap(), presentation::runtime::handle().id());
    }

    #[gpui_kit::test]
    async fn a_panicking_command_reports_an_error(cx: &mut TestAppContext) {
        cx.executor().allow_parking();
        let task = cx.update(|cx| run::<()>(cx, async { panic!("expected by the test") }));
        assert_eq!(task.await.unwrap_err().code, "internal_error");
    }

    #[test]
    fn a_sink_reports_a_closed_receiver() {
        let (sink, mut events) = channel_sink();
        assert!(sink.send(1).is_ok());
        assert_eq!(events.try_recv(), Ok(1));
        drop(events);
        assert!(sink.send(2).is_err());
    }
}
