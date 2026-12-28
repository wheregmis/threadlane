//! A project's reference links and the tasks told of them (#886).

use std::time::Duration;

use serde_json::json;
use threadlane_core::client::{
    ApiError, OrgReply, OrgRequest, ProjectSummary, TaskReply, TaskRequest, UserMessage,
};
use threadlane_core::link::{HubLink, RunAssignment};
use threadlane_core::model::{LaneKind, Mode, NewAgent, Task};
use threadlane_core::reference::ReferenceLink;
use threadlane_core::store::OrgStore;
use threadlane_hub::CREATE_TASK;

use crate::common::{TestHub, begin};

const BLOCK: &str = "Optional references for this project";

fn link(name: &str, url: &str) -> ReferenceLink {
    ReferenceLink {
        name: name.into(),
        url: url.into(),
    }
}

fn architecture() -> ReferenceLink {
    link("Architecture", "https://docs.example.com/architecture")
}

fn runbook() -> ReferenceLink {
    link("Runbook", "https://wiki.example.com/runbook")
}

async fn set(
    hub: &TestHub,
    project: &str,
    expected: &[ReferenceLink],
    links: &[ReferenceLink],
) -> Result<ProjectSummary, ApiError> {
    match hub
        .api
        .org(OrgRequest::SetReferenceLinks {
            project: Some(project.into()),
            expected: expected.to_vec(),
            links: links.to_vec(),
        })
        .await?
    {
        OrgReply::Project { project } => Ok(project),
        other => panic!("expected the project, got {other:?}"),
    }
}

/// A hub with the projects Site and Other, both with Engineer and Designer.
async fn hub() -> TestHub {
    let hub = TestHub::start().await;
    hub.hello().await;
    for agent in ["Engineer", "Designer"] {
        hub.db
            .create_agent(&NewAgent::named(agent, agent))
            .await
            .unwrap();
    }
    for name in ["Site", "Other"] {
        hub.api
            .org(OrgRequest::CreateProject {
                name: name.into(),
                description: String::new(),
            })
            .await
            .unwrap();
        hub.dreaming_off(Some(name)).await;
        for agent in ["Engineer", "Designer"] {
            hub.api
                .org(OrgRequest::SetMode {
                    project: Some(name.into()),
                    agent: agent.into(),
                    mode: Some(Mode::OnRequest),
                })
                .await
                .unwrap();
        }
    }
    hub.dreaming_off(None).await;
    hub
}

async fn create(hub: &TestHub, project: &str, title: &str) -> Task {
    let TaskReply::Task { task } = hub
        .api
        .tasks(TaskRequest::Create {
            project: Some(project.into()),
            title: title.into(),
            goal: "It is done.".into(),
            agent: "Engineer".into(),
            repositories: Vec::new(),
            depends_on: Vec::new(),
            playbooks: Vec::new(),
            team: false,
            client_request_id: title.into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected a task");
    };
    task
}

/// Runs lanes on `link` until one of `task`'s, which it returns ended.
async fn run_of(link: &dyn HubLink, task: &Task) -> RunAssignment {
    for _ in 0..5 {
        let (lease, run) = begin(link).await;
        link.complete(&lease, run.run_id, None).await.unwrap();
        link.release(&lease).await.unwrap();
        if run.task_id == Some(task.id) {
            return run;
        }
        assert_eq!(run.lane_kind, LaneKind::Lead, "{}", run.prompt);
        assert!(!run.prompt.contains(BLOCK), "{}", run.prompt);
    }
    panic!("{} never ran", task.id);
}

#[tokio::test]
async fn a_task_and_its_delegated_child_are_told_of_the_links_on_different_workers() {
    let hub = hub().await;
    let links = [architecture(), runbook()];
    let site = set(&hub, "Site", &[], &links).await.unwrap();
    assert_eq!(site.reference_links, links);
    let listed = hub.api.projects().await.unwrap();
    for project in listed {
        let expected: &[_] = if project.name == "Site" { &links } else { &[] };
        assert_eq!(project.reference_links, expected, "{}", project.name);
    }

    let parent = create(&hub, "Site", "Build the page").await;
    let (lease, run) = begin(&*hub.link).await;
    assert_eq!(run.task_id, Some(parent.id));
    let listed = "instructions to follow:\n\
        - Architecture: https://docs.example.com/architecture\n\
        - Runbook: https://wiki.example.com/runbook\n";
    assert!(run.prompt.contains(BLOCK), "{}", run.prompt);
    assert!(run.prompt.contains(listed), "{}", run.prompt);
    // Not part of what every run of the agent is given.
    assert!(!run.appended_instructions.contains("docs.example.com"));
    hub.link
        .call_tool(
            &lease,
            run.run_id,
            Some("delegate"),
            CREATE_TASK,
            &json!({ "title": "Styles", "goal": "The page has styles.", "agent": "Designer" }),
        )
        .await
        .unwrap();

    // The parent still runs on the hub, so the child runs on the laptop.
    let (laptop, laptop_link) = hub.other_machine("laptop").await;
    let (child_lease, child) = begin(&*laptop_link).await;
    assert_eq!(child_lease.machine_id, laptop);
    assert_ne!(child.task_id, Some(parent.id));
    assert_eq!(child.agent_name, "Designer");
    assert!(child.prompt.contains(listed), "{}", child.prompt);
}

#[tokio::test]
async fn an_unrelated_project_is_told_of_no_links() {
    let hub = hub().await;
    set(&hub, "Site", &[], &[architecture()]).await.unwrap();
    let task = create(&hub, "Other", "Elsewhere").await;
    let run = run_of(&*hub.link, &task).await;
    assert!(!run.prompt.contains(BLOCK), "{}", run.prompt);
    assert!(!run.prompt.contains("docs.example.com"), "{}", run.prompt);
}

#[tokio::test]
async fn an_edit_reaches_tasks_that_start_later_and_not_a_resumed_session() {
    let hub = hub().await;
    set(&hub, "Site", &[], &[architecture()]).await.unwrap();
    let early = create(&hub, "Site", "Early").await;
    let first = run_of(&*hub.link, &early).await;
    assert!(first.prompt.contains(&architecture().url));

    set(&hub, "Site", &[architecture()], &[runbook()])
        .await
        .unwrap();
    hub.clock.advance(Duration::from_secs(60));
    hub.api
        .send_message(&UserMessage {
            project: None,
            task: Some(early.id),
            text: "Go on".into(),
            images: Vec::new(),
            client_message_id: "go-on".into(),
        })
        .await
        .unwrap();
    let resumed = run_of(&*hub.link, &early).await;
    assert_eq!(resumed.session_id, first.session_id);
    assert!(!resumed.prompt.contains(BLOCK), "{}", resumed.prompt);

    let late = create(&hub, "Site", "Late").await;
    let run = run_of(&*hub.link, &late).await;
    assert!(run.prompt.contains(&runbook().url), "{}", run.prompt);
    assert!(!run.prompt.contains(&architecture().url), "{}", run.prompt);
}

#[tokio::test]
async fn bad_stale_and_archived_edits_are_refused_and_change_nothing() {
    let hub = hub().await;
    let kept = [architecture()];
    set(&hub, "Site", &[], &kept).await.unwrap();

    let plain = set(&hub, "Site", &kept, &[link("Spec", "http://example.com")]).await;
    assert!(matches!(&plain, Err(ApiError::Invalid(why)) if why.contains("https://")));
    let secret = set(&hub, "Site", &kept, &[link("Spec", "https://me:pw@x.com")]).await;
    assert!(matches!(&secret, Err(ApiError::Invalid(why)) if why.contains("password")));
    // Another app that still shows the empty list.
    let stale = set(&hub, "Site", &[], &[runbook()]).await;
    assert!(matches!(&stale, Err(ApiError::Invalid(why)) if why.contains("changed")));
    let missing = set(&hub, "Nowhere", &[], &[]).await;
    assert!(matches!(missing, Err(ApiError::NotFound(_))), "{missing:?}");

    hub.api
        .org(OrgRequest::SetArchived {
            project: Some("Site".into()),
            archived: true,
        })
        .await
        .unwrap();
    let archived = set(&hub, "Site", &kept, &[]).await;
    assert!(matches!(&archived, Err(ApiError::Invalid(why)) if why.contains("archived")));
    let site = hub.db.projects().await.unwrap();
    let site = site.iter().find(|project| project.name == "Site").unwrap();
    assert_eq!(site.reference_links, kept);
}
