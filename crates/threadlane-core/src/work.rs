//! Owner-facing routine activity and project outputs.
use crate::ids::{EventId, RunId, TaskId, TimerId};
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
