//! The unchanged-input gate for routine occurrences (T-0853). No model.
//!
//! Most scheduled lead runs read the project, find nothing new and stay
//! silent. Before such a routine wakes the lead, the hub fingerprints what
//! the run would look at: the routine's instruction, every task of the
//! project with its status, the project's pending decisions, the newest
//! event of the project that is not a routine occurrence, and, for each of
//! the project's GitHub repositories, the open pull requests (head, draft
//! flag, last update and check results) and open issues (last update). Each
//! occurrence records its fingerprint. When the routine's last scheduled
//! occurrence was consumed by a run that committed, fired less than
//! [`MAX_QUIET`] ago, and recorded the same fingerprint, the occurrence is
//! logged as skipped (`list_runs` shows it) and wakes nothing.
//!
//! Only ordinary recurring routines of the owner or an agent that wake the
//! lead are gated ([`gated`]): never a follow-up, a task's routine, a
//! pull-request watch (which has its own check, #910), Dreaming, or any
//! event. A user message, an answered decision, a task's result or stop,
//! and GitHub activity are events and wake as before; each also changes the
//! fingerprint, so the next occurrence after one wakes too. The gate fails
//! open: if any part cannot be read, the occurrence wakes the lead and
//! records why.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use serde_json::{Value as Json, json};
use sha2::{Digest, Sha256};
use threadlane_core::github::{GithubSource, normalize_remote};
use threadlane_core::model::{Timer, TimerCategory, TimerCreator};
use threadlane_core::store::OrgStore;
use threadlane_core::time::Timestamp;
use threadlane_store::{HandledInputs, HubDb};

/// The longest a routine stays quiet: after this long without a handled
/// run, an occurrence wakes the lead even if nothing changed. Half a day, so
/// a routine that runs daily or less often always wakes (a daily summary is
/// never swallowed), and an hourly scan still runs at least twice a day.
pub(crate) const MAX_QUIET: Duration = Duration::from_secs(12 * 60 * 60);

/// GitHub lists are read one page deep; a fuller list is not fingerprinted.
const PAGE: usize = 100;

/// Whether occurrences of `timer` go through the gate.
pub(crate) fn gated(timer: &Timer) -> bool {
    timer.category == TimerCategory::Schedule
        && timer.recurrence.is_some()
        && timer.task_ref.is_none()
        && timer.watch_pr.is_none()
        && matches!(timer.created_by, TimerCreator::User | TimerCreator::Agent)
}

/// What the gate decides for one occurrence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Gate {
    Wake,
    Skip,
}

/// Skip only when `current` was read, equals the fingerprint the last
/// handled run recorded, and that run fired less than `max_age` ago.
pub(crate) fn decide(
    current: &Result<String, String>,
    last: Option<&HandledInputs>,
    now: Timestamp,
    max_age: Duration,
) -> Gate {
    match (current, last) {
        (Ok(fingerprint), Some(last))
            if *fingerprint == last.fingerprint && now.saturating_since(last.at) < max_age =>
        {
            Gate::Skip
        }
        _ => Gate::Wake,
    }
}

/// `max_age` in milliseconds, as the store compares it.
pub(crate) fn millis(max_age: Duration) -> i64 {
    i64::try_from(max_age.as_millis()).unwrap_or(i64::MAX)
}

/// What an occurrence records: its fingerprint, or why there is none.
pub(crate) fn note(read: &Result<String, String>) -> Json {
    match read {
        Ok(fingerprint) => json!({ "fingerprint": fingerprint }),
        Err(error) => json!({ "error": error }),
    }
}

/// The fingerprint of what `timer`'s lead would look at, or why it could
/// not be read.
pub(crate) async fn fingerprint(
    db: &HubDb,
    github: Option<&dyn GithubSource>,
    timer: &Timer,
) -> Result<String, String> {
    let hub = db
        .routine_inputs(timer)
        .await
        .map_err(|error| error.to_string())?;
    let repositories = db
        .repositories(timer.project_id)
        .await
        .map_err(|error| error.to_string())?;
    let mut repos = BTreeMap::new();
    for repository in repositories {
        let Some(name) = normalize_remote(&repository.remote_url)
            .and_then(|key| key.strip_prefix("github.com/").map(str::to_owned))
        else {
            continue;
        };
        let github =
            github.ok_or_else(|| format!("GitHub is not readable here, so {name} is unknown"))?;
        repos.insert(name.clone(), github_inputs(github, &name).await?);
    }
    Ok(digest(&json!({
        "instruction": timer.instruction,
        "hub": hub,
        "github": repos,
    })))
}

fn digest(inputs: &Json) -> String {
    let digest = Sha256::digest(inputs.to_string().as_bytes());
    digest.iter().fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// One repository's open pull requests and issues, as canonical JSON.
async fn github_inputs(github: &dyn GithubSource, repository: &str) -> Result<Json, String> {
    let pulls = list(
        github,
        &format!("repos/{repository}/pulls?state=open&per_page={PAGE}"),
    )
    .await?;
    let mut prs = Vec::with_capacity(pulls.len());
    for pull in &pulls {
        let number = pull["number"]
            .as_u64()
            .ok_or_else(|| format!("a pull request of {repository} has no number"))?;
        let head = pull["head"]["sha"]
            .as_str()
            .ok_or_else(|| format!("{repository}#{number} has no head commit"))?;
        let path = format!("repos/{repository}/commits/{head}/check-runs?per_page={PAGE}");
        let runs = github
            .read(&path)
            .await
            .map_err(|error| error.to_string())?
            .ok_or_else(|| format!("GitHub has no check runs for {repository}#{number}"))?;
        let mut checks = checks(&runs).ok_or_else(|| format!("GitHub answered {path} oddly"))?;
        checks.sort();
        prs.push(json!([
            number,
            head,
            pull["draft"],
            pull["updated_at"],
            checks
        ]));
    }
    prs.sort_by_key(|pr| pr[0].as_u64());
    let mut issues: Vec<Json> = list(
        github,
        &format!("repos/{repository}/issues?state=open&per_page={PAGE}"),
    )
    .await?
    .iter()
    .map(|issue| json!([issue["number"], issue["updated_at"]]))
    .collect();
    issues.sort_by_key(|issue| issue[0].as_u64());
    Ok(json!({ "pulls": prs, "issues": issues }))
}

/// Each check run as `[name, conclusion]`, `running` while unfinished.
fn checks(runs: &Json) -> Option<Vec<(String, String)>> {
    let runs = runs.get("check_runs")?.as_array()?;
    Some(
        runs.iter()
            .map(|run| {
                let name = run["name"].as_str().unwrap_or_default().to_owned();
                let conclusion = if run["status"] == "completed" {
                    run["conclusion"].as_str().unwrap_or("none").to_owned()
                } else {
                    "running".to_owned()
                };
                (name, conclusion)
            })
            .collect(),
    )
}

/// A one-page GitHub list; a full page may hide more, so it is an error.
async fn list(github: &dyn GithubSource, path: &str) -> Result<Vec<Json>, String> {
    let answer = github
        .read(path)
        .await
        .map_err(|error| error.to_string())?
        .ok_or_else(|| format!("GitHub has nothing at {path}"))?;
    let items = answer
        .as_array()
        .ok_or_else(|| format!("GitHub answered {path} with something other than a list"))?;
    if items.len() >= PAGE {
        return Err(format!("{path} has more than one page"));
    }
    Ok(items.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use threadlane_core::ids::{LaneId, ProjectId, TaskId, TimerId};
    use threadlane_core::model::{PrWatch, Recurrence, Rule, TimerStatus};

    const HOUR: Duration = Duration::from_secs(60 * 60);

    fn handled(fingerprint: &str, at: i64) -> HandledInputs {
        HandledInputs {
            fingerprint: fingerprint.into(),
            at: Timestamp::from_millis(at),
        }
    }

    fn at_hours(hours: i64) -> Timestamp {
        Timestamp::from_millis(hours * 3_600_000)
    }

    fn routine(created_by: TimerCreator) -> Timer {
        Timer {
            id: TimerId(1),
            project_id: ProjectId(1),
            lane_id: LaneId(1),
            agent_id: None,
            task_ref: None,
            category: TimerCategory::Schedule,
            due_at: Timestamp::from_millis(0),
            recurrence: Some(Recurrence {
                rule: Rule::Interval { minutes: 60 },
                zone: "UTC".into(),
            }),
            missed_grace_minutes: None,
            watch_pr: None,
            triage_model: None,
            triage_backend: None,
            instruction: "Scan the open pull requests.".into(),
            status: TimerStatus::Active,
            created_by,
            created_by_call: None,
            last_fired_at: None,
            fire_count: 0,
            requested: true,
        }
    }

    #[test]
    fn only_ordinary_recurring_routines_of_the_owner_or_an_agent_are_gated() {
        assert!(gated(&routine(TimerCreator::User)));
        assert!(gated(&routine(TimerCreator::Agent)));

        let excluded = [
            (
                "follow-up",
                Timer {
                    category: TimerCategory::FollowUp,
                    recurrence: None,
                    ..routine(TimerCreator::Agent)
                },
            ),
            (
                "one-off schedule",
                Timer {
                    recurrence: None,
                    ..routine(TimerCreator::User)
                },
            ),
            (
                "task routine",
                Timer {
                    task_ref: Some(TaskId(4)),
                    ..routine(TimerCreator::Agent)
                },
            ),
            (
                "pull-request watch",
                Timer {
                    watch_pr: Some(Box::new(PrWatch {
                        repository: "owner/name".into(),
                        number: 7,
                    })),
                    ..routine(TimerCreator::User)
                },
            ),
            (
                "dreaming",
                Timer {
                    category: TimerCategory::Dreaming,
                    created_by: TimerCreator::System,
                    ..routine(TimerCreator::System)
                },
            ),
            ("system routine", routine(TimerCreator::System)),
        ];
        for (kind, timer) in excluded {
            assert!(!gated(&timer), "a {kind} must never be gated");
        }
    }

    #[test]
    fn unchanged_inputs_since_a_handled_run_skip() {
        let last = handled("abc", 0);
        assert_eq!(
            decide(&Ok("abc".into()), Some(&last), at_hours(1), MAX_QUIET),
            Gate::Skip
        );
    }

    #[test]
    fn changed_inputs_wake() {
        let last = handled("abc", 0);
        assert_eq!(
            decide(&Ok("def".into()), Some(&last), at_hours(1), MAX_QUIET),
            Gate::Wake
        );
    }

    #[test]
    fn no_handled_run_wakes() {
        assert_eq!(
            decide(&Ok("abc".into()), None, at_hours(1), MAX_QUIET),
            Gate::Wake
        );
    }

    #[test]
    fn an_unreadable_fingerprint_fails_open() {
        let last = handled("abc", 0);
        let read = Err("gh: HTTP 403".into());
        assert_eq!(
            decide(&read, Some(&last), at_hours(1), MAX_QUIET),
            Gate::Wake
        );
        assert_eq!(note(&read)["error"], "gh: HTTP 403");
        assert!(note(&read).get("fingerprint").is_none());
    }

    #[test]
    fn a_long_quiet_wakes_twice_a_day() {
        let last = handled("abc", 0);
        assert_eq!(
            decide(&Ok("abc".into()), Some(&last), at_hours(11), MAX_QUIET),
            Gate::Skip
        );
        assert_eq!(
            decide(&Ok("abc".into()), Some(&last), at_hours(12), MAX_QUIET),
            Gate::Wake
        );
        assert_eq!(millis(HOUR), 3_600_000);
    }

    #[test]
    fn the_digest_is_stable_and_sees_every_part() {
        let a =
            json!({"instruction": "scan", "hub": {"tasks": [[1, "running", ""]]}, "github": {}});
        assert_eq!(digest(&a), digest(&a.clone()));
        assert_eq!(digest(&a).len(), 64);
        let b = json!({"instruction": "scan", "hub": {"tasks": [[1, "done", ""]]}, "github": {}});
        assert_ne!(digest(&a), digest(&b));
    }

    #[test]
    fn check_runs_name_their_result_or_running() {
        let runs = json!({"check_runs": [
            {"name": "test", "status": "completed", "conclusion": "failure"},
            {"name": "lint", "status": "in_progress", "conclusion": null},
        ]});
        assert_eq!(
            checks(&runs).unwrap(),
            vec![
                ("test".to_owned(), "failure".to_owned()),
                ("lint".to_owned(), "running".to_owned()),
            ]
        );
        assert!(checks(&json!({"message": "nope"})).is_none());
    }
}
