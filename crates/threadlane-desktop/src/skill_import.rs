//! Importing an Agent Plugins bundle from GitHub into a space (#884): the
//! link, the review the hub answers with, the worker picked, and the result.

use std::sync::atomic::{AtomicU64, Ordering};

use threadlane_core::ids::MachineId;
use threadlane_core::skill_import::{
    BundlePreview, ImportState, ImportWorker, SkillOutcome, SkillReadiness, SkillResult,
};

use crate::machines::provider_name;
use crate::{AppState, count_form};

/// What the pane waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportBusy {
    Reading,
    Installing,
}

/// The open import pane of one space.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillImportView {
    /// Names this opening of the pane, so a late answer to an earlier one
    /// is dropped.
    token: u64,
    pub busy: Option<ImportBusy>,
    pub error: Option<String>,
    pub preview: Option<BundlePreview>,
    /// The worker the owner picked; none is picked for them.
    pub worker: Option<MachineId>,
    /// What the worker called by this name did.
    pub outcome: Option<(String, Vec<SkillOutcome>)>,
}

impl SkillImportView {
    fn open() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self {
            token: NEXT.fetch_add(1, Ordering::Relaxed),
            busy: None,
            error: None,
            preview: None,
            worker: None,
            outcome: None,
        }
    }

    /// The worker picked, if it can take the import now.
    #[must_use]
    pub fn ready_worker(&self) -> Option<&ImportWorker> {
        self.preview
            .as_ref()?
            .workers
            .iter()
            .find(|worker| Some(worker.machine) == self.worker)
            .filter(|worker| worker.state == ImportState::Ready)
    }
}

/// An install the owner asked for: exactly this review on this worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallRequest {
    pub token: u64,
    pub review: String,
    pub machine: MachineId,
    pub worker: String,
    pub bundle: String,
}

/// The license line of a review.
#[must_use]
pub fn license_line(preview: &BundlePreview) -> String {
    match (&preview.license, &preview.repository_license) {
        (Some(own), Some(repository)) if own != repository => {
            format!("{own} in its manifest; the repository is {repository}")
        }
        (Some(own), _) => own.clone(),
        (None, Some(repository)) => format!("{repository}, from the repository"),
        (None, None) => "None found. Check that you may use it.".to_owned(),
    }
}

/// A worker's label in the picker.
#[must_use]
pub fn import_worker_label(worker: &ImportWorker) -> String {
    let place = if worker.is_hub { " (this hub)" } else { "" };
    let state = match worker.state {
        ImportState::Ready => "",
        ImportState::Offline => " · offline",
        ImportState::Outdated => " · needs an update",
    };
    format!("{}{place}{state}", worker.name)
}

/// What became of one skill, and whether it is a problem. Its files are
/// reported apart from whether each provider on the worker can load it
/// (#906); a worker that cannot say leaves that unknown.
#[must_use]
pub fn skill_outcome_line(outcome: &SkillOutcome) -> (String, bool) {
    let files = match &outcome.result {
        SkillResult::Installed => "files installed",
        SkillResult::Unchanged => "files already installed",
        SkillResult::Kept { reason } => {
            return (format!("{}: not installed, {reason}", outcome.name), true);
        }
    };
    if outcome.readiness.is_empty() {
        // An older worker reports only who lists it, or no usable provider.
        let found: Vec<&str> = outcome.found_by.iter().map(|kind| kind.as_str()).collect();
        return if found.is_empty() {
            (
                format!(
                    "{}: {files}; whether a provider can use it is unknown, as none on the \
                     worker confirmed it",
                    outcome.name
                ),
                true,
            )
        } else {
            (
                format!(
                    "{}: {files}; available to {}",
                    outcome.name,
                    found.join(" and ")
                ),
                false,
            )
        };
    }
    let ready: Vec<&str> = outcome
        .readiness
        .iter()
        .filter(|provider| provider.state == SkillReadiness::Ready)
        .map(|provider| provider_name(provider.backend))
        .collect();
    let mut parts = Vec::new();
    if !ready.is_empty() {
        parts.push(format!("ready for {}", ready.join(" and ")));
    }
    for provider in &outcome.readiness {
        let name = provider_name(provider.backend);
        match &provider.state {
            SkillReadiness::Ready => {}
            SkillReadiness::Unsupported { reason } => {
                parts.push(format!("{name} can't use it: it {reason}"));
            }
            SkillReadiness::DiscoveryFailed { reason } => {
                parts.push(format!("{name} couldn't be checked: {reason}"));
            }
            SkillReadiness::NotListed => {
                parts.push(format!(
                    "{name} doesn't list it, so whether it can use it is unknown"
                ));
            }
        }
    }
    let mut line = format!("{}: {files}; {}", outcome.name, parts.join("; "));
    let problem = ready.is_empty();
    if problem {
        line.push_str(
            ". The files are in place, so once the provider is fixed it can use them \
             without another import.",
        );
    }
    (line, problem)
}

impl AppState {
    /// The open import pane of `space`.
    #[must_use]
    pub fn skill_import(&self, space: &str) -> Option<&SkillImportView> {
        self.skills.get(space)?.import.as_ref()
    }

    fn import_mut(&mut self, space: &str, token: u64) -> Option<&mut SkillImportView> {
        self.skills
            .get_mut(space)?
            .import
            .as_mut()
            .filter(|view| view.token == token)
    }

    pub fn open_skill_import(&mut self, space: &str) {
        let view = self.skills.entry(space.to_owned()).or_default();
        view.import = Some(SkillImportView::open());
    }

    pub fn close_skill_import(&mut self, space: &str) {
        if let Some(view) = self.skills.get_mut(space) {
            view.import = None;
        }
    }

    /// Starts reading a link, dropping the earlier review. Returns the token
    /// to answer with, or `None` while the pane is busy or closed.
    pub fn begin_bundle_preview(&mut self, space: &str) -> Option<u64> {
        let view = self.skills.get_mut(space)?.import.as_mut()?;
        if view.busy.is_some() {
            return None;
        }
        *view = SkillImportView::open();
        view.busy = Some(ImportBusy::Reading);
        Some(view.token)
    }

    pub fn apply_bundle_preview(
        &mut self,
        space: &str,
        token: u64,
        result: Result<BundlePreview, String>,
    ) {
        if let Some(view) = self.import_mut(space, token) {
            view.busy = None;
            match result {
                Ok(preview) => view.preview = Some(preview),
                Err(why) => view.error = Some(why),
            }
        }
    }

    pub fn pick_import_worker(&mut self, space: &str, machine: MachineId) {
        if let Some(view) = self
            .skills
            .get_mut(space)
            .and_then(|view| view.import.as_mut())
            .filter(|view| view.busy.is_none())
        {
            view.worker = Some(machine);
            view.outcome = None;
            view.error = None;
        }
    }

    /// Starts installing what the pane shows on the worker picked.
    pub fn begin_bundle_install(&mut self, space: &str) -> Option<InstallRequest> {
        let view = self.skills.get_mut(space)?.import.as_mut()?;
        if view.busy.is_some() {
            return None;
        }
        let worker = view.ready_worker()?.clone();
        let preview = view.preview.as_ref()?;
        let request = InstallRequest {
            token: view.token,
            review: preview.review.clone(),
            machine: worker.machine,
            worker: worker.name,
            bundle: preview.name.clone(),
        };
        view.busy = Some(ImportBusy::Installing);
        view.error = None;
        view.outcome = None;
        Some(request)
    }

    /// Shows an install's result in the pane if it is still open. Returns
    /// the status line, which stands on its own if it is not.
    ///
    /// # Errors
    ///
    /// The status line of an install that failed.
    pub fn apply_bundle_install(
        &mut self,
        space: &str,
        request: &InstallRequest,
        result: Result<Vec<SkillOutcome>, String>,
    ) -> Result<String, String> {
        let view = self.import_mut(space, request.token);
        let InstallRequest { worker, bundle, .. } = request;
        match result {
            Ok(skills) => {
                let kept = skills
                    .iter()
                    .filter(|skill| matches!(skill.result, SkillResult::Kept { .. }))
                    .count();
                let there = skills.len() - kept;
                if let Some(view) = view {
                    view.busy = None;
                    view.outcome = Some((worker.clone(), skills));
                }
                let mut note = format!(
                    "{there} {} of {bundle} on {worker}",
                    count_form(there, "skill", "skills")
                );
                if kept > 0 {
                    note.push_str(&format!("; {kept} not installed"));
                }
                Ok(format!("{note}."))
            }
            Err(why) => {
                if let Some(view) = view {
                    view.busy = None;
                    view.error = Some(why.clone());
                }
                Err(format!("Could not import {bundle} on {worker}: {why}"))
            }
        }
    }
}
