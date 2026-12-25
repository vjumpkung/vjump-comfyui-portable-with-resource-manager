//! `use-nodes.ts`: the custom node list, the live operation log and one operation's status.
//! Events are hints; the list and status reads stay authoritative. Releasing the store
//! never cancels work.

use std::{collections::VecDeque, time::Duration};

use gpui_kit::{App, Context, Entity, Subscription, Task};
use presentation::{
    commands::nodes,
    ipc::{
        error::IpcError,
        node_dto::{NodeEventDto, NodeListDto, OperationDto},
    },
};

use super::{Consumed, RETRY, Stores, consume};
use crate::shared::backend::{Backend, Subscribed, channel_sink};

/// The retained live log lines.
const MAX_LOGS: usize = 300;
/// Log bursts refresh the selected operation at this rate at most.
const LOG_REFRESH: Duration = Duration::from_millis(250);
const LIST_POLL: Duration = Duration::from_secs(5);
const OPERATION_POLL: Duration = Duration::from_secs(1);

/// One live log line.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeLogEntry {
    pub epoch: String,
    pub sequence: f64,
    pub operation_id: String,
    pub line: String,
}

/// Whether an operation in this journal phase is over.
pub fn is_terminal_phase(phase: &str) -> bool {
    phase == "completed" || phase == "failed"
}

/// What an event asks the store to fetch.
#[derive(Debug, PartialEq, Eq)]
enum Refetch {
    Nothing,
    /// The list and the selected operation.
    ListAndOperation,
    /// Everything a node change can touch, including the environment's health.
    NodeState,
}

#[derive(Default)]
pub struct NodesStore {
    list: Option<NodeListDto>,
    error: Option<IpcError>,
    logs: VecDeque<NodeLogEntry>,
    cursor: Option<(String, f64)>,
    state_generation: u64,
    operation_generation: u64,
    requested: u64,
    applied: u64,
    consumers: usize,
    connection: Option<Task<()>>,
    polling: Option<Task<()>>,
    status_timer: Option<Task<()>>,
}

impl NodesStore {
    pub fn acquire<V: 'static>(cx: &mut Context<V>) -> Entity<Self> {
        let store = Stores::global(cx).nodes.clone();
        consume(store, cx)
    }

    /// `None` before the first read.
    pub fn list(&self) -> Option<&NodeListDto> {
        self.list.as_ref()
    }

    /// Why the last list read failed.
    pub fn error(&self) -> Option<&IpcError> {
        self.error.as_ref()
    }

    pub fn is_pending(&self) -> bool {
        self.list.is_none() && self.error.is_none()
    }

    /// The newest live log lines, oldest first.
    pub fn logs(&self) -> &VecDeque<NodeLogEntry> {
        &self.logs
    }

    /// Changes when a node change may have altered the environment too: refetch the
    /// environment information and packages.
    pub fn state_generation(&self) -> u64 {
        self.state_generation
    }

    /// Changes when operation status is worth reading again.
    pub fn operation_generation(&self) -> u64 {
        self.operation_generation
    }

    /// Takes a list a command returned (rescan, resolve).
    pub fn set_list(&mut self, list: NodeListDto, cx: &mut Context<Self>) {
        self.requested += 1;
        let number = self.requested;
        self.loaded(number, Ok(list), cx);
    }

    /// Reads the list and the operation status again.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        self.operation_generation += 1;
        self.fetch_list(cx);
        cx.notify();
    }

    /// `refreshNodeState`: call after every node change, including a failed or cancelled
    /// one.
    pub fn refresh_state(&mut self, cx: &mut Context<Self>) {
        self.state_generation += 1;
        self.refresh(cx);
        let setup = Stores::global(cx).setup_status.clone();
        setup.update(cx, |store, cx| store.refresh(cx));
    }

    fn fetch_list(&mut self, cx: &mut Context<Self>) {
        self.requested += 1;
        let number = self.requested;
        let command = Backend::call(cx, |state| async move { nodes::node_list(&state).await });
        cx.spawn(async move |this, cx| {
            let list = command.await;
            let _ = this.update(cx, |store, cx| store.loaded(number, list, cx));
        })
        .detach();
    }

    fn loaded(&mut self, number: u64, list: Result<NodeListDto, IpcError>, cx: &mut Context<Self>) {
        if number <= self.applied {
            return;
        }
        self.applied = number;
        match list {
            Ok(list) => {
                self.list = Some(list);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    /// Moves the cursor and keeps the log; returns what to read again.
    fn apply(&mut self, event: NodeEventDto) -> Refetch {
        let (epoch, sequence) = match &event {
            NodeEventDto::Snapshot { epoch, sequence } | NodeEventDto::Gap { epoch, sequence } => {
                // Markers always recover, even when their sequence repeats.
                self.cursor = Some((epoch.clone(), *sequence));
                return Refetch::ListAndOperation;
            }
            NodeEventDto::Changed { epoch, sequence }
            | NodeEventDto::Log {
                epoch, sequence, ..
            } => (epoch.clone(), *sequence),
        };
        let previous = self
            .cursor
            .as_ref()
            .filter(|(known, _)| *known == epoch)
            .map(|(_, sequence)| *sequence);
        if previous.is_some_and(|previous| sequence <= previous) {
            return Refetch::Nothing;
        }
        let continuous = previous.is_some_and(|previous| sequence == previous + 1.);
        self.cursor = Some((epoch, sequence));
        // A finished background scan can retry recovery, which changes health too.
        let refetch = match &event {
            NodeEventDto::Changed { .. } => Refetch::NodeState,
            _ if !continuous => Refetch::ListAndOperation,
            _ => Refetch::Nothing,
        };
        if let NodeEventDto::Log {
            epoch,
            sequence,
            operation_id,
            line,
        } = event
        {
            self.logs.push_back(NodeLogEntry {
                epoch,
                sequence,
                operation_id,
                line,
            });
            while self.logs.len() > MAX_LOGS {
                self.logs.pop_front();
            }
        }
        refetch
    }

    fn event(&mut self, event: NodeEventDto, cx: &mut Context<Self>) {
        let log = matches!(event, NodeEventDto::Log { .. });
        let lines = self.logs.len();
        let last = self.logs.back().map(|entry| entry.sequence);
        match self.apply(event) {
            Refetch::Nothing => {}
            Refetch::ListAndOperation => self.refresh(cx),
            Refetch::NodeState => self.refresh_state(cx),
        }
        if lines != self.logs.len() || last != self.logs.back().map(|entry| entry.sequence) {
            cx.notify();
        }
        if log && self.status_timer.is_none() {
            self.status_timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(LOG_REFRESH).await;
                let _ = this.update(cx, |store, cx| {
                    store.status_timer = None;
                    store.operation_generation += 1;
                    cx.notify();
                });
            }));
        }
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        self.connection = Some(cx.spawn(async move |this, cx| {
            let mut reconnecting = false;
            loop {
                let (sink, mut events) = channel_sink();
                let subscribe = cx.update(|cx: &mut App| {
                    Backend::call(cx, move |state| async move {
                        let id = nodes::node_subscribe(&state, sink).await?;
                        Ok(Subscribed::new(async move {
                            nodes::node_unsubscribe(&state, id).await
                        }))
                    })
                });
                match subscribe.await {
                    Ok(_subscribed) => {
                        if std::mem::take(&mut reconnecting)
                            && this.update(cx, |store, cx| store.refresh(cx)).is_err()
                        {
                            return;
                        }
                        while let Some(event) = events.recv().await {
                            if this.update(cx, |store, cx| store.event(event, cx)).is_err() {
                                return;
                            }
                        }
                        reconnecting = true;
                    }
                    Err(_) => reconnecting = true,
                }
                cx.background_executor().timer(RETRY).await;
            }
        }));
    }
}

impl Consumed for NodesStore {
    fn consumers(&mut self) -> &mut usize {
        &mut self.consumers
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.connect(cx);
        self.polling = Some(cx.spawn(async move |this, cx| {
            loop {
                // Polling continues when the event channel is silent or fails.
                if this.update(cx, |store, cx| store.fetch_list(cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(LIST_POLL).await;
            }
        }));
    }

    fn stop(&mut self, _: &mut Context<Self>) {
        self.connection = None;
        self.polling = None;
        self.status_timer = None;
        // A page opened later starts a new live log.
        self.logs.clear();
        self.cursor = None;
    }
}

/// `useNodeOperation`: the status of one operation, read every second until it is final.
///
/// ```ignore
/// let id = operation.id.clone();
/// let watch = cx.new(|cx| NodeOperationWatch::new(id, cx));
/// cx.observe(&watch, |_, _, cx| cx.notify()).detach();
/// ```
pub struct NodeOperationWatch {
    id: String,
    data: Option<OperationDto>,
    error: Option<IpcError>,
    generation: u64,
    polling: Option<Task<()>>,
    _nodes: Subscription,
}

impl NodeOperationWatch {
    pub fn new(id: String, cx: &mut Context<Self>) -> Self {
        let nodes = Stores::global(cx).nodes.clone();
        let generation = nodes.read(cx).operation_generation;
        // The store asks for a fresh read, also of a finished operation.
        let subscription = cx.observe(&nodes, |this: &mut Self, nodes, cx| {
            let generation = nodes.read(cx).operation_generation;
            if generation != this.generation {
                this.generation = generation;
                this.poll(cx);
            }
        });
        let mut watch = Self {
            id,
            data: None,
            error: None,
            generation,
            polling: None,
            _nodes: subscription,
        };
        watch.poll(cx);
        watch
    }

    pub fn data(&self) -> Option<&OperationDto> {
        self.data.as_ref()
    }

    pub fn error(&self) -> Option<&IpcError> {
        self.error.as_ref()
    }

    pub fn is_pending(&self) -> bool {
        self.data.is_none() && self.error.is_none()
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        let id = self.id.clone();
        self.polling = Some(cx.spawn(async move |this, cx| {
            loop {
                let id = id.clone();
                let read = cx.update(|cx: &mut App| {
                    Backend::call(cx, move |state| async move {
                        nodes::node_operation_status(&state, id).await
                    })
                });
                let status = read.await;
                let Ok(wait) = this.update(cx, |watch, cx| watch.loaded(status, cx)) else {
                    return;
                };
                let Some(wait) = wait else {
                    return;
                };
                cx.background_executor().timer(wait).await;
            }
        }));
    }

    /// Takes one read and says when to read again.
    fn loaded(
        &mut self,
        status: Result<OperationDto, IpcError>,
        cx: &mut Context<Self>,
    ) -> Option<Duration> {
        cx.notify();
        match status {
            Ok(status) => {
                let done = is_terminal_phase(&status.phase);
                self.data = Some(status);
                self.error = None;
                (!done).then_some(OPERATION_POLL)
            }
            Err(error) => {
                self.error = Some(error);
                Some(LIST_POLL)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changed(epoch: &str, sequence: f64) -> NodeEventDto {
        NodeEventDto::Changed {
            epoch: epoch.into(),
            sequence,
        }
    }

    fn log(sequence: f64) -> NodeEventDto {
        NodeEventDto::Log {
            epoch: "a".into(),
            sequence,
            operation_id: "op".into(),
            line: format!("line {sequence}"),
        }
    }

    fn marker(epoch: &str, sequence: f64) -> NodeEventDto {
        NodeEventDto::Snapshot {
            epoch: epoch.into(),
            sequence,
        }
    }

    #[test]
    fn markers_always_recover_and_old_events_are_ignored() {
        let mut store = NodesStore::default();
        assert_eq!(store.apply(marker("a", 4.)), Refetch::ListAndOperation);
        assert_eq!(store.apply(marker("a", 4.)), Refetch::ListAndOperation);
        assert_eq!(store.apply(log(4.)), Refetch::Nothing);
        assert!(store.logs().is_empty());
        assert_eq!(
            store.apply(NodeEventDto::Gap {
                epoch: "a".into(),
                sequence: 9.
            }),
            Refetch::ListAndOperation
        );
    }

    #[test]
    fn a_skipped_or_new_epoch_refetches_and_a_change_refreshes_everything() {
        let mut store = NodesStore::default();
        store.apply(marker("a", 1.));
        assert_eq!(store.apply(log(2.)), Refetch::Nothing);
        assert_eq!(store.apply(log(5.)), Refetch::ListAndOperation);
        assert_eq!(store.apply(changed("a", 6.)), Refetch::NodeState);
        assert_eq!(store.apply(changed("b", 1.)), Refetch::NodeState);
        assert_eq!(store.logs().len(), 2);
    }

    #[test]
    fn the_log_keeps_its_newest_300_lines() {
        let mut store = NodesStore::default();
        store.apply(marker("a", 0.));
        for sequence in 1..=305 {
            store.apply(log(f64::from(sequence)));
        }
        assert_eq!(store.logs().len(), MAX_LOGS);
        assert_eq!(store.logs().front().unwrap().line, "line 6");
    }

    #[test]
    fn completed_and_failed_are_the_final_phases() {
        assert!(is_terminal_phase("completed") && is_terminal_phase("failed"));
        assert!(!is_terminal_phase("publish_intent"));
    }
}
