//! Importing an Agent Plugins bundle from GitHub into a space (#884): the
//! link, the review the hub answers with, the worker picked, and the result.
//! Also what Threadlane imported on each worker, and updating or removing
//! it (#907).

use std::sync::atomic::{AtomicU64, Ordering};

use threadlane_core::ids::MachineId;
use threadlane_core::skill_import::{
    BoundAgent, BundlePreview, ImportState, ImportWorker, ImportedSkills, InstalledBundle,
    SkillOutcome, SkillReadiness, SkillResult, SkillUpdate, WorkerImports, bound_to,
};

use crate::machines::provider_name;
use crate::{AppState, count_form};

/// What the pane waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportBusy {
    Reading,
    Installing,
    RollingOut,
    /// Reading an import again for an update's review (#907).
    ReviewingUpdate,
    Updating,
    Removing,
}

/// An update or a removal the pane shows before it is applied (#907).
#[derive(Debug, Clone, PartialEq)]
pub enum PendingChange {
    /// The installed revision and the newer one, for review.
    Update(Box<SkillUpdate>),
    /// A removal waiting for the owner to confirm it.
    Remove {
        machine: MachineId,
        worker: String,
        bundle: InstalledBundle,
        bound: Vec<BoundAgent>,
    },
}

impl PendingChange {
    /// The worker the change is for.
    #[must_use]
    pub fn machine(&self) -> MachineId {
        match self {
            Self::Update(update) => update.machine,
            Self::Remove { machine, .. } => *machine,
        }
    }

    /// The agents that bind a skill the change replaces or removes, each
    /// with those names.
    #[must_use]
    pub fn bound(&self) -> Vec<(&str, Vec<&str>)> {
        match self {
            Self::Update(update) => bound_to(&update.bound, &update.installed.skills),
            Self::Remove { bundle, bound, .. } => bound_to(bound, &bundle.skills),
        }
    }
}

/// The open import pane of one space.
#[derive(Debug, Clone, PartialEq)]
pub struct SkillImportView {
    /// Names the current action, so an answer to an earlier one is dropped.
    token: u64,
    pub busy: Option<ImportBusy>,
    pub error: Option<String>,
    pub preview: Option<BundlePreview>,
    /// The worker the owner picked; none is picked for them.
    pub worker: Option<MachineId>,
    /// What the worker called by this name did.
    pub outcome: Option<(String, Vec<SkillOutcome>)>,
    /// Names the pane while it is open, for the listing of imports, which
    /// a new preview does not drop.
    pane: u64,
    /// Whether the listing is being read.
    pub listing: bool,
    /// Whether another listing was asked for while one was being read, so
    /// it runs once that one ends: a change may have finished in between.
    relist: bool,
    /// What Threadlane imported on the space's workers (#907).
    pub imported: Option<ImportedSkills>,
    pub listing_error: Option<String>,
    /// An update or removal shown for review or confirmation.
    pub change: Option<PendingChange>,
}

impl SkillImportView {
    fn next_token() -> u64 {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        NEXT.fetch_add(1, Ordering::Relaxed)
    }

    fn open() -> Self {
        let token = Self::next_token();
        Self {
            token,
            busy: None,
            error: None,
            preview: None,
            worker: None,
            outcome: None,
            pane: token,
            listing: false,
            relist: false,
            imported: None,
            listing_error: None,
            change: None,
        }
    }

    /// A fresh start for a new action, keeping the listing of imports.
    fn restart(&mut self) {
        let listed = Self {
            pane: self.pane,
            listing: self.listing,
            relist: self.relist,
            imported: self.imported.take(),
            listing_error: self.listing_error.take(),
            ..Self::open()
        };
        *self = listed;
    }

    /// Whether the latest listing says the worker of the pending change
    /// cannot take it now: offline, or too old. The hub refuses it anyway.
    #[must_use]
    pub fn change_blocked(&self) -> bool {
        self.change.as_ref().is_some_and(|change| {
            // Every listed worker, not only those with bundles: a worker
            // that went offline may list none and must still block.
            self.imported
                .iter()
                .flat_map(|imported| &imported.workers)
                .any(|worker| {
                    worker.machine == change.machine() && worker.state != ImportState::Ready
                })
        })
    }

    /// The workers that list an import, in the hub's order.
    #[must_use]
    pub fn imports(&self) -> Vec<&WorkerImports> {
        self.imported
            .iter()
            .flat_map(|imported| &imported.workers)
            .filter(|worker| !worker.bundles.is_empty())
            .collect()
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

/// An update or removal the owner confirmed (#907).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeRequest {
    pub token: u64,
    /// The review an update installs; `None` for a removal.
    pub review: Option<String>,
    pub machine: MachineId,
    pub worker: String,
    /// The import changed: its name and installed commit.
    pub name: String,
    pub commit: String,
}

/// A request to read an import again for an update's review (#907).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateReviewRequest {
    pub token: u64,
    pub machine: MachineId,
    pub name: String,
    pub commit: String,
}

/// The first 12 characters of a commit.
#[must_use]
pub fn short_commit(commit: &str) -> String {
    commit.chars().take(12).collect()
}

/// Where an import came from and what it follows, for the list.
#[must_use]
pub fn installed_line(bundle: &InstalledBundle) -> String {
    let source = &bundle.source;
    let place = if source.path.is_empty() {
        source.repository.clone()
    } else {
        format!("{}/{}", source.repository, source.path)
    };
    let follows = source
        .reference
        .as_deref()
        .map_or_else(|| "the default branch".to_owned(), str::to_owned);
    format!(
        "{place} at {} · updates follow {follows} · {}",
        short_commit(&source.commit),
        bundle.skills.join(", ")
    )
}

/// The warning about agents bound to skills a change replaces or removes,
/// or `None` when no agent binds them.
#[must_use]
pub fn bound_warning(bound: &[(&str, Vec<&str>)], removing: bool) -> Option<String> {
    if bound.is_empty() {
        return None;
    }
    let agents: Vec<String> = bound
        .iter()
        .map(|(agent, skills)| format!("{agent} ({})", skills.join(", ")))
        .collect();
    let effect = if removing {
        "they can't use these skills on this worker once they are removed"
    } else {
        "their next runs on this worker use the updated skills"
    };
    Some(format!("Bound to {}: {effect}.", agents.join(", ")))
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
        SkillResult::Updated => "files updated",
        SkillResult::Removed => return (format!("{}: removed", outcome.name), false),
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
        view.restart();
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

    /// Locks the pane while an explicit pin or worker sync is underway.
    pub fn begin_skill_rollout(&mut self, space: &str) -> Option<u64> {
        let view = self.skills.get_mut(space)?.import.as_mut()?;
        if view.busy.is_some() {
            return None;
        }
        view.token = SkillImportView::next_token();
        view.busy = Some(ImportBusy::RollingOut);
        view.error = None;
        view.outcome = None;
        Some(view.token)
    }

    /// Applies the result only if the original rollout still owns the pane.
    /// A stale result must not publish a new activity message.
    pub fn finish_skill_rollout(
        &mut self,
        space: &str,
        token: u64,
        outcome: Option<(String, Vec<SkillOutcome>)>,
        error: Option<String>,
    ) -> bool {
        let Some(view) = self.import_mut(space, token) else {
            return false;
        };
        if view.busy != Some(ImportBusy::RollingOut) {
            return false;
        }
        view.busy = None;
        view.outcome = outcome;
        view.error = error;
        true
    }

    /// Starts reading what Threadlane imported on the space's workers.
    /// Returns the token to answer with, or `None` while the pane is closed
    /// or already reading it.
    pub fn begin_imported_listing(&mut self, space: &str) -> Option<u64> {
        let view = self.skills.get_mut(space)?.import.as_mut()?;
        if view.listing {
            view.relist = true;
            return None;
        }
        view.listing = true;
        Some(view.pane)
    }

    /// Shows a listing. Returns whether another was asked for meanwhile and
    /// should be read now.
    pub fn apply_imported_listing(
        &mut self,
        space: &str,
        pane: u64,
        result: Result<ImportedSkills, String>,
    ) -> bool {
        let Some(view) = self
            .skills
            .get_mut(space)
            .and_then(|view| view.import.as_mut())
            .filter(|view| view.pane == pane)
        else {
            return false;
        };
        view.listing = false;
        let again = std::mem::take(&mut view.relist);
        match result {
            Ok(imported) => {
                view.imported = Some(imported);
                view.listing_error = None;
            }
            Err(why) => view.listing_error = Some(why),
        }
        again
    }

    /// Starts reading the import `name` at `commit` on `machine` again, for
    /// an update's review. Drops any other review the pane shows.
    pub fn begin_update_review(
        &mut self,
        space: &str,
        machine: MachineId,
        name: &str,
        commit: &str,
    ) -> Option<UpdateReviewRequest> {
        let view = self.skills.get_mut(space)?.import.as_mut()?;
        if view.busy.is_some() {
            return None;
        }
        view.restart();
        view.busy = Some(ImportBusy::ReviewingUpdate);
        Some(UpdateReviewRequest {
            token: view.token,
            machine,
            name: name.to_owned(),
            commit: commit.to_owned(),
        })
    }

    pub fn apply_update_review(
        &mut self,
        space: &str,
        token: u64,
        result: Result<SkillUpdate, String>,
    ) {
        if let Some(view) = self.import_mut(space, token) {
            view.busy = None;
            match result {
                Ok(update) => view.change = Some(PendingChange::Update(Box::new(update))),
                Err(why) => view.error = Some(why),
            }
        }
    }

    /// Shows the removal of the import `name` at `commit` on `machine` for
    /// the owner to confirm, with the agents that bind its skills.
    pub fn ask_import_removal(
        &mut self,
        space: &str,
        machine: MachineId,
        name: &str,
        commit: &str,
    ) {
        let Some(view) = self.skills.get_mut(space).and_then(|v| v.import.as_mut()) else {
            return;
        };
        if view.busy.is_some() {
            return;
        }
        let Some(imported) = view.imported.clone() else {
            return;
        };
        let Some((worker, bundle)) = imported.workers.iter().find_map(|worker| {
            let bundle = worker
                .bundles
                .iter()
                .find(|bundle| bundle.is(name, commit))?;
            (worker.machine == machine).then(|| (worker.name.clone(), bundle.clone()))
        }) else {
            return;
        };
        view.restart();
        view.change = Some(PendingChange::Remove {
            machine,
            worker,
            bundle,
            bound: imported.bound,
        });
    }

    /// Drops the update or removal the pane shows.
    pub fn cancel_import_change(&mut self, space: &str) {
        if let Some(view) = self
            .skills
            .get_mut(space)
            .and_then(|view| view.import.as_mut())
            .filter(|view| view.busy.is_none())
        {
            view.change = None;
        }
    }

    /// Starts the update or removal the pane shows. An update needs a newer
    /// revision than the one installed.
    pub fn begin_import_change(&mut self, space: &str) -> Option<ChangeRequest> {
        let view = self.skills.get_mut(space)?.import.as_mut()?;
        if view.busy.is_some() || view.change_blocked() {
            return None;
        }
        let (request, busy) = match view.change.as_ref()? {
            PendingChange::Update(update) => {
                if update.is_current() {
                    return None;
                }
                (
                    ChangeRequest {
                        token: view.token,
                        review: Some(update.preview.review.clone()),
                        machine: update.machine,
                        worker: update.worker.clone(),
                        name: update.installed.name.clone(),
                        commit: update.installed.source.commit.clone(),
                    },
                    ImportBusy::Updating,
                )
            }
            PendingChange::Remove {
                machine,
                worker,
                bundle,
                ..
            } => (
                ChangeRequest {
                    token: view.token,
                    review: None,
                    machine: *machine,
                    worker: worker.clone(),
                    name: bundle.name.clone(),
                    commit: bundle.source.commit.clone(),
                },
                ImportBusy::Removing,
            ),
        };
        view.busy = Some(busy);
        view.error = None;
        view.outcome = None;
        Some(request)
    }

    /// Shows an update's or removal's result if the pane is still open.
    /// Returns the status line, which stands on its own if it is not.
    ///
    /// # Errors
    ///
    /// The status line of a change that failed. The pane keeps the review,
    /// so the owner can see what was not applied.
    pub fn apply_import_change(
        &mut self,
        space: &str,
        request: &ChangeRequest,
        result: Result<Vec<SkillOutcome>, String>,
    ) -> Result<String, String> {
        let view = self.import_mut(space, request.token);
        let ChangeRequest {
            worker,
            name,
            review,
            ..
        } = request;
        let updating = review.is_some();
        match result {
            Ok(skills) => {
                if let Some(view) = view {
                    view.busy = None;
                    view.change = None;
                    view.outcome = Some((worker.clone(), skills));
                }
                Ok(if updating {
                    format!("Updated {name} on {worker}.")
                } else {
                    format!("Removed {name} from {worker}.")
                })
            }
            Err(why) => {
                if let Some(view) = view {
                    view.busy = None;
                    view.error = Some(why.clone());
                }
                let what = if updating { "update" } else { "remove" };
                Err(format!("Could not {what} {name} on {worker}: {why}"))
            }
        }
    }
}
