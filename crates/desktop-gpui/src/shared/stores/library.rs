//! `library-store.ts`: the model list. Each change notice refetches it once, and notices
//! that arrive during a fetch cause exactly one more.

use std::sync::Arc;

use gpui_kit::{App, AppContext as _, Context, Entity, Task};
use presentation::{
    commands::library,
    ipc::{
        error::IpcError,
        library_dto::{LibrarySnapshotDto, LibraryStatusDto, ModelEventDto},
    },
};

use super::{Consumed, RETRY, Stores, consume};
use crate::shared::backend::{Backend, Subscribed, channel_sink, internal_error};

#[derive(Default)]
pub struct LibraryStore {
    snapshot: Option<Arc<LibrarySnapshotDto>>,
    status: Option<LibraryStatusDto>,
    connected: bool,
    rescanning: bool,
    fetching: bool,
    fetch_again: bool,
    consumers: usize,
    connection: Option<Task<()>>,
}

impl LibraryStore {
    pub fn acquire<V: 'static>(cx: &mut Context<V>) -> Entity<Self> {
        let store = Stores::global(cx).library.clone();
        consume(store, cx)
    }

    /// The loaded list; `None` before the first fetch.
    pub fn snapshot(&self) -> Option<&Arc<LibrarySnapshotDto>> {
        self.snapshot.as_ref()
    }

    /// The newest status, which can be ahead of the loaded list.
    pub fn status(&self) -> Option<&LibraryStatusDto> {
        self.status.as_ref()
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    pub fn rescanning(&self) -> bool {
        self.rescanning
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if !self.begin_fetch() {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                let command = cx.update(|cx: &mut App| {
                    Backend::call(cx, |state| async move { library::model_list(&state).await })
                });
                let fetched = command.await;
                let again = this.update(cx, |store, cx| {
                    cx.notify();
                    store.end_fetch(fetched.ok())
                });
                if !matches!(again, Ok(true)) {
                    return;
                }
            }
        })
        .detach();
    }

    /// `true` when the caller should fetch; otherwise the running fetch repeats once.
    fn begin_fetch(&mut self) -> bool {
        if self.fetching {
            self.fetch_again = true;
            return false;
        }
        self.fetching = true;
        self.fetch_again = false;
        true
    }

    /// Takes a fetch result; `true` to fetch again. A failure waits for the next notice.
    fn end_fetch(&mut self, fetched: Option<LibrarySnapshotDto>) -> bool {
        let again = fetched.is_some() && std::mem::take(&mut self.fetch_again);
        if let Some(snapshot) = fetched {
            self.replace(snapshot);
        }
        self.fetching = again;
        again
    }

    pub(crate) fn replace(&mut self, snapshot: LibrarySnapshotDto) {
        self.status = Some(snapshot.status.clone());
        self.snapshot = Some(Arc::new(snapshot));
    }

    /// Resolves when the backend finished the scan.
    pub fn rescan(&mut self, cx: &mut Context<Self>) -> Task<Result<(), IpcError>> {
        self.rescanning = true;
        cx.notify();
        let command = Backend::call(
            cx,
            |state| async move { library::model_rescan(&state).await },
        );
        let (done, result) = tokio::sync::oneshot::channel();
        cx.spawn(async move |this, cx| {
            let scanned = command.await;
            let outcome = scanned.as_ref().map(|_| ()).map_err(Clone::clone);
            let _ = this.update(cx, |store, cx| {
                store.rescanning = false;
                if let Ok(snapshot) = scanned {
                    store.replace(snapshot);
                }
                cx.notify();
            });
            let _ = done.send(outcome);
        })
        .detach();
        cx.background_spawn(async move { result.await.unwrap_or_else(|_| Err(internal_error())) })
    }

    fn apply(&mut self, event: ModelEventDto, cx: &mut Context<Self>) {
        let (ModelEventDto::Snapshot { status, .. } | ModelEventDto::Changed { status, .. }) =
            event;
        self.status = Some(status);
        self.connected = true;
        cx.notify();
        self.refresh(cx);
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        self.connection = Some(cx.spawn(async move |this, cx| {
            loop {
                let (sink, mut events) = channel_sink();
                let subscribe = cx.update(|cx: &mut App| {
                    Backend::call(cx, move |state| async move {
                        let id = library::model_subscribe(&state, sink).await?;
                        Ok(Subscribed::new(async move {
                            library::model_unsubscribe(&state, id).await
                        }))
                    })
                });
                match subscribe.await {
                    Ok(_subscribed) => {
                        while let Some(event) = events.recv().await {
                            if this.update(cx, |store, cx| store.apply(event, cx)).is_err() {
                                return;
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
                cx.background_executor().timer(RETRY).await;
            }
        }));
    }
}

impl Consumed for LibraryStore {
    fn consumers(&mut self) -> &mut usize {
        &mut self.consumers
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.connect(cx);
        self.refresh(cx);
    }

    fn stop(&mut self, _: &mut Context<Self>) {
        self.connection = None;
    }
}

#[cfg(test)]
mod tests {
    use presentation::ipc::library_dto::WatcherStateDto;

    use super::*;

    fn snapshot(revision: f64) -> LibrarySnapshotDto {
        LibrarySnapshotDto {
            revision,
            models: Vec::new(),
            status: LibraryStatusDto {
                sequence: revision,
                roots: Vec::new(),
                warnings: Vec::new(),
                scanning: false,
                watcher: WatcherStateDto::Native,
            },
        }
    }

    #[test]
    fn notices_during_a_fetch_cause_exactly_one_more() {
        let mut store = LibraryStore::default();
        assert!(store.begin_fetch());
        assert!(!store.begin_fetch());
        assert!(!store.begin_fetch());
        assert!(store.end_fetch(Some(snapshot(1.))));
        assert!(!store.end_fetch(Some(snapshot(2.))));
        assert_eq!(store.snapshot().unwrap().revision, 2.);
        assert_eq!(store.status().unwrap().sequence, 2.);
        assert!(store.begin_fetch());
    }

    #[test]
    fn a_failed_fetch_keeps_the_list_and_waits_for_the_next_notice() {
        let mut store = LibraryStore::default();
        store.replace(snapshot(1.));
        assert!(store.begin_fetch());
        assert!(!store.begin_fetch());
        assert!(!store.end_fetch(None));
        assert_eq!(store.snapshot().unwrap().revision, 1.);
        assert!(store.begin_fetch());
    }
}
