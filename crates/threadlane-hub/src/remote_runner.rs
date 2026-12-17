//! Owner-configured worker admission; workers never receive owner-client privileges.
use std::{collections::HashSet, net::SocketAddr, sync::Arc};

use anyhow::Context as _;
use async_trait::async_trait;
use threadlane_backend_antigravity::AntigravityBackend;
use threadlane_backend_claude::ClaudeBackend;
use threadlane_backend_codex::CodexBackend;
use threadlane_backend_opencode::OpencodeBackend;
use threadlane_core::{
    admission::AdmissionStore as _,
    link::HubLink,
    model::{Machine, MachineStatus, MachineTrust, NewMachine},
    runtime::NoHooks,
    store::MachineStore as _,
    time::SystemClock,
};
use threadlane_runner::{GitForge, GitWorkspaces, Runner};
use threadlane_transport_iroh::{
    EndpointAddr, EndpointId, JoinCode, RemoteRunnerLink, RunnerGate, TransportAddr, join_worker,
    load_or_create_key,
};

use crate::{
    DirLock,
    config::{DataDir, HubConfig, RemoteWorkerConfig},
    core::HubCore,
    link::LocalLink,
};

/// Translate legacy TOML workers into the same membership table as app workers.
pub(crate) async fn register_configured_workers(
    core: &HubCore,
    workers: &[RemoteWorkerConfig],
) -> anyhow::Result<()> {
    // Validate all configuration before writing any memberships.
    let mut keys = HashSet::new();
    let mut projects = HashSet::new();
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
    // Reject identity conflicts before writing any membership.
    for (key, _) in &workers {
        anyhow::ensure!(
            core.inner.iroh.as_ref().is_none_or(|addr| addr.id != *key),
            "worker key may not reuse the hub identity"
        );
        anyhow::ensure!(
            core.db().admitted_key(&key.to_string()).await?.is_none(),
            "worker key may not reuse an owner client identity"
        );
        if let Some(machine) = core
            .db()
            .machine_by_endpoint(&format!("runner:{key}"))
            .await?
        {
            anyhow::ensure!(
                !core.db().is_space_worker(machine.id).await?,
                "a space-pooled key cannot also be configured as a project worker"
            );
        }
    }
    let mut pins = Vec::with_capacity(workers.len());
    for (key, w) in workers {
        let endpoint_id = format!("runner:{key}");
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
        pins.push((w.project.clone(), machine.id));
    }
    core.db().set_configured_workers(&pins).await?;
    Ok(())
}

pub(crate) fn worker_gate(core: &HubCore) -> Arc<dyn RunnerGate> {
    Arc::new(Admission { core: core.clone() })
}

struct Admission {
    core: HubCore,
}

impl Admission {
    async fn admitted_machine(&self, key: EndpointId) -> Option<Machine> {
        let db = self.core.db();
        let machine = db
            .machine_by_endpoint(&format!("runner:{key}"))
            .await
            .ok()??;
        if machine.is_hub || machine.status == MachineStatus::Revoked {
            return None;
        }
        db.worker_admitted(machine.id)
            .await
            .ok()?
            .then_some(machine)
    }
}

#[async_trait]
impl RunnerGate for Admission {
    async fn is_allowed(&self, key: EndpointId) -> bool {
        self.admitted_machine(key).await.is_some()
    }

    async fn runner(&self, key: EndpointId) -> Option<Arc<dyn HubLink>> {
        let id = self.admitted_machine(key).await?.id;
        Some(Arc::new(LocalLink::new(self.core.clone(), id)))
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
    run_link(data_dir, config, link, ctrl_c(), None).await
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedHub {
    key: String,
    addresses: Vec<SocketAddr>,
}

const SAVED_HUB: &str = "worker-hub.json";
const PENDING_HUB: &str = "worker-hub.pending.json";

impl SavedHub {
    fn read(path: &std::path::Path) -> anyhow::Result<Self> {
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    }

    fn persist_pending(&self, data_dir: &DataDir) -> anyhow::Result<()> {
        use std::io::Write as _;
        use std::os::unix::fs::OpenOptionsExt as _;

        let pending = data_dir.root().join(PENDING_HUB);
        if pending.exists() {
            anyhow::ensure!(
                Self::read(&pending)?.key == self.key,
                "Another hub may have already admitted this worker. Run worker-run to recover it, or choose a different data directory."
            );
        }
        let temp = data_dir
            .root()
            .join(format!("worker-hub-{}.tmp", uuid::Uuid::new_v4()));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temp)?;
        file.write_all(&serde_json::to_vec(self)?)?;
        file.sync_all()?;
        std::fs::rename(&temp, pending)?;
        std::fs::File::open(data_dir.root())?.sync_all()?;
        Ok(())
    }

    fn endpoint(&self) -> anyhow::Result<EndpointAddr> {
        let key: EndpointId = self.key.parse().context("invalid saved hub key")?;
        Ok(EndpointAddr::from_parts(
            key,
            self.addresses.iter().copied().map(TransportAddr::Ip),
        ))
    }
}

/// Redeem a new code from stdin and start the worker on the same connection settings.
pub async fn enroll(data_dir: &DataDir, config: &HubConfig) -> anyhow::Result<()> {
    use std::io::{BufRead as _, Read as _};
    std::fs::create_dir_all(data_dir.root())?;
    let _lock = DirLock::acquire(data_dir)?;
    eprintln!("Paste the one-time worker code and press Enter:");
    let mut line = String::new();
    std::io::BufReader::new(std::io::stdin().lock().take(8192)).read_line(&mut line)?;
    let link = redeem_locked(data_dir, &line).await?;
    println!("Machine enrolled. To reconnect later, use worker-run with this data directory.");
    run_link(data_dir, config, link, ctrl_c(), None).await
}

/// Redeems the worker code `code` into the empty membership directory
/// `data_dir`: makes its key, joins the space, and saves where the space
/// is. Doesn't run anything (docs/one-hub-per-machine.md §2.5).
///
/// # Errors
///
/// The directory is in use or already enrolled, the code is not a worker
/// code, or the space refuses it. When the space may have admitted the key
/// without the answer arriving, the enrollment is left pending, and the
/// service confirms it on its next start.
pub async fn redeem(data_dir: &DataDir, code: &str) -> anyhow::Result<()> {
    std::fs::create_dir_all(data_dir.root())?;
    let _lock = DirLock::acquire(data_dir)?;
    redeem_locked(data_dir, code).await.map(drop)
}

/// Whether `data_dir` holds a worker's enrollment, done or pending.
#[must_use]
pub fn is_enrolled(data_dir: &DataDir) -> bool {
    data_dir.root().join(SAVED_HUB).is_file() || data_dir.root().join(PENDING_HUB).is_file()
}

/// The key of the space `data_dir` is enrolled in, if any.
#[must_use]
pub fn enrolled_hub(data_dir: &DataDir) -> Option<String> {
    [SAVED_HUB, PENDING_HUB]
        .into_iter()
        .find_map(|file| SavedHub::read(&data_dir.root().join(file)).ok())
        .map(|saved| saved.key)
}

async fn redeem_locked(data_dir: &DataDir, code: &str) -> anyhow::Result<RemoteRunnerLink> {
    anyhow::ensure!(
        !data_dir.database().exists(),
        "Use a separate data directory for the worker."
    );
    let path = data_dir.root().join(SAVED_HUB);
    anyhow::ensure!(
        !path.exists(),
        "This worker is already paired. Run worker-run with this data directory."
    );
    let code = JoinCode::parse_worker(code)
        .map_err(anyhow::Error::msg)
        .context("Expected a worker code from Machines → Add Machine.")?;
    let key = load_or_create_key(&data_dir.root().join("worker.key"))?;
    let saved = SavedHub {
        key: code.hub.id.to_string(),
        addresses: code.hub.ip_addrs().copied().collect(),
    };
    saved.persist_pending(data_dir)?;
    let hub = saved.endpoint()?;
    let link = RemoteRunnerLink::for_hub(key.clone(), hub, true).await?;
    // A lost answer may have followed a committed join; verify with this key.
    if let Err(error) = join_worker(key, &code).await {
        if !matches!(error, threadlane_core::client::ApiError::Unreachable(_)) {
            return Err(error.into());
        }
        link.max_parallel().await.with_context(|| format!(
            "Join response could not be verified ({error}). When the hub is reachable, run worker-run with this data directory."))?;
    }
    promote_enrollment(data_dir)?;
    Ok(link)
}

/// Restart a previously enrolled worker without asking for another code.
pub async fn run_saved(data_dir: &DataDir, config: &HubConfig) -> anyhow::Result<()> {
    let _lock = DirLock::acquire(data_dir)?;
    let link = open_saved(data_dir).await?;
    run_link(data_dir, config, link, ctrl_c(), None).await
}

/// Runs the enrolled membership `data_dir` until `shutdown`, its runner
/// drawing task slots from `slots`: what the service runs for each of a
/// worker's memberships.
///
/// # Errors
///
/// The directory is in use or not enrolled, or the link fails.
pub(crate) async fn run_membership(
    data_dir: &DataDir,
    config: &HubConfig,
    shutdown: impl Future<Output = ()> + Send,
    slots: Option<&threadlane_runner::SlotPool>,
) -> anyhow::Result<()> {
    let _lock = DirLock::acquire(data_dir)?;
    let link = open_saved(data_dir).await?;
    run_link(data_dir, config, link, shutdown, slots).await
}

async fn open_saved(data_dir: &DataDir) -> anyhow::Result<RemoteRunnerLink> {
    let complete = data_dir.root().join(SAVED_HUB);
    let pending = !complete.exists();
    let saved = SavedHub::read(&if pending {
        data_dir.root().join(PENDING_HUB)
    } else {
        complete
    })
    .context("Machine not enrolled: run worker-join first.")?;
    let key = threadlane_transport_iroh::load_key(&data_dir.root().join("worker.key"))?;
    let link = RemoteRunnerLink::for_hub(key, saved.endpoint()?, true).await?;
    if pending {
        link.max_parallel().await.context(
            "Pending enrollment could not be confirmed. When reachable, retry worker-run; if the hub did not receive the code, retry worker-join with a fresh code for this hub.",
        )?;
        promote_enrollment(data_dir)?;
    }
    Ok(link)
}

async fn ctrl_c() {
    let _ = tokio::signal::ctrl_c().await;
}

fn promote_enrollment(data_dir: &DataDir) -> anyhow::Result<()> {
    std::fs::rename(
        data_dir.root().join(PENDING_HUB),
        data_dir.root().join(SAVED_HUB),
    )?;
    std::fs::File::open(data_dir.root())?.sync_all()?;
    Ok(())
}

async fn run_link(
    data_dir: &DataDir,
    config: &HubConfig,
    link: RemoteRunnerLink,
    shutdown: impl Future<Output = ()> + Send,
    slots: Option<&threadlane_runner::SlotPool>,
) -> anyhow::Result<()> {
    let imported = Some(data_dir.imported_skills_root());
    let runner = Runner::new(
        Arc::new(link),
        vec![
            Arc::new(ClaudeBackend::new(
                config.backends.claude.claude_config(imported.clone()),
            )),
            Arc::new(CodexBackend::new(
                config.backends.codex.codex_config(imported),
            )),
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
        config.runner_config(data_dir),
    );
    let runner = match slots {
        Some(pool) => runner.with_slots(pool),
        None => runner,
    };
    runner.run(shutdown).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use threadlane_core::{
        backend::{Probe, encode_backends},
        client::{OrgRequest, TaskReply, TaskRequest},
        link::{Begin, LinkError},
        model::{BackendKind, Lease, MachineReport, Mode},
        store::{InboxStore as _, TaskStore as _},
    };
    use threadlane_transport_iroh::{SecretKey, hub_endpoint, serve_with_runners};

    #[derive(Debug)]
    struct SlowTools;

    #[async_trait]
    impl threadlane_core::tools::ToolRegistry for SlowTools {
        fn definitions(&self) -> Vec<threadlane_core::tools::ToolDefinition> {
            self.definition("memory_view").into_iter().collect()
        }

        fn definition(&self, name: &str) -> Option<threadlane_core::tools::ToolDefinition> {
            (name == "memory_view").then(|| threadlane_core::tools::ToolDefinition {
                name: name.to_owned(),
                description: String::new(),
                input_schema: json!({}),
                tier: threadlane_core::tools::Tier::Read,
                safe_to_repeat: true,
            })
        }

        async fn execute(
            &self,
            _: &threadlane_core::tools::ToolContext,
            _: &str,
            _: serde_json::Value,
        ) -> Result<serde_json::Value, threadlane_core::tools::ToolError> {
            tokio::time::sleep(std::time::Duration::from_secs(9)).await;
            Ok(json!({"read": "completed"}))
        }
    }

    #[tokio::test]
    async fn remote_worker_is_admitted_placed_and_fenced() {
        let dir = tempfile::tempdir().unwrap();
        let hub = crate::Hub::open(DataDir::new(dir.path()), HubConfig::default())
            .await
            .unwrap();
        let core = hub.core().await.unwrap().with_tools(Arc::new(SlowTools));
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
        register_configured_workers(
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
            Some(worker_gate(&core)),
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
                    usage: Vec::new(),
                },
            )]),
            gh_login: false,
            load: 0,
        };
        let local_id = core.local_machine().await.unwrap();
        let local = LocalLink::new(core.clone(), local_id);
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

        // A skill import reaches this worker alone, and its answer comes back (#884).
        let bundle = threadlane_core::skill_import::SkillBundle {
            name: "testing".into(),
            source: threadlane_core::skill_import::BundleSource {
                repository: "acme/plugins".into(),
                path: String::new(),
                commit: "a".repeat(40),
                reference: None,
            },
            license: None,
            license_text: None,
            skills: Vec::new(),
        };
        let import = threadlane_core::link::HubMessage::ImportSkills {
            id: "unasked".into(),
            bundle: Box::new(bundle),
        };
        assert!(core.inner.wake.push_to(machine.id, &import));
        while worker.next_message().await.unwrap() != import {}
        assert!(matches!(
            worker.skills_imported("unasked", &Ok(Vec::new())).await,
            Err(LinkError::Rejected(why)) if why.contains("no skill import is waiting")
        ));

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
        let Begin::Run(run) = worker.begin_run(&replacement).await.unwrap() else {
            panic!("expected fixture run")
        };
        let args = json!({"path":"project/instructions.md"});
        let (slow, renewed) = tokio::join!(
            worker.call_tool(
                &replacement,
                run.run_id,
                Some("slow-fixture"),
                "memory_view",
                &args
            ),
            async {
                tokio::time::sleep(std::time::Duration::from_millis(8500)).await;
                worker.heartbeat(&report, &[replacement]).await
            }
        );
        assert_eq!(slow.unwrap(), json!({"read": "completed"}));
        assert_eq!(
            renewed.unwrap().len(),
            1,
            "heartbeat is not interrupted by a slow action"
        );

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
        register_configured_workers(&core, &[]).await.unwrap();
        assert!(!core.db().worker_admitted(machine.id).await.unwrap());
        assert_eq!(
            core.db()
                .lane(task.lane_id)
                .await
                .unwrap()
                .unwrap()
                .last_machine_id,
            Some(machine.id),
            "removing a config pin does not forget an existing worktree"
        );
        let _ = stop.send(());
        serving.await.unwrap();
    }
}

#[cfg(test)]
mod enrollment_tests {
    use super::*;
    use threadlane_core::{
        client::{OrgRequest, PairingReply, PairingRequest},
        store::OrgStore as _,
    };
    use threadlane_transport_iroh::{SecretKey, hub_addr, hub_endpoint, join, serve_with_runners};

    #[tokio::test]
    async fn configured_identity_conflicts_are_rejected_before_registration() {
        let tmp = tempfile::tempdir().unwrap();
        let hub = crate::Hub::open(DataDir::new(tmp.path()), HubConfig::default())
            .await
            .unwrap();
        let hub_key = SecretKey::generate().public();
        let core = hub
            .core()
            .await
            .unwrap()
            .with_iroh(EndpointAddr::new(hub_key));
        let fresh = SecretKey::generate().public();
        let workers = [
            RemoteWorkerConfig {
                name: "First".into(),
                public_key: fresh.to_string(),
                project: "Alpha".into(),
            },
            RemoteWorkerConfig {
                name: "Second".into(),
                public_key: hub_key.to_string(),
                project: "Beta".into(),
            },
        ];
        assert!(register_configured_workers(&core, &workers).await.is_err());
        assert!(
            core.db()
                .machine_by_endpoint(&format!("runner:{fresh}"))
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn enrollment_is_worker_only_single_use_persistent_and_revocable() {
        let tmp = tempfile::tempdir().unwrap();
        let hub = crate::Hub::open(DataDir::new(tmp.path()), HubConfig::default())
            .await
            .unwrap();
        let endpoint = hub_endpoint(
            SecretKey::generate(),
            Some("127.0.0.1:0".parse().unwrap()),
            false,
        )
        .await
        .unwrap();
        let address = endpoint.bound_sockets()[0];
        let hub_key = endpoint.id();
        let core = hub.core().await.unwrap().with_iroh(hub_addr(&endpoint));
        let api = core.api();
        api.org(OrgRequest::CreateProject {
            name: "Enrollment".into(),
            description: String::new(),
        })
        .await
        .unwrap();
        let project = core
            .db()
            .projects()
            .await
            .unwrap()
            .into_iter()
            .find(|p| p.name == "Enrollment")
            .unwrap()
            .id;
        register_configured_workers(&core, &[]).await.unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let task = tokio::spawn(serve_with_runners(
            endpoint,
            api.clone(),
            core.gate(),
            Some(worker_gate(&core)),
            async move {
                let _ = stopped.await;
            },
        ));
        async fn issue(
            api: &dyn threadlane_core::client::HubApi,
            project: threadlane_core::ids::ProjectId,
        ) -> JoinCode {
            let PairingReply::JoinCode { code, .. } = api
                .pairing(PairingRequest::IssueWorkerCode {
                    project,
                    guest: false,
                })
                .await
                .unwrap()
            else {
                panic!("worker code expected");
            };
            assert!(code.starts_with("tlw1-"));
            JoinCode::parse_worker(&code).unwrap()
        }
        let old = issue(api.as_ref(), project).await;
        let active = issue(api.as_ref(), project).await;
        let worker = SecretKey::generate();
        assert!(
            join_worker(worker.clone(), &old).await.is_err(),
            "a replacement invite invalidates the old one"
        );
        assert!(
            join(worker.clone(), &active, false).await.is_err(),
            "worker code cannot admit a desktop key"
        );
        let PairingReply::JoinCode { code, .. } =
            api.pairing(PairingRequest::IssueJoinCode).await.unwrap()
        else {
            panic!("desktop code expected");
        };
        let client_code: JoinCode = code.parse().unwrap();
        assert!(
            join_worker(worker.clone(), &client_code).await.is_err(),
            "desktop code cannot admit a worker"
        );
        // Simulate a process that saved the hub identity and lost the reply
        // after the hub committed the redemption.
        let pending_dir = DataDir::new(tmp.path().join("pending-worker"));
        std::fs::create_dir_all(pending_dir.root()).unwrap();
        SavedHub {
            key: hub_key.to_string(),
            addresses: vec![address],
        }
        .persist_pending(&pending_dir)
        .unwrap();
        join_worker(worker.clone(), &active).await.unwrap();
        assert!(!pending_dir.root().join(SAVED_HUB).exists());
        assert!(
            join_worker(SecretKey::generate(), &active).await.is_err(),
            "an invite cannot be used by a second host"
        );
        assert!(
            join(worker.clone(), &client_code, false).await.is_err(),
            "an admitted worker cannot upgrade to a desktop client"
        );
        let actual = core.db().project_worker(project).await.unwrap().unwrap();
        let remote = RemoteRunnerLink::open(worker.clone(), hub_key, address)
            .await
            .unwrap();
        assert_eq!(remote.max_parallel().await.unwrap(), Some(1));
        let saved = SavedHub::read(&pending_dir.root().join(PENDING_HUB)).unwrap();
        let recovered = RemoteRunnerLink::for_hub(worker.clone(), saved.endpoint().unwrap(), false)
            .await
            .unwrap();
        assert_eq!(recovered.max_parallel().await.unwrap(), Some(1));
        promote_enrollment(&pending_dir).unwrap();
        assert!(pending_dir.root().join(SAVED_HUB).exists());
        assert!(!pending_dir.root().join(PENDING_HUB).exists());
        let restarted_core = hub.core().await.unwrap();
        register_configured_workers(&restarted_core, &[])
            .await
            .unwrap();
        assert!(
            worker_gate(&restarted_core)
                .is_allowed(worker.public())
                .await
        );
        api.pairing(PairingRequest::RevokeWorker { machine: actual })
            .await
            .unwrap();
        assert!(
            remote.max_parallel().await.is_err(),
            "existing connection honors removal"
        );
        assert_eq!(core.db().project_worker(project).await.unwrap(), None);
        assert!(
            join_worker(SecretKey::generate(), &active).await.is_err(),
            "a consumed code stays invalid even after removal"
        );
        let fresh = issue(api.as_ref(), project).await;
        let error = join_worker(worker.clone(), &fresh).await.unwrap_err();
        assert!(error.to_string().contains("fresh worker data directory"));
        join_worker(SecretKey::generate(), &fresh).await.unwrap();
        let _ = stop.send(());
        task.await.unwrap();
    }
    #[tokio::test]
    async fn a_space_worker_runs_two_unpinned_projects_with_one_enrollment() {
        use serde_json::json;
        use threadlane_core::{
            backend::{Probe, encode_backends},
            client::{TaskReply, TaskRequest, UserMessage},
            link::Begin,
            model::{BackendKind, LaneKind, MachineReport, Mode},
            store::{InboxStore as _, TaskStore as _},
        };

        let data = tempfile::tempdir().unwrap();
        let hub = crate::Hub::open(DataDir::new(data.path()), HubConfig::default())
            .await
            .unwrap();
        let endpoint = hub_endpoint(
            SecretKey::generate(),
            Some("127.0.0.1:0".parse().unwrap()),
            false,
        )
        .await
        .unwrap();
        let address = endpoint.bound_sockets()[0];
        let hub_key = endpoint.id();
        let core = hub.core().await.unwrap().with_iroh(hub_addr(&endpoint));
        let api = core.api();
        api.org(OrgRequest::CreateAgent {
            name: "Engineer".into(),
            role: "engineer".into(),
            instructions: String::new(),
            backends: vec![BackendKind::Claude],
        })
        .await
        .unwrap();
        for project in ["One", "Two", "Pinned"] {
            api.org(OrgRequest::CreateProject {
                name: project.into(),
                description: String::new(),
            })
            .await
            .unwrap();
            api.org(OrgRequest::SetMode {
                project: Some(project.into()),
                agent: "Engineer".into(),
                mode: Some(Mode::OnRequest),
            })
            .await
            .unwrap();
        }
        let pinned = core
            .db()
            .projects()
            .await
            .unwrap()
            .into_iter()
            .find(|project| project.name == "Pinned")
            .unwrap()
            .id;
        register_configured_workers(&core, &[]).await.unwrap();
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let serving = tokio::spawn(serve_with_runners(
            endpoint,
            api.clone(),
            core.gate(),
            Some(worker_gate(&core)),
            async move {
                let _ = stopped.await;
            },
        ));
        async fn code(
            api: &dyn threadlane_core::client::HubApi,
            request: PairingRequest,
        ) -> JoinCode {
            let PairingReply::JoinCode { code, .. } = api.pairing(request).await.unwrap() else {
                panic!("worker code expected");
            };
            JoinCode::parse_worker(&code).unwrap()
        }
        let pinned_invite = code(
            api.as_ref(),
            PairingRequest::IssueWorkerCode {
                project: pinned,
                guest: false,
            },
        )
        .await;
        let old_pool = code(api.as_ref(), PairingRequest::IssueSpaceWorkerCode).await;
        let pool_invite = code(api.as_ref(), PairingRequest::IssueSpaceWorkerCode).await;
        let worker_key = SecretKey::generate();
        assert!(join_worker(worker_key.clone(), &old_pool).await.is_err());
        assert!(join(worker_key.clone(), &pool_invite, false).await.is_err());
        join_worker(worker_key.clone(), &pool_invite).await.unwrap();
        assert!(
            join_worker(SecretKey::generate(), &pool_invite)
                .await
                .is_err()
        );
        // Rotating the pool invite never consumes an unrelated project invite.
        join_worker(SecretKey::generate(), &pinned_invite)
            .await
            .unwrap();
        assert!(core.db().project_worker(pinned).await.unwrap().is_some());
        let worker_id = core
            .db()
            .machine_by_endpoint(&format!("runner:{}", worker_key.public()))
            .await
            .unwrap()
            .unwrap()
            .id;
        assert!(core.db().is_space_worker(worker_id).await.unwrap());
        assert!(core.db().worker_admitted(worker_id).await.unwrap());

        api.org(OrgRequest::AddRepository {
            project: Some("Two".into()),
            name: "api".into(),
            remote_url: "git@github.com:example/pool-fixture.git".into(),
            default_branch: Some("main".into()),
        })
        .await
        .unwrap();
        let mut tasks = Vec::new();
        for (name, repositories) in [
            ("Pinned", vec![]),
            ("One", vec![]),
            ("Two", vec!["api".into()]),
        ] {
            let TaskReply::Task { task } = api
                .tasks(TaskRequest::Create {
                    project: Some(name.into()),
                    title: format!("Task for {name}"),
                    goal: "No external work; test placement only".into(),
                    team: false,
                    agent: "Engineer".into(),
                    repositories,
                    depends_on: vec![],
                    playbooks: vec![],
                    client_request_id: format!("pool-{name}"),
                })
                .await
                .unwrap()
            else {
                panic!("expected a task")
            };
            tasks.push(task);
        }
        let worker = RemoteRunnerLink::open(worker_key.clone(), hub_key, address)
            .await
            .unwrap();
        let report = |backend: BackendKind, gh_login| MachineReport {
            capabilities: json!({"max_parallel": 1, "os": "linux"}),
            backends: encode_backends(&[(
                backend,
                Probe {
                    installed: true,
                    version: Some("fixture".into()),
                    logged_in: true,
                    account_label: None,
                    usage: Vec::new(),
                },
            )]),
            gh_login,
            load: 0,
        };
        let local = LocalLink::new(core.clone(), core.local_machine().await.unwrap());
        local
            .hello(&report(BackendKind::Codex, true))
            .await
            .unwrap();
        assert!(
            local.request_work().await.unwrap().is_none(),
            "an incompatible hub cannot pin pooled work first"
        );
        for project in [None, Some("One".to_owned())] {
            api.send_message(&UserMessage {
                project: project.clone(),
                text: "Lead-only fixture; no external work".into(),
                images: vec![],
                task: None,
                client_message_id: format!("pool-lead-{project:?}"),
            })
            .await
            .unwrap();
        }
        worker
            .hello(&report(BackendKind::Codex, false))
            .await
            .unwrap();
        assert!(
            worker.request_work().await.unwrap().is_none(),
            "wrong CLI must not create affinity"
        );
        worker
            .hello(&report(BackendKind::Claude, false))
            .await
            .unwrap();
        let first = worker.request_work().await.unwrap().unwrap();
        assert_eq!(first.machine_id, worker_id);
        assert_eq!(first.lane_id, tasks[1].lane_id);
        assert!(
            worker.request_work().await.unwrap().is_none(),
            "one active slot across the space"
        );
        let Begin::Run(run) = worker.begin_run(&first).await.unwrap() else {
            panic!("first project must start")
        };
        assert_eq!(run.task_id, Some(tasks[1].id));
        worker.complete(&first, run.run_id, None).await.unwrap();
        worker.release(&first).await.unwrap();
        assert!(
            worker.request_work().await.unwrap().is_none(),
            "repo-backed task requires a GitHub CLI login"
        );
        worker
            .hello(&report(BackendKind::Claude, true))
            .await
            .unwrap();
        let second = worker.request_work().await.unwrap().unwrap();
        assert_eq!(second.machine_id, worker_id);
        assert_eq!(second.lane_id, tasks[2].lane_id);

        // A second eligible pool member can't take over work already bound
        // to the first worker, even when the first worker releases the lease.
        let spare_key = SecretKey::generate();
        let spare_invite = code(api.as_ref(), PairingRequest::IssueSpaceWorkerCode).await;
        join_worker(spare_key.clone(), &spare_invite).await.unwrap();
        let spare = RemoteRunnerLink::open(spare_key, hub_key, address)
            .await
            .unwrap();
        spare
            .hello(&report(BackendKind::Claude, true))
            .await
            .unwrap();
        worker.release(&second).await.unwrap();
        assert!(spare.request_work().await.unwrap().is_none());
        let rebound = worker.request_work().await.unwrap().unwrap();
        assert_eq!(rebound.lane_id, tasks[2].lane_id);
        assert!(rebound.epoch > second.epoch);
        let Begin::Run(second_run) = worker.begin_run(&rebound).await.unwrap() else {
            panic!("second project must start on the same enrolled worker")
        };
        assert_eq!(second_run.task_id, Some(tasks[2].id));
        assert_eq!(second_run.repositories.len(), 1);
        assert!(
            core.db()
                .machine(worker_id)
                .await
                .unwrap()
                .unwrap()
                .app_paired
        );

        local
            .hello(&report(BackendKind::Claude, false))
            .await
            .unwrap();
        let lead = local.request_work().await.unwrap().unwrap();
        assert_eq!(
            core.db().lane(lead.lane_id).await.unwrap().unwrap().kind,
            LaneKind::Lead
        );
        local.release(&lead).await.unwrap();

        let restarted = hub.core().await.unwrap();
        assert!(
            worker_gate(&restarted)
                .is_allowed(worker_key.public())
                .await
        );
        api.pairing(PairingRequest::RevokeWorker { machine: worker_id })
            .await
            .unwrap();
        assert!(worker.request_work().await.is_err());
        assert!(
            spare.request_work().await.unwrap().is_none(),
            "revocation does not migrate unshipped work"
        );
        assert_eq!(
            core.db()
                .lane(tasks[2].lane_id)
                .await
                .unwrap()
                .unwrap()
                .last_machine_id,
            Some(worker_id)
        );
        assert!(
            core.db()
                .task(tasks[0].id)
                .await
                .unwrap()
                .unwrap()
                .last_machine_id
                .is_none()
        );
        let _ = stop.send(());
        serving.await.unwrap();
    }
}
