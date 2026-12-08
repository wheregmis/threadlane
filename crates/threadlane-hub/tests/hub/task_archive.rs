//! Finished tasks are archived after the space's setting: they leave the
//! board and lists but stay readable, and nothing is deleted.

use std::time::Duration;

use threadlane_core::client::{
    ApiError, OrgReply, OrgRequest, OverviewReply, OverviewRequest, TaskReply, TaskRequest,
};
use threadlane_core::model::{Task, TaskStatus};
use threadlane_core::store::TaskStore;

use crate::common::TestHub;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

async fn create(hub: &TestHub, key: &str) -> Task {
    let TaskReply::Task { task } = hub
        .api
        .tasks(TaskRequest::Create {
            project: None,
            title: format!("Task {key}"),
            goal: "Finish it.".into(),
            agent: "Lead".into(),
            team: false,
            repositories: Vec::new(),
            depends_on: Vec::new(),
            playbooks: Vec::new(),
            client_request_id: key.into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected a task");
    };
    task
}

async fn finished(hub: &TestHub, key: &str) -> Task {
    let task = create(hub, key).await;
    let TaskReply::Task { task } = hub
        .api
        .tasks(TaskRequest::Cancel { task: task.id })
        .await
        .unwrap()
    else {
        panic!("expected a task");
    };
    assert_eq!(task.status, TaskStatus::Cancelled);
    task
}

async fn set_archived(hub: &TestHub, task: &Task, archived: bool) -> Result<Task, ApiError> {
    match hub
        .api
        .tasks(TaskRequest::SetArchived {
            task: task.id,
            archived,
        })
        .await?
    {
        TaskReply::Task { task } => Ok(task),
        other => panic!("expected a task, got {other:?}"),
    }
}

async fn set_days(hub: &TestHub, days: u32) -> Result<u32, ApiError> {
    match hub.api.org(OrgRequest::SetTaskArchiving { days }).await? {
        OrgReply::TaskArchiving { days } => Ok(days),
        other => panic!("expected the archiving setting, got {other:?}"),
    }
}

async fn days(hub: &TestHub) -> u32 {
    match hub.api.org(OrgRequest::TaskArchiving).await.unwrap() {
        OrgReply::TaskArchiving { days } => days,
        other => panic!("expected the archiving setting, got {other:?}"),
    }
}

async fn current(hub: &TestHub, task: &Task) -> Task {
    hub.db.task(task.id).await.unwrap().unwrap()
}

#[tokio::test]
async fn finished_tasks_are_archived_after_the_default_days_and_stay_readable() {
    let hub = TestHub::start().await;
    assert_eq!(
        days(&hub).await,
        threadlane_store::DEFAULT_ARCHIVE_FINISHED_DAYS
    );
    let done = finished(&hub, "done").await;
    let open = create(&hub, "open").await;

    hub.clock.advance(DAY * 29);
    hub.core.sweep_once().await.unwrap();
    assert!(!current(&hub, &done).await.is_archived(), "too early");

    // The sweep archives hourly; the next pass after 30 days catches it.
    hub.clock.advance(DAY + Duration::from_secs(60 * 60));
    hub.core.sweep_once().await.unwrap();
    let archived = current(&hub, &done).await;
    assert!(archived.is_archived());
    assert_eq!(archived.status, TaskStatus::Cancelled, "only marked");
    assert!(!current(&hub, &open).await.is_archived(), "not finished");

    // Still listed for clients to search, and still opens in full.
    let OverviewReply::Tasks { tasks } = hub
        .api
        .overview(OverviewRequest::Tasks { project: None })
        .await
        .unwrap()
    else {
        panic!("expected tasks");
    };
    let listed = tasks.iter().find(|s| s.task.id == done.id).unwrap();
    assert!(listed.task.is_archived());
    assert!(
        hub.api
            .overview(OverviewRequest::Task { task: done.id })
            .await
            .is_ok()
    );
}

#[tokio::test]
async fn unarchiving_restarts_the_clock_and_archiving_by_hand_needs_a_finished_task() {
    let hub = TestHub::start().await;
    let open = create(&hub, "open").await;
    let refused = set_archived(&hub, &open, true).await;
    assert!(matches!(refused, Err(ApiError::Invalid(why)) if why.contains("archived")));

    let done = finished(&hub, "done").await;
    let archived = set_archived(&hub, &done, true).await.unwrap();
    assert!(archived.is_archived());
    // Archiving again changes nothing.
    let again = set_archived(&hub, &done, true).await.unwrap();
    assert_eq!(again.archived_at, archived.archived_at);

    hub.clock.advance(DAY * 40);
    let restored = set_archived(&hub, &done, false).await.unwrap();
    assert!(!restored.is_archived());
    // Long past the setting since it finished, but just unarchived.
    hub.clock.advance(Duration::from_secs(2 * 60 * 60));
    hub.core.sweep_once().await.unwrap();
    assert!(!current(&hub, &done).await.is_archived());

    hub.clock.advance(DAY * 30);
    hub.core.sweep_once().await.unwrap();
    assert!(current(&hub, &done).await.is_archived());
}

#[tokio::test]
async fn the_setting_turns_off_applies_at_once_and_is_bounded() {
    let hub = TestHub::start().await;
    let done = finished(&hub, "done").await;

    assert_eq!(set_days(&hub, 0).await.unwrap(), 0);
    assert_eq!(days(&hub).await, 0);
    hub.clock.advance(DAY * 60);
    hub.core.sweep_once().await.unwrap();
    assert!(
        !current(&hub, &done).await.is_archived(),
        "off archives nothing"
    );

    // Turning it on archives what is already old enough, without waiting.
    assert_eq!(set_days(&hub, 7).await.unwrap(), 7);
    assert!(current(&hub, &done).await.is_archived());

    let too_long = set_days(&hub, threadlane_store::MAX_ARCHIVE_FINISHED_DAYS + 1).await;
    assert!(matches!(too_long, Err(ApiError::Invalid(_))));
    assert_eq!(days(&hub).await, 7);
}
