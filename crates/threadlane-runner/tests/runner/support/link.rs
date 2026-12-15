//! A fake [`HubLink`] that records every call in order and answers from
//! scripted queues, falling back to the answer of a quiet, healthy hub.

use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use serde_json::{Value as Json, json};
use threadlane_core::ids::{DecisionId, LaneId, RunId, SessionId};
use threadlane_core::link::{Begin, HubLink, HubMessage, LinkError, Perform, RunFailure};
use threadlane_core::model::{
    BackendKind, Event, JournalEntry, KeptWork, Lease, MachineReport, RunOutcome,
};
use threadlane_core::skill_import::ImportOutcome;
use threadlane_core::time::Timestamp;
use threadlane_core::tools::ToolError;
use tokio::sync::mpsc;

/// One call the runner made, in the order it was made.
#[derive(Debug, Clone, PartialEq)]
pub enum Call {
    Hello,
    Heartbeat {
        leases: Vec<Lease>,
        load: u32,
    },
    RequestWork,
    Pending {
        lane: LaneId,
    },
    BeginRun {
        lane: LaneId,
    },
    NativeSession {
        session: SessionId,
        native: String,
    },
    Append {
        seqs: Vec<i64>,
    },
    Draft {
        run: RunId,
        text: String,
    },
    Tool {
        run: RunId,
        call_id: Option<String>,
        tool: String,
        arguments: Json,
    },
    Complete {
        run: RunId,
        final_text: Option<String>,
    },
    Account {
        backend: BackendKind,
        label: Option<String>,
        resets_at: Option<Timestamp>,
    },
    Fail {
        run: RunId,
        failure: RunFailure,
    },
    Release {
        lease: Lease,
    },
    /// The answer to a skill import, update or removal.
    SkillsImported {
        id: String,
    },
    /// What a run kept of a lost run's work (#953).
    Kept {
        run: RunId,
        lost: RunId,
        kept: KeptWork,
    },
}

#[derive(Debug, Default)]
struct State {
    calls: Vec<Call>,
    reports: Vec<MachineReport>,
    /// Entries of every append that succeeded, in order.
    journal: Vec<JournalEntry>,
    request_work: VecDeque<Result<Option<Lease>, LinkError>>,
    pending: VecDeque<Result<Vec<Event>, LinkError>>,
    left_unwoken: VecDeque<Result<bool, LinkError>>,
    /// How many times the runner asked `left_unwoken`.
    unwoken_asked: usize,
    begin_run: VecDeque<Result<Begin, LinkError>>,
    append: VecDeque<Result<(), LinkError>>,
    /// Unscripted drafts are delivered; with `drafts_fail`, every one fails.
    drafts_fail: bool,
    /// With `drafts_stall`, every draft waits forever for its answer.
    drafts_stall: bool,
    call_tool: VecDeque<Result<Json, ToolError>>,
    complete: VecDeque<Result<RunOutcome, LinkError>>,
    fail: VecDeque<Result<(), LinkError>>,
    heartbeat: VecDeque<Result<Vec<Lease>, LinkError>>,
    imported: Vec<(String, ImportOutcome)>,
}

/// See the module docs. Unscripted answers: no work, nothing pending,
/// `Idle`, every write accepted, every lease renewed unchanged.
#[derive(Debug)]
pub struct FakeLink {
    state: Mutex<State>,
    nudges: mpsc::UnboundedSender<HubMessage>,
    messages: tokio::sync::Mutex<mpsc::UnboundedReceiver<HubMessage>>,
}

impl Default for FakeLink {
    fn default() -> Self {
        let (nudges, messages) = mpsc::unbounded_channel();
        Self {
            state: Mutex::default(),
            nudges,
            messages: tokio::sync::Mutex::new(messages),
        }
    }
}

impl FakeLink {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().expect("fake link lock poisoned")
    }

    fn record(&self, call: Call) {
        self.state().calls.push(call);
    }

    pub fn calls(&self) -> Vec<Call> {
        self.state().calls.clone()
    }

    pub fn reports(&self) -> Vec<MachineReport> {
        self.state().reports.clone()
    }

    /// The last report sent before the answer to the skill change `id`.
    pub fn report_before_answer(&self, id: &str) -> Option<MachineReport> {
        let state = self.state();
        let mut sent: usize = 0;
        for call in &state.calls {
            match call {
                Call::Hello | Call::Heartbeat { .. } => sent += 1,
                Call::SkillsImported { id: answered } if answered == id => {
                    return sent.checked_sub(1).map(|last| state.reports[last].clone());
                }
                _ => {}
            }
        }
        None
    }

    pub fn journal(&self) -> Vec<JournalEntry> {
        self.state().journal.clone()
    }

    pub fn count(&self, matches: impl Fn(&Call) -> bool) -> usize {
        self.state()
            .calls
            .iter()
            .filter(|call| matches(call))
            .count()
    }

    pub fn grant(&self, lease: Lease) {
        self.push_request_work(Ok(Some(lease)));
    }

    pub fn push_request_work(&self, answer: Result<Option<Lease>, LinkError>) {
        self.state().request_work.push_back(answer);
    }

    pub fn push_pending(&self, answer: Result<Vec<Event>, LinkError>) {
        self.state().pending.push_back(answer);
    }

    /// Scripts the next `left_unwoken` answer; unscripted, the task has
    /// something to wake it.
    pub fn push_left_unwoken(&self, answer: Result<bool, LinkError>) {
        self.state().left_unwoken.push_back(answer);
    }

    pub fn unwoken_asked(&self) -> usize {
        self.state().unwoken_asked
    }

    pub fn push_begin(&self, answer: Result<Begin, LinkError>) {
        self.state().begin_run.push_back(answer);
    }

    pub fn push_fail(&self, answer: Result<(), LinkError>) {
        self.state().fail.push_back(answer);
    }

    /// Every later `reply_draft` fails as if the hub were unreachable.
    pub fn fail_drafts(&self) {
        self.state().drafts_fail = true;
    }

    /// Every later `reply_draft` never answers, as over a stalled link.
    pub fn stall_drafts(&self) {
        self.state().drafts_stall = true;
    }

    pub fn push_append(&self, answer: Result<(), LinkError>) {
        self.state().append.push_back(answer);
    }

    pub fn push_tool(&self, answer: Result<Json, ToolError>) {
        self.state().call_tool.push_back(answer);
    }

    pub fn push_complete(&self, answer: Result<RunOutcome, LinkError>) {
        self.state().complete.push_back(answer);
    }

    pub fn push_heartbeat(&self, answer: Result<Vec<Lease>, LinkError>) {
        self.state().heartbeat.push_back(answer);
    }

    pub fn nudge(&self) {
        self.push(HubMessage::Nudge);
    }

    /// What the runner reported for each skill import.
    pub fn imported(&self) -> Vec<(String, ImportOutcome)> {
        self.state().imported.clone()
    }

    pub fn push(&self, message: HubMessage) {
        self.nudges
            .send(message)
            .expect("the fake link holds its own receiver");
    }
}

#[async_trait]
impl HubLink for FakeLink {
    async fn hello(&self, report: &MachineReport) -> Result<(), LinkError> {
        let mut state = self.state();
        state.calls.push(Call::Hello);
        state.reports.push(report.clone());
        Ok(())
    }

    async fn heartbeat(
        &self,
        report: &MachineReport,
        leases: &[Lease],
    ) -> Result<Vec<Lease>, LinkError> {
        let mut state = self.state();
        state.calls.push(Call::Heartbeat {
            leases: leases.to_vec(),
            load: report.load,
        });
        state.reports.push(report.clone());
        state
            .heartbeat
            .pop_front()
            .unwrap_or_else(|| Ok(leases.to_vec()))
    }

    async fn request_work(&self) -> Result<Option<Lease>, LinkError> {
        let mut state = self.state();
        state.calls.push(Call::RequestWork);
        state.request_work.pop_front().unwrap_or(Ok(None))
    }

    async fn pending(&self, lease: &Lease) -> Result<Vec<Event>, LinkError> {
        let mut state = self.state();
        state.calls.push(Call::Pending {
            lane: lease.lane_id,
        });
        state.pending.pop_front().unwrap_or_else(|| Ok(Vec::new()))
    }

    async fn left_unwoken(&self, _lease: &Lease) -> Result<bool, LinkError> {
        let mut state = self.state();
        state.unwoken_asked += 1;
        state.left_unwoken.pop_front().unwrap_or(Ok(false))
    }

    async fn begin_run(&self, lease: &Lease) -> Result<Begin, LinkError> {
        let mut state = self.state();
        state.calls.push(Call::BeginRun {
            lane: lease.lane_id,
        });
        state.begin_run.pop_front().unwrap_or(Ok(Begin::Idle))
    }

    async fn native_session(
        &self,
        _lease: &Lease,
        session_id: SessionId,
        native_session_id: &str,
    ) -> Result<(), LinkError> {
        self.record(Call::NativeSession {
            session: session_id,
            native: native_session_id.to_owned(),
        });
        Ok(())
    }

    async fn folded_in(
        &self,
        _lease: &Lease,
        _run: RunId,
        _events: &[threadlane_core::ids::EventId],
    ) -> Result<(), LinkError> {
        Ok(())
    }

    async fn reply_draft(
        &self,
        _lease: &Lease,
        run_id: RunId,
        text: &str,
        _urgency: Option<threadlane_core::model::Urgency>,
    ) -> Result<(), LinkError> {
        let stall = {
            let mut state = self.state();
            state.calls.push(Call::Draft {
                run: run_id,
                text: text.to_owned(),
            });
            state.drafts_stall
        };
        if stall {
            std::future::pending::<()>().await;
        }
        let state = self.state();
        if state.drafts_fail {
            Err(LinkError::Unreachable)
        } else {
            Ok(())
        }
    }

    async fn append(&self, _lease: &Lease, entries: &[JournalEntry]) -> Result<(), LinkError> {
        let mut state = self.state();
        state.calls.push(Call::Append {
            seqs: entries.iter().map(|entry| entry.seq).collect(),
        });
        let answer = state.append.pop_front().unwrap_or(Ok(()));
        if answer.is_ok() {
            state.journal.extend_from_slice(entries);
        }
        answer
    }

    async fn call_tool(
        &self,
        _lease: &Lease,
        run_id: RunId,
        call_id: Option<&str>,
        tool: &str,
        arguments: &Json,
    ) -> Result<Json, ToolError> {
        let mut state = self.state();
        state.calls.push(Call::Tool {
            run: run_id,
            call_id: call_id.map(str::to_owned),
            tool: tool.to_owned(),
            arguments: arguments.clone(),
        });
        state
            .call_tool
            .pop_front()
            .unwrap_or_else(|| Ok(json!({ "ok": true })))
    }

    async fn complete(
        &self,
        _lease: &Lease,
        run_id: RunId,
        final_text: Option<&str>,
    ) -> Result<RunOutcome, LinkError> {
        let mut state = self.state();
        state.calls.push(Call::Complete {
            run: run_id,
            final_text: final_text.map(str::to_owned),
        });
        state.complete.pop_front().unwrap_or(Ok(RunOutcome::Silent))
    }

    async fn account(
        &self,
        _lease: &Lease,
        backend: BackendKind,
        account_label: Option<&str>,
        resets_at: Option<Timestamp>,
    ) -> Result<(), LinkError> {
        self.record(Call::Account {
            backend,
            label: account_label.map(str::to_owned),
            resets_at,
        });
        Ok(())
    }

    /// No assignment here asks to perform anything.
    async fn begin_perform(
        &self,
        _lease: &Lease,
        _run_id: RunId,
        decision: DecisionId,
    ) -> Result<Perform, LinkError> {
        Err(LinkError::Rejected(format!("{decision} was not scripted")))
    }

    async fn finish_perform(
        &self,
        _lease: &Lease,
        _run_id: RunId,
        decision: DecisionId,
        _outcome: &Json,
    ) -> Result<(), LinkError> {
        Err(LinkError::Rejected(format!("{decision} was not scripted")))
    }

    async fn fail(
        &self,
        _lease: &Lease,
        run_id: RunId,
        failure: &RunFailure,
    ) -> Result<(), LinkError> {
        let mut state = self.state();
        state.calls.push(Call::Fail {
            run: run_id,
            failure: failure.clone(),
        });
        state.fail.pop_front().unwrap_or(Ok(()))
    }

    async fn release(&self, lease: &Lease) -> Result<(), LinkError> {
        self.record(Call::Release { lease: *lease });
        Ok(())
    }

    async fn skills_imported(&self, id: &str, outcome: &ImportOutcome) -> Result<(), LinkError> {
        let outcome = outcome.clone();
        let mut state = self.state();
        state.calls.push(Call::SkillsImported { id: id.to_owned() });
        state.imported.push((id.to_owned(), outcome));
        Ok(())
    }

    async fn kept_work(
        &self,
        _lease: &Lease,
        run: RunId,
        lost: RunId,
        kept: &KeptWork,
    ) -> Result<(), LinkError> {
        self.record(Call::Kept {
            run,
            lost,
            kept: kept.clone(),
        });
        Ok(())
    }

    async fn next_message(&self) -> Option<HubMessage> {
        self.messages.lock().await.recv().await
    }
}
