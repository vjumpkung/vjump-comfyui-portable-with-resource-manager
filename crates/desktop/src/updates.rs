//! The signed self-updater: complete-or-nothing build-time configuration and the adapter over
//! `tauri-plugin-updater`.
//!
//! The plugin is used from Rust only (no capability grants its commands to a webview) and is
//! registered only when the build carries a public key and an HTTPS endpoint. The adapter
//! retains the exact release the user reviewed behind an opaque id; installing consumes that id
//! and can never resolve, download or install any other release. Windows installers end the
//! process from inside `install()`, so the application's own background work is stopped before
//! `install()` is called.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use infrastructure::shared::logging::{self, LoggingGuard};
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::UpdaterExt;

use crate::state::AppState;

pub use presentation::updates::{
    Quiesce, Release, ReleaseChannel, ReleaseFault, ReleaseSummary, SignedUpdater,
    UpdaterBuildConfig,
};

/// The configuration compiled into this build, when it is complete.
pub fn from_build_env() -> Option<UpdaterBuildConfig> {
    UpdaterBuildConfig::parse(
        option_env!("VJUMP_UPDATER_PUBKEY"),
        option_env!("VJUMP_UPDATER_ENDPOINT"),
    )
}

/// Classifies a plugin error: anything about the signature or the signed version is a
/// verification failure, everything else a plain failure.
fn fault(error: &tauri_plugin_updater::Error) -> ReleaseFault {
    use tauri_plugin_updater::Error;
    match error {
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => ReleaseFault::Signature,
        _ => ReleaseFault::Other,
    }
}

/// The plugin's endpoint check.
pub struct PluginChannel<R: Runtime>(AppHandle<R>);

impl<R: Runtime> PluginChannel<R> {
    /// The updater plugin must have been registered with a complete configuration.
    pub fn new(app: AppHandle<R>) -> Self {
        Self(app)
    }
}

#[async_trait]
impl<R: Runtime> ReleaseChannel for PluginChannel<R> {
    async fn check(&self) -> Result<Option<Box<dyn Release>>, ReleaseFault> {
        let updater = self.0.updater().map_err(|error| {
            tracing::warn!(%error, "the updater could not be prepared");
            fault(&error)
        })?;
        match updater.check().await {
            Ok(Some(update)) => Ok(Some(Box::new(PluginRelease {
                update,
                app: self.0.clone(),
            }))),
            Ok(None) => Ok(None),
            Err(error) => {
                tracing::warn!(%error, "the update check failed");
                Err(fault(&error))
            }
        }
    }
}

/// The exact `Update` the plugin returned.
struct PluginRelease<R: Runtime> {
    update: tauri_plugin_updater::Update,
    app: AppHandle<R>,
}

#[async_trait]
impl<R: Runtime> Release for PluginRelease<R> {
    fn summary(&self) -> ReleaseSummary {
        ReleaseSummary {
            version: self.update.version.clone(),
            date: self.update.date.map(|date| date.date().to_string()),
            notes: self.update.body.clone(),
        }
    }

    async fn download(
        &self,
        on_chunk: &mut (dyn FnMut(u64, Option<u64>) + Send),
    ) -> Result<Vec<u8>, ReleaseFault> {
        // The plugin verifies the package signature against the build's public key.
        self.update
            .download(|chunk, total| on_chunk(chunk as u64, total), || {})
            .await
            .map_err(|error| {
                tracing::warn!(%error, "the update could not be downloaded and verified");
                fault(&error)
            })
    }

    fn install(&self, package: Vec<u8>) -> Result<(), ReleaseFault> {
        self.update.install(package).map_err(|error| {
            // The tracing worker was flushed and stopped immediately before install().
            let state = self.app.state::<AppState>();
            let logs_dir = state.services().ok().map(|services| services.logs_dir());
            log_install_failure(logs_dir, &error.to_string());
            fault(&error)
        })
    }

    fn restart(&self) {
        self.app.restart();
    }
}

fn log_install_failure(logs_dir: Option<&std::path::Path>, error: &str) {
    use std::io::Write;

    let message = format!("ERROR the update could not be installed: {error}");
    let message = logging::redact(&message);
    if let Some(logs_dir) = logs_dir {
        let written = (|| -> std::io::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(logs_dir.join("app.log"))?;
            writeln!(file, "{message}")?;
            file.flush()
        })();
        if written.is_ok() {
            return;
        }
    }
    eprintln!("{message}");
}

/// Stops the download and library writers and drains the app log before installation.
pub struct AppQuiesce<R: Runtime> {
    app: AppHandle<R>,
    logging_guard: Arc<Mutex<Option<LoggingGuard>>>,
}

impl<R: Runtime> AppQuiesce<R> {
    pub fn new(app: AppHandle<R>, logging_guard: Arc<Mutex<Option<LoggingGuard>>>) -> Self {
        Self { app, logging_guard }
    }
}

#[async_trait]
impl<R: Runtime> Quiesce for AppQuiesce<R> {
    async fn stop_downloads(&self) {
        self.app.state::<AppState>().shutdown_downloads().await;
    }

    async fn stop_library(&self) {
        self.app.state::<AppState>().shutdown_library().await;
    }

    fn flush_logs(&self) {
        let guard = self
            .logging_guard
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        drop(guard);
    }

    async fn restore(&self) {
        self.app.state::<AppState>().restore_library();
    }
}

#[cfg(test)]
mod tests;
