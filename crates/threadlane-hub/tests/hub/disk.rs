//! Disk space for task worktrees (#803): ended tasks' worktrees are kept
//! for their retention, then removed; a disk low on space is reported once
//! per change and removes them without waiting. Neither ever removes
//! unsaved work (T-0765).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use threadlane_core::client::{TaskReply, TaskRequest};
use threadlane_core::model::{NewRepository, OutboxKind, Task};
use threadlane_core::runtime::NoHooks;
use threadlane_core::store::{OrgStore, TaskStore};
use threadlane_core::workspace::Workspaces;
use threadlane_hub::{DiskSpace, HubCore, HubSettings};
use threadlane_runner::GitWorkspaces;
use threadlane_testkit::git::{bare_repository, git};

use crate::common::TestHub;

const GB: u64 = 1024 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A hub with workspaces under `root` whose disk has `free` bytes free.
async fn hub(settings: HubSettings, root: &Path, free: &Arc<AtomicU64>) -> TestHub {
    wire(TestHub::with(settings, Arc::new(NoHooks)).await, root, free).await
}

/// `hub` with workspaces under `root` whose disk has `free` bytes free.
async fn wire(hub: TestHub, root: &Path, free: &Arc<AtomicU64>) -> TestHub {
    let free = Arc::clone(free);
    let core: HubCore = hub
        .core
        .clone()
        .with_workspaces(root.into())
        .with_disk_space(DiskSpace::new(move |_| Some(free.load(Ordering::Relaxed))));
    TestHub::around(core, hub.clock.clone()).await
}

/// A cancelled task with an (empty) worktree directory.
async fn ended_task(hub: &TestHub, root: &Path, request: &str) -> (Task, PathBuf) {
    let TaskReply::Task { task } = hub
        .api
        .tasks(TaskRequest::Create {
            project: None,
            title: "Check the API".into(),
            goal: "Read its history.".into(),
            agent: "Lead".into(),
            repositories: Vec::new(),
            depends_on: Vec::new(),
            playbooks: Vec::new(),
            team: false,
            client_request_id: request.into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected a task");
    };
    hub.api
        .tasks(TaskRequest::Cancel { task: task.id })
        .await
        .unwrap();
    let work = root.join("worktrees").join(task.id.to_string());
    std::fs::create_dir_all(&work).unwrap();
    (task, work)
}

/// A cancelled task of a repository, with its worktree directory.
async fn ended_task_with_repository(hub: &TestHub, root: &Path) -> (Task, PathBuf) {
    hub.dreaming_off(None).await;
    let general = hub.general().await;
    hub.db
        .create_repository(&NewRepository {
            project_id: general.id,
            name: "app".to_owned(),
            remote_url: "/remotes/app.git".to_owned(),
            default_branch: "main".to_owned(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let TaskReply::Task { task } = hub
        .api
        .tasks(TaskRequest::Create {
            project: None,
            title: "Fix the page".into(),
            goal: "The page loads.".into(),
            agent: "Lead".into(),
            repositories: vec!["app".into()],
            depends_on: Vec::new(),
            playbooks: Vec::new(),
            team: false,
            client_request_id: "with-repo".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected a task");
    };
    hub.api
        .tasks(TaskRequest::Cancel { task: task.id })
        .await
        .unwrap();
    let work = root.join("worktrees").join(task.id.to_string());
    std::fs::create_dir_all(work.join("app")).unwrap();
    (task, work)
}

/// The texts of the disk notices sent so far.
async fn disk_notices(hub: &TestHub) -> Vec<String> {
    while hub.core.dispatch_once().await.unwrap() > 0 {}
    hub.feed()
        .await
        .into_iter()
        .filter(|item| item.message.kind == OutboxKind::SystemNotice)
        .filter(|item| {
            item.message
                .tool_call_id
                .as_deref()
                .is_some_and(|key| key.starts_with("system:disk:"))
        })
        .map(|item| item.message.body["text"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn an_ended_tasks_worktrees_are_kept_for_their_retention_then_removed() {
    let dir = tempfile::tempdir().unwrap();
    let free = Arc::new(AtomicU64::new(100 * GB));
    let settings = HubSettings {
        worktree_retention: 2 * DAY,
        ..HubSettings::default()
    };
    let hub = hub(settings, dir.path(), &free).await;
    let (_, work) = ended_task(&hub, dir.path(), "retained").await;

    hub.core.sweep_once().await.unwrap();
    assert!(work.is_dir(), "kept within the retention");
    hub.clock.advance(DAY);
    hub.core.sweep_once().await.unwrap();
    assert!(work.is_dir(), "still within the retention");
    hub.clock.advance(DAY + Duration::from_secs(1));
    hub.core.sweep_once().await.unwrap();
    assert!(!work.exists(), "removed once the retention is over");
    assert!(
        disk_notices(&hub).await.is_empty(),
        "the disk was never low"
    );
}

#[tokio::test]
async fn without_a_retention_an_ended_tasks_worktrees_go_at_the_next_sweep() {
    let dir = tempfile::tempdir().unwrap();
    let free = Arc::new(AtomicU64::new(100 * GB));
    let hub = hub(HubSettings::default(), dir.path(), &free).await;
    let (_, work) = ended_task(&hub, dir.path(), "unretained").await;
    hub.core.sweep_once().await.unwrap();
    assert!(!work.exists());
}

#[tokio::test]
async fn a_low_disk_is_reported_once_per_change_and_skips_the_retention() {
    let dir = tempfile::tempdir().unwrap();
    let free = Arc::new(AtomicU64::new(100 * GB));
    let settings = HubSettings {
        worktree_retention: 30 * DAY,
        low_disk_space: Some(5 * GB),
        ..HubSettings::default()
    };
    let hub = hub(settings, dir.path(), &free).await;
    let (_, work) = ended_task(&hub, dir.path(), "low-disk").await;
    hub.core.sweep_once().await.unwrap();
    assert!(
        work.is_dir(),
        "kept for the retention while space is plentiful"
    );

    free.store(GB, Ordering::Relaxed);
    hub.core.sweep_once().await.unwrap();
    assert!(!work.exists(), "a low disk does not wait out the retention");
    hub.core.sweep_once().await.unwrap();
    let notices = disk_notices(&hub).await;
    assert_eq!(
        notices.len(),
        1,
        "one notice however many sweeps: {notices:?}"
    );
    assert!(notices[0].contains("only 1.0 GB free"), "{}", notices[0]);
    assert!(notices[0].contains("5.0 GB"), "{}", notices[0]);

    // Just over the threshold is not enough to count as recovered.
    free.store(5 * GB + GB / 2, Ordering::Relaxed);
    hub.core.sweep_once().await.unwrap();
    assert_eq!(disk_notices(&hub).await.len(), 1);

    free.store(20 * GB, Ordering::Relaxed);
    hub.core.sweep_once().await.unwrap();
    let notices = disk_notices(&hub).await;
    assert_eq!(notices.len(), 2, "{notices:?}");
    assert!(notices[1].contains("20.0 GB free again"), "{}", notices[1]);
}

#[tokio::test]
async fn no_threshold_never_checks_the_disk() {
    let dir = tempfile::tempdir().unwrap();
    let free = Arc::new(AtomicU64::new(0));
    let settings = HubSettings {
        worktree_retention: 30 * DAY,
        low_disk_space: None,
        ..HubSettings::default()
    };
    let hub = hub(settings, dir.path(), &free).await;
    let (_, work) = ended_task(&hub, dir.path(), "unchecked").await;
    hub.core.sweep_once().await.unwrap();
    assert!(
        work.is_dir(),
        "the retention holds when the disk is not checked"
    );
    assert!(disk_notices(&hub).await.is_empty());
}

#[tokio::test]
async fn a_restarted_hub_keeps_a_low_disk_low_until_it_clears_the_margin() {
    let dir = tempfile::tempdir().unwrap();
    let free = Arc::new(AtomicU64::new(GB));
    let settings = HubSettings {
        worktree_retention: 30 * DAY,
        low_disk_space: Some(5 * GB),
        ..HubSettings::default()
    };
    let hub = hub(settings, dir.path(), &free).await;
    hub.core.sweep_once().await.unwrap();
    assert_eq!(disk_notices(&hub).await.len(), 1);

    // Back over the threshold but within the margin when the hub restarts.
    free.store(5 * GB + GB / 2, Ordering::Relaxed);
    let hub = wire(hub.restart(Arc::new(NoHooks)).await, dir.path(), &free).await;
    let (_, work) = ended_task(&hub, dir.path(), "after-restart").await;
    hub.core.sweep_once().await.unwrap();
    assert_eq!(
        disk_notices(&hub).await.len(),
        1,
        "no recovery notice within the margin"
    );
    assert!(!work.exists(), "still low, so the retention is skipped");
}

#[tokio::test]
async fn pruning_an_ended_task_waits_out_its_worktrees_retention() {
    let dir = tempfile::tempdir().unwrap();
    let free = Arc::new(AtomicU64::new(100 * GB));
    let settings = HubSettings {
        worktree_retention: 30 * DAY,
        max_terminal_tasks_per_project: Some(0),
        ..HubSettings::default()
    };
    let hub = hub(settings, dir.path(), &free).await;
    let (task, work) = ended_task_with_repository(&hub, dir.path()).await;

    hub.core.sweep_once().await.unwrap();
    assert!(
        hub.db.task(task.id).await.unwrap().is_some(),
        "over the cap but within the retention"
    );
    assert!(work.is_dir(), "pruning kept the retained worktrees");

    hub.clock.advance(31 * DAY);
    hub.core.sweep_once().await.unwrap();
    assert!(
        hub.db.task(task.id).await.unwrap().is_none(),
        "pruned once the retention is over"
    );
}

#[tokio::test]
async fn a_restart_with_the_disk_check_off_forgets_a_low_disk() {
    let dir = tempfile::tempdir().unwrap();
    let free = Arc::new(AtomicU64::new(GB));
    let settings = HubSettings {
        worktree_retention: 30 * DAY,
        low_disk_space: Some(5 * GB),
        max_terminal_tasks_per_project: Some(0),
        ..HubSettings::default()
    };
    let hub = hub(settings.clone(), dir.path(), &free).await;
    hub.core.sweep_once().await.unwrap();
    assert_eq!(disk_notices(&hub).await.len(), 1);

    let off = HubSettings {
        low_disk_space: None,
        ..settings
    };
    let core = HubCore::new(
        hub.db.clone(),
        Arc::new(hub.clock.clone()),
        Arc::new(NoHooks),
        off,
    )
    .await
    .unwrap();
    let hub = wire(
        TestHub::around(core, hub.clock.clone()).await,
        dir.path(),
        &free,
    )
    .await;
    let (task, work) = ended_task_with_repository(&hub, dir.path()).await;
    hub.core.sweep_once().await.unwrap();
    assert!(
        hub.db.task(task.id).await.unwrap().is_some(),
        "pruning keeps the retention: the disk is not checked"
    );
    assert!(work.is_dir());
}

/// A cancelled task of a real repository with a real worktree on its
/// branch, set up as a run would (T-0765).
async fn ended_task_with_worktree(
    hub: &TestHub,
    root: &Path,
    remotes: &Path,
    request: &str,
) -> (Task, PathBuf) {
    hub.dreaming_off(None).await;
    let general = hub.general().await;
    let repository = match hub
        .db
        .repositories(general.id)
        .await
        .unwrap()
        .into_iter()
        .find(|repository| repository.name == "app")
    {
        Some(repository) => repository,
        None => hub
            .db
            .create_repository(&NewRepository {
                project_id: general.id,
                name: "app".to_owned(),
                remote_url: bare_repository(remotes, "app").display().to_string(),
                default_branch: "main".to_owned(),
                protected_branches: Vec::new(),
            })
            .await
            .unwrap(),
    };
    let TaskReply::Task { task } = hub
        .api
        .tasks(TaskRequest::Create {
            project: None,
            title: "Fix the page".into(),
            goal: "The page loads.".into(),
            agent: "Lead".into(),
            repositories: vec!["app".into()],
            depends_on: Vec::new(),
            playbooks: Vec::new(),
            team: false,
            client_request_id: request.into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected a task");
    };
    let path = GitWorkspaces::new(root.to_path_buf())
        .prepare(task.id, std::slice::from_ref(&repository))
        .await
        .unwrap()
        .remove(0);
    hub.api
        .tasks(TaskRequest::Cancel { task: task.id })
        .await
        .unwrap();
    (task, path)
}

/// Commits everything in the worktree `path` and pushes its branch.
fn push(path: &Path) {
    git(path, &["add", "--all"]);
    git(
        path,
        &[
            "commit",
            "--quiet",
            "--no-verify",
            "--allow-empty",
            "-m",
            "Save",
        ],
    );
    git(path, &["push", "--quiet", "origin", "HEAD"]);
}

/// The texts of the kept-worktree notices sent so far.
async fn kept_notices(hub: &TestHub) -> Vec<String> {
    while hub.core.dispatch_once().await.unwrap() > 0 {}
    hub.feed()
        .await
        .into_iter()
        .filter(|item| item.message.kind == OutboxKind::SystemNotice)
        .filter(|item| {
            item.message
                .tool_call_id
                .as_deref()
                .is_some_and(|key| key.starts_with("system:worktree-kept:"))
        })
        .map(|item| item.message.body["text"].as_str().unwrap().to_owned())
        .collect()
}

/// T-0765: pruning an ended task never deletes unsaved work in its
/// worktrees: a clean, pushed one goes with the task; dirty, untracked
/// and unpushed ones stay, each with one notice naming the task and why.
#[tokio::test]
async fn pruning_a_task_keeps_worktrees_with_unsaved_work_and_says_so_once() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("workspaces");
    let remotes = dir.path().join("remotes");
    let free = Arc::new(AtomicU64::new(100 * GB));
    let settings = HubSettings {
        // Only the pruning path removes worktrees here.
        worktree_cleanup: None,
        max_terminal_tasks_per_project: Some(0),
        ..HubSettings::default()
    };
    let hub = hub(settings, &root, &free).await;

    let (clean, clean_path) = ended_task_with_worktree(&hub, &root, &remotes, "clean").await;
    push(&clean_path);
    let (dirty, dirty_path) = ended_task_with_worktree(&hub, &root, &remotes, "dirty").await;
    push(&dirty_path);
    std::fs::write(dirty_path.join("README.md"), "edited, not committed").unwrap();
    let (untracked, untracked_path) =
        ended_task_with_worktree(&hub, &root, &remotes, "untracked").await;
    push(&untracked_path);
    std::fs::write(untracked_path.join("notes.txt"), "never added").unwrap();
    let (unpushed, unpushed_path) =
        ended_task_with_worktree(&hub, &root, &remotes, "unpushed").await;
    std::fs::write(unpushed_path.join("fix.txt"), "committed only").unwrap();
    git(&unpushed_path, &["add", "--all"]);
    git(
        &unpushed_path,
        &["commit", "--quiet", "--no-verify", "-m", "Fix"],
    );

    hub.core.sweep_once().await.unwrap();
    for task in [&clean, &dirty, &untracked, &unpushed] {
        assert!(
            hub.db.task(task.id).await.unwrap().is_none(),
            "{} pruned",
            task.id
        );
    }
    assert!(!clean_path.exists(), "nothing to lose, so it goes");
    assert_eq!(
        std::fs::read_to_string(dirty_path.join("README.md")).unwrap(),
        "edited, not committed"
    );
    assert!(untracked_path.join("notes.txt").is_file());
    assert!(unpushed_path.join("fix.txt").is_file());

    hub.core.sweep_once().await.unwrap();
    hub.clock.advance(DAY);
    hub.core.sweep_once().await.unwrap();
    let notices = kept_notices(&hub).await;
    assert_eq!(notices.len(), 3, "one per kept task: {notices:?}");
    for (task, reason) in [
        (&dirty, "uncommitted changes"),
        (&untracked, "uncommitted changes"),
        (&unpushed, "commits on no remote branch"),
    ] {
        let id = task.id.to_string();
        let notice = notices
            .iter()
            .find(|notice| notice.contains(&id))
            .unwrap_or_else(|| panic!("no notice for {id}: {notices:?}"));
        assert!(notice.contains(reason), "{notice}");
        assert!(notice.contains("was pruned"), "{notice}");
    }
    assert!(
        !notices
            .iter()
            .any(|notice| notice.contains(&clean.id.to_string())),
        "{notices:?}"
    );
}

/// T-0765: the cleanup of ended tasks' worktrees keeps one with unsaved
/// work, tells the owner once however often it checks again, and removes
/// it once the work is saved.
#[tokio::test]
async fn an_ended_tasks_unsaved_worktree_is_kept_with_one_notice_until_saved() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("workspaces");
    let remotes = dir.path().join("remotes");
    let free = Arc::new(AtomicU64::new(100 * GB));
    let settings = HubSettings {
        worktree_cleanup: Some(DAY),
        ..HubSettings::default()
    };
    let hub = hub(settings, &root, &free).await;
    let (task, path) = ended_task_with_worktree(&hub, &root, &remotes, "kept").await;
    std::fs::write(path.join("work.txt"), "half done").unwrap();

    for _ in 0..3 {
        hub.core.sweep_once().await.unwrap();
        assert!(path.join("work.txt").is_file());
        hub.clock.advance(DAY + Duration::from_secs(1));
    }
    let notices = kept_notices(&hub).await;
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains(&task.id.to_string()), "{}", notices[0]);
    assert!(notices[0].contains("uncommitted changes"), "{}", notices[0]);

    push(&path);
    hub.core.sweep_once().await.unwrap();
    assert!(!path.exists(), "removed once nothing would be lost");
    assert_eq!(kept_notices(&hub).await.len(), 1);
}
