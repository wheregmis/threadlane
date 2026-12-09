//! Which eligible workers can resolve an agent's bound skills (#882).

use std::time::Duration;

use serde_json::json;
use threadlane_core::client::{OrgReply, OrgRequest};
use threadlane_core::model::{BackendKind, MachineReport, MachineStatus, SkillBinding};
use threadlane_core::store::MachineStore;
use threadlane_core::time::Clock;
use threadlane_core::worker_skills::{
    Availability, ReportState, STALE_AFTER, UnknownReason, WorkerSkills,
};

use crate::common::{TestHub, usable_report};

fn with_skills(claude: &[&str]) -> MachineReport {
    let mut report = usable_report();
    report.capabilities = json!({
        "max_parallel": 2,
        "skills": threadlane_core::worker_skills::encode(&[(
            BackendKind::Claude,
            claude.iter().map(|name| (*name).to_owned()).collect(),
        )]),
    });
    report
}

fn review() -> SkillBinding {
    SkillBinding {
        backend: BackendKind::Claude,
        name: "review".into(),
    }
}

async fn workers(hub: &TestHub, project: Option<&str>) -> Vec<WorkerSkills> {
    let reply = hub
        .api
        .org(OrgRequest::WorkerSkills {
            project: project.map(str::to_owned),
        })
        .await
        .unwrap();
    let OrgReply::WorkerSkills { workers } = reply else {
        panic!("{reply:?}")
    };
    workers
}

fn named<'a>(workers: &'a [WorkerSkills], name: &str) -> &'a WorkerSkills {
    workers
        .iter()
        .find(|worker| worker.name == name)
        .unwrap_or_else(|| panic!("{name} not listed in {workers:?}"))
}

#[tokio::test]
async fn two_eligible_workers_show_different_availability_before_dispatch() {
    let hub = TestHub::start().await;
    hub.link
        .hello(&with_skills(&["review", "lint"]))
        .await
        .unwrap();
    let (_, other) = hub.other_machine("laptop").await;
    other.hello(&with_skills(&["lint"])).await.unwrap();

    let listed = workers(&hub, None).await;
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert!(listed[0].is_hub, "the hub comes first");
    let hub_name = listed[0].name.clone();
    assert_eq!(
        named(&listed, &hub_name).availability(&review()),
        Availability::Available
    );
    assert_eq!(
        named(&listed, "laptop").availability(&review()),
        Availability::Missing
    );
    // Only provider and name travel: no paths, no contents.
    let wire = serde_json::to_string(&listed).unwrap();
    assert!(!wire.contains('/'), "{wire}");
}

#[tokio::test]
async fn offline_or_older_workers_are_unknown_and_a_fresh_report_replaces_them() {
    let hub = TestHub::start().await;
    hub.link.hello(&with_skills(&["review"])).await.unwrap();
    // A runner from before #882 sends no inventory.
    let (older, older_link) = hub.other_machine("older").await;
    let listed = workers(&hub, None).await;
    assert_eq!(
        listed.iter().find(|w| w.machine == older).unwrap().state,
        ReportState::NotReported
    );
    assert_eq!(
        named(&listed, "older").availability(&review()),
        Availability::Unknown(UnknownReason::NotReported)
    );

    // It upgrades and reports nothing bound: missing. Then it goes offline.
    older_link.hello(&with_skills(&[])).await.unwrap();
    assert_eq!(
        named(&workers(&hub, None).await, "older").availability(&review()),
        Availability::Missing
    );
    hub.db
        .set_machine_status(older, MachineStatus::Offline)
        .await
        .unwrap();
    assert_eq!(
        named(&workers(&hub, None).await, "older").availability(&review()),
        Availability::Unknown(UnknownReason::Offline)
    );

    // Reconnecting with the skill installed replaces the old status.
    older_link.hello(&with_skills(&["review"])).await.unwrap();
    assert_eq!(
        named(&workers(&hub, None).await, "older").availability(&review()),
        Availability::Available
    );

    // A report gone quiet for too long is stale, not missing.
    hub.clock.advance(STALE_AFTER + Duration::from_secs(1));
    assert_eq!(
        named(&workers(&hub, None).await, "older").availability(&review()),
        Availability::Unknown(UnknownReason::Stale)
    );
}

#[tokio::test]
async fn a_skill_is_checked_only_under_its_own_provider() {
    let hub = TestHub::start().await;
    hub.link.hello(&with_skills(&["review"])).await.unwrap();
    let listed = workers(&hub, None).await;
    let codex_review = SkillBinding {
        backend: BackendKind::Codex,
        name: "review".into(),
    };
    // Codex listed nothing on this machine: never borrowed from Claude.
    assert_eq!(
        listed[0].availability(&codex_review),
        Availability::Unknown(UnknownReason::NotListed)
    );
}

#[tokio::test]
async fn a_pinned_project_lists_only_its_worker_and_the_pool_joins_general() {
    let hub = TestHub::start().await;
    hub.link.hello(&with_skills(&["review"])).await.unwrap();
    hub.api
        .org(OrgRequest::CreateProject {
            name: "app".into(),
            description: String::new(),
        })
        .await
        .unwrap();
    let (pinned, pinned_link) = hub.other_machine("pinned").await;
    pinned_link.hello(&with_skills(&["review"])).await.unwrap();
    hub.db
        .set_configured_workers(&[("app".into(), pinned)])
        .await
        .unwrap();

    let app = workers(&hub, Some("app")).await;
    assert_eq!(
        app.iter().map(|w| w.name.as_str()).collect::<Vec<_>>(),
        ["pinned"]
    );

    // A pooled network worker is eligible for unpinned projects, and shows
    // unknown until it connects.
    let now = hub.clock.now();
    hub.db
        .issue_worker_enrollment(None, "pool-code", now + Duration::from_secs(60), now)
        .await
        .unwrap();
    hub.db
        .redeem_worker_invite("pool-code", "runner:pool", now)
        .await
        .unwrap();
    let general = workers(&hub, None).await;
    let pool = general
        .iter()
        .find(|w| w.name.starts_with("Space worker"))
        .expect("pool worker listed");
    assert_eq!(
        pool.availability(&review()),
        Availability::Unknown(UnknownReason::Offline)
    );
}
