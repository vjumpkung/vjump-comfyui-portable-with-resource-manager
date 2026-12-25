//! The setup status, polled like the web query: quickly during a run, slowly otherwise.

use std::time::Duration;

use gpui_kit::{App, AppContext as _, Context, Entity, Task};
use presentation::{
    commands::env,
    ipc::{
        env_dto::{SetupPhaseDto, SetupStatusDto},
        error::IpcError,
    },
};

use super::{Consumed, Stores, consume};
use crate::shared::backend::Backend;

#[derive(Default)]
pub struct SetupStatusStore {
    data: Option<SetupStatusDto>,
    error: Option<IpcError>,
    requested: u64,
    applied: u64,
    consumers: usize,
    polling: Option<Task<()>>,
}

fn poll_interval(data: Option<&SetupStatusDto>) -> Duration {
    match data {
        Some(status) if status.phase == SetupPhaseDto::RunInProgress => Duration::from_millis(1500),
        _ => Duration::from_secs(5),
    }
}

impl SetupStatusStore {
    pub fn acquire<V: 'static>(cx: &mut Context<V>) -> Entity<Self> {
        let store = Stores::global(cx).setup_status.clone();
        consume(store, cx)
    }

    /// The last status read; a later failure keeps it.
    pub fn data(&self) -> Option<&SetupStatusDto> {
        self.data.as_ref()
    }

    pub fn error(&self) -> Option<&IpcError> {
        self.error.as_ref()
    }

    /// Nothing has been read yet.
    pub fn is_pending(&self) -> bool {
        self.data.is_none() && self.error.is_none()
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let request = self.read(cx);
        cx.spawn(async move |this, cx| {
            let (number, status) = request.await;
            let _ = this.update(cx, |store, cx| store.loaded(number, status, cx));
        })
        .detach();
    }

    /// Shows a status a command returned, ahead of the next poll.
    pub fn replace(&mut self, status: SetupStatusDto, cx: &mut Context<Self>) {
        self.requested += 1;
        let number = self.requested;
        self.loaded(number, Ok(status), cx);
    }

    fn read(&mut self, cx: &mut App) -> Task<(u64, Result<SetupStatusDto, IpcError>)> {
        self.requested += 1;
        let number = self.requested;
        let command = Backend::call(cx, |state| async move { env::setup_status(&state).await });
        cx.background_spawn(async move { (number, command.await) })
    }

    /// Answers can arrive out of order; an older one is dropped.
    fn loaded(
        &mut self,
        number: u64,
        status: Result<SetupStatusDto, IpcError>,
        cx: &mut Context<Self>,
    ) {
        if self.apply(number, status) {
            cx.notify();
        }
    }

    fn apply(&mut self, number: u64, status: Result<SetupStatusDto, IpcError>) -> bool {
        if number <= self.applied {
            return false;
        }
        self.applied = number;
        match status {
            Ok(status) => {
                self.data = Some(status);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        true
    }
}

impl Consumed for SetupStatusStore {
    fn consumers(&mut self) -> &mut usize {
        &mut self.consumers
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.polling = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(request) = this.update(cx, |store, cx| store.read(cx)) else {
                    return;
                };
                let (number, status) = request.await;
                let Ok(interval) = this.update(cx, |store, cx| {
                    store.loaded(number, status, cx);
                    poll_interval(store.data())
                }) else {
                    return;
                };
                cx.background_executor().timer(interval).await;
            }
        }));
    }

    fn stop(&mut self, _: &mut Context<Self>) {
        self.polling = None;
    }
}

#[cfg(test)]
mod tests {
    use presentation::ipc::env_dto::RootSourceDto;

    use super::*;

    fn status(phase: SetupPhaseDto) -> SetupStatusDto {
        SetupStatusDto {
            phase,
            recovery: None,
            install_root: "root".into(),
            root_source: RootSourceDto::Default,
            active_env: None,
            run: None,
            draft: None,
        }
    }

    #[test]
    fn polls_faster_during_a_run() {
        assert_eq!(poll_interval(None), Duration::from_secs(5));
        let running = status(SetupPhaseDto::RunInProgress);
        assert_eq!(poll_interval(Some(&running)), Duration::from_millis(1500));
        let ready = status(SetupPhaseDto::Ready);
        assert_eq!(poll_interval(Some(&ready)), Duration::from_secs(5));
    }

    #[test]
    fn keeps_the_data_through_a_failure_and_drops_stale_answers() {
        let mut store = SetupStatusStore::default();
        assert!(store.is_pending());
        store.apply(2, Ok(status(SetupPhaseDto::Ready)));
        assert!(!store.apply(1, Ok(status(SetupPhaseDto::NeedsSetup))));
        assert_eq!(store.data().unwrap().phase, SetupPhaseDto::Ready);
        store.apply(3, Err(IpcError::new("unavailable", "no")));
        assert_eq!(store.data().unwrap().phase, SetupPhaseDto::Ready);
        assert_eq!(store.error().unwrap().code, "unavailable");
        assert!(!store.is_pending());
    }
}
