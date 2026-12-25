//! The signed self-updater: complete-or-nothing build-time configuration and the policy over a
//! release channel that each edition supplies.
//!
//! The updater retains the exact release the user reviewed behind an opaque id; installing
//! consumes that id and can never resolve, download or install any other release. Windows
//! installers end the process from inside `install()`, so the application's own background work
//! is stopped before `install()` is called.

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use application::{
    settings::updates::{AppUpdater, UpdateError, UpdateOffer, UpdateProgress, UpdateProgressSink},
    shared::IdGenerator,
};
use async_trait::async_trait;
use infrastructure::shared::clock::RandomIds;
use url::Url;

/// At most one progress event per interval, plus the final one.
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// The public key and HTTPS endpoint compiled into this build (`VJUMP_UPDATER_PUBKEY` and
/// `VJUMP_UPDATER_ENDPOINT`). Either one alone, or an invalid one, means "not configured".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdaterBuildConfig {
    pubkey: String,
    endpoint: Url,
}

impl UpdaterBuildConfig {
    /// The public key must be the base64 text of a minisign key; the endpoint must be an HTTPS
    /// URL with a host.
    pub fn parse(pubkey: Option<&str>, endpoint: Option<&str>) -> Option<Self> {
        let pubkey = pubkey?.trim();
        if pubkey.is_empty()
            || !pubkey
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
        {
            return None;
        }
        let endpoint: Url = endpoint?.trim().parse().ok()?;
        if endpoint.scheme() != "https" || endpoint.host_str().is_none() {
            return None;
        }
        Some(Self {
            pubkey: pubkey.to_owned(),
            endpoint,
        })
    }

    /// The `plugins.updater` configuration the plugin reads when it is set up. Everything else
    /// keeps its default: HTTPS only, no downgrades, signatures always verified.
    pub fn plugin_config(&self) -> serde_json::Value {
        serde_json::json!({
            "pubkey": self.pubkey,
            "endpoints": [self.endpoint.as_str()],
        })
    }
}

/// Why a plugin step failed, as far as the adapter distinguishes it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReleaseFault {
    /// The package does not verify against the build's public key.
    Signature,
    Other,
}

/// What the user is shown about a release.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReleaseSummary {
    pub version: String,
    pub date: Option<String>,
    pub notes: Option<String>,
}

/// Looks for a newer release on the configured endpoint.
#[async_trait]
pub trait ReleaseChannel: Send + Sync {
    async fn check(&self) -> Result<Option<Box<dyn Release>>, ReleaseFault>;
}

/// One release found by a check, retained as it was found.
#[async_trait]
pub trait Release: Send + Sync {
    fn summary(&self) -> ReleaseSummary;

    /// Downloads the package and verifies its signature. `on_chunk` receives the size of each
    /// chunk and the announced total, when there is one.
    async fn download(
        &self,
        on_chunk: &mut (dyn FnMut(u64, Option<u64>) + Send),
    ) -> Result<Vec<u8>, ReleaseFault>;

    /// Installs a verified package. On Windows this ends the process after starting the
    /// installer, which then relaunches the application.
    fn install(&self, package: Vec<u8>) -> Result<(), ReleaseFault>;

    /// Restarts the application after an installation that returned (not on Windows). The real
    /// restart does not return, so the caller keeps the maintenance gate until the process ends.
    fn restart(&self);
}

/// Stops the application's own background work before an installer may replace it or end the
/// process.
#[async_trait]
pub trait Quiesce: Send + Sync {
    async fn stop_downloads(&self);
    async fn stop_library(&self);
    fn flush_logs(&self);
    async fn restore(&self);
}

struct NoQuiesce;

#[async_trait]
impl Quiesce for NoQuiesce {
    async fn stop_downloads(&self) {}
    async fn stop_library(&self) {}
    fn flush_logs(&self) {}
    async fn restore(&self) {}
}

pub struct SignedUpdater {
    channel: Option<Box<dyn ReleaseChannel>>,
    quiesce: Arc<dyn Quiesce>,
    ids: Arc<dyn IdGenerator>,
    /// The one release the user may install: the latest successful check.
    reviewed: Mutex<Option<(String, Box<dyn Release>)>>,
}

impl SignedUpdater {
    /// `make_channel` runs only for a complete configuration, so an unconfigured updater owns
    /// nothing that could reach the network.
    pub fn new(
        config: Option<UpdaterBuildConfig>,
        make_channel: impl FnOnce(UpdaterBuildConfig) -> Box<dyn ReleaseChannel>,
        quiesce: Arc<dyn Quiesce>,
        ids: Arc<dyn IdGenerator>,
    ) -> Self {
        Self {
            channel: config.map(make_channel),
            quiesce,
            ids,
            reviewed: Mutex::new(None),
        }
    }

    /// The updater of a build without configuration.
    pub fn disabled() -> Self {
        Self::new(
            None,
            |_| unreachable!("a disabled updater has no configuration"),
            Arc::new(NoQuiesce),
            Arc::new(RandomIds::default()),
        )
    }

    fn reviewed(&self) -> std::sync::MutexGuard<'_, Option<(String, Box<dyn Release>)>> {
        self.reviewed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Takes the reviewed release if `update_id` names it. Any other id leaves it in place.
    fn take_reviewed(&self, update_id: &str) -> Result<Box<dyn Release>, UpdateError> {
        let mut reviewed = self.reviewed();
        match reviewed.take() {
            Some((id, release)) if id == update_id => Ok(release),
            other => {
                *reviewed = other;
                Err(UpdateError::Stale)
            }
        }
    }
}

fn install_error(fault: ReleaseFault) -> UpdateError {
    match fault {
        ReleaseFault::Signature => UpdateError::SignatureInvalid,
        ReleaseFault::Other => UpdateError::InstallFailed,
    }
}

#[async_trait]
impl AppUpdater for SignedUpdater {
    fn configured(&self) -> bool {
        self.channel.is_some()
    }

    async fn check(&self) -> Result<Option<UpdateOffer>, UpdateError> {
        let channel = self.channel.as_ref().ok_or(UpdateError::NotConfigured)?;
        let release = channel
            .check()
            .await
            .map_err(|_| UpdateError::CheckFailed)?;
        let Some(release) = release else {
            *self.reviewed() = None;
            return Ok(None);
        };
        let summary = release.summary();
        let update_id = self.ids.new_id();
        *self.reviewed() = Some((update_id.clone(), release));
        Ok(Some(UpdateOffer {
            update_id,
            version: summary.version,
            date: summary.date,
            notes: summary.notes,
        }))
    }

    async fn install(
        &self,
        update_id: &str,
        sink: Arc<dyn UpdateProgressSink>,
    ) -> Result<(), UpdateError> {
        if self.channel.is_none() {
            return Err(UpdateError::NotConfigured);
        }
        // The id is consumed: a failure needs a new check and a new review.
        let release = self.take_reviewed(update_id)?;

        let mut downloaded = 0u64;
        let mut last_report: Option<Instant> = None;
        let report = sink.clone();
        let package = release
            .download(&mut |chunk, total| {
                downloaded += chunk;
                let finished = total.is_some_and(|total| downloaded >= total);
                let now = Instant::now();
                if finished || last_report.is_none_or(|at| now - at >= PROGRESS_INTERVAL) {
                    last_report = Some(now);
                    report.report(UpdateProgress::Downloading { downloaded, total });
                }
            })
            .await
            .map_err(install_error)?;

        // Cleanup precedes the installer: on Windows `install` does not return on success.
        self.quiesce.stop_downloads().await;
        self.quiesce.stop_library().await;
        sink.report(UpdateProgress::Installing);
        self.quiesce.flush_logs();
        if let Err(error) = release.install(package) {
            self.quiesce.restore().await;
            return Err(install_error(error));
        }
        sink.report(UpdateProgress::Restarting);
        release.restart();
        Ok(())
    }
}

#[cfg(test)]
mod tests;
