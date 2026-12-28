//! The lead's task housekeeping (#914): stopping, archiving, deleting and
//! cleaning up tasks in batches, each reporting what it changed and what it
//! skipped. Deleting and cleaning up always ask you first, with what a
//! deletion leaves behind; a task with an active run is never taken.

use std::time::Duration;

use serde_json::{Value as Json, json};
use threadlane_core::client::{DecisionRequest, TaskReply, TaskRequest};
use threadlane_core::ids::DecisionId;
use threadlane_core::link::{Begin, PUBLISH_REVISION, Perform, RunAssignment};
use threadlane_core::model::{
    LaneKind, Lease, Mode, NewAgent, NewBinding, NewRepository, RunOutcome, Task, TaskStatus,
};
use threadlane_core::store::{DecisionStore, InboxStore, OrgStore, TaskStore};
use threadlane_core::time::Clock;
use threadlane_core::tools::ToolError;
use threadlane_hub::{
    ARCHIVE_TASKS, CLEANUP_TASKS, DELETE_TASKS, FINISH_TASK, MEMORY_CREATE, OPEN_PULL_REQUEST,
    STOP_TASK, UPDATE_TASK,
};

use crate::common::{TestHub, begin};

const ENGINEER: &str = "Engineer";
const MINUTE: Duration = Duration::from_secs(60);

/// A hub with an engineer and the repository `app` in General.
async fn hub() -> TestHub {
    let hub = TestHub::start().await;
    hub.hello().await;
    let general = hub.general().await;
    let agent = hub
        .db
        .create_agent(&NewAgent::named(ENGINEER, "engineer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: general.id,
            agent_id: agent.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 4,
        })
        .await
        .unwrap();
    hub.db
        .create_repository(&NewRepository {
            project_id: general.id,
            name: "app".to_owned(),
            remote_url: "https://github.com/acme/app.git".to_owned(),
            default_branch: "main".to_owned(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    // The lead hears of each task that ends; it runs only once you write
    // to it, so the tasks' runs are the ones granted until then.
    hub.db
        .stop_lane(general.lead_lane_id, "hold-lead".into(), hub.clock.now())
        .await
        .unwrap();
    hub
}

/// A task you create for the engineer.
async fn create(hub: &TestHub, key: &str, repositories: &[&str], depends_on: &[&Task]) -> Task {
    let TaskReply::Task { task } = hub
        .api
        .tasks(TaskRequest::Create {
            project: None,
            title: format!("Task {key}"),
            goal: "Finish it.".into(),
            agent: ENGINEER.into(),
            team: false,
            repositories: repositories.iter().map(|name| (*name).to_owned()).collect(),
            depends_on: depends_on.iter().map(|task| task.id).collect(),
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

async fn cancel(hub: &TestHub, task: &Task) -> Task {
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

/// Stops `task`'s lane, so no run starts on it while a test needs another.
async fn hold(hub: &TestHub, task: &Task) {
    hub.db
        .stop_lane(task.lane_id, format!("hold-{}", task.id), hub.clock.now())
        .await
        .unwrap();
}

async fn current(hub: &TestHub, task: &Task) -> Option<Task> {
    hub.db.task(task.id).await.unwrap()
}

/// A lead run on a message from you.
async fn lead(hub: &TestHub, key: &str) -> (Lease, RunAssignment) {
    hub.send(key, "Tidy up the board").await;
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    (lease, run)
}

async fn call(
    hub: &TestHub,
    lease: &Lease,
    run: &RunAssignment,
    call_id: &str,
    tool: &str,
    arguments: Json,
) -> Result<Json, ToolError> {
    hub.link
        .call_tool(lease, run.run_id, Some(call_id), tool, &arguments)
        .await
}

async fn end(hub: &TestHub, lease: &Lease, run: &RunAssignment) -> RunOutcome {
    let outcome = hub.link.complete(lease, run.run_id, None).await.unwrap();
    assert_eq!(hub.link.begin_run(lease).await.unwrap(), Begin::Idle);
    hub.link.release(lease).await.unwrap();
    outcome
}

/// The task ids of a batch result's `changed` or `skipped` list.
fn ids(result: &Json, list: &str) -> Vec<String> {
    result[list]
        .as_array()
        .unwrap_or_else(|| panic!("no {list} in {result}"))
        .iter()
        .map(|entry| entry["task_id"].as_str().unwrap().to_owned())
        .collect()
}

fn reason(result: &Json, task: &Task) -> String {
    result["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["task_id"] == task.id.to_string())
        .and_then(|entry| entry["reason"].as_str())
        .unwrap_or_else(|| panic!("{} not skipped in {result}", task.id))
        .to_owned()
}

/// You approve `decision`; the lead's next run performs it in the hub.
/// Returns the recorded outcome.
async fn approve_and_perform(hub: &TestHub, decision: DecisionId) -> Json {
    hub.api
        .decisions(DecisionRequest::Answer {
            decision,
            option: "approve".into(),
            note: None,
        })
        .await
        .unwrap();
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    assert_eq!(run.perform, [decision]);
    let performed = hub
        .link
        .begin_perform(&lease, run.run_id, decision)
        .await
        .unwrap();
    let Perform::Recorded { outcome } = performed else {
        panic!("the hub performs it itself: {performed:?}");
    };
    // Performing again after an interruption repeats nothing.
    assert_eq!(
        hub.link
            .begin_perform(&lease, run.run_id, decision)
            .await
            .unwrap(),
        Perform::Recorded {
            outcome: outcome.clone()
        }
    );
    end(hub, &lease, &run).await;
    outcome
}

#[tokio::test]
async fn the_lead_stops_a_running_task_without_cancelling_it_and_resumes_it() {
    let hub = hub().await;
    let running = create(&hub, "running", &[], &[]).await;
    let (_task_lease, task_run) = begin(&*hub.link).await;
    assert_eq!(task_run.lane_kind, LaneKind::Task);
    let done = cancel(&hub, &create(&hub, "ended", &[], &[]).await).await;
    // Stopped by you, which the lead does not lift.
    let yours = create(&hub, "yours", &[], &[]).await;
    hold(&hub, &yours).await;

    let (lease, run) = lead(&hub, "m-1").await;
    let stopped = call(
        &hub,
        &lease,
        &run,
        "stop-1",
        STOP_TASK,
        json!({ "task_ids": [running.id.to_string(), done.id.to_string(), "T-0099"] }),
    )
    .await
    .unwrap();
    assert_eq!(ids(&stopped, "changed"), [running.id.to_string()]);
    assert_eq!(stopped["changed"][0]["interrupted_run"], json!(true));
    assert_eq!(
        ids(&stopped, "skipped"),
        [done.id.to_string(), "T-0099".to_owned()]
    );
    assert!(reason(&stopped, &done).contains("cancelled"));
    assert!(hub.db.lane_stopped(running.lane_id).await.unwrap());
    let still = current(&hub, &running).await.unwrap();
    assert_ne!(
        still.status,
        TaskStatus::Cancelled,
        "stopped, not cancelled"
    );
    assert!(
        stopped["summary"]
            .as_str()
            .unwrap()
            .starts_with("1 task was stopped"),
        "{stopped}"
    );

    let again = call(
        &hub,
        &lease,
        &run,
        "stop-2",
        STOP_TASK,
        json!({ "task_ids": [running.id.to_string()] }),
    )
    .await
    .unwrap();
    assert!(ids(&again, "changed").is_empty());
    assert!(reason(&again, &running).contains("already stopped"));

    let resumed = call(
        &hub,
        &lease,
        &run,
        "resume-1",
        STOP_TASK,
        json!({ "task_ids": [running.id.to_string(), done.id.to_string(), yours.id.to_string()], "resume": true }),
    )
    .await
    .unwrap();
    assert_eq!(ids(&resumed, "changed"), [running.id.to_string()]);
    assert!(reason(&resumed, &done).contains("not stopped"));
    assert!(
        reason(&resumed, &yours).contains("user stopped it"),
        "{resumed}"
    );
    assert!(!hub.db.lane_stopped(running.lane_id).await.unwrap());
    assert!(
        hub.db.lane_stopped(yours.lane_id).await.unwrap(),
        "still yours"
    );
}

#[tokio::test]
async fn archiving_is_a_reversible_batch_that_skips_unfinished_and_running_tasks() {
    let hub = hub().await;
    // Cancelled while its run is still active: ended, but not idle.
    let busy = create(&hub, "busy", &[], &[]).await;
    let (_task_lease, task_run) = begin(&*hub.link).await;
    assert_eq!(task_run.lane_kind, LaneKind::Task);
    let busy = cancel(&hub, &busy).await;
    let first = cancel(&hub, &create(&hub, "first", &[], &[]).await).await;
    let second = cancel(&hub, &create(&hub, "second", &[], &[]).await).await;
    let open = create(&hub, "open", &[], &[]).await;
    hold(&hub, &open).await;

    let (lease, run) = lead(&hub, "m-1").await;
    let all = |list: &[&Task]| json!(list.iter().map(|t| t.id.to_string()).collect::<Vec<_>>());
    let archived = call(
        &hub,
        &lease,
        &run,
        "archive-1",
        ARCHIVE_TASKS,
        json!({ "task_ids": all(&[&first, &second, &open, &busy]) }),
    )
    .await
    .unwrap();
    assert_eq!(
        ids(&archived, "changed"),
        [first.id.to_string(), second.id.to_string()]
    );
    assert!(reason(&archived, &open).contains("not ended"));
    assert!(reason(&archived, &busy).contains("active"));
    assert!(current(&hub, &first).await.unwrap().is_archived());
    assert!(!current(&hub, &busy).await.unwrap().is_archived());
    assert!(!current(&hub, &open).await.unwrap().is_archived());

    let restored = call(
        &hub,
        &lease,
        &run,
        "archive-2",
        ARCHIVE_TASKS,
        json!({ "task_ids": all(&[&first, &open]), "archived": false }),
    )
    .await
    .unwrap();
    assert_eq!(ids(&restored, "changed"), [first.id.to_string()]);
    assert!(reason(&restored, &open).contains("not archived"));
    assert!(!current(&hub, &first).await.unwrap().is_archived());
    assert!(current(&hub, &second).await.unwrap().is_archived());
}

#[tokio::test]
async fn cleanup_asks_first_and_never_takes_a_task_with_an_active_run() {
    let hub = hub().await;
    let busy = create(&hub, "busy", &[], &[]).await;
    let (_task_lease, task_run) = begin(&*hub.link).await;
    assert_eq!(task_run.lane_kind, LaneKind::Task);
    let busy = cancel(&hub, &busy).await;
    let old = cancel(&hub, &create(&hub, "old", &[], &[]).await).await;
    // Created long ago but cancelled, before it ever ran, only now.
    let stale = create(&hub, "stale", &[], &[]).await;
    hold(&hub, &stale).await;
    hub.clock.advance(Duration::from_secs(10 * 24 * 60 * 60));
    let stale = cancel(&hub, &stale).await;
    let recent = cancel(&hub, &create(&hub, "recent", &[], &[]).await).await;
    hub.clock.advance(MINUTE);

    let (lease, run) = lead(&hub, "m-1").await;
    // Nothing that old: refused before you are asked.
    let none = call(
        &hub,
        &lease,
        &run,
        "cleanup-0",
        CLEANUP_TASKS,
        json!({ "action": "delete", "older_than_days": 30 }),
    )
    .await;
    assert!(
        matches!(none, Err(ToolError::InvalidArguments(_))),
        "{none:?}"
    );
    // Deleting only a running task is refused too.
    let refused = call(
        &hub,
        &lease,
        &run,
        "delete-0",
        DELETE_TASKS,
        json!({ "task_ids": [busy.id.to_string()] }),
    )
    .await;
    assert!(
        matches!(&refused, Err(ToolError::InvalidArguments(why)) if why.contains("active")),
        "{refused:?}"
    );

    let asked = call(
        &hub,
        &lease,
        &run,
        "cleanup-1",
        CLEANUP_TASKS,
        json!({ "action": "delete", "statuses": ["cancelled"], "older_than_days": 7 }),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    assert_eq!(end(&hub, &lease, &run).await, RunOutcome::Deferred);
    let pending = hub
        .db
        .pending_decisions(run_lane(&hub).await)
        .await
        .unwrap();
    let decision = pending
        .iter()
        .find(|decision| decision.tool == CLEANUP_TASKS)
        .expect("a cleanup decision");
    assert_eq!(decision.question, "Delete 1 ended task for good?");
    assert!(
        decision.context.contains(&old.id.to_string()),
        "{}",
        decision.context
    );
    for recent in [&recent, &stale] {
        assert!(
            !decision.context.contains(&recent.id.to_string()),
            "{} ended too recently",
            recent.id
        );
    }
    assert!(!decision.context.contains(&busy.id.to_string()), "running");
    assert!(!decision.offers_standing_rule, "never a standing rule");

    // A task that ends after you were asked is not taken either.
    let late = cancel(&hub, &create(&hub, "late", &[], &[]).await).await;
    hub.clock.advance(MINUTE);
    let outcome = approve_and_perform(&hub, decision.id).await;
    assert_eq!(outcome["performed"], json!(true), "{outcome}");
    assert_eq!(ids(&outcome["result"], "changed"), [old.id.to_string()]);
    assert!(current(&hub, &old).await.is_none(), "deleted");
    for kept in [&busy, &recent, &stale, &late] {
        assert!(current(&hub, kept).await.is_some(), "{} kept", kept.id);
    }
}

#[tokio::test]
async fn cleanup_can_archive_by_status() {
    let hub = hub().await;
    let done = finished(&hub, "done").await;
    let cancelled = cancel(&hub, &create(&hub, "cancelled", &[], &[]).await).await;
    hub.clock.advance(MINUTE);

    let (lease, run) = lead(&hub, "m-1").await;
    let asked = call(
        &hub,
        &lease,
        &run,
        "cleanup-1",
        CLEANUP_TASKS,
        json!({ "action": "archive", "statuses": ["done"] }),
    )
    .await;
    assert_eq!(
        asked,
        Err(ToolError::WaitingOnYou),
        "bulk cleanup always asks"
    );
    end(&hub, &lease, &run).await;
    let pending = hub
        .db
        .pending_decisions(run_lane(&hub).await)
        .await
        .unwrap();
    assert_eq!(pending[0].question, "Archive 1 ended task?");
    let outcome = approve_and_perform(&hub, pending[0].id).await;
    assert_eq!(ids(&outcome["result"], "changed"), [done.id.to_string()]);
    assert!(current(&hub, &done).await.unwrap().is_archived());
    assert!(!current(&hub, &cancelled).await.unwrap().is_archived());
}

#[tokio::test]
async fn deleting_warns_of_dependents_pull_requests_and_unpushed_work_first() {
    let hub = hub().await;
    // A done task another still waits for.
    let base = create(&hub, "base", &[], &[]).await;
    let waiting = create(&hub, "waiting", &[], &[&base]).await;
    hold(&hub, &waiting).await;
    let base = finish(&hub, &base).await;
    // A task whose pull request was opened, then cancelled.
    let published = create(&hub, "published", &["app"], &[]).await;
    open_pull_request(&hub, &published).await;
    let published = cancel(&hub, &published).await;
    // A task in a repository that ran but never pushed anything.
    let unpushed = create(&hub, "unpushed", &["app"], &[]).await;
    run_once(&hub, &unpushed).await;
    let unpushed = cancel(&hub, &unpushed).await;
    // One that never ran has no work to lose.
    let never_ran = create(&hub, "never-ran", &["app"], &[]).await;
    hold(&hub, &never_ran).await;
    let never_ran = cancel(&hub, &never_ran).await;
    hub.clock.advance(MINUTE);

    let (lease, run) = lead(&hub, "m-1").await;
    let asked = call(
        &hub,
        &lease,
        &run,
        "delete-1",
        DELETE_TASKS,
        json!({ "task_ids": [base.id.to_string(), published.id.to_string(), unpushed.id.to_string(), never_ran.id.to_string(), "T-0099"] }),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    end(&hub, &lease, &run).await;
    let pending = hub
        .db
        .pending_decisions(run_lane(&hub).await)
        .await
        .unwrap();
    let decision = &pending[0];
    assert_eq!(decision.tool, DELETE_TASKS);
    // The task that waits keeps its base, which is shown skipped, not counted.
    assert_eq!(decision.question, "Delete 3 tasks for good?");
    let card = &decision.context;
    assert!(
        card.contains(&format!(
            "{} (queued) has not ended and waits for it",
            waiting.id
        )),
        "{card}"
    );
    assert!(
        card.contains(
            "pull request https://github.com/acme/app/pull/7 is not recorded as merged or closed"
        ),
        "{card}"
    );
    assert!(
        card.contains(&format!(
            "its branch was never pushed in app: its commits exist only on the local branch threadlane/{}",
            unpushed.id
        )),
        "{card}"
    );
    assert!(card.contains("T-0099: no such task"), "{card}");
    assert!(
        !card.contains(&format!("threadlane/{}", never_ran.id)),
        "{card}"
    );
    let skipped = &card[card.find("Skipped:").expect("a skipped section")..];
    assert!(skipped.contains(&base.id.to_string()), "{card}");

    let outcome = approve_and_perform(&hub, decision.id).await;
    let result = &outcome["result"];
    assert_eq!(
        ids(result, "changed"),
        [
            published.id.to_string(),
            unpushed.id.to_string(),
            never_ran.id.to_string()
        ]
    );
    assert!(ids(result, "skipped").is_empty(), "{result}");
    assert!(current(&hub, &base).await.is_some());
    assert!(current(&hub, &published).await.is_none());
    assert!(current(&hub, &unpushed).await.is_none());
    assert_eq!(
        current(&hub, &waiting).await.unwrap().depends_on,
        [base.id],
        "what waits keeps waiting"
    );
}

#[tokio::test]
async fn update_task_edits_ended_tasks_and_replaces_dependencies_of_unstarted_ones() {
    let hub = hub().await;
    let ended = cancel(&hub, &create(&hub, "ended", &[], &[]).await).await;
    let first = create(&hub, "first", &[], &[]).await;
    let second = create(&hub, "second", &[], &[]).await;
    let third = create(&hub, "third", &[], &[&second]).await;
    for task in [&first, &second, &third] {
        hold(&hub, task).await;
    }

    let (lease, run) = lead(&hub, "m-1").await;
    let edited = call(
        &hub,
        &lease,
        &run,
        "update-1",
        UPDATE_TASK,
        json!({ "task_id": ended.id.to_string(), "title": "Renamed", "goal": "New goal", "priority": 3 }),
    )
    .await
    .unwrap();
    assert_eq!(edited["title"], json!("Renamed"));
    let ended_now = current(&hub, &ended).await.unwrap();
    assert_eq!(
        (
            ended_now.goal.as_str(),
            ended_now.priority,
            ended_now.status
        ),
        ("New goal", 3, TaskStatus::Cancelled)
    );
    for (key, arguments) in [
        (
            "update-2",
            json!({ "task_id": ended.id.to_string(), "repositories": ["app"] }),
        ),
        (
            "update-3",
            json!({ "task_id": ended.id.to_string(), "depends_on": [] }),
        ),
    ] {
        let refused = call(&hub, &lease, &run, key, UPDATE_TASK, arguments).await;
        assert!(refused.is_err(), "{key}: {refused:?}");
    }

    // first waits for third, which waits for second.
    let waits = call(
        &hub,
        &lease,
        &run,
        "update-4",
        UPDATE_TASK,
        json!({ "task_id": first.id.to_string(), "depends_on": [third.id.to_string()] }),
    )
    .await
    .unwrap();
    assert_eq!(waits["depends_on"], json!([third.id.to_string()]));
    // second waiting for first would close a cycle.
    let cycle = call(
        &hub,
        &lease,
        &run,
        "update-5",
        UPDATE_TASK,
        json!({ "task_id": second.id.to_string(), "depends_on": [first.id.to_string()] }),
    )
    .await;
    assert!(cycle.is_err(), "{cycle:?}");
    // Waiting for an ended task is refused, and [] clears the list.
    let dead = call(
        &hub,
        &lease,
        &run,
        "update-6",
        UPDATE_TASK,
        json!({ "task_id": third.id.to_string(), "depends_on": [ended.id.to_string()] }),
    )
    .await;
    assert!(dead.is_err(), "{dead:?}");
    call(
        &hub,
        &lease,
        &run,
        "update-7",
        UPDATE_TASK,
        json!({ "task_id": third.id.to_string(), "depends_on": [] }),
    )
    .await
    .unwrap();
    assert!(current(&hub, &third).await.unwrap().depends_on.is_empty());
}

/// Runs `task` once, ending its run without finishing it.
async fn run_once(hub: &TestHub, task: &Task) {
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(
        hub.db.lane(lease.lane_id).await.unwrap().unwrap().task_id,
        Some(task.id)
    );
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    hub.link.release(&lease).await.unwrap();
}

#[tokio::test]
async fn an_approved_cleanup_takes_only_the_tasks_its_card_listed() {
    let hub = hub().await;
    let first = cancel(&hub, &create(&hub, "first", &[], &[]).await).await;
    hub.clock.advance(MINUTE);
    let second = cancel(&hub, &create(&hub, "second", &[], &[]).await).await;
    hub.clock.advance(MINUTE);
    let third = cancel(&hub, &create(&hub, "third", &[], &[]).await).await;
    hub.clock.advance(MINUTE);

    let (lease, run) = lead(&hub, "m-1").await;
    let asked = call(
        &hub,
        &lease,
        &run,
        "cleanup-1",
        CLEANUP_TASKS,
        json!({ "action": "delete", "limit": 2 }),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    end(&hub, &lease, &run).await;
    let pending = hub
        .db
        .pending_decisions(run_lane(&hub).await)
        .await
        .unwrap();
    let decision = &pending[0];
    assert_eq!(decision.question, "Delete 2 ended tasks for good?");
    assert!(!decision.context.contains(&third.id.to_string()));

    // One shown task leaves the cleanup before you approve.
    let general = hub.general().await;
    hub.db
        .delete_ended_tasks(general.id, &[first.id], None)
        .await
        .unwrap();
    let outcome = approve_and_perform(&hub, decision.id).await;
    let result = &outcome["result"];
    assert_eq!(ids(result, "changed"), [second.id.to_string()]);
    assert!(reason(result, &first).contains("no such task"), "{result}");
    assert!(
        current(&hub, &third).await.is_some(),
        "never shown, never taken"
    );
}

#[tokio::test]
async fn an_approved_cleanup_of_more_than_a_batch_is_performed() {
    let hub = hub().await;
    let mut ended = Vec::new();
    for n in 0..52 {
        ended.push(cancel(&hub, &create(&hub, &format!("ended-{n}"), &[], &[]).await).await);
    }
    hub.clock.advance(MINUTE);

    let (lease, run) = lead(&hub, "m-1").await;
    let asked = call(
        &hub,
        &lease,
        &run,
        "cleanup-1",
        CLEANUP_TASKS,
        json!({ "action": "archive", "limit": 60 }),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    end(&hub, &lease, &run).await;
    let pending = hub
        .db
        .pending_decisions(run_lane(&hub).await)
        .await
        .unwrap();
    assert_eq!(pending[0].question, "Archive 52 ended tasks?");
    let outcome = approve_and_perform(&hub, pending[0].id).await;
    assert_eq!(outcome["performed"], true, "{outcome}");
    assert_eq!(ids(&outcome["result"], "changed").len(), 52, "{outcome}");
    for task in &ended {
        assert!(current(&hub, task).await.unwrap().is_archived());
    }
}

/// The lead lane of General.
async fn run_lane(hub: &TestHub) -> threadlane_core::ids::LaneId {
    hub.general().await.lead_lane_id
}

/// Runs `task`, which has no repository, to done.
async fn finish(hub: &TestHub, task: &Task) -> Task {
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Task);
    assert_eq!(
        hub.db.lane(lease.lane_id).await.unwrap().unwrap().task_id,
        Some(task.id)
    );
    call(
        hub,
        &lease,
        &run,
        "progress",
        MEMORY_CREATE,
        json!({ "path": format!("project/tasks/{}.md", task.id), "content": "# Done" }),
    )
    .await
    .unwrap();
    call(
        hub,
        &lease,
        &run,
        "finish",
        FINISH_TASK,
        json!({ "summary": "Done" }),
    )
    .await
    .unwrap();
    end(hub, &lease, &run).await;
    let finished = current(hub, task).await.unwrap();
    assert_eq!(finished.status, TaskStatus::Done);
    finished
}

/// A task with no repository, done.
async fn finished(hub: &TestHub, key: &str) -> Task {
    let task = create(hub, key, &[], &[]).await;
    finish(hub, &task).await
}

/// `task`'s run opens a pull request, which the runner reports as
/// https://github.com/acme/app/pull/7.
async fn open_pull_request(hub: &TestHub, task: &Task) {
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(
        hub.db.lane(lease.lane_id).await.unwrap().unwrap().task_id,
        Some(task.id)
    );
    let opened = call(
        hub,
        &lease,
        &run,
        "pr",
        OPEN_PULL_REQUEST,
        json!({
            "repository": "app",
            "title": "Add the page",
            "body": "Adds the page.",
            PUBLISH_REVISION: "a".repeat(40),
        }),
    )
    .await;
    assert_eq!(opened, Err(ToolError::AuthorizedAndQueued));
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    // The same lane goes on at once to perform it.
    let Begin::Run(run) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("expected the run that performs the pull request");
    };
    let decision = run.perform[0];
    let performed = hub
        .link
        .begin_perform(&lease, run.run_id, decision)
        .await
        .unwrap();
    assert!(
        matches!(&performed, Perform::Call { tool, .. } if tool == OPEN_PULL_REQUEST),
        "{performed:?}"
    );
    hub.link
        .finish_perform(
            &lease,
            run.run_id,
            decision,
            &json!({
                "performed": true,
                "branch": format!("threadlane/{}", task.id),
                "pull_request": "https://github.com/acme/app/pull/7",
            }),
        )
        .await
        .unwrap();
    end(hub, &lease, &run).await;
}

/// A queued task of `like`'s project made directly in the store, a team
/// parent when `team`, a subtask of `parent` if one is given.
async fn stored(hub: &TestHub, like: &Task, parent: Option<&Task>, team: bool) -> Task {
    hub.db
        .create_task(
            None,
            &threadlane_core::model::NewTask {
                project_id: like.project_id,
                agent_id: like.agent_id,
                title: "Stored".to_owned(),
                goal: "Finish it.".to_owned(),
                repositories: Vec::new(),
                parent_task_id: parent.map(|parent| parent.id),
                depends_on: Vec::new(),
                origin: if team {
                    threadlane_core::model::TaskOrigin::TeamRequest
                } else {
                    threadlane_core::model::TaskOrigin::Agent
                },
                status: TaskStatus::Queued,
                priority: 0,
                created_by_call: None,
                created_at: hub.clock.now(),
                playbooks: Vec::new(),
            },
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn a_user_stop_made_after_the_lead_stop_is_the_users_to_lift() {
    let hub = hub().await;
    let running = create(&hub, "running", &[], &[]).await;
    let (_task_lease, task_run) = begin(&*hub.link).await;
    assert_eq!(task_run.lane_kind, LaneKind::Task);

    let (lease, run) = lead(&hub, "m-1").await;
    let stopped = call(
        &hub,
        &lease,
        &run,
        "stop-1",
        STOP_TASK,
        json!({ "task_ids": [running.id.to_string()] }),
    )
    .await
    .unwrap();
    assert_eq!(ids(&stopped, "changed"), [running.id.to_string()]);
    // You press Stop on the task the lead stopped: the stop is now yours.
    hub.db
        .stop_lane(running.lane_id, "user-stop".into(), hub.clock.now())
        .await
        .unwrap();
    let resumed = call(
        &hub,
        &lease,
        &run,
        "resume-1",
        STOP_TASK,
        json!({ "task_ids": [running.id.to_string()], "resume": true }),
    )
    .await
    .unwrap();
    assert!(ids(&resumed, "changed").is_empty(), "{resumed}");
    assert!(reason(&resumed, &running).contains("user stopped it"));
    assert!(hub.db.lane_stopped(running.lane_id).await.unwrap());
    assert_eq!(
        hub.db.last_stop_source(running.lane_id).await.unwrap(),
        Some("client_stop".to_owned())
    );
    // A lead stop of a lane already stopped records nothing over yours.
    let again = call(
        &hub,
        &lease,
        &run,
        "stop-2",
        STOP_TASK,
        json!({ "task_ids": [running.id.to_string()] }),
    )
    .await
    .unwrap();
    assert!(reason(&again, &running).contains("already stopped"));
    assert_eq!(
        hub.db.last_stop_source(running.lane_id).await.unwrap(),
        Some("client_stop".to_owned())
    );
}

#[tokio::test]
async fn an_ended_subtask_of_an_unfinished_parent_is_not_deleted() {
    let hub = hub().await;
    let like = create(&hub, "like", &[], &[]).await;
    hold(&hub, &like).await;
    let parent = stored(&hub, &like, None, false).await;
    hold(&hub, &parent).await;
    let child = stored(&hub, &like, Some(&parent), false).await;
    hold(&hub, &child).await;
    let child = cancel(&hub, &child).await;
    hub.clock.advance(MINUTE);

    let (lease, run) = lead(&hub, "m-1").await;
    let refused = call(
        &hub,
        &lease,
        &run,
        "delete-1",
        DELETE_TASKS,
        json!({ "task_ids": [child.id.to_string()] }),
    )
    .await;
    let Err(ToolError::InvalidArguments(why)) = refused else {
        panic!("refused before asking: {refused:?}");
    };
    assert!(
        why.contains(&format!("its parent {} (queued) has not ended", parent.id)),
        "{why}"
    );
    // A cleanup does not offer it either.
    let cleanup = call(
        &hub,
        &lease,
        &run,
        "cleanup-1",
        CLEANUP_TASKS,
        json!({ "action": "delete", "statuses": ["cancelled"] }),
    )
    .await;
    assert!(cleanup.is_err(), "{cleanup:?}");
    end(&hub, &lease, &run).await;
    // The store checks it again as it deletes.
    let deletion = hub
        .db
        .delete_ended_tasks(child.project_id, &[child.id], None)
        .await
        .unwrap();
    assert!(deletion.deleted.is_empty());
    assert!(deletion.skipped[0].1.contains("its parent"), "{deletion:?}");
    assert!(current(&hub, &child).await.is_some());
}

#[tokio::test]
async fn a_task_that_cannot_be_deleted_takes_no_place_in_the_cleanup_limit() {
    let hub = hub().await;
    let base = create(&hub, "base", &[], &[]).await;
    let waiting = create(&hub, "waiting", &[], &[&base]).await;
    hold(&hub, &waiting).await;
    let base = finish(&hub, &base).await;
    hub.clock.advance(MINUTE);
    let free = cancel(&hub, &create(&hub, "free", &[], &[]).await).await;
    hub.clock.advance(MINUTE);

    let (lease, run) = lead(&hub, "m-1").await;
    let asked = call(
        &hub,
        &lease,
        &run,
        "cleanup-1",
        CLEANUP_TASKS,
        json!({ "action": "delete", "limit": 1 }),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    end(&hub, &lease, &run).await;
    let pending = hub
        .db
        .pending_decisions(run_lane(&hub).await)
        .await
        .unwrap();
    let decision = &pending[0];
    assert_eq!(decision.question, "Delete 1 ended task for good?");
    assert!(
        decision.context.contains(&free.id.to_string()),
        "{}",
        decision.context
    );
    assert!(
        !decision.context.contains(&base.id.to_string()),
        "{}",
        decision.context
    );
    let outcome = approve_and_perform(&hub, decision.id).await;
    assert_eq!(ids(&outcome["result"], "changed"), [free.id.to_string()]);
    assert!(current(&hub, &base).await.is_some());
}

#[tokio::test]
async fn a_cleanup_deletion_skips_a_task_unarchived_since_you_were_asked() {
    let hub = hub().await;
    let kept = cancel(&hub, &create(&hub, "kept", &[], &[]).await).await;
    let gone = cancel(&hub, &create(&hub, "gone", &[], &[]).await).await;
    hub.clock.advance(Duration::from_secs(8 * 24 * 60 * 60));
    hub.db
        .set_task_archived(kept.id, true, hub.clock.now())
        .await
        .unwrap();

    let (lease, run) = lead(&hub, "m-1").await;
    let asked = call(
        &hub,
        &lease,
        &run,
        "cleanup-1",
        CLEANUP_TASKS,
        json!({ "action": "delete", "older_than_days": 7 }),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    end(&hub, &lease, &run).await;
    let pending = hub
        .db
        .pending_decisions(run_lane(&hub).await)
        .await
        .unwrap();
    let decision = &pending[0];
    assert_eq!(decision.question, "Delete 2 ended tasks for good?");
    // You unarchive one before approving: it is fresh again, so the
    // cleanup no longer takes it.
    hub.clock.advance(MINUTE);
    hub.db
        .set_task_archived(kept.id, false, hub.clock.now())
        .await
        .unwrap();
    let outcome = approve_and_perform(&hub, decision.id).await;
    let result = &outcome["result"];
    assert_eq!(ids(result, "changed"), [gone.id.to_string()]);
    assert!(
        reason(result, &kept).contains("no longer matches"),
        "{result}"
    );
    assert!(current(&hub, &kept).await.is_some());
    assert!(current(&hub, &gone).await.is_none());
}

#[tokio::test]
async fn dependency_edits_wait_for_a_granted_start_and_see_team_waits() {
    let hub = hub().await;
    let base = create(&hub, "base", &[], &[]).await;
    hold(&hub, &base).await;
    let starting = create(&hub, "starting", &[], &[]).await;
    // A lease is granted to start it, with no dependency to check.
    let granted = hub
        .link
        .request_work()
        .await
        .unwrap()
        .expect("a lane is granted");
    assert_eq!(granted.lane_id, starting.lane_id);
    // It waits for base, so its reason names base until that changes.
    let waits = create(&hub, "waits", &[], &[&base]).await;
    assert!(
        hub.link.request_work().await.unwrap().is_none(),
        "nothing else may start"
    );

    let (lease, run) = lead(&hub, "m-1").await;
    let refused = call(
        &hub,
        &lease,
        &run,
        "update-1",
        UPDATE_TASK,
        json!({ "task_id": starting.id.to_string(), "depends_on": [base.id.to_string()] }),
    )
    .await;
    assert!(
        matches!(&refused, Err(error) if error.to_string().contains("may be starting")),
        "{refused:?}"
    );
    hub.link.release(&granted).await.unwrap();
    hold(&hub, &starting).await;
    let edited = call(
        &hub,
        &lease,
        &run,
        "update-2",
        UPDATE_TASK,
        json!({ "task_id": starting.id.to_string(), "depends_on": [base.id.to_string()] }),
    )
    .await
    .unwrap();
    assert_eq!(edited["depends_on"], json!([base.id.to_string()]));

    // Clearing what it waits for clears the reason that named it.
    let reason = current(&hub, &waits).await.unwrap().waiting_reason;
    assert_eq!(
        reason,
        Some(format!("waiting for {} to be done", base.id)),
        "checked when work was last asked for"
    );
    hold(&hub, &waits).await;
    call(
        &hub,
        &lease,
        &run,
        "update-4",
        UPDATE_TASK,
        json!({ "task_id": waits.id.to_string(), "depends_on": [] }),
    )
    .await
    .unwrap();
    assert_eq!(current(&hub, &waits).await.unwrap().waiting_reason, None);
}

#[tokio::test]
async fn a_subtask_cannot_wait_for_its_running_team_parent() {
    let hub = hub().await;
    let like = create(&hub, "like", &[], &[]).await;
    hold(&hub, &like).await;
    let parent = stored(&hub, &like, None, true).await;
    let (_parent_lease, parent_run) = begin(&*hub.link).await;
    assert_eq!(parent_run.lane_kind, LaneKind::Task);
    assert_eq!(
        current(&hub, &parent).await.unwrap().status,
        TaskStatus::Running
    );
    let child = stored(&hub, &like, Some(&parent), false).await;
    hold(&hub, &child).await;

    let (lease, run) = lead(&hub, "m-1").await;
    // The parent cannot finish before its subtask, so the subtask cannot
    // wait for it.
    let cycle = call(
        &hub,
        &lease,
        &run,
        "update-1",
        UPDATE_TASK,
        json!({ "task_id": child.id.to_string(), "depends_on": [parent.id.to_string()] }),
    )
    .await;
    assert!(
        matches!(&cycle, Err(error) if error.to_string().contains("already waits for")),
        "{cycle:?}"
    );
    // A task unrelated to it may still be waited for.
    call(
        &hub,
        &lease,
        &run,
        "update-2",
        UPDATE_TASK,
        json!({ "task_id": child.id.to_string(), "depends_on": [like.id.to_string()] }),
    )
    .await
    .unwrap();
}
