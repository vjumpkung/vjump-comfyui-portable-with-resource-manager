//! `downloads-store.ts`: the download queue with the newest progress of running jobs.
//! Releasing the store never stops a download.

use std::collections::HashMap;

use gpui_kit::{App, Context, Entity, Task};
use presentation::{
    commands::downloads,
    ipc::download_dto::{
        DownloadCursorDto, DownloadEventDto, DownloadJobDto, DownloadStateDto, ProgressDto,
    },
};

use super::{Consumed, RETRY, Stores, consume};
use crate::shared::backend::{Backend, Subscribed, channel_sink};

#[derive(Default)]
pub struct DownloadsStore {
    jobs: Vec<DownloadJobDto>,
    progress: HashMap<String, ProgressDto>,
    connected: bool,
    cursor: Option<DownloadCursorDto>,
    consumers: usize,
    connection: Option<Task<()>>,
}

impl DownloadsStore {
    pub fn acquire<V: 'static>(cx: &mut Context<V>) -> Entity<Self> {
        let store = Stores::global(cx).downloads.clone();
        consume(store, cx)
    }

    /// Every job, in the order it was first seen.
    pub fn jobs(&self) -> &[DownloadJobDto] {
        &self.jobs
    }

    pub fn job(&self, id: &str) -> Option<&DownloadJobDto> {
        self.jobs.iter().find(|job| job.id == id)
    }

    /// The latest progress sample of a running job.
    pub fn progress(&self, id: &str) -> Option<&ProgressDto> {
        self.progress.get(id)
    }

    pub fn connected(&self) -> bool {
        self.connected
    }

    /// Applies one event; `false` asks for a new subscription after a gap.
    fn apply(&mut self, event: DownloadEventDto) -> bool {
        match event {
            DownloadEventDto::Snapshot { cursor, jobs, .. } => {
                self.cursor = Some(cursor);
                self.jobs = jobs;
                self.progress.clear();
                self.connected = true;
            }
            DownloadEventDto::State { cursor, job } => {
                self.cursor = Some(cursor);
                let known = self.jobs.iter_mut().find(|known| known.id == job.id);
                // A late state of an older attempt must not overwrite a newer one.
                if known
                    .as_ref()
                    .is_some_and(|known| known.generation > job.generation)
                {
                    return true;
                }
                if job.state != DownloadStateDto::Downloading {
                    self.progress.remove(&job.id);
                }
                match known {
                    Some(known) => *known = *job,
                    None => self.jobs.push(*job),
                }
            }
            DownloadEventDto::Removed { cursor, id } => {
                self.cursor = Some(cursor);
                self.jobs.retain(|job| job.id != id);
                self.progress.remove(&id);
            }
            DownloadEventDto::Progress { cursor, progress } => {
                self.cursor = Some(cursor);
                if self
                    .job(&progress.id)
                    .is_some_and(|job| job.generation == progress.generation)
                {
                    self.progress.insert(progress.id.clone(), progress);
                }
            }
            DownloadEventDto::Gap { cursor } => {
                self.cursor = Some(cursor);
                return false;
            }
        }
        true
    }

    fn connect(&mut self, cx: &mut Context<Self>) {
        self.connection = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(after) = this.read_with(cx, |store, _| store.cursor.clone()) else {
                    return;
                };
                let (sink, mut events) = channel_sink();
                let subscribe = cx.update(|cx: &mut App| {
                    Backend::call(cx, move |state| async move {
                        let id = downloads::dl_subscribe(&state, after, sink).await?;
                        Ok(Subscribed::new(async move {
                            downloads::dl_unsubscribe(&state, id).await
                        }))
                    })
                });
                let mut resubscribe_now = false;
                match subscribe.await {
                    Ok(_subscribed) => {
                        while let Some(event) = events.recv().await {
                            let applied = this.update(cx, |store, cx| {
                                cx.notify();
                                store.apply(event)
                            });
                            match applied {
                                Ok(true) => {}
                                Ok(false) => {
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

impl Consumed for DownloadsStore {
    fn consumers(&mut self) -> &mut usize {
        &mut self.consumers
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.connect(cx);
    }

    fn stop(&mut self, _: &mut Context<Self>) {
        self.connection = None;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use presentation::ipc::download_dto::{
        DestinationDto, EngineDto, ProviderDto, SizeDto, SizeKindDto,
    };

    use super::*;

    fn size() -> SizeDto {
        SizeDto {
            kind: SizeKindDto::Exact,
            bytes: Some(10.),
        }
    }

    fn cursor(sequence: f64) -> DownloadCursorDto {
        DownloadCursorDto {
            epoch: "epoch".into(),
            sequence,
        }
    }

    pub(crate) fn job(id: &str, state: DownloadStateDto, generation: f64) -> DownloadJobDto {
        DownloadJobDto {
            id: id.into(),
            state,
            provider: ProviderDto::Direct,
            label: id.into(),
            destination: DestinationDto {
                root_id: "models".into(),
                category: "loras".into(),
                subdirectory: String::new(),
                filename: id.into(),
                relative_path: id.into(),
            },
            size: size(),
            bytes_done: 0.,
            requested_engine: EngineDto::Native,
            effective_engine: EngineDto::Native,
            estimated: false,
            restarts_from_zero: false,
            generation,
            retry_count: 0,
            retry_at: None,
            error: None,
            decision_id: None,
            conflict_current: None,
            finalizing: false,
            expected_sha256: None,
            verified: false,
            created_at: 0.,
            updated_at: 0.,
        }
    }

    /// Puts `jobs` in the store, for page tests.
    pub(crate) fn fill(store: &mut DownloadsStore, jobs: Vec<DownloadJobDto>) {
        store.jobs = jobs;
    }

    fn progress(id: &str, generation: f64) -> ProgressDto {
        ProgressDto {
            id: id.into(),
            generation,
            bytes: 1.,
            total: size(),
            bytes_per_second: 0.,
            eta_seconds: None,
            estimated: false,
        }
    }

    fn state(job: DownloadJobDto) -> DownloadEventDto {
        DownloadEventDto::State {
            cursor: cursor(2.),
            job: Box::new(job),
        }
    }

    #[test]
    fn a_snapshot_replaces_the_queue_and_events_update_it_in_place() {
        let mut store = DownloadsStore::default();
        store.progress.insert("old".into(), progress("old", 1.));
        store.apply(DownloadEventDto::Snapshot {
            cursor: cursor(1.),
            jobs: vec![job("a", DownloadStateDto::Downloading, 1.)],
            gap: false,
        });
        assert!(store.connected() && store.progress("old").is_none());

        store.apply(state(job("b", DownloadStateDto::Queued, 1.)));
        store.apply(state(job("a", DownloadStateDto::Downloading, 2.)));
        let ids: Vec<&str> = store.jobs().iter().map(|job| job.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);

        store.apply(DownloadEventDto::Removed {
            cursor: cursor(3.),
            id: "a".into(),
        });
        assert!(store.job("a").is_none());
    }

    #[test]
    fn late_states_and_foreign_progress_are_ignored() {
        let mut store = DownloadsStore::default();
        store.apply(state(job("a", DownloadStateDto::Downloading, 2.)));
        store.apply(state(job("a", DownloadStateDto::Failed, 1.)));
        assert_eq!(store.job("a").unwrap().state, DownloadStateDto::Downloading);

        let sample = |id, generation| DownloadEventDto::Progress {
            cursor: cursor(4.),
            progress: progress(id, generation),
        };
        store.apply(sample("a", 1.));
        store.apply(sample("unknown", 2.));
        assert!(store.progress("a").is_none() && store.progress("unknown").is_none());
        store.apply(sample("a", 2.));
        assert!(store.progress("a").is_some());

        // A job that stops downloading loses its sample.
        store.apply(state(job("a", DownloadStateDto::Paused, 2.)));
        assert!(store.progress("a").is_none());
    }

    #[test]
    fn a_gap_resubscribes_from_the_newest_cursor() {
        let mut store = DownloadsStore::default();
        assert!(!store.apply(DownloadEventDto::Gap { cursor: cursor(7.) }));
        assert_eq!(store.cursor, Some(cursor(7.)));
    }
}
