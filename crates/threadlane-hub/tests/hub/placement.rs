//! Placement (Plan.md §5.4, reduced to one machine).

use std::sync::Arc;
use std::time::Duration;

use threadlane_core::backend::Probe;
use threadlane_core::client::{OrgReply, OrgRequest};
use threadlane_core::ids::{AgentId, MachineId, ProjectId};
use threadlane_core::link::HubLink;
use threadlane_core::model::{
    MachineStatus, MachineTrust, Mode, NewAgent, NewBinding, NewMachine, NewProject, NewTask, Task,
    TaskOrigin, TaskStatus, WorkerPause,
};
use threadlane_core::runtime::NoHooks;
use threadlane_core::store::{MachineStore, OrgStore, TaskStore};
use threadlane_core::time::Clock;

use crate::common::{PAST_LEASE, TestHub, begin, report_with, usable_report};

#[tokio::test]
async fn nothing_is_granted_to_a_machine_without_a_usable_backend() {
    let hub = TestHub::start().await;
    hub.send("m-1", "hello").await;

    // Never reported anything.
    assert_eq!(hub.link.request_work().await.unwrap(), None);

    // Reported a backend that is installed but logged out.
    hub.link
        .hello(&report_with(Probe {
            installed: true,
            version: None,
            logged_in: false,
            account_label: None,
            usage: Vec::new(),
        }))
        .await
        .unwrap();
    assert_eq!(hub.link.request_work().await.unwrap(), None);

    // A machine that never said hello.
    let silent = hub
        .db
        .register_machine(&NewMachine {
            name: "laptop".into(),
            endpoint_id: "laptop-key".into(),
            is_hub: false,
            trust: MachineTrust::Trusted,
            max_parallel: 1,
        })
        .await
        .unwrap();
    assert_eq!(hub.core.link(silent.id).request_work().await.unwrap(), None);

    hub.hello().await;
    assert!(hub.link.request_work().await.unwrap().is_some());
}

#[tokio::test]
async fn draining_and_revoked_machines_get_nothing() {
    let hub = TestHub::start().await;
    hub.hello().await;
    hub.send("m-1", "hello").await;
    for status in [MachineStatus::Draining, MachineStatus::Revoked] {
        hub.db
            .set_machine_status(hub.machine, status)
            .await
            .unwrap();
        assert_eq!(hub.link.request_work().await.unwrap(), None, "{status}");
    }
    hub.db
        .set_machine_status(hub.machine, MachineStatus::Online)
        .await
        .unwrap();
    assert!(hub.link.request_work().await.unwrap().is_some());
}

#[tokio::test]
async fn nothing_is_granted_when_nothing_is_pending() {
    let hub = TestHub::start().await;
    hub.hello().await;
    assert_eq!(hub.link.request_work().await.unwrap(), None);
}

#[tokio::test]
async fn a_lane_is_granted_once_while_its_lease_lives() {
    let hub = TestHub::start().await;
    hub.hello().await;
    hub.send("m-1", "hello").await;
    let lease = hub.link.request_work().await.unwrap().expect("granted");
    assert_eq!(lease.lane_id, hub.general().await.lead_lane_id);
    assert_eq!(lease.machine_id, hub.machine);
    assert_eq!(lease.epoch, 1);
    assert_eq!(lease.expires_at, hub.clock.now() + Duration::from_secs(60));

    assert_eq!(hub.link.request_work().await.unwrap(), None);
    let (_, other) = hub.other_machine("laptop").await;
    assert_eq!(other.request_work().await.unwrap(), None);

    hub.clock.advance(Duration::from_secs(59));
    assert_eq!(other.request_work().await.unwrap(), None);
}

/// Enrolls a worker as Add Machine does: for `project`, or for the space's
/// pool with `None`. It is online with two slots.
async fn paired_worker(
    hub: &TestHub,
    key: &str,
    project: Option<ProjectId>,
) -> (MachineId, Arc<dyn HubLink>) {
    let now = hub.clock.now();
    let endpoint = format!("runner:{key}");
    hub.db
        .issue_worker_enrollment(project, key, now + Duration::from_secs(60), now)
        .await
        .unwrap();
    hub.db
        .redeem_worker_invite(key, &endpoint, now)
        .await
        .unwrap();
    let id = hub
        .db
        .machine_by_endpoint(&endpoint)
        .await
        .unwrap()
        .unwrap()
        .id;
    hub.db.set_machine_slots(id, 2).await.unwrap();
    let link = hub.core.link(id);
    link.hello(&usable_report()).await.unwrap();
    (id, link)
}

async fn engineer(hub: &TestHub, projects: &[ProjectId]) -> AgentId {
    let agent = hub
        .db
        .create_agent(&NewAgent::named("Engineer", "engineer"))
        .await
        .unwrap()
        .id;
    for project in projects {
        hub.db
            .bind(&NewBinding {
                project_id: *project,
                agent_id: agent,
                mode: Some(Mode::OnRequest),
                is_lead: false,
                max_parallel: 0,
            })
            .await
            .unwrap();
    }
    agent
}

async fn queue(hub: &TestHub, project: ProjectId, agent: AgentId, title: &str) -> Task {
    hub.db
        .create_task(
            None,
            &NewTask {
                project_id: project,
                agent_id: agent,
                title: title.into(),
                goal: "Placement only".into(),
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
        .unwrap()
}

async fn set_paused(hub: &TestHub, machine: MachineId, paused: bool) -> Option<WorkerPause> {
    match hub
        .api
        .org(OrgRequest::SetWorkerPaused { machine, paused })
        .await
    {
        Ok(OrgReply::WorkerPaused { pause }) => pause,
        other => panic!("expected the pause, got {other:?}"),
    }
}

async fn pause_of(hub: &TestHub, machine: MachineId) -> Option<WorkerPause> {
    hub.db.machine(machine).await.unwrap().unwrap().pause
}

async fn reason(hub: &TestHub, task: &Task) -> Option<String> {
    let task = hub.db.task(task.id).await.unwrap().unwrap();
    assert_eq!(task.status, TaskStatus::Queued);
    task.waiting_reason
}

/// #885: the run a worker has finishes on its lease; nothing new is granted
/// to it, unpinned work goes elsewhere, and work with a worktree on it waits.
#[tokio::test]
async fn a_paused_worker_drains_and_only_its_own_work_waits_for_it() {
    let hub = TestHub::start().await;
    let general = hub.general().await.id;
    let agent = engineer(&hub, &[general]).await;
    let (worker, link) = paired_worker(&hub, "pool", None).await;
    let started = queue(&hub, general, agent, "started").await;
    let (lease, run) = begin(&*link).await;
    assert_eq!(lease.lane_id, started.lane_id);
    assert_eq!(pause_of(&hub, worker).await, None);

    assert_eq!(
        set_paused(&hub, worker, true).await,
        Some(WorkerPause::Draining)
    );
    let fresh = queue(&hub, general, agent, "fresh").await;
    assert_eq!(
        link.request_work().await.unwrap(),
        None,
        "its second slot stays empty"
    );
    // The lease it had is renewed past its first term, and the run commits.
    hub.clock.advance(Duration::from_secs(40));
    let renewed = link.heartbeat(&usable_report(), &[lease]).await.unwrap();
    assert_eq!(renewed.len(), 1);
    hub.clock.advance(Duration::from_secs(40));
    assert_eq!(pause_of(&hub, worker).await, Some(WorkerPause::Draining));
    link.complete(&renewed[0], run.run_id, None).await.unwrap();
    link.release(&renewed[0]).await.unwrap();
    assert_eq!(pause_of(&hub, worker).await, Some(WorkerPause::Paused));

    // More work for the task whose worktree is on the worker.
    hub.api
        .send_message(&threadlane_core::client::UserMessage {
            project: None,
            text: "One more thing".into(),
            images: vec![],
            client_message_id: "more".into(),
            task: Some(started.id),
        })
        .await
        .unwrap();
    assert_eq!(link.request_work().await.unwrap(), None);
    let waits = Some("Waiting for Space worker pool (paused)".to_owned());
    assert_eq!(
        reason(&hub, &started).await,
        waits,
        "the worker's own poll says why"
    );
    hub.hello().await;
    let elsewhere = hub.link.request_work().await.unwrap().expect("unpinned");
    assert_eq!(elsewhere.lane_id, fresh.lane_id);
    assert_eq!(elsewhere.machine_id, hub.machine);
    // The lead hears that the run ended; the started task itself never moves.
    let lead = hub.link.request_work().await.unwrap().expect("the lead");
    assert_eq!(lead.lane_id, hub.general().await.lead_lane_id);
    assert_eq!(hub.link.request_work().await.unwrap(), None);
    assert_eq!(reason(&hub, &started).await, waits);

    assert_eq!(set_paused(&hub, worker, false).await, None);
    let resumed = link.request_work().await.unwrap().expect("resumed");
    assert_eq!(resumed.lane_id, started.lane_id);
    assert_eq!(resumed.machine_id, worker);
}

/// #885: pinned work stays queued with the reason, through a disconnect and a
/// hub restart, and starts on the same enrollment once resumed.
#[tokio::test]
async fn a_pause_outlives_reconnects_and_keeps_pinned_work_queued() {
    let hub = TestHub::start().await;
    let pinned = hub
        .db
        .create_project(&NewProject {
            name: "Pinned".into(),
            ..NewProject::default()
        })
        .await
        .unwrap()
        .id;
    let agent = engineer(&hub, &[pinned]).await;
    let (worker, link) = paired_worker(&hub, "pin", Some(pinned)).await;
    assert_eq!(
        set_paused(&hub, worker, true).await,
        Some(WorkerPause::Paused)
    );
    let task = queue(&hub, pinned, agent, "pinned").await;
    hub.hello().await;
    assert_eq!(hub.link.request_work().await.unwrap(), None);
    let waits = Some("Waiting for Pinned worker (paused)".to_owned());
    assert_eq!(reason(&hub, &task).await, waits);

    hub.db
        .mark_remote_workers_offline(hub.clock.now())
        .await
        .unwrap();
    assert_eq!(hub.link.request_work().await.unwrap(), None);
    assert_eq!(reason(&hub, &task).await, waits);
    let hub = hub.restart(Arc::new(NoHooks)).await;
    let link_again = hub.core.link(worker);
    link_again.hello(&usable_report()).await.unwrap();
    let machine = hub.db.machine(worker).await.unwrap().unwrap();
    assert_eq!(machine.status, MachineStatus::Online);
    assert_eq!(machine.pause, Some(WorkerPause::Paused));
    for link in [&link, &link_again, &hub.link] {
        assert_eq!(link.request_work().await.unwrap(), None);
    }
    assert!(
        hub.db
            .eligible_machines(pinned)
            .await
            .unwrap()
            .iter()
            .any(|machine| machine.id == worker),
        "the project's tasks still run there once it is resumed"
    );

    assert_eq!(set_paused(&hub, worker, false).await, None);
    assert_eq!(
        reason(&hub, &task).await,
        None,
        "resuming clears the reason before any poll"
    );
    let lease = link_again.request_work().await.unwrap().expect("resumed");
    assert_eq!(lease.lane_id, task.lane_id);
    assert_eq!(reason(&hub, &task).await, None);
}

/// A worker that dies while it drains holds no live lease once that expires,
/// so it stops showing as draining.
#[tokio::test]
async fn an_expired_lease_ends_draining() {
    let hub = TestHub::start().await;
    let general = hub.general().await.id;
    let agent = engineer(&hub, &[general]).await;
    let (worker, link) = paired_worker(&hub, "pool", None).await;
    queue(&hub, general, agent, "started").await;
    begin(&*link).await;
    assert_eq!(
        set_paused(&hub, worker, true).await,
        Some(WorkerPause::Draining)
    );
    hub.clock.advance(PAST_LEASE);
    assert_eq!(pause_of(&hub, worker).await, Some(WorkerPause::Paused));
    assert_eq!(link.request_work().await.unwrap(), None);
}

/// One worker paired with two spaces is paused in the one you chose, and the
/// hub's own runner and removed workers cannot be paused.
#[tokio::test]
async fn a_pause_covers_one_space_and_only_paired_workers() {
    let (work, home) = (TestHub::start().await, TestHub::start().await);
    let (in_work, _) = paired_worker(&work, "shared", None).await;
    let (in_home, link) = paired_worker(&home, "shared", None).await;
    set_paused(&work, in_work, true).await;
    assert_eq!(pause_of(&home, in_home).await, None);
    let general = home.general().await.id;
    let agent = engineer(&home, &[general]).await;
    queue(&home, general, agent, "home").await;
    assert!(link.request_work().await.unwrap().is_some());

    let eligible = |hub: TestHub, worker| async move {
        let general = hub.general().await.id;
        hub.db
            .eligible_machines(general)
            .await
            .unwrap()
            .iter()
            .any(|machine| machine.id == worker)
    };
    assert!(!eligible(work.clone(), in_work).await);
    assert!(eligible(home.clone(), in_home).await);

    let db = &work.db;
    let enrolled = |id| async move { db.machine(id).await.unwrap().unwrap().enrolled };
    assert!(enrolled(in_work).await);
    assert!(!enrolled(work.machine).await);
    work.db.revoke_paired_worker(in_work).await.unwrap();
    assert!(!enrolled(in_work).await);
    for machine in [work.machine, in_work] {
        assert!(
            work.api
                .org(OrgRequest::SetWorkerPaused {
                    machine,
                    paused: true
                })
                .await
                .is_err()
        );
    }
}

/// A runner sharing task slots with other spaces' runners asks for leads
/// first, so a message to a lead never waits for a slot
/// (docs/one-hub-per-machine.md §2.7).
#[tokio::test]
async fn lead_work_grants_lead_lanes_only() {
    let hub = TestHub::start().await;
    hub.hello().await;
    let general = hub.general().await.id;
    let agent = engineer(&hub, &[general]).await;
    let task = queue(&hub, general, agent, "a task").await;
    assert_eq!(
        hub.link.request_lead_work().await.unwrap(),
        None,
        "only a task is ready"
    );
    hub.send("m-1", "hello").await;
    let lead = hub
        .link
        .request_lead_work()
        .await
        .unwrap()
        .expect("the lead");
    assert_eq!(lead.lane_id, hub.general().await.lead_lane_id);
    assert_eq!(hub.link.request_lead_work().await.unwrap(), None);
    let granted = hub.link.request_work().await.unwrap().expect("the task");
    assert_eq!(granted.lane_id, task.lane_id);
}

#[tokio::test]
async fn a_guest_worker_is_invited_for_one_project_and_kept_as_a_guest() {
    let hub = TestHub::start().await;
    let now = hub.clock.now();
    let expires = now + Duration::from_secs(60);
    assert!(
        hub.db
            .issue_worker_enrollment_as(None, MachineTrust::Guest, "guest-space", expires, now)
            .await
            .is_err(),
        "a guest may not join the whole space"
    );

    let general = hub.general().await.id;
    hub.db
        .issue_worker_enrollment_as(Some(general), MachineTrust::Guest, "guest", expires, now)
        .await
        .unwrap();
    hub.db
        .redeem_worker_invite("guest", "runner:guest", now)
        .await
        .unwrap();
    let guest = hub
        .db
        .machine_by_endpoint("runner:guest")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(guest.trust, MachineTrust::Guest);
    assert_eq!(
        hub.db.project_worker(general).await.unwrap(),
        Some(guest.id)
    );
    assert!(!hub.db.is_space_worker(guest.id).await.unwrap());

    let (trusted, _) = paired_worker(&hub, "trusted", None).await;
    let trusted = hub.db.machine(trusted).await.unwrap().unwrap();
    assert_eq!(trusted.trust, MachineTrust::Trusted);
}
