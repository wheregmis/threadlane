//! Following each space's live run-status channel (#857), so the Lead chat
//! row changes as soon as a run starts, steps or ends instead of on the
//! next poll. A hub from before the channel answers that it does not offer
//! it; the app then keeps the stage-1 fast poll for that space and asks
//! again after [`LIVE_RETRY_UNSUPPORTED`], in case the hub was updated.

use std::collections::HashMap;
use std::time::Duration;

use threadlane_core::client::{ApiError, ProjectLeadStatus, RunStep};
use threadlane_core::ids::{RunId, TaskId};
use threadlane_core::live::{LiveAct, LiveCursor, LiveRun, LiveRunEvent, LiveRunUpdate, LiveRuns};
use threadlane_core::model::LaneKind;
use threadlane_core::time::Timestamp;

use crate::{Answer, AppState, LeadDraft, Part};

/// How long one live-status request waits for a change.
pub const LIVE_WAIT: Duration = Duration::from_secs(25);

/// How long the app waits before reconnecting after a live-status request
/// failed.
pub const LIVE_BACKOFF: Duration = Duration::from_secs(2);

/// How long a streamed reply stays after its run ended having sent it,
/// waiting for the finished message to arrive in the feed (#860).
pub const DRAFT_LINGER: Duration = Duration::from_secs(10);

/// How long the app keeps polling a hub that does not offer live status
/// before asking it again.
pub const LIVE_RETRY_UNSUPPORTED: Duration = Duration::from_secs(300);

/// One space's live follower.
#[derive(Debug, Default)]
pub(crate) struct LiveFollow {
    runs: LiveRuns,
    /// The last request answered, so the lead status comes from it.
    connected: bool,
    /// When the hub said it does not offer live status.
    unsupported_at: Option<Timestamp>,
    /// Acts pushed since the app last took them (#859), oldest first.
    acts: Vec<LiveAct>,
    /// When the app first saw each task a run created, so its card keeps
    /// its place while the run steps on.
    first_seen: HashMap<TaskId, Timestamp>,
}

/// What the follower of a space does after an answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiveNext {
    /// Ask again now.
    Follow,
    /// Wait [`LIVE_BACKOFF`], then ask again for a snapshot.
    Backoff,
    /// The hub does not offer it: stop and keep polling.
    Unsupported,
}

impl AppState {
    /// The cursor the follower of `space` asks with next; `None` asks for a
    /// snapshot.
    #[must_use]
    pub fn live_cursor(&self, space: &str) -> Option<LiveCursor> {
        self.live.get(space).and_then(|follow| follow.runs.cursor())
    }

    /// Whether the app should follow `space`'s live status now: always,
    /// except for [`LIVE_RETRY_UNSUPPORTED`] after its hub said it does not
    /// offer it.
    #[must_use]
    pub fn live_wanted(&self, space: &str, now: Timestamp) -> bool {
        self.live
            .get(space)
            .and_then(|follow| follow.unsupported_at)
            .is_none_or(|at| now.saturating_since(at) >= LIVE_RETRY_UNSUPPORTED)
    }

    /// Whether `space`'s lead status currently comes from its live channel,
    /// so it needs no fast poll.
    #[must_use]
    pub fn lead_is_live(&self, space: &str) -> bool {
        self.live.get(space).is_some_and(|follow| follow.connected)
    }

    /// Takes the answer to a live-status request for `space` and says what
    /// its follower does next.
    pub fn apply_live_runs(
        &mut self,
        space: &str,
        answer: Result<LiveRunUpdate, ApiError>,
        now: Timestamp,
    ) -> LiveNext {
        // An answer for a space unpaired meanwhile must not bring it back.
        if self.forgotten.contains(space) {
            return LiveNext::Unsupported;
        }
        let follow = self.live.entry(space.to_owned()).or_default();
        let update = match answer {
            Ok(update) => update,
            // A hub from before the channel cannot parse the request.
            Err(ApiError::Invalid(_)) => {
                follow.connected = false;
                follow.unsupported_at = Some(now);
                return LiveNext::Unsupported;
            }
            Err(_) => {
                follow.connected = false;
                follow.runs.reset();
                return LiveNext::Backoff;
            }
        };
        // The last draft each run sent in this answer, for a run that also
        // ended in it; a snapshot drops every draft whose run is gone.
        let drafted = Drafted {
            snapshot: update.snapshot.is_some(),
            last: update
                .events
                .iter()
                .filter_map(|event| match event {
                    LiveRunEvent::ReplyDraft { run_id, text } => Some((*run_id, text.clone())),
                    _ => None,
                })
                .collect(),
            now,
        };
        let started: Vec<String> = update
            .snapshot
            .iter()
            .flatten()
            .chain(update.events.iter().filter_map(|event| match event {
                LiveRunEvent::RunStarted { run } => Some(run),
                _ => None,
            }))
            .filter(|run| run.lane_kind == LaneKind::Lead)
            .map(|run| run.project.clone())
            .collect();
        let acts: Vec<LiveAct> = update
            .events
            .iter()
            .filter_map(|event| match event {
                LiveRunEvent::RunStep { act, .. } => act.clone(),
                _ => None,
            })
            .collect();
        if !follow.runs.apply(update) {
            // An answer out of step: start over from a snapshot.
            follow.runs.reset();
            return LiveNext::Follow;
        }
        follow.connected = true;
        follow.unsupported_at = None;
        follow.acts.extend(acts);
        let created: Vec<TaskId> = follow
            .runs
            .runs()
            .flat_map(|run| &run.acts)
            .filter_map(|act| match act {
                LiveAct::TaskCreated { task_id, .. } => Some(*task_id),
                _ => None,
            })
            .collect();
        follow.first_seen.retain(|task, _| created.contains(task));
        for task in created {
            follow.first_seen.entry(task).or_insert(now);
        }
        self.take_live_leads(space, &started, &drafted);
        LiveNext::Follow
    }

    /// The acts pushed for `space` since this was last called (#859), so the
    /// app reads what they name: decisions and tasks, or pull requests.
    pub fn take_live_acts(&mut self, space: &str) -> Vec<LiveAct> {
        self.live
            .get_mut(space)
            .map(|follow| std::mem::take(&mut follow.acts))
            .unwrap_or_default()
    }

    fn live_runs_in(&self, space: &str) -> impl Iterator<Item = &LiveRun> {
        self.live
            .get(space)
            .into_iter()
            .filter(|follow| follow.connected)
            .flat_map(|follow| follow.runs.runs())
    }

    /// The latest step of task `task`'s active run, as pushed live.
    #[must_use]
    pub fn live_task_step(&self, space: &str, task: TaskId) -> Option<&RunStep> {
        self.live_runs_in(space)
            .find(|run| run.task_id == Some(task))
            .and_then(|run| run.latest_step.as_ref())
    }

    /// The tasks `project`'s active lead run created, as pushed live, each
    /// with when the app first saw it (#859).
    pub(crate) fn live_created_tasks(
        &self,
        space: &str,
        project: &str,
    ) -> Vec<(Timestamp, TaskId, String, String)> {
        let Some(follow) = self.live.get(space).filter(|follow| follow.connected) else {
            return Vec::new();
        };
        follow
            .runs
            .runs()
            .filter(|run| run.lane_kind == LaneKind::Lead && run.project == project)
            .flat_map(|run| {
                run.acts.iter().filter_map(move |act| match act {
                    LiveAct::TaskCreated {
                        task_id,
                        title,
                        agent,
                    } => {
                        let at = follow
                            .first_seen
                            .get(task_id)
                            .copied()
                            .unwrap_or(run.started_at)
                            .max(run.started_at);
                        Some((at, *task_id, title.clone(), agent.clone()))
                    }
                    _ => None,
                })
            })
            .collect()
    }

    /// Sets every project's lead status in `space` from its live follower.
    /// A lead that started answers a message you were waiting on, even if
    /// its run already ended.
    fn take_live_leads(&mut self, space: &str, started: &[String], drafted: &Drafted) {
        let Some(follow) = self.live.get(space) else {
            return;
        };
        let running: HashMap<String, (Timestamp, Option<RunStep>)> = follow
            .runs
            .runs()
            .filter(|run| run.lane_kind == LaneKind::Lead)
            .map(|run| {
                (
                    run.project.clone(),
                    (run.started_at, run.latest_step.clone()),
                )
            })
            .collect();
        let drafts: HashMap<String, (RunId, Option<String>)> = follow
            .runs
            .runs()
            .filter(|run| run.lane_kind == LaneKind::Lead)
            .map(|run| (run.project.clone(), (run.run_id, run.reply_draft.clone())))
            .collect();
        let mut projects: Vec<String> = self
            .projects
            .keys()
            .filter(|(known, _)| known == space)
            .map(|(_, project)| project.clone())
            .collect();
        projects.extend(
            running
                .keys()
                .filter(|project| !self.project_absent(space, project))
                .cloned(),
        );
        projects.sort();
        projects.dedup();
        for project in projects {
            let (since, step) = running
                .get(&project)
                .cloned()
                .map_or((None, None), |(since, step)| (Some(since), step));
            let view = self
                .projects
                .entry((space.to_owned(), project.clone()))
                .or_default();
            take_draft(view, drafts.get(&project), drafted);
            if started.contains(&project) {
                view.awaiting = None;
            }
            if view.lead == since && view.lead_step == step {
                continue;
            }
            view.answers.insert(Part::Lead, Answer::Answered);
            // Newer than any refresh that started before it.
            self.lead_polls += 1;
            view.lead_reads = self.lead_polls;
            let stopped = since.is_none() && view.stopped;
            view.take_lead(ProjectLeadStatus {
                project,
                running_since: since,
                stopped,
                latest_step: step,
            });
        }
        if let Some(known) = self.spaces.iter_mut().find(|known| known.name == space) {
            known.leads = running
                .iter()
                .map(|(project, (since, _))| (project.clone(), *since))
                .collect();
            known.leads.sort();
        }
    }
}

/// What one answer said about drafts, besides the runs' state after it.
struct Drafted {
    snapshot: bool,
    last: HashMap<RunId, String>,
    now: Timestamp,
}

/// Takes what the live channel says about the reply `view`'s lead is
/// writing: `draft` is its active run and that run's draft, if it runs.
fn take_draft(
    view: &mut crate::ProjectView,
    draft: Option<&(RunId, Option<String>)>,
    drafted: &Drafted,
) {
    match draft {
        Some((run_id, Some(text)))
            if !view.replied.as_ref().is_some_and(|(replied, reply)| {
                crate::draft_of(*run_id, text, *replied, reply)
            }) =>
        {
            view.lead_draft = Some(LeadDraft {
                run_id: *run_id,
                text: text.clone(),
                ended_at: None,
            });
        }
        // Its run ended. The hub withdraws a draft it did not send, so one
        // still held was sent: it waits for its message. A snapshot after a
        // reconnect cannot tell, so it drops it.
        None => {
            let Some(held) = view.lead_draft.as_mut() else {
                return;
            };
            if held.ended_at.is_some() {
                // Lingering for its message; a reconnect cannot tell, so drop it.
                if drafted.snapshot {
                    view.lead_draft = None;
                }
                return;
            }
            match drafted.last.get(&held.run_id) {
                _ if drafted.snapshot => view.lead_draft = None,
                Some(text) if text.is_empty() => view.lead_draft = None,
                Some(text) => {
                    held.text.clone_from(text);
                    held.ended_at = Some(drafted.now);
                }
                None => held.ended_at = Some(drafted.now),
            }
        }
        // Running with nothing to show, or already replied.
        Some(_) => view.lead_draft = None,
    }
}
