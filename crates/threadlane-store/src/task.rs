//! [`TaskStore`] on the hub database (Plan.md §5.2), and the task side of the
//! run cycle's transactions.

use std::collections::HashMap;

use async_trait::async_trait;
use serde_json::{Value as Json, json};
use threadlane_core::backend::{free_backends, usable_backends};
use threadlane_core::ids::{
    AgentId, DecisionId, EventId, LaneId, MachineId, ProjectId, RepositoryId, RunId, TaskId,
};
use threadlane_core::memory::progress_path;
use threadlane_core::model::{
    BackendKind, EventKind, Inserted, LaneKind, Lease, NewEvent, NewTask, Run, RunFailureClass,
    RunStatus, SessionStatus, Task, TaskOrigin, TaskStatus, Trust,
};
use threadlane_core::store::{StoreError, StoreResult, TaskStore, TaskUpdate};
use threadlane_core::time::Timestamp;
use threadlane_core::workspace::StartPatch;
use turso::{Connection, Row};

use crate::HubDb;
use crate::db::{exec, query_all, query_one, query_opt};
use crate::inbox::{check_lease, insert_event_in};
use crate::memory::live_in;
use crate::pr_review::REUSED_TEAM_REVIEW;
use crate::row::{Cols, json_text, opt_raw, params};
use crate::task_review;

/// Source name of `task_start` and `task_result` events.
pub const TASK_SOURCE: &str = "task";
pub(crate) const TASK_WAKE_SOURCE: &str = "task-wake";

/// The `waiting_reason` of a task that may not start for lack of a model
/// account (Plan.md §5.3 "blocked, not failed").
pub const BLOCKED_REASON: &str = "blocked: every model account it can use is at its usage limit";

/// The `error` the hub records on a run that ended because its account
/// reached its usage limit (Plan.md §5.3). A task whose only runs ended so
/// before doing any work has not started and may still be reassigned (#776).
pub const USAGE_LIMIT_ERROR: &str = "the account reached its usage limit";

/// The start of the `error` the hub records on a run whose workspace setup
/// failed in a way retrying cannot fix (#900), followed by the step and the
/// reason. The task fails with the same text.
pub const SETUP_FAILED_ERROR: &str = "the run's setup failed at ";

/// The `error` for a run whose workspace setup failed at `step` for
/// `reason`, both written by the runner.
#[must_use]
pub fn setup_failed_error(step: &str, reason: &str) -> String {
    format!(
        "{SETUP_FAILED_ERROR}{step}: {reason}. Retrying fails the same way, so it was not retried"
    )
}

/// The start of the `waiting_reason` of a task whose own run stopped at a
/// usage limit, followed by when the limit resets (#796). It starts like
/// [`BLOCKED_REASON`], and eligibility keeps it while the task is blocked.
pub const USAGE_LIMIT_HOLD: &str = "blocked: usage limit, resets at ";

/// The `waiting_reason` of a task with repositories offered to a machine
/// that is not logged in to `gh` (Plan.md §5.4 item 5).
pub const NO_GH_REASON: &str =
    "this machine is not logged in to gh, so it cannot reach the task's repositories";

/// The start of the `waiting_reason` of a task that names a repository not
/// registered in its project, so no worktree can be set up for it (#793);
/// the repository follows.
pub const UNATTACHED_REPO_REASON: &str = "target repo not attached: ";

/// The `waiting_reason` of a task whose run ended without `finish_task` and
/// left nothing to wake it: no decision, timer or event.
pub const UNWOKEN_REASON: &str = "ended without finishing and nothing is set to wake it";

/// The start of the `waiting_reason` of a task its agent finished as
/// blocked (#801); the agent's reason follows.
pub const BLOCKED_FINISH_REASON: &str = "Blocked, waiting on you: ";

/// How many changes-requested review rounds in a row on the same commits
/// (or, with no repository, on none) pause the task for the owner (#801).
pub const MAX_EMPTY_REVIEW_ROUNDS: usize = 3;

/// The start of the `waiting_reason` of a task paused after
/// [`MAX_EMPTY_REVIEW_ROUNDS`] such rounds.
pub const REVIEW_PAUSE_REASON: &str = "Paused for you: ";

/// How many runs in a row whose lease ended before they finished pause the
/// task for the owner instead of retrying it again (#792).
pub const MAX_LEASE_ENDINGS: i64 = 5;

/// The start of the `waiting_reason` of a task paused after
/// [`MAX_LEASE_ENDINGS`] such runs. It starts like [`REVIEW_PAUSE_REASON`],
/// so only a message or a lead wake resumes it.
pub const LEASE_PAUSE_REASON: &str = "Paused for you: lease ended repeatedly: ";

/// The `source` of the stop event that records a review lane stopped
/// automatically after [`MAX_LEASE_ENDINGS`] runs in a row (#1007). Unlike
/// your Stop (`client_stop`), the project lead may lift it, by resuming or
/// waking the task; a later stop from anyone else stays theirs.
pub const LEASE_PAUSE_STOP: &str = "lease_pause";

/// One DB-backed page of agent-visible tasks, including counts for empty pages.
#[derive(Debug)]
pub struct TaskListPage {
    /// The selected page, in task ID order.
    pub tasks: Vec<Task>,
    /// All tasks visible for this listing before pagination.
    pub total: usize,
    /// Older terminal tasks excluded from the default listing.
    pub hidden_finished: usize,
}

const TERMINAL: &str = "'done', 'failed', 'cancelled'";

const TASK_FIELDS: &str = "id, project_id, lane_id, agent_id, title, goal, repositories,
    parent_task_id, origin, status, priority, created_by_call, last_machine_id, waiting_reason,
    result, created_at, publication_blocker, playbooks, archived_at";
const TASK_FIELD_COUNT: usize = 19;

fn decode_task(row: &Row, depends_on: Vec<TaskId>) -> StoreResult<Task> {
    let c = Cols(row);
    Ok(Task {
        id: c.id(0)?,
        project_id: c.id(1)?,
        lane_id: c.id(2)?,
        agent_id: c.id(3)?,
        title: c.text(4)?,
        goal: c.text(5)?,
        repositories: c.de(6)?,
        parent_task_id: c.opt_id(7)?,
        depends_on,
        origin: c.parse(8)?,
        status: c.parse(9)?,
        priority: c.i64(10)?,
        created_by_call: c.opt_text(11)?,
        last_machine_id: c.opt_id(12)?,
        waiting_reason: c.opt_text(13)?,
        result: c.opt_json(14)?,
        created_at: c.ts(15)?,
        publication_blocker: c.opt_text(16)?,
        playbooks: c.de(17)?,
        archived_at: c.opt_ts(18)?,
    })
}

async fn task_in(
    conn: &Connection,
    filter: &str,
    value: turso::Value,
) -> StoreResult<Option<Task>> {
    let found = query_opt(
        conn,
        &format!("SELECT {TASK_FIELDS} FROM tasks WHERE {filter}"),
        vec![value],
        |row| decode_task(row, Vec::new()),
    )
    .await?;
    match found {
        Some(mut task) => {
            task.depends_on = dependencies(conn, task.id).await?;
            Ok(Some(task))
        }
        None => Ok(None),
    }
}

pub(crate) async fn task_by_call(conn: &Connection, call: &str) -> StoreResult<Option<Task>> {
    task_in(conn, "created_by_call = ?1", call.into()).await
}

pub(crate) async fn existing_task(conn: &Connection, id: TaskId) -> StoreResult<Task> {
    task_in(conn, "id = ?1", id.get().into())
        .await?
        .ok_or_else(|| StoreError::not_found("task", id))
}

/// The task a lane works, if it is a task lane.
pub(crate) async fn task_of_lane(conn: &Connection, lane_id: LaneId) -> StoreResult<Option<Task>> {
    task_in(conn, "lane_id = ?1", lane_id.get().into()).await
}

async fn dependencies(conn: &Connection, id: TaskId) -> StoreResult<Vec<TaskId>> {
    query_all(
        conn,
        "SELECT depends_on FROM task_dependencies WHERE task_id = ?1 ORDER BY depends_on",
        params![id.get()],
        |row| Cols(row).id(0),
    )
    .await
}

/// Checks that a run's lease is current and works in `project_id`.
pub(crate) async fn check_run_lease(
    conn: &Connection,
    lease: Option<&Lease>,
    project_id: ProjectId,
) -> StoreResult<()> {
    let Some(lease) = lease else {
        return Ok(());
    };
    check_lease(conn, lease).await?;
    let lane_project: ProjectId = query_one(
        conn,
        "SELECT project_id FROM lanes WHERE id = ?1",
        params![lease.lane_id.get()],
        |row| Cols(row).id(0),
    )
    .await?;
    if lane_project != project_id {
        return Err(StoreError::Invalid(format!(
            "lane {} works in project {lane_project}, not {project_id}",
            lease.lane_id
        )));
    }
    Ok(())
}

/// The oldest decision pending in the lane, if any.
async fn pending_decision(conn: &Connection, lane_id: LaneId) -> StoreResult<Option<DecisionId>> {
    query_opt(
        conn,
        "SELECT id FROM decisions WHERE lane_id = ?1 AND status = 'pending' ORDER BY id LIMIT 1",
        params![lane_id.get()],
        |row| Cols(row).id(0),
    )
    .await
}

/// Whether the lane has an active timer of its own, which will wake it.
async fn active_timer(conn: &Connection, lane_id: LaneId) -> StoreResult<bool> {
    let count = query_one(
        conn,
        "SELECT COUNT(*) FROM timers WHERE lane_id = ?1 AND status = 'active'",
        params![lane_id.get()],
        |row| Cols(row).i64(0),
    )
    .await?;
    Ok(count > 0)
}

/// Whether a branch of the lane's task was pushed for it, so that GitHub's
/// events on it reach the lane. shortcut: counted even on a hub without a
/// GitHub source; ask the hub's settings when one can run without it.
async fn published(conn: &Connection, lane_id: LaneId) -> StoreResult<bool> {
    let outcomes: Vec<Json> = query_all(
        conn,
        "SELECT outcome FROM decisions WHERE lane_id = ?1 AND outcome IS NOT NULL",
        params![lane_id.get()],
        |row| Cols(row).json(0),
    )
    .await?;
    Ok(outcomes
        .iter()
        .any(|outcome| outcome["performed"] == true && outcome["branch"].is_string()))
}

/// Replaces what a task that has not started waits for (#914). Each task
/// it names must be another of its project's that could still be done and
/// does not, through its own dependencies, wait for this one.
async fn set_dependencies(
    conn: &Connection,
    task: &Task,
    depends_on: &[TaskId],
) -> StoreResult<()> {
    if !matches!(task.status, TaskStatus::Proposed | TaskStatus::Queued)
        || started(conn, task).await?
    {
        return Err(StoreError::Conflict(format!(
            "task {} has started; what it waits for only gates its start",
            task.id
        )));
    }
    // A lease on its lane may already have been granted to start it, with
    // its old dependencies checked; the edit waits until that is settled.
    let leased = query_one(
        conn,
        "SELECT lease_owner IS NOT NULL FROM lanes WHERE id = ?1",
        params![task.lane_id.get()],
        |row| Cols(row).bool(0),
    )
    .await?;
    if leased {
        return Err(StoreError::Conflict(format!(
            "task {} may be starting now; change what it waits for once it has started \
             or the start is given up",
            task.id
        )));
    }
    let mut wanted: Vec<TaskId> = Vec::with_capacity(depends_on.len());
    for &other in depends_on {
        if wanted.contains(&other) {
            continue;
        }
        if other == task.id {
            return Err(StoreError::Invalid(format!(
                "task {other} cannot wait for itself"
            )));
        }
        let found = query_opt(
            conn,
            "SELECT project_id, status FROM tasks WHERE id = ?1",
            params![other.get()],
            |row| Ok((Cols(row).id::<ProjectId>(0)?, Cols(row).text(1)?)),
        )
        .await?;
        let Some((_, status)) = found.filter(|(project, _)| *project == task.project_id) else {
            return Err(StoreError::Invalid(format!(
                "{other} is not a task of project {}",
                task.project_id
            )));
        };
        // An existing failed edge may be retained while editing a different
        // prerequisite. Never introduce a new edge to an ended failure.
        if matches!(status.as_str(), "failed" | "cancelled") && !task.depends_on.contains(&other) {
            return Err(StoreError::Invalid(format!(
                "task {other} has ended ({status}); it cannot be waited for"
            )));
        }
        if waits_for(conn, other, task.id).await? {
            return Err(StoreError::Invalid(format!(
                "task {other} already waits for {}, so {} cannot wait for it",
                task.id, task.id
            )));
        }
        wanted.push(other);
    }
    exec(
        conn,
        "DELETE FROM task_dependencies WHERE task_id = ?1",
        params![task.id.get()],
    )
    .await?;
    for &other in &wanted {
        exec(
            conn,
            "INSERT INTO task_dependencies (task_id, depends_on) VALUES (?1, ?2)",
            params![task.id.get(), other.get()],
        )
        .await?;
    }
    // A reason that named the old dependencies says what the new ones are,
    // or goes; any other reason stays.
    if task
        .waiting_reason
        .as_deref()
        .is_some_and(is_dependency_reason)
    {
        let reason = dependency_wait_reason(conn, task.id).await?;
        exec(
            conn,
            "UPDATE tasks SET waiting_reason = ?1 WHERE id = ?2",
            params![reason, task.id.get()],
        )
        .await?;
    }
    Ok(())
}

/// Whether `reason` is one [`waiting_reason`] gives for unfinished
/// dependencies.
fn is_dependency_reason(reason: &str) -> bool {
    (reason.starts_with("waiting for ") && reason.ends_with(" to be done"))
        || (reason.starts_with("blocked: ")
            && (reason.contains("refused its agent's setup") || reason.contains("prerequisite")))
}

/// Whether `from` waits, directly or not, for `target`: through what it
/// depends on, or, for a team parent, through its unfinished subtasks,
/// which it cannot finish before.
async fn waits_for(conn: &Connection, from: TaskId, target: TaskId) -> StoreResult<bool> {
    let mut seen = vec![from];
    let mut next = vec![from];
    while let Some(id) = next.pop() {
        let waited: Vec<TaskId> = query_all(
            conn,
            "SELECT depends_on FROM task_dependencies WHERE task_id = ?1
             UNION
             SELECT c.id FROM tasks c JOIN tasks p ON p.id = c.parent_task_id
                 WHERE p.id = ?1 AND p.origin = ?2
                   AND c.status NOT IN ('done', 'failed', 'cancelled')",
            params![id.get(), TaskOrigin::TeamRequest.as_str()],
            |row| Cols(row).id(0),
        )
        .await?;
        for other in waited {
            if other == target {
                return Ok(true);
            }
            if !seen.contains(&other) {
                seen.push(other);
                next.push(other);
            }
        }
    }
    Ok(false)
}

/// Whether a run on the task's lane has started.
async fn started(conn: &Connection, task: &Task) -> StoreResult<bool> {
    let runs = query_one(
        conn,
        "SELECT COUNT(*) FROM runs WHERE lane_id = ?1",
        params![task.lane_id.get()],
        |row| Cols(row).i64(0),
    )
    .await?;
    Ok(runs > 0)
}

/// The first child of a team parent whose result is not final.
async fn open_team_child(conn: &Connection, task: &Task) -> StoreResult<Option<TaskId>> {
    if task.origin != TaskOrigin::TeamRequest {
        return Ok(None);
    }
    query_opt(
        conn,
        "SELECT id FROM tasks WHERE parent_task_id = ?1
            AND status NOT IN ('done', 'failed', 'cancelled') ORDER BY id LIMIT 1",
        params![task.id.get()],
        |row| Cols(row).id(0),
    )
    .await
}

/// Whether anything will wake the sleeping task: a timer, GitHub, or a child.
async fn will_wake(conn: &Connection, task: &Task) -> StoreResult<bool> {
    Ok(open_team_child(conn, task).await?.is_some()
        || active_timer(conn, task.lane_id).await?
        || published(conn, task.lane_id).await?)
}

/// The number of events pending in the lane.
async fn pending_events(conn: &Connection, lane_id: LaneId) -> StoreResult<i64> {
    query_one(
        conn,
        "SELECT COUNT(*) FROM events WHERE lane_id = ?1 AND status = 'pending'",
        params![lane_id.get()],
        |row| Cols(row).i64(0),
    )
    .await
}

/// Why a task waits on a pending decision.
fn waiting_on(decision: DecisionId) -> String {
    format!("waiting on your answer to {decision}")
}

/// Puts a running task whose lane has a pending decision in
/// `waiting_on_you`, with the reason. Returns whether it did.
async fn wait_on_decision(conn: &Connection, task: &Task) -> StoreResult<bool> {
    let Some(decision) = pending_decision(conn, task.lane_id).await? else {
        return Ok(false);
    };
    transition(conn, task, TaskStatus::WaitingOnYou).await?;
    exec(
        conn,
        "UPDATE tasks SET waiting_reason = ?1 WHERE id = ?2",
        params![waiting_on(decision), task.id.get()],
    )
    .await?;
    Ok(true)
}

/// The task's result with the branch and pull request of the calls it had
/// performed for it (docs/milestone-3.md §4 "Result"). shortcut: with
/// several repositories the last one performed wins; key them by repository
/// when a task publishes more than one.
pub(crate) async fn with_published(conn: &Connection, task: &Task) -> StoreResult<Option<Json>> {
    let outcomes: Vec<Json> = query_all(
        conn,
        "SELECT outcome FROM decisions WHERE lane_id = ?1 AND outcome IS NOT NULL ORDER BY id",
        params![task.lane_id.get()],
        |row| Cols(row).json(0),
    )
    .await?;
    let mut result = task.result.clone();
    if let Some(Json::Object(fields)) = result.as_mut() {
        for outcome in outcomes
            .iter()
            .filter(|outcome| outcome.get("performed") == Some(&Json::Bool(true)))
        {
            for key in ["branch", "pull_request"] {
                if let Some(value) = outcome.get(key) {
                    fields.insert(key.to_owned(), value.clone());
                }
            }
        }
    }
    Ok(result)
}

/// Moves a task to `status`, refusing what the lifecycle does not allow.
pub(crate) async fn transition(
    conn: &Connection,
    task: &Task,
    status: TaskStatus,
) -> StoreResult<()> {
    if !task.status.can_become(status) {
        return Err(StoreError::Conflict(format!(
            "task {} cannot go from {} to {status}",
            task.id, task.status
        )));
    }
    exec(
        conn,
        "UPDATE tasks SET status = ?1 WHERE id = ?2",
        params![status.as_str(), task.id.get()],
    )
    .await?;
    Ok(())
}

/// Whether the owner or the lead left the task's lane more to do: an
/// owner's message or a lead wake still pending.
pub(crate) async fn more_work(conn: &Connection, task: &Task) -> StoreResult<bool> {
    Ok(query_opt(
        conn,
        "SELECT 1 FROM events WHERE lane_id = ?1 AND status = 'pending'
        AND ((kind = 'user_message' AND trust = 'user') OR source = ?2) LIMIT 1",
        params![task.lane_id.get(), TASK_WAKE_SOURCE],
        |row| Cols(row).i64(0),
    )
    .await?
    .is_some())
}

/// Stops `task` for the owner with `reason` (#801): it waits on you, with no
/// result, until a message or a lead wake queues it again, and its lead lane
/// is told once under `key`.
pub(crate) async fn pause_for_owner(
    conn: &Connection,
    task: &Task,
    reason: &str,
    key: String,
    extra: Json,
    now: Timestamp,
) -> StoreResult<()> {
    transition(conn, task, TaskStatus::WaitingOnYou).await?;
    exec(
        conn,
        "UPDATE tasks SET result = NULL, waiting_reason = ?2 WHERE id = ?1",
        params![task.id.get(), reason],
    )
    .await?;
    let mut payload = json!({
        "task_id": task.id,
        "task": task.id.to_string(),
        "title": task.title,
        "status": TaskStatus::WaitingOnYou,
        "reason": reason,
    });
    if let (Json::Object(payload), Json::Object(extra)) = (&mut payload, extra) {
        payload.extend(extra);
    }
    tell_lead(conn, task, key, payload, now).await
}

/// The reason a task its agent finished as blocked waits on you.
fn blocked_reason(summary: &str) -> String {
    format!(
        "{BLOCKED_FINISH_REASON}{}. Fix what blocks it, then send the task a message to \
         resume it, or cancel it",
        summary.trim().trim_end_matches('.')
    )
}

/// Queues another implementation run and clears the previous result.
pub(crate) async fn requeue_after_result(conn: &Connection, task: &Task) -> StoreResult<()> {
    transition(conn, task, TaskStatus::Queued).await?;
    exec(
        conn,
        "UPDATE tasks SET result = NULL, waiting_reason = NULL WHERE id = ?1",
        params![task.id.get()],
    )
    .await?;
    Ok(())
}

async fn insert_start_event(conn: &Connection, task: &Task) -> StoreResult<()> {
    insert_event_in(
        conn,
        &NewEvent {
            project_id: task.project_id,
            lane_id: task.lane_id,
            source: TASK_SOURCE.to_owned(),
            source_event_id: format!("start:{}", task.id.get()),
            kind: EventKind::TaskStart,
            payload: json!({ "task_id": task.id, "title": task.title, "goal": task.goal }),
            trust: Trust::System,
            requested: task.origin.is_requested(),
            session_ref: None,
            decision_ref: None,
            reply_to_ref: None,
            received_at: task.created_at,
        },
    )
    .await?;
    Ok(())
}

/// Ends a task as `status` and tells the project's lead lane, once, with
/// `why` as the error of a failed task or the reason for another ending. A
/// task that failed or was cancelled cancels the tasks waiting for it, and
/// theirs in turn.
pub(crate) async fn end_task(
    conn: &Connection,
    task: &Task,
    status: TaskStatus,
    why: Option<&str>,
    now: Timestamp,
) -> StoreResult<()> {
    transition(conn, task, status).await?;
    if status == TaskStatus::Cancelled {
        exec(conn, "UPDATE task_reviews SET state = 'cancelled' WHERE task_id = ?1 AND state IN ('submitted', 'pending')",
            params![task.id.get()]).await?;
    }
    // A terminal task's lane can drain its events without starting a backend.
    exec(
        conn,
        "UPDATE lanes SET stopped = 0 WHERE id = ?1 AND stopped = 1",
        params![task.lane_id.get()],
    )
    .await?;
    // Nothing is left to approve for a task that has ended.
    exec(
        conn,
        "UPDATE decisions SET status = 'cancelled' WHERE lane_id = ?1 AND status = 'pending'",
        params![task.lane_id.get()],
    )
    .await?;
    let mut payload = json!({
        "task_id": task.id,
        "task": task.id.to_string(),
        "title": task.title,
        "status": status,
        "result": task.result,
    });
    if let Some(why) = why {
        let key = if status == TaskStatus::Failed {
            "error"
        } else {
            "reason"
        };
        payload[key] = json!(why);
    }
    tell_lead(conn, task, result_key(conn, task.id).await?, payload, now).await?;
    // Fixing the agent's setup and retrying can still finish a task that
    // failed on configuration, so what waits for it stays blocked.
    if matches!(status, TaskStatus::Failed | TaskStatus::Cancelled)
        && !(status == TaskStatus::Failed && configuration_result(task))
    {
        cancel_dependents(conn, task, status, now).await?;
    }
    Ok(())
}

/// Honor owner approval on review tasks created by older hubs.
pub(crate) async fn complete_result(
    conn: &Connection,
    task: &Task,
    run: RunId,
    now: Timestamp,
) -> StoreResult<()> {
    if let Some(result) = &task.result
        && task.created_by_call.as_deref().is_some_and(|key| {
            key.starts_with("workflow-review:") || key.starts_with("canvas-review:")
        })
        && crate::work::needs_owner_decision(conn, task, result, run, now).await?
    {
        wait_on_decision(conn, task).await?;
        return Ok(());
    }
    end_task(conn, task, TaskStatus::Done, None, now).await
}

/// Whether the call keyed `call_key` already queued task `id` again, so that
/// repeating it changes nothing.
async fn retried_by(conn: &Connection, id: TaskId, call_key: &str) -> StoreResult<bool> {
    let earlier: Vec<Json> = query_all(
        conn,
        "SELECT payload FROM events WHERE source = ?1 AND source_event_id LIKE ?2",
        params![TASK_SOURCE, format!("retry:{}:%", id.get())],
        |row| Cols(row).json(0),
    )
    .await?;
    Ok(earlier
        .iter()
        .any(|payload| payload["call_key"] == call_key))
}

/// How many times the user retried task `id`.
async fn retries(conn: &Connection, id: TaskId) -> StoreResult<i64> {
    query_one(
        conn,
        "SELECT COUNT(*) FROM events WHERE source = ?1 AND source_event_id LIKE ?2",
        params![TASK_SOURCE, format!("retry:{}:%", id.get())],
        |row| Cols(row).i64(0),
    )
    .await
}

/// The `source_event_id` of the lead's `task_result` event for the current
/// attempt of task `id`, a new one after each retry.
async fn result_key(conn: &Connection, id: TaskId) -> StoreResult<String> {
    Ok(match retries(conn, id).await? {
        0 => format!("result:{}", id.get()),
        n => format!("result:{}:retry{n}", id.get()),
    })
}

async fn active_team_parent(conn: &Connection, task: &Task) -> StoreResult<Option<LaneId>> {
    match task.parent_task_id {
        Some(parent) => {
            query_opt(
                conn,
                "SELECT lane_id FROM tasks WHERE id = ?1 AND project_id = ?2 AND origin = ?3
                 AND status NOT IN ('done', 'failed', 'cancelled')",
                params![
                    parent.get(),
                    task.project_id.get(),
                    TaskOrigin::TeamRequest.as_str()
                ],
                |row| Cols(row).id(0),
            )
            .await
        }
        None => Ok(None),
    }
}

/// Inserts a result event in its coordinating parent or its project's lead lane,
/// once per `source_event_id`.
pub(crate) async fn tell_lead(
    conn: &Connection,
    task: &Task,
    source_event_id: String,
    payload: Json,
    now: Timestamp,
) -> StoreResult<()> {
    let lead_lane_id: LaneId = match active_team_parent(conn, task).await? {
        Some(lane) => lane,
        None => {
            query_one(
                conn,
                "SELECT id FROM lanes WHERE project_id = ?1 AND kind = ?2",
                params![task.project_id.get(), LaneKind::Lead.as_str()],
                |row| Cols(row).id(0),
            )
            .await?
        }
    };
    insert_event_in(
        conn,
        &NewEvent {
            project_id: task.project_id,
            lane_id: lead_lane_id,
            source: TASK_SOURCE.to_owned(),
            source_event_id,
            kind: EventKind::TaskResult,
            payload,
            trust: Trust::System,
            requested: task.origin.is_requested(),
            session_ref: None,
            decision_ref: None,
            reply_to_ref: None,
            received_at: now,
        },
    )
    .await?;
    Ok(())
}

/// Cancels every task that waits for `task`, which ended as `status`, since
/// it can never become `done`.
async fn cancel_dependents(
    conn: &Connection,
    task: &Task,
    status: TaskStatus,
    now: Timestamp,
) -> StoreResult<()> {
    let dependents: Vec<TaskId> = query_all(
        conn,
        "SELECT t.id FROM task_dependencies d JOIN tasks t ON t.id = d.task_id
         WHERE d.depends_on = ?1 AND t.status NOT IN ('done', 'failed', 'cancelled')
         ORDER BY t.id",
        params![task.id.get()],
        |row| Cols(row).id(0),
    )
    .await?;
    for id in dependents {
        let dependent = existing_task(conn, id).await?;
        Box::pin(cancel_for_dependency(conn, dependent, task.id, status, now)).await?;
    }
    Ok(())
}

async fn cancel_for_dependency(
    conn: &Connection,
    mut task: Task,
    dependency: TaskId,
    status: TaskStatus,
    now: Timestamp,
) -> StoreResult<()> {
    let reason = dependency_ended(dependency, status);
    let mut result = task
        .result
        .take()
        .and_then(|result| result.as_object().cloned())
        .unwrap_or_default();
    result.insert("cancelled_by_dependency".to_owned(), json!(dependency));
    result.insert("dependency_status".to_owned(), json!(status));
    task.result = Some(Json::Object(result));
    exec(
        conn,
        "UPDATE tasks SET result = ?2, waiting_reason = NULL WHERE id = ?1",
        params![task.id.get(), json_text(&task.result)?],
    )
    .await?;
    end_task(conn, &task, TaskStatus::Cancelled, Some(&reason), now).await
}

/// A lead's retry: its run's lease, the agent it names, if another, and
/// the tool call's key, so that repeating the call retries once.
struct LeadRetry<'a> {
    lease: &'a Lease,
    agent: Option<AgentId>,
    call_key: &'a str,
}

/// Gives a queued task that has not started to `agent`. A task has started
/// once a run on its lane did any work: anything but stop at a usage limit
/// before its agent used a tool or wrote a word. That session stays with its
/// agent. Runs that only hit a usage limit did no work, so their sessions
/// close and the new agent starts fresh (#776).
///
/// With `lead`, the lead's tool call key and the time: the call is recorded
/// on the task's lane in the same transaction, and repeating it, even from a
/// resumed session in a later run, returns the task as it is before its
/// state is checked again. Without `lead`, the
/// user's reassignment to the agent it already has changes nothing.
async fn reassign_in(
    conn: &Connection,
    id: TaskId,
    agent: AgentId,
    lead: Option<(&str, Timestamp)>,
) -> StoreResult<Task> {
    let task = existing_task(conn, id).await?;
    if let Some((call_key, _)) = lead
        && lead_call_done(conn, id, call_key).await?
    {
        return Ok(task);
    }
    if task.status != TaskStatus::Queued {
        return Err(StoreError::Conflict(format!(
            "task {id} is {}; only a queued task can be reassigned",
            task.status
        )));
    }
    if has_started(conn, &task).await? {
        return Err(StoreError::Conflict(format!(
            "task {id} has already started; its session stays with its agent"
        )));
    }
    if task.origin == TaskOrigin::TeamRequest && task.agent_id != agent {
        return Err(StoreError::Conflict(format!(
            "task {id} belongs to the project team and keeps its coordinator"
        )));
    }
    if task.agent_id == agent {
        if lead.is_some() {
            return Err(StoreError::Conflict(format!(
                "task {id} is already assigned to that agent; name another agent"
            )));
        }
        return Ok(task);
    }
    exec(
        conn,
        "UPDATE sessions SET status = ?1 WHERE lane_id = ?2 AND status = ?3",
        params![
            SessionStatus::Closed.as_str(),
            task.lane_id.get(),
            SessionStatus::Open.as_str()
        ],
    )
    .await?;
    exec(
        conn,
        "UPDATE tasks SET agent_id = ?1 WHERE id = ?2",
        params![agent.get(), id.get()],
    )
    .await?;
    if let Some((call_key, now)) = lead {
        insert_event_in(
            conn,
            &NewEvent {
                project_id: task.project_id,
                lane_id: task.lane_id,
                source: TASK_SOURCE.to_owned(),
                source_event_id: reassign_key(id, call_key),
                kind: EventKind::System,
                payload: json!({
                    "text": format!(
                        "The project lead reassigned {id} to you before it started. \
                         Start it from the beginning."
                    ),
                    "call_key": call_key,
                }),
                trust: Trust::System,
                requested: task.origin.is_requested(),
                session_ref: None,
                decision_ref: None,
                reply_to_ref: None,
                received_at: now,
            },
        )
        .await?;
    }
    existing_task(conn, id).await
}

/// The event recording the lead's reassignment of task `id` by `call_key`.
fn reassign_key(id: TaskId, call_key: &str) -> String {
    format!("reassign:{}:{call_key}", id.get())
}

/// Whether the lead's `retry_task` call `call_key` already retried or
/// reassigned task `id`. The two share one tool, so a repeated call, even
/// from a resumed session in a later run, does neither again.
async fn lead_call_done(conn: &Connection, id: TaskId, call_key: &str) -> StoreResult<bool> {
    let reassigned = query_opt(
        conn,
        "SELECT 1 FROM events WHERE source = ?1 AND source_event_id = ?2",
        params![TASK_SOURCE, reassign_key(id, call_key)],
        |row| Cols(row).i64(0),
    )
    .await?;
    if reassigned.is_some() {
        return Ok(true);
    }
    retried_by(conn, id, call_key).await
}

/// Whether queued `task` has started: a session on its lane has no run yet,
/// or one of its runs did not fail at a usage limit, or did work before it
/// did. Work is a hub tool call or a mirrored entry other than the session
/// starting, a turn boundary, a warning or the usage limit itself; the runner
/// keeps a failed run's file changes, and the session holds its conversation.
async fn has_started(conn: &Connection, task: &Task) -> StoreResult<bool> {
    let started = query_opt(
        conn,
        "SELECT 1 FROM sessions s WHERE s.lane_id = ?1 AND (
             NOT EXISTS (SELECT 1 FROM runs r WHERE r.session_id = s.id)
             OR EXISTS (SELECT 1 FROM runs r WHERE r.session_id = s.id AND (
                 NOT (r.status = ?2 AND r.error IS ?3)
                 OR EXISTS (SELECT 1 FROM tool_calls c WHERE c.run_id = r.id)
                 OR EXISTS (SELECT 1 FROM journal j WHERE j.run_id = r.id
                     AND COALESCE(json_extract(j.entry, '$.type'), '') NOT IN
                         ('session_started', 'turn_boundary', 'warning', 'usage_limit')))))
         LIMIT 1",
        params![
            task.lane_id.get(),
            RunStatus::Failed.as_str(),
            USAGE_LIMIT_ERROR
        ],
        |row| Cols(row).i64(0),
    )
    .await?;
    Ok(started.is_some())
}

/// Queues failed task `id` again: the user's retry when `lead` is `None`,
/// else the lead's, which only a configuration failure allows, on the agent
/// it names or the same one. The lead's retry of a task in review whose
/// Reviewer failed on its configuration queues that review round again.
async fn retry_in(
    conn: &Connection,
    id: TaskId,
    lead: Option<LeadRetry<'_>>,
    now: Timestamp,
) -> StoreResult<Task> {
    let task = existing_task(conn, id).await?;
    if let Some(lead) = &lead {
        check_run_lease(conn, Some(lead.lease), task.project_id).await?;
        if lead_call_done(conn, id, lead.call_key).await? {
            return Ok(task);
        }
    }
    if let Some(lead) = &lead
        && task.status == TaskStatus::InReview
    {
        return task_review::retry_review(conn, &task, lead.agent, lead.call_key, now).await;
    }
    if task.status != TaskStatus::Failed {
        return Err(StoreError::Conflict(format!(
            "task {id} is {}; only a failed task, or a review that failed on its Reviewer's \
             configuration, can be retried",
            task.status
        )));
    }
    if lead.is_some() && !is_configuration_failure(&task) {
        return Err(StoreError::Conflict(format!(
            "task {id} did not fail on its agent's configuration; only the user can retry it"
        )));
    }
    // The error is kept in the lead's report of how the attempt ended.
    let error: Option<Json> = query_opt(
        conn,
        "SELECT payload FROM events WHERE source = ?1 AND source_event_id = ?2",
        params![TASK_SOURCE, result_key(conn, id).await?],
        |row| Cols(row).json(0),
    )
    .await?;
    let error = error
        .as_ref()
        .and_then(|payload| payload["error"].as_str())
        .unwrap_or("unknown");
    // The one way out of `failed`, which the lifecycle otherwise ends.
    exec(
        conn,
        "UPDATE tasks SET status = ?1, waiting_reason = NULL, result = NULL, archived_at = NULL
         WHERE id = ?2",
        params![TaskStatus::Queued.as_str(), id.get()],
    )
    .await?;
    // The user asked for it now: the failed attempts' backoff does not hold it.
    exec(
        conn,
        "UPDATE lanes SET backoff_until = NULL WHERE id = ?1",
        params![task.lane_id.get()],
    )
    .await?;
    if let Some(agent) = lead.as_ref().and_then(|lead| lead.agent) {
        exec(
            conn,
            "UPDATE tasks SET agent_id = ?1 WHERE id = ?2",
            params![agent.get(), id.get()],
        )
        .await?;
    }
    let (kind, trust, text) = if lead.is_some() {
        (
            EventKind::System,
            Trust::System,
            format!(
                "The project lead retried {id}. The last attempt failed with: {error}\n\n\
                 Any earlier work is committed on the task branch. Continue from it."
            ),
        )
    } else {
        (
            EventKind::UserMessage,
            Trust::User,
            format!(
                "The user asked for a retry of {id}. The last attempt failed with: {error}\n\n\
                 Your earlier work is committed on the task branch. Continue from it; \
                 do not start over."
            ),
        )
    };
    let attempt = retries(conn, id).await? + 1;
    insert_event_in(
        conn,
        &NewEvent {
            project_id: task.project_id,
            lane_id: task.lane_id,
            source: TASK_SOURCE.to_owned(),
            source_event_id: format!("retry:{}:{attempt}", id.get()),
            kind,
            payload: json!({ "text": text, "call_key": lead.as_ref().map(|lead| lead.call_key) }),
            trust,
            requested: true,
            session_ref: None,
            decision_ref: None,
            reply_to_ref: None,
            received_at: now,
        },
    )
    .await?;
    existing_task(conn, id).await
}

/// Whether `task` failed because its backend refused the agent's setup.
pub(crate) fn is_configuration_failure(task: &Task) -> bool {
    task.status == TaskStatus::Failed && configuration_result(task)
}

/// Whether `task`'s result records a configuration failure.
fn configuration_result(task: &Task) -> bool {
    task.result
        .as_ref()
        .is_some_and(|result| result["configuration_failure"] == true)
}

/// Why a task was cancelled when `dependency` ended as `status`.
fn dependency_ended(dependency: TaskId, status: TaskStatus) -> String {
    let ended = if status == TaskStatus::Failed {
        "failed"
    } else {
        "was cancelled"
    };
    format!("{dependency}, which it depended on, {ended}")
}

/// [`SessionStore::start_run`]: a queued task starts running here.
///
/// [`SessionStore::start_run`]: threadlane_core::store::SessionStore::start_run
pub(crate) async fn on_run_started(
    conn: &Connection,
    lane_id: LaneId,
    machine_id: MachineId,
) -> StoreResult<()> {
    exec(
        conn,
        "UPDATE tasks SET status = ?1, last_machine_id = ?2, waiting_reason = NULL
         WHERE lane_id = ?3 AND status = ?4",
        params![
            TaskStatus::Running.as_str(),
            machine_id.get(),
            lane_id.get(),
            TaskStatus::Queued.as_str()
        ],
    )
    .await?;
    Ok(())
}

/// [`SessionStore::commit_run`]: a running task with a pending decision
/// waits on you; one that recorded its result finishes unless a lead wake
/// is pending; otherwise it sleeps until an event
/// arrives, or is queued again if one already has. A task left sleeping
/// with nothing to wake it, neither a timer of its own nor a published
/// branch, carries [`UNWOKEN_REASON`], and its lead lane is told once per
/// run `run_id`.
///
/// [`SessionStore::commit_run`]: threadlane_core::store::SessionStore::commit_run
pub(crate) async fn on_run_committed(
    conn: &Connection,
    lane_id: LaneId,
    run_id: RunId,
    now: Timestamp,
) -> StoreResult<()> {
    let Some(task) = task_of_lane(conn, lane_id).await? else {
        return Ok(());
    };
    if task.status == TaskStatus::InReview {
        return task_review::finish_review(conn, &task, run_id, now).await;
    }
    if task.status != TaskStatus::Running || wait_on_decision(conn, &task).await? {
        return Ok(());
    }
    if task_review::submitted(conn, task.id, run_id).await? {
        return task_review::start_review(conn, &task, run_id, now).await;
    }
    if let Some(summary) = task
        .result
        .as_ref()
        .filter(|result| result["blocked"] == true)
        .map(|result| result["summary"].as_str().unwrap_or_default().to_owned())
    {
        // Nothing to review: the owner unblocks it, unless they or the lead
        // already left it more to do (#801).
        if more_work(conn, &task).await? {
            return requeue_after_result(conn, &task).await;
        }
        let reason = blocked_reason(&summary);
        return pause_for_owner(
            conn,
            &task,
            &reason,
            format!("blocked:{}", run_id.get()),
            json!({"blocked": true, "summary": summary}),
            now,
        )
        .await;
    }
    // A child can reopen after finish_task recorded the result. An open
    // child needs another result; a pending result could already be from
    // that new attempt. Neither can be covered by the submitted summary.
    let open_child = open_team_child(conn, &task).await?;
    let child_update = task.result.is_some()
        && task.origin == TaskOrigin::TeamRequest
        && query_opt(
            conn,
            "SELECT 1 FROM events WHERE lane_id = ?1 AND status = 'pending'
             AND source = ?2 AND kind = ?3 LIMIT 1",
            params![lane_id.get(), TASK_SOURCE, EventKind::TaskResult.as_str()],
            |row| Cols(row).i64(0),
        )
        .await?
        .is_some();
    if task.result.is_some() && (open_child.is_some() || child_update) {
        exec(
            conn,
            "UPDATE tasks SET result = NULL WHERE id = ?1",
            params![task.id.get()],
        )
        .await?;
    } else if task.result.is_some() {
        let wake = query_opt(
            conn,
            "SELECT 1 FROM events WHERE lane_id = ?1 AND status = 'pending' AND source = ?2 LIMIT 1",
            params![lane_id.get(), TASK_WAKE_SOURCE],
            |row| Cols(row).i64(0),
        )
        .await?;
        if wake.is_some() {
            return requeue_after_result(conn, &task).await;
        }
        let result = with_published(conn, &task).await?;
        exec(
            conn,
            "UPDATE tasks SET result = ?1 WHERE id = ?2",
            params![json_text(&result)?, task.id.get()],
        )
        .await?;
        let task = Task { result, ..task };
        return complete_result(conn, &task, run_id, now).await;
    }
    if pending_events(conn, lane_id).await? > 0 {
        return transition(conn, &task, TaskStatus::Queued).await;
    }
    transition(conn, &task, TaskStatus::Sleeping).await?;
    if let Some(child) = open_child {
        exec(
            conn,
            "UPDATE tasks SET waiting_reason = ?1 WHERE id = ?2",
            params![format!("Waiting for team child {child}"), task.id.get()],
        )
        .await?;
        return Ok(());
    }
    if will_wake(conn, &task).await? {
        return Ok(());
    }
    exec(
        conn,
        "UPDATE tasks SET waiting_reason = ?1 WHERE id = ?2",
        params![UNWOKEN_REASON, task.id.get()],
    )
    .await?;
    let payload = json!({
        "task_id": task.id,
        "task": task.id.to_string(),
        "title": task.title,
        "status": TaskStatus::Sleeping,
        "reason": UNWOKEN_REASON,
    });
    tell_lead(
        conn,
        &task,
        format!("unwoken:{}", run_id.get()),
        payload,
        now,
    )
    .await
}

/// [`TaskStore::left_unwoken`] on one connection.
async fn left_unwoken(conn: &Connection, lane_id: LaneId) -> StoreResult<bool> {
    let Some(task) = task_of_lane(conn, lane_id).await? else {
        return Ok(false);
    };
    Ok(task.status == TaskStatus::Running
        && task.result.is_none()
        && query_opt(
            conn,
            "SELECT 1 FROM task_reviews JOIN runs ON runs.id = submission_run
            WHERE task_id = ?1 AND state = 'submitted' AND runs.status = 'active'",
            params![task.id.get()],
            |row| Cols(row).i64(0),
        )
        .await?
        .is_none()
        && pending_decision(conn, lane_id).await?.is_none()
        && pending_events(conn, lane_id).await? == 0
        && !will_wake(conn, &task).await?)
}

/// [`SessionStore::fail_run`]: a running task is queued again, or fails when
/// its events died.
///
/// [`SessionStore::fail_run`]: threadlane_core::store::SessionStore::fail_run
/// `class` is the run's sanitized failure category (#934). `configuration`
/// is the run, when its backend refused the agent's setup:
/// a task that dies of it records a configuration failure as its result.
pub(crate) async fn on_run_failed(
    conn: &Connection,
    lane_id: LaneId,
    died: bool,
    error: &str,
    class: RunFailureClass,
    configuration: Option<&Run>,
    now: Timestamp,
) -> StoreResult<()> {
    let Some(task) = task_of_lane(conn, lane_id).await? else {
        return Ok(());
    };
    if task.status == TaskStatus::InReview && died {
        // The result stays the implementer's; a refused setup is kept on the
        // round, where the lead's retry_task finds it, and named in the reason.
        let reason = match configuration {
            Some(run) => {
                let failure = json!({
                    "configuration_failure": true,
                    "error": error,
                    "agent_id": run.agent_id,
                    "backend": run.backend,
                    "model": run.model,
                });
                exec(
                    conn,
                    "UPDATE task_reviews SET configuration_failure = ?2
                     WHERE task_id = ?1 AND state = 'pending'",
                    params![task.id.get(), json_text(&failure)?],
                )
                .await?;
                format!(
                    "Reviewer failed on its configuration (agent {}, backend {}, model {}): \
                     {error}. Once the setup is fixed, the lead can retry the review with \
                     retry_task, optionally on another Reviewer",
                    run.agent_id.map_or("none".to_owned(), |id| id.to_string()),
                    run.backend.map_or("none", |backend| backend.as_str()),
                    run.model.as_deref().unwrap_or("default"),
                )
            }
            None => format!("Reviewer failed: {error}"),
        };
        exec(
            conn,
            "UPDATE tasks SET waiting_reason = ?2 WHERE id = ?1",
            params![task.id.get(), reason.as_str()],
        )
        .await?;
        if let Some(run) = configuration
            && active_team_parent(conn, &task).await?.is_some()
        {
            tell_lead(
                conn,
                &task,
                format!("review-configuration:{}", run.id.get()),
                json!({
                    "task_id": task.id,
                    "task": task.id.to_string(),
                    "title": task.title,
                    "status": TaskStatus::InReview,
                    "blocked": true,
                    "configuration_failure": true,
                    "reason": reason,
                }),
                now,
            )
            .await?;
        }
        return Ok(());
    }
    if task.status != TaskStatus::Running {
        return Ok(());
    }
    if died {
        let mut result = match configuration {
            Some(run) => json!({
                "configuration_failure": true,
                "error": error,
                "agent_id": run.agent_id,
                "backend": run.backend,
                "model": run.model,
            }),
            // A setup that cannot work is kept on the task, so its record
            // says where it failed and why (#900).
            None if error.starts_with(SETUP_FAILED_ERROR) => {
                json!({ "setup_failure": true, "error": error })
            }
            None => match &task.result {
                Some(Json::Object(result)) => Json::Object(result.clone()),
                _ => json!({}),
            },
        };
        // The sanitized cause of the run that killed it, never the backend's
        // text, so the lead can choose a recovery (#934).
        result["failure_category"] = json!(class.category);
        result["retry_safe"] = json!(class.retry_safe);
        exec(
            conn,
            "UPDATE tasks SET result = ?1 WHERE id = ?2",
            params![json_text(&result)?, task.id.get()],
        )
        .await?;
        let task = existing_task(conn, task.id).await?;
        end_task(conn, &task, TaskStatus::Failed, Some(error), now).await
    } else if wait_on_decision(conn, &task).await? {
        Ok(())
    } else {
        transition(conn, &task, TaskStatus::Queued).await
    }
}

/// A lane's lease went away with a run in flight: its task is queued again,
/// or waits on you if the run asked something. When `abandoned` runs bring
/// the lane's streak of lease endings to a multiple of
/// [`MAX_LEASE_ENDINGS`], the task is paused for the owner instead, with one
/// warning to its lead lane (#792). `error` is why the lease ended.
pub(crate) async fn on_lane_reclaimed(
    conn: &Connection,
    lane_id: LaneId,
    abandoned: bool,
    error: &str,
    now: Timestamp,
) -> StoreResult<()> {
    let task = task_of_lane(conn, lane_id).await?;
    if let Some(task) = &task
        && task.status == TaskStatus::Running
        && wait_on_decision(conn, task).await?
    {
        return Ok(());
    }
    if abandoned
        && let Some(task) = &task
        && matches!(task.status, TaskStatus::Running | TaskStatus::InReview)
    {
        let endings = lease_endings(conn, lane_id).await?;
        if endings >= MAX_LEASE_ENDINGS && endings % MAX_LEASE_ENDINGS == 0 {
            return pause_for_lease_endings(conn, task, endings, error, now).await;
        }
        // A host that keeps going away is not retried at once each time (#953).
        crate::host_loss::back_off(conn, lane_id, endings, now).await?;
    }
    exec(
        conn,
        "UPDATE tasks SET status = ?1 WHERE lane_id = ?2 AND status = ?3",
        params![
            TaskStatus::Queued.as_str(),
            lane_id.get(),
            TaskStatus::Running.as_str()
        ],
    )
    .await?;
    Ok(())
}

/// How many of the lane's latest runs, newest first, were abandoned in a
/// row because their lease ended (#792).
pub(crate) async fn lease_endings(conn: &Connection, lane_id: LaneId) -> StoreResult<i64> {
    query_one(
        conn,
        "SELECT COUNT(*) FROM runs WHERE lane_id = ?1 AND id > COALESCE((
             SELECT MAX(id) FROM runs WHERE lane_id = ?1
               AND (status != 'abandoned' OR error IS NULL OR error NOT LIKE 'lease ended%')), 0)",
        params![lane_id.get()],
        |row| Cols(row).i64(0),
    )
    .await
}

/// Stops retrying `task` after `endings` lease endings in a row (#792): it
/// waits on you, and its lead lane is told once for this streak. A task in
/// review keeps its result and review; its lane is stopped, by a
/// [`LEASE_PAUSE_STOP`], until your message, or the lead's resume or wake,
/// lifts it (#1007).
async fn pause_for_lease_endings(
    conn: &Connection,
    task: &Task,
    endings: i64,
    error: &str,
    now: Timestamp,
) -> StoreResult<()> {
    let last = error.strip_prefix("lease ended: ").unwrap_or(error);
    let (kept, kept_work) = crate::host_loss::streak_summary(conn, task.lane_id).await?;
    let reason = format!(
        "{LEASE_PAUSE_REASON}{endings} runs in a row ended because their lease ended before \
         they finished; the last one's {last}. {kept}. Check the host and any long-running \
         step, then send the task a message to resume it, or cancel it"
    );
    let run: i64 = query_one(
        conn,
        "SELECT COALESCE(MAX(id), 0) FROM runs WHERE lane_id = ?1",
        params![task.lane_id.get()],
        |row| Cols(row).i64(0),
    )
    .await?;
    let key = format!("lease-pause:{}:{run}", task.id.get());
    // The pause holds the task now; a resume should not wait out a backoff
    // left by an earlier host loss (#953).
    exec(
        conn,
        "UPDATE lanes SET backoff_until = NULL WHERE id = ?1",
        params![task.lane_id.get()],
    )
    .await?;
    let extra = json!({
        "lease_endings": endings,
        "lease_end_reason": error,
        "kept_work": kept_work,
    });
    if task.status == TaskStatus::Running {
        return pause_for_owner(conn, task, &reason, key, extra, now).await;
    }
    // Recorded as a stop of its own, so the lead can lift it (#1007) while
    // your Stop stays yours.
    insert_event_in(
        conn,
        &NewEvent {
            project_id: task.project_id,
            lane_id: task.lane_id,
            source: LEASE_PAUSE_STOP.to_owned(),
            source_event_id: key.clone(),
            kind: EventKind::Stop,
            payload: json!({ "text": "Paused automatically: lease ended repeatedly." }),
            trust: Trust::System,
            requested: false,
            session_ref: None,
            decision_ref: None,
            reply_to_ref: None,
            received_at: now,
        },
    )
    .await?;
    exec(
        conn,
        "UPDATE lanes SET stopped = 1 WHERE id = ?1",
        params![task.lane_id.get()],
    )
    .await?;
    exec(
        conn,
        "UPDATE tasks SET waiting_reason = ?2 WHERE id = ?1",
        params![task.id.get(), reason.as_str()],
    )
    .await?;
    let mut payload = json!({
        "task_id": task.id,
        "task": task.id.to_string(),
        "title": task.title,
        "status": task.status,
        "reason": reason,
    });
    if let (Json::Object(payload), Json::Object(extra)) = (&mut payload, extra) {
        payload.extend(extra);
    }
    tell_lead(conn, task, key, payload, now).await
}

/// An event arrived in a lane: a sleeping task is queued again (Plan.md
/// §5.2), and so is one waiting on you once nothing is pending to answer.
pub(crate) async fn on_event_inserted(conn: &Connection, lane_id: LaneId) -> StoreResult<()> {
    exec(
        conn,
        "UPDATE tasks SET status = ?1, waiting_reason = NULL WHERE lane_id = ?2 AND status = ?3",
        params![
            TaskStatus::Queued.as_str(),
            lane_id.get(),
            TaskStatus::Sleeping.as_str()
        ],
    )
    .await?;
    // An owner pause (#801) ends only on an owner message or a lead wake,
    // not on any event, such as a stale follow-up timer.
    let paused = match task_of_lane(conn, lane_id).await? {
        Some(task) if is_owner_pause(&task) => !more_work(conn, &task).await?,
        _ => false,
    };
    if !paused && pending_decision(conn, lane_id).await?.is_none() {
        exec(
            conn,
            "UPDATE tasks SET status = ?1, waiting_reason = NULL WHERE lane_id = ?2 AND status = ?3",
            params![
                TaskStatus::Queued.as_str(),
                lane_id.get(),
                TaskStatus::WaitingOnYou.as_str()
            ],
        )
        .await?;
    }
    Ok(())
}

async fn dependency_wait_reason(conn: &Connection, id: TaskId) -> StoreResult<Option<String>> {
    let waiting_for: Vec<(TaskId, String)> = query_all(
        conn,
        "SELECT t.id, t.status FROM task_dependencies d JOIN tasks t ON t.id = d.depends_on
         WHERE d.task_id = ?1 AND t.status != ?2 ORDER BY t.id",
        params![id.get(), TaskStatus::Done.as_str()],
        |row| Ok((Cols(row).id(0)?, Cols(row).text(1)?)),
    )
    .await?;
    let mut blocked = Vec::new();
    let mut pending = Vec::new();
    for (id, status) in waiting_for {
        match status.as_str() {
            "failed" if is_configuration_failure(&existing_task(conn, id).await?) => {
                blocked.push(format!(
                    "{id} failed because the backend refused its agent's setup"
                ));
            }
            "failed" => blocked.push(format!("prerequisite {id} failed")),
            "cancelled" => blocked.push(format!("prerequisite {id} was cancelled")),
            _ => pending.push(id.to_string()),
        }
    }
    if !blocked.is_empty() {
        let mut reason = format!(
            "blocked: {}. Open Related to review your prerequisites",
            blocked.join("; ")
        );
        if !pending.is_empty() {
            reason.push_str(&format!(
                "; also waiting for {} to be done",
                pending.join(", ")
            ));
        }
        return Ok(Some(reason));
    }
    Ok((!pending.is_empty()).then(|| format!("waiting for {} to be done", pending.join(", "))))
}

/// Why the lane's task may not start now (Plan.md §5.2, §5.4 items 1 and 2;
/// a repository it names that its project does not register, #793), or
/// `None` if it may, or if the lane has no task. A limit of 0 is no
/// limit. Only tasks whose lane holds a live lease count as running.
async fn waiting_reason(
    conn: &Connection,
    task: &Task,
    now: Timestamp,
) -> StoreResult<Option<String>> {
    let (paused, project_limit) = query_one(
        conn,
        "SELECT paused, max_parallel_tasks FROM projects WHERE id = ?1",
        params![task.project_id.get()],
        |row| {
            let c = Cols(row);
            Ok((c.bool(0)?, c.i64(1)?))
        },
    )
    .await?;
    if paused {
        return Ok(Some("the project is paused".to_owned()));
    }
    if let Some(decision) = pending_decision(conn, task.lane_id).await? {
        return Ok(Some(waiting_on(decision)));
    }
    if let Some(reason) = dependency_wait_reason(conn, task.id).await? {
        return Ok(Some(reason));
    }
    let registered: Vec<RepositoryId> = query_all(
        conn,
        "SELECT id FROM repositories WHERE project_id = ?1",
        params![task.project_id.get()],
        |row| Cols(row).id(0),
    )
    .await?;
    let missing: Vec<String> = task
        .repositories
        .iter()
        .filter(|id| !registered.contains(id))
        .map(ToString::to_string)
        .collect();
    if !missing.is_empty() {
        return Ok(Some(format!(
            "{UNATTACHED_REPO_REASON}{}",
            missing.join(", ")
        )));
    }
    if project_limit > 0 {
        let running = query_one(
            conn,
            "SELECT COUNT(*) FROM tasks t JOIN lanes l ON l.id = t.lane_id
             WHERE t.project_id = ?1 AND t.id != ?2 AND l.lease_owner IS NOT NULL
               AND l.lease_expires_at > ?3 AND t.status NOT IN ('done', 'failed', 'cancelled')",
            params![task.project_id.get(), task.id.get(), now.as_millis()],
            |row| Cols(row).i64(0),
        )
        .await?;
        if running >= project_limit {
            return Ok(Some(format!(
                "the project already runs its limit of {project_limit} tasks at once"
            )));
        }
    }
    Ok(None)
}

/// [`BLOCKED_REASON`] if the agent working the lane has backends usable on
/// the machine but every one of them runs on an account cooling down
/// (Plan.md §5.4 item 4). When this space has a worker pool, no candidate
/// without a compatible logged-in backend may start worktree affinity.
async fn blocked(
    conn: &Connection,
    lane_id: LaneId,
    machine_id: MachineId,
    now: Timestamp,
) -> StoreResult<Option<String>> {
    // A task moved to another backend runs only there; its review does not.
    let preferred = query_opt(
        conn,
        "SELECT a.backends, (SELECT t.backend_override FROM tasks t WHERE t.lane_id = l.id
             AND NOT EXISTS (SELECT 1 FROM task_reviews r
                 WHERE r.task_id = t.id AND r.state = 'pending'))
         FROM lanes l JOIN agents a ON a.id = COALESCE(
             (SELECT reviewer FROM task_reviews WHERE task_id = l.task_id AND state = 'pending'),
             (SELECT agent_id FROM tasks WHERE lane_id = l.id),
             (SELECT agent_id FROM bindings WHERE project_id = l.project_id AND is_lead = 1))
         WHERE l.id = ?1",
        params![lane_id.get()],
        |row| {
            let c = Cols(row);
            Ok(match c.opt_parse::<BackendKind>(1)? {
                Some(moved) => vec![moved],
                None => c.de::<Vec<BackendKind>>(0)?,
            })
        },
    )
    .await?;
    let backends = query_opt(
        conn,
        "SELECT backends, EXISTS (SELECT 1 FROM worker_memberships WHERE source = 'app' AND project_id IS NULL)
         FROM machines WHERE id = ?1",
        params![machine_id.get()],
        |row| {
            let c = Cols(row);
            Ok((c.json(0)?, c.bool(1)?))
        },
    )
    .await?;
    let (Some(preferred), Some((backends, has_worker_pool))) = (preferred, backends) else {
        return Ok(None);
    };
    let cooling: Vec<String> = query_all(
        conn,
        "SELECT label FROM accounts WHERE cooldown_until > ?1",
        params![now.as_millis()],
        |row| Cols(row).text(0),
    )
    .await?;
    let wanted = |kind: &BackendKind| preferred.is_empty() || preferred.contains(kind);
    let usable = usable_backends(&backends).iter().any(wanted);
    if has_worker_pool && !usable {
        return Ok(Some(
            "Waiting for a machine with a compatible coding CLI login".into(),
        ));
    }
    let free = free_backends(&backends, machine_id, &cooling)
        .iter()
        .any(wanted);
    Ok((usable && !free).then(|| BLOCKED_REASON.to_owned()))
}

/// Whether the machine reported `gh` logged in.
async fn gh_login(conn: &Connection, machine_id: MachineId) -> StoreResult<bool> {
    Ok(query_opt(
        conn,
        "SELECT gh_login FROM machines WHERE id = ?1",
        params![machine_id.get()],
        |row| Cols(row).bool(0),
    )
    .await?
    .unwrap_or(false))
}

/// [`InboxStore::grant_lease`]: records why the lane's task may not start, or
/// clears the reason. Returns whether the lane may be granted.
///
/// [`InboxStore::grant_lease`]: threadlane_core::store::InboxStore::grant_lease
pub(crate) async fn check_eligible(
    conn: &Connection,
    lane_id: LaneId,
    machine_id: MachineId,
    now: Timestamp,
) -> StoreResult<(bool, bool)> {
    let task = task_of_lane(conn, lane_id).await?;
    let reason = match &task {
        Some(task) if task.status.is_terminal() => None,
        Some(task) if task.status == TaskStatus::InReview => {
            match task_review::pending_in(conn, task.id).await? {
                Some(review) if !review.revisions.is_empty() && review.machine != machine_id => {
                    return Ok((false, false));
                }
                Some(_) => match waiting_reason(conn, task, now).await? {
                    Some(reason) => Some(reason),
                    None => blocked(conn, lane_id, machine_id, now).await?,
                },
                None => Some("Waiting for a Reviewer".to_owned()),
            }
        }
        // Paused for you (#801): only a message or a lead wake, which queue
        // it again, lets it run.
        Some(task) if paused_for_owner(conn, lane_id).await? => Some(
            task.waiting_reason
                .clone()
                .unwrap_or_else(|| "waiting on you".to_owned()),
        ),
        Some(task) => match waiting_reason(conn, task, now).await? {
            None if !task.repositories.is_empty() && !gh_login(conn, machine_id).await? => {
                Some(NO_GH_REASON.to_owned())
            }
            None => blocked(conn, lane_id, machine_id, now).await?,
            reason => reason,
        },
        None => blocked(conn, lane_id, machine_id, now).await?,
    };
    // A task held by its own usage limit keeps saying when it resets.
    let reason = match (reason, &task) {
        (Some(bare), Some(task)) if bare == BLOCKED_REASON => Some(
            task.waiting_reason
                .clone()
                .filter(|held| held.starts_with(USAGE_LIMIT_HOLD))
                .unwrap_or(bare),
        ),
        (reason, _) => reason,
    };
    let changed = if let Some(task) = &task
        && task.waiting_reason != reason
    {
        exec(
            conn,
            "UPDATE tasks SET waiting_reason = ?1 WHERE lane_id = ?2",
            params![reason.as_deref(), lane_id.get()],
        )
        .await?
            > 0
    } else {
        false
    };
    Ok((reason.is_none(), changed))
}

/// Whether the task of `lane` is paused for you (#801): waiting on you with
/// no decision pending, so only a message or a lead wake, which queue it
/// again, lets it run.
async fn paused_for_owner(conn: &Connection, lane: LaneId) -> StoreResult<bool> {
    Ok(task_of_lane(conn, lane)
        .await?
        .is_some_and(|task| is_owner_pause(&task))
        && pending_decision(conn, lane).await?.is_none())
}

/// Whether `task` waits on you because it was paused for the owner (#801),
/// a blocked finish or a capped review loop, not on a decision.
fn is_owner_pause(task: &Task) -> bool {
    task.status == TaskStatus::WaitingOnYou
        && task.waiting_reason.as_deref().is_some_and(|reason| {
            reason.starts_with(BLOCKED_FINISH_REASON) || reason.starts_with(REVIEW_PAUSE_REASON)
        })
}

impl HubDb {
    /// Whether the task of `lane` is paused for you, so a lease it already
    /// holds must not start another run (#801).
    pub async fn task_paused_for_owner(&self, lane: LaneId) -> StoreResult<bool> {
        paused_for_owner(&self.db.reader()?, lane).await
    }

    /// Rechecks review eligibility if the Engineer handed over under an existing lease.
    pub async fn review_can_start(&self, lease: &Lease, now: Timestamp) -> StoreResult<bool> {
        let tx = self.db.begin().await?;
        check_lease(tx.conn(), lease).await?;
        let (allowed, changed) =
            check_eligible(tx.conn(), lease.lane_id, lease.machine_id, now).await?;
        if changed {
            tx.commit().await?;
        } else {
            tx.rollback().await?;
        }
        Ok(allowed)
    }

    /// Shows `reason` on the task of `lane` while it waits to run again,
    /// queued or in review (#796). The next grant rechecks and replaces it.
    pub async fn hold_lane_task(&self, lane: LaneId, reason: &str) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        hold_lane_task_in(tx.conn(), lane, reason).await?;
        tx.commit().await
    }

    /// How many of the runs of `lane` before `run`, newest first, failed at
    /// a usage limit in a row, counting at most `cap` (#796).
    pub async fn usage_limit_streak(&self, lane: LaneId, run: RunId, cap: u32) -> StoreResult<u32> {
        let streak = query_one(
            &self.db.reader()?,
            "SELECT COUNT(*) FROM (
                 SELECT 1 FROM runs WHERE lane_id = ?1 AND id > COALESCE((
                     SELECT MAX(id) FROM runs WHERE lane_id = ?1 AND id < ?2
                       AND (status != 'failed' OR error IS NULL OR error != ?3)), 0)
                   AND id < ?2
                 ORDER BY id DESC LIMIT ?4)",
            params![lane.get(), run.get(), USAGE_LIMIT_ERROR, i64::from(cap)],
            |row| Cols(row).i64(0),
        )
        .await?;
        Ok(u32::try_from(streak).unwrap_or(cap))
    }

    /// The backend task `id` was moved to while its agent's accounts were at
    /// their usage limit, if it was (#847).
    pub async fn task_backend_override(&self, id: TaskId) -> StoreResult<Option<BackendKind>> {
        Ok(query_opt(
            &self.db.reader()?,
            "SELECT backend_override FROM tasks WHERE id = ?1",
            params![id.get()],
            |row| Cols(row).opt_parse::<BackendKind>(0),
        )
        .await?
        .flatten())
    }

    /// The queued tasks whose latest run stopped at a usage limit, each with
    /// the first run of that streak, which names the pause (#847).
    pub async fn usage_paused_tasks(&self) -> StoreResult<Vec<(TaskId, RunId)>> {
        query_all(
            &self.db.reader()?,
            "SELECT t.id, (SELECT MIN(r.id) FROM runs r WHERE r.lane_id = t.lane_id
                     AND r.id > COALESCE((SELECT MAX(o.id) FROM runs o WHERE o.lane_id = t.lane_id
                         AND (o.status != 'failed' OR o.error IS NULL OR o.error != ?2)), 0))
             FROM tasks t
             WHERE t.status = ?1 AND EXISTS (SELECT 1 FROM runs r WHERE r.id = (
                     SELECT MAX(id) FROM runs WHERE lane_id = t.lane_id)
                 AND r.status = 'failed' AND r.error = ?2)",
            params![TaskStatus::Queued.as_str(), USAGE_LIMIT_ERROR],
            |row| Ok((Cols(row).id(0)?, Cols(row).id(1)?)),
        )
        .await
    }

    /// Tells the lead of `task` once per `key` that the task is paused at a
    /// usage limit while another backend could run it (#847). Returns
    /// whether the lead was told now.
    pub async fn offer_backend_switch(
        &self,
        task: &Task,
        key: String,
        payload: Json,
        now: Timestamp,
    ) -> StoreResult<bool> {
        let tx = self.db.begin().await?;
        let told = query_opt(
            tx.conn(),
            "SELECT 1 FROM events WHERE source = ?1 AND source_event_id = ?2",
            params![TASK_SOURCE, key.as_str()],
            |row| Cols(row).i64(0),
        )
        .await?
        .is_none();
        if told {
            tell_lead(tx.conn(), task, key, payload, now).await?;
        }
        tx.commit().await?;
        Ok(told)
    }

    /// The lead moves queued task `id`, paused because its agent's accounts
    /// are at their usage limit, to `backend`, where it runs until it ends
    /// (#847). Its session cannot move between backends, so the next run
    /// starts a fresh one and is told to continue from the worktree and the
    /// task's progress file. Repeating the call `call_key` moves it once.
    pub async fn lead_move_task_backend(
        &self,
        lease: &Lease,
        id: TaskId,
        backend: BackendKind,
        call_key: &str,
        now: Timestamp,
    ) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let task = existing_task(conn, id).await?;
        check_run_lease(conn, Some(lease), task.project_id).await?;
        if lead_call_done(conn, id, call_key).await? {
            tx.rollback().await?;
            return Ok(task);
        }
        if task.status != TaskStatus::Queued {
            return Err(StoreError::Conflict(format!(
                "task {id} is {}; only a queued task can move to another backend",
                task.status
            )));
        }
        exec(
            conn,
            "UPDATE tasks SET backend_override = ?1 WHERE id = ?2",
            params![backend.as_str(), id.get()],
        )
        .await?;
        insert_event_in(
            conn,
            &NewEvent {
                project_id: task.project_id,
                lane_id: task.lane_id,
                source: TASK_SOURCE.to_owned(),
                source_event_id: reassign_key(id, call_key),
                kind: EventKind::System,
                payload: json!({
                    "text": format!(
                        "The project lead moved {id} to {backend}, because the model account \
                         it ran on reached its usage limit. This is a new session: your earlier \
                         changes are still in the worktree and your notes are in the task's \
                         progress file. Read them and continue from where the last run \
                         stopped; do not start over."
                    ),
                    "call_key": call_key,
                    "backend": backend,
                }),
                trust: Trust::System,
                requested: task.origin.is_requested(),
                session_ref: None,
                decision_ref: None,
                reply_to_ref: None,
                received_at: now,
            },
        )
        .await?;
        let moved = existing_task(conn, id).await?;
        tx.commit().await?;
        Ok(moved)
    }

    /// Creates a task and records the space Lead's ask in the same transaction.
    pub async fn create_task_for_ask(
        &self,
        lease: Option<&Lease>,
        task: &NewTask,
        ask: Option<EventId>,
    ) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let created = insert_task_in(tx.conn(), lease, task, ask).await?;
        tx.commit().await?;
        Ok(created)
    }

    /// [`Self::create_task_for_ask`] for a subtask whose branch starts with
    /// `patches` (#790), stored in the same transaction, so the subtask
    /// never runs without them. A repeated call leaves the stored ones.
    pub async fn create_task_with_start(
        &self,
        lease: Option<&Lease>,
        task: &NewTask,
        ask: Option<EventId>,
        patches: &[StartPatch],
    ) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let created = insert_task_in(tx.conn(), lease, task, ask).await?;
        if !patches.is_empty() {
            exec(
                tx.conn(),
                "UPDATE tasks SET start_patches = ?1 WHERE id = ?2 AND start_patches = '[]'",
                params![json_text(patches)?, created.id.get()],
            )
            .await?;
        }
        tx.commit().await?;
        Ok(created)
    }

    /// The commits the task's branch starts with, handed over by the task
    /// that created it; empty for most tasks.
    pub async fn start_patches(&self, task: TaskId) -> StoreResult<Vec<StartPatch>> {
        Ok(query_opt(
            &self.db.reader()?,
            "SELECT start_patches FROM tasks WHERE id = ?1",
            params![task.get()],
            |row| Cols(row).de::<Vec<StartPatch>>(0),
        )
        .await?
        .unwrap_or_default())
    }
}

pub(crate) async fn insert_task_in(
    conn: &Connection,
    lease: Option<&Lease>,
    task: &NewTask,
    ask: Option<EventId>,
) -> StoreResult<Task> {
    if !matches!(task.status, TaskStatus::Proposed | TaskStatus::Queued) {
        return Err(StoreError::Invalid(format!(
            "a task starts proposed or queued, not {}",
            task.status
        )));
    }
    check_run_lease(conn, lease, task.project_id).await?;
    if let Some(call) = &task.created_by_call
        && let Some(existing) = task_by_call(conn, call).await?
    {
        return Ok(existing);
    }
    crate::org::require_active_project(conn, task.project_id).await?;
    if let Some(parent) = task.parent_task_id {
        let parent = existing_task(conn, parent).await?;
        if parent.origin == TaskOrigin::TeamRequest
            && (parent.status != TaskStatus::Running || parent.result.is_some())
        {
            return Err(StoreError::Conflict(
                "the team parent is not accepting new children".to_owned(),
            ));
        }
    }
    for other in task.depends_on.iter().chain(&task.parent_task_id) {
        let project = query_opt(
            conn,
            "SELECT project_id FROM tasks WHERE id = ?1",
            params![other.get()],
            |row| Cols(row).id::<ProjectId>(0),
        )
        .await?;
        if project != Some(task.project_id) {
            return Err(StoreError::Invalid(format!(
                "{other} is not a task of project {}",
                task.project_id
            )));
        }
    }
    let lane_id: LaneId = query_one(
        conn,
        concat!(
            "INSERT INTO lanes (id, project_id, kind) VALUES (",
            crate::db::next_id_sql!("lanes"),
            ", ?1, ?2) RETURNING id"
        ),
        params![task.project_id.get(), LaneKind::Task.as_str()],
        |row| Cols(row).id(0),
    )
    .await?;
    let id: TaskId = query_one(
            conn,
            concat!(
                "INSERT INTO tasks (id, project_id, lane_id, agent_id, title, goal, repositories,
                 parent_task_id, origin, status, priority, created_by_call, created_at, space_lead_event, playbooks)
             VALUES (",
                crate::db::next_id_sql!("tasks"),
                ", ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14) RETURNING id"
            ),
            params![
                task.project_id.get(),
                lane_id.get(),
                task.agent_id.get(),
                task.title.as_str(),
                task.goal.as_str(),
                json_text(&task.repositories)?,
                opt_raw(task.parent_task_id, |id| id.get()),
                task.origin.as_str(),
                task.status.as_str(),
                task.priority,
                task.created_by_call.as_deref(),
                task.created_at.as_millis(),
                opt_raw(ask, |id| id.get()),
                json_text(&task.playbooks)?,
            ],
            |row| Cols(row).id(0),
        )
        .await?;
    exec(
        conn,
        "UPDATE lanes SET task_id = ?1 WHERE id = ?2",
        params![id.get(), lane_id.get()],
    )
    .await?;
    for dependency in &task.depends_on {
        exec(
            conn,
            "INSERT INTO task_dependencies (task_id, depends_on) VALUES (?1, ?2)",
            params![id.get(), dependency.get()],
        )
        .await?;
    }
    let created = existing_task(conn, id).await?;
    let ended: Vec<TaskId> = query_all(
        conn,
        "SELECT t.id FROM task_dependencies d JOIN tasks t ON t.id = d.depends_on
             WHERE d.task_id = ?1 AND t.status IN ('failed', 'cancelled') ORDER BY t.id",
        params![id.get()],
        |row| Cols(row).id(0),
    )
    .await?;
    let mut ended_badly = None;
    for dependency in ended {
        // One that failed on configuration can still be retried: it waits, blocked.
        let dependency = existing_task(conn, dependency).await?;
        if !is_configuration_failure(&dependency) {
            ended_badly = Some((dependency.id, dependency.status));
            break;
        }
    }
    if let Some((dependency, status)) = ended_badly {
        // It could never start: cancel it as if it had been waiting.
        cancel_for_dependency(conn, created, dependency, status, task.created_at).await?;
    } else if created.status == TaskStatus::Queued {
        insert_start_event(conn, &created).await?;
    }
    existing_task(conn, id).await
}

impl HubDb {
    /// The lead retries task `id`, which failed on its agent's
    /// configuration, on `agent` or, with `None`, on the same agent; for a
    /// task in review whose Reviewer failed so, `agent` is the Reviewer.
    /// The run's `lease` must be current in the task's project; repeating
    /// the call `call_key` retries once and returns the task as it is.
    pub async fn lead_retry_task(
        &self,
        lease: &Lease,
        id: TaskId,
        agent: Option<AgentId>,
        call_key: &str,
        now: Timestamp,
    ) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let lead = LeadRetry {
            lease,
            agent,
            call_key,
        };
        let retried = retry_in(tx.conn(), id, Some(lead), now).await?;
        tx.commit().await?;
        Ok(retried)
    }

    /// The lead gives a queued task that has not started, such as one held
    /// by its agent's usage limit, to another agent of its project (#776).
    /// Repeating the call `call_key` reassigns once and returns the task as
    /// it is, even after the user has since chosen another agent.
    pub async fn lead_reassign_task(
        &self,
        lease: &Lease,
        id: TaskId,
        agent: AgentId,
        call_key: &str,
        now: Timestamp,
    ) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let task = existing_task(conn, id).await?;
        check_run_lease(conn, Some(lease), task.project_id).await?;
        let reassigned = reassign_in(conn, id, agent, Some((call_key, now))).await?;
        tx.commit().await?;
        Ok(reassigned)
    }

    /// Tasks in `project` whose backend refused their agent's setup and that
    /// nobody has retried yet: failed ones, and ones in review whose
    /// Reviewer's was refused, listed with that failure as their result;
    /// newest first. Scoped to one project because only that project's lead
    /// can retry them.
    pub async fn configuration_failures(&self, project: ProjectId) -> StoreResult<Vec<Task>> {
        let conn = self.db.reader()?;
        let reviews: Vec<(TaskId, Json)> = query_all(
            &conn,
            "SELECT t.id, r.configuration_failure FROM tasks t
             JOIN task_reviews r ON r.task_id = t.id AND r.state = 'pending'
             WHERE t.project_id = ?1 AND t.status = 'in_review'
             AND r.configuration_failure IS NOT NULL",
            params![project.get()],
            |row| Ok((Cols(row).id(0)?, Cols(row).json(1)?)),
        )
        .await?;
        let mut tasks = Vec::new();
        for (id, failure) in reviews {
            let task = existing_task(&conn, id).await?;
            tasks.push(Task {
                result: Some(failure),
                ..task
            });
        }
        // shortcut: matches the compact JSON this module writes; a JSON query if results ever get rewritten.
        let ids: Vec<TaskId> = query_all(
            &conn,
            "SELECT id FROM tasks WHERE project_id = ?1 AND status = 'failed'
             AND result LIKE '%\"configuration_failure\":true%' ORDER BY id DESC",
            params![project.get()],
            |row| Cols(row).id(0),
        )
        .await?;
        for id in ids {
            let task = existing_task(&conn, id).await?;
            if is_configuration_failure(&task) {
                tasks.push(task);
            }
        }
        tasks.sort_by_key(|task| std::cmp::Reverse(task.id));
        Ok(tasks)
    }

    /// Lists tasks for the supplied project membership, even if a project is archived concurrently.
    pub async fn tasks_for_projects(&self, projects: &[ProjectId]) -> StoreResult<Vec<Task>> {
        let ids = json_text(&json!(
            projects
                .iter()
                .map(|project| project.get())
                .collect::<Vec<_>>()
        ))?;
        self.tasks_with_dependencies(
            "project_id IN (SELECT value FROM json_each(?1))",
            params![ids],
        )
        .await
    }

    /// Running and in-review candidates across all projects.
    pub async fn running_tasks(&self) -> StoreResult<Vec<Task>> {
        self.tasks_with_dependencies("status IN ('running', 'in_review')", ())
            .await
    }

    /// Open (non-terminal) tasks across all projects.
    pub async fn open_tasks(&self) -> StoreResult<Vec<Task>> {
        self.tasks_with_dependencies("status NOT IN ('done', 'failed', 'cancelled')", ())
            .await
    }

    pub(crate) async fn tasks_with_dependencies(
        &self,
        filter: &str,
        values: impl turso::IntoParams + Send,
    ) -> StoreResult<Vec<Task>> {
        let conn = self.db.reader()?;
        let mut rows = conn
            .query(
                &format!(
                    "WITH selected AS (SELECT {TASK_FIELDS} FROM tasks WHERE {filter})
                      SELECT selected.*, d.depends_on
                      FROM selected LEFT JOIN task_dependencies d ON d.task_id = selected.id
                      ORDER BY selected.id, d.depends_on"
                ),
                values,
            )
            .await
            .map_err(crate::db::db_err)?;
        let mut tasks: Vec<Task> = Vec::new();
        while let Some(row) = rows.next().await.map_err(crate::db::db_err)? {
            let cols = Cols(&row);
            let id: TaskId = cols.id(0)?;
            let dependency = cols.opt_id(TASK_FIELD_COUNT)?;
            if let Some(task) = tasks.last_mut().filter(|task| task.id == id) {
                task.depends_on.extend(dependency);
            } else {
                tasks.push(decode_task(&row, dependency.into_iter().collect())?);
            }
        }
        Ok(tasks)
    }

    /// Reads one project page and its counts in a single database snapshot.
    /// With `recent_finished`, include only that many recent terminal tasks;
    /// an attempt with no result event sorts by task creation time instead.
    pub async fn task_list_page(
        &self,
        project: ProjectId,
        recent_finished: Option<usize>,
        offset: usize,
        limit: usize,
    ) -> StoreResult<TaskListPage> {
        let as_sql = |n| i64::try_from(n).unwrap_or(i64::MAX);
        let mut values = params![project.get(), as_sql(limit), as_sql(offset)];
        let (ctes, visible) = if let Some(recent) = recent_finished {
            values.extend(params![as_sql(recent), TASK_SOURCE]);
            // Match task_completion_times' current-attempt event lookup. The
            // recent cohort ranks by ending time; the page is still shown by ID.
            (
                format!(
                    "WITH terminal AS (
                    SELECT id, created_at FROM tasks
                    WHERE project_id = ?1 AND status IN ({TERMINAL})
                 ), attempts AS (
                    SELECT id, created_at, (
                        SELECT COUNT(*) FROM events WHERE source = ?5
                        AND source_event_id >= 'retry:' || terminal.id || ':'
                        AND source_event_id < 'retry:' || terminal.id || ';'
                    ) AS retries FROM terminal
                 ), recent AS (
                    SELECT attempts.id FROM attempts LEFT JOIN events
                    ON source = ?5 AND source_event_id = 'result:' || attempts.id ||
                       CASE WHEN retries = 0 THEN '' ELSE ':retry' || retries END
                    ORDER BY COALESCE(received_at, attempts.created_at) DESC, attempts.id DESC
                    LIMIT ?4
                 ), counts AS (
                    SELECT MAX((SELECT COUNT(*) FROM terminal) - ?4, 0) AS hidden,
                           COUNT(*) AS total FROM tasks WHERE project_id = ?1
                 )"
                ),
                format!("AND (status NOT IN ({TERMINAL}) OR id IN (SELECT id FROM recent))"),
            )
        } else {
            (
                "WITH counts AS (
                SELECT 0 AS hidden, COUNT(*) AS total FROM tasks WHERE project_id = ?1
            )"
                .to_owned(),
                String::new(),
            )
        };
        let conn = self.db.reader()?;
        let mut rows = conn
            .query(
                &format!(
                    "{ctes}, page_ids AS (
                    SELECT id FROM tasks WHERE project_id = ?1 {visible}
                    ORDER BY id LIMIT ?2 OFFSET ?3
                ), page AS (
                    SELECT {TASK_FIELDS} FROM tasks WHERE id IN (SELECT id FROM page_ids)
                )
                SELECT page.*, d.depends_on, counts.total - counts.hidden, counts.hidden
                FROM counts LEFT JOIN page ON TRUE
                LEFT JOIN task_dependencies d ON d.task_id = page.id
                ORDER BY page.id, d.depends_on"
                ),
                values,
            )
            .await
            .map_err(crate::db::db_err)?;
        let mut result = TaskListPage {
            tasks: Vec::new(),
            total: 0,
            hidden_finished: 0,
        };
        while let Some(row) = rows.next().await.map_err(crate::db::db_err)? {
            let cols = Cols(&row);
            result.total = usize::try_from(cols.i64(TASK_FIELD_COUNT + 1)?).unwrap_or(usize::MAX);
            result.hidden_finished =
                usize::try_from(cols.i64(TASK_FIELD_COUNT + 2)?).unwrap_or(usize::MAX);
            let Some(id): Option<TaskId> = cols.opt_id(0)? else {
                break;
            };
            let dependency = cols.opt_id(TASK_FIELD_COUNT)?;
            if let Some(task) = result.tasks.last_mut().filter(|task| task.id == id) {
                task.depends_on.extend(dependency);
            } else {
                result
                    .tasks
                    .push(decode_task(&row, dependency.into_iter().collect())?);
            }
        }
        Ok(result)
    }

    /// Completion time of the current attempt for each supplied task.
    pub async fn task_completion_times(
        &self,
        tasks: &[TaskId],
    ) -> StoreResult<HashMap<TaskId, Timestamp>> {
        if tasks.is_empty() {
            return Ok(HashMap::new());
        }
        let conn = self.db.reader()?;
        let ids = json_text(&json!(
            tasks.iter().map(|task| task.get()).collect::<Vec<_>>()
        ))?;
        // The retry key's ':' delimiter sorts immediately before ';', bounding the indexed prefix.
        let times = query_all(
            &conn,
            "WITH attempts AS (
                SELECT ids.value AS task_id, (
                    SELECT COUNT(*) FROM events
                    WHERE source = ?1
                    AND source_event_id >= 'retry:' || ids.value || ':'
                    AND source_event_id <  'retry:' || ids.value || ';'
                ) AS retries
                FROM json_each(?2) ids
             )
             SELECT task_id, received_at FROM attempts JOIN events
             ON source = ?1 AND source_event_id = 'result:' || task_id ||
                CASE WHEN retries = 0 THEN '' ELSE ':retry' || retries END",
            params![TASK_SOURCE, ids],
            |row| Ok((Cols(row).id(0)?, Cols(row).ts(1)?)),
        )
        .await?;
        Ok(times.into_iter().collect())
    }
}

#[async_trait]
impl TaskStore for HubDb {
    async fn create_task(&self, lease: Option<&Lease>, task: &NewTask) -> StoreResult<Task> {
        self.create_task_for_ask(lease, task, None).await
    }

    async fn left_unwoken(&self, lane_id: LaneId) -> StoreResult<bool> {
        let conn = self.db.reader()?;
        left_unwoken(&conn, lane_id).await
    }

    async fn task(&self, id: TaskId) -> StoreResult<Option<Task>> {
        let conn = self.db.reader()?;
        task_in(&conn, "id = ?1", id.get().into()).await
    }

    async fn task_completed_at(&self, id: TaskId) -> StoreResult<Option<Timestamp>> {
        Ok(self.task_completion_times(&[id]).await?.remove(&id))
    }

    async fn tasks(&self, project_id: ProjectId) -> StoreResult<Vec<Task>> {
        self.tasks_with_dependencies("project_id = ?1", params![project_id.get()])
            .await
    }

    async fn update_task(
        &self,
        lease: Option<&Lease>,
        id: TaskId,
        update: TaskUpdate<'_>,
    ) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let mut task = existing_task(conn, id).await?;
        check_run_lease(conn, lease, task.project_id).await?;
        // A finished task's pull request still collects reviews, so a wake
        // reopens it: the agent that did the work fixes what they find.
        let reopen = task.status == TaskStatus::Done && update.wake.is_some();
        // An ended task keeps its work as it is; only how it reads and
        // ranks can change (#914).
        if task.status.is_terminal() && !reopen {
            let attaches = update
                .repositories
                .iter()
                .any(|repository| !task.repositories.contains(repository));
            if attaches
                || update.wake.is_some()
                || update.depends_on.is_some()
                || update.remove_dependency.is_some()
            {
                return Err(StoreError::Conflict(format!(
                    "task {id} is {}; only its title, goal and priority can change",
                    task.status
                )));
            }
        }
        if let Some(dependency) = update.remove_dependency {
            if update.depends_on.is_some() || !task.depends_on.contains(&dependency) {
                return Err(StoreError::Conflict(format!(
                    "task {id} no longer waits for {dependency}"
                )));
            }
            let prerequisite = existing_task(conn, dependency).await?;
            if !matches!(
                prerequisite.status,
                TaskStatus::Failed | TaskStatus::Cancelled
            ) {
                return Err(StoreError::Conflict(format!(
                    "prerequisite {dependency} is no longer blocked"
                )));
            }
            let remaining: Vec<_> = task
                .depends_on
                .iter()
                .copied()
                .filter(|&other| other != dependency)
                .collect();
            set_dependencies(conn, &task, &remaining).await?;
        } else if let Some(depends_on) = update.depends_on {
            set_dependencies(conn, &task, depends_on).await?;
        }
        // The same call, repeated after the task finished again, reopens nothing.
        if reopen
            && let Some(wake) = &update.wake
            && retried_by(conn, id, &wake.call_key).await?
        {
            return Ok(task);
        }
        for repository in update.repositories {
            if task.repositories.contains(repository) {
                continue;
            }
            let registered = query_opt(
                conn,
                "SELECT 1 FROM repositories WHERE project_id = ?1 AND id = ?2",
                params![task.project_id.get(), repository.get()],
                |row| Cols(row).i64(0),
            )
            .await?;
            if registered.is_none() {
                return Err(StoreError::Invalid(format!(
                    "repository {repository} is not registered in this task's project"
                )));
            }
            task.repositories.push(*repository);
        }
        exec(
            conn,
            "UPDATE tasks SET title = ?1, goal = ?2, priority = ?3, repositories = ?4,
                publication_blocker = CASE WHEN ?4 = '[]' THEN publication_blocker END
             WHERE id = ?5",
            params![
                update.title.unwrap_or(&task.title),
                update.goal.unwrap_or(&task.goal),
                update.priority.unwrap_or(task.priority),
                json_text(&task.repositories)?,
                id.get()
            ],
        )
        .await?;
        if let Some(wake) = &update.wake
            && reopen
        {
            exec(
                conn,
                "UPDATE tasks SET status = ?1, waiting_reason = NULL, result = NULL, archived_at = NULL
         WHERE id = ?2",
                params![TaskStatus::Queued.as_str(), id.get()],
            )
            .await?;
            // Counted as a retry, so the lead hears how this attempt ends too.
            let attempt = retries(conn, id).await? + 1;
            insert_event_in(
                conn,
                &NewEvent {
                    project_id: task.project_id,
                    lane_id: task.lane_id,
                    source: TASK_SOURCE.to_owned(),
                    source_event_id: format!("retry:{}:{attempt}", id.get()),
                    kind: EventKind::System,
                    payload: json!({
                        "text": format!(
                            "The project lead reopened {id} after it finished. Your earlier \
                             work is committed on the task branch. Continue from it; do not \
                             start over. Finish the task again when the new work is done."
                        ),
                        "call_key": wake.call_key,
                    }),
                    trust: Trust::System,
                    requested: task.origin.is_requested() || wake.requested,
                    session_ref: None,
                    decision_ref: None,
                    reply_to_ref: None,
                    received_at: wake.at,
                },
            )
            .await?;
        }
        if let Some(wake) = update.wake {
            let inserted = insert_event_in(
                conn,
                &NewEvent {
                    project_id: task.project_id,
                    lane_id: task.lane_id,
                    source: TASK_WAKE_SOURCE.to_owned(),
                    source_event_id: format!("{id}:{}", wake.call_key),
                    kind: EventKind::System,
                    payload: json!({"text": wake.instruction}),
                    trust: Trust::System,
                    requested: task.origin.is_requested() || wake.requested,
                    session_ref: None,
                    decision_ref: None,
                    reply_to_ref: None,
                    received_at: wake.at,
                },
            )
            .await?;
            // A new lead wake lifts a stop made automatically after lost-host
            // runs (#1007), never your Stop or the lead's own (resumed
            // explicitly). A replayed wake lifts nothing: a pause made since
            // the first one is not the pause it was sent for.
            if matches!(inserted, Inserted::New(_)) && !task.status.is_terminal() {
                exec(
                    conn,
                    "UPDATE lanes SET stopped = 0, backoff_until = NULL
                     WHERE id = ?1 AND stopped = 1
                       AND (SELECT source FROM events WHERE lane_id = ?1 AND kind = 'stop'
                            ORDER BY id DESC LIMIT 1) = ?2",
                    params![task.lane_id.get(), LEASE_PAUSE_STOP],
                )
                .await?;
            }
        }
        let updated = existing_task(conn, id).await?;
        tx.commit().await?;
        Ok(updated)
    }

    async fn add_task_playbooks(&self, task_id: TaskId, playbooks: &[String]) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let task = add_playbooks_in(tx.conn(), task_id, playbooks).await?;
        tx.commit().await?;
        Ok(task)
    }

    async fn insert_task_message(
        &self,
        event: &NewEvent,
        task_id: TaskId,
        playbooks: &[String],
    ) -> StoreResult<Inserted> {
        let tx = self.db.begin().await?;
        let task = existing_task(tx.conn(), task_id).await?;
        if task.status.is_terminal() {
            // Only the same immutable message to this task can recover its
            // receipt; a reused ID from another lane is not this task's send.
            let receipt: Option<(EventId, Json)> = query_opt(
                tx.conn(),
                "SELECT id, payload FROM events
                  WHERE source = ?1 AND source_event_id = ?2 AND lane_id = ?3 AND kind = ?4",
                params![
                    event.source.as_str(),
                    event.source_event_id.as_str(),
                    task.lane_id.get(),
                    event.kind.as_str(),
                ],
                |row| Ok((Cols(row).id(0)?, Cols(row).json(1)?)),
            )
            .await?;
            if let Some((id, payload)) = receipt
                && payload == event.payload
            {
                tx.commit().await?;
                return Ok(Inserted::Duplicate(id));
            }
            return Err(StoreError::Invalid(format!(
                "task {} has ended ({}); tell the lead instead",
                task.id, task.status
            )));
        }
        let inserted = insert_event_in(tx.conn(), event).await?;
        if matches!(inserted, Inserted::New(_)) && !playbooks.is_empty() {
            add_playbooks_in(tx.conn(), task_id, playbooks).await?;
        }
        tx.commit().await?;
        Ok(inserted)
    }

    async fn cancel_task(
        &self,
        lease: Option<&Lease>,
        id: TaskId,
        now: Timestamp,
    ) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let task = existing_task(conn, id).await?;
        check_run_lease(conn, lease, task.project_id).await?;
        if task.status == TaskStatus::Cancelled {
            return Ok(task);
        }
        end_task(conn, &task, TaskStatus::Cancelled, None, now).await?;
        let cancelled = existing_task(conn, id).await?;
        tx.commit().await?;
        Ok(cancelled)
    }

    async fn retry_task(&self, id: TaskId, now: Timestamp) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let retried = retry_in(tx.conn(), id, None, now).await?;
        tx.commit().await?;
        Ok(retried)
    }

    async fn reassign_task(&self, id: TaskId, agent: AgentId) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let reassigned = reassign_in(tx.conn(), id, agent, None).await?;
        tx.commit().await?;
        Ok(reassigned)
    }

    async fn finish_task(&self, lease: &Lease, result: &Json) -> StoreResult<Task> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        check_lease(conn, lease).await?;
        let task = task_of_lane(conn, lease.lane_id)
            .await?
            .ok_or_else(|| StoreError::Invalid(format!("lane {} has no task", lease.lane_id)))?;
        if task.status != TaskStatus::Running {
            return Err(StoreError::Conflict(format!(
                "task {} is {}, not running",
                task.id, task.status
            )));
        }
        if task.origin == TaskOrigin::TeamRequest && result["blocked"] != true {
            if let Some(child) = open_team_child(conn, &task).await? {
                return Err(StoreError::Conflict(format!(
                    "team task {} still has an open child ({child})",
                    task.id
                )));
            }
            let child_count = query_one(
                conn,
                "SELECT COUNT(*) FROM tasks WHERE parent_task_id = ?1",
                params![task.id.get()],
                |row| Cols(row).i64(0),
            )
            .await?;
            if child_count == 0
                && query_opt(
                    conn,
                    "SELECT 1 FROM events WHERE lane_id = ?1 AND source = ?2
                     AND kind = ?3 AND trust = ?4 LIMIT 1",
                    params![
                        task.lane_id.get(),
                        REUSED_TEAM_REVIEW,
                        EventKind::System.as_str(),
                        Trust::System.as_str()
                    ],
                    |row| Cols(row).i64(0),
                )
                .await?
                .is_none()
            {
                return Err(StoreError::Conflict(
                    "delegate to at least one specialist or reuse a committed PR review before finishing a team task".to_owned(),
                ));
            }
        }
        let progress = progress_path(task.project_id, task.id);
        if live_in(conn, &progress).await?.is_none() {
            return Err(StoreError::Invalid(format!(
                "{progress} does not exist: write the task's progress file, what was done and \
                 what is left, before finishing it"
            )));
        }
        exec(
            conn,
            "UPDATE tasks SET result = ?1 WHERE id = ?2",
            params![json_text(result)?, task.id.get()],
        )
        .await?;
        let finished = existing_task(conn, task.id).await?;
        tx.commit().await?;
        Ok(finished)
    }

    async fn count_merge_refusal(&self, lease: &Lease, limit: i64) -> StoreResult<bool> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        check_lease(conn, lease).await?;
        let task = task_of_lane(conn, lease.lane_id)
            .await?
            .ok_or_else(|| StoreError::Invalid(format!("lane {} has no task", lease.lane_id)))?;
        let counted = query_one(
            conn,
            "SELECT merge_refusals FROM tasks WHERE id = ?1",
            params![task.id.get()],
            |row| Cols(row).i64(0),
        )
        .await?;
        if counted >= limit {
            return Ok(false);
        }
        exec(
            conn,
            "UPDATE tasks SET merge_refusals = merge_refusals + 1 WHERE id = ?1",
            params![task.id.get()],
        )
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    async fn space_lead_ask(&self, id: TaskId) -> StoreResult<Option<EventId>> {
        let conn = self.db.reader()?;
        let ask: Option<Option<EventId>> = query_opt(
            &conn,
            "SELECT space_lead_event FROM tasks WHERE id = ?1",
            params![id.get()],
            |row| Cols(row).opt_id(0),
        )
        .await?;
        Ok(ask.flatten())
    }

    async fn set_task_status(
        &self,
        id: TaskId,
        status: TaskStatus,
        waiting_reason: Option<&str>,
    ) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        let conn = tx.conn();
        let task = existing_task(conn, id).await?;
        if status.is_terminal() {
            end_task(conn, &task, status, None, self.now()).await?;
        } else {
            crate::org::require_active_project(conn, task.project_id).await?;
            transition(conn, &task, status).await?;
        }
        exec(
            conn,
            "UPDATE tasks SET waiting_reason = ?1 WHERE id = ?2",
            params![waiting_reason, id.get()],
        )
        .await?;
        if task.status == TaskStatus::Proposed && status == TaskStatus::Queued {
            insert_start_event(conn, &task).await?;
        }
        tx.commit().await
    }

    async fn block_publication(&self, id: TaskId, reason: &str) -> StoreResult<()> {
        let tx = self.db.begin().await?;
        exec(
            tx.conn(),
            "UPDATE tasks SET publication_blocker = ?1 WHERE id = ?2 AND repositories = '[]'",
            params![reason, id.get()],
        )
        .await?;
        tx.commit().await
    }
}

/// Merges `playbooks` onto the task inside the caller's transaction, keeping
/// order and skipping ones it has.
async fn add_playbooks_in(
    conn: &Connection,
    task_id: TaskId,
    playbooks: &[String],
) -> StoreResult<Task> {
    let mut task = existing_task(conn, task_id).await?;
    let mut changed = false;
    for slug in playbooks {
        if !task.playbooks.contains(slug) {
            task.playbooks.push(slug.clone());
            changed = true;
        }
    }
    if changed {
        exec(
            conn,
            "UPDATE tasks SET playbooks = ?1 WHERE id = ?2",
            params![json_text(&task.playbooks)?, task_id.get()],
        )
        .await?;
    }
    Ok(task)
}

pub(crate) async fn hold_lane_task_in(
    conn: &Connection,
    lane: LaneId,
    reason: &str,
) -> StoreResult<()> {
    exec(
        conn,
        "UPDATE tasks SET waiting_reason = ?1
             WHERE lane_id = ?2 AND status IN (?3, ?4) AND waiting_reason IS NOT ?1",
        params![
            reason,
            lane.get(),
            TaskStatus::Queued.as_str(),
            TaskStatus::InReview.as_str()
        ],
    )
    .await?;
    Ok(())
}
