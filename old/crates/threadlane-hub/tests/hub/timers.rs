//! Timers and routines at the hub (Plan.md §7, docs/milestone-8.md §2): the
//! four tools and their guardrails, the ask before an agent's routine,
//! `requested` from the creator, the scheduler pass on the fake clock with
//! crashes between its steps (invariant 4), and the Timers capability.

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value as Json, json};
use threadlane_core::client::{
    ApiError, DecisionRequest, OverviewReply, OverviewRequest, TimerReply, TimerRequest,
};
use threadlane_core::github::GithubSource;
use threadlane_core::ids::{AgentId, DecisionId};
use threadlane_core::link::{Begin, HubLink, Perform, RunAssignment};
use threadlane_core::model::{
    BackendKind, EventKind, EventStatus, LaneKind, Lease, MAX_LIVE_TIMERS, Mode, NewAgent,
    NewBinding, NewTimer, Recurrence, Rule, RunOutcome, SessionChoice, StartRun, Timer,
    TimerCategory, TimerCreator, TimerStatus,
};
use threadlane_core::recurrence::upcoming;
use threadlane_core::runtime::NoHooks;
use threadlane_core::runtime::steps::{perform, scheduler};
use threadlane_core::store::{DecisionStore, InboxStore, OrgStore, SessionStore, TimerStore};
use threadlane_core::time::{Clock, Timestamp};
use threadlane_core::tools::ToolError;
use threadlane_hub::{
    CANCEL_TIMER, CHANGE_ROUTINE, CREATE_SCHEDULE, CREATE_TASK, HubSettings, LIST_RUNS,
    LIST_TIMERS, SET_FOLLOW_UP, SKIP_REASON,
};
use threadlane_testkit::CrashPlan;

use crate::common::{PAST_LEASE, Stop, TestHub, begin};

/// One run in progress, and the link it calls tools through.
struct Running<'a> {
    link: &'a dyn HubLink,
    lease: Lease,
    run: RunAssignment,
}

impl Running<'_> {
    async fn call(&self, call_id: &str, tool: &str, arguments: Json) -> Result<Json, ToolError> {
        self.link
            .call_tool(
                &self.lease,
                self.run.run_id,
                Some(call_id),
                tool,
                &arguments,
            )
            .await
    }

    async fn end(&self) -> RunOutcome {
        let outcome = self
            .link
            .complete(&self.lease, self.run.run_id, None)
            .await
            .unwrap();
        assert_eq!(self.link.begin_run(&self.lease).await.unwrap(), Begin::Idle);
        self.link.release(&self.lease).await.unwrap();
        outcome
    }
}

async fn hub() -> TestHub {
    let hub = TestHub::start().await;
    hub.hello().await;
    hub
}

/// A run of General's lead triggered by a message from you.
async fn lead_run<'a>(hub: &'a TestHub, id: &str) -> Running<'a> {
    hub.send(id, "Keep an eye on the build").await;
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    Running {
        link: &*hub.link,
        lease,
        run,
    }
}

fn refused(result: Result<Json, ToolError>, why: &str) {
    match result {
        Err(ToolError::InvalidArguments(message)) => {
            assert!(message.contains(why), "{why:?} in {message:?}");
        }
        other => panic!("expected a refusal saying {why:?}, got {other:?}"),
    }
}

/// Every event in General's lead lane, any status.
async fn timer_events(hub: &TestHub) -> Vec<threadlane_core::model::Event> {
    let lane = hub.general().await.lead_lane_id;
    let mut events = Vec::new();
    for id in 1.. {
        let Some(event) = hub
            .db
            .event(threadlane_core::ids::EventId(id))
            .await
            .unwrap()
        else {
            break;
        };
        if event.lane_id == lane && event.kind == EventKind::TimerFired {
            events.push(event);
        }
    }
    events
}

fn daily(hour: u8, minute: u8, zone: &str) -> Recurrence {
    Recurrence {
        rule: Rule::Daily { hour, minute },
        zone: zone.to_owned(),
    }
}

/// Creates a routine of yours in General through the client interface.
async fn your_routine(hub: &TestHub, recurrence: Recurrence) -> Timer {
    match hub
        .api
        .timers(TimerRequest::CreateRoutine {
            project: None,
            instruction: "Summarize the open pull requests.".into(),
            recurrence,
            client_request_id: "r-1".into(),
        })
        .await
        .unwrap()
    {
        TimerReply::Timer { timer } => timer,
        other => panic!("expected a timer, got {other:?}"),
    }
}

#[tokio::test]
async fn a_follow_up_fires_once_into_the_lane_that_set_it_and_its_run_reads_it() {
    let hub = hub().await;
    let lead = lead_run(&hub, "m-1").await;
    let set = lead
        .call(
            "f1",
            SET_FOLLOW_UP,
            json!({ "instruction": "Check whether the build is green.", "in_minutes": 5 }),
        )
        .await
        .unwrap();
    assert_eq!(set["category"], json!("follow_up"));
    assert_eq!(set["due_at"], json!("2026-01-01T00:05:00Z"));
    assert_eq!(
        lead.call(
            "f1",
            SET_FOLLOW_UP,
            json!({ "instruction": "x", "in_minutes": 9 })
        )
        .await
        .unwrap(),
        set,
        "the same call creates nothing more"
    );
    assert_eq!(lead.end().await, RunOutcome::Silent);
    assert_eq!(
        hub.db
            .project_timers(hub.general().await.id)
            .await
            .unwrap()
            .len(),
        1
    );

    assert_eq!(hub.core.schedule_once().await.unwrap(), 0, "not due yet");
    hub.clock.advance(Duration::from_secs(5 * 60));
    assert_eq!(hub.core.schedule_once().await.unwrap(), 1);
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0, "fired once");
    let events = timer_events(&hub).await;
    assert_eq!(events.len(), 1);
    assert!(events[0].requested, "set in a run you asked for");
    let timer = hub
        .db
        .timer(threadlane_core::ids::TimerId(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((timer.status, timer.fire_count), (TimerStatus::Done, 1));

    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.events, [events[0].id]);
    assert!(
        run.prompt.contains(
            "Follow-up 2 fired. Set by an agent, in an earlier run; due at \
             2026-01-01T00:05:00Z. Its instruction:\nCheck whether the build is green."
        ),
        "{}",
        run.prompt
    );
    Running {
        link: &*hub.link,
        lease,
        run,
    }
    .end()
    .await;
}

async fn bind_engineer(hub: &TestHub) -> AgentId {
    let agent = hub
        .db
        .create_agent(&NewAgent::named("Engineer", "engineer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: hub.general().await.id,
            agent_id: agent.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    agent.id
}

#[tokio::test]
async fn a_task_sets_its_follow_up_in_its_own_lane() {
    let hub = hub().await;
    let agent = bind_engineer(&hub).await;
    let lead = lead_run(&hub, "m-task").await;
    lead.call(
        "t1",
        CREATE_TASK,
        json!({ "title": "page", "goal": "the page is up", "agent": "Engineer" }),
    )
    .await
    .unwrap();
    lead.end().await;
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Task);
    let task = Running {
        link: &*hub.link,
        lease,
        run,
    };
    let set = task
        .call(
            "f1",
            SET_FOLLOW_UP,
            json!({ "instruction": "Look at the deploy.", "at": "2026-01-01T02:00:00+01:00" }),
        )
        .await
        .unwrap();
    assert_eq!(set["due_at"], json!("2026-01-01T01:00:00Z"));
    let timer = hub
        .db
        .timer(threadlane_core::ids::TimerId(2))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(timer.lane_id, lease.lane_id);
    assert_eq!(
        timer.task_ref.map(|id| id.to_string()),
        set["task_id"].as_str().map(str::to_owned)
    );
    assert_eq!(timer.agent_id, Some(agent));
    assert!(timer.requested, "the task came from you");
}

#[tokio::test]
async fn each_guardrail_refuses_and_says_its_limit() {
    let hub = hub().await;
    let lead = lead_run(&hub, "m-1").await;
    let follow_up = |arguments: Json| lead.call("x", SET_FOLLOW_UP, arguments);
    refused(
        follow_up(json!({ "instruction": "soon", "in_minutes": 0 })).await,
        "at least 1 minute away",
    );
    // Each refusal is recorded under its call id, so use a new one each time.
    refused(
        lead.call(
            "past",
            SET_FOLLOW_UP,
            json!({ "instruction": "soon", "at": "2025-12-31T23:00:00Z" }),
        )
        .await,
        "at least 1 minute away",
    );
    refused(
        lead.call(
            "both",
            SET_FOLLOW_UP,
            json!({ "instruction": "x", "in_minutes": 5, "at": "2026-01-02T00:00:00Z" }),
        )
        .await,
        "either in_minutes or at",
    );
    refused(
        lead.call(
            "bare",
            SET_FOLLOW_UP,
            json!({ "instruction": " ", "in_minutes": 5 }),
        )
        .await,
        "instruction",
    );
    let schedule =
        |call: &'static str, arguments: Json| lead.call(call, CREATE_SCHEDULE, arguments);
    refused(
        schedule(
            "s1",
            json!({ "instruction": "poll", "rule": "interval", "minutes": 10, "zone": "UTC" }),
        )
        .await,
        "every 15 minutes",
    );
    refused(
        schedule(
            "s2",
            json!({ "instruction": "poll", "rule": "daily", "hour": 9, "minute": 0,
                    "zone": "Mars/Olympus" }),
        )
        .await,
        "not a time zone",
    );
    refused(
        schedule(
            "s3",
            json!({ "instruction": "poll", "rule": "daily", "hour": 25, "minute": 0,
                    "zone": "UTC" }),
        )
        .await,
        "not a time of day",
    );

    // The cap counts every timer that has not ended, yours too.
    let general = hub.general().await;
    for n in 0..MAX_LIVE_TIMERS - 1 {
        hub.db
            .create_timer(&NewTimer {
                project_id: general.id,
                lane_id: general.lead_lane_id,
                agent_id: None,
                task_ref: None,
                category: TimerCategory::FollowUp,
                due_at: hub.clock.now() + Duration::from_secs(3600),
                recurrence: None,
                instruction: format!("timer {n}"),
                created_by: TimerCreator::User,
                created_by_call: None,
                requested: true,
            })
            .await
            .unwrap();
    }
    let last = json!({ "instruction": "the twentieth", "in_minutes": 5 });
    lead.call("ok", SET_FOLLOW_UP, last.clone()).await.unwrap();
    refused(
        lead.call("over", SET_FOLLOW_UP, last).await,
        "the limit is 20",
    );
    refused(
        schedule(
            "s4",
            json!({ "instruction": "poll", "rule": "daily", "hour": 9, "minute": 0,
                    "zone": "UTC" }),
        )
        .await,
        "the limit is 20",
    );
    assert!(
        hub.db.open_decisions().await.unwrap().is_empty(),
        "a refused routine is not asked"
    );
    lead.end().await;
}

#[tokio::test]
async fn an_agents_routine_asks_first_and_is_created_once_when_you_approve() {
    let hub = hub().await;
    let lead = lead_run(&hub, "m-1").await;
    let arguments = json!({
        "instruction": "Post the weekly status.",
        "rule": "weekdays",
        "days": ["mon"],
        "hour": 9,
        "minute": 0,
        "zone": "Europe/Berlin",
    });
    assert_eq!(
        lead.call("s1", CREATE_SCHEDULE, arguments.clone()).await,
        Err(ToolError::WaitingOnYou)
    );
    assert_eq!(lead.end().await, RunOutcome::Deferred);
    assert!(
        hub.db
            .project_timers(hub.general().await.id)
            .await
            .unwrap()
            .is_empty()
    );
    let decision = hub.db.decision(DecisionId(1)).await.unwrap().unwrap();
    assert_eq!(decision.tool, CREATE_SCHEDULE);
    assert_eq!(decision.arguments, arguments);
    assert_eq!(
        decision.question,
        "Create a routine on mon at 09:00 Europe/Berlin?"
    );
    assert!(decision.context.contains("Post the weekly status."));

    hub.api
        .decisions(DecisionRequest::Answer {
            decision: decision.id,
            option: "approve".into(),
            note: None,
        })
        .await
        .unwrap();
    let (lease, after) = begin(&*hub.link).await;
    assert_eq!(after.perform, [decision.id]);
    let performed = hub
        .link
        .begin_perform(&lease, after.run_id, decision.id)
        .await
        .unwrap();
    let Perform::Recorded { outcome } = &performed else {
        panic!("the hub creates a routine itself: {performed:?}");
    };
    assert_eq!(outcome["performed"], json!(true), "{outcome}");
    // 2026-01-01 is a Thursday; the next Monday 09:00 in Berlin is 08:00Z.
    // Timer 1 is General's default dreaming, timer 2 the decision's expiry.
    assert_eq!(
        outcome["summary"],
        json!("Routine 3 is created; it is next due at 2026-01-05T08:00:00Z.")
    );
    assert_eq!(
        hub.link
            .begin_perform(&lease, after.run_id, decision.id)
            .await
            .unwrap(),
        performed,
        "performed once"
    );
    let timers = hub.db.project_timers(hub.general().await.id).await.unwrap();
    assert_eq!(timers.len(), 1, "created at most once");
    let routine = &timers[0];
    assert_eq!(routine.category, TimerCategory::Schedule);
    assert_eq!(routine.created_by, TimerCreator::Agent);
    assert!(
        !routine.requested,
        "an agent's routine is never requested work, even asked for in a run you started"
    );
    assert_eq!(routine.lane_id, hub.general().await.lead_lane_id);
    Running {
        link: &*hub.link,
        lease,
        run: after,
    }
    .end()
    .await;

    // Declined, nothing is created.
    let lead = lead_run(&hub, "m-2").await;
    assert_eq!(
        lead.call("s2", CREATE_SCHEDULE, arguments).await,
        Err(ToolError::WaitingOnYou)
    );
    lead.end().await;
    hub.api
        .decisions(DecisionRequest::Answer {
            decision: DecisionId(2),
            option: "decline".into(),
            note: None,
        })
        .await
        .unwrap();
    let (lease, after) = begin(&*hub.link).await;
    assert!(after.perform.is_empty());
    Running {
        link: &*hub.link,
        lease,
        run: after,
    }
    .end()
    .await;
    assert_eq!(
        hub.db
            .project_timers(hub.general().await.id)
            .await
            .unwrap()
            .len(),
        1
    );

    hub.api
        .timers(TimerRequest::RunOnce {
            timer: routine.id,
            client_request_id: "manual-agent-routine".into(),
        })
        .await
        .unwrap();
    let (lease, run) = begin(&*hub.link).await;
    let event = hub.db.event(run.events[0]).await.unwrap().unwrap();
    assert!(event.requested);
    assert_eq!(event.payload["manual"], true);
    assert!(!hub.db.timer(routine.id).await.unwrap().unwrap().requested);
    Running {
        link: &*hub.link,
        lease,
        run,
    }
    .end()
    .await;
}

#[tokio::test]
async fn agents_list_timers_and_cancel_their_own_but_not_yours() {
    let hub = hub().await;
    let yours = your_routine(&hub, daily(9, 0, "UTC")).await;
    let lead = lead_run(&hub, "m-1").await;
    let set = lead
        .call(
            "f1",
            SET_FOLLOW_UP,
            json!({ "instruction": "again", "in_minutes": 30 }),
        )
        .await
        .unwrap();
    let listed = lead.call("l1", LIST_TIMERS, json!({})).await.unwrap();
    let listed = listed["timers"].as_array().unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[0]["recurrence"], json!("daily at 09:00 UTC"));
    assert_eq!(listed[0]["created_by"], json!("user"));
    assert_eq!(listed[1], set);
    refused(
        lead.call(
            "c1",
            CANCEL_TIMER,
            json!({ "timer_id": yours.id.to_string() }),
        )
        .await,
        "change_routine",
    );
    refused(
        lead.call("c2", CANCEL_TIMER, json!({ "timer_id": "99" }))
            .await,
        "no timer 99",
    );
    let cancelled = lead
        .call("c3", CANCEL_TIMER, json!({ "timer_id": set["timer_id"] }))
        .await
        .unwrap();
    assert_eq!(cancelled["status"], json!("cancelled"));
    let listed = lead.call("l2", LIST_TIMERS, json!({})).await.unwrap();
    assert_eq!(listed["timers"].as_array().unwrap().len(), 1);
    lead.end().await;
}

#[tokio::test]
async fn requested_comes_from_the_creator() {
    let hub = hub().await;
    let general = hub.general().await;
    // Your routine is requested work.
    assert!(your_routine(&hub, daily(9, 0, "UTC")).await.requested);

    // A follow-up from a run nobody asked for is not: such a run cannot
    // start under On request, so it is opened directly on the store.
    let event = hub
        .insert(|event| {
            event.requested = false;
        })
        .await;
    let lease = hub.link.request_work().await.unwrap().expect("granted");
    let lead = hub.db.lead_binding(general.id).await.unwrap().unwrap();
    let run = hub
        .db
        .start_run(
            &lease,
            &StartRun {
                session: SessionChoice::New,
                agent_id: Some(lead.agent_id),
                backend: Some(BackendKind::Claude),
                model: None,
                native_session_id: None,
                events: vec![event],
                started_at: hub.clock.now(),
            },
        )
        .await
        .unwrap();
    hub.link
        .call_tool(
            &lease,
            run.id,
            Some("f1"),
            SET_FOLLOW_UP,
            &json!({ "instruction": "check", "in_minutes": 1 }),
        )
        .await
        .unwrap();
    let timer = hub
        .db
        .project_timers(general.id)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(timer.created_by, TimerCreator::Agent);
    assert!(!timer.requested, "set in a run nobody asked for");
    hub.link.complete(&lease, run.id, None).await.unwrap();
    hub.link.release(&lease).await.unwrap();

    // When it fires, its event is not requested, and the lead, On request,
    // does not act.
    hub.clock.advance(Duration::from_secs(60));
    hub.core.schedule_once().await.unwrap();
    let fired = timer_events(&hub).await;
    assert_eq!(fired.len(), 1);
    assert!(!fired[0].requested);
    let lease = hub.link.request_work().await.unwrap().expect("granted");
    assert_eq!(hub.link.begin_run(&lease).await.unwrap(), Begin::Idle);
    hub.link.release(&lease).await.unwrap();
    let skipped = hub.event(fired[0].id).await;
    assert_eq!(skipped.status, EventStatus::Skipped);
    assert_eq!(skipped.status_reason.as_deref(), Some(SKIP_REASON));
}

#[tokio::test]
async fn downtime_across_several_occurrences_fires_once_then_moves_on() {
    let hub = hub().await;
    // The clock starts at 2026-01-01T00:00:00Z.
    let routine = your_routine(&hub, daily(9, 0, "UTC")).await;
    let nine = Timestamp::from_millis(1_767_258_000_000);
    assert_eq!(routine.due_at, nine);
    assert_eq!(
        your_routine(&hub, daily(10, 0, "UTC")).await.id,
        routine.id,
        "the same request id creates nothing more"
    );

    // The hub is down for three days and an hour.
    hub.clock.advance(Duration::from_secs((3 * 24 + 10) * 3600));
    assert_eq!(hub.core.schedule_once().await.unwrap(), 1);
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0);
    let fired = timer_events(&hub).await;
    assert_eq!(fired.len(), 1, "one event for the missed days");
    assert_eq!(fired[0].payload["occurrence"], json!(nine));
    assert!(fired[0].requested, "your routine is requested work");
    let routine = hub.db.timer(routine.id).await.unwrap().unwrap();
    let day = Duration::from_secs(24 * 3600);
    assert_eq!(
        routine.due_at,
        Timestamp::from_millis(nine.as_millis()) + day * 4
    );
    assert_eq!(routine.fire_count, 1);

    // Paused, it fires nothing; resumed, it is due at its next occurrence.
    let paused = hub
        .api
        .timers(TimerRequest::Pause { timer: routine.id })
        .await
        .unwrap();
    assert!(matches!(paused, TimerReply::Timer { timer } if timer.status == TimerStatus::Paused));
    hub.clock.advance(day * 2);
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0);
    let TimerReply::Timer { timer: resumed } = hub
        .api
        .timers(TimerRequest::Resume { timer: routine.id })
        .await
        .unwrap()
    else {
        panic!("expected a timer");
    };
    assert_eq!(resumed.status, TimerStatus::Active);
    assert_eq!(
        resumed.due_at,
        Timestamp::from_millis(nine.as_millis()) + day * 6
    );
    let TimerReply::Timers { timers } = hub
        .api
        .timers(TimerRequest::List { project: None })
        .await
        .unwrap()
    else {
        panic!("expected timers");
    };
    assert_eq!(timers, std::slice::from_ref(&resumed));
    let TimerReply::Timer { timer: cancelled } = hub
        .api
        .timers(TimerRequest::Cancel { timer: routine.id })
        .await
        .unwrap()
    else {
        panic!("expected a timer");
    };
    assert_eq!(cancelled.status, TimerStatus::Cancelled);
    assert!(
        hub.api
            .timers(TimerRequest::Resume { timer: routine.id })
            .await
            .is_err()
    );
    assert!(
        hub.api
            .timers(TimerRequest::CreateRoutine {
                project: None,
                instruction: "x".into(),
                recurrence: daily(9, 0, "Nowhere/Land"),
                client_request_id: "r-2".into(),
            })
            .await
            .is_err()
    );
}

#[tokio::test]
async fn a_kill_between_the_scheduler_steps_fires_nothing_twice() {
    for &step in scheduler::ALL {
        let plan = CrashPlan::kill_at(step);
        let hub = TestHub::with(HubSettings::default(), Arc::new(plan.clone())).await;
        let routine = your_routine(&hub, daily(9, 0, "UTC")).await;
        hub.clock.advance(Duration::from_secs(10 * 3600));
        assert!(hub.core.schedule_once().await.is_err(), "killed at {step}");
        assert_eq!(plan.killed(), Some(step));

        let restarted = hub.restart(Arc::new(NoHooks)).await;
        restarted.core.schedule_once().await.unwrap();
        restarted.core.schedule_once().await.unwrap();
        assert_eq!(timer_events(&restarted).await.len(), 1, "killed at {step}");
        let routine = restarted.db.timer(routine.id).await.unwrap().unwrap();
        assert_eq!(routine.fire_count, 1, "killed at {step}");
    }
}

async fn skip_request(hub: &TestHub, grace_minutes: u16, recurrence: Recurrence) -> Timer {
    let TimerReply::Timer { timer } = hub
        .api
        .timers(TimerRequest::CreateRoutineSkippingLate {
            project: None,
            instruction: "Only useful at the scheduled time.".into(),
            recurrence,
            client_request_id: "skip-late".into(),
            grace_minutes,
        })
        .await
        .unwrap()
    else {
        panic!("expected a timer");
    };
    timer
}

#[tokio::test]
async fn missed_run_grace_is_validated_and_its_exact_boundary_still_runs() {
    let hub = hub().await;
    for grace_minutes in [0, 1441] {
        let result = hub
            .api
            .timers(TimerRequest::CreateRoutineSkippingLate {
                project: None,
                instruction: "Invalid grace.".into(),
                recurrence: daily(9, 0, "UTC"),
                client_request_id: format!("invalid-{grace_minutes}"),
                grace_minutes,
            })
            .await;
        assert!(matches!(result, Err(ApiError::Invalid(why)) if why.contains("grace")));
    }
    assert!(
        hub.db
            .project_timers(hub.general().await.id)
            .await
            .unwrap()
            .is_empty()
    );
    let routine = skip_request(&hub, 5, daily(9, 0, "UTC")).await;
    assert_eq!(routine.missed_grace_minutes, Some(5));
    assert_eq!(
        skip_request(&hub, 30, daily(10, 0, "UTC")).await,
        routine,
        "request replay keeps the first policy and time"
    );
    hub.clock.set(routine.due_at + Duration::from_secs(5 * 60));

    assert_eq!(hub.core.schedule_once().await.unwrap(), 1);
    assert_eq!(timer_events(&hub).await[0].status, EventStatus::Pending);
    assert_eq!(
        hub.db.timer(routine.id).await.unwrap().unwrap().fire_count,
        1
    );
}

#[tokio::test]
async fn a_missed_routine_does_not_wake_or_replay_and_records_one_skip_after_restart() {
    let crash = CrashPlan::kill_at(scheduler::AFTER_FIRE);
    let hub = TestHub::with(HubSettings::default(), Arc::new(crash.clone())).await;
    // The clock later passes 02:00, when default dreaming fires in a UTC zone.
    hub.dreaming_off(None).await;
    let routine = skip_request(
        &hub,
        5,
        Recurrence {
            rule: Rule::Interval { minutes: 15 },
            zone: "UTC".into(),
        },
    )
    .await;
    // 5 minutes and 1ms past the fourth due time. Old occurrences must not replay.
    hub.clock
        .set(routine.due_at + Duration::from_millis(50 * 60 * 1_000 + 1));
    assert!(hub.core.schedule_once().await.is_err());
    assert_eq!(crash.killed(), Some(scheduler::AFTER_FIRE));

    let hub = hub.restart(Arc::new(NoHooks)).await;
    let saved = hub.db.timer(routine.id).await.unwrap().unwrap();
    assert_eq!(saved.due_at, routine.due_at + Duration::from_secs(60 * 60));
    assert_eq!(saved.fire_count, 0);
    assert_eq!(saved.last_fired_at, None);
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0);
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0);
    assert!(
        hub.db
            .pending_events(saved.lane_id)
            .await
            .unwrap()
            .is_empty()
    );
    let history = hub
        .db
        .routine_history(Some(routine.id), None)
        .await
        .unwrap();
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].due, routine.due_at);
    assert_eq!(history[0].status, "skipped");
    assert_eq!(history[0].started, None);
    assert!(!history[0].manual);
    assert!(
        history[0]
            .result
            .as_deref()
            .unwrap()
            .contains("more than 5 minutes late")
    );

    // Pausing does not record a skip. Running once is still allowed on a paused
    // overdue routine and leaves its schedule unchanged.
    hub.api
        .timers(TimerRequest::Pause { timer: routine.id })
        .await
        .unwrap();
    hub.clock
        .set(saved.due_at + Duration::from_secs(2 * 60 * 60));
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0);
    assert_eq!(
        hub.db
            .routine_history(Some(routine.id), None)
            .await
            .unwrap()
            .len(),
        1
    );
    let TimerReply::Timer { timer: manual } = hub
        .api
        .timers(TimerRequest::RunOnce {
            timer: routine.id,
            client_request_id: "owner-tested".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected the routine")
    };
    assert_eq!(manual.due_at, saved.due_at);
    assert_eq!(manual.status, TimerStatus::Paused);
    assert_eq!(manual.fire_count, 1);
    let history = hub
        .db
        .routine_history(Some(routine.id), None)
        .await
        .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].status, "pending");
    assert!(history[0].manual);
}

#[tokio::test]
async fn paused_routine_records_manual_work_and_resumes_on_its_original_cadence() {
    let hub = hub().await;
    bind_engineer(&hub).await;
    let timer = your_routine(&hub, daily(9, 0, "America/Toronto")).await;
    hub.api
        .timers(TimerRequest::Pause { timer: timer.id })
        .await
        .unwrap();
    let manual = TimerRequest::RunOnce {
        timer: timer.id,
        client_request_id: "preview".into(),
    };
    hub.api.timers(manual.clone()).await.unwrap();
    hub.api.timers(manual).await.unwrap();
    let after = hub.db.timer(timer.id).await.unwrap().unwrap();
    assert_eq!(
        (after.due_at, after.status, after.fire_count),
        (timer.due_at, TimerStatus::Paused, 1)
    );
    let (lease, run) = begin(&*hub.link).await;
    let child = hub
        .link
        .call_tool(
            &lease,
            run.run_id,
            Some("delegate"),
            CREATE_TASK,
            &json!({"title":"Review","goal":"Review the change","agent":"Engineer"}),
        )
        .await
        .unwrap();
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    let OverviewReply::RoutineHistory { rows } = hub
        .api
        .overview(OverviewRequest::RoutineHistory {
            timer: timer.id,
            before: None,
        })
        .await
        .unwrap()
    else {
        panic!("history")
    };
    assert_eq!(rows.len(), 1);
    assert!(rows[0].manual);
    assert!(rows[0].started.is_some());
    assert_eq!(
        rows[0].tasks[0].to_string(),
        child["task_id"].as_str().unwrap()
    );
    hub.api
        .timers(TimerRequest::Resume { timer: timer.id })
        .await
        .unwrap();
    let OverviewReply::Agenda { recent, upcoming } = hub
        .api
        .overview(OverviewRequest::Agenda { tomorrow_in: None })
        .await
        .unwrap()
    else {
        panic!("agenda")
    };
    assert_eq!(recent, rows);
    assert_eq!(upcoming[0].due, timer.due_at);
    assert!(upcoming.len() >= 7);
    let OverviewReply::SpaceUsage { groups } = hub
        .api
        .overview(OverviewRequest::SpaceUsage { days: 7 })
        .await
        .unwrap()
    else {
        panic!("usage")
    };
    assert_eq!(groups.iter().map(|g| g.runs).sum::<u64>(), 1);
    assert_eq!(groups[0].cost_reports, 0);
    // By routine (#909): the routine's one run, as its history lists it.
    let OverviewReply::RoutineUsage { routines } = hub
        .api
        .overview(OverviewRequest::RoutineUsage { days: 7 })
        .await
        .unwrap()
    else {
        panic!("usage by routine")
    };
    let [usage] = routines.as_slice() else {
        panic!("{routines:?}")
    };
    assert_eq!(usage.routines, [timer.id]);
    assert_eq!(usage.runs, rows.len() as u64);
    assert_eq!(usage.run_ids.len(), 1);
    assert_eq!(usage.median_tokens, None, "nothing reported is unknown");
    assert!(matches!(
        hub.api
            .overview(OverviewRequest::RoutineUsage { days: 0 })
            .await,
        Err(ApiError::Invalid(_))
    ));
}

/// What the desktop app previews before saving is what the hub then plans,
/// whatever zone either machine is in: only the routine's own zone counts.
#[tokio::test]
async fn a_routines_preview_matches_what_the_hub_plans_after_saving() {
    let hub = hub().await;
    // Far from any zone a laptop, hub or CI runner here is in.
    let recurrence = daily(6, 30, "Pacific/Auckland");
    let preview = upcoming(&recurrence, hub.clock.now(), 3).unwrap();
    assert_eq!(
        preview[0],
        Timestamp::from_millis(
            "2026-01-01T17:30:00Z"
                .parse::<jiff::Timestamp>()
                .unwrap()
                .as_millisecond()
        )
    );
    let timer = your_routine(&hub, recurrence).await;
    assert_eq!(timer.due_at, preview[0]);
    let OverviewReply::Agenda { upcoming, .. } = hub
        .api
        .overview(OverviewRequest::Agenda { tomorrow_in: None })
        .await
        .unwrap()
    else {
        panic!("agenda")
    };
    let planned: Vec<_> = upcoming
        .iter()
        .filter(|run| run.timer == timer.id)
        .map(|run| run.due)
        .take(3)
        .collect();
    assert_eq!(planned, preview);
}

/// A project Alpha with General's lead bound as its lead too.
async fn alpha(hub: &TestHub) -> threadlane_core::model::Project {
    use threadlane_core::model::NewProject;
    let alpha = hub
        .db
        .create_project(&NewProject {
            name: "Alpha".into(),
            ..NewProject::default()
        })
        .await
        .unwrap();
    let lead = hub
        .db
        .lead_binding(hub.general().await.id)
        .await
        .unwrap()
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: alpha.id,
            agent_id: lead.agent_id,
            mode: Some(Mode::OnRequest),
            is_lead: true,
            max_parallel: 1,
        })
        .await
        .unwrap();
    alpha
}

/// Your routine in a project named `project`, made from the space-level view.
async fn your_routine_in(hub: &TestHub, project: &str) -> Timer {
    match hub
        .api
        .timers(TimerRequest::CreateRoutine {
            project: Some(project.into()),
            instruction: format!("Check {project}."),
            recurrence: daily(9, 0, "UTC"),
            client_request_id: format!("r-{project}"),
        })
        .await
        .unwrap()
    {
        TimerReply::Timer { timer } => timer,
        other => panic!("expected a timer, got {other:?}"),
    }
}

async fn project_runs(
    hub: &TestHub,
    project: Option<&str>,
    timer: Option<threadlane_core::ids::TimerId>,
) -> Vec<threadlane_core::work::RoutineRun> {
    match hub
        .api
        .overview(OverviewRequest::ProjectRuns {
            project: project.map(str::to_owned),
            timer,
            before: None,
        })
        .await
        .unwrap()
    {
        OverviewReply::ProjectRuns { rows } => rows,
        other => panic!("expected project runs, got {other:?}"),
    }
}

#[tokio::test]
async fn the_lead_lists_its_projects_runs_with_their_error_text_and_no_other_projects() {
    use threadlane_core::link::RunFailure;
    let hub = hub().await;
    let alpha = alpha(&hub).await;
    let general_routine = your_routine(&hub, daily(9, 0, "UTC")).await;
    let alpha_routine = your_routine_in(&hub, "Alpha").await;

    // A wake of the lead that fails: no routine, and not a task either.
    hub.send("m-1", "Keep an eye on the build").await;
    let (lease, failed) = begin(&*hub.link).await;
    hub.link
        .fail(
            &lease,
            failed.run_id,
            &RunFailure::Error {
                message: "claude exited with code 1: invalid model".into(),
            },
        )
        .await
        .unwrap();
    hub.link.release(&lease).await.unwrap();
    hub.clock.advance(Duration::from_secs(60));

    // General's routine run once from the app, picked up with the retry.
    hub.api
        .timers(TimerRequest::RunOnce {
            timer: general_routine.id,
            client_request_id: "now".into(),
        })
        .await
        .unwrap();
    let (lease, run) = begin(&*hub.link).await;
    let lead = Running {
        link: &*hub.link,
        lease,
        run,
    };
    // Alpha's routine fires too; it starts no run while this one is going.
    hub.api
        .timers(TimerRequest::RunOnce {
            timer: alpha_routine.id,
            client_request_id: "now".into(),
        })
        .await
        .unwrap();

    let listed = lead.call("r1", LIST_RUNS, json!({})).await.unwrap();
    let runs = listed["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 2, "{listed}");
    assert_eq!(runs[0]["run_id"], json!(lead.run.run_id.to_string()));
    assert_eq!(runs[0]["status"], json!("active"));
    assert_eq!(runs[0]["timer_id"], json!(general_routine.id.to_string()));
    assert_eq!(runs[0]["manual"], json!(true));
    assert_eq!(runs[0]["lane"], json!("lead"));
    assert_eq!(runs[1]["run_id"], json!(failed.run_id.to_string()));
    assert_eq!(runs[1]["status"], json!("failed"));
    assert_eq!(runs[1]["timer_id"], Json::Null);
    assert_eq!(runs[1]["started_at"], json!("2026-01-01T00:00:00Z"));
    assert!(
        runs[1]["error"]
            .as_str()
            .unwrap()
            .contains("claude exited with code 1: invalid model"),
        "{listed}"
    );
    assert_eq!(listed["next_before"], Json::Null);

    // One timer's runs leave out the lead's other failures.
    let one = lead
        .call(
            "r2",
            LIST_RUNS,
            json!({ "timer_id": general_routine.id.to_string() }),
        )
        .await
        .unwrap();
    assert_eq!(one["runs"].as_array().unwrap().len(), 1);
    // Paging: the first row's cursor gives the one after it.
    let page = lead
        .call("r3", LIST_RUNS, json!({ "limit": 1 }))
        .await
        .unwrap();
    assert_eq!(page["runs"].as_array().unwrap().len(), 1);
    let rest = lead
        .call(
            "r4",
            LIST_RUNS,
            json!({ "before": page["next_before"].clone() }),
        )
        .await
        .unwrap();
    assert_eq!(rest["runs"], json!([runs[1].clone()]));

    // Another project's routine is not this lead's to read or change.
    for (id, tool, arguments) in [
        (
            "x1",
            LIST_RUNS,
            json!({ "timer_id": alpha_routine.id.to_string() }),
        ),
        (
            "x2",
            CHANGE_ROUTINE,
            json!({ "timer_id": alpha_routine.id.to_string(), "action": "pause" }),
        ),
        (
            "x3",
            CHANGE_ROUTINE,
            json!({ "timer_id": alpha_routine.id.to_string(), "action": "edit",
                    "instruction": "Do something else." }),
        ),
    ] {
        refused(
            lead.call(id, tool, arguments).await,
            &format!("no timer {} here", alpha_routine.id),
        );
    }
    assert_eq!(
        hub.db
            .timer(alpha_routine.id)
            .await
            .unwrap()
            .unwrap()
            .status,
        TimerStatus::Active
    );
    assert!(
        hub.db
            .lane_decisions(alpha.lead_lane_id)
            .await
            .unwrap()
            .is_empty()
            && hub
                .db
                .lane_decisions(hub.general().await.lead_lane_id)
                .await
                .unwrap()
                .is_empty(),
        "nobody is asked about another project's routine"
    );

    // The app's project view reads the same history, scoped the same way.
    let general = project_runs(&hub, None, None).await;
    assert_eq!(general.len(), 2);
    assert_eq!(general[1].run, Some(failed.run_id));
    assert_eq!(
        general[1].error.as_deref(),
        Some("claude exited with code 1: invalid model")
    );
    let alpha_runs = project_runs(&hub, Some("Alpha"), None).await;
    assert_eq!(alpha_runs.len(), 1, "{alpha_runs:?}");
    assert_eq!(alpha_runs[0].run, None);
    assert_eq!(alpha_runs[0].timer, Some(alpha_routine.id));
    assert_eq!(alpha_runs[0].status, "pending");
    assert!(
        project_runs(&hub, Some("Alpha"), Some(general_routine.id))
            .await
            .is_empty()
    );
    lead.end().await;
}

#[tokio::test]
async fn the_lead_pauses_its_own_timers_at_once_and_changes_yours_only_when_you_approve() {
    let hub = hub().await;
    let yours = your_routine(&hub, daily(9, 0, "UTC")).await;
    let lead = lead_run(&hub, "m-1").await;
    let set = lead
        .call(
            "f1",
            SET_FOLLOW_UP,
            json!({ "instruction": "again", "in_minutes": 30 }),
        )
        .await
        .unwrap();
    let paused = lead
        .call(
            "p1",
            CHANGE_ROUTINE,
            json!({ "timer_id": set["timer_id"], "action": "pause" }),
        )
        .await
        .unwrap();
    assert_eq!(paused["status"], json!("paused"));
    refused(
        lead.call(
            "e2",
            CHANGE_ROUTINE,
            json!({ "timer_id": set["timer_id"], "action": "edit", "rule": "daily",
                    "hour": 9, "minute": 0, "zone": "UTC" }),
        )
        .await,
        "not a routine",
    );
    // Your routine: the guardrails refuse before anyone is asked.
    refused(
        lead.call(
            "e3",
            CHANGE_ROUTINE,
            json!({ "timer_id": yours.id.to_string(), "action": "edit", "rule": "interval",
                    "minutes": 5, "zone": "UTC" }),
        )
        .await,
        "minimum interval",
    );
    refused(
        lead.call(
            "c1",
            CANCEL_TIMER,
            json!({ "timer_id": yours.id.to_string() }),
        )
        .await,
        CHANGE_ROUTINE,
    );
    assert_eq!(
        lead.call(
            "e4",
            CHANGE_ROUTINE,
            json!({ "timer_id": yours.id.to_string(), "action": "edit",
                    "instruction": "Summarize the open issues.", "rule": "daily",
                    "hour": 10, "minute": 30, "zone": "UTC" }),
        )
        .await,
        Err(ToolError::WaitingOnYou)
    );
    assert_eq!(lead.end().await, RunOutcome::Deferred);
    let unchanged = hub.db.timer(yours.id).await.unwrap().unwrap();
    assert_eq!(unchanged, yours, "nothing changes before you answer");
    let decision = hub
        .db
        .lane_decisions(hub.general().await.lead_lane_id)
        .await
        .unwrap()
        .into_iter()
        .find(|decision| decision.tool == CHANGE_ROUTINE)
        .unwrap();
    assert_eq!(decision.question, format!("Change routine {}?", yours.id));
    assert!(!decision.offers_standing_rule);
    assert!(
        decision
            .context
            .contains("Summarize the open pull requests.")
            && decision.context.contains("Summarize the open issues.")
            && decision.context.contains("daily at 10:30 UTC"),
        "{}",
        decision.context
    );

    hub.api
        .decisions(DecisionRequest::Answer {
            decision: decision.id,
            option: "approve".into(),
            note: None,
        })
        .await
        .unwrap();
    let (lease, after) = begin(&*hub.link).await;
    assert_eq!(after.perform, [decision.id]);
    let performed = hub
        .link
        .begin_perform(&lease, after.run_id, decision.id)
        .await
        .unwrap();
    let Perform::Recorded { outcome } = &performed else {
        panic!("the hub changes a routine itself: {performed:?}");
    };
    assert_eq!(outcome["performed"], json!(true), "{outcome}");
    assert_eq!(
        outcome["summary"],
        json!(format!(
            "Routine {} is now active; it is next due at 2026-01-01T10:30:00Z.",
            yours.id
        ))
    );
    let changed = hub.db.timer(yours.id).await.unwrap().unwrap();
    assert_eq!(changed.instruction, "Summarize the open issues.");
    assert_eq!(changed.recurrence, Some(daily(10, 30, "UTC")));
    assert_eq!(changed.created_by, TimerCreator::User, "still yours");
    assert!(changed.requested);
    Running {
        link: &*hub.link,
        lease,
        run: after,
    }
    .end()
    .await;
}

/// Approves `decision`, kills the hub just after the next run performs it,
/// and has the run after the restart perform it again, as a recovery does.
/// Returns the restarted hub and the outcome it records.
async fn approve_and_recover(
    hub: TestHub,
    plan: &CrashPlan,
    decision: DecisionId,
) -> (TestHub, Json) {
    hub.api
        .decisions(DecisionRequest::Answer {
            decision,
            option: "approve".into(),
            note: None,
        })
        .await
        .unwrap();
    let (lease, after) = begin(&*hub.link).await;
    assert_eq!(after.perform, [decision]);
    let killed = hub.link.begin_perform(&lease, after.run_id, decision).await;
    assert!(Stop::from(killed.unwrap_err()).is_killed());
    assert_eq!(plan.killed(), Some(perform::AFTER_EFFECT));
    hub.clock.advance(PAST_LEASE);
    let hub = hub.restart(Arc::new(NoHooks)).await;
    hub.core.sweep_once().await.unwrap();
    hub.hello().await;
    let (lease, after) = begin(&*hub.link).await;
    assert_eq!(after.perform, [decision], "still to be acted on");
    let Perform::Recorded { outcome } = hub
        .link
        .begin_perform(&lease, after.run_id, decision)
        .await
        .unwrap()
    else {
        panic!("the hub changes a timer itself");
    };
    Running {
        link: &*hub.link,
        lease,
        run: after,
    }
    .end()
    .await;
    (hub, outcome)
}

#[tokio::test]
async fn editing_an_agents_routine_asks_as_creating_one_does_and_a_recovery_changes_nothing_more() {
    let plan = CrashPlan::kill_at(perform::AFTER_EFFECT);
    let hub = TestHub::with(HubSettings::default(), Arc::new(plan.clone())).await;
    hub.hello().await;
    let general = hub.general().await;
    let agents = hub
        .db
        .create_timer(&NewTimer {
            project_id: general.id,
            lane_id: general.lead_lane_id,
            agent_id: None,
            task_ref: None,
            category: TimerCategory::Schedule,
            due_at: hub.clock.now() + Duration::from_secs(3600),
            recurrence: Some(daily(9, 0, "UTC")),
            instruction: "Check the build.".into(),
            created_by: TimerCreator::Agent,
            created_by_call: Some("set-1".into()),
            requested: false,
        })
        .await
        .unwrap();
    let lead = lead_run(&hub, "m-1").await;
    // A pause lowers activity: it runs at once.
    let paused = lead
        .call(
            "p1",
            CHANGE_ROUTINE,
            json!({ "timer_id": agents.id.to_string(), "action": "pause" }),
        )
        .await
        .unwrap();
    assert_eq!(paused["status"], json!("paused"));
    // An edit sets what it does and how often: it asks below Autonomous.
    assert_eq!(
        lead.call(
            "e1",
            CHANGE_ROUTINE,
            json!({ "timer_id": agents.id.to_string(), "action": "edit",
                    "instruction": "Run every check.", "rule": "interval",
                    "minutes": 15, "zone": "UTC" }),
        )
        .await,
        Err(ToolError::WaitingOnYou)
    );
    assert_eq!(lead.end().await, RunOutcome::Deferred);
    let before = hub.db.timer(agents.id).await.unwrap().unwrap();
    assert_eq!(
        before.instruction, "Check the build.",
        "nothing before you answer"
    );
    let decision = hub
        .db
        .lane_decisions(general.lead_lane_id)
        .await
        .unwrap()
        .into_iter()
        .find(|decision| decision.tool == CHANGE_ROUTINE)
        .unwrap();
    assert!(
        decision.context.contains("a routine an agent set")
            && decision.context.contains("Run every check."),
        "{}",
        decision.context
    );
    let changed_at = hub.clock.now();
    let (hub, outcome) = approve_and_recover(hub, &plan, decision.id).await;
    assert_eq!(outcome["performed"], json!(true), "{outcome}");
    let changed = hub.db.timer(agents.id).await.unwrap().unwrap();
    assert_eq!(changed.instruction, "Run every check.");
    assert_eq!(
        changed
            .recurrence
            .as_ref()
            .map(ToString::to_string)
            .as_deref(),
        outcome["result"]["recurrence"].as_str()
    );
    assert!(
        changed.due_at <= changed_at + Duration::from_secs(15 * 60),
        "the next occurrence counts from the change, not from the recovery"
    );
    assert_eq!(
        outcome["result"]["due_at"],
        json!(threadlane_hub::format_time(changed.due_at))
    );
}

#[tokio::test]
async fn a_recovered_approved_cancel_reports_the_cancel_not_a_failure() {
    let plan = CrashPlan::kill_at(perform::AFTER_EFFECT);
    let hub = TestHub::with(HubSettings::default(), Arc::new(plan.clone())).await;
    hub.hello().await;
    let yours = your_routine(&hub, daily(9, 0, "UTC")).await;
    let lead = lead_run(&hub, "m-1").await;
    assert_eq!(
        lead.call(
            "c1",
            CHANGE_ROUTINE,
            json!({ "timer_id": yours.id.to_string(), "action": "cancel" }),
        )
        .await,
        Err(ToolError::WaitingOnYou)
    );
    lead.end().await;
    let decision = hub
        .db
        .lane_decisions(hub.general().await.lead_lane_id)
        .await
        .unwrap()
        .into_iter()
        .find(|decision| decision.tool == CHANGE_ROUTINE)
        .unwrap();
    let (hub, outcome) = approve_and_recover(hub, &plan, decision.id).await;
    assert_eq!(outcome["performed"], json!(true), "{outcome}");
    assert_eq!(outcome["result"]["status"], json!("cancelled"), "{outcome}");
    assert_eq!(
        hub.db.timer(yours.id).await.unwrap().unwrap().status,
        TimerStatus::Cancelled
    );
}

#[tokio::test]
async fn a_change_to_your_routine_asks_you_even_in_autonomous() {
    let hub = hub().await;
    let mut space = hub.db.space().await.unwrap();
    space.mode_ceiling = Mode::Autonomous;
    hub.db.update_space(&space).await.unwrap();
    let general = hub.general().await;
    let binding = hub.db.lead_binding(general.id).await.unwrap().unwrap();
    hub.db
        .set_binding_mode(binding.id, Some(Mode::Autonomous))
        .await
        .unwrap();
    let yours = your_routine(&hub, daily(9, 0, "UTC")).await;
    let lead = lead_run(&hub, "m-1").await;
    assert_eq!(
        lead.call(
            "c1",
            CHANGE_ROUTINE,
            json!({ "timer_id": yours.id.to_string(), "action": "cancel" }),
        )
        .await,
        Err(ToolError::WaitingOnYou)
    );
    lead.end().await;
    assert_eq!(
        hub.db.timer(yours.id).await.unwrap().unwrap().status,
        TimerStatus::Active
    );
}

#[tokio::test]
async fn you_edit_a_routine_from_the_app() {
    let hub = hub().await;
    let yours = your_routine(&hub, daily(9, 0, "UTC")).await;
    let TimerReply::Timer { timer } = hub
        .api
        .timers(TimerRequest::Edit {
            timer: yours.id,
            instruction: Some(" Triage new issues. ".into()),
            recurrence: Some(daily(7, 15, "UTC")),
        })
        .await
        .unwrap()
    else {
        panic!("timer")
    };
    assert_eq!(timer.instruction, "Triage new issues.");
    assert_eq!(timer.recurrence, Some(daily(7, 15, "UTC")));
    assert_eq!(timer.due_at, Timestamp::from_millis(1_767_251_700_000));
    assert!(matches!(
        hub.api
            .timers(TimerRequest::Edit {
                timer: yours.id,
                instruction: None,
                recurrence: None,
            })
            .await,
        Err(ApiError::Invalid(_))
    ));
    hub.api
        .timers(TimerRequest::Cancel { timer: yours.id })
        .await
        .unwrap();
    assert!(matches!(
        hub.api
            .timers(TimerRequest::Edit {
                timer: yours.id,
                instruction: Some("x".into()),
                recurrence: None,
            })
            .await,
        Err(ApiError::Invalid(_))
    ));
}

/// A pull request's state as the fake GitHub answers it (#910).
fn pull(head: &str, checks: &[(&str, Option<&str>)]) -> threadlane_core::github::PullRequestState {
    threadlane_core::github::PullRequestState {
        head_repository: "acme/api".into(),
        head_ref: "feature".into(),
        base_ref: "main".into(),
        head_sha: head.into(),
        draft: false,
        mergeable_state: "unknown".into(),
        checks: checks
            .iter()
            .map(|(name, conclusion)| threadlane_core::github::CheckRun {
                name: (*name).into(),
                conclusion: conclusion.map(str::to_owned),
            })
            .collect(),
        url: "https://github.com/acme/api/pull/7".into(),
        state: "open".into(),
        merged: false,
    }
}

#[derive(Debug, Default)]
struct PausedWatchGithub {
    fake: threadlane_testkit::fakes::FakeGithub,
    pause_next_read: std::sync::atomic::AtomicBool,
    entered: tokio::sync::Notify,
    resume: tokio::sync::Notify,
}

#[async_trait::async_trait]
impl GithubSource for PausedWatchGithub {
    async fn notifications(
        &self,
        cursor: Option<&str>,
    ) -> Result<threadlane_core::github::Feed, threadlane_core::github::GithubError> {
        self.fake.notifications(cursor).await
    }

    async fn pull_request(
        &self,
        target: &threadlane_core::github::PullTarget,
        since: Option<&str>,
    ) -> Result<Vec<threadlane_core::github::GithubItem>, threadlane_core::github::GithubError>
    {
        self.fake.pull_request(target, since).await
    }

    async fn pull_request_state(
        &self,
        repository: &str,
        number: u64,
    ) -> Result<threadlane_core::github::PullRequestState, threadlane_core::github::GithubError>
    {
        self.fake.pull_request_state(repository, number).await
    }

    async fn read(&self, path: &str) -> Result<Option<Json>, threadlane_core::github::GithubError> {
        if self
            .pause_next_read
            .swap(false, std::sync::atomic::Ordering::Relaxed)
        {
            self.entered.notify_one();
            self.resume.notified().await;
        }
        self.fake.read(path).await
    }
}

#[tokio::test]
async fn a_delayed_pull_request_read_cannot_skip_or_label_a_retargeted_occurrence() {
    for remove_watch in [false, true] {
        let github = Arc::new(PausedWatchGithub::default());
        let plain = TestHub::start().await;
        let core = plain.core.clone().with_github(github.clone());
        let hub = TestHub::around(core, plain.clock.clone()).await;
        hub.hello().await;
        hub.dreaming_off(None).await;
        let routine = your_routine(
            &hub,
            Recurrence {
                rule: Rule::Interval { minutes: 15 },
                zone: "UTC".into(),
            },
        )
        .await;
        let old_watch = "acme/api#7".parse().unwrap();
        let new_watch = (!remove_watch).then(|| "other/api#8".parse().unwrap());
        hub.db
            .set_routine_pr_watch(routine.id, Some(&old_watch))
            .await
            .unwrap();
        for (repo, number) in [("acme/api", 7), ("other/api", 8)] {
            github
                .fake
                .set_pull_request(repo, number, Ok(pull("same-head", &[])));
            github.fake.set_read(
                &format!("repos/{repo}/pulls/{number}/reviews?per_page=100"),
                json!([]),
            );
        }
        hub.clock.set(routine.due_at);
        assert_eq!(hub.core.schedule_once().await.unwrap(), 1);
        let (lease, run) = begin(&*hub.link).await;
        hub.link.complete(&lease, run.run_id, None).await.unwrap();
        hub.link.release(&lease).await.unwrap();

        if remove_watch {
            // Exercise the fire path as well as the unchanged-skip path.
            github
                .fake
                .set_pull_request("acme/api", 7, Ok(pull("new-head", &[])));
        }
        let interval = Duration::from_secs(15 * 60);
        let due = routine.due_at + interval;
        hub.clock.set(due);
        github
            .pause_next_read
            .store(true, std::sync::atomic::Ordering::Relaxed);
        let core = hub.core.clone();
        let delayed = tokio::spawn(async move { core.schedule_once().await });
        tokio::time::timeout(Duration::from_secs(5), github.entered.notified())
            .await
            .expect("scheduler reached the paused GitHub read");
        hub.db
            .set_routine_pr_watch(routine.id, new_watch.as_ref())
            .await
            .unwrap();
        github.resume.notify_one();
        assert_eq!(delayed.await.unwrap().unwrap(), 0);
        assert_eq!(hub.db.timer(routine.id).await.unwrap().unwrap().due_at, due);
        assert_eq!(timer_events(&hub).await.len(), 1);

        assert_eq!(hub.core.schedule_once().await.unwrap(), 1);
        let pending = hub.db.pending_events(routine.lane_id).await.unwrap();
        assert_eq!(pending.len(), 1);
        if remove_watch {
            assert!(pending[0].payload.get("pr_watch").is_none());
        } else {
            assert_eq!(pending[0].payload["pr_watch"]["repository"], "other/api");
            assert_eq!(pending[0].payload["pr_watch"]["number"], 8);
            let (lease, run) = begin(&*hub.link).await;
            hub.link.complete(&lease, run.run_id, None).await.unwrap();
            hub.link.release(&lease).await.unwrap();
            hub.clock.set(due + interval);
            assert_eq!(hub.core.schedule_once().await.unwrap(), 0);
            let receipt = timer_events(&hub).await.pop().unwrap();
            assert_eq!(receipt.status, EventStatus::Skipped);
            assert_eq!(receipt.payload["pr_watch"]["repository"], "other/api");
        }
    }
}

#[tokio::test]
async fn a_watched_pull_request_that_did_not_change_since_a_handled_run_wakes_nothing() {
    let github = threadlane_testkit::fakes::FakeGithub::default();
    let plain = TestHub::start().await;
    let core = plain.core.clone().with_github(Arc::new(github.clone()));
    let hub = TestHub::around(core, plain.clock.clone()).await;
    hub.hello().await;
    hub.dreaming_off(None).await;
    let routine = your_routine(
        &hub,
        Recurrence {
            rule: Rule::Interval { minutes: 15 },
            zone: "UTC".into(),
        },
    )
    .await;
    let watch: threadlane_core::model::PrWatch = "acme/api#7".parse().unwrap();
    let TimerReply::Timer { timer: watched } = hub
        .api
        .timers(TimerRequest::WatchPullRequest {
            timer: routine.id,
            pull_request: Some(watch.clone()),
        })
        .await
        .unwrap()
    else {
        panic!("expected a timer");
    };
    assert_eq!(watched.watch_pr, Some(Box::new(watch)));
    let reviews = "repos/acme/api/pulls/7/reviews?per_page=100";
    github.set_read(reviews, json!([]));
    github.set_pull_request("acme/api", 7, Ok(pull("abc", &[("test", Some("success"))])));
    let lane = routine.lane_id;
    let mut due = routine.due_at;
    let mut occur = async |hub: &TestHub| {
        hub.clock.set(due);
        due = due + Duration::from_secs(15 * 60);
        hub.core.schedule_once().await.unwrap()
    };
    let handle = async |hub: &TestHub| {
        let (lease, run) = begin(&*hub.link).await;
        assert_eq!(run.lane_kind, LaneKind::Lead);
        hub.link.complete(&lease, run.run_id, None).await.unwrap();
        hub.link.release(&lease).await.unwrap();
    };

    // The first check wakes the lead, and records what it read.
    assert_eq!(occur(&hub).await, 1, "a first check wakes");
    let first = hub.db.pending_events(lane).await.unwrap();
    assert_eq!(first.len(), 1);
    assert!(first[0].payload["pr_watch"]["snapshot"].is_string());
    // Not handled yet: the same pull request wakes again.
    assert_eq!(occur(&hub).await, 1, "an unhandled check is not unchanged");
    handle(&hub).await;
    // Handled and unchanged: logged, no run, nothing pending.
    assert_eq!(
        occur(&hub).await,
        0,
        "an unchanged pull request wakes nothing"
    );
    assert!(hub.db.pending_events(lane).await.unwrap().is_empty());
    let skipped = timer_events(&hub).await.pop().unwrap();
    assert_eq!(skipped.status, EventStatus::Skipped);
    assert_eq!(
        skipped.status_reason.as_deref(),
        Some(threadlane_store::PR_UNCHANGED)
    );
    // A restart marks nothing new as handled and keeps the handled snapshot.
    let restarted = hub.restart(Arc::new(NoHooks)).await;
    let core = restarted.core.clone().with_github(Arc::new(github.clone()));
    let hub = TestHub::around(core, restarted.clock.clone()).await;
    assert_eq!(occur(&hub).await, 0, "still unchanged after a restart");

    // The same head with a new check result wakes once.
    github.set_pull_request(
        "acme/api",
        7,
        Ok(pull(
            "abc",
            &[("test", Some("success")), ("lint", Some("failure"))],
        )),
    );
    assert_eq!(occur(&hub).await, 1, "a same-head check result wakes");
    handle(&hub).await;
    assert_eq!(occur(&hub).await, 0);

    // A review wakes once.
    github.set_read(reviews, json!([{"id": 1, "state": "CHANGES_REQUESTED"}]));
    assert_eq!(occur(&hub).await, 1, "a review wakes");
    handle(&hub).await;
    assert_eq!(occur(&hub).await, 0);

    // GitHub out of reach is no "no change": it wakes, saying so.
    github.set_pull_request(
        "acme/api",
        7,
        Err("HTTP 403: Resource not accessible".into()),
    );
    assert_eq!(occur(&hub).await, 1, "a failed read wakes");
    let pending = hub.db.pending_events(lane).await.unwrap();
    assert!(
        pending[0].payload["pr_watch"]["error"]
            .as_str()
            .unwrap()
            .contains("403"),
        "{:?}",
        pending[0].payload
    );
    handle(&hub).await;
    // Readable again but last handled with no snapshot: wakes once more.
    github.set_pull_request(
        "acme/api",
        7,
        Ok(pull(
            "abc",
            &[("test", Some("success")), ("lint", Some("failure"))],
        )),
    );
    assert_eq!(
        occur(&hub).await,
        1,
        "after a failed read the next check wakes"
    );

    // An ordinary routine again: it wakes every time.
    hub.api
        .timers(TimerRequest::WatchPullRequest {
            timer: routine.id,
            pull_request: None,
        })
        .await
        .unwrap();
    handle(&hub).await;
    assert_eq!(occur(&hub).await, 1, "an ordinary routine always wakes");
}

#[tokio::test]
async fn only_your_recurring_routines_can_watch_a_pull_request() {
    let hub = hub().await;
    let watch: threadlane_core::model::PrWatch = "acme/api#7".parse().unwrap();
    let lead = lead_run(&hub, "m-1").await;
    lead.call(
        "c1",
        SET_FOLLOW_UP,
        json!({ "instruction": "Check the build.", "in_minutes": 30 }),
    )
    .await
    .unwrap();
    lead.end().await;
    let id = hub.db.project_timers(hub.general().await.id).await.unwrap()[0].id;
    let refused = hub
        .api
        .timers(TimerRequest::WatchPullRequest {
            timer: id,
            pull_request: Some(watch),
        })
        .await;
    assert!(
        matches!(&refused, Err(ApiError::Invalid(why)) if why.contains("routine of yours")),
        "{refused:?}"
    );
    assert!("acme#7".parse::<threadlane_core::model::PrWatch>().is_err());
    assert!(
        "acme/api#0"
            .parse::<threadlane_core::model::PrWatch>()
            .is_err()
    );
    assert!(
        "acme/api"
            .parse::<threadlane_core::model::PrWatch>()
            .is_err()
    );
}

/// A routine of the lead whose inputs did not change since its last handled
/// run wakes nothing (T-0853): changes, events the lead must see, a failed
/// read and a long quiet all wake it.
#[tokio::test]
async fn a_routine_whose_inputs_did_not_change_since_a_handled_run_wakes_nothing() {
    let github = threadlane_testkit::fakes::FakeGithub::default();
    let plain = TestHub::start().await;
    let core = plain.core.clone().with_github(Arc::new(github.clone()));
    let hub = TestHub::around(core, plain.clock.clone()).await;
    hub.hello().await;
    hub.dreaming_off(None).await;
    let general = hub.general().await;
    hub.db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: general.id,
            name: "api".into(),
            remote_url: "https://github.com/acme/api.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let pulls = "repos/acme/api/pulls?state=open&per_page=100";
    let checks = "repos/acme/api/commits/abc/check-runs?per_page=100";
    let issues = "repos/acme/api/issues?state=open&per_page=100";
    github.set_read(
        pulls,
        json!([{"number": 7, "head": {"sha": "abc"}, "draft": false, "updated_at": "t1"}]),
    );
    let check = |conclusion: &str| json!({"check_runs": [{"name": "test", "status": "completed", "conclusion": conclusion}]});
    github.set_read(checks, check("success"));
    github.set_read(issues, json!([{"number": 3, "updated_at": "t1"}]));
    let routine = your_routine(
        &hub,
        Recurrence {
            rule: Rule::Interval { minutes: 15 },
            zone: "UTC".into(),
        },
    )
    .await;
    let lane = routine.lane_id;
    let occur = async |hub: &TestHub| {
        let due = hub.db.timer(routine.id).await.unwrap().unwrap().due_at;
        hub.clock.set(due);
        hub.core.schedule_once().await.unwrap()
    };
    let handle = async |hub: &TestHub| {
        let (lease, run) = begin(&*hub.link).await;
        assert_eq!(run.lane_kind, LaneKind::Lead);
        hub.link.complete(&lease, run.run_id, None).await.unwrap();
        hub.link.release(&lease).await.unwrap();
    };

    assert_eq!(occur(&hub).await, 1, "a first occurrence wakes");
    let first = hub.db.pending_events(lane).await.unwrap();
    assert!(first[0].payload["inputs"]["fingerprint"].is_string());
    assert_eq!(
        occur(&hub).await,
        1,
        "an unhandled occurrence is not unchanged"
    );
    handle(&hub).await;
    assert_eq!(occur(&hub).await, 0, "unchanged inputs wake nothing");
    assert!(hub.db.pending_events(lane).await.unwrap().is_empty());
    let skipped = timer_events(&hub).await.pop().unwrap();
    assert_eq!(skipped.status, EventStatus::Skipped);
    assert_eq!(
        skipped.status_reason.as_deref(),
        Some(threadlane_store::INPUTS_UNCHANGED)
    );
    assert!(skipped.payload["inputs"]["fingerprint"].is_string());
    // The skip is in the routine's run history.
    let history = project_runs(&hub, None, Some(routine.id)).await;
    assert!(!history.is_empty());

    // A same-head check result, a new issue comment, and a pushed head each wake once.
    for change in 0..3 {
        match change {
            0 => github.set_read(checks, check("failure")),
            1 => github.set_read(issues, json!([{"number": 3, "updated_at": "t2"}])),
            _ => {
                github.set_read(
                    pulls,
                    json!([{"number": 7, "head": {"sha": "def"}, "draft": false, "updated_at": "t2"}]),
                );
                github.set_read(
                    "repos/acme/api/commits/def/check-runs?per_page=100",
                    check("success"),
                );
            }
        }
        assert_eq!(occur(&hub).await, 1, "change {change} wakes");
        handle(&hub).await;
        assert_eq!(occur(&hub).await, 0, "then quiet after change {change}");
    }

    // Never skipped: a user message, an answered decision, a task's result
    // and GitHub activity on a pull request's branch reach the lead, and the
    // routine's next occurrence wakes with them.
    for (index, kind) in [
        EventKind::UserMessage,
        EventKind::DecisionAnswer,
        EventKind::TaskResult,
        EventKind::OutsideEvent,
    ]
    .into_iter()
    .enumerate()
    {
        let id = if kind == EventKind::UserMessage {
            hub.send("m-1", "Anything new?").await;
            hub.db.pending_events(lane).await.unwrap()[0].id
        } else {
            hub.insert(|event| {
                event.kind = kind;
                event.source_event_id = format!("never-skip-{index}");
            })
            .await
        };
        assert_eq!(occur(&hub).await, 1, "the occurrence after a {kind} wakes");
        let pending = hub.db.pending_events(lane).await.unwrap();
        assert!(pending.iter().any(|event| event.id == id));
        handle(&hub).await;
        assert_eq!(hub.committed_runs_with(id).await, 1);
        assert_eq!(occur(&hub).await, 0, "then quiet after a {kind}");
    }

    // GitHub out of reach fails open, saying why; the next readable
    // occurrence wakes too, since the last handled run had no fingerprint.
    github.set_read(pulls, json!({"message": "Bad credentials"}));
    assert_eq!(occur(&hub).await, 1, "a failed read wakes");
    let pending = hub.db.pending_events(lane).await.unwrap();
    assert!(
        pending[0].payload["inputs"]["error"].is_string(),
        "{:?}",
        pending[0].payload
    );
    handle(&hub).await;
    github.set_read(
        pulls,
        json!([{"number": 7, "head": {"sha": "def"}, "draft": false, "updated_at": "t2"}]),
    );
    assert_eq!(occur(&hub).await, 1, "after a failed read the next wakes");
    handle(&hub).await;
    assert_eq!(occur(&hub).await, 0);

    // However quiet, the lead runs at least every twelve hours: with
    // quarter-hourly occurrences, the 48th after the handled run wakes.
    let mut quiet = 1;
    while occur(&hub).await == 0 {
        quiet += 1;
        assert!(quiet <= 48, "a long quiet must wake");
    }
    assert_eq!(
        quiet, 47,
        "47 skips, then the occurrence twelve hours on wakes"
    );
    handle(&hub).await;
    assert_eq!(occur(&hub).await, 0, "and quiet again after that run");
}
