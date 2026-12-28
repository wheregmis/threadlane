//! Follow-ups and routines (Plan.md §7, docs/milestone-8.md §2): the timer
//! tools, the scheduler pass, and the client's Timers capability.
//!
//! A timer fires into the lane that set it. Its events count as work you
//! requested as its creator's did (decision 3): your routine always; an
//! agent's follow-up when the run that set it was requested; an agent's
//! routine never (Plan.md §7.3), so its events follow the initiative rule.
//! An agent's routine asks you first below Autonomous (decision 4,
//! docs/milestone-9.md stage B); the hub creates it once you approve, keyed
//! on the decision ([`crate::gateway`]). The guardrails of decision 5 bind
//! agents; your own routines are only checked for sense.

use std::collections::BTreeSet;
use std::time::Duration;

use serde_json::{Map, Value as Json, json};
use threadlane_core::client::{ApiError, TimerReply, TimerRequest};
use threadlane_core::ids::{AgentId, LaneId, ProjectId, RunId, TaskId, TimerId};
use threadlane_core::model::{
    Decision, Inserted, Lane, MAX_LIVE_TIMERS, MIN_FOLLOW_UP_DELAY, MIN_SCHEDULE_INTERVAL,
    NewTimer, Recurrence, Run, Timer, TimerCategory, TimerCreator, TimerStatus,
};
use threadlane_core::recurrence::{check, next_occurrence};
use threadlane_core::runtime::steps::scheduler;
use threadlane_core::runtime::{WakeTarget, Waker};
use threadlane_core::store::{OrgStore, SessionStore, StoreError, TaskStore, TimerStore};
use threadlane_core::time::Timestamp;
use threadlane_core::tools::{Tier, ToolContext, ToolDefinition, ToolError};
use threadlane_core::work::{RoutineRun, RunCursor};
use threadlane_store::HubDb;

use crate::context::format_time;
use crate::core::HubCore;
use crate::error::{HubError, api_error, tool_error};
use crate::publish::Proposal;
use crate::tools::{fields, invalid};

/// Wakes the calling lane once, later, with an instruction.
pub const SET_FOLLOW_UP: &str = "set_follow_up";
/// Asks to create a routine in the calling lane.
pub const CREATE_SCHEDULE: &str = "create_schedule";
/// Lists the project's timers.
pub const LIST_TIMERS: &str = "list_timers";
/// Cancels a timer an agent set.
pub const CANCEL_TIMER: &str = "cancel_timer";
/// Lists the recent runs of the project's routines and the lead's failed runs (#897).
pub const LIST_RUNS: &str = "list_runs";
/// Pauses, resumes, cancels or edits one of the project's routines (#897). A
/// routine the user made is changed only once they approve.
pub const CHANGE_ROUTINE: &str = "change_routine";

/// Whether `tool` is a timer tool.
pub(crate) fn is_timer(tool: &str) -> bool {
    matches!(
        tool,
        SET_FOLLOW_UP | CREATE_SCHEDULE | LIST_TIMERS | CANCEL_TIMER | LIST_RUNS | CHANGE_ROUTINE
    )
}

/// Whether the run counts as work you requested, as begin-run decides it:
/// its task came from you, or an event it consumes was requested.
pub(crate) async fn run_requested(
    db: &HubDb,
    run: RunId,
    task: Option<TaskId>,
) -> Result<bool, StoreError> {
    if let Some(task) = task
        && db
            .task(task)
            .await?
            .is_some_and(|task| task.origin.is_requested())
    {
        return Ok(true);
    }
    Ok(db
        .run_events(run)
        .await?
        .iter()
        .any(|event| event.requested))
}

/// Refuses a new timer in a project that has [`MAX_LIVE_TIMERS`] already,
/// unless one of them is the one this call made before.
async fn within_cap(db: &HubDb, project: ProjectId, call: &str) -> Result<(), ToolError> {
    let live = db.project_timers(project).await.map_err(tool_error)?;
    if live.len() >= MAX_LIVE_TIMERS
        && !live
            .iter()
            .any(|timer| timer.created_by_call.as_deref() == Some(call))
    {
        return Err(ToolError::InvalidArguments(format!(
            "this project has {} timers that have not ended, and the limit is {MAX_LIVE_TIMERS}; \
             cancel one first",
            live.len()
        )));
    }
    Ok(())
}

/// An instruction: non-empty text.
fn instruction(object: &Map<String, Json>) -> Result<String, ToolError> {
    match object.get("instruction") {
        Some(Json::String(text)) if !text.trim().is_empty() => Ok(text.trim().to_owned()),
        _ => Err(invalid("instruction must be non-empty text")),
    }
}

/// A `create_schedule` call's instruction and recurrence, checked against
/// the agent guardrails.
fn schedule(arguments: &Json) -> Result<(String, Recurrence), ToolError> {
    let object = fields(
        arguments,
        &[
            "instruction",
            "rule",
            "minutes",
            "days",
            "day",
            "hour",
            "minute",
            "zone",
        ],
    )?;
    let instruction = instruction(object)?;
    let mut rest = object.clone();
    rest.remove("instruction");
    let recurrence: Recurrence = serde_json::from_value(Json::Object(rest))
        .map_err(|error| ToolError::InvalidArguments(format!("not a recurrence: {error}")))?;
    check(&recurrence).map_err(ToolError::InvalidArguments)?;
    if recurrence.min_interval() < MIN_SCHEDULE_INTERVAL {
        return Err(ToolError::InvalidArguments(format!(
            "a routine may repeat at most every {} minutes, the minimum interval",
            MIN_SCHEDULE_INTERVAL.as_secs() / 60
        )));
    }
    Ok((instruction, recurrence))
}

/// A timer as an agent sees it.
fn timer_json(timer: &Timer) -> Json {
    json!({
        "timer_id": timer.id.to_string(),
        "category": timer.category,
        "instruction": timer.instruction,
        "status": timer.status,
        "due_at": format_time(timer.due_at),
        "recurrence": timer.recurrence.as_ref().map(ToString::to_string),
        "created_by": timer.created_by,
        "task_id": timer.task_ref.map(|id| id.to_string()),
    })
}

/// Performs a timer call of `run`, keyed on `key`.
pub(crate) async fn execute(
    db: &HubDb,
    now: Timestamp,
    context: &ToolContext,
    run: &Run,
    key: String,
    tool: &str,
    arguments: &Json,
) -> Result<Json, ToolError> {
    match tool {
        SET_FOLLOW_UP => {
            let object = fields(arguments, &["instruction", "in_minutes", "at"])?;
            let instruction = instruction(object)?;
            let due_at = match (object.get("in_minutes"), object.get("at")) {
                (Some(minutes), None) => {
                    let minutes = minutes
                        .as_u64()
                        .ok_or_else(|| invalid("in_minutes must be a whole number of minutes"))?;
                    now + Duration::from_secs(minutes.saturating_mul(60))
                }
                (None, Some(Json::String(at))) => {
                    let at = at.trim().parse::<jiff::Timestamp>().map_err(|_| {
                        invalid("at must be a time like 2026-05-01T09:00:00Z, with its offset")
                    })?;
                    Timestamp::from_millis(at.as_millisecond())
                }
                _ => return Err(invalid("give either in_minutes or at")),
            };
            if due_at < now + MIN_FOLLOW_UP_DELAY {
                return Err(ToolError::InvalidArguments(format!(
                    "a follow-up must be at least {} minute away, the minimum delay",
                    MIN_FOLLOW_UP_DELAY.as_secs() / 60
                )));
            }
            within_cap(db, context.project_id, &key).await?;
            let requested = run_requested(db, run.id, context.task_id)
                .await
                .map_err(tool_error)?;
            let ask = if context.task_id.is_none() {
                let events = db.run_events(run.id).await.map_err(tool_error)?;
                crate::space_lead::answered_ask(db, &events)
                    .await
                    .map_err(tool_error)?
                    .map(|event| event.id)
            } else {
                None
            };
            let timer = db
                .create_timer_for_ask(
                    &NewTimer {
                        project_id: context.project_id,
                        lane_id: context.lease.lane_id,
                        agent_id: context.agent_id,
                        task_ref: context.task_id,
                        category: TimerCategory::FollowUp,
                        due_at,
                        recurrence: None,
                        instruction,
                        created_by: TimerCreator::Agent,
                        created_by_call: Some(key),
                        requested,
                    },
                    ask,
                )
                .await
                .map_err(tool_error)?;
            Ok(timer_json(&timer))
        }
        LIST_TIMERS => {
            fields(arguments, &[])?;
            let timers = db
                .project_timers(context.project_id)
                .await
                .map_err(tool_error)?;
            Ok(json!({ "timers": timers.iter().map(timer_json).collect::<Vec<_>>() }))
        }
        CANCEL_TIMER => {
            let object = fields(arguments, &["timer_id"])?;
            let id = object
                .get("timer_id")
                .and_then(|id| match id {
                    Json::Number(number) => number.as_i64(),
                    Json::String(text) => text.trim().parse().ok(),
                    _ => None,
                })
                .map(TimerId)
                .ok_or_else(|| invalid("timer_id must be a timer's id, for example 3"))?;
            let timer = db
                .timer(id)
                .await
                .map_err(tool_error)?
                .filter(|timer| {
                    timer.project_id == context.project_id
                        && timer.created_by != TimerCreator::System
                })
                .ok_or_else(|| ToolError::InvalidArguments(format!("no timer {id} here")))?;
            if timer.created_by == TimerCreator::User {
                return Err(ToolError::InvalidArguments(format!(
                    "timer {id} is a routine the user made; call {CHANGE_ROUTINE} with action \
                     cancel to ask them to cancel it"
                )));
            }
            db.cancel_timer(id).await.map_err(tool_error)?;
            let timer = db
                .timer(id)
                .await
                .map_err(tool_error)?
                .ok_or_else(|| ToolError::Failed(format!("timer {id} not found")))?;
            Ok(timer_json(&timer))
        }
        LIST_RUNS => {
            let object = fields(arguments, &["timer_id", "limit", "before"])?;
            let timer = match object.get("timer_id") {
                None | Some(Json::Null) => None,
                Some(id) => Some(timer_id(id)?),
            };
            let limit = match object.get("limit") {
                None | Some(Json::Null) => 20,
                Some(limit) => limit
                    .as_u64()
                    .filter(|limit| (1..=50).contains(limit))
                    .ok_or_else(|| invalid("limit must be a whole number from 1 to 50"))?
                    as u32,
            };
            let before = match object.get("before") {
                None | Some(Json::Null) => None,
                Some(Json::String(cursor)) => Some(parse_cursor(cursor)?),
                Some(_) => return Err(invalid("before must be a row's cursor")),
            };
            if let Some(id) = timer {
                // Only this project's timers: another project's is not found.
                db.timer(id)
                    .await
                    .map_err(tool_error)?
                    .filter(|timer| timer.project_id == context.project_id)
                    .ok_or_else(|| ToolError::InvalidArguments(format!("no timer {id} here")))?;
            }
            let rows = db
                .project_runs(context.project_id, timer, before, limit)
                .await
                .map_err(tool_error)?;
            let next = (rows.len() == limit as usize)
                .then(|| rows.last().map(|row| cursor_text(row.position)))
                .flatten();
            Ok(json!({
                "runs": rows.iter().map(run_json).collect::<Vec<_>>(),
                "next_before": next,
            }))
        }
        // Reached only for an agent's own timer, and for an edit only where
        // the gate allowed it (Autonomous): a change to one the user made, or
        // an edit that was asked about, is performed by [`perform_change`]
        // once approved.
        CHANGE_ROUTINE => {
            let change = change(arguments)?;
            let timer = changeable(db, context.project_id, change.timer).await?;
            if timer.created_by == TimerCreator::User {
                return Err(ToolError::Blocked(format!(
                    "timer {} is a routine the user made; they are asked before it changes",
                    timer.id
                )));
            }
            apply(db, now, &timer, &change).await
        }
        // The gate let it through without asking: Autonomous.
        CREATE_SCHEDULE => {
            routine(
                db,
                now,
                context.project_id,
                context.lease.lane_id,
                context.task_id,
                context.agent_id,
                arguments,
                key,
            )
            .await
        }
        other => Err(ToolError::UnknownTool(other.to_owned())),
    }
}

/// A timer id given as a number or as text.
fn timer_id(id: &Json) -> Result<TimerId, ToolError> {
    match id {
        Json::Number(number) => number.as_i64(),
        Json::String(text) => text.trim().parse().ok(),
        _ => None,
    }
    .map(TimerId)
    .ok_or_else(|| invalid("timer_id must be a timer's id, for example 3"))
}

/// A run-history position as an agent passes it back: `<millis>:<key>`.
fn cursor_text(cursor: RunCursor) -> String {
    format!("{}:{}", cursor.at.as_millis(), cursor.key)
}

fn parse_cursor(text: &str) -> Result<RunCursor, ToolError> {
    text.trim()
        .split_once(':')
        .and_then(|(at, key)| {
            Some(RunCursor {
                at: Timestamp::from_millis(at.parse().ok()?),
                key: key.parse().ok()?,
            })
        })
        .ok_or_else(|| invalid("before must be the next_before of an earlier list_runs"))
}

/// One run-history row as an agent sees it.
fn run_json(row: &RoutineRun) -> Json {
    json!({
        "cursor": cursor_text(row.position),
        "run_id": row.run.map(|id| id.to_string()),
        "lane": match row.task {
            Some(task) => format!("task {task}"),
            None => "lead".to_owned(),
        },
        "timer_id": row.timer.map(|id| id.to_string()),
        "shared_with_timer_ids": row.shared_with.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "instruction": row.instruction,
        "manual": row.manual,
        "due_at": row.due.map(format_time),
        "started_at": row.started.map(format_time),
        "ended_at": row.ended.map(format_time),
        "status": row.status,
        "outcome": row.outcome,
        "error": row.error,
        "failure_category": row.failure.map(|class| class.category),
        "retry_safe": row.failure.map(|class| class.retry_safe),
        "note": row.note,
    })
}

/// What a `change_routine` call does.
#[derive(Debug, Clone, PartialEq)]
enum Action {
    Pause,
    Resume,
    Cancel,
    Edit {
        instruction: Option<String>,
        recurrence: Option<Recurrence>,
    },
}

#[derive(Debug, Clone, PartialEq)]
struct Change {
    timer: TimerId,
    action: Action,
}

/// A `change_routine` call's target and action, checked against the agent
/// guardrails before anyone is asked.
fn change(arguments: &Json) -> Result<Change, ToolError> {
    const RECURRENCE: [&str; 7] = ["rule", "minutes", "days", "day", "hour", "minute", "zone"];
    let mut allowed = vec!["timer_id", "action", "instruction"];
    allowed.extend(RECURRENCE);
    let object = fields(arguments, &allowed)?;
    let timer = timer_id(
        object
            .get("timer_id")
            .ok_or_else(|| invalid("timer_id is required"))?,
    )?;
    let action = object.get("action").and_then(Json::as_str).unwrap_or("");
    let rest: Map<String, Json> = object
        .iter()
        .filter(|(key, _)| RECURRENCE.contains(&key.as_str()))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    let action = match action {
        "pause" | "resume" | "cancel" => {
            if object.contains_key("instruction") || !rest.is_empty() {
                return Err(invalid(
                    "only action edit takes an instruction or a recurrence",
                ));
            }
            match action {
                "pause" => Action::Pause,
                "resume" => Action::Resume,
                _ => Action::Cancel,
            }
        }
        "edit" => {
            let instruction = match object.get("instruction") {
                None => None,
                Some(_) => Some(instruction(object)?),
            };
            let recurrence = if rest.is_empty() {
                None
            } else {
                let recurrence: Recurrence =
                    serde_json::from_value(Json::Object(rest)).map_err(|error| {
                        ToolError::InvalidArguments(format!("not a recurrence: {error}"))
                    })?;
                check(&recurrence).map_err(ToolError::InvalidArguments)?;
                if recurrence.min_interval() < MIN_SCHEDULE_INTERVAL {
                    return Err(ToolError::InvalidArguments(format!(
                        "a routine may repeat at most every {} minutes, the minimum interval",
                        MIN_SCHEDULE_INTERVAL.as_secs() / 60
                    )));
                }
                Some(recurrence)
            };
            if instruction.is_none() && recurrence.is_none() {
                return Err(invalid(
                    "an edit needs a new instruction, a new recurrence, or both",
                ));
            }
            Action::Edit {
                instruction,
                recurrence,
            }
        }
        _ => return Err(invalid("action must be pause, resume, cancel or edit")),
    };
    Ok(Change { timer, action })
}

/// The timer `id` if `project` may change it: one of its own follow-ups or
/// routines that has not ended. Another project's timer is not found.
async fn changeable(db: &HubDb, project: ProjectId, id: TimerId) -> Result<Timer, ToolError> {
    let timer = db
        .timer(id)
        .await
        .map_err(tool_error)?
        .filter(|timer| {
            timer.project_id == project
                && timer.created_by != TimerCreator::System
                && timer.category != TimerCategory::Dreaming
        })
        .ok_or_else(|| ToolError::InvalidArguments(format!("no timer {id} here")))?;
    if !matches!(timer.status, TimerStatus::Active | TimerStatus::Paused) {
        return Err(ToolError::InvalidArguments(format!(
            "timer {id} is {}; only an active or paused timer can change",
            timer.status
        )));
    }
    Ok(timer)
}

/// Whether `tool` is a `change_routine` edit, which sets what a timer does and
/// how often: it is gated as creating a routine is, while a pause, resume or
/// cancel runs at once.
pub(crate) fn is_routine_edit(tool: &str, arguments: &Json) -> bool {
    tool == CHANGE_ROUTINE && arguments["action"] == "edit"
}

/// Whether a `change_routine` call targets a routine the user made in
/// `project`: the user is then asked first, in every mode.
pub(crate) async fn changes_owner_routine(
    db: &HubDb,
    project: ProjectId,
    tool: &str,
    arguments: &Json,
) -> Result<bool, ToolError> {
    if tool != CHANGE_ROUTINE {
        return Ok(false);
    }
    let Ok(change) = change(arguments) else {
        return Ok(false);
    };
    Ok(db
        .timer(change.timer)
        .await
        .map_err(tool_error)?
        .is_some_and(|timer| timer.project_id == project && timer.created_by == TimerCreator::User))
}

/// Performs a checked change on `timer`.
async fn apply(
    db: &HubDb,
    now: Timestamp,
    timer: &Timer,
    change: &Change,
) -> Result<Json, ToolError> {
    let id = timer.id;
    let conflict = |error: StoreError| match error {
        StoreError::Conflict(why) | StoreError::Invalid(why) => ToolError::InvalidArguments(why),
        other => tool_error(other),
    };
    let changed = match &change.action {
        Action::Pause => db.pause_timer(id).await.map_err(conflict)?,
        Action::Resume => {
            let due_at = match (&timer.recurrence, timer.status) {
                (Some(recurrence), TimerStatus::Paused) if timer.due_at <= now => Some(
                    next_occurrence(recurrence, timer.due_at, now)
                        .map_err(ToolError::InvalidArguments)?,
                ),
                _ => None,
            };
            db.resume_timer(id, due_at).await.map_err(conflict)?
        }
        Action::Cancel => {
            db.cancel_timer(id).await.map_err(conflict)?;
            db.timer(id)
                .await
                .map_err(tool_error)?
                .ok_or_else(|| ToolError::Failed(format!("timer {id} not found")))?
        }
        Action::Edit {
            instruction,
            recurrence,
        } => {
            let recurrence = match recurrence {
                Some(recurrence) => Some((
                    recurrence,
                    next_occurrence(recurrence, now, now).map_err(ToolError::InvalidArguments)?,
                )),
                None => None,
            };
            db.edit_timer(id, instruction.as_deref(), recurrence)
                .await
                .map_err(conflict)?
        }
    };
    Ok(timer_json(&changed))
}

/// What a decision on `change_routine` asks you: a change to a routine you
/// made, or an edit of an agent's timer below Autonomous.
pub(crate) async fn change_proposal(
    db: &HubDb,
    lane: &Lane,
    arguments: &Json,
) -> Result<Proposal, ToolError> {
    let change = change(arguments)?;
    let timer = changeable(db, lane.project_id, change.timer).await?;
    // Refused before anyone is asked, as the store would refuse it after.
    if let Action::Edit {
        recurrence: Some(_),
        ..
    } = &change.action
        && timer.category != TimerCategory::Schedule
    {
        return Err(ToolError::InvalidArguments(format!(
            "timer {} is not a routine, so it has no recurrence to change",
            timer.id
        )));
    }
    let schedule = timer
        .recurrence
        .as_ref()
        .map_or_else(|| "once".to_owned(), ToString::to_string);
    let (question, wanted) = match &change.action {
        Action::Pause => (format!("Pause routine {}?", timer.id), String::new()),
        Action::Resume => (format!("Resume routine {}?", timer.id), String::new()),
        Action::Cancel => (
            format!("Cancel routine {} for good?", timer.id),
            String::new(),
        ),
        Action::Edit {
            instruction,
            recurrence,
        } => {
            let mut wanted = String::new();
            if let Some(recurrence) = recurrence {
                wanted.push_str(&format!("\n\nNew schedule: {recurrence}."));
            }
            if let Some(instruction) = instruction {
                wanted.push_str(&format!("\n\nNew instruction:\n\n{instruction}"));
            }
            (format!("Change routine {}?", timer.id), wanted)
        }
    };
    let whose = match timer.created_by {
        TimerCreator::User => "a routine you made",
        _ => "a routine an agent set",
    };
    Ok(Proposal {
        question,
        context: format!(
            "The project lead asks to change {whose}. It runs {schedule}, \
             each time with this instruction:\n\n{}{wanted}",
            timer.instruction
        ),
    })
}

/// Performs an approved `change_routine`. The target is checked again, so one
/// cancelled or moved since is refused. A repeat after the change landed, as a
/// recovery replays it, finds the timer already as asked and reports it so,
/// changing nothing more (invariant 5).
pub(crate) async fn perform_change(
    db: &HubDb,
    now: Timestamp,
    lane: &Lane,
    decision: &Decision,
) -> Result<Json, ToolError> {
    let change = change(&decision.arguments)?;
    if let Some(timer) = db
        .timer(change.timer)
        .await
        .map_err(tool_error)?
        .filter(|timer| timer.project_id == lane.project_id && already(timer, &change.action))
    {
        return Ok(timer_json(&timer));
    }
    let timer = changeable(db, lane.project_id, change.timer).await?;
    apply(db, now, &timer, &change).await
}

/// Whether `timer` is already as `action` leaves it.
fn already(timer: &Timer, action: &Action) -> bool {
    match action {
        Action::Pause => timer.status == TimerStatus::Paused,
        Action::Resume => timer.status == TimerStatus::Active,
        Action::Cancel => timer.status == TimerStatus::Cancelled,
        Action::Edit {
            instruction,
            recurrence,
        } => {
            matches!(timer.status, TimerStatus::Active | TimerStatus::Paused)
                && instruction
                    .as_ref()
                    .is_none_or(|text| *text == timer.instruction)
                && recurrence
                    .as_ref()
                    .is_none_or(|rule| timer.recurrence.as_ref() == Some(rule))
        }
    }
}

/// What a decision on `create_schedule` asks you. The call is checked
/// first, so a routine the guardrails refuse is refused, not asked.
pub(crate) async fn proposal(
    db: &HubDb,
    lane: &Lane,
    arguments: &Json,
) -> Result<Proposal, ToolError> {
    let (instruction, recurrence) = schedule(arguments)?;
    within_cap(db, lane.project_id, "").await?;
    let lane = match lane.task_id {
        Some(task) => format!("task {task}'s lane"),
        None => "the lead's lane".to_owned(),
    };
    Ok(Proposal {
        question: format!("Create a routine {recurrence}?"),
        context: format!(
            "An agent asks to be woken in {lane} {recurrence}, each time with this \
             instruction:\n\n{instruction}"
        ),
    })
}

/// Creates the routine of an approved `create_schedule` in the decision's
/// lane, keyed on the decision so performing it again creates nothing more
/// (invariant 5).
pub(crate) async fn perform_schedule(
    db: &HubDb,
    now: Timestamp,
    lane: &Lane,
    decision: &Decision,
) -> Result<Json, ToolError> {
    let asked = match decision.run_id {
        Some(id) => db.run(id).await.map_err(tool_error)?,
        None => None,
    };
    routine(
        db,
        now,
        lane.project_id,
        lane.id,
        lane.task_id,
        asked.and_then(|run| run.agent_id),
        &decision.arguments,
        format!("perform:{}", decision.id),
    )
    .await
}

/// Creates an agent's routine in `lane_id`, keyed on `key`. Its scheduled events are
/// never requested work (Plan.md §7.3).
#[allow(clippy::too_many_arguments, reason = "the routine and where it goes")]
async fn routine(
    db: &HubDb,
    now: Timestamp,
    project_id: ProjectId,
    lane_id: LaneId,
    task_ref: Option<TaskId>,
    agent_id: Option<AgentId>,
    arguments: &Json,
    key: String,
) -> Result<Json, ToolError> {
    let (instruction, recurrence) = schedule(arguments)?;
    within_cap(db, project_id, &key).await?;
    let due_at = next_occurrence(&recurrence, now, now).map_err(ToolError::InvalidArguments)?;
    let timer = db
        .create_timer(&NewTimer {
            project_id,
            lane_id,
            agent_id,
            task_ref,
            category: TimerCategory::Schedule,
            due_at,
            recurrence: Some(recurrence),
            instruction,
            created_by: TimerCreator::Agent,
            created_by_call: Some(key),
            requested: false,
        })
        .await
        .map_err(tool_error)?;
    Ok(timer_json(&timer))
}

/// The definitions of the timer tools, in the order they are offered.
pub(crate) fn definitions() -> Vec<ToolDefinition> {
    let instruction = json!({
        "type": "string",
        "description": "What to do when it fires; it is shown to you then."
    });
    let define = |name: &str, description: &str, tier: Tier, schema: Json| ToolDefinition {
        name: name.to_owned(),
        description: description.to_owned(),
        input_schema: schema,
        tier,
        // Creating is keyed on the call, and the rest set a state.
        safe_to_repeat: true,
    };
    vec![
        define(
            SET_FOLLOW_UP,
            "Wake yourself later in this lane: at the time, an event with your instruction \
             arrives here and you are run with it. Give in_minutes or at; it must be at least \
             a minute away. Finished CI checks, reviews and comments on a pull request this \
             task opened, commented on or merged wake you by themselves, so do not set a \
             follow-up to wait for CI.",
            Tier::Local,
            json!({
                "type": "object",
                "properties": {
                    "instruction": instruction.clone(),
                    "in_minutes": { "type": "integer", "minimum": 1 },
                    "at": {
                        "type": "string",
                        "description": "A time with its offset, for example 2026-05-01T09:00:00Z."
                    }
                },
                "required": ["instruction"],
                "additionalProperties": false
            }),
        ),
        define(
            CREATE_SCHEDULE,
            "Create a routine that wakes you in this lane on a cadence, in a time zone: \
             rule interval (every minutes, at least 15), daily (hour, minute), weekdays \
             (days such as [\"mon\", \"fri\"], hour, minute) or monthly (day, hour, minute). \
             An occurrence is skipped, for up to 12 hours, when nothing it could see changed \
             since the last run: the project's tasks, pending decisions and newest event, and \
             open pull requests and issues of its GitHub repositories. So a routine must not \
             rely on a tick to check anything else, such as main's CI, a deploy or a reminder; \
             a daily or rarer routine always runs. \
             The user may be asked first: if the call returns \"waiting on you\", you must \
             then end your turn.",
            Tier::Local,
            json!({
                "type": "object",
                "properties": {
                    "instruction": instruction,
                    "rule": { "type": "string", "enum": ["interval", "daily", "weekdays", "monthly"] },
                    "minutes": { "type": "integer", "minimum": 15 },
                    "days": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] }
                    },
                    "day": { "type": "integer", "minimum": 1, "maximum": 31 },
                    "hour": { "type": "integer", "minimum": 0, "maximum": 23 },
                    "minute": { "type": "integer", "minimum": 0, "maximum": 59 },
                    "zone": {
                        "type": "string",
                        "description": "An IANA time zone, for example Europe/Berlin."
                    }
                },
                "required": ["instruction", "rule", "zone"],
                "additionalProperties": false
            }),
        ),
        define(
            LIST_TIMERS,
            "List this project's follow-ups and routines that have not ended.",
            Tier::Read,
            json!({ "type": "object", "properties": {}, "additionalProperties": false }),
        ),
        define(
            CANCEL_TIMER,
            "Cancel a follow-up or a routine an agent set. To cancel a routine the user \
             made, call change_routine, which asks them.",
            Tier::Local,
            json!({
                "type": "object",
                "properties": { "timer_id": { "type": "string" } },
                "required": ["timer_id"],
                "additionalProperties": false
            }),
        ),
        define(
            LIST_RUNS,
            "List this project's recent runs, newest first: each run of a routine or \
             follow-up, each failed or abandoned run of the lead, and each occurrence \
             that started no run (pending, dead or skipped). A row has its start time, \
             status, outcome and error text, as the session feed shows them; a run that \
             ended without committing also has a failure_category (such as rate_limit, \
             backend_outage, network, authentication, agent_crash, turn_or_time_limit or \
             unknown) and retry_safe, true when retrying it unchanged is expected to work. \
             Give timer_id for one timer's runs, and before (a next_before) for older ones.",
            Tier::Read,
            json!({
                "type": "object",
                "properties": {
                    "timer_id": { "type": "string" },
                    "limit": { "type": "integer", "minimum": 1, "maximum": 50 },
                    "before": { "type": "string" }
                },
                "additionalProperties": false
            }),
        ),
        define(
            CHANGE_ROUTINE,
            "Pause, resume, cancel or edit one of this project's follow-ups or routines. \
             An edit gives a new instruction, a new recurrence (the fields of \
             create_schedule, all of them), or both. A routine the user made changes only \
             once they approve, and an edit may ask the user as creating a routine does: \
             if the call returns \"waiting on you\", you must then end your turn. Another project's routines are not yours to change.",
            Tier::Local,
            json!({
                "type": "object",
                "properties": {
                    "timer_id": { "type": "string" },
                    "action": { "type": "string", "enum": ["pause", "resume", "cancel", "edit"] },
                    "instruction": {
                        "type": "string",
                        "description": "For edit: the new instruction."
                    },
                    "rule": { "type": "string", "enum": ["interval", "daily", "weekdays", "monthly"] },
                    "minutes": { "type": "integer", "minimum": 15 },
                    "days": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["mon", "tue", "wed", "thu", "fri", "sat", "sun"] }
                    },
                    "day": { "type": "integer", "minimum": 1, "maximum": 31 },
                    "hour": { "type": "integer", "minimum": 0, "maximum": 23 },
                    "minute": { "type": "integer", "minimum": 0, "maximum": 59 },
                    "zone": { "type": "string" }
                },
                "required": ["timer_id", "action"],
                "additionalProperties": false
            }),
        ),
    ]
}

impl HubCore {
    /// One scheduler pass (Plan.md §7.3): fires every active timer that is
    /// due, each in one transaction, then wakes the lanes that got events.
    /// A routine that missed several occurrences fires once, for the one it
    /// was due at, and moves to its next occurrence after now, unless it opts
    /// to skip beyond a grace. Skips record history without waking a lane. Returns how
    /// many events were inserted.
    ///
    /// # Errors
    ///
    /// A store error, or [`HubError::Killed`] at an injected crash.
    pub async fn schedule_once(&self) -> Result<usize, HubError> {
        let inner = &self.inner;
        let now = inner.clock.now();
        let due = inner.db.due_timers(now).await?;
        inner.hook.reach(scheduler::AFTER_SCAN)?;
        let mut lanes = BTreeSet::new();
        for timer in due {
            let next = match &timer.recurrence {
                Some(recurrence) if timer.category != TimerCategory::FollowUp => {
                    match next_occurrence(recurrence, timer.due_at, now) {
                        Ok(next) => Some(next),
                        Err(error) => {
                            tracing::error!(timer = %timer.id, %error, "routine cannot fire");
                            continue;
                        }
                    }
                }
                _ => None,
            };
            if let Some(next) = next.filter(|_| timer.skips_late_at(now)) {
                match inner
                    .db
                    .skip_late_routine(timer.id, timer.due_at, next, now)
                    .await
                {
                    Ok(())
                    | Err(StoreError::Conflict(_) | StoreError::NotFound { kind: "timer", .. }) => {
                    }
                    Err(error) => return Err(error.into()),
                }
                inner.hook.reach(scheduler::AFTER_FIRE)?;
                continue;
            }
            // A pull-request watch reads its pull request first (#910): as the
            // last handled run saw it, the occurrence is only logged.
            let watch = match (&timer.watch_pr, next, inner.github.as_deref()) {
                (Some(watch), Some(next), Some(github)) => {
                    let read = crate::pr_watch::read(github, watch).await;
                    let note = crate::pr_watch::note(watch, &read);
                    if read.is_ok() {
                        match inner
                            .db
                            .skip_unchanged_routine(timer.id, timer.due_at, next, now, watch, &note)
                            .await
                        {
                            Ok(false) => {}
                            Ok(true)
                            | Err(
                                StoreError::Conflict(_)
                                | StoreError::NotFound { kind: "timer", .. },
                            ) => {
                                inner.hook.reach(scheduler::AFTER_FIRE)?;
                                continue;
                            }
                            Err(error) => return Err(error.into()),
                        }
                    }
                    Some(note)
                }
                _ => None,
            };
            // Any other routine of the lead fingerprints what its run would
            // look at (T-0853): as the last handled run saw it, the
            // occurrence is only logged. Any read failure wakes as before.
            let inputs = match next {
                Some(next) if crate::quiet::gated(&timer) => {
                    let read =
                        crate::quiet::fingerprint(&inner.db, inner.github.as_deref(), &timer).await;
                    let note = crate::quiet::note(&read);
                    // A store error reading the last run fails open.
                    let last = inner
                        .db
                        .handled_routine_inputs(timer.id)
                        .await
                        .ok()
                        .flatten();
                    if let (crate::quiet::Gate::Skip, Ok(fingerprint)) = (
                        crate::quiet::decide(&read, last.as_ref(), now, crate::quiet::MAX_QUIET),
                        &read,
                    ) {
                        match inner
                            .db
                            .skip_quiet_routine(
                                timer.id,
                                timer.due_at,
                                next,
                                now,
                                threadlane_store::QuietInputs {
                                    fingerprint,
                                    note: &note,
                                    max_age_ms: crate::quiet::millis(crate::quiet::MAX_QUIET),
                                },
                            )
                            .await
                        {
                            Ok(false) => {}
                            Ok(true)
                            | Err(
                                StoreError::Conflict(_)
                                | StoreError::NotFound { kind: "timer", .. },
                            ) => {
                                inner.hook.reach(scheduler::AFTER_FIRE)?;
                                continue;
                            }
                            Err(error) => return Err(error.into()),
                        }
                    }
                    Some(note)
                }
                _ => None,
            };
            match inner
                .db
                .fire_checked(
                    timer.id,
                    timer.due_at,
                    next,
                    now,
                    timer.watch_pr.as_deref(),
                    threadlane_store::FireNotes {
                        pr_watch: watch.as_ref(),
                        inputs: inputs.as_ref(),
                    },
                )
                .await
            {
                Ok(Inserted::New(_)) => {
                    lanes.insert(timer.lane_id);
                }
                Ok(Inserted::Duplicate(_)) => {}
                // Paused, cancelled, moved or deleted since the scan.
                Err(StoreError::Conflict(_) | StoreError::NotFound { kind: "timer", .. }) => {}
                Err(error) => return Err(error.into()),
            }
            inner.hook.reach(scheduler::AFTER_FIRE)?;
        }
        for lane in &lanes {
            inner.wake.wake(WakeTarget::Lane(*lane));
        }
        inner.hook.reach(scheduler::AFTER_WAKE)?;
        Ok(lanes.len())
    }
}

/// The client's routine: its fields checked and its zone known.
fn checked(recurrence: &Recurrence) -> Result<(), ApiError> {
    check(recurrence).map_err(ApiError::Invalid)
}

/// A timer of this hub, or not found.
async fn timer(db: &HubDb, id: TimerId) -> Result<Timer, ApiError> {
    db.timer(id)
        .await
        .map_err(api_error)?
        .filter(|timer| timer.category != TimerCategory::Dreaming)
        .ok_or_else(|| ApiError::NotFound(format!("timer {id}")))
}

/// A change refused because the timer has ended, as the client sees it.
fn ended(error: StoreError) -> ApiError {
    match error {
        StoreError::Conflict(message) => ApiError::Invalid(message),
        StoreError::NotFound { .. } => ApiError::NotFound(error.to_string()),
        other => api_error(other),
    }
}

/// Answers a [`TimerRequest`].
pub(crate) async fn handle(core: &HubCore, request: TimerRequest) -> Result<TimerReply, ApiError> {
    let inner = &core.inner;
    let db = &inner.db;
    match request {
        TimerRequest::List { project: name } => Ok(TimerReply::Timers {
            timers: db
                .project_timers(timer_project(db, name).await?.id)
                .await
                .map_err(api_error)?,
        }),
        TimerRequest::CreateRoutine {
            project: name,
            instruction,
            recurrence,
            client_request_id,
        } => {
            create_owner_routine(core, name, instruction, recurrence, client_request_id, None).await
        }
        TimerRequest::CreateRoutineSkippingLate {
            project: name,
            instruction,
            recurrence,
            client_request_id,
            grace_minutes,
        } => {
            create_owner_routine(
                core,
                name,
                instruction,
                recurrence,
                client_request_id,
                Some(grace_minutes),
            )
            .await
        }
        TimerRequest::RunOnce {
            timer: id,
            client_request_id,
        } => {
            if client_request_id.trim().is_empty() || client_request_id.len() > 128 {
                return Err(ApiError::Invalid("Invalid run request ID".into()));
            }
            let timer = db
                .run_routine_once(id, &client_request_id, inner.clock.now())
                .await
                .map_err(ended)?;
            inner.wake.wake(WakeTarget::Lane(timer.lane_id));
            Ok(TimerReply::Timer { timer })
        }
        TimerRequest::Pause { timer: id } => {
            timer(db, id).await?;
            Ok(TimerReply::Timer {
                timer: db.pause_timer(id).await.map_err(ended)?,
            })
        }
        TimerRequest::Resume { timer: id } => {
            let current = timer(db, id).await?;
            let now = inner.clock.now();
            let due_at = match (&current.recurrence, current.status) {
                (Some(recurrence), TimerStatus::Paused) if current.due_at <= now => Some(
                    next_occurrence(recurrence, current.due_at, now).map_err(ApiError::Invalid)?,
                ),
                _ => None,
            };
            Ok(TimerReply::Timer {
                timer: db.resume_timer(id, due_at).await.map_err(ended)?,
            })
        }
        TimerRequest::Edit {
            timer: id,
            instruction,
            recurrence,
        } => {
            timer(db, id).await?;
            let instruction = match instruction.as_deref().map(str::trim) {
                Some("") => return Err(ApiError::Invalid("the instruction is empty".into())),
                other => other,
            };
            if instruction.is_none() && recurrence.is_none() {
                return Err(ApiError::Invalid(
                    "give a new instruction, a new recurrence, or both".into(),
                ));
            }
            let now = inner.clock.now();
            let recurrence = match &recurrence {
                Some(recurrence) => {
                    checked(recurrence)?;
                    Some((
                        recurrence,
                        next_occurrence(recurrence, now, now).map_err(ApiError::Invalid)?,
                    ))
                }
                None => None,
            };
            Ok(TimerReply::Timer {
                timer: db.edit_timer(id, instruction, recurrence).await.map_err(
                    |error| match error {
                        StoreError::Invalid(why) => ApiError::Invalid(why),
                        other => ended(other),
                    },
                )?,
            })
        }
        TimerRequest::WatchPullRequest {
            timer: id,
            pull_request,
        } => {
            timer(db, id).await?;
            Ok(TimerReply::Timer {
                timer: db
                    .set_routine_pr_watch(id, pull_request.as_ref())
                    .await
                    .map_err(|error| match error {
                        StoreError::Invalid(why) => ApiError::Invalid(why),
                        other => ended(other),
                    })?,
            })
        }
        TimerRequest::SetTriageModel {
            timer: id,
            model,
            backend,
        } => {
            timer(db, id).await?;
            let model = match model.as_deref() {
                Some(model) => {
                    threadlane_core::triage::check_triage_model(model).map_err(ApiError::Invalid)?
                }
                None => None,
            };
            if let Some(backend) = backend {
                if model.is_none() {
                    return Err(ApiError::Invalid(
                        "Name the triage model the backend runs, or follow the project's setting without one."
                            .into(),
                    ));
                }
                let mut chosen = threadlane_core::triage::Triage::default();
                chosen.set(threadlane_core::triage::ROUTINE, Some(backend), "routine");
                threadlane_core::triage::check_triage_backends(
                    &chosen,
                    &core.configured_backends(),
                )
                .map_err(ApiError::Invalid)?;
            }
            Ok(TimerReply::Timer {
                timer: db
                    .set_routine_triage_model(id, model.as_deref(), backend)
                    .await
                    .map_err(|error| match error {
                        StoreError::Invalid(why) => ApiError::Invalid(why),
                        other => ended(other),
                    })?,
            })
        }
        TimerRequest::Cancel { timer: id } => {
            timer(db, id).await?;
            db.cancel_timer(id).await.map_err(ended)?;
            Ok(TimerReply::Timer {
                timer: timer(db, id).await?,
            })
        }
        other => Err(ApiError::Invalid(format!("unsupported request {other:?}"))),
    }
}

async fn timer_project(
    db: &HubDb,
    name: Option<String>,
) -> Result<threadlane_core::model::Project, ApiError> {
    match name {
        None => db.general_project().await.map_err(api_error),
        Some(name) => db
            .projects()
            .await
            .map_err(api_error)?
            .into_iter()
            .find(|project| project.name == name)
            .ok_or_else(|| ApiError::NotFound(format!("project {name:?}"))),
    }
}

async fn create_owner_routine(
    core: &HubCore,
    name: Option<String>,
    instruction: String,
    recurrence: Recurrence,
    client_request_id: String,
    grace_minutes: Option<u16>,
) -> Result<TimerReply, ApiError> {
    let inner = &core.inner;
    let db = &inner.db;
    let instruction = instruction.trim();
    if instruction.is_empty() {
        return Err(ApiError::Invalid("the instruction is empty".into()));
    }
    if client_request_id.trim().is_empty() {
        return Err(ApiError::Invalid("the client request id is empty".into()));
    }
    checked(&recurrence)?;
    let project = timer_project(db, name).await?;
    let now = inner.clock.now();
    let due_at = next_occurrence(&recurrence, now, now).map_err(ApiError::Invalid)?;
    let request = NewTimer {
        project_id: project.id,
        lane_id: project.lead_lane_id,
        agent_id: None,
        task_ref: None,
        category: TimerCategory::Schedule,
        due_at,
        recurrence: Some(recurrence),
        instruction: instruction.to_owned(),
        created_by: TimerCreator::User,
        created_by_call: Some(format!("client:{client_request_id}")),
        requested: true,
    };
    let timer = match grace_minutes {
        Some(grace) => db
            .create_routine_skipping_late(&request, grace)
            .await
            .map_err(|error| match error {
                StoreError::Invalid(why) => ApiError::Invalid(why),
                other => api_error(other),
            })?,
        None => db.create_timer(&request).await.map_err(api_error)?,
    };
    Ok(TimerReply::Timer { timer })
}
