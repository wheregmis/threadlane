//! The lead's task housekeeping (#914): stopping and resuming tasks,
//! archiving and unarchiving them, deleting them, and cleaning up ended
//! ones. Each acts on a batch and reports, per task, what it changed and
//! what it skipped and why. Stopping and archiving are reversible, so they
//! run at once; deleting and cleaning up always ask you first, and the hub
//! performs them once you approve. Only a task that has ended, with nothing
//! running on it, is ever archived or deleted.

use std::fmt::Write as _;
use std::time::Duration;

use serde_json::{Map, Value as Json, json};
use threadlane_core::github::normalize_remote;
use threadlane_core::ids::{ProjectId, TaskId};
use threadlane_core::link::HubMessage;
use threadlane_core::model::{Decision, Lane, Task, TaskStatus};
use threadlane_core::runtime::WakeTarget;
use threadlane_core::store::{OrgStore, SessionStore, TaskStore};
use threadlane_core::time::Timestamp;
use threadlane_core::tools::{Tier, ToolContext, ToolDefinition, ToolError};
use threadlane_store::{HubDb, LEASE_PAUSE_REASON, LEASE_PAUSE_STOP, LaneStop, TaskCleanupFilter};

use super::{HubTools, effect_key, fields, invalid, task_ref};
use crate::error::tool_error;
use crate::publish::Proposal;

/// The lead stops a task's lane without cancelling it, or resumes it.
pub const STOP_TASK: &str = "stop_task";
/// The lead archives ended tasks, or unarchives them.
pub const ARCHIVE_TASKS: &str = "archive_tasks";
/// The lead deletes ended tasks, once you approve.
pub const DELETE_TASKS: &str = "delete_tasks";
/// The lead archives or deletes ended tasks by status and age, once you
/// approve.
pub const CLEANUP_TASKS: &str = "cleanup_tasks";

/// The source of a stop the project lead made, which only it resumes.
const LEAD_STOP: &str = "lead_stop";

/// The most tasks one call names.
pub(crate) const MAX_BATCH: usize = 50;
/// The most tasks one cleanup takes, and how many it takes by default.
const MAX_CLEANUP: usize = 100;
const DEFAULT_CLEANUP: usize = 50;
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// Whether `tool` always asks you, in every mode, and is performed by the
/// hub once you approve: it cannot be undone or acts on many tasks at once.
pub(crate) fn always_asks(tool: &str) -> bool {
    matches!(tool, DELETE_TASKS | CLEANUP_TASKS)
}

/// The definitions, in the order they are offered.
pub(crate) fn definitions() -> Vec<ToolDefinition> {
    let task_ids = json!({
        "type": "array",
        "items": { "type": "string", "description": "A task id, for example T-0042." },
        "minItems": 1,
        "maxItems": MAX_BATCH,
        "description": "The tasks to act on."
    });
    let define = |name: &str, description: &str, tier: Tier, schema: Json| ToolDefinition {
        name: name.to_owned(),
        description: description.to_owned(),
        input_schema: schema,
        tier,
        safe_to_repeat: true,
    };
    vec![
        define(
            STOP_TASK,
            "Stop tasks without cancelling them: a running task's run is interrupted, its \
             work and pending messages are kept, and it starts no run until resumed. Pass \
             resume true to resume tasks you stopped, or ones paused automatically after \
             repeated lost-host runs; a task the user stopped is theirs to resume. Reports \
             what it changed and skipped.",
            Tier::Local,
            json!({
                "type": "object",
                "properties": {
                    "task_ids": task_ids.clone(),
                    "resume": { "type": "boolean", "description": "Resume instead of stop." }
                },
                "required": ["task_ids"],
                "additionalProperties": false
            }),
        ),
        define(
            ARCHIVE_TASKS,
            "Archive done, failed or cancelled tasks: they leave the board and task lists but \
             stay readable, and nothing is deleted. Pass archived false to unarchive them. A \
             task still running is skipped. Reports what it changed and skipped.",
            Tier::Local,
            json!({
                "type": "object",
                "properties": {
                    "task_ids": task_ids.clone(),
                    "archived": {
                        "type": "boolean",
                        "description": "false to unarchive; defaults to true."
                    }
                },
                "required": ["task_ids"],
                "additionalProperties": false
            }),
        ),
        define(
            DELETE_TASKS,
            "Delete done, failed or cancelled tasks for good: their records, sessions and \
             worktrees (a worktree with unsaved changes is kept). The user is always asked \
             first and shown the tasks that wait for each, its pull requests, and work never \
             pushed; the call returns \"waiting on you\", and you must then end your turn. A \
             task still running, or one an unfinished task waits for, is skipped. Prefer \
             archive_tasks, which can be undone.",
            Tier::SharedHardToUndo,
            json!({
                "type": "object",
                "properties": { "task_ids": task_ids },
                "required": ["task_ids"],
                "additionalProperties": false
            }),
        ),
        define(
            CLEANUP_TASKS,
            "Archive or delete this project's ended tasks in bulk, optionally only those with \
             the statuses given or that ended more than older_than_days ago, oldest first. \
             The user is always asked first and shown the tasks it takes; the call returns \
             \"waiting on you\", and you must then end your turn. Only the tasks shown are \
             taken; a task with an active run never is.",
            Tier::SharedHardToUndo,
            json!({
                "type": "object",
                "properties": {
                    "action": {
                        "type": "string",
                        "enum": ["archive", "delete"],
                        "description": "archive hides them and can be undone; delete removes them."
                    },
                    "statuses": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["done", "failed", "cancelled"] },
                        "description": "Only tasks that ended so; defaults to all three."
                    },
                    "older_than_days": {
                        "type": "integer",
                        "minimum": 0,
                        "description": "Only tasks that ended more than this many days ago."
                    },
                    "limit": {
                        "type": "integer",
                        "minimum": 1,
                        "maximum": MAX_CLEANUP,
                        "description": "The most tasks taken; defaults to 50."
                    }
                },
                "required": ["action"],
                "additionalProperties": false
            }),
        ),
    ]
}

/// The tasks the lead named, each once, in order: 1 to `MAX_BATCH` of them.
fn task_ids(object: &Map<String, Json>) -> Result<Vec<TaskId>, ToolError> {
    listed_ids(object.get("task_ids"), MAX_BATCH)
}

/// The tasks in `list`, each once, in order: 1 to `max` of them. A cleanup
/// card may list up to `MAX_CLEANUP` tasks, more than the lead may name.
fn listed_ids(list: Option<&Json>, max: usize) -> Result<Vec<TaskId>, ToolError> {
    let Some(Json::Array(items)) = list else {
        return Err(invalid("task_ids must be a list of task ids"));
    };
    if items.is_empty() || items.len() > max {
        return Err(ToolError::InvalidArguments(format!(
            "name 1 to {max} tasks in task_ids"
        )));
    }
    let mut ids: Vec<TaskId> = Vec::with_capacity(items.len());
    for item in items {
        let id = task_ref(item)?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

fn flag(object: &Map<String, Json>, name: &str, default: bool) -> Result<bool, ToolError> {
    match object.get(name) {
        None | Some(Json::Null) => Ok(default),
        Some(Json::Bool(value)) => Ok(*value),
        Some(_) => Err(ToolError::InvalidArguments(format!(
            "{name} must be true or false"
        ))),
    }
}

/// What one batch call did: each task changed, and each skipped with why.
#[derive(Debug, Default)]
struct Outcome {
    changed: Vec<Json>,
    skipped: Vec<Json>,
}

impl Outcome {
    fn change(&mut self, task: &Task, extra: Json) {
        let mut entry = json!({ "task_id": task.id.to_string(), "title": task.title });
        if let (Some(entry), Json::Object(extra)) = (entry.as_object_mut(), extra) {
            entry.extend(extra);
        }
        self.changed.push(entry);
    }

    fn skip(&mut self, id: TaskId, reason: impl Into<String>) {
        self.skipped
            .push(json!({ "task_id": id.to_string(), "reason": reason.into() }));
    }

    /// The call's result, with a one-line summary: `done` is what happened
    /// to each changed task, as "archived".
    fn into_json(self, done: &str) -> Json {
        let ids = |entries: &[Json]| {
            entries
                .iter()
                .filter_map(|entry| entry["task_id"].as_str())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut summary = if self.changed.is_empty() {
            format!("No task was {done}.")
        } else {
            format!(
                "{} {} {done}: {}.",
                self.changed.len(),
                if self.changed.len() == 1 {
                    "task was"
                } else {
                    "tasks were"
                },
                ids(&self.changed)
            )
        };
        if !self.skipped.is_empty() {
            let _ = write!(
                summary,
                " {} skipped: {}.",
                self.skipped.len(),
                ids(&self.skipped)
            );
        }
        json!({ "summary": summary, "changed": self.changed, "skipped": self.skipped })
    }
}

/// The project's task `id`, or why it is skipped.
async fn project_task(
    db: &HubDb,
    project: ProjectId,
    id: TaskId,
) -> Result<Option<Task>, ToolError> {
    Ok(db
        .task(id)
        .await
        .map_err(tool_error)?
        .filter(|task| task.project_id == project))
}

impl HubTools {
    /// [`STOP_TASK`]: stops or resumes each task's lane, as your Stop does.
    pub(super) async fn stop_tasks(
        &self,
        context: &ToolContext,
        arguments: &Json,
    ) -> Result<Json, ToolError> {
        let object = fields(arguments, &["task_ids", "resume"])?;
        let ids = task_ids(object)?;
        let resume = flag(object, "resume", false)?;
        let run = self.run(context).await?;
        let key = effect_key(context, &run, STOP_TASK, arguments);
        let mut outcome = Outcome::default();
        for id in ids {
            let Some(task) = project_task(&self.db, context.project_id, id).await? else {
                outcome.skip(id, "no such task in this project");
                continue;
            };
            if resume {
                // Only a stop the lead made, or one made automatically after
                // lost-host runs (#1007), is lifted, checked as it is lifted:
                // your Stop, even one made after the lead's, is yours to
                // lift, from the app.
                // A replay of this call is acknowledged without lifting a
                // stop made since.
                if self
                    .db
                    .resume_lane_once(
                        task.lane_id,
                        &[LEAD_STOP, LEASE_PAUSE_STOP],
                        format!("{key}:{id}"),
                        self.clock.now(),
                    )
                    .await
                    .map_err(tool_error)?
                {
                    self.waker.wake(WakeTarget::Lane(task.lane_id));
                    outcome.change(&task, json!({ "status": task.status }));
                } else if self
                    .db
                    .lane_stopped(task.lane_id)
                    .await
                    .map_err(tool_error)?
                {
                    outcome.skip(
                        id,
                        "the user stopped it; only they can resume it, from the app",
                    );
                } else if task.status == TaskStatus::WaitingOnYou
                    && task
                        .waiting_reason
                        .as_deref()
                        .is_some_and(|reason| reason.starts_with(LEASE_PAUSE_REASON))
                {
                    outcome.skip(
                        id,
                        "it is not stopped: it waits after lost-host runs; wake it with \
                         update_task's wake to resume it",
                    );
                } else {
                    outcome.skip(id, "it is not stopped");
                }
                continue;
            }
            if task.status.is_terminal() {
                outcome.skip(
                    id,
                    format!("it is {}, so nothing runs to stop", task.status),
                );
                continue;
            }
            // Stopped only if nobody stopped it meanwhile, so a stop the
            // user made stays theirs.
            match self
                .db
                .stop_unstopped_lane(
                    task.lane_id,
                    LEAD_STOP,
                    format!("{key}:{id}"),
                    "Stopped by the project lead.",
                    self.clock.now(),
                )
                .await
                .map_err(tool_error)?
            {
                LaneStop::Stopped {
                    epoch,
                    interrupted_run,
                } => {
                    if let (Some(epoch), Some(wake)) = (epoch, &self.wake_hub) {
                        wake.push(HubMessage::Cancel {
                            lane_id: task.lane_id,
                            epoch,
                        });
                    }
                    outcome.change(
                        &task,
                        json!({ "status": task.status, "interrupted_run": interrupted_run }),
                    );
                }
                LaneStop::AlreadyStopped => outcome.skip(id, "it is already stopped"),
                LaneStop::Repeated => outcome.skip(id, "this stop was already made"),
            }
        }
        Ok(outcome.into_json(if resume { "resumed" } else { "stopped" }))
    }

    /// [`ARCHIVE_TASKS`]: archives or unarchives each task, as the app does.
    pub(super) async fn archive_tasks(
        &self,
        context: &ToolContext,
        arguments: &Json,
    ) -> Result<Json, ToolError> {
        let object = fields(arguments, &["task_ids", "archived"])?;
        let ids = task_ids(object)?;
        let archived = flag(object, "archived", true)?;
        let mut outcome = Outcome::default();
        for id in ids {
            let Some(task) = project_task(&self.db, context.project_id, id).await? else {
                outcome.skip(id, "no such task in this project");
                continue;
            };
            if task.is_archived() == archived {
                outcome.skip(
                    id,
                    if archived {
                        "it is already archived"
                    } else {
                        "it is not archived"
                    },
                );
                continue;
            }
            if archived {
                // Checked as it is archived, so a run or lease that began
                // meanwhile keeps it out.
                match self
                    .db
                    .archive_idle_task(context.project_id, id, self.clock.now())
                    .await
                    .map_err(tool_error)?
                {
                    None => outcome.change(&task, json!({ "status": task.status })),
                    Some(reason) => outcome.skip(id, reason),
                }
                continue;
            }
            match self
                .db
                .set_task_archived(id, archived, self.clock.now())
                .await
            {
                Ok(_) => outcome.change(&task, json!({ "status": task.status })),
                // It started again meanwhile.
                Err(threadlane_core::store::StoreError::Conflict(reason)) => {
                    outcome.skip(id, reason);
                }
                Err(error) => return Err(tool_error(error)),
            }
        }
        Ok(outcome.into_json(if archived { "archived" } else { "unarchived" }))
    }
}

/// A cleanup's arguments: whether it deletes, and which tasks it takes as
/// of `at`.
#[derive(Debug)]
pub(crate) struct Cleanup {
    pub delete: bool,
    pub filter: TaskCleanupFilter,
}

impl Cleanup {
    /// The cleanup `arguments` ask for, as of `at`: only tasks that ended
    /// before `at`, so one performed later takes no task that ended since
    /// you were asked.
    pub(crate) fn parse(arguments: &Json, at: Timestamp) -> Result<Self, ToolError> {
        let object = fields(
            arguments,
            &["action", "statuses", "older_than_days", "limit"],
        )?;
        let delete = match object.get("action").and_then(Json::as_str) {
            Some("archive") => false,
            Some("delete") => true,
            _ => return Err(invalid("action must be archive or delete")),
        };
        let statuses = match object.get("statuses") {
            None | Some(Json::Null) => Vec::new(),
            Some(Json::Array(items)) => items
                .iter()
                .map(|item| {
                    item.as_str()
                        .and_then(|text| text.parse::<TaskStatus>().ok())
                        .filter(|status| status.is_terminal())
                        .ok_or_else(|| invalid("statuses must name only done, failed or cancelled"))
                })
                .collect::<Result<_, _>>()?,
            Some(_) => return Err(invalid("statuses must be a list")),
        };
        let days = match object.get("older_than_days") {
            None | Some(Json::Null) => 0,
            Some(value) => value
                .as_u64()
                .and_then(|days| u32::try_from(days).ok())
                .filter(|days| *days <= threadlane_store::MAX_ARCHIVE_FINISHED_DAYS)
                .ok_or_else(|| invalid("older_than_days must be a whole number of days"))?,
        };
        let limit = match object.get("limit") {
            None | Some(Json::Null) => DEFAULT_CLEANUP,
            Some(value) => value
                .as_u64()
                .and_then(|limit| usize::try_from(limit).ok())
                .filter(|limit| (1..=MAX_CLEANUP).contains(limit))
                .ok_or_else(|| {
                    ToolError::InvalidArguments(format!("limit must be 1 to {MAX_CLEANUP}"))
                })?,
        };
        Ok(Self {
            delete,
            filter: TaskCleanupFilter {
                statuses,
                finished_before: Some(at - DAY * days),
                include_archived: delete,
                limit,
                deletable_only: delete,
                only: Vec::new(),
            },
        })
    }
}

/// What deleting `task` leaves behind, for you to weigh first: its pull
/// requests not known to be merged or closed, and work never pushed.
async fn warnings(
    db: &HubDb,
    task: &Task,
    ended_pulls: &[String],
) -> Result<Vec<String>, ToolError> {
    let mut warnings = Vec::new();
    let published = db.task_publication(task.id).await.map_err(tool_error)?;
    for url in &published.pull_requests {
        if !ended_pulls.iter().any(|ended| ended == url) {
            warnings.push(format!(
                "pull request {url} is not recorded as merged or closed"
            ));
        }
    }
    // A task that never ran has no branch or commits to lose. Each of its
    // repositories with no push recorded is named.
    if !task.repositories.is_empty()
        && !published.pushed_unnamed
        && !db
            .lane_runs(task.lane_id)
            .await
            .map_err(tool_error)?
            .is_empty()
    {
        let registered = db.repositories(task.project_id).await.map_err(tool_error)?;
        let unpushed: Vec<String> = task
            .repositories
            .iter()
            .map(|id| {
                registered
                    .iter()
                    .find(|repository| repository.id == *id)
                    .map_or_else(|| id.to_string(), |repository| repository.name.clone())
            })
            .filter(|name| !published.pushed_in.contains(name))
            .collect();
        if !unpushed.is_empty() {
            warnings.push(format!(
                "its branch was never pushed in {}: its commits exist only on the local branch {}",
                unpushed.join(", "),
                threadlane_core::workspace::task_branch(task.id)
            ));
        }
    }
    Ok(warnings)
}

/// The URLs of the project's pull requests a performed call merged or
/// closed, in the form a task's result records them.
async fn ended_pulls(db: &HubDb, project: ProjectId) -> Result<Vec<String>, ToolError> {
    let ended = db.ended_pull_requests(project).await.map_err(tool_error)?;
    if ended.is_empty() {
        return Ok(Vec::new());
    }
    let repositories = db.repositories(project).await.map_err(tool_error)?;
    Ok(ended
        .into_iter()
        .filter_map(|(name, number)| {
            let repository = repositories
                .iter()
                .find(|repository| repository.name == name)?;
            let remote = normalize_remote(&repository.remote_url)?;
            Some(format!("https://{remote}/pull/{number}"))
        })
        .collect())
}

/// One line for `task` on the card, with its warnings indented below.
fn card_line(out: &mut String, task: &Task, warnings: &[String]) {
    let _ = writeln!(out, "- {} “{}” ({})", task.id, task.title, task.status);
    for warning in warnings {
        let _ = writeln!(out, "  ⚠ {warning}");
    }
}

/// The card you are asked with, checked before you are asked: a call that
/// would change nothing is refused instead. Also returns the arguments to
/// record with the decision: the call's, with `task_ids` set to exactly the
/// tasks the card offers, so that only those are ever taken.
pub(crate) async fn proposal(
    db: &HubDb,
    lane: &Lane,
    tool: &str,
    arguments: &Json,
    now: Timestamp,
) -> Result<(Proposal, Json), ToolError> {
    let project = lane.project_id;
    let pulls = ended_pulls(db, project).await?;
    let delete = tool == DELETE_TASKS;
    let (ids, cleanup) = if delete {
        (task_ids(fields(arguments, &["task_ids"])?)?, None)
    } else {
        let cleanup = Cleanup::parse(arguments, now)?;
        let ids = db
            .cleanup_candidates(project, &cleanup.filter)
            .await
            .map_err(tool_error)?;
        (ids, Some(cleanup))
    };
    let deletes = cleanup.as_ref().is_none_or(|cleanup| cleanup.delete);
    let mut context = String::new();
    let mut skipped = String::new();
    let mut taken = Vec::new();
    for id in ids {
        let Some(task) = project_task(db, project, id).await? else {
            let _ = writeln!(skipped, "- {id}: no such task in this project");
            continue;
        };
        if let Some(reason) = db
            .task_not_idle_reason(project, id)
            .await
            .map_err(tool_error)?
        {
            let _ = writeln!(skipped, "- {id} “{}”: {reason}", task.title);
            continue;
        }
        let warnings = if deletes {
            // A task an unfinished one waits for is not deleted: shown as
            // skipped, never counted.
            let dependents = waiting_dependents(db, &task).await?;
            if let Some(dependents) = dependents {
                let _ = writeln!(skipped, "- {id} “{}”: {dependents}", task.title);
                continue;
            }
            warnings(db, &task, &pulls).await?
        } else {
            Vec::new()
        };
        card_line(&mut context, &task, &warnings);
        taken.push(id);
    }
    if taken.is_empty() {
        return Err(ToolError::InvalidArguments(if delete {
            format!("none of these tasks can be deleted now:\n{skipped}")
        } else if skipped.is_empty() {
            "no ended task matches, and none with an active run is ever taken; nothing to \
             clean up"
                .to_owned()
        } else {
            format!("none of the matching tasks can be taken now:\n{skipped}")
        }));
    }
    if !skipped.is_empty() {
        let _ = write!(context, "\nSkipped:\n{skipped}");
    }
    let count = taken.len();
    let noun = if count == 1 { "task" } else { "tasks" };
    let ended = if delete { "" } else { "ended " };
    let proposal = if deletes {
        let _ = write!(
            context,
            "\nDeleting removes their records, sessions and worktrees for good; a worktree \
             with unsaved changes is kept. Only the tasks listed are taken; archiving instead \
             can be undone."
        );
        Proposal {
            question: format!("Delete {count} {ended}{noun} for good?"),
            context,
        }
    } else {
        let _ = write!(
            context,
            "\nArchived tasks leave the board and lists but stay readable, and can be \
             unarchived. Only the tasks listed are taken."
        );
        Proposal {
            question: format!("Archive {count} ended {noun}?"),
            context,
        }
    };
    let mut recorded = arguments.clone();
    if let Some(object) = recorded.as_object_mut() {
        object.insert(
            "task_ids".to_owned(),
            json!(taken.iter().map(ToString::to_string).collect::<Vec<_>>()),
        );
    }
    Ok((proposal, recorded))
}

/// Why deleting `task` is skipped for the unfinished tasks that wait for it
/// or are its subtasks, or for its parent that has not ended, if any.
async fn waiting_dependents(db: &HubDb, task: &Task) -> Result<Option<String>, ToolError> {
    let dependents = db.task_dependents(task.id).await.map_err(tool_error)?;
    if dependents.is_empty() {
        return Ok(db
            .active_parent(task.id)
            .await
            .map_err(tool_error)?
            .map(|(parent, status)| {
                format!("its parent {parent} ({status}) has not ended and counts it to finish")
            }));
    }
    let list = dependents
        .iter()
        .map(|dependent| {
            format!(
                "{} ({}{})",
                dependent.id,
                dependent.status,
                if dependent.child { ", its subtask" } else { "" }
            )
        })
        .collect::<Vec<_>>()
        .join(", ");
    Ok(Some(format!("{list} has not ended and waits for it")))
}

/// Performs an approved [`DELETE_TASKS`] or [`CLEANUP_TASKS`] call in
/// `lane`'s project, on exactly the tasks its card listed (recorded as the
/// decision's `task_ids`). Each is checked again now, so one that started
/// running, or no longer matches the cleanup, since you were asked is
/// skipped, and no other task takes its place. Returns the result and the
/// deleted tasks' worktrees, for the hub to remove.
pub(crate) async fn perform(
    db: &HubDb,
    lane: &Lane,
    decision: &Decision,
    now: Timestamp,
) -> Result<(Json, Vec<threadlane_core::workspace::WorkspaceRemoval>), ToolError> {
    let project = lane.project_id;
    let mut arguments = decision.arguments.clone();
    let shown = arguments
        .as_object_mut()
        .and_then(|object| object.remove("task_ids"))
        .ok_or_else(|| invalid("the tasks shown were not recorded; ask again"))?;
    let ids = listed_ids(Some(&shown), MAX_CLEANUP)?;
    // The cleanup as you were asked, limited to the tasks its card listed:
    // each must still match it to be taken.
    let cleanup = if decision.tool == DELETE_TASKS {
        None
    } else {
        let mut cleanup = Cleanup::parse(&arguments, decision.created_at)?;
        cleanup.filter.limit = ids.len();
        cleanup.filter.only.clone_from(&ids);
        Some(cleanup)
    };
    let delete = cleanup.as_ref().is_none_or(|cleanup| cleanup.delete);
    let mut outcome = Outcome::default();
    let mut tasks = Vec::with_capacity(ids.len());
    for &id in &ids {
        let Some(task) = project_task(db, project, id).await? else {
            outcome.skip(id, "no such task in this project");
            continue;
        };
        if !delete && task.is_archived() {
            outcome.skip(id, "it is already archived");
            continue;
        }
        tasks.push(task);
    }
    if delete {
        // Every check, the cleanup's too, is made again in the deletion's
        // own transaction.
        let ids: Vec<TaskId> = tasks.iter().map(|task| task.id).collect();
        let deletion = db
            .delete_ended_tasks(
                project,
                &ids,
                cleanup.as_ref().map(|cleanup| &cleanup.filter),
            )
            .await
            .map_err(tool_error)?;
        for task in &tasks {
            if let Some((_, reason)) = deletion.skipped.iter().find(|(id, _)| *id == task.id) {
                outcome.skip(task.id, reason.clone());
            } else {
                outcome.change(task, json!({ "status": task.status }));
            }
        }
        return Ok((outcome.into_json("deleted"), deletion.workspace_removals));
    }
    let matching = match &cleanup {
        Some(cleanup) => db
            .cleanup_candidates(project, &cleanup.filter)
            .await
            .map_err(tool_error)?,
        None => Vec::new(),
    };
    for task in &tasks {
        if !matching.contains(&task.id) {
            let reason = db
                .task_not_idle_reason(project, task.id)
                .await
                .map_err(tool_error)?
                .unwrap_or_else(|| "it no longer matches the cleanup".to_owned());
            outcome.skip(task.id, reason);
            continue;
        }
        match db.archive_idle_task(project, task.id, now).await {
            Ok(None) => outcome.change(task, json!({ "status": task.status })),
            Ok(Some(reason)) => outcome.skip(task.id, reason),
            Err(error) => return Err(tool_error(error)),
        }
    }
    Ok((outcome.into_json("archived"), Vec::new()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_names_one_to_fifty_tasks_each_once() {
        let object = |value: Json| value.as_object().unwrap().clone();
        assert_eq!(
            task_ids(&object(json!({ "task_ids": ["T-0002", 2, "T-0003"] }))).unwrap(),
            [TaskId(2), TaskId(3)]
        );
        for bad in [
            json!({}),
            json!({ "task_ids": [] }),
            json!({ "task_ids": "T-0001" }),
            json!({ "task_ids": ["nope"] }),
            json!({ "task_ids": (1..=51).collect::<Vec<_>>() }),
        ] {
            assert!(task_ids(&object(bad.clone())).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_cleanup_card_may_list_more_tasks_than_a_batch() {
        let listed = json!((1..=MAX_CLEANUP as u64).collect::<Vec<_>>());
        assert_eq!(
            listed_ids(Some(&listed), MAX_CLEANUP).unwrap().len(),
            MAX_CLEANUP
        );
        assert!(listed_ids(Some(&listed), MAX_BATCH).is_err());
    }

    #[test]
    fn a_cleanup_takes_only_ended_statuses_and_tasks_that_ended_before_it_was_asked() {
        let at = Timestamp::from_millis(100 * 24 * 60 * 60 * 1000);
        let cleanup = Cleanup::parse(
            &json!({ "action": "archive", "statuses": ["failed"], "older_than_days": 7 }),
            at,
        )
        .unwrap();
        assert!(!cleanup.delete);
        assert_eq!(cleanup.filter.statuses, [TaskStatus::Failed]);
        assert_eq!(cleanup.filter.finished_before, Some(at - DAY * 7));
        assert!(!cleanup.filter.include_archived);
        assert_eq!(cleanup.filter.limit, DEFAULT_CLEANUP);

        let delete = Cleanup::parse(&json!({ "action": "delete", "limit": 3 }), at).unwrap();
        assert!(delete.delete && delete.filter.include_archived);
        assert_eq!(delete.filter.finished_before, Some(at));
        assert!(delete.filter.statuses.is_empty());

        for bad in [
            json!({}),
            json!({ "action": "purge" }),
            json!({ "action": "archive", "statuses": ["running"] }),
            json!({ "action": "archive", "older_than_days": -1 }),
            json!({ "action": "archive", "limit": 0 }),
            json!({ "action": "archive", "limit": 101 }),
            json!({ "action": "archive", "status": ["done"] }),
        ] {
            assert!(Cleanup::parse(&bad, at).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_delete_and_cleanup_always_ask() {
        assert!(always_asks(DELETE_TASKS) && always_asks(CLEANUP_TASKS));
        assert!(!always_asks(STOP_TASK) && !always_asks(ARCHIVE_TASKS));
        for definition in definitions() {
            let tier = definition.tier;
            assert_eq!(
                always_asks(&definition.name),
                tier == Tier::SharedHardToUndo,
                "{}",
                definition.name
            );
        }
    }
}
