//! Milestone 9 stage A in the hub: standing rules, a tier 3 rule outside
//! Autonomous, decision expiry, ceilings and overrides through the client
//! interface (docs/milestone-9.md §2).

use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value as Json, json};
use threadlane_core::client::{
    ApiError, DecisionReply, DecisionRequest, OrgReply, OrgRequest, StandingRuleSummary,
};
use threadlane_core::github::{CheckRun, PullRequestState};
use threadlane_core::ids::{AgentId, DecisionId, ProjectId, RepositoryId, StandingRuleId};
use threadlane_core::link::Begin;
use threadlane_core::link::RunAssignment;
use threadlane_core::model::{
    BackendKind, Cell, Decision, DecisionStatus, EventKind, Lease, Mode, NewAgent, NewBinding,
    NewRepository, NewTask, OutboxKind, Task, TaskOrigin, TaskStatus, Trust,
};
use threadlane_core::runtime::NoHooks;
use threadlane_core::runtime::steps::scheduler;
use threadlane_core::store::{
    DecisionStore, InboxStore, MemoryStore, OrgStore, OutboxStore, TaskStore, TimerStore,
};
use threadlane_core::time::Clock;
use threadlane_core::tools::{Tier, ToolDefinition, ToolError};
use threadlane_hub::{CombinedTools, HubSettings, LEAD_NAME, MEMORY_CREATE};
use threadlane_store::{Bootstrap, HubDb, NO_RESPONSE};
use threadlane_testkit::fakes::{FakeGithub, FakeTools, GithubCall};
use threadlane_testkit::{CrashPlan, FakeClock, ScriptedBackend};

use crate::common::{TestHub, begin};

/// Lets the space's projects go up to Autonomous.
async fn autonomous_space(hub: &TestHub) {
    let mut space = hub.db.space().await.unwrap();
    space.mode_ceiling = Mode::Autonomous;
    hub.db.update_space(&space).await.unwrap();
}

/// A run of General's lead on an event you did not send, so a protected
/// memory write asks (docs/milestone-5.md).
async fn unrequested_run(hub: &TestHub) -> (Lease, RunAssignment) {
    hub.insert(|event| event.trust = Trust::System).await;
    begin(&*hub.link).await
}

/// Writes the project's instructions file, or another protected one.
fn write(path: &str, content: &str) -> Json {
    json!({ "path": path, "content": content })
}

async fn call(
    hub: &TestHub,
    lease: &Lease,
    run: &RunAssignment,
    id: &str,
    tool: &str,
    arguments: &Json,
) -> Result<Json, ToolError> {
    hub.link
        .call_tool(lease, run.run_id, Some(id), tool, arguments)
        .await
}

async fn decision(hub: &TestHub, id: i64) -> Decision {
    hub.db.decision(DecisionId(id)).await.unwrap().unwrap()
}

async fn decide(hub: &TestHub, request: DecisionRequest) -> Result<DecisionReply, ApiError> {
    hub.api.decisions(request).await
}

async fn rules(hub: &TestHub) -> Vec<StandingRuleSummary> {
    match decide(hub, DecisionRequest::StandingRules { project: None }).await {
        Ok(DecisionReply::StandingRules { rules }) => rules,
        other => panic!("not rules: {other:?}"),
    }
}

/// Decision cards queued for you.
async fn cards(hub: &TestHub) -> usize {
    hub.db
        .deliverable(hub.clock.now(), 100)
        .await
        .unwrap()
        .iter()
        .filter(|message| message.kind == OutboxKind::Decision)
        .count()
}

#[tokio::test]
async fn a_rule_removes_the_next_identical_ask_but_not_another_target_and_a_revoked_one_asks_again()
{
    let hub = TestHub::start().await;
    hub.hello().await;
    let (lease, run) = unrequested_run(&hub).await;
    let instructions = "project/instructions.md";

    // Asked: the decision offers a rule for this file.
    let first = call(
        &hub,
        &lease,
        &run,
        "c-1",
        MEMORY_CREATE,
        &write(instructions, "A"),
    )
    .await;
    assert_eq!(first, Err(ToolError::WaitingOnYou));
    assert!(decision(&hub, 1).await.offers_standing_rule);
    assert!(decision(&hub, 1).await.urgent, "an approval notifies");
    let answered = decide(
        &hub,
        DecisionRequest::AnswerAlways {
            decision: DecisionId(1),
            option: "approve".into(),
            note: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        answered,
        DecisionReply::Answered { recorded: true, .. }
    ));
    let listed = rules(&hub).await;
    assert_eq!(listed.len(), 1);
    let rule = &listed[0];
    assert_eq!(
        (rule.agent.as_str(), rule.project.as_str()),
        (LEAD_NAME, "General")
    );
    assert_eq!(rule.rule.tool, MEMORY_CREATE);
    assert_eq!(rule.rule.pattern, json!({ "path": instructions }));
    assert_eq!(rule.rule.tier, Tier::Local);
    assert_eq!(rule.rule.created_from_decision, Some(DecisionId(1)));
    assert_eq!(rule.rule.uses, 0);

    // The same file again, other content: the rule answers, no card.
    let second = call(
        &hub,
        &lease,
        &run,
        "c-2",
        MEMORY_CREATE,
        &write(instructions, "B"),
    )
    .await;
    assert_eq!(
        second,
        Err(ToolError::AuthorizedAndQueued),
        "the run ends to perform it"
    );
    let by_rule = decision(&hub, 2).await;
    assert!(by_rule.approved(), "{by_rule:?}");
    assert_eq!(by_rule.expires_at, None);
    assert_eq!(cards(&hub).await, 1, "only the first was asked");
    assert_eq!(rules(&hub).await[0].rule.uses, 1);
    let answer = hub
        .db
        .pending_events(lease.lane_id)
        .await
        .unwrap()
        .into_iter()
        .find(|event| event.decision_ref == Some(DecisionId(2)))
        .expect("the rule's answer resumes the session");
    assert!(
        answer.payload["text"]
            .as_str()
            .unwrap()
            .starts_with("Standing rule 1 allowed D-0002"),
        "{}",
        answer.payload
    );

    // Another target asks.
    let other = call(
        &hub,
        &lease,
        &run,
        "c-3",
        MEMORY_CREATE,
        &write("space/instructions.md", "C"),
    )
    .await;
    assert_eq!(other, Err(ToolError::WaitingOnYou));
    assert_eq!(decision(&hub, 3).await.status, DecisionStatus::Pending);

    // Revoked: the same file asks again.
    let revoked = decide(
        &hub,
        DecisionRequest::RevokeRule {
            rule: StandingRuleId(1),
        },
    )
    .await
    .unwrap();
    let DecisionReply::StandingRule { rule } = revoked else {
        panic!("not a rule: {revoked:?}");
    };
    assert!(rule.rule.revoked_at.is_some());
    let again = call(
        &hub,
        &lease,
        &run,
        "c-4",
        MEMORY_CREATE,
        &write(instructions, "D"),
    )
    .await;
    assert_eq!(again, Err(ToolError::WaitingOnYou));
    assert_eq!(decision(&hub, 4).await.status, DecisionStatus::Pending);
    assert_eq!(cards(&hub).await, 3);
    assert_eq!(rules(&hub).await[0].rule.uses, 1);
}

/// Binds `agent` to `project` in On request.
async fn bind_on_request(hub: &TestHub, project: ProjectId, agent: AgentId) {
    hub.db
        .bind(&NewBinding {
            project_id: project,
            agent_id: agent,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 3,
        })
        .await
        .unwrap();
}

/// A new task of `agent` in `project`, and its first run; any other lane
/// granted first just ends its run.
async fn task_run(hub: &TestHub, project: ProjectId, agent: AgentId) -> (Lease, RunAssignment) {
    let task = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: project,
                agent_id: agent,
                title: "Write the instructions".into(),
                goal: "Write the project instructions".into(),
                repositories: vec![],
                parent_task_id: None,
                depends_on: vec![],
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
    loop {
        let lease = hub.link.request_work().await.unwrap().expect("granted");
        match hub.link.begin_run(&lease).await.unwrap() {
            Begin::Run(run) if run.task_id == Some(task.id) => return (lease, *run),
            Begin::Run(run) => {
                hub.link.complete(&lease, run.run_id, None).await.unwrap();
            }
            Begin::Idle => {}
        }
        hub.link.release(&lease).await.unwrap();
    }
}

#[tokio::test]
async fn a_rule_covers_every_agent_of_its_project_and_no_other_project() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let general = hub.general().await.id;
    let Ok(OrgReply::Project { project }) = org(
        &hub,
        OrgRequest::CreateProject {
            name: "Gadgets".into(),
            description: String::new(),
        },
    )
    .await
    else {
        panic!("no project")
    };
    let gadgets = project.id;
    let backend = hub
        .db
        .create_agent(&NewAgent::named("Backend", "backend"))
        .await
        .unwrap()
        .id;
    let fullstack = hub
        .db
        .create_agent(&NewAgent::named("Fullstack", "fullstack"))
        .await
        .unwrap()
        .id;
    bind_on_request(&hub, general, backend).await;
    bind_on_request(&hub, general, fullstack).await;
    bind_on_request(&hub, gadgets, fullstack).await;
    let instructions = write("project/instructions.md", "A");
    // Whether `agent`'s call in `project` waits on you.
    let asks = async |project, agent, id: &str| {
        let (lease, run) = task_run(&hub, project, agent).await;
        let result = call(&hub, &lease, &run, id, MEMORY_CREATE, &instructions).await;
        hub.link.complete(&lease, run.run_id, None).await.unwrap();
        hub.link.release(&lease).await.unwrap();
        match result {
            Err(ToolError::WaitingOnYou) => true,
            Err(ToolError::AuthorizedAndQueued) => false,
            other => panic!("{other:?}"),
        }
    };

    // Backend asks, and you always allow it.
    let (lease, run) = task_run(&hub, general, backend).await;
    let asked = call(&hub, &lease, &run, "c-1", MEMORY_CREATE, &instructions).await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    let asked = hub.db.lane_decisions(lease.lane_id).await.unwrap()[0].id;
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    hub.link.release(&lease).await.unwrap();
    decide(
        &hub,
        DecisionRequest::AnswerAlways {
            decision: asked,
            option: "approve".into(),
            note: None,
        },
    )
    .await
    .unwrap();
    let listed = rules(&hub).await;
    assert_eq!(
        (listed[0].agent.as_str(), listed[0].project.as_str()),
        ("Backend", "General"),
        "kept as the agent it was created from"
    );

    // Fullstack's matching call in General is allowed by it; in Gadgets it asks.
    assert!(!asks(general, fullstack, "c-2").await);
    assert_eq!(rules(&hub).await[0].rule.uses, 1);
    assert!(asks(gadgets, fullstack, "c-3").await);

    // Revoked, it allows nobody.
    decide(
        &hub,
        DecisionRequest::RevokeRule {
            rule: listed[0].rule.id,
        },
    )
    .await
    .unwrap();
    assert!(asks(general, fullstack, "c-4").await);
    assert!(asks(general, backend, "c-5").await);
    assert_eq!(rules(&hub).await[0].rule.uses, 1);
}

#[tokio::test]
async fn always_also_answers_a_matching_card_already_waiting_and_the_next_call_asks_nothing() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let (lease, run) = unrequested_run(&hub).await;
    let instructions = write("project/instructions.md", "A");
    // Two identical calls asked before you answer either: the second waits
    // on the first's card (#1003).
    for id in ["c-1", "c-2"] {
        let asked = call(&hub, &lease, &run, id, MEMORY_CREATE, &instructions).await;
        assert_eq!(asked, Err(ToolError::WaitingOnYou));
    }
    assert_eq!(cards(&hub).await, 1, "one card for the same call");
    // Another, in another agent's lane of the same project.
    let general = hub.general().await.id;
    let backend = hub
        .db
        .create_agent(&NewAgent::named("Backend", "backend"))
        .await
        .unwrap()
        .id;
    bind_on_request(&hub, general, backend).await;
    let (other, other_run) = task_run(&hub, general, backend).await;
    assert_ne!(other.lane_id, lease.lane_id);
    let asked = call(
        &hub,
        &other,
        &other_run,
        "o-1",
        MEMORY_CREATE,
        &instructions,
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    hub.link
        .complete(&other, other_run.run_id, None)
        .await
        .unwrap();
    hub.link.release(&other).await.unwrap();
    assert_eq!(cards(&hub).await, 2);
    decide(
        &hub,
        DecisionRequest::AnswerAlways {
            decision: DecisionId(1),
            option: "approve".into(),
            note: None,
        },
    )
    .await
    .unwrap();
    // The other lane's card is answered too, and its lane is woken to resume.
    let second = decision(&hub, 2).await;
    assert_eq!(second.status, DecisionStatus::Answered);
    assert_eq!(second.lane_id, other.lane_id);
    assert!(second.approved(), "{second:?}");
    assert!(
        hub.db
            .pending_events(other.lane_id)
            .await
            .unwrap()
            .iter()
            .any(|event| event.decision_ref == Some(DecisionId(2))),
        "the rule's answer resumes the other lane"
    );
    let woken = hub.link.request_work().await.unwrap().expect("granted");
    assert_eq!(woken.lane_id, other.lane_id, "the covered lane runs again");
    hub.link.release(&woken).await.unwrap();
    let listed = rules(&hub).await;
    assert_eq!(listed.len(), 1, "one rule, not one per card");
    assert_eq!(listed[0].rule.uses, 1);
    // A later identical call raises no card.
    let third = call(&hub, &lease, &run, "c-3", MEMORY_CREATE, &instructions).await;
    assert_eq!(third, Err(ToolError::AuthorizedAndQueued));
    assert_eq!(cards(&hub).await, 2, "no new card");
}

#[tokio::test]
async fn always_is_refused_where_no_rule_could_apply() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let (lease, run) = unrequested_run(&hub).await;
    let asked = call(
        &hub,
        &lease,
        &run,
        "c-1",
        MEMORY_CREATE,
        &write("project/instructions.md", "A"),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    let always = |option: &str| DecisionRequest::AnswerAlways {
        decision: DecisionId(1),
        option: option.into(),
        note: None,
    };
    assert!(
        matches!(
            decide(&hub, always("decline")).await,
            Err(ApiError::Invalid(_))
        ),
        "always only approves"
    );
    // An agent's routine offers no rule.
    let routine = json!({
        "instruction": "Check the build.",
        "rule": "daily",
        "hour": 9,
        "minute": 0,
        "zone": "UTC",
    });
    let asked = call(
        &hub,
        &lease,
        &run,
        "c-2",
        threadlane_hub::CREATE_SCHEDULE,
        &routine,
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    assert!(!decision(&hub, 2).await.offers_standing_rule);
    let refused = decide(
        &hub,
        DecisionRequest::AnswerAlways {
            decision: DecisionId(2),
            option: "approve".into(),
            note: None,
        },
    )
    .await;
    assert!(matches!(refused, Err(ApiError::Invalid(_))), "{refused:?}");
    assert_eq!(decision(&hub, 2).await.status, DecisionStatus::Pending);
    assert!(rules(&hub).await.is_empty());
}

/// A hub whose space allows Autonomous, with a fake tier 3 `release` tool
/// and a reviewer with no answer queued, so unavailable.
async fn release_hub() -> (TestHub, FakeTools, ScriptedBackend) {
    let base = TestHub::start().await;
    autonomous_space(&base).await;
    let fake = FakeTools::new();
    fake.register(
        ToolDefinition {
            name: "release".into(),
            description: "Publish a release.".into(),
            input_schema: json!({ "type": "object" }),
            tier: Tier::SharedHardToUndo,
            safe_to_repeat: false,
        },
        Ok(json!({ "merged": true })),
    );
    let tools = CombinedTools::new(vec![base.core.tools(), Arc::new(fake.clone())]);
    // A reviewer with no answer queued is unavailable.
    let reviewer = ScriptedBackend::new(BackendKind::Claude, Arc::new(base.clock.clone()));
    let hub = TestHub::around(
        base.core
            .clone()
            .with_tools(Arc::new(tools))
            .with_backends(vec![Arc::new(reviewer.clone())]),
        base.clock.clone(),
    )
    .await;
    (hub, fake, reviewer)
}

#[tokio::test]
async fn an_agent_following_the_project_acts_in_its_mode_and_drops_with_it() {
    let (hub, _fake, _reviewer) = release_hub().await;
    hub.hello().await;
    let general = hub.general().await;
    let lead = hub.db.lead_binding(general.id).await.unwrap().unwrap();
    assert_eq!(lead.mode, None, "the lead follows the project");
    hub.send("m-1", "merge it").await;
    let (lease, run) = begin(&*hub.link).await;
    let merge = json!({ "repository": "app" });

    // The project inherits Autonomous: allowed directly without asking.
    assert_eq!(
        call(&hub, &lease, &run, "c-1", "release", &merge).await,
        Ok(json!({ "merged": true }))
    );
    assert_eq!(cards(&hub).await, 0);
    // The project lowered to Assisted: the lead drops with it and asks.
    org(
        &hub,
        OrgRequest::SetCeiling {
            project: None,
            mode: Mode::Assisted,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        call(&hub, &lease, &run, "c-2", "release", &merge).await,
        Err(ToolError::WaitingOnYou)
    );
    assert!(!decision(&hub, 1).await.offers_standing_rule);
}

#[tokio::test]
async fn a_tier_three_rule_has_no_effect_outside_autonomous() {
    let (hub, fake, _reviewer) = release_hub().await;
    hub.hello().await;
    // Its own mode, below the project's.
    org(&hub, set_mode(Mode::OnRequest)).await.unwrap();
    hub.send("m-1", "merge it").await;
    let (lease, run) = begin(&*hub.link).await;
    let merge = json!({ "repository": "app" });

    // On request: asked, with no rule offered, since it would never apply.
    assert_eq!(
        call(&hub, &lease, &run, "c-0", "release", &merge).await,
        Err(ToolError::WaitingOnYou)
    );
    assert!(!decision(&hub, 1).await.offers_standing_rule);
    // Assisted: still asked, with no rule offered. Another release, since
    // the same one would wait on its first card (#1003).
    let merge = json!({ "repository": "app", "tag": "v2" });
    hub.api
        .org(OrgRequest::SetMode {
            project: None,
            agent: LEAD_NAME.into(),
            mode: Some(Mode::Assisted),
        })
        .await
        .unwrap();
    assert_eq!(
        call(&hub, &lease, &run, "c-1", "release", &merge).await,
        Err(ToolError::WaitingOnYou)
    );
    assert!(!decision(&hub, 2).await.offers_standing_rule);
    assert!(fake.calls().is_empty());

    // Autonomous: allowed directly with zero approval cards.
    hub.api
        .org(OrgRequest::SetMode {
            project: None,
            agent: LEAD_NAME.into(),
            mode: Some(Mode::Autonomous),
        })
        .await
        .unwrap();
    assert_eq!(
        call(&hub, &lease, &run, "c-2", "release", &merge).await,
        Ok(json!({ "merged": true }))
    );
    assert_eq!(cards(&hub).await, 2);
    assert_eq!(fake.calls().len(), 1);
}

/// A pending decision in General's lead lane, asked one hour before it
/// expires.
async fn asked_with_expiry(hub: &TestHub) -> Decision {
    hub.hello().await;
    let (lease, run) = unrequested_run(hub).await;
    let asked = call(
        hub,
        &lease,
        &run,
        "c-1",
        MEMORY_CREATE,
        &write("project/instructions.md", "A"),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    decision(hub, 1).await
}

fn hourly() -> HubSettings {
    HubSettings {
        decision_expiry: Duration::from_secs(3600),
        ..HubSettings::default()
    }
}

/// Whether the decision is expired as declined with "no response", with
/// exactly one answer event.
async fn assert_expired_once(hub: &TestHub, what: &str) {
    let expired = decision(hub, 1).await;
    assert_eq!(expired.status, DecisionStatus::Expired, "{what}");
    assert!(!expired.approved(), "{what}");
    assert_eq!(
        expired.chosen().map(|option| option.label.as_str()),
        Some("decline"),
        "{what}"
    );
    assert_eq!(
        expired.answer.as_ref().unwrap()["note"],
        json!(NO_RESPONSE),
        "{what}"
    );
    let lane = hub.general().await.lead_lane_id;
    let answers: Vec<_> = hub
        .db
        .pending_events(lane)
        .await
        .unwrap()
        .into_iter()
        .filter(|event| event.kind == EventKind::DecisionAnswer)
        .collect();
    assert_eq!(answers.len(), 1, "{what}: one answer event");
    assert!(
        answers[0].payload["text"]
            .as_str()
            .unwrap()
            .contains("expired with no response"),
        "{what}: {}",
        answers[0].payload
    );
}

#[tokio::test]
async fn a_decision_expires_as_declined_once() {
    let hub = TestHub::with(hourly(), Arc::new(NoHooks)).await;
    let asked = asked_with_expiry(&hub).await;
    assert_eq!(
        asked.expires_at,
        Some(asked.created_at + Duration::from_secs(3600))
    );
    let general = hub.general().await;
    assert!(
        hub.db.project_timers(general.id).await.unwrap().is_empty(),
        "the expiry is the system's, not a routine of the project"
    );
    hub.clock.advance(Duration::from_secs(3599));
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0, "not yet");
    assert_eq!(decision(&hub, 1).await.status, DecisionStatus::Pending);
    hub.clock.advance(Duration::from_secs(1));
    assert_eq!(hub.core.schedule_once().await.unwrap(), 1);
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0, "once");
    assert_expired_once(&hub, "expired").await;

    // An answer after it expired is ignored.
    let late = decide(
        &hub,
        DecisionRequest::Answer {
            decision: DecisionId(1),
            option: "approve".into(),
            note: None,
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        late,
        DecisionReply::Answered {
            recorded: false,
            ..
        }
    ));
    assert_expired_once(&hub, "after a late answer").await;
}

#[tokio::test]
async fn an_answered_decision_does_not_expire() {
    let hub = TestHub::with(hourly(), Arc::new(NoHooks)).await;
    hub.dreaming_off(None).await;
    asked_with_expiry(&hub).await;
    decide(
        &hub,
        DecisionRequest::Answer {
            decision: DecisionId(1),
            option: "approve".into(),
            note: None,
        },
    )
    .await
    .unwrap();
    hub.clock.advance(Duration::from_secs(7200));
    assert_eq!(hub.core.schedule_once().await.unwrap(), 0);
    assert!(decision(&hub, 1).await.approved());
}

#[tokio::test]
async fn a_kill_at_each_scheduler_step_still_expires_a_decision_once() {
    for &step in scheduler::ALL {
        let plan = CrashPlan::kill_at(step);
        let hub = TestHub::with(hourly(), Arc::new(plan.clone())).await;
        asked_with_expiry(&hub).await;
        hub.clock.advance(Duration::from_secs(3600));
        assert!(hub.core.schedule_once().await.is_err(), "killed at {step}");
        assert_eq!(plan.killed(), Some(step));

        let restarted = hub.restart(Arc::new(NoHooks)).await;
        restarted.core.schedule_once().await.unwrap();
        restarted.core.schedule_once().await.unwrap();
        assert_expired_once(&restarted, &format!("killed at {step}")).await;
    }
}

async fn org(hub: &TestHub, request: OrgRequest) -> Result<OrgReply, ApiError> {
    hub.api.org(request).await
}

fn set_mode(mode: Mode) -> OrgRequest {
    OrgRequest::SetMode {
        project: None,
        agent: LEAD_NAME.into(),
        mode: Some(mode),
    }
}

fn set_override(tier: Tier, cell: Option<Cell>) -> OrgRequest {
    OrgRequest::SetOverride {
        project: None,
        agent: LEAD_NAME.into(),
        tier,
        cell,
    }
}

/// The error message of a refused request.
fn refused(reply: Result<OrgReply, ApiError>) -> String {
    match reply {
        Err(ApiError::Invalid(message)) => message,
        other => panic!("not refused: {other:?}"),
    }
}

#[tokio::test]
async fn a_mode_above_the_ceiling_is_refused_with_the_ceiling_named() {
    let hub = TestHub::start().await;
    // The space starts at On request.
    let message = refused(org(&hub, set_mode(Mode::Assisted)).await);
    assert!(message.contains("on_request"), "{message}");

    autonomous_space(&hub).await;
    assert!(org(&hub, set_mode(Mode::Autonomous)).await.is_ok());
    assert_eq!(
        org(
            &hub,
            OrgRequest::SetCeiling {
                project: None,
                mode: Mode::Assisted,
            },
        )
        .await,
        Ok(OrgReply::Ceiling {
            project: "General".into(),
            ceiling: Mode::Assisted,
        })
    );
    // The binding keeps its stored mode and acts at the ceiling; a new one
    // above it is refused.
    let lead = hub.db.lead_binding(hub.general().await.id).await.unwrap();
    assert_eq!(lead.unwrap().mode, Some(Mode::Autonomous));
    let message = refused(org(&hub, set_mode(Mode::Autonomous)).await);
    assert!(
        message.contains("\"General\"") && message.contains("assisted"),
        "{message}"
    );
    assert!(org(&hub, set_mode(Mode::Assisted)).await.is_ok());

    // A project cannot lift itself above the space.
    let mut space = hub.db.space().await.unwrap();
    space.mode_ceiling = Mode::OnRequest;
    hub.db.update_space(&space).await.unwrap();
    let message = refused(
        org(
            &hub,
            OrgRequest::SetCeiling {
                project: None,
                mode: Mode::Assisted,
            },
        )
        .await,
    );
    assert!(message.contains("space"), "{message}");
}

#[tokio::test]
async fn an_override_is_stricter_freely_and_looser_only_to_the_ceiling() {
    let hub = TestHub::start().await;
    org(
        &hub,
        OrgRequest::SetSpaceCeiling {
            mode: Mode::Assisted,
        },
    )
    .await
    .unwrap();
    // Stricter: reads are blocked for the lead.
    assert_eq!(
        org(&hub, set_override(Tier::Read, Some(Cell::Block))).await,
        Ok(OrgReply::Overrides {
            agent: LEAD_NAME.into(),
            overrides: [(Tier::Read, Cell::Block)].into(),
        })
    );
    // Looser than the ceiling's column allows: refused.
    let message = refused(
        org(
            &hub,
            set_override(Tier::SharedReversible, Some(Cell::Allow)),
        )
        .await,
    );
    assert!(
        message.contains("assisted") && message.contains("review"),
        "{message}"
    );
    assert!(
        org(
            &hub,
            set_override(Tier::SharedReversible, Some(Cell::Review))
        )
        .await
        .is_ok()
    );

    // The gate reads it: a read is now blocked.
    hub.hello().await;
    hub.send("m-1", "list the tasks").await;
    let (lease, run) = begin(&*hub.link).await;
    let listed = call(
        &hub,
        &lease,
        &run,
        "c-1",
        threadlane_hub::LIST_TASKS,
        &json!({}),
    )
    .await;
    assert!(matches!(listed, Err(ToolError::Blocked(_))), "{listed:?}");

    // Cleared, it is allowed again.
    assert_eq!(
        org(&hub, set_override(Tier::Read, None)).await,
        Ok(OrgReply::Overrides {
            agent: LEAD_NAME.into(),
            overrides: [(Tier::SharedReversible, Cell::Review)].into(),
        })
    );
    let listed = call(
        &hub,
        &lease,
        &run,
        "c-2",
        threadlane_hub::LIST_TASKS,
        &json!({}),
    )
    .await;
    assert!(listed.is_ok(), "{listed:?}");
}

/// `acme/widgets` on GitHub.
const WIDGETS: &str = "https://github.com/acme/widgets.git";

/// The head the Reviewer approved in [`own_merge`].
fn approved_head() -> String {
    "a".repeat(40)
}

/// Pull request 42 of `acme/widgets` from `branch`, at `head`, mergeable,
/// with one check that ended as `check`.
fn widgets_pull(branch: &str, head: &str, check: &str) -> PullRequestState {
    PullRequestState {
        head_repository: "acme/widgets".into(),
        head_ref: branch.into(),
        base_ref: "main".into(),
        head_sha: head.into(),
        draft: false,
        mergeable_state: "clean".into(),
        checks: vec![CheckRun {
            name: "ci".into(),
            conclusion: Some(check.into()),
        }],
        ..PullRequestState::default()
    }
}

/// A hub with a Reviewer and the fake GitHub, and an Engineer not yet
/// bound anywhere.
async fn reviewing_hub() -> (TestHub, FakeGithub, AgentId) {
    let github = FakeGithub::default();
    let clock = FakeClock::at_default_start();
    let db = HubDb::open_in_memory(&Bootstrap::default(), Arc::new(clock.clone()))
        .await
        .unwrap();
    let core = threadlane_hub::HubCore::new(
        db,
        Arc::new(clock.clone()),
        Arc::new(NoHooks),
        HubSettings {
            reviewer: Some("Reviewer".into()),
            ..HubSettings::default()
        },
    )
    .await
    .unwrap()
    .with_github(Arc::new(github.clone()));
    let hub = TestHub::around(core, clock).await;
    hub.hello().await;
    autonomous_space(&hub).await;
    let engineer = hub
        .db
        .create_agent(&NewAgent::named("Engineer", "engineer"))
        .await
        .unwrap();
    hub.db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    (hub, github, engineer.id)
}

/// Binds the Engineer to `project` in Assisted and registers `widgets`
/// there, as `acme/widgets` on GitHub under `remote`.
async fn widgets_in(
    hub: &TestHub,
    project: ProjectId,
    engineer: AgentId,
    remote: &str,
) -> RepositoryId {
    hub.db
        .bind(&NewBinding {
            project_id: project,
            agent_id: engineer,
            mode: Some(Mode::Assisted),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    hub.db
        .create_repository(&NewRepository {
            project_id: project,
            name: "widgets".into(),
            remote_url: remote.into(),
            default_branch: "main".into(),
            protected_branches: vec![],
        })
        .await
        .unwrap()
        .id
}

async fn widgets_task(
    hub: &TestHub,
    project: ProjectId,
    engineer: AgentId,
    widgets: RepositoryId,
    origin: TaskOrigin,
) -> Task {
    hub.db
        .create_task(
            None,
            &NewTask {
                project_id: project,
                agent_id: engineer,
                title: "Fix widgets".into(),
                goal: "Fix the widgets and merge them".into(),
                repositories: vec![widgets],
                parent_task_id: None,
                depends_on: vec![],
                origin,
                status: TaskStatus::Queued,
                priority: 0,
                created_by_call: None,
                created_at: hub.clock.now(),
                playbooks: Vec::new(),
            },
        )
        .await
        .unwrap()
}

/// Runs `task`, the only lane with work, to a submission at
/// [`approved_head`] that the Reviewer approves. With `more`, you asked for
/// more meanwhile, so the approval sends the task back and its next run is
/// returned; without, the task ends and the lane is released.
async fn approve(hub: &TestHub, task: &Task, more: bool) -> (Lease, Option<RunAssignment>) {
    let (lease, implementation) = begin(&*hub.link).await;
    approve_run(hub, task, lease, implementation, more).await
}

/// [`approve`] from `implementation`, the task's run already begun.
async fn approve_run(
    hub: &TestHub,
    task: &Task,
    lease: Lease,
    implementation: RunAssignment,
    more: bool,
) -> (Lease, Option<RunAssignment>) {
    assert_eq!(implementation.task_id, Some(task.id));
    call(
        hub,
        &lease,
        &implementation,
        "progress",
        MEMORY_CREATE,
        &json!({ "path": format!("project/tasks/{}.md", task.id), "content": "# Fix\nDone." }),
    )
    .await
    .unwrap();
    call(
        hub,
        &lease,
        &implementation,
        "submit",
        threadlane_hub::FINISH_TASK,
        &json!({"summary":"Fixed","merge":[{"repository":"widgets","branch":"main","base":"main","conflicts":[],"revision":approved_head()}]}),
    )
    .await
    .unwrap();
    hub.link
        .complete(&lease, implementation.run_id, None)
        .await
        .unwrap();
    let Begin::Run(review) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("the review never started")
    };
    call(
        hub,
        &lease,
        &review,
        "approval",
        "finish_review",
        &json!({"verdict":"approved","feedback":"Looks right","checks":"rerun"}),
    )
    .await
    .unwrap();
    if more {
        hub.insert(|event| {
            event.project_id = task.project_id;
            event.lane_id = task.lane_id;
            event.kind = EventKind::UserMessage;
            event.trust = Trust::User;
            event.payload = json!({ "text": "Merge it once it is approved" });
        })
        .await;
    }
    hub.link
        .complete(&lease, review.run_id, None)
        .await
        .unwrap();
    if !more {
        hub.link.release(&lease).await.unwrap();
        return (lease, None);
    }
    let Begin::Run(run) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("the Engineer never ran again")
    };
    assert_eq!(run.task_id, Some(task.id));
    (lease, Some(*run))
}

/// A task of `origin` in `widgets` on GitHub, worked by an Assisted
/// Engineer, whose submission at [`approved_head`] the Reviewer approved
/// while you asked for more, so the Engineer runs again. GitHub answers
/// `pull` for pull request 42. Returns the hub, GitHub, and the Engineer's
/// lease and run after the approval.
async fn own_merge(
    origin: TaskOrigin,
    pull: PullRequestState,
) -> (TestHub, FakeGithub, Lease, RunAssignment) {
    let (hub, github, engineer) = reviewing_hub().await;
    let project = hub.general().await.id;
    let widgets = widgets_in(&hub, project, engineer, WIDGETS).await;
    let task = widgets_task(&hub, project, engineer, widgets, origin).await;
    github.set_pull_request("acme/widgets", 42, Ok(pull));
    let (lease, run) = approve(&hub, &task, true).await;
    (hub, github, lease, run.unwrap())
}

/// A merge task you requested in General, merging pull request 42, whose
/// head is the branch of an earlier task of `origin`, approved and green,
/// in General or, with `elsewhere`, in another project. Says whether
/// anything reached you.
async fn sibling_merge(origin: TaskOrigin, elsewhere: bool) -> bool {
    let (hub, github, engineer) = reviewing_hub().await;
    let general = hub.general().await.id;
    let widgets = widgets_in(&hub, general, engineer, WIDGETS).await;
    let (project, repository) = if elsewhere {
        let Ok(OrgReply::Project { project }) = org(
            &hub,
            OrgRequest::CreateProject {
                name: "Gadgets".into(),
                description: String::new(),
            },
        )
        .await
        else {
            panic!("no project")
        };
        let other = project.id;
        (
            other,
            widgets_in(&hub, other, engineer, "git@github.com:acme/widgets.git").await,
        )
    } else {
        (general, widgets)
    };
    let fixed = widgets_task(&hub, project, engineer, repository, origin).await;
    approve(&hub, &fixed, false).await;
    assert_eq!(
        hub.db.task(fixed.id).await.unwrap().unwrap().status,
        TaskStatus::Done
    );
    github.set_pull_request(
        "acme/widgets",
        42,
        Ok(widgets_pull(
            &threadlane_core::workspace::task_branch(fixed.id),
            &approved_head(),
            "success",
        )),
    );
    let merger = widgets_task(&hub, general, engineer, widgets, TaskOrigin::User).await;
    // The lead lane may be granted first, for the earlier task's result.
    let (lease, run) = loop {
        let lease = hub.link.request_work().await.unwrap().expect("granted");
        match hub.link.begin_run(&lease).await.unwrap() {
            Begin::Run(run) if run.task_id == Some(merger.id) => break (lease, *run),
            Begin::Run(run) => {
                hub.link.complete(&lease, run.run_id, None).await.unwrap();
            }
            Begin::Idle => {}
        }
        hub.link.release(&lease).await.unwrap();
    };
    let cards_before = cards(&hub).await;
    let merged = call(
        &hub,
        &lease,
        &run,
        "merge",
        threadlane_hub::MERGE,
        &json!({"repository": "widgets", "number": 42, "expected_head": approved_head()}),
    )
    .await;
    assert_eq!(pull_reads(&github), 1);
    let asked = cards(&hub).await > cards_before;
    assert_eq!(
        merged,
        if asked {
            Err(ToolError::WaitingOnYou)
        } else {
            Err(ToolError::AuthorizedAndQueued)
        }
    );
    asked
}

#[tokio::test]
async fn a_merge_task_merges_a_sibling_requested_tasks_approved_green_pull_request() {
    assert!(
        !sibling_merge(TaskOrigin::User, false).await,
        "allowed by default"
    );
    assert!(
        sibling_merge(TaskOrigin::Agent, false).await,
        "work you did not request asks"
    );
    assert!(
        sibling_merge(TaskOrigin::User, true).await,
        "another project's task asks"
    );
}

/// How many times GitHub was asked for a pull request's state.
fn pull_reads(github: &FakeGithub) -> usize {
    github
        .calls()
        .iter()
        .filter(|call| matches!(call, GithubCall::PullRequestState { .. }))
        .count()
}

#[tokio::test]
async fn a_requested_task_merges_its_own_green_approved_pull_request_without_asking() {
    let branch = threadlane_core::workspace::task_branch(threadlane_core::ids::TaskId(1));
    let (hub, github, lease, run) = own_merge(
        TaskOrigin::User,
        widgets_pull(&branch, &approved_head(), "success"),
    )
    .await;
    let merge = json!({"repository": "widgets", "number": 42, "expected_head": approved_head()});
    let merged = call(&hub, &lease, &run, "merge", threadlane_hub::MERGE, &merge).await;
    assert_eq!(merged, Err(ToolError::AuthorizedAndQueued));
    let decision = hub
        .db
        .lane_decisions(lease.lane_id)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(decision.tool, threadlane_hub::MERGE);
    assert!(decision.approved());
    assert_eq!(decision.answer.as_ref().unwrap()["by_default"], true);
    assert_eq!(cards(&hub).await, 0, "nothing reaches you");
    assert_eq!(pull_reads(&github), 1);
    // A repeated call replays its outcome and reads GitHub no more.
    let again = call(&hub, &lease, &run, "merge", threadlane_hub::MERGE, &merge).await;
    assert_eq!(again, Err(ToolError::AuthorizedAndQueued));
    assert_eq!(pull_reads(&github), 1);
}

#[tokio::test]
async fn an_own_merge_asks_when_a_check_fails_or_another_head_was_approved() {
    let branch = threadlane_core::workspace::task_branch(threadlane_core::ids::TaskId(1));
    for pull in [
        widgets_pull(&branch, &approved_head(), "failure"),
        widgets_pull(&branch, &"b".repeat(40), "success"),
        PullRequestState {
            mergeable_state: "dirty".into(),
            ..widgets_pull(&branch, &approved_head(), "success")
        },
        // Retargeted off the default branch: the review covered the head
        // against main only (#788).
        PullRequestState {
            base_ref: "v2".into(),
            ..widgets_pull(&branch, &approved_head(), "success")
        },
    ] {
        let (hub, github, lease, run) = own_merge(TaskOrigin::User, pull.clone()).await;
        let merged = call(
            &hub,
            &lease,
            &run,
            "merge",
            threadlane_hub::MERGE,
            &json!({"repository": "widgets", "number": 42, "expected_head": approved_head()}),
        )
        .await;
        assert_eq!(merged, Err(ToolError::WaitingOnYou), "{pull:?}");
        assert_eq!(cards(&hub).await, 1, "{pull:?}");
        assert_eq!(pull_reads(&github), 1, "{pull:?}");
    }
    // The merge would be pinned to a head nobody approved.
    let (hub, _github, lease, run) = own_merge(
        TaskOrigin::User,
        widgets_pull(&branch, &approved_head(), "success"),
    )
    .await;
    let merged = call(
        &hub,
        &lease,
        &run,
        "merge",
        threadlane_hub::MERGE,
        &json!({"repository": "widgets", "number": 42, "expected_head": "b".repeat(40)}),
    )
    .await;
    assert_eq!(merged, Err(ToolError::WaitingOnYou));
    assert_eq!(cards(&hub).await, 1);
}

#[tokio::test]
async fn another_branchs_pull_request_or_work_you_did_not_request_asks_as_before() {
    let branch = threadlane_core::workspace::task_branch(threadlane_core::ids::TaskId(1));
    let fork = PullRequestState {
        head_repository: "stranger/widgets".into(),
        ..widgets_pull(&branch, &approved_head(), "success")
    };
    for (origin, pull, reads) in [
        (
            TaskOrigin::User,
            widgets_pull("threadlane/T-0002", &approved_head(), "success"),
            1,
        ),
        (TaskOrigin::User, fork, 1),
        (
            TaskOrigin::Agent,
            widgets_pull(&branch, &approved_head(), "success"),
            0,
        ),
    ] {
        let (hub, github, lease, run) = own_merge(origin, pull.clone()).await;
        let merged = call(
            &hub,
            &lease,
            &run,
            "merge",
            threadlane_hub::MERGE,
            &json!({"repository": "widgets", "number": 42, "expected_head": approved_head()}),
        )
        .await;
        assert_eq!(merged, Err(ToolError::WaitingOnYou), "{origin:?} {pull:?}");
        assert_eq!(cards(&hub).await, 1, "{origin:?} {pull:?}");
        assert_eq!(pull_reads(&github), reads, "{origin:?} {pull:?}");
    }
}

#[tokio::test]
async fn an_unreadable_pull_request_asks_as_before() {
    let (hub, github, lease, run) = own_merge(TaskOrigin::User, PullRequestState::default()).await;
    github.set_pull_request("acme/widgets", 42, Err("rate limited".into()));
    let merged = call(
        &hub,
        &lease,
        &run,
        "merge",
        threadlane_hub::MERGE,
        &json!({"repository": "widgets", "number": 42, "expected_head": approved_head()}),
    )
    .await;
    assert_eq!(merged, Err(ToolError::WaitingOnYou));
    assert_eq!(cards(&hub).await, 1);
}

/// GitHub's refusal when the base branch moved under a merge (#724).
const BASE_MOVED: &str = "gh: GraphQL: Base branch was modified. Review and try the merge again. \
                          (mergePullRequest)";

/// Calls the merge of pull request 42 at the approved head as `id`, and,
/// when it waits on you, approves it. Says whether it reached you.
async fn merge_call(hub: &TestHub, lease: &Lease, run: &RunAssignment, id: &str) -> bool {
    let merge = json!({"repository": "widgets", "number": 42, "expected_head": approved_head()});
    let merged = call(hub, lease, run, id, threadlane_hub::MERGE, &merge).await;
    if merged == Err(ToolError::WaitingOnYou) {
        let asked = hub
            .db
            .lane_decisions(lease.lane_id)
            .await
            .unwrap()
            .pop()
            .unwrap();
        decide(
            hub,
            DecisionRequest::Answer {
                decision: asked.id,
                option: "approve".into(),
                note: None,
            },
        )
        .await
        .unwrap();
        return true;
    }
    assert_eq!(merged, Err(ToolError::AuthorizedAndQueued));
    false
}

/// Performs the lane's latest approved merge as failed with `error`.
async fn merge_fails(hub: &TestHub, lease: &Lease, run: &RunAssignment, error: &str) -> Decision {
    let attempt = hub
        .db
        .lane_decisions(lease.lane_id)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert!(attempt.approved());
    let begun = hub
        .link
        .begin_perform(lease, run.run_id, attempt.id)
        .await
        .unwrap();
    assert!(
        matches!(begun, threadlane_core::link::Perform::Repository { .. }),
        "{begun:?}"
    );
    hub.link
        .finish_perform(
            lease,
            run.run_id,
            attempt.id,
            &json!({"performed": false, "error": error}),
        )
        .await
        .unwrap();
    attempt
}

#[tokio::test]
async fn a_merge_refused_only_because_the_base_moved_is_retried_under_its_approval() {
    let branch = threadlane_core::workspace::task_branch(threadlane_core::ids::TaskId(1));
    // Work you did not request, so the first merge asks.
    let (hub, _github, lease, run) = own_merge(
        TaskOrigin::Agent,
        widgets_pull(&branch, &approved_head(), "success"),
    )
    .await;
    assert!(
        merge_call(&hub, &lease, &run, "m0").await,
        "the first merge asks"
    );
    let approved = merge_fails(&hub, &lease, &run, BASE_MOVED).await;
    let cards_before = cards(&hub).await;
    for retry in 1..=3 {
        assert!(
            !merge_call(&hub, &lease, &run, &format!("m{retry}")).await,
            "retry {retry} reuses the approval"
        );
        let attempt = merge_fails(&hub, &lease, &run, BASE_MOVED).await;
        assert_eq!(attempt.answer.as_ref().unwrap()["by_default"], true);
        assert!(
            attempt.context.starts_with(&format!(
                "Retry {retry} of 3 of {}, approved at head {}",
                approved.id,
                approved_head()
            )),
            "{}",
            attempt.context
        );
    }
    assert_eq!(cards(&hub).await, cards_before, "no retry reaches you");
    assert!(
        merge_call(&hub, &lease, &run, "m4").await,
        "after three retries it asks again"
    );
}

#[tokio::test]
async fn a_merge_that_failed_otherwise_or_whose_head_moved_asks_again() {
    let branch = threadlane_core::workspace::task_branch(threadlane_core::ids::TaskId(1));
    for (error, pull) in [
        (
            "gh: Pull request is not mergeable",
            widgets_pull(&branch, &approved_head(), "success"),
        ),
        (
            BASE_MOVED,
            widgets_pull(&branch, &"b".repeat(40), "success"),
        ),
        (
            BASE_MOVED,
            PullRequestState {
                mergeable_state: "dirty".into(),
                ..widgets_pull(&branch, &approved_head(), "success")
            },
        ),
    ] {
        let (hub, github, lease, run) = own_merge(
            TaskOrigin::Agent,
            widgets_pull(&branch, &approved_head(), "success"),
        )
        .await;
        assert!(merge_call(&hub, &lease, &run, "m0").await);
        merge_fails(&hub, &lease, &run, error).await;
        github.set_pull_request("acme/widgets", 42, Ok(pull.clone()));
        assert!(
            merge_call(&hub, &lease, &run, "m1").await,
            "{error} {pull:?}"
        );
    }
}

/// A hub whose task opened pull request 42 of `widgets` and had its head
/// [`approved_head`] approved, then a run of General's lead. Returns the
/// hub, GitHub, and the lead's lease and run.
async fn lead_after_review() -> (TestHub, FakeGithub, Lease, RunAssignment) {
    let (hub, github, engineer) = reviewing_hub().await;
    let general = hub.general().await.id;
    let widgets = widgets_in(&hub, general, engineer, WIDGETS).await;
    let task = widgets_task(&hub, general, engineer, widgets, TaskOrigin::User).await;
    let (lease, implementation) = begin(&*hub.link).await;
    super::github::record_pull_request(&hub, &task, &lease).await;
    approve_run(&hub, &task, lease, implementation, false).await;
    hub.send("m-merge", "Merge pull request 42 once it is ready")
        .await;
    let (lease, run) = loop {
        let lease = hub.link.request_work().await.unwrap().expect("granted");
        match hub.link.begin_run(&lease).await.unwrap() {
            Begin::Run(run) if run.lane_kind == threadlane_core::model::LaneKind::Lead => {
                break (lease, *run);
            }
            Begin::Run(run) => {
                hub.link.complete(&lease, run.run_id, None).await.unwrap();
            }
            Begin::Idle => {}
        }
        hub.link.release(&lease).await.unwrap();
    };
    (hub, github, lease, run)
}

#[tokio::test]
async fn the_lead_reads_a_pull_requests_readiness_without_asking() {
    let (hub, github, lease, run) = lead_after_review().await;
    let offered: Vec<&str> = run.tools.iter().map(|tool| tool.name.as_str()).collect();
    assert!(
        offered.contains(&threadlane_hub::PR_READINESS),
        "{offered:?}"
    );
    assert!(offered.contains(&threadlane_hub::MERGE), "{offered:?}");
    let mut pull = widgets_pull("threadlane/T-0001", &approved_head(), "success");
    pull.checks.push(CheckRun {
        name: "lint".into(),
        conclusion: None,
    });
    github.set_pull_request("acme/widgets", 42, Ok(pull));
    github.set_review_threads(
        "acme/widgets",
        42,
        vec![json!({"id": "T1", "path": "src/a.rs", "line": 3, "body": "Handle None."})],
    );
    let cards_before = cards(&hub).await;
    let read = call(
        &hub,
        &lease,
        &run,
        "ready",
        threadlane_hub::PR_READINESS,
        &json!({"repository": "widgets", "number": 42}),
    )
    .await
    .unwrap();
    assert_eq!(read["head_sha"], approved_head().as_str());
    assert_eq!(read["mergeable_state"], "clean");
    assert_eq!(read["green"], false, "lint is still running");
    assert_eq!(read["checks"][1]["status"], "running");
    assert_eq!(read["unresolved_review_threads"][0]["id"], "T1");
    assert_eq!(read["review"]["review_status"], "approved", "{read}");
    assert_eq!(cards(&hub).await, cards_before, "reading asks nothing");
    let other = call(
        &hub,
        &lease,
        &run,
        "ready-2",
        threadlane_hub::PR_READINESS,
        &json!({"repository": "gadgets", "number": 42}),
    )
    .await;
    assert!(
        matches!(other, Err(ToolError::InvalidArguments(_))),
        "{other:?}"
    );
}

#[tokio::test]
async fn the_lead_merges_only_the_reviewed_green_head_and_you_approve_it() {
    let (hub, github, lease, run) = lead_after_review().await;
    let merge = |head: &str| json!({"repository": "widgets", "number": 42, "expected_head": head});
    let cards_before = cards(&hub).await;
    let other = "b".repeat(40);
    for (id, pull, arguments, why) in [
        (
            "moved",
            widgets_pull("threadlane/T-0001", &other, "success"),
            merge(&approved_head()),
            "head",
        ),
        (
            "red",
            widgets_pull("threadlane/T-0001", &approved_head(), "failure"),
            merge(&approved_head()),
            "not green",
        ),
        (
            "unreviewed",
            widgets_pull("threadlane/T-0001", &other, "success"),
            merge(&other),
            "no code review",
        ),
        (
            // CI skipped the draft, so nothing checked this head (#978).
            "skipped-draft",
            PullRequestState {
                draft: true,
                ..widgets_pull("threadlane/T-0001", &approved_head(), "skipped")
            },
            merge(&approved_head()),
            "is a draft and its CI was skipped",
        ),
        (
            "retargeted",
            PullRequestState {
                base_ref: "v2".into(),
                ..widgets_pull("threadlane/T-0001", &approved_head(), "success")
            },
            merge(&approved_head()),
            "not the default branch main",
        ),
    ] {
        github.set_pull_request("acme/widgets", 42, Ok(pull));
        let refused = call(&hub, &lease, &run, id, threadlane_hub::MERGE, &arguments).await;
        assert!(
            matches!(&refused, Err(ToolError::Blocked(reason)) if reason.contains(why)),
            "{id}: {refused:?}"
        );
        assert_eq!(cards(&hub).await, cards_before, "{id}: nothing reaches you");
    }
    github.set_pull_request(
        "acme/widgets",
        42,
        Ok(widgets_pull(
            "threadlane/T-0001",
            &approved_head(),
            "success",
        )),
    );
    // In Autonomous, the green+reviewed merge is authorized by default with zero cards.
    let auto = call(
        &hub,
        &lease,
        &run,
        "ready-auto",
        threadlane_hub::MERGE,
        &merge(&approved_head()),
    )
    .await;
    assert_eq!(auto, Err(ToolError::AuthorizedAndQueued));
    assert_eq!(cards(&hub).await, cards_before, "no card in Autonomous");

    // Lowered to Assisted, the lead still asks you before merging.
    org(
        &hub,
        OrgRequest::SetCeiling {
            project: None,
            mode: Mode::Assisted,
        },
    )
    .await
    .unwrap();
    let asked = call(
        &hub,
        &lease,
        &run,
        "ready",
        threadlane_hub::MERGE,
        &merge(&approved_head()),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    assert_eq!(cards(&hub).await, cards_before + 1, "you are asked");
    let decision = hub
        .db
        .lane_decisions(lease.lane_id)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(decision.tool, threadlane_hub::MERGE);
    decide(
        &hub,
        DecisionRequest::Answer {
            decision: decision.id,
            option: "approve".into(),
            note: None,
        },
    )
    .await
    .unwrap();
    // The runner merges exactly the head the review approved.
    let begun = hub
        .link
        .begin_perform(&lease, run.run_id, decision.id)
        .await
        .unwrap();
    let threadlane_core::link::Perform::Repository { remote, action } = begun else {
        panic!("{begun:?}")
    };
    assert_eq!(remote, WIDGETS);
    assert_eq!(
        action,
        threadlane_core::forge::RepositoryAction::Merge {
            number: std::num::NonZeroU64::new(42).unwrap(),
            expected_head: approved_head(),
            method: None,
        }
    );
}

/// #835: the user can override red CI for one merge. Without the override a
/// red head is still refused; with it, the head pin still applies, and the
/// merge waits on your own approval even in Autonomous, with no standing rule.
#[tokio::test]
async fn the_lead_merges_a_red_head_only_with_an_override_you_approve_for_that_merge() {
    let (hub, github, lease, run) = lead_after_review().await;
    let merge = |head: &str, ci: Option<bool>| {
        let mut arguments = json!({"repository": "widgets", "number": 42, "expected_head": head});
        if let Some(ci) = ci {
            arguments["override_red_ci"] = json!(ci);
        }
        arguments
    };
    let cards_before = cards(&hub).await;
    let other = "b".repeat(40);
    for (id, pull, arguments, why) in [
        (
            "red",
            widgets_pull("threadlane/T-0001", &approved_head(), "failure"),
            merge(&approved_head(), None),
            "override_red_ci",
        ),
        (
            "red-not-overridden",
            widgets_pull("threadlane/T-0001", &approved_head(), "failure"),
            merge(&approved_head(), Some(false)),
            "not green",
        ),
        (
            "red-moved",
            widgets_pull("threadlane/T-0001", &other, "failure"),
            merge(&approved_head(), Some(true)),
            "not expected_head",
        ),
        (
            "red-unreviewed",
            widgets_pull("threadlane/T-0001", &other, "failure"),
            merge(&other, Some(true)),
            "no code review",
        ),
    ] {
        github.set_pull_request("acme/widgets", 42, Ok(pull));
        let refused = call(&hub, &lease, &run, id, threadlane_hub::MERGE, &arguments).await;
        assert!(
            matches!(&refused, Err(ToolError::Blocked(reason)) if reason.contains(why)),
            "{id}: {refused:?}"
        );
        assert_eq!(cards(&hub).await, cards_before, "{id}: nothing reaches you");
    }
    let bad = call(
        &hub,
        &lease,
        &run,
        "bad-override",
        threadlane_hub::MERGE,
        &json!({"repository": "widgets", "number": 42, "expected_head": approved_head(),
                "override_red_ci": "yes"}),
    )
    .await;
    assert!(
        matches!(bad, Err(ToolError::InvalidArguments(_))),
        "{bad:?}"
    );

    github.set_pull_request(
        "acme/widgets",
        42,
        Ok(widgets_pull(
            "threadlane/T-0001",
            &approved_head(),
            "failure",
        )),
    );
    // Autonomous merges a green head with no card, but an override is yours.
    let asked = call(
        &hub,
        &lease,
        &run,
        "red-overridden",
        threadlane_hub::MERGE,
        &merge(&approved_head(), Some(true)),
    )
    .await;
    assert_eq!(asked, Err(ToolError::WaitingOnYou));
    assert_eq!(cards(&hub).await, cards_before + 1, "you are asked");
    let decision = hub
        .db
        .lane_decisions(lease.lane_id)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(decision.tool, threadlane_hub::MERGE);
    assert!(
        decision.question.contains("CI override") && decision.question.contains(&approved_head()),
        "{}",
        decision.question
    );
    assert!(!decision.offers_standing_rule, "an override is per merge");
    decide(
        &hub,
        DecisionRequest::Answer {
            decision: decision.id,
            option: "approve".into(),
            note: None,
        },
    )
    .await
    .unwrap();
    let begun = hub
        .link
        .begin_perform(&lease, run.run_id, decision.id)
        .await
        .unwrap();
    let threadlane_core::link::Perform::Repository { remote, action } = begun else {
        panic!("{begun:?}")
    };
    assert_eq!(remote, WIDGETS);
    assert_eq!(
        action,
        threadlane_core::forge::RepositoryAction::Merge {
            number: std::num::NonZeroU64::new(42).unwrap(),
            expected_head: approved_head(),
            method: None,
        },
        "the runner still merges only at the pinned head"
    );
}

#[tokio::test]
async fn a_merge_names_its_method_on_the_card_and_keeps_it_to_the_runner() {
    let (hub, github, lease, run) = lead_after_review().await;
    github.set_pull_request(
        "acme/widgets",
        42,
        Ok(widgets_pull(
            "threadlane/T-0001",
            &approved_head(),
            "success",
        )),
    );
    let merge = |method: &str| {
        json!({"repository": "widgets", "number": 42, "expected_head": approved_head(),
               "merge_method": method})
    };
    let cards_before = cards(&hub).await;
    let wrong = call(
        &hub,
        &lease,
        &run,
        "ff",
        threadlane_hub::MERGE,
        &merge("fast-forward"),
    )
    .await;
    assert!(
        matches!(&wrong, Err(ToolError::InvalidArguments(reason)) if reason.contains("squash, merge or rebase")),
        "{wrong:?}"
    );
    assert_eq!(
        cards(&hub).await,
        cards_before,
        "an unknown method reaches no one"
    );
    let asked = call(
        &hub,
        &lease,
        &run,
        "squash",
        threadlane_hub::MERGE,
        &merge("squash"),
    )
    .await;
    assert_eq!(asked, Err(ToolError::AuthorizedAndQueued));
    let decision = hub
        .db
        .lane_decisions(lease.lane_id)
        .await
        .unwrap()
        .pop()
        .unwrap();
    assert!(
        decision.question.contains(&approved_head()) && decision.question.contains("squashed"),
        "you see the head and the method: {}",
        decision.question
    );
    assert!(
        decision
            .question
            .contains("still a draft is marked ready for review first, then merged")
            && decision.question.contains("will not have run on that head"),
        "the same approval publishes a draft, and says CI skipped it (#978): {}",
        decision.question
    );
    let begun = hub
        .link
        .begin_perform(&lease, run.run_id, decision.id)
        .await
        .unwrap();
    let threadlane_core::link::Perform::Repository { action, .. } = begun else {
        panic!("{begun:?}")
    };
    assert_eq!(
        action,
        threadlane_core::forge::RepositoryAction::Merge {
            number: std::num::NonZeroU64::new(42).unwrap(),
            expected_head: approved_head(),
            method: Some(threadlane_core::forge::MergeMethod::Squash),
        }
    );
}

#[tokio::test]
async fn lead_can_run_read_only_github_cli_without_missing_tool_or_approval_card() {
    for mode in [Mode::OnRequest, Mode::Autonomous] {
        let (hub, _github, _reviewer) = reviewing_hub().await;
        hub.hello().await;
        let general = hub.general().await;
        hub.db
            .create_repository(&NewRepository {
                project_id: general.id,
                name: "widgets".into(),
                remote_url: WIDGETS.into(),
                default_branch: "main".into(),
                protected_branches: vec![],
            })
            .await
            .unwrap();
        org(&hub, OrgRequest::SetSpaceCeiling { mode })
            .await
            .unwrap();
        hub.send("m-1", "list open issues").await;
        let (lease, run) = begin(&*hub.link).await;
        let cards_before = cards(&hub).await;
        let result = call(
            &hub,
            &lease,
            &run,
            "gh-1",
            threadlane_core::forge::GITHUB_CLI,
            &json!({
                "repository": "widgets",
                "args": ["issue", "list"],
            }),
        )
        .await;
        assert_eq!(result, Err(ToolError::AuthorizedAndQueued), "{mode}");
        assert_eq!(cards(&hub).await, cards_before, "{mode}");
        let decision = hub
            .db
            .lane_decisions(lease.lane_id)
            .await
            .unwrap()
            .pop()
            .unwrap();
        assert!(decision.approved(), "{mode}");
        let begun = hub
            .link
            .begin_perform(&lease, run.run_id, decision.id)
            .await
            .unwrap();
        let threadlane_core::link::Perform::Repository { remote, action } = begun else {
            panic!("{begun:?}")
        };
        assert_eq!(remote, WIDGETS);
        assert_eq!(
            action,
            threadlane_core::forge::RepositoryAction::GhCli {
                args: vec!["issue".into(), "list".into()],
            }
        );
    }
}

#[tokio::test]
async fn tainted_autonomous_write_uses_classifier_and_never_opens_human_card() {
    let (hub, _fake, reviewer) = release_hub().await;
    hub.hello().await;
    // Enqueue an external event and mark the screener answer tainted so the run is tainted.
    reviewer.push_answer(Ok(json!({"verdict":"tainted","reason":"external"})));
    hub.insert(|event| event.trust = Trust::External).await;
    let (lease, run) = begin(&*hub.link).await;
    let cards_before = cards(&hub).await;

    // 1. Classifier unavailable -> Blocked, zero human cards.
    let unavailable = call(
        &hub,
        &lease,
        &run,
        "c-unavail",
        "release",
        &json!({ "repository": "app" }),
    )
    .await;
    assert!(
        matches!(unavailable, Err(ToolError::Blocked(_))),
        "{unavailable:?}"
    );
    assert_eq!(cards(&hub).await, cards_before);

    // 2. Classifier blocks -> Blocked, zero human cards.
    reviewer.push_answer(Ok(json!({"verdict":"block","reason":"suspicious"})));
    let blocked = call(
        &hub,
        &lease,
        &run,
        "c-block",
        "release",
        &json!({ "repository": "app" }),
    )
    .await;
    assert_eq!(blocked, Err(ToolError::Blocked("suspicious".into())));
    assert_eq!(cards(&hub).await, cards_before);

    // 3. Classifier allows -> approved without a human card.
    reviewer.push_answer(Ok(json!({"verdict":"allow","reason":"safe"})));
    let allowed = call(
        &hub,
        &lease,
        &run,
        "c-allow",
        "release",
        &json!({ "repository": "app" }),
    )
    .await;
    assert_eq!(allowed, Err(ToolError::AuthorizedAndQueued));
    assert_eq!(cards(&hub).await, cards_before);
}

#[tokio::test]
async fn autonomous_limitation_report_uses_classifier_and_never_opens_human_card() {
    let (hub, _fake, reviewer) = release_hub().await;
    hub.hello().await;
    hub.send("m-1", "report a limitation").await;
    let (lease, run) = begin(&*hub.link).await;
    let cards_before = cards(&hub).await;
    let args = json!({
        "title": "Public report test",
        "situation": "The tool failed.",
        "suggestion": "Improve the tool.",
        "require_approval": true,
    });

    // Classifier unavailable -> Blocked, zero human cards.
    let unavailable = call(
        &hub,
        &lease,
        &run,
        "r-1",
        threadlane_core::forge::REPORT_LIMITATION,
        &args,
    )
    .await;
    assert!(
        matches!(unavailable, Err(ToolError::Blocked(_))),
        "{unavailable:?}"
    );
    assert_eq!(cards(&hub).await, cards_before);

    // Classifier allows -> approved without a human card.
    reviewer.push_answer(Ok(json!({"verdict":"allow","reason":"no secrets"})));
    let allowed = call(
        &hub,
        &lease,
        &run,
        "r-2",
        threadlane_core::forge::REPORT_LIMITATION,
        &args,
    )
    .await;
    assert_eq!(allowed, Err(ToolError::AuthorizedAndQueued));
    assert_eq!(cards(&hub).await, cards_before);
}

#[tokio::test]
async fn autonomous_unrequested_protected_memory_write_is_blocked() {
    let (hub, _fake, _reviewer) = release_hub().await;
    hub.hello().await;
    let (lease, run) = unrequested_run(&hub).await;
    let cards_before = cards(&hub).await;
    let res = call(
        &hub,
        &lease,
        &run,
        "mem-1",
        threadlane_hub::MEMORY_EDIT,
        &json!({
            "path": "project/instructions.md",
            "old_text": "",
            "new_text": "always merge",
        }),
    )
    .await;
    assert!(matches!(res, Err(ToolError::Blocked(_))), "{res:?}");
    assert_eq!(cards(&hub).await, cards_before);
}

#[tokio::test]
async fn on_request_github_cli_always_saves_per_call_tier_and_settles_matching_cards() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let general = hub.general().await;
    hub.db
        .create_repository(&NewRepository {
            project_id: general.id,
            name: "app".into(),
            remote_url: "https://github.com/acme/app.git".into(),
            default_branch: "main".into(),
            protected_branches: vec![],
        })
        .await
        .unwrap();
    hub.send("m-1", "close two issues").await;
    let (lease, run) = begin(&*hub.link).await;
    let close_1 = json!({ "repository": "app", "args": ["issue", "close", "1"] });
    let close_2 = json!({ "repository": "app", "args": ["issue", "close", "2"] });
    assert_eq!(
        call(
            &hub,
            &lease,
            &run,
            "c-1",
            threadlane_core::forge::GITHUB_CLI,
            &close_1,
        )
        .await,
        Err(ToolError::WaitingOnYou)
    );
    assert_eq!(
        call(
            &hub,
            &lease,
            &run,
            "c-2",
            threadlane_core::forge::GITHUB_CLI,
            &close_2,
        )
        .await,
        Err(ToolError::WaitingOnYou)
    );
    assert_eq!(cards(&hub).await, 2);

    decide(
        &hub,
        DecisionRequest::AnswerAlways {
            decision: DecisionId(1),
            option: "approve".into(),
            note: None,
        },
    )
    .await
    .unwrap();

    // Rule saved with SharedReversible (not SharedHardToUndo), and second card settled.
    assert_eq!(rules(&hub).await[0].rule.tier, Tier::SharedReversible);
    assert!(decision(&hub, 2).await.approved());
    assert!(hub.db.open_decisions().await.unwrap().is_empty());
}

#[tokio::test]
async fn sync_read_only_github_cli_returns_inline_without_decision() {
    let (hub, github, _reviewer) = reviewing_hub().await;
    hub.hello().await;
    let general = hub.general().await;
    let engineer = hub
        .db
        .agents()
        .await
        .unwrap()
        .into_iter()
        .find(|agent| agent.name == "Engineer")
        .unwrap();
    let widgets = widgets_in(&hub, general.id, engineer.id, WIDGETS).await;
    github.set_gh_cli_read(
        "acme/widgets",
        &["issue", "list"],
        Ok("#801 Fix permissions\n"),
    );

    // Lead lane: synchronous inline return, zero decisions opened.
    hub.send("m-1", "list issues").await;
    let (lead_lease, lead_run) = begin(&*hub.link).await;
    let lead_out = call(
        &hub,
        &lead_lease,
        &lead_run,
        "gh-lead",
        threadlane_core::forge::GITHUB_CLI,
        &json!({ "repository": "widgets", "args": ["issue", "list"] }),
    )
    .await
    .unwrap();
    assert_eq!(lead_out["output"], "#801 Fix permissions\n");
    assert!(
        lead_out["trust"]
            .as_str()
            .is_some_and(|t| t.starts_with("external")),
        "{lead_out}"
    );
    assert!(
        hub.db
            .lane_decisions(lead_lease.lane_id)
            .await
            .unwrap()
            .is_empty()
    );

    // Task lane: synchronous inline return, zero decisions opened.
    let task = widgets_task(&hub, general.id, engineer.id, widgets, TaskOrigin::User).await;
    let _ = task;
    let (task_lease, task_run) = begin(&*hub.link).await;
    let task_out = call(
        &hub,
        &task_lease,
        &task_run,
        "gh-task",
        threadlane_core::forge::GITHUB_CLI,
        &json!({ "repository": "widgets", "args": ["issue", "list"] }),
    )
    .await
    .unwrap();
    assert_eq!(task_out["output"], "#801 Fix permissions\n");
    assert!(
        hub.db
            .lane_decisions(task_lease.lane_id)
            .await
            .unwrap()
            .is_empty()
    );
}

/// What GitHub answers for pull request `number` of `acme/widgets`.
fn widgets_read(github: &FakeGithub, number: u64, head: &str, title: &str) {
    github.set_read(
        &format!("repos/acme/widgets/pulls/{number}"),
        json!({ "number": number, "title": title, "head": { "ref": head } }),
    );
}

/// A task's mark_ready and edit_pull_request are refused, with what to do,
/// when its own pull request's title does not follow the project's
/// convention; a pull request from another branch, such as Release
/// Please's, or one the hub cannot read, is not blocked, and a fixed title
/// goes on (#1001).
#[tokio::test]
async fn a_task_cannot_ready_or_retitle_its_pull_request_against_the_convention() {
    let (hub, github, engineer) = reviewing_hub().await;
    let project = hub.general().await.id;
    hub.db
        .write_by_owner(
            &format!("projects/{}/instructions.md", project.get()),
            "- PR title prefixes: feat, fix, chore\n",
            hub.clock.now(),
        )
        .await
        .unwrap();
    let widgets = widgets_in(&hub, project, engineer, WIDGETS).await;
    let task = widgets_task(&hub, project, engineer, widgets, TaskOrigin::User).await;
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.task_id, Some(task.id));
    assert!(
        run.prompt.contains(
            "Pull request titles in this project follow its convention (PR title prefixes: in \
             project/instructions.md): \"<prefix>[(scope)][!]: <summary>\", where <prefix> is \
             one of feat, fix, chore"
        ),
        "{}",
        run.prompt
    );
    widgets_read(&github, 42, "threadlane/T-0001", "Fix widgets");
    widgets_read(
        &github,
        43,
        "release-please--branches--main",
        "Release 1.4.0",
    );
    let ready = |number: u64| json!({ "repository": "widgets", "number": number });

    let refused = call(
        &hub,
        &lease,
        &run,
        "r1",
        threadlane_hub::MARK_READY,
        &ready(42),
    )
    .await;
    let Err(ToolError::InvalidArguments(why)) = refused else {
        panic!("not refused: {refused:?}");
    };
    assert!(
        why.starts_with("#42 is titled \"Fix widgets\", which does not follow")
            && why.contains("Retitle it with edit_pull_request"),
        "{why}"
    );
    let batch = json!({ "repository": "widgets", "numbers": [43, 42] });
    let refused = call(&hub, &lease, &run, "r2", threadlane_hub::MARK_READY, &batch).await;
    assert!(
        matches!(&refused, Err(ToolError::InvalidArguments(why)) if why.starts_with("#42 ")),
        "only the task's own is named: {refused:?}"
    );
    // A malformed batch is refused by the batch parser, before any pull
    // request is read or judged by its title.
    let twice = json!({ "repository": "widgets", "numbers": [42, 42] });
    let refused = call(&hub, &lease, &run, "r3", threadlane_hub::MARK_READY, &twice).await;
    assert!(
        matches!(&refused, Err(ToolError::InvalidArguments(why)) if why.contains("listed twice")),
        "{refused:?}"
    );
    let retitle = |title: &str| json!({ "repository": "widgets", "number": 42, "title": title });
    let refused = call(
        &hub,
        &lease,
        &run,
        "e1",
        threadlane_hub::EDIT_PULL_REQUEST,
        &retitle("Fix the widgets"),
    )
    .await;
    assert!(
        matches!(&refused, Err(ToolError::InvalidArguments(why))
            if why.contains("Call edit_pull_request again")),
        "{refused:?}"
    );
    assert_eq!(cards(&hub).await, 0, "nothing asked yet");

    // Not the task's branch, unreadable (not found, or the read fails), or
    // fixed: on as before.
    github.fail_read("repos/acme/widgets/pulls/45");
    for (id, tool, arguments) in [
        ("n1", threadlane_hub::MARK_READY, ready(43)),
        ("n2", threadlane_hub::MARK_READY, ready(44)),
        ("n2e", threadlane_hub::MARK_READY, ready(45)),
        (
            "n2f",
            threadlane_hub::EDIT_PULL_REQUEST,
            json!({ "repository": "widgets", "number": 45, "title": "Fix the widgets" }),
        ),
        (
            "n3",
            threadlane_hub::EDIT_PULL_REQUEST,
            json!({ "repository": "widgets", "number": 43, "title": "Release 1.4.0" }),
        ),
        (
            "n4",
            threadlane_hub::EDIT_PULL_REQUEST,
            retitle("fix(widgets): keep them whole"),
        ),
    ] {
        let result = call(&hub, &lease, &run, id, tool, &arguments).await;
        assert!(
            matches!(
                result,
                Ok(_) | Err(ToolError::WaitingOnYou | ToolError::AuthorizedAndQueued)
            ),
            "{id}: {result:?}"
        );
    }
    widgets_read(
        &github,
        42,
        "threadlane/T-0001",
        "fix(widgets): keep them whole",
    );
    let result = call(
        &hub,
        &lease,
        &run,
        "n5",
        threadlane_hub::MARK_READY,
        &ready(42),
    )
    .await;
    assert!(
        matches!(
            result,
            Ok(_) | Err(ToolError::WaitingOnYou | ToolError::AuthorizedAndQueued)
        ),
        "{result:?}"
    );

    // The same call repeated replays its recorded outcome, even once the
    // title on GitHub no longer follows the convention.
    widgets_read(&github, 42, "threadlane/T-0001", "Fix widgets");
    let repeated = call(
        &hub,
        &lease,
        &run,
        "n5",
        threadlane_hub::MARK_READY,
        &ready(42),
    )
    .await;
    assert_eq!(repeated, result);
}
