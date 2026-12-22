//! The tool gateway: gate, at-most-once record, execution (Plan.md §4.6,
//! §9.1, docs/milestone-1.md §9 "Tool gateway").

use std::sync::Arc;

use serde_json::{Value as Json, json};
use threadlane_core::forge::{FILE_UPSTREAM_ISSUE, REPORT_LIMITATION, RepositoryAction};
use threadlane_core::ids::{DecisionId, RunId, StandingRuleId};
use threadlane_core::link::{FINISH_TASK, LinkError, Perform};
use threadlane_core::memory::progress_path;
use threadlane_core::model::{
    Decision, DecisionKind, DecisionOption, DecisionStatus, Lane, LaneKind, Lease, MemoryAuthor,
    Mode, NewDecision, Run, RunStatus, StandingRule, TaskReviewVerdict, TaskStatus, ToolCallBegin,
    ToolCallKey, Trust,
};
use threadlane_core::runtime::steps::{perform, tool_call as step};
use threadlane_core::runtime::{WakeTarget, Waker};
use threadlane_core::store::{DecisionStore, OrgStore, SessionStore, TaskStore};
use threadlane_core::time::Timestamp;
use threadlane_core::tools::{Tier, ToolContext, ToolDefinition, ToolError, Verdict};
use threadlane_core::workspace::branch_task;

use crate::context::format_time;
use crate::dreaming;
use crate::error::{link_error, link_to_tool, tool_error};
use crate::gate::{self, GateInput, OwnWork};
use crate::link::LocalLink;
use crate::memory;
use crate::publish::approval_options;
use crate::timers;
use crate::tools::{
    ASK_USER, CREATE_TASK, FINISH_REVIEW, HubTools, derived_call_key, offered_for_review,
    offered_in, question,
};

/// Key of the envelope a failed call's error is recorded in, so a repeated
/// call returns the same error instead of "outcome unknown".
const ERROR_RECORD: &str = "threadlane_tool_error";

impl LocalLink {
    pub(crate) async fn gateway(
        &self,
        lease: &Lease,
        run_id: RunId,
        call_id: Option<&str>,
        tool: &str,
        arguments: &Json,
    ) -> Result<Json, ToolError> {
        let inner = &self.core.inner;
        let db = &inner.db;
        let lane = self.check_lease(lease).await.map_err(link_to_tool)?;
        let run = db
            .run(run_id)
            .await
            .map_err(tool_error)?
            .filter(|run| {
                run.lane_id == lane.id
                    && run.lease_epoch == lease.epoch
                    && run.status == RunStatus::Active
            })
            .ok_or_else(|| {
                ToolError::Failed(format!("run {run_id} is not active under this lease"))
            })?;
        let events = db.run_events(run.id).await.map_err(tool_error)?;
        let review = events.iter().any(|event| {
            event.source == threadlane_store::TASK_REVIEW_SOURCE
                && event.payload.get("submission").is_some()
        });
        let dream = events.iter().find(|event| dreaming::is_dream(event));
        // A run whose task was cancelled under it is told so on its next call
        // and can only record what it found (#648).
        if let Some(task_id) = lane.task_id
            && !memory::is_memory(tool)
            && let Some(task) = db.task(task_id).await.map_err(tool_error)?
            && task.status == TaskStatus::Cancelled
        {
            let at = db
                .task_completed_at(task_id)
                .await
                .map_err(tool_error)?
                .map_or_else(String::new, |at| format!(" at {}", format_time(at)));
            return Err(ToolError::Blocked(format!(
                "{task_id} was cancelled{at}; it is no longer running, and nothing this run \
                 does for it is submitted. Record anything worth keeping in {} with the memory \
                 tools, then end your turn.",
                progress_path(task.project_id, task_id)
            )));
        }
        let definition = if dream.is_some() {
            let definition = dreaming::definitions()
                .into_iter()
                .find(|definition| definition.name == tool)
                .ok_or_else(|| ToolError::Blocked(format!("{tool} is not available in a dream")))?;
            if memory::is_memory(tool) {
                dreaming::check_paths(tool, arguments)?;
            }
            definition
        } else {
            let definition = inner
                .tools
                .definition(tool)
                .ok_or_else(|| ToolError::UnknownTool(tool.to_owned()))?;
            // A backend can name a tool it was never offered.
            if (review && !offered_for_review(tool)) || (!review && !offered_in(tool, lane.kind)) {
                return Err(ToolError::Blocked(format!(
                    "{tool} is not available in a {} lane",
                    lane.kind
                )));
            }
            definition
        };
        // A failed report is filed again from its saved text, not retyped (#679).
        let retried;
        let arguments = match arguments.get("retry") {
            Some(id) if tool == REPORT_LIMITATION => {
                let id = id.as_str().and_then(DecisionId::parse).ok_or_else(|| {
                    ToolError::InvalidArguments("retry must be a decision id".into())
                })?;
                retried = db
                    .decision(id)
                    .await
                    .map_err(tool_error)?
                    .filter(|d| d.lane_id == lane.id && failed_report(d))
                    .ok_or_else(|| {
                        ToolError::Blocked(format!(
                            "{id} is not an approved report in this lane that failed to file"
                        ))
                    })?
                    .arguments;
                &retried
            }
            _ => arguments,
        };
        let (verdict, new_work, effective_mode) = self
            .gate(&run, &lane, &definition, arguments, &events, None)
            .await?;
        let key = ToolCallKey {
            run_id,
            key: call_id.map_or_else(|| derived_call_key(tool, arguments), str::to_owned),
        };
        // A task's pull request titled against the project's convention is
        // refused before anything is asked, so the agent fixes the title
        // (#1001); a blocked call keeps its own reason. A call that already
        // finished replays its recorded outcome instead, since the title on
        // GitHub may have changed since it was queued.
        if dream.is_none()
            && !matches!(verdict, Verdict::Block { .. })
            && let Err(refused) =
                crate::pr_title::check(db, inner.github.as_deref(), &lane, tool, arguments).await
        {
            return match db.finished_tool_call(&key).await.map_err(tool_error)? {
                Some(result) => replay(result),
                None => Err(refused),
            };
        }
        // A pull request onto a branch other than the default one is yours to
        // decide below Autonomous (#788).
        let off_default = dream.is_none()
            && crate::publish::names_off_default_base(db, &lane, tool, arguments).await?;
        let autonomous = effective_mode == Mode::Autonomous;
        // A merge that overrides red CI is yours to approve in every mode,
        // never a rule's, a default's or the classifier's (#835).
        let red_ci_override = dream.is_none() && crate::publish::overrides_red_ci(tool, arguments);
        // A routine the user made changes only once they approve, in every
        // mode, and never by a standing rule (#897).
        let owner_routine = dream.is_none()
            && timers::changes_owner_routine(db, lane.project_id, tool, arguments).await?;
        let mut asked = match verdict {
            Verdict::Block { reason } => return Err(ToolError::Blocked(reason)),
            _ if red_ci_override || owner_routine => Some(Asked::You {
                offers_rule: false,
                proposal: false,
            }),
            _ if off_default => {
                if autonomous {
                    Some(Asked::Review {
                        offers_rule: false,
                        proposal: false,
                        rule: None,
                    })
                } else {
                    Some(Asked::You {
                        offers_rule: false,
                        proposal: false,
                    })
                }
            }
            // The user approves each filing outside the project (#779) below
            // Autonomous; in Autonomous it goes through classifier review.
            _ if tool == FILE_UPSTREAM_ISSUE => {
                if autonomous {
                    Some(Asked::Review {
                        offers_rule: false,
                        proposal: false,
                        rule: None,
                    })
                } else {
                    Some(Asked::You {
                        offers_rule: false,
                        proposal: false,
                    })
                }
            }
            // Public limitation reports always go through classifier screening in
            // Autonomous (or human approval below Autonomous when requested).
            _ if tool == REPORT_LIMITATION && dream.is_none() && autonomous => {
                Some(Asked::Review {
                    offers_rule: false,
                    proposal: false,
                    rule: None,
                })
            }
            _ if tool == REPORT_LIMITATION && arguments["require_approval"] == true => {
                Some(Asked::You {
                    offers_rule: false,
                    proposal: false,
                })
            }
            // A dream's report is reviewed; no classifier answer opens its card.
            _ if tool == REPORT_LIMITATION && dream.is_some() => Some(Asked::Review {
                offers_rule: false,
                proposal: false,
                rule: None,
            }),
            _ if dream.is_some() && memory::protected(tool, arguments) => Some(Asked::Dream),
            Verdict::Allow { rule: None } if dream.is_some() => None,
            _ if dream.is_some() && tool != REPORT_LIMITATION => {
                return Err(ToolError::Blocked(format!(
                    "{tool} needs authorization outside a dream"
                )));
            }
            Verdict::Allow { rule } => rule.map(Asked::Rule),
            Verdict::AllowByDefault => Some(Asked::Default),
            Verdict::Review { offers_rule, rule } => Some(Asked::Review {
                offers_rule,
                proposal: new_work,
                rule,
            }),
            Verdict::Ask { offers_rule } => Some(Asked::You {
                offers_rule,
                proposal: new_work,
            }),
        };

        let begin = db
            .begin_tool_call(
                lease,
                &key,
                tool,
                arguments,
                definition.safe_to_repeat || matches!(asked, Some(Asked::Review { .. })),
                inner.clock.now(),
            )
            .await
            .map_err(tool_error)?;
        match begin {
            ToolCallBegin::Finished(result) => return replay(result),
            ToolCallBegin::OutcomeUnknown => return Err(ToolError::OutcomeUnknown),
            ToolCallBegin::Perform => {}
        }
        // A requested task's own step is decided again on its own-work row.
        // Read here, once the call is recorded, so a repeated call replays
        // this outcome instead of reading GitHub again.
        if dream.is_none()
            && !off_default
            && !red_ci_override
            && matches!(asked, Some(Asked::You { .. } | Asked::Review { .. }))
        {
            let regated = match self.own_work(&lane, tool, arguments).await {
                Ok(Some(own)) => self
                    .gate(&run, &lane, &definition, arguments, &events, Some(own))
                    .await
                    .and_then(|(verdict, _, _)| own_work_asked(asked, verdict)),
                Ok(None) => Ok(asked),
                Err(error) => Err(error),
            };
            // The call is recorded: a refusal here finishes it, as a refused run does.
            asked = match regated {
                Ok(asked) => asked,
                Err(refused) => {
                    if let Some(record) = error_record(&refused) {
                        db.finish_tool_call(lease, &key, &record, inner.clock.now())
                            .await
                            .map_err(tool_error)?;
                    }
                    return Err(refused);
                }
            };
        }
        // The lead merges only a green head a review approved, and you still
        // approve it (#763). Checked once the call is recorded, so a repeat
        // replays the refusal.
        if dream.is_none() && lane.kind == LaneKind::Lead && tool == crate::MERGE {
            let refused = match crate::publish::lead_merge_refusal(
                db,
                inner.github.as_deref(),
                &lane,
                arguments,
            )
            .await
            {
                Ok(None) => None,
                Ok(Some(reason)) => Some(ToolError::Blocked(format!("merge refused: {reason}"))),
                Err(error) => Some(error),
            };
            if let Some(refused) = refused {
                if let Some(record) = error_record(&refused) {
                    db.finish_tool_call(lease, &key, &record, inner.clock.now())
                        .await
                        .map_err(tool_error)?;
                }
                return Err(refused);
            }
        }
        // A review of a pull request the repository does not have would fail
        // every run (#900): refuse it before any task or card is made.
        if dream.is_none() && tool == CREATE_TASK {
            let refused = match crate::publish::missing_review_pull_request(
                db,
                inner.github.as_deref(),
                &lane,
                arguments,
            )
            .await
            {
                Ok(None) => None,
                Ok(Some(reason)) => Some(ToolError::InvalidArguments(reason)),
                Err(error) => Some(error),
            };
            if let Some(refused) = refused {
                if let Some(record) = error_record(&refused) {
                    db.finish_tool_call(lease, &key, &record, inner.clock.now())
                        .await
                        .map_err(tool_error)?;
                }
                return Err(refused);
            }
        }
        // A run that waits on you can't finish its work (Plan.md §9.4). Each
        // further gated call gets its own card (#675), and ungated calls such
        // as a message or a timer still run (#718).
        if asked.is_none()
            && (tool == FINISH_TASK || tool == FINISH_REVIEW)
            && self.run_waits(&lane, &run).await?
        {
            let refused = ToolError::Blocked(format!(
                "{tool} did not run: another call of this run is waiting on you. End your \
                 turn; call it again when you are resumed."
            ));
            if let Some(record) = error_record(&refused) {
                db.finish_tool_call(lease, &key, &record, inner.clock.now())
                    .await
                    .map_err(tool_error)?;
            }
            return Err(refused);
        }
        inner.hook.reach(step::AFTER_BEGIN)?;

        let context = ToolContext {
            lease: *lease,
            run_id,
            project_id: lane.project_id,
            agent_id: run.agent_id,
            task_id: lane.task_id,
            call_id: call_id.map(str::to_owned),
        };
        // The card a call that waits on you waits on (#1003).
        let mut waited_on = None;
        let outcome = match (asked, dream) {
            (None, Some(event)) => self.core.dream_call(event, &context, tool, arguments).await,
            (None, None) if tool == crate::VIEW_ISSUE => {
                crate::publish::view_issue(db, inner.github.as_deref(), &lane, arguments).await
            }
            (None, None) if tool == crate::PR_READINESS => {
                crate::publish::pr_readiness(db, inner.github.as_deref(), &lane, arguments).await
            }
            (None, None) => inner.tools.execute(&context, tool, arguments.clone()).await,
            (Some(asked), _) => {
                if dream.is_none()
                    && tool == threadlane_core::forge::GITHUB_CLI
                    && matches!(asked, Asked::Default)
                    && crate::publish::read_only_gh(arguments)
                {
                    match crate::publish::gh_cli_read(db, inner.github.as_deref(), &lane, arguments)
                        .await
                    {
                        Ok(Some(result)) => Ok(result),
                        Ok(None) => {
                            self.ask(
                                lease,
                                &run,
                                &lane,
                                &key,
                                tool,
                                arguments,
                                asked,
                                autonomous,
                                &mut waited_on,
                            )
                            .await
                        }
                        Err(error) => Err(error),
                    }
                } else {
                    self.ask(
                        lease,
                        &run,
                        &lane,
                        &key,
                        tool,
                        arguments,
                        asked,
                        autonomous,
                        &mut waited_on,
                    )
                    .await
                }
            }
        };
        let record = match &outcome {
            Ok(result) => result.clone(),
            Err(error) => match error_record(error) {
                Some(mut record) => {
                    if let Some(id) = waited_on {
                        record[ERROR_RECORD]["decision"] = json!(id.get());
                    }
                    record
                }
                // Lease loss, a crash, or an unknown outcome: leave the call
                // started, as a process death would.
                None => return outcome,
            },
        };
        inner.hook.reach(step::AFTER_EFFECT)?;
        db.finish_tool_call(lease, &key, &record, inner.clock.now())
            .await
            .map_err(tool_error)?;
        inner.hook.reach(step::AFTER_FINISH)?;
        outcome
    }

    /// Whether a call of this run already opened a decision.
    async fn run_waits(&self, lane: &Lane, run: &Run) -> Result<bool, ToolError> {
        let decisions = self
            .core
            .inner
            .db
            .lane_decisions(lane.id)
            .await
            .map_err(tool_error)?;
        Ok(decisions.iter().any(|d| d.run_id == Some(run.id)))
    }

    /// Whether the call is a step of work you requested on its own branch or
    /// pull request (docs/autonomy-rework.md §3 stage A): the lane's task is
    /// requested, and a pull request's head, in the same repository, is the
    /// branch of that task or of another requested task of the project that
    /// works in the repository. For `merge`, its checks pass when it is green
    /// on GitHub and the head task's latest review approved exactly its head. `None` for anything else,
    /// and when GitHub cannot say, so the matrix decides as before.
    async fn own_work(
        &self,
        lane: &Lane,
        tool: &str,
        arguments: &Json,
    ) -> Result<Option<OwnWork>, ToolError> {
        let inner = &self.core.inner;
        let db = &inner.db;
        if !gate::own_work_tool(tool, arguments) {
            return Ok(None);
        }
        let Some(task) = (match lane.task_id {
            Some(id) => db.task(id).await.map_err(tool_error)?,
            None => None,
        })
        .filter(|task| task.origin.is_requested()) else {
            return Ok(None);
        };
        // Both push and open the task's own branch: only onto_task names another.
        if matches!(tool, crate::PUBLISH_BRANCH | crate::OPEN_PULL_REQUEST) {
            return Ok(Some(OwnWork { checks_pass: true }));
        }
        let (Some(name), Some(number)) = (
            arguments["repository"].as_str(),
            arguments["number"].as_u64(),
        ) else {
            return Ok(None);
        };
        let Some((repository, full_name)) = db
            .repositories(lane.project_id)
            .await
            .map_err(tool_error)?
            .into_iter()
            .find(|repository| repository.name == name)
            .and_then(|repository| {
                let full_name = crate::publish::github_repository(&repository.remote_url)?;
                Some((repository, full_name))
            })
        else {
            return Ok(None);
        };
        let Some(github) = inner.github.as_deref() else {
            return Ok(None);
        };
        let Ok(pull) = github.pull_request_state(&full_name, number).await else {
            return Ok(None);
        };
        if !pull.head_repository.eq_ignore_ascii_case(&full_name) {
            return Ok(None);
        }
        // The head's task: this one, or another requested task of the project
        // working in this repository.
        let head = match branch_task(&pull.head_ref) {
            Some(id) if id == task.id => Some(task),
            Some(id) => db.task(id).await.map_err(tool_error)?,
            None => None,
        };
        let Some(head) = head.filter(|head| {
            head.project_id == lane.project_id
                && head.origin.is_requested()
                && head.repositories.contains(&repository.id)
        }) else {
            return Ok(None);
        };
        // The merge is pinned to this head, so the approval must be for it too.
        // A task review covers the head against the default branch only, so
        // a pull request retargeted elsewhere is merged only once you decide (#788).
        let checks_pass = tool != crate::MERGE
            || (pull.green()
                && pull.base_ref == repository.default_branch
                && arguments[threadlane_core::forge::EXPECTED_HEAD].as_str()
                    == Some(pull.head_sha.as_str())
                && db
                    .task_reviews(head.id)
                    .await
                    .map_err(tool_error)?
                    .last()
                    .is_some_and(|review| {
                        review.verdict == Some(TaskReviewVerdict::Approved)
                            && review.revisions.iter().any(|revision| {
                                revision.repository == repository.id
                                    && revision.commit == pull.head_sha
                            })
                    }));
        Ok(Some(OwnWork { checks_pass }))
    }

    /// A note for the record when this exact merge was approved and its
    /// latest attempt failed only because the base branch moved, and GitHub
    /// still shows the pull request cleanly mergeable at the approved head
    /// (#724): it is retried under that approval, at most
    /// [`BASE_MOVED_RETRIES`] times. `None` otherwise, so it is asked again.
    async fn base_moved_retry(
        &self,
        lane: &Lane,
        arguments: &Json,
    ) -> Result<Option<String>, ToolError> {
        let inner = &self.core.inner;
        let hash = derived_call_key(crate::MERGE, arguments);
        let attempts: Vec<Decision> = inner
            .db
            .lane_decisions(lane.id)
            .await
            .map_err(tool_error)?
            .into_iter()
            .filter(|d| d.tool == crate::MERGE && d.arguments_hash == hash && d.approved())
            .collect();
        let moved = attempts.iter().rev().take_while(|d| base_moved(d)).count();
        if moved == 0 || moved > BASE_MOVED_RETRIES {
            return Ok(None);
        }
        let (Some(name), Some(number), Some(head)) = (
            arguments["repository"].as_str(),
            arguments["number"].as_u64(),
            arguments[threadlane_core::forge::EXPECTED_HEAD].as_str(),
        ) else {
            return Ok(None);
        };
        let Some(full_name) = inner
            .db
            .repositories(lane.project_id)
            .await
            .map_err(tool_error)?
            .into_iter()
            .find(|repository| repository.name == name)
            .and_then(|repository| crate::publish::github_repository(&repository.remote_url))
        else {
            return Ok(None);
        };
        let Some(github) = inner.github.as_deref() else {
            return Ok(None);
        };
        let Ok(pull) = github.pull_request_state(&full_name, number).await else {
            return Ok(None);
        };
        if pull.head_sha != head || pull.mergeable_state != "clean" {
            return Ok(None);
        }
        let approved = attempts
            .iter()
            .rev()
            .nth(moved - 1)
            .map_or_else(String::new, |d| d.id.to_string());
        Ok(Some(format!(
            "Retry {moved} of {BASE_MOVED_RETRIES} of {approved}, approved at head {head}: \
             GitHub refused it only because the base branch moved, and the pull request is \
             still cleanly mergeable at that head."
        )))
    }

    /// Gathers what governs the call and asks the gate (Plan.md §9.1).
    /// Also says whether the call starts work you did not request, which
    /// makes asking about it a proposal.
    async fn gate(
        &self,
        run: &Run,
        lane: &Lane,
        definition: &ToolDefinition,
        arguments: &Json,
        events: &[threadlane_core::model::Event],
        own_work: Option<OwnWork>,
    ) -> Result<(Verdict, bool, Mode), ToolError> {
        let db = &self.core.inner.db;
        let project_id = lane.project_id;
        let space = db.space().await.map_err(tool_error)?;
        let project = db
            .project(project_id)
            .await
            .map_err(tool_error)?
            .ok_or_else(|| ToolError::Failed(format!("project {project_id} not found")))?;
        // No binding for the run's agent means the agent may do nothing.
        let bindings = db.bindings(project_id).await.map_err(tool_error)?;
        let binding = bindings
            .iter()
            .find(|binding| Some(binding.agent_id) == run.agent_id);
        let overrides = binding
            .as_ref()
            .map(|binding| gate::overrides(&binding.overrides))
            .unwrap_or_default();
        let tier = if definition.name == threadlane_core::forge::GITHUB_CLI {
            crate::publish::gh_tier(arguments)
        } else {
            definition.tier
        };
        let needs_rules = matches!(tier, Tier::SharedReversible | Tier::SharedHardToUndo)
            || memory::protected(&definition.name, arguments)
            || definition.name == CREATE_TASK;
        // A rule covers every agent bound in its project, whichever it was
        // created from.
        let rules: Vec<StandingRule> = match binding.filter(|_| needs_rules) {
            Some(_) => db
                .standing_rules(Some(project_id))
                .await
                .map_err(tool_error)?,
            None => Vec::new(),
        };
        let tainted = events.iter().any(|e| e.trust == Trust::External)
            && db.run_tainted(run.id).await.map_err(tool_error)?;
        // A run you triggered: every event in its batch is from you
        // (docs/milestone-5.md §1 decision 6).
        let requested = !events.is_empty() && events.iter().all(|event| event.trust == Trust::User);
        let review = events.iter().any(|event| {
            event.source == threadlane_store::TASK_REVIEW_SOURCE
                && event.payload.get("submission").is_some()
        });
        let ceiling = gate::ceiling(space.mode_ceiling, project.mode_ceiling);
        let mode = binding.map_or(
            if review { Mode::OnRequest } else { Mode::Off },
            |binding| binding.effective_mode(ceiling),
        );
        let new_work = if definition.name == CREATE_TASK
            && !timers::run_requested(db, run.id, lane.task_id)
                .await
                .map_err(tool_error)?
        {
            // The assignee's effective mode; a name not bound here is refused before
            // any ask or effect, so the lead's own stands in for it.
            let assignee = match arguments.get("agent").and_then(Json::as_str) {
                Some(name) => db
                    .agents()
                    .await
                    .map_err(tool_error)?
                    .into_iter()
                    .find(|agent| agent.name == name)
                    .map(|agent| agent.id),
                None => run.agent_id,
            };
            Some(
                bindings
                    .iter()
                    .find(|binding| Some(binding.agent_id) == assignee)
                    .map_or(mode, |binding| binding.effective_mode(ceiling)),
            )
        } else {
            None
        };
        let verdict = gate::gate(&GateInput {
            tool: &definition.name,
            tier,
            arguments,
            mode,
            space_ceiling: space.mode_ceiling,
            project_ceiling: project.mode_ceiling,
            overrides: &overrides,
            rules: &rules,
            tainted,
            requested,
            new_work,
            own_work,
        });
        Ok((verdict, new_work.is_some(), mode))
    }

    /// Pauses the call as a decision, with its card, and tells the agent to
    /// end its turn (Plan.md §9.4). The run then ends `deferred`. A call a
    /// standing rule allowed is recorded the same way, already answered by
    /// the rule and with no card, so the run that follows performs it as an
    /// approved one; its run ends at once too.
    #[allow(clippy::too_many_arguments, reason = "the call and its context")]
    async fn ask(
        &self,
        lease: &Lease,
        run: &Run,
        lane: &Lane,
        key: &ToolCallKey,
        tool: &str,
        arguments: &Json,
        mut asked: Asked,
        autonomous: bool,
        waited_on: &mut Option<DecisionId>,
    ) -> Result<Json, ToolError> {
        let inner = &self.core.inner;
        // Checks the call, so a refused one is refused before any ask
        // (invariant 19).
        // The arguments recorded with the decision, when they are not the call's.
        let mut recorded = None;
        let mut proposal = if tool == REPORT_LIMITATION {
            let (title, body) = dreaming::report_issue(arguments)?;
            let existing = inner.db.lane_decisions(lane.id).await.map_err(tool_error)?;
            let now = inner.clock.now();
            if let Some(prior) = existing.iter().find(|d| {
                d.tool == tool
                    && d.arguments["title"]
                        .as_str()
                        .is_some_and(|prior| prior.trim().eq_ignore_ascii_case(&title))
                    && !d
                        .outcome
                        .as_ref()
                        .is_some_and(|outcome| outcome["performed"] == false)
            }) {
                // Still waiting on its card, for this exact text: the repeat
                // waits too (#1003). A changed text is refused, as before.
                if waits_on(prior, now)
                    && answers_here(prior, run)
                    && dreaming::report_issue(&prior.arguments)
                        .is_ok_and(|(t, b)| t == title && b == body)
                {
                    *waited_on = Some(prior.id);
                    return Err(ToolError::WaitingOnYou);
                }
                return Err(ToolError::Blocked(
                    "This limitation has already been reported or considered.".into(),
                ));
            }
            // The user approved this exact text already; only its filing failed (#679).
            if existing.iter().any(|d| {
                failed_report(d)
                    && dreaming::report_issue(&d.arguments)
                        .is_ok_and(|(t, b)| t == title && b == body)
            }) {
                asked = Asked::Default;
            }
            crate::publish::Proposal {
                question: format!("Open issue “{title}” in wheregmis/threadlane?"),
                context: body,
            }
        } else if tool == FILE_UPSTREAM_ISSUE {
            let proposal = crate::upstream::proposal(&inner.db, lane, arguments).await?;
            let filing = crate::upstream::parse(arguments)?;
            let existing = inner.db.lane_decisions(lane.id).await.map_err(tool_error)?;
            // The same issue is filed, or declined, once; a failed filing asks again.
            if let Some(prior) = existing.iter().find(|d| {
                d.tool == tool
                    && crate::upstream::parse(&d.arguments).is_ok_and(|prior| {
                        prior.upstream.eq_ignore_ascii_case(&filing.upstream)
                            && prior.title.eq_ignore_ascii_case(&filing.title)
                    })
                    && !d
                        .outcome
                        .as_ref()
                        .is_some_and(|outcome| outcome["performed"] == false)
            }) {
                // Still waiting on its card, for this exact filing: the
                // repeat waits too (#1003). A changed filing is refused.
                if waits_on(prior, inner.clock.now())
                    && answers_here(prior, run)
                    && crate::upstream::parse(&prior.arguments).is_ok_and(|prior| {
                        prior.upstream.eq_ignore_ascii_case(&filing.upstream)
                            && prior.title == filing.title
                            && prior.body == filing.body
                            && prior.include_project_details == filing.include_project_details
                    })
                {
                    *waited_on = Some(prior.id);
                    return Err(ToolError::WaitingOnYou);
                }
                return Err(ToolError::Blocked(format!(
                    "An issue titled “{}” in {} was already asked about in this lane; see its \
                     decision before filing it again.",
                    filing.title, filing.upstream
                )));
            }
            proposal
        } else if crate::tools::always_asks_you(tool) {
            let (proposal, shown) = crate::tools::task_admin_proposal(
                &inner.db,
                lane,
                tool,
                arguments,
                inner.clock.now(),
            )
            .await?;
            recorded = Some(shown);
            proposal
        } else {
            let mut args = arguments.clone();
            if matches!(asked, Asked::Dream)
                && let Some(obj) = args.as_object_mut()
            {
                obj.remove("expected_version");
            }
            crate::publish::proposal(&inner.db, lane, tool, &args).await?
        };
        // Read here, once the call is recorded, so a repeated call replays
        // this outcome instead of reading GitHub again.
        if tool == crate::MERGE
            && !crate::publish::overrides_red_ci(tool, arguments)
            && matches!(asked, Asked::You { .. } | Asked::Review { .. })
            && let Some(note) = self.base_moved_retry(lane, arguments).await?
        {
            proposal.context = format!("{note}\n{}", proposal.context);
            asked = Asked::Default;
        }
        if tool == crate::ASSIGN_ISSUE && !matches!(asked, Asked::Dream) {
            match crate::publish::issue_claim(&inner.db, inner.github.as_deref(), lane, arguments)
                .await?
            {
                crate::publish::Claim::Free => {}
                crate::publish::Claim::Yours(message) => return Ok(json!({ "result": message })),
                // No standing rule allows taking an issue someone else holds;
                // Autonomous refuses instead of interrupting the user.
                crate::publish::Claim::Held(question) => {
                    if autonomous {
                        return Err(ToolError::Blocked(question));
                    }
                    proposal.question = question;
                    asked = Asked::You {
                        offers_rule: false,
                        proposal: false,
                    };
                }
            }
        }
        if matches!(asked, Asked::Dream) {
            let details = proposal
                .context
                .split_once("\n\n")
                .map_or("", |(_, details)| details);
            proposal.context = format!("You can apply a suggested change in Project instructions on the Memory tab.\n\n{details}").trim_end().to_owned();
        }
        let offers_rule = matches!(
            asked,
            Asked::You {
                offers_rule: true,
                ..
            } | Asked::Review {
                offers_rule: true,
                ..
            }
        );
        let (kind, options, recommended) = if tool == ASK_USER {
            (DecisionKind::Input, question(arguments)?.1, None)
        } else if matches!(asked, Asked::Dream) {
            (
                DecisionKind::Proposal,
                vec![DecisionOption {
                    label: "Dismiss".to_owned(),
                    effect: json!({"dream_proposal": true}),
                }],
                None,
            )
        } else if matches!(
            asked,
            Asked::You { proposal: true, .. } | Asked::Review { proposal: true, .. }
        ) {
            (
                DecisionKind::Proposal,
                crate::proposal::options(offers_rule),
                Some(0),
            )
        } else {
            (DecisionKind::Approval, approval_options(), Some(0))
        };
        let now = inner.clock.now();
        let recorded = recorded.unwrap_or_else(|| arguments.clone());
        let arguments_hash = derived_call_key(tool, &recorded);
        // The same call asked again while its card waits, from this run or a
        // later one, waits on that card instead of opening another (#1003).
        // A dream's advisory card cannot approve a call, so only a dream's
        // repeat waits on one.
        if matches!(
            asked,
            Asked::You { .. } | Asked::Review { .. } | Asked::Dream
        ) && let Some(pending) = inner
            .db
            .pending_decisions(lane.id)
            .await
            .map_err(tool_error)?
            .into_iter()
            .find(|d| {
                d.tool == tool
                    && d.arguments_hash == arguments_hash
                    && waits_on(d, now)
                    && answers_here(d, run)
                    && (matches!(asked, Asked::Dream) || !d.is_instruction_proposal())
            })
        {
            *waited_on = Some(pending.id);
            return Err(ToolError::WaitingOnYou);
        }
        let mut decision = NewDecision {
            project_id: lane.project_id,
            lane_id: lane.id,
            task_id: lane.task_id,
            session_id: Some(run.session_id),
            run_id: Some(run.id),
            tool_call_id: Some(key.key.clone()),
            tool: tool.to_owned(),
            arguments_hash,
            arguments: recorded,
            kind,
            question: proposal.question,
            context: proposal.context,
            options,
            recommended,
            // A proposal offers its rule as an option of its own.
            offers_standing_rule: offers_rule && kind != DecisionKind::Proposal,
            expires_at: (!matches!(asked, Asked::Rule(_) | Asked::Default))
                .then(|| now + inner.settings.decision_expiry),
            created_at: now,
            urgent: kind != DecisionKind::Proposal && tool != REPORT_LIMITATION,
        };
        let decision = match asked {
            Asked::Review { rule, .. } => {
                let (id, reason) = self.classify(lease, run, &decision).await?;
                if autonomous && reason.is_none() {
                    return Err(ToolError::Blocked(
                        "classifier review is required in Autonomous mode for this action, but \
                         the classifier was unavailable"
                            .into(),
                    ));
                }
                if reason.is_some() {
                    decision.offers_standing_rule = false;
                    decision.expires_at = None;
                }
                inner
                    .db
                    .reviewed_decision(lease, &id, &decision, reason.as_deref(), rule)
                    .await
            }
            Asked::You { .. } | Asked::Dream => {
                inner.db.open_decision(Some(lease), &decision).await
            }
            Asked::Rule(rule) => inner.db.allow_by_rule(lease, &decision, rule).await,
            Asked::Default => inner.db.allow_by_default(lease, &decision).await,
        }
        .map_err(tool_error)?;
        inner.wake.wake(WakeTarget::Dispatcher);
        if decision.approved() {
            Err(ToolError::AuthorizedAndQueued)
        } else if waits_on(&decision, now) {
            *waited_on = Some(decision.id);
            Err(ToolError::WaitingOnYou)
        } else {
            // A replayed review the owner already declined, or that expired:
            // nothing waits and nothing will be performed (#1003).
            Err(ToolError::Blocked(format!(
                "{} for this call was closed without approval, so it will not be performed. Do \
                 not retry it; report it as not approved.",
                decision.id
            )))
        }
    }

    /// [`threadlane_core::link::HubLink::begin_perform`]: the stored call of
    /// an approved decision in the leased lane, if its arguments still hash
    /// to what you approved (invariant 7), with its intent recorded.
    pub(crate) async fn begin_perform(
        &self,
        lease: &Lease,
        run_id: RunId,
        id: DecisionId,
    ) -> Result<Perform, LinkError> {
        let inner = &self.core.inner;
        let db = &inner.db;
        let lane = self.check_lease(lease).await?;
        self.active_run(lease, run_id).await?;
        if inner
            .db
            .run_events(run_id)
            .await
            .map_err(link_error)?
            .iter()
            .any(dreaming::is_dream)
        {
            return Err(LinkError::Rejected(
                "a dream cannot perform a decision".into(),
            ));
        }

        let decision = db
            .decision(id)
            .await
            .map_err(link_error)?
            .filter(|decision| {
                decision.lane_id == lane.id
                    && decision.project_id == lane.project_id
                    && decision.approved()
                    && !decision.is_instruction_proposal()
            })
            .ok_or_else(|| {
                LinkError::Rejected(format!("{id} is not an approved decision in this lane"))
            })?;
        if let Some(outcome) = decision.outcome {
            return Ok(Perform::Recorded { outcome });
        }
        if derived_call_key(&decision.tool, &decision.arguments) != decision.arguments_hash {
            let outcome = json!({
                "performed": false,
                "error": format!(
                    "the stored call of {id} is not the one the user approved: its arguments \
                     no longer match their hash, so nothing was done"
                ),
            });
            db.finish_perform(lease, id, &outcome)
                .await
                .map_err(link_error)?;
            return Ok(Perform::Recorded { outcome });
        }
        let begin = db
            .begin_perform(lease, id, inner.clock.now())
            .await
            .map_err(link_error)?;
        let retry = match begin {
            ToolCallBegin::Finished(outcome) => return Ok(Perform::Recorded { outcome }),
            ToolCallBegin::Perform => false,
            ToolCallBegin::OutcomeUnknown => true,
        };
        inner.hook.reach(perform::AFTER_BEGIN)?;
        if memory::is_change(&decision.tool) {
            return self.perform_memory(lease, run_id, &decision).await;
        }
        if decision.tool == timers::CREATE_SCHEDULE || decision.tool == timers::CHANGE_ROUTINE {
            return self.perform_schedule(lease, run_id, &decision).await;
        }
        if decision.tool == CREATE_TASK {
            return self.perform_task(lease, run_id, &decision).await;
        }
        if crate::tools::always_asks_you(&decision.tool) {
            return self.perform_task_admin(lease, run_id, &decision).await;
        }
        if matches!(
            decision.tool.as_str(),
            crate::COMMENT
                | crate::CREATE_ISSUE
                | crate::MERGE
                | crate::MARK_READY
                | crate::LABEL_ISSUE
                | crate::CLOSE_PULL_REQUEST
                | threadlane_core::forge::GITHUB_CLI
                | crate::ASSIGN_ISSUE
                | crate::EDIT_PULL_REQUEST
                | crate::RESOLVE_REVIEW_THREAD
                | crate::REQUEST_REVIEW
                | threadlane_core::forge::CREATE_TAG
                | threadlane_core::forge::RETARGET_PULL_REQUEST
                | REPORT_LIMITATION
                | FILE_UPSTREAM_ISSUE
        ) {
            let (remote, action) = if decision.tool == FILE_UPSTREAM_ISSUE {
                if lane.kind != LaneKind::Task {
                    return Err(LinkError::Rejected(
                        "repository actions require a task lane".into(),
                    ));
                }
                let filing = crate::upstream::parse(&decision.arguments)
                    .map_err(|e| LinkError::Rejected(e.to_string()))?;
                (
                    filing.remote(),
                    RepositoryAction::CreateIssue {
                        title: filing.title,
                        body: filing.body,
                    },
                )
            } else if decision.tool == REPORT_LIMITATION {
                let (title, body) = dreaming::report_issue(&decision.arguments)
                    .map_err(|e| LinkError::Rejected(e.to_string()))?;
                (
                    dreaming::UPSTREAM.to_owned(),
                    RepositoryAction::CreateIssue { title, body },
                )
            } else {
                let action = crate::publish::repository_action_for_lane(
                    &decision.tool,
                    &decision.arguments,
                    lane.kind,
                )
                .map_err(|e| LinkError::Rejected(e.to_string()))?;
                // The lead's merge was checked before it was asked (#763), and
                // the lead may also run github_cli on registered repositories.
                if lane.kind != LaneKind::Task
                    && !(lane.kind == LaneKind::Lead
                        && matches!(
                            decision.tool.as_str(),
                            crate::MERGE | threadlane_core::forge::GITHUB_CLI
                        ))
                {
                    return Err(LinkError::Rejected(
                        "repository actions require a task lane".into(),
                    ));
                }
                let repo = db
                    .repositories(lane.project_id)
                    .await
                    .map_err(link_error)?
                    .into_iter()
                    .find(|r| decision.arguments["repository"] == r.name)
                    .ok_or_else(|| {
                        LinkError::Rejected("repository is no longer registered".into())
                    })?;
                (repo.remote_url, action)
            };
            // shortcut: a lost forge response stays unknown until these writes have a remote idempotency key.
            if !db
                .claim_forge_dispatch(lease, id)
                .await
                .map_err(link_error)?
            {
                let outcome =
                    json!({"unknown":true,"error":"A previous dispatch was interrupted."});
                self.finish_perform(lease, run_id, id, &outcome).await?;
                return Ok(Perform::Recorded { outcome });
            }
            return Ok(Perform::Repository { remote, action });
        }
        Ok(Perform::Call {
            tool: decision.tool,
            arguments: decision.arguments,
            retry,
        })
    }

    /// Performs an approved memory change in the hub, which is where memory
    /// is: the same record and step boundaries as a call the runner
    /// performs, with the effect between them. The change is keyed on the
    /// decision, so performing it again after an interruption writes
    /// nothing more (invariant 5). The runner is given the outcome.
    async fn perform_memory(
        &self,
        lease: &Lease,
        run_id: RunId,
        decision: &Decision,
    ) -> Result<Perform, LinkError> {
        let inner = &self.core.inner;
        let lane = self.check_lease(lease).await?;
        let by = MemoryAuthor {
            expected_version: None,
            lease: *lease,
            run_id,
            call_key: format!("perform:{}", decision.id),
            at: inner.clock.now(),
        };
        let outcome = match memory::execute(
            &inner.db,
            &by,
            lane.project_id,
            lane.task_id,
            &decision.tool,
            &decision.arguments,
        )
        .await
        {
            Ok(result) => json!({
                "performed": true,
                "summary": memory::performed(&decision.tool, &decision.arguments),
                "result": result,
            }),
            Err(ToolError::LeaseLost) => {
                return Err(LinkError::StaleLease {
                    lane_id: lease.lane_id,
                });
            }
            Err(error) => json!({ "performed": false, "error": error.to_string() }),
        };
        inner.hook.reach(perform::AFTER_EFFECT)?;
        self.finish_perform(lease, run_id, decision.id, &outcome)
            .await?;
        Ok(Perform::Recorded { outcome })
    }

    /// Creates an approved routine in the hub, which is where timers are,
    /// with the same record and step boundaries as [`Self::perform_memory`].
    /// The routine is keyed on the decision, so performing it again after
    /// an interruption creates nothing more (invariant 5).
    async fn perform_schedule(
        &self,
        lease: &Lease,
        run_id: RunId,
        decision: &Decision,
    ) -> Result<Perform, LinkError> {
        let inner = &self.core.inner;
        let lane = self.check_lease(lease).await?;
        let now = inner.clock.now();
        let performed = if decision.tool == timers::CHANGE_ROUTINE {
            timers::perform_change(&inner.db, now, &lane, decision).await
        } else {
            timers::perform_schedule(&inner.db, now, &lane, decision).await
        };
        let outcome = match performed {
            Ok(result) if decision.tool == timers::CHANGE_ROUTINE => json!({
                "performed": true,
                "summary": format!(
                    "Routine {} is now {}; it is next due at {}.",
                    result["timer_id"].as_str().unwrap_or_default(),
                    result["status"].as_str().unwrap_or_default(),
                    result["due_at"].as_str().unwrap_or_default()
                ),
                "result": result,
            }),
            Ok(result) => json!({
                "performed": true,
                "summary": format!(
                    "Routine {} is created; it is next due at {}.",
                    result["timer_id"].as_str().unwrap_or_default(),
                    result["due_at"].as_str().unwrap_or_default()
                ),
                "result": result,
            }),
            Err(ToolError::LeaseLost) => {
                return Err(LinkError::StaleLease {
                    lane_id: lease.lane_id,
                });
            }
            Err(error) => json!({ "performed": false, "error": error.to_string() }),
        };
        inner.hook.reach(perform::AFTER_EFFECT)?;
        self.finish_perform(lease, run_id, decision.id, &outcome)
            .await?;
        Ok(Perform::Recorded { outcome })
    }

    /// Creates the task of an accepted proposal in the hub, which is where
    /// tasks are, with the same record and step boundaries as
    /// [`Self::perform_memory`]. The task is keyed on the decision, so
    /// performing it again after an interruption creates nothing more
    /// (invariant 5), and it is work you requested from then on.
    async fn perform_task(
        &self,
        lease: &Lease,
        run_id: RunId,
        decision: &Decision,
    ) -> Result<Perform, LinkError> {
        let inner = &self.core.inner;
        let lane = self.check_lease(lease).await?;
        let run = self.active_run(lease, run_id).await?;
        let tools = HubTools::new(
            inner.db.clone(),
            Arc::clone(&inner.clock),
            Arc::clone(&inner.wake) as Arc<dyn Waker>,
            None,
        )
        .with_default_models(inner.settings.default_models.clone());
        let context = ToolContext {
            lease: *lease,
            run_id,
            project_id: lane.project_id,
            agent_id: run.agent_id,
            task_id: lane.task_id,
            call_id: None,
        };
        let outcome = match tools.create_accepted_task(&context, decision).await {
            Ok(task) if task.get("review_status").is_some() => json!({
                "performed": true,
                "summary": format!("Reused the review on {}.", task["task_id"].as_str().unwrap_or_default()),
                "result": task,
            }),
            Ok(task) => json!({
                "performed": true,
                "summary": format!(
                    "Task {} is created: {}.",
                    task["task_id"].as_str().unwrap_or_default(),
                    task["title"].as_str().unwrap_or_default()
                ),
                "result": task,
            }),
            Err(ToolError::LeaseLost) => {
                return Err(LinkError::StaleLease {
                    lane_id: lease.lane_id,
                });
            }
            Err(error) => json!({ "performed": false, "error": error.to_string() }),
        };
        inner.hook.reach(perform::AFTER_EFFECT)?;
        self.finish_perform(lease, run_id, decision.id, &outcome)
            .await?;
        Ok(Perform::Recorded { outcome })
    }

    /// Deletes or cleans up the tasks of an approved call in the hub, which
    /// is where tasks are, with the same record and step boundaries as
    /// [`Self::perform_memory`] (#914). Each task is checked again, so one
    /// that started running since you were asked is skipped. Performing it
    /// again after an interruption deletes nothing more: the tasks the first
    /// attempt deleted are reported as skipped, no longer found.
    async fn perform_task_admin(
        &self,
        lease: &Lease,
        run_id: RunId,
        decision: &Decision,
    ) -> Result<Perform, LinkError> {
        let inner = &self.core.inner;
        let lane = self.check_lease(lease).await?;
        let now = inner.clock.now();
        let outcome = match crate::tools::perform_task_admin(&inner.db, &lane, decision, now).await
        {
            Ok((result, removals)) => {
                self.core
                    .remove_deleted_worktrees(&removals, "deleted", now)
                    .await;
                json!({
                    "performed": true,
                    "summary": result["summary"].clone(),
                    "result": result,
                })
            }
            Err(ToolError::LeaseLost) => {
                return Err(LinkError::StaleLease {
                    lane_id: lease.lane_id,
                });
            }
            Err(error) => json!({ "performed": false, "error": error.to_string() }),
        };
        inner.hook.reach(perform::AFTER_EFFECT)?;
        self.finish_perform(lease, run_id, decision.id, &outcome)
            .await?;
        Ok(Perform::Recorded { outcome })
    }

    /// [`threadlane_core::link::HubLink::finish_perform`].
    pub(crate) async fn finish_perform(
        &self,
        lease: &Lease,
        run_id: RunId,
        id: DecisionId,
        outcome: &Json,
    ) -> Result<(), LinkError> {
        let inner = &self.core.inner;
        self.check_lease(lease).await?;
        self.active_run(lease, run_id).await?;
        if inner
            .db
            .run_events(run_id)
            .await
            .map_err(link_error)?
            .iter()
            .any(dreaming::is_dream)
        {
            return Err(LinkError::Rejected(
                "a dream cannot perform a decision".into(),
            ));
        }

        inner
            .db
            .finish_perform(lease, id, outcome)
            .await
            .map_err(link_error)?;
        inner.hook.reach(perform::AFTER_FINISH)?;
        Ok(())
    }
}

/// Who answers a paused call; `proposal` when it starts work you did not
/// request.
#[derive(Clone, Copy)]
enum Asked {
    Dream,
    Review {
        offers_rule: bool,
        proposal: bool,
        /// The tier 3 standing rule that had it reviewed instead of asked.
        rule: Option<StandingRuleId>,
    },
    You {
        offers_rule: bool,
        proposal: bool,
    },
    Rule(StandingRuleId),
    /// The gate's built-in default allowed it.
    Default,
}

/// What the own-work row's verdict makes of a call the matrix asked about.
fn own_work_asked(asked: Option<Asked>, verdict: Verdict) -> Result<Option<Asked>, ToolError> {
    Ok(match verdict {
        Verdict::Block { reason } => return Err(ToolError::Blocked(reason)),
        Verdict::AllowByDefault => Some(Asked::Default),
        Verdict::Allow { rule: Some(rule) } => Some(Asked::Rule(rule)),
        Verdict::Review { offers_rule, rule } => Some(Asked::Review {
            offers_rule,
            proposal: false,
            rule,
        }),
        Verdict::Ask { offers_rule } => Some(Asked::You {
            offers_rule,
            proposal: false,
        }),
        // The row never allows without a record; keep the matrix's answer.
        Verdict::Allow { rule: None } => asked,
    })
}

/// Retries of one approved merge refused only because its base branch moved.
const BASE_MOVED_RETRIES: usize = 3;

/// An approved merge that GitHub refused only because the base branch moved.
fn base_moved(d: &Decision) -> bool {
    d.outcome.as_ref().is_some_and(|o| {
        o["performed"] == false
            && o["error"]
                .as_str()
                .is_some_and(|e| e.to_ascii_lowercase().contains("base branch was modified"))
    })
}

/// An approved limitation report whose filing failed, with its text as approved.
fn failed_report(d: &Decision) -> bool {
    d.tool == REPORT_LIMITATION
        && d.approved()
        && d.outcome.as_ref().is_some_and(|o| o["performed"] == false)
        && derived_call_key(&d.tool, &d.arguments) == d.arguments_hash
}

/// The record of a call that failed in a way that is safe to answer the same
/// way again. Other errors leave the call unfinished.
fn error_record(error: &ToolError) -> Option<Json> {
    let (kind, message) = match error {
        ToolError::UnknownTool(name) => ("unknown_tool", name),
        ToolError::InvalidArguments(message) => ("invalid_arguments", message),
        ToolError::Blocked(message) => ("blocked", message),
        ToolError::Failed(message) => ("failed", message),
        ToolError::WaitingOnYou => ("waiting_on_you", &String::new()),
        ToolError::AuthorizedAndQueued => ("authorized_and_queued", &String::new()),
        _ => return None,
    };
    Some(json!({ ERROR_RECORD: { "kind": kind, "message": message } }))
}

/// Whether a decision is still open for the owner's answer.
fn waits_on(d: &Decision, now: Timestamp) -> bool {
    d.status == DecisionStatus::Pending && d.expires_at.is_none_or(|at| at > now)
}

/// Whether the answer to `d` reaches `run`: it resumes the session that
/// opened the card, so only a call of that session may wait on it (#1003).
fn answers_here(d: &Decision, run: &Run) -> bool {
    d.session_id == Some(run.session_id)
}

/// Whether a recorded call result is a wait on the owner's answer.
pub(crate) fn waited_on_you(result: &Json) -> bool {
    result[ERROR_RECORD]["kind"] == "waiting_on_you"
}

/// The decision a recorded wait on the owner's answer waits on, if recorded.
pub(crate) fn waited_on(result: &Json) -> Option<DecisionId> {
    if !waited_on_you(result) {
        return None;
    }
    result[ERROR_RECORD]["decision"]
        .as_i64()
        .map(DecisionId::from)
}

/// A recorded result, or the recorded error.
fn replay(result: Json) -> Result<Json, ToolError> {
    let Some(record) = result.get(ERROR_RECORD) else {
        return Ok(result);
    };
    let message = record
        .get("message")
        .and_then(Json::as_str)
        .unwrap_or_default()
        .to_owned();
    Err(match record.get("kind").and_then(Json::as_str) {
        Some("unknown_tool") => ToolError::UnknownTool(message),
        Some("invalid_arguments") => ToolError::InvalidArguments(message),
        Some("blocked") => ToolError::Blocked(message),
        Some("waiting_on_you") => ToolError::WaitingOnYou,
        Some("authorized_and_queued") => ToolError::AuthorizedAndQueued,
        _ => ToolError::Failed(message),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorded_errors_replay_as_the_same_error() {
        for error in [
            ToolError::UnknownTool("x".into()),
            ToolError::InvalidArguments("bad".into()),
            ToolError::Blocked("no".into()),
            ToolError::Failed("boom".into()),
            ToolError::WaitingOnYou,
            ToolError::AuthorizedAndQueued,
        ] {
            let record = error_record(&error).unwrap();
            assert_eq!(replay(record), Err(error));
        }
        assert!(error_record(&ToolError::LeaseLost).is_none());
        assert_eq!(replay(json!({"outbox_id": 3})), Ok(json!({"outbox_id": 3})));
    }

    #[test]
    fn an_own_work_block_refuses_instead_of_asking() {
        let asked = Some(Asked::You {
            offers_rule: false,
            proposal: false,
        });
        assert!(matches!(
            own_work_asked(asked, Verdict::Block { reason: "off".into() }),
            Err(ToolError::Blocked(reason)) if reason == "off"
        ));
        assert!(matches!(
            own_work_asked(asked, Verdict::Allow { rule: None }),
            Ok(Some(Asked::You { .. }))
        ));
        assert!(matches!(
            own_work_asked(asked, Verdict::AllowByDefault),
            Ok(Some(Asked::Default))
        ));
    }
}
