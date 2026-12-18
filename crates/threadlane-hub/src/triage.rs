//! The cheap triage model for lead wakes (see [`threadlane_core::triage`]).
//!
//! A lead wake whose every event is of a kind with a triage model is shown
//! to that model first, with a compact summary of the project. It answers
//! only `stay_silent`, recorded as the events' skip reason, or `escalate`,
//! which starts the lead's run as before. It is asked through a durable
//! one-shot question on the hub machine, on the backend the setting names
//! (or the first free one when it names none), so it holds no tools and
//! cannot message anyone.
//!
//! Some wakes always reach the lead without asking: your messages and
//! routines you run from the app, answered decisions, task results (failed,
//! stopped or finished), stops, follow-ups that answer a Space lead's ask or
//! continue work you asked for, and on GitHub reviews, merges, approvals and
//! anything about a task's branch or pull request. It fails open: an error,
//! a timeout, an unclear answer or a chosen backend that cannot answer now
//! escalates.

use std::collections::HashMap;

use serde_json::{Value as Json, json};
use threadlane_core::backend::free_backends;
use threadlane_core::github::{GITHUB_SOURCE, GithubItem, GithubKind};
use threadlane_core::ids::TimerId;
use threadlane_core::model::{BackendKind, Event, EventKind, Lease, Project, TimerCategory};
use threadlane_core::store::{DecisionStore, MachineStore, OrgStore, StoreResult, TimerStore};
use threadlane_core::triage::{
    FOLLOW_UP, GITHUB, OUTSIDE, ROUTINE, Triage, TriageChoice, TriageSetting,
};

use crate::core::HubCore;

pub use threadlane_core::triage::SILENT_PREFIX;

/// The open tasks the summary lists at most.
const SUMMARY_TASKS: usize = 20;

const INSTRUCTIONS: &str = "You triage a wake of a project's lead agent. Decide only whether the lead must run for these events. Answer stay_silent only when they clearly need no action, no decision and no message to the owner, such as a routine check that finds nothing new or a notification about work nobody is waiting on. Answer escalate when anything may need action, a reply, a review or a decision, or when you are unsure. You take no action yourself.";

/// What to do with a batch of lead events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Plan {
    /// Wake the lead without asking, for this reason.
    Escalate(&'static str),
    /// Ask this backend and model first.
    Ask(TriageChoice),
}

/// The kind of wake `event` is for triage, or why it always reaches the lead.
fn wake_kind(event: &Event) -> Result<&'static str, &'static str> {
    match event.kind {
        EventKind::TimerFired => {
            if event.source != threadlane_store::TIMER_SOURCE {
                return Err("not a timer of this hub");
            }
            if event.payload["manual"].as_bool() == Some(true) {
                return Err("you ran the routine from the app");
            }
            match event.payload["category"].as_str() {
                Some(category) if category == TimerCategory::Schedule.as_str() => Ok(ROUTINE),
                Some(category) if category == TimerCategory::FollowUp.as_str() => {
                    if !event.payload["space_lead_event"].is_null() {
                        Err("a follow-up for a Space lead's ask")
                    } else if event.requested {
                        Err("a follow-up on work you asked for")
                    } else {
                        Ok(FOLLOW_UP)
                    }
                }
                _ => Err("a system timer"),
            }
        }
        EventKind::OutsideEvent if event.source == GITHUB_SOURCE => Ok(GITHUB),
        EventKind::OutsideEvent => Ok(OUTSIDE),
        EventKind::UserMessage => Err("a message from you"),
        EventKind::DecisionAnswer => Err("an answered decision"),
        EventKind::TaskStart | EventKind::TaskResult => Err("a task result"),
        EventKind::Stop => Err("a stop"),
        _ => Err("this kind of wake always reaches the lead"),
    }
}

/// Why a GitHub item always reaches the lead without asking, if it does,
/// judged from the item alone: a review, a merge or an approval, or a task's
/// branch. Whether it is about a task's pull request is read separately.
pub(crate) fn github_always_escalates(item: &GithubItem) -> Option<&'static str> {
    if item.kind == GithubKind::Review {
        return Some("a review on GitHub");
    }
    if item
        .branch
        .as_deref()
        .is_some_and(|branch| branch.starts_with("threadlane/"))
    {
        return Some("a task's branch on GitHub");
    }
    let text = format!("{}\n{}", item.title, item.body).to_lowercase();
    if ["merged", "approved", "approve"]
        .iter()
        .any(|word| text.contains(word))
    {
        return Some("a merge or an approval on GitHub");
    }
    None
}

/// Whether to ask a triage model about `events`, and which, from the
/// project's setting and each routine's own choice by timer id. Every event
/// must be of a kind with a model, and every one must name the same backend
/// and model: a batch whose events choose differently wakes the lead, so no
/// event's choice is overridden by another's (an unavailable backend one of
/// them chose cannot be silenced by a different backend's answer).
pub(crate) fn plan(
    events: &[Event],
    triage: &Triage,
    routine_models: &HashMap<i64, TriageChoice>,
) -> Plan {
    let mut chosen = None;
    for event in events {
        let kind = match wake_kind(event) {
            Ok(kind) => kind,
            Err(why) => return Plan::Escalate(why),
        };
        if kind == GITHUB {
            match serde_json::from_value::<GithubItem>(event.payload.clone()) {
                Ok(item) => {
                    if let Some(why) = github_always_escalates(&item) {
                        return Plan::Escalate(why);
                    }
                }
                Err(_) => return Plan::Escalate("an unreadable GitHub event"),
            }
        }
        let own = (kind == ROUTINE)
            .then(|| {
                event.payload["timer_id"]
                    .as_i64()
                    .and_then(|id| routine_models.get(&id))
            })
            .flatten();
        let Some(choice) = own.cloned().or_else(|| triage.choice(kind)) else {
            return Plan::Escalate("triage is off for this kind of wake");
        };
        match &chosen {
            None => chosen = Some(choice),
            Some(first) if *first == choice => {}
            Some(_) => {
                return Plan::Escalate("wakes in this batch choose different triage models");
            }
        }
    }
    chosen.map_or(Plan::Escalate("nothing to triage"), Plan::Ask)
}

/// Whether a triage answer keeps the lead asleep, and why.
pub(crate) fn silent_reason(answer: &Json) -> Option<&str> {
    (answer["verdict"].as_str() == Some("stay_silent"))
        .then(|| answer["reason"].as_str())
        .flatten()
}

impl HubCore {
    /// A project's triage setting: its own, the space's default and the
    /// hub's, with the backends a triage model can run on. The project's
    /// wins, then the space's, then the hub's.
    pub(crate) async fn triage_setting(&self, project: &Project) -> StoreResult<TriageSetting> {
        let (own, space) = self.inner.db.project_triage(project.id).await?;
        Ok(TriageSetting {
            project: own,
            space,
            hub: self.inner.settings.triage.clone(),
            backends: Some(self.triage_backends().await?),
        })
    }

    /// The space's default triage and the hub's, as the space's Team page
    /// reads it: no project setting.
    pub(crate) async fn space_triage_setting(&self) -> StoreResult<TriageSetting> {
        Ok(TriageSetting {
            project: None,
            space: self.inner.db.space_triage().await?,
            hub: self.inner.settings.triage.clone(),
            backends: Some(self.triage_backends().await?),
        })
    }

    /// The backends of this hub, in [`BackendKind::ALL`] order. Once the
    /// hub machine has reported, only those it can run now.
    pub(crate) async fn triage_backends(&self) -> StoreResult<Vec<BackendKind>> {
        let hub = self
            .inner
            .db
            .machines()
            .await?
            .into_iter()
            .find(|machine| machine.is_hub);
        let usable = hub.map(|machine| free_backends(&machine.backends, machine.id, &[]));
        Ok(BackendKind::ALL
            .iter()
            .copied()
            .filter(|kind| self.inner.backends.iter().any(|b| b.kind() == *kind))
            .filter(|kind| usable.as_ref().is_none_or(|usable| usable.contains(kind)))
            .collect())
    }

    /// The backends this hub has, whether or not they can run now: what a
    /// saved setting may name.
    pub(crate) fn configured_backends(&self) -> Vec<BackendKind> {
        BackendKind::ALL
            .iter()
            .copied()
            .filter(|kind| self.inner.backends.iter().any(|b| b.kind() == *kind))
            .collect()
    }

    /// Asks the triage model about a lead wake when the project's setting
    /// covers it. Returns the model's reason when it keeps the lead asleep;
    /// `None` wakes the lead. A store error is returned; any other failure
    /// wakes the lead.
    pub(crate) async fn triage_lead_wake(
        &self,
        lease: &Lease,
        project: &Project,
        events: &[Event],
    ) -> StoreResult<Option<String>> {
        let db = &self.inner.db;
        let setting = self.triage_setting(project).await?;
        let mut routine_models = HashMap::new();
        for event in events {
            if let Some(id) = event.payload["timer_id"].as_i64()
                && event.kind == EventKind::TimerFired
                && let Some(timer) = db.timer(TimerId(id)).await?
                && let Some(model) = timer.triage_model
            {
                routine_models.insert(
                    id,
                    TriageChoice {
                        backend: timer.triage_backend,
                        model,
                    },
                );
            }
        }
        if setting.effective().is_off() && routine_models.is_empty() {
            return Ok(None);
        }
        let choice = match plan(events, setting.effective(), &routine_models) {
            Plan::Escalate(why) => {
                tracing::debug!(project = project.name, why, "lead wake not triaged");
                return Ok(None);
            }
            Plan::Ask(choice) => choice,
        };
        for event in events.iter().filter(|event| event.source == GITHUB_SOURCE) {
            let item: GithubItem = match serde_json::from_value(event.payload.clone()) {
                Ok(item) => item,
                Err(_) => return Ok(None),
            };
            if crate::github::Routes::about_task_work(db, &item).await? {
                tracing::debug!(project = project.name, "GitHub event on a task's work");
                return Ok(None);
            }
        }
        let data = json!({
            "project": self.triage_summary(project).await?,
            "events": events.iter().map(crate::review::event_data).collect::<Vec<_>>(),
        });
        let ids: Vec<i64> = events.iter().map(|event| event.id.get()).collect();
        // A setting saved before backends could be chosen keeps its key.
        let key = match choice.backend {
            None => crate::tools::derived_call_key("triage", &json!([ids, choice.model])),
            Some(backend) => crate::tools::derived_call_key(
                "triage",
                &json!([ids, choice.model, backend.as_str()]),
            ),
        };
        let answer = self
            .ask_once(
                lease,
                &key,
                (INSTRUCTIONS, &["stay_silent", "escalate"], "escalate"),
                &data,
                (choice.backend, Some(choice.model)),
            )
            .await?;
        let reason = silent_reason(&answer).map(str::to_owned);
        tracing::info!(
            project = project.name,
            silent = reason.is_some(),
            reason = answer["reason"].as_str().unwrap_or_default(),
            "triaged a lead wake"
        );
        Ok(reason)
    }

    /// What the triage model is told about the project: its open tasks and
    /// how many decisions wait on you.
    async fn triage_summary(&self, project: &Project) -> StoreResult<Json> {
        let db = &self.inner.db;
        let tasks = db.tasks_for_projects(&[project.id]).await?;
        let open: Vec<_> = tasks
            .iter()
            .filter(|task| !task.status.is_terminal())
            .collect();
        let decisions = db.pending_decisions(project.lead_lane_id).await?.len();
        Ok(json!({
            "name": project.name,
            "description": project.description,
            "open_tasks": open
                .iter()
                .take(SUMMARY_TASKS)
                .map(|task| json!({"id": task.id.to_string(), "title": task.title, "status": task.status}))
                .collect::<Vec<_>>(),
            "more_open_tasks": open.len().saturating_sub(SUMMARY_TASKS),
            "decisions_waiting_on_owner": decisions,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use threadlane_core::ids::{EventId, LaneId, ProjectId};
    use threadlane_core::model::{EventStatus, Trust};
    use threadlane_core::time::Timestamp;

    fn event(kind: EventKind, source: &str, payload: Json) -> Event {
        Event {
            id: EventId(1),
            project_id: ProjectId(1),
            lane_id: LaneId(1),
            source: source.to_owned(),
            source_event_id: "1".to_owned(),
            kind,
            payload,
            trust: Trust::System,
            requested: false,
            session_ref: None,
            decision_ref: None,
            reply_to_ref: None,
            status: EventStatus::Pending,
            claimed_by_run: None,
            attempts: 0,
            received_at: Timestamp::from_millis(0),
            status_reason: None,
            trace_id: String::new(),
        }
    }

    fn routine(timer: i64) -> Event {
        event(
            EventKind::TimerFired,
            threadlane_store::TIMER_SOURCE,
            json!({"timer_id": timer, "category": "schedule", "instruction": "scan"}),
        )
    }

    fn github(kind: &str, title: &str, branch: Option<&str>) -> Event {
        event(
            EventKind::OutsideEvent,
            GITHUB_SOURCE,
            json!({"id":"n1","kind":kind,"repository":"o/r","pull_request":7,"branch":branch,
                   "author":"bot","title":title,"body":"","url":null,"at":"2026-12-17T00:00:00Z"}),
        )
    }

    fn on(kinds: &[&str]) -> Triage {
        Triage {
            models: kinds
                .iter()
                .map(|kind| ((*kind).to_owned(), "cheap".to_owned()))
                .collect(),
            ..Triage::default()
        }
    }

    fn ask(backend: Option<BackendKind>, model: &str) -> Plan {
        Plan::Ask(TriageChoice {
            backend,
            model: model.into(),
        })
    }

    #[test]
    fn off_by_default_every_wake_escalates() {
        let none = HashMap::new();
        for events in [vec![routine(1)], vec![github("comment", "hi", None)]] {
            assert!(matches!(
                plan(&events, &Triage::default(), &none),
                Plan::Escalate(_)
            ));
        }
    }

    #[test]
    fn a_covered_wake_asks_its_model_and_a_routines_own_model_wins() {
        let none = HashMap::new();
        let triage = on(&[ROUTINE, GITHUB]);
        assert_eq!(plan(&[routine(1)], &triage, &none), ask(None, "cheap"));
        let own = HashMap::from([(
            1,
            TriageChoice {
                backend: Some(BackendKind::Codex),
                model: "own".into(),
            },
        )]);
        assert_eq!(
            plan(&[routine(1)], &Triage::default(), &own),
            ask(Some(BackendKind::Codex), "own")
        );
        let mut chosen = triage.clone();
        chosen.backends.insert(GITHUB.into(), BackendKind::Opencode);
        assert_eq!(
            plan(&[github("comment", "A comment", None)], &chosen, &none),
            ask(Some(BackendKind::Opencode), "cheap")
        );
    }

    #[test]
    fn a_batch_escalates_unless_every_event_is_covered() {
        let none = HashMap::new();
        let triage = on(&[ROUTINE]);
        let follow_up = event(
            EventKind::TimerFired,
            threadlane_store::TIMER_SOURCE,
            json!({"timer_id": 2, "category": "follow_up"}),
        );
        assert!(matches!(
            plan(&[routine(1), follow_up], &triage, &none),
            Plan::Escalate(_)
        ));
    }

    #[test]
    fn a_batch_with_different_choices_escalates_and_a_matching_one_asks() {
        let none = HashMap::new();
        let mut triage = on(&[ROUTINE, GITHUB]);
        let comment = github("comment", "A comment", None);
        assert_eq!(
            plan(&[routine(1), comment.clone()], &triage, &none),
            ask(None, "cheap")
        );
        triage.backends.insert(GITHUB.into(), BackendKind::Codex);
        assert!(matches!(
            plan(&[routine(1), comment.clone()], &triage, &none),
            Plan::Escalate(_)
        ));
        triage.backends.insert(ROUTINE.into(), BackendKind::Codex);
        assert_eq!(
            plan(&[routine(1), comment.clone()], &triage, &none),
            ask(Some(BackendKind::Codex), "cheap")
        );
        // A routine's own backend differing from the kind's wakes the lead.
        let own = HashMap::from([(
            1,
            TriageChoice {
                backend: Some(BackendKind::Claude),
                model: "cheap".into(),
            },
        )]);
        assert!(matches!(
            plan(&[comment, routine(1)], &triage, &own),
            Plan::Escalate(_)
        ));
    }

    #[test]
    fn owner_decision_and_task_wakes_always_escalate() {
        let none = HashMap::new();
        let triage = on(&[ROUTINE, FOLLOW_UP, GITHUB, OUTSIDE]);
        let manual = event(
            EventKind::TimerFired,
            threadlane_store::TIMER_SOURCE,
            json!({"timer_id": 1, "category": "schedule", "manual": true}),
        );
        let space_lead_follow_up = event(
            EventKind::TimerFired,
            threadlane_store::TIMER_SOURCE,
            json!({"timer_id": 3, "category": "follow_up", "space_lead_event": 42}),
        );
        let mut requested_follow_up = event(
            EventKind::TimerFired,
            threadlane_store::TIMER_SOURCE,
            json!({"timer_id": 4, "category": "follow_up"}),
        );
        requested_follow_up.requested = true;
        for always in [
            event(EventKind::UserMessage, "client", json!({"text": "hi"})),
            event(EventKind::DecisionAnswer, "decision", json!({})),
            event(EventKind::TaskResult, "task", json!({"status": "failed"})),
            event(EventKind::TaskResult, "task", json!({"status": "stopped"})),
            event(EventKind::System, "task", json!({})),
            event(EventKind::Stop, "client", json!({})),
            event(EventKind::Dream, "timer", json!({})),
            manual,
            space_lead_follow_up,
            requested_follow_up,
        ] {
            assert!(
                matches!(
                    plan(&[routine(1), always.clone()], &triage, &none),
                    Plan::Escalate(_)
                ),
                "{:?} must escalate",
                always.kind
            );
        }
    }

    #[test]
    fn github_reviews_merges_approvals_and_task_branches_always_escalate() {
        let none = HashMap::new();
        let triage = on(&[GITHUB]);
        for always in [
            github("review", "APPROVED", None),
            github("notification", "Pull request merged", None),
            github("comment", "Approved, ship it", None),
            github("check_result", "ci: success", Some("threadlane/T-0001")),
        ] {
            assert!(matches!(plan(&[always], &triage, &none), Plan::Escalate(_)));
        }
        let unreadable = event(EventKind::OutsideEvent, GITHUB_SOURCE, json!({"x": 1}));
        assert!(matches!(
            plan(&[unreadable], &triage, &none),
            Plan::Escalate(_)
        ));
    }

    #[test]
    fn only_a_clear_stay_silent_keeps_the_lead_asleep() {
        assert_eq!(
            silent_reason(&json!({"verdict":"stay_silent","reason":"Nothing new"})),
            Some("Nothing new")
        );
        assert_eq!(
            silent_reason(&json!({"verdict":"escalate","reason":"A new issue"})),
            None
        );
        assert_eq!(silent_reason(&json!({"verdict":"stay_silent"})), None);
        assert_eq!(silent_reason(&json!("stay_silent")), None);
    }
}
