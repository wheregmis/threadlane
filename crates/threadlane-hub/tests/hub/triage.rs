//! The cheap triage model for lead wakes: off by default; a covered wake is
//! shown to it first and either stays silent, recorded with its reason, or
//! escalates to the lead; some wakes always escalate; and any failure or
//! unclear answer escalates.

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;
use threadlane_core::backend::{BackendError, Probe, encode_backends};
use threadlane_core::client::{
    OrgReply, OrgRequest, OverviewReply, OverviewRequest, TimerReply, TimerRequest,
};
use threadlane_core::link::Begin;
use threadlane_core::model::{
    BackendKind, EventKind, EventStatus, LaneKind, MachineReport, Mode, NewEvent, NewRepository,
    NewTask, Recurrence, Rule, TaskOrigin, TaskStatus, Timer, Trust,
};
use threadlane_core::runtime::NoHooks;
use threadlane_core::store::{InboxStore, OrgStore, TaskStore, TimerStore};
use threadlane_core::time::Clock;
use threadlane_core::triage::{FOLLOW_UP, GITHUB, ROUTINE, Triage, TriageLevel, TriageSetting};
use threadlane_hub::{HubSettings, TRIAGE_SILENT_PREFIX};
use threadlane_testkit::ScriptedBackend;

use crate::common::TestHub;

/// A hub with `settings` whose one-shot questions go to the returned backend.
async fn hub_with(settings: HubSettings) -> (TestHub, ScriptedBackend) {
    let plain = TestHub::with(settings, Arc::new(NoHooks)).await;
    let backend = ScriptedBackend::new(BackendKind::Claude, Arc::new(plain.clock.clone()));
    let core = plain.core.with_backends(vec![Arc::new(backend.clone())]);
    let hub = TestHub::around(core, plain.clock).await;
    hub.hello().await;
    hub.dreaming_off(None).await;
    (hub, backend)
}

async fn hub() -> (TestHub, ScriptedBackend) {
    hub_with(HubSettings::default()).await
}

/// A hub with a Claude and a Codex backend, of which the hub machine
/// reports `usable` as able to run.
async fn two_backends(usable: &[BackendKind]) -> (TestHub, ScriptedBackend, ScriptedBackend) {
    let plain = TestHub::with(HubSettings::default(), Arc::new(NoHooks)).await;
    let claude = ScriptedBackend::new(BackendKind::Claude, Arc::new(plain.clock.clone()));
    let codex = ScriptedBackend::new(BackendKind::Codex, Arc::new(plain.clock.clone()));
    let core = plain
        .core
        .with_backends(vec![Arc::new(claude.clone()), Arc::new(codex.clone())]);
    let hub = TestHub::around(core, plain.clock).await;
    let probe = Probe {
        installed: true,
        version: Some("1.0.0".into()),
        logged_in: true,
        account_label: None,
        usage: Vec::new(),
    };
    let probes: Vec<_> = usable.iter().map(|kind| (*kind, probe.clone())).collect();
    hub.link
        .hello(&MachineReport {
            capabilities: json!({}),
            backends: encode_backends(&probes),
            gh_login: true,
            load: 0,
        })
        .await
        .unwrap();
    hub.dreaming_off(None).await;
    (hub, claude, codex)
}

fn triage(pairs: &[(&str, &str)]) -> Triage {
    Triage {
        models: pairs
            .iter()
            .map(|(kind, model)| ((*kind).to_owned(), (*model).to_owned()))
            .collect(),
        ..Triage::default()
    }
}

/// `triage` with `kind` run on `backend`.
fn on(mut triage: Triage, kind: &str, backend: BackendKind) -> Triage {
    triage.backends.insert(kind.to_owned(), backend);
    triage
}

async fn set_triage(hub: &TestHub, triage: Option<Triage>) -> TriageSetting {
    match hub
        .api
        .org(OrgRequest::SetTriage {
            project: None,
            triage,
        })
        .await
        .unwrap()
    {
        OrgReply::Triage { setting } => setting,
        other => panic!("expected the triage setting, got {other:?}"),
    }
}

async fn set_space_triage(hub: &TestHub, triage: Option<Triage>) -> TriageSetting {
    match hub
        .api
        .org(OrgRequest::SetSpaceTriage { triage })
        .await
        .unwrap()
    {
        OrgReply::Triage { setting } => setting,
        other => panic!("expected the space's triage setting, got {other:?}"),
    }
}

async fn project_triage(hub: &TestHub) -> TriageSetting {
    match hub
        .api
        .org(OrgRequest::Triage { project: None })
        .await
        .unwrap()
    {
        OrgReply::Triage { setting } => setting,
        other => panic!("expected the triage setting, got {other:?}"),
    }
}

/// A routine of yours in General, every 15 minutes.
async fn routine(hub: &TestHub) -> Timer {
    named_routine(hub, "Scan open pull requests.").await
}

/// A routine of yours in General with its own instruction, so the
/// unchanged-input gate (T-0853) never skips its first occurrence.
async fn named_routine(hub: &TestHub, instruction: &str) -> Timer {
    match hub
        .api
        .timers(TimerRequest::CreateRoutine {
            project: None,
            instruction: instruction.into(),
            recurrence: Recurrence {
                rule: Rule::Interval { minutes: 15 },
                zone: "UTC".into(),
            },
            client_request_id: instruction.into(),
        })
        .await
        .unwrap()
    {
        TimerReply::Timer { timer } => timer,
        other => panic!("expected a timer, got {other:?}"),
    }
}

/// Fires the routine's next occurrence.
async fn fire(hub: &TestHub, timer: &Timer) {
    let due = hub.db.timer(timer.id).await.unwrap().unwrap().due_at;
    hub.clock.set(due);
    assert_eq!(hub.core.schedule_once().await.unwrap(), 1);
}

/// What the lead lane does with its pending events: `true` when a lead run
/// starts, `false` when it stays asleep.
async fn wakes(hub: &TestHub) -> bool {
    let lease = hub
        .link
        .request_work()
        .await
        .unwrap()
        .expect("a lane is granted");
    let begun = hub.link.begin_run(&lease).await.unwrap();
    let woke = match &begun {
        Begin::Run(run) => {
            assert_eq!(run.lane_kind, LaneKind::Lead);
            hub.link.complete(&lease, run.run_id, None).await.unwrap();
            true
        }
        Begin::Idle => false,
    };
    hub.link.release(&lease).await.unwrap();
    woke
}

/// The last event of `kind` in General's lead lane.
async fn last_event(hub: &TestHub, kind: EventKind) -> threadlane_core::model::Event {
    let lane = hub.general().await.lead_lane_id;
    let mut last = None;
    for id in 1.. {
        let Some(event) = hub
            .db
            .event(threadlane_core::ids::EventId(id))
            .await
            .unwrap()
        else {
            break;
        };
        if event.lane_id == lane && event.kind == kind {
            last = Some(event);
        }
    }
    last.expect("an event of that kind")
}

#[tokio::test]
async fn off_by_default_a_routine_wakes_the_lead_without_asking() {
    let (hub, backend) = hub().await;
    let setting = match hub
        .api
        .org(OrgRequest::Triage { project: None })
        .await
        .unwrap()
    {
        OrgReply::Triage { setting } => setting,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        setting,
        TriageSetting {
            backends: Some(vec![BackendKind::Claude]),
            ..TriageSetting::default()
        }
    );
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    assert!(wakes(&hub).await);
    assert!(backend.questions().is_empty(), "nothing was triaged");
}

#[tokio::test]
async fn a_stay_silent_answer_keeps_the_lead_asleep_and_records_its_reason() {
    let (hub, backend) = hub().await;
    let setting = set_triage(&hub, Some(triage(&[(ROUTINE, " cheap-model ")]))).await;
    assert_eq!(setting.project, Some(triage(&[(ROUTINE, "cheap-model")])));
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    backend.push_answer(Ok(
        json!({"verdict":"stay_silent","reason":"No pull request changed since the last scan"}),
    ));

    assert!(!wakes(&hub).await, "the lead stays asleep");
    assert_eq!(backend.question_models(), [Some("cheap-model".to_owned())]);
    let question = &backend.questions()[0];
    assert!(question.contains("Scan open pull requests."), "{question}");
    assert!(
        question.contains("open_tasks"),
        "a project summary: {question}"
    );
    let event = last_event(&hub, EventKind::TimerFired).await;
    assert_eq!(event.status, EventStatus::Skipped);
    assert_eq!(
        event.status_reason.as_deref(),
        Some(format!("{TRIAGE_SILENT_PREFIX}No pull request changed since the last scan").as_str())
    );
}

#[tokio::test]
async fn an_escalate_answer_wakes_the_lead() {
    let (hub, backend) = hub().await;
    set_triage(&hub, Some(triage(&[(ROUTINE, "cheap-model")]))).await;
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    backend.push_answer(Ok(
        json!({"verdict":"escalate","reason":"A check failed on an open pull request"}),
    ));
    assert!(wakes(&hub).await);
    assert_eq!(backend.questions().len(), 1);
    assert_eq!(
        last_event(&hub, EventKind::TimerFired).await.status,
        EventStatus::Done
    );
}

#[tokio::test]
async fn an_error_or_an_unclear_answer_wakes_the_lead() {
    let (hub, backend) = hub().await;
    set_triage(&hub, Some(triage(&[(ROUTINE, "cheap-model")]))).await;
    for (index, answer) in [
        Err(BackendError::Failed("model unavailable".into())),
        Ok(json!({"verdict":"maybe","reason":"Not sure"})),
        Ok(json!({"verdict":"stay_silent"})),
        Ok(json!("stay silent")),
    ]
    .into_iter()
    .enumerate()
    {
        let timer = named_routine(&hub, &format!("Scan {index}.")).await;
        fire(&hub, &timer).await;
        backend.push_answer(answer.clone());
        assert!(wakes(&hub).await, "{answer:?} fails open");
    }
    assert_eq!(backend.questions().len(), 4);
}

#[tokio::test]
async fn a_late_answer_wakes_the_lead() {
    let (hub, backend) = hub().await;
    set_triage(&hub, Some(triage(&[(ROUTINE, "cheap-model")]))).await;
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    // A model slower than the question's timeout: the paused tokio clock
    // jumps to the timeout first.
    tokio::time::pause();
    backend.push_answer(Ok(json!({"verdict":"stay_silent","reason":"Too late"})));
    backend.set_ask_delay(Some(Duration::from_secs(120)));
    assert!(wakes(&hub).await, "a timeout fails open");
    assert_eq!(backend.questions().len(), 1, "it was asked");
}

#[tokio::test]
async fn your_messages_and_routines_you_run_now_always_reach_the_lead() {
    let (hub, backend) = hub().await;
    set_triage(
        &hub,
        Some(triage(&[
            (ROUTINE, "cheap"),
            ("follow_up", "cheap"),
            (GITHUB, "cheap"),
            ("outside_event", "cheap"),
        ])),
    )
    .await;
    hub.send("m-1", "What is open?").await;
    assert!(wakes(&hub).await);

    let timer = routine(&hub).await;
    hub.api
        .timers(TimerRequest::RunOnce {
            timer: timer.id,
            client_request_id: "now".into(),
        })
        .await
        .unwrap();
    assert!(wakes(&hub).await);
    assert!(backend.questions().is_empty(), "neither was triaged");
}

#[tokio::test]
async fn a_routines_own_model_triages_it_while_the_project_is_off() {
    let (hub, backend) = hub().await;
    let timer = routine(&hub).await;
    let TimerReply::Timer { timer } = hub
        .api
        .timers(TimerRequest::SetTriageModel {
            timer: timer.id,
            model: Some(" own-model ".into()),
            backend: None,
        })
        .await
        .unwrap()
    else {
        panic!("expected a timer");
    };
    assert_eq!(timer.triage_model.as_deref(), Some("own-model"));
    fire(&hub, &timer).await;
    backend.push_answer(Ok(json!({"verdict":"stay_silent","reason":"Nothing new"})));
    assert!(!wakes(&hub).await);
    assert_eq!(backend.question_models(), [Some("own-model".to_owned())]);

    // Cleared, it follows the project again, which is off.
    hub.api
        .timers(TimerRequest::SetTriageModel {
            timer: timer.id,
            model: None,
            backend: None,
        })
        .await
        .unwrap();
    fire(&hub, &timer).await;
    assert!(wakes(&hub).await);
    assert_eq!(backend.questions().len(), 1);
}

#[tokio::test]
async fn the_hub_default_applies_until_the_project_sets_its_own() {
    let settings = HubSettings {
        triage: triage(&[(ROUTINE, "hub-model")]),
        ..HubSettings::default()
    };
    let (hub, backend) = hub_with(settings).await;
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    backend.push_answer(Ok(json!({"verdict":"stay_silent","reason":"Nothing new"})));
    assert!(!wakes(&hub).await);
    assert_eq!(backend.question_models(), [Some("hub-model".to_owned())]);

    // The project turns it off with an empty setting of its own.
    let setting = set_triage(&hub, Some(Triage::default())).await;
    assert!(setting.effective().is_off());
    assert_eq!(setting.hub, triage(&[(ROUTINE, "hub-model")]));
    fire(&hub, &timer).await;
    assert!(wakes(&hub).await);

    // Following the hub again; a new routine, as the unchanged-input gate
    // would skip this one's next occurrence after a handled run.
    assert_eq!(set_triage(&hub, None).await.project, None);
    let timer = named_routine(&hub, "Scan again.").await;
    fire(&hub, &timer).await;
    backend.push_answer(Ok(
        json!({"verdict":"escalate","reason":"Something changed"}),
    ));
    assert!(wakes(&hub).await);
    assert_eq!(backend.questions().len(), 2);
}

#[tokio::test]
async fn a_github_notification_is_screened_then_triaged() {
    let (hub, backend) = hub().await;
    set_triage(&hub, Some(triage(&[(GITHUB, "cheap")]))).await;
    let general = hub.general().await;
    let item = json!({"id":"n1","kind":"comment","repository":"acme/api","pull_request":3,
        "branch":null,"author":"someone","title":"Typo in README","body":"Thanks!",
        "url":null,"at":"2026-01-01T00:00:00Z"});
    hub.db
        .insert_event(&NewEvent {
            project_id: general.id,
            lane_id: general.lead_lane_id,
            source: threadlane_core::github::GITHUB_SOURCE.to_owned(),
            source_event_id: "n1".into(),
            kind: EventKind::OutsideEvent,
            payload: item,
            trust: Trust::External,
            requested: true,
            session_ref: None,
            decision_ref: None,
            reply_to_ref: None,
            received_at: hub.clock.now(),
        })
        .await
        .unwrap();
    backend.push_answer(Ok(
        json!({"verdict":"clean","reason":"An ordinary comment"}),
    ));
    backend.push_answer(Ok(
        json!({"verdict":"stay_silent","reason":"A thank-you note"}),
    ));
    assert!(!wakes(&hub).await);
    assert_eq!(backend.questions().len(), 2, "screened, then triaged");
    assert_eq!(
        last_event(&hub, EventKind::OutsideEvent)
            .await
            .status_reason
            .as_deref(),
        Some(format!("{TRIAGE_SILENT_PREFIX}A thank-you note").as_str())
    );
    // The silenced event and the model's reason are listed in the project's
    // "Recorded, not acted on" section, and counted on Home.
    match hub
        .api
        .overview(OverviewRequest::Recorded {
            project: None,
            limit: 10,
        })
        .await
        .unwrap()
    {
        OverviewReply::Recorded { events, total } => {
            assert_eq!(total, 1);
            assert_eq!(events[0].source, "github");
            assert_eq!(
                events[0].reason.as_deref(),
                Some(format!("{TRIAGE_SILENT_PREFIX}A thank-you note").as_str())
            );
        }
        other => panic!("expected the recorded events, got {other:?}"),
    }
    assert!(matches!(
        hub.api
            .overview(OverviewRequest::RecordedCount)
            .await
            .unwrap(),
        OverviewReply::RecordedCount { total: 1 }
    ));
}

/// Inserts `payload` as a pending event of `kind` from `source` in General's
/// lead lane: from GitHub external and requested, as the poller inserts
/// activity on a task's pull request; otherwise from the system, not
/// requested.
async fn insert_lead_event(
    hub: &TestHub,
    source: &str,
    kind: EventKind,
    payload: serde_json::Value,
) {
    let general = hub.general().await;
    let github = source == threadlane_core::github::GITHUB_SOURCE;
    hub.db
        .insert_event(&NewEvent {
            project_id: general.id,
            lane_id: general.lead_lane_id,
            source: source.to_owned(),
            source_event_id: format!("{source}-{}", hub.clock.now().as_millis()),
            kind,
            payload,
            trust: if github {
                Trust::External
            } else {
                Trust::System
            },
            requested: github,
            session_ref: None,
            decision_ref: None,
            reply_to_ref: None,
            received_at: hub.clock.now(),
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_comment_on_a_finished_tasks_pull_request_always_reaches_the_lead() {
    let (hub, backend) = hub().await;
    set_triage(&hub, Some(triage(&[(GITHUB, "cheap")]))).await;
    let general = hub.general().await;
    hub.db
        .create_repository(&NewRepository {
            project_id: general.id,
            name: "widgets".into(),
            remote_url: "https://github.com/acme/widgets.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let repository = hub.db.repositories(general.id).await.unwrap()[0].id;
    let agent = hub.db.agents().await.unwrap()[0].id;
    let task = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: general.id,
                agent_id: agent,
                title: "Add the settings page".into(),
                goal: "The page saves".into(),
                repositories: vec![repository],
                parent_task_id: None,
                depends_on: Vec::new(),
                origin: TaskOrigin::User,
                status: TaskStatus::Queued,
                priority: 0,
                created_by_call: None,
                created_at: hub.clock.now(),
                playbooks: Vec::new(),
            },
        )
        .await
        .unwrap();
    let lease = hub
        .db
        .grant_lease(
            task.lane_id,
            hub.machine,
            hub.clock.now(),
            Duration::from_secs(60),
        )
        .await
        .unwrap()
        .unwrap();
    // Its pull request #42, opened from threadlane/T-0001.
    crate::github::record_pull_request(&hub, &task, &lease).await;
    hub.db.release_lease(&lease).await.unwrap();
    for status in [TaskStatus::Running, TaskStatus::Done] {
        hub.db.set_task_status(task.id, status, None).await.unwrap();
    }
    // Whatever the task's end queued is handled first, so the comment
    // below is the lead's only pending event.
    while let Some(lease) = hub.link.request_work().await.unwrap() {
        if let Begin::Run(run) = hub.link.begin_run(&lease).await.unwrap() {
            hub.link.complete(&lease, run.run_id, None).await.unwrap();
        }
        hub.link.release(&lease).await.unwrap();
    }

    // A comment GitHub reports by pull request number only, with no branch,
    // and nothing in it that says merge or approve.
    insert_lead_event(
        &hub,
        threadlane_core::github::GITHUB_SOURCE,
        EventKind::OutsideEvent,
        json!({"id":"c1","kind":"comment","repository":"Acme/Widgets","pull_request":42,
            "branch":null,"author":"someone","title":"Why this default?","body":"",
            "url":null,"at":"2026-01-01T00:00:00Z"}),
    )
    .await;
    // Screening of the outside event may ask once; triage must not.
    backend.push_answer(Ok(json!({"verdict":"clean","reason":"A question"})));
    let woke = wakes(&hub).await;
    let event = last_event(&hub, EventKind::OutsideEvent).await;
    assert!(
        woke,
        "the lead wakes: {:?} {:?} {:?}",
        event.status,
        event.status_reason,
        backend.question_models()
    );
    assert!(
        !backend
            .question_models()
            .contains(&Some("cheap".to_owned())),
        "no triage model was asked: {:?}",
        backend.question_models()
    );
}

#[tokio::test]
async fn a_follow_up_for_a_space_leads_ask_always_reaches_the_lead() {
    let (hub, backend) = hub().await;
    set_triage(&hub, Some(triage(&[(FOLLOW_UP, "cheap")]))).await;
    // An Assisted lead, so an unrequested follow-up may start a run and only
    // triage could keep it asleep.
    let mut space = hub.db.space().await.unwrap();
    space.mode_ceiling = Mode::Autonomous;
    hub.db.update_space(&space).await.unwrap();
    let general = hub.general().await;
    let binding = hub.db.lead_binding(general.id).await.unwrap().unwrap();
    hub.db
        .set_binding_mode(binding.id, Some(Mode::Assisted))
        .await
        .unwrap();
    insert_lead_event(
        &hub,
        threadlane_store::TIMER_SOURCE,
        EventKind::TimerFired,
        json!({"timer_id": 999_999, "category": "follow_up",
            "instruction": "Answer the Space lead", "space_lead_event": 1}),
    )
    .await;
    assert!(wakes(&hub).await, "the lead wakes");
    assert!(backend.questions().is_empty(), "nothing was triaged");
}

#[tokio::test]
async fn unknown_wake_kinds_are_refused() {
    let (hub, _) = hub().await;
    let refused = hub
        .api
        .org(OrgRequest::SetTriage {
            project: None,
            triage: Some(triage(&[("user_message", "cheap")])),
        })
        .await;
    assert!(
        matches!(refused, Err(threadlane_core::client::ApiError::Invalid(ref why)) if why.contains("cannot be triaged")),
        "{refused:?}"
    );
}

#[tokio::test]
async fn the_chosen_backend_runs_the_triage_model() {
    let (hub, claude, codex) = two_backends(&[BackendKind::Claude, BackendKind::Codex]).await;
    let setting = set_triage(
        &hub,
        Some(on(
            triage(&[(ROUTINE, "mini")]),
            ROUTINE,
            BackendKind::Codex,
        )),
    )
    .await;
    assert_eq!(
        setting.backends,
        Some(vec![BackendKind::Claude, BackendKind::Codex])
    );
    assert_eq!(
        setting.effective().backend(ROUTINE),
        Some(BackendKind::Codex)
    );
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    codex.push_answer(Ok(json!({"verdict":"stay_silent","reason":"Nothing new"})));
    assert!(!wakes(&hub).await, "Codex kept the lead asleep");
    assert_eq!(codex.question_models(), [Some("mini".to_owned())]);
    assert!(claude.questions().is_empty(), "Claude was not asked");
}

#[tokio::test]
async fn a_model_saved_without_a_backend_still_runs_on_the_first_free_one() {
    let (hub, claude, codex) = two_backends(&[BackendKind::Claude, BackendKind::Codex]).await;
    set_triage(&hub, Some(triage(&[(ROUTINE, "haiku")]))).await;
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    claude.push_answer(Ok(json!({"verdict":"stay_silent","reason":"Nothing new"})));
    assert!(!wakes(&hub).await);
    assert_eq!(claude.question_models(), [Some("haiku".to_owned())]);
    assert!(codex.questions().is_empty());
}

#[tokio::test]
async fn a_chosen_backend_that_cannot_run_now_wakes_the_lead() {
    // Codex is configured but the hub machine reports only Claude usable.
    let (hub, claude, codex) = two_backends(&[BackendKind::Claude]).await;
    let setting = set_triage(
        &hub,
        Some(on(
            triage(&[(ROUTINE, "mini")]),
            ROUTINE,
            BackendKind::Codex,
        )),
    )
    .await;
    assert_eq!(setting.backends, Some(vec![BackendKind::Claude]));
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    assert!(wakes(&hub).await, "fails open");
    assert!(claude.questions().is_empty(), "no other backend is asked");
    assert!(codex.questions().is_empty());
}

#[tokio::test]
async fn a_backend_the_hub_lacks_is_refused_with_what_it_has() {
    let (hub, _) = hub().await;
    let refused = hub
        .api
        .org(OrgRequest::SetTriage {
            project: None,
            triage: Some(on(
                triage(&[(GITHUB, "mini")]),
                GITHUB,
                BackendKind::Opencode,
            )),
        })
        .await;
    match refused {
        Err(threadlane_core::client::ApiError::Invalid(why)) => assert_eq!(
            why,
            "GitHub notifications: this hub has no opencode backend to triage with; \
             choose claude or Any backend."
        ),
        other => panic!("{other:?}"),
    }

    // A backend with a blank model is off, not an error.
    let setting = set_triage(
        &hub,
        Some(on(triage(&[(GITHUB, " ")]), GITHUB, BackendKind::Claude)),
    )
    .await;
    assert_eq!(setting.project, Some(Triage::default()));

    let timer = routine(&hub).await;
    for (model, backend, expect) in [
        (Some("mini"), BackendKind::Opencode, "no opencode backend"),
        (None, BackendKind::Claude, "Name the triage model"),
    ] {
        let refused = hub
            .api
            .timers(TimerRequest::SetTriageModel {
                timer: timer.id,
                model: model.map(str::to_owned),
                backend: Some(backend),
            })
            .await;
        assert!(
            matches!(&refused, Err(threadlane_core::client::ApiError::Invalid(why)) if why.contains(expect)),
            "{refused:?}"
        );
    }
}

#[tokio::test]
async fn a_routines_own_backend_runs_its_model() {
    let (hub, claude, codex) = two_backends(&[BackendKind::Claude, BackendKind::Codex]).await;
    set_triage(&hub, Some(triage(&[(ROUTINE, "haiku")]))).await;
    let timer = routine(&hub).await;
    let TimerReply::Timer { timer } = hub
        .api
        .timers(TimerRequest::SetTriageModel {
            timer: timer.id,
            model: Some("mini".into()),
            backend: Some(BackendKind::Codex),
        })
        .await
        .unwrap()
    else {
        panic!("expected a timer");
    };
    assert_eq!(timer.triage_backend, Some(BackendKind::Codex));
    assert_eq!(
        hub.db
            .timer(timer.id)
            .await
            .unwrap()
            .unwrap()
            .triage_backend,
        Some(BackendKind::Codex),
        "stored"
    );
    fire(&hub, &timer).await;
    codex.push_answer(Ok(json!({"verdict":"stay_silent","reason":"Nothing new"})));
    assert!(!wakes(&hub).await);
    assert_eq!(codex.question_models(), [Some("mini".to_owned())]);
    assert!(claude.questions().is_empty());
}

#[tokio::test]
async fn a_project_override_beats_the_space_default_which_beats_the_hubs() {
    let settings = HubSettings {
        triage: triage(&[(ROUTINE, "hub-model")]),
        ..HubSettings::default()
    };
    let (hub, backend) = hub_with(settings).await;

    // The space's default replaces the hub's for every project without its own.
    let space = set_space_triage(&hub, Some(triage(&[(ROUTINE, " space-model ")]))).await;
    assert_eq!(space.project, None);
    assert_eq!(space.space, Some(triage(&[(ROUTINE, "space-model")])));
    assert_eq!(space.hub, triage(&[(ROUTINE, "hub-model")]));
    let setting = project_triage(&hub).await;
    assert_eq!(setting.level(), TriageLevel::Space);
    assert_eq!(setting.effective().model(ROUTINE), Some("space-model"));
    let timer = routine(&hub).await;
    fire(&hub, &timer).await;
    backend.push_answer(Ok(json!({"verdict":"stay_silent","reason":"Nothing new"})));
    assert!(!wakes(&hub).await);
    assert_eq!(backend.question_models(), [Some("space-model".to_owned())]);

    // The project's own setting wins over the space's.
    set_triage(&hub, Some(triage(&[(ROUTINE, "own-model")]))).await;
    let setting = project_triage(&hub).await;
    assert_eq!(setting.level(), TriageLevel::Project);
    let timer = named_routine(&hub, "Scan as the project says.").await;
    fire(&hub, &timer).await;
    backend.push_answer(Ok(json!({"verdict":"stay_silent","reason":"Nothing new"})));
    assert!(!wakes(&hub).await);
    assert_eq!(
        backend.question_models()[1..],
        [Some("own-model".to_owned())]
    );

    // An empty space default turns triage off for projects that follow it.
    set_triage(&hub, None).await;
    set_space_triage(&hub, Some(Triage::default())).await;
    assert!(project_triage(&hub).await.effective().is_off());
    let timer = named_routine(&hub, "Scan with triage off.").await;
    fire(&hub, &timer).await;
    assert!(wakes(&hub).await);
    assert_eq!(backend.questions().len(), 2, "not triaged");

    // Clearing the space's default follows the hub again.
    let space = set_space_triage(&hub, None).await;
    assert_eq!(space.space, None);
    let setting = project_triage(&hub).await;
    assert_eq!(setting.level(), TriageLevel::Hub);
    assert_eq!(setting.effective().model(ROUTINE), Some("hub-model"));
}

#[tokio::test]
async fn the_space_default_is_checked_like_a_projects() {
    let (hub, _backend) = hub().await;
    let refused = hub
        .api
        .org(OrgRequest::SetSpaceTriage {
            triage: Some(triage(&[("user_message", "haiku")])),
        })
        .await;
    assert!(
        matches!(&refused, Err(threadlane_core::client::ApiError::Invalid(why)) if why.contains("cannot be triaged")),
        "{refused:?}"
    );
    let refused = hub
        .api
        .org(OrgRequest::SetSpaceTriage {
            triage: Some(on(
                triage(&[(ROUTINE, "mini")]),
                ROUTINE,
                BackendKind::Codex,
            )),
        })
        .await;
    assert!(
        matches!(&refused, Err(threadlane_core::client::ApiError::Invalid(why)) if why.contains("no codex backend")),
        "{refused:?}"
    );
    match hub.api.org(OrgRequest::SpaceTriage).await.unwrap() {
        OrgReply::Triage { setting } => assert_eq!(setting.space, None, "nothing stored"),
        other => panic!("{other:?}"),
    }
}
