//! The stored settings, saved optimistically: the new value shows at once and comes back
//! out when the save fails.

use gpui_kit::{AppContext as _, Context, Entity, Task};
use presentation::{
    commands::settings,
    ipc::{
        dto::{SettingsDto, UpdateSettingsDto},
        error::IpcError,
    },
};

use super::{Consumed, Stores, consume};
use crate::shared::backend::{Backend, internal_error};

#[derive(Default)]
pub struct SettingsStore {
    data: Option<SettingsDto>,
    error: Option<IpcError>,
    saving: bool,
    /// Counts reads and saves, so that an older read cannot overwrite a newer value.
    revision: u64,
    consumers: usize,
}

/// The complete settings as `settings_set` takes them.
pub fn update_input(settings: &SettingsDto) -> UpdateSettingsDto {
    UpdateSettingsDto {
        download_concurrency: settings.download_concurrency,
        hf_engine: settings.hf_engine,
        close_behavior: settings.close_behavior,
        theme: settings.theme,
        language: settings.language,
        registry_cache_ttl: settings.registry_cache_ttl,
        bandwidth_cap_kib_s: settings.bandwidth_cap_kib_s,
        skip_security_confirmations: settings.skip_security_confirmations,
    }
}

impl SettingsStore {
    pub fn acquire<V: 'static>(cx: &mut Context<V>) -> Entity<Self> {
        let store = Stores::global(cx).settings.clone();
        consume(store, cx)
    }

    /// `None` until they load.
    pub fn data(&self) -> Option<&SettingsDto> {
        self.data.as_ref()
    }

    /// Why the last read failed.
    pub fn error(&self) -> Option<&IpcError> {
        self.error.as_ref()
    }

    /// A save is in flight; controls that save are disabled meanwhile.
    pub fn saving(&self) -> bool {
        self.saving
    }

    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        self.revision += 1;
        let revision = self.revision;
        let command = Backend::call(
            cx,
            |state| async move { settings::settings_get(&state).await },
        );
        cx.spawn(async move |this, cx| {
            let loaded = command.await;
            let _ = this.update(cx, |store, cx| store.loaded(revision, loaded, cx));
        })
        .detach();
    }

    fn loaded(
        &mut self,
        revision: u64,
        loaded: Result<SettingsDto, IpcError>,
        cx: &mut Context<Self>,
    ) {
        if revision != self.revision {
            return;
        }
        match loaded {
            Ok(data) => {
                self.data = Some(data);
                self.error = None;
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }

    /// Saves the complete settings. Only one save runs at a time.
    ///
    /// ```ignore
    /// let Some(mut next) = store.read(cx).data().cloned() else { return };
    /// next.download_concurrency = 4;
    /// let task = store.update(cx, |store, cx| store.update(next, cx));
    /// ```
    pub fn update(
        &mut self,
        next: SettingsDto,
        cx: &mut Context<Self>,
    ) -> Task<Result<SettingsDto, IpcError>> {
        if self.saving {
            return Task::ready(Err(IpcError::new(
                "settings_save_pending",
                "The settings are still being saved.",
            )));
        }
        let input = update_input(&next);
        let previous = self.begin_save(next);
        cx.notify();
        let command = Backend::call(cx, |state| async move {
            settings::settings_set(&state, input).await
        });
        let (done, result) = tokio::sync::oneshot::channel();
        cx.spawn(async move |this, cx| {
            let saved = command.await;
            let _ = this.update(cx, |store, cx| {
                store.end_save(previous, saved.as_ref().ok().cloned());
                cx.notify();
            });
            let _ = done.send(saved);
        })
        .detach();
        cx.background_spawn(async move { result.await.unwrap_or_else(|_| Err(internal_error())) })
    }

    /// Shows `next` and returns what it replaced.
    fn begin_save(&mut self, next: SettingsDto) -> Option<SettingsDto> {
        self.saving = true;
        self.revision += 1;
        self.data.replace(next)
    }

    fn end_save(&mut self, previous: Option<SettingsDto>, saved: Option<SettingsDto>) {
        self.saving = false;
        self.data = saved.or(previous);
    }
}

impl Consumed for SettingsStore {
    fn consumers(&mut self) -> &mut usize {
        &mut self.consumers
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        self.refresh(cx);
    }

    fn stop(&mut self, _: &mut Context<Self>) {}
}

#[cfg(test)]
mod tests {
    use presentation::ipc::dto::{CloseBehaviorDto, HfEngineDto, LanguageDto, ThemeDto};

    use super::*;

    fn value(theme: ThemeDto) -> SettingsDto {
        SettingsDto {
            download_concurrency: 2,
            hf_engine: HfEngineDto::Native,
            close_behavior: CloseBehaviorDto::Ask,
            theme,
            language: LanguageDto::En,
            registry_cache_ttl: 60,
            bandwidth_cap_kib_s: None,
            skip_security_confirmations: false,
        }
    }

    #[test]
    fn a_save_shows_at_once_and_reverts_when_it_fails() {
        let mut store = SettingsStore {
            data: Some(value(ThemeDto::Light)),
            ..Default::default()
        };
        let previous = store.begin_save(value(ThemeDto::Dark));
        assert!(store.saving());
        assert_eq!(store.data().unwrap().theme, ThemeDto::Dark);
        store.end_save(previous, None);
        assert!(!store.saving());
        assert_eq!(store.data().unwrap().theme, ThemeDto::Light);

        let previous = store.begin_save(value(ThemeDto::Dark));
        store.end_save(previous, Some(value(ThemeDto::System)));
        assert_eq!(store.data().unwrap().theme, ThemeDto::System);
    }
}
