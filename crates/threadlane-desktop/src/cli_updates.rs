//! Backend CLI updates offered at launch (T-0890): once per launch the app
//! asks each space's hub which backend CLIs have a newer version, and lists
//! them in a small popup with Update, Skip and Later. A skipped version is
//! kept in `desktop.json` and not offered again; a newer one is.

use threadlane_core::cli_update::{CliUpdate, CliVersion};
use threadlane_core::model::BackendKind;

use crate::AppState;
use crate::settings::{read, write};

/// The `desktop.json` key holding each backend's skipped version.
const SKIPPED_KEY: &str = "skipped_cli_versions";

/// Where one offered update has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliUpdateState {
    /// Offered, not yet answered.
    Offered,
    /// The hub is running the CLI's update command.
    Updating,
    /// Finished; the version the CLI reports now, when it reports one.
    Updated(Option<String>),
    Failed(String),
}

/// One backend CLI with a newer version, as the popup lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliUpdateRow {
    pub space: String,
    pub backend: BackendKind,
    pub installed: String,
    pub latest: String,
    pub state: CliUpdateState,
}

impl CliUpdateRow {
    /// `installed -> latest`, or how the update went.
    #[must_use]
    pub fn status(&self) -> String {
        match &self.state {
            CliUpdateState::Offered => format!("{} → {}", self.installed, self.latest),
            CliUpdateState::Updating => format!("Updating to {}…", self.latest),
            CliUpdateState::Updated(Some(version)) => format!("Updated to {version}"),
            CliUpdateState::Updated(None) => "Updated".to_owned(),
            CliUpdateState::Failed(error) => format!("Update failed: {error}"),
        }
    }
}

/// What a progress check found for a space's running updates.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CliUpdateProgress {
    /// Backends whose update finished, with the version they report now.
    pub updated: Vec<(BackendKind, Option<String>)>,
    /// Backends whose update failed, with why.
    pub failed: Vec<(BackendKind, String)>,
    /// Whether an update in this space still runs.
    pub running: bool,
}

impl AppState {
    /// Reads the skipped versions from `desktop.json`; called with the
    /// other saved preferences.
    pub(crate) fn load_skipped_cli_versions(&mut self, saved: &serde_json::Value) {
        self.skipped_cli_versions =
            serde_json::from_value(saved[SKIPPED_KEY].clone()).unwrap_or_default();
    }

    /// Whether `space` still needs its launch check; true once per space
    /// per launch, so a space paired later is checked too.
    pub fn begin_cli_check(&mut self, space: &str) -> bool {
        self.cli_checked.insert(space.to_owned())
    }

    /// Takes `space`'s answer to the launch check: offers each CLI with a
    /// newer version the hub can install, unless the owner skipped that
    /// version. Returns whether it offered something new, so the popup
    /// should open.
    pub fn cli_versions_checked(&mut self, space: &str, versions: &[CliVersion]) -> bool {
        let mut offered = false;
        for version in versions.iter().filter(|version| version.update_available()) {
            let (Some(installed), Some(latest)) = (&version.installed, &version.latest) else {
                continue;
            };
            if self.skipped_cli_versions.get(&version.backend) == Some(latest)
                || self
                    .cli_update_rows
                    .iter()
                    .any(|row| row.space == space && row.backend == version.backend)
            {
                continue;
            }
            self.cli_update_rows.push(CliUpdateRow {
                space: space.to_owned(),
                backend: version.backend,
                installed: installed.clone(),
                latest: latest.clone(),
                state: CliUpdateState::Offered,
            });
            offered = true;
        }
        offered
    }

    /// The CLIs the popup lists.
    #[must_use]
    pub fn cli_update_rows(&self) -> &[CliUpdateRow] {
        &self.cli_update_rows
    }

    /// The version of `backend` the owner skipped, if any.
    #[must_use]
    pub fn skipped_cli_version(&self, backend: BackendKind) -> Option<&str> {
        self.skipped_cli_versions.get(&backend).map(String::as_str)
    }

    /// Skips the offered version of `backend` in `space`: it is not offered
    /// again in any space, and the choice is kept in `desktop.json`.
    pub fn skip_cli_version(&mut self, space: &str, backend: BackendKind) {
        let Some(latest) = self
            .cli_update_rows
            .iter()
            .find(|row| row.space == space && row.backend == backend)
            .map(|row| row.latest.clone())
        else {
            return;
        };
        self.cli_update_rows.retain(|row| {
            !(row.backend == backend
                && row.latest == latest
                && row.state == CliUpdateState::Offered)
        });
        self.skipped_cli_versions.insert(backend, latest);
        if let Some(dir) = &self.client_dir {
            let mut saved = read(dir);
            saved[SKIPPED_KEY] = serde_json::json!(self.skipped_cli_versions);
            let _ = write(dir, &saved);
        }
    }

    /// Later: closes the popup. Offers not taken are asked again at the next
    /// launch; finished ones are dropped; running ones go on and report in
    /// the status area.
    pub fn dismiss_cli_updates(&mut self) {
        self.cli_update_rows
            .retain(|row| row.state == CliUpdateState::Updating);
    }

    /// Whether the popup has anything left to show.
    #[must_use]
    pub fn cli_updates_shown(&self) -> bool {
        !self.cli_update_rows.is_empty()
    }

    /// Marks `backend` in `space` as updating; false when it is not offered
    /// or already updating.
    pub fn cli_update_started(&mut self, space: &str, backend: BackendKind) -> bool {
        match self.row_mut(space, backend) {
            Some(row) if row.state != CliUpdateState::Updating => {
                row.state = CliUpdateState::Updating;
                true
            }
            _ => false,
        }
    }

    /// The hub refused or could not be asked to update `backend`.
    pub fn cli_update_refused(&mut self, space: &str, backend: BackendKind, error: String) {
        if let Some(row) = self.row_mut(space, backend) {
            row.state = CliUpdateState::Failed(error);
        }
    }

    /// Takes `space`'s versions while its updates run: each update the hub
    /// reports finished or failed ends its row's wait.
    pub fn cli_update_progress(
        &mut self,
        space: &str,
        versions: &[CliVersion],
    ) -> CliUpdateProgress {
        let mut progress = CliUpdateProgress::default();
        for row in self
            .cli_update_rows
            .iter_mut()
            .filter(|row| row.space == space && row.state == CliUpdateState::Updating)
        {
            let update = versions
                .iter()
                .find(|version| version.backend == row.backend)
                .and_then(|version| version.update.clone());
            match update {
                Some(CliUpdate::Done { version }) => {
                    progress.updated.push((row.backend, version.clone()));
                    row.state = CliUpdateState::Updated(version);
                }
                Some(CliUpdate::Failed { error }) => {
                    progress.failed.push((row.backend, error.clone()));
                    row.state = CliUpdateState::Failed(error);
                }
                Some(CliUpdate::Running) => progress.running = true,
                // A hub that restarted lost the update; it is not running.
                None => {
                    let error = "the hub stopped before the update finished".to_owned();
                    progress.failed.push((row.backend, error.clone()));
                    row.state = CliUpdateState::Failed(error);
                }
            }
        }
        progress
    }

    /// Whether an update in `space` still runs.
    #[must_use]
    pub fn cli_updating(&self, space: &str) -> bool {
        self.cli_update_rows
            .iter()
            .any(|row| row.space == space && row.state == CliUpdateState::Updating)
    }

    fn row_mut(&mut self, space: &str, backend: BackendKind) -> Option<&mut CliUpdateRow> {
        self.cli_update_rows
            .iter_mut()
            .find(|row| row.space == space && row.backend == backend)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn version(backend: BackendKind, installed: &str, latest: Option<&str>) -> CliVersion {
        CliVersion {
            backend,
            installed: Some(installed.into()),
            latest: latest.map(str::to_owned),
            updatable: true,
            update: None,
        }
    }

    fn checked() -> Vec<CliVersion> {
        vec![
            version(BackendKind::Claude, "2.1.325", Some("2.1.357")),
            version(BackendKind::Codex, "0.180.0", Some("0.180.0")),
            version(BackendKind::Opencode, "2.0.1", None),
        ]
    }

    #[test]
    fn each_space_is_checked_once_per_launch() {
        let mut state = AppState::default();
        assert!(state.begin_cli_check("work"));
        assert!(!state.begin_cli_check("work"));
        assert!(state.begin_cli_check("home"));
    }

    #[test]
    fn only_newer_installable_versions_are_offered_once() {
        let mut state = AppState::default();
        assert!(state.cli_versions_checked("work", &checked()));
        let rows = state.cli_update_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].backend, BackendKind::Claude);
        assert_eq!(rows[0].status(), "2.1.325 → 2.1.357");
        // The same answer again offers nothing new.
        assert!(!state.cli_versions_checked("work", &checked()));
        assert_eq!(state.cli_update_rows().len(), 1);
        // A CLI the hub cannot update is never offered.
        let mut fixed = version(BackendKind::Antigravity, "1.6.3", Some("1.7.0"));
        fixed.updatable = false;
        assert!(!state.cli_versions_checked("work", &[fixed]));
    }

    #[test]
    fn a_skipped_version_is_remembered_and_a_newer_one_asked_again() {
        let dir = tempfile::tempdir().unwrap();
        let mut state = AppState::default();
        state.set_client_dir(dir.path().to_owned());
        state.cli_versions_checked("work", &checked());
        state.skip_cli_version("work", BackendKind::Claude);
        assert!(!state.cli_updates_shown());
        assert_eq!(
            state.skipped_cli_version(BackendKind::Claude),
            Some("2.1.357")
        );

        // The next launch reads the skip back and does not ask again.
        let mut next = AppState::default();
        next.set_client_dir(dir.path().to_owned());
        assert_eq!(
            next.skipped_cli_version(BackendKind::Claude),
            Some("2.1.357")
        );
        assert!(!next.cli_versions_checked("work", &checked()));
        assert!(!next.cli_versions_checked("home", &checked()));

        // A newer release than the skipped one is offered.
        let newer = [version(BackendKind::Claude, "2.1.325", Some("2.2.0"))];
        assert!(next.cli_versions_checked("work", &newer));
        assert_eq!(next.cli_update_rows()[0].latest, "2.2.0");

        // Other settings in the file survive the skip.
        let saved: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(dir.path().join(crate::SETTINGS_FILE)).unwrap(),
        )
        .unwrap();
        assert_eq!(saved["skipped_cli_versions"]["claude"], "2.1.357");
    }

    #[test]
    fn later_keeps_running_updates_and_asks_again_next_launch() {
        let mut state = AppState::default();
        let versions = [
            version(BackendKind::Claude, "2.1.325", Some("2.1.357")),
            version(BackendKind::Codex, "0.166.0", Some("0.180.0")),
        ];
        state.cli_versions_checked("work", &versions);
        assert!(state.cli_update_started("work", BackendKind::Codex));
        assert!(!state.cli_update_started("work", BackendKind::Codex));
        state.dismiss_cli_updates();
        assert_eq!(state.cli_update_rows().len(), 1);
        assert!(state.cli_updating("work"));
        assert_eq!(state.skipped_cli_version(BackendKind::Claude), None);
    }

    #[test]
    fn progress_follows_the_hub_until_each_update_ends() {
        let mut state = AppState::default();
        let mut versions = vec![
            version(BackendKind::Claude, "2.1.325", Some("2.1.357")),
            version(BackendKind::Codex, "0.166.0", Some("0.180.0")),
        ];
        state.cli_versions_checked("work", &versions);
        state.cli_update_started("work", BackendKind::Claude);
        state.cli_update_started("work", BackendKind::Codex);

        versions[0].update = Some(CliUpdate::Running);
        versions[1].update = Some(CliUpdate::Running);
        let progress = state.cli_update_progress("work", &versions);
        assert!(progress.running);
        assert!(progress.updated.is_empty() && progress.failed.is_empty());

        versions[0].update = Some(CliUpdate::Done {
            version: Some("2.1.357".into()),
        });
        versions[1].update = Some(CliUpdate::Failed {
            error: "permission denied".into(),
        });
        let progress = state.cli_update_progress("work", &versions);
        assert_eq!(
            progress,
            CliUpdateProgress {
                updated: vec![(BackendKind::Claude, Some("2.1.357".into()))],
                failed: vec![(BackendKind::Codex, "permission denied".into())],
                running: false,
            }
        );
        assert!(!state.cli_updating("work"));
        let statuses = state
            .cli_update_rows()
            .iter()
            .map(CliUpdateRow::status)
            .collect::<Vec<_>>();
        assert_eq!(
            statuses,
            ["Updated to 2.1.357", "Update failed: permission denied"]
        );
        // A row is reported once: later answers change nothing.
        assert_eq!(
            state.cli_update_progress("work", &versions),
            CliUpdateProgress::default()
        );
    }

    #[test]
    fn a_hub_that_lost_the_update_or_refused_it_ends_the_wait() {
        let mut state = AppState::default();
        state.cli_versions_checked("work", &checked());
        state.cli_update_started("work", BackendKind::Claude);
        let progress = state.cli_update_progress("work", &checked());
        assert_eq!(progress.failed.len(), 1);

        let mut state = AppState::default();
        state.cli_versions_checked("work", &checked());
        state.cli_update_started("work", BackendKind::Claude);
        state.cli_update_refused("work", BackendKind::Claude, "older hub".into());
        assert!(!state.cli_updating("work"));
        assert_eq!(
            state.cli_update_rows()[0].status(),
            "Update failed: older hub"
        );
    }
}
