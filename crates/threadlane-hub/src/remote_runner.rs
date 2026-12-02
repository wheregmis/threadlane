//! Owner-configured worker admission; workers never receive owner-client privileges.
use std::{collections::HashMap, net::SocketAddr, sync::Arc};

use anyhow::Context as _;
use async_trait::async_trait;
use threadlane_backend_antigravity::AntigravityBackend;
use threadlane_backend_claude::ClaudeBackend;
use threadlane_backend_codex::CodexBackend;
use threadlane_backend_opencode::OpencodeBackend;
use threadlane_core::{
    admission::AdmissionStore as _,
    ids::MachineId,
    link::HubLink,
    model::{Lane, LaneKind, Machine, MachineStatus, MachineTrust, NewMachine},
    runtime::NoHooks,
    store::MachineStore as _,
    time::SystemClock,
};
use threadlane_runner::{GitForge, GitWorkspaces, Runner};
use threadlane_transport_iroh::{EndpointId, RemoteRunnerLink, RunnerGate, load_or_create_key};

use crate::{
    DirLock,
    config::{DataDir, HubConfig, RemoteWorkerConfig},
    core::HubCore,
    link::LocalLink,
};

#[derive(Debug, Default)]
pub(crate) struct Routes {
    projects: HashMap<String, MachineId>,
    keys: HashMap<EndpointId, MachineId>,
}

impl Routes {
    pub(crate) async fn register(
        core: &HubCore,
        workers: &[RemoteWorkerConfig],
    ) -> anyhow::Result<Arc<Self>> {
        let mut routes = Self::default();
        // Validate all configuration before writing any memberships.
        let mut keys = std::collections::HashSet::new();
        let mut projects = std::collections::HashSet::new();
        let workers = workers
            .iter()
            .map(|w| -> anyhow::Result<_> {
                let key: EndpointId = w.public_key.parse().context("invalid runner public key")?;
                anyhow::ensure!(
                    !w.project.trim().is_empty() && !w.name.trim().is_empty(),
                    "worker project and name must not be blank"
                );
                anyhow::ensure!(keys.insert(key), "each worker key may appear only once");
                anyhow::ensure!(
                    projects.insert(&w.project),
                    "one remote worker per project is supported"
                );
                Ok((key, w))
            })
            .collect::<anyhow::Result<Vec<_>>>()?;
        for (key, w) in workers {
            let client_key = key.to_string();
            let endpoint_id = format!("runner:{client_key}");
            anyhow::ensure!(
                core.db().admitted_key(&client_key).await?.is_none(),
                "worker key may not reuse an owner client identity"
            );

            let machine = match core.db().machine_by_endpoint(&endpoint_id).await? {
                Some(existing) => existing,
                None => {
                    core.db()
                        .register_machine(&NewMachine {
                            name: w.name.clone(),
                            endpoint_id,
                            is_hub: false,
                            trust: MachineTrust::Trusted,
                            max_parallel: 1,
                        })
                        .await?
                }
            };
            anyhow::ensure!(!machine.is_hub, "worker key may not reuse the hub identity");
            routes.projects.insert(w.project.clone(), machine.id);
            routes.keys.insert(key, machine.id);
        }
        Ok(Arc::new(routes))
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.projects.is_empty()
    }

    pub(crate) fn gate(self: &Arc<Self>, core: &HubCore) -> Option<Arc<dyn RunnerGate>> {
        (!self.is_empty()).then(|| {
            Arc::new(Admission {
                core: core.clone(),
                routes: self.clone(),
            }) as Arc<dyn RunnerGate>
        })
    }

    pub(crate) fn target(&self, project: &str, lane: &Lane) -> Option<MachineId> {
        if lane.kind == LaneKind::Lead {
            return None;
        }
        lane.last_machine_id
            .or_else(|| self.projects.get(project).copied())
    }

    pub(crate) fn allows(&self, machine: &Machine, project: &str, lane: &Lane) -> bool {
        if lane.kind == LaneKind::Lead {
            return machine.is_hub;
        }
        match self.target(project, lane) {
            Some(owner) => owner == machine.id,
            None => machine.is_hub,
        }
    }
}

struct Admission {
    core: HubCore,
    routes: Arc<Routes>,
}

#[async_trait]
impl RunnerGate for Admission {
    async fn is_allowed(&self, key: EndpointId) -> bool {
        let Some(id) = self.routes.keys.get(&key) else {
            return false;
        };
        self.core
            .db()
            .machine(*id)
            .await
            .ok()
            .flatten()
            .is_some_and(|m| !m.is_hub && m.status != MachineStatus::Revoked)
    }

    async fn runner(&self, key: EndpointId) -> Option<Arc<dyn HubLink>> {
        let id = *self.routes.keys.get(&key)?;
        let machine = self.core.db().machine(id).await.ok()??;
        if machine.is_hub || machine.status == MachineStatus::Revoked {
            return None;
        }
        Some(Arc::new(
            LocalLink::new(self.core.clone(), id).with_routes(self.routes.clone()),
        ))
    }
}

/// Creates the worker data directory and prints only its public key.
pub fn print_key(data_dir: &DataDir) -> anyhow::Result<()> {
    std::fs::create_dir_all(data_dir.root())?;
    let key = load_or_create_key(&data_dir.root().join("worker.key"))?;
    println!("{}", key.public());
    Ok(())
}

/// Starts a worker using its own local backend configuration and worktree root.
pub async fn run(
    data_dir: &DataDir,
    config: &HubConfig,
    address: SocketAddr,
    hub_key: &str,
) -> anyhow::Result<()> {
    std::fs::create_dir_all(data_dir.root())?;
    let _lock = DirLock::acquire(data_dir)?;
    let hub: EndpointId = hub_key.parse().context("invalid pinned hub key")?;
    let link = RemoteRunnerLink::open(
        load_or_create_key(&data_dir.root().join("worker.key"))?,
        hub,
        address,
    )
    .await?;
    let runner = Runner::new(
        Arc::new(link),
        vec![
            Arc::new(ClaudeBackend::new(config.backends.claude.claude_config())),
            Arc::new(CodexBackend::new(config.backends.codex.codex_config())),
            Arc::new(AntigravityBackend::new(
                config.backends.antigravity.program.clone(),
            )),
            Arc::new(OpencodeBackend::new(
                config.backends.opencode.program.clone(),
            )),
        ],
        Arc::new(GitWorkspaces::new(data_dir.workspaces())),
        Arc::new(GitForge::with_gh(&config.github.gh)),
        Arc::new(SystemClock),
        Arc::new(NoHooks),
        config.runner_config(data_dir.lanes()),
    );
    runner
        .run(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use threadlane_core::{
        backend::{Probe, encode_backends},
        client::{OrgRequest, TaskReply, TaskRequest},
        link::LinkError,
        model::{BackendKind, Lease, MachineReport, Mode},
        store::{InboxStore as _, TaskStore as _},
    };
    use threadlane_transport_iroh::{SecretKey, hub_endpoint, serve_with_runners};

    #[tokio::test]
    async fn remote_worker_is_admitted_placed_and_fenced() {
        let dir = tempfile::tempdir().unwrap();
        let hub = crate::Hub::open(DataDir::new(dir.path()), HubConfig::default())
            .await
            .unwrap();
        let core = hub.core().await.unwrap();
        let api = core.api();
        api.org(OrgRequest::CreateProject {
            name: "Bench".into(),
            description: "isolated test".into(),
        })
        .await
        .unwrap();
        api.org(OrgRequest::CreateAgent {
            name: "Engineer".into(),
            role: "engineer".into(),
            instructions: String::new(),
            backends: vec![BackendKind::Claude],
        })
        .await
        .unwrap();
        api.org(OrgRequest::SetMode {
            project: Some("Bench".into()),
            agent: "Engineer".into(),
            mode: Some(Mode::OnRequest),
        })
        .await
        .unwrap();
        let TaskReply::Task { task } = api
            .tasks(TaskRequest::Create {
                team: false,
                project: Some("Bench".into()),
                title: "Verify worker".into(),
                goal: "no external action".into(),
                agent: "Engineer".into(),
                repositories: vec![],
                depends_on: vec![],
                playbooks: vec![],
                client_request_id: "verify-runner".into(),
            })
            .await
            .unwrap()
        else {
            panic!("expected a task")
        };

        let worker_secret = SecretKey::generate();
        let worker_key = worker_secret.public();
        let routes = Routes::register(
            &core,
            &[RemoteWorkerConfig {
                name: "Linux test worker".into(),
                public_key: worker_key.to_string(),
                project: "Bench".into(),
            }],
        )
        .await
        .unwrap();
        let hub_secret = SecretKey::generate();
        let hub_key = hub_secret.public();
        let endpoint = hub_endpoint(hub_secret, Some("127.0.0.1:0".parse().unwrap()), false)
            .await
            .unwrap();
        let address = endpoint.bound_sockets()[0];
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let serving = tokio::spawn(serve_with_runners(
            endpoint,
            api,
            core.gate(),
            routes.gate(&core),
            async move {
                let _ = stopped.await;
            },
        ));
        let report = MachineReport {
            capabilities: json!({"max_parallel": 1, "os":"linux"}),
            backends: encode_backends(&[(
                BackendKind::Claude,
                Probe {
                    installed: true,
                    version: Some("fixture".into()),
                    logged_in: true,
                    account_label: None,
                },
            )]),
            gh_login: false,
            load: 0,
        };
        let local_id = core.local_machine().await.unwrap();
        let local = LocalLink::new(core.clone(), local_id).with_routes(routes);
        let no_backend = MachineReport {
            backends: json!({}),
            ..report.clone()
        };
        local.hello(&no_backend).await.unwrap();
        assert!(
            local.request_work().await.unwrap().is_none(),
            "the Mac/hub must not steal the remote project task"
        );
        assert!(
            core.db()
                .task(task.id)
                .await
                .unwrap()
                .unwrap()
                .waiting_reason
                .as_deref()
                .is_some_and(|r| r.contains("Linux test worker (offline)"))
        );
        local.hello(&report).await.unwrap();

        let outsider = RemoteRunnerLink::open(SecretKey::generate(), hub_key, address)
            .await
            .unwrap();
        assert!(matches!(
            outsider.hello(&report).await,
            Err(LinkError::Unreachable)
        ));
        let worker = RemoteRunnerLink::open(worker_secret, hub_key, address)
            .await
            .unwrap();
        worker.hello(&report).await.unwrap();
        let machine = core
            .db()
            .machine_by_endpoint(&format!("runner:{worker_key}"))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(machine.status, MachineStatus::Online);
        let lease = worker
            .request_work()
            .await
            .unwrap()
            .expect("remote task is claimable");
        assert_eq!(lease.lane_id, task.lane_id);
        assert_eq!(lease.machine_id, machine.id);
        assert!(worker.request_work().await.unwrap().is_none());
        assert!(!worker.pending(&lease).await.unwrap().is_empty());
        let other = Lease {
            machine_id: local_id,
            ..lease
        };
        assert!(matches!(
            worker.pending(&other).await,
            Err(LinkError::Rejected(_))
        ));
        worker.release(&lease).await.unwrap();
        assert!(
            matches!(worker.pending(&lease).await, Err(LinkError::StaleLease { lane_id }) if lane_id == task.lane_id)
        );
        let replacement = worker.request_work().await.unwrap().unwrap();
        assert!(replacement.epoch > lease.epoch);
        let cutoff = core
            .db()
            .machine(machine.id)
            .await
            .unwrap()
            .unwrap()
            .last_seen
            .unwrap();
        core.db().mark_remote_workers_offline(cutoff).await.unwrap();
        assert_eq!(
            core.db().machine(machine.id).await.unwrap().unwrap().status,
            MachineStatus::Offline
        );
        core.db()
            .set_machine_status(machine.id, MachineStatus::Revoked)
            .await
            .unwrap();
        assert!(
            worker.heartbeat(&report, &[replacement]).await.is_err(),
            "existing sessions honor revocation"
        );
        assert!(core.db().lane(task.lane_id).await.unwrap().is_some());
        let _ = stop.send(());
        serving.await.unwrap();
    }
}
