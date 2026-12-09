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
use threadlane_core::model::Urgency;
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
    /// lease ends without a run ending (a crash, an expired lease), with
    /// the lease epoch it began under when known, so the end of an older
    /// lease cannot end a replacement run.
    lanes: HashMap<LaneId, (RunId, Option<i64>)>,
    /// The reply each streaming lead run is writing, as it stands (#860),
    /// for a follower that starts from a snapshot, with its urgency once
    /// known. Gone when the run ends.
    drafts: HashMap<RunId, (String, Option<Urgency>)>,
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

    /// Forgets the draft of a run that ended, withdrawing it from followers
    /// unless the run `replied`.
    fn end_draft(&self, state: &mut State, run_id: RunId, replied: bool) {
        if state.drafts.remove(&run_id).is_some() && !replied {
            self.record(
                state,
                LiveRunEvent::ReplyDraft {
                    run_id,
                    text: String::new(),
                },
            );
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().expect("live log lock poisoned")
    }

    /// A run began, under the lane's lease `epoch` when known.
    pub(crate) fn started(&self, run: LiveRun, epoch: Option<i64>, at: Timestamp) {
        let mut state = self.lock();
        if let Some((previous, _)) = state.lanes.insert(run.lane_id, (run.run_id, epoch))
            && previous != run.run_id
        {
            self.end_draft(&mut state, previous, false);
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

    /// A run ended. Unless it `replied`, the reply it was writing is
    /// withdrawn first; a follower keeps a replied draft until the message
    /// arrives.
    pub(crate) fn ended(&self, run_id: RunId, replied: bool, at: Timestamp) {
        let mut state = self.lock();
        state.lanes.retain(|_, (run, _)| *run != run_id);
        self.end_draft(&mut state, run_id, replied);
        state.acts.remove(&run_id);
        self.record(
            &mut state,
            LiveRunEvent::RunEnded {
                run_id,
                ended_at: at,
            },
        );
    }

    /// A lane's lease of `epoch` ended; any run it was known to run under
    /// that lease has ended too. A run of a later lease, which began after
    /// this one ended, is left running.
    pub(crate) fn lane_ended(&self, lane: LaneId, epoch: i64, at: Timestamp) {
        let mut state = self.lock();
        let under = |held: Option<i64>| held.is_none_or(|held| held == epoch);
        if let Some(&(_, held)) = state.lanes.get(&lane)
            && under(held)
            && let Some((run_id, _)) = state.lanes.remove(&lane)
        {
            self.end_draft(&mut state, run_id, false);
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

    /// The reply `run_id`, running on `lane`, is writing, in full as it
    /// stands, with its urgency once known; empty withdraws it (#860). Kept
    /// in memory only. Ignored unless the run is the one the lane is known
    /// to run, so a draft that arrives after its run ended cannot bring it
    /// back. Returns whether it was taken.
    pub(crate) fn draft(
        &self,
        lane: LaneId,
        run_id: RunId,
        text: &str,
        urgency: Option<Urgency>,
    ) -> bool {
        let mut state = self.lock();
        if state.lanes.get(&lane).map(|(run, _)| *run) != Some(run_id) {
            return false;
        }
        if text.is_empty() {
            self.end_draft(&mut state, run_id, false);
            return true;
        }
        let shown = state.drafts.get(&run_id).map(|(held, _)| held.as_str());
        let urgency_changed = state.drafts.get(&run_id).map(|(_, held)| *held) != Some(urgency);
        if shown == Some(text) {
            if urgency_changed {
                state.drafts.insert(run_id, (text.to_owned(), urgency));
            }
            return true;
        }
        state.drafts.insert(run_id, (text.to_owned(), urgency));
        self.record(
            &mut state,
            LiveRunEvent::ReplyDraft {
                run_id,
                text: text.to_owned(),
            },
        );
        true
    }

    /// Hides the draft of `run_id`, on `lane` when given, because pacing
    /// would hold its reply (#860): followers are told to drop it, and the
    /// text it showed is struck from the log, so a follower catching up
    /// from an older cursor never receives it. Its withdrawals stay.
    pub(crate) fn hold(&self, lane: Option<LaneId>, run_id: RunId) {
        let mut state = self.lock();
        if let Some(lane) = lane
            && state.lanes.get(&lane).map(|(run, _)| *run) != Some(run_id)
        {
            return;
        }
        for (_, event) in &mut state.log {
            if let LiveRunEvent::ReplyDraft { run_id: of, text } = event
                && *of == run_id
            {
                text.clear();
            }
        }
        self.end_draft(&mut state, run_id, false);
    }

    /// The runs holding a draft their followers see, with its urgency.
    pub(crate) fn drafts(&self) -> Vec<(RunId, Option<Urgency>)> {
        self.lock()
            .drafts
            .iter()
            .map(|(run_id, (_, urgency))| (*run_id, *urgency))
            .collect()
    }

    /// The urgency of the draft `run_id` shows, if it shows one: `Some(None)`
    /// for one whose urgency is not known.
    pub(crate) fn draft_urgency(&self, run_id: RunId) -> Option<Option<Urgency>> {
        self.lock().drafts.get(&run_id).map(|(_, urgency)| *urgency)
    }

    /// Remembers the runs a snapshot found, so a lane whose lease ends
    /// later ends its run for followers too, across a hub restart, and
    /// fills in the replies they are writing.
    pub(crate) fn known(&self, runs: &mut [LiveRun]) {
        let mut state = self.lock();
        for run in runs.iter_mut() {
            state.lanes.entry(run.lane_id).or_insert((run.run_id, None));
            run.reply_draft = state.drafts.get(&run.run_id).map(|(text, _)| text.clone());
            // Its acts stay out of the sent set: one follower's snapshot must
            // not keep an act from the others, who follow the log.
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
            reply_draft: None,
            acts: Vec::new(),
        }
    }

    fn at(millis: i64) -> Timestamp {
        Timestamp::from_millis(millis)
    }

    #[test]
    fn a_new_follower_gets_a_snapshot_then_the_events_after_it() {
        let log = LiveLog::default();
        log.started(run(1, 10), None, at(1));
        let Since::Snapshot(cursor) = log.since(None) else {
            panic!("a snapshot first")
        };
        assert_eq!(cursor.seq, 1);
        assert_eq!(log.since(Some(cursor)), Since::Events(cursor, Vec::new()));
        log.ended(RunId(1), false, at(2));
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
        log.known(&mut [run(1, 10)]);
        log.started(run(2, 10), None, at(3));
        log.lane_ended(LaneId(10), 1, at(4));
        log.lane_ended(LaneId(10), 1, at(5));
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
    fn the_end_of_an_older_lease_leaves_the_replacement_run_and_its_draft() {
        let log = LiveLog::default();
        log.started(run(1, 10), Some(1), at(1));
        log.started(run(2, 10), Some(2), at(2));
        assert!(log.draft(LaneId(10), RunId(2), "Half", None));
        // A stale release or expiry of lease 1 arrives late.
        log.lane_ended(LaneId(10), 1, at(3));
        assert!(log.draft_urgency(RunId(2)).is_some());
        assert!(
            log.draft(LaneId(10), RunId(2), "Half done", None),
            "still running"
        );
        // Its own lease's end does end it, and withdraws the draft.
        log.lane_ended(LaneId(10), 2, at(4));
        assert!(log.draft_urgency(RunId(2)).is_none());
        assert!(!log.draft(LaneId(10), RunId(2), "late", None));
    }

    #[test]
    fn a_draft_streams_only_for_the_lanes_run_and_ends_with_it() {
        let log = LiveLog::default();
        assert!(
            !log.draft(LaneId(10), RunId(1), "early", None),
            "no run yet"
        );
        log.started(run(1, 10), None, at(1));
        assert!(!log.draft(LaneId(10), RunId(2), "another run", None));
        assert!(log.draft(LaneId(10), RunId(1), "Hel", None));
        assert!(log.draft(LaneId(10), RunId(1), "Hello", None));
        assert!(
            log.draft(LaneId(10), RunId(1), "Hello", None),
            "same text: no event"
        );
        // A follower starting now gets the draft in its snapshot.
        let mut snapshot = [run(1, 10)];
        log.known(&mut snapshot);
        assert_eq!(snapshot[0].reply_draft.as_deref(), Some("Hello"));
        assert!(log.draft(LaneId(10), RunId(1), "", None), "withdrawn");
        log.known(&mut snapshot);
        assert_eq!(snapshot[0].reply_draft, None);
        log.draft(LaneId(10), RunId(1), "Done.", None);
        log.ended(RunId(1), true, at(2));
        assert!(
            !log.draft(LaneId(10), RunId(1), "late", None),
            "after the end"
        );
        log.known(&mut snapshot);
        assert_eq!(snapshot[0].reply_draft, None);
        let Since::Events(_, events) = log.since(Some(LiveCursor {
            epoch: log.epoch,
            seq: 1,
        })) else {
            panic!("events")
        };
        let draft = |text: &str| LiveRunEvent::ReplyDraft {
            run_id: RunId(1),
            text: text.to_owned(),
        };
        assert_eq!(
            events,
            vec![
                draft("Hel"),
                draft("Hello"),
                draft(""),
                draft("Done."),
                LiveRunEvent::RunEnded {
                    run_id: RunId(1),
                    ended_at: at(2)
                },
            ]
        );
    }

    #[test]
    fn a_run_that_ends_without_replying_withdraws_its_draft() {
        let log = LiveLog::default();
        let draft = |run: i64, text: &str| LiveRunEvent::ReplyDraft {
            run_id: RunId(run),
            text: text.to_owned(),
        };
        // Failed or stopped, a lost lease, and a run replaced on its lane.
        log.started(run(1, 10), None, at(1));
        log.draft(LaneId(10), RunId(1), "Half a", None);
        log.ended(RunId(1), false, at(2));
        log.started(run(2, 10), None, at(3));
        log.draft(LaneId(10), RunId(2), "Half b", None);
        log.lane_ended(LaneId(10), 1, at(4));
        log.started(run(3, 10), None, at(5));
        log.draft(LaneId(10), RunId(3), "Half c", None);
        log.started(run(4, 10), None, at(6));
        let Since::Events(_, events) = log.since(Some(LiveCursor {
            epoch: log.epoch,
            seq: 0,
        })) else {
            panic!("events")
        };
        let ended = |run: i64, millis: i64| LiveRunEvent::RunEnded {
            run_id: RunId(run),
            ended_at: at(millis),
        };
        assert_eq!(
            events,
            vec![
                LiveRunEvent::RunStarted { run: run(1, 10) },
                draft(1, "Half a"),
                draft(1, ""),
                ended(1, 2),
                LiveRunEvent::RunStarted { run: run(2, 10) },
                draft(2, "Half b"),
                draft(2, ""),
                ended(2, 4),
                LiveRunEvent::RunStarted { run: run(3, 10) },
                draft(3, "Half c"),
                draft(3, ""),
                ended(3, 6),
                LiveRunEvent::RunStarted { run: run(4, 10) },
            ]
        );
    }

    #[test]
    fn an_act_is_announced_once_as_a_named_step() {
        let log = LiveLog::default();
        log.started(run(1, 10), None, at(1));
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
        // A snapshot that already held the act does not keep it from the
        // followers of the log.
        let mut known = run(2, 11);
        known.acts.push(act.clone());
        log.known(&mut [known]);
        log.acted(RunId(2), act, at(4));
        assert_eq!(log.lock().seq, 3);
    }
}
