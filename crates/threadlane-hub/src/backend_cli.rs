//! The backend CLIs' versions and the updates the owner asks for (T-0890).
//!
//! A version check never fails as a whole: a CLI that is missing, cannot
//! report its version, or whose registry cannot be reached is listed with
//! what is unknown left empty. An update runs only on the owner's request,
//! in the background, so the request answers at once; the next version
//! check reports how it went.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use threadlane_core::backend::AgentBackend;
use threadlane_core::cli_update::{CliUpdate, CliVersion};
use threadlane_core::client::ApiError;
use threadlane_core::model::BackendKind;

use crate::core::HubCore;

/// How long a newest version read from the registry is reused, so checks
/// while an update runs do not ask the registry each time.
const LATEST_FOR: Duration = Duration::from_secs(15 * 60);

/// The last update the owner asked for, per backend, since the hub started,
/// and the newest versions last read.
#[derive(Debug, Default)]
pub(crate) struct CliUpdates {
    states: Mutex<BTreeMap<BackendKind, CliUpdate>>,
    latest: Mutex<BTreeMap<BackendKind, (Instant, String)>>,
}

impl CliUpdates {
    fn get(&self, backend: BackendKind) -> Option<CliUpdate> {
        self.lock().get(&backend).cloned()
    }

    /// `backend`'s newest version, read again once the last read is old.
    async fn latest(&self, backend: &dyn AgentBackend) -> Option<String> {
        let kind = backend.kind();
        let known = self
            .latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&kind)
            .filter(|(read, _)| read.elapsed() < LATEST_FOR)
            .map(|(_, version)| version.clone());
        if known.is_some() {
            return known;
        }
        match backend.latest_cli_version().await {
            Ok(Some(version)) => {
                self.latest
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .insert(kind, (Instant::now(), version.clone()));
                Some(version)
            }
            Ok(None) => None,
            Err(error) => {
                tracing::debug!(backend = %kind, %error, "could not read the newest CLI version");
                None
            }
        }
    }

    fn set(&self, backend: BackendKind, state: CliUpdate) {
        self.lock().insert(backend, state);
    }

    /// Marks `backend` as updating; false when an update already runs.
    fn start(&self, backend: BackendKind) -> bool {
        let mut states = self.lock();
        if matches!(states.get(&backend), Some(CliUpdate::Running)) {
            return false;
        }
        states.insert(backend, CliUpdate::Running);
        true
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<BackendKind, CliUpdate>> {
        self.states.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// What the CLI reports as its version now, if it reports one.
async fn installed(backend: &dyn AgentBackend) -> Option<String> {
    match backend.probe().await {
        Ok(probe) if probe.installed => probe.version,
        Ok(_) => None,
        Err(error) => {
            tracing::debug!(backend = %backend.kind(), %error, "could not read the CLI version");
            None
        }
    }
}

async fn version_of(backend: Arc<dyn AgentBackend>, updates: Arc<CliUpdates>) -> CliVersion {
    let kind = backend.kind();
    let (installed, latest) = tokio::join!(
        installed(backend.as_ref()),
        updates.latest(backend.as_ref())
    );
    CliVersion {
        backend: kind,
        installed,
        latest,
        updatable: backend.can_update_cli(),
        update: updates.get(kind),
    }
}

impl HubCore {
    /// Each configured backend's CLI version beside the newest published
    /// one, read for all backends at once.
    pub(crate) async fn backend_cli_versions(&self) -> Vec<CliVersion> {
        let updates = &self.inner.cli_updates;
        let checks = self
            .inner
            .backends
            .iter()
            .map(|backend| {
                let kind = backend.kind();
                let check = tokio::spawn(version_of(Arc::clone(backend), Arc::clone(updates)));
                (kind, check)
            })
            .collect::<Vec<_>>();
        let mut versions = Vec::with_capacity(checks.len());
        for (backend, check) in checks {
            versions.push(check.await.unwrap_or_else(|error| {
                tracing::warn!(%backend, %error, "checking the CLI version stopped");
                CliVersion {
                    backend,
                    installed: None,
                    latest: None,
                    updatable: false,
                    update: updates.get(backend),
                }
            }));
        }
        versions
    }

    /// Starts `backend`'s own update command in the background, unless one
    /// already runs.
    ///
    /// # Errors
    /// The hub has no such backend, or cannot update its CLI.
    pub(crate) fn update_backend_cli(&self, backend: BackendKind) -> Result<(), ApiError> {
        let driver = self
            .inner
            .backends
            .iter()
            .find(|known| known.kind() == backend)
            .cloned()
            .ok_or_else(|| ApiError::NotFound(format!("this hub has no {backend} backend")))?;
        if !driver.can_update_cli() {
            return Err(ApiError::Invalid(format!(
                "Threadlane cannot update the {backend} CLI; update it yourself"
            )));
        }
        let updates = Arc::clone(&self.inner.cli_updates);
        if !updates.start(backend) {
            return Ok(());
        }
        tracing::info!(%backend, "updating the CLI at the owner's request");
        tokio::spawn(async move {
            let state = match driver.update_cli().await {
                Ok(()) => CliUpdate::Done {
                    version: installed(driver.as_ref()).await,
                },
                Err(error) => {
                    tracing::warn!(%backend, %error, "the CLI update failed");
                    CliUpdate::Failed {
                        error: error.to_string(),
                    }
                }
            };
            updates.set(backend, state);
        });
        Ok(())
    }
}
