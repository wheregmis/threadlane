//! Disk space for task worktrees (#803): ended tasks' worktrees are kept
//! for their retention, then removed; a disk low on space is reported once
//! per change and removes them without waiting.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use threadlane_core::client::{TaskReply, TaskRequest};
use threadlane_core::model::{NewRepository, OutboxKind, Task};
use threadlane_core::runtime::NoHooks;
use threadlane_core::store::{OrgStore, TaskStore};
use threadlane_hub::{DiskSpace, HubCore, HubSettings};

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
