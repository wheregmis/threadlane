//! The live run-status channel (#857): which runs are active right now and
//! what each did last, pushed as it happens.
//!
//! Nothing here is durable. The hub keeps a short in-memory log of
//! [`LiveRunEvent`]s numbered within one hub process (its `epoch`). A client
//! follows it with [`crate::client::HubApi::live_runs`], a long poll like the
//! feed. A client that starts, reconnects, falls behind the log, or meets a
//! restarted hub gets a [`LiveRunUpdate::snapshot`] of the active runs
//! instead of old transient states, so a reconnect shows the current state
//! only. It is kept apart from the durable feed cursor on purpose.
//!
//! A hub without the channel answers the request with
//! [`crate::client::ApiError::Invalid`]; clients then keep polling.
//!
//! What a run does that the owner sees as a card (#859), such as creating a
//! task or opening a decision, rides on a [`LiveRunEvent::RunStep`] as a
//! [`LiveAct`], so a client from before acts reads it as an ordinary step.
//! The durable records (the task, the decision) stay the source of truth;
//! an act only tells a client to show and fetch them now.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::client::RunStep;
use crate::ids::{DecisionId, LaneId, ProjectId, RunId, TaskId};
use crate::model::LaneKind;
use crate::time::Timestamp;

/// Where a follower stands in one hub process's live log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LiveCursor {
    /// Chosen afresh each time the hub starts; a cursor from another epoch
    /// gets a snapshot.
    pub epoch: u64,
    /// The last event seen; events are numbered from 1 without gaps.
    pub seq: u64,
}

/// An active run as the live channel describes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRun {
    pub run_id: RunId,
    pub lane_id: LaneId,
    pub lane_kind: LaneKind,
    pub project_id: ProjectId,
    /// The project's name when the run started.
    pub project: String,
    /// The task a task lane works.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<TaskId>,
    pub started_at: Timestamp,
    /// Its latest step, if any was recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_step: Option<RunStep>,
    /// The direct reply a lead run is writing, as it stands, when the
    /// space streams replies (#860). Never stored: the finished reply
    /// arrives through the feed, and this ends with the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply_draft: Option<String>,
    /// What it did so far that shows as a card, oldest first (#859).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acts: Vec<LiveAct>,
}

/// Something a run did that the owner sees as a native card (#859).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "act", rename_all = "snake_case")]
#[non_exhaustive]
pub enum LiveAct {
    /// It created a task.
    TaskCreated {
        task_id: TaskId,
        title: String,
        /// The agent the task is for.
        agent: String,
    },
    /// It opened a decision that waits on the owner.
    DecisionOpened {
        decision_id: DecisionId,
        question: String,
    },
    /// It opened or changed a pull request of `task_id`, whose pull requests
    /// a client should read again.
    PullRequest { task_id: TaskId },
}

impl LiveAct {
    /// The words of the step that carries it.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Self::TaskCreated { task_id, title, .. } => format!("Created {task_id}: {title}"),
            Self::DecisionOpened { decision_id, .. } => format!("Asked you ({decision_id})"),
            Self::PullRequest { task_id } => format!("Updated a pull request of {task_id}"),
        }
    }
}

/// One change to the set of active runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
#[non_exhaustive]
pub enum LiveRunEvent {
    /// A run began. Replaces any run the follower holds for the same lane.
    RunStarted { run: LiveRun },
    /// An active run recorded a step, and with it maybe an act.
    RunStep {
        run_id: RunId,
        step: RunStep,
        /// What the step did that shows as a card (#859).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        act: Option<LiveAct>,
    },
    /// A run ended, however it ended.
    RunEnded { run_id: RunId, ended_at: Timestamp },
    /// The reply a lead run is writing, in full as it stands (#860). An
    /// empty `text` withdraws it: the text was narration before a tool
    /// call, not the reply.
    ReplyDraft { run_id: RunId, text: String },
}

/// The answer to a live-runs request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveRunUpdate {
    /// Pass it back to get what happens next.
    pub cursor: LiveCursor,
    /// The runs active now, replacing everything the follower holds. Sent
    /// instead of history when the follower has no usable cursor.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<Vec<LiveRun>>,
    /// What happened after the cursor (or the snapshot), oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub events: Vec<LiveRunEvent>,
}

/// A follower's picture of the active runs, built from updates in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveRuns {
    cursor: Option<LiveCursor>,
    runs: BTreeMap<RunId, LiveRun>,
}

impl LiveRuns {
    /// The cursor to ask with next; `None` asks for a snapshot.
    #[must_use]
    pub fn cursor(&self) -> Option<LiveCursor> {
        self.cursor
    }

    /// Forgets the cursor, so the next request gets a snapshot. The runs
    /// held stay until it arrives.
    pub fn reset(&mut self) {
        self.cursor = None;
    }

    /// Takes an update. An update that does not continue from the held
    /// cursor (an older or repeated answer) is ignored; returns whether it
    /// was applied.
    pub fn apply(&mut self, update: LiveRunUpdate) -> bool {
        if update.snapshot.is_none() {
            let continues = self.cursor.is_some_and(|held| {
                held.epoch == update.cursor.epoch
                    && held.seq + update.events.len() as u64 == update.cursor.seq
            });
            if !continues {
                return false;
            }
        }
        if let Some(snapshot) = update.snapshot {
            self.runs = snapshot.into_iter().map(|run| (run.run_id, run)).collect();
        }
        for event in update.events {
            self.take(event);
        }
        self.cursor = Some(update.cursor);
        true
    }

    fn take(&mut self, event: LiveRunEvent) {
        match event {
            LiveRunEvent::RunStarted { run } => {
                self.runs.retain(|_, held| held.lane_id != run.lane_id);
                self.runs.insert(run.run_id, run);
            }
            LiveRunEvent::RunStep { run_id, step, act } => {
                if let Some(run) = self.runs.get_mut(&run_id) {
                    run.latest_step = Some(step);
                    if let Some(act) = act
                        && !run.acts.contains(&act)
                    {
                        run.acts.push(act);
                    }
                }
            }
            LiveRunEvent::RunEnded { run_id, .. } => {
                self.runs.remove(&run_id);
            }
            LiveRunEvent::ReplyDraft { run_id, text } => {
                if let Some(run) = self.runs.get_mut(&run_id) {
                    run.reply_draft = Some(text).filter(|text| !text.is_empty());
                }
            }
        }
    }

    /// The active runs, oldest run first.
    pub fn runs(&self) -> impl Iterator<Item = &LiveRun> {
        self.runs.values()
    }

    /// The active lead run of the project named `project`, if any.
    #[must_use]
    pub fn lead(&self, project: &str) -> Option<&LiveRun> {
        self.runs
            .values()
            .find(|run| run.lane_kind == LaneKind::Lead && run.project == project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: i64, lane: i64, project: &str) -> LiveRun {
        LiveRun {
            run_id: RunId(id),
            lane_id: LaneId(lane),
            lane_kind: LaneKind::Lead,
            project_id: ProjectId(1),
            project: project.to_owned(),
            task_id: None,
            started_at: Timestamp::from_millis(id),
            latest_step: None,
            reply_draft: None,
            acts: Vec::new(),
        }
    }

    fn step(words: &str) -> RunStep {
        RunStep {
            kind: "tool_use".to_owned(),
            description: words.to_owned(),
            at: Timestamp::from_millis(5),
        }
    }

    fn cursor(epoch: u64, seq: u64) -> LiveCursor {
        LiveCursor { epoch, seq }
    }

    #[test]
    fn events_apply_in_order_after_a_snapshot() {
        let mut live = LiveRuns::default();
        assert!(live.apply(LiveRunUpdate {
            cursor: cursor(7, 2),
            snapshot: Some(vec![run(1, 10, "api")]),
            events: Vec::new(),
        }));
        assert!(live.lead("api").is_some());
        assert!(live.apply(LiveRunUpdate {
            cursor: cursor(7, 5),
            snapshot: None,
            events: vec![
                LiveRunEvent::RunEnded {
                    run_id: RunId(1),
                    ended_at: Timestamp::from_millis(9),
                },
                LiveRunEvent::RunStarted {
                    run: run(2, 10, "api"),
                },
                LiveRunEvent::RunStep {
                    run_id: RunId(2),
                    step: step("Read the notes"),
                    act: None,
                },
            ],
        }));
        let lead = live.lead("api").unwrap();
        assert_eq!(lead.run_id, RunId(2));
        assert_eq!(lead.latest_step, Some(step("Read the notes")));
        assert_eq!(live.cursor(), Some(cursor(7, 5)));
    }

    #[test]
    fn a_stale_or_gapped_update_is_ignored() {
        let mut live = LiveRuns::default();
        // Events without a snapshot need a cursor to continue from.
        assert!(!live.apply(LiveRunUpdate {
            cursor: cursor(7, 1),
            snapshot: None,
            events: vec![LiveRunEvent::RunStarted {
                run: run(1, 10, "api")
            }],
        }));
        live.apply(LiveRunUpdate {
            cursor: cursor(7, 3),
            snapshot: Some(Vec::new()),
            events: Vec::new(),
        });
        // A repeated answer, and one from another hub process.
        let late = LiveRunUpdate {
            cursor: cursor(7, 3),
            snapshot: None,
            events: vec![LiveRunEvent::RunStarted {
                run: run(1, 10, "api"),
            }],
        };
        assert!(!live.apply(late));
        assert!(!live.apply(LiveRunUpdate {
            cursor: cursor(8, 4),
            snapshot: None,
            events: vec![LiveRunEvent::RunStarted {
                run: run(1, 10, "api")
            }],
        }));
        assert!(live.lead("api").is_none());
    }

    #[test]
    fn a_snapshot_replaces_everything_held() {
        let mut live = LiveRuns::default();
        live.apply(LiveRunUpdate {
            cursor: cursor(1, 4),
            snapshot: Some(vec![run(1, 10, "api"), run(2, 11, "web")]),
            events: Vec::new(),
        });
        live.reset();
        assert_eq!(live.cursor(), None);
        assert_eq!(live.runs().count(), 2, "held until the snapshot arrives");
        // The hub restarted: only what runs now survives.
        live.apply(LiveRunUpdate {
            cursor: cursor(2, 0),
            snapshot: Some(vec![run(3, 11, "web")]),
            events: Vec::new(),
        });
        assert!(live.lead("api").is_none());
        assert_eq!(live.lead("web").unwrap().run_id, RunId(3));
    }

    #[test]
    fn a_reply_draft_grows_is_withdrawn_and_ends_with_its_run() {
        let mut live = LiveRuns::default();
        live.apply(LiveRunUpdate {
            cursor: cursor(1, 0),
            snapshot: Some(vec![run(1, 10, "api")]),
            events: Vec::new(),
        });
        let draft = |text: &str| LiveRunEvent::ReplyDraft {
            run_id: RunId(1),
            text: text.to_owned(),
        };
        live.apply(LiveRunUpdate {
            cursor: cursor(1, 2),
            snapshot: None,
            events: vec![draft("Let me"), draft("Let me check.")],
        });
        assert_eq!(
            live.lead("api").unwrap().reply_draft.as_deref(),
            Some("Let me check.")
        );
        // Narration before a tool call is withdrawn.
        live.apply(LiveRunUpdate {
            cursor: cursor(1, 3),
            snapshot: None,
            events: vec![draft("")],
        });
        assert_eq!(live.lead("api").unwrap().reply_draft, None);
        // A draft for a run the follower does not hold changes nothing.
        live.apply(LiveRunUpdate {
            cursor: cursor(1, 5),
            snapshot: None,
            events: vec![
                draft("The answer is 4."),
                LiveRunEvent::ReplyDraft {
                    run_id: RunId(9),
                    text: "stray".to_owned(),
                },
            ],
        });
        assert_eq!(
            live.lead("api").unwrap().reply_draft.as_deref(),
            Some("The answer is 4.")
        );
        live.apply(LiveRunUpdate {
            cursor: cursor(1, 6),
            snapshot: None,
            events: vec![LiveRunEvent::RunEnded {
                run_id: RunId(1),
                ended_at: Timestamp::from_millis(9),
            }],
        });
        assert!(live.lead("api").is_none());
    }

    #[test]
    fn updates_round_trip_through_json() {
        let update = LiveRunUpdate {
            cursor: cursor(1, 2),
            snapshot: None,
            events: vec![
                LiveRunEvent::RunStarted {
                    run: run(1, 10, "api"),
                },
                LiveRunEvent::RunStep {
                    run_id: RunId(1),
                    step: step("Ran tests"),
                    act: None,
                },
                LiveRunEvent::ReplyDraft {
                    run_id: RunId(1),
                    text: "Done".to_owned(),
                },
            ],
        };
        let json = serde_json::to_value(&update).unwrap();
        assert_eq!(json["events"][0]["event"], "run_started");
        assert_eq!(json["events"][1]["event"], "run_step");
        assert_eq!(json["events"][2]["event"], "reply_draft");
        assert!(json["events"][0]["run"].get("reply_draft").is_none());
        assert_eq!(
            serde_json::from_value::<LiveRunUpdate>(json).unwrap(),
            update
        );
    }

    #[test]
    fn acts_gather_on_their_run_once_and_old_clients_read_a_step() {
        let mut live = LiveRuns::default();
        live.apply(LiveRunUpdate {
            cursor: cursor(1, 0),
            snapshot: Some(vec![run(1, 10, "api")]),
            events: Vec::new(),
        });
        let act = LiveAct::TaskCreated {
            task_id: TaskId(765),
            title: "Fix login".to_owned(),
            agent: "Backend Developer".to_owned(),
        };
        let event = LiveRunEvent::RunStep {
            run_id: RunId(1),
            step: step(&act.describe()),
            act: Some(act.clone()),
        };
        assert!(live.apply(LiveRunUpdate {
            cursor: cursor(1, 2),
            snapshot: None,
            events: vec![event.clone(), event.clone()],
        }));
        let lead = live.lead("api").unwrap();
        assert_eq!(lead.acts, vec![act]);
        assert_eq!(
            lead.latest_step.as_ref().unwrap().description,
            "Created T-0765: Fix login"
        );
        // A client from before acts reads the same event as a plain step.
        #[derive(serde::Deserialize)]
        #[serde(tag = "event", rename_all = "snake_case")]
        enum Before {
            RunStep { run_id: RunId, step: RunStep },
        }
        let json = serde_json::to_value(&event).unwrap();
        assert_eq!(json["act"]["act"], "task_created");
        let Before::RunStep { run_id, step } = serde_json::from_value(json).unwrap();
        assert_eq!(
            (run_id, step.description.as_str()),
            (RunId(1), "Created T-0765: Fix login")
        );
    }

    /// The events as a client from before drafts (#860) defined them.
    #[derive(Debug, Deserialize)]
    #[serde(tag = "event", rename_all = "snake_case")]
    #[allow(
        dead_code,
        clippy::enum_variant_names,
        reason = "only parsed, under the previous names"
    )]
    enum PreviousEvent {
        RunStarted {
            run: LiveRun,
        },
        RunStep {
            run_id: RunId,
            step: RunStep,
            #[serde(default)]
            act: Option<LiveAct>,
        },
        RunEnded {
            run_id: RunId,
            ended_at: Timestamp,
        },
    }

    #[derive(Debug, Deserialize)]
    #[allow(dead_code, reason = "only parsed")]
    struct PreviousUpdate {
        cursor: LiveCursor,
        #[serde(default)]
        snapshot: Option<Vec<LiveRun>>,
        #[serde(default)]
        events: Vec<PreviousEvent>,
    }

    #[test]
    fn a_client_from_before_drafts_asks_without_them_and_reads_what_it_gets() {
        use crate::client::ClientRequest;
        // Its request, which never named drafts, asks for none.
        let old: ClientRequest = serde_json::from_str(r#"{"op":"live_runs","wait_ms":5}"#).unwrap();
        assert_eq!(
            old,
            ClientRequest::LiveRuns {
                after: None,
                wait_ms: 5,
                drafts: false
            }
        );
        // A new client asking without drafts sends what an old hub expects.
        assert_eq!(
            serde_json::to_string(&old).unwrap(),
            r#"{"op":"live_runs","wait_ms":5}"#
        );
        // What a hub sends a follower without drafts parses as before.
        let update = LiveRunUpdate {
            cursor: cursor(7, 2),
            snapshot: Some(vec![run(1, 10, "api")]),
            events: vec![LiveRunEvent::RunEnded {
                run_id: RunId(1),
                ended_at: Timestamp::from_millis(9),
            }],
        };
        let wire = serde_json::to_string(&update).unwrap();
        serde_json::from_str::<PreviousUpdate>(&wire).unwrap();
        // A draft would not: hence the hub leaves it out for that client.
        let draft = LiveRunUpdate {
            events: vec![LiveRunEvent::ReplyDraft {
                run_id: RunId(1),
                text: "Hi".to_owned(),
            }],
            ..update
        };
        let wire = serde_json::to_string(&draft).unwrap();
        assert!(serde_json::from_str::<PreviousUpdate>(&wire).is_err());
    }
}
