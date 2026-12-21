use std::collections::BTreeSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use serde_json::json;
use tempfile::TempDir;
use threadlane_client::ClientDirs;
use threadlane_core::client::TaskPullRequest;
use threadlane_core::client::{
    Accepted, ApiError, DecisionReply, DecisionRequest, FeedItem, HubApi, HubInfo, MemoryReply,
    MemoryRequest, OrgReply, OrgRequest, OverviewReply, OverviewRequest, PairingReply,
    PairingRequest, RecordedEvent, RunStep, RunSummary, RunUsage, StandingRuleSummary, TaskReply,
    TaskRequest, TimerReply, TimerRequest, UserMessage,
};
use threadlane_core::github::{CheckStatus, PullRequestStatus};
use threadlane_core::ids::{
    AgentId, LaneId, MachineId, OutboxId, RepositoryId, RunId, SessionId, TimerId,
};
use threadlane_core::model::{
    BackendKind, DecisionKind, DecisionOption, DecisionStatus, EventKind, MachineTrust, MemoryFile,
    Mode, OutboxMessage, OutboxStatus, Recurrence, Repository, Rule, Run, RunOutcome, RunStatus,
    Task, TaskOrigin, TaskStatus, Timer, TimerCategory, TimerCreator, TimerStatus, Urgency,
    Weekday, WorkerPause,
};
use threadlane_core::time::Timestamp;
use tokio::sync::oneshot;

use super::*;

type BlockedInfo = (oneshot::Sender<()>, oneshot::Receiver<()>);

/// A hub with the projects `api` and General, and what it was given.
/// While `down`, it answers nothing; while `old`, it answers like a hub
/// from before the Overview capability.
#[derive(Debug, Default)]
struct FakeHub {
    space: String,
    down: AtomicBool,
    blocked_info: Mutex<Option<BlockedInfo>>,
    old: AtomicBool,
    /// The space's pause, as `info` reports it.
    paused: AtomicBool,
    batched_work: AtomicBool,
    project_task_requests: AtomicI64,
    /// Answers like a hub from before it could list recorded events.
    no_recorded: AtomicBool,
    projects_fail: AtomicBool,
    lead_fail: AtomicBool,
    created: Mutex<Vec<ProjectSummary>>,
    archived: Mutex<BTreeSet<ProjectId>>,
    removed_projects: Mutex<BTreeSet<ProjectId>>,
    machines: Mutex<Vec<Machine>>,
    accounts: Mutex<Vec<Account>>,
    lead: Mutex<Option<Timestamp>>,
    lead_step: Mutex<Option<RunStep>>,
    stopped: Mutex<Vec<LaneTarget>>,
    pacing: Mutex<Pacing>,
    /// Days after which finished tasks are archived; 30 until set.
    archive_days: Mutex<Option<u32>>,
    /// Versions kept of each item; 20 until set.
    keep_versions: Mutex<Option<u32>>,
    /// Whether the Lead's replies stream (#860).
    stream_replies: Mutex<bool>,
    held: Mutex<Option<HeldResults>>,
    lead_runs: Mutex<Vec<LeadRun>>,
    task_runs: Mutex<Vec<RunSummary>>,
    now: AtomicI64,
    sent_count: AtomicI64,
    drop_next_send_ack: AtomicBool,
    send_receipts: Mutex<BTreeMap<String, EventId>>,
    sent_messages: Mutex<Vec<UserMessage>>,
    decisions: Mutex<Vec<Decision>>,
    traced_decisions: Mutex<Vec<Decision>>,
    tasks: Mutex<Vec<TaskSummary>>,
    history: Mutex<Vec<ConversationEntry>>,
    /// A project's own conversation, by name, in place of `history`.
    histories: Mutex<BTreeMap<String, Vec<ConversationEntry>>>,
    recent: Mutex<Vec<FeedItem>>,
    bindings: Mutex<Vec<BindingSummary>>,
    memory: Mutex<Vec<MemoryFile>>,
    timers: Mutex<Vec<Timer>>,
    dreaming: Mutex<BTreeMap<String, threadlane_core::client::DreamingStatus>>,
    findings: Mutex<Vec<threadlane_core::client::MemoryFinding>>,
    metrics: Mutex<Option<threadlane_core::client::OperationsMetrics>>,
    agents: Mutex<Vec<Agent>>,
    repositories: Mutex<Vec<Repository>>,
    recorded: Mutex<Vec<RecordedEvent>>,
    rules: Mutex<Vec<StandingRuleSummary>>,
    /// The space's ceiling; Assisted until set.
    ceiling: Mutex<Option<Mode>>,
    /// Agents whose task creation fails.
    refused_agents: Mutex<Vec<String>>,
    /// The project ceilings set, by project.
    project_ceilings: Mutex<Vec<(Option<String>, Mode)>>,
    /// The reference links of each project, by id (#886).
    reference_links: Mutex<BTreeMap<ProjectId, Vec<threadlane_core::reference::ReferenceLink>>>,
    /// The decisions answered with "always".
    always: Mutex<Vec<DecisionId>>,
    /// The hub's default model per backend, as `info` reports it.
    default_models: Mutex<BTreeMap<BackendKind, String>>,
    /// Each task's pull requests, as `task_pull_requests` answers.
    pulls: Mutex<BTreeMap<TaskId, Vec<TaskPullRequest>>>,
    /// Each task's pull request files; a task without any answers like a
    /// hub from before they could be read.
    pull_files: Mutex<BTreeMap<TaskId, Vec<threadlane_core::client::PullRequestFiles>>>,
    /// Each task's outputs (#939); `None` answers like a hub from before
    /// task outputs could be read.
    task_outputs: Mutex<Option<BTreeMap<TaskId, Vec<threadlane_core::work::ProjectOutput>>>>,
}

impl FakeHub {
    fn new(space: &str, decisions: Vec<Decision>) -> Arc<Self> {
        Arc::new(Self {
            space: space.to_owned(),
            decisions: Mutex::new(decisions),
            ..Self::default()
        })
    }

    fn when(&self) -> When {
        When {
            now: Timestamp::from_millis(self.now.load(Ordering::SeqCst)),
            offset_minutes: 0,
        }
    }

    fn up(&self) -> Result<(), ApiError> {
        if self.down.load(Ordering::SeqCst) {
            Err(ApiError::Unreachable("connection refused".to_owned()))
        } else {
            Ok(())
        }
    }
}

#[async_trait]
impl HubApi for FakeHub {
    async fn info(&self) -> Result<HubInfo, ApiError> {
        let blocked = self.blocked_info.lock().unwrap().take();
        if let Some((started, release)) = blocked {
            let _ = started.send(());
            let _ = release.await;
        }
        self.up()?;
        Ok(HubInfo {
            space: self.space.clone(),
            mode_ceiling: self.ceiling.lock().expect("lock").unwrap_or(Mode::Assisted),
            paused: self.paused.load(Ordering::SeqCst),
            schema_version: 1,
            update_version: None,
            default_models: self.default_models.lock().expect("lock").clone(),
            build: None,
            pid: None,
            space_uid: None,
        })
    }

    async fn projects(&self) -> Result<Vec<ProjectSummary>, ApiError> {
        self.project_list(false).await
    }

    async fn project_list(&self, include_archived: bool) -> Result<Vec<ProjectSummary>, ApiError> {
        self.up()?;
        if self.projects_fail.load(Ordering::SeqCst) {
            return Err(ApiError::Internal(
                "project list temporarily unavailable".to_owned(),
            ));
        }
        let created = self.created.lock().expect("lock").clone();
        let archived = self.archived.lock().expect("lock");
        let links = self.reference_links.lock().expect("lock");
        let removed = self.removed_projects.lock().expect("lock");
        Ok([
            ProjectSummary {
                id: ProjectId(1),
                name: "api".to_owned(),
                is_general: false,
                paused: false,
                mode_ceiling: None,
                archived: false,
                reference_links: Vec::new(),
            },
            ProjectSummary {
                id: ProjectId(2),
                name: "General".to_owned(),
                is_general: true,
                paused: false,
                mode_ceiling: None,
                archived: false,
                reference_links: Vec::new(),
            },
        ]
        .into_iter()
        .chain(created)
        .map(|project| ProjectSummary {
            archived: archived.contains(&project.id),
            reference_links: links.get(&project.id).cloned().unwrap_or_default(),
            ..project
        })
        .filter(|project| !removed.contains(&project.id) && (include_archived || !project.archived))
        .collect())
    }

    async fn send_message(&self, message: &UserMessage) -> Result<Accepted, ApiError> {
        self.up()?;
        let mut receipts = self.send_receipts.lock().unwrap();
        let project_id = project_id(message.project.as_deref());
        if let Some(event_id) = receipts.get(&message.client_message_id) {
            return Ok(Accepted {
                event_id: *event_id,
                project_id,
                duplicate: true,
            });
        }
        let target = message.task.map_or_else(
            || LaneTarget::Lead {
                project: message.project.clone(),
            },
            |task| LaneTarget::Task { task },
        );
        self.stopped
            .lock()
            .unwrap()
            .retain(|stopped| *stopped != target);
        self.sent_messages.lock().unwrap().push(message.clone());
        let event_id = EventId(99 + self.sent_count.fetch_add(1, Ordering::SeqCst));
        receipts.insert(message.client_message_id.clone(), event_id);
        if self.drop_next_send_ack.swap(false, Ordering::SeqCst) {
            return Err(ApiError::Unreachable("acknowledgement lost".into()));
        }
        Ok(Accepted {
            event_id,
            project_id,
            duplicate: false,
        })
    }

    async fn feed(&self, _after: i64, _wait: Duration) -> Result<Vec<FeedItem>, ApiError> {
        Err(ApiError::Invalid("unsupported".to_owned()))
    }

    async fn org(&self, request: OrgRequest) -> Result<OrgReply, ApiError> {
        self.up()?;
        if let OrgRequest::SetArchived { project, archived } = request {
            let mut project = self
                .project_list(true)
                .await?
                .into_iter()
                .find(|known| project.as_deref() == Some(known.name.as_str()))
                .ok_or_else(|| ApiError::NotFound(format!("project {project:?}")))?;
            let mut archived_ids = self.archived.lock().expect("lock");
            if archived {
                archived_ids.insert(project.id);
            } else {
                archived_ids.remove(&project.id);
            }
            project.archived = archived;
            return Ok(OrgReply::Project { project });
        }
        if let Some(reply) = imported_skill_reply(&request) {
            return reply;
        }
        if let OrgRequest::PreviewSkillBundle { .. } = request {
            return Ok(OrgReply::SkillBundle {
                preview: bundle_preview(),
            });
        }
        if let OrgRequest::InstallSkillBundle { review, machine } = &request {
            use threadlane_core::skill_import::{SkillOutcome, SkillResult};
            assert_eq!(
                (review.as_str(), *machine),
                ("reviewed-hash", MachineId::from(1))
            );
            let outcome = |name: &str, result, found_by: &[BackendKind]| SkillOutcome {
                name: name.into(),
                result,
                found_by: found_by.to_vec(),
                readiness: Vec::new(),
            };
            let kept = SkillResult::Kept {
                reason: "it exists".into(),
            };
            return Ok(OrgReply::SkillsImported {
                skills: vec![
                    outcome("junit", SkillResult::Installed, &[BackendKind::Codex]),
                    outcome("mine", kept, &[]),
                ],
            });
        }
        let request = match request {
            OrgRequest::CreateAgent {
                name,
                role,
                instructions,
                backends,
            } => OrgRequest::CreateAgentWithModels {
                name,
                role,
                instructions,
                backends,
                models: Default::default(),
            },
            other => other,
        };
        let mut bindings = self.bindings.lock().expect("lock");
        match request {
            OrgRequest::Pacing => Ok(OrgReply::Pacing {
                pacing: self.pacing.lock().unwrap().clone(),
            }),
            OrgRequest::SetPacing { pacing } => {
                *self.pacing.lock().unwrap() = pacing.clone();
                Ok(OrgReply::Pacing { pacing })
            }
            OrgRequest::TaskArchiving => Ok(OrgReply::TaskArchiving {
                days: self.archive_days.lock().unwrap().unwrap_or(30),
            }),
            OrgRequest::SetTaskArchiving { days } => {
                *self.archive_days.lock().unwrap() = Some(days);
                Ok(OrgReply::TaskArchiving { days })
            }
            OrgRequest::VersionRetention => Ok(OrgReply::VersionRetention {
                versions: self.keep_versions.lock().unwrap().unwrap_or(20),
            }),
            OrgRequest::SetVersionRetention { versions } => {
                *self.keep_versions.lock().unwrap() = Some(versions);
                Ok(OrgReply::VersionRetention { versions })
            }
            OrgRequest::ReplyStreaming => Ok(OrgReply::ReplyStreaming {
                on: *self.stream_replies.lock().unwrap(),
            }),
            OrgRequest::SetReplyStreaming { on } => {
                *self.stream_replies.lock().unwrap() = on;
                Ok(OrgReply::ReplyStreaming { on })
            }
            OrgRequest::Stop { target, .. } => {
                self.stopped.lock().unwrap().push(target);
                Ok(OrgReply::LaneUpdated)
            }
            OrgRequest::Bindings { .. } => Ok(OrgReply::Bindings {
                bindings: bindings.clone(),
            }),
            OrgRequest::SetMode { agent, mode, .. }
                if !bindings.iter().any(|b| b.agent == agent) =>
            {
                let binding = BindingSummary {
                    agent,
                    role: "reviewer".to_owned(),
                    mode,
                    is_lead: false,
                    max_parallel: 1,
                    overrides: Default::default(),
                };
                bindings.push(binding.clone());
                Ok(OrgReply::Binding { binding })
            }
            OrgRequest::Repositories { project } => Ok(OrgReply::Repositories {
                repositories: self
                    .repositories
                    .lock()
                    .expect("lock")
                    .iter()
                    .filter(|repository| repository.project_id == project_id(project.as_deref()))
                    .cloned()
                    .collect(),
            }),
            OrgRequest::Templates => Ok(OrgReply::Templates {
                templates: vec![threadlane_core::client::AgentTemplate {
                    id: "chief-of-staff".to_owned(),
                    name: "Chief of Staff".to_owned(),
                    role: "offers the next actions".to_owned(),
                    backends: vec![BackendKind::Codex, BackendKind::Claude],
                    instructions: "Offer a menu.".to_owned(),
                }],
            }),
            OrgRequest::Agents => Ok(OrgReply::Agents {
                agents: self.agents.lock().expect("lock").clone(),
            }),
            OrgRequest::CreateAgentWithModels {
                name,
                role,
                instructions,
                backends,
                models,
            } => {
                let mut agents = self.agents.lock().expect("lock");
                if agents.iter().any(|agent| agent.name == name) {
                    return Err(ApiError::Invalid(format!(
                        "an agent named {name:?} already exists"
                    )));
                }
                let agent = Agent {
                    id: AgentId(i64::try_from(agents.len()).expect("few") + 1),
                    name,
                    role,
                    instructions,
                    backends,
                    models: json!(models),
                    tools: json!({}),
                    skills: Vec::new(),
                    playbooks: Vec::new(),
                    requirements: json!({}),
                };
                agents.push(agent.clone());
                Ok(OrgReply::Agent { agent })
            }
            OrgRequest::CreateAgentWithSkills {
                name,
                role,
                instructions,
                backends,
                models,
                skills,
                playbooks,
            } => {
                let mut agents = self.agents.lock().expect("lock");
                if agents.iter().any(|agent| agent.name == name) {
                    return Err(ApiError::Invalid(format!(
                        "an agent named {name:?} already exists"
                    )));
                }
                let agent = Agent {
                    id: AgentId(i64::try_from(agents.len()).expect("few") + 1),
                    name,
                    role,
                    instructions,
                    backends,
                    models: json!(models),
                    tools: json!({}),
                    skills,
                    playbooks,
                    requirements: json!({}),
                };
                agents.push(agent.clone());
                Ok(OrgReply::Agent { agent })
            }
            OrgRequest::UpdateAgent {
                skills,
                playbooks,
                agent: from,
                name,
                role,
                instructions,
                backends,
                models,
            } => {
                let mut agents = self.agents.lock().expect("lock");
                let agent = agents
                    .iter_mut()
                    .find(|agent| agent.name == from)
                    .ok_or_else(|| ApiError::NotFound(format!("agent {from:?}")))?;
                if let Some(skills) = skills {
                    agent.skills = skills;
                }
                if let Some(playbooks) = playbooks {
                    agent.playbooks = playbooks;
                }
                if let Some(name) = name {
                    agent.name = name;
                }
                if let Some(role) = role {
                    agent.role = role;
                }
                if let Some(instructions) = instructions {
                    agent.instructions = instructions;
                }
                if let Some(backends) = backends {
                    agent.backends = backends
                        .iter()
                        .map(|backend| backend.parse().expect("a backend"))
                        .collect();
                }
                if let Some(models) = models {
                    if !agent.models.is_object() {
                        agent.models = json!({});
                    }
                    if let Some(map) = agent.models.as_object_mut() {
                        for (backend, model) in models {
                            let model = model.trim();
                            if model.is_empty() {
                                map.remove(&backend);
                            } else {
                                map.insert(backend, json!(model));
                            }
                        }
                    }
                }
                for binding in bindings.iter_mut().filter(|b| b.agent == from) {
                    binding.agent.clone_from(&agent.name);
                }
                Ok(OrgReply::Agent {
                    agent: agent.clone(),
                })
            }
            OrgRequest::DeleteAgent {
                agent,
                confirm_name,
            } => {
                if agent != confirm_name {
                    return Err(ApiError::Invalid("type the agent's name".to_owned()));
                }
                self.agents
                    .lock()
                    .expect("lock")
                    .retain(|known| known.name != agent);
                bindings.retain(|binding| binding.agent != agent);
                Ok(OrgReply::AgentDeleted { agent })
            }
            OrgRequest::AddRepository {
                project,
                name,
                remote_url,
                default_branch,
                ..
            } => {
                let mut repositories = self.repositories.lock().expect("lock");
                let repository = Repository {
                    id: RepositoryId(i64::try_from(repositories.len()).expect("few") + 1),
                    project_id: project_id(project.as_deref()),
                    name,
                    remote_url,
                    default_branch: default_branch.unwrap_or_else(|| "main".to_owned()),
                    protected_branches: Vec::new(),
                };
                repositories.push(repository.clone());
                Ok(OrgReply::Repository { repository })
            }
            OrgRequest::SetReferenceLinks {
                project,
                expected,
                links,
            } => {
                let id = project_id(project.as_deref());
                let mut known = self.reference_links.lock().expect("lock");
                if known.get(&id).cloned().unwrap_or_default() != expected {
                    return Err(ApiError::Invalid("the links changed".to_owned()));
                }
                known.insert(id, links.clone());
                Ok(OrgReply::Project {
                    project: ProjectSummary {
                        id,
                        name: project.unwrap_or_else(|| "General".to_owned()),
                        is_general: false,
                        paused: false,
                        mode_ceiling: None,
                        archived: false,
                        reference_links: links,
                    },
                })
            }
            OrgRequest::SetPaused { project, paused } => Ok(OrgReply::Project {
                project: ProjectSummary {
                    id: project_id(project.as_deref()),
                    name: project.unwrap_or_else(|| "General".to_owned()),
                    is_general: false,
                    paused,
                    mode_ceiling: None,
                    archived: false,
                    reference_links: Vec::new(),
                },
            }),
            OrgRequest::CreateProject { name, .. } => {
                let mut created = self.created.lock().expect("lock");
                let project = ProjectSummary {
                    id: ProjectId(3 + i64::try_from(created.len()).expect("few")),
                    name,
                    is_general: false,
                    paused: false,
                    mode_ceiling: None,
                    archived: false,
                    reference_links: Vec::new(),
                };
                created.push(project.clone());
                Ok(OrgReply::Project { project })
            }
            OrgRequest::DeletePreview { project } if project == "api" => {
                Ok(OrgReply::DeletePreview {
                    preview: deletion_test_preview(),
                })
            }
            OrgRequest::DeleteProject {
                project,
                confirm_name,
            } if project == "api" && project == confirm_name => {
                self.removed_projects.lock().unwrap().insert(ProjectId(1));
                Ok(OrgReply::ProjectDeleted {
                    project,
                    deleted: deletion_test_preview(),
                    leftovers: vec!["workspaces/clones/1".into()],
                })
            }
            OrgRequest::SetWorkerPaused { machine, paused } => {
                let mut machines = self.machines.lock().expect("lock");
                let worker = machines
                    .iter_mut()
                    .find(|known| known.id == machine)
                    .ok_or_else(|| ApiError::NotFound("no such worker".into()))?;
                worker.pause = paused.then_some(if worker.load > 0 {
                    WorkerPause::Draining
                } else {
                    WorkerPause::Paused
                });
                Ok(OrgReply::WorkerPaused {
                    pause: worker.pause,
                })
            }
            OrgRequest::SetSpacePaused { paused } => {
                self.paused.store(paused, Ordering::SeqCst);
                Ok(OrgReply::SpacePaused { paused })
            }
            OrgRequest::SetSpaceCeiling { mode } => {
                *self.ceiling.lock().expect("lock") = Some(mode);
                Ok(OrgReply::SpaceCeiling { ceiling: mode })
            }
            OrgRequest::SetCeiling { project, mode } => {
                self.project_ceilings
                    .lock()
                    .expect("lock")
                    .push((project.clone(), mode));
                Ok(OrgReply::Ceiling {
                    project: project.unwrap_or_else(|| "General".to_owned()),
                    ceiling: mode,
                })
            }
            OrgRequest::SetOverride {
                agent, tier, cell, ..
            } => {
                let binding = bindings
                    .iter_mut()
                    .find(|binding| binding.agent == agent)
                    .ok_or(ApiError::NotFound(agent.clone()))?;
                match cell {
                    Some(cell) => binding.overrides.insert(tier, cell),
                    None => binding.overrides.remove(&tier),
                };
                Ok(OrgReply::Overrides {
                    agent,
                    overrides: binding.overrides.clone(),
                })
            }
            OrgRequest::SetMaxParallel {
                agent,
                max_parallel,
                ..
            } => {
                let binding = bindings
                    .iter_mut()
                    .find(|binding| binding.agent == agent)
                    .ok_or(ApiError::NotFound(agent))?;
                binding.max_parallel = max_parallel;
                Ok(OrgReply::Binding {
                    binding: binding.clone(),
                })
            }
            OrgRequest::SetMode { agent, mode, .. } => {
                let binding = bindings
                    .iter_mut()
                    .find(|binding| binding.agent == agent)
                    .ok_or(ApiError::NotFound(agent))?;
                binding.mode = mode;
                Ok(OrgReply::Binding {
                    binding: binding.clone(),
                })
            }
            other => Err(ApiError::Invalid(format!("unsupported {other:?}"))),
        }
    }

    async fn decisions(&self, request: DecisionRequest) -> Result<DecisionReply, ApiError> {
        self.up()?;
        let mut decisions = self.decisions.lock().expect("lock");
        match request {
            DecisionRequest::Pending => Ok(DecisionReply::Pending {
                decisions: decisions.clone(),
            }),
            DecisionRequest::StandingRules { .. } => Ok(DecisionReply::StandingRules {
                rules: self.rules.lock().expect("lock").clone(),
            }),
            DecisionRequest::RevokeRule { rule } => {
                let mut rules = self.rules.lock().expect("lock");
                let listed = rules
                    .iter_mut()
                    .find(|listed| listed.rule.id == rule)
                    .ok_or_else(|| ApiError::NotFound(format!("standing rule {rule}")))?;
                listed.rule.revoked_at = Some(Timestamp::from_millis(5_000));
                Ok(DecisionReply::StandingRule {
                    rule: listed.clone(),
                })
            }
            DecisionRequest::AnswerAlways { decision: id, .. } => {
                self.always.lock().expect("lock").push(id);
                let index = decisions
                    .iter()
                    .position(|decision| decision.id == id)
                    .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
                let mut decision = decisions.remove(index);
                decision.status = DecisionStatus::Answered;
                Ok(DecisionReply::Answered {
                    decision: Box::new(decision),
                    recorded: true,
                })
            }
            DecisionRequest::Answer {
                decision: id,
                option,
                note,
            } => {
                let index = decisions
                    .iter()
                    .position(|decision| decision.id == id)
                    .ok_or_else(|| ApiError::NotFound(id.to_string()))?;
                let mut decision = decisions.remove(index);
                let option = decision
                    .options
                    .iter()
                    .position(|choice| choice.label == option)
                    .ok_or_else(|| ApiError::Invalid(format!("unknown option {option}")))?;
                decision.answer = Some(json!({
                    "option": option, "note": note, "answered_at": self.now.load(Ordering::SeqCst),
                }));
                decision.status = DecisionStatus::Answered;
                Ok(DecisionReply::Answered {
                    decision: Box::new(decision),
                    recorded: true,
                })
            }
            other => Err(ApiError::Invalid(format!("unsupported {other:?}"))),
        }
    }

    async fn pairing(&self, request: PairingRequest) -> Result<PairingReply, ApiError> {
        self.up()?;
        match request {
            PairingRequest::Clients => Ok(PairingReply::Clients {
                clients: Vec::new(),
            }),
            other => Err(ApiError::Invalid(format!("unsupported {other:?}"))),
        }
    }

    async fn overview(&self, request: OverviewRequest) -> Result<OverviewReply, ApiError> {
        self.up()?;
        if self.old.load(Ordering::SeqCst) {
            return Err(ApiError::Invalid("unknown variant `overview`".to_owned()));
        }
        let tasks = self.tasks.lock().expect("lock").clone();
        if self.no_recorded.load(Ordering::SeqCst)
            && matches!(
                request,
                OverviewRequest::Recorded { .. } | OverviewRequest::RecordedCount
            )
        {
            return Err(ApiError::Invalid("unknown variant `recorded`".to_owned()));
        }
        match request {
            OverviewRequest::Tasks { .. } => {
                self.project_task_requests.fetch_add(1, Ordering::SeqCst);
                Ok(OverviewReply::Tasks { tasks })
            }
            OverviewRequest::Running => Ok(OverviewReply::Tasks {
                tasks: tasks
                    .into_iter()
                    .filter(|summary| summary.task.status == TaskStatus::Running)
                    .collect(),
            }),
            OverviewRequest::Conversation {
                project,
                before,
                limit,
            } => {
                use crate::decision_record::conversation_time;
                let named = project.unwrap_or_else(|| "General".to_owned());
                let mut entries = self
                    .histories
                    .lock()
                    .expect("lock")
                    .get(&named)
                    .cloned()
                    .unwrap_or_else(|| self.history.lock().expect("lock").clone());
                entries.retain(|entry| {
                    conversation_time(entry)
                        .is_some_and(|at| before.is_none_or(|before| at < before))
                });
                entries.sort_by_key(conversation_time);
                let start = entries.len().saturating_sub(limit as usize);
                Ok(OverviewReply::Conversation {
                    entries: entries.split_off(start),
                })
            }
            OverviewRequest::Recent { .. } => Ok(OverviewReply::Recent {
                items: self.recent.lock().expect("lock").clone(),
            }),
            OverviewRequest::Machines => Ok(OverviewReply::Machines {
                machines: self.machines.lock().expect("lock").clone(),
                accounts: self.accounts.lock().expect("lock").clone(),
            }),
            OverviewRequest::Lead { .. } if self.lead_fail.load(Ordering::SeqCst) => {
                Err(ApiError::Internal("lead status unavailable".to_owned()))
            }
            OverviewRequest::Lead { project } => Ok(OverviewReply::Lead {
                latest_step: self.lead_step.lock().unwrap().clone(),
                running_since: *self.lead.lock().expect("lock"),
                stopped: self
                    .stopped
                    .lock()
                    .unwrap()
                    .contains(&LaneTarget::Lead { project }),
            }),
            OverviewRequest::HeldResults => Ok(OverviewReply::HeldResults {
                held: *self.held.lock().unwrap(),
            }),
            OverviewRequest::LeadRuns { .. } => Ok(OverviewReply::LeadRuns {
                runs: self.lead_runs.lock().expect("lock").clone(),
            }),
            OverviewRequest::Recorded { limit, .. } => {
                let recorded = self.recorded.lock().expect("lock");
                Ok(OverviewReply::Recorded {
                    events: recorded
                        .iter()
                        .take(usize::try_from(limit).expect("small"))
                        .cloned()
                        .collect(),
                    total: u64::try_from(recorded.len()).expect("few"),
                })
            }
            OverviewRequest::RecordedCount => Ok(OverviewReply::RecordedCount {
                total: u64::try_from(self.recorded.lock().expect("lock").len()).expect("few"),
            }),
            OverviewRequest::Task { task } | OverviewRequest::TaskOverview { task } => {
                let summary = tasks
                    .into_iter()
                    .find(|summary| summary.task.id == task)
                    .ok_or_else(|| ApiError::NotFound(format!("task {task}")))?;
                let runs = self
                    .task_runs
                    .lock()
                    .expect("lock")
                    .iter()
                    .filter(|row| row.run.lane_id == summary.task.lane_id)
                    .cloned()
                    .collect();
                Ok(OverviewReply::Task {
                    task: Box::new(TaskDetail {
                        summary,
                        branch: format!("threadlane/{task}"),
                        repositories: Vec::new(),
                        runs,
                        reviews: Vec::new(),
                        decisions: Vec::new(),
                        related: Vec::new(),
                        messages: Vec::new(),
                        proposed_by: None,
                        stopped: self
                            .stopped
                            .lock()
                            .unwrap()
                            .contains(&LaneTarget::Task { task }),
                        retry_after: None,
                    }),
                })
            }
            OverviewRequest::Work if self.batched_work.load(Ordering::SeqCst) => {
                use threadlane_core::client::{ProjectLeadStatus, WorkOverview};
                let projects = self.project_list(true).await?;
                let leads = projects
                    .iter()
                    .filter(|project| !project.archived)
                    .map(|project| ProjectLeadStatus {
                        project: project.name.clone(),
                        running_since: *self.lead.lock().unwrap(),
                        stopped: false,
                        latest_step: None,
                    })
                    .collect();
                Ok(OverviewReply::Work {
                    overview: WorkOverview {
                        projects,
                        tasks,
                        leads,
                    },
                })
            }
            OverviewRequest::Work => Err(ApiError::Invalid("unknown variant `work`".to_owned())),
            OverviewRequest::TaskPullRequests { task } => Ok(OverviewReply::TaskPullRequests {
                pulls: self
                    .pulls
                    .lock()
                    .unwrap()
                    .get(&task)
                    .cloned()
                    .unwrap_or_default(),
            }),
            OverviewRequest::TaskPullFiles { task } => self
                .pull_files
                .lock()
                .unwrap()
                .get(&task)
                .cloned()
                .map(|pulls| OverviewReply::TaskPullFiles { pulls })
                .ok_or_else(|| ApiError::Invalid("unknown variant `task_pull_files`".to_owned())),
            OverviewRequest::TaskOutputs { task } => self
                .task_outputs
                .lock()
                .unwrap()
                .as_ref()
                .map(|outputs| OverviewReply::TaskOutputs {
                    rows: outputs.get(&task).cloned().unwrap_or_default(),
                })
                .ok_or_else(|| {
                    ApiError::Invalid(
                        "unknown variant `task_outputs`, expected one of `routine_history`"
                            .to_owned(),
                    )
                }),
            other => Err(ApiError::Invalid(format!("unsupported {other:?}"))),
        }
    }

    /// Memory like a hub's: every write a new version by you, refused
    /// when over budget, at an index, or outside the project.
    async fn memory(&self, request: MemoryRequest) -> Result<MemoryReply, ApiError> {
        self.up()?;
        let mut files = self.memory.lock().expect("lock");
        let current = |files: &[MemoryFile], path: &str| {
            files
                .iter()
                .rfind(|file| file.path == path)
                .filter(|file| !file.deleted)
                .cloned()
        };
        let mut change = |path: String, content: String, deleted: bool| {
            let version = files.iter().filter(|file| file.path == path).count() + 1;
            let file = memory_file(&path, &content, i64::try_from(version).expect("few"), None);
            let file = MemoryFile { deleted, ..file };
            files.push(file.clone());
            MemoryReply::File { file }
        };
        match request {
            MemoryRequest::Dreaming { project } => {
                let status = self
                    .dreaming
                    .lock()
                    .unwrap()
                    .get(&project.unwrap_or_default())
                    .cloned()
                    .unwrap_or_default();
                Ok(MemoryReply::Dreaming { status })
            }
            MemoryRequest::SetDreaming { project, cadence } => {
                let mut state = self.dreaming.lock().unwrap();
                let status = state.entry(project.unwrap_or_default()).or_default();
                status.cadence = cadence;
                Ok(MemoryReply::Dreaming {
                    status: status.clone(),
                })
            }
            MemoryRequest::List { .. } => {
                let mut paths: Vec<String> = files.iter().map(|file| file.path.clone()).collect();
                paths.sort();
                paths.dedup();
                Ok(MemoryReply::Files {
                    files: paths
                        .iter()
                        .filter_map(|path| current(&files, path))
                        .collect(),
                })
            }
            MemoryRequest::History { path, .. } => Ok(MemoryReply::History {
                versions: files
                    .iter()
                    .filter(|file| file.path == path)
                    .cloned()
                    .collect(),
            }),
            MemoryRequest::Write { path, content, .. } if content.len() > 20 => {
                Err(ApiError::Invalid(format!(
                    "{path} would be {} bytes, over its budget of 20",
                    content.len()
                )))
            }
            MemoryRequest::Write { path, .. } if path.ends_with("INDEX.md") => Err(
                ApiError::Invalid("INDEX.md files are written by the system".to_owned()),
            ),
            MemoryRequest::Write { path, content, .. } => Ok(change(path, content, false)),
            MemoryRequest::Delete { path, .. } => Ok(change(path, String::new(), true)),
            other => Err(ApiError::Invalid(format!("unsupported {other:?}"))),
        }
    }

    async fn operations(
        &self,
        request: threadlane_core::client::OperationsRequest,
    ) -> Result<threadlane_core::client::OperationsReply, ApiError> {
        use threadlane_core::client::{OperationsReply, OperationsRequest, TraceInspection};

        self.up()?;
        match request {
            OperationsRequest::Trace { id } => Ok(OperationsReply::Trace {
                trace: TraceInspection {
                    decisions: self
                        .traced_decisions
                        .lock()
                        .expect("lock")
                        .iter()
                        .filter(|decision| decision.trace_id.as_deref() == Some(&id))
                        .cloned()
                        .collect(),
                    id,
                    events: Vec::new(),
                    runs: Vec::new(),
                    tool_calls: Vec::new(),
                    outbox: Vec::new(),
                },
            }),
            OperationsRequest::Metrics { project: None } => self
                .metrics
                .lock()
                .unwrap()
                .clone()
                .map(|metrics| OperationsReply::Metrics {
                    metrics: Box::new(metrics),
                })
                .ok_or_else(|| ApiError::Invalid("metrics unavailable".into())),
            OperationsRequest::CheckMemory {
                project: Some(project),
            } if project == "api" => Ok(OperationsReply::MemoryCheck {
                findings: self.findings.lock().unwrap().clone(),
            }),
            OperationsRequest::Rollback {
                project: None,
                path,
                version,
            } => {
                let mut files = self.memory.lock().expect("lock");
                let source = files
                    .iter()
                    .find(|file| file.path == path && file.version == version)
                    .cloned()
                    .ok_or_else(|| ApiError::NotFound(format!("{path} v{version}")))?;
                let next_version = files.iter().filter(|file| file.path == path).count() + 1;
                let restored = MemoryFile {
                    deleted: false,
                    ..memory_file(
                        &path,
                        &source.content,
                        i64::try_from(next_version).expect("few"),
                        None,
                    )
                };
                files.push(restored.clone());
                Ok(OperationsReply::RolledBack { file: restored })
            }
            other => Err(ApiError::Invalid(format!("unsupported {other:?}"))),
        }
    }

    /// Timers like a hub's: a routine you create is yours and requested
    /// work; an ended timer is no longer listed.
    async fn timers(&self, request: TimerRequest) -> Result<TimerReply, ApiError> {
        self.up()?;
        let mut timers = self.timers.lock().expect("lock");
        let mut set = |id: TimerId, status: TimerStatus| {
            let timer = timers
                .iter_mut()
                .find(|timer| timer.id == id)
                .ok_or_else(|| ApiError::NotFound(format!("timer {id}")))?;
            timer.status = status;
            Ok(TimerReply::Timer {
                timer: timer.clone(),
            })
        };
        match request {
            TimerRequest::Pause { timer } => set(timer, TimerStatus::Paused),
            TimerRequest::Resume { timer } => set(timer, TimerStatus::Active),
            TimerRequest::Cancel { timer } => set(timer, TimerStatus::Cancelled),
            TimerRequest::List { project } => Ok(TimerReply::Timers {
                timers: timers
                    .iter()
                    .filter(|timer| timer.project_id == project_id(project.as_deref()))
                    .filter(|timer| {
                        matches!(timer.status, TimerStatus::Active | TimerStatus::Paused)
                    })
                    .cloned()
                    .collect(),
            }),
            TimerRequest::CreateRoutine {
                project,
                instruction,
                recurrence,
                ..
            } => {
                let id = i64::try_from(timers.len()).expect("few") + 1;
                let mut created = timer(
                    id,
                    project_id(project.as_deref()),
                    Some(recurrence),
                    TimerCreator::User,
                );
                created.instruction = instruction;
                timers.push(created.clone());
                Ok(TimerReply::Timer { timer: created })
            }
            other => Err(ApiError::Invalid(format!("unsupported {other:?}"))),
        }
    }
    /// Tasks like a hub's: yours and queued; a cancel ends one.
    async fn tasks(&self, request: TaskRequest) -> Result<TaskReply, ApiError> {
        self.up()?;
        let mut tasks = self.tasks.lock().expect("lock");
        match request {
            TaskRequest::Create {
                title,
                goal,
                agent,
                depends_on,
                playbooks,
                team,
                ..
            } => {
                if self.refused_agents.lock().expect("lock").contains(&agent) {
                    return Err(ApiError::Invalid(format!("{agent} is busy")));
                }
                let mut created = task(
                    i64::try_from(tasks.len()).expect("few") + 1,
                    TaskStatus::Queued,
                    None,
                );
                created.task.title = title;
                created.task.goal = goal;
                created.task.depends_on = depends_on;
                created.task.playbooks = playbooks;
                created.agent = agent;
                if team {
                    created.task.origin = TaskOrigin::TeamRequest;
                }
                tasks.push(created.clone());
                Ok(TaskReply::Task { task: created.task })
            }
            TaskRequest::Cancel { task: id } => {
                let summary = tasks
                    .iter_mut()
                    .find(|summary| summary.task.id == id)
                    .ok_or_else(|| ApiError::NotFound(format!("task {id}")))?;
                summary.task.status = TaskStatus::Cancelled;
                Ok(TaskReply::Task {
                    task: summary.task.clone(),
                })
            }
            TaskRequest::SetArchived { task: id, archived } => {
                let summary = tasks
                    .iter_mut()
                    .find(|summary| summary.task.id == id)
                    .ok_or_else(|| ApiError::NotFound(format!("task {id}")))?;
                if archived && !summary.task.status.is_terminal() {
                    return Err(ApiError::Invalid(format!("task {id} has not ended")));
                }
                summary.task.archived_at = archived.then(|| self.when().now);
                Ok(TaskReply::Task {
                    task: summary.task.clone(),
                })
            }
            TaskRequest::Retry { task: id } => {
                let summary = tasks
                    .iter_mut()
                    .find(|summary| summary.task.id == id)
                    .ok_or_else(|| ApiError::NotFound(format!("task {id}")))?;
                if summary.task.status != TaskStatus::Failed {
                    return Err(ApiError::Invalid(format!("task {id} has not failed")));
                }
                summary.task.status = TaskStatus::Queued;
                Ok(TaskReply::Task {
                    task: summary.task.clone(),
                })
            }
            TaskRequest::Reassign { task: id, agent } => {
                let summary = tasks
                    .iter_mut()
                    .find(|summary| summary.task.id == id)
                    .ok_or_else(|| ApiError::NotFound(format!("task {id}")))?;
                if summary.task.status != TaskStatus::Queued {
                    return Err(ApiError::Invalid(format!("task {id} has started")));
                }
                summary.agent = agent;
                Ok(TaskReply::Task {
                    task: summary.task.clone(),
                })
            }
            // The fake numbers repositories by name: `app` is 1.
            TaskRequest::AttachRepositories {
                task: id,
                repositories,
            } => {
                let summary = tasks
                    .iter_mut()
                    .find(|summary| summary.task.id == id)
                    .ok_or_else(|| ApiError::NotFound(format!("task {id}")))?;
                if repositories != ["app"] {
                    return Err(ApiError::Invalid(format!("no {repositories:?}")));
                }
                summary.task.repositories.push(RepositoryId(1));
                Ok(TaskReply::Task {
                    task: summary.task.clone(),
                })
            }
            other => Err(ApiError::Invalid(format!("unsupported {other:?}"))),
        }
    }
}

/// The project id a fake hub gives `project`: api is 1, General 2.
fn project_id(project: Option<&str>) -> ProjectId {
    ProjectId(if project == Some("api") { 1 } else { 2 })
}

/// A timer of project `project` like a hub's, due at 09:00 on day one.
fn timer(id: i64, project: ProjectId, recurrence: Option<Recurrence>, by: TimerCreator) -> Timer {
    Timer {
        id: TimerId(id),
        project_id: project,
        lane_id: LaneId(1),
        agent_id: None,
        task_ref: None,
        category: if recurrence.is_some() {
            TimerCategory::Schedule
        } else {
            TimerCategory::FollowUp
        },
        due_at: Timestamp::from_millis(9 * 3_600_000),
        recurrence,
        instruction: format!("Check {id}"),
        status: TimerStatus::Active,
        created_by: by,
        created_by_call: None,
        last_fired_at: None,
        fire_count: 0,
        missed_grace_minutes: None,
        watch_pr: None,
        triage_model: None,
        triage_backend: None,
        requested: by == TimerCreator::User,
    }
}

fn memory_file(path: &str, content: &str, version: i64, run: Option<i64>) -> MemoryFile {
    MemoryFile {
        id: threadlane_core::ids::MemoryFileId(version),
        path: path.to_owned(),
        content: content.to_owned(),
        version,
        written_by_run: run.map(RunId),
        deleted: false,
        written_at: Timestamp::from_millis(version * 60_000),
    }
}

fn decision(id: i64, created_at: i64) -> Decision {
    let option = |label: &str, approve: bool| DecisionOption {
        label: label.to_owned(),
        effect: json!({ "approve": approve }),
    };
    Decision {
        trace_id: None,
        id: DecisionId(id),
        project_id: ProjectId(1),
        lane_id: LaneId(1),
        task_id: None,
        session_id: None,
        run_id: None,
        tool_call_id: None,
        tool: "open_pull_request".to_owned(),
        arguments: json!({}),
        arguments_hash: String::new(),
        kind: DecisionKind::Approval,
        question: format!("Question {id}?"),
        context: String::new(),
        options: vec![option("approve", true), option("decline", false)],
        recommended: Some(0),
        offers_standing_rule: false,
        status: DecisionStatus::Pending,
        answer: None,
        expires_at: None,
        created_at: Timestamp::from_millis(created_at),
        outcome: None,
        proposed_by: None,
        urgent: true,
    }
}

fn feed_item(seq: i64, kind: OutboxKind, body: Json, at: i64) -> FeedItem {
    FeedItem {
        digest: Vec::new(),
        seq,
        message: OutboxMessage {
            trace_id: None,
            id: OutboxId(seq),
            project_id: Some(ProjectId(1)),
            lane_id: None,
            session_id: None,
            run_id: None,
            tool_call_id: None,
            kind,
            decision_id: None,
            channel: "client".to_owned(),
            body,
            urgency: Urgency::Normal,
            status: OutboxStatus::Sent,
            not_before: None,
            attempts: 1,
            channel_message_id: None,
            created_at: Timestamp::from_millis(at),
            sent_at: Some(Timestamp::from_millis(at)),
            delivery_seq: Some(seq),
        },
        project_name: Some("api".to_owned()),
        delivered_at: Timestamp::from_millis(at),
    }
}

fn item(space: &str, seq: i64, kind: OutboxKind, body: Json) -> SpaceFeedItem {
    SpaceFeedItem {
        space: space.to_owned(),
        item: feed_item(seq, kind, body, 2_000),
    }
}

/// A space-wide account notice, as the hub keys it.
fn account_notice(seq: i64, key: &str, text: &str) -> FeedItem {
    let mut notice = feed_item(seq, OutboxKind::SystemNotice, json!({ "text": text }), seq);
    notice.message.project_id = None;
    notice.project_name = None;
    notice.message.tool_call_id = Some(key.to_owned());
    notice
}

fn task(id: i64, status: TaskStatus, waiting_reason: Option<&str>) -> TaskSummary {
    TaskSummary {
        latest_step: None,
        task: Task {
            id: TaskId(id),
            project_id: ProjectId(1),
            lane_id: LaneId(10 + id),
            agent_id: AgentId(2),
            title: format!("Task {id}"),
            goal: String::new(),
            repositories: Vec::new(),
            parent_task_id: None,
            depends_on: Vec::new(),
            origin: TaskOrigin::User,
            status,
            priority: 0,
            created_by_call: None,
            last_machine_id: None,
            waiting_reason: waiting_reason.map(str::to_owned),
            result: None,
            created_at: Timestamp::from_millis(1_000),
            playbooks: Vec::new(),
            publication_blocker: None,
            archived_at: None,
        },
        project: "api".to_owned(),
        agent: "Engineer".to_owned(),
        machine: (status == TaskStatus::Running).then(|| "macbook".to_owned()),
        active_machine_id: None,
        running_since: (status == TaskStatus::Running).then(|| Timestamp::from_millis(0)),
        completed_at: None,
    }
}

/// Twelve minutes after the epoch, in UTC.
fn when() -> When {
    When {
        now: Timestamp::from_millis(12 * 60_000),
        offset_minutes: 0,
    }
}

/// A core with each `(name, hub)` paired for this process only.
fn core(hubs: &[(&str, &Arc<FakeHub>)]) -> (TempDir, ClientCore) {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut core = ClientCore::load(ClientDirs::new(dir.path())).expect("load");
    for (name, hub) in hubs {
        core = core.with_hub(name, Arc::clone(hub) as Arc<dyn HubApi>);
    }
    (dir, core)
}

fn queue(state: &AppState) -> Vec<(String, String)> {
    state
        .queue()
        .iter()
        .map(|queued| (queued.space.clone(), queued.decision.id.to_string()))
        .collect()
}

fn pair(space: &str, id: &str) -> (String, String) {
    (space.to_owned(), id.to_owned())
}

#[tokio::test]
async fn decisions_from_two_hubs_merge_oldest_first() {
    let work = FakeHub::new("Work", vec![decision(1, 3_000), decision(2, 1_000)]);
    let home = FakeHub::new("Home", vec![decision(1, 2_000)]);
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();

    state.apply(refresh(&core).await);

    assert_eq!(
        queue(&state),
        [
            pair("work", "D-0002"),
            pair("home", "D-0001"),
            pair("work", "D-0001")
        ]
    );
    let names: Vec<&str> = state.spaces().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["work", "home"]);
    assert!(state.spaces().iter().all(|s| s.reach == Reach::Reachable));
    assert_eq!(state.project_name("home", ProjectId(1)), Some("api"));
}

#[tokio::test]
async fn the_to_picker_lists_each_space_lead_first_and_names_spaces_only_when_several() {
    let work = FakeHub::new("Work", vec![]);
    let (_one, single) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&single).await);
    assert_eq!(state.lead_targets(), [("work", "General"), ("work", "api")]);
    assert_eq!(state.lead_name("work", "General"), "Space lead");
    assert_eq!(state.to_label("work", "General"), "To: Space lead");
    assert_eq!(state.to_label("work", "api"), "To: api lead");

    let home = FakeHub::new("Home", vec![]);
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    state.apply(refresh(&core).await);
    assert_eq!(
        state.lead_targets(),
        [
            ("work", "General"),
            ("work", "api"),
            ("home", "General"),
            ("home", "api")
        ]
    );
    assert_eq!(state.to_label("home", "api"), "To: home · api lead");
}

#[tokio::test]
async fn a_chat_tab_sends_to_its_own_lead_until_another_is_picked_there() {
    let work = FakeHub::new("Work", vec![]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    assert_eq!(state.chat_target("work", "api"), ("work", "api"));

    state.set_chat_target(("work", "api"), ("work", "General"));
    assert_eq!(state.chat_target("work", "api"), ("work", "General"));
    assert_eq!(
        state.chat_target("work", "General"),
        ("work", "General"),
        "another page keeps its own lead"
    );
    state.set_chat_target(("work", "api"), ("work", "gone"));
    assert_eq!(
        state.chat_target("work", "api"),
        ("work", "api"),
        "unknown lead"
    );

    state.set_chat_target(("work", "api"), ("work", "General"));
    state.reset_chat_target();
    assert_eq!(
        state.chat_target("work", "api"),
        ("work", "api"),
        "after navigating"
    );
}

#[test]
fn choosing_another_recipient_carries_the_draft_being_typed() {
    let mut state = AppState::default();
    let api = Destination::Lead("work".into(), "api".into());
    let general = Destination::Lead("work".into(), "General".into());
    state.edit_draft(&api, "Ship it");
    state.move_draft(&api, &general);
    assert_eq!(state.draft(&general), "Ship it");
    assert!(
        state.draft(&api).is_empty(),
        "no copy left on the page's own lead"
    );

    state.edit_draft(&api, "Second");
    state.move_draft(&api, &general);
    assert_eq!(state.draft(&general), "Second\n\nShip it");
}

#[test]
fn the_recipient_is_locked_while_a_send_is_held_or_images_load() {
    let mut state = AppState::default();
    let general = Destination::Lead("work".into(), "General".into());
    assert!(state.can_retarget(&general));

    state.loading_images(&general);
    assert!(!state.can_retarget(&general), "images loading");
    state.attach_images(&general, Ok(vec![]));
    assert!(state.can_retarget(&general));

    state.edit_draft(&general, "Ship it");
    assert!(
        state
            .request_send(general.clone(), Timestamp::from_millis(1_000))
            .held
            .is_some()
    );
    assert!(!state.can_retarget(&general), "send held");
    assert!(state.undo_send(&general));
    assert!(state.can_retarget(&general));
}

#[tokio::test]
async fn each_space_uses_its_own_general_project_for_main_chat() {
    let work = FakeHub::new("Work", vec![]);
    let home = FakeHub::new("Home", vec![]);
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.set_target("work", "api");

    for space in ["work", "home"] {
        assert_eq!(
            state.space(space).unwrap().main_chat_project(),
            Some("General")
        );
    }
    assert_eq!(state.target(), Some(("work", "api")));
}

#[tokio::test]
async fn an_unreachable_hub_does_not_hide_the_others() {
    let work = FakeHub::new("Work", vec![decision(1, 1_000)]);
    work.tasks
        .lock()
        .expect("lock")
        .push(task(1, TaskStatus::Running, None));
    let home = FakeHub::new("Home", vec![decision(1, 2_000)]);
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    work.down.store(true, Ordering::SeqCst);
    home.decisions.lock().expect("lock").push(decision(2, 500));
    state.apply(refresh(&core).await);

    let work_space = &state.spaces()[0];
    assert!(
        matches!(work_space.reach, Reach::Unreachable(_)),
        "work is shown as away"
    );
    assert_eq!(work_space.projects.len(), 2, "its last projects are kept");
    assert_eq!(work_space.running.len(), 1, "and what it last ran");
    assert_eq!(state.spaces()[1].reach, Reach::Reachable);
    assert_eq!(work_space.gap(Part::Running), None, "away is not an error");
    assert!(state.retry_soon(), "and is asked again soon");
    assert_eq!(
        queue(&state),
        [
            pair("home", "D-0002"),
            pair("work", "D-0001"),
            pair("home", "D-0001")
        ],
        "home's new decision shows; work's last known one stays"
    );
}

#[tokio::test]
async fn answering_removes_the_decision_from_the_queue_counts_and_board() {
    let mut in_task = decision(1, 1_000);
    in_task.task_id = Some(TaskId(7));
    let work = FakeHub::new("Work", vec![in_task, decision(2, 2_000)]);
    work.tasks
        .lock()
        .expect("lock")
        .push(task(7, TaskStatus::WaitingOnYou, None));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    assert!(state.is_pending("work", "D-0001"));
    assert_eq!(state.open_in("work", ProjectId(1)), 2, "per-project count");
    assert_eq!(state.open_in("work", ProjectId(2)), 0);
    let waiting = |state: &AppState| {
        state
            .board("work", "api", &when())
            .into_iter()
            .find(|column| column.title == "Waiting on you")
            .expect("column")
            .cards
    };
    assert_eq!(waiting(&state)[0].decision, Some(DecisionId(1)));
    assert_eq!(waiting(&state)[0].meta, "Engineer · D-0001 open");

    let answer = core
        .answer(Some("work"), "D-0001", "approve", Some("go ahead"))
        .await
        .expect("answer");
    state.answered(&answer);

    assert!(!state.is_pending("work", "D-0001"));
    assert_eq!(queue(&state), [pair("work", "D-0002")]);
    assert_eq!(state.open_in("work", ProjectId(1)), 1);
    assert_eq!(waiting(&state)[0].decision, None, "no Answer button");
    state.apply(refresh(&core).await);
    assert_eq!(queue(&state), [pair("work", "D-0002")], "the hub agrees");
}

#[test]
fn decisions_and_notices_raise_one_notification_and_messages_none() {
    let mut state = AppState::default();
    let card = item(
        "work",
        2,
        OutboxKind::Decision,
        json!({
            "text": "D-0003: Open a pull request? Answer with ...",
            "decision": "D-0003",
            "question": "Open a pull request?",
            "options": ["approve", "decline"],
        }),
    );

    assert_eq!(
        state.receive(item(
            "work",
            1,
            OutboxKind::Message,
            json!({ "text": "hi" })
        )),
        None
    );
    let alert = state.receive(card.clone()).expect("a decision notifies");
    assert_eq!(alert.tag(), "work/D-0003");
    assert_eq!(decision_of_tag(&alert.tag()), Some(("work", "D-0003")));
    assert_eq!(alert.body(), "Open a pull request?");
    assert_eq!(alert.options(), ["approve", "decline"]);
    let notice = state.receive(item(
        "work",
        3,
        OutboxKind::SystemNotice,
        json!({ "text": "the lead stopped" }),
    ));
    assert!(matches!(notice, Some(Alert::Notice { ref text, .. }) if text == "the lead stopped"));
    let notice = notice.expect("a notice notifies");
    assert_eq!(decision_of_tag(&notice.tag()), None, "nothing to answer");

    assert_eq!(
        state.receive(card),
        None,
        "a replayed card does not notify again"
    );
}

#[test]
fn a_quiet_decision_raises_no_alert_but_is_new_until_taken() {
    let mut state = AppState::default();
    let quiet = item(
        "work",
        4,
        OutboxKind::Decision,
        json!({ "text": "D-0004: Propose a task?", "decision": "D-0004", "urgent": false }),
    );
    assert!(state.is_new_decision(&quiet), "the queue is fetched again");
    assert_eq!(state.receive(quiet.clone()), None, "no alert");
    assert!(!state.is_new_decision(&quiet), "a replay fetches nothing");
    let message = item("work", 5, OutboxKind::Message, json!({ "text": "hi" }));
    assert!(!state.is_new_decision(&message));
}

fn said(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|line| match line {
            Line::Day(day) => format!("-- {day}"),
            Line::New => "new".to_owned(),
            Line::Sending { text, .. } => format!("sending: {text}"),
            Line::You { text, .. } => format!("you: {text}"),
            Line::SpaceLead { text, .. } => format!("General lead: {text}"),
            Line::ProjectReply { project, text, .. } => format!("{project} lead: {text}"),
            Line::Lead { text, .. } => format!("lead: {text}"),
            Line::Notice { text, .. } => format!("notice: {text}"),
            Line::Decision { card, pending, .. } => format!("{}: pending {pending}", card.id),
            Line::Quiet { text, .. } => text.clone(),
            Line::Stopped { .. } => "lead stopped".to_owned(),
            Line::DeliveryFailure { text, .. } => format!("failed: {text}"),
            Line::Digest { digest, .. } => digest.toggle.clone(),
            Line::Acted { tasks, .. } => format!(
                "created {}",
                tasks
                    .iter()
                    .map(|task| task.id.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
        })
        .collect()
}

#[tokio::test]
async fn the_conversation_merges_history_your_messages_and_the_feed_once_each() {
    let day = 86_400_000;
    let work = FakeHub::new("Work", Vec::new());
    *work.history.lock().expect("lock") = vec![
        ConversationEntry::You {
            event_id: EventId(1),
            text: "Fix the refunds".to_owned(),
            images: Vec::new(),
            at: Timestamp::from_millis(1_000),
        },
        ConversationEntry::Delivered {
            item: feed_item(1, OutboxKind::Message, json!({ "text": "On it" }), 2_000),
        },
        ConversationEntry::Delivered {
            item: feed_item(
                2,
                OutboxKind::Decision,
                json!({ "decision": "D-0001", "question": "Open it?", "options": ["yes"] }),
                day + 1_000,
            ),
        },
    ];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    // The feed delivers the same lead message again, and one more; you send
    // a message the history does not have yet.
    state.receive(SpaceFeedItem {
        space: "work".to_owned(),
        item: feed_item(1, OutboxKind::Message, json!({ "text": "On it" }), 2_000),
    });
    state.receive(SpaceFeedItem {
        space: "work".to_owned(),
        item: feed_item(
            3,
            OutboxKind::Message,
            json!({ "text": "Done" }),
            day + 3_000,
        ),
    });
    let sent_at = Timestamp::from_millis(day + 2_000);
    state.sent("work", "api", "Also the changelog", EventId(2), sent_at);
    // The next history load has your message too, under the same event id.
    work.history
        .lock()
        .expect("lock")
        .push(ConversationEntry::You {
            event_id: EventId(2),
            text: "Also the changelog".to_owned(),
            images: Vec::new(),
            at: sent_at,
        });
    state.apply_project(load_project(&core, "work", "api").await);

    let when = When {
        now: Timestamp::from_millis(day + 5_000),
        offset_minutes: 0,
    };
    assert_eq!(
        said(&state.conversation("work", "api", &when)),
        [
            "-- Yesterday",
            "you: Fix the refunds",
            "lead: On it",
            "-- Today",
            "D-0001: pending false",
            "you: Also the changelog",
            "lead: Done",
        ]
    );
    assert!(state.conversation("work", "General", &when).is_empty());
    assert!(state.conversation("home", "api", &when).is_empty());
    assert_eq!(state.earlier("work", "api"), None, "one page holds it all");
}

#[test]
fn an_item_seen_twice_is_shown_once() {
    let mut state = AppState::default();
    let first = item("work", 1, OutboxKind::Message, json!({ "text": "hi" }));
    state.receive(first.clone());
    assert!(state.home_has_new_replies());
    state.saw_home_replies();
    state.receive(first);
    assert!(!state.home_has_new_replies());
    // The same seq from another space is another item.
    state.receive(item(
        "home",
        1,
        OutboxKind::Message,
        json!({ "text": "hi" }),
    ));

    state.set_filter(Some("work"));
    state.saw_home_replies();
    assert!(!state.home_has_new_replies());
    state.set_filter(None);
    assert!(state.home_has_new_replies());

    let lines = |space| said(&state.conversation(space, "api", &when()));
    assert_eq!(lines("work"), ["-- Today", "lead: hi"]);
    assert_eq!(lines("home"), ["-- Today", "lead: hi"]);
    assert!(state.conversation("work", "other", &when()).is_empty());
}

#[tokio::test]
async fn the_board_groups_tasks_by_status_and_says_why_one_waits() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().expect("lock") = vec![
        task(1, TaskStatus::Queued, Some("waiting for T-0002 to be done")),
        task(2, TaskStatus::Running, None),
        task(3, TaskStatus::Queued, Some(BLOCKED_FOR_TEST)),
        task(4, TaskStatus::Done, None),
        task(5, TaskStatus::Queued, None),
    ];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);

    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    let detail = state.task("work", TaskId(1)).unwrap();
    assert_eq!(
        state.waiting_task("work", &detail.summary).as_deref(),
        Some("waiting for T-0002 to be done")
    );
    let queued = state
        .board("work", "api", &when())
        .into_iter()
        .find(|column| column.title == "Queued")
        .unwrap();
    assert_eq!(queued.cards[0].elapsed.as_deref(), Some("11 min"));
    let board: Vec<(&str, Vec<(TaskId, String)>)> = state
        .board("work", "api", &when())
        .into_iter()
        .map(|column| {
            (
                column.title,
                column
                    .cards
                    .into_iter()
                    .map(|card| (card.id, card.meta))
                    .collect(),
            )
        })
        .collect();
    let card = |id, meta: &str| (TaskId(id), meta.to_owned());
    assert_eq!(
        board,
        [
            (
                "Queued",
                vec![
                    card(1, "Engineer · waiting for T-0002 to be done"),
                    card(5, "Engineer · waiting for a machine"),
                ]
            ),
            (
                "Blocked",
                vec![card(3, &format!("Engineer · {BLOCKED_FOR_TEST}"))]
            ),
            ("Running", vec![card(2, "Engineer · macbook")]),
            ("Waiting on you", vec![]),
            ("Done", vec![card(4, "Engineer")]),
        ]
    );
    assert!(
        state
            .board("work", "other", &when())
            .iter()
            .all(|c| c.cards.is_empty())
    );
}

#[tokio::test]
async fn a_finished_only_board_keeps_the_four_default_columns_and_all_three_cards() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().expect("lock") =
        (1..=3).map(|id| task(id, TaskStatus::Done, None)).collect();
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);

    let board = state.board("work", "api", &when());
    let headers: Vec<_> = board
        .iter()
        .map(|column| (column.title, column.count))
        .collect();
    assert_eq!(
        headers,
        [
            ("Queued", 0),
            ("Running", 0),
            ("Waiting on you", 0),
            ("Done", 3)
        ]
    );
    let cards: Vec<_> = board[3].cards.iter().map(|card| card.id).collect();
    assert_eq!(cards, [TaskId(3), TaskId(2), TaskId(1)]);
}

#[test]
fn count_forms_use_singular_only_for_one() {
    for (one, many) in [
        ("machine", "machines"),
        ("task", "tasks"),
        ("result", "results"),
        ("run", "runs"),
        ("note", "notes"),
        ("file", "files"),
        ("rule", "rules"),
    ] {
        assert_eq!(count_form(0_usize, one, many), many);
        assert_eq!(count_form(1_usize, one, many), one);
        assert_eq!(count_form(2_usize, one, many), many);
    }
}

#[tokio::test]
async fn inbox_lists_the_newest_recent_failures_of_the_spaces_it_shows() {
    let day = 24 * 60 * 60 * 1_000;
    let failed = |id: i64, at: i64| {
        let mut summary = task(id, TaskStatus::Failed, None);
        summary.task.created_at = Timestamp::from_millis(at);
        summary
    };
    let work = FakeHub::new("Work", Vec::new());
    let mut tasks: Vec<_> = (1..=6).map(|id| failed(id, 10 * day + id)).collect();
    tasks.push(failed(7, 2 * day));
    tasks.push(task(8, TaskStatus::Done, None));
    *work.tasks.lock().expect("lock") = tasks;
    let home = FakeHub::new("Home", Vec::new());
    *home.tasks.lock().expect("lock") = vec![failed(9, 10 * day + 10)];
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let when = When {
        now: Timestamp::from_millis(12 * day),
        offset_minutes: 0,
    };
    let listed = |state: &AppState| -> Vec<_> {
        state
            .recent_failures(&when)
            .into_iter()
            .map(|(space, summary)| (space.to_owned(), summary.task.id.0))
            .collect()
    };

    assert_eq!(
        listed(&state),
        [
            ("home".to_owned(), 9),
            ("work".to_owned(), 6),
            ("work".to_owned(), 5),
            ("work".to_owned(), 4),
            ("work".to_owned(), 3),
        ],
        "newest first, at most five, none older than a week, no done tasks"
    );
    state.set_filter(Some("home"));
    assert_eq!(listed(&state), [("home".to_owned(), 9)]);
}

#[tokio::test]
async fn running_inbox_entries_open_the_right_task_when_spaces_share_an_id() {
    let personal = FakeHub::new("Personal", Vec::new());
    let work = FakeHub::new("Work", Vec::new());
    let mut reported = task(26, TaskStatus::Running, None);
    reported.task.title = "Bind Codex and Claude skills to agent profiles".into();
    reported.project = "threadlane".into();
    *personal.tasks.lock().unwrap() = vec![reported.clone(), task(27, TaskStatus::Queued, None)];
    *work.tasks.lock().unwrap() = vec![task(26, TaskStatus::Running, None)];
    let (_dir, core) = core(&[("personal", &personal), ("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    assert_eq!(state.running().len(), 2);
    state.set_filter(Some("personal"));
    let entries = state.running();
    assert_eq!(entries, [("personal", &reported)]);
    let (space, entry) = entries[0];
    let detail = load_task(&core, space, entry.task.id).await;
    state.apply_task(detail);
    assert_eq!(
        state.task("personal", TaskId(26)).unwrap().summary,
        reported
    );
}

#[tokio::test]
async fn inbox_is_caught_up_only_when_nothing_needs_you_and_nothing_runs_in_the_spaces_shown() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().expect("lock") = vec![task(1, TaskStatus::Running, None)];
    let home = FakeHub::new("Home", Vec::new());
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    assert_eq!(state.needs_you().count(), 0);
    assert!(
        !state.caught_up(),
        "a running task keeps the Inbox from saying caught up"
    );
    state.set_filter(Some("home"));
    assert!(state.caught_up(), "nothing runs in the space shown");
    state.set_filter(Some("work"));
    assert!(!state.caught_up());

    *work.tasks.lock().expect("lock") = vec![task(1, TaskStatus::Done, None)];
    state.apply(refresh(&core).await);
    assert!(state.caught_up(), "no decisions and nothing running");
}

const BLOCKED_FOR_TEST: &str = "blocked: every model account it can use is at its usage limit";

#[tokio::test]
async fn home_lists_what_runs_and_the_latest_result_per_project_filtered_by_space() {
    let work = FakeHub::new("Work", vec![decision(1, 1_000)]);
    *work.tasks.lock().expect("lock") = vec![
        task(1, TaskStatus::Running, None),
        task(2, TaskStatus::Queued, None),
    ];
    *work.recent.lock().expect("lock") = vec![
        feed_item(1, OutboxKind::Message, json!({ "text": "older" }), 1_000),
        feed_item(2, OutboxKind::Message, json!({ "text": "newer" }), 2_000),
    ];
    let home = FakeHub::new("Home", Vec::new());
    *home.recent.lock().expect("lock") = vec![feed_item(
        1,
        OutboxKind::Message,
        json!({ "text": "home result" }),
        3_000,
    )];
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    let running: Vec<_> = state
        .running()
        .into_iter()
        .map(|(space, summary)| (space, summary.task.id))
        .collect();
    assert_eq!(running, [("work", TaskId(1))]);
    let recent: Vec<_> = state
        .recent()
        .into_iter()
        .map(|item| (item.space.as_str(), item.text()))
        .collect();
    assert_eq!(
        recent,
        [
            ("home", "home result".to_owned()),
            ("work", "newer".to_owned())
        ]
    );
    assert_eq!(
        state.status_line(),
        "2 spaces reachable · 1 running · 1 needs you · 0 of 0 machines online"
    );
    assert_eq!(
        state.target(),
        Some(("work", "General")),
        "General by default"
    );

    state.set_filter(Some("home"));
    assert!(state.running().is_empty());
    assert_eq!(state.needs_you().count(), 0);
    assert_eq!(state.recent().len(), 1);
    assert_eq!(state.target(), Some(("home", "General")));
    state.set_target("work", "api");
    assert_eq!(state.target(), Some(("work", "api")), "the last one chosen");
}

#[tokio::test]
async fn a_space_is_blocked_from_its_blocked_notice_until_one_says_it_resumed() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    assert_eq!(state.blocked("work"), None);

    let notice = |seq, key: &str, text: &str| SpaceFeedItem {
        space: "work".to_owned(),
        item: account_notice(seq, key, text),
    };
    state.receive(notice(1, "system:account:1:blocked", "No account left."));
    assert_eq!(state.blocked("work").as_deref(), Some("No account left."));
    assert_eq!(state.blocked("home"), None, "per space");
    // Another notice does not end it.
    state.receive(item(
        "work",
        2,
        OutboxKind::SystemNotice,
        json!({ "text": "the lead stopped" }),
    ));
    assert!(state.blocked("work").is_some());
    state.receive(notice(3, "system:account:1:resumed", "Resumed."));
    assert_eq!(state.blocked("work"), None);

    // From history after a restart: the latest one counts.
    *work.recent.lock().expect("lock") = vec![account_notice(
        4,
        "system:account:2:blocked",
        "Blocked again.",
    )];
    state.apply(refresh(&core).await);
    assert_eq!(state.blocked("work").as_deref(), Some("Blocked again."));
}

#[tokio::test]
async fn a_mode_change_shows_in_the_project_at_once() {
    let work = FakeHub::new("Work", Vec::new());
    *work.bindings.lock().expect("lock") = vec![BindingSummary {
        agent: "Engineer".to_owned(),
        role: "engineer".to_owned(),
        mode: Some(Mode::OnRequest),
        is_lead: false,
        max_parallel: 1,
        overrides: Default::default(),
    }];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);

    let binding = core
        .set_mode(Some("work"), Some("api"), "Engineer", Some(Mode::Assisted))
        .await
        .expect("set mode");
    state.mode_set("work", "api", binding);

    let modes: Vec<_> = state
        .project("work", "api")
        .expect("loaded")
        .bindings
        .iter()
        .map(|binding| (binding.agent.as_str(), binding.mode))
        .collect();
    assert_eq!(modes, [("Engineer", Some(Mode::Assisted))]);
}

#[test]
fn a_task_s_timeline_has_its_runs_decisions_and_result() {
    let mut summary = task(7, TaskStatus::Done, None);
    summary.machine = Some("linux-box".to_owned());
    summary.task.result = Some(json!({ "summary": "Refunds are idempotent." }));
    let run = |id, started, ended, status, outcome| RunSummary {
        steps: Vec::new(),
        usage: None,
        run: Run {
            trace_id: String::new(),
            failure: None,
            id: RunId(id),
            lane_id: LaneId(17),
            session_id: SessionId(1),
            machine_id: MachineId(2),
            lease_epoch: 1,
            agent_id: Some(AgentId(2)),
            backend: Some(BackendKind::Claude),
            model: None,
            status,
            outcome,
            rationale: None,
            error: (status == RunStatus::Failed)
                .then(|| "the account reached its usage limit".to_owned()),
            started_at: Timestamp::from_millis(started),
            ended_at: Some(Timestamp::from_millis(ended)),
        },
        machine: "linux-box".to_owned(),
        kept_work: None,
    };
    let mut asked = decision(3, 200_000);
    asked.task_id = Some(TaskId(7));
    asked.status = DecisionStatus::Answered;
    asked.answer = Some(json!({ "option": 0, "note": "draft", "answered_at": 300_000 }));
    let detail = TaskDetail {
        summary,
        branch: "threadlane/T-0007".to_owned(),
        repositories: vec!["payments-service".to_owned()],
        reviews: Vec::new(),
        runs: vec![
            run(1, 60_000, 120_000, RunStatus::Failed, None),
            run(
                2,
                120_000,
                180_000 + 60_000 * 28,
                RunStatus::Committed,
                Some(RunOutcome::Deferred),
            ),
            run(
                3,
                400_000,
                460_000,
                RunStatus::Committed,
                Some(RunOutcome::Sent),
            ),
        ],
        decisions: vec![asked],
        proposed_by: None,
        stopped: false,
        related: Vec::new(),
        messages: vec![ConversationEntry::You {
            event_id: EventId(9),
            text: "Use the ledger.".to_owned(),
            images: Vec::new(),
            at: Timestamp::from_millis(350_000),
        }],
        retry_after: None,
    };
    let when = When {
        now: Timestamp::from_millis(3_600_000),
        offset_minutes: 0,
    };

    assert_eq!(
        chips(&detail, &when),
        [
            "Engineer",
            "claude",
            "linux-box",
            "payments-service",
            "threadlane/T-0007",
            "Requested by you",
            "Done"
        ]
    );
    let mut accepted = detail.clone();
    accepted.summary.task.origin = TaskOrigin::Accepted;
    accepted.proposed_by = Some("Coordinator".to_owned());
    assert!(
        chips(&accepted, &when).contains(&"Proposed by Coordinator, accepted by you".to_owned())
    );
    let moments: Vec<_> = timeline(&detail, &when)
        .into_iter()
        .map(|moment| format!("{} {}", moment.time, moment.text))
        .collect();
    assert_eq!(
        moments,
        [
            "00:31 Done:\n\nRefunds are idempotent.",
            "00:06 Engineer on linux-box with claude: worked for 1 min, reported back",
            "00:05 You wrote:\n\nUse the ledger.",
            "00:05 You answered D-0003: approve with the note \"draft\"",
            "00:03 Asked D-0003: Question 3?",
            "00:02 Engineer on linux-box with claude: worked for 29 min, stopped to ask you",
            // A usage limit pauses the task; only the run stopped (#847).
            "00:01 Engineer on linux-box with claude: worked for 1 min, paused at the model account's usage limit; its work is kept",
            "00:00 Created: Task 7. Requested by you.",
        ]
    );
}

#[test]
fn a_task_whose_host_keeps_going_away_shows_host_loss_and_what_was_kept() {
    use threadlane_core::model::{FailureCategory, KeptCommit, KeptWork, RunFailureClass};

    let summary = task(9, TaskStatus::Queued, None);
    let lost = |id, kept_work| RunSummary {
        steps: Vec::new(),
        usage: None,
        run: Run {
            trace_id: String::new(),
            failure: Some(RunFailureClass {
                category: FailureCategory::HostLost,
                retry_safe: true,
            }),
            id: RunId(id),
            lane_id: LaneId(19),
            session_id: SessionId(1),
            machine_id: MachineId(2),
            lease_epoch: id,
            agent_id: Some(AgentId(2)),
            backend: Some(BackendKind::Claude),
            model: None,
            status: RunStatus::Abandoned,
            outcome: None,
            rationale: None,
            error: Some("lease ended: its host went offline or stopped reporting in".to_owned()),
            started_at: Timestamp::from_millis(id * 60_000),
            ended_at: Some(Timestamp::from_millis(id * 60_000 + 30_000)),
        },
        machine: "laptop".to_owned(),
        kept_work,
    };
    let kept = KeptWork {
        commits: vec![KeptCommit {
            repository: "app".to_owned(),
            commit: "0123456789abcdef".to_owned(),
            files: 3,
        }],
        untracked: 1,
        by_run: Some(RunId(2)),
        reported_at: None,
    };
    let mut detail = TaskDetail {
        summary,
        branch: "threadlane/T-0009".to_owned(),
        repositories: vec!["app".to_owned()],
        reviews: Vec::new(),
        runs: vec![lost(1, Some(kept)), lost(2, None)],
        decisions: Vec::new(),
        proposed_by: None,
        stopped: false,
        related: Vec::new(),
        messages: Vec::new(),
        retry_after: Some(Timestamp::from_millis(3_900_000)),
    };
    let when = When {
        now: Timestamp::from_millis(3_600_000),
        offset_minutes: 0,
    };

    assert_eq!(
        chips(&detail, &when).last().unwrap(),
        "Host lost 2 times in a row · retrying at 01:05"
    );
    let header = task_header(&detail, &when);
    assert_eq!(header.status, "Host lost", "its own state, not a failure");
    assert!(
        header
            .meta
            .ends_with(" · host lost 2 times in a row · retrying at 01:05"),
        "{}",
        header.meta
    );
    let moments: Vec<_> = timeline(&detail, &when)
        .into_iter()
        .map(|moment| moment.text)
        .collect();
    assert_eq!(
        moments[..2],
        [
            "Engineer on laptop with claude: worked for less than a minute, lost its host before it finished; \
             any uncommitted work stays on laptop until the next run there commits it",
            "Engineer on laptop with claude: worked for less than a minute, lost its host before it finished; \
             kept 3 files in app@0123456 on the task branch; 1 untracked file left uncommitted \
             in the worktree",
        ]
    );

    // The task screen's waiting banner leads with it.
    let (banner, label) = AppState::default()
        .task_waiting_banner("work", &detail, &when)
        .expect("a queued task waits");
    assert_eq!(label, "Host lost");
    assert!(
        banner.starts_with("Host lost 2 times in a row · retrying at 01:05. "),
        "{banner}"
    );

    // Once the wait is over it just says it is retrying; a run that starts
    // or a stop replaces the state.
    detail.retry_after = None;
    assert_eq!(
        chips(&detail, &when).last().unwrap(),
        "Host lost 2 times in a row · retrying"
    );
    detail.stopped = true;
    assert_eq!(task_header(&detail, &when).status, "Stopped");
    detail.stopped = false;
    detail.summary.task.status = TaskStatus::Running;
    assert_ne!(task_header(&detail, &when).status, "Host lost");
}

#[test]
fn a_task_s_timeline_orders_equal_timestamp_events_newest_first_with_created_last() {
    use threadlane_core::client::TaskReviewActivity;
    use threadlane_core::model::TaskReviewVerdict;
    use threadlane_core::workspace::ReviewRevision;

    let mut summary = task(8, TaskStatus::Cancelled, None);
    summary.task.created_at = Timestamp::from_millis(0);

    let mut expired = decision(1, 60_000);
    expired.task_id = Some(TaskId(8));
    expired.status = DecisionStatus::Expired;
    expired.expires_at = None;

    let review = TaskReviewActivity {
        submission: RunId(1),
        reviewer: AgentId(3),
        reviewer_name: "Reviewer".to_owned(),
        revisions: vec![ReviewRevision {
            repository: RepositoryId(1),
            commit: "abcdef1234567890".to_owned(),
        }],
        submitted_at: Timestamp::from_millis(120_000),
        verdict: Some(TaskReviewVerdict::Approved),
        feedback: Some("Looks good.".to_owned()),
        decided_at: Some(Timestamp::from_millis(120_000)),
    };

    let detail = TaskDetail {
        summary,
        branch: "threadlane/T-0008".to_owned(),
        repositories: Vec::new(),
        reviews: vec![review],
        runs: Vec::new(),
        decisions: vec![expired],
        proposed_by: None,
        stopped: false,
        related: Vec::new(),
        messages: Vec::new(),
        retry_after: None,
    };
    let when = When {
        now: Timestamp::from_millis(3_600_000),
        offset_minutes: 0,
    };

    let ids: Vec<_> = timeline(&detail, &when)
        .into_iter()
        .map(|moment| moment.id)
        .collect();
    assert_eq!(
        ids,
        [
            "review-result-1",
            "review-request-1",
            "ended-D-0001",
            "asked-D-0001",
            "result",
            "created",
        ]
    );
}

#[test]
fn a_lead_in_its_own_slot_does_not_fill_the_machine() {
    let row = |load, leads| {
        machine_row(
            &Machine {
                max_parallel: 2,
                load,
                leads,
                ..machine(1, MachineStatus::Online)
            },
            &when(),
        )
        .load
    };
    assert_eq!(row(2, 0), "2 of 2 running");
    assert_eq!(row(3, 1), "2 of 2 running · 1 lead replying");
    assert_eq!(row(2, 2), "0 of 2 running · 2 leads replying");
    // The lease can show before the runner's next report counts the lead.
    assert_eq!(row(0, 1), "0 of 2 running · 1 lead replying");
}

fn machine(id: i64, status: MachineStatus) -> Machine {
    Machine {
        id: MachineId(id),
        name: format!("machine-{id}"),
        endpoint_id: String::new(),
        is_hub: id == 1,
        app_paired: false,
        trust: MachineTrust::Trusted,
        status,
        last_seen: None,
        capabilities: json!({}),
        backends: json!({}),
        gh_login: false,
        max_parallel: 1,
        load: 0,
        usage: Vec::new(),
        leads: 0,
        enrolled: false,
        pause: None,
    }
}

#[test]
fn paired_hubs_show_before_the_first_refresh_as_not_yet_known() {
    let state = AppState::paired(["work", "home"]);

    let names: Vec<&str> = state.spaces().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["work", "home"], "no \"No hub is paired\"");
    assert!(state.spaces().iter().all(|s| s.reach == Reach::Unknown));
    assert_eq!(state.spaces()[0].gap(Part::Projects), Some(Gap::Loading));
    assert_eq!(
        state.gaps(Part::Running),
        [("work", Gap::Loading), ("home", Gap::Loading)],
        "not \"Nothing is running\""
    );
    assert_eq!(state.machine_count(), None, "not 0 / 0");
    assert_eq!(
        state.status_line(),
        "0 spaces reachable · 0 running · 0 need you"
    );
    assert!(state.retry_soon());
    assert!(AppState::paired([]).spaces().is_empty());
}

#[tokio::test]
async fn a_hub_that_refuses_a_part_shows_its_error_there_and_the_rest_loads() {
    let work = FakeHub::new("Work", vec![decision(1, 1_000)]);
    work.machines
        .lock()
        .expect("lock")
        .push(machine(1, MachineStatus::Online));
    work.tasks
        .lock()
        .expect("lock")
        .push(task(1, TaskStatus::Running, None));
    work.old.store(true, Ordering::SeqCst);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);

    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    let space = &state.spaces()[0];
    assert_eq!(space.reach, Reach::Reachable);
    let refused = "hub work refused the request: invalid request: unknown variant `overview`";
    for part in [Part::Running, Part::Machines, Part::Recent] {
        assert_eq!(
            space.gap(part),
            Some(Gap::Failed(refused.to_owned())),
            "{part:?}"
        );
    }
    assert_eq!(state.machine_count(), None, "no count rather than 0 / 0");
    assert_eq!(space.gap(Part::Projects), None, "what did load shows");
    assert_eq!(space.projects.len(), 2);
    assert_eq!(queue(&state), [pair("work", "D-0001")]);
    assert_eq!(
        state.project_gap("work", "api", Part::Tasks),
        Some(Gap::Failed(refused.to_owned()))
    );
    assert_eq!(state.project_gap("work", "api", Part::Bindings), None);
    assert!(state.retry_soon(), "asked again at the next tick");

    // The hub learns the request; the next refresh fills the gaps.
    work.old.store(false, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    let space = &state.spaces()[0];
    assert_eq!(space.gap(Part::Machines), None);
    assert_eq!(state.machine_count(), Some((1, 1)));
    assert_eq!(state.running().len(), 1);
    assert_eq!(state.project_gap("work", "api", Part::Tasks), None);
    assert!(!state.retry_soon());
    assert_eq!(
        state.status_line(),
        "1 space reachable · 1 running · 1 needs you · 1 of 1 machine online"
    );

    // Refused again: the old count is not shown as if it were current.
    work.old.store(true, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    assert_eq!(state.machine_count(), None);
    assert!(state.spaces()[0].machines.is_empty());
    assert!(state.running().is_empty());
}

#[tokio::test]
async fn a_task_that_cannot_be_loaded_says_why_instead_of_loading_forever() {
    let work = FakeHub::new("Work", Vec::new());
    work.tasks
        .lock()
        .expect("lock")
        .push(task(4, TaskStatus::Done, None));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    assert_eq!(state.task_gap("work", TaskId(4)), Some(Gap::Loading));

    state.apply_task(load_task(&core, "work", TaskId(4)).await);
    assert_eq!(state.task_gap("work", TaskId(4)), None);
    assert!(state.task("work", TaskId(4)).is_some());

    state.apply_task(load_task(&core, "work", TaskId(9)).await);
    assert_eq!(
        state.task_gap("work", TaskId(9)),
        Some(Gap::Failed(
            "hub work refused the request: not found: task T-0009".to_owned()
        ))
    );
}

#[test]
fn a_home_result_uses_the_rendered_three_line_limit_and_remembers_its_toggle() {
    let mut state = AppState::default();
    let limit = ProseLimit::Result;
    assert_eq!(limit.disclosure(false, false), (Some(3), None));
    assert_eq!(limit.disclosure(false, true), (Some(3), Some("Show more")));
    state.toggle_result("work", 1);
    assert_eq!(
        limit.disclosure(state.result_expanded("work", 1), true),
        (None, Some("Show less"))
    );
    assert!(!state.result_expanded("home", 1));
    assert!(!state.result_expanded("work", 2));
    state.toggle_result("work", 1);
    assert!(!state.result_expanded("work", 1));
}

#[tokio::test]
async fn a_card_waiting_on_you_offers_the_decision_s_options() {
    let mut asked = decision(1, 1_000);
    asked.task_id = Some(TaskId(7));
    let work = FakeHub::new("Work", vec![asked]);
    work.tasks
        .lock()
        .expect("lock")
        .push(task(7, TaskStatus::WaitingOnYou, None));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    let card = state
        .board("work", "api", &when())
        .into_iter()
        .flat_map(|column| column.cards)
        .find(|card| card.id == TaskId(7))
        .expect("card");
    assert_eq!(card.decision, Some(DecisionId(1)));
    assert_eq!(card.options, ["approve", "decline"]);

    let answer = core
        .answer(Some("work"), "D-0001", &card.options[0], None)
        .await
        .expect("answer");
    state.answered(&answer);
    let card = state
        .board("work", "api", &when())
        .into_iter()
        .flat_map(|column| column.cards)
        .find(|card| card.id == TaskId(7))
        .expect("card");
    assert_eq!((card.decision, card.options.len()), (None, 0));
}

#[tokio::test]
async fn the_modes_grid_has_a_row_per_project_and_a_cell_per_agent() {
    let work = FakeHub::new("Work", Vec::new());
    *work.bindings.lock().expect("lock") = vec![BindingSummary {
        agent: "Engineer".to_owned(),
        role: "engineer".to_owned(),
        mode: Some(Mode::Assisted),
        is_lead: false,
        max_parallel: 1,
        overrides: Default::default(),
    }];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    // The fake lists no agents; the grid's columns come from the space.
    state.spaces[0].agents = ["Engineer", "Reviewer"]
        .iter()
        .map(|name| Agent {
            id: AgentId(1),
            name: (*name).to_owned(),
            role: String::new(),
            instructions: String::new(),
            backends: Vec::new(),
            models: json!({}),
            tools: json!({}),
            skills: Vec::new(),
            playbooks: Vec::new(),
            requirements: json!({}),
        })
        .collect();
    let grid = state.modes("work");
    assert_eq!(grid.agents, ["Engineer", "Reviewer"]);
    assert!(
        grid.rows.iter().all(|row| row.modes == Err(Gap::Loading)),
        "until the bindings answer"
    );

    let projects = vec![
        ("work".to_owned(), "api".to_owned()),
        ("work".to_owned(), "General".to_owned()),
    ];
    state.apply_modes(load_modes(&core, projects).await);
    let binding = core
        .set_mode(Some("work"), Some("api"), "Reviewer", Some(Mode::OnRequest))
        .await
        .expect("set mode");
    state.mode_set("work", "api", binding);

    let rows: Vec<_> = state
        .modes("work")
        .rows
        .into_iter()
        .map(|row| (row.project, row.modes))
        .collect();
    assert_eq!(
        rows,
        [
            (
                "api".to_owned(),
                Ok(vec![Some(Mode::Assisted), Some(Mode::OnRequest)])
            ),
            // The fake shares one binding list across projects.
            ("General".to_owned(), Ok(vec![Some(Mode::Assisted), None])),
        ]
    );
    assert_eq!(state.modes("home"), ModesGrid::default());
}

#[tokio::test]
async fn the_conversation_header_says_since_when_the_lead_is_working() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(state.lead_line("work", "api", &when()), None, "idle");

    *work.lead.lock().expect("lock") = Some(Timestamp::from_millis(9 * 60_000));
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(
        state.lead_line("work", "api", &when()).as_deref(),
        Some("Lead is working · started 00:09")
    );

    work.old.store(true, Ordering::SeqCst);
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(
        state.lead_line("work", "api", &when()).as_deref(),
        Some(
            "Whether the lead is working: hub work refused the request: invalid request: \
             unknown variant `overview`"
        )
    );
}

#[tokio::test]
async fn a_new_project_shows_in_its_space_at_once() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    let created = core
        .create_project(Some("work"), "Payments", "")
        .await
        .expect("create");
    state.project_created("work", created.clone());
    assert_eq!(
        state.activity(),
        Some(&Activity::Done("Created Payments in work.".to_owned()))
    );
    state.project_created("work", created);
    state.project_created(
        "home",
        ProjectSummary {
            id: ProjectId(9),
            name: "Elsewhere".to_owned(),
            is_general: false,
            paused: false,
            mode_ceiling: None,
            archived: false,
            reference_links: Vec::new(),
        },
    );

    let names: Vec<_> = state.spaces()[0]
        .projects
        .iter()
        .map(|project| project.name.as_str())
        .collect();
    assert_eq!(names, ["api", "General", "Payments"], "once");
    assert!(state.targets().contains(&("work", "Payments")));
    state.apply(refresh(&core).await);
    assert_eq!(state.spaces()[0].projects.len(), 3, "the hub agrees");
}

#[tokio::test]
async fn the_memory_tab_groups_the_files_the_lead_sees_and_you_change_them_as_yourself() {
    let work = FakeHub::new("Work", Vec::new());
    *work.memory.lock().expect("lock") = vec![
        memory_file(
            "project/tasks/T-0001.md",
            "# T-0001\nHalf done.",
            1,
            Some(4),
        ),
        memory_file("project/notes/INDEX.md", "- [Build](build.md)", 1, Some(3)),
        memory_file("project/notes/build.md", "# Build\nRun make.", 1, Some(3)),
        memory_file("space/notes/style.md", "# Style\nShort.", 1, Some(2)),
        memory_file("space/instructions.md", "Be kind.", 1, None),
        memory_file("project/repos/app.md", "no title", 1, Some(3)),
    ];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    assert_eq!(state.memory_gap("work", "api"), Some(Gap::Loading));
    assert_eq!(state.lead_knows("work", "api"), None);

    state.apply_memory(load_memory(&core, "work", "api", None).await);
    let groups: Vec<(&str, Vec<(String, String)>)> = state
        .memory_groups("work", "api")
        .into_iter()
        .map(|group| {
            let files = group
                .files
                .into_iter()
                .map(|row| (row.path, row.title))
                .collect();
            (group.title, files)
        })
        .collect();
    let row = |path: &str, title: &str| (path.to_owned(), title.to_owned());
    assert_eq!(
        groups,
        [
            (
                "Space instructions",
                vec![row("space/instructions.md", "Be kind.")]
            ),
            ("Space notes", vec![row("space/notes/style.md", "Style")]),
            (
                "Project instructions",
                vec![row("project/instructions.md", "Not written yet")]
            ),
            (
                "Project notes",
                vec![
                    row("project/notes/INDEX.md", "INDEX.md"),
                    row("project/notes/build.md", "Build")
                ]
            ),
            (
                "Repository notes",
                vec![row("project/repos/app.md", "no title")]
            ),
            (
                "Task progress files",
                vec![row("project/tasks/T-0001.md", "T-0001")]
            ),
        ]
    );
    let knows = state.lead_knows("work", "api").expect("listed");
    assert_eq!(
        knows.lines(),
        [
            "No instructions for this project".to_owned(),
            "2 notes · 1 task progress file".to_owned()
        ]
    );
    assert_eq!(
        LeadKnows {
            instructions: true,
            notes: 2,
            progress: 0,
        }
        .lines(),
        [
            "Instructions for this project".to_owned(),
            "2 notes".to_owned()
        ]
    );

    // An index is shown, never edited.
    state.select_memory("work", "api", "project/notes/INDEX.md");
    assert_eq!(state.edit_memory("work", "api", true), None);
    assert!(!state.memory_editing("work", "api"));
    assert!(!editable("project/notes/INDEX.md"));

    // Instructions are yours to write, even before they exist; a write over
    // budget shows the refusal.
    let path = "project/instructions.md";
    state.select_memory("work", "api", path);
    assert!(state.memory_can_edit("work", "api"));
    assert_eq!(state.edit_memory("work", "api", true).as_deref(), Some(""));
    let saved = state
        .apply_change(change_memory(&core, "work", "api", path, Some("Ship it.".to_owned())).await);
    assert_eq!(
        saved.as_deref(),
        Ok("Saved project/instructions.md as version 1.")
    );
    assert!(state.memory_groups("work", "api")[2].files[0].selected);
    assert_eq!(
        state.edit_memory("work", "api", true).as_deref(),
        Some("Ship it.")
    );
    assert!(state.memory_editing("work", "api"));
    let refused =
        state.apply_change(change_memory(&core, "work", "api", path, Some("x".repeat(30))).await);
    assert!(refused.is_err());
    assert!(state.memory_editing("work", "api"), "still open to fix");
    assert!(
        state
            .memory_refused("work", "api")
            .is_some_and(|why| why.contains("over its budget")),
        "{:?}",
        state.memory_refused("work", "api")
    );
    state
        .apply_change(
            change_memory(&core, "work", "api", path, Some("Ship today.".to_owned())).await,
        )
        .expect("saved");
    assert!(!state.memory_editing("work", "api"));
    assert_eq!(state.memory_refused("work", "api"), None);
    assert_eq!(
        state
            .memory_file("work", "api")
            .map(|file| file.content.as_str()),
        Some("Ship today.")
    );
    assert_eq!(
        state.lead_knows("work", "api").expect("listed").lines()[0],
        "Instructions for this project"
    );

    // Versions, newest first, by you or by a run.
    state.select_memory("work", "api", "project/notes/build.md");
    state.apply_memory(
        load_memory(
            &core,
            "work",
            "api",
            Some("project/notes/build.md".to_owned()),
        )
        .await,
    );
    state
        .apply_change(change_memory(&core, "work", "api", "project/notes/build.md", None).await)
        .expect("deleted");
    assert_eq!(
        state.memory_versions("work", "api", &when()),
        ["v2 · 00:02 · deleted by you", "v1 · 00:01 · by run 3"]
    );
    assert_eq!(state.memory_file("work", "api"), None);

    work.down.store(true, Ordering::SeqCst);
    state.apply_memory(load_memory(&core, "work", "api", None).await);
    assert!(matches!(
        state.memory_gap("work", "api"),
        Some(Gap::Failed(_))
    ));
    assert!(state.retry_soon());
}

#[test]
fn a_decision_card_shows_why_it_is_asked_and_the_calls_arguments() {
    let mut pull = decision(1, 0);
    pull.context = "\nThe branch is pushed.\nMore detail.".to_owned();
    pull.arguments = json!({
        "body": "Adds   the\npage.",
        "title": "Add the page",
        "repository": "app",
        "draft": true,
    });
    assert_eq!(context_line(&pull), Some("The branch is pushed."));
    assert_eq!(
        arguments(&pull),
        [
            "Repository: app",
            "Title: Add the page",
            "Body: Adds the page.",
            "Draft: true"
        ]
    );

    let mut memory = decision(2, 0);
    memory.tool = "memory_create".to_owned();
    memory.arguments = json!({
        "path": "project/instructions.md",
        "content": "word ".repeat(100),
    });
    let shown = arguments(&memory);
    assert_eq!(shown[0], "Path: project/instructions.md");
    assert!(shown[1].starts_with("Content: word word"));
    assert!(
        shown[1].ends_with('…') && shown[1].chars().count() < 180,
        "{}",
        shown[1]
    );
    assert_eq!(context_line(&decision(3, 0)), None);
    memory.arguments = json!("not an object");
    assert!(arguments(&memory).is_empty());
}

#[tokio::test]
async fn a_space_added_or_unpaired_shows_at_once_and_the_last_action_stays() {
    let work = FakeHub::new("Work", vec![decision(1, 0)]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.report(Activity::Working("Pairing home…".to_owned()));

    state.space_added("home");
    state.space_added("home");
    let names: Vec<&str> = state.spaces().iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["work", "home"]);
    assert_eq!(state.space("home").map(|s| &s.reach), Some(&Reach::Unknown));
    state.report(Activity::Done("Paired home.".to_owned()));
    assert_eq!(state.activity().map(Activity::text), Some("Paired home."));

    state.ask_unpair("work");
    assert_eq!(state.unpairing(), Some("work"));
    state.cancel_unpair();
    assert_eq!(state.unpairing(), None);
    state.ask_unpair("work");
    state.set_filter(Some("work"));
    state.space_removed("work");
    assert_eq!(state.unpairing(), None);
    assert!(state.space("work").is_none());
    assert!(state.queue().is_empty());
    assert_eq!(state.filter(), None);
    assert_eq!(
        state.receive(item(
            "work",
            1,
            OutboxKind::SystemNotice,
            json!({ "text": "hi" })
        )),
        None,
        "an unpaired space's feed is not shown"
    );
    assert!(state.recent().is_empty());
    assert!(
        state
            .receive(item(
                "home",
                1,
                OutboxKind::SystemNotice,
                json!({ "text": "hi" })
            ))
            .is_some()
    );
    assert_eq!(state.activity().map(Activity::text), Some("Paired home."));
}

#[tokio::test]
async fn your_message_to_a_task_shows_in_its_timeline_once() {
    let work = FakeHub::new("Work", Vec::new());
    work.tasks
        .lock()
        .expect("lock")
        .push(task(1, TaskStatus::WaitingOnYou, None));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    let at = Timestamp::from_millis(5 * 60_000);
    state.sent_to_task("work", TaskId(1), "Add tests first.", EventId(4), at);
    state.sent_to_task("work", TaskId(1), "Add tests first.", EventId(4), at);
    state.sent_to_task("work", TaskId(2), "Elsewhere.", EventId(5), at);
    let detail = state.task("work", TaskId(1)).expect("loaded");
    assert_eq!(
        detail.messages,
        [ConversationEntry::You {
            images: Vec::new(),
            event_id: EventId(4),
            text: "Add tests first.".to_owned(),
            at
        }]
    );
    let moments: Vec<String> = timeline(detail, &when())
        .into_iter()
        .map(|moment| moment.text)
        .collect();
    assert_eq!(
        moments.first().map(String::as_str),
        Some("You wrote:\n\nAdd tests first."),
        "{moments:?}"
    );
    assert!(
        moments
            .last()
            .is_some_and(|text| text.starts_with("Created:")),
        "{moments:?}"
    );
}

fn daily(hour: u8) -> Recurrence {
    Recurrence {
        rule: Rule::Daily { hour, minute: 0 },
        zone: "Europe/Berlin".to_owned(),
    }
}

#[tokio::test]
async fn routines_list_and_pause_resume_and_cancel_only_once_confirmed() {
    let work = FakeHub::new("Work", Vec::new());
    let mut follow_up = timer(1, ProjectId(1), None, TimerCreator::Agent);
    follow_up.fire_count = 2;
    follow_up.last_fired_at = Some(Timestamp::from_millis(8 * 3_600_000));
    work.timers.lock().expect("lock").push(follow_up);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    let api = || vec![("work".to_owned(), "api".to_owned())];
    assert_eq!(state.routines_gap("work", "api"), Some(Gap::Loading));

    let created = core
        .add_routine(Some("work"), Some("api"), "Triage new issues", daily(9))
        .await
        .expect("created");
    state.apply_routines(load_routines(&core, api()).await);

    assert_eq!(state.routines_gap("work", "api"), None);
    let rows = state.routine_rows("work", "api", &when());
    assert_eq!(rows.len(), 2);
    assert_eq!(
        (rows[0].cadence.as_str(), rows[0].zone.as_deref()),
        ("follow-up", None)
    );
    assert_eq!(rows[0].by, "Set by an agent");
    assert_eq!(rows[0].fired, "Fired 2 times · last 08:00");
    assert_eq!(rows[1].instruction, "Triage new issues");
    assert_eq!(
        (rows[1].cadence.as_str(), rows[1].zone.as_deref()),
        ("daily at 09:00", Some("Europe/Berlin"))
    );
    assert_eq!(rows[1].next, "Next 09:00", "local time");
    assert_eq!(rows[1].by, "Set by you · work you requested");
    assert_eq!(rows[1].fired, "Not fired yet");
    assert_eq!(rows[1].status, "Active");

    let number = created.id.to_string();
    let paused = core
        .pause_timer(Some("work"), &number)
        .await
        .expect("paused");
    state.timer_changed("work", "api", paused);
    let row = &state.routine_rows("work", "api", &when())[1];
    assert!(row.paused);
    assert_eq!((row.status, row.next.as_str()), ("Paused", "Paused"));
    let resumed = core
        .resume_timer(Some("work"), &number)
        .await
        .expect("resumed");
    state.timer_changed("work", "api", resumed);
    assert!(!state.routine_rows("work", "api", &when())[1].paused);

    state.ask_cancel_timer("work", created.id);
    let confirming: Vec<bool> = state
        .routine_rows("work", "api", &when())
        .iter()
        .map(|row| row.confirming)
        .collect();
    assert_eq!(confirming, [false, true], "only the one asked about");
    state.keep_timer();
    assert!(
        state
            .routine_rows("work", "api", &when())
            .iter()
            .all(|row| !row.confirming)
    );
    state.ask_cancel_timer("work", created.id);
    let cancelled = core
        .cancel_timer(Some("work"), &number)
        .await
        .expect("cancelled");
    state.timer_changed("work", "api", cancelled);
    let rows = state.routine_rows("work", "api", &when());
    assert_eq!(rows.len(), 1, "a cancelled routine leaves the list");
    assert!(!rows[0].confirming);
    state.apply_routines(load_routines(&core, api()).await);
    assert_eq!(
        state.routine_rows("work", "api", &when()).len(),
        1,
        "the hub agrees"
    );
}

#[test]
fn routine_cadences_display_whole_hours_and_keep_other_intervals_in_minutes() {
    let mut state = AppState::default();
    for (id, minutes) in [(1, 45), (2, 60), (3, 120)] {
        state.timer_changed(
            "work",
            "api",
            timer(
                id,
                ProjectId(1),
                Some(Recurrence {
                    rule: Rule::Interval { minutes },
                    zone: "Europe/Berlin".to_owned(),
                }),
                TimerCreator::User,
            ),
        );
    }
    let rows = state.routine_rows("work", "api", &when());
    let cadences: Vec<_> = rows.iter().map(|row| row.cadence.as_str()).collect();
    assert_eq!(
        cadences,
        ["every 45 minutes", "every 1 hour", "every 2 hours"]
    );
}

#[tokio::test]
async fn the_routines_screen_groups_by_space_and_project_and_shows_a_refusal() {
    let work = FakeHub::new("Work", Vec::new());
    work.timers.lock().expect("lock").extend([timer(
        1,
        ProjectId(2),
        Some(daily(8)),
        TimerCreator::User,
    )]);
    let home = FakeHub::new("Home", Vec::new());
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let all = |state: &AppState| -> Vec<(String, String)> {
        state
            .targets()
            .into_iter()
            .map(|(space, project)| (space.to_owned(), project.to_owned()))
            .collect()
    };
    state.apply_routines(load_routines(&core, all(&state)).await);

    let groups = state.routine_groups(&when());
    let shown: Vec<(&str, &str, usize)> = groups
        .iter()
        .map(|group| {
            let rows = group.rows.as_ref().map_or(0, Vec::len);
            (group.space.as_str(), group.project.as_str(), rows)
        })
        .collect();
    assert_eq!(
        shown,
        [("work", "General", 1)],
        "projects with none are left out"
    );

    home.old.store(true, Ordering::SeqCst);
    home.down.store(true, Ordering::SeqCst);
    state.apply_routines(load_routines(&core, all(&state)).await);
    let groups = state.routine_groups(&when());
    assert_eq!(
        groups.len(),
        3,
        "home's projects say why they are not listed"
    );
    assert!(matches!(groups[1].rows, Err(Gap::Failed(_))), "{groups:?}");
    assert!(state.retry_soon());
}

#[test]
fn the_new_routine_form_makes_each_cadence_and_says_what_is_wrong() {
    let text = |every, at, day| RoutineText {
        every,
        at,
        day,
        zone: "Europe/Berlin",
    };
    let mut form = RoutineForm {
        hours: true,
        ..RoutineForm::default()
    };
    assert!(!form.is_open_for("work", "api"));
    form.open_for = Some(("work".to_owned(), "api".to_owned()));
    assert!(form.is_open_for("work", "api"));
    assert!(!form.is_open_for("work", "web"));
    assert!(!form.is_open_for("personal", "api"));
    assert_eq!(
        form.recurrence(text("2", "", "")).map(|r| r.rule),
        Ok(Rule::Interval { minutes: 120 })
    );
    form.hours = false;
    assert_eq!(
        form.recurrence(text("90", "", "")).map(|r| r.rule),
        Ok(Rule::Interval { minutes: 90 })
    );
    form.cadence = Cadence::Daily;
    assert_eq!(
        form.recurrence(text("", "08:30", "")),
        Ok(Recurrence {
            rule: Rule::Daily {
                hour: 8,
                minute: 30
            },
            zone: "Europe/Berlin".to_owned()
        })
    );
    assert!(form.recurrence(text("", "25:00", "")).is_err());
    assert!(form.recurrence(text("", "soon", "")).is_err());
    form.cadence = Cadence::Weekdays;
    form.toggle_day(Weekday::Fri);
    form.toggle_day(Weekday::Wed);
    assert_eq!(
        form.recurrence(text("", "07:00", "")).map(|r| r.rule),
        Ok(Rule::Weekdays {
            days: vec![Weekday::Mon, Weekday::Wed, Weekday::Fri],
            hour: 7,
            minute: 0
        }),
        "days in week order"
    );
    for day in [Weekday::Mon, Weekday::Wed, Weekday::Fri] {
        form.toggle_day(day);
    }
    assert!(form.recurrence(text("", "07:00", "")).is_err(), "no day");
    form.cadence = Cadence::Monthly;
    assert_eq!(
        form.recurrence(text("", "06:15", "31")).map(|r| r.rule),
        Ok(Rule::Monthly {
            day: 31,
            hour: 6,
            minute: 15
        })
    );
    assert!(form.recurrence(text("", "06:15", "32")).is_err());
    let no_zone = RoutineText {
        zone: " ",
        ..text("", "06:15", "1")
    };
    assert!(form.recurrence(no_zone).is_err(), "a zone is needed");
}

#[test]
fn the_routine_preview_shows_three_runs_in_the_routines_zone_or_why_not() {
    let at = |text| parse_iso_utc(text).expect("a time");
    let text = |at, zone| RoutineText {
        every: "90",
        at,
        day: "31",
        zone,
    };
    let mut form = RoutineForm {
        cadence: Cadence::Daily,
        ..RoutineForm::default()
    };
    // Clocks go forward on 8 March: 02:30 does not exist, so it runs at the jump.
    assert_eq!(
        form.preview(
            text("02:30", "America/New_York"),
            at("2026-03-07T06:00:00Z")
        ),
        Ok(vec![
            "Sat Mar 07, 2026 02:30 EST".to_owned(),
            "Sun Mar 08, 2026 03:00 EDT".to_owned(),
            "Mon Mar 09, 2026 02:30 EDT".to_owned(),
        ])
    );
    // They go back on 1 November: 01:30 happens twice and runs at the first.
    assert_eq!(
        form.preview(
            text("01:30", "America/New_York"),
            at("2026-10-31T04:00:00Z")
        ),
        Ok(vec![
            "Sat Oct 31, 2026 01:30 EDT".to_owned(),
            "Sun Nov 01, 2026 01:30 EDT".to_owned(),
            "Mon Nov 02, 2026 01:30 EST".to_owned(),
        ])
    );
    for (time, zone, why) in [
        ("", "UTC", "is not a time like 08:30"),
        ("25:00", "UTC", "is not a time of day"),
        ("09:00", "", "needs a time zone"),
        ("09:00", "Mars/Olympus", "is not a time zone"),
    ] {
        let refused = form.preview(text(time, zone), when().now).unwrap_err();
        assert!(refused.contains(why), "{refused}");
    }
    // The hub refuses an unknown zone for an interval too.
    form.cadence = Cadence::Every;
    assert!(form.preview(text("", "Mars/Olympus"), when().now).is_err());
    assert_eq!(
        form.preview(text("", "UTC"), at("2026-01-01T00:00:00Z")),
        Ok(vec![
            "Thu Jan 01, 2026 01:30 UTC".to_owned(),
            "Thu Jan 01, 2026 03:00 UTC".to_owned(),
            "Thu Jan 01, 2026 04:30 UTC".to_owned(),
        ])
    );
}

#[test]
fn every_tab_is_selected_where_it_is_shown() {
    let labels = Tab::ALL.map(Tab::label);
    for tab in Tab::ALL {
        assert_eq!(Tab::at(tab.index()), Some(tab), "{tab:?}");
        assert_eq!(labels[tab.index()], tab.label(), "{tab:?}");
        assert_eq!(Tab::named(&tab.label().to_lowercase()), Some(tab));
        // The bar shows only icons, so the tooltip must name the tab.
        assert!(tab.tooltip().starts_with(tab.label()), "{tab:?}");
    }
    assert_eq!(
        labels,
        ["Chat", "Tasks", "Team", "Routines", "Memory", "Setup"]
    );
}

#[test]
fn the_legacy_agents_tab_name_opens_team() {
    assert_eq!(Tab::named("agents"), Some(Tab::Team));
    assert_eq!(Tab::named("board"), None);
}

#[test]
fn the_task_screen_shows_usage_and_whether_its_branch_is_published() {
    let run = |id, started: i64, ended: Option<i64>| RunSummary {
        steps: Vec::new(),
        usage: None,
        run: Run {
            trace_id: String::new(),
            failure: None,
            id: RunId(id),
            lane_id: LaneId(17),
            session_id: SessionId(1),
            machine_id: MachineId(2),
            lease_epoch: 1,
            agent_id: Some(AgentId(2)),
            backend: Some(BackendKind::Claude),
            model: None,
            status: if ended.is_some() {
                RunStatus::Committed
            } else {
                RunStatus::Active
            },
            outcome: None,
            rationale: None,
            error: None,
            started_at: Timestamp::from_millis(started),
            ended_at: ended.map(Timestamp::from_millis),
        },
        machine: "linux-box".to_owned(),
        kept_work: None,
    };
    let mut detail = TaskDetail {
        summary: task(7, TaskStatus::Running, None),
        branch: "threadlane/T-0007".to_owned(),
        repositories: Vec::new(),
        runs: vec![run(1, 0, Some(5 * 60_000)), run(2, 10 * 60_000, None)],
        reviews: Vec::new(),
        decisions: Vec::new(),
        related: Vec::new(),
        messages: Vec::new(),
        proposed_by: None,
        stopped: false,
        retry_after: None,
    };
    let usage_lines = usage(&detail, &when());
    assert_eq!(
        usage_lines[0], "2 runs · 7 min",
        "the running one counts until now"
    );
    assert!(usage_lines[1].contains("not reported"), "{usage_lines:?}");
    let unstarted = TaskDetail {
        summary: task(7, TaskStatus::Queued, None),
        runs: Vec::new(),
        ..detail.clone()
    };
    assert_eq!(usage(&unstarted, &when()), ["No runs"]);

    let published = |detail: &TaskDetail| {
        let changes = changes(detail);
        assert_eq!(changes.branch, "threadlane/T-0007");
        (changes.state, changes.pull_request)
    };
    assert_eq!(published(&detail), ("Not pushed".to_owned(), None));
    let mut push = decision(4, 1_000);
    push.tool = "publish_branch".to_owned();
    detail.decisions.push(push.clone());
    assert_eq!(published(&detail).0, "Waiting on you to push (D-0004)");
    push.status = DecisionStatus::Answered;
    push.answer = Some(json!({ "option": 1 }));
    detail.decisions = vec![push.clone()];
    assert_eq!(published(&detail).0, "Not pushed: you declined D-0004");
    push.answer = Some(json!({ "option": 0 }));
    push.outcome = Some(json!({ "performed": false, "error": "no gh login" }));
    detail.decisions = vec![push.clone()];
    assert_eq!(published(&detail).0, "Not pushed: no gh login");
    let mut pull = decision(5, 2_000);
    pull.status = DecisionStatus::Answered;
    pull.answer = Some(json!({ "option": 0 }));
    pull.outcome = Some(json!({
        "performed": true,
        "branch": "threadlane/T-0007",
        "pull_request": "https://github.com/me/api/pull/3",
    }));
    detail.decisions.push(pull);
    assert_eq!(
        published(&detail),
        (
            "Pushed · pull request opened".to_owned(),
            Some("https://github.com/me/api/pull/3".to_owned())
        )
    );
    // The hub also records what was published in the task's result.
    detail.decisions.clear();
    detail.summary.task.result = Some(json!({ "summary": "done", "branch": "threadlane/T-0007" }));
    assert_eq!(published(&detail), ("Pushed".to_owned(), None));
}

#[test]
fn copying_says_so_and_with_no_hub_the_app_explains_pairing() {
    let mut state = AppState::default();
    assert!(state.first_run(), "no hub paired");
    state.copied("D-0012");
    assert_eq!(state.activity().map(Activity::text), Some("Copied D-0012"));
    state.space_added("work");
    assert!(!state.first_run());
    state.space_removed("work");
    assert!(state.first_run(), "unpairing the last one shows it again");
}

fn binding(agent: &str, mode: Mode) -> BindingSummary {
    BindingSummary {
        agent: agent.to_owned(),
        role: "engineer".to_owned(),
        mode: Some(mode),
        is_lead: agent == "Lead",
        max_parallel: 1,
        overrides: Default::default(),
    }
}

#[tokio::test]
async fn a_new_agent_is_listed_with_unbound_cells_that_bind_it() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_modes(load_modes(&core, vec![("work".into(), "api".into())]).await);

    state.agent_form_mut().space = Some("work".to_owned());
    state.agent_form_mut().backends = 2;
    assert_eq!(
        state.agent_form().backends(),
        [BackendKind::Codex, BackendKind::Claude]
    );
    let backends = state.agent_form().backends();
    let agent = core
        .create_agent(Some("work"), "Reviewer", "reviewer", "Review.", &backends)
        .await
        .expect("created");
    state.agent_created("work", agent);
    assert_eq!(state.agent_form().space, None, "the form closes");
    assert_eq!(work.agents.lock().expect("lock")[0].backends, backends);

    let grid = state.modes("work");
    assert_eq!(grid.agents, ["Reviewer"]);
    assert_eq!(grid.rows[0].modes, Ok(vec![None]), "a — cell");
    let bound = core
        .set_mode(Some("work"), Some("api"), "Reviewer", Some(Mode::OnRequest))
        .await
        .expect("bound");
    state.mode_set("work", "api", bound);
    assert_eq!(
        state.modes("work").rows[0].modes,
        Ok(vec![Some(Mode::OnRequest)])
    );
}

#[tokio::test]
async fn a_template_fills_the_new_agent_form_to_edit_before_saving() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);

    state.open_agent_form("work");
    assert_eq!(state.agent_form().templates, None, "not listed yet");
    assert_eq!(state.agent_form_mut().pick_template("chief-of-staff"), None);
    state.templates_loaded("home", core.agent_templates(Some("work")).await);
    assert_eq!(state.agent_form().templates, None, "another space's form");
    state.templates_loaded("work", core.agent_templates(Some("work")).await);

    let draft = state
        .agent_form_mut()
        .pick_template("chief-of-staff")
        .expect("offered");
    assert_eq!(
        (
            draft.name.as_str(),
            draft.role.as_str(),
            draft.instructions.as_str()
        ),
        ("Chief of Staff", "chief-of-staff", "Offer a menu.")
    );
    assert_eq!(
        state.agent_form().backends(),
        [BackendKind::Codex, BackendKind::Claude]
    );
    assert_eq!(state.agent_form_mut().pick_template("nobody"), None);

    let agent = core
        .create_agent(
            Some("work"),
            "Tudi",
            &draft.role,
            &draft.instructions,
            &state.agent_form().backends(),
        )
        .await
        .expect("created");
    state.agent_created("work", agent);
    assert_eq!(state.agent_form().space, None, "the form closes");
    assert_eq!(work.agents.lock().expect("lock")[0].name, "Tudi");

    work.down.store(true, Ordering::SeqCst);
    state.open_agent_form("work");
    state.templates_loaded("work", core.agent_templates(Some("work")).await);
    assert!(
        matches!(state.agent_form().templates, Some(Err(_))),
        "a hub that cannot answer says why"
    );
}

#[tokio::test]
async fn copying_an_agent_offers_what_the_other_space_lacks_and_copies_it_whole() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    for (name, hub) in [("Reviewer", &work), ("Writer", &work), ("Writer", &home)] {
        hub.org(OrgRequest::CreateAgentWithModels {
            name: name.to_owned(),
            role: "role".to_owned(),
            instructions: format!("Be {name}."),
            backends: vec![BackendKind::Codex],
            models: [("codex".into(), "custom".into())].into(),
        })
        .await
        .expect("created");
    }
    let mut state = AppState::paired(["work", "home"]);
    state.apply(refresh(&core).await);

    let targets = state.copy_targets("work");
    assert_eq!(targets.len(), 1);
    assert_eq!(targets[0].0, "home");
    let offered: Vec<&str> = targets[0]
        .1
        .iter()
        .map(|agent| agent.name.as_str())
        .collect();
    assert_eq!(offered, ["Reviewer"], "Writer is there already");

    let copied = copy_agent(&core, &targets[0].1[0], "home")
        .await
        .expect("copied");
    assert_eq!(
        (
            copied.role.as_str(),
            copied.instructions.as_str(),
            copied.backends.as_slice()
        ),
        ("role", "Be Reviewer.", [BackendKind::Codex].as_slice())
    );
    assert_eq!(copied.models, json!({"codex": "custom"}));
    state.agent_created("home", copied);
    assert!(state.copy_targets("work")[0].1.is_empty());
    assert!(copy_agent(&core, &targets[0].1[0], "home").await.is_err());
}

#[tokio::test]
async fn a_remote_another_space_has_is_refused_naming_that_space() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    home.org(OrgRequest::AddRepository {
        project: Some("api".to_owned()),
        name: "widgets".to_owned(),
        remote_url: "https://github.com/Acme/Widgets.git".to_owned(),
        default_branch: None,
    })
    .await
    .expect("added");
    home.org(OrgRequest::AddRepository {
        project: None,
        name: "notes".to_owned(),
        remote_url: "/srv/git/notes".to_owned(),
        default_branch: None,
    })
    .await
    .expect("added");

    let refused = add_repository(&core, "work", "api", "w", "git@github.com:acme/widgets", "")
        .await
        .expect_err("refused");
    assert!(
        refused.contains("already registered in home")
            && refused.contains("repository widgets of project api"),
        "{refused}"
    );
    let refused = add_repository(&core, "work", "api", "n", "/srv/git/notes", "")
        .await
        .expect_err("same text");
    assert!(refused.contains("in home"), "{refused}");
    assert!(
        add_repository(&core, "work", "api", "", "x", "")
            .await
            .is_err()
    );

    // The same space is the hub's to check; another path is new.
    let mut state = AppState::paired(["work", "home"]);
    state.open_repository_form("work", "api", true);
    assert!(state.repository_form_open("work", "api"));
    let added = add_repository(&core, "work", "api", "site", "/srv/git/site", "trunk")
        .await
        .expect("added");
    assert_eq!(added.default_branch, "trunk");
    state.repository_added("work", "api", added);
    assert!(!state.repository_form_open("work", "api"));
    assert_eq!(state.task_repositories("work", "api"), ["site"]);

    home.down.store(true, Ordering::SeqCst);
    let unchecked = add_repository(&core, "work", "api", "web", "/srv/git/web", "")
        .await
        .expect_err("not checked");
    assert!(unchecked.contains("Could not check home"), "{unchecked}");
}

#[tokio::test]
async fn a_new_task_goes_to_an_agent_that_is_on_and_waits_for_open_tasks() {
    let work = FakeHub::new("Work", Vec::new());
    {
        let mut tasks = work.tasks.lock().expect("lock");
        tasks.push(task(1, TaskStatus::Running, None));
        tasks.push(task(2, TaskStatus::Done, None));
    }
    work.bindings.lock().expect("lock").extend([
        binding("Lead", Mode::OnRequest),
        binding("Engineer", Mode::Assisted),
        binding("Idle", Mode::Off),
    ]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    assert_eq!(state.task_agents("work", "api"), ["Lead", "Engineer"]);
    assert!(state.can_assign_project_team("work", "api"));
    let open: Vec<TaskId> = state
        .task_dependencies("work", "api")
        .into_iter()
        .map(|(id, _)| id)
        .collect();
    assert_eq!(open, [TaskId(1)], "a done task is not offered");
    assert!(state.task_spec("work", "api", "T", "G").is_err(), "closed");

    state.open_task_form("work", "api", true);
    assert_eq!(state.task_form("work", "api").expect("open").agent, None);
    assert!(state.task_form("work", "General").is_none());
    assert_eq!(
        state.task_spec("work", "api", "Fix it", "Make it pass"),
        Err("Choose the agent that does it.".to_owned())
    );
    state.task_form_mut().team = true;
    let team = state
        .task_spec("work", "api", "Team task", "Split the work")
        .expect("team target");
    assert!(team.team && team.agent.is_empty());
    let created = core
        .create_task(Some("work"), team)
        .await
        .expect("team task");
    assert_eq!(created.origin, TaskOrigin::TeamRequest);
    state.task_form_mut().team = false;
    state.task_form_mut().agent = Some("Engineer".to_owned());
    state.task_form_mut().toggle_dependency(TaskId(1));
    state.task_form_mut().draft_pr = true;
    assert_eq!(
        state.task_spec("work", "api", "Fix it", "  "),
        Err("Say what the task should do.".to_owned())
    );
    // Quick create sends only a prompt: its first line, cut short, is the title.
    let long = format!("{}\nand the rest", "word ".repeat(20));
    let quick = state
        .task_spec("work", "api", "  ", &long)
        .expect("a prompt");
    assert_eq!(quick.title, format!("{}…", &"word ".repeat(20)[..72]));
    assert_eq!(quick.goal, long.trim());
    let spec = state
        .task_spec("work", "api", " Fix it ", "Make it pass")
        .expect("complete");
    assert_eq!(spec.title, "Fix it");
    assert_eq!(spec.depends_on, [TaskId(1)]);
    assert_eq!(spec.project.as_deref(), Some("api"));
    assert!(spec.draft_pr);
    let refused = describe(
        &core
            .create_task(Some("work"), spec.clone())
            .await
            .expect_err("a draft pull request needs a repository"),
    );
    assert!(refused.contains("needs a repository"), "{refused}");
    let spec = threadlane_client::NewTaskSpec {
        repositories: vec!["app".to_owned()],
        ..spec
    };
    let created = core.create_task(Some("work"), spec).await.expect("created");
    assert!(
        created.goal.starts_with("Make it pass")
            && created.goal.ends_with(threadlane_client::DRAFT_PR_GOAL),
        "{}",
        created.goal
    );
    state.task_created("work", "api");
    assert!(state.task_form("work", "api").is_none());
    state.apply_project(load_project(&core, "work", "api").await);
    let titles: Vec<String> = state
        .project("work", "api")
        .expect("loaded")
        .tasks
        .iter()
        .map(|summary| summary.task.title.clone())
        .collect();
    assert!(titles.contains(&created.title), "{titles:?}");
}

#[tokio::test]
async fn cancelling_a_task_asks_first_then_shows_it_ended() {
    let work = FakeHub::new("Work", Vec::new());
    work.tasks
        .lock()
        .expect("lock")
        .push(task(1, TaskStatus::Running, None));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_task(load_task(&core, "work", TaskId(1)).await);

    assert_eq!(state.task_control("work", TaskId(1)), TaskControl::Cancel);
    state.ask_cancel_task("work", TaskId(1));
    let TaskControl::Confirm(text) = state.task_control("work", TaskId(1)) else {
        panic!("asks first");
    };
    assert!(text.starts_with("Cancel T-0001 for good?"), "{text}");
    state.keep_task();
    assert_eq!(state.task_control("work", TaskId(1)), TaskControl::Cancel);

    state.ask_cancel_task("work", TaskId(1));
    let cancelled = core
        .cancel_task(Some("work"), "T-0001")
        .await
        .expect("cancelled");
    state.task_cancelled("work", cancelled);
    assert_eq!(state.task_control("work", TaskId(1)), TaskControl::Ended);
}

#[tokio::test]
async fn a_failed_task_offers_retry_and_is_queued_again() {
    let work = FakeHub::new("Work", Vec::new());
    work.tasks
        .lock()
        .expect("lock")
        .push(task(1, TaskStatus::Failed, None));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    assert_eq!(state.task_control("work", TaskId(1)), TaskControl::Retry);

    let retried = core
        .retry_task(Some("work"), "T-0001")
        .await
        .expect("retried");
    assert_eq!(retried.status, TaskStatus::Queued);
    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    assert_eq!(state.task_control("work", TaskId(1)), TaskControl::Cancel);
}

#[tokio::test]
async fn a_task_without_a_repository_says_it_cannot_publish_until_one_is_attached() {
    let work = FakeHub::new("Work", Vec::new());
    work.tasks.lock().expect("lock").extend([
        task(1, TaskStatus::Sleeping, None),
        task(2, TaskStatus::Done, None),
    ]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    state.apply_task(load_task(&core, "work", TaskId(2)).await);
    let line = |state: &AppState, id| state.task_publication("work", TaskId(id)).unwrap();
    assert_eq!(
        line(&state, 1).line,
        "Cannot publish: no repository is attached",
        "the project's repositories are not loaded yet"
    );
    state.apply_repositories("work", "api", Ok(Vec::new()));
    assert!(line(&state, 1).line.contains("has none registered"));

    let repository = |id, name: &str| Repository {
        id: RepositoryId(id),
        project_id: ProjectId(1),
        name: name.into(),
        remote_url: format!("/srv/git/{name}"),
        default_branch: "main".into(),
        protected_branches: Vec::new(),
    };
    state.apply_repositories(
        "work",
        "api",
        Ok(vec![repository(1, "app"), repository(2, "docs")]),
    );
    assert_eq!(
        line(&state, 1),
        Publication {
            line: "Cannot publish: no repository is attached".into(),
            attachable: vec!["app".into(), "docs".into()],
            blocked: false,
        }
    );
    assert_eq!(
        line(&state, 2),
        Publication {
            line: "Cannot publish: no repository was attached before it ended".into(),
            attachable: Vec::new(),
            blocked: false,
        },
        "an ended task cannot take one"
    );

    let blocker = "Cannot publish: no repository is attached. Attach app or docs from the task screen, or the lead can attach it with update_task.";
    work.tasks.lock().expect("lock")[0].task.publication_blocker = Some(blocker.into());
    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    assert_eq!(
        line(&state, 1),
        Publication {
            line: blocker.into(),
            blocked: true,
            attachable: vec!["app".into(), "docs".into()],
        },
        "the hub's blocker stays until a repository is attached"
    );

    let attached = core
        .attach_repositories(Some("work"), "T-0001", vec!["app".into()])
        .await
        .expect("attached");
    assert_eq!(attached.repositories, [RepositoryId(1)]);
    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    assert_eq!(
        line(&state, 1),
        Publication {
            line: "Can publish to app".into(),
            attachable: vec!["docs".into()],
            blocked: false,
        }
    );
}

#[tokio::test]
async fn reference_links_are_added_changed_and_removed_in_one_project() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    assert!(state.reference_links("work", "api").is_empty());

    let added = edited_references(&[], None, " Spec ", "https://example.com/spec").unwrap();
    let added = edited_references(&added, None, "Runbook", "https://example.com/run").unwrap();
    let project = core
        .set_reference_links(Some("work"), Some("api"), Vec::new(), added.clone())
        .await
        .expect("saved");
    state.project_updated("work", project);
    assert_eq!(state.reference_links("work", "api"), added);
    assert_eq!(added[0].name, "Spec");
    assert!(state.reference_links("work", "General").is_empty());

    // A change keeps the link's place; a refresh shows what the hub has.
    let changed =
        edited_references(&added, Some(&added[0]), "Design", "https://example.com/d").unwrap();
    assert_eq!(
        (changed[0].name.as_str(), &changed[1]),
        ("Design", &added[1])
    );
    core.set_reference_links(Some("work"), Some("api"), added.clone(), changed.clone())
        .await
        .expect("saved");
    state.apply(refresh(&core).await);
    assert_eq!(state.reference_links("work", "api"), changed);

    // A link changed elsewhere is not brought back, nor is a bad one sent.
    assert!(edited_references(&changed, Some(&added[0]), "Spec", "https://x.com").is_err());
    assert!(edited_references(&changed, None, "Plain", "http://example.com").is_err());
    assert!(edited_references(&changed, None, "runbook", "https://example.com").is_err());
    assert!(
        core.set_reference_links(Some("work"), Some("api"), added, Vec::new())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn pausing_a_project_shows_it_paused_until_resumed() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    assert!(!state.is_paused("work", "api"));
    let paused = core
        .set_paused(Some("work"), Some("api"), true)
        .await
        .expect("paused");
    state.project_updated("work", paused);
    assert!(state.is_paused("work", "api"));
    let resumed = core
        .set_paused(Some("work"), Some("api"), false)
        .await
        .expect("resumed");
    state.project_updated("work", resumed);
    assert!(!state.is_paused("work", "api"));
}

#[tokio::test]
async fn pausing_a_space_shows_it_paused_and_its_queued_tasks_say_why() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    let summary = task(7, TaskStatus::Queued, None);
    assert!(!state.is_space_paused("work"));
    let paused = core
        .set_space_paused(Some("work"), true)
        .await
        .expect("paused");
    state.space_paused_set("work", paused);
    assert!(state.is_space_paused("work"));
    state.apply(refresh(&core).await);
    assert!(state.is_space_paused("work"), "a refresh keeps the pause");
    assert_eq!(
        state.queued_reason("work", "api", &summary).as_deref(),
        Some("the space is paused")
    );
    let resumed = core
        .set_space_paused(Some("work"), false)
        .await
        .expect("resumed");
    state.space_paused_set("work", resumed);
    assert!(!state.is_space_paused("work"));
    state.apply(refresh(&core).await);
    assert!(!state.is_space_paused("work"), "a refresh keeps the resume");
    assert_ne!(
        state.queued_reason("work", "api", &summary).as_deref(),
        Some("the space is paused")
    );
}

fn recorded_event(id: i64, text: &str) -> RecordedEvent {
    RecordedEvent {
        id: EventId(id),
        source: "github".to_owned(),
        kind: EventKind::OutsideEvent,
        text: text.to_owned(),
        received_at: Timestamp::from_millis(5 * 60_000),
        reason: None,
    }
}

#[tokio::test]
async fn events_nobody_asked_for_are_a_collapsed_section_and_a_count_on_home() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(state.recorded("work", "api", &when()), None, "nothing yet");
    assert!(!state.status_line().contains("recorded"));

    work.recorded.lock().expect("lock").extend([
        recorded_event(
            2,
            "\nGitHub: review requested on acme/api, pull request #4\n\nBody",
        ),
        recorded_event(1, "Routine 3 fired."),
    ]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    assert!(
        state.status_line().ends_with(" · 2 recorded, not acted on"),
        "{}",
        state.status_line()
    );
    let section = state.recorded("work", "api", &when()).expect("shown");
    assert_eq!(section.title, "Recorded, not acted on (2)");
    assert!(!section.open, "collapsed");
    assert_eq!(
        section.rows[0],
        RecordedRow {
            source: "github".to_owned(),
            text: "GitHub: review requested on acme/api, pull request #4".to_owned(),
            time: "00:05".to_owned(),
        }
    );
    assert_eq!(section.more, None);
    state.toggle_recorded("work", "api");
    assert!(state.recorded("work", "api", &when()).expect("shown").open);

    // A hub from before it could say hides the section and the count, and
    // is not asked again every few seconds for them.
    work.no_recorded.store(true, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(state.recorded("work", "api", &when()), None);
    assert!(!state.status_line().contains("recorded"));
    assert!(!state.retry_soon());
}

#[tokio::test]
async fn a_decision_waiting_ten_minutes_is_reminded_about_once() {
    let minute = 60_000;
    let work = FakeHub::new("Work", vec![decision(1, 0), decision(2, 9 * minute)]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let at = |millis| Timestamp::from_millis(millis);

    assert!(
        state.reminders(at(9 * minute)).is_empty(),
        "nothing is old yet"
    );
    let first = state.reminders(at(10 * minute));
    assert_eq!(first.len(), 1, "only D-0001 has waited ten minutes");
    assert_eq!(
        first[0].tag(),
        "work/D-0001",
        "its buttons answer the decision"
    );
    assert_eq!(decision_of_tag(&first[0].tag()), Some(("work", "D-0001")));
    assert!(first[0].title().starts_with("Still waiting: "));
    assert_eq!(first[0].options(), ["approve", "decline"]);
    state.apply(refresh(&core).await);
    assert!(
        state.reminders(at(11 * minute)).is_empty(),
        "one reminder only"
    );

    let answer = core
        .answer(Some("work"), "D-0002", "approve", None)
        .await
        .expect("answer");
    state.answered(&answer);
    assert!(
        state.reminders(at(30 * minute)).is_empty(),
        "an answered decision gets none"
    );
}

#[tokio::test]
async fn a_decision_that_is_not_urgent_never_notifies_and_waits_under_later() {
    let minute = 60_000;
    let later = Decision {
        urgent: false,
        kind: DecisionKind::Proposal,
        ..decision(1, 0)
    };
    let work = FakeHub::new("Work", vec![later, decision(2, minute)]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    let queued: Vec<&Queued> = state.needs_you().collect();
    let ids: Vec<DecisionId> = queued.iter().map(|q| q.decision.id).collect();
    assert_eq!(
        ids,
        [DecisionId(2), DecisionId(1)],
        "urgent first, though newer"
    );
    let starts: Vec<bool> = (0..queued.len())
        .map(|index| AppState::later_starts(&queued, index))
        .collect();
    assert_eq!(starts, [false, true], "Later heads the proposal");

    let card = |seq, id: &str, urgent: Option<bool>| {
        let mut body = json!({
            "text": format!("{id}: Start a task?"),
            "decision": id,
            "question": "Start a task?",
            "options": ["start", "not now"],
        });
        if let Some(urgent) = urgent {
            body["urgent"] = json!(urgent);
        }
        item("work", seq, OutboxKind::Decision, body)
    };
    assert_eq!(state.receive(card(1, "D-0001", Some(false))), None);
    assert!(state.receive(card(2, "D-0002", Some(true))).is_some());
    assert!(
        state.receive(card(3, "D-0003", None)).is_some(),
        "an older hub's card notifies"
    );
    let reminded: Vec<String> = state
        .reminders(Timestamp::from_millis(30 * minute))
        .iter()
        .map(Alert::tag)
        .collect();
    assert_eq!(reminded, ["work/D-0002"], "no reminder for Later either");
}

#[test]
fn notification_settings_are_kept_in_the_client_directory_and_applied() {
    let dir = tempfile::tempdir().expect("tempdir");
    let mut state = AppState::paired(["work"]);
    state.set_client_dir(dir.path().to_owned());
    assert_eq!(state.notifications(), Notifications::default());
    let decision = Alert::Decision {
        space: "work".to_owned(),
        label: "work/api".to_owned(),
        card: Card {
            id: "D-0001".to_owned(),
            question: "Merge?".to_owned(),
            options: Vec::new(),
            kind: None,
            context: None,
            recommended: None,
        },
        reminder: false,
    };
    let notice = Alert::Notice {
        label: "work".to_owned(),
        text: "Blocked".to_owned(),
        seq: 1,
    };
    assert!(state.notifies(&decision) && state.notifies(&notice));

    state.set_notifications(false, false).expect("saved");
    assert!(state.notifies(&decision));
    assert!(!state.notifies(&notice));
    let mut again = AppState::paired(["work"]);
    again.set_client_dir(dir.path().to_owned());
    assert_eq!(
        again.notifications(),
        Notifications {
            decisions: true,
            notices: false
        }
    );
    assert_eq!(again.client_dir(), Some(dir.path()));
}

#[tokio::test]
async fn settings_show_what_each_hub_reports_and_how_it_is_reached() {
    let work = FakeHub::new("Work", Vec::new());
    work.machines.lock().expect("lock").push(Machine {
        is_hub: true,
        app_paired: false,
        name: "studio".to_owned(),
        ..machine(9, MachineStatus::Online)
    });
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    assert_eq!(state.settings_rows()[0].space, None, "not asked yet");
    state.apply(refresh(&core).await);
    let row = &state.settings_rows()[0];
    assert_eq!(row.paired_as, "work");
    assert_eq!(row.space.as_deref(), Some("Work"));
    assert_eq!(row.ceiling, Some(Mode::Assisted));
    assert_eq!(row.schema_version, Some(1));
    assert_eq!(row.host.as_deref(), Some("studio"));
    assert!(
        row.reached_by.starts_with("Unix socket"),
        "{}",
        row.reached_by
    );

    // Away, it keeps what it last reported.
    work.down.store(true, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    assert_eq!(state.settings_rows()[0].space.as_deref(), Some("Work"));
}

#[tokio::test]
async fn a_sleeping_card_claims_a_follow_up_only_when_one_is_listed() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().expect("lock") = vec![
        task(
            6,
            TaskStatus::Sleeping,
            Some("ended without finishing and nothing is set to wake it"),
        ),
        task(7, TaskStatus::Sleeping, None),
        task(8, TaskStatus::Sleeping, None),
        task(9, TaskStatus::Sleeping, None),
    ];
    // Task 7's lane has an active follow-up at 09:00; task 9's is paused.
    let mut due = timer(1, ProjectId(1), None, TimerCreator::Agent);
    due.lane_id = LaneId(17);
    let mut paused = timer(2, ProjectId(1), None, TimerCreator::Agent);
    paused.lane_id = LaneId(19);
    paused.status = TimerStatus::Paused;
    work.timers.lock().expect("lock").extend([due, paused]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);
    state.apply_routines(load_routines(&core, vec![("work".to_owned(), "api".to_owned())]).await);

    let sleeping: Vec<String> = state
        .board("work", "api", &when())
        .into_iter()
        .find(|column| column.title == "Sleeping")
        .expect("a Sleeping column")
        .cards
        .into_iter()
        .map(|card| card.meta)
        .collect();
    assert_eq!(
        sleeping,
        [
            "Engineer · ended without finishing and nothing is set to wake it",
            "Engineer · sleeping until its follow-up at 09:00",
            "Engineer · sleeping",
            "Engineer · sleeping",
        ]
    );
}

/// A standing rule of Engineer in api, granted from decision 9.
fn standing_rule(id: i64, tool: &str, pattern: Json, uses: u32) -> StandingRuleSummary {
    StandingRuleSummary {
        rule: threadlane_core::model::StandingRule {
            id: threadlane_core::ids::StandingRuleId(id),
            project_id: ProjectId(1),
            agent_id: AgentId(2),
            tool: tool.to_owned(),
            pattern,
            tier: threadlane_core::tools::Tier::SharedReversible,
            created_from_decision: Some(DecisionId(9)),
            created_at: Timestamp::from_millis(0),
            revoked_at: None,
            uses,
        },
        project: "api".to_owned(),
        agent: "Engineer".to_owned(),
    }
}

#[test]
fn the_matrix_is_the_plans_table() {
    use threadlane_core::model::Cell::{Allow, Ask, Block, Review};
    use threadlane_core::tools::Tier;
    // Plan.md §2.3 "The full matrix", columns On request, Assisted,
    // Autonomous; a tier 3 standing rule is applied by the hub, not here.
    let table = [
        (Tier::Read, [Allow, Allow, Allow]),
        (Tier::Local, [Allow, Allow, Allow]),
        (Tier::SharedReversible, [Ask, Review, Review]),
        (Tier::SharedHardToUndo, [Ask, Ask, Ask]),
        (Tier::Forbidden, [Block, Block, Block]),
    ];
    for (tier, cells) in table {
        for (mode, cell) in [Mode::OnRequest, Mode::Assisted, Mode::Autonomous]
            .into_iter()
            .zip(cells)
        {
            assert_eq!(matrix(tier, mode), cell, "{tier:?} in {mode}");
        }
        assert_eq!(matrix(tier, Mode::Off), Block, "{tier:?} when off");
    }
    // Overrides: stricter always, looser only up to the ceiling's column.
    let set = |tier, cell| BTreeMap::from([(tier, cell)]);
    let tier2 = Tier::SharedReversible;
    assert_eq!(
        applied(tier2, Mode::Autonomous, Mode::Autonomous, &set(tier2, Ask)),
        Ask
    );
    assert_eq!(
        applied(tier2, Mode::OnRequest, Mode::Autonomous, &set(tier2, Allow)),
        Review
    );
    assert_eq!(
        applied(
            tier2,
            Mode::Autonomous,
            Mode::OnRequest,
            &set(tier2, Review)
        ),
        Ask
    );
    assert_eq!(
        applied(tier2, Mode::Autonomous, Mode::Assisted, &Default::default()),
        Review
    );
    assert_eq!(
        applied(Tier::Read, Mode::Assisted, Mode::Off, &Default::default()),
        Block
    );
}

#[tokio::test]
async fn an_agent_follows_the_project_mode_until_it_is_given_its_own() {
    let work = FakeHub::new("Work", Vec::new());
    *work.bindings.lock().expect("lock") = vec![
        BindingSummary {
            mode: None,
            ..binding("Lead", Mode::OnRequest)
        },
        binding("Engineer", Mode::Off),
    ];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    // The lead follows the project's mode, Assisted, with no control shown.
    let rows = state.agent_rows("work", "api");
    assert_eq!((rows[0].own, rows[0].own_open), (None, false));
    assert_eq!(state.lead_mode("work", "api"), Some(Mode::Assisted));
    // An Off agent is off, and gets no task.
    assert_eq!(rows[1].own, Some(Mode::Off));
    assert_eq!(state.task_agents("work", "api"), ["Lead"]);

    // Lowered, the project takes the follower down with it.
    state.ceiling_set("work", "api", Mode::OnRequest);
    assert_eq!(state.lead_mode("work", "api"), Some(Mode::OnRequest));

    // "Set own mode…" shows the control; setting one hides the request.
    state.toggle_own_mode("work", "api", "Lead");
    assert!(state.agent_rows("work", "api")[0].own_open);
    let own = core
        .set_mode(Some("work"), Some("api"), "Lead", Some(Mode::Off))
        .await
        .expect("set");
    state.mode_set("work", "api", own);
    let lead = &state.agent_rows("work", "api")[0];
    assert_eq!((lead.own, lead.own_open), (Some(Mode::Off), false));
    let follows = core
        .set_mode(Some("work"), Some("api"), "Lead", None)
        .await
        .expect("set");
    state.mode_set("work", "api", follows);
    assert_eq!(state.agent_rows("work", "api")[0].own, None);
}

#[tokio::test]
async fn the_agents_tab_locks_what_is_above_a_ceiling_and_states_the_matrix() {
    let work = FakeHub::new("Work", Vec::new());
    *work.bindings.lock().expect("lock") = vec![
        binding("Lead", Mode::OnRequest),
        BindingSummary {
            max_parallel: 3,
            ..binding("Engineer", Mode::Assisted)
        },
    ];
    *work.rules.lock().expect("lock") = vec![
        standing_rule(1, "open_pull_request", json!({ "repository": "app" }), 6),
        StandingRuleSummary {
            agent: "Lead".to_owned(),
            ..standing_rule(2, "publish_branch", json!({ "repository": "app" }), 1)
        },
    ];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    // The space allows Assisted: Autonomous is locked on the ceiling card.
    let card = state.ceiling_card("work", "api");
    assert_eq!(
        card.note,
        "The mode every agent here follows. Inherited from work."
    );
    let locked: Vec<_> = card
        .choices
        .iter()
        .map(|choice| (choice.label, choice.selected, choice.locked.is_some()))
        .collect();
    assert_eq!(
        locked,
        [
            ("Off", false, false),
            ("On request", false, false),
            ("Assisted", true, false),
            ("Autonomous", false, true),
        ]
    );
    assert_eq!(
        card.choices[3].locked.as_deref(),
        Some("The work space allows up to Assisted; raise that in Settings")
    );

    // A project ceiling of On request locks Assisted for every agent.
    core.set_ceiling(Some("work"), Some("api"), Mode::OnRequest)
        .await
        .expect("set");
    state.ceiling_set("work", "api", Mode::OnRequest);
    let rows = state.agent_rows("work", "api");
    let engineer = &rows[1];

    let modes: Vec<_> = engineer
        .choices
        .iter()
        .map(|choice| (choice.selected, choice.locked.clone()))
        .collect();
    let above = Some("This project's mode is On request".to_owned());
    assert_eq!(
        modes,
        [
            (false, None),
            (false, None),
            (true, above.clone()),
            (false, above)
        ],
        "its stored mode stays selected, and shows locked"
    );
    assert_eq!(engineer.own, Some(Mode::Assisted));
    assert!(engineer.own_open, "an own mode shows its control");

    // Expanded: the matrix as the gate applies it, at the ceiling.
    assert!(!engineer.open);
    state.toggle_agent("work", "api", "Engineer");
    assert!(state.agent_rows("work", "api")[1].open);
    let may = state.may_do("work", "api", "Engineer").expect("bound");
    assert_eq!(may.title, "What Engineer may do here without asking");
    let cells: Vec<_> = may
        .statements
        .iter()
        .map(|statement| {
            (
                statement.what,
                statement.cell.as_str(),
                statement.choices.len(),
            )
        })
        .collect();
    assert_eq!(
        cells,
        [
            (
                "Start work you did not request",
                "Recorded, not acted on",
                0
            ),
            ("Read", "Yes", 4),
            ("Work locally", "Yes", 4),
            ("Shared, reversible", "Asks you", 2),
            ("Its own branch and draft pull request", "Yes", 0),
            ("Hard to undo", "Asks you", 2),
            ("Forbidden", "Blocked", 0),
        ]
    );
    assert!(may.tainted.contains("Engineer works one mode lower"));

    // An override makes a row stricter and can be cleared again.
    let overrides = core
        .set_override(
            Some("work"),
            Some("api"),
            "Engineer",
            threadlane_core::tools::Tier::Local,
            Some(threadlane_core::model::Cell::Ask),
        )
        .await
        .expect("set");
    state.overrides_set("work", "api", "Engineer", overrides);
    let may = state.may_do("work", "api", "Engineer").expect("bound");
    let local = &may.statements[2];
    assert_eq!(local.cell, "Asks you");
    assert!(
        local
            .choices
            .iter()
            .any(|c| c.selected && c.label == "Asks you")
    );
    assert_eq!(
        local.choices.last().map(|c| (c.cell, c.label.as_str())),
        Some((None, "As its mode sets it"))
    );

    // The project's standing rules, each with the agent it came from, in
    // words, and Revoke asks first.
    assert_eq!(may.rules_title, "Standing rules (2)");
    let rules = may.rules.expect("listed");
    assert_eq!(rules[0].allows, "Open draft pull requests in app");
    assert_eq!(
        rules[0].from,
        "Created from Engineer in D-0009 · used 6 times"
    );
    assert_eq!(rules[1].from, "Created from Lead in D-0009 · used once");
    assert_eq!(rules[0].confirm, None);
    state.ask_revoke("work", rules[0].id);
    let may = state.may_do("work", "api", "Engineer").expect("bound");
    assert_eq!(
        may.rules.expect("listed")[0].confirm.as_deref(),
        Some(
            "Revoke \"Open draft pull requests in app\" for every agent in api? Its next matching call asks you again."
        )
    );
    let revoked = core.revoke_rule(Some("work"), "1").await.expect("revoked");
    state.rule_revoked("work", &revoked);
    let may = state.may_do("work", "api", "Engineer").expect("bound");
    assert_eq!(
        may.rules.map(|rules| rules.len()),
        Ok(1),
        "a revoked rule leaves the list"
    );
    assert_eq!(
        state
            .may_do("work", "api", "Lead")
            .expect("bound")
            .rules_title,
        "Standing rule (1)"
    );
}

#[tokio::test]
async fn always_allow_names_the_place_once_when_repository_and_project_match() {
    let mut offered = decision(1, 1_000);
    offered.offers_standing_rule = true;
    offered.arguments = json!({ "repository": "api" });
    let mut distinct = decision(2, 2_000);
    distinct.offers_standing_rule = true;
    distinct.arguments = json!({ "repository": "service in api" });
    let work = FakeHub::new("Work", vec![offered, distinct]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    assert_eq!(
        state.always_offer(&state.queue()[0]).map(|(line, _)| line),
        Some("Always allow the lead to open draft pull requests in api".to_owned())
    );
    assert_eq!(
        state.always_offer(&state.queue()[1]).map(|(line, _)| line),
        Some(
            "Always allow the lead to open draft pull requests in service in api, in api"
                .to_owned()
        )
    );
}

#[tokio::test]
async fn always_allow_is_worded_from_the_decision_and_used_only_when_ticked_to_approve() {
    let mut offered = decision(1, 1_000);
    offered.offers_standing_rule = true;
    offered.task_id = Some(TaskId(7));
    offered.arguments = json!({ "repository": "app", "title": "Fix it" });
    let work = FakeHub::new("Work", vec![offered, decision(2, 2_000)]);
    *work.tasks.lock().expect("lock") = vec![task(7, TaskStatus::WaitingOnYou, None)];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    let first = state.queue()[0].clone();
    assert_eq!(
        state.always_offer(&first),
        Some((
            "Always allow Engineer to open draft pull requests in app, in api".to_owned(),
            false
        ))
    );
    assert_eq!(
        state.always_offer(&state.queue()[1]),
        None,
        "offers no rule"
    );
    assert!(
        !state.answers_always("work", "D-0001", "approve"),
        "not ticked"
    );
    state.toggle_always("work", DecisionId(1));
    assert_eq!(
        state.always_offer(&first).map(|(_, ticked)| ticked),
        Some(true)
    );
    assert!(state.answers_always("work", "D-0001", "Approve"));
    assert!(
        !state.answers_always("work", "D-0001", "decline"),
        "only to approve"
    );
    assert!(!state.answers_always("work", "D-0002", "approve"));

    let answer = core
        .answer_always(Some("work"), "D-0001", "approve", None)
        .await
        .expect("answered");
    state.answered(&answer);
    assert_eq!(*work.always.lock().expect("lock"), [DecisionId(1)]);
    assert!(!state.answers_always("work", "D-0001", "approve"));
}

#[tokio::test]
async fn a_queued_card_says_why_it_waits_from_the_hub_or_from_what_the_app_knows() {
    let work = FakeHub::new("Work", Vec::new());
    let mut after = task(4, TaskStatus::Queued, None);
    after.task.depends_on = vec![TaskId(3)];
    let mut other = task(5, TaskStatus::Running, None);
    other.agent = "Reviewer".to_owned();
    *work.tasks.lock().expect("lock") = vec![
        task(1, TaskStatus::Running, None),
        task(
            2,
            TaskStatus::Queued,
            Some("its agent already runs its limit of 1 tasks at once in this project"),
        ),
        task(3, TaskStatus::Queued, None),
        after,
        other,
    ];
    *work.bindings.lock().expect("lock") = vec![binding("Engineer", Mode::OnRequest)];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    let queued: Vec<(TaskId, String)> = state
        .board("work", "api", &when())
        .into_iter()
        .find(|column| column.title == "Queued")
        .expect("queued")
        .cards
        .into_iter()
        .map(|card| (card.id, card.meta))
        .collect();
    assert_eq!(
        queued,
        [
            (
                TaskId(2),
                "Engineer · its agent already runs its limit of 1 tasks at once in this \
                 project: T-0001 holds it"
                    .to_owned()
            ),
            (TaskId(3), "Engineer · waiting for a machine".to_owned()),
            (TaskId(4), "Engineer · waits for T-0003".to_owned()),
        ]
    );

    // With no limit and every machine full, the machines are why.
    *work.bindings.lock().expect("lock") = vec![BindingSummary {
        max_parallel: 0,
        ..binding("Engineer", Mode::OnRequest)
    }];
    *work.machines.lock().expect("lock") = vec![Machine {
        load: 1,
        ..machine(1, MachineStatus::Online)
    }];
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    let summary = task(3, TaskStatus::Queued, None);
    assert_eq!(
        state.queued_reason("work", "api", &summary).as_deref(),
        Some("every machine is busy: machine-1 runs 1 of 1")
    );
    *work.machines.lock().expect("lock") = vec![machine(1, MachineStatus::Online)];
    state.apply(refresh(&core).await);
    assert_eq!(state.queued_reason("work", "api", &summary), None);

    // A paused project says so.
    state.project_updated(
        "work",
        ProjectSummary {
            id: ProjectId(1),
            name: "api".to_owned(),
            is_general: false,
            paused: true,
            mode_ceiling: None,
            archived: false,
            reference_links: Vec::new(),
        },
    );
    assert_eq!(
        state.queued_reason("work", "api", &summary).as_deref(),
        Some("the project is paused")
    );
}

#[tokio::test]
async fn recovered_task_failures_stay_on_the_board_and_only_open_decisions_need_you() {
    let work = FakeHub::new("Work", Vec::new());
    let mut cancelled = task(18, TaskStatus::Cancelled, None);
    cancelled.task.depends_on = vec![TaskId(16)];
    *work.tasks.lock().expect("lock") = vec![
        task(16, TaskStatus::Failed, Some("the tests do not build")),
        cancelled,
        task(
            19,
            TaskStatus::Sleeping,
            Some("ended a run without finishing; nothing is set to wake it"),
        ),
        task(17, TaskStatus::Running, None),
    ];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    assert_eq!(state.needs_you().count(), 0);
    assert_eq!(state.open_in("work", ProjectId(1)), 0);
    assert_eq!(state.running()[0].1.task.id, TaskId(17));
    let board = state.board("work", "api", &when());
    for (status, id) in [("Failed", 16), ("Cancelled", 18), ("Sleeping", 19)] {
        let column = board.iter().find(|column| column.title == status).unwrap();
        assert_eq!(column.cards[0].id, TaskId(id));
    }

    work.decisions.lock().expect("lock").push(Decision {
        tool: "ask_user".to_owned(),
        kind: DecisionKind::Input,
        question: "How should I recover T-0016?".to_owned(),
        ..decision(1, 1_000)
    });
    state.apply(refresh(&core).await);
    let queued = state
        .needs_you()
        .next()
        .expect("Lead's question is on Home");
    assert_eq!(queued.decision.question, "How should I recover T-0016?");
    assert_eq!(state.open_in("work", ProjectId(1)), 1);

    let answer = core
        .answer(Some("work"), "D-0001", "approve", None)
        .await
        .expect("answer");
    state.answered(&answer);
    assert_eq!(state.needs_you().count(), 0);
    assert_eq!(state.open_in("work", ProjectId(1)), 0);
}

#[tokio::test]
async fn the_space_ceiling_is_set_from_settings_after_saying_what_it_permits() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let selected = |state: &AppState| {
        state
            .space_ceiling_choices("work")
            .into_iter()
            .find(|choice| choice.selected)
            .map(|choice| choice.mode)
    };
    assert_eq!(selected(&state), Some(Mode::Assisted));

    state.ask_space_ceiling("work", Mode::Autonomous);
    let (mode, text) = state.space_ceiling_confirm("work").expect("asked");
    assert_eq!(mode, Mode::Autonomous);
    assert!(
        text.starts_with("Set the ceiling of work to Autonomous?"),
        "{text}"
    );
    assert!(text.contains("start work on their own"), "{text}");
    assert_eq!(state.space_ceiling_confirm("home"), None);
    state.keep_space_ceiling();
    assert_eq!(state.space_ceiling_confirm("work"), None);

    state.ask_space_ceiling("work", Mode::Autonomous);
    let set = core
        .set_space_ceiling(Some("work"), Mode::Autonomous)
        .await
        .expect("set");
    state.space_ceiling_set("work", set);
    assert_eq!(state.space_ceiling_confirm("work"), None);
    assert_eq!(selected(&state), Some(Mode::Autonomous));
    assert!(
        state.ceiling_card("work", "api").choices[3]
            .locked
            .is_none(),
        "the project may now go to Autonomous"
    );
}

#[tokio::test]
async fn proposals_and_questions_have_distinct_cards_and_notifications() {
    let mut proposal = decision(1, 1_000);
    proposal.kind = DecisionKind::Proposal;
    proposal.proposed_by = Some("Coordinator".to_owned());
    proposal.arguments = json!({ "agent": "Engineer", "repositories": ["api", "web"] });
    let mut input = decision(2, 2_000);
    input.kind = DecisionKind::Input;
    input.recommended = None;
    input.arguments = json!({ "question": "Where shall this go?" });
    input.options[0].label = "Staging".to_owned();
    let work = FakeHub::new("Work", vec![proposal, input]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let mut cards = state.needs_you().map(AppState::decision_card);
    let proposal = cards.next().unwrap();
    assert_eq!(proposal.chip, Some("Proposal"));
    assert!(proposal.dashed);
    assert_eq!(proposal.recommended, Some(0));
    assert_eq!(
        proposal.context.as_deref(),
        Some("You did not ask for this. Coordinator is Assisted here, so it proposes first.")
    );
    assert_eq!(
        proposal.would_run_as.as_deref(),
        Some("Would run as: Engineer · api, web")
    );
    let question = cards.next().unwrap();
    assert_eq!(question.chip, Some("Question"));
    assert!(!question.dashed);
    assert_eq!(question.note_label, "Your answer (optional)");
    assert!(question.details.is_empty());
    assert!(question.recommended.is_none());
    drop(cards);

    for (seq, kind, option) in [(1, "proposal", "start"), (2, "question", "Staging")] {
        let alert = state.receive(item(
            "work",
            seq,
            OutboxKind::Decision,
            json!({ "decision": format!("D-{seq:04}"), "kind": if seq == 1 { "proposal" } else { "input" },
                "question": "Decide?", "options": [option] }),
        )).unwrap();
        assert_eq!(alert.title(), format!("work/api: {kind} D-{seq:04}"));
        assert_eq!(alert.options(), [option]);
    }
}

#[tokio::test]
async fn the_proposed_column_answers_open_proposals_in_the_same_project_and_space() {
    let mut proposal = decision(1, 1_000);
    proposal.kind = DecisionKind::Proposal;
    proposal.arguments = json!({ "title": "Fix the build", "agent": "Engineer" });
    proposal.options[0].label = "start".to_owned();
    proposal.options[1].label = "not now".to_owned();
    proposal.options.insert(
        0,
        DecisionOption {
            label: "never again".to_owned(),
            effect: json!({ "approve": false, "never_again": true }),
        },
    );
    let mut second = proposal.clone();
    second.id = DecisionId(2);
    let mut other_project = proposal.clone();
    other_project.id = DecisionId(3);
    other_project.project_id = ProjectId(2);
    let work = FakeHub::new(
        "Work",
        vec![proposal.clone(), second, other_project, decision(4, 0)],
    );
    let home = FakeHub::new("Home", vec![proposal]);
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    let board = state.board("work", "api", &when());
    assert_eq!(board[0].title, "Proposed");
    let [first, second] = &board[0].proposals[..] else {
        panic!("two open proposals");
    };
    assert_eq!(first.title, "Fix the build");
    assert_eq!(first.meta, "Lead proposes · Engineer");
    for (card, option, approved) in [
        (first, &first.start, true),
        (second, &second.decline, false),
    ] {
        let answer = core
            .answer(
                Some("work"),
                &card.id.to_string(),
                option.as_deref().unwrap(),
                None,
            )
            .await
            .unwrap();
        assert_eq!(answer.decision.approved(), approved);
        assert_eq!(
            answer.decision.chosen().unwrap().label,
            if approved { "start" } else { "not now" }
        );
        state.answered(&answer);
    }
    assert_ne!(state.board("work", "api", &when())[0].title, "Proposed");
    assert_eq!(
        state.board("work", "General", &when())[0].proposals.len(),
        1
    );
    assert_eq!(state.board("home", "api", &when())[0].proposals.len(), 1);
}

#[tokio::test]
async fn quiet_lead_runs_group_in_chronological_order_and_reveal_why() {
    let work = FakeHub::new("Work", Vec::new());
    let at = |minutes: i64| Timestamp::from_millis(minutes * 60_000);
    *work.lead_runs.lock().unwrap() = [
        (
            1,
            8 * 60 + 55,
            Some("Already handled"),
            Some(RunOutcome::Silent),
        ),
        (2, 9 * 60 + 8, None, Some(RunOutcome::Silent)),
        (3, 9 * 60 + 10, Some("I replied"), Some(RunOutcome::Sent)),
        (4, 14 * 60 + 52, None, Some(RunOutcome::Deferred)),
        (5, 15 * 60, None, None),
    ]
    .into_iter()
    .map(|(id, minutes, rationale, outcome)| LeadRun {
        latest_step: None,
        usage: None,
        sent_message: outcome == Some(RunOutcome::Sent),
        run: Run {
            trace_id: String::new(),
            failure: None,
            id: RunId(id),
            lane_id: LaneId(1),
            session_id: SessionId(1),
            machine_id: MachineId(1),
            lease_epoch: 1,
            agent_id: None,
            backend: None,
            model: None,
            status: if outcome.is_some() {
                RunStatus::Committed
            } else {
                RunStatus::Active
            },
            outcome,
            rationale: rationale.map(str::to_owned),
            error: None,
            started_at: at(minutes - 1),
            ended_at: outcome.map(|_| at(minutes)),
        },
    })
    .collect();
    *work.history.lock().unwrap() = vec![
        ConversationEntry::You {
            event_id: EventId(1),
            text: "Look at the build".to_owned(),
            images: Vec::new(),
            at: at(8 * 60 + 41),
        },
        ConversationEntry::Delivered {
            item: feed_item(
                1,
                OutboxKind::Message,
                json!({ "text": "On it." }),
                at(9 * 60 + 14).as_millis(),
            ),
        },
    ];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);
    let lines = state.conversation("work", "api", &when());
    assert!(matches!(
        &lines[..],
        [
            Line::Day(_),
            Line::You { .. },
            Line::Quiet { .. },
            Line::Lead { .. },
            Line::Quiet { .. }
        ]
    ));
    assert!(
        matches!(&lines[2], Line::Quiet { text, toggle: "Why", reasons, .. } if
        text == "Lead ran twice and stayed quiet · 08:55, 09:08" && reasons.is_empty())
    );
    assert!(
        matches!(&lines[4], Line::Quiet { text, .. } if text == "Lead ran and stayed quiet · 14:52")
    );

    state.toggle_quiet("work", RunId(1));
    state.toggle_quiet("work", RunId(4));
    let lines = state.conversation("work", "api", &when());
    let Line::Quiet {
        reasons,
        toggle: "Hide",
        ..
    } = &lines[2]
    else {
        panic!("expanded quiet group");
    };
    assert_eq!(
        reasons
            .iter()
            .map(|reason| (reason.time.as_str(), reason.text.as_str()))
            .collect::<Vec<_>>(),
        [
            ("08:55", "Already handled"),
            ("09:08", "The run ended silently.")
        ]
    );
    assert!(
        matches!(&lines[4], Line::Quiet { reasons, .. } if reasons[0].text == "Stopped to ask you.")
    );
}

#[tokio::test]
async fn running_elapsed_advances_on_home_and_the_task_without_reloading() {
    let work = FakeHub::new("Work", Vec::new());
    let mut running = task(7, TaskStatus::Running, None);
    running.machine = Some("hub".to_owned());
    let started = Timestamp::from_millis(2 * 60_000);
    running.running_since = Some(started);
    *work.tasks.lock().unwrap() = vec![running.clone()];
    *work.task_runs.lock().unwrap() = vec![RunSummary {
        steps: Vec::new(),
        usage: None,
        machine: "hub".to_owned(),
        run: Run {
            trace_id: String::new(),
            failure: None,
            id: RunId(1),
            lane_id: running.task.lane_id,
            session_id: SessionId(1),
            machine_id: MachineId(1),
            lease_epoch: 1,
            agent_id: Some(running.task.agent_id),
            backend: Some(BackendKind::Claude),
            model: None,
            status: RunStatus::Active,
            outcome: None,
            rationale: None,
            error: None,
            started_at: started,
            ended_at: None,
        },
        kept_work: None,
    }];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_task(load_task(&core, "work", TaskId(7)).await);

    let home = state.running()[0].1;
    let detail = state.task("work", TaskId(7)).unwrap();
    for (now, want) in [(2 * 60_000, "less than a minute"), (8 * 60_000, "6 min")] {
        work.now.store(now, Ordering::SeqCst);
        let when = work.when();
        assert_eq!(running_elapsed(home, &when).as_deref(), Some(want));
        assert!(chips(detail, &when).contains(&format!("Running · {want}")));
        assert!(timeline(detail, &when).iter().any(|moment| {
            moment.text == format!("Engineer on hub with claude: working for {want}")
        }));
    }
    work.tasks.lock().unwrap()[0].task.status = TaskStatus::Done;
    {
        let mut runs = work.task_runs.lock().unwrap();
        runs[0].run.status = RunStatus::Committed;
        runs[0].run.ended_at = Some(work.when().now);
    }
    state.apply(refresh(&core).await);
    state.apply_task(load_task(&core, "work", TaskId(7)).await);
    work.now.store(15 * 60_000, Ordering::SeqCst);
    let when = work.when();
    let detail = state.task("work", TaskId(7)).unwrap();
    assert!(state.running().is_empty());
    assert!(chips(detail, &when).contains(&"Done".to_owned()));
    assert!(timeline(detail, &when).iter().any(|moment| {
        moment.text == "Engineer on hub with claude: worked for 6 min, ended quietly"
    }));
}

#[tokio::test]
async fn the_done_column_shows_the_five_most_recent_completions() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().unwrap() = (1..=7)
        .map(|id| {
            let mut task = task(id, TaskStatus::Done, None);
            task.completed_at = Some(Timestamp::from_millis((8 - id) * 60_000));
            task
        })
        .collect();
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);
    let board = state.board("work", "api", &when());
    let done = board.iter().find(|column| column.title == "Done").unwrap();
    assert_eq!(done.count, 7);
    assert_eq!(done.more.as_deref(), Some("2 more…"));
    assert_eq!(
        done.cards
            .iter()
            .map(|card| card.id.get())
            .collect::<Vec<_>>(),
        [1, 2, 3, 4, 5],
    );
    assert_eq!(done.cards[0].meta, "Engineer · 00:07");
}

#[tokio::test]
async fn stage_b_stops_running_lanes_and_sending_a_message_resumes_them() {
    let work = FakeHub::new("Work", Vec::new());
    let at = Timestamp::from_millis(60_000);
    *work.lead.lock().unwrap() = Some(at);
    work.tasks
        .lock()
        .unwrap()
        .push(task(7, TaskStatus::Running, None));
    let stopped_run = Run {
        trace_id: String::new(),
        failure: None,
        id: RunId(1),
        lane_id: LaneId(1),
        session_id: SessionId(1),
        machine_id: MachineId(1),
        lease_epoch: 1,
        agent_id: None,
        backend: None,
        model: None,
        status: RunStatus::Stopped,
        outcome: None,
        rationale: None,
        error: None,
        started_at: at,
        ended_at: Some(at),
    };
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    let id = TaskId(7);
    state.apply_project(load_project(&core, "work", "api").await);
    state.apply_task(load_task(&core, "work", id).await);
    let lead = state.lead_stop("work", "api").unwrap();
    let task_target = state.task_stop("work", id).unwrap();
    assert_eq!(task_target, LaneTarget::Task { task: id });
    for target in [lead, task_target] {
        assert!(state.begin_stop("work", &target));
        assert!(!state.begin_stop("work", &target));
        let result = core.stop(Some("work"), target.clone()).await;
        assert!(result.is_ok());
        state.finish_stop("work", &target, result);
    }
    assert!(state.lead_stop("work", "api").is_none());
    assert!(state.task_stop("work", id).is_none());
    assert!(
        state
            .lead_line("work", "api", &when())
            .unwrap()
            .starts_with("Stopping")
    );

    *work.lead.lock().unwrap() = None;
    work.tasks.lock().unwrap()[0].task.status = TaskStatus::Queued;
    work.lead_runs.lock().unwrap().push(LeadRun {
        latest_step: None,
        usage: None,
        run: stopped_run.clone(),
        sent_message: true,
    });
    work.task_runs.lock().unwrap().push(RunSummary {
        steps: Vec::new(),
        usage: None,
        run: Run {
            lane_id: LaneId(17),
            ..stopped_run
        },
        machine: "hub".to_owned(),
        kept_work: None,
    });
    state.apply_project(load_project(&core, "work", "api").await);
    state.apply_task(load_task(&core, "work", id).await);
    assert_eq!(
        state.lead_line("work", "api", &when()).as_deref(),
        Some("Lead stopped. Send a message to resume.")
    );
    assert!(
        state
            .conversation("work", "api", &when())
            .iter()
            .any(|line| matches!(line, Line::Stopped { .. }))
    );
    let detail = state.task("work", id).unwrap();
    assert!(chips(detail, &when()).contains(&"Stopped".to_owned()));
    assert!(
        timeline(detail, &when())
            .iter()
            .any(|moment| moment.text.contains("stopped by you"))
    );
    assert_eq!(
        state.task_hint("work", id),
        "Send a message to resume this task."
    );

    let message = core
        .send(Some("work"), Some("api"), "Continue")
        .await
        .unwrap();
    state.sent("work", "api", "Continue", message.accepted.event_id, at);
    let message = core
        .send_to_task(Some("work"), "T-0007", "Continue")
        .await
        .unwrap();
    state.sent_to_task("work", id, "Continue", message.accepted.event_id, at);
    state.apply_project(load_project(&core, "work", "api").await);
    state.apply_task(load_task(&core, "work", id).await);
    assert_eq!(state.lead_line("work", "api", &when()), None);
    assert!(!state.task("work", id).unwrap().stopped);
    assert!(work.stopped.lock().unwrap().is_empty());
}

#[tokio::test]
async fn stage_b_pacing_edits_and_held_results_are_scoped_to_each_space() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let next = Timestamp::from_millis(8 * 60 * 60_000);
    *work.held.lock().unwrap() = Some(HeldResults {
        count: 3,
        next,
        latest: next,
    });
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    assert_eq!(
        state.held_lines(&when()),
        ["work · 3 results held until 08:00"]
    );
    state.set_filter(Some("home"));
    assert!(state.held_lines(&when()).is_empty());

    let pacing = core.pacing(Some("work")).await;
    state.apply_pacing("work".to_owned(), pacing);
    assert_eq!(
        state.edit_pacing("work").unwrap(),
        ["Off", "Off", "", "Off"]
    );
    assert!(
        state
            .submit_pacing("work", ["0", "Off", "", "Off"])
            .is_none()
    );
    assert!(
        state
            .submit_pacing("work", ["5", "22:00–08:00", "", "10"])
            .is_none()
    );
    let draft = state
        .submit_pacing("work", ["5", "22:00–08:00", "America/Toronto", "10"])
        .unwrap();
    let saved = core.set_pacing(Some("work"), draft.clone()).await;
    state.finish_pacing("work", saved);
    assert_eq!(state.pacing_editor("work"), None);
    assert_eq!(
        state.pacing_values("work").unwrap(),
        ["5", "22:00–08:00", "America/Toronto", "10"]
    );
    assert_eq!(core.pacing(Some("work")).await.unwrap(), draft);
    assert_eq!(core.pacing(Some("home")).await.unwrap(), Pacing::default());
    assert_eq!(
        parse_pacing(["Off", "Off", "America/Toronto", ""]).unwrap(),
        Pacing::default()
    );
}

#[tokio::test]
async fn stage_b_digest_is_one_entry_on_home_and_in_each_project_conversation() {
    use threadlane_core::client::DigestResult;
    let work = FakeHub::new("Work", Vec::new());
    let mut item = feed_item(1, OutboxKind::Message, json!({"text": "Digest"}), 2_000);
    item.project_name = None;
    item.digest = vec![
        DigestResult {
            id: OutboxId(1),
            project: Some("api".to_owned()),
            text: "Fixed the API".to_owned(),
        },
        DigestResult {
            id: OutboxId(2),
            project: Some("General".to_owned()),
            text: "Reported back".to_owned(),
        },
    ];
    *work.recent.lock().unwrap() = vec![item.clone()];
    *work.history.lock().unwrap() = vec![ConversationEntry::Delivered { item }];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(
        state.recent().len(),
        1,
        "history and Home share one feed position"
    );
    assert!(state.digest(state.recent()[0]).unwrap().results.is_empty());
    assert!(state.conversation("work", "other", &when()).is_empty());
    state.toggle_result("work", 1);
    let home = state.digest(state.recent()[0]).unwrap();
    assert_eq!(
        home.results
            .iter()
            .map(|result| result.project.as_deref())
            .collect::<Vec<_>>(),
        [Some("api"), Some("General")]
    );
    for project in ["api", "General"] {
        let lines = state.conversation("work", project, &when());
        assert!(
            matches!(&lines[..], [Line::Day(_), Line::Digest { digest, .. }] if *digest == home)
        );
    }
}

#[tokio::test]
async fn stage_b_a_dead_delivery_is_shown_once_in_its_own_conversation() {
    let work = FakeHub::new("Work", Vec::new());
    let text = "Delivery of message 3 to client failed: adapter unavailable";
    *work.history.lock().unwrap() = vec![ConversationEntry::DeliveryFailure {
        event_id: EventId(4),
        text: text.to_owned(),
        at: Timestamp::from_millis(3_000),
    }];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    for _ in 0..2 {
        state.apply_project(load_project(&core, "work", "api").await);
    }
    assert!(matches!(&state.conversation("work", "api", &when())[..],
        [Line::Day(_), Line::DeliveryFailure { text: shown, .. }] if shown == text));
    assert!(state.conversation("work", "General", &when()).is_empty());
    assert!(state.conversation("home", "api", &when()).is_empty());
    assert!(state.recent().is_empty());
}

#[tokio::test]
async fn stage_b_composer_lists_every_project_and_restores_each_space_after_restart() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    home.created.lock().unwrap().push(ProjectSummary {
        id: ProjectId(3),
        name: "garden".to_owned(),
        is_general: false,
        paused: false,
        mode_ceiling: None,
        archived: false,
        reference_links: Vec::new(),
    });
    let (dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    state.apply(refresh(&core).await);
    state.set_filter(Some("home"));
    assert_eq!(state.target(), Some(("home", "General")));
    assert_eq!(
        state.targets(),
        [
            ("work", "api"),
            ("work", "General"),
            ("home", "api"),
            ("home", "General"),
            ("home", "garden")
        ]
    );
    state.set_target("home", "garden");
    state.set_target("work", "api");
    state.set_notifications(true, false).unwrap();
    state.set_filter(Some("home"));
    assert_eq!(state.target(), Some(("home", "garden")));
    home.projects_fail.store(true, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    assert!(state.targets().contains(&("home", "garden")));
    assert!(matches!(
        state.space("home").unwrap().gap(Part::Projects),
        Some(Gap::Failed(_))
    ));
    home.projects_fail.store(false, Ordering::SeqCst);

    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    state.apply(refresh(&core).await);
    assert!(
        !state.notifications().decisions,
        "writing one setting preserves the other"
    );
    assert_eq!(state.target(), Some(("work", "api")));
    state.set_filter(Some("home"));
    assert_eq!(state.target(), Some(("home", "garden")));
}

#[tokio::test]
async fn stage_b_lead_mode_obeys_the_ceiling_and_agent_placement_uses_backend_probes() {
    use threadlane_core::backend::{Probe, encode_backends};

    let work = FakeHub::new("Work", Vec::new());
    work.bindings.lock().unwrap().push(BindingSummary {
        agent: "Lead".to_owned(),
        role: "lead".to_owned(),
        mode: Some(Mode::Autonomous),
        is_lead: true,
        max_parallel: 1,
        overrides: Default::default(),
    });
    let mut local = machine(1, MachineStatus::Online);
    local.backends = encode_backends(&[(
        BackendKind::Claude,
        Probe {
            installed: true,
            version: None,
            logged_in: true,
            account_label: None,
            usage: Vec::new(),
        },
    )]);
    work.machines.lock().unwrap().push(local);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(state.lead_mode("work", "api"), Some(Mode::Assisted));

    let mut agent = Agent {
        id: AgentId(1),
        name: "Lead".to_owned(),
        role: "lead".to_owned(),
        instructions: String::new(),
        backends: vec![BackendKind::Claude],
        models: json!({}),
        tools: json!({}),
        skills: Vec::new(),
        playbooks: Vec::new(),
        requirements: json!({}),
    };
    assert_eq!(
        state.agent_runs_on("work", &agent).as_deref(),
        Some("Runs on machine-1")
    );
    agent.backends = vec![BackendKind::Codex];
    assert_eq!(
        state.agent_runs_on("work", &agent).as_deref(),
        Some("No online machine has a usable backend.")
    );
}

#[tokio::test]
async fn dreaming_card_applies_project_settings_versions_and_findings() {
    use threadlane_core::client::{DreamChange, DreamSummary, MemoryFinding};

    let work = FakeHub::new("Work", vec![]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    let when = work.when();
    assert!(state.dreaming_card("work", "api", &when).disabled);

    work.dreaming
        .lock()
        .unwrap()
        .entry("api".into())
        .or_default()
        .last = Some(DreamSummary {
        at: Timestamp::from_millis(120_000),
        changes: vec![DreamChange {
            path: "project/notes/obsolete.md".into(),
            version: 2,
            deleted: true,
        }],
    });
    work.findings
        .lock()
        .unwrap()
        .push(MemoryFinding::MissingTask {
            note: "project/notes/guide.md".into(),
            task: TaskId(999),
        });
    let stale = load_dreaming(&core, "work", "api", 0).await;
    state.apply_dreaming(load_dreaming(&core, "work", "api", 0).await);
    let card = state.dreaming_card("work", "api", &when);
    assert!(!card.enabled && !card.disabled);
    assert_eq!(card.last, ["Last dream · 00:02"]);
    assert_eq!(card.changes[0].path, "project/notes/obsolete.md");
    assert_eq!(card.changes[0].version, 2);
    assert!(card.changes[0].deleted);
    assert!(card.findings[0].contains("T-0999"));

    let on = state
        .dreaming_request(
            "work",
            "api",
            DreamingAction::Toggle(true),
            "America/Toronto",
        )
        .unwrap()
        .unwrap();
    assert!(state.dreaming_card("work", "api", &when).disabled);
    assert!(
        state
            .dreaming_request("work", "api", DreamingAction::Toggle(false), "UTC")
            .unwrap()
            .is_none()
    );
    let saved = change_dreaming(&core, "work", on).await;
    state.dreaming_saved("work", "api", saved);
    state.apply_dreaming(stale);
    let card = state.dreaming_card("work", "api", &when);
    assert!(card.enabled && card.cadence.contains("02:00 America/Toronto"));
    assert!(!state.dreaming_card("work", "General", &when).enabled);
    assert!(
        state
            .dreaming_request("work", "api", DreamingAction::Cadence("every 0h"), "UTC")
            .is_err()
    );
    let cadence = state
        .dreaming_request("work", "api", DreamingAction::Cadence("every 6h"), "UTC")
        .unwrap()
        .unwrap();
    state.dreaming_saved("work", "api", change_dreaming(&core, "work", cadence).await);
    assert_eq!(
        state.dreaming_card("work", "api", &when).cadence,
        "Every 6 h"
    );

    let off = state
        .dreaming_request("work", "api", DreamingAction::Toggle(false), "UTC")
        .unwrap()
        .unwrap();
    state.dreaming_saved("work", "api", change_dreaming(&core, "work", off).await);
    assert!(!state.dreaming_card("work", "api", &when).enabled);
    let again = state
        .dreaming_request("work", "api", DreamingAction::Toggle(true), "UTC")
        .unwrap()
        .unwrap();
    state.dreaming_saved("work", "api", change_dreaming(&core, "work", again).await);
    assert_eq!(
        state.dreaming_card("work", "api", &when).cadence,
        "Every 6 h"
    );
}

#[tokio::test]
async fn metrics_cards_show_each_hubs_snapshot_and_its_own_error() {
    let work = FakeHub::new("Work", vec![]);
    let home = FakeHub::new("Home", vec![]);
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    let when = work.when();
    assert_eq!(state.metrics_rows("work", &when), Err("Loading metrics…"));
    *work.metrics.lock().unwrap() = Some(serde_json::from_value(json!({
        "at": 0, "lane_lag_ms": {"1": 53, "2": 22}, "queue_depth": {"api": 3},
        "run_duration": {"count": 1, "mean_ms": 12.0, "max_ms": 12},
        "account_cooldowns": {}, "account_wait_ms": 83, "dead_events": 2,
        "timer_lateness": {"count": 2, "mean_ms": 24_520.0, "max_ms": 7_200_000},
        "outbox_lag_ms": 125_000, "messages_per_day": {"2026-01-01": 4},
        "silent_run_ratio": 0.25, "decisions_per_day": 5,
        "answer_latency": {"count": 0, "mean_ms": null, "max_ms": null}, "standing_rules_created": 1,
        "review_outcomes": [
            {"agent": "Iris", "backend": "claude", "model": "opus", "reviewed": 4,
             "approved": 3, "first_reviews": 2, "first_pass": 1},
            {"agent": "Rex", "backend": "codex", "model": null, "reviewed": 1,
             "approved": 1, "first_reviews": 1, "first_pass": 1}
        ]
    })).unwrap());
    for space in ["work", "home"] {
        state.apply_metrics(space.to_owned(), load_metrics(&core, space).await);
    }
    let rows: BTreeMap<_, _> = state
        .metrics_rows("work", &when)
        .unwrap()
        .into_iter()
        .collect();
    assert_eq!(rows["Project queues"], "api 3");
    assert_eq!(rows["Oldest pending event"], "53 ms");
    assert_eq!(rows["Outbox lag"], "2 min");
    assert_eq!(rows["Delivery health"], "Unavailable on this hub");
    assert_eq!(
        rows["Run duration"],
        "12 ms avg · 12 ms max · 1 observation"
    );
    assert_eq!(
        rows["Timer lateness"],
        "24.5 s avg · 2 h 0 min max · 2 observations"
    );
    assert_eq!(rows["Decisions in 24 hours"], "5 by you · 0 automatic");
    assert_eq!(rows["Silent runs"], "25%");
    assert_eq!(
        rows["Review outcomes"],
        "Iris on claude opus: 3 of 4 approved, 1 of 2 tasks first time · \
         Rex on codex: 1 of 1 approved, 1 of 1 task first time"
    );
    assert!(
        state
            .metrics_rows("home", &when)
            .unwrap_err()
            .contains("metrics unavailable")
    );
    let mut current = work.metrics.lock().unwrap().clone().unwrap();
    current.delivery_health = Some(threadlane_core::client::DeliveryHealth {
        held: 0,
        next_hold_check: None,
        retrying: 1,
        next_retry: Some(current.at),
        failed_created_in_last_week: 2,
    });
    *work.metrics.lock().unwrap() = Some(current);
    state.apply_metrics("work".to_owned(), load_metrics(&core, "work").await);
    let rows: BTreeMap<_, _> = state
        .metrics_rows("work", &when)
        .unwrap()
        .into_iter()
        .collect();
    assert_eq!(
        rows["Delivery health"],
        "0 held; 1 retrying · retry due; 2 permanently failed (created in the past 7 days)"
    );
}

#[test]
fn the_selected_space_round_trips_and_falls_back_to_the_first() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join(SETTINGS_FILE), r#"{"appearance":"dark"}"#).unwrap();
    let mut state = AppState::paired(["dev", "ops"]);
    state.set_client_dir(dir.path().to_owned());
    assert_eq!(
        state.selected_space().map(|space| space.name.as_str()),
        Some("dev")
    );
    state.select_space("ops");

    let mut reloaded = AppState::paired(["dev", "ops"]);
    reloaded.set_client_dir(dir.path().to_owned());
    assert_eq!(
        reloaded.selected_space().map(|space| space.name.as_str()),
        Some("ops")
    );
    assert_eq!(reloaded.appearance(), Appearance::Dark);

    // A saved space that is no longer paired shows the first one.
    let mut unpaired = AppState::paired(["dev"]);
    unpaired.set_client_dir(dir.path().to_owned());
    assert_eq!(
        unpaired.selected_space().map(|space| space.name.as_str()),
        Some("dev")
    );
}

#[test]
fn shell_layout_preferences_round_trip_in_desktop_settings() {
    let dir = tempfile::tempdir().unwrap();
    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    assert!(!state.sidebar_collapsed());
    assert_eq!(state.sidebar_width(), None);
    assert_eq!(state.window_size(), None);

    state.set_sidebar_collapsed(true);
    state.set_sidebar_width(264.4);
    state.set_window_size(1280.2, 820.6);

    let mut reloaded = AppState::default();
    reloaded.set_client_dir(dir.path().to_owned());
    assert!(reloaded.sidebar_collapsed());
    assert_eq!(reloaded.sidebar_width(), Some(264.0));
    assert_eq!(reloaded.window_size(), Some((1280.0, 821.0)));
}

#[test]
fn desktop_appearance_round_trips_with_existing_preferences() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(SETTINGS_FILE);
    std::fs::write(
        &path,
        r#"{"notifications":{"decisions":false},"last_projects":{"work":"general"}}"#,
    )
    .unwrap();
    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    assert_eq!(state.appearance(), Appearance::System);

    for chosen in [Appearance::Dark, Appearance::Light, Appearance::System] {
        state.set_appearance(chosen).unwrap();
        let mut reloaded = AppState::default();
        reloaded.set_client_dir(dir.path().to_owned());
        assert_eq!(reloaded.appearance(), chosen);
        assert!(!reloaded.notifications().decisions);
        assert_eq!(
            reloaded.last_targets.get("work").map(String::as_str),
            Some("general")
        );
    }

    std::fs::write(&path, r#"{"appearance":"unknown"}"#).unwrap();
    state.set_client_dir(dir.path().to_owned());
    assert_eq!(state.appearance(), Appearance::System);
}

#[tokio::test]
async fn decision_keys_step_through_home_and_only_the_open_project() {
    let mut general = decision(2, 2_000);
    general.project_id = ProjectId(2);
    let hub = FakeHub::new(
        "Work",
        vec![decision(3, 3_000), general, decision(1, 1_000)],
    );
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let current = |state: &AppState| state.current_decision().map(|row| row.decision.id);
    state.set_decision_scope(DecisionScope::Home);
    assert_eq!(current(&state), Some(DecisionId(1)));
    assert_eq!(
        state.decision_command(DecisionCommand::Next, false),
        Some(DecisionEffect::Scroll)
    );
    assert_eq!(current(&state), Some(DecisionId(2)));
    state.decision_command(DecisionCommand::Previous, false);
    assert_eq!(current(&state), Some(DecisionId(1)));

    state.set_decision_scope(DecisionScope::Project("work".into(), "api".into()));
    assert_eq!(current(&state), Some(DecisionId(1)));
    state.decision_command(DecisionCommand::Next, false);
    assert_eq!(current(&state), Some(DecisionId(3)));
    state.decision_command(DecisionCommand::Previous, false);
    assert_eq!(current(&state), Some(DecisionId(1)));
    state.clear_current_decision();
    assert_eq!(current(&state), None);
    assert_eq!(
        state.decision_command(DecisionCommand::Pick(0), false),
        None
    );
    state.decision_command(DecisionCommand::Next, false);
    assert_eq!(current(&state), Some(DecisionId(1)));

    let key = |id| DecisionKey {
        space: "work".into(),
        id: DecisionId(id),
    };
    state.select_decision(key(3));
    assert_eq!(current(&state), Some(DecisionId(3)));
    state.select_decision(key(2));
    assert_eq!(current(&state), Some(DecisionId(3)));

    state.set_decision_scope(DecisionScope::None);
    state.select_decision(key(3));
    assert_eq!(
        state.decision_command(DecisionCommand::Pick(0), false),
        None
    );
}

#[tokio::test]
async fn decision_number_answers_current_and_keeps_its_record_in_conversation() {
    let hub = FakeHub::new("Work", vec![decision(1, 1_000), decision(2, 2_000)]);
    hub.now.store(5 * 60_000, Ordering::SeqCst);
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.set_decision_scope(DecisionScope::Project("work".into(), "api".into()));
    let Some(DecisionEffect::Answer(choice)) =
        state.decision_command(DecisionCommand::Pick(1), false)
    else {
        panic!("the tier 2 tool answers immediately")
    };
    assert_eq!(choice.key.id, DecisionId(1));
    assert_eq!(choice.option, "decline");
    assert!(state.begin_decision_answer(choice.key.clone()));
    assert_eq!(
        state.decision_command(DecisionCommand::Pick(0), false),
        None
    );
    let answer = core
        .answer(
            Some(&choice.key.space),
            &choice.key.id.to_string(),
            &choice.option,
            Some("Try again tomorrow"),
        )
        .await
        .expect("answer");
    state.finish_decision_answer(&choice.key);
    state.answered(&answer);

    assert_eq!(state.current_decision().unwrap().decision.id, DecisionId(2));
    assert_eq!(state.needs_you().count(), 1);
    let lines: Vec<_> = state
        .conversation("work", "api", &when())
        .into_iter()
        .filter_map(|line| match line {
            Line::Decision {
                card,
                pending,
                time,
            } => Some((card, pending, time)),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 2);
    let (card, pending, time) = &lines[0];
    assert!(!pending);
    let shown = state
        .present_feed_decision("work", "api", card, time, &when())
        .unwrap();
    assert_eq!(shown.options, ["approve", "decline"]);
    assert_eq!(shown.contents.recommended, Some(0));
    assert!(!shown.current && !shown.show_note && shown.always.is_none());
    assert_eq!(
        shown.record,
        Some(DecisionRecord {
            status: "Answered · 00:05".into(),
            chosen: Some(1),
            note: Some("Try again tomorrow".into()),
        })
    );
}

#[tokio::test]
async fn a_long_question_splits_into_a_title_and_a_six_line_body_and_a_short_one_stays_whole() {
    let mut long = decision(1, 1_000);
    long.kind = DecisionKind::Input;
    long.tool = "ask_user".into();
    long.question = "Which of these should the team take on next? I read the progress files \
        and the dogfood log, and these are the open threads that are worth a task.\n\n\
        1. Deliver a lead's final text: findings 24 and 8.\n2. Fix the sidebar rows."
        .into();
    let hub = FakeHub::new("Work", vec![long, decision(2, 2_000)]);
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let shown: Vec<_> = state
        .queue()
        .iter()
        .map(|queued| state.present_decision(queued, "api", &when()))
        .collect();
    assert_eq!(
        shown[0].question,
        "Which of these should the team take on next?"
    );
    assert_eq!(
        shown[0].body.as_deref(),
        Some(
            "I read the progress files and the dogfood log, and these are the open threads \
             that are worth a task.\n\n1. Deliver a lead's final text: findings 24 and 8.\n\
             2. Fix the sidebar rows."
        )
    );
    assert_eq!(shown[1].question, "Question 2?");
    assert_eq!(shown[1].body, None);
    assert_eq!(
        ProseLimit::Question.disclosure(false, true),
        (Some(6), Some("Show more"))
    );
    assert_eq!(
        question_parts("Pick one:\n- a\n- b"),
        ("Pick one:".to_owned(), Some("- a\n- b".to_owned()))
    );
}

#[tokio::test]
async fn decision_shortcuts_yield_to_fields_and_enter_only_submits_a_question_note() {
    let mut question = decision(2, 2_000);
    question.kind = DecisionKind::Input;
    question.tool = "ask_user".into();
    let mut no_recommendation = question.clone();
    no_recommendation.id = DecisionId(3);
    no_recommendation.recommended = None;
    let hub = FakeHub::new(
        "Work",
        vec![decision(1, 1_000), question, no_recommendation],
    );
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.set_decision_scope(DecisionScope::Home);
    let approval = DecisionKey::from(state.current_decision().unwrap());
    for command in [
        DecisionCommand::Next,
        DecisionCommand::Previous,
        DecisionCommand::Pick(0),
        DecisionCommand::Reply,
    ] {
        assert_eq!(state.decision_command(command, true), None);
    }
    assert!(!state.shows_decision_note(state.current_decision().unwrap()));
    assert_eq!(
        state.decision_command(DecisionCommand::Reply, false),
        Some(DecisionEffect::FocusNote(approval.clone()))
    );
    assert!(state.shows_decision_note(state.current_decision().unwrap()));
    assert_eq!(state.decision_note_enter(&approval, "do this"), None);
    state.decision_command(DecisionCommand::Next, false);
    let question = state.current_decision().unwrap();
    assert!(state.shows_decision_note(question));
    let key = DecisionKey::from(question);
    assert_eq!(state.decision_note_enter(&key, "   "), None);
    let choice = state.decision_note_enter(&key, "do this").unwrap();
    assert_eq!(choice.option, "approve");
    let answer = core
        .answer(
            Some("work"),
            &key.id.to_string(),
            &choice.option,
            Some("do this"),
        )
        .await
        .unwrap();
    state.answered(&answer);
    let key = DecisionKey::from(state.current_decision().unwrap());
    assert_eq!(state.decision_note_enter(&key, "do this"), None);
}

#[tokio::test]
async fn decision_merge_number_requires_confirmation_of_the_exact_option() {
    let mut merge = decision(1, 1_000);
    merge.tool = threadlane_core::forge::MERGE.to_owned();
    let hub = FakeHub::new("Work", vec![merge]);
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.set_decision_scope(DecisionScope::Home);

    let Some(DecisionEffect::Confirm(shown)) =
        state.decision_command(DecisionCommand::Pick(0), false)
    else {
        panic!("merge needs a separate confirmation")
    };
    assert_eq!(
        state.decision_command(DecisionCommand::Pick(1), false),
        None
    );
    assert_eq!(hub.decisions.lock().unwrap().len(), 1);
    state.cancel_decision_confirmation();
    assert_eq!(state.confirm_decision(&shown), None);

    assert_eq!(
        state.decision_command(DecisionCommand::Pick(0), false),
        Some(DecisionEffect::Confirm(shown.clone()))
    );
    let choice = state.confirm_decision(&shown).unwrap();
    assert_eq!(choice, shown);
    let answer = core
        .answer(Some("work"), "D-0001", &choice.option, None)
        .await
        .unwrap();
    state.answered(&answer);
    assert!(state.current_decision().is_none());
}

#[tokio::test]
async fn decision_history_recovers_an_answer_from_its_feed_trace() {
    let mut proposal = decision(1, 1_000);
    proposal.kind = DecisionKind::Proposal;
    proposal.status = DecisionStatus::Answered;
    proposal.trace_id = Some("trace-1".into());
    proposal.answer = Some(json!({"option": 0, "note": "Ship Tuesday", "answered_at": 120_000}));
    proposal.proposed_by = Some("Engineer".into());
    let mut item = feed_item(
        1,
        OutboxKind::Decision,
        json!({"decision":"D-0001", "question":"Start?", "kind":"proposal"}),
        1_000,
    );
    item.message.trace_id = proposal.trace_id.clone();
    item.message.decision_id = Some(proposal.id);
    let hub = FakeHub::new("Work", Vec::new());
    hub.history
        .lock()
        .unwrap()
        .push(ConversationEntry::Delivered { item });
    hub.traced_decisions.lock().unwrap().push(proposal);
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    let shown = state
        .conversation("work", "api", &when())
        .into_iter()
        .find_map(|line| {
            if let Line::Decision { card, time, .. } = line {
                state.present_feed_decision("work", "api", &card, &time, &when())
            } else {
                None
            }
        })
        .unwrap();
    assert!(shown.contents.dashed);
    assert!(
        shown
            .contents
            .context
            .unwrap()
            .starts_with("You did not ask for this.")
    );
    assert!(shown.origin.contains("Engineer"));
    assert_eq!(
        shown.record,
        Some(DecisionRecord {
            status: "Answered · 00:02".into(),
            chosen: Some(0),
            note: Some("Ship Tuesday".into()),
        })
    );
}

#[test]
fn stage_three_references_preserve_code_explicit_links_and_render_html_literally() {
    let text = "Open **T-0001**, D-0012 and https://example.test/pull/4. `T-0002`";
    let references = segments(text)
        .into_iter()
        .filter_map(|segment| match segment {
            Segment::Link(label, target) => Some((label, target)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        references,
        [
            ("T-0001", Reference::Task(TaskId(1))),
            ("D-0012", Reference::Decision(DecisionId(12))),
            (
                "https://example.test/pull/4",
                Reference::Web("https://example.test/pull/4")
            ),
        ]
    );
    assert_eq!(
        markdown_source(text),
        "Open **[T-0001](threadlane:T-0001)**, [D-0012](threadlane:D-0012) and https://example.test/pull/4. `T-0002`"
    );
    let code = "# Heading
```rust
let v = \"D-0001 <div>\";
```

~~~sh
T-0002
~~~

``the ` T-0003 id``";
    assert_eq!(markdown_source(code), code);
    assert_eq!(
        markdown_source("[T-0001](https://example.test) <strong>x</strong>"),
        "[T-0001](https://example.test) &lt;strong>x&lt;/strong>"
    );
    assert_eq!(
        markdown_source("préT-0001 T-0002_suffix T-0000"),
        "préT-0001 T-0002_suffix T-0000"
    );
    assert_eq!(
        Reference::from_link("threadlane:D-0012"),
        Some(Reference::Decision(DecisionId(12)))
    );
    assert_eq!(
        markdown_source("`unclosed\n\n<div>\n\nthen `"),
        "`unclosed\n\n&lt;div>\n\nthen `",
    );
    assert_eq!(Reference::from_link("file:///tmp/file"), None);
    assert_eq!(Reference::from_link("javascript:alert(1)"), None);
}

#[test]
fn bare_github_references_link_only_outside_words_code_and_urls() {
    let text = "Fix #565 (#572) **#1**, skip abc#5, foo_#6, foo-#7, #, #0, #05, #5abc, \
                ##565, &#33;, foo/#5, \\#5, `#565`, # Heading, https://example.test/page#565, \
                <https://example.test/page#566>, and [see #567](https://example.test/page#568).";
    let references = segments(text)
        .into_iter()
        .filter_map(|segment| match segment {
            Segment::Link(label, target) => Some((label, target)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        references,
        [
            ("#565", Reference::Github(None, 565)),
            ("#572", Reference::Github(None, 572)),
            ("#1", Reference::Github(None, 1)),
            (
                "https://example.test/page#565",
                Reference::Web("https://example.test/page#565")
            ),
            (
                "<https://example.test/page#566>",
                Reference::Web("https://example.test/page#566")
            ),
        ]
    );

    let https_repo = github_repository("https://github.com/Wheregmis/Threadlane.git").unwrap();
    let ssh_repo = github_repository("git@github.com:wheregmis/threadlane.git").unwrap();
    let ssh_url_repo = github_repository("ssh://git@github.com/wheregmis/threadlane").unwrap();
    assert_eq!(https_repo, "wheregmis/threadlane");
    assert_eq!(ssh_repo, "wheregmis/threadlane");
    assert_eq!(ssh_url_repo, "wheregmis/threadlane");
    assert_eq!(
        github_repository("https://gitlab.com/acme/widgets.git"),
        None
    );
    assert_eq!(github_repository("/srv/git/notes"), None);

    assert_eq!(
        markdown_source_for(
            "See #565, \\#5, abc#5, #, and https://example.test/page#565.",
            None,
            Some(&https_repo),
        ),
        "See [#565](https://github.com/wheregmis/threadlane/pull/565), \\#5, abc#5, #, and https://example.test/page#565."
    );
    assert_eq!(
        markdown_source_for("See #565.", None, Some(&ssh_repo)),
        "See [#565](https://github.com/wheregmis/threadlane/pull/565)."
    );
    // Without a GitHub remote, `#N` stays plain text.
    assert_eq!(markdown_source_for("See #565.", None, None), "See #565.");
    assert_eq!(markdown_source("See #565."), "See #565.");

    assert_eq!(
        Reference::from_link("threadlane:#565"),
        Some(Reference::Github(None, 565))
    );
    assert_eq!(Reference::from_link("threadlane:#"), None);
    assert_eq!(Reference::from_link("threadlane:#0"), None);
}

#[tokio::test]
async fn project_github_repository_links_bare_numbers_only_when_unambiguous() {
    let hub = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    // No repositories yet -> None.
    assert_eq!(state.github_repository("work", "api"), None);

    // Non-GitHub remotes only -> None.
    state.apply_repositories(
        "work",
        "api",
        Ok(vec![
            Repository {
                id: RepositoryId(1),
                project_id: ProjectId(1),
                name: "local".into(),
                remote_url: "/srv/git/local".into(),
                default_branch: "main".into(),
                protected_branches: Vec::new(),
            },
            Repository {
                id: RepositoryId(2),
                project_id: ProjectId(1),
                name: "gitlab".into(),
                remote_url: "git@gitlab.com:acme/docs.git".into(),
                default_branch: "main".into(),
                protected_branches: Vec::new(),
            },
        ]),
    );
    assert_eq!(state.github_repository("work", "api"), None);

    // Two GitHub repositories: a bare `#N` is ambiguous without context.
    state.apply_repositories(
        "work",
        "api",
        Ok(vec![
            Repository {
                id: RepositoryId(1),
                project_id: ProjectId(1),
                name: "local".into(),
                remote_url: "/srv/git/local".into(),
                default_branch: "main".into(),
                protected_branches: Vec::new(),
            },
            Repository {
                id: RepositoryId(2),
                project_id: ProjectId(1),
                name: "ssh".into(),
                remote_url: "git@github.com:Acme/Widgets.git".into(),
                default_branch: "main".into(),
                protected_branches: Vec::new(),
            },
            Repository {
                id: RepositoryId(3),
                project_id: ProjectId(1),
                name: "https".into(),
                remote_url: "https://github.com/acme/other.git".into(),
                default_branch: "main".into(),
                protected_branches: Vec::new(),
            },
        ]),
    );
    assert_eq!(state.github_repository("work", "api"), None);
    assert_eq!(
        markdown_source_for("See #1.", None, None),
        "See #1.",
        "multi-repo without context stays plain text"
    );

    // A task's attached repository is the context, skipping non-GitHub ones.
    let task_repo =
        state.github_repository_among("work", "api", Some(&[RepositoryId(1), RepositoryId(3)]));
    assert_eq!(task_repo.as_deref(), Some("acme/other"));
    assert_eq!(
        markdown_source_for("See #1.", None, task_repo.as_deref()),
        "See [#1](https://github.com/acme/other/pull/1)."
    );
    assert_eq!(
        state.github_repository_among("work", "api", Some(&[RepositoryId(2), RepositoryId(3)])),
        None
    );

    // A single GitHub repository, among non-GitHub ones, is unambiguous.
    state.apply_repositories(
        "work",
        "api",
        Ok(vec![
            Repository {
                id: RepositoryId(1),
                project_id: ProjectId(1),
                name: "local".into(),
                remote_url: "/srv/git/local".into(),
                default_branch: "main".into(),
                protected_branches: Vec::new(),
            },
            Repository {
                id: RepositoryId(2),
                project_id: ProjectId(1),
                name: "ssh".into(),
                remote_url: "git@github.com:Acme/Widgets.git".into(),
                default_branch: "main".into(),
                protected_branches: Vec::new(),
            },
        ]),
    );
    assert_eq!(
        state.github_repository("work", "api").as_deref(),
        Some("acme/widgets")
    );
    // A task with no repositories has no context, not the project's only one.
    assert_eq!(
        state.github_repository_among("work", "api", Some(&[])),
        None
    );
}

#[test]
fn qualified_github_references_link_to_their_own_repository() {
    let text = "See acme/other#7, wheregmis/threadlane#565. Skip a/b/c#1, x.acme/b#2, \
                acme/b#05, acme/b#7x, `acme/b#9`, and https://github.com/acme/web/issues/3.";
    let references = segments(text)
        .into_iter()
        .filter_map(|segment| match segment {
            Segment::Link(label, target) => Some((label, target)),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        references,
        [
            ("acme/other#7", Reference::Github(Some("acme/other"), 7)),
            (
                "wheregmis/threadlane#565",
                Reference::Github(Some("wheregmis/threadlane"), 565)
            ),
            (
                "https://github.com/acme/web/issues/3",
                Reference::Web("https://github.com/acme/web/issues/3")
            ),
        ]
    );
    // Qualified and URL references ignore the context's repository; bare ones use it.
    for context in [None, Some("acme/widgets")] {
        assert_eq!(
            markdown_source_for(
                "acme/other#7 and https://github.com/acme/web/pull/3",
                None,
                context
            ),
            "[acme/other#7](https://github.com/acme/other/pull/7) and https://github.com/acme/web/pull/3"
        );
    }
    assert_eq!(
        markdown_source_for("#7 and acme/other#7", None, Some("acme/widgets")),
        "[#7](https://github.com/acme/widgets/pull/7) and [acme/other#7](https://github.com/acme/other/pull/7)"
    );
}

#[test]
fn switching_spaces_keeps_drafts_and_failed_sends_with_their_original_chat() {
    let mut state = AppState::default();
    let work = Destination::Lead("work".into(), "General".into());
    let home = Destination::Lead("home".into(), "General".into());
    let at = Timestamp::from_millis(2_000);
    state.edit_draft(&work, "Work plan");
    let first = state.request_send(work.clone(), at).held.unwrap();

    assert!(state.draft(&home).is_empty());
    assert!(state.held_seconds(&home).is_none());
    assert!(!state.undo_send(&home));
    state.edit_draft(&home, "Home plan");
    let send = state.request_send(home.clone(), at).flushed.unwrap();
    assert_eq!(send.id, first);
    state.finish_send(
        send,
        Err(ClientError::Unreachable {
            space: "work".into(),
            reason: "offline".into(),
        }),
    );
    assert_eq!(state.draft(&work), "Work plan");
    assert!(state.send_error(&work).is_some());
    assert_eq!(state.draft(&home), "Home plan");
    assert!(state.send_error(&home).is_none());
    assert_eq!(state.held_seconds(&home), Some(3));
}

#[tokio::test]
async fn stage_three_hold_undo_flush_and_confirmation_use_the_original_recipient() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let to = Destination::Lead("work".into(), "api".into());
    let at = Timestamp::from_millis(2_000);

    assert!(sends_on_enter(false, false));
    assert!(!sends_on_enter(false, true));
    assert!(sends_on_enter(true, false));
    assert!(sends_on_enter(true, true));
    state.edit_draft(&to, "  \n ");
    assert!(!state.is_send_enabled(&to));
    assert!(state.request_send(to.clone(), at).held.is_none());

    state.edit_draft(&to, "Write the docs");
    let hold = state.request_send(to.clone(), at).held.unwrap();
    assert_eq!(state.held_seconds(&to), Some(3));
    assert!(
        matches!(state.conversation("work", "api", &when()).as_slice(),
        [Line::Day(_), Line::Sending { text, .. }] if text == "Write the docs")
    );
    assert!(state.tick_send(hold).is_none());
    assert_eq!(state.held_seconds(&to), Some(2));
    assert!(state.undo_send(&to));
    assert_eq!(state.draft(&to), "Write the docs");
    assert!(state.tick_send(hold).is_none());
    assert!(state.conversation("work", "api", &when()).is_empty());

    let hold = state.request_send(to.clone(), at).held.unwrap();
    let second = state.request_send(to.clone(), at);
    assert!(
        second.held.is_none(),
        "repeating Send expedites the existing draft"
    );
    let flushed = second.flushed.unwrap();
    assert_eq!(flushed.id, hold);
    assert_eq!(flushed.destination, to);
    assert!(state.tick_send(hold).is_none());
    assert!(state.is_sending(&to));
    assert_eq!(state.draft(&to), "Write the docs");

    let result = flushed.deliver(&core).await;
    let event_id = result.as_ref().unwrap().accepted.event_id;
    work.history.lock().unwrap().push(ConversationEntry::You {
        event_id,
        text: flushed.text.clone(),
        images: Vec::new(),
        at,
    });
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(
        said(&state.conversation("work", "api", &when())),
        ["-- Today", "sending: Write the docs"]
    );
    state.finish_send(flushed, result);
    state.apply_project(load_project(&core, "work", "api").await);
    assert_eq!(
        said(&state.conversation("work", "api", &when())),
        ["-- Today", "you: Write the docs"]
    );
    assert_eq!(state.draft(&to), "");
    assert!(!state.is_sending(&to));
}

#[tokio::test]
async fn lost_send_acknowledgement_retries_the_same_lead_and_task_message() {
    let (work, _dir, core, mut state, lead) = mention_space().await;
    let task_id = TaskId(1);
    work.tasks
        .lock()
        .unwrap()
        .push(task(1, TaskStatus::Running, None));
    state.apply_task(load_task(&core, "work", task_id).await);
    let task_destination = Destination::Task("work".into(), task_id);
    let text = "Confirm the result";
    let at = Timestamp::from_millis(5_000);

    for (index, destination) in [lead, task_destination].into_iter().enumerate() {
        let prior = (index * 2) as i64;
        state.edit_draft(&destination, text);
        let first = state
            .request_send(destination.clone(), at)
            .immediate
            .unwrap();
        work.drop_next_send_ack.store(true, Ordering::SeqCst);
        let failure = first.deliver(&core).await;
        assert!(matches!(failure, Err(ClientError::Unreachable { .. })));
        state.finish_send(first, failure);
        assert_eq!(work.sent_count.load(Ordering::SeqCst), prior + 1);
        assert_eq!(state.draft(&destination), text);
        assert!(state.send_error(&destination).is_some());

        let retry = state
            .request_send(destination.clone(), at)
            .immediate
            .unwrap();
        let result = retry.deliver(&core).await;
        let receipt = &result.as_ref().unwrap().accepted;
        assert!(receipt.duplicate);
        assert_eq!(receipt.event_id, EventId(99 + prior));
        state.finish_send(retry, result);
        assert_eq!(work.sent_count.load(Ordering::SeqCst), prior + 1);
        assert_eq!(state.draft(&destination), "");
        assert!(state.send_error(&destination).is_none());
        assert!(!state.is_sending(&destination));
        match destination {
            Destination::Lead(..) => assert_eq!(
                said(&state.conversation("work", "api", &when())),
                ["-- Today", "you: Confirm the result"]
            ),
            Destination::Task(..) => assert_eq!(
                state.tasks[&("work".into(), task_id)]
                    .messages.iter()
                    .filter(|entry| matches!(entry, ConversationEntry::You { text: body, .. } if body == text))
                    .count(),
                1
            ),
        }

        state.edit_draft(&destination, text);
        let fresh = state
            .request_send(destination.clone(), at)
            .immediate
            .unwrap();
        let result = fresh.deliver(&core).await;
        assert!(!result.as_ref().unwrap().accepted.duplicate);
        state.finish_send(fresh, result);
        assert_eq!(work.sent_count.load(Ordering::SeqCst), prior + 2);
    }
}

#[tokio::test]
async fn editing_a_failed_submission_and_retyping_the_same_text_is_a_new_send() {
    let (work, _dir, core, mut state, destination) = mention_space().await;
    state.edit_draft(&destination, "Original");
    let at = Timestamp::from_millis(5_000);
    let first = state
        .request_send(destination.clone(), at)
        .immediate
        .unwrap();
    work.drop_next_send_ack.store(true, Ordering::SeqCst);
    let result = first.deliver(&core).await;
    assert!(result.is_err());
    state.finish_send(first, result);

    state.edit_draft(&destination, "");
    state.edit_draft(&destination, "Original");
    let second = state
        .request_send(destination.clone(), at)
        .immediate
        .unwrap();
    assert!(!second.deliver(&core).await.unwrap().accepted.duplicate);
    assert_eq!(work.sent_count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn reply_chip_send_hold_undo_failure_retarget_and_dispatch_lifecycle() {
    let (work, _dir, core, mut state, to) = mention_space().await;
    let other = Destination::Lead("work".into(), "General".into());
    let at = Timestamp::from_millis(5_000);
    let lead_quote = ReplyQuote::new("Lead", "14:20", "Should we ship PR #800?");
    let owner_quote = ReplyQuote::new("You", "14:21", "Let's check tests first.");

    // Attaching a reply alone does not enable Send and leaves textarea text untouched.
    state.reply_to_message(&to, lead_quote.clone());
    assert_eq!(state.draft(&to), "");
    assert_eq!(state.draft_reply(&to), Some(&lead_quote));
    assert!(!state.is_send_enabled(&to));

    // Typing enables Send; replacing the reply swaps the chip without losing draft text.
    state.edit_draft(&to, "Yes, go ahead.");
    assert!(state.is_send_enabled(&to));
    state.reply_to_message(&to, owner_quote.clone());
    assert_eq!(state.draft(&to), "Yes, go ahead.");
    assert_eq!(state.draft_reply(&to), Some(&owner_quote));

    // Dismissing clears only the reply chip, keeping typed draft text.
    assert!(state.clear_reply(&to));
    assert!(!state.clear_reply(&to));
    assert_eq!(state.draft_reply(&to), None);
    assert_eq!(state.draft(&to), "Yes, go ahead.");

    // Hold + Undo restores clean draft text (not raw markdown quote) and the reply chip.
    state.set_hold_messages(true).unwrap();
    state.reply_to_message(&to, lead_quote.clone());
    let expected_wire = "> **Lead** · 14:20\n> Should we ship PR #800?\n\nYes, go ahead.";
    let hold = state.request_send(to.clone(), at).held.unwrap();
    assert!(
        matches!(
            state.conversation("work", "api", &when()).as_slice(),
            [Line::Day(_), Line::Sending { text, .. }] if text == expected_wire
        ),
        "optimistic Sending row must display the formatted quote block"
    );
    // Even if the user dismissed the chip during hold, Undo restores it cleanly.
    assert!(state.clear_reply(&to));
    assert!(state.undo_send(&to));
    assert_eq!(state.draft(&to), "Yes, go ahead.");
    assert_eq!(state.draft_reply(&to), Some(&lead_quote));
    assert!(state.tick_send(hold).is_none());

    // Repeating Send with the same text and reply expedites; changing reply starts a new hold.
    let first_hold = state.request_send(to.clone(), at).held.unwrap();
    let expedited = state.request_send(to.clone(), at);
    assert!(expedited.held.is_none());
    let outgoing = expedited.flushed.unwrap();
    assert_eq!(outgoing.id, first_hold);
    assert_eq!(outgoing.text, expected_wire);

    // Delivery failure preserves both the clean typed text and the reply chip.
    work.down.store(true, Ordering::SeqCst);
    state.finish_send(outgoing.clone(), outgoing.deliver(&core).await);
    assert_eq!(state.draft(&to), "Yes, go ahead.");
    assert_eq!(state.draft_reply(&to), Some(&lead_quote));
    assert!(state.send_error(&to).is_some());

    // Changing reply during hold flushes the old send and holds the new one.
    work.down.store(false, Ordering::SeqCst);
    let _held = state.request_send(to.clone(), at).held.unwrap();
    state.reply_to_message(&to, owner_quote.clone());
    let second = state.request_send(to.clone(), at);
    let flushed = second.flushed.unwrap();
    assert_eq!(flushed.text, expected_wire);
    assert!(second.held.is_some());

    // Deliver the flushed send to FakeHub: hub receives the quoted text,
    // optimistic reconciliation avoids duplicates, and the newer held reply stays intact.
    let result = flushed.deliver(&core).await;
    let event_id = result.as_ref().unwrap().accepted.event_id;
    work.history.lock().unwrap().push(ConversationEntry::You {
        event_id,
        text: flushed.text.clone(),
        images: Vec::new(),
        at,
    });
    assert!(state.has_optimistic_copy(&to, expected_wire, &[], at));
    state.finish_send(flushed, result);
    assert_eq!(
        state.draft_reply(&to),
        Some(&owner_quote),
        "finishing an older send must not clear a newer reply chip"
    );

    // Undo the second held send, then send immediately and confirm both text and reply clear.
    assert!(state.undo_send(&to));
    state.set_hold_messages(false).unwrap();
    let immediate = state.request_send(to.clone(), at).immediate.unwrap();
    assert_eq!(
        immediate.text,
        "> **You** · 14:21\n> Let's check tests first.\n\nYes, go ahead."
    );
    let result = immediate.deliver(&core).await;
    state.finish_send(immediate, result);
    assert_eq!(state.draft(&to), "");
    assert_eq!(state.draft_reply(&to), None);

    // Moving a draft carries its typed text over without forwarding the source
    // conversation's reply quote to another recipient.
    state.edit_draft(&to, "Carry over");
    state.reply_to_message(&to, lead_quote.clone());
    state.move_draft(&to, &other);
    assert_eq!(state.draft_reply(&to), None);
    assert_eq!(state.draft_reply(&other), None);
    assert_eq!(state.draft(&other), "Carry over");
    let retargeted = state.request_send(other.clone(), at).immediate.unwrap();
    assert_eq!(retargeted.destination, other);
    assert_eq!(retargeted.text, "Carry over");
    let result = retargeted.deliver(&core).await;
    state.finish_send(retargeted, result);
    let delivered = work.sent_messages.lock().unwrap().last().unwrap().clone();
    assert_eq!(delivered.project.as_deref(), Some("General"));
    assert_eq!(delivered.text, "Carry over");

    // Dispatching an @agent while replying carries the quoted context in goal
    // while keeping title derived from the typed text.
    state.edit_draft(&to, "@Reviewer verify the fix");
    state.pick_agent(&to, "Reviewer", 0);
    state.reply_to_message(&to, lead_quote.clone());
    let specs = state.dispatch_specs(&to, state.draft(&to), &when());
    assert_eq!(specs.len(), 1);
    assert_eq!(specs[0].title, "verify the fix");
    assert!(
        specs[0].goal.starts_with(
            "> **Lead** · 14:20\n> Should we ship PR #800?\n\n@Reviewer verify the fix"
        )
    );
}

#[tokio::test]
async fn completing_older_send_or_dispatch_preserves_body_when_only_reply_target_changed() {
    let (work, _dir, core, mut state, to) = mention_space().await;
    state.set_hold_messages(false).unwrap();
    let at = Timestamp::from_millis(5_000);
    let quote_a = ReplyQuote::new("Lead", "14:20", "Message A");
    let quote_b = ReplyQuote::new("Lead", "14:21", "Message B");

    // 1. In-flight normal send: switching only the reply target (identical body)
    // must keep BOTH the body and the new reply chip when the older send settles.
    state.reply_to_message(&to, quote_a.clone());
    state.edit_draft(&to, "Looks good.");
    let send_a = state.request_send(to.clone(), at).immediate.unwrap();
    state.reply_to_message(&to, quote_b.clone());
    let result_a = send_a.deliver(&core).await;
    state.finish_send(send_a, result_a);
    assert_eq!(
        state.draft(&to),
        "Looks good.",
        "completing an older reply must not erase an identical body attached to a newer reply"
    );
    assert_eq!(state.draft_reply(&to), Some(&quote_b));

    // 2. Dismissing the reply while an older reply is in flight also preserves the body.
    let send_b = state.request_send(to.clone(), at).immediate.unwrap();
    assert!(state.clear_reply(&to));
    let result_b = send_b.deliver(&core).await;
    state.finish_send(send_b, result_b);
    assert_eq!(state.draft(&to), "Looks good.");
    assert_eq!(state.draft_reply(&to), None);

    // 3. Re-attaching an identical-content quote (e.g. a second message in the same
    // minute) produces a new reply generation, so the older send still leaves it intact.
    state.reply_to_message(&to, quote_a.clone());
    let send_a1 = state.request_send(to.clone(), at).immediate.unwrap();
    state.reply_to_message(&to, quote_a.clone());
    let result_a1 = send_a1.deliver(&core).await;
    state.finish_send(send_a1, result_a1);
    assert_eq!(state.draft(&to), "Looks good.");
    assert_eq!(state.draft_reply(&to), Some(&quote_a));

    // 4. Editing the body while keeping the same reply preserves BOTH body and reply.
    let send_a2 = state.request_send(to.clone(), at).immediate.unwrap();
    state.edit_draft(&to, "Looks good — wait.");
    let result_a2 = send_a2.deliver(&core).await;
    state.finish_send(send_a2, result_a2);
    assert_eq!(state.draft(&to), "Looks good — wait.");
    assert_eq!(state.draft_reply(&to), Some(&quote_a));

    // 5. In-flight @agent dispatch: switching only the reply target while keeping
    // the exact same text must preserve body, reply chip, and picked agent (with a
    // fresh request key so dispatching for B starts a distinct task).
    state.edit_draft(&to, "@Reviewer verify this");
    state.pick_agent(&to, "Reviewer", 0);
    state.reply_to_message(&to, quote_a.clone());
    let dispatch_a = state.request_send(to.clone(), at).immediate.unwrap();
    let key_a = dispatch_a.dispatch[0].request_id.clone();
    state.reply_to_message(&to, quote_b.clone());
    let (started_a, res_a) = dispatch_a.dispatch(&core).await;
    state.finish_dispatch(dispatch_a, &started_a, res_a);
    assert_eq!(
        state.draft(&to),
        "@Reviewer verify this",
        "older dispatch completion must not erase body of a newer reply"
    );
    assert_eq!(state.draft_reply(&to), Some(&quote_b));
    assert_eq!(state.picked_agents(&to), ["Reviewer"]);

    let dispatch_b = state.request_send(to.clone(), at).immediate.unwrap();
    assert_ne!(
        dispatch_b.dispatch[0].request_id, key_a,
        "changing reply target must produce a distinct dispatch request id"
    );
    assert!(
        dispatch_b.dispatch[0]
            .goal
            .starts_with("> **Lead** · 14:21\n> Message B\n\n@Reviewer verify this")
    );
    let (started_b, res_b) = dispatch_b.dispatch(&core).await;
    state.finish_dispatch(dispatch_b, &started_b, res_b);
    assert_eq!(state.draft(&to), "");
    assert_eq!(state.draft_reply(&to), None);
    assert_eq!(work.tasks.lock().unwrap().len(), 2);

    // 6. If dispatch A fails after the user already switched to reply B with
    // the same body, failure recovery must NOT overwrite B's rotated request key
    // with A's failed key.
    state.edit_draft(&to, "@Reviewer verify this");
    state.pick_agent(&to, "Reviewer", 0);
    state.reply_to_message(&to, quote_a.clone());
    let failed_a = state.request_send(to.clone(), at).immediate.unwrap();
    let failed_key_a = failed_a.dispatch[0].request_id.clone();
    state.reply_to_message(&to, quote_b.clone());
    work.down.store(true, Ordering::SeqCst);
    let (started_fail, res_fail) = failed_a.dispatch(&core).await;
    state.finish_dispatch(failed_a, &started_fail, res_fail);
    work.down.store(false, Ordering::SeqCst);
    let next_b = state.request_send(to.clone(), at).immediate.unwrap();
    assert_ne!(
        next_b.dispatch[0].request_id, failed_key_a,
        "failed dispatch A must not overwrite reply B's rotated request key"
    );
    assert_eq!(state.draft_reply(&to), Some(&quote_b));
    let (started_next, res_next) = next_b.dispatch(&core).await;
    state.finish_dispatch(next_b, &started_next, res_next);
    assert_eq!(work.tasks.lock().unwrap().len(), 3);
}

#[tokio::test]
async fn reply_send_preserves_ordinary_blockquotes_and_keeps_quoted_skills_inert_across_hubs() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let (dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    state.set_hold_messages(false).unwrap();
    state.apply(refresh(&core).await);

    let work_api = Destination::Lead("work".into(), "api".into());
    let home_general = Destination::Lead("home".into(), "General".into());
    let at = Timestamp::from_millis(5_000);

    // 1. Replying to a Lead message that opens with an ordinary Markdown blockquote
    // and mentions a skill keeps the opening quote intact while making the quoted
    // skill inert unless the typed body itself mentions a skill.
    let quoted = ReplyQuote::new(
        "Lead",
        "14:20",
        "> Must preserve /skill:rust-review compatibility.\n\nCan you confirm?",
    );
    state.reply_to_message(&work_api, quoted.clone());
    state.edit_draft(&work_api, "Confirmed, looks good.");
    let send = state.request_send(work_api.clone(), at).immediate.unwrap();
    let res = send.deliver(&core).await;
    state.finish_send(send, res);

    let sent_plain = work.sent_messages.lock().unwrap().pop().unwrap();
    assert_eq!(sent_plain.project.as_deref(), Some("api"));
    assert!(
        sent_plain
            .text
            .contains("> > Must preserve \\/skill:rust-review compatibility."),
        "ordinary opening blockquote must be preserved in sent message: {}",
        sent_plain.text
    );
    assert!(sent_plain.text.contains("> Can you confirm?"));
    assert!(
        threadlane_core::memory::parse_skill_mentions(&sent_plain.text).is_empty(),
        "quoted skill mention must not activate a skill: {}",
        sent_plain.text
    );

    // Mentioning a skill in the typed reply body activates ONLY the typed body skill.
    state.reply_to_message(&work_api, quoted.clone());
    state.edit_draft(&work_api, "Confirmed — run /skill:release-notes.");
    let send = state.request_send(work_api.clone(), at).immediate.unwrap();
    let res = send.deliver(&core).await;
    state.finish_send(send, res);
    let sent_with_skill = work.sent_messages.lock().unwrap().pop().unwrap();
    assert_eq!(
        threadlane_core::memory::parse_skill_mentions(&sent_with_skill.text),
        vec!["release-notes".to_owned()]
    );

    // 2. Retargeting across paired spaces does not forward work/api's quote to home/General.
    state.reply_to_message(&work_api, quoted);
    state.edit_draft(&work_api, "Separate note for home.");
    state.move_draft(&work_api, &home_general);
    assert_eq!(state.draft_reply(&work_api), None);
    assert_eq!(state.draft_reply(&home_general), None);
    let send_home = state
        .request_send(home_general.clone(), at)
        .immediate
        .unwrap();
    let res = send_home.deliver(&core).await;
    state.finish_send(send_home, res);

    let home_received = home.sent_messages.lock().unwrap().clone();
    assert_eq!(home_received.len(), 1);
    assert_eq!(home_received[0].project.as_deref(), Some("General"));
    assert_eq!(home_received[0].text, "Separate note for home.");
    assert!(
        work.sent_messages.lock().unwrap().is_empty(),
        "work hub must not receive the retargeted home message"
    );
}

#[tokio::test]
async fn stage_three_countdown_flushes_an_edited_second_send_and_keeps_failed_task_text() {
    let work = FakeHub::new("Work", Vec::new());
    let (dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    work.tasks
        .lock()
        .unwrap()
        .push(task(7, TaskStatus::Running, None));
    state.apply_task(load_task(&core, "work", TaskId(7)).await);
    let to = Destination::Task("work".into(), TaskId(7));
    let at = Timestamp::from_millis(2_000);
    state.edit_draft(&to, "First");
    let first = state.request_send(to.clone(), at).held.unwrap();
    state.edit_draft(&to, "Second");
    let next = state.request_send(to.clone(), at);
    let flushed = next.flushed.unwrap();
    assert_eq!(flushed.id, first);
    assert_eq!(flushed.text, "First");
    state.finish_send(flushed.clone(), flushed.deliver(&core).await);
    assert_eq!(state.draft(&to), "Second");
    let second = next.held.unwrap();
    assert!(state.tick_send(second).is_none());
    assert!(state.tick_send(second).is_none());
    assert_eq!(state.held_seconds(&to), Some(1));
    let pending_moments =
        state.task_timeline("work", state.task("work", TaskId(7)).unwrap(), &when());
    assert_eq!(
        pending_moments.first().map(|moment| moment.text.as_str()),
        Some("You · Sending…\n\nSecond")
    );
    assert_eq!(
        pending_moments.last().map(|moment| moment.id.as_str()),
        Some("created")
    );
    let outgoing = state.tick_send(second).unwrap();
    assert!(state.tick_send(second).is_none());
    work.down.store(true, Ordering::SeqCst);
    state.finish_send(outgoing.clone(), outgoing.deliver(&core).await);
    assert_eq!(state.draft(&to), "Second");
    assert!(
        state
            .send_error(&to)
            .unwrap()
            .contains("connection refused")
    );
    assert!(state.is_send_enabled(&to));

    state.set_hold_messages(false).unwrap();
    let mut restarted = AppState::default();
    restarted.set_client_dir(dir.path().to_owned());
    assert!(!restarted.hold_messages());
    work.down.store(false, Ordering::SeqCst);
    let send = state.request_send(to.clone(), at).immediate.unwrap();
    state.finish_send(send.clone(), send.deliver(&core).await);
    assert_eq!(state.draft(&to), "");
    assert!(state.send_error(&to).is_none());
    let moments = state.task_timeline("work", state.task("work", TaskId(7)).unwrap(), &when());
    assert_eq!(
        moments.first().map(|moment| moment.text.as_str()),
        Some("You wrote:\n\nSecond")
    );
    assert_eq!(
        moments.last().map(|moment| moment.id.as_str()),
        Some("created")
    );
    assert_eq!(
        moments
            .iter()
            .filter(|moment| moment.text == "You wrote:\n\nSecond")
            .count(),
        1
    );
}

#[tokio::test]
async fn stage_three_new_divider_tracks_each_visit_and_the_newest_body_stays_open() {
    let work = FakeHub::new("Work", vec![decision(12, 2_000)]);
    let (dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    state.apply(refresh(&core).await);
    assert_eq!(state.reference_project("work", DecisionId(12)), Some("api"));
    work.history
        .lock()
        .unwrap()
        .push(ConversationEntry::Delivered {
            item: feed_item(
                10,
                OutboxKind::Decision,
                json!({"decision": "D-0050", "question": "Old decision?", "options": ["yes"]}),
                500,
            ),
        });
    work.history
        .lock()
        .unwrap()
        .extend((0..i64::from(PAGE)).map(|index| ConversationEntry::You {
            event_id: EventId(1 + index),
            text: "Newer page".to_owned(),
            images: Vec::new(),
            at: Timestamp::from_millis(3_000 + index),
        }));
    assert_eq!(state.reference_project("work", DecisionId(50)), None);
    let link = load_decision_link(&core, "work", vec!["api".to_owned()], DecisionId(50))
        .await
        .unwrap()
        .unwrap();
    let mut linked = AppState::default();
    assert_eq!(linked.apply_decision_link(link), "api");
    assert_eq!(
        linked.reference_project("work", DecisionId(50)),
        Some("api")
    );
    let first = item("work", 1, OutboxKind::Message, json!({"text": "Earlier"}));
    let second = item(
        "work",
        2,
        OutboxKind::Message,
        json!({"text": "New result"}),
    );
    *work.history.lock().unwrap() = vec![ConversationEntry::Delivered { item: first.item }];
    state.apply_project(load_project(&core, "work", "api").await);
    state.visit_conversation("work", "api");
    state.saw_conversation_latest("work", "api");
    assert!(!state.conversation_has_newer("work", "api", false));
    // Leaving and reopening after restart reads the same saved watermark.
    let mut reopened = AppState::default();
    reopened.set_client_dir(dir.path().to_owned());
    reopened.receive(second.clone());
    reopened.visit_conversation("work", "api");
    assert!(
        reopened
            .conversation("work", "api", &when())
            .contains(&Line::New)
    );

    state.receive(second.clone());
    state.visit_conversation("work", "api");
    let lines = state.conversation("work", "api", &when());
    let mark = lines
        .iter()
        .position(|line| matches!(line, Line::New))
        .unwrap();
    assert!(matches!(&lines[mark+1], Line::Lead { text, .. } if text == "New result"));
    assert!(state.conversation_has_newer("work", "api", false));
    assert!(!state.conversation_has_newer("work", "api", true));

    assert!(!follow_latest(false, false, true));
    assert!(follow_latest(false, true, true));
    assert!(follow_latest(true, false, false));
    let newest = newest_message(&lines);
    assert_eq!(
        message_limit(newest, mark - 1).disclosure(false, true),
        (Some(40), Some("Show more"))
    );
    assert_eq!(
        message_limit(newest, mark + 1).disclosure(false, true),
        (None, None)
    );
    state.toggle_message("earlier");
    assert_eq!(
        message_limit(newest, mark - 1).disclosure(state.message_expanded("earlier"), true),
        (None, Some("Show less"))
    );

    state.saw_conversation_latest("work", "api");
    state.receive(second);
    state.visit_conversation("work", "api");
    assert!(
        !state
            .conversation("work", "api", &when())
            .contains(&Line::New)
    );
    let to = Destination::Lead("work".into(), "api".into());
    state.edit_draft(&to, "I agree.");
    let reply = ReplyQuote::new("Lead", "14:20", "First line\nSecond line");
    state.reply_to_message(&to, reply.clone());
    assert_eq!(state.draft(&to), "I agree.");
    assert_eq!(state.draft_reply(&to), Some(&reply));
    assert_eq!(
        reply.format_message(state.draft(&to)),
        "> **Lead** · 14:20\n> First line\n> Second line\n\nI agree."
    );
}

#[tokio::test]
async fn in_progress_caps_running_leads_and_queued_work_and_uses_the_display_clock() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().unwrap() = (1..=7)
        .map(|id| {
            task(
                id,
                if id == 1 {
                    TaskStatus::Running
                } else {
                    TaskStatus::Queued
                },
                None,
            )
        })
        .collect();
    *work.lead.lock().unwrap() = Some(Timestamp::from_millis(600_000));
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::paired(["dev"]);
    state.apply_at(refresh(&core).await, when().now);
    let work = state.in_progress("dev", &when());
    assert_eq!(work.rows.len(), 5);
    assert_eq!(work.more, 4);
    assert_eq!(
        work.rows[0].destination,
        Destination::Task("dev".to_owned(), TaskId(1))
    );
    assert_eq!(work.rows[0].elapsed, "12 min");
    assert_eq!(work.rows[1].title, "api · lead");
    assert_eq!(work.rows[1].label, "api · lead");
    assert_eq!(work.rows[0].label, "Task 1");
    assert_eq!(work.rows[1].elapsed, "2 min");
    assert_eq!(state.running_leads().len(), 2);
    assert_eq!(work.rows[3].status, "Queued");
    assert_eq!(work.rows[3].elapsed, "11 min");
    let later = When {
        now: Timestamp::from_millis(780_000),
        ..when()
    };
    assert_eq!(state.in_progress("dev", &later).rows[3].elapsed, "12 min");
    assert!(state.in_progress("other", &when()).rows.is_empty());
}

#[tokio::test]
async fn in_progress_rows_clip_long_titles_to_one_line() {
    let work = FakeHub::new("Work", Vec::new());
    let mut running = task(1, TaskStatus::Running, None);
    running.task.title = "Deliver a lead's final text to the feed".into();
    *work.tasks.lock().unwrap() = vec![running];
    *work.lead.lock().unwrap() = Some(Timestamp::from_millis(600_000));
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::paired(["dev"]);
    state.apply_at(refresh(&core).await, when().now);
    let rows = state.in_progress("dev", &when()).rows;
    assert_eq!(rows[0].title, "Deliver a lead's final text to the feed");
    assert_eq!(rows[0].label, "Deliver a lead's f…");
    assert_eq!(rows[0].elapsed, "12 min");
}

#[tokio::test]
async fn running_work_marks_its_project_even_past_the_cap() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().unwrap() = (1..=7)
        .map(|id| task(id, TaskStatus::Queued, None))
        .collect();
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::paired(["dev"]);
    state.apply_at(refresh(&core).await, when().now);
    assert!(state.is_working("dev", "api"));
    assert!(!state.is_working("dev", "General"));
    assert!(!state.is_working("other", "api"));
    *work.tasks.lock().unwrap() = Vec::new();
    *work.lead.lock().unwrap() = Some(Timestamp::from_millis(600_000));
    state.apply_at(refresh(&core).await, when().now);
    assert!(state.is_working("dev", "General"));
}

#[tokio::test]
async fn in_progress_titles_leave_room_for_a_long_time() {
    let work = FakeHub::new("Work", Vec::new());
    let mut running = task(1, TaskStatus::Running, None);
    running.task.title = "One place for every finding".into();
    *work.tasks.lock().unwrap() = vec![running];
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::paired(["dev"]);
    state.apply_at(refresh(&core).await, when().now);
    let at = |millis| When {
        now: Timestamp::from_millis(millis),
        ..when()
    };
    for (now, label, elapsed) in [
        (30_000, "One place for eve…", "< 1 min"),
        (12 * 60_000, "One place for ever…", "12 min"),
        (125 * 60_000, "One place for e…", "2 h 5 min"),
        (725 * 60_000, "One place for…", "12 h 5 min"),
    ] {
        let row = &state.in_progress("dev", &at(now)).rows[0];
        assert_eq!((row.label.as_str(), row.elapsed.as_str()), (label, elapsed));
        // The title and the time share one row's width; the time keeps its own.
        assert!(row.label.chars().count() + row.elapsed.chars().count() <= 25);
    }
}

#[tokio::test]
async fn task_header_and_activity_use_journal_clock_and_finished_usage() {
    let work = FakeHub::new("Work", Vec::new());
    let mut running = task(1, TaskStatus::Running, None);
    let started = Timestamp::from_millis(60_000);
    let step = RunStep {
        kind: "tool_use".to_owned(),
        description: "Called Bash".to_owned(),
        at: Timestamp::from_millis(120_000),
    };
    running.running_since = Some(started);
    running.latest_step = Some(step.clone());
    *work.tasks.lock().unwrap() = vec![running.clone()];
    let run = |id, status, started_at, ended_at, usage| RunSummary {
        steps: vec![step.clone()],
        usage,
        machine: "macbook".to_owned(),
        run: Run {
            trace_id: String::new(),
            failure: None,
            id: RunId(id),
            lane_id: running.task.lane_id,
            session_id: SessionId(1),
            machine_id: MachineId(1),
            lease_epoch: 1,
            agent_id: Some(running.task.agent_id),
            backend: Some(BackendKind::Claude),
            model: Some("opus".to_owned()),
            status,
            outcome: None,
            rationale: None,
            error: None,
            started_at,
            ended_at,
        },
        kept_work: None,
    };
    let reported = RunUsage {
        input_tokens: Some(12),
        output_tokens: Some(4),
        cost_usd: Some(0.0123),
    };
    *work.task_runs.lock().unwrap() = vec![
        run(
            1,
            RunStatus::Committed,
            Timestamp::from_millis(0),
            Some(started),
            Some(reported),
        ),
        run(2, RunStatus::Active, started, None, None),
    ];
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::default();
    state.apply_task(load_task(&core, "dev", TaskId(1)).await);
    let detail = state.task("dev", TaskId(1)).unwrap();
    work.now.store(240_000, Ordering::SeqCst);
    let header = task_header(detail, &work.when());
    assert_eq!(
        header.meta,
        "Engineer · macbook · claude · opus · started 00:01 · running for 3 min"
    );
    assert_eq!(
        header.latest.unwrap(),
        LatestStep {
            text: "Running · 2 min ago".to_owned(),
            quiet: false
        }
    );
    work.now.store(719_999, Ordering::SeqCst);
    assert!(!task_header(detail, &work.when()).latest.unwrap().quiet);
    work.now.store(720_000, Ordering::SeqCst);
    assert_eq!(
        task_header(detail, &work.when()).latest.unwrap(),
        LatestStep {
            text: "Quiet for 10 min".to_owned(),
            quiet: true
        }
    );
    assert_eq!(activity_runs(detail, &work.when())[0].0, "Run 2 · 00:01");
    assert_eq!(
        usage(detail, &work.when())[1],
        "Reported usage · 12 input tokens · 4 output tokens · $0.0123"
    );
    assert!(!state.activity_open("dev", TaskId(1)));
    state.toggle_activity("dev", TaskId(1));
    assert!(state.activity_open("dev", TaskId(1)));
    work.tasks.lock().unwrap()[0].task.status = TaskStatus::Done;
    {
        let mut runs = work.task_runs.lock().unwrap();
        runs[1].run.status = RunStatus::Committed;
        runs[1].run.ended_at = Some(work.when().now);
    }
    state.apply_task(load_task(&core, "dev", TaskId(1)).await);
    let header = task_header(state.task("dev", TaskId(1)).unwrap(), &when());
    assert_eq!(
        header.meta,
        "Engineer · macbook · claude · opus · started 00:01 · took 11 min"
    );
    assert_eq!(header.latest, None);
}

#[tokio::test]
async fn connection_keeps_first_failure_time_and_clears_it_after_recovery() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::paired(["dev"]);
    assert_eq!(
        state.connection("dev", &when()).unwrap().status,
        ConnectionStatus::Reconnecting
    );
    assert_eq!(
        state.connection_warning("dev", &when()).unwrap().status,
        ConnectionStatus::Reconnecting
    );
    state.apply_at(refresh(&core).await, when().now);
    assert_eq!(state.connection("dev", &when()).unwrap().label, "Live");
    assert!(state.connection_warning("dev", &when()).is_none());
    work.down.store(true, Ordering::SeqCst);
    state.apply_at(refresh(&core).await, when().now);
    assert_eq!(
        state.connection("dev", &when()).unwrap().label,
        "Unreachable since 00:12"
    );
    assert_eq!(
        state.connection_warning("dev", &when()).unwrap().status,
        ConnectionStatus::Unreachable
    );
    assert!(state.connection_banner().unwrap().contains("dev"));
    state.checking_connections();
    assert_eq!(
        state.connection("dev", &when()).unwrap().label,
        "Reconnecting…"
    );
    let later = When {
        now: Timestamp::from_millis(1_800_000),
        ..when()
    };
    state.apply_at(refresh(&core).await, later.now);
    assert_eq!(
        state.connection("dev", &later).unwrap().label,
        "Unreachable since 00:12"
    );
    work.down.store(false, Ordering::SeqCst);
    state.apply_at(refresh(&core).await, later.now);
    assert!(state.connection_banner().is_none());
    assert!(state.connection_warning("dev", &later).is_none());
    work.down.store(true, Ordering::SeqCst);
    state.apply_at(refresh(&core).await, later.now);
    assert_eq!(
        state.connection("dev", &later).unwrap().label,
        "Unreachable since 00:30"
    );
}

#[tokio::test]
async fn screen_states_pair_plain_sentences_with_hub_errors_and_retry() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::paired(["dev"]);
    assert_eq!(
        state
            .space("dev")
            .unwrap()
            .gap(Part::Machines)
            .unwrap()
            .sentence("machines", "dev"),
        StateSentence {
            text: "Loading machines from dev.".to_owned(),
            detail: None
        }
    );
    work.old.store(true, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "dev", "api").await);
    state.apply_task(load_task(&core, "dev", TaskId(1)).await);
    for (what, gap) in [
        ("tasks", state.project_gap("dev", "api", Part::Tasks)),
        (
            "conversation",
            state.project_gap("dev", "api", Part::Conversation),
        ),
        ("the task", state.task_gap("dev", TaskId(1))),
        (
            "running tasks",
            state.space("dev").unwrap().gap(Part::Running),
        ),
        ("machines", state.space("dev").unwrap().gap(Part::Machines)),
    ] {
        let sentence = gap.unwrap().sentence(what, "dev");
        assert_eq!(sentence.text, format!("Could not load {what} from dev."));
        assert!(sentence.detail.unwrap().contains("unknown variant"));
    }
    let projects = vec![("dev".to_owned(), "api".to_owned())];
    let loading = AppState::paired(["dev"]);
    for (what, gap) in [
        ("delivery pacing", Some(loading.pacing_gap("dev"))),
        ("metrics", Some(loading.metrics_gap("dev"))),
        ("routines", loading.routines_gap("dev", "api")),
        ("memory", loading.memory_gap("dev", "api")),
        ("agents", loading.space("dev").unwrap().gap(Part::Agents)),
    ] {
        let sentence = gap.unwrap().sentence(what, "dev");
        assert_eq!(sentence.text, format!("Loading {what} from dev."));
        assert!(sentence.detail.is_none());
    }
    work.down.store(true, Ordering::SeqCst);
    let mut down = AppState::paired(["dev"]);
    down.apply(refresh(&core).await);
    down.apply_memory(load_memory(&core, "dev", "api", None).await);
    down.apply_routines(load_routines(&core, projects).await);
    down.apply_pacing("dev".to_owned(), core.pacing(Some("dev")).await);
    down.apply_metrics("dev".to_owned(), load_metrics(&core, "dev").await);
    for (what, gap) in [
        ("delivery pacing", Some(down.pacing_gap("dev"))),
        ("metrics", Some(down.metrics_gap("dev"))),
        ("routines", down.routines_gap("dev", "api")),
        ("memory", down.memory_gap("dev", "api")),
        ("agents", down.space("dev").unwrap().gap(Part::Agents)),
        ("projects", down.space("dev").unwrap().gap(Part::Projects)),
    ] {
        let sentence = gap.unwrap().sentence(what, "dev");
        assert_eq!(sentence.text, format!("Could not load {what} from dev."));
        assert!(sentence.detail.is_some());
    }
    for region in [
        EmptyRegion::Pairing,
        EmptyRegion::Projects,
        EmptyRegion::Decisions,
        EmptyRegion::Running,
        EmptyRegion::Results,
        EmptyRegion::Board,
        EmptyRegion::Repositories,
        EmptyRegion::References,
        EmptyRegion::Agents,
        EmptyRegion::ProjectAgents,
        EmptyRegion::Conversation,
        EmptyRegion::Memory,
        EmptyRegion::MemoryVersions,
        EmptyRegion::Rules,
        EmptyRegion::Routines,
        EmptyRegion::AllRoutines,
        EmptyRegion::Related,
        EmptyRegion::Activity,
        EmptyRegion::Timeline,
        EmptyRegion::Machines,
        EmptyRegion::Clients,
        EmptyRegion::MachineActive,
        EmptyRegion::MachineRecent,
        EmptyRegion::Tools,
    ] {
        assert!(region.sentence().ends_with('.'), "{region:?}");
    }
    assert_eq!(
        EmptyRegion::Decisions.sentence(),
        "Nothing waits on you. The team is on it."
    );
    assert_eq!(
        EmptyRegion::Routines.sentence(),
        "No routines yet. Add one to have the lead check something on a cadence."
    );
}

/// The CLI an older installer left in `dir`.
fn earlier_cli(dir: &std::path::Path) -> threadlane_updater::cli::Earlier {
    threadlane_updater::cli::earlier_install(&dir.join("threadlane"))
        .unwrap()
        .unwrap()
}

#[tokio::test]
async fn irreversible_commands_confirm_and_only_a_ceiling_that_caps_work_asks() {
    let work = FakeHub::new("Work", Vec::new());
    *work.ceiling.lock().unwrap() = Some(Mode::Autonomous);
    *work.bindings.lock().unwrap() = vec![BindingSummary {
        agent: "Engineer".to_owned(),
        role: "engineer".to_owned(),
        mode: Some(Mode::Assisted),
        is_lead: false,
        max_parallel: 1,
        overrides: BTreeMap::new(),
    }];
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::paired(["dev"]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "dev", "api").await);
    let named = || "dev".to_owned();
    // A CLI in an older installer's layout: the CLI and hub, no record.
    let earlier = tempfile::tempdir().unwrap();
    for name in ["threadlane", "threadlane-hub"] {
        std::fs::write(earlier.path().join(name), "#!/bin/sh\n").unwrap();
    }
    for (action, button) in [
        (Consequence::CancelTask(named(), TaskId(1)), "Cancel task"),
        (
            Consequence::CancelRoutine(named(), "api".to_owned(), TimerId(1)),
            "Cancel routine",
        ),
        (
            Consequence::RevokeRule(named(), threadlane_core::ids::StandingRuleId(1)),
            "Revoke rule",
        ),
        (Consequence::Unpair(named()), "Disconnect"),
        (
            Consequence::DeleteMemory(
                named(),
                "api".to_owned(),
                "project/notes/build.md".to_owned(),
            ),
            "Delete file",
        ),
        (
            Consequence::SetCeiling(named(), Some("api".to_owned()), Mode::OnRequest),
            "Lower ceiling",
        ),
        (
            Consequence::SetCeiling(named(), None, Mode::OnRequest),
            "Lower ceiling",
        ),
        (
            Consequence::UpdateCli(earlier_cli(earlier.path())),
            "Update CLI",
        ),
    ] {
        let confirm = state.confirmation(&action).unwrap();
        assert_eq!(confirm.button, button);
        assert!(confirm.title.ends_with('?'));
        assert!(confirm.sentence.ends_with('.'));
    }
    assert_eq!(
        state.confirmation(&Consequence::SetCeiling(
            named(),
            Some("api".to_owned()),
            Mode::Assisted
        )),
        None
    );
    assert_eq!(
        state.confirmation(&Consequence::SetCeiling(named(), None, Mode::Autonomous)),
        None
    );
}

#[tokio::test]
async fn machine_totals_count_active_tasks_across_local_spaces() {
    let work = FakeHub::new("Work", Vec::new());
    let other = FakeHub::new("Other", Vec::new());
    let mut local = machine(1, MachineStatus::Online);
    local.load = 3;
    local.max_parallel = 4;
    local.capabilities = json!({"max_parallel": 4});
    let mut remote = machine(2, MachineStatus::Online);
    remote.name.clone_from(&local.name);
    *work.machines.lock().unwrap() = vec![local.clone(), remote.clone()];
    let mut on_local = task(1, TaskStatus::Running, None);
    on_local.machine = Some(local.name.clone());
    on_local.active_machine_id = Some(local.id);
    let mut on_remote = task(2, TaskStatus::Running, None);
    on_remote.machine = Some(remote.name.clone());
    on_remote.active_machine_id = Some(remote.id);
    let mut between_runs = task(3, TaskStatus::Running, None);
    between_runs.running_since = None;
    between_runs.machine = Some(local.name.clone());
    *work.tasks.lock().unwrap() = vec![on_local.clone(), on_remote, between_runs];

    // An older hub only supplies the active machine's name.
    *other.machines.lock().unwrap() = vec![local.clone()];
    on_local.active_machine_id = None;
    *other.tasks.lock().unwrap() = vec![on_local, task(4, TaskStatus::Queued, None)];
    let (_dir, core) = core(&[("work", &work), ("other", &other)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.set_filter(Some("other"));
    let space = state.space("work").unwrap();
    assert_eq!(space.machine_running_tasks(&local), Some(1));
    assert_eq!(space.machine_running_tasks(&remote), Some(1));
    assert_eq!(state.local_running_tasks(), Some(2));

    let mut aliases = refresh(&core).await;
    for status in &mut aliases.statuses {
        status.reach = threadlane_client::Reach::Socket {
            socket: PathBuf::from("/tmp/shared-hub.sock"),
        };
    }
    state.apply(aliases);
    assert_eq!(state.local_running_tasks(), Some(1));

    state.machine_slots_changed("work", local.id, 2);
    let detail = state.machine_detail("work", local.id, &when()).unwrap();
    assert_eq!((detail.slots, detail.runner_slots), (2, 4));
    assert_eq!(detail.running_tasks, Some(1));

    work.down.store(true, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    assert_eq!(state.local_running_tasks(), None);
    let detail = state.machine_detail("work", local.id, &when()).unwrap();
    assert_eq!(detail.running_tasks, None);
    assert!(!detail.limit_writable);
}

#[tokio::test]
async fn machine_detail_reads_capabilities_and_filters_active_and_recent_runs_by_machine() {
    let work = FakeHub::new("Work", Vec::new());
    let mut online = machine(1, MachineStatus::Online);
    online.capabilities = json!({"os": "macos", "arch": "aarch64"});
    online.backends = json!({
        "claude": { "installed": true, "logged_in": true, "version": "2", "account_label": "owner" },
    });
    *work.accounts.lock().unwrap() = vec![
        Account {
            id: threadlane_core::ids::AccountId(1),
            label: "owner".to_owned(),
            backend: BackendKind::Claude,
            max_parallel: None,
            cooldown_until: Some(Timestamp::from_millis(900_000)),
        },
        Account {
            id: threadlane_core::ids::AccountId(2),
            label: "other".to_owned(),
            backend: BackendKind::Claude,
            max_parallel: None,
            cooldown_until: None,
        },
    ];
    online.last_seen = Some(Timestamp::from_millis(600_000));
    online.max_parallel = 2;
    online.load = 1;
    let mut unseen = machine(2, MachineStatus::Offline);
    unseen.last_seen = None;
    *work.machines.lock().unwrap() = vec![online, unseen];
    let summary = task(1, TaskStatus::Running, None);
    let sample = |id, machine, status, ended_at| Run {
        trace_id: String::new(),
        failure: None,
        id: RunId(id),
        lane_id: summary.task.lane_id,
        session_id: SessionId(1),
        machine_id: MachineId(machine),
        lease_epoch: 1,
        agent_id: Some(summary.task.agent_id),
        backend: Some(BackendKind::Claude),
        model: None,
        status,
        outcome: None,
        rationale: None,
        error: None,
        started_at: Timestamp::from_millis(300_000),
        ended_at,
    };
    let ended = Some(Timestamp::from_millis(480_000));
    *work.task_runs.lock().unwrap() = [
        sample(1, 1, RunStatus::Committed, ended),
        sample(2, 2, RunStatus::Committed, ended),
        sample(3, 1, RunStatus::Active, None),
    ]
    .into_iter()
    .map(|run| RunSummary {
        run,
        machine: "test".to_owned(),
        steps: vec![],
        usage: None,
        kept_work: None,
    })
    .collect();
    *work.tasks.lock().unwrap() = vec![summary];
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    assert_eq!(
        state.machine_runs("dev", MachineId(1)).unwrap_err(),
        Gap::Loading
    );
    state.apply_machine_history(load_machine_history(&core, "dev", &when()).await);
    let (active, recent) = state.machine_runs("dev", MachineId(1)).unwrap();
    assert_eq!(
        active.iter().map(|run| run.id()).collect::<Vec<_>>(),
        [RunId(3)]
    );
    assert_eq!(
        recent.iter().map(|run| run.id()).collect::<Vec<_>>(),
        [RunId(1)]
    );
    let detail = state.machine_detail("dev", MachineId(1), &when()).unwrap();
    assert_eq!(detail.platform.as_deref(), Some("macos · aarch64"));
    assert_eq!(detail.last_seen.as_deref(), Some("00:10"));
    assert_eq!(detail.occupancy, Some(50.));
    assert!(
        detail
            .report
            .backends
            .iter()
            .any(|probe| probe == "claude 2 logged in")
    );
    assert_eq!(detail.accounts, ["owner · claude · cooldown until 00:15"]);
    let detail = state.machine_detail("dev", MachineId(2), &when()).unwrap();
    assert_eq!(detail.occupancy, None);
    assert!(!detail.tools_reported);
    work.old.store(true, Ordering::SeqCst);
    state.apply_machine_history(load_machine_history(&core, "dev", &when()).await);
    let status = state
        .machine_runs("dev", MachineId(1))
        .unwrap_err()
        .sentence("machine runs", "dev");
    assert_eq!(status.text, "Could not load machine runs from dev.");
    assert!(status.detail.is_some());
}

#[tokio::test]
async fn archived_projects_leave_work_surfaces_and_restore_the_same_history() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    work.tasks
        .lock()
        .unwrap()
        .push(task(1, TaskStatus::Done, None));
    work.history.lock().unwrap().push(ConversationEntry::You {
        event_id: EventId(1),
        text: "A message before archive".into(),
        images: Vec::new(),
        at: Timestamp::from_millis(1_000),
    });
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.set_target("work", "api");
    state.apply_project(load_project(&core, "work", "api").await);
    let to = Destination::Lead("work".into(), "api".into());
    state.edit_draft(&to, "Keep this draft");
    let conversation = state.conversation("work", "api", &when());
    assert!(!conversation.is_empty());
    assert!(state.offers_archive("work", "api"));
    assert!(!state.offers_archive("work", "General"));
    assert_eq!(state.target(), Some(("work", "api")));

    let archive = Consequence::ArchiveProject("work".into(), "api".into());
    let confirmation = state.confirmation(&archive).unwrap();
    assert!(
        confirmation
            .sentence
            .contains("history stays readable under Archived")
    );
    assert!(
        confirmation
            .sentence
            .contains("unavailable to other spaces")
    );
    let project = core.set_archived(Some("work"), "api", true).await.unwrap();
    state.project_updated("work", project);
    assert!(state.is_archived("work", "api"));
    assert!(!state.offers_archive("work", "api"));
    assert_eq!(state.target(), Some(("work", "General")));
    assert!(!state.targets().contains(&("work", "api")));
    assert!(
        state
            .modes("work")
            .rows
            .iter()
            .all(|row| row.project != "api")
    );
    let space = state.space("work").unwrap();
    assert!(!space.archived_open());
    assert_eq!(
        space
            .active_projects()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["General"]
    );
    assert_eq!(
        space
            .archived_projects()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        ["api"]
    );
    state.toggle_archived("work");
    state.apply(refresh(&core).await);
    assert!(state.space("work").unwrap().archived_open());
    state.apply_project(load_project(&core, "work", "api").await);
    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    assert!(state.task_is_archived("work", TaskId(1)));
    assert_eq!(state.conversation("work", "api", &when()), conversation);
    assert_eq!(state.project("work", "api").unwrap().tasks.len(), 1);
    let send = state.request_send(Destination::Lead("work".into(), "api".into()), when().now);
    assert!(send.held.is_none() && send.immediate.is_none() && send.flushed.is_none());
    assert_eq!(state.draft(&to), "Keep this draft");

    let project = core.set_archived(Some("work"), "api", false).await.unwrap();
    state.project_updated("work", project);
    assert!(!state.is_archived("work", "api"));
    assert!(state.offers_archive("work", "api"));
    assert_eq!(state.target(), Some(("work", "api")));
    assert!(
        state
            .modes("work")
            .rows
            .iter()
            .any(|row| row.project == "api")
    );
    assert!(
        state
            .space("work")
            .unwrap()
            .archived_projects()
            .next()
            .is_none()
    );
    assert_eq!(state.conversation("work", "api", &when()), conversation);
}

#[tokio::test]
async fn an_archived_projects_remote_cannot_move_to_another_paired_space() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    core.add_repository(
        Some("home"),
        Some("api"),
        "widgets",
        "https://github.com/Acme/Widgets.git",
        None,
    )
    .await
    .unwrap();
    core.set_archived(Some("home"), "api", true).await.unwrap();
    assert!(
        core.projects(Some("home"))
            .await
            .unwrap()
            .projects
            .iter()
            .all(|p| p.name != "api")
    );
    let refused = add_repository(
        &core,
        "work",
        "api",
        "widgets",
        "git@github.com:acme/widgets",
        "",
    )
    .await
    .unwrap_err();
    assert!(refused.contains("already registered in home, as repository widgets of project api"));
}

#[test]
fn a_newly_paired_space_appears_and_home_opens_it() {
    let mut state = AppState::paired(["home"]);
    state.open_paired_space("work");
    assert_eq!(state.filter(), Some("work"));
    assert_eq!(
        state
            .spaces()
            .iter()
            .map(|space| space.name.as_str())
            .collect::<Vec<_>>(),
        ["home", "work"]
    );
}

fn deletion_test_preview() -> threadlane_core::client::DeletePreview {
    threadlane_core::client::DeletePreview {
        tasks: 3,
        queued_tasks: 2,
        decisions: 4,
        open_decisions: 1,
        memory_files: 2,
        clones: 1,
        ..Default::default()
    }
}

#[tokio::test]
async fn deletion_dialog_requires_an_exact_name_and_shows_the_result_and_leftovers() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    state.set_target("work", "api");
    assert!(state.offers_delete("work", "api"));
    assert!(!state.offers_delete("work", "General"));
    let preview = core.delete_preview(Some("work"), "api").await.unwrap();
    assert!(!can_confirm_deletion("api", "api", None));
    for different in ["", "API", "api ", " api"] {
        assert!(!can_confirm_deletion("api", different, Some(&preview)));
    }
    assert!(can_confirm_deletion("api", "api", Some(&preview)));
    let (deleted, leftovers) = core
        .delete_project(Some("work"), "api", "api")
        .await
        .unwrap();
    state.project_deleted("work", "api", &deleted, &leftovers);
    assert!(state.project_absent("work", "api"));
    assert!(state.project("work", "api").is_none());
    assert_eq!(state.target(), Some(("work", "General")));
    assert!(
        matches!(state.activity(), Some(Activity::Done(text)) if text.contains("3 tasks (2 queued)")
        && text.contains("4 decisions (1 open)") && text.contains("workspaces/clones/1"))
    );
}

#[tokio::test]
async fn deletion_in_another_client_drops_cached_project_and_history_on_refresh() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    work.history.lock().unwrap().push(ConversationEntry::You {
        event_id: EventId(123),
        text: "Project history".to_owned(),
        images: Vec::new(),
        at: when().now,
    });
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    let stale = load_project(&core, "work", "api").await;
    assert!(!state.conversation("work", "api", &when()).is_empty());
    core.delete_project(Some("work"), "api", "api")
        .await
        .unwrap();
    state.apply(refresh(&core).await);
    state.apply_project(stale);
    assert!(state.project_absent("work", "api"));
    assert!(!state.targets().contains(&("work", "api")));
    assert!(state.project("work", "api").is_none());
    assert!(state.conversation("work", "api", &when()).is_empty());
}

#[tokio::test]
async fn the_board_and_task_page_say_whether_a_finished_branch_merges() {
    let work = FakeHub::new("Work", Vec::new());
    let mut clean = task(1, TaskStatus::Done, None);
    clean.task.result = Some(json!({
        "summary": "done",
        "merge": [{ "repository": "app", "branch": "main",
                    "base": "1a2b3c4d5e6f", "revision": "e4d3c2b1a6f5", "conflicts": [] }],
    }));
    let mut conflicted = task(2, TaskStatus::Done, None);
    conflicted.task.result = Some(json!({
        "summary": "done",
        "merge": [{ "repository": "app", "branch": "main", "base": "9f8e7d6",
                    "conflicts": ["src/a.rs", "src/b.rs"] }],
    }));
    let unchecked = task(3, TaskStatus::Done, None);
    *work.tasks.lock().expect("lock") = vec![clean, conflicted, unchecked];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);

    let done = state
        .board("work", "api", &when())
        .into_iter()
        .find(|column| column.title == "Done")
        .unwrap();
    let merge = |id| {
        done.cards
            .iter()
            .find(|card| card.id == TaskId(id))
            .unwrap()
            .merge
            .clone()
    };
    assert_eq!(
        merge(1).as_deref(),
        Some("Merges cleanly into main at 1a2b3c4 (checked e4d3c2b)")
    );
    assert_eq!(
        merge(2).as_deref(),
        Some("Conflicts with main: src/a.rs, src/b.rs")
    );
    assert_eq!(merge(3), None, "no check recorded, nothing claimed");

    state.apply_task(load_task(&core, "work", TaskId(2)).await);
    let detail = state.task("work", TaskId(2)).unwrap();
    assert_eq!(
        changes(detail).merge.as_deref(),
        Some("Conflicts with main: src/a.rs, src/b.rs")
    );
}

#[test]
fn several_repositories_are_named_in_the_merge_state() {
    let result = json!({ "merge": [
        { "repository": "app", "branch": "main", "base": "abcdef0123", "conflicts": [] },
        { "repository": "web", "branch": "trunk", "base": "0123", "conflicts": ["x"] },
    ]});
    assert_eq!(
        merge_state(Some(&result)).as_deref(),
        Some("app: Merges cleanly into main at abcdef0 · web: Conflicts with trunk: x")
    );
}

#[tokio::test]
async fn a_saved_mixed_backend_order_can_be_kept_or_cleared() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let order = vec![BackendKind::Antigravity, BackendKind::Claude];
    work.org(OrgRequest::CreateAgent {
        name: "Reviewer".into(),
        role: "reviewer".into(),
        instructions: "Review.".into(),
        backends: order.clone(),
    })
    .await
    .unwrap();
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    let fields = state.open_agent_edit("work", "Reviewer").unwrap();
    let edit = state.agent_edit().unwrap();
    let saved = edit.backends;
    assert_eq!(
        edit.saved_backend_label().as_deref(),
        Some("antigravity, then claude")
    );
    assert_eq!(edit.model_backends(), order);
    assert_eq!(state.agent_update(&fields), Ok(None));

    state.agent_edit_mut().unwrap().backends = 0;
    assert_eq!(
        state.agent_edit().unwrap().model_backends(),
        BackendKind::ALL
    );
    assert!(
        matches!(state.agent_update(&fields), Ok(Some(OrgRequest::UpdateAgent {
        backends: Some(kinds), ..
    })) if kinds.is_empty())
    );

    state.agent_edit_mut().unwrap().backends = saved;
    assert_eq!(state.agent_update(&fields), Ok(None));
}

#[tokio::test]
async fn agent_models_follow_the_provider_after_reordering_and_reopening() {
    use BackendKind::{Claude, Codex};

    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    work.org(OrgRequest::CreateAgent {
        name: "Picker".into(),
        role: "reviewer".into(),
        instructions: String::new(),
        backends: vec![Claude, Codex],
    })
    .await
    .unwrap();
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    let mut fields = state.open_agent_edit("work", "Picker").unwrap();
    let codex_first = BACKENDS
        .iter()
        .position(|(_, kinds)| *kinds == [Codex, Claude])
        .unwrap();
    state.agent_edit_mut().unwrap().backends = codex_first;
    for (kind, value) in &mut fields.models {
        match kind {
            Claude => *value = "opus".into(),
            Codex => *value = "private-model-id".into(),
            _ => {}
        }
    }
    for clear_fallback in [false, true] {
        if clear_fallback {
            fields
                .models
                .iter_mut()
                .find(|(kind, _)| *kind == Claude)
                .unwrap()
                .1
                .clear();
        }
        let request = state.agent_update(&fields).unwrap().unwrap();
        core.update_agent(Some("work"), request).await.unwrap();
        state.close_agent_edit();
        state.apply(refresh(&core).await);
        let reopened = state.open_agent_edit("work", "Picker").unwrap();
        assert_eq!(
            state.agent_edit().unwrap().model_backends(),
            [Codex, Claude]
        );
        assert_eq!(reopened.models, fields.models);
        assert_eq!(state.agent_update(&reopened), Ok(None));
        if clear_fallback {
            assert!(
                state.space("work").unwrap().agents[0]
                    .models
                    .get("claude")
                    .is_none()
            );
        }
        fields = reopened;
    }
}

#[tokio::test]
async fn agent_save_is_single_flight_and_keeps_edits_after_submit() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    work.org(OrgRequest::CreateAgent {
        name: "Reviewer".into(),
        role: "reviewer".into(),
        instructions: "Review.".into(),
        backends: vec![BackendKind::Claude],
    })
    .await
    .unwrap();
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    let mut submitted = state.open_agent_edit("work", "Reviewer").unwrap();
    submitted.name = "Critic".into();
    submitted.instructions = "First draft.".into();
    let request = state.agent_update(&submitted).unwrap().unwrap();
    let flight = state.begin_agent_save().expect("first click");
    assert!(state.agent_saving(&flight));
    assert!(
        state.begin_agent_save().is_none(),
        "second click is a no-op"
    );

    let mut current = submitted.clone();
    current.instructions = "Edited while save was pending.".into();
    state.fail_agent_save(&flight, "Hub disconnected.".into());
    assert_eq!(
        state.agent_edit().unwrap().save_error(),
        Some("Hub disconnected.")
    );
    assert!(!state.agent_saving(&flight));

    let retry = state.begin_agent_save().expect("retry is allowed");
    assert_eq!(state.agent_edit().unwrap().save_error(), None);
    let agent = core.update_agent(Some("work"), request).await.unwrap();
    assert!(state.finish_agent_save(&retry, submitted, &current, agent));
    assert_eq!(state.agent_edit().unwrap().agent, "Critic");
    assert_eq!(
        state.agent_update(&current).unwrap(),
        Some(OrgRequest::UpdateAgent {
            skills: None,
            playbooks: None,
            agent: "Critic".into(),
            name: None,
            role: None,
            instructions: Some(current.instructions),
            backends: None,
            models: None,
        }),
        "only the newer edit needs another save"
    );
}

#[tokio::test]
async fn an_agent_is_edited_field_by_field_and_deleted_after_its_name_is_typed() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    for (name, role) in [("Lead", "lead"), ("Reviewer", "reviewer")] {
        work.org(OrgRequest::CreateAgent {
            name: name.to_owned(),
            role: role.to_owned(),
            instructions: "Review.".to_owned(),
            backends: vec![BackendKind::Claude],
        })
        .await
        .expect("created");
    }
    *work.bindings.lock().expect("lock") = vec![BindingSummary {
        agent: "Lead".to_owned(),
        role: "lead".to_owned(),
        mode: Some(Mode::OnRequest),
        is_lead: true,
        max_parallel: 1,
        overrides: Default::default(),
    }];
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    let projects = vec![
        ("work".to_owned(), "api".to_owned()),
        ("work".to_owned(), "General".to_owned()),
    ];
    state.apply_modes(load_modes(&core, projects).await);
    let binding = core
        .set_mode(Some("work"), Some("api"), "Reviewer", Some(Mode::Assisted))
        .await
        .expect("bound");
    state.mode_set("work", "api", binding);

    assert!(state.open_agent_edit("work", "Nobody").is_none());
    let mut fields = state.open_agent_edit("work", "Reviewer").expect("known");
    assert_eq!(
        (fields.name.as_str(), fields.instructions.as_str()),
        ("Reviewer", "Review.")
    );
    let edit = state.agent_edit().expect("open").clone();
    assert_eq!(BACKENDS[edit.backends].1, [BackendKind::Claude]);
    assert_eq!(edit.model_backends(), [BackendKind::Claude]);
    let bound: Vec<_> = state
        .agent_bindings("work", "Reviewer")
        .into_iter()
        .map(|bound| (bound.project, bound.binding.mode))
        .collect();
    assert_eq!(bound[0], ("api".to_owned(), Some(Mode::Assisted)));
    assert!(state.offers_agent_delete("work", "Reviewer"));
    assert!(!state.offers_agent_delete("work", "Lead"), "never the lead");

    work.org(OrgRequest::UpdateAgent {
        skills: None,
        playbooks: None,
        agent: "Reviewer".to_owned(),
        name: None,
        role: None,
        instructions: Some("Updated by another client.".to_owned()),
        backends: None,
        models: None,
    })
    .await
    .expect("edited from another client");
    state.apply(refresh(&core).await);
    assert_eq!(state.agent_update(&fields), Ok(None), "nothing changed");
    fields.role = " ".to_owned();
    assert!(state.agent_update(&fields).is_err(), "a role is needed");
    fields.role = "reviewer".to_owned();
    fields.name = " Critic ".to_owned();
    fields.models[0].1 = "opus".to_owned();
    let skill = threadlane_core::model::SkillBinding {
        backend: BackendKind::Codex,
        name: "review".into(),
    };
    state.agent_edit_mut().unwrap().skills.push(skill.clone());
    state.agent_edit_mut().expect("open").backends = 2;
    assert_eq!(
        state.agent_edit().expect("open").model_backends(),
        [BackendKind::Codex, BackendKind::Claude]
    );
    let request = state
        .agent_update(&fields)
        .expect("valid")
        .expect("changed");
    assert_eq!(
        request,
        OrgRequest::UpdateAgent {
            skills: Some(vec![skill]),
            playbooks: None,
            agent: "Reviewer".to_owned(),
            name: Some("Critic".to_owned()),
            role: None,
            instructions: None,
            backends: Some(vec!["codex".to_owned(), "claude".to_owned()]),
            models: Some([("claude".to_owned(), "opus".to_owned())].into()),
        },
        "only what changed"
    );
    let saving = state.agent_edit().expect("open").clone();
    let agent = core
        .update_agent(Some("work"), request)
        .await
        .expect("updated");
    assert_eq!(agent.instructions, "Updated by another client.");
    state.close_agent_edit();
    let reopened = state.open_agent_edit("work", "Reviewer").expect("reopened");
    state.agent_updated(&saving, agent);
    assert_eq!(
        state.agent_edit().expect("reopened view stays").agent,
        "Critic"
    );
    assert_eq!(state.agent_update(&reopened), Ok(None));
    assert_eq!(state.modes("work").agents, ["Lead", "Critic"]);
    assert_eq!(state.agent_bindings("work", "Critic").len(), 1, "renamed");
    assert_eq!(
        state.space("work").expect("space").agents[1].models["claude"],
        "opus"
    );

    state.open_agent_edit("work", "Critic").expect("known");
    let deleted = core
        .delete_agent(Some("work"), "Critic", "Critic")
        .await
        .expect("deleted");
    state.agent_deleted("work", &deleted);
    assert!(state.agent_edit().is_none());
    assert_eq!(state.modes("work").agents, ["Lead"]);
    assert!(state.agent_bindings("work", "Critic").is_empty());
    assert!(
        work.agents
            .lock()
            .expect("lock")
            .iter()
            .all(|a| a.name != "Critic")
    );
}

/// A delivered lead message of `project` at `at`.
fn said_by_lead(seq: i64, project: &str, text: &str, at: i64) -> ConversationEntry {
    let mut item = feed_item(seq, OutboxKind::Message, json!({ "text": text }), at);
    item.project_name = Some(project.to_owned());
    item.message.project_id = Some(project_id(Some(project)));
    ConversationEntry::Delivered { item }
}

fn said_by_you(id: i64, text: &str, at: i64) -> ConversationEntry {
    ConversationEntry::You {
        event_id: EventId(id),
        text: text.to_owned(),
        images: Vec::new(),
        at: Timestamp::from_millis(at),
    }
}

fn timeline_of(state: &AppState) -> Vec<String> {
    state
        .timeline()
        .iter()
        .map(|entry| {
            let who = match entry.spoken {
                Spoken::Said(_, _, Author::You) => "you".to_owned(),
                Spoken::Said(_, _, by) => by.label(),
                Spoken::Delivered(_) => "lead".to_owned(),
            };
            format!(
                "{} / {} {who}: {}",
                entry.space,
                entry.project.unwrap_or("-"),
                entry.text()
            )
        })
        .collect()
}

#[tokio::test]
async fn home_merges_every_conversation_of_every_space_newest_first() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    work.histories.lock().unwrap().extend([
        (
            "api".to_owned(),
            vec![
                said_by_you(1, "Fix the refunds", 1_000),
                said_by_lead(1, "api", "On it", 4_000),
                ConversationEntry::Delivered {
                    item: feed_item(
                        2,
                        OutboxKind::Decision,
                        json!({ "decision": "D-0001", "question": "Open it?" }),
                        5_000,
                    ),
                },
            ],
        ),
        (
            "General".to_owned(),
            vec![said_by_you(2, "What is everyone doing?", 2_000)],
        ),
    ]);
    home.histories.lock().unwrap().insert(
        "General".to_owned(),
        vec![said_by_lead(1, "General", "Garden watered", 3_000)],
    );
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    assert_eq!(
        state.timeline_projects(),
        [
            pair("work", "api"),
            pair("work", "General"),
            pair("home", "api"),
            pair("home", "General"),
        ]
    );
    state.apply_timeline(load_timeline(&core, state.timeline_projects()).await);
    // The feed delivers one of them again: still shown once.
    state.receive(SpaceFeedItem {
        space: "work".to_owned(),
        item: feed_item(1, OutboxKind::Message, json!({ "text": "On it" }), 4_000),
    });

    let all = [
        "work / api lead: On it",
        "home / General lead: Garden watered",
        "work / General you: What is everyone doing?",
        "work / api you: Fix the refunds",
    ];
    assert_eq!(timeline_of(&state), all, "decisions stay under Needs you");
    assert!(!state.timeline_has_earlier());
    // The project screen shows the same history.
    assert_eq!(
        said(&state.conversation("work", "api", &when()))
            .into_iter()
            .filter(|line| !line.starts_with("--"))
            .collect::<Vec<_>>(),
        [
            "you: Fix the refunds",
            "lead: On it",
            "D-0001: pending false"
        ]
    );

    state.set_filter(Some("home"));
    assert_eq!(timeline_of(&state), ["home / General lead: Garden watered"]);
    assert_eq!(
        state.timeline_projects(),
        [pair("home", "api"), pair("home", "General")]
    );
    state.set_filter(None);
    assert_eq!(timeline_of(&state), all);
}

#[tokio::test]
async fn home_s_timeline_pages_and_stops_where_a_conversation_is_not_loaded() {
    let work = FakeHub::new("Work", Vec::new());
    // api has 30 lead messages, one a second from 1 s; General one at 0.5 s.
    work.histories.lock().unwrap().extend([
        (
            "api".to_owned(),
            (1..=30)
                .map(|n| said_by_lead(n, "api", &format!("api {n}"), n * 1_000))
                .collect(),
        ),
        (
            "General".to_owned(),
            vec![said_by_you(1, "older in General", 500)],
        ),
    ]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_timeline(load_timeline(&core, state.timeline_projects()).await);

    // Only api's newest 20 (11..=30) are loaded, so nothing older than 11 s
    // is shown yet: General's message waits until api's are loaded past it.
    let shown = timeline_of(&state);
    assert_eq!(shown.len(), TIMELINE_PAGE);
    assert_eq!(shown[0], "work / api lead: api 30");
    assert_eq!(shown[19], "work / api lead: api 11");
    assert!(state.timeline_has_earlier());

    let earlier = state.show_earlier_timeline();
    assert_eq!(
        earlier,
        [(
            "work".to_owned(),
            "api".to_owned(),
            Timestamp::from_millis(11_000)
        )]
    );
    assert_eq!(
        timeline_of(&state).len(),
        TIMELINE_PAGE,
        "nothing more loaded yet"
    );
    for (space, project, before) in earlier {
        assert!(state.begin_earlier(&space, &project, before));
        assert!(state.apply_earlier(load_earlier(&core, &space, &project, before).await));
    }
    let shown = timeline_of(&state);
    assert_eq!(shown.len(), 31);
    assert_eq!(shown[29], "work / api lead: api 1");
    assert_eq!(shown[30], "work / General you: older in General");
    assert!(!state.timeline_has_earlier());
    assert!(state.show_earlier_timeline().is_empty());

    // A refresh of the newest page keeps how far back is loaded.
    state.apply_timeline(load_timeline(&core, state.timeline_projects()).await);
    assert_eq!(timeline_of(&state).len(), 31);
}

#[test]
fn earlier_chat_pages_retry_the_same_cursor_without_dropping_visible_history() {
    let mut state = AppState::paired(["work"]);
    let page = (1..=i64::from(PAGE))
        .map(|offset| said_by_lead(offset + 10, "General", "visible", (offset + 10) * 1_000))
        .collect();
    state.take_history("work", "General", page, true, PAGE);
    let before = state.earlier("work", "General").expect("full initial page");
    let shown = state.conversation("work", "General", &when());

    assert!(state.begin_earlier("work", "General", before));
    assert!(!state.begin_earlier("work", "General", before));
    assert_eq!(
        state.earlier_status("work", "General"),
        Some(&EarlierStatus::Loading)
    );
    assert_eq!(state.earlier_status("work", "Other project"), None);
    assert!(!state.apply_earlier(EarlierLoad {
        space: "work".into(),
        project: "General".into(),
        before,
        history: Err(ClientError::Unreachable {
            space: "work".into(),
            reason: "disconnected".into(),
        }),
        decision_records: Vec::new(),
    }));
    assert!(matches!(
        state.earlier_status("work", "General"),
        Some(EarlierStatus::Failed(why)) if why.contains("disconnected")
    ));
    assert_eq!(state.conversation("work", "General", &when()), shown);
    assert_eq!(state.earlier("work", "General"), Some(before));

    assert!(state.begin_earlier("work", "General", before));
    assert!(state.apply_earlier(EarlierLoad {
        space: "work".into(),
        project: "General".into(),
        before,
        history: Ok(vec![said_by_lead(1, "General", "earlier", 1_000)]),
        decision_records: Vec::new(),
    }));
    assert!(state.conversation("work", "General", &when()).len() > shown.len());
    assert_eq!(state.earlier("work", "General"), None);
    assert_eq!(state.earlier_status("work", "General"), None);
}

#[tokio::test]
async fn home_s_composer_stays_on_general_until_you_pick_another_project() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    assert_eq!(state.target(), Some(("work", "General")));
    // Writing in a project's own conversation does not move Home's composer.
    state.sent("work", "api", "From the api tab", EventId(9), when().now);
    assert_eq!(state.target(), Some(("work", "General")));
    assert_eq!(
        timeline_of(&state),
        ["work / api you: From the api tab"],
        "and the timeline has it at once"
    );
    state.set_target("work", "api");
    assert_eq!(state.target(), Some(("work", "api")));
}

#[tokio::test]
async fn the_space_lead_s_asks_and_the_replies_are_labeled_and_linked() {
    let work = FakeHub::new("Work", Vec::new());
    work.histories.lock().unwrap().extend([
        (
            "api".to_owned(),
            vec![
                ConversationEntry::SpaceLead {
                    event_id: EventId(5),
                    text: "Ship the refunds fix".to_owned(),
                    at: Timestamp::from_millis(2_000),
                },
                said_by_lead(1, "api", "Shipped", 3_000),
            ],
        ),
        (
            "General".to_owned(),
            vec![
                said_by_you(1, "Get refunds shipped", 1_000),
                ConversationEntry::ProjectReply {
                    event_id: EventId(6),
                    project: "api".to_owned(),
                    ask_event_id: Some(EventId(5)),
                    text: "The lead of api replied: Shipped".to_owned(),
                    at: Timestamp::from_millis(3_500),
                },
            ],
        ),
    ]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_timeline(load_timeline(&core, state.timeline_projects()).await);

    let lines = |project| {
        said(&state.conversation("work", project, &when()))
            .into_iter()
            .filter(|line| !line.starts_with("--"))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        lines("api"),
        ["General lead: Ship the refunds fix", "lead: Shipped"],
        "an ask is not yours"
    );
    assert_eq!(
        lines("General"),
        [
            "you: Get refunds shipped",
            "api lead: The lead of api replied: Shipped"
        ]
    );
    assert!(
        state
            .conversation("work", "General", &when())
            .iter()
            .any(|line| matches!(line, Line::ProjectReply { project, .. } if project == "api"))
    );
    assert_eq!(
        timeline_of(&state),
        [
            "work / General api lead: The lead of api replied: Shipped",
            "work / api lead: Shipped",
            "work / api General lead: Ship the refunds fix",
            "work / General you: Get refunds shipped",
        ]
    );
    let reply = state.timeline()[0];
    assert!(matches!(reply.spoken, Spoken::Said(_, _, Author::ProjectLead(from)) if from == "api"));
}

#[tokio::test]
async fn home_timeline_entries_have_stable_prose_ids_and_disclosure_for_said_messages() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    work.histories.lock().unwrap().insert(
        "General".to_owned(),
        vec![
            said_by_you(1, "See **T-0042** and `code`", 1_000),
            said_by_lead(1, "General", "Done", 2_000),
        ],
    );
    home.histories.lock().unwrap().insert(
        "General".to_owned(),
        vec![said_by_you(1, "Water plants", 1_500)],
    );
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_timeline(load_timeline(&core, state.timeline_projects()).await);

    let ids: Vec<String> = state
        .timeline()
        .iter()
        .map(TimelineEntry::prose_id)
        .collect();
    assert_eq!(
        ids,
        [
            "result-work-1",
            "timeline-said-home-1",
            "timeline-said-work-1",
        ]
    );
    let work_said_id = ids[2].clone();
    assert_eq!(
        markdown_source(&state.timeline()[2].text()),
        "See **[T-0042](threadlane:T-0042)** and `code`"
    );

    // Expanding a Spoken::Said entry uses its stable prose_id with ProseLimit::Result.
    assert_eq!(
        ProseLimit::Result.disclosure(state.message_expanded(&work_said_id), true),
        (Some(3), Some("Show more"))
    );
    state.toggle_message(&work_said_id);
    assert_eq!(
        ProseLimit::Result.disclosure(state.message_expanded(&work_said_id), true),
        (None, Some("Show less"))
    );
    assert!(!state.message_expanded("timeline-said-home-1"));

    // Adding a newer message shifts list indices without changing the existing prose_id.
    work.histories
        .lock()
        .unwrap()
        .get_mut("General")
        .unwrap()
        .push(said_by_you(2, "Follow-up", 3_000));
    state.apply_timeline(load_timeline(&core, state.timeline_projects()).await);
    assert_eq!(state.timeline()[3].prose_id(), work_said_id);
    assert!(state.message_expanded(&work_said_id));
}

#[tokio::test]
async fn inbox_timeline_loads_repositories_and_links_github_references_per_project() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    *work.repositories.lock().unwrap() = vec![Repository {
        id: RepositoryId(1),
        project_id: ProjectId(1),
        name: "threadlane".into(),
        remote_url: "https://github.com/wheregmis/threadlane.git".into(),
        default_branch: "main".into(),
        protected_branches: Vec::new(),
    }];
    *home.repositories.lock().unwrap() = vec![
        Repository {
            id: RepositoryId(1),
            project_id: ProjectId(1),
            name: "site".into(),
            remote_url: "git@github.com:acme/site.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        },
        Repository {
            id: RepositoryId(2),
            project_id: ProjectId(2),
            name: "notes".into(),
            remote_url: "/srv/git/notes".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        },
    ];
    work.histories.lock().unwrap().extend([
        (
            "api".to_owned(),
            vec![
                said_by_you(1, "Check #572", 1_000),
                said_by_lead(1, "api", "Merged #572", 2_000),
            ],
        ),
        (
            "General".to_owned(),
            vec![
                said_by_you(2, "Any news on #572?", 3_000),
                ConversationEntry::ProjectReply {
                    event_id: EventId(3),
                    project: "api".to_owned(),
                    ask_event_id: None,
                    text: "The lead of api replied: #572 is ready".to_owned(),
                    at: Timestamp::from_millis(4_000),
                },
            ],
        ),
    ]);
    home.histories.lock().unwrap().extend([
        (
            "api".to_owned(),
            vec![said_by_lead(1, "api", "Opened #572", 5_000)],
        ),
        (
            "General".to_owned(),
            vec![said_by_lead(2, "General", "Note #572", 6_000)],
        ),
    ]);
    *work.recent.lock().unwrap() = vec![account_notice(9, "quota", "Notice #572")];

    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    // Cold launch Inbox: only load_timeline runs (no load_project).
    state.apply_timeline(load_timeline(&core, state.timeline_projects()).await);

    assert_eq!(
        state.github_repository("work", "api").as_deref(),
        Some("wheregmis/threadlane")
    );
    assert_eq!(state.github_repository("work", "General"), None);
    assert_eq!(
        state.github_repository("home", "api").as_deref(),
        Some("acme/site")
    );
    assert_eq!(state.github_repository("home", "General"), None);

    let rendered: Vec<(String, String)> = state
        .timeline()
        .iter()
        .map(|entry| {
            let repo = entry
                .repository_project()
                .and_then(|project| state.github_repository(entry.space, project));
            (
                entry.prose_id(),
                markdown_source_for(&entry.text(), None, repo.as_deref()),
            )
        })
        .collect();
    assert_eq!(
        rendered,
        [
            ("result-home-2".to_owned(), "Note #572".to_owned()),
            (
                "result-home-1".to_owned(),
                "Opened [#572](https://github.com/acme/site/pull/572)".to_owned(),
            ),
            (
                "timeline-said-work-3".to_owned(),
                "The lead of api replied: [#572](https://github.com/wheregmis/threadlane/pull/572) is ready".to_owned(),
            ),
            ("timeline-said-work-2".to_owned(), "Any news on #572?".to_owned()),
            (
                "result-work-1".to_owned(),
                "Merged [#572](https://github.com/wheregmis/threadlane/pull/572)".to_owned(),
            ),
            (
                "timeline-said-work-1".to_owned(),
                "Check [#572](https://github.com/wheregmis/threadlane/pull/572)".to_owned(),
            ),
            ("result-work-9".to_owned(), "Notice #572".to_owned()),
        ]
    );
}

#[tokio::test]
async fn image_only_drafts_are_scoped_and_survive_undo_failure_and_history_reload() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let general = Destination::Lead("work".into(), "General".into());
    let other = Destination::Lead("work".into(), "api".into());
    let at = when().now;
    let image = ImageAttachment::new("reference.png".into(), vec![1, 2, 3]);
    state.loading_images(&general);
    assert!(!state.is_send_enabled(&general));
    state.attach_images(&general, Ok(vec![image.clone()]));
    assert!(state.is_send_enabled(&general));
    assert!(state.draft_images(&other).is_empty());

    let held = state.request_send(general.clone(), at).held.unwrap();
    assert!(
        matches!(state.conversation("work", "General", &when()).last(),
        Some(Line::Sending { images, .. }) if images == std::slice::from_ref(&image))
    );
    state.remove_image(&general, &image);
    assert!(state.undo_send(&general));
    assert_eq!(state.draft_images(&general), std::slice::from_ref(&image));
    assert!(state.tick_send(held).is_none());

    let submit = |state: &mut AppState| {
        state.request_send(general.clone(), at).held.unwrap();
        state.request_send(general.clone(), at).flushed.unwrap()
    };
    let send = submit(&mut state);
    state.finish_send(
        send,
        Err(ClientError::Unreachable {
            space: "work".into(),
            reason: "offline".into(),
        }),
    );
    assert_eq!(state.draft_images(&general), std::slice::from_ref(&image));

    let send = submit(&mut state);
    let result = send.deliver(&core).await;
    let event_id = result.as_ref().unwrap().accepted.event_id;
    let new_image = ImageAttachment::new("later.png".into(), vec![4, 5, 6]);
    state.attach_images(&general, Ok(vec![new_image.clone()]));
    state.finish_send(send, result);
    assert_eq!(state.draft_images(&general), &[new_image]);

    let history = ConversationEntry::You {
        event_id,
        text: String::new(),
        images: vec![image.clone()],
        at,
    };
    state.take_history("work", "General", vec![history], true, PAGE);
    assert!(
        matches!(state.conversation("work", "General", &when()).last(),
        Some(Line::You { images, .. }) if images == std::slice::from_ref(&image))
    );
    assert_eq!(
        state
            .timeline()
            .iter()
            .filter(|row| row.images == std::slice::from_ref(&image))
            .count(),
        1
    );
    assert!(state.conversation("work", "api", &when()).is_empty());
}

#[tokio::test]
async fn space_tasks_view_groups_sorts_newest_first_collapses_done_and_filters() {
    let make = |id: i64, title: &str, project: &str, agent: &str, status: TaskStatus, at: i64| {
        let mut summary = task(id, status, None);
        summary.task.title = title.into();
        summary.task.created_at = Timestamp::from_millis(at);
        summary.project = project.into();
        summary.agent = agent.into();
        summary.machine = Some("hub".into());
        summary.running_since = (status == TaskStatus::Running).then(|| Timestamp::from_millis(at));
        summary.completed_at =
            (status == TaskStatus::Done).then(|| Timestamp::from_millis(at + 60_000));
        summary
    };
    let tasks = vec![
        make(1, "Old done", "api", "Engineer", TaskStatus::Done, 100_000),
        make(2, "New done", "web", "Reviewer", TaskStatus::Done, 300_000),
        make(
            3,
            "Broken build",
            "api",
            "Engineer",
            TaskStatus::Failed,
            200_000,
        ),
        make(
            4,
            "Waiting on approval",
            "web",
            "Lead",
            TaskStatus::WaitingOnYou,
            150_000,
        ),
        make(
            5,
            "Active work",
            "api",
            "Engineer",
            TaskStatus::Running,
            250_000,
        ),
        make(
            6,
            "Queued work",
            "web",
            "Engineer",
            TaskStatus::Queued,
            180_000,
        ),
    ];
    let hub = FakeHub::new("Work", Vec::new());
    *hub.tasks.lock().expect("lock") = tasks;
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);

    let view = state.space_tasks_view("work", &when());
    assert_eq!(view.total, 6);
    assert_eq!(view.projects, vec!["api", "web"]);
    assert_eq!(view.agents, vec!["Engineer", "Lead", "Reviewer"]);
    let groups: Vec<TaskGroup> = view.sections.iter().map(|s| s.group).collect();
    assert_eq!(
        groups,
        vec![
            TaskGroup::NeedsYou,
            TaskGroup::Failed,
            TaskGroup::Running,
            TaskGroup::Queued,
            TaskGroup::Done,
        ]
    );
    // Done starts collapsed when active/failed work exists.
    let done = view.sections.last().unwrap();
    assert!(done.collapsed);
    assert_eq!(done.total, 2);
    assert!(done.rows.is_empty());

    // Expanding Done shows newest first and marks Done rows as quiet.
    state.toggle_done_tasks_expanded("work");
    let expanded = state.space_tasks_view("work", &when());
    let done_rows = &expanded.sections.last().unwrap().rows;
    assert_eq!(done_rows.len(), 2);
    assert_eq!(done_rows[0].id, TaskId(2));
    assert_eq!(done_rows[1].id, TaskId(1));
    assert!(done_rows[0].quiet);
    assert!(!expanded.sections[1].rows[0].quiet);

    // Filtering by project + status narrows sections cleanly.
    state.set_space_task_project_filter("work", Some("api".into()));
    state.set_space_task_status_filter("work", Some(TaskGroup::Failed));
    let filtered = state.space_tasks_view("work", &when());
    assert_eq!(filtered.matched, 1);
    assert_eq!(filtered.sections.len(), 1);
    assert_eq!(filtered.sections[0].rows[0].id, TaskId(3));

    state.clear_space_task_filter("work");
    assert!(!state.space_task_filter("work").is_active());
}

#[tokio::test]
async fn archived_tasks_leave_the_board_and_lists_but_can_be_shown_and_unarchived() {
    let mut archived = task(1, TaskStatus::Done, None);
    archived.task.archived_at = Some(Timestamp::from_millis(5));
    let work = FakeHub::new("Work", Vec::new());
    work.tasks.lock().expect("lock").extend([
        archived,
        task(2, TaskStatus::Done, None),
        task(3, TaskStatus::Running, None),
    ]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    let done = state
        .board("work", "api", &when())
        .into_iter()
        .find(|column| column.title == "Done")
        .unwrap();
    let ids: Vec<TaskId> = done.cards.iter().map(|card| card.id).collect();
    assert_eq!(ids, vec![TaskId(2)], "archived tasks are off the board");
    assert_eq!(done.count, 1);

    let view = state.space_tasks_view("work", &when());
    let section = |view: &SpaceTasksView, group| {
        view.sections
            .iter()
            .find(|section| section.group == group)
            .cloned()
    };
    let shelf = section(&view, TaskGroup::Archived).expect("an Archived section");
    assert!(shelf.collapsed, "out of the way until asked for");
    assert_eq!(shelf.total, 1);
    assert_eq!(section(&view, TaskGroup::Done).unwrap().total, 1);
    assert!(
        view.group_counts.contains(&(TaskGroup::Archived, 1)),
        "its own filter chip"
    );

    state.set_space_task_status_filter("work", Some(TaskGroup::Archived));
    let shown = state.space_tasks_view("work", &when());
    let rows = &section(&shown, TaskGroup::Archived).unwrap().rows;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].id, TaskId(1));
    assert!(rows[0].quiet);

    // Still opens in full.
    state.apply_task(load_task(&core, "work", TaskId(1)).await);
    assert!(
        state
            .task("work", TaskId(1))
            .unwrap()
            .summary
            .task
            .is_archived()
    );

    let restored = core
        .set_task_archived(Some("work"), "T-0001", false)
        .await
        .expect("unarchived");
    assert!(!restored.is_archived());
    state.clear_space_task_filter("work");
    state.apply(refresh(&core).await);
    let view = state.space_tasks_view("work", &when());
    assert!(section(&view, TaskGroup::Archived).is_none());
    assert_eq!(section(&view, TaskGroup::Done).unwrap().total, 2);

    let refused = core.set_task_archived(Some("work"), "T-0003", true).await;
    assert!(refused.is_err(), "only a finished task is archived");
}

#[tokio::test]
async fn settings_offer_archiving_choices_with_off_and_the_hub_value_selected() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    assert!(state.task_archiving_choices("work").is_err(), "loading");

    state.apply_task_archiving("work".into(), core.task_archiving(Some("work")).await);
    let choices = state.task_archiving_choices("work").unwrap();
    let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
    assert_eq!(labels, ["Off", "7 days", "14 days", "30 days", "90 days"]);
    let selected: Vec<u32> = choices
        .iter()
        .filter(|choice| choice.selected)
        .map(|choice| choice.days)
        .collect();
    assert_eq!(selected, [30], "the default");

    // A value set elsewhere is shown as its own choice.
    let set = core.set_task_archiving(Some("work"), 45).await;
    state.apply_task_archiving("work".into(), set);
    let choices = state.task_archiving_choices("work").unwrap();
    let chosen = choices.iter().find(|choice| choice.selected).unwrap();
    assert_eq!((chosen.days, chosen.label.as_str()), (45, "45 days"));
    assert_eq!(choices.len(), 6);

    state.apply_task_archiving(
        "work".into(),
        core.set_task_archiving(Some("work"), 0).await,
    );
    let off = state.task_archiving_choices("work").unwrap();
    assert!(off[0].selected && off[0].label == "Off");
}

#[tokio::test]
async fn settings_offer_version_choices_with_all_last_and_the_hub_value_selected() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    assert!(state.version_retention_choices("work").is_err(), "loading");

    state.apply_version_retention("work".into(), core.version_retention(Some("work")).await);
    let choices = state.version_retention_choices("work").unwrap();
    let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
    assert_eq!(labels, ["5", "10", "20", "50", "100", "All"]);
    let selected: Vec<u32> = choices
        .iter()
        .filter(|choice| choice.selected)
        .map(|choice| choice.versions)
        .collect();
    assert_eq!(selected, [20], "the default");

    // A value set elsewhere is shown as its own choice, in order.
    let set = core.set_version_retention(Some("work"), 30).await;
    state.apply_version_retention("work".into(), set);
    let choices = state.version_retention_choices("work").unwrap();
    let labels: Vec<&str> = choices.iter().map(|choice| choice.label.as_str()).collect();
    assert_eq!(labels, ["5", "10", "20", "30", "50", "100", "All"]);
    assert!(choices[3].selected);

    state.apply_version_retention(
        "work".into(),
        core.set_version_retention(Some("work"), 0).await,
    );
    let all = state.version_retention_choices("work").unwrap();
    assert!(all.last().unwrap().selected && all.last().unwrap().label == "All");
}

#[test]
fn a_task_deletion_card_shows_every_task_and_warning_before_approval() {
    let mut decision = decision(1, 100_000);
    decision.question = "Delete 2 tasks for good?".into();
    decision.tool = "delete_tasks".into();
    decision.context = "- T-0001 “One” (done)\n  ⚠ pull request https://github.com/o/r/pull/9 is not recorded as merged or closed\n- T-0002 “Two” (failed)\n  ⚠ its branch was never pushed\n\nDeleting removes their records.".into();
    decision.arguments = serde_json::json!({ "task_ids": ["T-0001", "T-0002"] });
    let card = AppState::decision_card(&Queued {
        space: "work".into(),
        decision: decision.clone(),
    });
    let context = card.context.unwrap();
    for shown in ["T-0001", "T-0002", "pull/9", "never pushed"] {
        assert!(context.contains(shown), "{shown} missing from {context}");
    }
    assert!(
        card.details
            .contains(&"Tasks (2): T-0001, T-0002".to_owned())
    );
    // Summary surfaces keep the first line only.
    assert_eq!(context_line(&decision), Some("- T-0001 “One” (done)"));
}

#[test]
fn decision_card_and_changes_extract_diff_preview_without_leaking_into_details() {
    let preview = threadlane_core::workspace::DiffPreview {
        repository: "threadlane".into(),
        base_branch: "main".into(),
        files: vec![threadlane_core::workspace::DiffFileStat {
            path: "crates/threadlane-desktop/src/tasks.rs".into(),
            insertions: 42,
            deletions: 7,
            binary: false,
        }],
        insertions: 42,
        deletions: 7,
        patch: "@@ -1,2 +1,3 @@\n+hello".into(),
        truncated: false,
    };
    let mut decision = decision(1, 100_000);
    decision.question = "Push branch threadlane/T-0001 of threadlane?".into();
    decision.tool = "publish_branch".into();
    decision.arguments = serde_json::json!({
        "repository": "threadlane",
        threadlane_core::link::DIFF_PREVIEW: preview,
    });
    let card = AppState::decision_card(&Queued {
        space: "work".into(),
        decision,
    });
    assert_eq!(card.diff.as_ref(), Some(&preview));
    assert!(
        card.details
            .iter()
            .all(|line| !line.contains("diff_preview"))
    );

    let mut summary = task(1, TaskStatus::Done, None);
    summary.task.title = "Ship diff preview".into();
    summary.task.result = Some(serde_json::json!({
        threadlane_core::link::MERGE_CHECKS: [threadlane_core::workspace::MergeCheck {
            repository: "threadlane".into(),
            branch: "main".into(),
            base: "abcdef1234567890".into(),
            revision: Some("1234567890abcdef".into()),
            conflicts: Vec::new(),
            diff: Some(preview.clone()),
            unchanged: false,
        }]
    }));
    let detail = TaskDetail {
        summary,
        branch: "threadlane/T-0001".into(),
        proposed_by: None,
        repositories: Vec::new(),
        stopped: false,
        runs: Vec::new(),
        reviews: Vec::new(),
        decisions: Vec::new(),
        messages: Vec::new(),
        related: Vec::new(),
        retry_after: None,
    };
    assert_eq!(changes(&detail).diffs, vec![preview]);
}

#[test]
fn prose_humanizes_iso_timestamps_and_long_shas_outside_code_and_urls() {
    // 2026-11-18 18:00 UTC, offset -5h -> 13:00 local.
    let now = parse_iso_utc("2026-11-18T18:00:00Z").unwrap();
    let local = When {
        now,
        offset_minutes: -300,
    };
    let input = "Merged 9667947bf370cfe005fb9f0553cbbdd6a1ce2c4b at 2026-11-18T17:19:47Z \
                 (keep `9667947bf370cfe005fb9f0553cbbdd6a1ce2c4b`, \
                 [commit](https://example.com/commit/bcee6b3ac19fc5a6d3039fd55d4813bdfd883568), \
                 2026-11-18T17:19:€Z, and \
                 https://github.com/org/repo/commit/9667947bf370cfe005fb9f0553cbbdd6a1ce2c4b).";
    let rendered = markdown_source_with_time(input, Some(&local));
    assert!(rendered.contains("Merged `9667947` at 12:19"), "{rendered}");
    assert!(
        rendered.contains("`9667947bf370cfe005fb9f0553cbbdd6a1ce2c4b`"),
        "{rendered}"
    );
    assert!(
        rendered.contains(
            "[commit](https://example.com/commit/bcee6b3ac19fc5a6d3039fd55d4813bdfd883568)"
        ),
        "{rendered}"
    );
    assert!(rendered.contains("2026-11-18T17:19:€Z"), "{rendered}");
    assert!(
        rendered.contains(
            "https://github.com/org/repo/commit/9667947bf370cfe005fb9f0553cbbdd6a1ce2c4b"
        ),
        "{rendered}"
    );
}

#[tokio::test]
async fn batched_refresh_supplies_the_project_board_and_the_tasks_tab_skips_chat() {
    let work = FakeHub::new("Work", Vec::new());
    work.batched_work.store(true, Ordering::SeqCst);
    work.tasks
        .lock()
        .unwrap()
        .push(task(7, TaskStatus::Queued, None));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    let refreshed = refresh(&core).await;
    let (tasks, lead) = refreshed.project_parts("work", "api");
    assert_eq!((tasks, lead), (true, true));
    assert_eq!(refreshed.project_parts("work", "General"), (true, true));
    state.apply(refreshed);
    assert_eq!(state.project_gap("work", "General", Part::Tasks), None);
    let loaded = load_project_tab(&core, "work", "api", Some(Tab::Tasks), tasks, lead).await;
    assert!(loaded.tasks.is_none());
    assert!(loaded.lead.is_none());
    assert!(loaded.history.is_none());
    assert!(loaded.recorded.is_none());
    assert!(loaded.rules.is_none());
    assert!(loaded.lead_runs.is_none());
    state.apply_project(loaded);
    assert_eq!(
        state.project("work", "api").unwrap().tasks[0].task.id,
        TaskId(7)
    );
    assert_eq!(work.project_task_requests.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn concurrent_refresh_yields_a_healthy_hub_without_waiting_for_slow_peers() {
    let names = ["one", "two", "three", "four", "five"];
    let hubs: Vec<_> = names
        .iter()
        .map(|name| FakeHub::new(name, Vec::new()))
        .collect();
    let pairs: Vec<_> = names.into_iter().zip(&hubs).collect();
    let (_dir, core) = core(&pairs);
    let mut state = AppState::paired(names.into_iter().chain(["old-pairing"]));
    let mut gates: Vec<_> = hubs
        .iter()
        .map(|hub| {
            let (started, watch) = oneshot::channel();
            let (release, blocked) = oneshot::channel();
            *hub.blocked_info.lock().unwrap() = Some((started, blocked));
            (watch, Some(release))
        })
        .collect();
    hubs[1].decisions.lock().unwrap().push(decision(2, 42));

    let (send, mut receive) = mpsc::unbounded_channel();
    let refresh = tokio::spawn(async move {
        refresh_each(&core, |_, part| send.send(part).is_ok()).await;
    });

    // The first four peers are all in flight, and the fifth waits for a slot.
    for (started, _) in &mut gates[..4] {
        tokio::time::timeout(Duration::from_secs(2), started)
            .await
            .expect("a slot should start")
            .unwrap();
    }
    assert!(matches!(
        gates[4].0.try_recv(),
        Err(oneshot::error::TryRecvError::Empty)
    ));

    // Free only the second slot. Its result appears while slot one is blocked.
    gates[1].1.take().unwrap().send(()).unwrap();
    let part = tokio::time::timeout(Duration::from_secs(2), receive.recv())
        .await
        .expect("the healthy peer should not be blocked")
        .unwrap();
    assert_eq!(part.refreshed_space(), Some("two"));
    state.checking_connections();
    state.apply_partial(part);
    assert!(state.checking_connections);
    assert_eq!(
        state.connection("two", &when()).unwrap().status,
        ConnectionStatus::Live
    );
    assert_eq!(
        state.connection("one", &when()).unwrap().status,
        ConnectionStatus::Reconnecting
    );
    assert_eq!(state.queue.len(), 1);

    tokio::time::timeout(Duration::from_secs(2), &mut gates[4].0)
        .await
        .expect("the first free slot should start another peer")
        .unwrap();
    for (_, release) in gates {
        if let Some(release) = release {
            release.send(()).unwrap();
        }
    }
    while let Some(part) = receive.recv().await {
        state.apply_partial(part);
    }
    refresh.await.unwrap();

    // Keep old pairings while only partial data is available; remove
    // them from the display when the complete roster has been confirmed.
    assert!(state.space("old-pairing").is_some());
    state.retain_paired_spaces(&names.map(str::to_owned));
    assert!(state.space("old-pairing").is_none());
    assert_eq!(
        state
            .spaces
            .iter()
            .map(|space| space.name.as_str())
            .collect::<Vec<_>>(),
        names
    );
    assert_eq!(state.queue.len(), 1);
    assert_eq!(state.queue[0].space, "two");
}

#[tokio::test]
async fn a_legacy_refresh_reuses_only_the_project_parts_it_supplied() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    assert_eq!(state.project_gap("work", "api", Part::Lead), None);
    assert_eq!(state.project_gap("work", "api", Part::Tasks), None);

    work.lead_fail.store(true, Ordering::SeqCst);
    let refreshed = refresh(&core).await;
    let (tasks, lead) = refreshed.project_parts("work", "api");
    assert_eq!((tasks, lead), (true, false));
    state.apply(refreshed);
    let loaded = load_project_tab(&core, "work", "api", Some(Tab::Tasks), tasks, lead).await;
    assert!(loaded.tasks.is_none());
    assert!(matches!(loaded.lead, Some(Err(_))));

    let mut older = load_project_tab(&core, "work", "api", Some(Tab::Tasks), false, false).await;
    older.keep_refreshed_parts((true, false));
    assert!(older.tasks.is_none());
    assert!(matches!(older.lead, Some(Err(_))));

    work.projects_fail.store(true, Ordering::SeqCst);
    assert_eq!(
        refresh(&core).await.project_parts("work", "api"),
        (false, false)
    );
}

#[test]
fn task_dag_layers_dependencies_highlights_bottlenecks_and_classifies_edges() {
    let mut t1 = task(1, TaskStatus::Done, None);
    t1.task.title = "Foundation".into();

    let mut t2 = task(2, TaskStatus::Running, None);
    t2.task.title = "Build feature".into();
    t2.task.depends_on = vec![TaskId(1)];

    let mut t3 = task(3, TaskStatus::Queued, None);
    t3.task.title = "Ship feature".into();
    t3.task.depends_on = vec![TaskId(2)];

    let mut t4 = task(4, TaskStatus::Failed, None);
    t4.task.title = "Broken step".into();
    t4.task.depends_on = vec![TaskId(1)];

    let mut t5 = task(5, TaskStatus::Queued, None);
    t5.task.title = "Blocked downstream".into();
    t5.task.depends_on = vec![TaskId(4)];

    let dag = build_task_dag(&[t1, t2, t3, t4, t5], &when());
    assert!(dag.has_dependencies);
    assert_eq!(dag.nodes.len(), 5);
    assert_eq!(dag.edges.len(), 4);

    let node = |id: i64| dag.nodes.iter().find(|n| n.id == TaskId(id)).unwrap();
    assert_eq!(node(1).layer, 0);
    assert_eq!(node(2).layer, 1);
    assert_eq!(node(3).layer, 2);
    assert_eq!(node(4).layer, 1);
    assert_eq!(node(5).layer, 2);

    // T-0002 (Running -> Queued T-0003) and T-0004 (Failed -> Queued T-0005) are bottlenecks.
    assert!(!node(1).is_bottleneck);
    assert!(node(2).is_bottleneck);
    assert_eq!(node(2).downstream_blocked, 1);
    assert!(node(4).is_bottleneck);
    assert_eq!(node(4).downstream_blocked, 1);
    assert_eq!(dag.bottlenecks, 2);

    let edge = |from: i64, to: i64| {
        let id = format!("edge-{}-{}", TaskId(from), TaskId(to));
        dag.edges.iter().find(|e| e.id == id).unwrap().state
    };
    assert_eq!(edge(1, 2), EdgeState::Active);
    assert_eq!(edge(2, 3), EdgeState::Active);
    assert_eq!(edge(1, 4), EdgeState::Satisfied);
    assert_eq!(edge(4, 5), EdgeState::Blocked);
    assert_eq!(dag.active_edges, 2);
}

#[test]
fn task_dag_handles_cycles_and_flat_lists_without_panicking() {
    let mut a = task(10, TaskStatus::Queued, None);
    a.task.depends_on = vec![TaskId(11)];
    let mut b = task(11, TaskStatus::Queued, None);
    b.task.depends_on = vec![TaskId(10)];
    let cyclic = build_task_dag(&[a, b], &when());
    assert_eq!(cyclic.nodes.len(), 2);
    // Root must never be counted in its own downstream_blocked count.
    for node in &cyclic.nodes {
        assert_eq!(node.downstream_blocked, 1);
    }

    let flat = build_task_dag(
        &[
            task(1, TaskStatus::Done, None),
            task(2, TaskStatus::Running, None),
        ],
        &when(),
    );
    assert!(!flat.has_dependencies);
    assert_eq!(flat.nodes.len(), 2);
    assert!(flat.edges.is_empty());
}

#[tokio::test]
async fn agent_topology_builds_three_tier_org_and_lights_up_active_delegations() {
    let mut running = task(21, TaskStatus::Running, None);
    running.project = "api".into();
    running.agent = "Engineer".into();
    let hub = FakeHub::new("Work", Vec::new());
    hub.agents.lock().expect("lock").push(Agent {
        id: AgentId(1),
        name: "Engineer".into(),
        role: "engineer".into(),
        instructions: String::new(),
        backends: vec![BackendKind::Claude],
        models: Default::default(),
        tools: serde_json::json!([]),
        requirements: Default::default(),
        skills: Vec::new(),
        playbooks: Vec::new(),
    });
    *hub.tasks.lock().expect("lock") = vec![running];
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);

    let topo = state.agent_topology("work", None, &when());
    assert!(topo.nodes.iter().any(|n| matches!(
        n.kind,
        TopologyNodeKind::SpaceLead { ref space } if space == "work"
    )));
    assert!(topo.nodes.iter().any(|n| matches!(
        n.kind,
        TopologyNodeKind::Project { ref project, .. } if project == "api"
    )));
    assert!(topo.nodes.iter().any(|n| matches!(
        n.kind,
        TopologyNodeKind::Agent { ref agent, .. } if agent == "Engineer"
    )));
    assert!(
        topo.edges
            .iter()
            .any(|e| e.state == EdgeState::Active && e.label.as_deref() == Some("T-0021"))
    );
    assert!(topo.active_delegations >= 1);

    // Toggling an agent selects and deselects it for the inline autonomy dial.
    state.toggle_topology_agent("work", "Engineer");
    assert_eq!(state.topology_selected_agent(), Some(("work", "Engineer")));
    state.set_topology_project("work", Some("api".into()));
    state.space_removed("work");
    assert_eq!(state.topology_project("work"), None);
    assert_eq!(state.topology_selected_agent(), None);
}

#[tokio::test]
async fn team_cards_show_each_backend_model_and_cut_long_names() {
    let hub = FakeHub::new("Work", Vec::new());
    hub.agents.lock().expect("lock").push(Agent {
        id: AgentId(1),
        name: "Engineer".into(),
        role: "engineer".into(),
        instructions: String::new(),
        backends: vec![BackendKind::Claude, BackendKind::Codex],
        models: json!({"claude": "claude-opus-5-5-extended-thinking", "codex": "gpt-5"}),
        tools: json!([]),
        requirements: Default::default(),
        skills: Vec::new(),
        playbooks: Vec::new(),
    });
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);

    let space = state.space("work").expect("space");
    let agent = &space.agents[0];
    assert_eq!(
        backend_summary(agent, space.default_models()),
        (
            "claude · claude-opus-5-5-exte… → codex · gpt-5".to_owned(),
            "claude · claude-opus-5-5-extended-thinking → codex · gpt-5".to_owned(),
        )
    );
    let topo = state.agent_topology("work", None, &when());
    let card = topo
        .nodes
        .iter()
        .find(|n| matches!(n.kind, TopologyNodeKind::Agent { .. }))
        .expect("agent card");
    assert_eq!(
        card.subtitle,
        "engineer · claude · claude-opus-5-5-exte… → codex · gpt-5"
    );
    assert_eq!(
        card.tooltip.as_deref(),
        Some("engineer · claude · claude-opus-5-5-extended-thinking → codex · gpt-5")
    );

    // No order is any backend, each at its own model or its default (#630).
    let mut any = agent.clone();
    any.backends.clear();
    any.models = json!({"codex": "gpt-5"});
    let none = BTreeMap::new();
    assert_eq!(
        backend_summary(&any, &none).0,
        "Any backend: claude · default model, codex · gpt-5, antigravity · default model, opencode · default model"
    );

    // The hub's configured default shows for a backend the agent sets no model for.
    *hub.default_models.lock().expect("lock") =
        BTreeMap::from([(BackendKind::Claude, "sonnet".to_owned())]);
    state.apply(refresh(&core).await);
    let space = state.space("work").expect("space");
    assert_eq!(
        backend_summary(&any, space.default_models()).0,
        "Any backend: claude · sonnet (default), codex · gpt-5, antigravity · default model, opencode · default model"
    );
}

#[tokio::test]
async fn agent_topology_shows_general_handoffs_and_keeps_queued_lead_edge_pending() {
    let mut general_run = task(30, TaskStatus::Running, None);
    general_run.project = "General".into();
    general_run.agent = "Engineer".into();
    let mut queued_api = task(31, TaskStatus::Queued, None);
    queued_api.project = "api".into();
    queued_api.agent = "Engineer".into();
    let hub = FakeHub::new("Work", Vec::new());
    hub.agents.lock().expect("lock").push(Agent {
        id: AgentId(1),
        name: "Engineer".into(),
        role: "engineer".into(),
        instructions: String::new(),
        backends: vec![BackendKind::Claude],
        models: Default::default(),
        tools: serde_json::json!([]),
        requirements: Default::default(),
        skills: Vec::new(),
        playbooks: Vec::new(),
    });
    *hub.tasks.lock().expect("lock") = vec![general_run, queued_api];
    let (_dir, core) = core(&[("work", &hub)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);

    let topo = state.agent_topology("work", None, &when());
    // General task lights up a direct Space Lead -> Engineer edge in All projects.
    assert!(
        topo.edges
            .iter()
            .any(|e| e.id == "topo-edge-general-Engineer"
                && e.state == EdgeState::Active
                && e.label.as_deref() == Some("T-0030"))
    );
    // Queued work in api alone must not animate the Space Lead -> api edge.
    let lead_api = topo
        .edges
        .iter()
        .find(|e| e.id == "topo-edge-lead-api")
        .unwrap();
    assert_eq!(lead_api.state, EdgeState::Pending);
}

#[test]
fn quiet_update_detector_flags_internal_no_op_messages_only() {
    assert!(is_quiet_update(
        "I didn't send a message. T-0066 found no issues."
    ));
    assert!(is_quiet_update(
        "I didn’t message the user. Nothing new to tell them."
    ));
    assert!(is_quiet_update("No message sent. Waiting on CI."));
    assert!(!is_quiet_update(
        "I've queued T-0069 for the Backend Developer."
    ));
}

#[test]
fn a_label_rule_reads_as_labelling_issues_in_the_repository() {
    assert_eq!(
        allows("label_issue", &json!({ "repository": "app" })),
        "label issues in app"
    );
}

#[tokio::test]
async fn space_skills_crud_versioning_rollback_and_mentions() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    assert!(state.skills_loading("work"));

    let v1 = save_skill(&core, "work", "rust-review", "# Review v1".into()).await;
    let (note, content) = state.apply_skill_change(v1).expect("v1 saved");
    assert!(note.contains("/skill:rust-review (v1)"), "{note}");
    assert_eq!(content.as_deref(), Some("# Review v1"));

    let stale = load_skills(&core, "work", Some("rust-review".to_owned())).await;
    let v2 = save_skill(&core, "work", "rust-review", "# Review v2".into()).await;
    state.apply_skill_change(v2).expect("v2 saved");
    // A load that read v1 before the save finished must not bring v1 back.
    state.apply_skills(stale);
    assert_eq!(state.space_skills("work")[0].content, "# Review v2");

    let loaded = load_skills(&core, "work", Some("rust-review".to_owned())).await;
    state.apply_skills(loaded);
    assert!(!state.skills_loading("work"));
    assert_eq!(state.space_skills("work").len(), 1);
    assert_eq!(state.skill_selected_slug("work"), Some("rust-review"));
    assert_eq!(
        state.skill_selected("work").expect("selected").content,
        "# Review v2"
    );

    let rows = state.skill_version_rows("work", &when());
    assert_eq!(rows.len(), 2);
    assert!(rows[0].current && rows[0].version == 2);
    assert!(!rows[1].current && rows[1].version == 1);

    state.inspect_skill_version("work", Some(1));
    assert_eq!(
        state
            .skill_inspected("work")
            .expect("inspected")
            .content
            .as_str(),
        "# Review v1"
    );

    let restored = restore_skill_version(&core, "work", "rust-review", 1).await;
    let (note, next) = state.apply_skill_change(restored).expect("restored");
    assert!(note.contains("(v3)"), "{note}");
    assert_eq!(next.as_deref(), Some("# Review v1"));
    assert_eq!(state.skill_inspected("work"), None);

    let deleted = delete_skill(&core, "work", "rust-review").await;
    let (note, next) = state.apply_skill_change(deleted).expect("deleted");
    assert!(note.contains("Deleted skill /skill:rust-review"), "{note}");
    assert!(next.is_none());
    assert!(state.space_skills("work").is_empty());

    assert_eq!(
        append_skill_mention("", "rust-review"),
        "/skill:rust-review "
    );
    assert_eq!(
        append_skill_mention("Audit this diff", "rust-review"),
        "Audit this diff /skill:rust-review"
    );
    assert_eq!(
        append_skill_mention("Audit this diff /skill:rust-review", "rust-review"),
        "Audit this diff /skill:rust-review"
    );
    assert_eq!(
        remove_skill_mention("Audit this /skill:rust-review diff please", "rust-review"),
        "Audit this diff please"
    );
    assert_eq!(
        remove_skill_mention(
            "Run /skill:release-notes\n```py\ndef f():\n    return 1\n```",
            "release-notes"
        ),
        "Run\n```py\ndef f():\n    return 1\n```"
    );
    assert_eq!(
        toggle_skill_mention("Ship /skill:release-notes now", "release-notes"),
        "Ship now"
    );
    assert_eq!(
        toggle_skill_mention("Ship now", "release-notes"),
        "Ship now /skill:release-notes"
    );
}

#[tokio::test]
async fn agent_playbooks_form_edit_and_used_by() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);

    state.open_agent_form("work");
    state
        .agent_form_mut()
        .playbooks
        .push("rust-pr-review".to_owned());
    state
        .agent_form_mut()
        .playbooks
        .push("release-notes".to_owned());
    state
        .agent_form_mut()
        .playbooks
        .retain(|slug| slug != "release-notes");
    assert_eq!(state.agent_form().playbooks, vec!["rust-pr-review"]);

    work.org(OrgRequest::CreateAgentWithSkills {
        name: "Reviewer".into(),
        role: "reviewer".into(),
        instructions: "Review.".into(),
        backends: vec![BackendKind::Claude],
        models: Default::default(),
        skills: Vec::new(),
        playbooks: state.agent_form().playbooks.clone(),
    })
    .await
    .expect("created");
    state.apply(refresh(&core).await);

    let used_by = state.skill_used_by("work", "rust-pr-review");
    assert_eq!(used_by.len(), 1);
    assert_eq!(used_by[0].name, "Reviewer");

    let fields = state.open_agent_edit("work", "Reviewer").expect("open");
    assert_eq!(
        state.agent_edit().expect("edit").playbooks,
        vec!["rust-pr-review"]
    );
    assert_eq!(state.agent_update(&fields), Ok(None));

    state
        .agent_edit_mut()
        .expect("edit")
        .playbooks
        .push("release-notes".to_owned());
    let request = state
        .agent_update(&fields)
        .expect("valid")
        .expect("changed");
    assert_eq!(
        request,
        OrgRequest::UpdateAgent {
            agent: "Reviewer".into(),
            name: None,
            role: None,
            instructions: None,
            backends: None,
            models: None,
            skills: None,
            playbooks: Some(vec!["rust-pr-review".into(), "release-notes".into()]),
        }
    );
    core.update_agent(Some("work"), request)
        .await
        .expect("updated");
    state.apply(refresh(&core).await);
    assert_eq!(
        state.skill_used_by("work", "release-notes")[0].name,
        "Reviewer"
    );

    state.open_skill_view("work", "rust-pr-review");
    assert_eq!(state.team_view_mode, TeamViewMode::Skills);
    assert_eq!(state.skills_space(), Some("work"));
}

#[tokio::test]
async fn task_playbooks_appear_in_spec_board_cards_and_header() {
    let work = FakeHub::new("Work", Vec::new());
    work.org(OrgRequest::CreateAgentWithSkills {
        name: "Reviewer".into(),
        role: "reviewer".into(),
        instructions: "Review.".into(),
        backends: vec![BackendKind::Claude],
        models: Default::default(),
        skills: Vec::new(),
        playbooks: vec!["rust-pr-review".into()],
    })
    .await
    .expect("agent");
    work.bindings
        .lock()
        .expect("lock")
        .push(binding("Reviewer", Mode::OnRequest));

    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    state.open_task_form("work", "api", true);
    state.task_form_mut().agent = Some("Reviewer".into());
    state.task_form_mut().toggle_playbook("rust-pr-review");
    state.task_form_mut().toggle_playbook("release-notes");
    let spec = state
        .task_spec("work", "api", "Check PR", "Audit diffs")
        .expect("valid");
    assert_eq!(
        spec.playbooks,
        vec!["rust-pr-review".to_owned(), "release-notes".to_owned()]
    );

    let created = core.create_task(Some("work"), spec).await.expect("created");
    assert_eq!(
        created.playbooks,
        vec!["rust-pr-review".to_owned(), "release-notes".to_owned()]
    );

    state.apply_project(load_project(&core, "work", "api").await);
    let board = state.board("work", "api", &when());
    assert_eq!(
        board[0].cards[0].playbooks,
        vec!["rust-pr-review".to_owned(), "release-notes".to_owned()]
    );

    state.apply_task(load_task(&core, "work", created.id).await);
    let header = task_header(state.task("work", created.id).expect("detail"), &when());
    assert_eq!(
        header.playbooks,
        vec!["rust-pr-review".to_owned(), "release-notes".to_owned()]
    );
}

fn pull(number: u64, status: PullRequestStatus, conflicted: bool) -> TaskPullRequest {
    use threadlane_core::client::TaskCheckRun;
    TaskPullRequest {
        repository: "acme/api".into(),
        number,
        url: format!("https://github.com/acme/api/pull/{number}"),
        status,
        head_sha: "a".repeat(40),
        checks: [
            ("fmt", CheckStatus::Passing),
            ("test", CheckStatus::Running),
            ("clippy", CheckStatus::Passing),
        ]
        .map(|(name, status)| TaskCheckRun {
            name: name.into(),
            status,
        })
        .into(),
        mergeable_state: if conflicted { "dirty" } else { "clean" }.into(),
        conflicted,
        refreshed_at: Timestamp::from_millis(0),
    }
}

#[tokio::test]
async fn a_task_and_its_board_show_each_pull_request_with_its_checks() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().unwrap() = vec![
        task(1, TaskStatus::Done, None),
        task(2, TaskStatus::Running, None),
        task(3, TaskStatus::Queued, None),
    ];
    work.pulls
        .lock()
        .unwrap()
        .insert(TaskId(2), vec![pull(42, PullRequestStatus::Draft, true)]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();

    state.apply_task(load_task_overview(&core, "work", TaskId(2)).await);
    assert!(state.task("work", TaskId(2)).is_some(), "the task loaded");
    let pulls = state.task_pulls("work", TaskId(2));
    assert_eq!(pulls.len(), 1);
    assert_eq!(pull_label(&pulls[0]), "#42 Draft");
    assert!(pulls[0].conflicted);
    let pills: Vec<_> = check_counts(&pulls[0].checks)
        .into_iter()
        .map(|(status, n)| check_label(status, n))
        .collect();
    assert_eq!(pills, ["2 passing", "1 running"]);

    // The board asks for open tasks first, newest first, then ended ones.
    state.apply_project(load_project(&core, "work", "api").await);
    let candidates = state.pull_candidates("work", "api");
    assert_eq!(candidates, [TaskId(3), TaskId(2), TaskId(1)]);
    work.pulls
        .lock()
        .unwrap()
        .insert(TaskId(1), vec![pull(7, PullRequestStatus::Merged, false)]);
    state.apply_pulls(load_pulls(&core, "work", candidates).await);
    assert_eq!(
        pull_label(&state.task_pulls("work", TaskId(1))[0]),
        "#7 Merged"
    );
    assert!(state.task_pulls("work", TaskId(3)).is_empty());

    // A hub that cannot be reached keeps the strip that was shown.
    work.down.store(true, Ordering::SeqCst);
    state.apply_pulls(load_pulls(&core, "work", [TaskId(1)]).await);
    assert_eq!(state.task_pulls("work", TaskId(1)).len(), 1);
}

#[tokio::test]
async fn the_review_walks_a_tasks_files_and_quotes_a_hunk_into_its_draft() {
    use threadlane_core::github::PullRequestFile;
    let work = FakeHub::new("Work", Vec::new());
    let mut done = task(4, TaskStatus::Done, None);
    // Before its pull request files load, the merge-check preview shows.
    done.task.result = Some(json!({ "merge": [{
        "repository": "api",
        "branch": "main",
        "base": "b".repeat(40),
        "conflicts": [],
        "diff": {
            "repository": "api",
            "base_branch": "main",
            "files": [{ "path": "src/lib.rs", "insertions": 1, "deletions": 1, "binary": false }],
            "insertions": 1,
            "deletions": 1,
            "patch": "diff --git a/src/lib.rs b/src/lib.rs\n@@ -1,2 +1,2 @@\n-old\n+new\n same\n"
        }
    }]}));
    *work.tasks.lock().unwrap() = vec![done];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_task(load_task(&core, "work", TaskId(4)).await);
    state.open_review("work", TaskId(4));
    assert!(state.review("work", TaskId(5)).is_none());

    // An older hub cannot list the files: the preview stays.
    state.apply_pull_files(load_pull_files(&core, "work", TaskId(4)).await);
    let files = state.review_files("work", TaskId(4));
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].hunks[0].lines.len(), 3);

    // A hub that lists no files says why.
    work.pull_files
        .lock()
        .unwrap()
        .insert(TaskId(4), Vec::new());
    state.apply_pull_files(load_pull_files(&core, "work", TaskId(4)).await);
    assert_eq!(
        state.pull_files_note("work", TaskId(4)).as_deref(),
        Some("This task has no pull request yet.")
    );

    let file = |path: &str, patch: Option<&str>| PullRequestFile {
        path: path.into(),
        previous_path: None,
        status: "modified".into(),
        additions: 2,
        deletions: 1,
        patch: patch.map(str::to_owned),
    };
    work.pull_files.lock().unwrap().insert(
        TaskId(4),
        vec![
            threadlane_core::client::PullRequestFiles {
                repository: "acme/api".into(),
                number: 42,
                head_sha: "a".repeat(40),
                files: vec![
                    file("src/lib.rs", Some("@@ -3,2 +3,3 @@ fn a\n x\n-y\n+z\n+w\n")),
                    file("logo.png", None),
                ],
            },
            threadlane_core::client::PullRequestFiles {
                repository: "acme/web".into(),
                number: 9,
                head_sha: "c".repeat(40),
                files: vec![file("src/lib.rs", None)],
            },
        ],
    );
    work.pulls.lock().unwrap().insert(
        TaskId(4),
        vec![
            pull(42, PullRequestStatus::Open, false),
            TaskPullRequest {
                repository: "acme/web".into(),
                head_sha: "c".repeat(40),
                ..pull(9, PullRequestStatus::Open, false)
            },
        ],
    );
    state.apply_task(load_task(&core, "work", TaskId(4)).await);
    state.apply_pull_files(load_pull_files(&core, "work", TaskId(4)).await);
    assert_eq!(state.pull_files_note("work", TaskId(4)), None);
    assert!(!state.review_files_stale("work", TaskId(4)));
    let files = state.review_files("work", TaskId(4));
    assert_eq!(
        files
            .iter()
            .map(|f| (f.repository.as_str(), f.path.as_str()))
            .collect::<Vec<_>>(),
        [
            ("acme/api", "src/lib.rs"),
            ("acme/api", "logo.png"),
            ("acme/web", "src/lib.rs")
        ],
        "one path in two repositories stays two files"
    );
    assert!(files[1].hunks.is_empty());
    assert_eq!(
        quote(&files[2], None),
        "In acme/web `src/lib.rs` (+2 -1):\n"
    );

    // A pull request that moves to a new head makes the files stale.
    work.pulls.lock().unwrap().get_mut(&TaskId(4)).unwrap()[0].head_sha = "d".repeat(40);
    state.apply_task(load_task(&core, "work", TaskId(4)).await);
    assert!(state.review_files_stale("work", TaskId(4)));

    // Per-file navigation stays within the files; the layout toggles.
    state.select_review_file(9);
    assert_eq!(state.review("work", TaskId(4)).unwrap().file, 2);
    state.toggle_review_split();
    assert!(state.review("work", TaskId(4)).unwrap().split);

    let to = Destination::Task("work".into(), TaskId(4));
    state.edit_draft(&to, "Please fix:");
    state.quote_into_draft(&to, &quote(&files[0], Some(&files[0].hunks[0])));
    assert_eq!(
        state.draft(&to),
        "Please fix:\n\nIn acme/api `src/lib.rs` @@ -3,2 +3,3 @@ fn a:\n```diff\n x\n-y\n+z\n+w\n```\n\n"
    );
    assert!(state.is_send_enabled(&to));

    state.close_review();
    assert!(state.review("work", TaskId(4)).is_none());
    assert!(
        !state.review_files_stale("work", TaskId(4)),
        "only an open review reloads"
    );
}

#[tokio::test]
async fn the_task_picker_puts_an_exact_id_then_active_work_of_this_project_first() {
    let work = FakeHub::new("Work", Vec::new());
    {
        let mut tasks = work.tasks.lock().expect("lock");
        for (id, title, project, status, created) in [
            (1, "Fix login", "api", TaskStatus::Done, 1_000),
            (2, "Fix login page", "web", TaskStatus::Running, 5_000),
            (3, "Fix login flow", "api", TaskStatus::Queued, 3_000),
            (4, "Fix login flow", "api", TaskStatus::Done, 9_000),
            (5, "Fix login", "api", TaskStatus::Queued, 2_000),
        ] {
            let mut summary = task(id, status, None);
            summary.task.title = title.to_owned();
            summary.task.created_at = Timestamp::from_millis(created);
            summary.running_since = None;
            summary.project = project.to_owned();
            tasks.push(summary);
        }
    }
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    let to = Destination::Lead("work".into(), "api".into());
    let ids = |query: &str| -> Vec<i64> {
        let mention = mention_at(query, query.len()).expect("mention");
        state
            .mention_items(&to, &mention)
            .iter()
            .map(|item| match item {
                MentionItem::Task(task) => task.id.get(),
                MentionItem::Agent(_) => panic!("agent"),
            })
            .collect()
    };
    // Similar titles: active work here, newest first, then this project's
    // finished work, then other projects.
    assert_eq!(ids("#login"), [3, 5, 4, 1, 2]);
    // An exact ID wins though it is old and finished.
    assert_eq!(ids("#T-0001").first(), Some(&1));
    let to_web = Destination::Lead("work".into(), "web".into());
    let mention = mention_at("#T-0004", 7).expect("mention");
    assert_eq!(
        state.mention_items(&to_web, &mention).first(),
        Some(&MentionItem::Task(MentionTask {
            id: TaskId(4),
            title: "Fix login flow".to_owned(),
            project: "api".to_owned(),
            status: "Done",
        })),
        "an exact ID from another project still wins, and its row names that project"
    );
    // A pick still inserts only the reference.
    let first = state
        .mention_items(&to, &mention_at("#login", 6).expect("mention"))
        .remove(0);
    assert_eq!(first.insert(), "#T-0003");
}

#[tokio::test]
async fn an_agent_mention_dispatches_a_task_with_the_thread_and_referenced_tasks() {
    let work = FakeHub::new("Work", Vec::new());
    {
        let mut tasks = work.tasks.lock().expect("lock");
        tasks.push(task(1, TaskStatus::Running, None));
        let mut done = task(2, TaskStatus::Done, None);
        done.task.title = "Fix login".to_owned();
        done.task.goal = "Make login pass".to_owned();
        tasks.push(done);
    }
    work.bindings.lock().expect("lock").extend([
        binding("Lead", Mode::OnRequest),
        binding("Engineer", Mode::Assisted),
        binding("Reviewer", Mode::Assisted),
        binding("Idle", Mode::Off),
    ]);
    let (dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.set_client_dir(dir.path().to_owned());
    state.set_hold_messages(false).unwrap();
    state.apply(refresh(&core).await);
    state.apply_modes(load_modes(&core, vec![("work".into(), "api".into())]).await);
    let to = Destination::Lead("work".into(), "api".into());

    let agents = state.mention_agents(&to);
    let named: Vec<(&str, bool)> = agents.iter().map(|a| (a.name.as_str(), a.busy)).collect();
    assert_eq!(
        named,
        [("Engineer", true), ("Reviewer", false)],
        "lead and Off left out"
    );
    let query = mention_at("@rev", 4).expect("mention");
    assert!(matches!(
        state.mention_items(&to, &query).first(),
        Some(MentionItem::Agent(agent)) if agent.name == "Reviewer"
    ));
    let query = mention_at("#login", 6).expect("mention");
    assert_eq!(
        state.mention_items(&to, &query),
        [MentionItem::Task(MentionTask {
            id: TaskId(2),
            title: "Fix login".to_owned(),
            project: "api".to_owned(),
            status: "Done",
        })]
    );

    state.edit_draft(&to, "check it");
    assert_eq!(state.mention_hint(&to), None);
    state.edit_draft(&to, "@Reviewer check #T-0002 please");
    assert_eq!(state.mention_hint(&to), None, "typed, not picked");
    state.pick_agent(&to, "Reviewer", 0);
    assert_eq!(
        state.mention_hint(&to).as_deref(),
        Some("Goes to @Reviewer as a new task, not the lead.")
    );
    let task_to = Destination::Task("work".into(), TaskId(1));
    state.edit_draft(&task_to, "@Engineer @Reviewer look");
    state.pick_agent(&task_to, "Engineer", 0);
    state.pick_agent(&task_to, "Reviewer", 10);
    assert_eq!(
        state.task_hint("work", TaskId(1)),
        "Goes to @Engineer and @Reviewer as new tasks, not T-0001."
    );

    let send = state
        .request_send(to.clone(), Timestamp::from_millis(5_000))
        .immediate
        .expect("sent now");
    assert_eq!(send.dispatch.len(), 1);
    assert_eq!(
        state.outgoing().count(),
        0,
        "a dispatch is not shown as a message"
    );
    let (started, result) = send.dispatch(&core).await;
    state.finish_dispatch(send, &started, result);
    assert_eq!(state.draft(&to), "");
    assert!(state.picked_agents(&to).is_empty());
    let tasks = work.tasks.lock().expect("lock");
    let created = tasks.last().expect("created");
    assert_eq!(created.agent, "Reviewer");
    assert_eq!(created.task.title, "check #T-0002 please");
    let goal = &created.task.goal;
    assert!(goal.starts_with("@Reviewer check #T-0002 please"), "{goal}");
    assert!(goal.contains("Asked from the api chat."), "{goal}");
    assert!(goal.contains("Referenced T-0002 \"Fix login\""), "{goal}");
    assert!(goal.contains("Make login pass"), "{goal}");
}

/// A space `work` with Engineer and Reviewer bound in `api`, its lead chat
/// as the destination, and holds off.
async fn mention_space() -> (Arc<FakeHub>, TempDir, ClientCore, AppState, Destination) {
    let work = FakeHub::new("Work", Vec::new());
    work.bindings.lock().expect("lock").extend([
        binding("Lead", Mode::OnRequest),
        binding("Engineer", Mode::Assisted),
        binding("Reviewer", Mode::Assisted),
    ]);
    let (dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.set_client_dir(dir.path().to_owned());
    state.set_hold_messages(false).unwrap();
    state.apply(refresh(&core).await);
    state.apply_modes(load_modes(&core, vec![("work".into(), "api".into())]).await);
    (
        work,
        dir,
        core,
        state,
        Destination::Lead("work".into(), "api".into()),
    )
}

#[tokio::test]
async fn only_a_picked_agent_chip_dispatches() {
    let (_work, _dir, _core, mut state, to) = mention_space().await;
    state.edit_draft(&to, "ask @Reviewer later");
    assert_eq!(state.mention_hint(&to), None);
    let send = state
        .request_send(to.clone(), Timestamp::from_millis(5_000))
        .immediate
        .expect("sent now");
    assert!(send.dispatch.is_empty(), "typed text goes to the lead");
    assert_eq!(state.outgoing().count(), 1);

    let task_to = to;
    state.edit_draft(&task_to, "@Reviewer @Engineer look");
    state.pick_agent(&task_to, "Reviewer", 0);
    assert_eq!(
        state.mentioned_agents(&task_to, "@Reviewer @Engineer look"),
        ["Reviewer"]
    );
    state.edit_draft(&task_to, "@Reviewe @Engineer look");
    assert!(state.picked_agents(&task_to).is_empty(), "editing un-picks");
    state.edit_draft(&task_to, "@Reviewer @Engineer look");
    assert!(
        state.picked_agents(&task_to).is_empty(),
        "retyping does not re-pick"
    );
}

#[tokio::test]
async fn a_dispatch_with_images_is_blocked_and_keeps_the_draft() {
    let (work, _dir, _core, mut state, to) = mention_space().await;
    let image = ImageAttachment::new("shot.png".into(), vec![1, 2, 3]);
    state.edit_draft(&to, "@Reviewer look at this");
    state.pick_agent(&to, "Reviewer", 0);
    state.attach_images(&to, Ok(vec![image.clone()]));
    let request = state.request_send(to.clone(), Timestamp::from_millis(5_000));
    assert!(request.immediate.is_none() && request.held.is_none());
    assert!(
        state
            .send_error(&to)
            .is_some_and(|why| why.contains("can't take images")),
        "{:?}",
        state.send_error(&to)
    );
    assert_eq!(state.draft(&to), "@Reviewer look at this");
    assert_eq!(state.draft_images(&to), &[image]);
    assert_eq!(state.picked_agents(&to), ["Reviewer"]);
    assert!(work.tasks.lock().expect("lock").is_empty());
}

#[tokio::test]
async fn a_failed_dispatch_retries_only_the_agents_that_did_not_start() {
    let (work, _dir, core, mut state, to) = mention_space().await;
    work.refused_agents
        .lock()
        .expect("lock")
        .push("Reviewer".into());
    state.edit_draft(&to, "@Engineer @Reviewer look");
    state.pick_agent(&to, "Engineer", 0);
    state.pick_agent(&to, "Reviewer", 10);
    let send = state
        .request_send(to.clone(), Timestamp::from_millis(5_000))
        .immediate
        .expect("sent now");
    let (started, result) = send.dispatch(&core).await;
    assert_eq!(started.len(), 1);
    state.finish_dispatch(send, &started, result);
    assert_eq!(state.draft(&to), "@Reviewer look");
    assert_eq!(state.picked_agents(&to), ["Reviewer"]);
    let why = state.send_error(&to).expect("error");
    assert!(
        why.starts_with("Started T-0001 for @Engineer. @Reviewer did not start"),
        "{why}"
    );

    work.refused_agents.lock().expect("lock").clear();
    let send = state
        .request_send(to.clone(), Timestamp::from_millis(6_000))
        .immediate
        .expect("sent again");
    let agents: Vec<&str> = send
        .dispatch
        .iter()
        .map(|spec| spec.agent.as_str())
        .collect();
    assert_eq!(agents, ["Reviewer"]);
    let (started, result) = send.dispatch(&core).await;
    state.finish_dispatch(send, &started, result);
    assert_eq!(state.draft(&to), "");
    let created: Vec<String> = work
        .tasks
        .lock()
        .expect("lock")
        .iter()
        .map(|task| task.agent.clone())
        .collect();
    assert_eq!(created, ["Engineer", "Reviewer"]);
}

#[tokio::test]
async fn a_retry_after_an_edit_in_flight_starts_the_rest_under_the_same_key() {
    let (work, _dir, core, mut state, to) = mention_space().await;
    work.refused_agents
        .lock()
        .expect("lock")
        .push("Reviewer".into());
    state.edit_draft(&to, "@Engineer @Reviewer look");
    state.pick_agent(&to, "Engineer", 0);
    state.pick_agent(&to, "Reviewer", 10);
    let send = state
        .request_send(to.clone(), Timestamp::from_millis(5_000))
        .immediate
        .expect("sent now");
    let first_key = send.dispatch[1].request_id.clone();
    assert!(first_key.is_some());
    state.edit_draft(&to, "");
    let (started, result) = send.dispatch(&core).await;
    state.finish_dispatch(send, &started, result);
    assert_eq!(state.draft(&to), "@Reviewer look");
    assert_eq!(state.picked_agents(&to), ["Reviewer"]);

    work.refused_agents.lock().expect("lock").clear();
    let send = state
        .request_send(to.clone(), Timestamp::from_millis(6_000))
        .immediate
        .expect("sent again");
    assert_eq!(send.dispatch.len(), 1);
    assert_eq!(send.dispatch[0].agent, "Reviewer");
    assert_eq!(
        send.dispatch[0].request_id, first_key,
        "a retry reuses the key"
    );
    let (started, result) = send.dispatch(&core).await;
    state.finish_dispatch(send, &started, result);
    assert_eq!(state.draft(&to), "");
    let created: Vec<String> = work
        .tasks
        .lock()
        .expect("lock")
        .iter()
        .map(|task| task.agent.clone())
        .collect();
    assert_eq!(created, ["Engineer", "Reviewer"]);
}

#[tokio::test]
async fn only_the_picked_occurrence_of_an_agent_dispatches() {
    let (_work, _dir, _core, mut state, to) = mention_space().await;
    state.edit_draft(&to, "@Reviewer and @Reviewer");
    state.pick_agent(&to, "Reviewer", 0);
    state.edit_draft(&to, "@Reviewer, and @Reviewer");
    assert_eq!(
        state.picked_agents(&to),
        ["Reviewer"],
        "unrelated edit keeps it"
    );
    state.edit_draft(&to, "and @Reviewer");
    assert!(state.picked_agents(&to).is_empty());
    assert_eq!(
        state.mention_hint(&to),
        None,
        "the typed one does not dispatch"
    );
}

#[tokio::test]
async fn a_finished_dispatch_keeps_a_later_pick_of_the_same_agent() {
    let (_work, _dir, core, mut state, to) = mention_space().await;
    state.edit_draft(&to, "@Reviewer look");
    state.pick_agent(&to, "Reviewer", 0);
    let send = state
        .request_send(to.clone(), Timestamp::from_millis(5_000))
        .immediate
        .expect("sent now");
    state.edit_draft(&to, "");
    state.edit_draft(&to, "@Reviewer again");
    state.pick_agent(&to, "Reviewer", 0);
    let (started, result) = send.dispatch(&core).await;
    state.finish_dispatch(send, &started, result);
    assert_eq!(state.draft(&to), "@Reviewer again");
    assert_eq!(state.picked_agents(&to), ["Reviewer"]);
}

#[tokio::test]
async fn picking_an_agent_on_a_held_message_starts_a_new_send() {
    let (_work, _dir, _core, mut state, to) = mention_space().await;
    state.set_hold_messages(true).unwrap();
    state.edit_draft(&to, "@Reviewer look");
    let first = state.request_send(to.clone(), Timestamp::from_millis(5_000));
    assert!(first.held.is_some());
    state.pick_agent(&to, "Reviewer", 0);
    let second = state.request_send(to.clone(), Timestamp::from_millis(5_500));
    assert!(second.flushed.is_some_and(|send| send.dispatch.is_empty()));
    assert!(
        second.held.is_some(),
        "the dispatch is not dropped as a repeat"
    );
    assert_eq!(state.picked_agents(&to), ["Reviewer"]);
}

#[tokio::test]
async fn an_agent_name_with_spaces_dispatches_whole() {
    let (work, _dir, core, mut state, to) = mention_space().await;
    work.bindings
        .lock()
        .expect("lock")
        .push(binding("Chief of Staff", Mode::Assisted));
    state.apply_modes(load_modes(&core, vec![("work".into(), "api".into())]).await);
    state.edit_draft(&to, "@Chief of Staff plan it");
    state.pick_agent(&to, "Chief of Staff", 0);
    let dispatch = state.dispatch_specs(
        &to,
        "@Chief of Staff plan it",
        &When {
            now: Timestamp::from_millis(5_000),
            offset_minutes: 0,
        },
    );
    assert_eq!(dispatch.len(), 1);
    assert_eq!(dispatch[0].agent, "Chief of Staff");
    assert_eq!(dispatch[0].title, "plan it");
}

#[tokio::test]
async fn a_task_asked_from_the_chat_works_in_the_project_repositories() {
    let (_work, _dir, _core, mut state, to) = mention_space().await;
    let when = When {
        now: Timestamp::from_millis(5_000),
        offset_minutes: 0,
    };
    let repository = |id, name: &str| Repository {
        id: RepositoryId(id),
        project_id: ProjectId(1),
        name: name.into(),
        remote_url: format!("/srv/git/{name}"),
        default_branch: "main".into(),
        protected_branches: Vec::new(),
    };
    let repositories = |state: &mut AppState, text: &str| {
        state.edit_draft(&to, text);
        state.pick_agent(&to, "Reviewer", 0);
        state.dispatch_specs(&to, text, &when)[0]
            .repositories
            .clone()
    };
    assert!(
        repositories(&mut state, "@Reviewer look").is_empty(),
        "no repositories loaded"
    );

    state.apply_repositories("work", "api", Ok(vec![repository(1, "app")]));
    assert_eq!(
        repositories(&mut state, "@Reviewer look"),
        ["app"],
        "the only one"
    );

    state.apply_repositories(
        "work",
        "api",
        Ok(vec![
            repository(1, "app"),
            repository(2, "app-main"),
            repository(3, "docs"),
        ]),
    );
    assert_eq!(
        repositories(&mut state, "@Reviewer read app-main and Docs."),
        ["app-main", "docs"],
        "named, as whole words"
    );
    assert_eq!(
        repositories(&mut state, "@Reviewer look"),
        ["app", "app-main", "docs"],
        "none named and no task to follow: all of them"
    );
}

#[tokio::test]
async fn the_live_feed_keeps_files_commands_and_test_results_and_sums_them_up() {
    let work = FakeHub::new("Work", Vec::new());
    let mut running = task(1, TaskStatus::Running, None);
    let at = |secs: i64| Timestamp::from_millis(secs * 1_000);
    let step = |kind: &str, description: &str, secs| RunStep {
        kind: kind.to_owned(),
        description: description.to_owned(),
        at: at(secs),
    };
    let steps = vec![
        step("text", "Checking the build.", 1),
        step("tool_use", "Called Read · src/lib.rs", 2),
        step("tool_use", "Called Edit · src/lib.rs", 3),
        step("tool_use", "Called Edit · src/lib.rs", 4),
        step("tool_use", "Called Bash · cargo test -p app", 5),
        step("tool_result", "Tool failed", 6),
        step("tool_use", "Called file_change · src/main.rs", 7),
        step(
            "tool_use",
            "Called command_execution · cargo test -p app",
            8,
        ),
        step("tool_result", "Tool returned", 9),
        step("tool_use", "Called Bash · git status", 10),
        step("tool_result", "Tool returned", 11),
    ];
    running.latest_step = steps.last().cloned();
    *work.tasks.lock().unwrap() = vec![running.clone()];
    *work.task_runs.lock().unwrap() = vec![RunSummary {
        steps,
        usage: None,
        machine: "macbook".to_owned(),
        run: Run {
            trace_id: String::new(),
            failure: None,
            id: RunId(1),
            lane_id: running.task.lane_id,
            session_id: SessionId(1),
            machine_id: MachineId(1),
            lease_epoch: 1,
            agent_id: Some(running.task.agent_id),
            backend: Some(BackendKind::Claude),
            model: None,
            status: RunStatus::Active,
            outcome: None,
            rationale: None,
            error: None,
            started_at: at(0),
            ended_at: None,
        },
        kept_work: None,
    }];
    let (_dir, core) = core(&[("dev", &work)]);
    let mut state = AppState::default();
    state.apply_task(load_task(&core, "dev", TaskId(1)).await);
    let detail = state.task("dev", TaskId(1)).unwrap();
    let rows = milestones(detail.runs.iter().flat_map(|run| &run.steps));
    let shown: Vec<_> = rows
        .iter()
        .map(|row| (row.kind, row.text.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            (MilestoneKind::File, "src/lib.rs"),
            (MilestoneKind::File, "src/lib.rs"),
            (MilestoneKind::TestsFailed, "cargo test -p app"),
            (MilestoneKind::File, "src/main.rs"),
            (MilestoneKind::TestsPassed, "cargo test -p app"),
            (MilestoneKind::Command, "git status"),
        ]
    );
    assert_eq!(
        milestone_summary(&rows),
        "2 files touched · 3 commands run · tests passing"
    );
    assert_eq!(milestone_summary(&[]), "0 files touched · 0 commands run");

    // The pulse line goes amber once the run is quiet for ten minutes.
    work.now.store(11_000 + 60_000, Ordering::SeqCst);
    let live = task_header(detail, &work.when()).latest.unwrap();
    assert_eq!(live.text, "Working on the next step · 1 min ago");
    assert!(!live.quiet);

    // A thinking step reads as Thinking in the header's live line.
    let mut thinking = detail.clone();
    thinking.summary.latest_step = Some(step("thinking", "Thinking", 11));
    let live = task_header(&thinking, &work.when()).latest.unwrap();
    assert_eq!(live.text, "Thinking · 1 min ago");
    work.now.store(11_000 + 600_000, Ordering::SeqCst);
    assert!(task_header(detail, &work.when()).latest.unwrap().quiet);
}

#[tokio::test]
async fn board_cards_show_the_live_step_and_offer_only_changes_the_hub_makes() {
    let work = FakeHub::new("Work", Vec::new());
    let mut running = task(2, TaskStatus::Running, None);
    running.latest_step = Some(RunStep {
        kind: "tool_use".to_owned(),
        description: "Called Bash · cargo test".to_owned(),
        at: Timestamp::from_millis(0),
    });
    let mut reviewed = task(3, TaskStatus::Done, None);
    reviewed.task.result = Some(json!({"pull_request": "https://github.com/o/r/pull/7"}));
    *work.tasks.lock().expect("lock") = vec![
        task(1, TaskStatus::Queued, None),
        running,
        reviewed,
        task(4, TaskStatus::Failed, None),
    ];
    work.bindings.lock().expect("lock").extend([
        binding("Lead", Mode::OnRequest),
        binding("Engineer", Mode::Assisted),
        binding("Idle", Mode::Off),
    ]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    let cards: BTreeMap<_, _> = state
        .board("work", "api", &when())
        .into_iter()
        .flat_map(|column| {
            column
                .cards
                .into_iter()
                .map(move |card| (card.id, (column.title, card)))
        })
        .collect();
    let (_, queued) = &cards[&TaskId(1)];
    assert_eq!(queued.agent, "Engineer");
    assert_eq!(queued.reassign, ["Lead"]);
    assert_eq!(queued.step, None);
    let (_, running) = &cards[&TaskId(2)];
    assert_eq!(running.step.as_deref(), Some("Running cargo test"));
    assert!(
        running.reassign.is_empty(),
        "a started task keeps its agent"
    );
    assert_eq!(running.elapsed.as_deref(), Some("12 min"));
    let (_, done) = &cards[&TaskId(3)];
    assert_eq!(
        done.review.as_deref(),
        Some("https://github.com/o/r/pull/7")
    );
    assert!(!done.can_cancel && !done.can_retry);

    assert_eq!(board_move("Failed", "Queued"), Ok(BoardMove::Retry));
    assert_eq!(board_move("Running", "Cancelled"), Ok(BoardMove::Cancel));
    assert_eq!(board_move("Queued", "Queued"), Ok(BoardMove::Stay));
    for (from, to) in [
        ("Queued", "Running"),
        ("Running", "Done"),
        ("Done", "Queued"),
        ("Failed", "Cancelled"),
    ] {
        assert!(board_move(from, to).is_err(), "{from} → {to}");
    }

    core.reassign_task(Some("work"), "T-0001", "Lead")
        .await
        .expect("reassigned");
    state.apply_project(load_project(&core, "work", "api").await);
    let queued = state
        .board("work", "api", &when())
        .into_iter()
        .find(|column| column.title == "Queued")
        .unwrap();
    assert_eq!(queued.cards[0].agent, "Lead");
    assert_eq!(queued.cards[0].reassign, ["Engineer"]);
    assert!(
        core.reassign_task(Some("work"), "T-0002", "Lead")
            .await
            .is_err()
    );
}

#[tokio::test]
async fn quick_create_opens_where_you_are_or_in_the_space_chat_project() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    assert_eq!(
        state.quick_create_target(Some(("work", "api"))),
        Some(("work".to_owned(), "api".to_owned()))
    );
    let fallback = state.quick_create_target(None).expect("a project");
    assert_eq!(fallback.0, "work");
    assert_eq!(
        Some(fallback.1.as_str()),
        state
            .space("work")
            .and_then(|space| space.main_chat_project())
    );
    assert_eq!(AppState::default().quick_create_target(None), None);
}

#[test]
fn task_details_usage_goal_and_outcome_banners_cover_every_task_state() {
    let make_run = |id: i64,
                    status: RunStatus,
                    started_ms: i64,
                    ended_ms: Option<i64>,
                    backend: Option<BackendKind>,
                    model: Option<&str>,
                    error: Option<&str>,
                    usage: Option<RunUsage>| RunSummary {
        run: Run {
            trace_id: String::new(),
            failure: None,
            id: RunId(id),
            lane_id: LaneId(1),
            session_id: SessionId(1),
            agent_id: Some(AgentId(1)),
            machine_id: MachineId(1),
            lease_epoch: 1,
            backend,
            model: model.map(str::to_owned),
            status,
            outcome: None,
            rationale: None,
            error: error.map(str::to_owned),
            started_at: Timestamp::from_millis(started_ms),
            ended_at: ended_ms.map(Timestamp::from_millis),
        },
        machine: "hub".to_owned(),
        steps: Vec::new(),
        usage,
        kept_work: None,
    };

    // 1. Queued unstarted task with distinct goal and parent.
    let mut queued_summary = task(13, TaskStatus::Queued, None);
    queued_summary.machine = None;
    queued_summary.task.title = "Check and release PR #25".to_owned();
    queued_summary.task.goal = "Verify CI, tag release, and publish notes.".to_owned();
    queued_summary.task.parent_task_id = Some(TaskId(10));
    queued_summary.task.playbooks = vec!["release-checklist".to_owned()];
    queued_summary.task.created_at = Timestamp::from_millis(9 * 60_000);
    let queued = TaskDetail {
        summary: queued_summary,
        branch: "threadlane/T-0013".to_owned(),
        repositories: vec!["troes-app".to_owned()],
        runs: Vec::new(),
        reviews: Vec::new(),
        decisions: Vec::new(),
        related: Vec::new(),
        messages: Vec::new(),
        proposed_by: None,
        stopped: false,
        retry_after: None,
    };
    let clock = when(); // now = 12 * 60_000
    let queued_details = task_details(&queued, &clock);
    assert_eq!(queued_details.agent, "Engineer");
    assert_eq!(queued_details.machine, None);
    assert_eq!(queued_details.backend, None);
    assert_eq!(queued_details.model, None);
    assert_eq!(queued_details.repositories, vec!["troes-app"]);
    assert_eq!(queued_details.requested_by, "You");
    assert_eq!(queued_details.started, None);
    assert_eq!(
        queued_details.duration,
        Some(("Queued", "3 min".to_owned()))
    );
    assert_eq!(queued_details.parent, Some(TaskId(10)));
    assert_eq!(queued_details.playbooks, vec!["release-checklist"]);
    assert_eq!(
        task_goal(&queued).as_deref(),
        Some("Verify CI, tag release, and publish notes.")
    );
    assert_eq!(task_outcome_banner(&queued), None);
    assert_eq!(
        task_usage(&queued, &clock),
        TaskUsage {
            runs: 0,
            total_time: None,
            input_tokens: None,
            output_tokens: None,
            cost: None,
            note: None,
        }
    );

    // 2. Running task with explicit model and unreported usage.
    let mut running = queued.clone();
    running.summary.task.status = TaskStatus::Running;
    running.summary.task.goal = "Check and release PR #25".to_owned(); // identical to title -> hidden
    running.summary.running_since = Some(Timestamp::from_millis(12 * 60_000 - 30_000));
    running.runs = vec![make_run(
        1,
        RunStatus::Active,
        12 * 60_000 - 30_000,
        None,
        Some(BackendKind::Codex),
        Some("gpt-6.1-terra"),
        None,
        None,
    )];
    let running_details = task_details(&running, &clock);
    assert_eq!(running_details.machine.as_deref(), Some("hub"));
    assert_eq!(running_details.backend.as_deref(), Some("codex"));
    assert_eq!(running_details.model.as_deref(), Some("gpt-6.1-terra"));
    assert!(!running_details.model_is_default);
    assert_eq!(
        running_details.duration,
        Some(("Running", "less than a minute".to_owned()))
    );
    assert_eq!(task_goal(&running), None);
    assert_eq!(task_outcome_banner(&running), None);
    assert_eq!(
        task_usage(&running, &clock),
        TaskUsage {
            runs: 1,
            total_time: Some("less than a minute".to_owned()),
            input_tokens: None,
            output_tokens: None,
            cost: None,
            note: Some("The backend has not reported tokens or cost."),
        }
    );

    // 3. Done task with default model, accepted proposal origin, multi-run usage, and summary banner.
    let mut done = running.clone();
    done.summary.task.status = TaskStatus::Done;
    done.summary.task.origin = TaskOrigin::Accepted;
    done.proposed_by = Some("Lead".to_owned());
    done.summary.task.result = Some(json!({"summary": "Merged PR #25 and tagged v1.4.0."}));
    done.runs = vec![
        make_run(
            1,
            RunStatus::Committed,
            0,
            Some(2 * 60_000),
            Some(BackendKind::Claude),
            None,
            None,
            Some(RunUsage {
                input_tokens: Some(1_200),
                output_tokens: Some(400),
                cost_usd: Some(0.025),
            }),
        ),
        make_run(
            2,
            RunStatus::Committed,
            3 * 60_000,
            Some(6 * 60_000),
            Some(BackendKind::Claude),
            None,
            None,
            Some(RunUsage {
                input_tokens: Some(800),
                output_tokens: Some(100),
                cost_usd: Some(0.015),
            }),
        ),
    ];
    let done_details = task_details(&done, &clock);
    assert_eq!(done_details.model.as_deref(), Some("Default"));
    assert!(done_details.model_is_default);
    assert_eq!(done_details.requested_by, "Lead (accepted by you)");
    assert_eq!(
        done_details.duration,
        Some(("Duration", "3 min".to_owned()))
    );
    assert_eq!(
        task_outcome_banner(&done),
        Some(TaskOutcomeBanner {
            tone: TaskOutcomeTone::Done,
            heading: "Result",
            body: "Merged PR #25 and tagged v1.4.0.".to_owned(),
        })
    );
    assert_eq!(
        task_usage(&done, &clock),
        TaskUsage {
            runs: 2,
            total_time: Some("5 min".to_owned()),
            input_tokens: Some("2,000 tokens".to_owned()),
            output_tokens: Some("500 tokens".to_owned()),
            cost: Some("$0.0400".to_owned()),
            note: None,
        }
    );

    // 4. Failed task falls back to last failed run error, then generic fallback.
    let mut failed = queued.clone();
    failed.summary.task.status = TaskStatus::Failed;
    failed.runs = vec![make_run(
        1,
        RunStatus::Failed,
        0,
        Some(60_000),
        Some(BackendKind::Codex),
        None,
        Some("runner exited with code 1"),
        None,
    )];
    assert_eq!(
        task_outcome_banner(&failed),
        Some(TaskOutcomeBanner {
            tone: TaskOutcomeTone::Failed,
            heading: "Task failed",
            body: "runner exited with code 1".to_owned(),
        })
    );
    failed.runs[0].run.error = None;
    assert_eq!(
        task_outcome_banner(&failed),
        Some(TaskOutcomeBanner {
            tone: TaskOutcomeTone::Failed,
            heading: "Task failed",
            body: "The task failed without reporting a reason.".to_owned(),
        })
    );

    // 5. Cancelled task shows banner only when a summary exists.
    let mut cancelled = queued.clone();
    cancelled.summary.task.status = TaskStatus::Cancelled;
    assert_eq!(task_outcome_banner(&cancelled), None);
    cancelled.summary.task.result = Some(json!({"summary": "Superseded by T-0014."}));
    assert_eq!(
        task_outcome_banner(&cancelled),
        Some(TaskOutcomeBanner {
            tone: TaskOutcomeTone::Cancelled,
            heading: "Cancelled",
            body: "Superseded by T-0014.".to_owned(),
        })
    );
    for (status, ending) in [("failed", "failed"), ("cancelled", "was cancelled")] {
        cancelled.summary.task.result = Some(json!({
            "cancelled_by_dependency": TaskId(14),
            "dependency_status": status,
        }));
        let banner = task_outcome_banner(&cancelled).unwrap();
        assert_eq!(banner.tone, TaskOutcomeTone::Cancelled);
        assert!(
            banner
                .body
                .starts_with(&format!("Prerequisite T-0014 {ending}."))
        );
        assert!(banner.body.contains("does not reopen"));
    }
}

#[test]
fn fast_forward_pull_request_updates_changes_state_and_standing_rule_copy() {
    let mut detail = TaskDetail {
        summary: task(12, TaskStatus::Done, None),
        branch: "threadlane/T-0012".to_owned(),
        repositories: vec!["app".to_owned()],
        runs: Vec::new(),
        reviews: Vec::new(),
        decisions: Vec::new(),
        related: Vec::new(),
        messages: Vec::new(),
        proposed_by: None,
        stopped: false,
        retry_after: None,
    };
    let mut ff = decision(9, 1_000);
    ff.tool = "fast_forward_pull_request".to_owned();
    detail.decisions.push(ff.clone());
    assert_eq!(changes(&detail).state, "Waiting on you to push (D-0009)");

    ff.status = DecisionStatus::Answered;
    ff.answer = Some(json!({ "option": 0 }));
    ff.outcome = Some(json!({
        "performed": true,
        "repository": "app",
        "branch": "feature/fix",
        "pull_request": "https://github.com/acme/app/pull/42",
    }));
    detail.decisions = vec![ff];
    let pushed = changes(&detail);
    assert_eq!(pushed.state, "Pushed · pull request opened");
    assert_eq!(
        pushed.pull_request.as_deref(),
        Some("https://github.com/acme/app/pull/42")
    );
    assert_eq!(
        allows("fast_forward_pull_request", &json!({ "repository": "app" })),
        "fast-forward pull requests in app"
    );
}

#[test]
fn failed_repository_refresh_preserves_known_repositories_for_prose_links() {
    let mut state = AppState::paired(["work"]);
    state.project_created(
        "work",
        ProjectSummary {
            id: ProjectId(1),
            name: "api".into(),
            is_general: false,
            paused: false,
            mode_ceiling: None,
            archived: false,
            reference_links: Vec::new(),
        },
    );
    state.apply_repositories(
        "work",
        "api",
        Ok(vec![Repository {
            id: RepositoryId(1),
            project_id: ProjectId(1),
            name: "app".into(),
            remote_url: "https://github.com/acme/app.git".into(),
            default_branch: "main".into(),
            protected_branches: Vec::new(),
        }]),
    );
    assert_eq!(
        state.github_repository("work", "api").as_deref(),
        Some("acme/app")
    );
    assert_eq!(state.project_gap("work", "api", Part::Repositories), None);

    // A transient error records the gap so retry can run, without wiping known repos.
    state.apply_repositories(
        "work",
        "api",
        Err(ClientError::Unreachable {
            space: "work".into(),
            reason: "restarting".into(),
        }),
    );
    assert!(matches!(
        state.project_gap("work", "api", Part::Repositories),
        Some(Gap::Failed(_))
    ));
    assert_eq!(
        state.github_repository("work", "api").as_deref(),
        Some("acme/app")
    );
}

#[tokio::test]
async fn provider_usage_lists_each_online_account_once_with_its_tightest_window() {
    use threadlane_core::backend::{Probe, UsageWindow, encode_backends};

    let probe = |label: Option<&str>, used: &[u8]| Probe {
        installed: true,
        version: None,
        logged_in: true,
        account_label: label.map(str::to_owned),
        usage: used
            .iter()
            .map(|used| UsageWindow::new("5-hour", f64::from(*used), None))
            .collect(),
    };
    let work = FakeHub::new("Work", Vec::new());
    let mut first = machine(1, MachineStatus::Online);
    first.backends = encode_backends(&[
        (BackendKind::Codex, probe(None, &[30])),
        (
            BackendKind::Claude,
            probe(Some("me@example.com"), &[10, 40]),
        ),
    ]);
    // The same Claude account on a second machine is listed once.
    let mut second = machine(2, MachineStatus::Online);
    second.backends =
        encode_backends(&[(BackendKind::Claude, probe(Some("me@example.com"), &[90]))]);
    let mut offline = machine(3, MachineStatus::Offline);
    offline.backends =
        encode_backends(&[(BackendKind::Claude, probe(Some("old@example.com"), &[5]))]);
    work.machines
        .lock()
        .unwrap()
        .extend([first, second, offline]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    let usage = state.provider_usage("work");
    let listed: Vec<_> = usage
        .iter()
        .map(|usage| {
            (
                usage.backend,
                usage.account.as_deref(),
                usage.left_percent(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            (BackendKind::Claude, Some("me@example.com"), 60),
            (BackendKind::Codex, None, 70),
        ]
    );
}

/// A machine logged in to Claude on `account`, with a stored reading of
/// `used` percent received `minutes` after the epoch.
fn claude_machine(
    id: i64,
    status: MachineStatus,
    account: &str,
    used: u8,
    minutes: i64,
) -> Machine {
    use threadlane_core::backend::UsageWindow;
    use threadlane_core::model::ReportedUsage;
    Machine {
        backends: json!({ "claude": {
            "installed": true, "version": "2.1", "logged_in": true, "account_label": account
        } }),
        usage: vec![ReportedUsage {
            backend: BackendKind::Claude,
            account_label: Some(account.to_owned()),
            windows: vec![UsageWindow::new("5-hour", f64::from(used), None)],
            reported_at: Timestamp::from_millis(minutes * 60_000),
        }],
        ..machine(id, status)
    }
}

#[tokio::test]
async fn a_shared_account_shows_its_newest_reading_and_who_shares_it() {
    let work = FakeHub::new("Work", Vec::new());
    // Two machines on one account: the newer reading is the account's.
    let older = claude_machine(1, MachineStatus::Online, "team@example.com", 20, 30);
    let newer = claude_machine(2, MachineStatus::Online, "team@example.com", 70, 58);
    // An offline machine on its own account keeps its last, now stale, reading.
    let away = claude_machine(3, MachineStatus::Offline, "solo@example.com", 10, 5);
    work.machines.lock().unwrap().extend([older, newer, away]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let when = When {
        now: Timestamp::from_millis(60 * 60_000),
        offset_minutes: 0,
    };

    let usage = state.provider_usage("work");
    assert_eq!(usage.len(), 2);
    let team = &usage[0];
    assert_eq!(team.account.as_deref(), Some("team@example.com"));
    assert_eq!(team.left_percent(), 30, "the newest reading wins");
    assert!(team.is_shared());
    assert!(!team.is_stale(&when));
    let names: Vec<_> = team
        .machines
        .iter()
        .map(|(_, name)| name.as_str())
        .collect();
    assert_eq!(names, ["machine-1", "machine-2"]);
    let sources: Vec<_> = team
        .sources
        .iter()
        .map(|source| (source.machine.as_str(), source.left))
        .collect();
    assert_eq!(sources, [("machine-2", 30), ("machine-1", 80)]);
    let solo = &usage[1];
    assert!(!solo.is_shared());
    assert!(solo.is_stale(&when));

    let labels = |id| {
        state
            .machine_usage("work", MachineId(id), &when)
            .into_iter()
            .map(|usage| (usage.label, usage.stale))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        labels(1),
        [(
            "Claude 30% left on team@example.com, shared with machine-2 · 2 min ago".to_owned(),
            false
        )],
        "a shared account shows the account's number, not machine-1's older one"
    );
    assert_eq!(
        labels(3),
        [(
            "Claude 90% left · last reported 55 min ago".to_owned(),
            true
        )]
    );
}

#[tokio::test]
async fn machines_with_one_name_keep_their_own_readings() {
    let work = FakeHub::new("Work", Vec::new());
    let first = claude_machine(1, MachineStatus::Online, "a@example.com", 10, 5);
    let mut second = claude_machine(2, MachineStatus::Online, "b@example.com", 70, 5);
    second.name.clone_from(&first.name);
    work.machines.lock().unwrap().extend([first, second]);
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let when = When {
        now: Timestamp::from_millis(6 * 60_000),
        offset_minutes: 0,
    };
    let label = |id| {
        state.machine_usage("work", MachineId(id), &when)[0]
            .label
            .clone()
    };
    assert_eq!(label(1), "Claude 90% left · 1 min ago");
    assert_eq!(label(2), "Claude 30% left · 1 min ago");
    assert!(
        state
            .provider_usage("work")
            .iter()
            .all(|usage| !usage.is_shared())
    );
}

#[tokio::test]
async fn a_lone_machine_marks_an_old_reading_stale() {
    let work = FakeHub::new("Work", Vec::new());
    work.machines.lock().unwrap().push(claude_machine(
        1,
        MachineStatus::Online,
        "me@example.com",
        40,
        10,
    ));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let at = |minutes: i64| When {
        now: Timestamp::from_millis(minutes * 60_000),
        offset_minutes: 0,
    };
    let label = |when: &When| state.machine_usage("work", MachineId(1), when)[0].clone();
    let fresh = label(&at(13));
    assert_eq!(fresh.label, "Claude 60% left · 3 min ago");
    assert!(!fresh.stale);
    let stale = label(&at(40));
    assert_eq!(stale.label, "Claude 60% left · stale, 30 min ago");
    assert!(stale.stale);
}

#[tokio::test]
async fn the_sidebar_counts_machines_online_and_names_running_work_as_tasks() {
    let work = FakeHub::new("Work", Vec::new());
    let mut hub = machine(1, MachineStatus::Online);
    hub.load = 1;
    *work.machines.lock().unwrap() = vec![
        hub.clone(),
        machine(2, MachineStatus::Offline),
        machine(3, MachineStatus::Online),
        machine(4, MachineStatus::Revoked),
    ];
    let mut running = task(1, TaskStatus::Running, None);
    running.machine = Some(hub.name.clone());
    running.active_machine_id = Some(hub.id);
    *work.tasks.lock().unwrap() = vec![running];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work"]);
    assert_eq!(state.machines_footer(), None, "unknown, not 0 of 0");
    state.apply(refresh(&core).await);
    assert_eq!(
        state.machines_footer().as_deref(),
        Some("2 of 3 online · 1 task running"),
        "the revoked machine is not counted"
    );

    work.down.store(true, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    assert_eq!(state.machines_footer(), None);
}

#[test]
fn synced_models_are_saved_and_a_failed_backend_keeps_its_last_list() {
    use threadlane_core::backend::ModelChoice;
    let dir = tempfile::tempdir().unwrap();
    let choice = |id: &str| ModelChoice {
        id: id.to_owned(),
        name: id.to_owned(),
        efforts: vec!["high".to_owned()],
    };
    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    assert!(state.models("work").is_none());
    state.models_synced(
        "work",
        (
            [
                (BackendKind::Claude, vec![choice("opus")]),
                (BackendKind::Codex, vec![choice("gpt-6.2-sol")]),
            ]
            .into(),
            Vec::new(),
        ),
    );
    state.models_synced(
        "work",
        (
            [(BackendKind::Claude, vec![choice("sonnet")])].into(),
            vec![BackendKind::Codex],
        ),
    );
    let mut reloaded = AppState::default();
    reloaded.set_client_dir(dir.path().to_owned());
    let models = reloaded.models("work").unwrap();
    assert_eq!(models[&BackendKind::Claude], [choice("sonnet")]);
    assert_eq!(models[&BackendKind::Codex], [choice("gpt-6.2-sol")]);
}

/// T-0878: opencode failing to list its models is a note beside claude's
/// and codex's success, not a failed sync, and keeps opencode's last list.
#[test]
fn a_backend_that_cannot_list_models_is_a_note_beside_the_others_success() {
    use threadlane_core::backend::ModelChoice;
    let dir = tempfile::tempdir().unwrap();
    let choice = |id: &str| ModelChoice {
        id: id.to_owned(),
        name: id.to_owned(),
        efforts: Vec::new(),
    };
    let mut state = AppState::default();
    state.set_client_dir(dir.path().to_owned());
    state.models_syncing = true;
    state.models_sync_finished(
        "work",
        Ok((
            [
                (BackendKind::Claude, vec![choice("opus")]),
                (BackendKind::Opencode, vec![choice("openai/gpt-5")]),
            ]
            .into(),
            Vec::new(),
        )),
    );
    assert_eq!(
        state.activity,
        Some(Activity::Done("Synced the models of work.".into()))
    );
    assert!(state.models_unavailable("work").is_empty());

    state.models_syncing = true;
    state.models_sync_finished(
        "work",
        Ok((
            [
                (BackendKind::Claude, vec![choice("sonnet")]),
                (BackendKind::Codex, vec![choice("gpt-6.2-sol")]),
            ]
            .into(),
            vec![BackendKind::Opencode],
        )),
    );
    assert!(!state.models_syncing);
    assert_eq!(
        state.activity,
        Some(Activity::Done(
            "Synced the models of claude, codex in work. opencode: could not list models; \
             kept the last synced models."
                .into()
        ))
    );
    assert_eq!(state.models_unavailable("work"), [BackendKind::Opencode]);
    let models = state.models("work").unwrap();
    assert_eq!(models[&BackendKind::Claude], [choice("sonnet")]);
    assert_eq!(models[&BackendKind::Codex], [choice("gpt-6.2-sol")]);
    assert_eq!(models[&BackendKind::Opencode], [choice("openai/gpt-5")]);

    // Nothing listed at all is a failure, and still clears nothing.
    state.models_sync_finished(
        "work",
        Ok((
            Default::default(),
            vec![BackendKind::Claude, BackendKind::Codex],
        )),
    );
    assert_eq!(
        state.activity,
        Some(Activity::Failed(
            "Could not sync models: claude: could not list models; codex: could not list models."
                .into()
        ))
    );
    assert_eq!(
        state.models("work").unwrap()[&BackendKind::Claude],
        [choice("sonnet")]
    );

    // The next clean sync clears the note.
    state.models_sync_finished("work", Ok((Default::default(), Vec::new())));
    assert!(state.models_unavailable("work").is_empty());
}

#[tokio::test]
async fn an_unanswered_message_says_when_it_waits_for_a_free_machine() {
    let work = FakeHub::new("Work", Vec::new());
    // Its one task slot and its one lead slot are both in use.
    *work.machines.lock().expect("lock") = vec![Machine {
        load: 2,
        leads: 1,
        ..machine(1, MachineStatus::Online)
    }];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    let you = |id| Line::You {
        images: Vec::new(),
        id: EventId(id),
        text: "Plan the landing page".to_owned(),
        time: "14:20".to_owned(),
    };

    assert_eq!(
        state
            .lead_held_for_machine("work", "api", &[Line::Day("Today".into()), you(1)])
            .as_deref(),
        Some(
            "Your message is waiting for a free machine (machine-1 runs 2 of 2). \
             The lead reads it when a run finishes."
        )
    );
    assert_eq!(state.lead_held_for_machine("work", "api", &[]), None);

    // With room on a machine the lead is about to pick it up: no line.
    *work.machines.lock().expect("lock") = vec![machine(1, MachineStatus::Online)];
    state.apply(refresh(&core).await);
    assert_eq!(state.lead_held_for_machine("work", "api", &[you(1)]), None);
}

#[tokio::test]
async fn pausing_a_worker_drains_then_pauses_it_in_one_space_only() {
    let worker = Machine {
        endpoint_id: "runner:key".to_owned(),
        app_paired: true,
        enrolled: true,
        max_parallel: 2,
        load: 1,
        ..machine(2, MachineStatus::Online)
    };
    let hub = Machine {
        load: 1,
        ..machine(1, MachineStatus::Online)
    };
    let (work, home) = (
        FakeHub::new("Work", Vec::new()),
        FakeHub::new("Home", Vec::new()),
    );
    for space in [&work, &home] {
        *space.machines.lock().expect("lock") = vec![hub.clone(), worker.clone()];
    }
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::paired(["work", "home"]);
    state.apply(refresh(&core).await);
    let known = state.space("work").expect("work");
    assert!(known.pause_writable(&known.machines[1]));
    assert!(!known.pause_writable(&known.machines[0]), "never the hub");
    assert_eq!(state.machines_busy("work"), None, "the worker has a slot");

    let pause = core
        .set_worker_paused(Some("work"), worker.id, true)
        .await
        .expect("paused");
    state.worker_pause_changed("work", worker.id, pause);
    let shown = |state: &AppState, space: &str| {
        state
            .machine_detail(space, worker.id, &when())
            .expect("the worker")
            .pause
            .map(pause_label)
    };
    assert_eq!(shown(&state, "work"), Some("Draining"));
    assert_eq!(shown(&state, "home"), None);
    assert_eq!(
        state.machines_busy("work").as_deref(),
        Some("machine-1 runs 1 of 1"),
        "a paused worker's free slot is no room"
    );

    // Its run ended, and the hub says so on the next refresh.
    work.machines.lock().expect("lock")[1].pause = Some(WorkerPause::Paused);
    state.apply(refresh(&core).await);
    assert_eq!(shown(&state, "work"), Some("Paused"));
    assert_eq!(shown(&state, "home"), None);

    let pause = core
        .set_worker_paused(Some("work"), worker.id, false)
        .await
        .expect("resumed");
    state.worker_pause_changed("work", worker.id, pause);
    assert_eq!(shown(&state, "work"), None);
    state.apply(refresh(&core).await);
    assert_eq!(shown(&state, "work"), None, "a refresh keeps the resume");
}

#[tokio::test]
async fn tasks_filling_every_machine_leave_the_lead_slot_free() {
    // Tasks fill the one task slot; the slot kept for leads is free, so the
    // hub starts the lead and the message is not held (#856).
    let work = FakeHub::new("Work", Vec::new());
    *work.machines.lock().expect("lock") = vec![Machine {
        load: 1,
        ..machine(1, MachineStatus::Online)
    }];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    let you = Line::You {
        images: Vec::new(),
        id: EventId(1),
        text: "Plan the landing page".to_owned(),
        time: "14:20".to_owned(),
    };

    assert!(state.machines_busy("work").is_some());
    assert_eq!(state.lead_slots_full("work"), None);
    assert_eq!(state.lead_held_for_machine("work", "api", &[you]), None);
}

#[test]
fn lead_tool_steps_read_as_what_the_lead_is_doing() {
    for (step, words) in [
        ("Called mcp__threadlane__list_tasks", "Checking tasks"),
        (
            "Called mcp__threadlane__memory_view · project/notes/INDEX.md",
            "Reading project/notes/INDEX.md",
        ),
        ("Called mcp__threadlane__memory_view", "Reading memory"),
        ("Called mcp__threadlane__create_task", "Creating a task"),
        ("Called mcp__threadlane__github_cli", "Checking GitHub"),
        (
            "Called mcp__threadlane__pr_review_status",
            "Checking PR review",
        ),
        ("Called mcp__threadlane__send_message", "Writing reply"),
        ("Called send_message", "Writing reply"),
    ] {
        assert_eq!(step_words(step), words, "{step}");
    }
}

fn lead_step(description: &str, at: i64) -> RunStep {
    RunStep {
        kind: "tool_use".to_owned(),
        description: description.to_owned(),
        at: Timestamp::from_millis(at),
    }
}

#[tokio::test]
async fn the_lead_status_carries_its_latest_step_into_the_project() {
    let work = FakeHub::new("Work", Vec::new());
    let since = Timestamp::from_millis(60_000);
    *work.lead.lock().unwrap() = Some(since);
    let step = lead_step("Called mcp__threadlane__list_tasks", 61_000);
    *work.lead_step.lock().unwrap() = Some(step.clone());
    let (_dir, core) = core(&[("work", &work)]);

    let status = core.lead_status(Some("work"), Some("api")).await.unwrap();
    assert_eq!(status.project, "api");
    assert_eq!(status.running_since, Some(since));
    assert_eq!(status.latest_step.as_ref(), Some(&step));

    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);
    let view = state.project("work", "api").unwrap();
    assert_eq!(view.lead, Some(since));
    assert_eq!(view.lead_step.as_ref(), Some(&step));

    // A batched work refresh has no steps; the same run keeps its step.
    work.batched_work.store(true, Ordering::SeqCst);
    state.apply(refresh(&core).await);
    assert_eq!(
        state.project("work", "api").unwrap().lead_step.as_ref(),
        Some(&step)
    );

    // A step read between refreshes replaces it, and an idle lead has none.
    let next = lead_step("Called mcp__threadlane__send_message", 62_000);
    *work.lead_step.lock().unwrap() = Some(next.clone());
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert_eq!(
        state.project("work", "api").unwrap().lead_step.as_ref(),
        Some(&next)
    );
    *work.lead.lock().unwrap() = None;
    *work.lead_step.lock().unwrap() = None;
    state.apply(refresh(&core).await);
    let view = state.project("work", "api").unwrap();
    assert_eq!((view.lead, view.lead_step.as_ref()), (None, None));
}

#[tokio::test]
async fn the_app_asks_after_a_lead_often_only_while_it_works_or_is_awaited() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);
    let sent = Timestamp::from_millis(100_000);
    let later = |ms: u64| Timestamp::from_millis(sent.as_millis() + i64::try_from(ms).unwrap());
    assert!(!state.lead_polls_fast("work", "api", sent), "idle");

    state.sent("work", "api", "hello", EventId(1), sent);
    assert!(
        state.lead_polls_fast("work", "api", later(2_000)),
        "awaited"
    );
    let limit = u64::try_from(AWAIT_LEAD_FOR.as_millis()).unwrap();
    assert!(
        !state.lead_polls_fast("work", "api", later(limit)),
        "gives up when no run picks it up"
    );

    // Once a run picks the message up, it polls while the run works, and
    // stops when it ends.
    *work.lead.lock().unwrap() = Some(later(1_000));
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert!(
        state.lead_polls_fast("work", "api", later(limit * 2)),
        "running"
    );
    *work.lead.lock().unwrap() = None;
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert!(
        !state.lead_polls_fast("work", "api", later(3_000)),
        "answered"
    );
}

#[tokio::test]
async fn a_failed_lead_poll_keeps_the_last_known_lead_status() {
    let work = FakeHub::new("Work", Vec::new());
    let since = Timestamp::from_millis(60_000);
    *work.lead.lock().unwrap() = Some(since);
    let step = lead_step("Called mcp__threadlane__list_tasks", 61_000);
    *work.lead_step.lock().unwrap() = Some(step.clone());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    work.lead_fail.store(true, Ordering::SeqCst);
    let failed = core.lead_status(Some("work"), Some("api")).await;
    assert!(failed.is_err());
    state.apply_lead_status("work", "api", failed);
    let view = state.project("work", "api").unwrap();
    assert_eq!(
        (view.lead, view.lead_step.as_ref()),
        (Some(since), Some(&step))
    );
    assert!(matches!(
        state.project_gap("work", "api", Part::Lead),
        Some(Gap::Failed(_))
    ));
    assert!(state.lead_polls_fast("work", "api", since), "keeps polling");
    assert_eq!(state.lead_reads("work", "api"), 0);

    // Only a read that answers can say the lead went idle.
    work.lead_fail.store(false, Ordering::SeqCst);
    *work.lead.lock().unwrap() = None;
    *work.lead_step.lock().unwrap() = None;
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    let view = state.project("work", "api").unwrap();
    assert_eq!((view.lead, view.lead_step.as_ref()), (None, None));
    assert_eq!(state.project_gap("work", "api", Part::Lead), None);
}

#[tokio::test]
async fn a_project_load_older_than_a_lead_poll_keeps_the_polled_status() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    // A load starts while the lead is idle ...
    let reads = state.lead_reads("work", "api");
    let mut older = load_project(&core, "work", "api").await;
    older.started_after_lead_reads(reads);

    // ... a poll sees the run that started meanwhile ...
    let since = Timestamp::from_millis(60_000);
    let step = lead_step("Called mcp__threadlane__create_task", 61_000);
    *work.lead.lock().unwrap() = Some(since);
    *work.lead_step.lock().unwrap() = Some(step.clone());
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );

    // ... and the load's idle answer, arriving last, does not undo it.
    state.apply_project(older);
    let view = state.project("work", "api").unwrap();
    assert_eq!(
        (view.lead, view.lead_step.as_ref()),
        (Some(since), Some(&step))
    );

    // A load that started after the poll is applied as usual.
    *work.lead.lock().unwrap() = None;
    *work.lead_step.lock().unwrap() = None;
    let mut newer = load_project(&core, "work", "api").await;
    newer.started_after_lead_reads(state.lead_reads("work", "api"));
    state.apply_project(newer);
    let view = state.project("work", "api").unwrap();
    assert_eq!((view.lead, view.lead_step.as_ref()), (None, None));
}

#[tokio::test]
async fn a_refresh_older_than_a_lead_poll_keeps_the_polled_status() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    // A refresh starts while the lead is idle ...
    let polls = state.lead_polls();
    let mut older = refresh(&core).await;
    older.started_after_lead_polls(polls);

    // ... a poll sees the run that started meanwhile ...
    let since = Timestamp::from_millis(60_000);
    let step = lead_step("Called mcp__threadlane__list_tasks", 61_000);
    *work.lead.lock().unwrap() = Some(since);
    *work.lead_step.lock().unwrap() = Some(step.clone());
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );

    // ... and the refresh's idle answer, arriving last, does not undo it.
    state.apply_partial(older);
    let view = state.project("work", "api").unwrap();
    assert_eq!(
        (view.lead, view.lead_step.as_ref()),
        (Some(since), Some(&step))
    );
    assert_eq!(state.running_leads().len(), 1);

    // A refresh that started after the poll is applied as usual.
    *work.lead.lock().unwrap() = None;
    *work.lead_step.lock().unwrap() = None;
    let mut newer = refresh(&core).await;
    newer.started_after_lead_polls(state.lead_polls());
    state.apply_partial(newer);
    let view = state.project("work", "api").unwrap();
    assert_eq!((view.lead, view.lead_step.as_ref()), (None, None));
    assert!(state.running_leads().is_empty());
}

#[tokio::test]
async fn lead_presence_covers_waiting_running_quiet_stopping_and_idle() {
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    state.apply_project(load_project(&core, "work", "api").await);

    let at = |ms: i64| When {
        now: Timestamp::from_millis(ms),
        offset_minutes: 0,
    };

    // Idle lead has no presence row.
    assert_eq!(state.lead_presence("work", "api", &at(100_000)), None);

    // Immediately after Send: quiet Waiting state, clearing after AWAIT_LEAD_FOR.
    let sent = Timestamp::from_millis(100_000);
    state.sent("work", "api", "Check open PRs", EventId(1), sent);
    assert_eq!(
        state.lead_presence("work", "api", &at(100_500)),
        Some(LeadPresence::Waiting)
    );
    let await_ms = i64::try_from(AWAIT_LEAD_FOR.as_millis()).unwrap();
    assert_eq!(
        state.lead_presence("work", "api", &at(100_000 + await_ms)),
        None,
        "gives up once the awaiting window expires"
    );

    // A fast reply from the lead clears Waiting immediately, while older
    // deliveries before the send do not.
    state.receive(SpaceFeedItem {
        space: "work".to_owned(),
        item: feed_item(1, OutboxKind::Message, json!({ "text": "Old" }), 90_000),
    });
    assert_eq!(
        state.lead_presence("work", "api", &at(101_000)),
        Some(LeadPresence::Waiting),
        "older delivery must not clear waiting"
    );
    state.receive(SpaceFeedItem {
        space: "work".to_owned(),
        item: feed_item(2, OutboxKind::Message, json!({ "text": "Done" }), 101_500),
    });
    assert_eq!(
        state.lead_presence("work", "api", &at(102_000)),
        None,
        "reply clears waiting"
    );

    // Paused project does not show Waiting after Send.
    let paused = core
        .set_paused(Some("work"), Some("api"), true)
        .await
        .expect("paused");
    state.project_updated("work", paused);
    state.sent(
        "work",
        "api",
        "While paused",
        EventId(2),
        Timestamp::from_millis(200_000),
    );
    assert_eq!(state.lead_presence("work", "api", &at(201_000)), None);
    let resumed = core
        .set_paused(Some("work"), Some("api"), false)
        .await
        .expect("resumed");
    state.project_updated("work", resumed);

    // Running without a step yet shows "Working" and ticks every second.
    let start = Timestamp::from_millis(300_000);
    *work.lead.lock().unwrap() = Some(start);
    *work.lead_step.lock().unwrap() = None;
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(301_000)),
        Some(LeadPresence::Running {
            step: "Working".to_owned(),
            elapsed: "1 s".to_owned(),
            stopping: false,
        })
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(365_000)),
        Some(LeadPresence::Running {
            step: "Working".to_owned(),
            elapsed: "1 min 05 s".to_owned(),
            stopping: false,
        })
    );

    // Humanized Lead tool step from T-0769's plumbing.
    let step_at = 310_000;
    *work.lead_step.lock().unwrap() =
        Some(lead_step("Called mcp__threadlane__list_tasks", step_at));
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(314_000)),
        Some(LeadPresence::Running {
            step: "Checking tasks".to_owned(),
            elapsed: "14 s".to_owned(),
            stopping: false,
        })
    );

    // Raw assistant text (rationale / intermediate narration) and stay_silent never leak.
    *work.lead_step.lock().unwrap() = Some(RunStep {
        kind: "text".to_owned(),
        description: "Secret internal rationale before staying silent".to_owned(),
        at: Timestamp::from_millis(315_000),
    });
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(316_000)),
        Some(LeadPresence::Running {
            step: "Working".to_owned(),
            elapsed: "16 s".to_owned(),
            stopping: false,
        })
    );
    *work.lead_step.lock().unwrap() =
        Some(lead_step("Called mcp__threadlane__stay_silent", 317_000));
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(318_000)),
        Some(LeadPresence::Running {
            step: "Working".to_owned(),
            elapsed: "18 s".to_owned(),
            stopping: false,
        })
    );

    // A backend's thinking signal reads as Thinking, as the hub describes it.
    *work.lead_step.lock().unwrap() = Some(RunStep {
        kind: "thinking".to_owned(),
        description: "Thinking".to_owned(),
        at: Timestamp::from_millis(319_000),
    });
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(320_000)),
        Some(LeadPresence::Running {
            step: "Thinking".to_owned(),
            elapsed: "20 s".to_owned(),
            stopping: false,
        })
    );

    // Silence of 10 min or more switches to Quiet, matching the Task screen.
    let quiet_ms = i64::try_from(QUIET_AFTER.as_millis()).unwrap();
    *work.lead_step.lock().unwrap() =
        Some(lead_step("Called mcp__threadlane__github_cli", step_at));
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(step_at + quiet_ms - 1_000)),
        Some(LeadPresence::Running {
            step: "Checking GitHub".to_owned(),
            elapsed: "10 min 09 s".to_owned(),
            stopping: false,
        })
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(step_at + quiet_ms)),
        Some(LeadPresence::Quiet {
            label: "Quiet for 10 min".to_owned(),
            elapsed: "10 min 10 s".to_owned(),
        })
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(step_at + quiet_ms + 120_000)),
        Some(LeadPresence::Quiet {
            label: "Quiet for 12 min".to_owned(),
            elapsed: "12 min 10 s".to_owned(),
        })
    );

    // Stopping while still running flips to Stopping… and drops the Stop target.
    let target = state.lead_stop("work", "api").unwrap();
    assert!(state.begin_stop("work", &target));
    state.finish_stop(
        "work",
        &target,
        core.stop(Some("work"), target.clone()).await,
    );
    assert!(state.lead_stop("work", "api").is_none());
    assert_eq!(
        state.lead_presence("work", "api", &at(step_at + quiet_ms + 125_000)),
        Some(LeadPresence::Running {
            step: "Stopping…".to_owned(),
            elapsed: "12 min 15 s".to_owned(),
            stopping: true,
        })
    );

    // When the run ends, the presence row disappears completely.
    *work.lead.lock().unwrap() = None;
    *work.lead_step.lock().unwrap() = None;
    state.apply_lead_status(
        "work",
        "api",
        core.lead_status(Some("work"), Some("api")).await,
    );
    assert_eq!(
        state.lead_presence("work", "api", &at(step_at + quiet_ms + 130_000)),
        None
    );
}

#[test]
fn run_steps_read_as_what_the_agent_is_doing() {
    assert_eq!(step_words("Called Bash · cargo test"), "Running cargo test");
    assert_eq!(step_words("Called Edit · src/lib.rs"), "Editing src/lib.rs");
    assert_eq!(step_words("Called Read · src/lib.rs"), "Reading src/lib.rs");
    assert_eq!(
        step_words("Called mcp__threadlane__finish_task"),
        "Using finish_task"
    );
    assert_eq!(step_words("Tool returned"), "Working on the next step");
    assert_eq!(step_words("Checking the build."), "Checking the build.");
}

#[test]
fn a_tool_step_keeps_its_whole_target() {
    assert_eq!(
        step_words("Called mcp__fs__list_directory · src/cache__old"),
        "Using list_directory · src/cache__old"
    );
}

#[test]
fn identical_steps_in_a_row_fold_into_one_with_a_count() {
    let row = |kind, text: &str, ms| Milestone {
        kind,
        text: text.to_owned(),
        at: Timestamp::from_millis(ms),
        command: true,
    };
    let folded = fold_repeats(vec![
        row(MilestoneKind::Command, "npm ci", 1),
        row(MilestoneKind::TestsPassed, "npm test -- --shard", 2),
        row(MilestoneKind::TestsPassed, "npm test -- --shard", 3),
        row(MilestoneKind::TestsPassed, "npm test -- --shard", 4),
        row(MilestoneKind::TestsFailed, "npm test -- --shard", 5),
    ]);
    let shape: Vec<_> = folded
        .iter()
        .map(|fold| {
            (
                fold.row.kind,
                fold.count,
                fold.first.as_millis(),
                fold.row.at.as_millis(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (MilestoneKind::Command, 1, 1, 1),
            (MilestoneKind::TestsPassed, 3, 2, 4),
            (MilestoneKind::TestsFailed, 1, 5, 5),
        ]
    );
}

#[test]
fn machines_without_a_logged_in_cli_say_how_to_fix_it() {
    let mut worker = machine(2, MachineStatus::Online);
    assert_eq!(login_hint(&worker), None, "nothing reported yet");

    worker.backends = json!({
        "claude": {"installed": true, "version": "2.1", "logged_in": false, "account_label": null},
        "codex": {"installed": false, "version": null, "logged_in": false, "account_label": null},
    });
    assert_eq!(
        login_hint(&worker).as_deref(),
        Some(
            "No coding CLI logged in, so no tasks run here. Log in to claude on this machine \
             as the user that runs it, then restart the worker."
        )
    );

    worker.backends = json!({
        "claude": {"installed": false, "version": null, "logged_in": false, "account_label": null},
    });
    assert_eq!(
        login_hint(&worker).as_deref(),
        Some(
            "No coding CLI installed, so no tasks run here. Install one on this machine, \
             then restart the worker."
        )
    );

    worker.status = MachineStatus::Offline;
    assert_eq!(login_hint(&worker), None, "offline machines say so already");

    worker.status = MachineStatus::Online;
    worker.backends = json!({
        "claude": {"installed": true, "version": "2.1", "logged_in": true, "account_label": null},
    });
    assert_eq!(login_hint(&worker), None);
}

mod live_status {
    use threadlane_core::ids::ProjectId;
    use threadlane_core::live::{LiveCursor, LiveRun, LiveRunEvent, LiveRunUpdate};
    use threadlane_core::model::LaneKind;

    use super::*;

    fn lead_run(run: i64, project: &str, started: i64) -> LiveRun {
        LiveRun {
            run_id: RunId(run),
            lane_id: LaneId(run * 10),
            lane_kind: LaneKind::Lead,
            project_id: ProjectId(1),
            project: project.to_owned(),
            task_id: None,
            started_at: Timestamp::from_millis(started),
            latest_step: None,
            reply_draft: None,
            acts: Vec::new(),
        }
    }

    fn update(
        epoch: u64,
        seq: u64,
        snapshot: Option<Vec<LiveRun>>,
        events: Vec<LiveRunEvent>,
    ) -> Result<LiveRunUpdate, ApiError> {
        Ok(LiveRunUpdate {
            cursor: LiveCursor { epoch, seq },
            snapshot,
            events,
        })
    }

    async fn loaded() -> (Arc<FakeHub>, TempDir, ClientCore, AppState) {
        let work = FakeHub::new("Work", Vec::new());
        let (dir, core) = core(&[("work", &work)]);
        let mut state = AppState::default();
        state.apply(refresh(&core).await);
        state.apply_project(load_project(&core, "work", "api").await);
        (work, dir, core, state)
    }

    #[tokio::test]
    async fn pushed_run_events_drive_the_lead_row_without_polling() {
        let (_work, _dir, _core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        assert_eq!(
            state.apply_live_runs("work", update(7, 0, Some(Vec::new()), Vec::new()), now),
            LiveNext::Follow
        );
        assert!(state.lead_is_live("work"));
        state.sent("work", "api", "hello", EventId(1), now);
        assert!(
            !state.lead_polls_fast("work", "api", now),
            "a live space needs no fast poll"
        );

        // The run starts and steps: the row shows it at once.
        let step = lead_step("Called mcp__threadlane__list_tasks", 100_500);
        state.apply_live_runs(
            "work",
            update(
                7,
                2,
                None,
                vec![
                    LiveRunEvent::RunStarted {
                        run: lead_run(1, "api", 100_100),
                    },
                    LiveRunEvent::RunStep {
                        run_id: RunId(1),
                        step: step.clone(),
                        act: None,
                    },
                ],
            ),
            now,
        );
        let view = state.project("work", "api").unwrap();
        assert_eq!(view.lead, Some(Timestamp::from_millis(100_100)));
        assert_eq!(view.lead_step.as_ref(), Some(&step));
        assert_eq!(view.awaiting, None, "the run answers the message");
        assert_eq!(
            state.space("work").unwrap().leads,
            [("api".to_owned(), Timestamp::from_millis(100_100))]
        );

        // It ends.
        state.apply_live_runs(
            "work",
            update(
                7,
                3,
                None,
                vec![LiveRunEvent::RunEnded {
                    run_id: RunId(1),
                    ended_at: now,
                }],
            ),
            now,
        );
        let view = state.project("work", "api").unwrap();
        assert_eq!((view.lead, view.lead_step.as_ref()), (None, None));
        assert!(state.space("work").unwrap().leads.is_empty());
    }

    #[tokio::test]
    async fn a_run_that_starts_and_ends_between_answers_still_answers_the_message() {
        let (_work, _dir, _core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        state.apply_live_runs("work", update(7, 0, Some(Vec::new()), Vec::new()), now);
        state.sent("work", "api", "hello", EventId(1), now);
        state.apply_live_runs(
            "work",
            update(
                7,
                2,
                None,
                vec![
                    LiveRunEvent::RunStarted {
                        run: lead_run(1, "api", 100_100),
                    },
                    LiveRunEvent::RunEnded {
                        run_id: RunId(1),
                        ended_at: now,
                    },
                ],
            ),
            now,
        );
        let view = state.project("work", "api").unwrap();
        assert_eq!((view.lead, view.awaiting), (None, None));
    }

    #[tokio::test]
    async fn an_older_hub_falls_back_to_polling_and_is_asked_again_later() {
        let (_work, _dir, core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        // The fake hub, like a hub from before #857, does not offer it.
        let answer = core
            .space_api("work")
            .unwrap()
            .live_runs(None, Duration::ZERO, true)
            .await;
        assert!(matches!(answer, Err(ApiError::Invalid(_))));
        assert_eq!(
            state.apply_live_runs("work", answer, now),
            LiveNext::Unsupported
        );
        assert!(!state.lead_is_live("work"));
        assert!(!state.live_wanted("work", now));
        state.sent("work", "api", "hello", EventId(1), now);
        assert!(state.lead_polls_fast("work", "api", now), "polls instead");
        let retry = Timestamp::from_millis(
            now.as_millis() + i64::try_from(LIVE_RETRY_UNSUPPORTED.as_millis()).unwrap(),
        );
        assert!(state.live_wanted("work", retry), "asks again later");
    }

    #[tokio::test]
    async fn a_lost_connection_polls_until_a_snapshot_reconnects_it() {
        let (_work, _dir, _core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        state.apply_live_runs(
            "work",
            update(7, 4, Some(vec![lead_run(1, "api", 90_000)]), Vec::new()),
            now,
        );
        assert_eq!(
            state.live_cursor("work"),
            Some(LiveCursor { epoch: 7, seq: 4 })
        );
        assert_eq!(
            state.apply_live_runs("work", Err(ApiError::Unreachable("gone".to_owned())), now),
            LiveNext::Backoff
        );
        assert_eq!(state.live_cursor("work"), None, "asks for a snapshot");
        assert!(!state.lead_is_live("work"));
        assert!(
            state.lead_polls_fast("work", "api", now),
            "polls the running lead meanwhile"
        );

        // The hub restarted meanwhile: the snapshot is all that counts.
        state.apply_live_runs(
            "work",
            update(8, 0, Some(vec![lead_run(2, "api", 95_000)]), Vec::new()),
            now,
        );
        assert!(state.lead_is_live("work"));
        assert_eq!(
            state.project("work", "api").unwrap().lead,
            Some(Timestamp::from_millis(95_000))
        );

        // An answer out of step is dropped and the follower starts over.
        assert_eq!(
            state.apply_live_runs(
                "work",
                update(
                    8,
                    9,
                    None,
                    vec![LiveRunEvent::RunEnded {
                        run_id: RunId(2),
                        ended_at: now,
                    }],
                ),
                now,
            ),
            LiveNext::Follow
        );
        assert_eq!(state.live_cursor("work"), None);
        assert!(state.project("work", "api").unwrap().lead.is_some());
    }

    #[tokio::test]
    async fn a_refresh_older_than_a_pushed_start_keeps_the_pushed_status() {
        let (_work, _dir, core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        state.apply_live_runs("work", update(7, 0, Some(Vec::new()), Vec::new()), now);
        // A refresh starts while the lead is idle ...
        let mut older = refresh(&core).await;
        older.started_after_lead_polls(state.lead_polls());
        // ... a run start is pushed ...
        state.apply_live_runs(
            "work",
            update(
                7,
                1,
                None,
                vec![LiveRunEvent::RunStarted {
                    run: lead_run(1, "api", 99_000),
                }],
            ),
            now,
        );
        // ... and the refresh's idle answer, arriving last, does not undo it.
        state.apply(older);
        assert_eq!(
            state.project("work", "api").unwrap().lead,
            Some(Timestamp::from_millis(99_000))
        );
    }

    fn draft(run: i64, text: &str) -> LiveRunEvent {
        LiveRunEvent::ReplyDraft {
            run_id: RunId(run),
            text: text.to_owned(),
        }
    }

    fn at(millis: i64) -> When {
        When {
            now: Timestamp::from_millis(millis),
            offset_minutes: 0,
        }
    }

    fn reply_from(seq: i64, run: i64, text: &str) -> SpaceFeedItem {
        let mut item = feed_item(seq, OutboxKind::Message, json!({ "text": text }), 101_000);
        item.message.run_id = Some(RunId(run));
        SpaceFeedItem {
            space: "work".to_owned(),
            item,
        }
    }

    #[tokio::test]
    async fn a_streamed_reply_grows_then_its_message_replaces_it() {
        let (_work, _dir, _core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        state.apply_live_runs("work", update(7, 0, Some(Vec::new()), Vec::new()), now);
        state.apply_live_runs(
            "work",
            update(
                7,
                3,
                None,
                vec![
                    LiveRunEvent::RunStarted {
                        run: lead_run(1, "api", 100_000),
                    },
                    draft(1, "The ans"),
                    draft(1, "The answer is 4."),
                ],
            ),
            now,
        );
        assert_eq!(
            state.lead_draft("work", "api", &at(100_000)),
            Some("The answer is 4.")
        );
        // The run ends having sent it: the draft stays until the message.
        state.apply_live_runs(
            "work",
            update(
                7,
                4,
                None,
                vec![LiveRunEvent::RunEnded {
                    run_id: RunId(1),
                    ended_at: now,
                }],
            ),
            now,
        );
        assert_eq!(
            state.lead_draft("work", "api", &at(101_000)),
            Some("The answer is 4.")
        );
        // A message from another run leaves it; its own replaces it.
        state.receive(reply_from(40, 9, "other"));
        assert!(state.lead_draft("work", "api", &at(101_000)).is_some());
        state.receive(reply_from(41, 1, "The answer is 4."));
        assert_eq!(state.lead_draft("work", "api", &at(101_000)), None);
    }

    #[tokio::test]
    async fn a_second_reply_of_the_same_run_streams_after_the_first_arrives() {
        let (_work, _dir, _core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        state.apply_live_runs("work", update(7, 0, Some(Vec::new()), Vec::new()), now);
        state.apply_live_runs(
            "work",
            update(
                7,
                2,
                None,
                vec![
                    LiveRunEvent::RunStarted {
                        run: lead_run(1, "api", 100_000),
                    },
                    draft(1, "First."),
                ],
            ),
            now,
        );
        // The first reply arrives while the run, given a follow-up, writes
        // the second.
        state.apply_live_runs("work", update(7, 3, None, vec![draft(1, "Sec")]), now);
        state.receive(reply_from(41, 1, "First."));
        assert_eq!(
            state.lead_draft("work", "api", &at(101_000)),
            Some("Sec"),
            "not the reply that arrived"
        );
        state.apply_live_runs(
            "work",
            update(7, 4, None, vec![draft(1, "Second answer.")]),
            now,
        );
        assert_eq!(
            state.lead_draft("work", "api", &at(101_000)),
            Some("Second answer.")
        );
        // The first reply's draft, replayed, does not come back.
        state.apply_live_runs("work", update(7, 5, None, vec![draft(1, "First.")]), now);
        assert_eq!(state.lead_draft("work", "api", &at(101_000)), None);
        state.receive(reply_from(42, 1, "Second answer."));
        assert_eq!(state.lead_draft("work", "api", &at(101_000)), None);
    }

    #[tokio::test]
    async fn a_sent_draft_whose_message_never_comes_goes_after_the_linger() {
        let (_work, _dir, _core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        state.apply_live_runs(
            "work",
            update(7, 0, Some(vec![lead_run(1, "api", 99_000)]), Vec::new()),
            now,
        );
        state.apply_live_runs("work", update(7, 1, None, vec![draft(1, "Hi")]), now);
        state.apply_live_runs(
            "work",
            update(
                7,
                2,
                None,
                vec![LiveRunEvent::RunEnded {
                    run_id: RunId(1),
                    ended_at: now,
                }],
            ),
            now,
        );
        let linger = i64::try_from(DRAFT_LINGER.as_millis()).unwrap();
        assert!(
            state
                .lead_draft("work", "api", &at(100_000 + linger - 1))
                .is_some()
        );
        assert_eq!(state.lead_draft("work", "api", &at(100_000 + linger)), None);
    }

    #[tokio::test]
    async fn a_withdrawn_draft_disappears_at_once_even_as_its_run_ends() {
        let (_work, _dir, _core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        state.apply_live_runs(
            "work",
            update(7, 0, Some(vec![lead_run(1, "api", 99_000)]), Vec::new()),
            now,
        );
        state.apply_live_runs("work", update(7, 1, None, vec![draft(1, "Let me")]), now);
        // Narration before a tool call is withdrawn while the run goes on.
        state.apply_live_runs("work", update(7, 2, None, vec![draft(1, "")]), now);
        assert_eq!(state.lead_draft("work", "api", &at(100_000)), None);
        assert!(state.project("work", "api").unwrap().lead.is_some());
        // Retracted (stay_silent, a stop) in the same answer as the end.
        state.apply_live_runs("work", update(7, 3, None, vec![draft(1, "Half")]), now);
        state.apply_live_runs(
            "work",
            update(
                7,
                5,
                None,
                vec![
                    draft(1, ""),
                    LiveRunEvent::RunEnded {
                        run_id: RunId(1),
                        ended_at: now,
                    },
                ],
            ),
            now,
        );
        assert_eq!(state.lead_draft("work", "api", &at(100_000)), None);
    }

    #[tokio::test]
    async fn a_reconnect_shows_the_current_draft_and_drops_an_ended_one() {
        let (_work, _dir, _core, mut state) = loaded().await;
        let now = Timestamp::from_millis(100_000);
        let mut writing = lead_run(1, "api", 99_000);
        writing.reply_draft = Some("Half way".to_owned());
        state.apply_live_runs("work", update(7, 0, Some(vec![writing]), Vec::new()), now);
        assert_eq!(
            state.lead_draft("work", "api", &at(100_000)),
            Some("Half way"),
            "a follower joining mid-reply sees it"
        );
        // The connection drops; the run ends meanwhile; a fresh snapshot
        // cannot say whether it was sent, so the draft goes.
        assert_eq!(
            state.apply_live_runs("work", Err(ApiError::Unreachable("gone".to_owned())), now),
            LiveNext::Backoff
        );
        state.apply_live_runs("work", update(8, 0, Some(Vec::new()), Vec::new()), now);
        assert_eq!(state.lead_draft("work", "api", &at(100_000)), None);
    }

    #[tokio::test]
    async fn the_reply_streaming_setting_loads_and_saves() {
        let (work, _dir, core, mut state) = loaded().await;
        assert_eq!(state.reply_streaming("work"), Err("Loading…"));
        state.apply_reply_streaming("work".to_owned(), core.reply_streaming(Some("work")).await);
        assert_eq!(state.reply_streaming("work"), Ok(false), "off by default");
        let on = core.set_reply_streaming(Some("work"), true).await;
        assert!(*work.stream_replies.lock().unwrap());
        state.apply_reply_streaming("work".to_owned(), on);
        assert_eq!(state.reply_streaming("work"), Ok(true));
    }
}

mod live_cards {
    use crate::made_by_a_run;
    use threadlane_core::ids::ProjectId;
    use threadlane_core::live::{LiveAct, LiveCursor, LiveRun, LiveRunEvent, LiveRunUpdate};
    use threadlane_core::model::LaneKind;

    use super::*;

    fn made(id: i64, key: Option<&str>, parent: Option<i64>, at: i64) -> TaskSummary {
        let mut summary = task(id, TaskStatus::Queued, None);
        summary.task.created_by_call = key.map(str::to_owned);
        summary.task.parent_task_id = parent.map(TaskId);
        summary.task.created_at = Timestamp::from_millis(at);
        summary
    }

    fn run(id: i64, lane_kind: LaneKind, task_id: Option<i64>, acts: Vec<LiveAct>) -> LiveRun {
        LiveRun {
            run_id: RunId(id),
            lane_id: LaneId(id * 10),
            lane_kind,
            project_id: ProjectId(1),
            project: "api".to_owned(),
            task_id: task_id.map(TaskId),
            started_at: Timestamp::from_millis(3_000),
            latest_step: None,
            reply_draft: None,
            acts,
        }
    }

    fn update(
        seq: u64,
        snapshot: Option<Vec<LiveRun>>,
        events: Vec<LiveRunEvent>,
    ) -> Result<LiveRunUpdate, ApiError> {
        Ok(LiveRunUpdate {
            cursor: LiveCursor { epoch: 7, seq },
            snapshot,
            events,
        })
    }

    #[test]
    fn only_tasks_a_run_made_itself_count_as_the_leads() {
        assert!(made_by_a_run(&made(1, Some("s3:toolu_1"), None, 0).task));
        assert!(made_by_a_run(
            &made(1, Some("r12:create_task:ab"), None, 0).task
        ));
        assert!(made_by_a_run(
            &made(1, Some("s3:perform:D-0001"), None, 0).task
        ));
        assert!(!made_by_a_run(&made(1, Some("client:x"), None, 0).task));
        assert!(!made_by_a_run(&made(1, None, None, 0).task));
        assert!(
            !made_by_a_run(&made(1, Some("s3:toolu_1"), Some(9), 0).task),
            "a subtask belongs to its parent"
        );
    }

    #[tokio::test]
    async fn created_tasks_show_as_cards_mid_run_and_after_a_reload() {
        let work = FakeHub::new("Work", Vec::new());
        *work.tasks.lock().unwrap() = vec![
            made(1, Some("s3:toolu_1"), None, 2_000),
            made(2, Some("client:abc"), None, 2_100),
            made(3, Some("s4:toolu_9"), Some(1), 2_200),
        ];
        let (_dir, core) = core(&[("work", &work)]);
        let mut state = AppState::default();
        state.apply(refresh(&core).await);
        state.apply_project(load_project(&core, "work", "api").await);
        state.sent(
            "work",
            "api",
            "Fix the login page",
            EventId(1),
            Timestamp::from_millis(1_000),
        );
        let lines = said(&state.conversation("work", "api", &when()));
        assert!(lines.contains(&"created T-0001".to_owned()), "{lines:?}");
        let you = lines
            .iter()
            .position(|line| line.starts_with("you:"))
            .unwrap();
        let card = lines
            .iter()
            .position(|line| line == "created T-0001")
            .unwrap();
        assert!(you < card, "the card follows the message it answers");
        assert!(
            !lines
                .iter()
                .any(|line| line.contains("T-0002") || line.contains("T-0003")),
            "yours and subtasks are not the lead's cards: {lines:?}"
        );

        // A live snapshot (a reload mid-run) holds a task the list has not
        // caught up with yet: it joins the same group of cards.
        let now = Timestamp::from_millis(3_500);
        let pushed = LiveAct::TaskCreated {
            task_id: TaskId(4),
            title: "Add tests".to_owned(),
            agent: "Reviewer".to_owned(),
        };
        state.apply_live_runs(
            "work",
            update(
                1,
                Some(vec![run(1, LaneKind::Lead, None, vec![pushed])]),
                Vec::new(),
            ),
            now,
        );
        assert!(
            state.take_live_acts("work").is_empty(),
            "a snapshot's acts are not news"
        );
        let lines = said(&state.conversation("work", "api", &when()));
        assert!(
            lines.contains(&"created T-0001, T-0004".to_owned()),
            "{lines:?}"
        );

        // Pushed acts are handed over once, to read what they name; a task
        // run's step shows on its card.
        let asked = LiveAct::DecisionOpened {
            decision_id: DecisionId(5),
            question: "Ship it?".to_owned(),
        };
        let step = lead_step("Called Bash · cargo test", 3_400);
        state.apply_live_runs(
            "work",
            update(
                4,
                None,
                vec![
                    LiveRunEvent::RunStep {
                        run_id: RunId(1),
                        step: lead_step(&asked.describe(), 3_300),
                        act: Some(asked.clone()),
                    },
                    LiveRunEvent::RunStarted {
                        run: run(2, LaneKind::Task, Some(1), Vec::new()),
                    },
                    LiveRunEvent::RunStep {
                        run_id: RunId(2),
                        step: step.clone(),
                        act: Some(LiveAct::PullRequest { task_id: TaskId(1) }),
                    },
                ],
            ),
            now,
        );
        assert_eq!(
            state.take_live_acts("work"),
            vec![asked, LiveAct::PullRequest { task_id: TaskId(1) }]
        );
        assert!(state.take_live_acts("work").is_empty());
        assert_eq!(state.live_task_step("work", TaskId(1)), Some(&step));
        assert_eq!(state.live_task_step("work", TaskId(2)), None);

        // The run ends and the task list knows the task: the card stays,
        // read from the task itself.
        let mut fourth = made(4, Some("s3:toolu_2"), None, 3_000);
        fourth.task.title = "Add tests".to_owned();
        work.tasks.lock().unwrap().push(fourth);
        state.apply_live_runs(
            "work",
            update(
                5,
                None,
                vec![LiveRunEvent::RunEnded {
                    run_id: RunId(1),
                    ended_at: now,
                }],
            ),
            now,
        );
        state.apply_project(load_project(&core, "work", "api").await);
        let lines = said(&state.conversation("work", "api", &when()));
        assert!(
            lines.contains(&"created T-0001, T-0004".to_owned()),
            "{lines:?}"
        );

        // The lead's reply names them: its rows leave out what is carded in
        // this turn, so nothing shows twice. After your next message, a reply
        // naming them lists them again.
        let reply = |seq: i64, at: i64| SpaceFeedItem {
            space: "work".to_owned(),
            item: feed_item(
                seq,
                OutboxKind::Message,
                json!({"text": "Queued T-0001 and T-0004; T-0002 is yours."}),
                at,
            ),
        };
        state.receive(reply(9, 4_000));
        state.sent(
            "work",
            "api",
            "Status?",
            EventId(2),
            Timestamp::from_millis(5_000),
        );
        state.receive(reply(10, 6_000));
        let carded: Vec<Vec<TaskId>> = state
            .conversation("work", "api", &when())
            .iter()
            .filter_map(|line| match line {
                Line::Lead { carded, .. } => Some(carded.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(carded, vec![vec![TaskId(1), TaskId(4)], Vec::new()]);
    }
}

#[test]
fn results_reported_on_their_own_stay_shown_together() {
    let mut state = AppState::default();
    let hubs = state.report_beside(
        None,
        Activity::Failed("The hub of Work was not restarted.".to_owned()),
    );
    // The CLI sync finishes later and joins the hub's result.
    let clis = state.report_beside(
        Some(hubs),
        Activity::Done("Updated the threadlane CLI.".to_owned()),
    );
    assert_eq!(
        state.activity(),
        Some(&Activity::Failed(
            "The hub of Work was not restarted. Updated the threadlane CLI.".to_owned()
        ))
    );
    assert_ne!(clis, hubs);
    // Two successes stay a success.
    let first = state.report_beside(None, Activity::Done("A.".to_owned()));
    state.report_beside(Some(first), Activity::Done("B.".to_owned()));
    assert_eq!(state.activity(), Some(&Activity::Done("A. B.".to_owned())));
    // Once something else was reported, a result stands on its own.
    let stale = state.activity_revision();
    state.report(Activity::Working("Restarting the hub…".to_owned()));
    state.report_beside(Some(stale), Activity::Done("C.".to_owned()));
    assert_eq!(state.activity(), Some(&Activity::Done("C.".to_owned())));
}

fn worker_report(
    name: &str,
    online: bool,
    claude: Option<&[&str]>,
) -> threadlane_core::worker_skills::WorkerSkills {
    let capabilities = match claude {
        Some(names) => json!({"skills": {"claude": names}}),
        None => json!({}),
    };
    threadlane_core::worker_skills::WorkerSkills::from_report(
        MachineId::from(1),
        name.into(),
        false,
        online,
        Some(Timestamp::from_millis(1_000)),
        &capabilities,
        Timestamp::from_millis(2_000),
    )
}

#[tokio::test]
async fn the_agent_editor_names_each_eligible_worker_with_its_skill_availability() {
    use threadlane_core::model::SkillBinding;
    use threadlane_core::worker_skills::{Availability, UnknownReason};
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    work.org(OrgRequest::CreateAgent {
        name: "Reviewer".into(),
        role: "reviewer".into(),
        instructions: "Review.".into(),
        backends: vec![BackendKind::Claude],
    })
    .await
    .unwrap();
    let mut state = AppState::paired(["work"]);
    state.apply(refresh(&core).await);
    state.open_agent_edit("work", "Reviewer").unwrap();
    // Assignments not loaded yet: not taken for an unbound agent.
    assert_eq!(state.worker_projects("work", "Reviewer"), None);
    assert!(state.agent_edit().unwrap().worker_skills.is_empty());
    let projects = state
        .targets()
        .into_iter()
        .map(|(space, project)| (space.to_owned(), project.to_owned()))
        .collect();
    state.apply_modes(load_modes(&core, projects).await);
    // Bound nowhere: it shows General's workers, still loading.
    let projects = state.worker_projects("work", "Reviewer").expect("known");
    assert_eq!(projects, [None]);
    let edit = state.agent_edit_mut().unwrap();
    edit.set_worker_projects(projects);
    assert_eq!(
        edit.worker_skills,
        [ProjectWorkers {
            project: None,
            workers: None
        }]
    );
    let instance = edit.instance();
    let review = SkillBinding {
        backend: BackendKind::Claude,
        name: "review".into(),
    };
    // Picked but not saved: the preview follows the picks.
    edit.skills = vec![review.clone()];
    edit.set_worker_skills(
        None,
        Ok(vec![
            worker_report("studio", true, Some(&["review"])),
            worker_report("laptop", true, Some(&["lint"])),
            worker_report("old-mini", true, None),
            worker_report("away", false, Some(&["review"])),
        ]),
    );
    let Some(Ok(workers)) = edit.worker_skills[0].workers.clone() else {
        panic!("answered")
    };
    let lines = edit.worker_lines(&workers);
    let shown: Vec<(&str, Availability)> = lines
        .iter()
        .map(|line| (line.worker.as_str(), line.skills[0].1))
        .collect();
    assert_eq!(
        shown,
        [
            ("studio", Availability::Available),
            ("laptop", Availability::Missing),
            (
                "old-mini",
                Availability::Unknown(UnknownReason::NotReported)
            ),
            ("away", Availability::Unknown(UnknownReason::Offline)),
        ]
    );
    assert_eq!(lines[0].skills[0].0, review);

    // A fresh answer, after the worker reconnects, replaces the old one.
    edit.set_worker_skills(
        None,
        Ok(vec![worker_report("away", true, Some(&["review"]))]),
    );
    let Some(Ok(workers)) = edit.worker_skills[0].workers.clone() else {
        panic!("answered")
    };
    assert_eq!(
        edit.worker_lines(&workers)[0].skills[0].1,
        Availability::Available
    );
    // A skill only a worker has can still be picked (#884).
    assert_eq!(edit.worker_listed_skills(), vec![review.clone()]);
    // An answer for a project not shown is dropped; an older hub's refusal shows.
    edit.set_worker_skills(Some("elsewhere"), Ok(Vec::new()));
    assert_eq!(edit.worker_skills.len(), 1);
    edit.set_worker_skills(None, Err("unknown request".into()));
    assert_eq!(
        edit.worker_skills[0].workers,
        Some(Err("unknown request".into()))
    );
    // A refresh keeps the shown answer until the new one arrives.
    edit.set_worker_projects(vec![None]);
    assert!(edit.worker_skills[0].workers.is_some());
    assert!(edit.is_instance(&instance));
    // A reopened editor is another instance: a late answer for the old one is not its.
    state.close_agent_edit();
    state.open_agent_edit("work", "Reviewer").unwrap();
    assert!(!state.agent_edit().unwrap().is_instance(&instance));
}

#[tokio::test]
async fn this_computer_shows_once_and_each_space_lists_only_its_other_machines() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let hub = claude_machine(1, MachineStatus::Online, "me@example.com", 40, 5);
    let mut worker = claude_machine(2, MachineStatus::Online, "me@example.com", 40, 5);
    worker.name = "mini".to_owned();
    *work.machines.lock().unwrap() = vec![hub.clone(), worker.clone()];
    *work.accounts.lock().unwrap() = vec![
        Account {
            id: threadlane_core::ids::AccountId(1),
            label: "me@example.com".to_owned(),
            backend: BackendKind::Claude,
            max_parallel: None,
            cooldown_until: None,
        },
        Account {
            id: threadlane_core::ids::AccountId(2),
            label: "codex@machine-1".to_owned(),
            backend: BackendKind::Codex,
            max_parallel: None,
            cooldown_until: None,
        },
    ];
    *home.machines.lock().unwrap() = vec![hub.clone()];
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);

    let local: Vec<_> = state
        .local_hub()
        .iter()
        .map(|(space, machine)| (space.name.as_str(), machine.id))
        .collect();
    assert_eq!(local, [("work", MachineId(1)), ("home", MachineId(1))]);

    let space = state.space("work").unwrap();
    let others: Vec<_> = space.other_machines().map(|m| m.name.as_str()).collect();
    assert_eq!(others, ["mini"], "the hub shows once, as this computer");
    assert_eq!(state.space("home").unwrap().other_machines().count(), 0);

    assert!(space.limit_writable(&worker));
    let mut revoked = worker.clone();
    revoked.status = MachineStatus::Revoked;
    assert!(!space.limit_writable(&revoked));
}

#[tokio::test]
async fn each_login_shows_once_with_its_usage_and_where_it_is_at_its_limit() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    // Both spaces run on this computer's hub, logged in to one account.
    let hub = claude_machine(1, MachineStatus::Online, "me@example.com", 40, 10);
    let mut worker = claude_machine(2, MachineStatus::Online, "me@example.com", 70, 12);
    worker.name = "mini".to_owned();
    *work.machines.lock().unwrap() = vec![hub.clone(), worker];
    *home.machines.lock().unwrap() = vec![hub];
    let account = |id, label: &str, backend, cooldown_until| Account {
        id: threadlane_core::ids::AccountId(id),
        label: label.to_owned(),
        backend,
        max_parallel: None,
        cooldown_until,
    };
    *work.accounts.lock().unwrap() = vec![
        account(1, "me@example.com", BackendKind::Claude, None),
        account(2, "codex@machine-1", BackendKind::Codex, None),
    ];
    *home.accounts.lock().unwrap() = vec![account(
        1,
        "me@example.com",
        BackendKind::Claude,
        Some(Timestamp::from_millis(60 * 60_000)),
    )];
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let when = When {
        now: Timestamp::from_millis(15 * 60_000),
        offset_minutes: 0,
    };

    let logins = state.logins(&when);
    let shown: Vec<_> = logins
        .iter()
        .map(|login| (login.label.as_str(), login.machines.clone()))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "me@example.com",
                vec!["this computer".to_owned(), "mini".to_owned()]
            ),
            ("codex@machine-1", Vec::new()),
        ],
        "a reported account is one login in every space that uses it"
    );
    let shared = &logins[0];
    assert_eq!(shared.left, Some(30), "the newest reading, from mini");
    assert_eq!(shared.read.as_deref(), Some("3 min ago"));
    assert_eq!(shared.spaces, ["work", "home"]);
    assert_eq!(
        shared.limited,
        [("home".to_owned(), Timestamp::from_millis(60 * 60_000))]
    );
    assert_eq!(logins[1].left, None, "nobody reads an account nobody uses");
}

#[tokio::test]
async fn a_logged_in_cli_is_a_login_before_it_has_a_reading_and_fallbacks_stay_per_hub() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let probe = json!({ "opencode": {
        "installed": true, "version": "1.0", "logged_in": true, "account_label": null
    } });
    let mut hub = machine(1, MachineStatus::Online);
    hub.backends = probe.clone();
    let mut worker = machine(2, MachineStatus::Online);
    worker.is_hub = false;
    worker.backends = probe;
    // Machine 2 of work and machine 2 of home are different computers,
    // though they share a name.
    *work.machines.lock().unwrap() = vec![hub.clone(), worker.clone()];
    *home.machines.lock().unwrap() = vec![hub, worker];
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let when = When {
        now: Timestamp::from_millis(0),
        offset_minutes: 0,
    };
    let shown: Vec<_> = state
        .logins(&when)
        .into_iter()
        .map(|login| (login.label, login.machines, login.left))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "opencode@machine-1".to_owned(),
                vec!["this computer".to_owned()],
                None
            ),
            (
                "opencode@machine-2".to_owned(),
                vec!["machine-2".to_owned()],
                None
            ),
            (
                "opencode@machine-2".to_owned(),
                vec!["machine-2".to_owned()],
                None
            ),
        ]
    );
}

#[tokio::test]
async fn stand_in_account_records_without_a_login_stay_per_machine() {
    let work = FakeHub::new("Work", Vec::new());
    let home = FakeHub::new("Home", Vec::new());
    let mut worker = machine(2, MachineStatus::Offline);
    worker.is_hub = false;
    for hub in [&work, &home] {
        *hub.machines.lock().unwrap() = vec![machine(1, MachineStatus::Online), worker.clone()];
        *hub.accounts.lock().unwrap() = ["codex@machine-1", "codex@machine-2"]
            .into_iter()
            .zip(1..)
            .map(|(label, id)| Account {
                id: threadlane_core::ids::AccountId(id),
                label: label.to_owned(),
                backend: BackendKind::Codex,
                max_parallel: None,
                cooldown_until: None,
            })
            .collect();
    }
    let (_dir, core) = core(&[("work", &work), ("home", &home)]);
    let mut state = AppState::default();
    state.apply(refresh(&core).await);
    let when = When {
        now: Timestamp::from_millis(0),
        offset_minutes: 0,
    };
    let shown: Vec<_> = state
        .logins(&when)
        .into_iter()
        .map(|login| (login.label, login.spaces))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "codex@machine-1".to_owned(),
                vec!["work".to_owned(), "home".to_owned()]
            ),
            ("codex@machine-2".to_owned(), vec!["work".to_owned()]),
            ("codex@machine-2".to_owned(), vec!["home".to_owned()]),
        ],
        "machine 1 is this computer in both; each hub's machine 2 is its own"
    );
}

fn bundle_preview() -> threadlane_core::skill_import::BundlePreview {
    use threadlane_core::skill_import::{
        BundlePreview, BundleSource, ImportState, ImportWorker, PreviewSkill,
    };
    let worker = |id, name: &str, is_hub, state| ImportWorker {
        machine: MachineId::from(id),
        name: name.into(),
        is_hub,
        state,
    };
    BundlePreview {
        review: "reviewed-hash".into(),
        source: BundleSource {
            repository: "acme/plugins".into(),
            path: "plugins/testing".into(),
            commit: "a".repeat(40),
            reference: None,
        },
        name: "testing".into(),
        version: None,
        description: None,
        author: None,
        license: Some("MIT".into()),
        repository_license: Some("Apache-2.0".into()),
        skills: vec![PreviewSkill {
            name: "junit".into(),
            description: "About JUnit".into(),
            files: Vec::new(),
        }],
        left_out: Vec::new(),
        workers: vec![
            worker(1, "hub", true, ImportState::Ready),
            worker(2, "laptop", false, ImportState::Offline),
            worker(3, "old", false, ImportState::Outdated),
        ],
    }
}

/// What the fake hub answers for #907's requests.
fn imported_skill_reply(request: &OrgRequest) -> Option<Result<OrgReply, ApiError>> {
    use threadlane_core::skill_import::{SkillOutcome, SkillResult, SkillUpdate};
    let outcome = |name: &str, result| SkillOutcome {
        name: name.into(),
        result,
        found_by: Vec::new(),
        readiness: Vec::new(),
    };
    Some(match request {
        OrgRequest::ImportedSkills => Ok(OrgReply::ImportedSkills {
            imported: imported_skills(),
        }),
        OrgRequest::PreviewSkillUpdate {
            machine,
            name,
            commit,
        } => {
            assert_eq!(
                (*machine, name.as_str(), commit.as_str()),
                (MachineId::from(1), "testing", "a".repeat(40).as_str())
            );
            let mut preview = bundle_preview();
            preview.review = "update-hash".into();
            preview.source.commit = "b".repeat(40);
            let imported = imported_skills();
            Ok(OrgReply::SkillUpdate {
                update: Box::new(SkillUpdate {
                    machine: *machine,
                    worker: "hub".into(),
                    installed: imported.workers[0].bundles[0].clone(),
                    preview,
                    bound: imported.bound,
                }),
            })
        }
        OrgRequest::UpdateSkillBundle {
            review,
            machine,
            name,
            commit,
        } => {
            assert_eq!(
                (review.as_str(), *machine, name.as_str()),
                ("update-hash", MachineId::from(1), "testing")
            );
            if commit != &"a".repeat(40) {
                return Some(Err(ApiError::NotFound(
                    "testing at commit bbbbbbbbbbbb is no longer installed on hub; refresh the list"
                        .into(),
                )));
            }
            Ok(OrgReply::SkillsImported {
                skills: vec![
                    outcome("junit", SkillResult::Updated),
                    outcome("pytest", SkillResult::Removed),
                ],
            })
        }
        OrgRequest::RemoveSkillBundle { machine, name, .. } => {
            assert_eq!((*machine, name.as_str()), (MachineId::from(1), "testing"));
            Ok(OrgReply::SkillsImported {
                skills: vec![
                    outcome("junit", SkillResult::Removed),
                    outcome("pytest", SkillResult::Removed),
                ],
            })
        }
        _ => return None,
    })
}

fn imported_skills() -> threadlane_core::skill_import::ImportedSkills {
    use threadlane_core::skill_import::{
        BoundAgent, ImportState, ImportedSkills, InstalledBundle, WorkerImports,
    };
    let mut source = bundle_preview().source;
    source.reference = Some("main".into());
    let worker = |id, name: &str, state, bundles| WorkerImports {
        machine: MachineId::from(id),
        name: name.into(),
        is_hub: id == 1,
        state,
        bundles,
    };
    ImportedSkills {
        rollouts: Vec::new(),
        workers: vec![
            worker(
                1,
                "hub",
                ImportState::Ready,
                vec![InstalledBundle {
                    name: "testing".into(),
                    source: source.clone(),
                    skills: vec!["junit".into(), "pytest".into()],
                }],
            ),
            worker(
                2,
                "laptop",
                ImportState::Offline,
                vec![InstalledBundle {
                    name: "testing".into(),
                    source,
                    skills: vec!["junit".into()],
                }],
            ),
            worker(3, "empty", ImportState::Ready, Vec::new()),
        ],
        bound: vec![
            BoundAgent {
                agent: AgentId::from(7),
                name: "Tester".into(),
                skills: vec!["other".into(), "pytest".into()],
            },
            BoundAgent {
                agent: AgentId::from(8),
                name: "Writer".into(),
                skills: vec!["docs".into()],
            },
        ],
    }
}

#[tokio::test]
async fn an_import_is_updated_after_review_and_removed_after_a_warning() {
    use crate::{PendingChange, bound_warning, installed_line};
    use threadlane_core::skill_import::SkillResult;
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work", "home"]);
    assert_eq!(state.begin_imported_listing("work"), None, "pane closed");
    state.open_skill_import("work");
    let pane = state.begin_imported_listing("work").unwrap();
    assert_eq!(
        state.begin_imported_listing("work"),
        None,
        "already reading"
    );
    let listed = core
        .imported_skills(Some("work"))
        .await
        .map_err(|error| describe(&error));
    assert!(
        state.apply_imported_listing("work", pane, listed.clone()),
        "a listing asked for meanwhile is read next"
    );
    let pane = state.begin_imported_listing("work").unwrap();
    assert!(!state.apply_imported_listing("work", pane, listed));
    let view = state.skill_import("work").unwrap();
    let workers: Vec<&str> = view.imports().iter().map(|w| w.name.as_str()).collect();
    assert_eq!(
        workers,
        ["hub", "laptop"],
        "a worker with no import is left out"
    );
    assert_eq!(
        installed_line(&view.imports()[0].bundles[0]),
        "acme/plugins/plugins/testing at aaaaaaaaaaaa · updates follow main · junit, pytest"
    );
    let a = "a".repeat(40);

    // Update: both commits are shown before anything is applied.
    let request = state
        .begin_update_review("work", MachineId::from(1), "testing", &a)
        .unwrap();
    assert_eq!(
        state.begin_update_review("work", MachineId::from(1), "testing", &a),
        None,
        "already reading"
    );
    let update = core
        .preview_skill_update(
            Some("work"),
            request.machine,
            &request.name,
            &request.commit,
        )
        .await
        .map_err(|error| describe(&error));
    state.apply_update_review("work", request.token, update);
    let view = state.skill_import("work").unwrap();
    assert!(view.imported.is_some(), "a review keeps the listing");
    let Some(PendingChange::Update(update)) = &view.change else {
        panic!("{:?}", view.change)
    };
    assert_eq!(update.installed.source.commit, a);
    assert_eq!(update.preview.source.commit, "b".repeat(40));
    assert_eq!(update.dropped(), ["pytest"]);
    let change = view.change.clone().unwrap();
    assert_eq!(change.bound(), [("Tester", vec!["pytest"])]);
    assert_eq!(
        bound_warning(&change.bound(), false).as_deref(),
        Some("Bound to Tester (pytest): their next runs on this worker use the updated skills.")
    );
    let apply = state.begin_import_change("work").unwrap();
    assert_eq!(apply.review.as_deref(), Some("update-hash"));
    assert_eq!(
        apply.commit, a,
        "the installed commit, checked by the worker"
    );
    assert_eq!(state.begin_import_change("work"), None, "already applying");
    let result = core
        .update_skill_bundle(
            Some("work"),
            apply.review.as_deref().unwrap(),
            apply.machine,
            &apply.name,
            &apply.commit,
        )
        .await
        .map_err(|error| describe(&error));
    assert_eq!(
        state.apply_import_change("work", &apply, result),
        Ok("Updated testing on hub.".into())
    );
    let view = state.skill_import("work").unwrap();
    assert!(view.change.is_none());
    let (_, skills) = view.outcome.clone().unwrap();
    assert_eq!(skills[0].result, SkillResult::Updated);
    assert_eq!(
        skill_outcome_line(&skills[1]),
        ("pytest: removed".into(), false)
    );

    // A stale update fails clearly and keeps its review on screen.
    let request = state
        .begin_update_review("work", MachineId::from(1), "testing", &a)
        .unwrap();
    let update = core
        .preview_skill_update(
            Some("work"),
            request.machine,
            &request.name,
            &request.commit,
        )
        .await
        .map_err(|error| describe(&error));
    state.apply_update_review("work", request.token, update);
    let mut stale = state.begin_import_change("work").unwrap();
    stale.commit = "b".repeat(40);
    let result = core
        .update_skill_bundle(
            Some("work"),
            "update-hash",
            stale.machine,
            &stale.name,
            &stale.commit,
        )
        .await
        .map_err(|error| describe(&error));
    let failed = state
        .apply_import_change("work", &stale, result)
        .unwrap_err();
    assert!(failed.contains("no longer installed"), "{failed}");
    let view = state.skill_import("work").unwrap();
    assert!(view.error.as_deref().unwrap().contains("refresh the list"));
    assert!(matches!(view.change, Some(PendingChange::Update(_))));
    state.cancel_import_change("work");
    assert!(state.skill_import("work").unwrap().change.is_none());

    // Remove: the bound agents are shown and the owner confirms.
    state.ask_import_removal("work", MachineId::from(2), "testing", "unknown");
    assert!(
        state.skill_import("work").unwrap().change.is_none(),
        "not listed"
    );
    state.ask_import_removal("work", MachineId::from(1), "testing", &a);
    let change = state.skill_import("work").unwrap().change.clone().unwrap();
    assert!(matches!(change, PendingChange::Remove { .. }));
    assert_eq!(
        bound_warning(&change.bound(), true).as_deref(),
        Some(
            "Bound to Tester (pytest): they can't use these skills on this worker once they \
             are removed."
        )
    );
    // A listing that finds the worker offline holds the confirmation back
    // until one finds it ready again.
    let ready = state
        .skill_import("work")
        .unwrap()
        .imported
        .clone()
        .unwrap();
    let mut offline = ready.clone();
    offline.workers[0].state = threadlane_core::skill_import::ImportState::Offline;
    let pane = state.begin_imported_listing("work").unwrap();
    state.apply_imported_listing("work", pane, Ok(offline));
    assert!(state.skill_import("work").unwrap().change_blocked());
    assert_eq!(state.begin_import_change("work"), None, "worker offline");
    // An offline worker that lists no bundles still holds it back.
    let mut bare = ready.clone();
    bare.workers[0].state = threadlane_core::skill_import::ImportState::Offline;
    bare.workers[0].bundles.clear();
    let pane = state.begin_imported_listing("work").unwrap();
    state.apply_imported_listing("work", pane, Ok(bare));
    assert!(state.skill_import("work").unwrap().change_blocked());
    assert_eq!(
        state.begin_import_change("work"),
        None,
        "offline, no bundles"
    );
    let pane = state.begin_imported_listing("work").unwrap();
    state.apply_imported_listing("work", pane, Ok(ready));
    assert!(!state.skill_import("work").unwrap().change_blocked());
    let remove = state.begin_import_change("work").unwrap();
    assert_eq!(remove.review, None);
    assert_eq!(
        (remove.machine, remove.worker.as_str()),
        (MachineId::from(1), "hub")
    );
    let result = core
        .remove_skill_bundle(Some("work"), remove.machine, &remove.name, &remove.commit)
        .await
        .map_err(|error| describe(&error));
    assert_eq!(
        state.apply_import_change("work", &remove, result),
        Ok("Removed testing from hub.".into())
    );

    // A late review answer for an earlier action is dropped.
    let late = state
        .begin_update_review("work", MachineId::from(1), "testing", &a)
        .unwrap();
    state.apply_update_review("work", late.token, Err("slow".into()));
    let token = state.begin_bundle_preview("work").unwrap();
    state.apply_update_review("work", late.token, Err("late".into()));
    let view = state.skill_import("work").unwrap();
    assert_eq!(view.error, None);
    assert!(view.imported.is_some(), "a new preview keeps the listing");
    state.apply_bundle_preview("work", token, Err("done".into()));
    assert!(state.skill_import("home").is_none(), "one space only");
}

#[tokio::test]
async fn a_bundle_is_reviewed_then_installed_on_the_worker_picked() {
    use threadlane_core::skill_import::{SkillOutcome, SkillResult};
    let work = FakeHub::new("Work", Vec::new());
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::paired(["work", "home"]);
    assert_eq!(state.begin_bundle_preview("work"), None, "pane closed");
    state.open_skill_import("work");
    assert!(state.skill_import("home").is_none(), "one space only");

    let token = state.begin_bundle_preview("work").unwrap();
    assert_eq!(state.begin_bundle_preview("work"), None, "already reading");
    let preview = core
        .preview_skill_bundle(Some("work"), "acme/plugins")
        .await
        .map_err(|error| describe(&error));
    state.apply_bundle_preview("work", token, preview);
    let view = state.skill_import("work").unwrap();
    assert_eq!(view.preview, Some(bundle_preview()));
    assert_eq!(view.worker, None, "no worker is picked for the owner");
    assert_eq!(
        license_line(&bundle_preview()),
        "MIT in its manifest; the repository is Apache-2.0"
    );
    let labels: Vec<String> = bundle_preview()
        .workers
        .iter()
        .map(import_worker_label)
        .collect();
    assert_eq!(
        labels,
        [
            "hub (this hub)",
            "laptop · offline",
            "old · needs an update"
        ]
    );

    assert_eq!(state.begin_bundle_install("work"), None);
    state.pick_import_worker("work", MachineId::from(2));
    assert_eq!(state.begin_bundle_install("work"), None, "offline");
    state.pick_import_worker("work", MachineId::from(1));
    let request = state.begin_bundle_install("work").unwrap();
    assert_eq!(state.begin_bundle_install("work"), None, "already asked");
    let result = core
        .install_skill_bundle(Some("work"), &request.review, request.machine)
        .await
        .map_err(|error| describe(&error));
    let note = state.apply_bundle_install("work", &request, result);
    assert_eq!(
        note,
        Ok("1 skill of testing on hub; 1 not installed.".into())
    );
    let (worker, skills) = state.skill_import("work").unwrap().outcome.clone().unwrap();
    assert_eq!(worker, "hub");
    assert_eq!(
        skill_outcome_line(&skills[0]),
        ("junit: files installed; available to codex".into(), false)
    );
    assert_eq!(
        skill_outcome_line(&skills[1]),
        ("mine: not installed, it exists".into(), true)
    );
    assert!(
        skill_outcome_line(&SkillOutcome {
            name: "x".into(),
            result: SkillResult::Unchanged,
            found_by: Vec::new(),
            readiness: Vec::new(),
        })
        .1,
        "a skill no provider lists is flagged"
    );
}

#[test]
fn an_import_line_tells_the_files_apart_from_whether_a_provider_can_use_them() {
    use threadlane_core::model::BackendKind;
    use threadlane_core::skill_import::{
        ProviderReadiness, SkillOutcome, SkillReadiness, SkillResult,
    };
    let outcome = |result, readiness: Vec<(BackendKind, SkillReadiness)>| SkillOutcome {
        name: "junit".into(),
        result,
        found_by: Vec::new(),
        readiness: readiness
            .into_iter()
            .map(|(backend, state)| ProviderReadiness { backend, state })
            .collect(),
    };
    // Ready on a supported worker, even beside a provider that can't.
    assert_eq!(
        skill_outcome_line(&outcome(
            SkillResult::Installed,
            vec![
                (BackendKind::Codex, SkillReadiness::Ready),
                (
                    BackendKind::Antigravity,
                    SkillReadiness::Unsupported {
                        reason: "does not load skills that Threadlane imports".into()
                    }
                ),
            ]
        )),
        (
            "junit: files installed; ready for Codex; Antigravity can't use it: it does not \
             load skills that Threadlane imports"
                .into(),
            false
        )
    );
    // Copied, but the only provider can't load it: the step needs no re-import.
    let (line, problem) = skill_outcome_line(&outcome(
        SkillResult::Unchanged,
        vec![(
            BackendKind::Codex,
            SkillReadiness::Unsupported {
                reason: "did not take the folder of imported skills, so it cannot load them; \
                         update Codex on this worker"
                    .into(),
            },
        )],
    ));
    assert!(problem);
    assert!(
        line.starts_with("junit: files already installed; Codex can't use it: it did not take"),
        "{line}"
    );
    assert!(line.ends_with("without another import."), "{line}");
    // A failed listing is reported with its reason, not as unusable.
    let (line, problem) = skill_outcome_line(&outcome(
        SkillResult::Installed,
        vec![(
            BackendKind::Claude,
            SkillReadiness::DiscoveryFailed {
                reason: "cannot list personal skills: permission denied".into(),
            },
        )],
    ));
    assert!(problem);
    assert!(
        line.contains("Claude couldn't be checked: cannot list personal skills"),
        "{line}"
    );
    // Left out with no reason given, or no word from the worker: unknown.
    let (line, problem) = skill_outcome_line(&outcome(
        SkillResult::Installed,
        vec![(BackendKind::Claude, SkillReadiness::NotListed)],
    ));
    assert!(
        problem && line.contains("whether it can use it is unknown"),
        "{line}"
    );
    let (line, problem) = skill_outcome_line(&outcome(SkillResult::Installed, Vec::new()));
    assert!(problem && line.contains("unknown"), "{line}");
    // A confirmed name conflict installs nothing and says why.
    assert_eq!(
        skill_outcome_line(&outcome(
            SkillResult::Kept {
                reason: "this worker already has a claude skill of that name".into()
            },
            Vec::new()
        )),
        (
            "junit: not installed, this worker already has a claude skill of that name".into(),
            true
        )
    );
}

#[test]
fn a_late_answer_does_not_fill_a_reopened_import_pane() {
    let mut state = AppState::paired(["work"]);
    state.open_skill_import("work");
    let token = state.begin_bundle_preview("work").unwrap();
    state.close_skill_import("work");
    state.open_skill_import("work");
    state.apply_bundle_preview("work", token, Ok(bundle_preview()));
    assert_eq!(state.skill_import("work").unwrap().preview, None);

    let token = state.begin_bundle_preview("work").unwrap();
    state.apply_bundle_preview("work", token, Ok(bundle_preview()));
    state.pick_import_worker("work", MachineId::from(1));
    let request = state.begin_bundle_install("work").unwrap();
    // Opening a playbook closes the pane; the result still has a status line.
    state.start_new_skill("work");
    assert!(state.skill_import("work").is_none());
    let failed = state.apply_bundle_install("work", &request, Err("offline".into()));
    assert_eq!(
        failed,
        Err("Could not import testing on hub: offline".into())
    );
}

fn output(
    source: threadlane_core::work::OutputSource,
    at: i64,
) -> threadlane_core::work::ProjectOutput {
    threadlane_core::work::ProjectOutput {
        name: format!("{source:?}"),
        at: Timestamp::from_millis(at),
        source,
        task: Some(TaskId(1)),
        run: None,
    }
}

#[tokio::test]
async fn a_task_from_an_older_hub_opens_without_outputs() {
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().expect("lock") = vec![task(1, TaskStatus::Done, None)];
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);
    for load in [
        load_task(&core, "work", TaskId(1)).await,
        load_task_overview(&core, "work", TaskId(1)).await,
    ] {
        state.apply_task(load);
        assert!(state.task("work", TaskId(1)).is_some());
        assert!(state.task_gap("work", TaskId(1)).is_none());
        assert!(state.task_outputs("work", TaskId(1)).is_empty());
    }
}

#[tokio::test]
async fn a_task_lists_its_own_outputs_newest_three_first_and_each_once() {
    use threadlane_core::work::OutputSource;
    let work = FakeHub::new("Work", Vec::new());
    *work.tasks.lock().expect("lock") = vec![
        task(1, TaskStatus::Done, None),
        task(2, TaskStatus::Done, None),
    ];
    let pr = |n: u32| OutputSource::PullRequest(format!("https://github.com/acme/app/pull/{n}"));
    let report = |name: &str| OutputSource::Report(format!("project/notes/reports/{name}.md"));
    *work.task_outputs.lock().unwrap() = Some(BTreeMap::from([(
        TaskId(1),
        vec![
            output(pr(1), 50),
            output(report("weekly"), 40),
            // A repeat from the hub does not take a place of its own.
            output(pr(1), 35),
            output(pr(2), 30),
            output(report("audit"), 20),
        ],
    )]));
    let (_dir, core) = core(&[("work", &work)]);
    let mut state = AppState::default();
    state.apply_project(load_project(&core, "work", "api").await);
    state.apply_task(load_task_overview(&core, "work", TaskId(1)).await);
    let outputs = state.task_outputs("work", TaskId(1));
    let sources: Vec<_> = outputs.iter().map(|o| o.source.clone()).collect();
    assert_eq!(sources, [pr(1), report("weekly"), pr(2), report("audit")]);
    let (shown, more) = shown_task_outputs(outputs, false);
    assert_eq!(shown.len(), TASK_OUTPUTS_SHOWN);
    assert_eq!(more, 1);
    assert_eq!(shown_task_outputs(outputs, true), (outputs, 0));

    // A task without outputs has none to show.
    state.apply_task(load_task_overview(&core, "work", TaskId(2)).await);
    assert!(state.task("work", TaskId(2)).is_some());
    assert!(state.task_outputs("work", TaskId(2)).is_empty());
}

#[test]
fn project_header_counts_only_tasks_that_wait_on_you_as_needing_you() {
    // A task in review is an agent running checks; it must not read as
    // needing you while the board's Waiting on you column is empty.
    let tasks = [
        task(1, TaskStatus::InReview, None),
        task(2, TaskStatus::Running, None),
        task(3, TaskStatus::WaitingOnYou, None),
        task(4, TaskStatus::Proposed, None),
        task(
            5,
            TaskStatus::Queued,
            Some("blocked: every model account it can use is at its usage limit"),
        ),
        task(6, TaskStatus::Sleeping, None),
        task(7, TaskStatus::Done, None),
        task(8, TaskStatus::Failed, None),
    ];
    assert_eq!(
        work_counts(&tasks),
        WorkCounts {
            running: 1,
            in_review: 1,
            needs_you: 2,
            failed: 1,
            done: 1,
        }
    );
    assert_eq!(work_counts(&tasks[..1]).needs_you, 0);
}

#[test]
fn rollout_completion_does_not_mutate_a_reopened_or_other_space_pane() {
    use crate::ImportBusy;

    let mut state = AppState::paired(["work", "home"]);
    state.open_skill_import("work");
    state.open_skill_import("home");
    let old = state.begin_skill_rollout("work").unwrap();
    assert_eq!(
        state.skill_import("work").unwrap().busy,
        Some(ImportBusy::RollingOut)
    );
    assert!(state.begin_skill_rollout("work").is_none());
    let home = state.begin_skill_rollout("home").unwrap();

    state.close_skill_import("work");
    state.open_skill_import("work");
    let current = state.begin_skill_rollout("work").unwrap();
    assert!(!state.finish_skill_rollout("work", old, None, Some("stale error".into())));
    assert_eq!(
        state.skill_import("work").unwrap().busy,
        Some(ImportBusy::RollingOut)
    );
    assert!(state.skill_import("work").unwrap().error.is_none());

    assert!(state.finish_skill_rollout("work", current, None, Some("pin changed".into())));
    assert!(!state.finish_skill_rollout("work", old, None, Some("stale error".into())));
    assert!(!state.finish_skill_rollout("work", current, None, None));
    let work = state.skill_import("work").unwrap();
    assert!(work.busy.is_none());
    assert_eq!(work.error.as_deref(), Some("pin changed"));
    let next = state.begin_skill_rollout("work").unwrap();
    assert!(!state.finish_skill_rollout("work", current, None, Some("late duplicate".into())));
    assert!(state.finish_skill_rollout("work", next, None, None));
    assert_eq!(
        state.skill_import("home").unwrap().busy,
        Some(ImportBusy::RollingOut)
    );
    assert!(state.finish_skill_rollout("home", home, None, None));
    assert!(state.skill_import("home").unwrap().busy.is_none());
}
