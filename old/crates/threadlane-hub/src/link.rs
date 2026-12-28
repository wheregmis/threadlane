//! The in-process [`HubLink`] (docs/milestone-1.md §1, §3, §9).

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value as Json;
use threadlane_core::ids::{DecisionId, EventId, MachineId, RunId, SessionId};
use threadlane_core::link::{Begin, HubLink, HubMessage, LinkError, Perform, RunFailure};
use threadlane_core::model::{
    BackendKind, Event, JournalEntry, Lane, Lease, MachineReport, RunOutcome, Urgency,
};
use threadlane_core::runtime::{WakeTarget, Waker};
use threadlane_core::store::{
    DecisionStore, InboxStore, MachineStore, SessionStore, StoreError, TaskStore,
};
use threadlane_core::time::Timestamp;
use threadlane_core::tools::ToolError;

use crate::core::HubCore;
use crate::error::link_error;
use crate::wake::Mailbox;

/// A runner's link to an in-process hub. One per runner.
#[derive(Debug)]
pub(crate) struct LocalLink {
    pub(crate) core: HubCore,
    pub(crate) machine: MachineId,
    mailbox: Arc<Mailbox>,
}

impl LocalLink {
    pub(crate) fn new(core: HubCore, machine: MachineId) -> Self {
        let mailbox = core.inner.wake.subscribe(machine);
        Self {
            core,
            machine,
            mailbox,
        }
    }

    pub(crate) fn check_machine(&self, lease: &Lease) -> Result<(), LinkError> {
        if lease.machine_id != self.machine {
            return Err(LinkError::Rejected(format!(
                "lease on lane {} belongs to machine {}, not {}",
                lease.lane_id, lease.machine_id, self.machine
            )));
        }
        Ok(())
    }

    /// The lane, if `lease` is its current lease and was granted to this
    /// link's machine. Writes check again inside their own transaction; this
    /// check keeps reads and unfenced writes from acting on a stale lease.
    pub(crate) async fn check_lease(&self, lease: &Lease) -> Result<Lane, LinkError> {
        self.check_machine(lease)?;
        let lane = self
            .core
            .inner
            .db
            .lane(lease.lane_id)
            .await
            .map_err(link_error)?
            .ok_or_else(|| LinkError::Rejected(format!("lane {} not found", lease.lane_id)))?;
        if lane.lease_epoch != lease.epoch || lane.lease_owner != Some(lease.machine_id) {
            return Err(LinkError::StaleLease {
                lane_id: lease.lane_id,
            });
        }
        Ok(lane)
    }
}

impl LocalLink {
    /// Tells live followers that `run_id` began under `lease`. Best effort:
    /// a follower that misses it sees the run in its next snapshot.
    async fn announce_start(&self, lease: &Lease, run_id: RunId) {
        let inner = &self.core.inner;
        match inner.db.live_runs(Some(run_id)).await {
            Ok(runs) => {
                for run in runs {
                    inner
                        .live
                        .started(run, Some(lease.epoch), inner.clock.now());
                }
            }
            Err(error) => tracing::warn!(%error, %run_id, "could not announce a run start"),
        }
    }

    /// Whether a draft of `run_id` with `urgency` may show now (#860). An
    /// error closes it.
    async fn streams_now(&self, run_id: RunId, urgency: Option<Urgency>) -> bool {
        self.core
            .reply_streams_now(urgency)
            .await
            .unwrap_or_else(|error| {
                tracing::warn!(%error, %run_id, "could not check reply pacing");
                false
            })
    }

    /// Tells live followers what a tool call of `run_id` did that shows as
    /// a card (#859): the tasks it created and decisions it opened, read
    /// back from the database after the call committed them, or that a
    /// pull request of its task changed. Best effort, like the start.
    async fn announce_act(&self, run_id: RunId, tool: &str, answer: &Result<Json, ToolError>) {
        use threadlane_core::forge::{
            CLOSE_PULL_REQUEST, EDIT_PULL_REQUEST, FAST_FORWARD_PULL_REQUEST, MARK_READY, MERGE,
            OPEN_PULL_REQUEST, PUBLISH_BRANCH, RETARGET_PULL_REQUEST,
        };
        use threadlane_core::live::LiveAct;
        let inner = &self.core.inner;
        let read_back = match answer {
            Ok(_) => tool == crate::tools::CREATE_TASK,
            Err(ToolError::WaitingOnYou) => true,
            Err(_) => return,
        };
        let pull_request = answer.is_ok()
            && [
                OPEN_PULL_REQUEST,
                PUBLISH_BRANCH,
                MARK_READY,
                FAST_FORWARD_PULL_REQUEST,
                EDIT_PULL_REQUEST,
                RETARGET_PULL_REQUEST,
                CLOSE_PULL_REQUEST,
                MERGE,
            ]
            .contains(&tool);
        let mut acts = Vec::new();
        if read_back {
            match inner.db.run_acts(run_id).await {
                Ok(found) => acts = found,
                Err(error) => tracing::warn!(%error, %run_id, "could not read a run's acts"),
            }
        }
        if pull_request {
            match inner.db.live_runs(Some(run_id)).await {
                Ok(runs) => acts.extend(
                    runs.into_iter()
                        .filter_map(|run| run.task_id)
                        .map(|task_id| LiveAct::PullRequest { task_id }),
                ),
                Err(error) => tracing::warn!(%error, %run_id, "could not read a run's task"),
            }
        }
        let now = inner.clock.now();
        for act in acts {
            inner.live.acted(run_id, act, now);
        }
    }

    /// Tells live followers that `run_id` ended. Unless it `replied`, the
    /// reply it was writing is withdrawn first, so a follower does not keep
    /// it waiting for a message that will not come (#860).
    fn announce_end(&self, run_id: RunId, replied: bool) {
        let inner = &self.core.inner;
        inner.live.ended(run_id, replied, inner.clock.now());
    }
}

#[async_trait]
impl HubLink for LocalLink {
    async fn hello(&self, report: &MachineReport) -> Result<(), LinkError> {
        let inner = &self.core.inner;
        inner
            .db
            .report(self.machine, report, inner.clock.now())
            .await
            .map_err(link_error)
    }

    async fn heartbeat(
        &self,
        report: &MachineReport,
        leases: &[Lease],
    ) -> Result<Vec<Lease>, LinkError> {
        let inner = &self.core.inner;
        inner
            .db
            .report(self.machine, report, inner.clock.now())
            .await
            .map_err(link_error)?;
        let mut renewed = Vec::with_capacity(leases.len());
        for lease in leases {
            if lease.machine_id != self.machine {
                continue;
            }
            match inner
                .db
                .renew_lease(lease, inner.clock.now(), inner.settings.lease_ttl)
                .await
            {
                Ok(lease) => renewed.push(lease),
                Err(StoreError::StaleLease { .. }) => {}
                Err(error) => return Err(link_error(error)),
            }
        }
        Ok(renewed)
    }

    async fn request_work(&self) -> Result<Option<Lease>, LinkError> {
        self.place().await
    }

    async fn request_lead_work(&self) -> Result<Option<Lease>, LinkError> {
        self.place_kind(Some(threadlane_core::model::LaneKind::Lead))
            .await
    }

    async fn max_parallel(&self) -> Result<Option<u32>, LinkError> {
        Ok(self
            .core
            .inner
            .db
            .machine(self.machine)
            .await
            .map_err(link_error)?
            .map(|machine| machine.max_parallel))
    }

    async fn pending(&self, lease: &Lease) -> Result<Vec<Event>, LinkError> {
        self.check_lease(lease).await?;
        self.core
            .inner
            .db
            .pending_events(lease.lane_id)
            .await
            .map_err(link_error)
    }

    async fn left_unwoken(&self, lease: &Lease) -> Result<bool, LinkError> {
        self.check_lease(lease).await?;
        self.core
            .inner
            .db
            .left_unwoken(lease.lane_id)
            .await
            .map_err(link_error)
    }

    async fn begin_run(&self, lease: &Lease) -> Result<Begin, LinkError> {
        let begin = self.begin(lease).await?;
        if let Begin::Run(assignment) = &begin {
            self.announce_start(lease, assignment.run_id).await;
        }
        Ok(begin)
    }

    async fn check_running(&self, lease: &Lease) -> Result<(), LinkError> {
        self.check_machine(lease)?;
        self.core
            .inner
            .db
            .check_running(lease)
            .await
            .map_err(link_error)
    }

    async fn folded_in(
        &self,
        lease: &Lease,
        run_id: RunId,
        events: &[EventId],
    ) -> Result<(), LinkError> {
        self.check_machine(lease)?;
        self.core
            .inner
            .db
            .fold_in(lease, run_id, events)
            .await
            .map_err(link_error)
    }

    async fn native_session(
        &self,
        lease: &Lease,
        session_id: SessionId,
        native_session_id: &str,
    ) -> Result<(), LinkError> {
        self.check_machine(lease)?;
        self.core
            .inner
            .db
            .set_native_session(lease, session_id, native_session_id)
            .await
            .map_err(link_error)
    }

    async fn append(&self, lease: &Lease, entries: &[JournalEntry]) -> Result<(), LinkError> {
        self.check_machine(lease)?;
        self.core
            .inner
            .db
            .append_journal(lease, entries)
            .await
            .map_err(link_error)?;
        // Only the newest step matters to a follower.
        if let Some((run_id, step)) = entries
            .iter()
            .rev()
            .find_map(|entry| Some((entry.run_id, crate::handler::journal_step(entry)?)))
        {
            self.core.inner.live.step(run_id, step);
        }
        Ok(())
    }

    async fn reply_draft(
        &self,
        lease: &Lease,
        run_id: RunId,
        text: &str,
        urgency: Option<Urgency>,
    ) -> Result<(), LinkError> {
        // In memory only: a draft is never written to the database (#860).
        // Only the lane's current lease holder may publish one.
        self.check_lease(lease).await?;
        let live = &self.core.inner.live;
        // Pacing may close after the run began (quiet hours start, the
        // hourly rate fills), or hold this reply for a digest: a reply it
        // would hold must not show early, so what was shown is withdrawn,
        // and struck from the log, until it opens again.
        if text.is_empty() || self.streams_now(run_id, urgency).await {
            live.draft(lease.lane_id, run_id, text, urgency);
        } else {
            live.hold(Some(lease.lane_id), run_id);
        }
        Ok(())
    }

    async fn call_tool(
        &self,
        lease: &Lease,
        run_id: RunId,
        call_id: Option<&str>,
        tool: &str,
        arguments: &Json,
    ) -> Result<Json, ToolError> {
        let answer = self.gateway(lease, run_id, call_id, tool, arguments).await;
        self.announce_act(run_id, tool, &answer).await;
        answer
    }

    async fn complete(
        &self,
        lease: &Lease,
        run_id: RunId,
        final_text: Option<&str>,
    ) -> Result<RunOutcome, LinkError> {
        let (outcome, replied) = self.commit(lease, run_id, final_text).await?;
        // Only a reply the run sent, with send_message or as its final
        // text, replaces the draft, and only if pacing sends it now rather
        // than holding it.
        let replied = replied
            && match self.core.inner.live.draft_urgency(run_id) {
                Some(urgency) => self.streams_now(run_id, urgency).await,
                None => false,
            };
        self.announce_end(run_id, replied);
        Ok(outcome)
    }

    async fn account(
        &self,
        lease: &Lease,
        backend: BackendKind,
        account_label: Option<&str>,
        resets_at: Option<Timestamp>,
    ) -> Result<(), LinkError> {
        self.usage_limit(lease, backend, account_label, resets_at)
            .await
    }

    async fn begin_perform(
        &self,
        lease: &Lease,
        run_id: RunId,
        decision: DecisionId,
    ) -> Result<Perform, LinkError> {
        LocalLink::begin_perform(self, lease, run_id, decision).await
    }

    async fn finish_perform(
        &self,
        lease: &Lease,
        run_id: RunId,
        decision: DecisionId,
        outcome: &Json,
    ) -> Result<(), LinkError> {
        LocalLink::finish_perform(self, lease, run_id, decision, outcome).await?;
        // An approved call performed now acts as the call itself would have.
        if outcome.get("performed") == Some(&Json::Bool(true)) {
            match self.core.inner.db.decision(decision).await {
                Ok(Some(asked)) => {
                    self.announce_act(run_id, &asked.tool, &Ok(outcome.clone()))
                        .await;
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(%error, %decision, "could not read a performed decision")
                }
            }
        }
        Ok(())
    }

    async fn fail(
        &self,
        lease: &Lease,
        run_id: RunId,
        failure: &RunFailure,
    ) -> Result<(), LinkError> {
        self.fail_run(lease, run_id, failure).await?;
        self.announce_end(run_id, false);
        Ok(())
    }

    async fn kept_work(
        &self,
        lease: &Lease,
        run_id: RunId,
        lost_run: RunId,
        kept: &threadlane_core::model::KeptWork,
    ) -> Result<(), LinkError> {
        self.check_machine(lease)?;
        let inner = &self.core.inner;
        let recorded = inner
            .db
            .record_kept_work(lease, run_id, lost_run, kept, inner.clock.now())
            .await
            .map_err(link_error)?;
        if recorded && !kept.commits.is_empty() {
            // The lead may have been told; let the dispatcher see it.
            inner.wake.wake(WakeTarget::Dispatcher);
        }
        Ok(())
    }

    async fn release(&self, lease: &Lease) -> Result<(), LinkError> {
        self.check_machine(lease)?;
        let inner = &self.core.inner;
        inner.db.release_lease(lease).await.map_err(link_error)?;
        // A stale release leaves the lane's replacement run running.
        inner
            .live
            .lane_ended(lease.lane_id, lease.epoch, inner.clock.now());
        // Events that arrived after the last begin_run would otherwise wait
        // for the runners' next poll.
        if inner
            .db
            .has_pending_events(lease.lane_id)
            .await
            .map_err(link_error)?
        {
            inner.wake.wake(WakeTarget::Lane(lease.lane_id));
        }
        Ok(())
    }

    async fn skills_imported(
        &self,
        id: &str,
        outcome: &threadlane_core::skill_import::ImportOutcome,
    ) -> Result<(), LinkError> {
        self.core
            .inner
            .skill_imports
            .answer(self.machine, id, outcome)
            .map_err(LinkError::Rejected)
    }

    async fn next_message(&self) -> Option<HubMessage> {
        Some(self.mailbox.next().await)
    }
}
