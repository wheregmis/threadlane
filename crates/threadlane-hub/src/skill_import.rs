//! Reading an Agent Plugins 1.0 bundle from GitHub for review, and sending
//! the reviewed skills to one worker (#884).
//!
//! A preview resolves the source to a commit, reads the bundle's tree and
//! files at that commit, and keeps the result in memory under its hash. An
//! install names that hash, so it can only send what was reviewed.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value as Json;
use sha2::{Digest, Sha256};
use threadlane_core::client::ApiError;
use threadlane_core::github::GithubSource;
use threadlane_core::ids::MachineId;
use threadlane_core::link::HubMessage;
use threadlane_core::model::{BackendKind, Machine, MachineStatus};
use threadlane_core::skill_import::{
    BoundAgent, BundlePreview, BundleSkill, BundleSource, ImportOutcome, ImportState, ImportWorker,
    ImportedSkills, InstalledBundle, LeftOut, MAX_BYTES, MAX_FILES, PreviewFile, PreviewSkill,
    RolloutState, RolloutWorker, SKILL_FILE, SkillBundle, SkillChange, SkillFile, SkillOutcome,
    SkillPin, SkillRollout, SkillUpdate, WorkerImports, installed, rollout_entry, safe_path,
    too_large, valid_bundle_name, valid_skill_name,
};
use threadlane_core::store::MachineStore as _;
use threadlane_core::store::OrgStore as _;
use tokio::sync::{Mutex as AsyncMutex, oneshot};
use tokio::task::JoinSet;

use crate::core::HubCore;
use crate::error::api_error;

const MANIFEST: &str = "plugin.json";
const SCHEMA: &str = "https://agent-plugins.org/schemas/1.0.0/plugin.schema.json";
/// Clients give up on a request after 30 seconds.
const PREVIEW_TIMEOUT: Duration = Duration::from_secs(25);
const INSTALL_TIMEOUT: Duration = Duration::from_secs(25);
/// How many files are read from GitHub at once.
const PARALLEL_READS: usize = 12;
/// How many reviewed bundles are kept.
const KEPT_REVIEWS: usize = 8;
/// A branch name in a URL may hold this many `/`-separated parts.
const MAX_REF_PARTS: usize = 5;

/// Reviews waiting to be installed, and installs waiting for their worker.
#[derive(Debug, Default)]
pub(crate) struct Imports {
    pin_dispatch: AsyncMutex<()>,
    reviews: Mutex<VecDeque<(String, SkillBundle)>>,
    waiting: Mutex<HashMap<String, (MachineId, oneshot::Sender<ImportOutcome>)>>,
}

impl Imports {
    fn keep(&self, review: &str, bundle: SkillBundle) {
        let mut reviews = self.reviews.lock().expect("reviews lock poisoned");
        reviews.retain(|(kept, _)| kept != review);
        reviews.push_back((review.to_owned(), bundle));
        if reviews.len() > KEPT_REVIEWS {
            reviews.pop_front();
        }
    }

    fn reviewed(&self, review: &str) -> Option<SkillBundle> {
        let reviews = self.reviews.lock().expect("reviews lock poisoned");
        reviews
            .iter()
            .find(|(kept, _)| kept == review)
            .map(|(_, bundle)| bundle.clone())
    }

    /// Takes the answer of `machine` to the install `id`.
    pub(crate) fn answer(
        &self,
        machine: MachineId,
        id: &str,
        outcome: &ImportOutcome,
    ) -> Result<(), String> {
        let mut waiting = self.waiting.lock().expect("imports lock poisoned");
        if waiting.get(id).is_none_or(|(asked, _)| *asked != machine) {
            return Err("no skill import is waiting for this worker".to_owned());
        }
        if let Some((_, sender)) = waiting.remove(id) {
            // The client may have given up.
            let _ = sender.send(outcome.clone());
        }
        Ok(())
    }

    fn forget(&self, id: &str) {
        self.waiting
            .lock()
            .expect("imports lock poisoned")
            .remove(id);
    }
}

struct PendingImport<'a> {
    imports: &'a Imports,
    id: String,
    answer: oneshot::Receiver<ImportOutcome>,
}

impl Drop for PendingImport<'_> {
    fn drop(&mut self) {
        self.imports.forget(&self.id);
    }
}

impl PendingImport<'_> {
    async fn wait(mut self, worker: &Machine, what: &str) -> Result<Vec<SkillOutcome>, ApiError> {
        match tokio::time::timeout(INSTALL_TIMEOUT, &mut self.answer).await {
            Ok(Ok(outcome)) => {
                outcome.map_err(|why| ApiError::Invalid(format!("{} refused: {why}", worker.name)))
            }
            _ => Err(ApiError::Internal(format!(
                "{} has not answered and may still finish the {what}; refresh to check",
                worker.name
            ))),
        }
    }
}

fn state(machine: &Machine) -> ImportState {
    ImportState::of(
        machine.status == MachineStatus::Online,
        &machine.capabilities,
    )
}

impl HubCore {
    pub(crate) async fn preview_skill_bundle(
        &self,
        source: &str,
    ) -> Result<BundlePreview, ApiError> {
        let github = self.github()?;
        let (bundle, mut preview) = tokio::time::timeout(PREVIEW_TIMEOUT, read(&github, source))
            .await
            .map_err(|_| ApiError::Internal("GitHub took too long; try again".to_owned()))?
            .map_err(ApiError::Invalid)?;
        preview.workers = self
            .workers()
            .await?
            .into_iter()
            .map(|machine| ImportWorker {
                state: state(&machine),
                machine: machine.id,
                name: machine.name,
                is_hub: machine.is_hub,
            })
            .collect();
        self.keep_review(bundle, &mut preview)?;
        Ok(preview)
    }

    fn github(&self) -> Result<Arc<dyn GithubSource>, ApiError> {
        self.inner
            .github
            .clone()
            .ok_or_else(|| ApiError::Invalid("this hub does not read GitHub".to_owned()))
    }

    /// Keeps `bundle` under its hash, which becomes the preview's review.
    fn keep_review(
        &self,
        bundle: SkillBundle,
        preview: &mut BundlePreview,
    ) -> Result<(), ApiError> {
        let content =
            serde_json::to_vec(&bundle).map_err(|error| ApiError::Internal(error.to_string()))?;
        preview.review.clear();
        for byte in Sha256::digest(&content).iter() {
            // Writing to a String cannot fail.
            let _ = write!(preview.review, "{byte:02x}");
        }
        self.inner.skill_imports.keep(&preview.review, bundle);
        Ok(())
    }

    /// The workers of the space that are not revoked.
    async fn workers(&self) -> Result<Vec<Machine>, ApiError> {
        Ok(self
            .inner
            .db
            .machines()
            .await
            .map_err(api_error)?
            .into_iter()
            .filter(|machine| machine.status != MachineStatus::Revoked)
            .collect())
    }

    async fn worker(&self, machine: MachineId) -> Result<Machine, ApiError> {
        self.inner
            .db
            .machine(machine)
            .await
            .map_err(api_error)?
            .filter(|worker| worker.status != MachineStatus::Revoked)
            .ok_or_else(|| ApiError::NotFound("no such worker in this space".to_owned()))
    }

    pub(crate) async fn install_skill_bundle(
        &self,
        review: &str,
        machine: MachineId,
    ) -> Result<Vec<SkillOutcome>, ApiError> {
        let bundle = self.inner.skill_imports.reviewed(review).ok_or_else(|| {
            ApiError::NotFound("that review is no longer kept; preview the bundle again".to_owned())
        })?;
        let worker = self.worker(machine).await?;
        match state(&worker) {
            ImportState::Ready => {}
            ImportState::Offline => return Err(offline(&worker)),
            ImportState::Outdated => {
                return Err(ApiError::Invalid(format!(
                    "{} runs an older version that cannot import skills; update it first",
                    worker.name
                )));
            }
        }
        self.ask(&worker, "install", |id| HubMessage::ImportSkills {
            id,
            bundle: Box::new(bundle),
        })
        .await
    }

    /// What Threadlane imported on each worker of the space, and the agents
    /// that bind skill names (#907).
    pub(crate) async fn imported_skills(&self) -> Result<ImportedSkills, ApiError> {
        let machines: Vec<_> = self
            .workers()
            .await?
            .into_iter()
            .map(|machine| {
                let bundles = installed(&machine.capabilities);
                (machine, bundles)
            })
            .collect();
        let rollouts = self
            .inner
            .db
            .skill_pins()
            .await
            .map_err(api_error)?
            .into_iter()
            .map(|pin| {
                let workers = machines
                    .iter()
                    .map(|(machine, bundles)| {
                        self.rollout_worker(&pin, machine, bundles.as_deref())
                    })
                    .collect();
                SkillRollout { pin, workers }
            })
            .collect();
        let workers = machines
            .into_iter()
            .map(|(machine, bundles)| WorkerImports {
                state: change_state(&machine),
                bundles: bundles.unwrap_or_default(),
                machine: machine.id,
                name: machine.name,
                is_hub: machine.is_hub,
            })
            .collect();
        Ok(ImportedSkills {
            workers,
            rollouts,
            bound: self.bound().await?,
        })
    }

    pub(crate) async fn pin_skill_bundle(
        &self,
        review: &str,
        expected: Option<&str>,
    ) -> Result<(), ApiError> {
        let bundle = self.inner.skill_imports.reviewed(review).ok_or_else(|| {
            ApiError::NotFound("that review is no longer kept; preview the bundle again".to_owned())
        })?;
        let _dispatch = self.inner.skill_imports.pin_dispatch.lock().await;
        self.inner
            .db
            .pin_skill_bundle(&pin_of(review, &bundle), expected, &bundle)
            .await
            .map_err(api_error)
    }

    pub(crate) async fn unpin_skill_bundle(&self, review: &str) -> Result<(), ApiError> {
        let _dispatch = self.inner.skill_imports.pin_dispatch.lock().await;
        self.inner
            .db
            .unpin_skill_bundle(review)
            .await
            .map_err(api_error)
    }

    pub(crate) async fn sync_pinned_skill_bundle(
        &self,
        review: &str,
        machine: MachineId,
        expected: Option<&InstalledBundle>,
    ) -> Result<Vec<SkillOutcome>, ApiError> {
        let dispatch = self.inner.skill_imports.pin_dispatch.lock().await;
        let worker = self.worker(machine).await?;
        let bundle = self
            .inner
            .db
            .pinned_skill_bundle(review)
            .await
            .map_err(api_error)?;
        let pin = pin_of(review, &bundle);
        let bundles = installed(&worker.capabilities);
        let row = self.rollout_worker(&pin, &worker, bundles.as_deref());
        match row.state {
            RolloutState::Missing
            | RolloutState::Incomplete
            | RolloutState::Behind { .. }
            | RolloutState::Current => {
                if row.expected.as_ref() != expected {
                    return Err(ApiError::Invalid(format!(
                        "{}'s imported skills changed; refresh and review before syncing",
                        worker.name
                    )));
                }
                if row.state == RolloutState::Current {
                    return Ok(Vec::new());
                }
            }
            RolloutState::Offline => return Err(offline(&worker)),
            RolloutState::Outdated => {
                return Err(ApiError::Invalid(format!(
                    "update {} before syncing skills",
                    worker.name
                )));
            }
            RolloutState::Conflicting => {
                return Err(ApiError::Invalid(format!(
                    "{} has ambiguous or conflicting imports; inspect them before syncing",
                    worker.name
                )));
            }
            RolloutState::Unknown => {
                return Err(ApiError::Invalid(format!(
                    "{} has not reported a usable import inventory; refresh and check worker logs before syncing",
                    worker.name
                )));
            }
        }
        let pending = self.enqueue_import(&worker, |id| HubMessage::ChangeSkills {
            id,
            change: SkillChange::SyncPinned {
                expected: expected.cloned(),
                bundle: Box::new(bundle),
            },
        })?;
        // Changing a pin after enqueue does not cancel this reviewed command.
        drop(dispatch);
        pending.wait(&worker, "sync").await
    }

    fn rollout_worker(
        &self,
        pin: &SkillPin,
        machine: &Machine,
        bundles: Option<&[InstalledBundle]>,
    ) -> RolloutWorker {
        let now = self.inner.clock.now();
        let fresh = machine.last_seen.is_some_and(|seen| {
            now.saturating_since(seen) <= threadlane_core::worker_skills::STALE_AFTER
        });
        let capable = machine
            .capabilities
            .get(threadlane_core::skill_import::ROLLOUT_CAPABILITY)
            == Some(&Json::Bool(true));
        let (state, expected) = match (change_state(machine), capable, fresh, bundles) {
            (ImportState::Offline, _, _, _) => (RolloutState::Offline, None),
            (ImportState::Outdated, _, _, _) | (_, false, _, _) => (RolloutState::Outdated, None),
            (_, _, false, _) | (_, _, _, None) => (RolloutState::Unknown, None),
            (_, _, true, Some(bundles)) => {
                match rollout_entry(&pin.name, &pin.source, &pin.skills, bundles) {
                    Ok(None) => (RolloutState::Missing, None),
                    Ok(Some(old)) => {
                        let state = if old.source.commit != pin.source.commit {
                            RolloutState::Behind {
                                commit: old.source.commit.clone(),
                            }
                        } else if pin.skills.iter().all(|name| old.skills.contains(name)) {
                            RolloutState::Current
                        } else {
                            RolloutState::Incomplete
                        };
                        (state, Some(old.clone()))
                    }
                    Err(_) => (RolloutState::Conflicting, None),
                }
            }
        };
        let listed_by = if state == RolloutState::Current {
            BackendKind::ALL
                .iter()
                .copied()
                .filter(|kind| {
                    threadlane_core::worker_skills::reported(&machine.capabilities, *kind)
                        .is_some_and(|names| pin.skills.iter().all(|name| names.contains(name)))
                })
                .collect()
        } else {
            Vec::new()
        };
        RolloutWorker {
            machine: machine.id,
            name: machine.name.clone(),
            state,
            expected,
            listed_by,
        }
    }

    async fn bound(&self) -> Result<Vec<BoundAgent>, ApiError> {
        Ok(self
            .inner
            .db
            .agents()
            .await
            .map_err(api_error)?
            .into_iter()
            .filter(|agent| !agent.skills.is_empty())
            .map(|agent| {
                let mut skills: Vec<String> = agent
                    .skills
                    .into_iter()
                    .map(|binding| binding.name)
                    .collect();
                skills.sort();
                skills.dedup();
                BoundAgent {
                    agent: agent.id,
                    name: agent.name,
                    skills,
                }
            })
            .collect())
    }

    /// The worker `machine`, if it can change its imports now, and its
    /// import `name` at `commit` as it last reported it.
    async fn changeable(
        &self,
        machine: MachineId,
        name: &str,
        commit: &str,
    ) -> Result<(Machine, InstalledBundle), ApiError> {
        let worker = self.worker(machine).await?;
        match change_state(&worker) {
            ImportState::Ready => {}
            ImportState::Offline => return Err(offline(&worker)),
            ImportState::Outdated => {
                return Err(ApiError::Invalid(format!(
                    "{} runs an older version that cannot update or remove imported skills; \
                     update it first",
                    worker.name
                )));
            }
        }
        // A worker that takes changes but lists no imports could not read
        // them: that is not proof the import is gone.
        let found = installed(&worker.capabilities)
            .ok_or_else(|| {
                ApiError::Internal(format!(
                    "{} could not read which skills it imported; nothing was changed. Try \
                     again in a minute",
                    worker.name
                ))
            })?
            .into_iter()
            .find(|bundle| bundle.is(name, commit))
            .ok_or_else(|| {
                ApiError::NotFound(format!(
                    "{name} at commit {} is no longer installed on {}; refresh the list",
                    short(commit),
                    worker.name
                ))
            })?;
        Ok((worker, found))
    }

    /// Reads the import `name` at `commit` on `machine` again, at the latest
    /// commit of the branch it followed, for review before an update (#907).
    pub(crate) async fn preview_skill_update(
        &self,
        machine: MachineId,
        name: &str,
        commit: &str,
    ) -> Result<SkillUpdate, ApiError> {
        let (worker, installed) = self.changeable(machine, name, commit).await?;
        let github = self.github()?;
        let read = async {
            let source = latest(&github, &installed.source).await?;
            read_at(&github, source).await
        };
        let (bundle, mut preview) = tokio::time::timeout(PREVIEW_TIMEOUT, read)
            .await
            .map_err(|_| ApiError::Internal("GitHub took too long; try again".to_owned()))?
            .map_err(|why| ApiError::Invalid(format!("could not read {name} again: {why}")))?;
        self.keep_review(bundle, &mut preview)?;
        Ok(SkillUpdate {
            machine,
            worker: worker.name,
            installed,
            preview,
            bound: self.bound().await?,
        })
    }

    /// Replaces the import `name` at `commit` on `machine` with exactly the
    /// reviewed revision (#907).
    pub(crate) async fn update_skill_bundle(
        &self,
        review: &str,
        machine: MachineId,
        name: &str,
        commit: &str,
    ) -> Result<Vec<SkillOutcome>, ApiError> {
        let bundle = self.inner.skill_imports.reviewed(review).ok_or_else(|| {
            ApiError::NotFound("that review is no longer kept; review the update again".to_owned())
        })?;
        let (worker, installed) = self.changeable(machine, name, commit).await?;
        if !bundle.source.same_folder(&installed.source) {
            return Err(ApiError::Invalid(format!(
                "that review is not of the folder {name} was imported from; review the update again"
            )));
        }
        self.ask(&worker, "update", |id| HubMessage::ChangeSkills {
            id,
            change: SkillChange::Update {
                name: name.to_owned(),
                commit: commit.to_owned(),
                bundle: Box::new(bundle),
            },
        })
        .await
    }

    /// Deletes the skills of the import `name` at `commit` from `machine`
    /// (#907).
    pub(crate) async fn remove_skill_bundle(
        &self,
        machine: MachineId,
        name: &str,
        commit: &str,
    ) -> Result<Vec<SkillOutcome>, ApiError> {
        let (worker, _) = self.changeable(machine, name, commit).await?;
        self.ask(&worker, "removal", |id| HubMessage::ChangeSkills {
            id,
            change: SkillChange::Remove {
                name: name.to_owned(),
                commit: commit.to_owned(),
            },
        })
        .await
    }

    /// Sends `worker` the message `message` builds for a fresh id, and waits
    /// for its answer.
    async fn ask(
        &self,
        worker: &Machine,
        what: &str,
        message: impl FnOnce(String) -> HubMessage,
    ) -> Result<Vec<SkillOutcome>, ApiError> {
        self.enqueue_import(worker, message)?
            .wait(worker, what)
            .await
    }

    fn enqueue_import(
        &self,
        worker: &Machine,
        message: impl FnOnce(String) -> HubMessage,
    ) -> Result<PendingImport<'_>, ApiError> {
        let imports = &self.inner.skill_imports;
        let id = uuid::Uuid::new_v4().to_string();
        let (sender, answer) = oneshot::channel();
        imports
            .waiting
            .lock()
            .expect("imports lock poisoned")
            .insert(id.clone(), (worker.id, sender));
        let pending = PendingImport {
            imports,
            id: id.clone(),
            answer,
        };
        if !self.inner.wake.push_to(worker.id, &message(id)) {
            return Err(offline(worker));
        }
        Ok(pending)
    }
}

fn pin_of(review: &str, bundle: &SkillBundle) -> SkillPin {
    SkillPin {
        review: review.to_owned(),
        name: bundle.name.clone(),
        source: bundle.source.clone(),
        skills: bundle
            .skills
            .iter()
            .map(|skill| skill.name.clone())
            .collect(),
    }
}

fn offline(worker: &Machine) -> ApiError {
    ApiError::Invalid(format!("{} is offline", worker.name))
}

fn change_state(machine: &Machine) -> ImportState {
    ImportState::of_change(
        machine.status == MachineStatus::Online,
        &machine.capabilities,
    )
}

/// The first 12 characters of `commit`, which a client may send as any text.
fn short(commit: &str) -> String {
    commit.chars().take(12).collect()
}

/// Where the owner pointed, before its commit is known.
#[derive(Debug, PartialEq, Eq)]
struct Pointer {
    repository: String,
    /// The branch, tag or commit and the path after it, undivided: a branch
    /// name may hold `/`. Empty for the default branch and the root.
    rest: Vec<String>,
}

fn pointer(source: &str) -> Result<Pointer, String> {
    const HELP: &str = "use a GitHub link to the folder that holds plugin.json, such as https://github.com/owner/repo/tree/main/plugins/name";
    let source = source.trim();
    let source = source.split(['?', '#']).next().unwrap_or_default();
    let path = ["https://github.com/", "http://github.com/", "github.com/"]
        .iter()
        .find_map(|host| source.strip_prefix(host))
        .unwrap_or(source);
    let parts: Vec<&str> = path.trim_end_matches('/').split('/').collect();
    let [owner, name, tail @ ..] = parts.as_slice() else {
        return Err(HELP.to_owned());
    };
    let repository = format!("{owner}/{}", name.strip_suffix(".git").unwrap_or(name));
    if !crate::upstream::valid_slug(&repository) {
        return Err(HELP.to_owned());
    }
    let mut rest: Vec<String> = match tail {
        [] => Vec::new(),
        ["tree" | "blob", rest @ ..] if !rest.is_empty() => {
            rest.iter().map(|part| part.replace("%20", " ")).collect()
        }
        _ => return Err(HELP.to_owned()),
    };
    if tail.first() == Some(&"blob") && rest.pop().as_deref() != Some(MANIFEST) {
        return Err(HELP.to_owned());
    }
    if !rest.is_empty() && !safe_path(&rest.join("/")) {
        return Err(format!("the link has an unsafe path; {HELP}"));
    }
    Ok(Pointer { repository, rest })
}

/// `text` for a REST path, keeping `/`.
fn encode(text: &str) -> String {
    text.bytes().fold(String::new(), |mut out, byte| {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/') {
            out.push(char::from(byte));
        } else {
            let _ = write!(out, "%{byte:02X}");
        }
        out
    })
}

async fn get(github: &Arc<dyn GithubSource>, path: &str) -> Result<Option<Json>, String> {
    github.read(path).await.map_err(|error| error.to_string())
}

/// Resolves `pointer` to one commit and the bundle's directory in it.
async fn resolve(github: &Arc<dyn GithubSource>, pointer: Pointer) -> Result<BundleSource, String> {
    let Pointer { repository, rest } = pointer;
    // Git has no branch `a` beside a branch `a/b`, so the first match is it.
    let splits = if rest.is_empty() {
        0..=0
    } else {
        1..=rest.len().min(MAX_REF_PARTS)
    };
    for split in splits {
        let reference = if split == 0 {
            "HEAD".to_owned()
        } else {
            encode(&rest[..split].join("/"))
        };
        let found = get(github, &format!("repos/{repository}/commits/{reference}")).await?;
        if let Some(commit) = found.as_ref().and_then(|found| found["sha"].as_str()) {
            // A link to a commit follows the default branch when updated.
            let named = rest[..split].join("/");
            let is_commit = named.len() >= 7
                && named.bytes().all(|b| b.is_ascii_hexdigit())
                && commit.starts_with(&named.to_ascii_lowercase());
            let reference = (split > 0 && !is_commit).then_some(named);
            return Ok(BundleSource {
                path: rest[split..].join("/"),
                commit: commit.to_owned(),
                repository,
                reference,
            });
        }
    }
    Err(format!(
        "GitHub has no such repository, branch or commit in {repository}, or the hub's gh login cannot see it"
    ))
}

/// The commit the branch or tag an import followed points at now (#907).
async fn latest(
    github: &Arc<dyn GithubSource>,
    installed: &BundleSource,
) -> Result<BundleSource, String> {
    let reference = installed.reference.as_deref().unwrap_or("HEAD");
    let found = get(
        github,
        &format!(
            "repos/{}/commits/{}",
            installed.repository,
            encode(reference)
        ),
    )
    .await?;
    let commit = found
        .as_ref()
        .and_then(|found| found["sha"].as_str())
        .ok_or_else(|| {
            let branch = installed.reference.as_deref().map_or_else(
                || "its default branch".to_owned(),
                |name| format!("{name:?}"),
            );
            format!(
                "GitHub has no {branch} in {} any more, or the hub's gh login cannot see it",
                installed.repository
            )
        })?;
    Ok(BundleSource {
        commit: commit.to_owned(),
        ..installed.clone()
    })
}

/// One entry of the bundle's tree.
#[derive(Debug, Clone)]
struct Entry {
    path: String,
    mode: String,
    sha: String,
    size: usize,
}

impl Entry {
    fn is_file(&self) -> bool {
        matches!(self.mode.as_str(), "100644" | "100755" | "100664")
    }
    fn is_dir(&self) -> bool {
        self.mode == "040000"
    }
}

async fn tree(github: &Arc<dyn GithubSource>, source: &BundleSource) -> Result<Vec<Entry>, String> {
    let mut at = source.commit.clone();
    if !source.path.is_empty() {
        let _ = write!(at, ":{}", encode(&source.path));
    }
    let path = format!("repos/{}/git/trees/{at}?recursive=1", source.repository);
    let answer = get(github, &path).await?.ok_or_else(|| {
        format!(
            "there is no folder {:?} at commit {}",
            source.path, source.commit
        )
    })?;
    if answer["truncated"] != false {
        return Err(
            "the folder is too large to read; link to the folder that holds plugin.json".to_owned(),
        );
    }
    answer["tree"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|entry| {
            let text = |key: &str| entry[key].as_str().map(str::to_owned);
            Some(Entry {
                path: text("path")?,
                mode: text("mode")?,
                sha: text("sha")?,
                size: usize::try_from(entry["size"].as_u64().unwrap_or(0)).ok()?,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or_else(|| "GitHub's answer for the folder could not be read".to_owned())
}

/// The bytes of a GitHub answer with base64 `content`.
fn content(answer: &Json) -> Option<Arc<[u8]>> {
    let text: String = answer["content"].as_str()?.split_whitespace().collect();
    (answer["encoding"] == "base64")
        .then(|| threadlane_core::attachment::decode_base64(&text))
        .flatten()
}

async fn blob(
    github: &Arc<dyn GithubSource>,
    repository: &str,
    entry: &Entry,
) -> Result<Arc<[u8]>, String> {
    let answer = get(
        github,
        &format!("repos/{repository}/git/blobs/{}", entry.sha),
    )
    .await?;
    answer
        .as_ref()
        .and_then(content)
        .filter(|data| data.len() == entry.size)
        .ok_or_else(|| format!("GitHub did not give the content of {}", entry.path))
}

/// The manifest fields the review shows.
#[derive(Debug, Default)]
struct Manifest {
    name: String,
    version: Option<String>,
    description: Option<String>,
    author: Option<String>,
    license: Option<String>,
    left_out: Vec<LeftOut>,
}

/// Checks `plugin.json` as Agent Plugins 1.0 §5 asks: a violation refuses the
/// bundle, but an unknown field and a malformed `extensions` are reported.
fn manifest(data: &[u8]) -> Result<Manifest, String> {
    let json: Json = serde_json::from_slice(data)
        .map_err(|error| format!("{MANIFEST} is not valid JSON: {error}"))?;
    let fields = json
        .as_object()
        .ok_or_else(|| format!("{MANIFEST} is not a JSON object"))?;
    if json["$schema"] != SCHEMA {
        return Err(format!(
            "{MANIFEST} is not an Agent Plugins 1.0 manifest: its $schema must be {SCHEMA}"
        ));
    }
    let mut read = Manifest::default();
    for (key, value) in fields {
        let text = || {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{key} in {MANIFEST} must be text"))
        };
        match key.as_str() {
            "$schema" => {}
            "name" => read.name = text()?,
            "version" => read.version = Some(text()?),
            "description" => read.description = Some(text()?),
            "license" => read.license = Some(text()?),
            "homepage" | "repository" => drop(text()?),
            "keywords" => {
                if !value
                    .as_array()
                    .is_some_and(|words| words.iter().all(Json::is_string))
                {
                    return Err(format!("keywords in {MANIFEST} must be a list of text"));
                }
            }
            "author" => {
                let valid = value.as_object().is_some_and(|author| {
                    author.iter().all(|(key, value)| {
                        matches!(key.as_str(), "name" | "email" | "url") && value.is_string()
                    })
                });
                if !valid {
                    return Err(format!("author in {MANIFEST} is not valid"));
                }
                read.author = value["name"].as_str().map(str::to_owned);
            }
            "extensions" => match value.as_object() {
                Some(spaces) => {
                    read.left_out.extend(spaces.keys().map(|space| LeftOut {
                        item: format!("extensions.{space}"),
                        reason: "provider extension".to_owned(),
                    }));
                }
                None => read.left_out.push(LeftOut {
                    item: "extensions".to_owned(),
                    reason: "malformed manifest field".to_owned(),
                }),
            },
            _ => read.left_out.push(LeftOut {
                item: key.clone(),
                reason: match key.as_str() {
                    "mcpServers" => "MCP servers",
                    "hooks" => "hooks",
                    _ => "unknown manifest field",
                }
                .to_owned(),
            }),
        }
    }
    if !valid_bundle_name(&read.name) {
        return Err(format!("{MANIFEST} has no valid name"));
    }
    Ok(read)
}

/// What a top-level entry is, when an import leaves it out; `None` for the
/// skills, the manifest and documents about the bundle.
fn unsupported(entry: &Entry) -> Option<&'static str> {
    let name = entry.path.to_ascii_lowercase();
    let stem = name.split('.').next().unwrap_or_default();
    match name.as_str() {
        "skills" | MANIFEST => None,
        "mcp.json" | ".mcp.json" => Some("MCP servers"),
        "hooks" | "hooks.json" => Some("hooks"),
        "agents" => Some("agents"),
        "commands" => Some("commands"),
        "rules" => Some("rules"),
        "lsp.json" | ".lsp.json" => Some("language servers"),
        _ if entry.is_dir() && name.contains('.') => Some("provider extension"),
        _ if !entry.is_dir()
            && (matches!(
                stem,
                "readme" | "license" | "licence" | "changelog" | "notice" | "copying"
            ) || name.starts_with('.')) =>
        {
            None
        }
        _ => Some("outside skills/, not copied"),
    }
}

/// The top-level `key: value` pairs of a SKILL.md's frontmatter.
// shortcut: plain, quoted and block text, not full YAML; switch to a YAML parser if a real skill needs more.
fn frontmatter(text: &str) -> Option<BTreeMap<String, String>> {
    let mut lines = text.trim_start_matches('\u{feff}').lines();
    if lines.next()?.trim_end() != "---" {
        return None;
    }
    let mut fields: Vec<(String, Vec<String>)> = Vec::new();
    loop {
        let line = lines.next()?;
        if line.trim_end() == "---" {
            break;
        }
        if line.starts_with([' ', '\t']) || line.trim().is_empty() {
            if let Some((_, value)) = fields.last_mut() {
                value.push(line.trim().to_owned());
            }
        } else if let Some((key, value)) = line.split_once(':') {
            fields.push((key.trim().to_owned(), vec![value.trim().to_owned()]));
        }
    }
    let value = |parts: Vec<String>| {
        let block = matches!(parts[0].as_str(), ">" | ">-" | ">+" | "|" | "|-" | "|+");
        let joined = parts[usize::from(block)..].join(" ").trim().to_owned();
        let quoted = |quote: char| joined.strip_prefix(quote)?.strip_suffix(quote);
        if block {
            joined
        } else if let Some(inner) = quoted('\'') {
            inner.replace("''", "'")
        } else if let Some(inner) = quoted('"') {
            inner.replace("\\\"", "\"").replace("\\\\", "\\")
        } else {
            joined
        }
    };
    Some(
        fields
            .into_iter()
            .map(|(key, parts)| (key, value(parts)))
            .collect(),
    )
}

/// The files of each directory in `skills/` that can be a skill, with paths
/// relative to it; what cannot is added to `left_out`.
fn skill_files(
    entries: &[Entry],
    left_out: &mut Vec<LeftOut>,
) -> Result<BTreeMap<String, Vec<Entry>>, String> {
    let mut skills: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    for entry in entries {
        let Some(path) = entry.path.strip_prefix("skills/") else {
            continue;
        };
        if !safe_path(path) {
            return Err(format!(
                "the bundle has an unsafe path: {:?}. Nothing was imported",
                entry.path
            ));
        }
        match path.split_once('/') {
            Some((skill, inner)) if !entry.is_dir() => {
                skills.entry(skill.to_owned()).or_default().push(Entry {
                    path: inner.to_owned(),
                    ..entry.clone()
                });
            }
            None if !entry.is_dir() => left_out.push(LeftOut {
                item: entry.path.clone(),
                reason: "not a skill folder".to_owned(),
            }),
            _ => {}
        }
    }
    skills.retain(|name, files| {
        let reason = if !files.iter().any(|file| file.path == SKILL_FILE) {
            "skill skipped: it has no SKILL.md"
        } else if files.iter().any(|file| !file.is_file()) {
            "skill skipped: it holds a link or a submodule"
        } else if !valid_skill_name(name) {
            "skill skipped: its folder name is not a valid skill name"
        } else {
            return true;
        };
        left_out.push(LeftOut {
            item: format!("skills/{name}"),
            reason: reason.to_owned(),
        });
        false
    });
    Ok(skills)
}

/// Reads every file of `skills`, a few at a time.
async fn download(
    github: &Arc<dyn GithubSource>,
    repository: &str,
    skills: BTreeMap<String, Vec<Entry>>,
) -> Result<BTreeMap<String, Vec<SkillFile>>, String> {
    let mut queue = skills
        .into_iter()
        .flat_map(|(skill, files)| files.into_iter().map(move |file| (skill.clone(), file)));
    let mut reads = JoinSet::new();
    let mut read: BTreeMap<String, Vec<SkillFile>> = BTreeMap::new();
    loop {
        while reads.len() < PARALLEL_READS
            && let Some((skill, entry)) = queue.next()
        {
            let (github, repository) = (Arc::clone(github), repository.to_owned());
            reads.spawn(async move {
                let data = blob(&github, &repository, &entry).await?;
                let file = SkillFile {
                    executable: entry.mode == "100755",
                    path: entry.path,
                    data,
                };
                Ok::<_, String>((skill, file))
            });
        }
        let Some(done) = reads.join_next().await else {
            break;
        };
        let (skill, file) = done.map_err(|error| error.to_string())??;
        read.entry(skill).or_default().push(file);
    }
    for files in read.values_mut() {
        files.sort_by(|a, b| a.path.cmp(&b.path));
    }
    Ok(read)
}

/// Checks a downloaded skill against the Agent Skills format, and returns
/// its description.
fn describe(
    name: &str,
    files: &[SkillFile],
    left_out: &mut Vec<LeftOut>,
) -> Result<String, &'static str> {
    let fields = files
        .iter()
        .find(|file| file.path == SKILL_FILE)
        .and_then(|file| std::str::from_utf8(&file.data).ok())
        .and_then(frontmatter)
        .ok_or("skill skipped: its SKILL.md has no readable frontmatter")?;
    if fields.get("name").map(String::as_str) != Some(name) {
        return Err("skill skipped: the name in its SKILL.md is not its folder's");
    }
    let description = fields
        .get("description")
        .filter(|text| !text.is_empty())
        .ok_or("skill skipped: its SKILL.md has no description")?;
    if fields.contains_key("hooks") {
        left_out.push(LeftOut {
            item: format!("skills/{name}/{SKILL_FILE}"),
            reason: "hooks in its frontmatter, not turned on".to_owned(),
        });
    }
    if let Some(file) = files.iter().find(|file| file.path == "agents/openai.yaml") {
        left_out.push(LeftOut {
            item: format!("skills/{name}/{}", file.path),
            reason: "provider extension, copied but not turned on".to_owned(),
        });
    }
    Ok(description.clone())
}

/// Reads the bundle `source` points to. The preview still lacks its review
/// hash and workers.
async fn read(
    github: &Arc<dyn GithubSource>,
    source: &str,
) -> Result<(SkillBundle, BundlePreview), String> {
    read_at(github, resolve(github, pointer(source)?).await?).await
}

/// Reads the bundle in `source`'s folder at its commit.
async fn read_at(
    github: &Arc<dyn GithubSource>,
    source: BundleSource,
) -> Result<(SkillBundle, BundlePreview), String> {
    let entries = tree(github, &source).await?;
    let entry = entries
        .iter()
        .find(|entry| entry.path == MANIFEST && entry.is_file())
        .ok_or_else(|| {
            format!("there is no {MANIFEST} in that folder; link to the folder that holds it")
        })?;
    if entry.size > MAX_BYTES {
        return Err(format!("{MANIFEST} is too large"));
    }
    let Manifest {
        name,
        version,
        description,
        author,
        license,
        mut left_out,
    } = manifest(&blob(github, &source.repository, entry).await?)?;
    left_out.extend(
        entries
            .iter()
            .filter(|entry| !entry.path.contains('/'))
            .filter_map(|entry| {
                Some(LeftOut {
                    item: entry.path.clone(),
                    reason: unsupported(entry)?.to_owned(),
                })
            }),
    );

    let files = skill_files(&entries, &mut left_out)?;
    let count: usize = files.values().map(Vec::len).sum();
    let size = files
        .values()
        .flatten()
        .fold(0usize, |sum, file| sum.saturating_add(file.size));
    if count > MAX_FILES || size > MAX_BYTES {
        return Err(too_large());
    }
    let mut skills = Vec::new();
    let mut previews = Vec::new();
    for (name, files) in download(github, &source.repository, files).await? {
        match describe(&name, &files, &mut left_out) {
            Ok(description) => {
                previews.push(PreviewSkill {
                    name: name.clone(),
                    description,
                    files: files
                        .iter()
                        .map(|file| PreviewFile {
                            path: file.path.clone(),
                            bytes: file.data.len() as u64,
                            executable: file.executable,
                        })
                        .collect(),
                });
                skills.push(BundleSkill { name, files });
            }
            Err(reason) => left_out.push(LeftOut {
                item: format!("skills/{name}"),
                reason: reason.to_owned(),
            }),
        }
    }

    // The bundle's own license file comes before the repository's.
    let own = entries.iter().find(|entry| {
        let name = entry.path.to_ascii_lowercase();
        entry.is_file()
            && entry.size <= 256 * 1024
            && matches!(
                name.as_str(),
                "license" | "license.md" | "license.txt" | "licence" | "copying"
            )
    });
    let repository = get(
        github,
        &format!("repos/{}/license?ref={}", source.repository, source.commit),
    )
    .await?;
    let text = match own {
        Some(entry) => Some(blob(github, &source.repository, entry).await?),
        None => repository.as_ref().and_then(content),
    };
    let repository_license = repository
        .as_ref()
        .and_then(|found| found["license"]["spdx_id"].as_str())
        .map(str::to_owned);
    let bundle = SkillBundle {
        name: name.clone(),
        source: source.clone(),
        license: license.clone().or_else(|| repository_license.clone()),
        license_text: text.map(|text| String::from_utf8_lossy(&text).into_owned()),
        skills,
    };
    if bundle.skills.is_empty() {
        let why: Vec<String> = left_out
            .iter()
            .map(|left| format!("{} ({})", left.item, left.reason))
            .collect();
        return Err(format!(
            "{name} has no skill that can be imported. Left out: {}",
            if why.is_empty() {
                "nothing".to_owned()
            } else {
                why.join(", ")
            }
        ));
    }
    bundle.check()?;
    let preview = BundlePreview {
        review: String::new(),
        source,
        name,
        version,
        description,
        author,
        license,
        repository_license,
        skills: previews,
        left_out,
        workers: Vec::new(),
    };
    Ok((bundle, preview))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_links_name_a_repository_and_the_rest() {
        let rest = |source: &str| pointer(source).map(|p| (p.repository, p.rest.join("/")));
        for (source, expected) in [
            ("acme/plugins", ""),
            ("https://github.com/acme/plugins.git", ""),
            (
                "https://github.com/acme/plugins/tree/main/plugins/a/?tab=x#y",
                "main/plugins/a",
            ),
            (
                "https://github.com/acme/plugins/blob/main/plugins/a/plugin.json",
                "main/plugins/a",
            ),
        ] {
            assert_eq!(
                rest(source),
                Ok(("acme/plugins".to_owned(), expected.to_owned())),
                "{source}"
            );
        }
        for source in [
            "",
            "acme",
            "https://example.com/acme/plugins",
            "https://github.com/acme/plugins/issues/1",
            "https://github.com/acme/plugins/blob/main/README.md",
            "https://github.com/acme/plugins/tree/main/../../x",
            "--help/x",
        ] {
            assert!(rest(source).is_err(), "{source}");
        }
        assert_eq!(encode("feat/a b?#"), "feat/a%20b%3F%23");
    }

    #[test]
    fn the_manifest_is_checked_as_the_specification_asks() {
        let check = |extra: &str| {
            manifest(format!(r#"{{"$schema":"{SCHEMA}","name":"tools"{extra}}}"#).as_bytes())
        };
        assert!(check("").unwrap().left_out.is_empty());
        let read = check(
            r#","license":"MIT","hooks":"./x","extensions":{"com.example.client":{}},"author":{"name":"A"}"#,
        )
        .unwrap();
        assert_eq!(read.license.as_deref(), Some("MIT"));
        assert_eq!(read.author.as_deref(), Some("A"));
        let mut items: Vec<_> = read.left_out.iter().map(|l| l.item.as_str()).collect();
        items.sort_unstable();
        assert_eq!(items, ["extensions.com.example.client", "hooks"]);
        for bad in [
            r#","version":1"#,
            r#","author":{"name":"A","x":"y"}"#,
            r#","keywords":[1]"#,
        ] {
            assert!(check(bad).is_err(), "{bad}");
        }
        assert!(manifest(br#"{"name":"tools"}"#).is_err(), "no $schema");
        assert!(manifest(b"[]").is_err());
    }

    #[test]
    fn frontmatter_reads_plain_quoted_and_block_text() {
        let fields = frontmatter(
            "---\r\nname: a\r\ndescription: >-\r\n  two\r\n  lines\r\nnote: 'it''s: ok'\r\nmore: \"a \\\"b\\\"\"\r\nplain: one\r\n  two\r\n---\r\nbody",
        )
        .unwrap();
        assert_eq!(fields["name"], "a");
        assert_eq!(fields["description"], "two lines");
        assert_eq!(fields["note"], "it's: ok");
        assert_eq!(fields["more"], "a \"b\"");
        assert_eq!(fields["plain"], "one two");
        assert_eq!(frontmatter("# No frontmatter"), None);
        assert_eq!(frontmatter("---\nname: a\n"), None, "never closed");
    }
}
