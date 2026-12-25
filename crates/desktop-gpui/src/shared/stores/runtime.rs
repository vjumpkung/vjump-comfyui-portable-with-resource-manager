//! `runtime-store.ts`: the ComfyUI lifecycle, its log and the pending close request.

use gpui_kit::{App, AppContext as _, Context, Entity, Task};
use presentation::{
    commands::comfy,
    ipc::{
        comfy_dto::{ComfyEventDto, ComfyStatusDto, StartResultDto},
        error::IpcError,
    },
};

use super::{Consumed, RETRY, Stores, consume};
use crate::shared::{
    backend::{Backend, Subscribed, channel_sink, internal_error},
    ui::plain_stream,
};

/// The retained log tail.
const MAX_LOG_BYTES: usize = 256 * 1024;

/// The runtime commands in flight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PendingActions {
    pub start: bool,
    pub stop: bool,
    pub restart: bool,
}

impl PendingActions {
    pub fn any(self) -> bool {
        self.start || self.stop || self.restart
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Flow {
    Continue,
    /// Events were lost: subscribe again for a fresh snapshot.
    Resubscribe,
}

#[derive(Default)]
pub struct RuntimeStore {
    status: Option<ComfyStatusDto>,
    log: String,
    log_end: u64,
    log_generation: u64,
    connected: bool,
    close_request: Option<String>,
    pending: PendingActions,
    settled_actions: u64,
    consumers: usize,
    connection: Option<Task<()>>,
}

impl RuntimeStore {
    pub fn acquire<V: 'static>(cx: &mut Context<V>) -> Entity<Self> {
        let store = Stores::global(cx).runtime.clone();
        consume(store, cx)
    }

    /// `None` until the first answer of the backend.
    pub fn status(&self) -> Option<&ComfyStatusDto> {
        self.status.as_ref()
    }

    /// The retained log, without terminal control codes except carriage returns.
    pub fn log(&self) -> &str {
        &self.log
    }

    /// The length in bytes of everything logged in this generation, for
    /// [`LogView::set_stream`](crate::shared::ui::LogView::set_stream).
    pub fn log_end(&self) -> u64 {
        self.log_end
    }

    /// Changes when the log was replaced: clear the view before showing it.
    pub fn log_generation(&self) -> u64 {
        self.log_generation
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    /// The close request awaiting the user's answer.
    pub fn close_request(&self) -> Option<&str> {
        self.close_request.as_deref()
    }

    pub fn pending(&self) -> PendingActions {
        self.pending
    }

    /// Counts the finished start, stop and restart commands, so that views can refetch
    /// what a runtime action changes (versions, environment information).
    pub fn settled_actions(&self) -> u64 {
        self.settled_actions
    }

    pub fn start(&mut self, cx: &mut Context<Self>) -> Task<Result<StartResultDto, IpcError>> {
        let command = Backend::call(cx, |state| async move { comfy::comfy_start(&state).await });
        self.action(|pending| &mut pending.start, command, cx)
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) -> Task<Result<ComfyStatusDto, IpcError>> {
        let command = Backend::call(cx, |state| async move { comfy::comfy_stop(&state).await });
        self.action(|pending| &mut pending.stop, command, cx)
    }

    pub fn restart(&mut self, cx: &mut Context<Self>) -> Task<Result<StartResultDto, IpcError>> {
        let command = Backend::call(
            cx,
            |state| async move { comfy::comfy_restart(&state).await },
        );
        self.action(|pending| &mut pending.restart, command, cx)
    }

    /// The store follows the command to its end even if the caller drops the task.
    fn action<T: Send + 'static>(
        &mut self,
        flag: fn(&mut PendingActions) -> &mut bool,
        command: Task<Result<T, IpcError>>,
        cx: &mut Context<Self>,
    ) -> Task<Result<T, IpcError>> {
        *flag(&mut self.pending) = true;
        cx.notify();
        let (done, result) = tokio::sync::oneshot::channel();
        cx.spawn(async move |this, cx| {
            let outcome = command.await;
            let _ = this.update(cx, |store, cx| {
                *flag(&mut store.pending) = false;
                store.settled_actions += 1;
                store.refresh(cx);
                cx.notify();
            });
            let _ = done.send(outcome);
        })
        .detach();
        cx.background_spawn(async move { result.await.unwrap_or_else(|_| Err(internal_error())) })
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let command = Backend::call(cx, |state| async move { comfy::comfy_status(&state).await });
        cx.spawn(async move |this, cx| {
            if let Ok(status) = command.await {
                let _ = this.update(cx, |store, cx| {
                    store.status = Some(status);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn clear_log(&mut self, cx: &mut Context<Self>) {
        self.replace_log(String::new());
        cx.notify();
    }

    fn replace_log(&mut self, log: String) {
        self.log = bounded(log);
        self.log_end = self.log.len() as u64;
        self.log_generation += 1;
    }

    fn apply(&mut self, event: ComfyEventDto) -> Flow {
        match event {
            ComfyEventDto::Snapshot { status, logs, .. } => {
                self.replace_log(logs.iter().map(|chunk| plain_stream(&chunk.text)).collect());
                self.close_request = status.pending_close_request.clone();
                self.status = Some(status);
                self.connected = true;
            }
            ComfyEventDto::State { status, .. } => self.status = Some(status),
            ComfyEventDto::Log { chunk } => {
                let text = plain_stream(&chunk.text);
                self.log_end += text.len() as u64;
                self.log.push_str(&text);
                self.log = bounded(std::mem::take(&mut self.log));
            }
            ComfyEventDto::Gap { .. } => return Flow::Resubscribe,
            ComfyEventDto::CloseRequested { request_id } => self.close_request = request_id,
        }
        Flow::Continue
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        self.connection = Some(cx.spawn(async move |this, cx| {
            loop {
                let (sink, mut events) = channel_sink();
                let subscribe = cx.update(|cx: &mut App| {
                    Backend::call(cx, move |state| async move {
                        let id = comfy::comfy_subscribe(&state, None, sink).await?;
                        Ok(Subscribed::new(async move {
                            comfy::comfy_unsubscribe(&state, id).await
                        }))
                    })
                });
                let mut resubscribe_now = false;
                match subscribe.await {
                    Ok(_subscribed) => {
                        while let Some(event) = events.recv().await {
                            let flow = this.update(cx, |store, cx| {
                                cx.notify();
                                store.apply(event)
                            });
                            match flow {
                                Ok(Flow::Continue) => {}
                                Ok(Flow::Resubscribe) => {
                                    resubscribe_now = true;
                                    break;
                                }
                                Err(_) => return,
                            }
                        }
                    }
                    Err(_) => {
                        let disconnected = this.update(cx, |store, cx| {
                            store.connected = false;
                            cx.notify();
                        });
                        if disconnected.is_err() {
                            return;
                        }
                    }
                }
                if !resubscribe_now {
                    cx.background_executor().timer(RETRY).await;
                }
            }
        }));
    }
}

/// The newest [`MAX_LOG_BYTES`] of `text`, cut on a character boundary.
fn bounded(mut text: String) -> String {
    if text.len() > MAX_LOG_BYTES {
        let mut start = text.len() - MAX_LOG_BYTES;
        while !text.is_char_boundary(start) {
            start += 1;
        }
        text.drain(..start);
    }
    text
}

impl Consumed for RuntimeStore {
    fn consumers(&mut self) -> &mut usize {
        &mut self.consumers
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.connect(cx);
    }

    fn stop(&mut self, _: &mut Context<Self>) {
        // Dropping the task releases the subscription and ignores late events.
        self.connection = None;
    }
}

#[cfg(test)]
mod tests {
    use presentation::ipc::comfy_dto::{LifecycleDto, LogChunkDto};

    use super::*;

    fn status(lifecycle: LifecycleDto, request: Option<&str>) -> ComfyStatusDto {
        ComfyStatusDto {
            lifecycle,
            session: None,
            failure: None,
            pending_operation: None,
            recovery: None,
            origin: None,
            pending_close_request: request.map(str::to_owned),
        }
    }

    fn chunk(text: &str) -> LogChunkDto {
        LogChunkDto {
            cursor: 1.,
            session_id: "session".into(),
            text: text.into(),
        }
    }

    #[test]
    fn a_snapshot_replaces_the_log_and_events_extend_it() {
        let mut store = RuntimeStore {
            log: "stale".into(),
            ..Default::default()
        };
        let flow = store.apply(ComfyEventDto::Snapshot {
            cursor: 2.,
            status: status(LifecycleDto::Running, Some("close-1")),
            logs: vec![chunk("\x1b[32mone\x1b[0m\n"), chunk("two")],
            gap: false,
        });
        assert_eq!(flow, Flow::Continue);
        assert_eq!(store.log(), "one\ntwo");
        assert_eq!((store.log_end(), store.log_generation()), (7, 1));
        assert!(store.connected());
        assert_eq!(store.close_request(), Some("close-1"));

        store.apply(ComfyEventDto::Log {
            chunk: chunk("\r50%"),
        });
        assert_eq!(store.log(), "one\ntwo\r50%");
        assert_eq!((store.log_end(), store.log_generation()), (11, 1));

        store.apply(ComfyEventDto::State {
            cursor: 3.,
            status: status(LifecycleDto::Stopping, None),
        });
        assert_eq!(store.status().unwrap().lifecycle, LifecycleDto::Stopping);
        // Only a close event resolves the request.
        assert_eq!(store.close_request(), Some("close-1"));
        store.apply(ComfyEventDto::CloseRequested { request_id: None });
        assert_eq!(store.close_request(), None);
    }

    #[test]
    fn a_gap_resubscribes() {
        let mut store = RuntimeStore::default();
        assert_eq!(
            store.apply(ComfyEventDto::Gap { cursor: 9. }),
            Flow::Resubscribe
        );
    }

    #[test]
    fn the_log_keeps_its_newest_256_kib_on_a_character_boundary() {
        let mut store = RuntimeStore::default();
        store.apply(ComfyEventDto::Log {
            chunk: chunk(&"ก".repeat(MAX_LOG_BYTES / 3)),
        });
        store.apply(ComfyEventDto::Log {
            chunk: chunk("end"),
        });
        assert!(store.log().len() <= MAX_LOG_BYTES);
        assert!(store.log().len() > MAX_LOG_BYTES - 4);
        assert!(store.log().ends_with("กend"));
        assert_eq!(store.log_end(), (MAX_LOG_BYTES / 3 * 3 + 3) as u64);
    }
}
