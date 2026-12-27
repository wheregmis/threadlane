//! Tasks at the hub: the task tools, each lane kind's tools, eligibility and
//! limits, and the run cycle of a task lane (docs/milestone-3.md §2).

use serde_json::{Value as Json, json};
use threadlane_core::backend::NativeSession;
use threadlane_core::client::{ApiError, TaskReply, TaskRequest};
use threadlane_core::forge::REPORT_LIMITATION;
use threadlane_core::ids::{AgentId, TaskId};
use threadlane_core::link::{Begin, RunAssignment, RunFailure};
use threadlane_core::model::{
    EventKind, EventStatus, JournalEntry, LaneKind, Lease, Mode, NewAgent, NewBinding, NewTask,
    RunOutcome, Task, TaskOrigin, TaskStatus, Trust,
};
use threadlane_core::runtime::NoHooks;
use threadlane_core::store::{
    InboxStore, OrgStore, OutboxStore, SessionStore, TaskStore, TaskUpdate, TaskWake,
};
use threadlane_core::time::Clock;
use threadlane_core::tools::ToolError;
use threadlane_hub::{
    ASK_PROJECT_LEAD, ASK_USER, CANCEL_TIMER, CREATE_SCHEDULE, LIST_TIMERS, SET_FOLLOW_UP,
};
use threadlane_hub::{
    CANCEL_TASK, CREATE_TASK, ENDED_REASON, FINISH_TASK, LIST_TASKS, MEMORY_CREATE, MEMORY_DELETE,
    MEMORY_EDIT, MEMORY_RENAME, MEMORY_VIEW, OFF_REASON, OPEN_PULL_REQUEST, PUBLISH_BRANCH,
    RETRY_TASK, SEND_MESSAGE, SKIP_REASON, STAY_SILENT, TASK_RULES, UPDATE_TASK,
};

use crate::common::{PAST_LEASE, TestHub, begin, report_with, usable_report};

#[tokio::test]
async fn independent_review_sends_changes_back_and_completes_the_same_task() {
    let hub = TestHub::with(
        threadlane_hub::HubSettings {
            reviewer: Some("Reviewer".into()),
            ..Default::default()
        },
        std::sync::Arc::new(NoHooks),
    )
    .await;
    hub.hello().await;
    let engineer = engineer(&hub, 1).await;
    let mut settings = hub.db.space().await.unwrap();
    settings.mode_ceiling = Mode::Assisted;
    hub.db.update_space(&settings).await.unwrap();
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    let project = hub.general().await;
    let engineer_binding = hub
        .db
        .bindings(project.id)
        .await
        .unwrap()
        .into_iter()
        .find(|binding| binding.agent_id == engineer)
        .unwrap();
    hub.db
        .set_binding_mode(engineer_binding.id, Some(Mode::Assisted))
        .await
        .unwrap();
    let widgets = hub
        .db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: project.id,
            name: "widgets".into(),
            remote_url: "https://github.com/acme/widgets.git".into(),
            default_branch: "main".into(),
            protected_branches: vec![],
        })
        .await
        .unwrap();
    let created = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: project.id,
                agent_id: engineer,
                title: "Draft report".into(),
                goal: "Draft a report with totals".into(),
                repositories: vec![widgets.id],
                parent_task_id: None,
                depends_on: vec![],
                origin: TaskOrigin::Agent,
                status: TaskStatus::Queued,
                priority: 0,
                created_by_call: None,
                created_at: hub.clock.now(),
                playbooks: Vec::new(),
            },
        )
        .await
        .unwrap();
    let id = created.id;
    let reference = threadlane_core::reference::ReferenceLink {
        name: "Runbook".into(),
        url: "https://wiki.example.com/runbook".into(),
    };
    hub.db
        .set_reference_links(project.id, &[], std::slice::from_ref(&reference))
        .await
        .unwrap();
    let (lease, implementation) = begin(&*hub.link).await;
    assert!(implementation.prompt.contains(&reference.url));
    assert!(
        call(
            &hub,
            &lease,
            &implementation,
            "self-review",
            "finish_review",
            json!({"verdict":"approved","feedback":"Self-approved","checks":"rerun"})
        )
        .await
        .is_err()
    );
    // The review is posted on the pull request the task pushed onto, too.
    super::github::record_updated_pull_request(&hub, &created, &lease).await;
    write_progress(&hub, &lease, &implementation, &id.to_string()).await;
    call(
        &hub,
        &lease,
        &implementation,
        "submit",
        FINISH_TASK,
        json!({"summary":"First draft","merge":[{"repository":"widgets","branch":"main","base":"main","conflicts":[],"revision":"a".repeat(40)}]}),
    )
    .await
    .unwrap();
    hub.link
        .complete(&lease, implementation.run_id, None)
        .await
        .unwrap();
    assert_eq!(
        task(&hub, &id.to_string()).await.status,
        TaskStatus::InReview
    );
    assert!(task_results(&hub).await.is_empty());
    let target = |number, digit: &str| {
        threadlane_store::PrReviewHead::new(&widgets, number, &digit.repeat(40)).unwrap()
    };
    let pending = hub
        .db
        .pr_review_status(project.id, &target(42, "a"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!((pending.task, pending.state.as_str()), (id, "in_progress"));
    assert!(pending.feedback.is_none());

    let Begin::Run(review) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("review never started")
    };
    assert_eq!(review.task_id, Some(id));
    assert_eq!(review.agent_name, "Reviewer");
    // Reference links are for the task's own runs (#886).
    assert!(!review.prompt.contains(&reference.url));
    assert_eq!(
        review.review.as_ref().unwrap().submission,
        implementation.run_id
    );
    assert!(matches!(review.native_session, NativeSession::Start { .. }));
    assert!(
        call(&hub, &lease, &review, "publish", PUBLISH_BRANCH, json!({}))
            .await
            .is_err()
    );
    // The reviewer sees the approval state the task acted on (#682).
    let status = call(
        &hub,
        &lease,
        &review,
        "status",
        threadlane_hub::PR_REVIEW_STATUS,
        json!({"repository": "widgets", "number": 42, "head": "a".repeat(40)}),
    )
    .await
    .unwrap();
    assert_eq!(status["review_status"], "in_progress", "{status}");
    // The reviewer has the task lane's memory tools (#610, #623).
    for tool in [
        MEMORY_VIEW,
        MEMORY_CREATE,
        MEMORY_EDIT,
        MEMORY_DELETE,
        MEMORY_RENAME,
    ] {
        assert!(review.tools.iter().any(|offered| offered.name == tool));
    }
    let progress = format!("project/tasks/{id}.md");
    let viewed = call(
        &hub,
        &lease,
        &review,
        "view",
        MEMORY_VIEW,
        json!({"path": progress}),
    )
    .await
    .unwrap();
    assert_eq!(viewed["content"], format!("# {id}\nDone."));
    let listed = call(
        &hub,
        &lease,
        &review,
        "list",
        MEMORY_VIEW,
        json!({"path": "project/tasks"}),
    )
    .await
    .unwrap();
    assert!(
        listed["files"]
            .as_array()
            .unwrap()
            .contains(&json!(progress))
    );
    // It writes project notes and the reviewed task's progress file, and no
    // other task's.
    call(
        &hub,
        &lease,
        &review,
        "note",
        MEMORY_CREATE,
        json!({"path": "project/notes/review.md", "content": "# Review\nWhat the review found.\n"}),
    )
    .await
    .unwrap();
    call(
        &hub,
        &lease,
        &review,
        "edit",
        MEMORY_EDIT,
        json!({"path": progress, "old_text": "Done.", "new_text": "Done. Reviewed."}),
    )
    .await
    .unwrap();
    assert!(matches!(
        call(
            &hub,
            &lease,
            &review,
            "other",
            MEMORY_CREATE,
            json!({"path": "project/tasks/T-9999.md", "content": "# T-9999\nx\n"}),
        )
        .await,
        Err(ToolError::InvalidArguments(_))
    ));
    // A verdict must say whether the checks were rerun or taken from the submission.
    for checks in [json!(null), json!("trusted")] {
        assert!(
            call(
                &hub,
                &lease,
                &review,
                &format!("no-checks-{checks}"),
                "finish_review",
                json!({"verdict":"approved","feedback":"Fine","checks":checks}),
            )
            .await
            .is_err()
        );
    }
    call(
        &hub,
        &lease,
        &review,
        "feedback",
        "finish_review",
        json!({"verdict":"changes_requested","feedback":"Include the totals","checks":"from_submission"}),
    )
    .await
    .unwrap();
    hub.link
        .complete(&lease, review.run_id, None)
        .await
        .unwrap();
    assert_eq!(task(&hub, &id.to_string()).await.status, TaskStatus::Queued);
    assert_eq!(tasks(&hub).await.len(), 1);

    let Begin::Run(fix) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("Engineer did not get findings")
    };
    assert_eq!(fix.task_id, Some(id));
    assert_eq!(fix.agent_name, "Engineer");
    assert!(fix.prompt.contains("Include the totals"));
    call(
        &hub,
        &lease,
        &fix,
        "submit",
        FINISH_TASK,
        json!({"summary":"Includes the totals","merge":[{"repository":"widgets","branch":"main","base":"main","conflicts":[],"revision":"b".repeat(40)}]}),
    )
    .await
    .unwrap();
    hub.link.complete(&lease, fix.run_id, None).await.unwrap();
    let Begin::Run(final_review) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("second review never started")
    };
    assert_eq!(final_review.review.as_ref().unwrap().submission, fix.run_id);
    assert!(
        final_review
            .prompt
            .split_once("review round 2")
            .is_some_and(|(_, earlier)| earlier.contains("Include the totals")),
        "a later round is told what the earlier one asked for"
    );
    call(
        &hub,
        &lease,
        &final_review,
        "approval",
        "finish_review",
        json!({"verdict":"approved","feedback":"Totals match","checks":"rerun"}),
    )
    .await
    .unwrap();
    hub.link
        .complete(&lease, final_review.run_id, None)
        .await
        .unwrap();
    let completed = tasks(&hub).await;
    assert_eq!(completed.len(), 1);
    assert_eq!(completed[0].id, id);
    assert_eq!(completed[0].status, TaskStatus::Done);
    assert_eq!(
        completed[0].result.as_ref().unwrap()["review"]["feedback"],
        "Checks: rerun independently in the review checkout.\n\nTotals match"
    );
    assert_eq!(task_results(&hub).await.len(), 1);
    let deliveries = hub.db.pending_github_reviews().await.unwrap();
    assert_eq!(deliveries.len(), 2);
    for (delivery, (sha, verdict, feedback)) in deliveries.iter().zip([
        (
            "a",
            "Changes requested",
            "Checks: not rerun; taken from the submission.\n\nInclude the totals",
        ),
        (
            "b",
            "Approved",
            "Checks: rerun independently in the review checkout.\n\nTotals match",
        ),
    ]) {
        assert_eq!(delivery.pull_url, "https://github.com/acme/widgets/pull/42");
        assert_eq!(delivery.revision, sha.repeat(40));
        assert_eq!(
            delivery.body,
            format!(
                "**{verdict}**\n\nReviewed at `{}`.\n\n{feedback}\n\n🤖 Reviewed by Threadlane (Reviewer, {id})",
                sha.repeat(8)
            )
        );
        hub.db.delivered_github_review(delivery).await.unwrap();
    }
    assert!(hub.db.pending_github_reviews().await.unwrap().is_empty());
    for (digit, verdict) in [("a", "changes_requested"), ("b", "approved")] {
        let recorded = hub
            .db
            .pr_review_status(project.id, &target(42, digit))
            .await
            .unwrap()
            .unwrap();
        assert_eq!((recorded.task, recorded.state.as_str()), (id, verdict));
    }
    for unmatched in [target(43, "b"), target(42, "c")] {
        assert!(
            hub.db
                .pr_review_status(project.id, &unmatched)
                .await
                .unwrap()
                .is_none()
        );
    }
    let history = hub.db.task_reviews(id).await.unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].reviewer, reviewer.id);
    assert_eq!(
        history[0].feedback.as_deref(),
        Some("Checks: not rerun; taken from the submission.\n\nInclude the totals")
    );
    assert_eq!(
        history[1].feedback.as_deref(),
        Some("Checks: rerun independently in the review checkout.\n\nTotals match")
    );
}

#[tokio::test]
async fn another_tasks_lane_sees_a_task_review_approval_under_any_registration_of_the_remote() {
    // #664, #666: two registrations of one GitHub repository must resolve to the same verdict.
    let hub = TestHub::with(
        threadlane_hub::HubSettings {
            reviewer: Some("Reviewer".into()),
            ..Default::default()
        },
        std::sync::Arc::new(NoHooks),
    )
    .await;
    hub.hello().await;
    let engineer = engineer(&hub, 1).await;
    hub.db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    let project = hub.general().await;
    let register = |name: &str, remote: &str| threadlane_core::model::NewRepository {
        project_id: project.id,
        name: name.into(),
        remote_url: remote.into(),
        default_branch: "main".into(),
        protected_branches: vec![],
    };
    let widgets = hub
        .db
        .create_repository(&register("widgets", "https://github.com/acme/widgets.git"))
        .await
        .unwrap();
    let mirror = hub
        .db
        .create_repository(&register("widgets-main", "git@github.com:Acme/Widgets.git"))
        .await
        .unwrap();
    let new_task = |title: &str, repository| NewTask {
        project_id: project.id,
        agent_id: engineer,
        title: title.into(),
        goal: title.into(),
        repositories: vec![repository],
        parent_task_id: None,
        depends_on: vec![],
        origin: TaskOrigin::User,
        status: TaskStatus::Queued,
        priority: 0,
        created_by_call: None,
        created_at: hub.clock.now(),
        playbooks: Vec::new(),
    };
    let a = hub
        .db
        .create_task(None, &new_task("Fix widgets", widgets.id))
        .await
        .unwrap();
    let head = "a".repeat(40);
    let (lease, implementation) = begin(&*hub.link).await;
    super::github::record_updated_pull_request(&hub, &a, &lease).await;
    write_progress(&hub, &lease, &implementation, &a.id.to_string()).await;
    call(
        &hub,
        &lease,
        &implementation,
        "submit",
        FINISH_TASK,
        json!({"summary":"Fixed","merge":[{"repository":"widgets","branch":"main","base":"main","conflicts":[],"revision":head}]}),
    )
    .await
    .unwrap();
    hub.link
        .complete(&lease, implementation.run_id, None)
        .await
        .unwrap();
    let Begin::Run(review) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("review never started")
    };
    assert!(
        call(
            &hub,
            &lease,
            &review,
            "partial-no-note",
            "finish_review",
            json!({"verdict":"approved","feedback":"Looks right","checks":"partial"}),
        )
        .await
        .is_err()
    );
    call(
        &hub,
        &lease,
        &review,
        "approval",
        "finish_review",
        json!({"verdict":"approved","feedback":"Looks right","checks":"not_applicable","checks_note":"Reran the issue query"}),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &review).await;
    let done = task(&hub, &a.id.to_string()).await;
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(
        done.result.as_ref().unwrap()["review"]["feedback"],
        "Checks: not applicable (no code checks); verified: Reran the issue query\n\nLooks right"
    );

    let b = hub
        .db
        .create_task(None, &new_task("Merge widgets", mirror.id))
        .await
        .unwrap();
    // The lead lane may be granted first, for A's result.
    let (lease, merge) = loop {
        let lease = hub.link.request_work().await.unwrap().expect("granted");
        match hub.link.begin_run(&lease).await.unwrap() {
            Begin::Run(run) if run.task_id == Some(b.id) => break (lease, *run),
            Begin::Run(run) => {
                finish_run(&hub, &lease, &run).await;
            }
            Begin::Idle => hub.link.release(&lease).await.unwrap(),
        }
    };
    for name in ["widgets-main", "widgets"] {
        let status = call(
            &hub,
            &lease,
            &merge,
            name,
            threadlane_hub::PR_REVIEW_STATUS,
            json!({"repository":name,"number":42,"head":head}),
        )
        .await
        .unwrap();
        assert_eq!(status["review_status"], "approved", "{name}: {status}");
        assert_eq!(status["task_id"], a.id.to_string());
        assert_eq!(
            status["feedback"],
            "Checks: not applicable (no code checks); verified: Reran the issue query\n\nLooks right"
        );
        assert_eq!(
            status["pull_request"],
            "https://github.com/acme/widgets/pull/42"
        );
        assert_eq!(status["head"], head.as_str());
    }
    let unreviewed = call(
        &hub,
        &lease,
        &merge,
        "other-head",
        threadlane_hub::PR_REVIEW_STATUS,
        json!({"repository":"widgets-main","number":42,"head":"b".repeat(40)}),
    )
    .await
    .unwrap();
    assert_eq!(unreviewed["review_status"], "unreviewed");
    assert_eq!(
        unreviewed["pull_request"],
        "https://github.com/acme/widgets/pull/42"
    );
}

/// #808: a task that changed only memory notes is reviewed from those notes,
/// not from a checkout of the repository it happened to have attached.
#[tokio::test]
async fn a_notes_only_submission_is_reviewed_from_its_notes_without_a_checkout() {
    use threadlane_core::store::MemoryStore as _;
    let hub = TestHub::with(
        threadlane_hub::HubSettings {
            reviewer: Some("Reviewer".into()),
            ..Default::default()
        },
        std::sync::Arc::new(NoHooks),
    )
    .await;
    hub.hello().await;
    let engineer = engineer(&hub, 1).await;
    hub.db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    let project = hub.general().await;
    let widgets = hub
        .db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: project.id,
            name: "widgets".into(),
            remote_url: "https://github.com/acme/widgets.git".into(),
            default_branch: "main".into(),
            protected_branches: vec![],
        })
        .await
        .unwrap();
    let guide = format!("projects/{}/notes/guide.md", project.id.get());
    hub.db
        .write_by_owner(
            &guide,
            "# Guide\nHow to run checks.\nRun them all.\n",
            hub.clock.now(),
        )
        .await
        .unwrap();
    let a = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: project.id,
                agent_id: engineer,
                title: "Record the check procedure".into(),
                goal: "Update the guide".into(),
                repositories: vec![widgets.id],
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
    let (lease, implementation) = begin(&*hub.link).await;
    assert_eq!(implementation.repositories, std::slice::from_ref(&widgets));
    write_progress(&hub, &lease, &implementation, &a.id.to_string()).await;
    call(
        &hub,
        &lease,
        &implementation,
        "note",
        MEMORY_CREATE,
        json!({"path":"project/notes/guide.md","content":"# Guide\nHow to run checks.\nRun them one package at a time.\n"}),
    )
    .await
    .unwrap();
    let base = "b".repeat(40);
    let submitted = call(
        &hub,
        &lease,
        &implementation,
        "submit",
        FINISH_TASK,
        json!({"summary":"Updated the guide","merge":[{"repository":"widgets","branch":"main","base":base,"conflicts":[],"revision":base,"unchanged":true}]}),
    )
    .await
    .unwrap();
    assert_eq!(submitted["submitted_for_review"], true, "{submitted}");
    hub.link
        .complete(&lease, implementation.run_id, None)
        .await
        .unwrap();

    let Begin::Run(review) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("review never started")
    };
    let pending = review.review.as_ref().expect("a review run");
    assert!(pending.revisions.is_empty(), "{:?}", pending.revisions);
    assert!(
        review.repositories.is_empty(),
        "the unchanged repository gets no checkout: {:?}",
        review.repositories
    );
    let prompt = &review.prompt;
    assert!(prompt.contains("It changed no repository"), "{prompt}");
    assert!(prompt.contains("checks set to not_applicable"), "{prompt}");
    assert!(
        !prompt.contains("detached at the submitted commits"),
        "{prompt}"
    );
    assert!(
        prompt.contains(
            "--- project/notes/guide.md (edited)\n@@ line 3\n-Run them all.\n+Run them one package at a time.\n"
        ),
        "{prompt}"
    );
    assert!(!prompt.contains("--- project/tasks/"), "{prompt}");
    assert!(!prompt.contains("INDEX.md ("), "{prompt}");
}

#[tokio::test]
async fn with_no_reviewer_named_the_projects_reviewer_agent_reviews() {
    let hub = TestHub::with(Default::default(), std::sync::Arc::new(NoHooks)).await;
    hub.hello().await;
    let project = hub.general().await;
    let engineer = engineer(&hub, 1).await;
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Checker", "reviewer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: project.id,
            agent_id: reviewer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    hub.send("scan", "Check PR readiness").await;
    let (lease, lead) = begin(&*hub.link).await;
    assert!(lead.prompt.contains(r#"set agent to "Checker"."#));
    finish_run(&hub, &lease, &lead).await;
    let report = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: project.id,
                agent_id: engineer,
                title: "Draft report".into(),
                goal: "Draft a report".into(),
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
    let (lease, run) = begin(&*hub.link).await;
    write_progress(&hub, &lease, &run, &report.id.to_string()).await;
    let submitted = call(
        &hub,
        &lease,
        &run,
        "finish",
        FINISH_TASK,
        json!({"summary": "Ready"}),
    )
    .await
    .unwrap();
    assert_eq!(
        submitted["submitted_for_review"],
        json!(true),
        "{submitted}"
    );
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    hub.link.release(&lease).await.unwrap();
    assert_eq!(
        task(&hub, &report.id.to_string()).await.status,
        TaskStatus::InReview
    );

    // The reviewer's backend refuses its setup: the task names that, keeping its result.
    let (lease, review) = begin(&*hub.link).await;
    assert_eq!(review.agent_name, "Checker");
    let rejected = RunFailure::Rejected {
        message: "The 'gpt-x' model is not supported".into(),
    };
    hub.link
        .fail(&lease, review.run_id, &rejected)
        .await
        .unwrap();
    let reviewed = task(&hub, &report.id.to_string()).await;
    assert_eq!(reviewed.status, TaskStatus::InReview);
    let reason = reviewed.waiting_reason.unwrap();
    assert!(
        reason.starts_with("Reviewer failed on its configuration (agent ")
            && reason.contains("not supported")
            && reason.contains("retry the review with retry_task"),
        "{reason}"
    );
    hub.link.release(&lease).await.unwrap();

    // The lead sees it among the configuration failures and retries the
    // review on another Reviewer (#672).
    let failures = hub.db.configuration_failures(project.id).await.unwrap();
    assert_eq!(
        failures.iter().map(|task| task.id).collect::<Vec<_>>(),
        [report.id]
    );
    assert_eq!(
        failures[0].result.as_ref().unwrap()["configuration_failure"],
        true
    );
    let auditor = hub
        .db
        .create_agent(&NewAgent::named("Auditor", "reviewer"))
        .await
        .unwrap();
    let fixed: serde_json::Map<String, Json> = threadlane_core::model::BackendKind::ALL
        .iter()
        .map(|backend| (backend.as_str().to_owned(), json!("fixed-model")))
        .collect();
    hub.db
        .bind(&NewBinding {
            project_id: project.id,
            agent_id: auditor.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    hub.send("retry", "Retry the review").await;
    let (lease, lead) = begin(&*hub.link).await;
    assert_eq!(lead.lane_kind, LaneKind::Lead);
    assert!(lead.prompt.contains("which queues its review again"));
    let arguments = json!({"task_id": report.id.to_string(), "agent": "Auditor"});
    // On the setup that was refused, Auditor would fail the same way.
    let refused = hub
        .link
        .call_tool(&lease, lead.run_id, Some("r0"), RETRY_TASK, &arguments)
        .await;
    assert!(
        matches!(&refused, Err(ToolError::Failed(why)) if why.contains("would fail to start")),
        "{refused:?}"
    );
    hub.db
        .update_agent(&threadlane_core::model::Agent {
            models: Json::Object(fixed),
            ..auditor
        })
        .await
        .unwrap();
    for key in ["r1", "r1"] {
        let retried = hub
            .link
            .call_tool(&lease, lead.run_id, Some(key), RETRY_TASK, &arguments)
            .await
            .unwrap();
        assert_eq!(retried["status"], "in_review", "{retried}");
    }
    // Once retried, the round is no longer a configuration failure.
    let again = hub
        .link
        .call_tool(&lease, lead.run_id, Some("r2"), RETRY_TASK, &arguments)
        .await;
    assert!(
        matches!(&again, Err(ToolError::Failed(why)) if why.contains("did not fail on its configuration")),
        "{again:?}"
    );
    assert!(
        hub.db
            .configuration_failures(project.id)
            .await
            .unwrap()
            .is_empty()
    );
    finish_run(&hub, &lease, &lead).await;

    let (_, review) = begin(&*hub.link).await;
    assert_eq!(review.agent_name, "Auditor");
    assert_eq!(review.task_id, Some(report.id));
}

/// A started run of the engineer's task, cancelled by you while it runs.
async fn cancelled_mid_run(hub: &TestHub) -> (Task, Lease, RunAssignment) {
    let engineer = engineer(hub, 1).await;
    let created = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: hub.general().await.id,
                agent_id: engineer,
                title: "Draft report".into(),
                goal: "Draft a report".into(),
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
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Task);
    hub.db
        .cancel_task(None, created.id, hub.clock.now())
        .await
        .unwrap();
    (created, lease, run)
}

fn blocked(result: Result<Json, ToolError>, why: &str) {
    match result {
        Err(ToolError::Blocked(message)) => {
            assert!(message.contains(why), "{why:?} in {message:?}")
        }
        other => panic!("expected a refusal saying {why:?}, got {other:?}"),
    }
}

#[tokio::test]
async fn a_run_whose_task_is_cancelled_is_told_on_its_next_call() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let (cancelled, lease, run) = cancelled_mid_run(&hub).await;
    blocked(
        call(&hub, &lease, &run, "timers", LIST_TIMERS, json!({})).await,
        &format!("{} was cancelled at ", cancelled.id),
    );
    // It can still record what it found.
    write_progress(&hub, &lease, &run, &cancelled.id.to_string()).await;
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    assert_eq!(
        task(&hub, &cancelled.id.to_string()).await.status,
        TaskStatus::Cancelled
    );
}

#[tokio::test]
async fn finish_task_for_a_cancelled_task_is_refused_naming_its_status() {
    let hub = TestHub::with(
        threadlane_hub::HubSettings {
            reviewer: Some("Reviewer".into()),
            ..Default::default()
        },
        std::sync::Arc::new(NoHooks),
    )
    .await;
    hub.hello().await;
    let (cancelled, lease, run) = cancelled_mid_run(&hub).await;
    blocked(
        call(
            &hub,
            &lease,
            &run,
            "finish",
            FINISH_TASK,
            json!({"summary": "Ready"}),
        )
        .await,
        "was cancelled",
    );
    let after = task(&hub, &cancelled.id.to_string()).await;
    assert_eq!(after.status, TaskStatus::Cancelled);
    assert_eq!(after.result, None);
}

#[tokio::test]
async fn the_reviewers_own_task_finishes_without_a_review_round() {
    let hub = TestHub::with(
        threadlane_hub::HubSettings {
            reviewer: Some("Reviewer".into()),
            ..Default::default()
        },
        std::sync::Arc::new(NoHooks),
    )
    .await;
    hub.hello().await;
    let project = hub.general().await;
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: project.id,
            agent_id: reviewer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    let scan = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: project.id,
                agent_id: reviewer.id,
                title: "Scan open pull requests".into(),
                goal: "Review the open pull requests".into(),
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
    let (lease, run) = begin(&*hub.link).await;
    write_progress(&hub, &lease, &run, &scan.id.to_string()).await;
    let finished = call(
        &hub,
        &lease,
        &run,
        "finish",
        FINISH_TASK,
        json!({"summary": "Reviewed"}),
    )
    .await
    .unwrap();
    assert_eq!(finished["finished"], json!(true), "{finished}");
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    assert_eq!(
        task(&hub, &scan.id.to_string()).await.status,
        TaskStatus::Done
    );
}

#[tokio::test]
async fn review_handoffs_share_machine_slots() {
    let hub = TestHub::with(
        threadlane_hub::HubSettings {
            reviewer: Some("Reviewer".into()),
            ..Default::default()
        },
        std::sync::Arc::new(NoHooks),
    )
    .await;
    hub.hello().await;
    let project = hub.general().await;
    let engineer = engineer(&hub, 0).await;
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: project.id,
            agent_id: reviewer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    for title in ["First report", "Second report"] {
        hub.db
            .create_task(
                None,
                &NewTask {
                    project_id: project.id,
                    agent_id: engineer,
                    title: title.into(),
                    goal: "Draft a report".into(),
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
    }
    let (first, first_run) = begin(&*hub.link).await;
    let (second, second_run) = begin(&*hub.link).await;
    for (lease, run) in [(&first, &first_run), (&second, &second_run)] {
        write_progress(&hub, lease, run, &run.task_id.unwrap().to_string()).await;
        call(
            &hub,
            lease,
            run,
            "submit",
            FINISH_TASK,
            json!({"summary": "Ready"}),
        )
        .await
        .unwrap();
    }
    hub.link
        .complete(&first, first_run.run_id, None)
        .await
        .unwrap();
    let Begin::Run(review) = hub.link.begin_run(&first).await.unwrap() else {
        panic!("first review was not granted")
    };
    hub.link
        .complete(&second, second_run.run_id, None)
        .await
        .unwrap();
    let Begin::Run(next) = hub.link.begin_run(&second).await.unwrap() else {
        panic!("second review should use its existing slot")
    };
    call(
        &hub,
        &first,
        &review,
        "approval",
        "finish_review",
        json!({"verdict":"approved","feedback":"Ready","checks":"rerun"}),
    )
    .await
    .unwrap();
    hub.link
        .complete(&first, review.run_id, None)
        .await
        .unwrap();
    assert_eq!(next.agent_name, "Reviewer");
    assert_eq!(next.task_id, second_run.task_id);
}

/// The agent tasks are given to in these tests.
const ENGINEER: &str = "Engineer";

/// Binds an engineer to General that may run `max_parallel` tasks at once.
async fn engineer(hub: &TestHub, max_parallel: u32) -> AgentId {
    let agent = hub
        .db
        .create_agent(&NewAgent::named(ENGINEER, "engineer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: hub.general().await.id,
            agent_id: agent.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel,
        })
        .await
        .unwrap();
    agent.id
}

/// A hub with an engineer and a lead run in progress on a message.
async fn lead_run(max_parallel: u32) -> (TestHub, Lease, RunAssignment) {
    let hub = TestHub::start().await;
    hub.hello().await;
    engineer(&hub, max_parallel).await;
    hub.send("m-1", "Build the report page").await;
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    (hub, lease, run)
}

async fn call(
    hub: &TestHub,
    lease: &Lease,
    run: &RunAssignment,
    call_id: &str,
    tool: &str,
    arguments: Json,
) -> Result<Json, ToolError> {
    hub.link
        .call_tool(lease, run.run_id, Some(call_id), tool, &arguments)
        .await
}

fn task_args(title: &str, depends_on: &[&str]) -> Json {
    json!({
        "title": title,
        "goal": format!("{title} is done"),
        "agent": ENGINEER,
        "depends_on": depends_on,
    })
}

async fn tasks(hub: &TestHub) -> Vec<Task> {
    hub.db.tasks(hub.general().await.id).await.unwrap()
}

async fn task(hub: &TestHub, id: &str) -> Task {
    let id: i64 = id.trim_start_matches("T-").parse().unwrap();
    hub.db.task(TaskId(id)).await.unwrap().unwrap()
}

/// Commits the run and releases the lane.
/// Writes the progress file of `task`, which `finish_task` requires.
async fn write_progress(hub: &TestHub, lease: &Lease, run: &RunAssignment, task: &str) {
    call(
        hub,
        lease,
        run,
        "toolu_p",
        MEMORY_CREATE,
        json!({ "path": format!("project/tasks/{task}.md"), "content": format!("# {task}\nDone.") }),
    )
    .await
    .unwrap();
}

async fn finish_run(hub: &TestHub, lease: &Lease, run: &RunAssignment) -> RunOutcome {
    let outcome = hub.link.complete(lease, run.run_id, None).await.unwrap();
    assert_eq!(hub.link.begin_run(lease).await.unwrap(), Begin::Idle);
    hub.link.release(lease).await.unwrap();
    outcome
}

/// The `task_result` events in General's lead lane, in any status.
async fn task_results(hub: &TestHub) -> Vec<threadlane_core::model::Event> {
    let mut results = Vec::new();
    for id in 1.. {
        match hub
            .db
            .event(threadlane_core::ids::EventId(id))
            .await
            .unwrap()
        {
            Some(event) if event.kind == EventKind::TaskResult => results.push(event),
            Some(_) => {}
            None => return results,
        }
    }
    unreachable!()
}

#[tokio::test]
async fn create_task_makes_one_queued_task_per_call_however_often_it_is_repeated() {
    let (hub, lease, run) = lead_run(2).await;
    let created = call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    assert_eq!(created["task_id"], "T-0001");
    assert_eq!(created["status"], "queued");
    let again = call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    assert_eq!(again, created, "the recorded result");

    // The runner dies; a new run resumes the session and repeats the call.
    hub.clock.advance(PAST_LEASE);
    hub.core.sweep_once().await.unwrap();
    let (lease, rerun) = begin(&*hub.link).await;
    assert_eq!(rerun.session_id, run.session_id);
    assert!(matches!(rerun.native_session, NativeSession::Resume { .. }));
    let repeated = call(
        &hub,
        &lease,
        &rerun,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    assert_eq!(repeated["task_id"], "T-0001", "the same task");
    finish_run(&hub, &lease, &rerun).await;

    let all = tasks(&hub).await;
    assert_eq!(all.len(), 1);
    let task = &all[0];
    assert_eq!(task.status, TaskStatus::Queued);
    assert_eq!(
        task.origin,
        TaskOrigin::User,
        "the lead works on your message"
    );
    assert_eq!(task.parent_task_id, None);
    assert_eq!(task.title, "page");
    assert_eq!(task.goal, "page is done");
    let start = hub.db.pending_events(task.lane_id).await.unwrap();
    assert_eq!(start.len(), 1);
    assert_eq!(start[0].kind, EventKind::TaskStart);
    assert!(start[0].requested);
}

/// A hub whose Checker reviews PRs, with the widgets repository registered.
async fn pr_review_hub() -> TestHub {
    pr_review_hub_on(None).await
}

/// [`pr_review_hub`], reading GitHub from `github` when given.
async fn pr_review_hub_on(github: Option<threadlane_testkit::fakes::FakeGithub>) -> TestHub {
    let settings = threadlane_hub::HubSettings {
        reviewer: Some("Checker".into()),
        ..Default::default()
    };
    let hub = match github {
        None => TestHub::with(settings, std::sync::Arc::new(NoHooks)).await,
        Some(github) => {
            let clock = threadlane_testkit::FakeClock::at_default_start();
            let db = threadlane_store::HubDb::open_in_memory(
                &threadlane_store::Bootstrap::default(),
                std::sync::Arc::new(clock.clone()),
            )
            .await
            .unwrap();
            let core = threadlane_hub::HubCore::new(
                db,
                std::sync::Arc::new(clock.clone()),
                std::sync::Arc::new(NoHooks),
                settings,
            )
            .await
            .unwrap()
            .with_github(std::sync::Arc::new(github));
            TestHub::around(core, clock).await
        }
    };
    hub.hello().await;
    engineer(&hub, 2).await;
    let project = hub.general().await;
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Checker", "quality"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: project.id,
            agent_id: reviewer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    hub.db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: project.id,
            name: "widgets".into(),
            remote_url: "git@github.com:Acme/Widgets.git".into(),
            default_branch: "main".into(),
            protected_branches: vec![],
        })
        .await
        .unwrap();
    hub
}

#[tokio::test]
async fn a_review_of_a_pull_request_the_repository_lacks_is_refused_at_creation() {
    let github = threadlane_testkit::fakes::FakeGithub::default();
    github.set_read("repos/acme/widgets", json!({ "full_name": "acme/widgets" }));
    github.set_read("repos/acme/widgets/pulls/42", json!({ "number": 42 }));
    let hub = pr_review_hub_on(Some(github.clone())).await;
    hub.send("scan", "Review the PRs").await;
    let (lease, lead) = begin(&*hub.link).await;
    let head = "a".repeat(40);
    let review = |number: u64| {
        json!({"title":format!("Review PR {number}"),"goal":"Review the diff","agent":ENGINEER,
            "pr_review":{"repository":"widgets","number":number,"head":head}})
    };

    let refused = call(&hub, &lease, &lead, "missing", CREATE_TASK, review(7)).await;
    let Err(ToolError::InvalidArguments(message)) = refused else {
        panic!("{refused:?}");
    };
    assert!(
        message.contains("pull request #7 does not exist in widgets (acme/widgets)"),
        "{message}"
    );
    assert!(tasks(&hub).await.is_empty());
    // A repeated call replays the refusal rather than asking GitHub again.
    let replayed = call(&hub, &lease, &lead, "missing", CREATE_TASK, review(7)).await;
    assert!(
        matches!(replayed, Err(ToolError::InvalidArguments(_))),
        "{replayed:?}"
    );

    // A pull request the repository has is created as before.
    let created = call(&hub, &lease, &lead, "present", CREATE_TASK, review(42))
        .await
        .unwrap();
    assert!(created["task_id"].is_string(), "{created}");
    assert_eq!(tasks(&hub).await.len(), 1);
}

#[tokio::test]
async fn a_review_is_created_when_github_cannot_see_the_repository() {
    // gh answers 404 for a repository it cannot see, as for a missing PR:
    // the hub cannot tell them apart, so it does not refuse.
    let github = threadlane_testkit::fakes::FakeGithub::default();
    let hub = pr_review_hub_on(Some(github)).await;
    hub.send("scan", "Review the PRs").await;
    let (lease, lead) = begin(&*hub.link).await;
    let scan = json!({"title":"Review PR 7","goal":"Review the diff","agent":ENGINEER,
        "pr_review":{"repository":"widgets","number":7,"head":"a".repeat(40)}});
    let created = call(&hub, &lease, &lead, "private", CREATE_TASK, scan)
        .await
        .unwrap();
    assert!(created["task_id"].is_string(), "{created}");
}

#[tokio::test]
async fn a_review_whose_checkout_cannot_be_set_up_fails_once_with_the_step_and_reason() {
    let hub = pr_review_hub().await;
    hub.send("scan", "Review the PRs").await;
    let (lease, lead) = begin(&*hub.link).await;
    let scan = json!({"title":"Review PR 7","goal":"Review the diff","agent":ENGINEER,
        "pr_review":{"repository":"widgets","number":7,"head":"a".repeat(40)}});
    call(&hub, &lease, &lead, "scan", CREATE_TASK, scan)
        .await
        .unwrap();
    finish_run(&hub, &lease, &lead).await;

    let (lease, review) = begin(&*hub.link).await;
    let task_id = review.task_id.unwrap();
    hub.link
        .fail(
            &lease,
            review.run_id,
            &RunFailure::SetupFailed {
                step: "fetching refs/pull/7/head from widgets".into(),
                reason: "the remote has no such ref, so pull request #7 does not exist in widgets"
                    .into(),
            },
        )
        .await
        .unwrap();

    let task = hub.db.task(task_id).await.unwrap().unwrap();
    assert_eq!(task.status, TaskStatus::Failed);
    let result = task.result.clone().unwrap();
    assert_eq!(result["setup_failure"], true, "{result}");
    let error = result["error"].as_str().unwrap();
    assert!(
        error.contains("setup failed at fetching refs/pull/7/head from widgets"),
        "{error}"
    );
    assert!(
        error.contains("pull request #7 does not exist in widgets"),
        "{error}"
    );
    assert!(!error.contains("withheld"), "{error}");
    // The run record says the same, and the task's events died on the first
    // attempt rather than being retried.
    let runs = hub.db.lane_runs(task.lane_id).await.unwrap();
    assert_eq!(runs.len(), 1, "{runs:?}");
    assert_eq!(runs[0].error.as_deref(), Some(error));
    assert!(error.contains("was not retried"), "{error}");
    assert!(
        hub.db
            .pending_events(task.lane_id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn scans_share_one_pr_review_per_head_and_reuse_its_committed_verdict() {
    let hub = pr_review_hub().await;
    hub.send("scan", "Check PR readiness").await;
    let (lease, lead) = begin(&*hub.link).await;
    assert!(lead.prompt.contains(r#"set agent to "Checker"."#));
    let head = "a".repeat(40);
    let target = json!({"repository":"widgets","number":42,"head":head});
    let scan = json!({"title":"Review PR 42","goal":"Review the diff","agent":ENGINEER,"pr_review":target});
    assert_eq!(
        call(
            &hub,
            &lease,
            &lead,
            "lookup",
            threadlane_hub::PR_REVIEW_STATUS,
            target.clone()
        )
        .await
        .unwrap()["review_status"],
        "unreviewed"
    );
    let (left, right) = tokio::join!(
        call(&hub, &lease, &lead, "scan1", CREATE_TASK, scan.clone()),
        call(&hub, &lease, &lead, "scan2", CREATE_TASK, scan.clone()),
    );
    let (left, right) = (left.unwrap(), right.unwrap());
    let (first, repeated) = if left.get("review_status").is_none() {
        (left, right)
    } else {
        (right, left)
    };
    assert_eq!(first["task_id"], repeated["task_id"]);
    assert_eq!(repeated["review_status"], "in_progress");
    assert_eq!(tasks(&hub).await.len(), 1);
    finish_run(&hub, &lease, &lead).await;

    let (lease, review) = begin(&*hub.link).await;
    assert_eq!(review.agent_name, ENGINEER);
    assert!(review.prompt.contains(&head));
    let target = review.pr_review.as_ref().unwrap();
    assert_eq!(target.number, 42);
    assert_eq!(target.revision.commit, head);
    assert_eq!(target.revision.repository, review.repositories[0].id);
    write_progress(&hub, &lease, &review, first["task_id"].as_str().unwrap()).await;
    let mut result =
        json!({"summary":"All checks pass","pr_verdict":"approved","reviewed_head":"b".repeat(40)});
    assert!(
        call(&hub, &lease, &review, "stale", FINISH_TASK, result.clone())
            .await
            .is_err()
    );
    result["reviewed_head"] = json!(head);
    let finished = call(&hub, &lease, &review, "verdict", FINISH_TASK, result)
        .await
        .unwrap();
    assert_eq!(finished["finished"], true);
    finish_run(&hub, &lease, &review).await;

    let (lease, lead) = begin(&*hub.link).await;
    let reused = call(&hub, &lease, &lead, "scan3", CREATE_TASK, scan.clone())
        .await
        .unwrap();
    assert_eq!(reused["review_status"], "approved");
    assert_eq!(reused["feedback"], "All checks pass");
    let mut updated = scan;
    updated["pr_review"]["head"] = json!("b".repeat(40));
    let new = call(&hub, &lease, &lead, "scan4", CREATE_TASK, updated)
        .await
        .unwrap();
    assert_ne!(new["task_id"], first["task_id"]);
    assert_eq!(tasks(&hub).await.len(), 2);
}

async fn request_team(hub: &TestHub, key: &str) -> Task {
    let TaskReply::Task { task } = hub
        .api
        .tasks(TaskRequest::Create {
            project: None,
            title: "Team review request".into(),
            goal: "Review the specified evidence".into(),
            agent: String::new(),
            team: true,
            repositories: vec![],
            depends_on: vec![],
            playbooks: vec![],
            client_request_id: key.into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected the team coordination task")
    };
    task
}

async fn start_outside_pr_review(hub: &TestHub, scan: &Json) -> (Lease, RunAssignment) {
    hub.send("scan", "Check PR readiness").await;
    let (lease, lead) = begin(&*hub.link).await;
    let assignment = call(hub, &lease, &lead, "assign", CREATE_TASK, scan.clone())
        .await
        .unwrap();
    finish_run(hub, &lease, &lead).await;
    let (lease, review) = begin(&*hub.link).await;
    assert_eq!(
        review.task_id.unwrap().to_string(),
        assignment["task_id"].as_str().unwrap()
    );
    (lease, review)
}

#[tokio::test]
async fn project_team_can_finish_using_a_committed_outside_pr_verdict() {
    let hub = pr_review_hub().await;
    let head = "a".repeat(40);
    let target = json!({"repository":"widgets","number":42,"head":head});
    let scan = json!({"title":"Review PR 42","goal":"Review the diff","agent":ENGINEER,"pr_review":target});
    let (lease, review) = start_outside_pr_review(&hub, &scan).await;
    let outside_id = review.task_id.unwrap().to_string();
    write_progress(&hub, &lease, &review, &outside_id).await;
    call(
        &hub,
        &lease,
        &review,
        "verdict",
        FINISH_TASK,
        json!({"summary":"Evidence verified","pr_verdict":"approved","reviewed_head":head}),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &review).await;

    // Drain the outside result's own lead wake before starting Team work.
    let (lease, lead) = begin(&*hub.link).await;
    assert_eq!(lead.lane_kind, LaneKind::Lead);
    finish_run(&hub, &lease, &lead).await;
    let parent = request_team(&hub, "reuse-review").await;
    let (lease, coordinator) = begin(&*hub.link).await;
    assert_eq!(coordinator.task_id, Some(parent.id));
    write_progress(&hub, &lease, &coordinator, &parent.id.to_string()).await;

    // A lookup must not record delegated/reused review evidence.
    assert_eq!(
        call(
            &hub,
            &lease,
            &coordinator,
            "lookup",
            threadlane_hub::PR_REVIEW_STATUS,
            target
        )
        .await
        .unwrap()["review_status"],
        "approved"
    );
    let report = json!({"summary":"Exact review evidence reused"});
    assert!(
        call(
            &hub,
            &lease,
            &coordinator,
            "premature",
            FINISH_TASK,
            report.clone()
        )
        .await
        .unwrap_err()
        .to_string()
        .contains("delegate to at least one")
    );
    for key in ["reuse", "reuse-again"] {
        let reused = call(&hub, &lease, &coordinator, key, CREATE_TASK, scan.clone())
            .await
            .unwrap();
        assert_eq!(reused["task_id"], outside_id);
        assert_eq!(reused["head"], head);
        assert_eq!(reused["review_status"], "approved");
        assert_eq!(reused["feedback"], "Evidence verified");
    }
    let events = hub.db.pending_events(parent.lane_id).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].payload["reviewed_head"], head);
    assert_eq!(events[0].payload["pr_verdict"], "approved");
    assert!(task(&hub, &outside_id).await.parent_task_id.is_none());
    assert_eq!(tasks(&hub).await.len(), 2);
    call(&hub, &lease, &coordinator, "finish", FINISH_TASK, report)
        .await
        .unwrap();
    finish_run(&hub, &lease, &coordinator).await;
    assert_eq!(
        task(&hub, &parent.id.to_string()).await.status,
        TaskStatus::Done
    );
}

#[tokio::test]
async fn project_team_owns_its_in_progress_pr_review_assignment() {
    let hub = pr_review_hub().await;
    let scan = json!({"title":"Review PR 42","goal":"Review the diff","agent":ENGINEER,
        "pr_review":{"repository":"widgets","number":42,"head":"a".repeat(40)}});
    let (_outside_lease, outside) = start_outside_pr_review(&hub, &scan).await;
    let parent = request_team(&hub, "owned-review").await;
    let (lease, coordinator) = begin(&*hub.link).await;
    assert_eq!(coordinator.task_id, Some(parent.id));

    let child = call(
        &hub,
        &lease,
        &coordinator,
        "assign-child",
        CREATE_TASK,
        scan.clone(),
    )
    .await
    .unwrap();
    let child_id = child["task_id"].as_str().unwrap();
    assert_ne!(outside.task_id.unwrap().to_string(), child_id);
    assert_eq!(task(&hub, child_id).await.parent_task_id, Some(parent.id));
    let reused = call(&hub, &lease, &coordinator, "reuse-child", CREATE_TASK, scan)
        .await
        .unwrap();
    assert_eq!(reused["task_id"], child_id);
    assert_eq!(reused["review_status"], "in_progress");
    assert_eq!(tasks(&hub).await.len(), 3);
}

#[tokio::test]
async fn a_pr_reviewer_that_cannot_review_finishes_blocked_without_a_verdict() {
    let hub = pr_review_hub().await;
    hub.send("scan", "Check PR readiness").await;
    let (lease, lead) = begin(&*hub.link).await;
    let head = "a".repeat(40);
    let scan = json!({"title":"Review PR 42","goal":"Review the diff","agent":ENGINEER,
        "pr_review":{"repository":"widgets","number":42,"head":head}});
    let created = call(&hub, &lease, &lead, "scan", CREATE_TASK, scan)
        .await
        .unwrap();
    finish_run(&hub, &lease, &lead).await;
    let id = created["task_id"].as_str().unwrap().to_owned();

    let (lease, review) = begin(&*hub.link).await;
    assert!(review.pr_review.is_some());
    write_progress(&hub, &lease, &review, &id).await;
    // A verdict cannot come with a blocked finish.
    let mixed = call(
        &hub,
        &lease,
        &review,
        "mixed",
        FINISH_TASK,
        json!({"summary":"No access","blocked":true,"pr_verdict":"approved","reviewed_head":head}),
    )
    .await;
    assert!(
        matches!(&mixed, Err(ToolError::InvalidArguments(why)) if why.contains("verdict")),
        "{mixed:?}"
    );
    // Without one, the reviewer can still say it is blocked.
    let finished = call(
        &hub,
        &lease,
        &review,
        "blocked",
        FINISH_TASK,
        json!({"summary":"gh cannot read the PR; grant access","blocked":true}),
    )
    .await
    .unwrap();
    assert_eq!(finished["blocked"], true, "{finished}");
    finish_run(&hub, &lease, &review).await;
    let waiting = task(&hub, &id).await;
    assert_eq!(waiting.status, TaskStatus::WaitingOnYou);
    assert!(
        waiting
            .waiting_reason
            .unwrap()
            .starts_with(threadlane_store::BLOCKED_FINISH_REASON)
    );
}

#[tokio::test]
async fn the_task_tools_check_their_arguments() {
    let (hub, lease, run) = lead_run(2).await;
    let other = hub
        .db
        .create_agent(&NewAgent::named("Stranger", "engineer"))
        .await
        .unwrap();
    assert!(other.id.get() > 0);
    for (n, arguments) in [
        json!({ "goal": "no title" }),
        json!({ "title": "x", "goal": " " }),
        json!({ "title": "x", "goal": "y", "assignee": ENGINEER }),
        json!({ "title": "x", "goal": "y", "depends_on": "T-0001" }),
        json!({ "title": "x", "goal": "y", "depends_on": ["first"] }),
        json!({ "title": "x", "goal": "y", "priority": "high" }),
    ]
    .into_iter()
    .enumerate()
    {
        let result = call(&hub, &lease, &run, &format!("c{n}"), CREATE_TASK, arguments).await;
        assert!(
            matches!(result, Err(ToolError::InvalidArguments(_))),
            "{result:?}"
        );
    }
    let unbound = call(
        &hub,
        &lease,
        &run,
        "c-agent",
        CREATE_TASK,
        json!({ "title": "x", "goal": "y", "agent": "Stranger" }),
    )
    .await;
    match unbound {
        Err(ToolError::InvalidArguments(message)) => {
            assert!(
                message.contains("Lead, Engineer"),
                "it names the agents: {message}"
            );
        }
        other => panic!("{other:?}"),
    }
    let dangling = call(
        &hub,
        &lease,
        &run,
        "c-dep",
        CREATE_TASK,
        task_args("x", &["T-0009"]),
    )
    .await;
    assert!(
        matches!(dangling, Err(ToolError::Failed(_))),
        "{dangling:?}"
    );
    for (tool, arguments) in [
        (UPDATE_TASK, json!({ "task_id": "T-0009", "title": "x" })),
        (CANCEL_TASK, json!({ "task_id": "T-0009" })),
        (CANCEL_TASK, json!({})),
        (LIST_TASKS, json!({ "status": "queued" })),
    ] {
        let result = call(&hub, &lease, &run, &format!("{tool}-bad"), tool, arguments).await;
        assert!(
            matches!(result, Err(ToolError::InvalidArguments(_))),
            "{tool}: {result:?}"
        );
    }
    assert!(tasks(&hub).await.is_empty());
}

#[tokio::test]
async fn each_lane_kind_is_offered_only_its_tools_and_the_hub_refuses_the_others() {
    let (hub, lease, run) = lead_run(2).await;
    let names = |run: &RunAssignment| -> Vec<String> {
        run.tools.iter().map(|tool| tool.name.clone()).collect()
    };
    assert_eq!(
        names(&run),
        [
            SEND_MESSAGE,
            STAY_SILENT,
            CREATE_TASK,
            UPDATE_TASK,
            RETRY_TASK,
            CANCEL_TASK,
            threadlane_hub::STOP_TASK,
            threadlane_hub::ARCHIVE_TASKS,
            threadlane_hub::DELETE_TASKS,
            threadlane_hub::CLEANUP_TASKS,
            LIST_TASKS,
            threadlane_hub::VIEW_ISSUE,
            threadlane_hub::PR_READINESS,
            threadlane_hub::PR_REVIEW_STATUS,
            threadlane_hub::MERGE,
            threadlane_core::forge::GITHUB_CLI,
            MEMORY_VIEW,
            MEMORY_CREATE,
            MEMORY_EDIT,
            MEMORY_DELETE,
            MEMORY_RENAME,
            SET_FOLLOW_UP,
            CREATE_SCHEDULE,
            LIST_TIMERS,
            CANCEL_TIMER,
            threadlane_hub::LIST_RUNS,
            threadlane_hub::CHANGE_ROUTINE,
            ASK_USER,
            ASK_PROJECT_LEAD,
            REPORT_LIMITATION,
        ]
    );
    assert!(
        run.remove_builtin_tools,
        "a lead has no file or shell tools"
    );
    let refused = call(
        &hub,
        &lease,
        &run,
        "toolu_f",
        FINISH_TASK,
        json!({ "summary": "x" }),
    )
    .await;
    assert!(matches!(refused, Err(ToolError::Blocked(_))), "{refused:?}");
    call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;

    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Task);
    assert_eq!(
        names(&run),
        [
            CREATE_TASK,
            LIST_TASKS,
            threadlane_hub::PR_REVIEW_STATUS,
            FINISH_TASK,
            PUBLISH_BRANCH,
            OPEN_PULL_REQUEST,
            threadlane_hub::FAST_FORWARD_PULL_REQUEST,
            threadlane_hub::COMMENT,
            threadlane_hub::CREATE_ISSUE,
            threadlane_hub::MERGE,
            threadlane_hub::MARK_READY,
            threadlane_hub::LABEL_ISSUE,
            threadlane_hub::CLOSE_PULL_REQUEST,
            threadlane_core::forge::GITHUB_CLI,
            threadlane_hub::ASSIGN_ISSUE,
            threadlane_hub::EDIT_PULL_REQUEST,
            threadlane_hub::RESOLVE_REVIEW_THREAD,
            threadlane_hub::REQUEST_REVIEW,
            threadlane_core::forge::ATTACH_IMAGE,
            threadlane_core::forge::CREATE_TAG,
            threadlane_core::forge::RETARGET_PULL_REQUEST,
            threadlane_core::forge::FILE_UPSTREAM_ISSUE,
            MEMORY_VIEW,
            MEMORY_CREATE,
            MEMORY_EDIT,
            MEMORY_DELETE,
            MEMORY_RENAME,
            SET_FOLLOW_UP,
            CREATE_SCHEDULE,
            LIST_TIMERS,
            CANCEL_TIMER,
            ASK_USER,
            REPORT_LIMITATION,
        ]
    );
    assert!(
        !run.remove_builtin_tools,
        "a task agent keeps its file and shell tools"
    );
    // A task run reads its project's tasks and their statuses (#712).
    let listed = call(&hub, &lease, &run, "list-1", LIST_TASKS, json!({}))
        .await
        .unwrap();
    assert_eq!(listed["tasks"][0]["task_id"], "T-0001", "{listed}");
    assert_eq!(listed["tasks"][0]["status"], "running", "{listed}");
    for (tool, arguments) in [
        (SEND_MESSAGE, json!({ "text": "hello" })),
        (
            threadlane_hub::VIEW_ISSUE,
            json!({ "repository": "x", "number": 1 }),
        ),
        (CANCEL_TASK, json!({ "task_id": "T-0001" })),
        (UPDATE_TASK, json!({ "task_id": "T-0001", "title": "x" })),
    ] {
        let refused = call(&hub, &lease, &run, &format!("{tool}-1"), tool, arguments).await;
        assert!(
            matches!(refused, Err(ToolError::Blocked(_))),
            "{tool}: {refused:?}"
        );
    }
    assert_eq!(hub.db.count_for_run(run.run_id).await.unwrap(), 0);
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Running);
}

#[tokio::test]
async fn a_task_run_works_on_its_task_and_finishing_reports_one_result_to_the_lead() {
    let (hub, lease, run) = lead_run(2).await;
    call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;

    let (lease, run) = begin(&*hub.link).await;
    assert!(
        run.prompt.contains("Your task, T-0001: page"),
        "{}",
        run.prompt
    );
    assert!(
        run.prompt.contains("Done when: page is done"),
        "{}",
        run.prompt
    );
    assert!(run.appended_instructions.contains(TASK_RULES));
    let running = task(&hub, "T-0001").await;
    assert_eq!(running.status, TaskStatus::Running);
    assert_eq!(running.last_machine_id, Some(hub.machine));

    let summary = json!({ "summary": "The page is up." });
    write_progress(&hub, &lease, &run, "T-0001").await;
    let finished = call(&hub, &lease, &run, "toolu_f", FINISH_TASK, summary.clone())
        .await
        .unwrap();
    assert_eq!(finished["finished"], true);
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Running);
    assert!(
        task_results(&hub).await.is_empty(),
        "reported when the run ends"
    );

    // The runner dies after finishing; the resumed session finishes again.
    hub.clock.advance(PAST_LEASE);
    hub.core.sweep_once().await.unwrap();
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Queued);
    let (lease, rerun) = begin(&*hub.link).await;
    assert_eq!(rerun.session_id, run.session_id);
    call(
        &hub,
        &lease,
        &rerun,
        "toolu_f",
        FINISH_TASK,
        summary.clone(),
    )
    .await
    .unwrap();
    assert_eq!(finish_run(&hub, &lease, &rerun).await, RunOutcome::Silent);

    let done = task(&hub, "T-0001").await;
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.result, Some(summary.clone()));
    let results = task_results(&hub).await;
    assert_eq!(results.len(), 1, "one result, however often it finished");
    let result = &results[0];
    assert_eq!(result.lane_id, hub.general().await.lead_lane_id);
    assert_eq!(result.trust, Trust::System);
    assert!(
        result.requested,
        "the result of work you asked for is requested"
    );
    assert_eq!(result.payload["status"], "done");
    assert_eq!(result.payload["result"], summary);

    // It wakes the lead, which is shown it.
    let (_, lead) = begin(&*hub.link).await;
    assert_eq!(lead.lane_kind, LaneKind::Lead);
    assert_eq!(lead.events, vec![result.id]);
    assert!(lead.prompt.contains("task_result"), "{}", lead.prompt);
    assert!(lead.prompt.contains("The page is up."), "{}", lead.prompt);
}

#[tokio::test]
async fn a_task_run_that_does_not_finish_sleeps_and_one_that_fails_is_queued_again() {
    let (hub, lease, run) = lead_run(2).await;
    call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;

    let (lease, run) = begin(&*hub.link).await;
    finish_run(&hub, &lease, &run).await;
    let sleeping = task(&hub, "T-0001").await;
    assert_eq!(sleeping.status, TaskStatus::Sleeping);
    // Nothing is set to wake it: it says so, and the lead is told once.
    assert_eq!(
        sleeping.waiting_reason.as_deref(),
        Some(threadlane_store::UNWOKEN_REASON)
    );
    let notices = task_results(&hub).await;
    assert_eq!(notices.len(), 1);
    assert_eq!(notices[0].payload["status"], "sleeping");
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(
        run.lane_kind,
        LaneKind::Lead,
        "the lead is shown the notice"
    );
    assert_eq!(run.events, vec![notices[0].id]);
    finish_run(&hub, &lease, &run).await;

    let lane_id = task(&hub, "T-0001").await.lane_id;
    hub.insert(|event| {
        event.lane_id = lane_id;
        event.requested = false;
    })
    .await;
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Queued);
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Task, "requested, as the task is");
    let failure = RunFailure::Error {
        message: "the build broke".into(),
    };
    hub.link.fail(&lease, run.run_id, &failure).await.unwrap();
    hub.link.release(&lease).await.unwrap();
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Queued);

    // The retry is told to continue, not start over.
    hub.clock.advance(std::time::Duration::from_secs(60));
    let (_, retry) = begin(&*hub.link).await;
    assert_eq!(retry.lane_kind, LaneKind::Task);
    assert!(
        retry
            .prompt
            .contains("An earlier run on these events did not finish"),
        "{}",
        retry.prompt
    );
    assert!(!run.prompt.contains("An earlier run"), "{}", run.prompt);
}

#[tokio::test]
async fn a_failed_task_can_be_retried_with_its_last_error_and_runs_again() {
    let (hub, lease, run) = lead_run(2).await;
    call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;
    let failure = RunFailure::Error {
        message: "the build broke".into(),
    };
    for attempt in 1..=5 {
        let (lease, run) = begin(&*hub.link).await;
        assert_eq!(run.lane_kind, LaneKind::Task);
        hub.link.fail(&lease, run.run_id, &failure).await.unwrap();
        hub.link.release(&lease).await.unwrap();
        if attempt < 5 {
            hub.clock.advance(std::time::Duration::from_secs(600));
        }
    }
    let failed = task(&hub, "T-0001").await;
    assert_eq!(failed.status, TaskStatus::Failed);
    let first_end = hub.db.task_completed_at(failed.id).await.unwrap().unwrap();
    // An archived failed task returns to the board when it is retried.
    let archived = hub
        .api
        .tasks(TaskRequest::SetArchived {
            task: failed.id,
            archived: true,
        })
        .await
        .unwrap();
    let TaskReply::Task { task: archived } = archived else {
        panic!("a task");
    };
    assert!(archived.is_archived());

    let retried = hub
        .api
        .tasks(TaskRequest::Retry { task: failed.id })
        .await
        .unwrap();
    let TaskReply::Task { task: retried } = retried else {
        panic!("a task");
    };
    assert_eq!(retried.status, TaskStatus::Queued);
    assert_eq!(retried.waiting_reason, None);
    assert_eq!(retried.archived_at, None, "retrying unarchives it");
    let again = hub.api.tasks(TaskRequest::Retry { task: failed.id }).await;
    assert!(
        matches!(&again, Err(ApiError::Invalid(why)) if why.contains("only a failed task")),
        "{again:?}"
    );

    let (lease, run) = loop {
        let (lease, run) = begin(&*hub.link).await;
        if run.lane_kind == LaneKind::Task {
            break (lease, run);
        }
        finish_run(&hub, &lease, &run).await;
    };
    assert_eq!(run.task_id, Some(failed.id));
    assert_eq!(run.events.len(), 1);
    let ask = hub.event(run.events[0]).await;
    assert_eq!(ask.kind, EventKind::UserMessage);
    assert_eq!(ask.trust, Trust::User);
    assert!(ask.requested);
    let text = ask.payload["text"].as_str().unwrap();
    assert!(text.contains("the build broke"), "{text}");
    assert!(text.contains("task branch"), "{text}");
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Running);

    // A second failure is reported to the lead again, and retried with it.
    for attempt in 1..=5 {
        let (lease, run) = if attempt == 1 {
            (lease, run.clone())
        } else {
            begin(&*hub.link).await
        };
        hub.link.fail(&lease, run.run_id, &failure).await.unwrap();
        hub.link.release(&lease).await.unwrap();
        hub.clock.advance(std::time::Duration::from_secs(600));
    }
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Failed);
    let failures = task_results(&hub)
        .await
        .into_iter()
        .filter(|result| result.payload["status"] == "failed")
        .count();
    assert_eq!(failures, 2);
    // The board dates it by the attempt that ended last.
    let second_end = hub.db.task_completed_at(failed.id).await.unwrap().unwrap();
    assert!(second_end > first_end, "{second_end:?} vs {first_end:?}");
}

#[tokio::test]
async fn only_a_failed_task_can_be_retried() {
    let (hub, lease, run) = lead_run(2).await;
    call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;
    let queued = task(&hub, "T-0001").await;
    let refused = hub.api.tasks(TaskRequest::Retry { task: queued.id }).await;
    assert!(
        matches!(&refused, Err(ApiError::Invalid(why)) if why.contains("queued")),
        "{refused:?}"
    );
    let missing = hub.api.tasks(TaskRequest::Retry { task: TaskId(99) }).await;
    assert!(matches!(missing, Err(ApiError::NotFound(_))), "{missing:?}");
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Queued);
}

#[tokio::test]
async fn a_subtask_has_its_parent_and_inherits_its_origin() {
    let (hub, lease, run) = lead_run(2).await;
    call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;
    let (lease, run) = begin(&*hub.link).await;
    let sub = call(
        &hub,
        &lease,
        &run,
        "toolu_s",
        CREATE_TASK,
        json!({ "title": "styles", "goal": "the page has styles" }),
    )
    .await
    .unwrap();
    assert_eq!(sub["parent_task_id"], "T-0001");
    let sub = task(&hub, sub["task_id"].as_str().unwrap()).await;
    let parent = task(&hub, "T-0001").await;
    assert_eq!(sub.parent_task_id, Some(parent.id));
    assert_eq!(sub.origin, parent.origin);
    assert_eq!(
        sub.agent_id, parent.agent_id,
        "the task's own agent by default"
    );
    assert_eq!(
        hub.db.lane(sub.lane_id).await.unwrap().unwrap().kind,
        LaneKind::Task
    );
}

#[tokio::test]
async fn the_lead_updates_lists_and_cancels_tasks_and_a_cancelled_task_runs_no_more() {
    let (hub, lease, run) = lead_run(2).await;
    call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    call(
        &hub,
        &lease,
        &run,
        "toolu_2",
        CREATE_TASK,
        task_args("docs", &["T-0001"]),
    )
    .await
    .unwrap();
    let updated = call(
        &hub,
        &lease,
        &run,
        "toolu_3",
        UPDATE_TASK,
        json!({ "task_id": "T-0002", "goal": "the docs are published", "priority": 5 }),
    )
    .await
    .unwrap();
    assert_eq!(updated["title"], "docs");
    assert_eq!(updated["goal"], "the docs are published");
    assert_eq!(updated["priority"], 5);

    let listed = call(&hub, &lease, &run, "toolu_4", LIST_TASKS, json!({}))
        .await
        .unwrap();
    let listed = listed["tasks"].as_array().unwrap();
    assert_eq!(listed.len(), 2);
    assert_eq!(listed[1]["task_id"], "T-0002");
    assert_eq!(listed[1]["agent"], ENGINEER);
    assert_eq!(listed[1]["depends_on"], json!(["T-0001"]));

    let cancelled = call(
        &hub,
        &lease,
        &run,
        "toolu_5",
        CANCEL_TASK,
        json!({ "task_id": 1 }),
    )
    .await
    .unwrap();
    assert_eq!(cancelled["status"], "cancelled");
    let again = call(
        &hub,
        &lease,
        &run,
        "toolu_6",
        CANCEL_TASK,
        json!({ "task_id": "T-0001" }),
    )
    .await
    .unwrap();
    assert_eq!(again["status"], "cancelled");
    let late = call(
        &hub,
        &lease,
        &run,
        "toolu_7",
        UPDATE_TASK,
        json!({ "task_id": 1, "title": "x" }),
    )
    .await
    .unwrap();
    // An ended task can still be renamed (#914), but stays ended.
    assert_eq!(
        (&late["title"], &late["status"]),
        (&json!("x"), &json!("cancelled"))
    );
    let reopened = call(
        &hub,
        &lease,
        &run,
        "toolu_7b",
        UPDATE_TASK,
        json!({ "task_id": 1, "depends_on": [] }),
    )
    .await;
    assert!(
        matches!(reopened, Err(ToolError::Failed(_))),
        "{reopened:?}"
    );
    // The docs task waited for the page, which can now never be done: it
    // is cancelled with it, and says why.
    let results = task_results(&hub).await;
    assert_eq!(results.len(), 2, "one result for each ended task");
    assert_eq!(results[0].payload["task"], "T-0001");
    assert_eq!(results[0].payload["status"], "cancelled");
    assert_eq!(results[1].payload["task"], "T-0002");
    assert_eq!(results[1].payload["status"], "cancelled");
    assert_eq!(
        results[1].payload["reason"],
        "T-0001, which it depended on, was cancelled"
    );
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    // The lead's own lane picks the results up under the same claim.
    match hub.link.begin_run(&lease).await.unwrap() {
        Begin::Run(next) => {
            assert_eq!(next.events, vec![results[0].id, results[1].id]);
            hub.link.complete(&lease, next.run_id, None).await.unwrap();
        }
        Begin::Idle => panic!("the result is pending in the lead lane"),
    }
    assert_eq!(hub.link.begin_run(&lease).await.unwrap(), Begin::Idle);
    hub.link.release(&lease).await.unwrap();

    // Each cancelled task's start event is skipped without a run.
    for id in ["T-0001", "T-0002"] {
        let cancelled = task(&hub, id).await;
        assert_eq!(cancelled.status, TaskStatus::Cancelled, "{id}");
        let lease = hub
            .link
            .request_work()
            .await
            .unwrap()
            .expect("granted to drain it");
        assert_eq!(lease.lane_id, cancelled.lane_id, "{id}");
        assert_eq!(hub.link.begin_run(&lease).await.unwrap(), Begin::Idle);
        hub.link.release(&lease).await.unwrap();
        assert!(
            hub.db
                .pending_events(cancelled.lane_id)
                .await
                .unwrap()
                .is_empty()
        );
    }
    let skipped = hub.event(threadlane_core::ids::EventId(2)).await;
    assert_eq!(skipped.kind, EventKind::TaskStart);
    assert_eq!(skipped.status, EventStatus::Skipped);
    assert_eq!(skipped.status_reason.as_deref(), Some(ENDED_REASON));
    assert_eq!(hub.link.request_work().await.unwrap(), None);
}

#[tokio::test]
async fn a_dependency_and_the_parallel_limits_hold_tasks_back_with_their_reason() {
    // General runs two tasks at once; the engineer has no limit of its own.
    let (hub, lease, run) = lead_run(0).await;
    assert_eq!(hub.general().await.max_parallel_tasks, 2);
    for (n, (title, depends_on)) in [
        ("a", vec![]),
        ("b", vec![]),
        ("c", vec![]),
        ("d", vec!["T-0001"]),
    ]
    .into_iter()
    .enumerate()
    {
        call(
            &hub,
            &lease,
            &run,
            &format!("toolu_{n}"),
            CREATE_TASK,
            task_args(title, &depends_on),
        )
        .await
        .unwrap();
    }
    finish_run(&hub, &lease, &run).await;

    let (first, first_run) = begin(&*hub.link).await;
    let (_, second_run) = begin(&*hub.link).await;
    assert!(first_run.prompt.contains("T-0001") && second_run.prompt.contains("T-0002"));
    assert_eq!(
        hub.link.request_work().await.unwrap(),
        None,
        "the limit is reached"
    );
    assert_eq!(
        task(&hub, "T-0003").await.waiting_reason.as_deref(),
        Some("the project already runs its limit of 2 tasks at once")
    );
    assert_eq!(
        task(&hub, "T-0004").await.waiting_reason.as_deref(),
        Some("waiting for T-0001 to be done")
    );
    assert_eq!(task(&hub, "T-0003").await.status, TaskStatus::Queued);

    write_progress(&hub, &first, &first_run, "T-0001").await;
    call(
        &hub,
        &first,
        &first_run,
        "toolu_f",
        FINISH_TASK,
        json!({ "summary": "a" }),
    )
    .await
    .unwrap();
    finish_run(&hub, &first, &first_run).await;
    let (_, third_run) = begin(&*hub.link).await;
    assert!(
        third_run.prompt.contains("T-0003"),
        "the older task takes the slot"
    );
    assert_eq!(task(&hub, "T-0003").await.waiting_reason, None);
    let woken = hub.link.request_work().await.unwrap().unwrap();
    assert_eq!(
        woken.lane_id, lease.lane_id,
        "the lead takes the slot kept for leads"
    );
    assert_eq!(hub.link.request_work().await.unwrap(), None);
    assert_eq!(
        task(&hub, "T-0004").await.waiting_reason.as_deref(),
        Some("the project already runs its limit of 2 tasks at once")
    );
}

#[tokio::test]
async fn one_agent_can_fill_machine_slots() {
    let (hub, lease, run) = lead_run(1).await;
    for n in 0..2 {
        call(
            &hub,
            &lease,
            &run,
            &format!("toolu_{n}"),
            CREATE_TASK,
            task_args(&format!("t{n}"), &[]),
        )
        .await
        .unwrap();
    }
    finish_run(&hub, &lease, &run).await;
    begin(&*hub.link).await;
    begin(&*hub.link).await;
    assert_eq!(hub.link.request_work().await.unwrap(), None);

    // Every task slot is busy, yet a message to the lead is answered.
    hub.send("m-2", "How is it going?").await;
    let lead = hub.link.request_work().await.unwrap().unwrap();
    assert_eq!(lead.lane_id, lease.lane_id);
    assert_eq!(hub.link.request_work().await.unwrap(), None);
    let machine = threadlane_core::store::MachineStore::machine(&hub.db, lead.machine_id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(machine.leads, 1, "the machine says a lead is running");
}

#[tokio::test]
async fn a_task_nobody_asked_for_does_not_start_and_an_agent_set_to_off_never_runs() {
    // The engineer is On request; in Assisted or Autonomous such a task
    // starts (`initiative`).
    let hub = TestHub::start().await;
    hub.hello().await;
    let agent = engineer(&hub, 0).await;
    let general = hub.general().await;
    let new_task = |title: &str, origin| NewTask {
        project_id: general.id,
        agent_id: agent,
        title: title.into(),
        goal: "x".into(),
        repositories: Vec::new(),
        parent_task_id: None,
        depends_on: Vec::new(),
        origin,
        status: TaskStatus::Queued,
        priority: 0,
        created_by_call: None,
        created_at: hub.clock.now(),
        playbooks: Vec::new(),
    };
    let unasked = hub
        .db
        .create_task(None, &new_task("unasked", TaskOrigin::Agent))
        .await
        .unwrap();
    let lease = hub.link.request_work().await.unwrap().unwrap();
    assert_eq!(hub.link.begin_run(&lease).await.unwrap(), Begin::Idle);
    hub.link.release(&lease).await.unwrap();
    let start = hub.event(threadlane_core::ids::EventId(1)).await;
    assert_eq!(start.lane_id, unasked.lane_id);
    assert_eq!(start.status_reason.as_deref(), Some(SKIP_REASON));

    hub.api
        .org(threadlane_core::client::OrgRequest::SetMode {
            project: None,
            agent: ENGINEER.into(),
            mode: Some(Mode::Off),
        })
        .await
        .unwrap();
    let asked = hub
        .db
        .create_task(None, &new_task("asked", TaskOrigin::User))
        .await
        .unwrap();
    let lease = hub.link.request_work().await.unwrap().unwrap();
    assert_eq!(lease.lane_id, asked.lane_id);
    assert_eq!(hub.link.begin_run(&lease).await.unwrap(), Begin::Idle);
    let start = hub.event(threadlane_core::ids::EventId(2)).await;
    assert_eq!(start.status, EventStatus::Skipped);
    assert_eq!(start.status_reason.as_deref(), Some(OFF_REASON));
    assert!(
        hub.db
            .deliverable(hub.clock.now(), 10)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn every_task_tool_refuses_a_stale_lease() {
    let (hub, stale, run) = lead_run(2).await;
    hub.clock.advance(PAST_LEASE);
    hub.core.sweep_once().await.unwrap();
    begin(&*hub.link).await;
    for (tool, arguments) in [
        (CREATE_TASK, task_args("late", &[])),
        (LIST_TASKS, json!({})),
        (CANCEL_TASK, json!({ "task_id": "T-0001" })),
        (UPDATE_TASK, json!({ "task_id": "T-0001" })),
    ] {
        let result = call(&hub, &stale, &run, "toolu_1", tool, arguments).await;
        assert_eq!(result, Err(ToolError::LeaseLost), "{tool}");
    }
    assert!(tasks(&hub).await.is_empty());
}

#[tokio::test]
async fn a_task_names_repositories_registered_in_its_project_and_runs_with_the_deny_rules() {
    let (hub, lease, run) = lead_run(2).await;
    assert!(run.deny_rules.is_empty(), "a lead has no shell to refuse");
    assert!(run.repositories.is_empty());
    assert_eq!(run.task_id, None);
    let general = hub.general().await;
    let app = hub
        .db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: general.id,
            name: "app".into(),
            remote_url: "/repos/app.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let elsewhere = hub
        .db
        .create_project(&threadlane_core::model::NewProject {
            name: "Elsewhere".into(),
            ..Default::default()
        })
        .await
        .unwrap();
    hub.db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: elsewhere.id,
            name: "other".into(),
            remote_url: "/repos/other.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();

    // Invariant 19: only a repository of the run's own project.
    let mut args = task_args("page", &[]);
    args["repositories"] = json!(["other"]);
    let refused = call(&hub, &lease, &run, "toolu_1", CREATE_TASK, args).await;
    assert_eq!(
        refused,
        Err(ToolError::InvalidArguments(
            "no repository \"other\" in this project; it has app".into()
        ))
    );
    assert!(tasks(&hub).await.is_empty(), "nothing was created");

    let mut args = task_args("page", &[]);
    args["repositories"] = json!(["app"]);
    call(&hub, &lease, &run, "toolu_2", CREATE_TASK, args)
        .await
        .unwrap();
    assert_eq!(task(&hub, "T-0001").await.repositories, vec![app.id]);
    finish_run(&hub, &lease, &run).await;

    let (lease, task_run) = begin(&*hub.link).await;
    assert_eq!(task_run.lane_kind, LaneKind::Task);
    assert_eq!(task_run.task_id, Some(TaskId(1)));
    assert_eq!(task_run.repositories, vec![app]);
    assert!(!task_run.remove_builtin_tools, "full access");
    assert_eq!(
        task_run.deny_rules,
        threadlane_core::backend::deny_rules_for_mode(Mode::OnRequest)
    );
    assert!(
        task_run
            .appended_instructions
            .contains("direct git push and gh pr create are blocked"),
        "layer 3"
    );

    // A subtask works in its parent's repositories unless it names others.
    let created = call(
        &hub,
        &lease,
        &task_run,
        "toolu_3",
        CREATE_TASK,
        json!({ "title": "part", "goal": "part is done" }),
    )
    .await
    .unwrap();
    assert_eq!(created["task_id"], "T-0002");
    assert_eq!(
        task(&hub, "T-0002").await.repositories,
        task(&hub, "T-0001").await.repositories
    );
}

#[tokio::test]
async fn the_lead_can_attach_repositories_and_wake_a_sleeping_task() {
    let (hub, lease, lead_run) = lead_run(2).await;
    let general = hub.general().await;
    let app = hub
        .db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: general.id,
            name: "app".into(),
            remote_url: "https://github.com/acme/app.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let mut args = task_args("page", &[]);
    args["repositories"] = json!([]);
    call(&hub, &lease, &lead_run, "create", CREATE_TASK, args)
        .await
        .unwrap();
    finish_run(&hub, &lease, &lead_run).await;

    let (lease, run) = begin(&*hub.link).await;
    assert!(run.repositories.is_empty());
    finish_run(&hub, &lease, &run).await;
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Sleeping);

    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    let arguments = json!({
        "task_id": "T-0001",
        "repositories": ["app", "app"],
        "wake": "Verify the existing PR head and resume the fix."
    });
    for _ in 0..2 {
        let updated = call(
            &hub,
            &lease,
            &run,
            "recover",
            UPDATE_TASK,
            arguments.clone(),
        )
        .await
        .unwrap();
        assert_eq!(updated["status"], "queued");
    }
    let recovered = task(&hub, "T-0001").await;
    assert_eq!(recovered.repositories, [app.id]);
    assert_eq!(recovered.waiting_reason, None);
    assert_eq!(
        hub.db
            .pending_events(recovered.lane_id)
            .await
            .unwrap()
            .len(),
        1
    );
    finish_run(&hub, &lease, &run).await;

    let (_, resumed) = begin(&*hub.link).await;
    assert_eq!(resumed.repositories, [app]);
    assert!(
        resumed
            .prompt
            .contains("Verify the existing PR head and resume the fix.")
    );
}

#[tokio::test]
async fn the_user_can_attach_a_repository_to_a_task_that_has_not_ended() {
    let (hub, lease, lead_run) = lead_run(2).await;
    let general = hub.general().await;
    let app = hub
        .db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: general.id,
            name: "app".into(),
            remote_url: "https://github.com/acme/app.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let mut args = task_args("page", &[]);
    args["repositories"] = json!([]);
    call(&hub, &lease, &lead_run, "create", CREATE_TASK, args)
        .await
        .unwrap();
    finish_run(&hub, &lease, &lead_run).await;
    let (lease, run) = begin(&*hub.link).await;
    assert!(run.repositories.is_empty());
    // Publishing with no repository leaves a blocker that outlasts the run (#625).
    let refused = call(
        &hub,
        &lease,
        &run,
        "publish",
        PUBLISH_BRANCH,
        json!({"repository": "app"}),
    )
    .await;
    assert!(
        matches!(&refused, Err(ToolError::Blocked(why)) if why.contains("Attach app")),
        "{refused:?}"
    );
    write_progress(&hub, &lease, &run, "T-0001").await;
    finish_run(&hub, &lease, &run).await;
    let sleeping = task(&hub, "T-0001").await;
    assert_eq!(sleeping.status, TaskStatus::Sleeping);
    let blocker = sleeping.publication_blocker.as_deref().unwrap();
    assert!(blocker.starts_with("Cannot publish: no repository is attached"));
    while let Some(lane) = hub.db.ready_lanes(hub.clock.now()).await.unwrap().first() {
        assert_ne!(*lane, sleeping.lane_id);
        let (lease, run) = begin(&*hub.link).await;
        finish_run(&hub, &lease, &run).await;
    }

    let attach = |names: &[&str]| TaskRequest::AttachRepositories {
        task: sleeping.id,
        repositories: names.iter().map(|name| (*name).to_owned()).collect(),
    };
    let unknown = hub.api.tasks(attach(&["other"])).await;
    assert!(
        matches!(&unknown, Err(ApiError::Invalid(why)) if why.contains("no repository")),
        "{unknown:?}"
    );
    let TaskReply::Task { task: attached } = hub.api.tasks(attach(&["app", "app"])).await.unwrap()
    else {
        panic!("a task");
    };
    assert_eq!(attached.repositories, [app.id]);
    assert_eq!(attached.publication_blocker, None);
    let again = hub.api.tasks(attach(&["app"])).await;
    assert!(
        matches!(&again, Err(ApiError::Invalid(why)) if why.contains("already")),
        "{again:?}"
    );

    // Attaching queues no run: the paused task stays as it was (#625).
    let paused = task(&hub, "T-0001").await;
    assert_eq!(paused.status, TaskStatus::Sleeping);
    assert!(
        hub.db
            .pending_events(paused.lane_id)
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        hub.db
            .ready_lanes(hub.clock.now())
            .await
            .unwrap()
            .is_empty()
    );

    hub.api
        .tasks(TaskRequest::Cancel { task: sleeping.id })
        .await
        .unwrap();
    let ended = hub.api.tasks(attach(&["app"])).await;
    assert!(
        matches!(&ended, Err(ApiError::Invalid(why)) if why.contains("is cancelled")),
        "{ended:?}"
    );
}

#[tokio::test]
async fn a_lead_wake_survives_the_active_implementation_finishing() {
    let (hub, lead, run) = lead_run(2).await;
    call(
        &hub,
        &lead,
        &run,
        "create",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lead, &run).await;

    let (lease, implementation) = begin(&*hub.link).await;
    write_progress(&hub, &lease, &implementation, "T-0001").await;
    hub.send("m-2", "Add a correction to T-0001").await;
    let (lead, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    let instruction = "Include the corrected total.";
    call(
        &hub,
        &lead,
        &run,
        "correct",
        UPDATE_TASK,
        json!({"task_id": "T-0001", "wake": instruction}),
    )
    .await
    .unwrap();
    finish_run(&hub, &lead, &run).await;

    call(
        &hub,
        &lease,
        &implementation,
        "first-result",
        FINISH_TASK,
        json!({"summary": "Original total"}),
    )
    .await
    .unwrap();
    hub.link
        .complete(&lease, implementation.run_id, None)
        .await
        .unwrap();

    let queued = task(&hub, "T-0001").await;
    assert_eq!(queued.status, TaskStatus::Queued);
    assert!(queued.result.is_none());
    assert!(task_results(&hub).await.is_empty());
    let Begin::Run(resumed) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("the pending wake should start a new implementation run");
    };
    assert!(resumed.prompt.contains(instruction));
    call(
        &hub,
        &lease,
        &resumed,
        "final-result",
        FINISH_TASK,
        json!({"summary": "Corrected total"}),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &resumed).await;
    let done = task(&hub, "T-0001").await;
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.result.unwrap()["summary"], "Corrected total");
}

#[tokio::test]
async fn a_lead_wake_reopens_a_finished_task_in_its_own_session() {
    let (hub, lead, run) = lead_run(2).await;
    call(
        &hub,
        &lead,
        &run,
        "create",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lead, &run).await;

    let (lease, first) = begin(&*hub.link).await;
    write_progress(&hub, &lease, &first, "T-0001").await;
    call(
        &hub,
        &lease,
        &first,
        "first-result",
        FINISH_TASK,
        json!({"summary": "Original total"}),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &first).await;
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Done);
    let reported = task_results(&hub).await.len();

    let (lead, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    let instruction = "The pull request's review found a wrong total.";
    for _ in 0..2 {
        let reopened = call(
            &hub,
            &lead,
            &run,
            "reopen",
            UPDATE_TASK,
            json!({"task_id": "T-0001", "wake": instruction}),
        )
        .await
        .unwrap();
        assert_eq!(reopened["status"], "queued");
    }
    finish_run(&hub, &lead, &run).await;
    let queued = task(&hub, "T-0001").await;
    assert!(queued.result.is_none());
    // The reopening notice and the instruction, each once.
    assert_eq!(
        hub.db.pending_events(queued.lane_id).await.unwrap().len(),
        2
    );

    let (lease, resumed) = begin(&*hub.link).await;
    assert_eq!(resumed.session_id, first.session_id);
    assert!(resumed.prompt.contains(instruction));
    assert!(resumed.prompt.contains("reopened T-0001"));
    call(
        &hub,
        &lease,
        &resumed,
        "final-result",
        FINISH_TASK,
        json!({"summary": "Corrected total"}),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &resumed).await;
    let done = task(&hub, "T-0001").await;
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(done.result.unwrap()["summary"], "Corrected total");
    // The lead hears of the second ending as well as the first.
    assert_eq!(task_results(&hub).await.len(), reported + 1);

    // The same call replayed after that ending leaves the new result alone.
    let (lead, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    let replayed = call(
        &hub,
        &lead,
        &run,
        "reopen",
        UPDATE_TASK,
        json!({"task_id": "T-0001", "wake": instruction}),
    )
    .await
    .unwrap();
    assert_eq!(replayed["status"], "done");
    let kept = task(&hub, "T-0001").await;
    assert_eq!(kept.result.unwrap()["summary"], "Corrected total");
    assert!(
        hub.db
            .pending_events(kept.lane_id)
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn an_attachment_during_review_applies_to_the_next_implementation_run() {
    let (hub, lead, run) = lead_run(2).await;
    let general = hub.general().await;
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: general.id,
            agent_id: reviewer.id,
            is_lead: false,
            mode: Some(Mode::OnRequest),
            max_parallel: 1,
        })
        .await
        .unwrap();
    let app = hub
        .db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: general.id,
            name: "app".into(),
            remote_url: "https://github.com/acme/app.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let mut args = task_args("page", &[]);
    args["repositories"] = json!([]);
    call(&hub, &lead, &run, "create", CREATE_TASK, args)
        .await
        .unwrap();
    finish_run(&hub, &lead, &run).await;

    let (lease, implementation) = begin(&*hub.link).await;
    write_progress(&hub, &lease, &implementation, "T-0001").await;
    let submitted = call(
        &hub,
        &lease,
        &implementation,
        "submit",
        FINISH_TASK,
        json!({
            "summary": "Local fix"
        }),
    )
    .await
    .unwrap();
    assert_eq!(submitted["submitted_for_review"], true);
    hub.link
        .complete(&lease, implementation.run_id, None)
        .await
        .unwrap();

    hub.send("m-2", "Attach app and continue T-0001").await;
    let (lead, run) = begin(&*hub.link).await;
    assert_eq!(run.lane_kind, LaneKind::Lead);
    call(
        &hub,
        &lead,
        &run,
        "attach",
        UPDATE_TASK,
        json!({
            "task_id": "T-0001", "repositories": ["app"], "wake": "Port the fix into app."
        }),
    )
    .await
    .unwrap();
    finish_run(&hub, &lead, &run).await;

    let Begin::Run(review) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("submitted work should still be reviewable");
    };
    assert!(review.review.is_some());
    assert!(
        review.repositories.is_empty(),
        "the submission had no attached repos"
    );
    call(
        &hub,
        &lease,
        &review,
        "verdict",
        "finish_review",
        json!({
            "verdict": "approved", "feedback": "The local fix is correct.", "checks": "rerun"
        }),
    )
    .await
    .unwrap();
    hub.link
        .complete(&lease, review.run_id, None)
        .await
        .unwrap();
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Queued);

    let Begin::Run(resumed) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("the lead's pending instruction should resume implementation");
    };
    assert!(resumed.review.is_none());
    assert_eq!(resumed.repositories, [app]);
    assert!(resumed.prompt.contains("Port the fix into app."));
}

/// Plan.md §5.4 item 5: a task lane that works in repositories is not
/// granted to a machine that is not logged in to `gh`, and the task says
/// why; a task without repositories is not held back by it.
#[tokio::test]
async fn a_task_with_repositories_waits_for_a_machine_logged_in_to_gh() {
    let (hub, lease, run) = lead_run(2).await;
    let general = hub.general().await;
    hub.db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: general.id,
            name: "app".into(),
            remote_url: "/repos/app.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let mut args = task_args("page", &[]);
    args["repositories"] = json!(["app"]);
    call(&hub, &lease, &run, "toolu_1", CREATE_TASK, args)
        .await
        .unwrap();
    finish_run(&hub, &lease, &run).await;

    let logged_out = threadlane_core::model::MachineReport {
        gh_login: false,
        ..usable_report()
    };
    hub.link.hello(&logged_out).await.unwrap();
    assert_eq!(hub.link.request_work().await.unwrap(), None);
    let waiting = task(&hub, "T-0001").await;
    assert_eq!(waiting.status, TaskStatus::Queued);
    assert_eq!(
        waiting.waiting_reason.as_deref(),
        Some(threadlane_store::NO_GH_REASON)
    );

    hub.hello().await;
    let (_, task_run) = begin(&*hub.link).await;
    assert_eq!(task_run.task_id, Some(TaskId(1)));
    assert_eq!(task(&hub, "T-0001").await.waiting_reason, None);
}

/// #793: a task naming a repository its project does not register has no
/// worktree to start in, so its lane is not granted and the task says which
/// repository is missing, instead of running in an empty lane folder.
#[tokio::test]
async fn a_task_whose_target_repository_is_not_attached_is_blocked_and_does_not_start() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let engineer = engineer(&hub, 2).await;
    let missing = threadlane_core::ids::RepositoryId(99);
    let blocked = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: hub.general().await.id,
                agent_id: engineer,
                title: "Fix the widget".into(),
                goal: "Fix the widget in the unattached repository".into(),
                repositories: vec![missing],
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

    assert_eq!(hub.link.request_work().await.unwrap(), None);
    let waiting = task(&hub, &blocked.id.to_string()).await;
    assert_eq!(waiting.status, TaskStatus::Queued);
    assert_eq!(
        waiting.waiting_reason,
        Some(format!(
            "{}{missing}",
            threadlane_store::UNATTACHED_REPO_REASON
        ))
    );
    assert_eq!(
        waiting.waiting_reason.as_deref(),
        Some(format!("target repo not attached: {missing}").as_str())
    );
    assert!(
        hub.db.lane_runs(blocked.lane_id).await.unwrap().is_empty(),
        "no run starts for a task without a worktree for its repository"
    );
}

#[tokio::test]
async fn a_lead_must_choose_even_when_registrations_share_a_remote() {
    let (hub, lease, run) = lead_run(2).await;
    let project = hub.general().await;
    for (name, remote) in [
        ("widgets-main", "https://github.com/acme/widgets.git"),
        ("widgets-stable", "git@github.com:acme/widgets.git"),
    ] {
        hub.db
            .create_repository(&threadlane_core::model::NewRepository {
                project_id: project.id,
                name: name.into(),
                remote_url: remote.into(),
                default_branch: "main".into(),
                protected_branches: Vec::new(),
            })
            .await
            .unwrap();
    }
    let args = task_args("Fix the build", &[]);
    let refused = call(&hub, &lease, &run, "create", CREATE_TASK, args).await;
    assert!(
        matches!(&refused, Err(ToolError::InvalidArguments(reason))
            if reason.contains("widgets-main") && reason.contains("widgets-stable")
                && reason.contains("repositories: []")),
        "{refused:?}"
    );
    assert!(tasks(&hub).await.is_empty());
}

/// #836: a task whose goal names a repository of its project but attaches
/// none would start with no worktree, so `create_task` refuses it and says
/// how to attach the repository; an explicit empty list still creates it.
#[tokio::test]
async fn a_task_naming_a_registered_repository_it_does_not_attach_is_refused() {
    let (hub, lease, run) = lead_run(2).await;
    let project = hub.general().await;
    let widgets = hub
        .db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: project.id,
            name: "widgets-main".into(),
            remote_url: "git@github.com:Acme/Widgets.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    let mut args = task_args("Fix #12", &[]);
    args["goal"] = json!("Fix issue #12 in acme/widgets and open a PR.");
    let refused = call(&hub, &lease, &run, "toolu_1", CREATE_TASK, args.clone()).await;
    let Err(ToolError::InvalidArguments(reason)) = refused else {
        panic!("{refused:?}")
    };
    assert!(
        reason.contains("acme/widgets")
            && reason.contains("widgets-main")
            && reason.contains("without a worktree"),
        "{reason}"
    );
    // A null list names no repository either.
    let mut null = args.clone();
    null["repositories"] = Json::Null;
    let refused = call(&hub, &lease, &run, "toolu_0", CREATE_TASK, null).await;
    assert!(
        matches!(&refused, Err(ToolError::InvalidArguments(reason)) if reason.contains("acme/widgets")),
        "{refused:?}"
    );
    assert!(tasks(&hub).await.is_empty(), "nothing was created");

    // A longer name that only starts with the slug is another repository.
    let mut other = task_args("Fix gadgets", &[]);
    other["goal"] = json!("Fix acme/widgets-legacy, which is not registered here.");
    let refused = call(&hub, &lease, &run, "toolu_2", CREATE_TASK, other).await;
    assert!(
        matches!(&refused, Err(ToolError::InvalidArguments(reason))
            if !reason.contains("acme/widgets") && reason.contains("widgets-main")),
        "{refused:?}"
    );

    let mut attached = args.clone();
    attached["repositories"] = json!(["widgets-main"]);
    call(&hub, &lease, &run, "toolu_3", CREATE_TASK, attached)
        .await
        .unwrap();
    let mut none = args;
    none["repositories"] = json!([]);
    call(&hub, &lease, &run, "toolu_4", CREATE_TASK, none)
        .await
        .unwrap();
    let created = tasks(&hub).await;
    assert_eq!(created.len(), 2, "{created:?}");
    assert_eq!(task(&hub, "T-0001").await.repositories, vec![widgets.id]);
    assert!(task(&hub, "T-0002").await.repositories.is_empty());
}

#[tokio::test]
async fn list_tasks_lists_unfinished_and_recent_tasks_in_pages_and_one_in_full() {
    let (hub, lease, run) = lead_run(2).await;
    for n in 1..=14 {
        call(
            &hub,
            &lease,
            &run,
            &format!("create-{n}"),
            CREATE_TASK,
            task_args(&format!("t{n}"), &[]),
        )
        .await
        .unwrap();
    }
    // T-0001 finishes last, so it is among the recent ones though created first.
    for n in (2..=13).chain([1]) {
        if n == 1 {
            hub.clock.advance(std::time::Duration::from_secs(60));
        }
        call(
            &hub,
            &lease,
            &run,
            &format!("cancel-{n}"),
            CANCEL_TASK,
            json!({ "task_id": n }),
        )
        .await
        .unwrap();
    }
    let list =
        |id: &'static str, arguments: Json| call(&hub, &lease, &run, id, LIST_TASKS, arguments);
    let ids = |listed: &Json| -> Vec<String> {
        listed["tasks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|task| task["task_id"].as_str().unwrap().to_owned())
            .collect()
    };

    // The default: the 10 most recently finished tasks and the unfinished one.
    let listed = list("l-1", json!({})).await.unwrap();
    let expected: Vec<String> = [1]
        .into_iter()
        .chain(5..=14)
        .map(|n| format!("T-{n:04}"))
        .collect();
    assert_eq!(ids(&listed), expected);
    assert_eq!(listed["total"], 11);
    assert_eq!(listed.get("next_offset"), None);
    assert!(
        listed["hidden_finished"]
            .as_str()
            .unwrap()
            .contains("all: true")
    );
    assert_eq!(listed["tasks"][0].get("goal"), None);
    assert_eq!(listed["tasks"][0]["agent"], ENGINEER);

    let hidden = listed["hidden_finished"].as_str().unwrap();
    assert!(hidden.starts_with("3 older finished tasks"));

    // An offset past the end still returns the count of the filtered snapshot.
    let past_default = list("l-far", json!({ "offset": usize::MAX }))
        .await
        .unwrap();
    assert!(ids(&past_default).is_empty());
    assert_eq!(past_default["total"], 11);
    assert_eq!(past_default["hidden_finished"], listed["hidden_finished"]);

    // Pages of the full list, to the end.
    let first = list("l-2", json!({ "all": true, "limit": 5 }))
        .await
        .unwrap();
    assert_eq!(
        ids(&first),
        ["T-0001", "T-0002", "T-0003", "T-0004", "T-0005"]
    );
    assert_eq!(
        (first["total"].clone(), first["next_offset"].clone()),
        (json!(14), json!(5))
    );
    assert!(first["more"].as_str().unwrap().contains("offset 5"));
    let last = list("l-3", json!({ "all": true, "offset": 10, "limit": 5 }))
        .await
        .unwrap();
    assert_eq!(ids(&last), ["T-0011", "T-0012", "T-0013", "T-0014"]);
    assert_eq!((last.get("next_offset"), last.get("more")), (None, None));
    let past = list("l-4", json!({ "all": true, "offset": 14 }))
        .await
        .unwrap();
    assert!(ids(&past).is_empty());
    assert_eq!(past.get("hidden_finished"), None);

    let full = list("l-5", json!({ "task_id": "T-0001" })).await.unwrap();
    assert_eq!(full["goal"], "t1 is done");
    assert_eq!(full["agent"], ENGINEER);
    for bad in [
        json!({ "all": "yes" }),
        json!({ "limit": 0 }),
        json!({ "limit": 201 }),
        json!({ "offset": -1 }),
        json!({ "task_id": "T-0099" }),
    ] {
        assert!(
            matches!(
                list("l-bad", bad.clone()).await,
                Err(ToolError::InvalidArguments(_))
            ),
            "{bad}"
        );
    }
}

#[tokio::test]
async fn list_tasks_continues_after_the_last_wire_entry_not_the_sql_limit() {
    let (hub, lease, run) = lead_run(2).await;
    let wide = "😀".repeat(196);
    for n in 1..=35 {
        call(
            &hub,
            &lease,
            &run,
            &format!("create-{n}"),
            CREATE_TASK,
            task_args(&format!("{n} {wide}"), &[]),
        )
        .await
        .unwrap();
    }
    let args = json!({ "all": true, "limit": 35 });
    let first = call(&hub, &lease, &run, "page-one", LIST_TASKS, args)
        .await
        .unwrap();
    let len = first["tasks"].as_array().unwrap().len();
    assert!((1..35).contains(&len));
    assert_eq!(first["total"], 35);
    assert_eq!(first["next_offset"], len);
    let second = call(
        &hub,
        &lease,
        &run,
        "page-two",
        LIST_TASKS,
        json!({ "all": true, "limit": 35, "offset": len }),
    )
    .await
    .unwrap();
    let rows = second["tasks"].as_array().unwrap();
    assert_eq!(rows[0]["task_id"], format!("T-{:04}", len + 1));
    assert_eq!(len + rows.len(), 35);
    assert_eq!(second.get("next_offset"), None);
}

#[tokio::test]
async fn a_long_memory_file_is_viewed_in_pages_and_its_writer_is_warned() {
    let (hub, lease, run) = lead_run(1).await;
    let line = format!("{}\n", "word ".repeat(19));
    let long = format!("# Long\nA long note.\n{}", line.repeat(500));
    assert!(long.len() > 45_000);
    let written = call(
        &hub,
        &lease,
        &run,
        "w-1",
        MEMORY_CREATE,
        json!({ "path": "project/notes/long.md", "content": long }),
    )
    .await
    .unwrap();
    assert!(written["warning"].as_str().unwrap().contains("pages"));
    let small = call(
        &hub,
        &lease,
        &run,
        "w-2",
        MEMORY_CREATE,
        json!({ "path": "project/notes/small.md", "content": "# Small\nA small note." }),
    )
    .await
    .unwrap();
    assert_eq!(small.get("warning"), None);

    let mut read = String::new();
    let mut offset = 0;
    let mut pages = 0;
    loop {
        let page = call(
            &hub,
            &lease,
            &run,
            &format!("v-{offset}"),
            MEMORY_VIEW,
            json!({ "path": "project/notes/long.md", "offset": offset }),
        )
        .await
        .unwrap();
        let content = page["content"].as_str().unwrap();
        assert!(content.chars().count() <= 20_000);
        assert!(page.to_string().len() < 25_000);
        assert_eq!(page["total"], long.chars().count());
        read.push_str(content);
        pages += 1;
        match page.get("next_offset") {
            Some(next) => {
                assert!(content.ends_with('\n'), "a page ends at a line break");
                assert!(page["more"].as_str().unwrap().contains("memory_view"));
                offset = usize::try_from(next.as_u64().unwrap()).unwrap();
            }
            None => break,
        }
    }
    assert_eq!(read, long);
    assert_eq!(pages, 3);

    let whole = call(
        &hub,
        &lease,
        &run,
        "v-small",
        MEMORY_VIEW,
        json!({ "path": "project/notes/small.md" }),
    )
    .await
    .unwrap();
    assert_eq!(whole["content"], "# Small\nA small note.");
    assert_eq!((whole.get("total"), whole.get("next_offset")), (None, None));
    let listed = call(
        &hub,
        &lease,
        &run,
        "v-dir",
        MEMORY_VIEW,
        json!({ "path": "project/notes", "limit": 1 }),
    )
    .await
    .unwrap();
    assert_eq!(listed["files"].as_array().unwrap().len(), 1);
    assert_eq!(listed["next_offset"], 1);
}

#[tokio::test]
async fn a_queued_task_that_never_ran_can_go_to_another_working_agent() {
    let (hub, lease, run) = lead_run(2).await;
    call(
        &hub,
        &lease,
        &run,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;
    let queued = task(&hub, "T-0001").await;
    let writer = hub
        .db
        .create_agent(&NewAgent::named("Writer", "writer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: hub.general().await.id,
            agent_id: writer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    hub.db
        .create_agent(&NewAgent::named("Loner", "loner"))
        .await
        .unwrap();
    let reassign = |agent: &str| TaskRequest::Reassign {
        task: queued.id,
        agent: agent.to_owned(),
    };

    let unbound = hub.api.tasks(reassign("Loner")).await;
    assert!(
        matches!(&unbound, Err(ApiError::Invalid(why)) if why.contains("not bound")),
        "{unbound:?}"
    );
    let TaskReply::Task { task: moved } = hub.api.tasks(reassign("Writer")).await.unwrap() else {
        panic!("a task");
    };
    assert_eq!(moved.agent_id, writer.id);
    assert_eq!(moved.status, TaskStatus::Queued);

    // Once it has run, its session stays with the agent that started it.
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.task_id, Some(queued.id));
    let failure = RunFailure::Error {
        message: "the build broke".into(),
    };
    hub.link.fail(&lease, run.run_id, &failure).await.unwrap();
    hub.link.release(&lease).await.unwrap();
    assert_eq!(task(&hub, "T-0001").await.status, TaskStatus::Queued);
    let started = hub.api.tasks(reassign(ENGINEER)).await;
    assert!(
        matches!(&started, Err(why) if why.to_string().contains("already started")),
        "{started:?}"
    );
    assert_eq!(task(&hub, "T-0001").await.agent_id, writer.id);
}

#[tokio::test]
async fn a_queued_task_held_by_a_usage_limit_can_go_to_another_agent() {
    // #776: a task whose only run stopped at its account's usage limit has
    // not started, so the lead, or you, may give it to another agent.
    let (hub, lead_lease, lead) = lead_run(2).await;
    call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    let writer = hub
        .db
        .create_agent(&NewAgent::named("Writer", "writer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: hub.general().await.id,
            agent_id: writer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();

    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.agent_name, ENGINEER);
    let blocked_session = run.session_id;
    // The session starting and the limit itself are not work.
    journal(
        &hub,
        &lease,
        &run,
        &[
            json!({"type": "session_started", "native_session_id": "native-1"}),
            json!({"type": "usage_limit", "resets_at": null}),
        ],
    )
    .await;
    hub.link
        .fail(&lease, run.run_id, &RunFailure::UsageLimit)
        .await
        .unwrap();
    hub.link.release(&lease).await.unwrap();
    let queued = task(&hub, "T-0001").await;
    assert_eq!(queued.status, TaskStatus::Queued);

    // Without an agent there is nothing to retry: the task did not fail.
    let unnamed = call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_2",
        RETRY_TASK,
        json!({ "task_id": "T-0001" }),
    )
    .await;
    assert!(
        matches!(&unnamed, Err(ToolError::InvalidArguments(why)) if why.contains("name another agent")),
        "{unnamed:?}"
    );
    let moved = call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_3",
        RETRY_TASK,
        json!({ "task_id": "T-0001", "agent": "Writer" }),
    )
    .await
    .unwrap();
    assert_eq!(moved["status"], "queued", "{moved}");
    assert_eq!(task(&hub, "T-0001").await.agent_id, writer.id);
    // You can move it too, from the app.
    let TaskReply::Task { task: back } = hub
        .api
        .tasks(TaskRequest::Reassign {
            task: queued.id,
            agent: ENGINEER.to_owned(),
        })
        .await
        .unwrap()
    else {
        panic!("a task");
    };
    assert_eq!(back.agent_id, queued.agent_id);
    call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_4",
        RETRY_TASK,
        json!({ "task_id": "T-0001", "agent": "Writer" }),
    )
    .await
    .unwrap();

    // The new agent starts a session of its own; once it has worked on the
    // task, the task stays with it.
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.task_id, Some(queued.id));
    assert_eq!(run.agent_name, "Writer");
    assert_ne!(run.session_id, blocked_session);
    let failure = RunFailure::Error {
        message: "the build broke".into(),
    };
    hub.link.fail(&lease, run.run_id, &failure).await.unwrap();
    hub.link.release(&lease).await.unwrap();
    let started = call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_5",
        RETRY_TASK,
        json!({ "task_id": "T-0001", "agent": ENGINEER }),
    )
    .await;
    assert!(
        matches!(&started, Err(why) if why.to_string().contains("already started")),
        "{started:?}"
    );
    assert_eq!(task(&hub, "T-0001").await.agent_id, writer.id);
}

/// Mirrors `entries` into `run`'s journal, as the runner does.
async fn journal(hub: &TestHub, lease: &Lease, run: &RunAssignment, entries: &[Json]) {
    let at = hub.clock.now();
    let entries: Vec<JournalEntry> = entries
        .iter()
        .zip(1..)
        .map(|(entry, seq)| JournalEntry {
            run_id: run.run_id,
            seq,
            at,
            entry: entry.clone(),
        })
        .collect();
    hub.link.append(lease, &entries).await.unwrap();
}

/// A queued task whose lead may reassign it, and a Writer to reassign it to.
async fn writer(hub: &TestHub) -> AgentId {
    let writer = hub
        .db
        .create_agent(&NewAgent::named("Writer", "writer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: hub.general().await.id,
            agent_id: writer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    writer.id
}

#[tokio::test]
async fn a_usage_limit_after_a_tool_call_keeps_the_task_with_its_agent() {
    // #778 review: the run used a tool, and the runner kept its file
    // changes, before the account reached its limit. The session holds that
    // conversation, so the task has started and stays with its agent.
    let (hub, lead_lease, lead) = lead_run(2).await;
    call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    writer(&hub).await;
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.agent_name, ENGINEER);
    journal(
        &hub,
        &lease,
        &run,
        &[
            json!({"type": "session_started", "native_session_id": "native-1"}),
            json!({"type": "tool_use", "call_id": "c1", "name": "Edit", "input": {"file": "page.rs"}}),
            json!({"type": "tool_result", "call_id": "c1", "output": "ok", "is_error": false}),
            json!({"type": "usage_limit", "resets_at": null}),
        ],
    )
    .await;
    hub.link
        .fail(&lease, run.run_id, &RunFailure::UsageLimit)
        .await
        .unwrap();
    hub.link.release(&lease).await.unwrap();
    let queued = task(&hub, "T-0001").await;
    assert_eq!(queued.status, TaskStatus::Queued);

    let moved = call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_2",
        RETRY_TASK,
        json!({ "task_id": "T-0001", "agent": "Writer" }),
    )
    .await;
    assert!(
        matches!(&moved, Err(why) if why.to_string().contains("already started")),
        "{moved:?}"
    );
    let from_app = hub
        .api
        .tasks(TaskRequest::Reassign {
            task: queued.id,
            agent: "Writer".to_owned(),
        })
        .await;
    assert!(from_app.is_err(), "{from_app:?}");
    assert_eq!(task(&hub, "T-0001").await.agent_id, queued.agent_id);
    // Its session stays open for the agent to go on with.
    let (lease, rerun) = begin(&*hub.link).await;
    assert_eq!(rerun.task_id, Some(queued.id));
    assert_eq!(rerun.agent_name, ENGINEER);
    assert_eq!(rerun.session_id, run.session_id);
    hub.link.release(&lease).await.unwrap();
}

#[tokio::test]
async fn a_repeated_reassignment_from_a_resumed_lead_session_keeps_your_choice() {
    // #778 review: the lead reassigns a task held by a usage limit, then you
    // choose another agent. The lead's runner dies, and its resumed session
    // repeats the call with the same id in a new run: that changes nothing.
    let (hub, lead_lease, lead) = lead_run(2).await;
    call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_1",
        CREATE_TASK,
        task_args("page", &[]),
    )
    .await
    .unwrap();
    let writer = writer(&hub).await;
    let (lease, run) = begin(&*hub.link).await;
    hub.link
        .fail(&lease, run.run_id, &RunFailure::UsageLimit)
        .await
        .unwrap();
    hub.link.release(&lease).await.unwrap();
    let engineer = task(&hub, "T-0001").await.agent_id;

    let reassign = json!({ "task_id": "T-0001", "agent": "Writer" });
    call(
        &hub,
        &lead_lease,
        &lead,
        "toolu_2",
        RETRY_TASK,
        reassign.clone(),
    )
    .await
    .unwrap();
    assert_eq!(task(&hub, "T-0001").await.agent_id, writer);
    let TaskReply::Task { task: chosen } = hub
        .api
        .tasks(TaskRequest::Reassign {
            task: task(&hub, "T-0001").await.id,
            agent: ENGINEER.to_owned(),
        })
        .await
        .unwrap()
    else {
        panic!("a task");
    };
    assert_eq!(chosen.agent_id, engineer);

    hub.clock.advance(PAST_LEASE);
    hub.core.sweep_once().await.unwrap();
    let (lease, rerun) = loop {
        let (lease, next) = begin(&*hub.link).await;
        if next.lane_kind == LaneKind::Lead {
            break (lease, next);
        }
        hub.link.release(&lease).await.unwrap();
    };
    assert_eq!(rerun.session_id, lead.session_id);
    assert_ne!(rerun.run_id, lead.run_id);
    let repeated = call(&hub, &lease, &rerun, "toolu_2", RETRY_TASK, reassign)
        .await
        .unwrap();
    assert_eq!(repeated["status"], "queued", "{repeated}");
    assert_eq!(task(&hub, "T-0001").await.agent_id, engineer, "your choice");
}

/// #790: a task hands a separate finding to a subtask. The runner turns
/// `start_from` into start patches; the hub keeps them with the subtask and
/// gives them to its runs, and refuses them anywhere else.
#[tokio::test]
async fn a_task_hands_commits_to_a_subtask_it_creates() {
    let (hub, lease, run) = lead_run(2).await;
    let general = hub.general().await;
    let mut repositories = Vec::new();
    for name in ["app", "docs"] {
        repositories.push(
            hub.db
                .create_repository(&threadlane_core::model::NewRepository {
                    project_id: general.id,
                    name: name.into(),
                    remote_url: format!("/repos/{name}.git"),
                    default_branch: "main".into(),
                    protected_branches: Vec::new(),
                })
                .await
                .unwrap(),
        );
    }
    let (app, docs) = (repositories[0].id, repositories[1].id);
    let patch = |repository: threadlane_core::ids::RepositoryId| json!([{ "repository": repository, "base": "a".repeat(40), "patch": "From 1\n" }]);

    // A lead has no worktree to hand commits from.
    let mut args = task_args("page", &[]);
    args["repositories"] = json!(["app"]);
    args["start_from"] = json!({ "app": "finding-2" });
    args["start_patches"] = patch(app);
    let refused = call(&hub, &lease, &run, "lead-start", CREATE_TASK, args).await;
    assert!(
        matches!(&refused, Err(ToolError::InvalidArguments(why)) if why.contains("only from inside a task")),
        "{refused:?}"
    );
    let mut args = task_args("page", &[]);
    args["repositories"] = json!(["app"]);
    call(&hub, &lease, &run, "toolu_1", CREATE_TASK, args)
        .await
        .unwrap();
    finish_run(&hub, &lease, &run).await;

    let (lease, task_run) = begin(&*hub.link).await;
    assert_eq!(task_run.task_id, Some(TaskId(1)));
    assert!(task_run.start_patches.is_empty());
    for (arguments, says) in [
        (
            json!({ "title": "x", "goal": "x", "start_patches": patch(app) }),
            "set by the system",
        ),
        (
            json!({ "title": "x", "goal": "x", "start_from": { "app": "finding-2" } }),
            "could not read start_from",
        ),
        (
            json!({ "title": "x", "goal": "x", "start_from": { "docs": "f" }, "start_patches": patch(docs) }),
            "does not work in",
        ),
        (
            json!({ "title": "x", "goal": "x", "start_from": "finding-2" }),
            "must map repository names",
        ),
    ] {
        let refused = call(&hub, &lease, &task_run, says, CREATE_TASK, arguments).await;
        assert!(
            matches!(&refused, Err(ToolError::InvalidArguments(why)) if why.contains(says)),
            "{says}: {refused:?}"
        );
    }
    assert_eq!(tasks(&hub).await.len(), 1, "nothing else was created");

    let created = call(
        &hub,
        &lease,
        &task_run,
        "toolu_2",
        CREATE_TASK,
        json!({
            "title": "second finding",
            "goal": "the second finding has its own PR",
            "start_from": { "app": "finding-2" },
            "start_patches": patch(app),
        }),
    )
    .await
    .unwrap();
    assert_eq!(created["task_id"], "T-0002");
    assert_eq!(created["parent_task_id"], "T-0001");
    let handed: Vec<threadlane_core::workspace::StartPatch> =
        serde_json::from_value(patch(app)).unwrap();
    assert_eq!(hub.db.start_patches(TaskId(2)).await.unwrap(), handed);
    assert!(hub.db.start_patches(TaskId(1)).await.unwrap().is_empty());
    finish_run(&hub, &lease, &task_run).await;

    let (_lease, sub_run) = begin(&*hub.link).await;
    assert_eq!(sub_run.task_id, Some(TaskId(2)));
    assert_eq!(sub_run.start_patches, handed, "the subtask's runs get them");
}

#[tokio::test]
async fn a_review_at_its_usage_limit_waits_for_the_reset_and_says_when() {
    // #796: a review whose Reviewer has no free account does not start new
    // runs in a loop; its lane waits for the reset, which the task shows.
    let hub = TestHub::with(Default::default(), std::sync::Arc::new(NoHooks)).await;
    hub.hello().await;
    let project = hub.general().await;
    let engineer = engineer(&hub, 1).await;
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Checker", "reviewer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: project.id,
            agent_id: reviewer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    let report = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: project.id,
                agent_id: engineer,
                title: "Draft report".into(),
                goal: "Draft a report".into(),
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
    let id = report.id.to_string();
    let (lease, run) = begin(&*hub.link).await;
    write_progress(&hub, &lease, &run, &id).await;
    call(
        &hub,
        &lease,
        &run,
        "finish",
        FINISH_TASK,
        json!({"summary": "Ready"}),
    )
    .await
    .unwrap();
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    hub.link.release(&lease).await.unwrap();
    assert_eq!(task(&hub, &id).await.status, TaskStatus::InReview);

    let resets_at = hub.clock.now() + std::time::Duration::from_secs(3600);
    let (lease, review) = begin(&*hub.link).await;
    assert_eq!(review.agent_name, "Checker");
    hub.link
        .account(
            &lease,
            threadlane_core::model::BackendKind::Claude,
            Some("me@example.com"),
            Some(resets_at),
        )
        .await
        .unwrap();
    hub.link
        .fail(&lease, review.run_id, &RunFailure::UsageLimit)
        .await
        .unwrap();
    hub.link.release(&lease).await.unwrap();

    let held = task(&hub, &id).await;
    assert_eq!(held.status, TaskStatus::InReview);
    assert_eq!(
        held.waiting_reason.as_deref(),
        Some(
            format!(
                "blocked: usage limit, resets at {}",
                threadlane_hub::format_time(resets_at)
            )
            .as_str()
        )
    );
    // The cooled account holds it: no run starts, and checking again keeps
    // the reset time on the task rather than the bare blocked reason.
    assert_eq!(hub.link.request_work().await.unwrap(), None);
    hub.clock
        .set(resets_at - std::time::Duration::from_millis(1));
    assert_eq!(hub.link.request_work().await.unwrap(), None, "still held");
    assert_eq!(task(&hub, &id).await.waiting_reason, held.waiting_reason);

    // An account signed in before the reset runs the review at once.
    hub.link
        .hello(&report_with(threadlane_core::backend::Probe {
            installed: true,
            version: Some("2.1.325".into()),
            logged_in: true,
            account_label: Some("fresh@example.com".into()),
            usage: Vec::new(),
        }))
        .await
        .unwrap();
    let (_, again) = begin(&*hub.link).await;
    assert_eq!(
        again.agent_name, "Checker",
        "the review runs on the fresh account"
    );
    assert_eq!(task(&hub, &id).await.waiting_reason, None);
}

/// A hub with an Engineer and a Reviewer, and one queued task of the
/// Engineer's with no repository attached, as in #801.
async fn unattached_review_task() -> (TestHub, Task) {
    let hub = TestHub::with(
        threadlane_hub::HubSettings {
            reviewer: Some("Reviewer".into()),
            ..Default::default()
        },
        std::sync::Arc::new(NoHooks),
    )
    .await;
    hub.hello().await;
    let engineer = engineer(&hub, 1).await;
    let project = hub.general().await;
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: project.id,
            agent_id: reviewer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    let created = hub
        .db
        .create_task(
            None,
            &NewTask {
                project_id: project.id,
                agent_id: engineer,
                title: "Fix the page".into(),
                goal: "Fix the page in app".into(),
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
    (hub, created)
}

/// Begins the next run of `task`'s lane, finishing any lead run first.
async fn begin_task_run(hub: &TestHub, task: &Task) -> (Lease, RunAssignment) {
    loop {
        let (lease, run) = begin(&*hub.link).await;
        if run.task_id == Some(task.id) {
            return (lease, run);
        }
        assert_eq!(run.lane_kind, LaneKind::Lead, "{run:?}");
        finish_run(hub, &lease, &run).await;
    }
}

/// The owner messages task `task` directly.
async fn message_task(hub: &TestHub, task: &Task, id: &str, text: &str) {
    hub.api
        .send_message(&threadlane_core::client::UserMessage {
            project: None,
            text: text.to_owned(),
            images: Vec::new(),
            client_message_id: id.to_owned(),
            task: Some(task.id),
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn a_task_finished_as_blocked_skips_review_and_waits_for_the_owner() {
    let (hub, created) = unattached_review_task().await;
    let id = created.id.to_string();
    let (lease, run) = begin_task_run(&hub, &created).await;
    write_progress(&hub, &lease, &run, &id).await;
    let invalid = call(
        &hub,
        &lease,
        &run,
        "bad",
        FINISH_TASK,
        json!({"summary": "No repository", "blocked": "yes"}),
    )
    .await;
    assert!(
        matches!(&invalid, Err(ToolError::InvalidArguments(why)) if why.contains("blocked")),
        "{invalid:?}"
    );
    let finished = call(
        &hub,
        &lease,
        &run,
        "blocked",
        FINISH_TASK,
        json!({"summary": "No repository is attached, so I cannot start. Attach app.", "blocked": true}),
    )
    .await
    .unwrap();
    assert_eq!(finished["blocked"], true, "{finished}");
    assert!(finished.get("submitted_for_review").is_none(), "{finished}");
    finish_run(&hub, &lease, &run).await;

    // No review round: the task waits on you with the agent's reason.
    let waiting = task(&hub, &id).await;
    assert_eq!(waiting.status, TaskStatus::WaitingOnYou);
    assert_eq!(waiting.result, None);
    let reason = waiting.waiting_reason.clone().unwrap();
    assert!(
        reason.starts_with(threadlane_store::BLOCKED_FINISH_REASON)
            && reason.contains("Attach app"),
        "{reason}"
    );
    assert!(hub.db.task_reviews(created.id).await.unwrap().is_empty());
    // The lead hears of it, and nothing runs the task until you answer.
    let told = task_results(&hub).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].payload["blocked"], true);
    assert_eq!(told[0].payload["status"], "waiting_on_you");
    while let Some(lane) = hub.db.ready_lanes(hub.clock.now()).await.unwrap().first() {
        assert_ne!(*lane, waiting.lane_id);
        let (lease, run) = begin(&*hub.link).await;
        finish_run(&hub, &lease, &run).await;
    }
    // A stale follow-up timer does not end the pause: the blocker is unfixed.
    hub.insert(|event| {
        event.lane_id = waiting.lane_id;
        event.kind = EventKind::TimerFired;
        event.payload = json!({"instruction": "check back"});
    })
    .await;
    let still = task(&hub, &id).await;
    assert_eq!(still.status, TaskStatus::WaitingOnYou);
    assert_eq!(still.waiting_reason.as_deref(), Some(reason.as_str()));
    assert!(
        !hub.db
            .ready_lanes(hub.clock.now())
            .await
            .unwrap()
            .contains(&waiting.lane_id)
    );

    // Your message resumes it.
    message_task(&hub, &created, "m-resume", "Attached; continue").await;
    assert_eq!(task(&hub, &id).await.status, TaskStatus::Queued);
    let (lease, resumed) = begin_task_run(&hub, &created).await;
    assert!(resumed.review.is_none());
    assert!(resumed.prompt.contains("Attached; continue"));
    hub.link
        .complete(&lease, resumed.run_id, None)
        .await
        .unwrap();
}

/// Submits `created` for review, then ends [`MAX_LEASE_ENDINGS`] review
/// runs in a row by letting their lease lapse, which pauses the review
/// (#792). Returns the task as it was submitted.
///
/// [`MAX_LEASE_ENDINGS`]: threadlane_store::MAX_LEASE_ENDINGS
async fn pause_review_after_lease_endings(hub: &TestHub, created: &Task) -> Task {
    let id = created.id.to_string();
    let (lease, run) = begin_task_run(hub, created).await;
    write_progress(hub, &lease, &run, &id).await;
    let submitted = call(
        hub,
        &lease,
        &run,
        "f1",
        FINISH_TASK,
        json!({"summary": "Fixed"}),
    )
    .await
    .unwrap();
    assert_eq!(submitted["submitted_for_review"], true, "{submitted}");
    hub.link.complete(&lease, run.run_id, None).await.unwrap();
    let submitted = task(hub, &id).await;
    assert_eq!(submitted.status, TaskStatus::InReview);

    // Each review run's lease ends before it finishes.
    let cap = threadlane_store::MAX_LEASE_ENDINGS;
    for ending in 1..=cap {
        let review = if ending == 1 {
            let Begin::Run(review) = hub.link.begin_run(&lease).await.unwrap() else {
                panic!("the review never started");
            };
            *review
        } else {
            begin_task_run(hub, created).await.1
        };
        assert!(review.review.is_some(), "ending {ending}");
        hub.clock.advance(PAST_LEASE);
        hub.core.sweep_once().await.unwrap();
        // Repeated host losses back the lane off (#953): wait it out.
        hub.clock.advance(threadlane_store::HOST_LOSS_BACKOFF_MAX);
    }
    submitted
}

#[tokio::test]
async fn review_runs_whose_lease_keeps_ending_pause_the_review_for_the_owner() {
    let (hub, created) = unattached_review_task().await;
    let id = created.id.to_string();
    let cap = threadlane_store::MAX_LEASE_ENDINGS;
    let submitted = pause_review_after_lease_endings(&hub, &created).await;

    // The review stops retrying, keeps the submitted result, and says why once.
    let paused = task(&hub, &id).await;
    assert_eq!(paused.status, TaskStatus::InReview);
    assert_eq!(paused.result, submitted.result);
    let reason = paused.waiting_reason.clone().unwrap();
    assert!(
        reason.starts_with(threadlane_store::LEASE_PAUSE_REASON)
            && reason.contains(&format!("{cap} runs in a row")),
        "{reason}"
    );
    while let Some(lane) = hub.db.ready_lanes(hub.clock.now()).await.unwrap().first() {
        assert_ne!(*lane, paused.lane_id, "a paused review must not run");
        let (lease, run) = begin(&*hub.link).await;
        finish_run(&hub, &lease, &run).await;
    }
    let told: Vec<_> = task_results(&hub)
        .await
        .into_iter()
        .filter(|event| event.payload.get("lease_endings").is_some())
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].payload["lease_endings"], cap);

    // Your message resumes the review.
    message_task(&hub, &created, "m-resume", "Host fixed; go on").await;
    let (lease, review) = begin_task_run(&hub, &created).await;
    assert!(review.review.is_some());
    hub.link
        .complete(&lease, review.run_id, None)
        .await
        .unwrap();
}

/// Begins a lead run after your message `key`, finishing any other run first.
async fn lead_turn(hub: &TestHub, key: &str) -> (Lease, RunAssignment) {
    hub.send(key, "Handle the new review comment").await;
    loop {
        let (lease, run) = begin(&*hub.link).await;
        if run.lane_kind == LaneKind::Lead {
            return (lease, run);
        }
        finish_run(hub, &lease, &run).await;
    }
}

/// Whether `task`'s lane could run now.
async fn ready(hub: &TestHub, task: &Task) -> bool {
    hub.db
        .ready_lanes(hub.clock.now())
        .await
        .unwrap()
        .contains(&task.lane_id)
}

#[tokio::test]
async fn the_lead_resumes_a_review_paused_after_lost_host_runs() {
    let (hub, created) = unattached_review_task().await;
    pause_review_after_lease_endings(&hub, &created).await;
    // The pause is recorded as a stop of its own, not as yours (#1007).
    assert!(hub.db.lane_stopped(created.lane_id).await.unwrap());
    assert_eq!(
        hub.db.last_stop_source(created.lane_id).await.unwrap(),
        Some(threadlane_store::LEASE_PAUSE_STOP.to_owned())
    );

    let (lease, run) = lead_turn(&hub, "m-lead").await;
    let resumed = call(
        &hub,
        &lease,
        &run,
        "resume",
        threadlane_hub::STOP_TASK,
        json!({ "task_ids": [created.id.to_string()], "resume": true }),
    )
    .await
    .unwrap();
    assert_eq!(
        resumed["changed"][0]["task_id"],
        created.id.to_string(),
        "{resumed}"
    );
    finish_run(&hub, &lease, &run).await;
    assert!(!hub.db.lane_stopped(created.lane_id).await.unwrap());

    let (lease, review) = begin_task_run(&hub, &created).await;
    assert!(review.review.is_some());
    hub.link
        .complete(&lease, review.run_id, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_lead_wake_lifts_a_review_paused_after_lost_host_runs() {
    let (hub, created) = unattached_review_task().await;
    pause_review_after_lease_endings(&hub, &created).await;
    assert!(!ready(&hub, &created).await);

    let (lease, run) = lead_turn(&hub, "m-lead").await;
    call(
        &hub,
        &lease,
        &run,
        "wake",
        UPDATE_TASK,
        json!({"task_id": created.id.to_string(), "wake": "Handle the new PR comment."}),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;
    assert!(!hub.db.lane_stopped(created.lane_id).await.unwrap());

    let (lease, review) = begin_task_run(&hub, &created).await;
    assert!(review.review.is_some());
    hub.link
        .complete(&lease, review.run_id, None)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_user_stop_over_a_lost_host_pause_stays_the_users_to_lift() {
    let (hub, created) = unattached_review_task().await;
    pause_review_after_lease_endings(&hub, &created).await;
    // You press Stop on the paused task: the stop is now yours.
    hub.db
        .stop_lane(created.lane_id, "user-stop".into(), hub.clock.now())
        .await
        .unwrap();

    let (lease, run) = lead_turn(&hub, "m-lead").await;
    let resumed = call(
        &hub,
        &lease,
        &run,
        "resume",
        threadlane_hub::STOP_TASK,
        json!({ "task_ids": [created.id.to_string()], "resume": true }),
    )
    .await
    .unwrap();
    assert!(
        resumed["changed"].as_array().unwrap().is_empty(),
        "{resumed}"
    );
    assert!(
        resumed["skipped"][0]["reason"]
            .as_str()
            .unwrap()
            .contains("user stopped it"),
        "{resumed}"
    );
    // A wake does not lift your stop either.
    call(
        &hub,
        &lease,
        &run,
        "wake",
        UPDATE_TASK,
        json!({"task_id": created.id.to_string(), "wake": "Handle the new PR comment."}),
    )
    .await
    .unwrap();
    finish_run(&hub, &lease, &run).await;
    assert!(hub.db.lane_stopped(created.lane_id).await.unwrap());
    assert_eq!(
        hub.db.last_stop_source(created.lane_id).await.unwrap(),
        Some("client_stop".to_owned())
    );
    assert!(!ready(&hub, &created).await);
}

#[tokio::test]
async fn a_run_after_a_host_loss_keeps_its_work_and_the_task_view_shows_the_loss() {
    use threadlane_core::client::{OverviewReply, OverviewRequest};
    use threadlane_core::model::{FailureCategory, KeptCommit, KeptWork};

    let (hub, created) = unattached_review_task().await;
    let (_, lost) = begin_task_run(&hub, &created).await;
    assert_eq!(lost.lost_run, None, "nothing was lost before it");
    hub.clock.advance(PAST_LEASE);
    hub.core.sweep_once().await.unwrap();

    // The next run is asked to keep what the lost one left, and reports it.
    let (lease, next) = begin_task_run(&hub, &created).await;
    assert_eq!(next.lost_run, Some(lost.run_id));
    let kept = KeptWork {
        commits: vec![KeptCommit {
            repository: "app".into(),
            commit: "0123456789abcdef".into(),
            files: 3,
        }],
        ..KeptWork::default()
    };
    hub.link
        .kept_work(&lease, next.run_id, lost.run_id, &kept)
        .await
        .unwrap();
    let told: Vec<_> = task_results(&hub)
        .await
        .into_iter()
        .filter(|event| event.payload.get("host_lost_run").is_some())
        .collect();
    assert_eq!(told.len(), 1, "the lead is told what was kept");
    assert!(
        told[0].payload["reason"]
            .as_str()
            .unwrap()
            .contains("kept 3 files in app@0123456"),
        "{told:?}"
    );

    // Its host is lost too: a second loss in a row backs the task off.
    hub.clock.advance(PAST_LEASE);
    hub.core.sweep_once().await.unwrap();
    let reply = hub
        .api
        .overview(OverviewRequest::Task { task: created.id })
        .await
        .unwrap();
    let OverviewReply::Task { task: detail } = reply else {
        panic!("expected a task, got {reply:?}");
    };
    let summary = |id| {
        detail
            .runs
            .iter()
            .find(|run| run.run.id == id)
            .expect("listed")
    };
    let lost_summary = summary(lost.run_id);
    assert_eq!(
        lost_summary.run.failure.map(|class| class.category),
        Some(FailureCategory::HostLost)
    );
    let recorded = lost_summary.kept_work.as_ref().expect("its kept work");
    assert_eq!(recorded.by_run, Some(next.run_id));
    assert_eq!(recorded.commits, kept.commits);
    assert_eq!(summary(next.run_id).kept_work, None, "not reported yet");
    let retry_after = detail.retry_after.expect("held back");
    assert!(retry_after > hub.clock.now(), "{retry_after:?}");
    assert!(
        !hub.db
            .ready_lanes(hub.clock.now())
            .await
            .unwrap()
            .contains(&created.lane_id),
        "not retried at once"
    );

    // Once the wait is over it runs, asked about the second lost run.
    hub.clock.advance(threadlane_store::HOST_LOSS_BACKOFF_MAX);
    let (_, again) = begin_task_run(&hub, &created).await;
    assert_eq!(again.lost_run, Some(next.run_id));
}

#[tokio::test]
async fn changes_requested_rounds_without_new_commits_pause_the_task_for_the_owner() {
    let (hub, created) = unattached_review_task().await;
    let id = created.id.to_string();
    let project = hub.general().await;
    let app = hub
        .db
        .create_repository(&threadlane_core::model::NewRepository {
            project_id: project.id,
            name: "app".into(),
            remote_url: "https://github.com/acme/app.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        })
        .await
        .unwrap();
    // One round: the Engineer submits, the Reviewer requests changes.
    let round = |lease: Lease, run: RunAssignment, n: usize, finish: Json| {
        let hub = &hub;
        let id = id.clone();
        async move {
            write_progress(hub, &lease, &run, &id).await;
            let submitted = call(hub, &lease, &run, &format!("f{n}"), FINISH_TASK, finish)
                .await
                .unwrap();
            assert_eq!(submitted["submitted_for_review"], true, "{submitted}");
            hub.link.complete(&lease, run.run_id, None).await.unwrap();
            assert_eq!(task(hub, &id).await.status, TaskStatus::InReview);
            let Begin::Run(review) = hub.link.begin_run(&lease).await.unwrap() else {
                panic!("review {n} never started");
            };
            assert!(review.review.is_some());
            call(
                hub,
                &lease,
                &review,
                &format!("v{n}"),
                "finish_review",
                json!({"verdict": "changes_requested", "feedback": format!("Round {n}: no code"), "checks": "not_applicable", "checks_note": "nothing to check"}),
            )
            .await
            .unwrap();
            hub.link
                .complete(&lease, review.run_id, None)
                .await
                .unwrap();
            lease
        }
    };
    let blocked_summary = json!({"summary": "Blocked: no repository"});
    let (mut lease, mut run) = begin_task_run(&hub, &created).await;
    for n in 1..threadlane_store::MAX_EMPTY_REVIEW_ROUNDS {
        lease = round(lease, run, n, blocked_summary.clone()).await;
        assert_eq!(
            task(&hub, &id).await.status,
            TaskStatus::Queued,
            "round {n}"
        );
        let Begin::Run(next) = hub.link.begin_run(&lease).await.unwrap() else {
            panic!("round {n} was not sent back");
        };
        assert!(next.prompt.contains(&format!("Round {n}: no code")));
        run = *next;
    }
    let cap = threadlane_store::MAX_EMPTY_REVIEW_ROUNDS;
    let lease = round(lease, run, cap, blocked_summary.clone()).await;

    // The cap pauses it for you instead of sending it back again.
    let paused = task(&hub, &id).await;
    assert_eq!(paused.status, TaskStatus::WaitingOnYou);
    assert_eq!(paused.result, None);
    let reason = paused.waiting_reason.clone().unwrap();
    assert!(
        reason.starts_with(threadlane_store::REVIEW_PAUSE_REASON)
            && reason.contains(&format!("{cap} times in a row")),
        "{reason}"
    );
    assert_eq!(hub.link.begin_run(&lease).await.unwrap(), Begin::Idle);
    hub.link.release(&lease).await.unwrap();
    let told = task_results(&hub).await;
    assert_eq!(told.len(), 1, "{told:?}");
    assert_eq!(told[0].payload["review_rounds"], cap);
    while let Some(lane) = hub.db.ready_lanes(hub.clock.now()).await.unwrap().first() {
        assert_ne!(*lane, paused.lane_id, "a paused task must not run");
        let (lease, run) = begin(&*hub.link).await;
        finish_run(&hub, &lease, &run).await;
    }

    // Your attach on the task screen is saved, and the paused task stays put.
    let TaskReply::Task { task: attached } = hub
        .api
        .tasks(TaskRequest::AttachRepositories {
            task: created.id,
            repositories: vec!["app".into()],
        })
        .await
        .unwrap()
    else {
        panic!("a task");
    };
    assert_eq!(attached.repositories, [app.id]);
    let saved = task(&hub, &id).await;
    assert_eq!(saved.repositories, [app.id]);
    assert_eq!(saved.status, TaskStatus::WaitingOnYou);

    // Your message resumes it with the attached repository and the last feedback.
    message_task(&hub, &created, "m-resume", "Attached app; continue").await;
    assert_eq!(task(&hub, &id).await.status, TaskStatus::Queued);
    let (lease, resumed) = begin_task_run(&hub, &created).await;
    assert!(resumed.review.is_none());
    assert_eq!(resumed.repositories, std::slice::from_ref(&app));
    assert!(resumed.prompt.contains(&format!("Round {cap}: no code")));
    assert!(resumed.prompt.contains("Attached app; continue"));

    // New commits start a fresh count: changes requested on them send it back.
    let lease = round(
        lease,
        resumed,
        cap + 1,
        json!({"summary": "Fixed in app", "merge": [{"repository": "app", "branch": "main", "base": "main", "conflicts": [], "revision": "b".repeat(40)}]}),
    )
    .await;
    assert_eq!(task(&hub, &id).await.status, TaskStatus::Queued);
    assert!(matches!(
        hub.link.begin_run(&lease).await.unwrap(),
        Begin::Run(_)
    ));
}

#[tokio::test]
async fn project_team_delegates_and_wakes_its_parent_after_review() {
    project_team_review_followup(false).await;
}

#[tokio::test]
async fn project_team_discards_stale_finish_when_reopened_child_ends_first() {
    project_team_review_followup(true).await;
}

async fn project_team_review_followup(child_ends_first: bool) {
    let hub = TestHub::start().await;
    hub.hello().await;
    let request = TaskRequest::Create {
        project: None,
        title: "Ship the report".into(),
        goal: "Draft and independently review the report".into(),
        agent: String::new(),
        team: true,
        repositories: vec![],
        depends_on: vec![],
        playbooks: vec![],
        client_request_id: "owner-team-request".into(),
    };
    assert!(matches!(
        hub.api.tasks(request.clone()).await,
        Err(ApiError::Invalid(_))
    ));
    let engineer_id = engineer(&hub, 1).await;
    let project = hub.general().await;
    let reviewer = hub
        .db
        .create_agent(&NewAgent::named("Reviewer", "reviewer"))
        .await
        .unwrap();
    hub.db
        .bind(&NewBinding {
            project_id: project.id,
            agent_id: reviewer.id,
            mode: Some(Mode::OnRequest),
            is_lead: false,
            max_parallel: 1,
        })
        .await
        .unwrap();
    let TaskReply::Task { task: parent } = hub.api.tasks(request.clone()).await.unwrap() else {
        panic!("expected the coordination task")
    };
    let TaskReply::Task { task: repeated } = hub.api.tasks(request).await.unwrap() else {
        panic!("expected the original coordination task")
    };
    assert_eq!(repeated.id, parent.id);
    assert_eq!(parent.origin, TaskOrigin::TeamRequest);
    assert_eq!(
        parent.agent_id,
        hub.db
            .lead_binding(project.id)
            .await
            .unwrap()
            .unwrap()
            .agent_id
    );
    assert!(
        hub.api
            .tasks(TaskRequest::Reassign {
                task: parent.id,
                agent: ENGINEER.into()
            })
            .await
            .is_err()
    );

    let (parent_lease, coordinator) = begin(&*hub.link).await;
    assert_eq!(coordinator.task_id, Some(parent.id));
    assert!(coordinator.prompt.contains("coordinate this parent task"));
    assert!(coordinator.prompt.contains(ENGINEER));
    let child_json = call(
        &hub,
        &parent_lease,
        &coordinator,
        "delegate",
        CREATE_TASK,
        task_args("Draft", &[]),
    )
    .await
    .unwrap();
    let child = task(&hub, child_json["task_id"].as_str().unwrap()).await;
    assert_eq!(child.agent_id, engineer_id);
    assert_eq!(child.parent_task_id, Some(parent.id));
    assert_eq!(child.origin, TaskOrigin::User);
    let premature = call(
        &hub,
        &parent_lease,
        &coordinator,
        "premature",
        FINISH_TASK,
        json!({"summary":"Premature final result"}),
    )
    .await
    .unwrap_err();
    assert!(format!("{premature}").contains("still has an open child"));
    finish_run(&hub, &parent_lease, &coordinator).await;
    let parent_waiting = task(&hub, &parent.id.to_string()).await;
    assert_eq!(parent_waiting.status, TaskStatus::Sleeping);
    assert_eq!(
        parent_waiting.waiting_reason,
        Some(format!("Waiting for team child {}", child.id))
    );

    let (child_lease, worker) = begin(&*hub.link).await;
    assert_eq!(worker.task_id, Some(child.id));
    write_progress(&hub, &child_lease, &worker, &child.id.to_string()).await;
    let submitted = call(
        &hub,
        &child_lease,
        &worker,
        "submit",
        FINISH_TASK,
        json!({"summary": "Draft produced"}),
    )
    .await
    .unwrap();
    assert_eq!(submitted["submitted_for_review"], true);
    hub.link
        .complete(&child_lease, worker.run_id, None)
        .await
        .unwrap();
    assert_eq!(
        task(&hub, &child.id.to_string()).await.status,
        TaskStatus::InReview
    );
    assert!(
        hub.db
            .pending_events(parent.lane_id)
            .await
            .unwrap()
            .is_empty()
    );

    let Begin::Run(review) = hub.link.begin_run(&child_lease).await.unwrap() else {
        panic!("expected independent review of the child")
    };
    assert_eq!(review.agent_name, "Reviewer");
    call(&hub, &child_lease, &review, "review", "finish_review",
        json!({"verdict":"approved","feedback":"Report verified","checks":"not_applicable","checks_note":"Manual evidence review"})).await.unwrap();
    finish_run(&hub, &child_lease, &review).await;
    let returned = hub.db.pending_events(parent.lane_id).await.unwrap();
    assert_eq!(returned.len(), 1);
    assert_eq!(returned[0].kind, EventKind::TaskResult);
    assert_eq!(returned[0].payload["task"], child.id.to_string());
    assert_eq!(returned[0].payload["status"], "done");
    assert_eq!(
        task(&hub, &parent.id.to_string()).await.status,
        TaskStatus::Queued
    );

    let (parent_lease, coordinator) = begin(&*hub.link).await;
    assert_eq!(coordinator.task_id, Some(parent.id));
    write_progress(&hub, &parent_lease, &coordinator, &parent.id.to_string()).await;
    let finished = call(
        &hub,
        &parent_lease,
        &coordinator,
        "finish-team",
        FINISH_TASK,
        json!({"summary": format!("Reviewed report from {}", child.id)}),
    )
    .await
    .unwrap();
    assert_eq!(finished["finished"], true);

    // A different caller wakes the child after the parent's finish tool
    // writes its summary, but before committing the coordinator's run.
    let reopened = hub
        .db
        .update_task(
            None,
            child.id,
            TaskUpdate {
                title: None,
                goal: None,
                priority: None,
                repositories: &[],
                depends_on: None,
                remove_dependency: None,
                wake: Some(TaskWake {
                    call_key: "new-review-finding".into(),
                    instruction: "Recheck the final report",
                    requested: true,
                    at: hub.clock.now(),
                }),
            },
        )
        .await
        .unwrap();
    assert_eq!(reopened.status, TaskStatus::Queued);
    let cancel = TaskRequest::Cancel { task: child.id };
    if child_ends_first {
        hub.api.tasks(cancel).await.unwrap();
        // The same lane now has another event to run, so don't assert Idle
        // after completing the stale turn.
        hub.link
            .complete(&parent_lease, coordinator.run_id, None)
            .await
            .unwrap();
        hub.link.release(&parent_lease).await.unwrap();
        let queued = task(&hub, &parent.id.to_string()).await;
        assert_eq!(queued.status, TaskStatus::Queued);
        assert!(queued.result.is_none());
    } else {
        finish_run(&hub, &parent_lease, &coordinator).await;
        let waiting = task(&hub, &parent.id.to_string()).await;
        assert_eq!(waiting.status, TaskStatus::Sleeping);
        assert!(waiting.result.is_none());
        assert_eq!(
            waiting.waiting_reason,
            Some(format!("Waiting for team child {}", child.id))
        );
        hub.api.tasks(cancel).await.unwrap();
    }
    let events = hub.db.pending_events(parent.lane_id).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].payload["status"], "cancelled");
    let lease = hub.link.request_work().await.unwrap().unwrap();
    let (parent_lease, coordinator) = match hub.link.begin_run(&lease).await.unwrap() {
        Begin::Run(coordinator) => (lease, *coordinator),
        Begin::Idle => {
            // The cancelled child may be granted a lane to drain its wake
            // events; it does not run an agent again after cancellation.
            assert_eq!(lease.lane_id, child.lane_id);
            hub.link.release(&lease).await.unwrap();
            begin(&*hub.link).await
        }
    };
    assert_eq!(coordinator.task_id, Some(parent.id));
    call(
        &hub,
        &parent_lease,
        &coordinator,
        "report-cancellation",
        FINISH_TASK,
        json!({"summary":"The requested follow-up was cancelled"}),
    )
    .await
    .unwrap();
    finish_run(&hub, &parent_lease, &coordinator).await;
    let done = task(&hub, &parent.id.to_string()).await;
    assert_eq!(done.status, TaskStatus::Done);
    assert_eq!(
        done.result.unwrap()["summary"],
        "The requested follow-up was cancelled"
    );
}

#[tokio::test]
async fn project_team_wakes_on_rejected_child_reviewer_configuration() {
    let hub = pr_review_hub().await;
    let parent = request_team(&hub, "review-configuration").await;
    let (parent_lease, coordinator) = begin(&*hub.link).await;
    assert_eq!(coordinator.task_id, Some(parent.id));
    let child = call(
        &hub,
        &parent_lease,
        &coordinator,
        "delegate",
        CREATE_TASK,
        task_args("Draft a report", &[]),
    )
    .await
    .unwrap();
    let child = task(&hub, child["task_id"].as_str().unwrap()).await;
    finish_run(&hub, &parent_lease, &coordinator).await;

    let (lease, worker) = begin(&*hub.link).await;
    assert_eq!(worker.task_id, Some(child.id));
    write_progress(&hub, &lease, &worker, &child.id.to_string()).await;
    let submission = call(
        &hub,
        &lease,
        &worker,
        "submit",
        FINISH_TASK,
        json!({"summary":"Ready to review"}),
    )
    .await
    .unwrap();
    assert_eq!(submission["submitted_for_review"], true);
    hub.link
        .complete(&lease, worker.run_id, None)
        .await
        .unwrap();

    let Begin::Run(review) = hub.link.begin_run(&lease).await.unwrap() else {
        panic!("expected review of the team child")
    };
    hub.link
        .fail(
            &lease,
            review.run_id,
            &RunFailure::Rejected {
                message: "Reviewer model is unavailable".into(),
            },
        )
        .await
        .unwrap();
    hub.link.release(&lease).await.unwrap();

    let events = hub.db.pending_events(parent.lane_id).await.unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, EventKind::TaskResult);
    assert_eq!(events[0].payload["task"], child.id.to_string());
    assert_eq!(events[0].payload["blocked"], true);
    assert_eq!(events[0].payload["configuration_failure"], true);
    assert_eq!(events[0].payload["status"], "in_review");
    assert!(
        events[0].payload["reason"]
            .as_str()
            .unwrap()
            .contains("Reviewer model is unavailable")
    );
    assert_eq!(
        task(&hub, &parent.id.to_string()).await.status,
        TaskStatus::Queued
    );
    let pending = hub.db.pending_task_review(child.id).await.unwrap().unwrap();
    assert_eq!(pending.implementation_result["summary"], "Ready to review");
    let failures = hub
        .db
        .configuration_failures(parent.project_id)
        .await
        .unwrap();
    assert_eq!(
        failures.iter().map(|task| task.id).collect::<Vec<_>>(),
        [child.id]
    );
    assert_eq!(
        task(&hub, &child.id.to_string()).await.status,
        TaskStatus::InReview
    );
}

/// Pauses `created`'s lane again as a lost-host pause does, under a new key.
async fn pause_again(hub: &TestHub, created: &Task, key: &str) {
    let stop = hub
        .db
        .stop_unstopped_lane(
            created.lane_id,
            threadlane_store::LEASE_PAUSE_STOP,
            key.to_owned(),
            "Paused automatically: lease ended repeatedly.",
            hub.clock.now(),
        )
        .await
        .unwrap();
    assert!(
        matches!(stop, threadlane_store::LaneStop::Stopped { .. }),
        "{stop:?}"
    );
}

#[tokio::test]
async fn a_replayed_lead_wake_does_not_lift_a_later_lost_host_pause() {
    let (hub, created) = unattached_review_task().await;
    pause_review_after_lease_endings(&hub, &created).await;
    let (lease, run) = lead_turn(&hub, "m-lead").await;
    let wake = json!({"task_id": created.id.to_string(), "wake": "Handle the new PR comment."});
    call(&hub, &lease, &run, "wake", UPDATE_TASK, wake.clone())
        .await
        .unwrap();
    assert!(!hub.db.lane_stopped(created.lane_id).await.unwrap());

    // The task is paused again after more lost-host runs; a replay of the
    // first wake, with the same call, is not meant for this pause (#1007).
    pause_again(&hub, &created, "lease-pause:later").await;
    call(&hub, &lease, &run, "wake", UPDATE_TASK, wake)
        .await
        .unwrap();
    finish_run(&hub, &lease, &run).await;
    assert!(hub.db.lane_stopped(created.lane_id).await.unwrap());
    assert!(!ready(&hub, &created).await);
}

#[tokio::test]
async fn a_replayed_lead_resume_is_acknowledged_without_lifting_a_later_pause() {
    let (hub, created) = unattached_review_task().await;
    pause_review_after_lease_endings(&hub, &created).await;
    let (lease, run) = lead_turn(&hub, "m-lead").await;
    let resume = json!({ "task_ids": [created.id.to_string()], "resume": true });
    let first = call(
        &hub,
        &lease,
        &run,
        "resume",
        threadlane_hub::STOP_TASK,
        resume.clone(),
    )
    .await
    .unwrap();
    assert_eq!(
        first["changed"][0]["task_id"],
        created.id.to_string(),
        "{first}"
    );
    assert!(!hub.db.lane_stopped(created.lane_id).await.unwrap());

    pause_again(&hub, &created, "lease-pause:later").await;
    let replayed = call(
        &hub,
        &lease,
        &run,
        "resume",
        threadlane_hub::STOP_TASK,
        resume,
    )
    .await
    .unwrap();
    // The replay reports the first resume, and the later pause stays.
    assert_eq!(
        replayed["changed"][0]["task_id"],
        created.id.to_string(),
        "{replayed}"
    );
    assert!(hub.db.lane_stopped(created.lane_id).await.unwrap());

    // A new resume call lifts the later pause.
    let fresh = call(
        &hub,
        &lease,
        &run,
        "resume-2",
        threadlane_hub::STOP_TASK,
        json!({ "task_ids": [created.id.to_string()], "resume": true }),
    )
    .await
    .unwrap();
    assert_eq!(
        fresh["changed"][0]["task_id"],
        created.id.to_string(),
        "{fresh}"
    );
    finish_run(&hub, &lease, &run).await;
    assert!(!hub.db.lane_stopped(created.lane_id).await.unwrap());
}

/// A lead wake whose tool result was never recorded reaches the store again
/// with the same call key: it must not lift a pause made since (#1007).
#[tokio::test]
async fn a_wake_replayed_in_the_store_does_not_lift_a_later_lost_host_pause() {
    let (hub, created) = unattached_review_task().await;
    pause_review_after_lease_endings(&hub, &created).await;
    let wake = |hub: &TestHub| TaskUpdate {
        title: None,
        goal: None,
        priority: None,
        repositories: &[],
        depends_on: None,
        remove_dependency: None,
        wake: Some(TaskWake {
            call_key: "lead-wake".into(),
            instruction: "Handle the new PR comment.",
            requested: false,
            at: hub.clock.now(),
        }),
    };
    hub.db
        .update_task(None, created.id, wake(&hub))
        .await
        .unwrap();
    assert!(!hub.db.lane_stopped(created.lane_id).await.unwrap());

    pause_again(&hub, &created, "lease-pause:later").await;
    hub.db
        .update_task(None, created.id, wake(&hub))
        .await
        .unwrap();
    assert!(hub.db.lane_stopped(created.lane_id).await.unwrap());
}

/// A lead resume whose tool result was never recorded reaches the store
/// again with the same key: it is acknowledged, and a pause made since stays.
#[tokio::test]
async fn a_resume_replayed_in_the_store_is_acknowledged_without_lifting_a_later_pause() {
    let (hub, created) = unattached_review_task().await;
    pause_review_after_lease_endings(&hub, &created).await;
    let sources = [threadlane_store::LEASE_PAUSE_STOP];
    let resume = |key: &str| {
        hub.db
            .resume_lane_once(created.lane_id, &sources, key.to_owned(), hub.clock.now())
    };
    assert!(resume("lead-resume").await.unwrap());
    assert!(!hub.db.lane_stopped(created.lane_id).await.unwrap());

    pause_again(&hub, &created, "lease-pause:later").await;
    assert!(resume("lead-resume").await.unwrap());
    assert!(hub.db.lane_stopped(created.lane_id).await.unwrap());

    // A new call lifts the later pause.
    assert!(resume("lead-resume-2").await.unwrap());
    assert!(!hub.db.lane_stopped(created.lane_id).await.unwrap());
}
