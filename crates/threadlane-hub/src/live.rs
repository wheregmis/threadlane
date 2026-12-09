//! The hub's side of the live run-status channel (#857): a short in-memory
//! log of run starts, steps and ends, numbered within this hub process.
//!
//! Nothing here touches the database. Each event is recorded after the
//! write it describes has committed, so a snapshot read from the database
//! after taking the log's position already holds every event up to it;
//! events after it may repeat what the snapshot shows, which a follower
//! applies harmlessly.

use std::collections::hash_map::RandomState;
use std::collections::{HashMap, VecDeque};
use std::hash::BuildHasher;
use std::sync::Mutex;

use threadlane_core::client::RunStep;
use threadlane_core::ids::{LaneId, RunId};
use threadlane_core::live::{LiveAct, LiveCursor, LiveRun, LiveRunEvent};
use threadlane_core::time::Timestamp;
use tokio::sync::watch;

/// How many events the log keeps. A follower further behind gets a snapshot.
const KEEP: usize = 1024;

/// What a follower at a given cursor should get.
#[derive(Debug, PartialEq)]
pub(crate) enum Since {
    /// The events after its cursor, possibly none, and the new cursor.
    Events(LiveCursor, Vec<LiveRunEvent>),
    /// A snapshot, read after this position.
    Snapshot(LiveCursor),
}

#[derive(Debug, Default)]
struct State {
    seq: u64,
    log: VecDeque<(u64, LiveRunEvent)>,
    /// The run each lane is known to be running, to end it when the lane's
    /// lease ends without a run ending (a crash, an expired lease).
    lanes: HashMap<LaneId, RunId>,
    /// The acts each active run was announced with, so one is sent once.
    acts: HashMap<RunId, Vec<LiveAct>>,
}

#[derive(Debug)]
pub(crate) struct LiveLog {
    epoch: u64,
    state: Mutex<State>,
    changed: watch::Sender<u64>,
}

impl Default for LiveLog {
    fn default() -> Self {
        Self {
            // Different in every hub process, so a follower notices a restart.
            epoch: RandomState::new().hash_one(std::process::id()),
            state: Mutex::default(),
            changed: watch::Sender::new(0),
        }
    }
}

impl LiveLog {
    fn record(&self, state: &mut State, event: LiveRunEvent) {
        state.seq += 1;
        state.log.push_back((state.seq, event));
        while state.log.len() > KEEP {
            state.log.pop_front();
        }
        let seq = state.seq;
        self.changed.send_replace(seq);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("live log lock poisoned")
    }

    /// A run began.
    pub(crate) fn started(&self, run: LiveRun, at: Timestamp) {
        let mut state = self.lock();
        if let Some(previous) = state.lanes.insert(run.lane_id, run.run_id)
            && previous != run.run_id
        {
            state.acts.remove(&previous);
            self.record(
                &mut state,
                LiveRunEvent::RunEnded {
                    run_id: previous,
                    ended_at: at,
                },
            );
        }
        self.record(&mut state, LiveRunEvent::RunStarted { run });
    }

    /// An active run recorded a step.
    pub(crate) fn step(&self, run_id: RunId, step: RunStep) {
        let mut state = self.lock();
        self.record(
            &mut state,
            LiveRunEvent::RunStep {
                run_id,
                step,
                act: None,
            },
        );
    }

    /// An active run did something that shows as a card (#859). Each act is
    /// announced once per run, as a step that names it.
    pub(crate) fn acted(&self, run_id: RunId, act: LiveAct, at: Timestamp) {
        let mut state = self.lock();
        let seen = state.acts.entry(run_id).or_default();
        if seen.contains(&act) {
            return;
        }
        seen.push(act.clone());
        let step = RunStep {
            kind: "act".to_owned(),
            description: act.describe(),
            at,
        };
        self.record(
            &mut state,
            LiveRunEvent::RunStep {
                run_id,
                step,
                act: Some(act),
            },
        );
    }

    /// A run ended.
    pub(crate) fn ended(&self, run_id: RunId, at: Timestamp) {
        let mut state = self.lock();
        state.lanes.retain(|_, run| *run != run_id);
        state.acts.remove(&run_id);
        self.record(
            &mut state,
            LiveRunEvent::RunEnded {
                run_id,
                ended_at: at,
            },
        );
    }

    /// A lane's lease ended; any run it was known to run has ended too.
    pub(crate) fn lane_ended(&self, lane: LaneId, at: Timestamp) {
        let mut state = self.lock();
        if let Some(run_id) = state.lanes.remove(&lane) {
            state.acts.remove(&run_id);
            self.record(
                &mut state,
                LiveRunEvent::RunEnded {
                    run_id,
                    ended_at: at,
                },
            );
        }
    }

    /// Remembers the runs a snapshot found, so a lane whose lease ends
    /// later ends its run for followers too, across a hub restart.
    pub(crate) fn known(&self, runs: &[LiveRun]) {
        let mut state = self.lock();
        for run in runs {
            state.lanes.entry(run.lane_id).or_insert(run.run_id);
            let seen = state.acts.entry(run.run_id).or_default();
            for act in &run.acts {
                if !seen.contains(act) {
                    seen.push(act.clone());
                }
            }
        }
    }

    /// What a follower at `after` gets now.
    pub(crate) fn since(&self, after: Option<LiveCursor>) -> Since {
        let state = self.lock();
        let now = LiveCursor {
            epoch: self.epoch,
            seq: state.seq,
        };
        let Some(after) = after.filter(|after| after.epoch == self.epoch && after.seq <= state.seq)
        else {
            return Since::Snapshot(now);
        };
        let oldest = state.log.front().map_or(state.seq + 1, |(seq, _)| *seq);
        if after.seq + 1 < oldest {
            return Since::Snapshot(now);
        }
        let events = state
            .log
            .iter()
            .filter(|(seq, _)| *seq > after.seq)
            .map(|(_, event)| event.clone())
            .collect();
        Since::Events(now, events)
    }

    /// A receiver that sees every event after this call.
    pub(crate) fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use threadlane_core::ids::ProjectId;
    use threadlane_core::model::LaneKind;

    fn run(id: i64, lane: i64) -> LiveRun {
        LiveRun {
            run_id: RunId(id),
            lane_id: LaneId(lane),
            lane_kind: LaneKind::Lead,
            project_id: ProjectId(1),
            project: "api".to_owned(),
            task_id: None,
            started_at: Timestamp::from_millis(0),
            latest_step: None,
            acts: Vec::new(),
        }
    }

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    #[test]
    fn a_new_follower_gets_a_snapshot_then_the_events_after_it() {
        let log = LiveLog::default();
        log.started(run(1, 10), at(1));
        let Since::Snapshot(cursor) = log.since(None) else {
            panic!("a snapshot first")
        };
        assert_eq!(cursor.seq, 1);
        assert_eq!(log.since(Some(cursor)), Since::Events(cursor, Vec::new()));
        log.ended(RunId(1), at(2));
        let Since::Events(next, events) = log.since(Some(cursor)) else {
            panic!("events")
        };
        assert_eq!(next.seq, 2);
        assert_eq!(
            events,
            vec![LiveRunEvent::RunEnded {
                run_id: RunId(1),
                ended_at: at(2)
            }]
        );
    }

    #[test]
    fn another_process_or_a_lost_position_gets_a_snapshot() {
        let log = LiveLog::default();
        let other = LiveCursor {
            epoch: log.epoch.wrapping_add(1),
            seq: 0,
        };
        assert!(matches!(log.since(Some(other)), Since::Snapshot(_)));
        let ahead = LiveCursor {
            epoch: log.epoch,
            seq: 5,
        };
        assert!(matches!(log.since(Some(ahead)), Since::Snapshot(_)));
        let start = LiveCursor {
            epoch: log.epoch,
            seq: 0,
        };
        for id in 0..=KEEP {
            log.step(
                RunId(1),
                RunStep {
                    kind: "text".to_owned(),
                    description: format!("step {id}"),
                    at: at(0),
                },
            );
        }
        assert!(
            matches!(log.since(Some(start)), Since::Snapshot(_)),
            "fell behind the log"
        );
    }

    #[test]
    fn a_lane_whose_lease_ends_ends_its_run_once() {
        let log = LiveLog::default();
        log.known(&[run(1, 10)]);
        log.started(run(2, 10), at(3));
        log.lane_ended(LaneId(10), at(4));
        log.lane_ended(LaneId(10), at(5));
        let Since::Events(_, events) = log.since(Some(LiveCursor {
            epoch: log.epoch,
            seq: 0,
        })) else {
            panic!("events")
        };
        assert_eq!(
            events,
            vec![
                LiveRunEvent::RunEnded {
                    run_id: RunId(1),
                    ended_at: at(3)
                },
                LiveRunEvent::RunStarted { run: run(2, 10) },
                LiveRunEvent::RunEnded {
                    run_id: RunId(2),
                    ended_at: at(4)
                },
            ]
        );
    }

    #[test]
    fn an_act_is_announced_once_as_a_named_step() {
        let log = LiveLog::default();
        log.started(run(1, 10), at(1));
        let act = LiveAct::DecisionOpened {
            decision_id: threadlane_core::ids::DecisionId(4),
            question: "Merge?".to_owned(),
        };
        log.acted(RunId(1), act.clone(), at(2));
        log.acted(RunId(1), act.clone(), at(3));
        let Since::Events(_, events) = log.since(Some(LiveCursor {
            epoch: log.epoch,
            seq: 1,
        })) else {
            panic!("events")
        };
        assert_eq!(
            events,
            vec![LiveRunEvent::RunStep {
                run_id: RunId(1),
                step: RunStep {
                    kind: "act".to_owned(),
                    description: "Asked you (D-0004)".to_owned(),
                    at: at(2),
                },
                act: Some(act.clone()),
            }]
        );
        // A run a snapshot found with the act already is not told it again.
        let mut known = run(2, 11);
        known.acts.push(act.clone());
        log.known(&[known]);
        log.acted(RunId(2), act, at(4));
        assert_eq!(log.lock().seq, 2);
    }
}
