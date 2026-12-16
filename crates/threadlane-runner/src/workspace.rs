//! [`GitWorkspaces`]: a task's worktrees, made and saved with `git`
//! (Plan.md §5.5).
//!
//! Under the root, one clone per repository and one worktree per task per
//! repository:
//!
//! ```text
//! <root>/clones/<repository id>            git clone --no-checkout
//! <root>/worktrees/<task id>/<name>        git worktree add, branch threadlane/<task id>
//! <root>/worktrees/<task id>/.<name>.ready written once the worktree is whole
//! ```
//!
//! `git` runs as a subprocess with explicit arguments, never through a
//! shell, each command bounded by a timeout. Every name that reaches it is
//! validated, and options end with `--` where a value follows. The system
//! sets no credentials: `git` uses whatever logins this user has
//! (invariant 8); it is only kept from prompting for one.

use std::collections::{BTreeSet, HashMap};
use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use threadlane_core::codex_policy::{RULES_FILE, is_generated_rules};
use threadlane_core::ids::{RepositoryId, TaskId};
use threadlane_core::model::{KeptCommit, KeptWork, Repository};
use threadlane_core::workspace::{
    DiffFileStat, DiffPreview, MAX_START_PATCH, MergeCheck, PublishPreview, ReviewCheckout,
    ReviewRevision, SavedRemoval, SetupFailure, StartPatch, WorkspaceCounts, WorkspaceError,
    WorkspaceRemoval, Workspaces, task_branch, valid_branch_name, valid_commit_id,
    valid_repository_name,
};
use tokio::process::Command;
use tokio::sync::{Mutex, OwnedMutexGuard};

/// The longest any one `git` command may take; a clone of a large
/// repository is the slow case.
const GIT_TIMEOUT: Duration = Duration::from_secs(10 * 60);

/// Who the system's own checkpoint commits are by, set per command so they
/// do not depend on this user's `git` configuration. Signing is off because
/// it may need a key or a prompt.
pub(crate) const COMMITTER: [&str; 6] = [
    "-c",
    "user.name=Threadlane",
    "-c",
    "user.email=threadlane@localhost",
    "-c",
    "commit.gpgsign=false",
];

/// [`Workspaces`] on the local disk, with `git`.
#[derive(Debug, Clone)]
pub struct GitWorkspaces {
    root: PathBuf,
    repositories: Arc<Mutex<HashMap<RepositoryId, Arc<Mutex<()>>>>>,
}

impl GitWorkspaces {
    /// Workspaces under `root`, created as needed.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        Self {
            // Git runs inside a clone (`-C`), where a relative worktree path
            // would land under the clone instead of under `root`.
            root: std::path::absolute(&root).unwrap_or(root),
            repositories: Arc::default(),
        }
    }

    async fn lock_repository(&self, id: RepositoryId) -> OwnedMutexGuard<()> {
        let lock = Arc::clone(self.repositories.lock().await.entry(id).or_default());
        lock.lock_owned().await
    }

    async fn lock_removal(&self, removal: &WorkspaceRemoval) -> Vec<OwnedMutexGuard<()>> {
        // Cleanup may span multiple clones. Take their locks in the same order.
        let ids: BTreeSet<_> = removal
            .repositories
            .iter()
            .map(|(id, _)| *id)
            .chain(removal.clones.iter().copied())
            .collect();
        let mut locks = Vec::with_capacity(ids.len());
        for id in ids {
            locks.push(self.lock_repository(id).await);
        }
        locks
    }

    /// Where the task's worktree of `repository` is, set up or not.
    fn worktree(&self, task: TaskId, repository: &Repository) -> PathBuf {
        self.task_dir(task).join(&repository.name)
    }

    fn task_dir(&self, task: TaskId) -> PathBuf {
        self.root.join("worktrees").join(task.to_string())
    }

    /// Written once the worktree is whole; without it the worktree is made
    /// again.
    fn ready_marker(&self, task: TaskId, repository: &Repository) -> PathBuf {
        self.task_dir(task)
            .join(format!(".{}.ready", repository.name))
    }

    fn is_ready(&self, task: TaskId, repository: &Repository) -> bool {
        self.ready_marker(task, repository).is_file()
            && self.worktree(task, repository).join(".git").exists()
    }

    /// The repository's clone, made if missing. It is cloned beside its
    /// place and renamed into it, so a clone cut short is never mistaken for
    /// a whole one.
    async fn clone(&self, repository: &Repository) -> Result<PathBuf, WorkspaceError> {
        let clones = self.root.join("clones");
        let clone = clones.join(repository.id.to_string());
        if clone.join(".git").is_dir() {
            return Ok(clone);
        }
        let partial = clones.join(format!("{}.partial", repository.id));
        remove_dir(&partial).await?;
        create_dir(&clones).await?;
        git(
            None,
            [
                OsStr::new("clone"),
                OsStr::new("--no-checkout"),
                OsStr::new("--quiet"),
                OsStr::new("--"),
                OsStr::new(&repository.remote_url),
                partial.as_os_str(),
            ],
        )
        .await?;
        remove_dir(&clone).await?;
        tokio::fs::rename(&partial, &clone)
            .await
            .map_err(|error| io_error("moving the clone into place", &clone, &error))?;
        Ok(clone)
    }

    /// The task's worktree of `repository`, made on the task branch if it is
    /// not whole: from the branch if it exists, else from the latest
    /// default branch.
    ///
    /// A task branch made here starts with `start` applied (#790): on its
    /// base when this clone has it, else on the latest default branch. The
    /// patch is applied on a detached worktree and the branch made after, so
    /// a patch that does not apply, or an attempt cut short, leaves no
    /// branch, and the next attempt tries again rather than losing it. An
    /// existing task branch is reused as it is.
    async fn worktree_of(
        &self,
        task: TaskId,
        repository: &Repository,
        start: Option<&StartPatch>,
    ) -> Result<PathBuf, WorkspaceError> {
        let path = self.worktree(task, repository);
        if self.is_ready(task, repository) {
            return Ok(path);
        }
        let clone = self.clone(repository).await?;
        let marker = self.ready_marker(task, repository);
        remove_file(&marker).await?;
        remove_dir(&path).await?;
        create_dir(&self.task_dir(task)).await?;
        // Forget a registration left by a worktree that was cut short.
        git(Some(&clone), ["worktree", "prune"]).await?;
        git(Some(&clone), ["fetch", "--quiet", "origin"]).await?;
        let branch = task_branch(task);
        let reference = format!("refs/heads/{branch}");
        let exists = git(
            Some(&clone),
            ["rev-parse", "--verify", "--quiet", reference.as_str()],
        )
        .await
        .is_ok();
        let mut base = if start.is_some() && !exists {
            format!("refs/remotes/origin/{}", repository.default_branch)
        } else {
            format!("origin/{}", repository.default_branch)
        };
        let start = start.filter(|_| !exists);
        if let Some(start) = start {
            if !valid_commit_id(&start.base) {
                return Err(WorkspaceError(format!(
                    "the start patch of {} has no valid base",
                    repository.name
                )));
            }
            let commit = format!("{}^{{commit}}", start.base);
            if git(Some(&clone), ["cat-file", "-e", commit.as_str()])
                .await
                .is_ok()
            {
                base.clone_from(&start.base);
            }
        }
        let mut args = vec![
            OsStr::new("worktree"),
            OsStr::new("add"),
            OsStr::new("--quiet"),
        ];
        if exists {
            args.extend([OsStr::new("--"), path.as_os_str(), OsStr::new(&branch)]);
        } else if start.is_some() {
            // The handed commits go on a detached worktree; the task branch
            // is made only once all of them are in, so a branch that exists
            // never lacks them, whatever stopped an earlier attempt.
            args.extend([
                OsStr::new("--detach"),
                OsStr::new("--"),
                path.as_os_str(),
                OsStr::new(&base),
            ]);
        } else {
            args.extend([
                OsStr::new("-b"),
                OsStr::new(&branch),
                OsStr::new("--"),
                path.as_os_str(),
                OsStr::new(&base),
            ]);
        }
        let added = git(Some(&clone), args).await;
        if let Some(start) = start {
            let started = match added {
                Ok(_) => match self
                    .apply_start(&clone, task, repository, &path, start)
                    .await
                {
                    Ok(()) => git(Some(&path), ["switch", "--quiet", "-c", branch.as_str()])
                        .await
                        .map(drop),
                    Err(error) => Err(error),
                },
                Err(error) => Err(error),
            };
            if let Err(error) = started {
                // Best effort: what is left here has no ready marker and no
                // task branch, so the next attempt starts over.
                let _ = git(
                    Some(&clone),
                    [
                        OsStr::new("worktree"),
                        OsStr::new("remove"),
                        OsStr::new("--force"),
                        OsStr::new("--"),
                        path.as_os_str(),
                    ],
                )
                .await;
                return Err(error);
            }
        } else {
            added?;
        }
        tokio::fs::write(&marker, b"")
            .await
            .map_err(|error| io_error("marking the worktree ready", &marker, &error))?;
        Ok(path)
    }

    /// Applies `start` as commits on the detached worktree at `path`,
    /// keeping their authors, messages and content as they are.
    ///
    /// The mailbox is written in the clone's git directory, not the task's
    /// directory, so one left by an attempt cut short never blocks removing
    /// the task's worktrees.
    async fn apply_start(
        &self,
        clone: &Path,
        task: TaskId,
        repository: &Repository,
        path: &Path,
        start: &StartPatch,
    ) -> Result<(), WorkspaceError> {
        let file = clone
            .join(".git")
            .join(format!("threadlane-{task}.start.patch"));
        tokio::fs::write(&file, start.patch.as_bytes())
            .await
            .map_err(|error| io_error("writing the start patch", &file, &error))?;
        let mut args: Vec<&OsStr> = COMMITTER.iter().map(OsStr::new).collect();
        args.extend([
            OsStr::new("am"),
            OsStr::new("--quiet"),
            OsStr::new("--3way"),
            OsStr::new("--keep-cr"),
            // Subjects such as `[docs] Fix setup` stay whole, and a
            // configured whitespace fix does not change the content.
            OsStr::new("--keep"),
            OsStr::new("--whitespace=nowarn"),
            OsStr::new("--"),
            file.as_os_str(),
        ]);
        let applied = git(Some(path), args).await;
        remove_file(&file).await?;
        if let Err(error) = applied {
            let _ = git(Some(path), ["am", "--abort"]).await;
            return Err(WorkspaceError(format!(
                "the commits handed to {task} do not apply to {}: {error}",
                repository.name
            )));
        }
        Ok(())
    }

    /// Fetches the default branch into the repository's clone and returns
    /// the commit it is at.
    async fn fetch_base(&self, repository: &Repository) -> Result<String, WorkspaceError> {
        let clone = self.clone(repository).await?;
        git(Some(&clone), ["fetch", "--quiet", "origin"]).await?;
        let base = format!("origin/{}", repository.default_branch);
        let commit = git(Some(&clone), ["rev-parse", "--verify", base.as_str()]).await?;
        Ok(commit.trim().to_owned())
    }

    /// Whether `branch` merges into `base` cleanly, by `git merge-tree
    /// --write-tree`, which touches no worktree: the conflicting files.
    async fn conflicts(
        &self,
        repository: &Repository,
        base: &str,
        branch: &str,
    ) -> Result<Vec<String>, WorkspaceError> {
        let clone = self.clone(repository).await?;
        let args: Vec<OsString> = [
            "merge-tree",
            "--write-tree",
            "--name-only",
            "--no-messages",
            base,
            branch,
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let mut command = git_command(Some(&clone), &args);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let output = tokio::time::timeout(GIT_TIMEOUT, command.output())
            .await
            .map_err(|_| WorkspaceError("git merge-tree timed out".to_owned()))?
            .map_err(|error| WorkspaceError(format!("could not run git merge-tree: {error}")))?;
        // 0: merges cleanly; 1: conflicts; anything else: it could not tell.
        match output.status.code() {
            Some(0) => Ok(Vec::new()),
            Some(1) => {
                let mut files: Vec<String> = String::from_utf8_lossy(&output.stdout)
                    .lines()
                    .skip(1) // the tree it wrote
                    .take_while(|line| !line.is_empty())
                    .map(str::to_owned)
                    .collect();
                files.dedup();
                Ok(files)
            }
            _ => Err(WorkspaceError(format!(
                "git merge-tree failed ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            ))),
        }
    }

    /// Brings `base` into a clean worktree when it can: a rebase for a
    /// branch only this task has, a merge for one already shared, since
    /// rewriting pushed commits makes the next push to its PR fail (#730).
    /// Returns the files that conflict.
    async fn rebase(
        &self,
        repository: &Repository,
        path: &Path,
        base: &str,
        branch: &str,
    ) -> Result<Vec<String>, WorkspaceError> {
        if git(Some(path), ["merge-base", "--is-ancestor", base, "HEAD"])
            .await
            .is_ok()
        {
            return Ok(Vec::new());
        }
        if !git(Some(path), ["status", "--porcelain"]).await?.is_empty() {
            return self.conflicts(repository, base, branch).await;
        }
        let shared = shared(path, base, branch).await?;
        let mut args = COMMITTER.to_vec();
        if shared {
            args.extend(["merge", "--quiet", "--no-edit", base]);
        } else {
            args.extend(["rebase", "--quiet", base]);
        }
        if git(Some(path), args).await.is_ok() {
            return Ok(Vec::new());
        }
        // A rebase replays commit by commit, so it can stop where the
        // merge-tree of the tips would not: the files it stopped on.
        let mut files: Vec<String> = git(Some(path), ["diff", "--name-only", "--diff-filter=U"])
            .await
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect();
        let abort = if shared { "merge" } else { "rebase" };
        git(Some(path), [abort, "--abort"]).await?;
        if files.is_empty() {
            files = self.conflicts(repository, base, branch).await?;
        }
        Ok(files)
    }

    /// Commits each set-up worktree's uncommitted work, and returns what it
    /// committed: one commit per repository, and how many untracked files a
    /// tracked-only checkpoint left.
    async fn checkpoint_all(
        &self,
        task: TaskId,
        repositories: &[Repository],
        message: &str,
        untracked: bool,
    ) -> Result<KeptWork, WorkspaceError> {
        let mut kept = KeptWork::default();
        for repository in repositories {
            check(repository)?;
            let _repo = self.lock_repository(repository.id).await;
            if !self.is_ready(task, repository) {
                continue;
            }
            let path = self.worktree(task, repository);
            let committed = match self.commit(&path, task, message, untracked).await {
                Ok(committed) => committed,
                Err(error) => {
                    // The retry is told, so it can bring kept work back (#742).
                    let note = format!(
                        "The last run's work in {} could not be committed: {error}\n",
                        repository.name
                    );
                    let _ = std::fs::write(self.checkpoint_marker(task, repository), note);
                    return Err(error);
                }
            };
            if !committed.is_empty() {
                let head = git(Some(&path), ["rev-parse", "HEAD"]).await?;
                kept.commits.push(KeptCommit {
                    repository: repository.name.clone(),
                    commit: head.trim().to_owned(),
                    files: u32::try_from(committed.len()).unwrap_or(u32::MAX),
                });
            }
            if untracked {
                continue;
            }
            let left = git(Some(&path), ["ls-files", "--others", "--exclude-standard"]).await?;
            let generated = has_generated_rules(&path).await?;
            let left: Vec<&str> = left
                .lines()
                .filter(|file| !generated || *file != RULES_FILE)
                .collect();
            kept.untracked = kept
                .untracked
                .saturating_add(u32::try_from(left.len()).unwrap_or(u32::MAX));
            if committed.is_empty() && left.is_empty() {
                continue;
            }
            let note = checkpoint_note(&repository.name, &committed, &left);
            std::fs::write(self.checkpoint_marker(task, repository), note).map_err(|error| {
                WorkspaceError(format!("could not save the checkpoint note: {error}"))
            })?;
        }
        Ok(kept)
    }

    /// The commits kept of a lost run's work that the hub has not been told
    /// of yet (#953).
    fn kept_marker(&self, task: TaskId, repository: &Repository) -> PathBuf {
        self.task_dir(task)
            .join(format!(".{}.kept", repository.name))
    }

    /// What the last unfinished run's checkpoint did, for the next run.
    fn checkpoint_marker(&self, task: TaskId, repository: &Repository) -> PathBuf {
        self.task_dir(task)
            .join(format!(".{}.checkpoint", repository.name))
    }

    /// Commits what is uncommitted in one worktree on the task branch:
    /// untracked files too when `untracked`, otherwise tracked files only.
    /// Returns the files committed.
    async fn commit(
        &self,
        path: &Path,
        task: TaskId,
        message: &str,
        untracked: bool,
    ) -> Result<Vec<String>, WorkspaceError> {
        let branch = task_branch(task);
        // Detached HEAD has no symbolic ref.
        let head = git(Some(path), ["symbolic-ref", "--quiet", "--short", "HEAD"])
            .await
            .unwrap_or_default();
        if head.trim() != branch {
            return_to_branch(path, &branch, head.trim(), message, untracked).await?;
        }
        stage_checkpoint(path, untracked).await?;
        let staged = git(Some(path), ["diff", "--cached", "--name-only"]).await?;
        let files: Vec<String> = staged.lines().map(str::to_owned).collect();
        if files.is_empty() {
            return Ok(files);
        }
        let mut args = COMMITTER.to_vec();
        args.extend(["commit", "--quiet", "--no-verify", "--message", message]);
        git(Some(path), args).await?;
        Ok(files)
    }

    /// Computes a bounded diffstat + unified diff preview between `base` and
    /// `revision` inside `worktree`. Returns `Ok(None)` when the two commits
    /// have no changes between them.
    async fn compute_diff_preview(
        &self,
        repository: &Repository,
        worktree: &Path,
        base: &str,
        revision: &str,
    ) -> Result<Option<DiffPreview>, WorkspaceError> {
        let range = format!("{base}...{revision}");
        // Whether anything changed decides if a review gets a checkout
        // (#808), so it is asked of Git directly, with NUL-separated names
        // and submodule changes counted whatever `diff.ignoreSubmodules`
        // says, not inferred from the parsed numstat.
        let names = git(
            Some(worktree),
            [
                "diff",
                "--name-only",
                "-z",
                "--no-renames",
                "--ignore-submodules=none",
                range.as_str(),
            ],
        )
        .await?;
        if names.is_empty() {
            return Ok(None);
        }
        let numstat = git(
            Some(worktree),
            [
                "diff",
                "--numstat",
                "--no-renames",
                "--ignore-submodules=none",
                range.as_str(),
            ],
        )
        .await?;
        let files = parse_numstat(&numstat);
        let insertions = files.iter().map(|f| f.insertions).sum();
        let deletions = files.iter().map(|f| f.deletions).sum();
        let raw_patch = git(
            Some(worktree),
            [
                "diff",
                "--unified=3",
                "--no-color",
                "--no-renames",
                "--ignore-submodules=none",
                range.as_str(),
            ],
        )
        .await?;
        let (patch, truncated) = truncate_patch(&raw_patch, DIFF_MAX_LINES, DIFF_MAX_BYTES);
        Ok(Some(DiffPreview {
            repository: repository.name.clone(),
            base_branch: repository.default_branch.clone(),
            files,
            insertions,
            deletions,
            patch,
            truncated,
        }))
    }
}

/// Puts a worktree the agent switched to `head` (a branch, or detached when
/// empty) back on the task `branch`, keeping its work (#742). Commits made
/// on top of the task branch move onto it, and uncommitted changes come
/// along. Commits no other ref has, or uncommitted changes that do not
/// apply on the task branch, are committed where they are (untracked files
/// only when `untracked`), kept on a new `<branch>-switched` branch, and the
/// error names it.
async fn return_to_branch(
    path: &Path,
    branch: &str,
    head: &str,
    message: &str,
    untracked: bool,
) -> Result<(), WorkspaceError> {
    let at = if head.is_empty() {
        "a detached HEAD"
    } else {
        head
    };
    tracing::warn!(worktree = %path.display(), at, "the worktree left its task branch; switching back");
    // A checkout of a fetched PR tip is inspection, not new task work.
    // Do not promote it to the task branch after a squash merge.
    if head.is_empty()
        && let Ok(fetched) = git(Some(path), ["rev-parse", "--verify", "FETCH_HEAD^{commit}"]).await
        && fetched.trim()
            == git(Some(path), ["rev-parse", "--verify", "HEAD"])
                .await?
                .trim()
        && git(
            Some(path),
            ["status", "--porcelain", "--untracked-files=normal"],
        )
        .await?
        .is_empty()
    {
        git(
            Some(path),
            ["switch", "--quiet", "--no-overwrite-ignore", branch],
        )
        .await?;
        return Ok(());
    }
    if git(Some(path), ["merge-base", "--is-ancestor", branch, "HEAD"])
        .await
        .is_ok()
    {
        git(Some(path), ["branch", "--force", branch, "HEAD"]).await?;
    }
    // Commits only the switched-to branch (or detached HEAD) holds are the
    // agent's own; a branch it only inspected shares its commits with a
    // remote or another branch.
    // `--all` would include HEAD itself; `--branches` matches `--exclude` under refs/heads/.
    let own = format!("--exclude={head}");
    let mut unique = vec!["rev-list", "--max-count=1", "HEAD", "--not"];
    if !head.is_empty() {
        unique.push(own.as_str());
    }
    unique.extend(["--branches", "--tags", "--remotes"]);
    if git(Some(path), unique).await?.trim().is_empty()
        && git(Some(path), ["switch", "--quiet", branch]).await.is_ok()
    {
        return Ok(());
    }
    stage_checkpoint(path, untracked).await?;
    if !git(Some(path), ["diff", "--cached", "--name-only"])
        .await?
        .trim()
        .is_empty()
    {
        let mut args = COMMITTER.to_vec();
        args.extend(["commit", "--quiet", "--no-verify", "--message", message]);
        git(Some(path), args).await?;
    }
    // A new name each time, so an earlier run's kept work stays.
    let mut saved = format!("{branch}-switched");
    let mut n = 1;
    while git(Some(path), ["branch", saved.as_str(), "HEAD"])
        .await
        .is_err()
    {
        n += 1;
        if n > 100 {
            return Err(WorkspaceError(format!(
                "{} was on {at}, not on its branch {branch}, and no {branch}-switched branch name was free to keep its work",
                path.display()
            )));
        }
        saved = format!("{branch}-switched-{n}");
    }
    git(Some(path), ["switch", "--quiet", branch]).await?;
    Err(WorkspaceError(format!(
        "{} was on {at}, not on its branch {branch}, and its work there could not go on the task branch; it is committed on branch {saved}. Merge {saved} into {branch}",
        path.display()
    )))
}

/// Stage ordinary task changes without ingesting a Codex runtime artifact.
/// This also covers the fallback checkpoint on a switched/detached branch.
async fn stage_checkpoint(path: &Path, untracked: bool) -> Result<(), WorkspaceError> {
    let indexed = git(Some(path), ["ls-files", "--", RULES_FILE]).await?;
    let mode = if untracked { "--all" } else { "--update" };
    if !indexed.is_empty() {
        // A file committed in HEAD belongs to the task's history. Never hide
        // modifications or rewrite an already-approved revision.
        let tracked = git(Some(path), ["ls-tree", "HEAD", "--", RULES_FILE]).await?;
        if tracked.is_empty() {
            let blob = format!(":{RULES_FILE}");
            if is_generated_rules(&git(Some(path), ["show", &blob]).await?) {
                return Err(WorkspaceError(format!(
                    "Generated Codex rules are staged at {RULES_FILE}; unstage them before checkpointing"
                )));
            }
        }
    } else if untracked {
        let file = path.join(RULES_FILE);
        let (exclude, own_file) = match tokio::fs::symlink_metadata(&file).await {
            Err(error) if error.kind() == io::ErrorKind::NotFound => (true, false),
            Ok(meta) if meta.is_file() => {
                let generated = has_generated_rules(path).await?;
                (generated, !generated)
            }
            Ok(_) => (false, false),
            Err(error) => return Err(io_error("checking Codex rules in", &file, &error)),
        };
        if exclude {
            // Git can reject a literal ignored path even when it is an
            // exclusion. A one-character glob still matches exactly that path.
            let rule_pattern = RULES_FILE.replacen('.', "[.]", 1);
            let runtime = format!(":(top,glob,exclude){rule_pattern}");
            git(Some(path), ["add", mode, "--", ".", &runtime]).await?;
            return Ok(());
        }
        git(Some(path), ["add", mode]).await?;
        if own_file {
            // The Codex backend lists the path in info/exclude (#838), which
            // would hide the repository's own file there from `--all`. Only a
            // plain file: forcing a directory would stage what it ignores.
            git(Some(path), ["add", "--force", "--", RULES_FILE]).await?;
        }
        return Ok(());
    }
    git(Some(path), ["add", mode]).await?;
    Ok(())
}

async fn has_generated_rules(path: &Path) -> Result<bool, WorkspaceError> {
    let file = path.join(RULES_FILE);
    match tokio::fs::symlink_metadata(&file).await {
        Ok(meta) if meta.is_file() => match tokio::fs::read_to_string(&file).await {
            Ok(contents) => Ok(is_generated_rules(&contents)),
            Err(error)
                if matches!(
                    error.kind(),
                    io::ErrorKind::NotFound | io::ErrorKind::InvalidData
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(io_error("reading Codex rules in", &file, &error)),
        },
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error("checking Codex rules in", &file, &error)),
    }
}

/// Maximum unified diff lines stored in a [`DiffPreview`].
const DIFF_MAX_LINES: usize = 160;
/// Maximum UTF-8 bytes stored in a [`DiffPreview`] patch.
const DIFF_MAX_BYTES: usize = 12 * 1024;

fn parse_numstat(output: &str) -> Vec<DiffFileStat> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\t');
            let added = parts.next()?;
            let removed = parts.next()?;
            // Not trimmed: a path may begin or end with spaces, or be one.
            let path = parts.next()?;
            if path.is_empty() {
                return None;
            }
            if added == "-" && removed == "-" {
                return Some(DiffFileStat {
                    path: path.to_owned(),
                    insertions: 0,
                    deletions: 0,
                    binary: true,
                });
            }
            Some(DiffFileStat {
                path: path.to_owned(),
                insertions: added.parse().ok()?,
                deletions: removed.parse().ok()?,
                binary: false,
            })
        })
        .collect()
}

fn truncate_patch(raw: &str, max_lines: usize, max_bytes: usize) -> (String, bool) {
    let mut out = String::new();
    let mut truncated = false;
    for (index, line) in raw.split_inclusive('\n').enumerate() {
        if index >= max_lines || out.len() + line.len() > max_bytes {
            truncated = true;
            break;
        }
        out.push_str(line);
    }
    (out.trim_end_matches('\n').to_owned(), truncated)
}

#[async_trait]
impl Workspaces for GitWorkspaces {
    async fn prepare(
        &self,
        task: TaskId,
        repositories: &[Repository],
    ) -> Result<Vec<PathBuf>, WorkspaceError> {
        self.prepare_with_start(task, repositories, &[]).await
    }

    async fn prepare_with_start(
        &self,
        task: TaskId,
        repositories: &[Repository],
        start: &[StartPatch],
    ) -> Result<Vec<PathBuf>, WorkspaceError> {
        let mut paths = Vec::with_capacity(repositories.len());
        for repository in repositories {
            check(repository)?;
            let _repo = self.lock_repository(repository.id).await;
            let patch = start.iter().find(|patch| patch.repository == repository.id);
            paths.push(self.worktree_of(task, repository, patch).await?);
        }
        Ok(paths)
    }

    async fn start_patch(
        &self,
        task: TaskId,
        repository: &Repository,
        revision: &str,
    ) -> Result<StartPatch, WorkspaceError> {
        check(repository)?;
        if revision.is_empty() || revision.starts_with('-') {
            return Err(WorkspaceError(format!(
                "{revision:?} is not a commit or branch"
            )));
        }
        let _repo = self.lock_repository(repository.id).await;
        if !self.is_ready(task, repository) {
            return Err(WorkspaceError(format!(
                "{task} has no worktree of {}",
                repository.name
            )));
        }
        let path = self.worktree(task, repository);
        let commit = format!("{revision}^{{commit}}");
        let head = git(
            Some(&path),
            [
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                commit.as_str(),
            ],
        )
        .await
        .map_err(|_| {
            WorkspaceError(format!(
                "{revision:?} is not a commit or branch in your worktree of {}",
                repository.name
            ))
        })?;
        let head = head.trim().to_owned();
        let default = format!("origin/{}", repository.default_branch);
        // Qualified, so a local branch named `origin/<default>` is not used.
        let tracking = format!("refs/remotes/{default}");
        let base = git(
            Some(&path),
            ["merge-base", tracking.as_str(), head.as_str()],
        )
        .await?;
        let base = base.trim().to_owned();
        let range = format!("{base}..{head}");
        if base == head {
            return Err(WorkspaceError(format!(
                "{revision:?} has no commits beyond {default} in {}",
                repository.name
            )));
        }
        let merges = git(Some(&path), ["rev-list", "--merges", range.as_str()]).await?;
        if !merges.trim().is_empty() {
            return Err(WorkspaceError(format!(
                "{revision:?} has merge commits since it left {default}; hand over a branch \
                 of plain commits on {default}"
            )));
        }
        let args: Vec<OsString> = [
            "format-patch",
            "--stdout",
            "--binary",
            "--full-index",
            "--no-signature",
            // Against `format.coverLetter`, which would add a patch-less
            // message `git am` cannot apply.
            "--no-cover-letter",
            // Against `format.signOff`, which would add a sign-off the
            // commit does not have.
            "--no-signoff",
            "--keep-subject",
            range.as_str(),
        ]
        .into_iter()
        .map(OsString::from)
        .collect();
        let command = git_command(Some(&path), &args);
        let too_large = || {
            WorkspaceError(format!(
                "the commits of {revision:?} are more than {MAX_START_PATCH} bytes; at most \
                 {MAX_START_PATCH} can be handed over"
            ))
        };
        let output = bounded_output(command, MAX_START_PATCH, GIT_TIMEOUT)
            .await
            .map_err(|error| match error {
                BoundedError::Io(error) => {
                    WorkspaceError(format!("could not run git format-patch: {error}"))
                }
                BoundedError::TimedOut => WorkspaceError(timed_out("git", &args, GIT_TIMEOUT)),
                BoundedError::TooLarge => too_large(),
            })?;
        if !output.status.success() {
            return Err(WorkspaceError(format!(
                "git format-patch failed ({}): {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim()
            )));
        }
        // A lossy conversion would change the commits; binary files come
        // out as text, so only text in another encoding is refused.
        let patch = String::from_utf8(output.stdout).map_err(|_| {
            WorkspaceError(format!(
                "the commits of {revision:?} change text that is not UTF-8, which cannot be handed over"
            ))
        })?;
        if patch.len() > MAX_START_PATCH {
            return Err(too_large());
        }
        Ok(StartPatch {
            repository: repository.id,
            base,
            patch,
        })
    }

    async fn verify_submission(
        &self,
        task: TaskId,
        repositories: &[Repository],
        revisions: &[MergeCheck],
    ) -> Result<(), WorkspaceError> {
        for repository in repositories {
            let _repo = self.lock_repository(repository.id).await;
            let head = git(
                Some(&self.worktree(task, repository)),
                ["rev-parse", "--verify", "HEAD"],
            )
            .await?;
            if !revisions.iter().any(|check| {
                check.repository == repository.name
                    && check.revision.as_deref() == Some(head.trim())
            }) {
                return Err(WorkspaceError(format!(
                    "{} changed after submission; submit the final revision again",
                    repository.name
                )));
            }
        }
        Ok(())
    }

    async fn prepare_review(
        &self,
        task: TaskId,
        checkout: ReviewCheckout,
        repositories: &[Repository],
        revisions: &[ReviewRevision],
    ) -> Result<Vec<PathBuf>, WorkspaceError> {
        if repositories.len() != revisions.len() {
            return Err(WorkspaceError(
                "review must pin one commit per repository".into(),
            ));
        }
        let mut paths = Vec::with_capacity(repositories.len());
        if repositories.is_empty() {
            return Ok(paths);
        }
        let root = tokio::fs::canonicalize(&self.root)
            .await
            .map_err(|error| io_error("resolving", &self.root, &error))?;
        let task_dir = root.join("worktrees").join(task.to_string());
        let reviews = task_dir.join(".reviews");
        let dir = reviews.join(match checkout {
            ReviewCheckout::Submission(run) => run.to_string(),
            ReviewCheckout::PullRequest(number) => format!("pr-{number}"),
        });
        checked_dir(&root, &task_dir).await?;
        checked_dir(&root, &reviews).await?;
        checked_dir(&root, &dir).await?;
        for (repository, revision) in repositories.iter().zip(revisions) {
            check(repository)?;
            let commit = revision.commit.as_str();
            if repository.id != revision.repository || !valid_commit_id(commit) {
                return Err(WorkspaceError(format!(
                    "invalid review revision for {}",
                    repository.name
                )));
            }
            let _repo = self.lock_repository(repository.id).await;
            let path = dir.join(&repository.name);
            let marker = dir.join(format!(".{}.ready", repository.name));
            checked_dir(&root, &path).await?;
            if marker.is_file() && path.join(".git").is_file() {
                if !git(
                    Some(&path),
                    ["status", "--porcelain", "--untracked-files=no"],
                )
                .await?
                .is_empty()
                {
                    return Err(WorkspaceError(format!(
                        "review worktree for {} has changed",
                        repository.name
                    )));
                }
                if git(Some(&path), ["rev-parse", "--abbrev-ref", "HEAD"])
                    .await?
                    .trim()
                    != "HEAD"
                    || git(Some(&path), ["rev-parse", "HEAD"]).await?.trim() != commit
                {
                    match checkout {
                        ReviewCheckout::PullRequest(_) => {
                            git(
                                Some(&path),
                                ["checkout", "--detach", "--no-overwrite-ignore", commit],
                            )
                            .await?;
                        }
                        ReviewCheckout::Submission(_) => {
                            return Err(WorkspaceError(format!(
                                "review worktree for {} has changed",
                                repository.name
                            )));
                        }
                    }
                }
            } else {
                let clone = self.clone(repository).await?;
                if let ReviewCheckout::PullRequest(number) = checkout
                    && git(
                        Some(&clone),
                        ["cat-file", "-e", &format!("{commit}^{{commit}}")],
                    )
                    .await
                    .is_err()
                {
                    // Fork PRs may exist only under the base repository's pull refs.
                    git(
                        Some(&clone),
                        [
                            "fetch",
                            "--quiet",
                            "origin",
                            &format!("refs/pull/{number}/head"),
                        ],
                    )
                    .await?;
                }
                remove_file(&marker).await?;
                remove_dir(&path).await?;
                create_dir(&dir).await?;
                git(Some(&clone), ["worktree", "prune", "--expire", "now"]).await?;
                git(
                    Some(&clone),
                    [
                        OsStr::new("worktree"),
                        OsStr::new("add"),
                        OsStr::new("--detach"),
                        OsStr::new("--"),
                        path.as_os_str(),
                        OsStr::new(commit),
                    ],
                )
                .await?;
                copy_dependencies(&self.worktree(task, repository), &path).await;
                tokio::fs::write(&marker, b"").await.map_err(|error| {
                    io_error("marking the review worktree ready", &marker, &error)
                })?;
            }
            paths.push(path);
        }
        Ok(paths)
    }

    async fn review_setup_failure(
        &self,
        repository: &Repository,
        number: u64,
    ) -> Option<SetupFailure> {
        let clone = self.root.join("clones").join(repository.id.to_string());
        if check(repository).is_err() || !clone.join(".git").is_dir() {
            return None;
        }
        let pull_ref = format!("refs/pull/{number}/head");
        // ls-remote succeeds with no output when the remote has no such ref,
        // and fails when the remote cannot be reached: only the first is sure.
        let listed = git(Some(&clone), ["ls-remote", "origin", &pull_ref])
            .await
            .ok()?;
        listed.trim().is_empty().then(|| SetupFailure {
            step: format!("fetching {pull_ref} from {}", repository.name),
            reason: format!(
                "the remote has no such ref, so pull request #{number} does not exist in {}. \
                 Check the PR number and repository",
                repository.name
            ),
        })
    }

    async fn checkpoint(
        &self,
        task: TaskId,
        repositories: &[Repository],
        message: &str,
    ) -> Result<(), WorkspaceError> {
        self.checkpoint_all(task, repositories, message, true)
            .await
            .map(drop)
    }

    async fn checkpoint_tracked(
        &self,
        task: TaskId,
        repositories: &[Repository],
        message: &str,
    ) -> Result<(), WorkspaceError> {
        self.checkpoint_all(task, repositories, message, false)
            .await
            .map(drop)
    }

    async fn keep_lost_work(
        &self,
        task: TaskId,
        repositories: &[Repository],
        message: &str,
    ) -> Result<KeptWork, WorkspaceError> {
        // One repository at a time, so one that fails keeps the others'
        // commits, and each commit stays on disk until the hub has it.
        let mut kept = KeptWork::default();
        for repository in repositories {
            let marker = self.kept_marker(task, repository);
            let mut pending: Vec<KeptCommit> = std::fs::read_to_string(&marker)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            match self
                .checkpoint_all(task, std::slice::from_ref(repository), message, false)
                .await
            {
                Ok(one) => {
                    kept.untracked = kept.untracked.saturating_add(one.untracked);
                    if !one.commits.is_empty() {
                        pending.extend(one.commits);
                        let text = serde_json::to_string(&pending).map_err(|error| {
                            WorkspaceError(format!("could not save the kept work: {error}"))
                        })?;
                        std::fs::write(&marker, text).map_err(|error| {
                            WorkspaceError(format!("could not save the kept work: {error}"))
                        })?;
                    }
                }
                Err(error) => tracing::warn!(
                    %error,
                    repository = %repository.name,
                    "could not keep a lost run's work"
                ),
            }
            kept.commits.extend(pending);
        }
        Ok(kept)
    }

    async fn kept_work_reported(&self, task: TaskId, repositories: &[Repository]) {
        for repository in repositories {
            let _ = std::fs::remove_file(self.kept_marker(task, repository));
        }
    }

    async fn checkpoint_notes(&self, task: TaskId, repositories: &[Repository]) -> String {
        repositories
            .iter()
            .filter_map(|repository| {
                std::fs::read_to_string(self.checkpoint_marker(task, repository)).ok()
            })
            .collect()
    }

    async fn clear_checkpoint_notes(&self, task: TaskId, repositories: &[Repository]) {
        for repository in repositories {
            let _ = std::fs::remove_file(self.checkpoint_marker(task, repository));
        }
    }

    async fn check_merge(
        &self,
        task: TaskId,
        repositories: &[Repository],
    ) -> Result<Vec<MergeCheck>, WorkspaceError> {
        let branch = format!("refs/heads/{}", task_branch(task));
        let mut checks = Vec::new();
        for repository in repositories {
            check(repository)?;
            let _repo = self.lock_repository(repository.id).await;
            if !self.is_ready(task, repository) {
                continue;
            }
            let commit = self.fetch_base(repository).await?;
            let worktree = self.worktree(task, repository);
            let revision = git(Some(&worktree), ["rev-parse", "--verify", branch.as_str()]).await?;
            let revision = revision.trim().to_owned();
            let preview = self
                .compute_diff_preview(repository, &worktree, &commit, &revision)
                .await;
            // A diff that failed is not proof of no changes: only a computed empty one is.
            let unchanged = matches!(preview, Ok(None));
            let diff = preview.ok().flatten();
            checks.push(MergeCheck {
                repository: repository.name.clone(),
                branch: repository.default_branch.clone(),
                conflicts: self.conflicts(repository, &commit, &revision).await?,
                base: commit,
                revision: Some(revision),
                diff,
                unchanged,
            });
        }
        Ok(checks)
    }

    async fn bring_in_base(
        &self,
        task: TaskId,
        repositories: &[Repository],
    ) -> Result<Vec<MergeCheck>, WorkspaceError> {
        let branch = task_branch(task);
        let mut checks = Vec::new();
        for repository in repositories {
            check(repository)?;
            let _repo = self.lock_repository(repository.id).await;
            if !self.is_ready(task, repository) {
                continue;
            }
            let commit = self.fetch_base(repository).await?;
            let path = self.worktree(task, repository);
            checks.push(MergeCheck {
                repository: repository.name.clone(),
                branch: repository.default_branch.clone(),
                conflicts: self.rebase(repository, &path, &commit, &branch).await?,
                base: commit,
                revision: None,
                diff: None,
                unchanged: false,
            });
        }
        Ok(checks)
    }

    async fn preview_publish(
        &self,
        task: TaskId,
        repository: &Repository,
        expected_head: Option<&str>,
        target: &str,
    ) -> Result<PublishPreview, WorkspaceError> {
        check(repository)?;
        let _repo = self.lock_repository(repository.id).await;
        if !self.is_ready(task, repository) {
            return Err(WorkspaceError("no worktree was set up".into()));
        }
        let worktree = self.worktree(task, repository);
        let revision = branch_revision(&worktree, &task_branch(task)).await?;
        let diff = if let Some(head) = expected_head {
            check_fast_forward(&worktree, head, &revision).await?;
            let mut diff = self
                .compute_diff_preview(repository, &worktree, head, &revision)
                .await?;
            if let Some(diff) = &mut diff {
                diff.base_branch = format!("PR head {}", &head[..12]);
            }
            diff
        } else {
            let base = self.fetch_base(repository).await?;
            check_extends_remote(&worktree, target, &revision).await?;
            self.compute_diff_preview(repository, &worktree, &base, &revision)
                .await?
        };
        Ok(PublishPreview { revision, diff })
    }

    async fn removal_counts(&self, removal: &WorkspaceRemoval) -> WorkspaceCounts {
        let _repos = self.lock_removal(removal).await;
        let mut counts = WorkspaceCounts::default();
        let Ok(root) = tokio::fs::canonicalize(&self.root).await else {
            return counts;
        };
        for task in &removal.tasks {
            for (_, name) in &removal.repositories {
                if valid_repository_name(name)
                    && matches!(
                        checked_dir(
                            &root,
                            &root.join("worktrees").join(task.to_string()).join(name)
                        )
                        .await,
                        Ok(true)
                    )
                {
                    counts.worktrees += 1;
                }
            }
        }
        for path in clone_paths(&root, removal) {
            if matches!(checked_dir(&root, &path).await, Ok(true)) {
                counts.clones += 1;
            }
        }
        counts
    }

    async fn remove(&self, removal: &WorkspaceRemoval) -> Vec<String> {
        let _repos = self.lock_removal(removal).await;
        self.remove_locked(removal).await
    }

    async fn remove_saved(&self, removal: &WorkspaceRemoval) -> SavedRemoval {
        let _repos = self.lock_removal(removal).await;
        let names: Vec<&str> = removal
            .repositories
            .iter()
            .map(|(_, name)| name.as_str())
            .collect();
        let mut kept = Vec::new();
        let mut tasks = Vec::new();
        for &task in &removal.tasks {
            match unsaved_work(&self.task_dir(task), &names).await {
                Ok(None) => tasks.push(task),
                Ok(Some(reason)) => kept.push((task, reason)),
                Err(error) => kept.push((task, format!("they could not be checked: {error}"))),
            }
        }
        // A kept worktree still needs its clone's git directory.
        let clones = if kept.is_empty() {
            removal.clones.clone()
        } else {
            Vec::new()
        };
        let leftovers = self
            .remove_locked(&WorkspaceRemoval {
                tasks,
                repositories: removal.repositories.clone(),
                clones,
            })
            .await;
        SavedRemoval { kept, leftovers }
    }

    async fn remove_finished(
        &self,
        task: TaskId,
        repositories: &[Repository],
    ) -> Result<Option<String>, WorkspaceError> {
        let removal = WorkspaceRemoval {
            tasks: vec![task],
            repositories: repositories
                .iter()
                .map(|repository| (repository.id, repository.name.clone()))
                .collect(),
            clones: Vec::new(),
        };
        let _repos = self.lock_removal(&removal).await;
        let dir = self.task_dir(task);
        let names: Vec<&str> = repositories
            .iter()
            .map(|repository| repository.name.as_str())
            .collect();
        if let Some(reason) = unsaved_work(&dir, &names).await? {
            return Ok(Some(reason));
        }
        match self.remove_locked(&removal).await.as_slice() {
            [] => Ok(None),
            leftovers => Err(WorkspaceError(format!(
                "could not remove {}",
                leftovers.join(", ")
            ))),
        }
    }
}

impl GitWorkspaces {
    async fn remove_locked(&self, removal: &WorkspaceRemoval) -> Vec<String> {
        let root = match tokio::fs::canonicalize(&self.root).await {
            Ok(root) => root,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
            Err(error) => {
                tracing::warn!(%error, path = %self.root.display(), "workspace cleanup failed");
                return vec![self.root.display().to_string()];
            }
        };
        let mut leftovers = Vec::new();
        for task in &removal.tasks {
            let task_dir = root.join("worktrees").join(task.to_string());
            let result = remove_task_dir(&root, &task_dir, removal).await;
            report_leftover(&mut leftovers, &task_dir, result);
        }
        // Keep clones available so a later sweep can unregister any failed worktree.
        let task_failed = !leftovers.is_empty();
        for path in clone_paths(&root, removal) {
            let result = match checked_dir(&root, &path).await {
                Ok(false) => Ok(()),
                Ok(true) if !task_failed => remove_dir(&path).await,
                Ok(true) => Err(WorkspaceError("waiting for task worktree cleanup".into())),
                Err(error) => Err(error),
            };
            report_leftover(&mut leftovers, &path, result);
        }
        leftovers
    }
}

/// Whether any of the task's own commits (past `base`) is on another
/// branch or a remote one: it was pushed, under its own name or onto
/// another task's PR, or another task merged it in.
async fn shared(path: &Path, base: &str, branch: &str) -> Result<bool, WorkspaceError> {
    let own = git(Some(path), ["rev-list", "--count", "HEAD", "--not", base]).await?;
    let exclude = format!("--exclude={branch}");
    let alone = git(
        Some(path),
        [
            "rev-list",
            "--count",
            "HEAD",
            "--not",
            base,
            "--remotes",
            &exclude,
            "--branches",
        ],
    )
    .await?;
    Ok(own.trim() != alone.trim())
}

/// Refuses a push of `revision` to `target` that could not land: the
/// remote branch, as just fetched, has a commit `revision` lacks (#730).
async fn check_extends_remote(
    worktree: &Path,
    target: &str,
    revision: &str,
) -> Result<(), WorkspaceError> {
    let remote = format!("refs/remotes/origin/{target}");
    let Ok(head) = git(
        Some(worktree),
        ["rev-parse", "--verify", "--quiet", &remote],
    )
    .await
    else {
        return Ok(());
    };
    let head = head.trim();
    if git(
        Some(worktree),
        ["merge-base", "--is-ancestor", head, revision],
    )
    .await
    .is_ok()
    {
        return Ok(());
    }
    Err(WorkspaceError(format!(
        "this push would be rejected: {target} on the remote is at {head}, which the task \
         branch does not contain, so its history was rewritten or the remote moved. Merge it \
         in (git merge origin/{target}; do not rebase), then publish again."
    )))
}

pub(crate) async fn branch_revision(
    worktree: &Path,
    branch: &str,
) -> Result<String, WorkspaceError> {
    let reference = format!("refs/heads/{branch}");
    Ok(git(Some(worktree), ["rev-parse", "--verify", &reference])
        .await?
        .trim()
        .to_owned())
}

fn clone_paths<'a>(
    root: &'a Path,
    removal: &'a WorkspaceRemoval,
) -> impl Iterator<Item = PathBuf> + 'a {
    removal.clones.iter().flat_map(|id| {
        [
            root.join("clones").join(id.to_string()),
            root.join("clones").join(format!("{id}.partial")),
        ]
    })
}

fn report_leftover(paths: &mut Vec<String>, path: &Path, result: Result<(), WorkspaceError>) {
    if let Err(error) = result {
        tracing::warn!(%error, path = %path.display(), "workspace cleanup failed");
        paths.push(path.display().to_string());
    }
}

async fn checked_dir(root: &Path, path: &Path) -> Result<bool, WorkspaceError> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(metadata) => {
            let resolved = tokio::fs::canonicalize(path)
                .await
                .map_err(|error| io_error("resolving", path, &error))?;
            if resolved == root
                || !resolved.starts_with(root)
                || resolved != path
                || !metadata.is_dir()
            {
                return Err(WorkspaceError(format!(
                    "Refusing to remove an unsafe workspace path: {}",
                    path.display()
                )));
            }
            Ok(true)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(io_error("checking", path, &error)),
    }
}

/// What in the task's directory, review rounds included, would be lost if it
/// were removed: uncommitted changes, a commit on no remote branch, or a
/// directory that is not a worktree of one of the repositories `names`.
async fn unsaved_work(dir: &Path, names: &[&str]) -> Result<Option<String>, WorkspaceError> {
    let mut sets = vec![dir.to_path_buf()];
    let mut index = 0;
    while let Some(set) = sets.get(index).cloned() {
        index += 1;
        let mut entries = match tokio::fs::read_dir(&set).await {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
            Err(error) => return Err(io_error("reading", &set, &error)),
        };
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|error| io_error("reading", &set, &error))?
        {
            let path = entry.path();
            let name = entry.file_name();
            let is_dir = entry
                .file_type()
                .await
                .map_err(|error| io_error("checking", &path, &error))?
                .is_dir();
            let marker = |suffix: &str| {
                names
                    .iter()
                    .any(|repository| name == format!(".{repository}.{suffix}").as_str())
            };
            if !is_dir && (marker("ready") || marker("checkpoint") || marker("kept")) {
                continue;
            }
            if index == 1 && name == ".reviews" && is_dir {
                let mut rounds = tokio::fs::read_dir(&path)
                    .await
                    .map_err(|error| io_error("reading", &path, &error))?;
                while let Some(round) = rounds
                    .next_entry()
                    .await
                    .map_err(|error| io_error("reading", &path, &error))?
                {
                    sets.push(round.path());
                }
                continue;
            }
            let known = names.iter().any(|repository| name == *repository);
            // Without its `.git` file, git would look in a parent directory.
            if !known || !is_dir || !path.join(".git").is_file() {
                return Ok(Some(format!("{} is not a known worktree", path.display())));
            }
            // Explicit, so `status.showUntrackedFiles=no` or a submodule's
            // `ignore = all` cannot hide changes. `normal` lists an untracked
            // directory once, not every file under it, so a stray
            // `node_modules` cannot overflow the output.
            let status = git(
                Some(&path),
                [
                    "status",
                    "--porcelain=v1",
                    "-z",
                    "--untracked-files=normal",
                    "--ignore-submodules=none",
                ],
            )
            .await?;
            if has_real_changes(&path, &status).await {
                return Ok(Some(format!("{} has uncommitted changes", path.display())));
            }
            if !git(
                Some(&path),
                ["rev-list", "--max-count=1", "HEAD", "--not", "--remotes"],
            )
            .await?
            .trim()
            .is_empty()
            {
                return Ok(Some(format!(
                    "{} has commits on no remote branch",
                    path.display()
                )));
            }
        }
    }
    Ok(None)
}

/// Treat a collapsed untracked directory as unsaved work. Its name cannot
/// tell us whether every child is generated, and expanding all untracked
/// directories would make this cleanup unbounded for large dependency trees.
/// Project Git ignore rules still exclude known disposable tool output.
async fn has_real_changes(worktree: &Path, status: &str) -> bool {
    for entry in status.split('\0').filter(|entry| !entry.is_empty()) {
        let Some(path) = entry.strip_prefix("?? ") else {
            return true;
        };
        let relative = Path::new(path);
        if path.ends_with('/')
            || path.contains('\u{fffd}') // Git output is decoded lossily.
            || relative.file_name().and_then(|name| name.to_str()) != Some(".DS_Store")
            || !relative
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)))
            || !is_finder_metadata(&worktree.join(relative)).await
        {
            return true;
        }
    }
    false
}

async fn is_finder_metadata(path: &Path) -> bool {
    use tokio::io::AsyncReadExt;

    if !tokio::fs::symlink_metadata(path)
        .await
        .is_ok_and(|metadata| metadata.is_file())
    {
        return false;
    }
    let Ok(mut file) = tokio::fs::File::open(path).await else {
        return false;
    };
    let mut header = [0_u8; 8];
    file.read_exact(&mut header).await.is_ok() && &header == b"\0\0\0\x01Bud1"
}

async fn remove_task_dir(
    root: &Path,
    dir: &Path,
    removal: &WorkspaceRemoval,
) -> Result<(), WorkspaceError> {
    if !checked_dir(root, dir).await? {
        return Ok(());
    }
    let reviews = dir.join(".reviews");
    if checked_dir(root, &reviews).await? {
        let mut entries = tokio::fs::read_dir(&reviews)
            .await
            .map_err(|error| io_error("reading reviews in", &reviews, &error))?;
        while let Some(entry) = entries
            .next_entry()
            .await
            .map_err(|error| io_error("reading reviews in", &reviews, &error))?
        {
            let round = entry.path();
            if checked_dir(root, &round).await? {
                remove_worktree_set(root, &round, removal).await?;
            }
        }
    }
    remove_worktree_set(root, dir, removal).await
}

async fn remove_worktree_set(
    root: &Path,
    dir: &Path,
    removal: &WorkspaceRemoval,
) -> Result<(), WorkspaceError> {
    for (repo, name) in &removal.repositories {
        if !valid_repository_name(name) {
            return Err(WorkspaceError(format!("Invalid worktree name {name:?}")));
        }
        let tree = dir.join(name);
        if !checked_dir(root, &tree).await? {
            continue;
        }
        let git_dir = root.join("clones").join(repo.to_string()).join(".git");
        if checked_dir(root, &git_dir).await? && tree.join(".git").is_file() {
            if tokio::fs::try_exists(git_dir.join("commondir"))
                .await
                .map_err(|error| {
                    io_error("checking the common git directory in", &git_dir, &error)
                })?
            {
                return Err(WorkspaceError(format!(
                    "Refusing a redirected common git directory in {}",
                    git_dir.display()
                )));
            }
            if checked_dir(root, &git_dir.join("worktrees")).await? {
                let mut entries = tokio::fs::read_dir(git_dir.join("worktrees"))
                    .await
                    .map_err(|error| io_error("reading registrations in", &git_dir, &error))?;
                while let Some(entry) = entries
                    .next_entry()
                    .await
                    .map_err(|error| io_error("reading registrations in", &git_dir, &error))?
                {
                    checked_dir(root, &entry.path()).await?;
                }
            }
            let args: Vec<OsString> = [
                OsStr::new("--git-dir"),
                git_dir.as_os_str(),
                OsStr::new("worktree"),
                OsStr::new("remove"),
                OsStr::new("--force"),
                OsStr::new("--"),
                tree.as_os_str(),
            ]
            .into_iter()
            .map(OsStr::to_owned)
            .collect();
            let mut command = git_command(None, &args);
            command
                .env_remove("GIT_COMMON_DIR")
                .env_remove("GIT_WORK_TREE");
            run(command, "git", &args, GIT_TIMEOUT)
                .await
                .map_err(WorkspaceError)?;
        }
    }
    remove_dir(dir).await
}

/// How long `cp --reflink=always` may take to copy one ignored directory
/// before the review checkout goes without it.
const COPY_TIMEOUT: Duration = Duration::from_secs(2 * 60);

/// Gives a review checkout its own copies of the ignored directories of the
/// task's worktree (installed dependencies and build outputs such as
/// `node_modules` or `dist`), so the Reviewer can rerun the submitter's
/// build and tests without writing into the submitter's worktree or
/// resolving paths outside the checkout (#933).
///
/// Nothing is linked. Each real directory is copied copy-on-write only
/// (`fclonefileat(2)` on macOS, `cp --reflink=always` on Linux), so the copy
/// is quick and costs no disk until either side changes it; there is never a
/// full byte copy. Where the file system can't clone,
/// or the copy runs out of time, the directory is left out and the Reviewer
/// installs or builds it afresh. An ignored entry that is itself a symlink,
/// such as the `target` link Mr. Boxington (`mbx`) manages, is left out
/// too: the tool that owns it makes the review checkout its own on the
/// first build, so the submitter's build cache is never shared. Best
/// effort: a checkout without them is still reviewable.
async fn copy_dependencies(source: &Path, review: &Path) {
    let Ok(ignored) = git(
        Some(source),
        [
            "ls-files",
            "-z",
            "--others",
            "--ignored",
            "--exclude-standard",
            "--directory",
        ],
    )
    .await
    else {
        return;
    };
    for entry in ignored.split('\0').map(|entry| entry.trim_end_matches('/')) {
        if entry.is_empty() {
            continue;
        }
        let (from, to) = (source.join(entry), review.join(entry));
        let is_real_dir = tokio::fs::symlink_metadata(&from)
            .await
            .is_ok_and(|metadata| metadata.is_dir());
        if is_real_dir
            && to.parent().is_some_and(Path::is_dir)
            && tokio::fs::symlink_metadata(&to).await.is_err()
        {
            clone_dir(&from, &to).await;
        }
    }
}

/// Copies `from` to `to` copy-on-write, or leaves `to` absent. The copy is
/// made under a hidden name first, so a failed or timed-out copy leaves no
/// partial directory behind.
async fn clone_dir(from: &Path, to: &Path) {
    let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
        return;
    };
    let mut staged_name = OsString::from(".");
    staged_name.push(name);
    staged_name.push(".threadlane-copy");
    let staged = parent.join(staged_name);
    if remove_dir(&staged).await.is_err() {
        return;
    }
    let copied = if cfg!(target_os = "macos") {
        clone_tree(from, parent, &staged).await
    } else if cfg!(target_os = "linux") {
        // `cp -R` copies symlinks inside the directory as symlinks, and
        // `--reflink=always` fails rather than copying the bytes.
        let args: Vec<OsString> = vec![
            "-R".into(),
            "--reflink=always".into(),
            "--".into(),
            from.as_os_str().to_owned(),
            staged.as_os_str().to_owned(),
        ];
        let mut command = Command::new("cp");
        command.args(&args);
        run(command, "cp", &args, COPY_TIMEOUT).await.is_ok()
    } else {
        false
    };
    let copied = copied && tokio::fs::rename(&staged, to).await.is_ok();
    if !copied {
        let _ = remove_dir(&staged).await;
    }
}

/// Clones the directory tree `from` to `staged` with one `fclonefileat(2)`
/// call. Unlike `cp -c`, which falls back to a full byte copy where the file
/// system can't clone (HFS+, exFAT, or across volumes), the call fails with
/// `ENOTSUP` or `EXDEV` there, so a review checkout never costs a full copy.
/// Symlinks inside the tree are cloned as symlinks.
#[cfg(target_os = "macos")]
async fn clone_tree(from: &Path, parent: &Path, staged: &Path) -> bool {
    use rustix::fs::{CloneFlags, Mode, OFlags, fclonefileat, open};

    let (from, parent) = (from.to_owned(), parent.to_owned());
    let Some(name) = staged.file_name().map(OsStr::to_owned) else {
        return false;
    };
    let clone = tokio::task::spawn_blocking(move || -> rustix::io::Result<()> {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        let source = open(&from, flags, Mode::empty())?;
        let target_dir = open(&parent, flags, Mode::empty())?;
        fclonefileat(&source, &target_dir, name.as_os_str(), CloneFlags::NOFOLLOW)
    });
    // Cloning copies metadata only, so it is not bounded by `COPY_TIMEOUT`;
    // abandoning it midway would race the cleanup of the staged directory.
    matches!(clone.await, Ok(Ok(())))
}

#[cfg(not(target_os = "macos"))]
async fn clone_tree(_from: &Path, _parent: &Path, _staged: &Path) -> bool {
    false
}

/// Refuses a repository whose name or default branch `git` could misread.
fn check(repository: &Repository) -> Result<(), WorkspaceError> {
    if !valid_repository_name(&repository.name) {
        return Err(WorkspaceError(format!(
            "{:?} is not a valid repository name",
            repository.name
        )));
    }
    if !valid_branch_name(&repository.default_branch) {
        return Err(WorkspaceError(format!(
            "{:?} is not a valid branch name",
            repository.default_branch
        )));
    }
    Ok(())
}

/// Runs `git [-C dir] <args>` and returns its standard output if it
/// succeeds.
pub(crate) async fn git<I, S>(dir: Option<&Path>, args: I) -> Result<String, WorkspaceError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let args: Vec<_> = args
        .into_iter()
        .map(|arg| arg.as_ref().to_owned())
        .collect();
    run(git_command(dir, &args), "git", &args, GIT_TIMEOUT)
        .await
        .map_err(WorkspaceError)
}

/// Checks ancestry without Git replacement objects changing the commit graph.
pub(crate) async fn check_fast_forward(
    worktree: &Path,
    head: &str,
    revision: &str,
) -> Result<(), WorkspaceError> {
    if !valid_commit_id(head) || !valid_commit_id(revision) {
        return Err(WorkspaceError(
            "a fast-forward requires two full commit SHAs".into(),
        ));
    }
    git(
        Some(worktree),
        [
            "--no-replace-objects",
            "merge-base",
            "--is-ancestor",
            head,
            revision,
        ],
    )
    .await
    .map_err(|error| {
        WorkspaceError(format!(
            "the task commit must contain the expected PR head: {error}"
        ))
    })?;
    Ok(())
}

/// `git [-C dir] <args>`, kept from prompting. It sets no credentials and
/// reads none: `git` uses this user's logins (invariant 8).
pub(crate) fn git_command(dir: Option<&Path>, args: &[OsString]) -> Command {
    let mut command = Command::new("git");
    if let Some(dir) = dir {
        command.arg("-C").arg(dir);
    }
    // Fail rather than wait for a password nobody will type.
    command.args(args).env("GIT_TERMINAL_PROMPT", "0");
    command
}

/// Runs a prepared command with no input, bounded by `timeout`, and returns
/// its standard output if it succeeds. Shared by `git` and `gh`.
pub(crate) async fn run(
    mut command: Command,
    program: &str,
    args: &[OsString],
    timeout: Duration,
) -> Result<String, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let shown = shown(args);
    let output = tokio::time::timeout(timeout, command.output())
        .await
        .map_err(|_| timed_out(program, args, timeout))?
        .map_err(|error| format!("could not run {program} {shown}: {error}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    Err(format!(
        "{program} {shown} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

/// The most of a command's standard error [`bounded_output`] keeps; the rest
/// is read and dropped so the command never blocks on it.
const MAX_STDERR: u64 = 64 * 1024;

/// What a command run by [`bounded_output`] printed, and how it ended.
#[derive(Debug)]
struct BoundedOutput {
    status: std::process::ExitStatus,
    stdout: Vec<u8>,
    stderr: Vec<u8>,
}

/// Why [`bounded_output`] has no output to give.
#[derive(Debug)]
enum BoundedError {
    /// The command could not be started or read.
    Io(io::Error),
    /// The command ran out of time; it was killed and reaped.
    TimedOut,
    /// The command printed more than the limit; it was killed and reaped.
    TooLarge,
}

/// A spawned task that is stopped when this is dropped, however the future
/// holding it ends.
struct AbortOnDrop<T>(tokio::task::JoinHandle<T>);

impl<T> Drop for AbortOnDrop<T> {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Runs a prepared command with no input like [`Command::output`], but
/// holds at most `limit` bytes of its standard output and [`MAX_STDERR`] of
/// its standard error (#790). A command that prints more than `limit`, or
/// runs past `timeout`, is killed and reaped rather than read to the end.
async fn bounded_output(
    mut command: Command,
    limit: usize,
    timeout: Duration,
) -> Result<BoundedOutput, BoundedError> {
    use tokio::io::AsyncReadExt;
    let deadline = tokio::time::Instant::now() + timeout;
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(BoundedError::Io)?;
    let (Some(stdout), Some(mut stderr)) = (child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill().await;
        return Err(BoundedError::Io(io::Error::other(
            "the output was not piped",
        )));
    };
    // Standard error is drained beside standard output, so a command that
    // fills one pipe while the other is read never stalls.
    let mut errors = AbortOnDrop(tokio::spawn(async move {
        let mut kept = Vec::new();
        (&mut stderr)
            .take(MAX_STDERR)
            .read_to_end(&mut kept)
            .await?;
        tokio::io::copy(&mut stderr, &mut tokio::io::sink()).await?;
        Ok::<_, io::Error>(kept)
    }));
    let cap = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    let mut out = Vec::new();
    let read = tokio::time::timeout_at(deadline, stdout.take(cap).read_to_end(&mut out)).await;
    let stop = match read {
        Err(_) => Some(BoundedError::TimedOut),
        Ok(Err(error)) => Some(BoundedError::Io(error)),
        Ok(Ok(_)) if out.len() > limit => Some(BoundedError::TooLarge),
        Ok(Ok(_)) => None,
    };
    if let Some(error) = stop {
        // `kill` also waits, so no zombie is left behind.
        let _ = child.kill().await;
        return Err(error);
    }
    let Ok(status) = tokio::time::timeout_at(deadline, child.wait()).await else {
        let _ = child.kill().await;
        return Err(BoundedError::TimedOut);
    };
    let status = status.map_err(BoundedError::Io)?;
    let stderr = match tokio::time::timeout_at(deadline, &mut errors.0).await {
        Ok(Ok(Ok(kept))) => kept,
        Ok(Ok(Err(error))) => return Err(BoundedError::Io(error)),
        Ok(Err(error)) => return Err(BoundedError::Io(io::Error::other(error))),
        Err(_) => return Err(BoundedError::TimedOut),
    };
    Ok(BoundedOutput {
        status,
        stdout: out,
        stderr,
    })
}

/// The error [`run`] returns when `program` with `args` runs out of `timeout`.
pub(crate) fn timed_out(program: &str, args: &[OsString], timeout: Duration) -> String {
    format!("{program} {} timed out after {timeout:?}", shown(args))
}

fn shown(args: &[OsString]) -> String {
    args.iter()
        .map(|arg| arg.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

async fn create_dir(dir: &Path) -> Result<(), WorkspaceError> {
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|error| io_error("creating", dir, &error))
}

async fn remove_dir(dir: &Path) -> Result<(), WorkspaceError> {
    match tokio::fs::remove_dir_all(dir).await {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(io_error("removing", dir, &error))
        }
        _ => Ok(()),
    }
}

async fn remove_file(file: &Path) -> Result<(), WorkspaceError> {
    match tokio::fs::remove_file(file).await {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(io_error("removing", file, &error))
        }
        _ => Ok(()),
    }
}

fn io_error(what: &str, path: &Path, error: &io::Error) -> WorkspaceError {
    WorkspaceError(format!("{what} {}: {error}", path.display()))
}

/// Tells the next run what an unfinished run's checkpoint committed and
/// what it left out (#691), naming at most a few files of each.
fn checkpoint_note(repository: &str, committed: &[String], left: &[&str]) -> String {
    fn list<S: AsRef<str>>(files: &[S]) -> String {
        const SHOWN: usize = 10;
        let mut named: Vec<&str> = files.iter().take(SHOWN).map(AsRef::as_ref).collect();
        let more = files.len().saturating_sub(SHOWN);
        let more = format!("and {more} more");
        if files.len() > SHOWN {
            named.push(&more);
        }
        named.join(", ")
    }
    let mut note =
        format!("\nThe last run of this task did not finish. In {repository}, Threadlane ");
    if committed.is_empty() {
        note.push_str("committed nothing");
    } else {
        note.push_str(&format!(
            "committed changes to tracked files: {}",
            list(committed)
        ));
    }
    if left.is_empty() {
        note.push_str(".\n");
    } else {
        note.push_str(&format!(
            ". It left these untracked files uncommitted in the worktree: {}. Keep or delete them.\n",
            list(left)
        ));
    }
    note
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_root_is_made_absolute() {
        let workspaces = GitWorkspaces::new("data/workspaces");
        assert!(workspaces.root.is_absolute(), "{:?}", workspaces.root);
        assert!(workspaces.root.ends_with("data/workspaces"));
    }

    #[tokio::test]
    async fn locking_one_repository_leaves_other_repositories_available() {
        let workspaces = GitWorkspaces::new("data/workspaces");
        let _repo = workspaces.lock_repository(RepositoryId(1)).await;
        let time = Duration::from_millis(100);
        assert!(
            tokio::time::timeout(time, workspaces.lock_repository(RepositoryId(1)))
                .await
                .is_err()
        );
        assert!(
            tokio::time::timeout(time, workspaces.lock_repository(RepositoryId(2)))
                .await
                .is_ok()
        );
    }

    /// #790: endless output is cut off at the limit and the command is
    /// killed, instead of being read to the end.
    #[tokio::test]
    async fn bounded_output_kills_a_command_that_prints_too_much() {
        let error = bounded_output(Command::new("yes"), 1024, Duration::from_secs(30))
            .await
            .expect_err("too large");
        assert!(matches!(error, BoundedError::TooLarge), "{error:?}");

        let mut exact = Command::new("printf");
        exact.arg("12345");
        let output = bounded_output(exact, 5, Duration::from_secs(30))
            .await
            .expect("at the limit");
        assert!(output.status.success());
        assert_eq!(output.stdout, b"12345");
    }

    #[tokio::test]
    async fn bounded_output_keeps_only_the_start_of_standard_error() {
        let mut noisy = Command::new("sh");
        noisy.args(["-c", "head -c 1000000 /dev/zero >&2; printf done; exit 3"]);
        let output = bounded_output(noisy, 1024, Duration::from_secs(30))
            .await
            .expect("output");
        assert_eq!(output.status.code(), Some(3));
        assert_eq!(output.stdout, b"done");
        assert_eq!(output.stderr.len() as u64, MAX_STDERR);
    }

    #[tokio::test]
    async fn bounded_output_kills_a_command_that_runs_too_long() {
        let mut slow = Command::new("sleep");
        slow.arg("30");
        let error = bounded_output(slow, 1024, Duration::from_millis(200))
            .await
            .expect_err("timed out");
        assert!(matches!(error, BoundedError::TimedOut), "{error:?}");
    }

    #[test]
    fn parse_numstat_handles_text_and_binary_files() {
        let parsed = parse_numstat("12\t3\tsrc/main.rs\n-\t-\tassets/logo.png\n0\t5\tREADME.md\n");
        assert_eq!(
            parsed,
            vec![
                DiffFileStat {
                    path: "src/main.rs".into(),
                    insertions: 12,
                    deletions: 3,
                    binary: false,
                },
                DiffFileStat {
                    path: "assets/logo.png".into(),
                    insertions: 0,
                    deletions: 0,
                    binary: true,
                },
                DiffFileStat {
                    path: "README.md".into(),
                    insertions: 0,
                    deletions: 5,
                    binary: false,
                },
            ]
        );
    }

    #[tokio::test]
    async fn only_recognized_finder_metadata_is_disposable_untracked_content() {
        let worktree = tempfile::tempdir().unwrap();
        let worktree = worktree.path();
        assert!(!has_real_changes(worktree, "").await);
        assert!(has_real_changes(worktree, "?? .DS_Store\0").await);
        std::fs::write(worktree.join(".DS_Store"), "my notes").unwrap();
        assert!(has_real_changes(worktree, "?? .DS_Store\0").await);
        std::fs::write(worktree.join(".DS_Store"), b"\0\0\0\x01Bud1").unwrap();
        assert!(!has_real_changes(worktree, "?? .DS_Store\0").await);

        for entry in [
            "?? .DS_Store/\0",
            "?? target\0",
            "?? venv\0",
            "?? target/\0",
            "?? target/notes.md\0",
            "?? web/node_modules/\0",
            " M .DS_Store\0",
            "R  new.rs\0old.rs\0",
        ] {
            assert!(has_real_changes(worktree, entry).await, "{entry:?}");
        }
    }

    #[test]
    fn truncate_patch_clips_by_lines_and_bytes() {
        let raw = "line1\nline2\nline3\nline4\n";
        let (clipped, truncated) = truncate_patch(raw, 2, 1024);
        assert!(truncated);
        assert_eq!(clipped, "line1\nline2");

        let (clipped_bytes, truncated_bytes) = truncate_patch(raw, 10, 12);
        assert!(truncated_bytes);
        assert_eq!(clipped_bytes, "line1\nline2");

        let (full, not_truncated) = truncate_patch(raw, 10, 1024);
        assert!(!not_truncated);
        assert_eq!(full, "line1\nline2\nline3\nline4");
    }
}
