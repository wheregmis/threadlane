//! Disk space for task worktrees (#803): ended tasks' worktrees are kept
//! for their retention, then removed; a disk low on space is reported once
//! per change and removes them without waiting.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use threadlane_core::client::{TaskReply, TaskRequest};
use threadlane_core::model::{OutboxKind, Task};
use threadlane_core::runtime::NoHooks;
use threadlane_hub::{DiskSpace, HubCore, HubSettings};

use crate::common::TestHub;

const GB: u64 = 1024 * 1024 * 1024;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A hub with workspaces under `root` whose disk has `free` bytes free.
async fn hub(settings: HubSettings, root: &Path, free: &Arc<AtomicU64>) -> TestHub {
    let hub = TestHub::with(settings, Arc::new(NoHooks)).await;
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
