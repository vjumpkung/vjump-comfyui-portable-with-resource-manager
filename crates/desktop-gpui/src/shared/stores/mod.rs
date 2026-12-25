//! State several pages share, each in one entity. A store talks to the backend only while
//! somebody uses it, and pages read stores instead of subscribing themselves.
//!
//! ```ignore
//! // In a page's constructor: keeps the store running until the page is released, and
//! // redraws the page when the store changes.
//! let runtime = RuntimeStore::acquire(cx);
//! let lifecycle = runtime.read(cx).status().map(|status| status.lifecycle);
//! ```

use gpui_kit::{App, AppContext as _, Context, Entity, Global};

mod downloads;
mod library;
mod nodes;
mod runtime;
mod settings;
mod setup_status;

pub use downloads::DownloadsStore;
#[cfg(test)]
pub(crate) use downloads::tests as downloads_tests;
pub use library::LibraryStore;
pub use nodes::{NodeLogEntry, NodeOperationWatch, NodesStore, is_terminal_phase};
pub use runtime::{PendingActions, RuntimeStore};
pub use settings::{SettingsStore, update_input};
pub use setup_status::SetupStatusStore;

/// How long a store waits before subscribing again.
pub(crate) const RETRY: std::time::Duration = std::time::Duration::from_secs(2);

/// The handles of every shared store.
#[derive(Clone)]
pub struct Stores {
    pub runtime: Entity<RuntimeStore>,
    pub downloads: Entity<DownloadsStore>,
    pub library: Entity<LibraryStore>,
    pub nodes: Entity<NodesStore>,
    pub settings: Entity<SettingsStore>,
    pub setup_status: Entity<SetupStatusStore>,
}

impl Global for Stores {}

impl Stores {
    /// Creates the stores. They stay idle until somebody acquires them.
    pub fn install(cx: &mut App) {
        let stores = Self {
            runtime: cx.new(|_| RuntimeStore::default()),
            downloads: cx.new(|_| DownloadsStore::default()),
            library: cx.new(|_| LibraryStore::default()),
            nodes: cx.new(|_| NodesStore::default()),
            settings: cx.new(|_| SettingsStore::default()),
            setup_status: cx.new(|_| SetupStatusStore::default()),
        };
        cx.set_global(stores);
    }

    /// Panics before [`Stores::install`].
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }
}

/// A store whose subscription or polling runs only while it has consumers.
pub(crate) trait Consumed: Sized + 'static {
    fn consumers(&mut self) -> &mut usize;
    /// The first consumer arrived.
    fn start(&mut self, cx: &mut Context<Self>);
    /// The last consumer left.
    fn stop(&mut self, cx: &mut Context<Self>);
}

/// Registers the calling view as a consumer of `store` until it is released, and redraws
/// it when the store changes.
pub(crate) fn consume<S: Consumed, V: 'static>(store: Entity<S>, cx: &mut Context<V>) -> Entity<S> {
    store.update(cx, |store, cx| {
        *store.consumers() += 1;
        if *store.consumers() == 1 {
            store.start(cx);
        }
    });
    cx.observe(&store, |_, _, cx| cx.notify()).detach();
    let consumed = store.clone();
    cx.on_release(move |_, cx| {
        consumed.update(cx, |store, cx| {
            *store.consumers() -= 1;
            if *store.consumers() == 0 {
                store.stop(cx);
            }
        });
    })
    .detach();
    store
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;

    #[derive(Default)]
    struct Probe {
        consumers: usize,
        starts: usize,
        stops: usize,
    }

    impl Consumed for Probe {
        fn consumers(&mut self) -> &mut usize {
            &mut self.consumers
        }
        fn start(&mut self, _: &mut Context<Self>) {
            self.starts += 1;
        }
        fn stop(&mut self, _: &mut Context<Self>) {
            self.stops += 1;
        }
    }

    struct View;

    #[gpui_kit::test]
    fn a_store_runs_from_its_first_consumer_to_its_last(cx: &mut TestAppContext) {
        let probe = cx.new(|_| Probe::default());
        let first = cx.new(|cx| {
            consume(probe.clone(), cx);
            View
        });
        let second = cx.new(|cx| {
            consume(probe.clone(), cx);
            View
        });
        cx.read(|cx| assert_eq!((probe.read(cx).starts, probe.read(cx).stops), (1, 0)));

        drop(first);
        cx.update(|_| {});
        cx.run_until_parked();
        cx.read(|cx| assert_eq!(probe.read(cx).stops, 0));

        drop(second);
        cx.update(|_| {});
        cx.run_until_parked();
        cx.read(|cx| assert_eq!((probe.read(cx).starts, probe.read(cx).stops), (1, 1)));
    }
}
