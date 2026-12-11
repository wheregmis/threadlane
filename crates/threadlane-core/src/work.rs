//! Owner-facing routine activity and project outputs.
use crate::ids::{EventId, LaneId, RunId, TaskId, TimerId};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Occurrence {
    pub event: EventId,
    pub timer: TimerId,
    pub project: String,
    pub instruction: String,
    pub due: Timestamp,
    pub started: Option<Timestamp>,
    pub manual: bool,
    pub input_count: u32,
    pub status: String,
    pub result: Option<String>,
    pub tasks: Vec<TaskId>,
}

/// Where a [`RoutineRun`] sits in a project's run history, newest first: pass a row's
/// position as `before` to read the page after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCursor {
    pub at: Timestamp,
    /// A run's id, or minus the event id of an occurrence that started no run.
    pub key: i64,
}

/// One entry of a project's run history (#897): a run that consumed one of the
/// project's timer events, a failed or abandoned run of the project's lead, or a
/// routine occurrence that started no run (pending, dead or skipped).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoutineRun {
    pub position: RunCursor,
    /// `None` for an occurrence that started no run.
    pub run: Option<RunId>,
    pub lane: LaneId,
    /// The task whose lane ran it; `None` for the lead.
    pub task: Option<TaskId>,
    /// The timer whose event it consumed, if any: the one asked for when the
    /// history is one routine's, else the earliest.
    pub timer: Option<TimerId>,
    /// Every routine of the project whose event this run consumed, by id, when
    /// one run took events of several routines (#905). Empty when it consumed
    /// at most one routine's events, and from hubs before #905.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared_with: Vec<TimerId>,
    /// The timer event it consumed, if any.
    pub event: Option<EventId>,
    pub instruction: Option<String>,
    /// When the occurrence was due.
    pub due: Option<Timestamp>,
    pub started: Option<Timestamp>,
    pub ended: Option<Timestamp>,
    /// Run once from the app rather than at its time.
    pub manual: bool,
    /// The run's status (active, committed, failed, abandoned, stopped), or the
    /// event's (pending, dead, skipped) when no run started.
    pub status: String,
    /// How a committed run ended: sent, silent or deferred.
    pub outcome: Option<String>,
    /// The run's error as the session feed shows it, else the event's status reason.
    pub error: Option<String>,
    /// The run's final text, or the last message it sent, cut to 4000 characters.
    pub note: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scheduled {
    pub project: String,
    pub timer: TimerId,
    pub instruction: String,
    pub due: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UsageGroup {
    pub project: String,
    pub agent: String,
    pub backend: String,
    pub runs: u64,
    pub duration_ms: u64,
    pub tokens: u64,
    pub token_reports: u64,
    pub cost: f64,
    pub cost_reports: u64,
    /// Measured cache reuse; absent for older hubs or if the provider did not report it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache: Option<CacheUsage>,
    pub tasks: Vec<TaskId>,
}

/// Cached input and its matching denominator, excluding runs without a cache measurement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheUsage {
    pub read_tokens: u64,
    pub input_tokens: u64,
    pub reports: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OutputSource {
    PullRequest(String),
    Report(String),
    Attachment { event: EventId, index: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectOutput {
    pub name: String,
    pub at: Timestamp,
    pub source: OutputSource,
    pub task: Option<TaskId>,
    pub run: Option<RunId>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_group_from_an_older_hub_has_no_cache_measurement() {
        let old = serde_json::json!({
            "project": "repo", "agent": "Lead", "backend": "codex",
            "runs": 1, "duration_ms": 10, "tokens": 50, "token_reports": 1,
            "cost": 0.0, "cost_reports": 0, "tasks": [],
        });
        let group: UsageGroup = serde_json::from_value(old.clone()).unwrap();
        assert_eq!(group.cache, None);
        assert_eq!(serde_json::to_value(group).unwrap(), old);
    }
}
