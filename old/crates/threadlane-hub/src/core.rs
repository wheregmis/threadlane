//! [`HubCore`]: the hub's roles over one database (docs/milestone-1.md §9).

use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::json;
use threadlane_core::adapters::ChannelAdapter;
use threadlane_core::client::{HubApi, TaskPullRequest};
use threadlane_core::github::{GithubSource, PullRequestFile};
use threadlane_core::ids::{LaneId, MachineId, ProjectId, SessionId, TaskId};
use threadlane_core::link::HubLink;
use threadlane_core::model::{NewOutboxMessage, OutboxKind, RunStatus, Urgency};
use threadlane_core::runtime::{StepHook, WakeTarget, Waker};
use threadlane_core::store::OutboxStore;
use threadlane_core::store::{InboxStore, MachineStore, OrgStore, SessionStore, TaskStore};
use threadlane_core::time::{Clock, Timestamp};
use threadlane_core::tools::ToolRegistry;
use threadlane_core::workspace::{SavedRemoval, WorkspaceRemoval, Workspaces, task_ref};
use threadlane_runner::GitWorkspaces;
use threadlane_runner::disk::format_bytes;
use threadlane_store::{HubDb, TaskPruningPolicy, TaskPruningReport, VersionPruningReport};
use threadlane_transport_iroh::{EndpointAddr, Gate};

use crate::defaults::ensure_defaults;
use crate::dispatcher::ClientChannel;
use crate::error::HubError;
use crate::handler::ClientApi;
use crate::link::LocalLink;
use crate::pairing::HubGate;
use crate::settings::HubSettings;
use crate::tools::{CLIENT_CHANNEL, HubTools};
use crate::wake::WakeHub;

#[derive(Debug, Clone)]
pub(crate) struct Inner {
    pub(crate) db: HubDb,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) hook: Arc<dyn StepHook>,
    pub(crate) settings: HubSettings,
    pub(crate) wake: Arc<WakeHub>,
    pub(crate) tools: Arc<dyn ToolRegistry>,
    pub(crate) dispatch: Arc<tokio::sync::Mutex<()>>,
    pub(crate) channels: Vec<Arc<dyn ChannelAdapter>>,
    /// How clients reach this hub over iroh, for join codes; `None` while
    /// the hub does not serve iroh.
    pub(crate) iroh: Option<EndpointAddr>,
    /// The local drivers for permission questions, in preference order.
    pub(crate) backends: Vec<Arc<dyn threadlane_core::backend::AgentBackend>>,
    /// Where the GitHub poller reads; `None` runs no poller.
    pub(crate) github: Option<Arc<dyn GithubSource>>,
    // Serialize cursor readers independently of the project-deletion lock.
    pub(crate) github_poll: Arc<tokio::sync::Mutex<()>>,
    pub(crate) workspaces: Option<PathBuf>,
    pub(crate) workspace_files: Option<Arc<dyn Workspaces>>,
    pub(crate) project_removal: Arc<tokio::sync::Mutex<()>>,
    /// Ended tasks whose worktrees were kept, and when.
    pub(crate) kept_worktrees: Arc<tokio::sync::Mutex<HashMap<TaskId, Timestamp>>>,
    pub(crate) last_pruned: Arc<tokio::sync::Mutex<Option<Timestamp>>>,
    /// When finished tasks were last archived; separate from pruning.
    pub(crate) last_archived: Arc<tokio::sync::Mutex<Option<Timestamp>>>,
    /// When old versions were last pruned.
    pub(crate) last_versions_pruned: Arc<tokio::sync::Mutex<Option<Timestamp>>>,
    /// Reads the free bytes on the disk holding the workspaces (#803).
    pub(crate) disk_space: DiskSpace,
    /// Whether the last disk check found the workspaces' disk low on space.
    pub(crate) disk_low: Arc<std::sync::atomic::AtomicBool>,
    /// When this hub process started, shown to every run (#652).
    pub(crate) started_at: Timestamp,
    /// Each task's pull requests as GitHub was last read for them.
    pub(crate) pull_status: Arc<tokio::sync::Mutex<HashMap<TaskId, Vec<TaskPullRequest>>>>,
    /// Each pull request's changed files, with the head they were read at.
    pub(crate) pull_files: Arc<tokio::sync::Mutex<PullFiles>>,
    /// The Dreaming summary and choices each lead session was last sent, so a resumed
    /// session gets it again only when it changes.
    // shortcut: in memory, so a hub restart resends it once per session, and a run that
    // never reaches the backend still counts as sent; keep it in the database if either costs.
    pub(crate) sent_preferences: Arc<tokio::sync::Mutex<HashMap<SessionId, String>>>,
    /// Run starts, steps and ends for the live run-status channel (#857);
    /// in memory only.
    pub(crate) live: Arc<crate::live::LiveLog>,
    /// Skill bundles read for review, and installs a worker has yet to
    /// answer (#884); in memory only.
    pub(crate) skill_imports: Arc<crate::skill_import::Imports>,
    /// The backend CLI updates the owner asked for (T-0890); in memory only.
    pub(crate) cli_updates: Arc<crate::backend_cli::CliUpdates>,
}

/// How the hub reads the free bytes on the disk holding a path: the file
/// system's own count, or a stand-in for tests.
#[derive(Clone)]
pub struct DiskSpace(Arc<FreeSpace>);

/// Reads the free bytes on the disk holding a path.
type FreeSpace = dyn Fn(&Path) -> Option<u64> + Send + Sync;

impl DiskSpace {
    /// Reads free space with `read`.
    pub fn new(read: impl Fn(&Path) -> Option<u64> + Send + Sync + 'static) -> Self {
        Self(Arc::new(read))
    }

    fn free(&self, path: &Path) -> Option<u64> {
        (self.0)(path)
    }
}

impl Default for DiskSpace {
    fn default() -> Self {
        Self::new(threadlane_runner::disk::free_space)
    }
}

impl std::fmt::Debug for DiskSpace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DiskSpace")
    }
}

/// Changed files by `(owner/name, number)`, with the head they were read at.
pub(crate) type PullFiles = HashMap<(String, u64), (String, Vec<PullRequestFile>)>;

/// The hub of one space: handler, placement, begin-run, tool gateway,
/// dispatcher, and lease sweep over one [`HubDb`].
///
/// Cheap to clone; clones share the wake mechanism. Everything durable is in
/// the database, so a fresh `HubCore` on the same database continues where a
/// previous one stopped.
#[derive(Debug, Clone)]
pub struct HubCore {
    pub(crate) inner: Arc<Inner>,
}

impl HubCore {
    /// Builds the hub with the built-in tools and the `client` channel, after making sure the defaults
    /// exist (a lead agent, lead bindings, the hub's machine row, dreaming where unset).
    ///
    /// # Errors
    ///
    /// Fails if the defaults cannot be written.
    pub async fn new(
        db: HubDb,
        clock: Arc<dyn Clock>,
        hook: Arc<dyn StepHook>,
        settings: HubSettings,
    ) -> Result<Self, HubError> {
        ensure_defaults(&db).await?;
        let wake = Arc::new(WakeHub::default());
        let project_removal: Arc<tokio::sync::Mutex<()>> = Arc::default();
        let tools: Arc<dyn ToolRegistry> = Arc::new(
            HubTools::new(
                db.clone(),
                Arc::clone(&clock),
                Arc::clone(&wake) as Arc<dyn Waker>,
                settings.reviewer.clone(),
            )
            .with_default_models(settings.default_models.clone())
            .with_removal_lock(Arc::clone(&project_removal))
            .with_wake_hub(Arc::clone(&wake)),
        );
        let started_at = clock.now();
        let core = Self {
            inner: Arc::new(Inner {
                started_at,
                db,
                clock,
                hook,
                settings,
                wake,
                tools,
                dispatch: Arc::default(),
                channels: vec![Arc::new(ClientChannel)],
                iroh: None,
                github: None,
                github_poll: Arc::default(),
                workspaces: None,
                workspace_files: None,
                project_removal,
                kept_worktrees: Arc::default(),
                last_pruned: Arc::default(),
                last_archived: Arc::default(),
                last_versions_pruned: Arc::default(),
                disk_space: DiskSpace::default(),
                disk_low: Arc::default(),
                pull_status: Arc::default(),
                pull_files: Arc::default(),
                sent_preferences: Arc::default(),
                live: Arc::default(),
                skill_imports: Arc::default(),
                cli_updates: Arc::default(),
                backends: Vec::new(),
            }),
        };
        core.ensure_dreaming().await?;
        // A restart keeps a low disk low until it clears the recovery
        // margin; with the check off it is never low.
        if core.inner.settings.low_disk_space.is_some() && core.inner.db.disk_low_noticed().await? {
            core.inner.disk_low.store(true, Ordering::Relaxed);
        }
        Ok(core)
    }

    /// Attaches local workspace files and shares their lock with the embedded runner.
    #[must_use]
    pub fn with_workspaces(self, root: PathBuf) -> Self {
        self.map_inner(|inner| {
            inner.workspace_files = Some(Arc::new(GitWorkspaces::new(root.clone())));
            inner.workspaces = Some(root);
        })
    }

    /// The same hub, reading free disk space with `disk_space`.
    #[must_use]
    pub fn with_disk_space(self, disk_space: DiskSpace) -> Self {
        self.map_inner(|inner| inner.disk_space = disk_space)
    }

    /// Checks the free space on the disk holding the task worktrees and
    /// tells you once when it drops below `low_disk_space`, and once when
    /// it is back (#803). Recovery needs a quarter more than the threshold,
    /// so a disk hovering at it does not flap. Returns whether it is low.
    async fn check_disk_space(&self, now: Timestamp) -> bool {
        let inner = &self.inner;
        let (Some(threshold), Some(root)) = (inner.settings.low_disk_space, &inner.workspaces)
        else {
            return false;
        };
        // The root may not exist yet before the first task; its disk is
        // the one its parent is on.
        let Some(free) = root
            .ancestors()
            .find_map(|path| inner.disk_space.free(path))
        else {
            return inner.disk_low.load(Ordering::Relaxed);
        };
        let was_low = inner.disk_low.load(Ordering::Relaxed);
        let low = if was_low {
            free < threshold.saturating_add(threshold / 4)
        } else {
            free < threshold
        };
        inner.disk_low.store(low, Ordering::Relaxed);
        let text = if low {
            format!(
                "The disk holding task worktrees ({}) has only {} free, below the {} warning \
                 level. New tasks may fail to set up for lack of space. Ended tasks' worktrees \
                 are now removed without waiting for their retention; ones with uncommitted or \
                 unpushed work are kept. Free some disk space to be safe.",
                root.display(),
                format_bytes(free),
                format_bytes(threshold)
            )
        } else {
            format!(
                "The disk holding task worktrees has {} free again.",
                format_bytes(free)
            )
        };
        if low != was_low {
            tracing::warn!(
                free,
                threshold,
                low,
                "disk space for task worktrees changed"
            );
        }
        // The notice must not hold up the cleanup that frees space: on a
        // full disk the store may not take it. It is sent on a later sweep,
        // since the store still holds the last state it took.
        match inner
            .db
            .disk_notice(low, &json!({ "text": text }), now)
            .await
        {
            Ok(Some(_)) => inner.wake.wake(WakeTarget::Dispatcher),
            Ok(None) => {}
            Err(error) => tracing::warn!(%error, low, "could not queue the disk space notice"),
        }
        low
    }

    pub(crate) async fn cleanup_project(
        &self,
        id: ProjectId,
        removal: &WorkspaceRemoval,
    ) -> Vec<String> {
        let leftovers = match &self.inner.workspace_files {
            Some(files) => files.remove(removal).await,
            None => Vec::new(),
        };
        if leftovers.is_empty()
            && let Err(error) = self.inner.db.finish_project_cleanup(id).await
        {
            tracing::error!(%error, "could not acknowledge project workspace cleanup");
        }
        leftovers
    }

    /// The same hub with another tool registry. Combine it with
    /// [`HubCore::tools`] through [`crate::CombinedTools`] to add tools
    /// rather than replace them. Links made earlier keep the old registry.
    #[must_use]
    pub fn with_tools(self, tools: Arc<dyn ToolRegistry>) -> Self {
        self.map_inner(|inner| inner.tools = tools)
    }

    /// The same hub with another set of channel adapters.
    #[must_use]
    pub fn with_channels(self, channels: Vec<Arc<dyn ChannelAdapter>>) -> Self {
        self.map_inner(|inner| inner.channels = channels)
    }

    /// The same hub, issuing join codes that reach it at `addr` over iroh.
    #[must_use]
    pub fn with_iroh(self, addr: EndpointAddr) -> Self {
        self.map_inner(|inner| inner.iroh = Some(addr))
    }

    /// The same hub, polling GitHub through `source` while its machine
    /// reports `gh` logged in (Plan.md §6.6).
    #[must_use]
    pub fn with_github(self, source: Arc<dyn GithubSource>) -> Self {
        self.map_inner(|inner| inner.github = Some(source))
    }

    /// Attaches the hub machine's backends for screening and permission review.
    #[must_use]
    pub fn with_backends(
        self,
        backends: Vec<Arc<dyn threadlane_core::backend::AgentBackend>>,
    ) -> Self {
        self.map_inner(|inner| inner.backends = backends)
    }

    fn map_inner(self, change: impl FnOnce(&mut Inner)) -> Self {
        let mut inner = Arc::unwrap_or_clone(self.inner);
        change(&mut inner);
        Self {
            inner: Arc::new(inner),
        }
    }

    /// The tool registry runs are given.
    #[must_use]
    pub fn tools(&self) -> Arc<dyn ToolRegistry> {
        Arc::clone(&self.inner.tools)
    }

    /// The hub's wake mechanism, shared by every clone.
    #[must_use]
    pub fn waker(&self) -> Arc<dyn Waker> {
        Arc::clone(&self.inner.wake) as Arc<dyn Waker>
    }

    /// The database this hub works on.
    #[must_use]
    pub fn db(&self) -> &HubDb {
        &self.inner.db
    }

    /// The settings this hub runs with.
    #[must_use]
    pub fn settings(&self) -> &HubSettings {
        &self.inner.settings
    }

    /// The client interface (Plan.md §11.2).
    #[must_use]
    pub fn api(&self) -> Arc<dyn HubApi> {
        Arc::new(ClientApi::new(self.clone()))
    }

    /// Who may connect over iroh: the admitted keys, joining, revocation.
    #[must_use]
    pub fn gate(&self) -> Arc<dyn Gate> {
        Arc::new(HubGate::new(self.clone()))
    }

    /// The link a runner on `machine` talks to the hub through. It receives
    /// every nudge sent from now on.
    #[must_use]
    pub fn link(&self, machine: MachineId) -> Arc<dyn HubLink> {
        Arc::new(LocalLink::new(self.clone(), machine))
    }

    /// The machine row of the hub's own runner.
    ///
    /// # Errors
    ///
    /// A store error, or [`HubError::NoHubMachine`].
    pub async fn local_machine(&self) -> Result<MachineId, HubError> {
        self.inner
            .db
            .machines()
            .await?
            .into_iter()
            .find(|machine| machine.is_hub)
            .map(|machine| machine.id)
            .ok_or(HubError::NoHubMachine)
    }

    /// Tells the owner, once per task, that its worktrees were kept rather
    /// than removed because of unsaved work. The key makes a later sweep
    /// that keeps them again send nothing. Like the disk notice, a failure
    /// to queue it does not hold up the cleanup.
    async fn notice_kept_worktrees(&self, task: TaskId, text: &str, now: Timestamp) {
        let message = NewOutboxMessage {
            project_id: None,
            lane_id: None,
            session_id: None,
            run_id: None,
            tool_call_id: Some(kept_worktrees_key(task)),
            kind: OutboxKind::SystemNotice,
            decision_id: None,
            channel: CLIENT_CHANNEL.to_owned(),
            body: json!({ "text": text }),
            urgency: Urgency::High,
            not_before: None,
            created_at: now,
        };
        match self.inner.db.enqueue(&message).await {
            Ok(_) => self.inner.wake.wake(WakeTarget::Dispatcher),
            Err(error) => {
                tracing::warn!(%task, %error, "could not queue the kept worktrees notice")
            }
        }
    }

    /// Removes the worktrees of ended tasks with no active run once nothing
    /// in them would be lost (see [`Workspaces::remove_finished`]). A task
    /// whose worktrees were kept is checked again after `worktree_cleanup`,
    /// or sooner when it runs again.
    ///
    /// They are kept `worktree_retention` after the task's last run, unless
    /// `disk_low`, when every one that can go goes (#803).
    async fn remove_idle_worktrees(&self, now: Timestamp, disk_low: bool) -> Result<(), HubError> {
        let inner = &self.inner;
        let (Some(recheck), Some(root), Some(files)) = (
            inner.settings.worktree_cleanup,
            &inner.workspaces,
            &inner.workspace_files,
        ) else {
            return Ok(());
        };
        let Ok(mut entries) = tokio::fs::read_dir(root.join("worktrees")).await else {
            return Ok(());
        };
        let mut candidate_ids = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name();
            if let Some(id) = name
                .to_str()
                .and_then(|name| task_ref(&serde_json::Value::String(name.to_owned())))
            {
                candidate_ids.push(id);
            }
        }
        for id in candidate_ids {
            let _removal = inner.project_removal.lock().await;
            let Some(task) = inner.db.task(id).await? else {
                continue;
            };
            if !task.status.is_terminal() {
                continue;
            }
            let runs = inner.db.lane_runs(task.lane_id).await?;
            if runs.iter().any(|run| run.status == RunStatus::Active) {
                continue;
            }
            let last_run = runs
                .iter()
                .filter_map(|run| run.ended_at)
                .max()
                .unwrap_or(task.created_at);
            if !disk_low && now.saturating_since(last_run) < inner.settings.worktree_retention {
                continue;
            }
            let kept = inner.kept_worktrees.lock().await.get(&id).copied();
            if kept.is_some_and(|kept| kept >= last_run && now.saturating_since(kept) < recheck) {
                continue;
            }
            let repositories: Vec<_> = inner
                .db
                .repositories(task.project_id)
                .await?
                .into_iter()
                .filter(|repository| task.repositories.contains(&repository.id))
                .collect();
            match files.remove_finished(task.id, &repositories).await {
                Ok(None) => {
                    inner.kept_worktrees.lock().await.remove(&id);
                    tracing::info!(task = %task.id, "removed an ended task's worktrees");
                }
                Ok(Some(reason)) => {
                    inner.kept_worktrees.lock().await.insert(id, now);
                    tracing::info!(task = %task.id, %reason, "kept an ended task's worktrees");
                    self.notice_kept_worktrees(
                        task.id,
                        &format!(
                            "Kept the worktrees of ended task {} instead of removing them: \
                             {reason}. Commit and push that work, or discard it; they are removed \
                             on a later cleanup once nothing in them would be lost.",
                            task.id
                        ),
                        now,
                    )
                    .await;
                }
                Err(error) => {
                    inner.kept_worktrees.lock().await.insert(id, now);
                    tracing::warn!(task = %task.id, %error, "could not remove an ended task's worktrees");
                }
            }
        }
        Ok(())
    }

    /// Runs one bounded Tier-2 compaction and Tier-3 pruning pass using the
    /// hub's configured retention settings and cleans up any pruned tasks'
    /// local worktrees.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn prune_tasks_once(&self) -> Result<TaskPruningReport, HubError> {
        let now = self.inner.clock.now();
        let settings = &self.inner.settings;
        let policy = TaskPruningPolicy {
            compact_before: settings.task_compaction.map(|age| now - age),
            prune_before: settings.task_pruning.map(|age| now - age),
            max_terminal_per_project: settings.max_terminal_tasks_per_project,
            batch_size: settings.pruning_batch_size,
            ignore_dreaming_barrier: false,
            // Pruning a task removes its worktrees, so it waits out their
            // retention too, unless the disk is low (#803).
            keep_worktrees_since: (!settings.worktree_retention.is_zero()
                && !self.inner.disk_low.load(Ordering::Relaxed))
            .then(|| now - settings.worktree_retention),
        };
        let report = self.inner.db.prune_tasks_batch(policy, now).await?;
        self.remove_deleted_worktrees(&report.workspace_removals, "pruned", now)
            .await;
        if report.compacted_tasks > 0 || report.pruned_tasks > 0 {
            tracing::info!(
                compacted = report.compacted_tasks,
                pruned = report.pruned_tasks,
                removed_journal_rows = report.removed_journal_rows,
                removed_tool_calls = report.removed_tool_calls,
                removed_memory_files = report.removed_memory_files,
                "completed task pruning pass"
            );
        }
        Ok(report)
    }

    /// Removes the worktrees of tasks whose records were deleted (`how`:
    /// pruned or deleted). Unsaved work in them is never deleted: those
    /// worktrees are kept, with a notice saying where.
    pub(crate) async fn remove_deleted_worktrees(
        &self,
        removals: &[WorkspaceRemoval],
        how: &str,
        now: Timestamp,
    ) {
        if !removals.is_empty()
            && let Some(files) = &self.inner.workspace_files
        {
            let _removal = self.inner.project_removal.lock().await;
            for removal in removals {
                // The task's records are gone, but unsaved work in its
                // worktrees is never deleted with them.
                let SavedRemoval { kept, leftovers } = files.remove_saved(removal).await;
                for (task, reason) in kept {
                    tracing::warn!(%task, %reason, how, "kept a removed task's worktrees");
                    let dir = self
                        .inner
                        .workspaces
                        .as_ref()
                        .map(|root| root.join("worktrees").join(task.to_string()));
                    let place =
                        dir.map_or_else(String::new, |dir| format!(" in {}", dir.display()));
                    self.notice_kept_worktrees(
                        task,
                        &format!(
                            "Task {task} was {how}, but its worktrees{place} were kept: {reason}. \
                             Nothing removes them now. Save that work (its branch stays in the \
                             repository), then delete the folder yourself."
                        ),
                        now,
                    )
                    .await;
                }
                if !leftovers.is_empty() {
                    tracing::warn!(?removal.tasks, ?leftovers, "leftover workspace files after removing tasks");
                }
            }
        }
    }

    async fn prune_tasks_if_due(&self, now: Timestamp) -> Result<(), HubError> {
        let settings = &self.inner.settings;
        if settings.task_compaction.is_none()
            && settings.task_pruning.is_none()
            && settings.max_terminal_tasks_per_project.is_none()
        {
            return Ok(());
        }
        {
            let mut last = self.inner.last_pruned.lock().await;
            if let Some(previous) = *last
                && now.saturating_since(previous) < settings.pruning_interval
            {
                return Ok(());
            }
            *last = Some(now);
        }
        let _ = self.prune_tasks_once().await?;
        Ok(())
    }

    /// Archives the finished tasks that finished more than the space's
    /// setting ago, in bounded batches. Archiving only marks tasks: nothing
    /// is deleted and worktrees are untouched. Returns how many it archived.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn archive_finished_tasks_once(&self) -> Result<usize, HubError> {
        let days = self.inner.db.archive_finished_days().await?;
        if days == 0 {
            return Ok(0);
        }
        let now = self.inner.clock.now();
        let before = now - Duration::from_secs(u64::from(days) * 24 * 60 * 60);
        let batch = self.inner.settings.pruning_batch_size.max(1);
        let mut archived = 0;
        loop {
            let count = self
                .inner
                .db
                .archive_finished_tasks(before, now, batch)
                .await?;
            archived += count;
            if count < batch {
                break;
            }
        }
        *self.inner.last_archived.lock().await = Some(now);
        if archived > 0 {
            tracing::info!(archived, days, "archived finished tasks");
        }
        Ok(archived)
    }

    /// Prunes old versions of notes, skills and instructions, and trims the
    /// transcripts of old routine runs, under the space's version retention,
    /// in bounded batches until nothing is left to prune. Returns what it
    /// removed.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn prune_versions_once(&self) -> Result<VersionPruningReport, HubError> {
        let now = self.inner.clock.now();
        let batch = self.inner.settings.pruning_batch_size.max(1);
        let mut total = VersionPruningReport::default();
        loop {
            let report = self.inner.db.prune_versions_batch(now, batch).await?;
            total.removed_versions += report.removed_versions;
            total.trimmed_routine_runs += report.trimmed_routine_runs;
            total.removed_journal_rows += report.removed_journal_rows;
            total.removed_tool_calls += report.removed_tool_calls;
            if report.removed_versions < batch && report.trimmed_routine_runs < batch {
                break;
            }
        }
        *self.inner.last_versions_pruned.lock().await = Some(now);
        if !total.is_empty() {
            tracing::info!(
                removed_versions = total.removed_versions,
                trimmed_routine_runs = total.trimmed_routine_runs,
                removed_journal_rows = total.removed_journal_rows,
                removed_tool_calls = total.removed_tool_calls,
                "pruned old versions"
            );
        }
        Ok(total)
    }

    async fn prune_versions_if_due(&self, now: Timestamp) -> Result<(), HubError> {
        if let Some(previous) = *self.inner.last_versions_pruned.lock().await
            && now.saturating_since(previous) < self.inner.settings.pruning_interval
        {
            return Ok(());
        }
        self.prune_versions_once().await?;
        Ok(())
    }

    async fn archive_finished_tasks_if_due(&self, now: Timestamp) -> Result<(), HubError> {
        if let Some(previous) = *self.inner.last_archived.lock().await
            && now.saturating_since(previous) < self.inner.settings.pruning_interval
        {
            return Ok(());
        }
        self.archive_finished_tasks_once().await?;
        Ok(())
    }

    /// Releases expired leases (their claimed events return to pending),
    /// sends the account notices that are due (Plan.md §5.3), and nudges
    /// runners if any lane is ready. Returns the released lanes.
    ///
    /// # Errors
    ///
    /// A store error.
    pub async fn sweep_once(&self) -> Result<Vec<LaneId>, HubError> {
        let now = self.inner.clock.now();
        let expired = self
            .inner
            .db
            .expire_leases(now, self.inner.settings.lease_ttl)
            .await?;
        let cutoff = Timestamp::from_millis(now.as_millis().saturating_sub(
            i64::try_from(self.inner.settings.lease_ttl.as_millis()).unwrap_or(i64::MAX),
        ));
        if let Err(error) = self.inner.db.mark_remote_workers_offline(cutoff).await {
            tracing::warn!(%error, "could not update remote worker status");
        }
        for lease in &expired {
            self.inner.live.lane_ended(lease.lane_id, lease.epoch, now);
        }
        // Release already committed above. Wake runners before optional maintenance.
        if !expired.is_empty() {
            self.inner.wake.wake(WakeTarget::Runners);
        }
        // A cooldown may have ended, or the space may have run out of
        // accounts without a notice yet (a crash in between).
        self.notice_accounts().await?;
        // A paused task's lead hears of an account that is free again (#847).
        self.offer_backend_switches().await?;
        if expired.is_empty() && !self.inner.db.ready_lanes(now).await?.is_empty() {
            self.inner.wake.wake(WakeTarget::Runners);
        }
        // Keep the lease sweep independent of GitHub polling when there is no cleanup.
        let cleanups = self.inner.db.project_cleanups().await?;
        if !cleanups.is_empty() {
            let _removal = self.inner.project_removal.lock().await;
            for (id, removal) in cleanups {
                self.cleanup_project(id, &removal).await;
            }
        }
        let disk_low = self.check_disk_space(now).await;
        self.remove_idle_worktrees(now, disk_low).await?;
        self.archive_finished_tasks_if_due(now).await?;
        self.prune_tasks_if_due(now).await?;
        self.prune_versions_if_due(now).await?;
        Ok(expired.into_iter().map(|lease| lease.lane_id).collect())
    }

    /// Runs the sweep loop, the dispatcher loop, the scheduler, and, with a
    /// GitHub source, the GitHub poller until `shutdown` completes. The
    /// first two run every `poll`, the dispatcher also on every dispatcher
    /// wake hint; the scheduler every `scheduler`; the poller at the
    /// interval GitHub asks for. Store errors are logged and retried on the
    /// next pass.
    ///
    /// # Errors
    ///
    /// [`HubError::Killed`] at an injected crash.
    pub async fn run(&self, shutdown: impl Future<Output = ()> + Send) -> Result<(), HubError> {
        tokio::select! {
            () = shutdown => Ok(()),
            result = self.sweep_loop() => result,
            result = self.dispatch_loop() => result,
            result = self.schedule_loop() => result,
            result = self.github_loop() => result,
        }
    }

    async fn schedule_loop(&self) -> Result<(), HubError> {
        loop {
            match self.schedule_once().await {
                Ok(0) => {}
                Ok(lanes) => tracing::debug!(lanes, "fired timers"),
                Err(HubError::Killed(killed)) => return Err(killed.into()),
                Err(error) => tracing::error!(%error, "scheduler pass failed"),
            }
            self.inner.clock.sleep(self.inner.settings.scheduler).await;
        }
    }

    async fn sweep_loop(&self) -> Result<(), HubError> {
        loop {
            match self.sweep_once().await {
                Ok(lanes) if !lanes.is_empty() => {
                    tracing::info!(?lanes, "released expired leases");
                }
                Ok(_) => {}
                Err(HubError::Killed(killed)) => return Err(killed.into()),
                Err(error) => tracing::error!(%error, "lease sweep failed"),
            }
            // Wake when the next cooldown ends, so that work resumes then
            // rather than on the next poll.
            let poll = self.inner.clock.now() + self.inner.settings.poll;
            let wake_at = match self.next_reset().await {
                Ok(Some(reset)) => reset.min(poll),
                Ok(None) => poll,
                Err(error) => {
                    tracing::error!(%error, "could not read the accounts");
                    poll
                }
            };
            self.inner.clock.sleep_until(wake_at).await;
        }
    }

    async fn dispatch_loop(&self) -> Result<(), HubError> {
        loop {
            let started_at = self.inner.clock.now();
            match self.dispatch_pass().await {
                Ok((0, false)) => {}
                Ok((sent, full_batch)) => {
                    if sent > 0 {
                        tracing::debug!(sent, "dispatched messages");
                    }
                    if full_batch {
                        continue;
                    }
                }
                Err(HubError::Killed(killed)) => return Err(killed.into()),
                Err(error) => tracing::error!(%error, "dispatcher pass failed"),
            }
            let poll = self.inner.clock.now() + self.inner.settings.poll;
            let deadline = match self.inner.db.next_delivery_after(started_at).await {
                Ok(Some(next)) => next.min(poll),
                Ok(None) => poll,
                Err(error) => {
                    tracing::error!(%error, "could not read the next delivery deadline");
                    poll
                }
            };
            tokio::select! {
                () = self.inner.wake.dispatcher_woken() => {}
                () = self.inner.clock.sleep_until(deadline) => {}
            }
        }
    }
}

/// The outbox key of the one notice that task `task`'s worktrees were kept
/// for unsaved work.
#[must_use]
pub fn kept_worktrees_key(task: TaskId) -> String {
    format!("system:worktree-kept:{task}")
}
