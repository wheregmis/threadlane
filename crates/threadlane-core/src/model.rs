//! Records and enumerations that mirror the hub's tables (Plan.md §2.4, §5, §6.2,
//! §7.2, §8, §9.4, §10.1). No record has a space column: a hub serves one space.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::ids::{
    AccountId, AgentId, BindingId, CheckpointId, DecisionId, EventId, LaneId, MachineId,
    MemoryFileId, OutboxId, ProjectId, RepositoryId, RunId, SessionId, StandingRuleId, TaskId,
    TimerId,
};
use crate::time::Timestamp;
use crate::tools::Tier;

/// A stored string did not name any variant of the expected enumeration.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown {kind} value {value:?}")]
pub struct ParseEnumError {
    kind: &'static str,
    value: String,
}

macro_rules! str_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $($(#[$vmeta:meta])* $variant:ident => $text:literal),+ $(,)?
        }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum $name {
            $($(#[$vmeta])* $variant),+
        }

        impl $name {
            /// Every variant, in declaration order.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// The value stored in the database and used on the wire.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $text),+
                }
            }
        }

        impl FromStr for $name {
            type Err = ParseEnumError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                match value {
                    $($text => Ok(Self::$variant),)+
                    _ => Err(ParseEnumError {
                        kind: stringify!($name),
                        value: value.to_owned(),
                    }),
                }
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

str_enum! {
    /// How much an agent may start and do without asking (Plan.md §2.3).
    ///
    /// Ordered from least to most independent, so `min` gives the stricter mode.
    #[derive(PartialOrd, Ord)]
    pub enum Mode {
        Off => "off",
        OnRequest => "on_request",
        Assisted => "assisted",
        Autonomous => "autonomous",
    }
}

impl Mode {
    /// The stricter of two modes.
    #[must_use]
    pub fn stricter(self, other: Self) -> Self {
        self.min(other)
    }

    /// The mode an agent acts in under `ceiling`: its own, or with `None`
    /// the project's mode (the ceiling), and never above the ceiling.
    #[must_use]
    pub fn effective(own: Option<Self>, ceiling: Self) -> Self {
        own.unwrap_or(ceiling).stricter(ceiling)
    }

    /// One mode lower, to a minimum of On request (Plan.md §9.1, tainted runs).
    #[must_use]
    pub fn stepped_down(self) -> Self {
        match self {
            Self::Off => Self::Off,
            Self::OnRequest | Self::Assisted => Self::OnRequest,
            Self::Autonomous => Self::Assisted,
        }
    }
}

str_enum! {
    /// Which lane an event lands in (Plan.md §4.1).
    pub enum LaneKind {
        Lead => "lead",
        Task => "task",
    }
}

str_enum! {
    /// What kind of thing happened (Plan.md §6.2).
    pub enum EventKind {
        UserMessage => "user_message",
        OutsideEvent => "outside_event",
        TimerFired => "timer_fired",
        DecisionAnswer => "decision_answer",
        TaskStart => "task_start",
        TaskResult => "task_result",
        JobResult => "job_result",
        DeliveryFailure => "delivery_failure",
        /// A recorded user interruption, consumed by the hub.
        Stop => "stop",
        System => "system",
        /// A system schedule asking the lead to curate project memory.
        Dream => "dream",
    }
}

str_enum! {
    /// Where content came from, for screening and rendering (Plan.md §6.2, §8.5).
    pub enum Trust {
        User => "user",
        System => "system",
        External => "external",
    }
}

str_enum! {
    /// Event lifecycle (Plan.md §6.2).
    pub enum EventStatus {
        Pending => "pending",
        Claimed => "claimed",
        Done => "done",
        Skipped => "skipped",
        Dead => "dead",
    }
}

str_enum! {
    /// Whether a session can still be resumed.
    pub enum SessionStatus {
        Open => "open",
        Closed => "closed",
    }
}

str_enum! {
    /// Run lifecycle. A run that is not `Active` has ended.
    pub enum RunStatus {
        Active => "active",
        Committed => "committed",
        Failed => "failed",
        Abandoned => "abandoned",
        /// Interrupted by a user stop request.
        Stopped => "stopped",
    }
}

str_enum! {
    /// How a committed run ended (Plan.md §4.5).
    pub enum RunOutcome {
        Sent => "sent",
        Silent => "silent",
        Deferred => "deferred",
    }
}

str_enum! {
    /// Progress of one call to one of the system's tools (Plan.md §4.6).
    pub enum ToolCallStatus {
        Started => "started",
        Finished => "finished",
    }
}

str_enum! {
    /// Where a task came from; drives the initiative rule (Plan.md §5.2).
    pub enum TaskOrigin {
        User => "user",
        /// A user-assigned team coordinator task, never inherited by children.
        TeamRequest => "team_request",
        UserRoutine => "user_routine",
        Event => "event",
        Agent => "agent",
        /// Proposed by an agent and started by you, or descended from that work.
        Accepted => "accepted",
    }
}

impl TaskOrigin {
    /// Whether work of this origin counts as requested by you (initiative
    /// rule, docs/milestone-3.md §1 item 2).
    #[must_use]
    pub const fn is_requested(self) -> bool {
        matches!(
            self,
            Self::User | Self::TeamRequest | Self::UserRoutine | Self::Accepted
        )
    }
}

str_enum! {
    /// Task lifecycle (Plan.md §5.2).
    pub enum TaskStatus {
        Proposed => "proposed",
        Queued => "queued",
        Running => "running",
        InReview => "in_review",
        WaitingOnYou => "waiting_on_you",
        Sleeping => "sleeping",
        Done => "done",
        Failed => "failed",
        Cancelled => "cancelled",
    }
}

impl TaskStatus {
    /// Whether the task has ended for good.
    #[must_use]
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Done | Self::Failed | Self::Cancelled)
    }

    /// Whether the lifecycle of Plan.md §5.2 allows moving from `self` to
    /// `next`. Any task that has not ended can be cancelled.
    #[must_use]
    pub const fn can_become(self, next: Self) -> bool {
        use TaskStatus::{
            Cancelled, Done, Failed, InReview, Proposed, Queued, Running, Sleeping, WaitingOnYou,
        };
        match (self, next) {
            (from, Cancelled) => !from.is_terminal(),
            (Proposed, Queued)
            | (Queued, Running)
            | (Running, WaitingOnYou | Sleeping | Queued | InReview | Done | Failed)
            | (InReview, Queued | WaitingOnYou | Done)
            | (WaitingOnYou | Sleeping, Queued) => true,
            _ => false,
        }
    }
}

str_enum! {
    /// The independent reviewer's decision on one submitted revision.
    pub enum TaskReviewVerdict {
        Approved => "approved",
        ChangesRequested => "changes_requested",
    }
}

str_enum! {
    /// The command-line agent that executes runs (Plan.md §5.7).
    #[derive(PartialOrd, Ord)]
    pub enum BackendKind {
        Claude => "claude",
        Codex => "codex",
        Antigravity => "antigravity",
        Opencode => "opencode",
    }
}

str_enum! {
    /// Whether a machine receives memory and unassigned work (Plan.md §5.3).
    pub enum MachineTrust {
        Trusted => "trusted",
        Guest => "guest",
    }
}

str_enum! {
    /// Machine membership state (Plan.md §5.3).
    pub enum MachineStatus {
        Online => "online",
        Offline => "offline",
        Draining => "draining",
        Revoked => "revoked",
    }
}

str_enum! {
    /// How far a worker's pause has got (#885). Either way it gets no new
    /// lease until it is resumed.
    pub enum WorkerPause {
        /// It still holds a lease from before the pause.
        Draining => "draining",
        /// It holds none.
        Paused => "paused",
    }
}

str_enum! {
    /// Follow-up or routine (Plan.md §7.1).
    pub enum TimerCategory {
        FollowUp => "follow_up",
        Schedule => "schedule",
        /// The project’s system-owned dreaming cadence.
        Dreaming => "dreaming",
    }
}

str_enum! {
    /// Timer lifecycle (Plan.md §7.2).
    pub enum TimerStatus {
        Active => "active",
        Done => "done",
        Cancelled => "cancelled",
        Paused => "paused",
    }
}

str_enum! {
    /// Who created a timer; sets `requested` on the event it fires (Plan.md §7.2).
    pub enum TimerCreator {
        User => "user",
        Agent => "agent",
        System => "system",
    }
}

str_enum! {
    /// A day of the week, Monday first, for [`Rule::Weekdays`].
    pub enum Weekday {
        Mon => "mon",
        Tue => "tue",
        Wed => "wed",
        Thu => "thu",
        Fri => "fri",
        Sat => "sat",
        Sun => "sun",
    }
}

str_enum! {
    /// The three uses of one decision mechanism (Plan.md §9.4).
    pub enum DecisionKind {
        Approval => "approval",
        Input => "input",
        Proposal => "proposal",
    }
}

str_enum! {
    /// Decision lifecycle (Plan.md §9.4).
    pub enum DecisionStatus {
        Pending => "pending",
        Answered => "answered",
        Expired => "expired",
        Cancelled => "cancelled",
    }
}

str_enum! {
    /// An ordinary message or a decision card (Plan.md §10.1).
    pub enum OutboxKind {
        Message => "message",
        Decision => "decision",
        SystemNotice => "system_notice",
    }
}

str_enum! {
    /// Delivery state (Plan.md §10.1).
    pub enum OutboxStatus {
        Pending => "pending",
        Sent => "sent",
        Suppressed => "suppressed",
        Failed => "failed",
        Dead => "dead",
    }
}

str_enum! {
    /// How urgently a message should reach you (Plan.md §10.1).
    pub enum Urgency {
        Low => "low",
        Normal => "normal",
        High => "high",
    }
}

/// Quiet hours in the space's local time, as minutes after midnight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietHours {
    /// Start, in minutes after local midnight.
    pub start_minute: u16,
    /// End, in minutes after local midnight; may be before `start_minute`.
    pub end_minute: u16,
    /// IANA time zone name, for example `Europe/Berlin`.
    pub time_zone: String,
}

/// The single row of space settings (Plan.md §2.4 `space`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpaceSettings {
    /// Shown in the client, for example `Work`.
    pub name: String,
    /// Default ceiling for this space's projects.
    pub mode_ceiling: Mode,
    /// Notification quiet hours, if any.
    pub quiet_hours: Option<QuietHours>,
    /// Channel names messages are delivered on, in order of preference.
    pub channels: Vec<String>,
    /// A paused space starts no run; runs already going finish, and events
    /// queue until it is resumed.
    #[serde(default)]
    pub paused: bool,
}

impl Default for SpaceSettings {
    fn default() -> Self {
        Self {
            name: "Space".to_owned(),
            mode_ceiling: Mode::OnRequest,
            quiet_hours: None,
            channels: vec!["client".to_owned()],
            paused: false,
        }
    }
}

/// A project (Plan.md §2.4 `projects`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub description: String,
    /// The built-in project for requests not tied to a repository.
    pub is_general: bool,
    /// Stricter ceiling than the space's, if set.
    pub mode_ceiling: Option<Mode>,
    /// How many of the project's tasks may run at once; 0 means no limit.
    /// Projects created through the client carry 0 (`NewProject::default`),
    /// so 0 must not block them.
    pub max_parallel_tasks: u32,
    pub paused: bool,
    /// The project's lead lane, created with the project.
    pub lead_lane_id: LaneId,
    /// When the project was archived, if it is currently archived.
    #[serde(default)]
    pub archived_at: Option<Timestamp>,
    /// Named links its new task sessions are told of (#886).
    #[serde(default)]
    pub reference_links: Vec<crate::reference::ReferenceLink>,
}

/// Input for [`crate::store::OrgStore::create_project`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewProject {
    pub name: String,
    pub description: String,
    pub mode_ceiling: Option<Mode>,
    pub max_parallel_tasks: u32,
}

/// A repository registered to exactly one project (Plan.md §2.4 `repositories`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repository {
    pub id: RepositoryId,
    pub project_id: ProjectId,
    pub name: String,
    /// Unique within the space.
    pub remote_url: String,
    pub default_branch: String,
    /// Pushing to these is tier 3.
    pub protected_branches: Vec<String>,
}

/// Input for [`crate::store::OrgStore::create_repository`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewRepository {
    pub project_id: ProjectId,
    pub name: String,
    pub remote_url: String,
    pub default_branch: String,
    pub protected_branches: Vec<String>,
}

/// An installed skill identified by its provider and invocation name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SkillBinding {
    pub backend: BackendKind,
    pub name: String,
}

impl SkillBinding {
    #[must_use]
    pub fn valid_name(name: &str) -> bool {
        (1..=64).contains(&name.len())
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':'))
    }
}

/// A configured role (Plan.md §2.4 `agents`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub id: AgentId,
    pub name: String,
    pub role: String,
    pub instructions: String,
    /// Backends it may use, in order of preference. Empty means either.
    pub backends: Vec<BackendKind>,
    /// Model per backend; absent means the backend's default.
    pub models: Json,
    /// The system's tools it is given and the built-in tools removed.
    pub tools: Json,
    /// Capabilities a machine must have to run it.
    pub requirements: Json,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<SkillBinding>,
    /// Space-wide composable skill playbook slugs attached to this agent.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playbooks: Vec<String>,
}

/// Input for [`crate::store::OrgStore::create_agent`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewAgent {
    pub name: String,
    pub role: String,
    pub instructions: String,
    pub backends: Vec<BackendKind>,
    pub models: Json,
    pub tools: Json,
    pub requirements: Json,
    pub skills: Vec<SkillBinding>,
    pub playbooks: Vec<String>,
}

impl NewAgent {
    /// An agent with a name and role and every other field at its default.
    #[must_use]
    pub fn named(name: impl Into<String>, role: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            role: role.into(),
            instructions: String::new(),
            backends: Vec::new(),
            models: Json::Object(serde_json::Map::new()),
            tools: Json::Object(serde_json::Map::new()),
            skills: Vec::new(),
            playbooks: Vec::new(),
            requirements: Json::Object(serde_json::Map::new()),
        }
    }
}

/// An agent's settings in one project (Plan.md §2.4 `bindings`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Binding {
    pub id: BindingId,
    pub project_id: ProjectId,
    pub agent_id: AgentId,
    /// Its own mode; `None` follows the project. Read it through
    /// [`Binding::effective_mode`].
    pub mode: Option<Mode>,
    pub is_lead: bool,
    pub models: Json,
    /// How many of this agent's tasks in the project may run at once; 0
    /// means no limit, as for [`Project::max_parallel_tasks`].
    pub max_parallel: u32,
    pub overrides: Json,
}

impl Binding {
    /// The mode it acts in under the project's effective `ceiling`.
    #[must_use]
    pub fn effective_mode(&self, ceiling: Mode) -> Mode {
        Mode::effective(self.mode, ceiling)
    }
}

/// Input for [`crate::store::OrgStore::bind`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewBinding {
    pub project_id: ProjectId,
    pub agent_id: AgentId,
    /// `None` follows the project.
    pub mode: Option<Mode>,
    pub is_lead: bool,
    pub max_parallel: u32,
}

/// One slice of the inbox (Plan.md §6.2 `lanes`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lane {
    pub id: LaneId,
    pub project_id: ProjectId,
    pub kind: LaneKind,
    pub task_id: Option<TaskId>,
    pub lease_owner: Option<MachineId>,
    pub lease_expires_at: Option<Timestamp>,
    /// Increments on every grant; the fencing token.
    pub lease_epoch: i64,
    pub backoff_until: Option<Timestamp>,
    pub last_machine_id: Option<MachineId>,
}

/// Proof of holding a lane. Every write a run makes carries it (Plan.md §6.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Lease {
    pub lane_id: LaneId,
    pub machine_id: MachineId,
    pub epoch: i64,
    pub expires_at: Timestamp,
}

/// Input for [`crate::store::InboxStore::insert_event`]: an already routed event.
#[derive(Debug, Clone, PartialEq)]
pub struct NewEvent {
    pub project_id: ProjectId,
    pub lane_id: LaneId,
    /// Which adapter produced it.
    pub source: String,
    /// Identifier from the source; unique with `source`.
    pub source_event_id: String,
    pub kind: EventKind,
    pub payload: Json,
    pub trust: Trust,
    /// Whether this counts as work you requested (Plan.md §2.3).
    pub requested: bool,
    pub session_ref: Option<SessionId>,
    pub decision_ref: Option<DecisionId>,
    pub reply_to_ref: Option<OutboxId>,
    pub received_at: Timestamp,
}

/// An inbox event (Plan.md §6.2 `events`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: EventId,
    pub project_id: ProjectId,
    pub lane_id: LaneId,
    pub source: String,
    pub source_event_id: String,
    pub kind: EventKind,
    pub payload: Json,
    pub trust: Trust,
    pub requested: bool,
    pub session_ref: Option<SessionId>,
    pub decision_ref: Option<DecisionId>,
    pub reply_to_ref: Option<OutboxId>,
    pub status: EventStatus,
    pub claimed_by_run: Option<RunId>,
    pub attempts: u32,
    pub received_at: Timestamp,
    /// Why it was skipped or died, if it was.
    pub status_reason: Option<String>,
    /// The trace assigned when this event was accepted.
    #[serde(default)]
    pub trace_id: String,
}

/// Result of inserting an event. A duplicate is a successful no-op (Plan.md §6.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inserted {
    /// A new event was written.
    New(EventId),
    /// An event with the same source and source id already existed.
    Duplicate(EventId),
}

impl Inserted {
    /// The event's id either way.
    #[must_use]
    pub fn id(self) -> EventId {
        match self {
            Self::New(id) | Self::Duplicate(id) => id,
        }
    }
}

/// A session: the transcript runs work inside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Session {
    pub id: SessionId,
    pub lane_id: LaneId,
    pub agent_id: Option<AgentId>,
    pub backend: Option<BackendKind>,
    /// The backend's own session id, for native resume.
    pub native_session_id: Option<String>,
    pub machine_id: Option<MachineId>,
    pub status: SessionStatus,
    pub created_at: Timestamp,
    pub last_active_at: Timestamp,
}

/// Which session a run should work in (Plan.md §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionChoice {
    /// Start a fresh session.
    New,
    /// Resume an existing open session in the same lane.
    Resume(SessionId),
}

/// Input for [`crate::store::SessionStore::start_run`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartRun {
    pub session: SessionChoice,
    pub agent_id: Option<AgentId>,
    pub backend: Option<BackendKind>,
    /// The model the run asks the backend for; `None` is the backend's own default.
    pub model: Option<String>,
    /// With [`SessionChoice::New`]: the backend session id chosen up front
    /// for the new session, recorded with it. Ignored when resuming.
    pub native_session_id: Option<String>,
    /// Events this run consumes; they must be pending in the lease's lane.
    pub events: Vec<EventId>,
    pub started_at: Timestamp,
}

/// One mirrored backend event (Plan.md §4.6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct JournalEntry {
    pub run_id: RunId,
    /// Sequence number within the run, starting at 1, without gaps.
    pub seq: i64,
    pub at: Timestamp,
    pub entry: Json,
}

/// What became of the uncommitted work of a run whose host was lost
/// (#953). Its host may have been unreachable when the run ended, so the
/// hub can save nothing then: the work stays in the task's worktree on that
/// host, and the next run there commits it on the task branch before its
/// backend starts. Only commit ids, repository names and counts, never file
/// names or contents, so it can be shown to any agent.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct KeptWork {
    /// One checkpoint commit per repository that had uncommitted changes to
    /// tracked files. Empty when the lost run left nothing to commit.
    #[serde(default)]
    pub commits: Vec<KeptCommit>,
    /// Untracked files left in the worktrees, uncommitted: they may be
    /// scratch, so they stay where they are for the task's next run.
    #[serde(default)]
    pub untracked: u32,
    /// The run that committed it; set by the hub.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by_run: Option<RunId>,
    /// When the hub was told.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reported_at: Option<Timestamp>,
}

/// One checkpoint commit of [`KeptWork`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptCommit {
    /// The repository's name.
    pub repository: String,
    /// The full commit id on the task branch.
    pub commit: String,
    /// How many files it changed.
    pub files: u32,
}

impl KeptWork {
    /// One line for people and agents, such as
    /// "kept 3 files in threadlane@1a2b3c4 on the task branch".
    #[must_use]
    pub fn describe(&self) -> String {
        let mut text = if self.commits.is_empty() {
            "no uncommitted changes to tracked files were left to keep".to_owned()
        } else {
            let commits: Vec<String> = self
                .commits
                .iter()
                .map(|commit| {
                    let short = commit.commit.get(..7).unwrap_or(&commit.commit);
                    let files = if commit.files == 1 { "file" } else { "files" };
                    format!("{} {files} in {}@{short}", commit.files, commit.repository)
                })
                .collect();
            format!("kept {} on the task branch", commits.join(", "))
        };
        if self.untracked > 0 {
            let files = if self.untracked == 1 { "file" } else { "files" };
            text.push_str(&format!(
                "; {} untracked {files} left uncommitted in the worktree",
                self.untracked
            ));
        }
        text
    }
}

/// One run record (Plan.md §14.1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub id: RunId,
    pub lane_id: LaneId,
    pub session_id: SessionId,
    pub machine_id: MachineId,
    pub lease_epoch: i64,
    pub agent_id: Option<AgentId>,
    pub backend: Option<BackendKind>,
    /// The model it asked for; `None` is the backend's own default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    pub status: RunStatus,
    pub outcome: Option<RunOutcome>,
    /// The final free text, never delivered (Plan.md §4.5).
    pub rationale: Option<String>,
    pub error: Option<String>,
    pub started_at: Timestamp,
    pub ended_at: Option<Timestamp>,
    /// The trace of the oldest event that triggered this run.
    #[serde(default)]
    pub trace_id: String,
    /// Why a run that ended without committing ended, as a fixed category
    /// and whether retrying it unchanged is expected to work (#934). `None`
    /// for an active or committed run, and from hubs before #934.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<RunFailureClass>,
}

/// The sanitized cause of a run that ended without committing (#934): one of
/// a fixed set of categories, never text copied from a backend, so it can be
/// shown to any agent without leaking credentials or private content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureCategory {
    /// The provider throttled requests (HTTP 429, "rate limit").
    RateLimit,
    /// The model account reached its usage limit; it waits for the reset.
    UsageLimit,
    /// The provider's service was down or overloaded (HTTP 5xx, 529).
    BackendOutage,
    /// A connection failed or timed out on the way to the provider or hub.
    Network,
    /// The backend was not logged in or its credentials were refused.
    Authentication,
    /// The agent process crashed or ended without a result.
    AgentCrash,
    /// The run hit its wall-time or turn limit.
    TurnOrTimeLimit,
    /// The agent's setup was refused or is missing, such as its model or
    /// backend executable.
    Configuration,
    /// The run's workspace could not be set up (#900).
    Setup,
    /// The backend no longer had the native session; retried in a new one.
    SessionMissing,
    /// The run's host went away or gave up its lease.
    HostLost,
    /// The user stopped the run.
    Stopped,
    /// None of the above could be recognised. Also any category a newer hub
    /// sends that this build does not know.
    #[serde(other)]
    Unknown,
}

impl FailureCategory {
    /// Every category, in declaration order.
    pub const ALL: &'static [Self] = &[
        Self::RateLimit,
        Self::UsageLimit,
        Self::BackendOutage,
        Self::Network,
        Self::Authentication,
        Self::AgentCrash,
        Self::TurnOrTimeLimit,
        Self::Configuration,
        Self::Setup,
        Self::SessionMissing,
        Self::HostLost,
        Self::Stopped,
        Self::Unknown,
    ];

    /// The value stored in the database and used on the wire.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RateLimit => "rate_limit",
            Self::UsageLimit => "usage_limit",
            Self::BackendOutage => "backend_outage",
            Self::Network => "network",
            Self::Authentication => "authentication",
            Self::AgentCrash => "agent_crash",
            Self::TurnOrTimeLimit => "turn_or_time_limit",
            Self::Configuration => "configuration",
            Self::Setup => "setup",
            Self::SessionMissing => "session_missing",
            Self::HostLost => "host_lost",
            Self::Stopped => "stopped",
            Self::Unknown => "unknown",
        }
    }

    /// A short phrase for people, such as "network error".
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::RateLimit => "rate limited by the provider",
            Self::UsageLimit => "account usage limit reached",
            Self::BackendOutage => "provider outage or overload",
            Self::Network => "network error",
            Self::Authentication => "authentication failed",
            Self::AgentCrash => "agent crashed or ended without a result",
            Self::TurnOrTimeLimit => "turn or time limit reached",
            Self::Configuration => "agent setup refused or missing",
            Self::Setup => "workspace setup failed",
            Self::SessionMissing => "backend session missing",
            Self::HostLost => "host lost or released the run",
            Self::Stopped => "stopped by the user",
            Self::Unknown => "unknown cause",
        }
    }
}

impl FromStr for FailureCategory {
    type Err = ParseEnumError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::ALL
            .iter()
            .copied()
            .find(|category| category.as_str() == value)
            .ok_or_else(|| ParseEnumError {
                kind: "FailureCategory",
                value: value.to_owned(),
            })
    }
}

impl fmt::Display for FailureCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A run's [`FailureCategory`] and whether the same run, retried unchanged,
/// is expected to work: the cause was transient, such as a rate limit, an
/// outage, a network error or a lost host (#934).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RunFailureClass {
    pub category: FailureCategory,
    pub retry_safe: bool,
}

/// How a failed run's events are retried (Plan.md §4.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetryPolicy {
    /// Whether this failure uses up one of the events' attempts. `false`
    /// for failures that are nobody's fault, such as a usage limit (§5.3).
    pub count_attempt: bool,
    /// Events reaching this many failed attempts are marked dead.
    pub max_attempts: u32,
    /// No run starts on the lane before this time.
    pub backoff_until: Timestamp,
    /// The backend refused the agent's setup, such as its model: a task
    /// that dies of it records a configuration failure as its result, and
    /// the tasks waiting for it are blocked, not cancelled.
    pub configuration: bool,
}

/// What [`crate::store::SessionStore::fail_run`] did with the run's events.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FailedRun {
    /// Returned to pending for another attempt.
    pub retried: Vec<EventId>,
    /// Marked dead after exhausting their attempts.
    pub dead: Vec<EventId>,
}

/// Identifies one call to one of the system's tools within a run (Plan.md §4.6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolCallKey {
    pub run_id: RunId,
    /// The backend's call id, or the tool name and a hash of the arguments.
    pub key: String,
}

/// What happened when a tool call was recorded before being performed.
#[derive(Debug, Clone, PartialEq)]
pub enum ToolCallBegin {
    /// First time: perform it, then record the result.
    Perform,
    /// Already finished: return the recorded result.
    Finished(Json),
    /// Started before but never finished, and not safe to repeat.
    OutcomeUnknown,
}

/// A task (Plan.md §5.2 `tasks`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: TaskId,
    pub project_id: ProjectId,
    pub lane_id: LaneId,
    pub agent_id: AgentId,
    pub title: String,
    pub goal: String,
    pub repositories: Vec<RepositoryId>,
    pub parent_task_id: Option<TaskId>,
    pub depends_on: Vec<TaskId>,
    pub origin: TaskOrigin,
    pub status: TaskStatus,
    pub priority: i64,
    pub created_by_call: Option<String>,
    pub last_machine_id: Option<MachineId>,
    pub waiting_reason: Option<String>,
    pub result: Option<Json>,
    pub created_at: Timestamp,
    /// Why its work cannot be published, kept across runs until a
    /// repository is attached: set when a publish call finds none.
    #[serde(default)]
    pub publication_blocker: Option<String>,
    /// Space-wide composable skill playbook slugs active on this task.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playbooks: Vec<String>,
    /// When the finished task was archived: it leaves the board and task
    /// lists but stays searchable and viewable, and nothing is deleted.
    /// Cleared when it is unarchived or reopened.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<Timestamp>,
}

impl Task {
    /// Whether the task is archived: finished, and archived since.
    #[must_use]
    pub fn is_archived(&self) -> bool {
        self.archived_at.is_some() && self.status.is_terminal()
    }
}

/// Input for [`crate::store::TaskStore::create_task`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewTask {
    pub project_id: ProjectId,
    pub agent_id: AgentId,
    pub title: String,
    pub goal: String,
    pub repositories: Vec<RepositoryId>,
    pub parent_task_id: Option<TaskId>,
    pub depends_on: Vec<TaskId>,
    pub origin: TaskOrigin,
    /// `Proposed` or `Queued`. A queued task gets a start event.
    pub status: TaskStatus,
    pub priority: i64,
    /// Tool call id; makes creation idempotent.
    pub created_by_call: Option<String>,
    pub created_at: Timestamp,
    pub playbooks: Vec<String>,
}

/// A checkpoint record; the bundle lives beside the database (Plan.md §5.5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkpoint {
    pub id: CheckpointId,
    pub task_id: TaskId,
    pub run_id: RunId,
    pub repository_id: RepositoryId,
    pub base_commit: String,
    pub branch: String,
    pub bundle_ref: String,
    pub bundle_sha256: String,
    pub created_at: Timestamp,
}

/// A machine membership (Plan.md §5.3 `machines`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Machine {
    pub id: MachineId,
    pub name: String,
    /// The membership's public key; its identity on the transport.
    pub endpoint_id: String,
    pub is_hub: bool,
    /// Whether the hub recorded this worker through Add Machine.
    #[serde(default)]
    pub app_paired: bool,
    pub trust: MachineTrust,
    pub status: MachineStatus,
    pub last_seen: Option<Timestamp>,
    pub capabilities: Json,
    pub backends: Json,
    pub gh_login: bool,
    pub max_parallel: u32,
    /// Lanes the runner reports running, lead runs included.
    pub load: u32,
    /// The plan usage this machine last reported per backend, each with the
    /// time the hub received it. Kept when a later report cannot read it,
    /// so its age shows how stale it is. Older hubs send none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usage: Vec<ReportedUsage>,
    /// Lead runs leased to it now. They use the slots kept for leads
    /// ([`LEAD_SLOTS`]), not its task limit. 0 from hubs that do not say.
    #[serde(default)]
    pub leads: u32,
    /// Whether it is a worker enrolled now, from Add Machine or the hub's
    /// config, so new tasks can be paused for it. `false` from hubs that
    /// cannot pause one.
    #[serde(default)]
    pub enrolled: bool,
    /// Set while the owner has paused new tasks for this worker in this
    /// space. `None` from hubs that cannot pause one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pause: Option<WorkerPause>,
}

/// One backend's plan usage as a machine last reported it (Plan.md §5.3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReportedUsage {
    pub backend: BackendKind,
    /// The account the machine's login uses, when the backend reported one.
    #[serde(default)]
    pub account_label: Option<String>,
    pub windows: Vec<crate::backend::UsageWindow>,
    /// When the hub received this reading.
    pub reported_at: Timestamp,
}

impl Machine {
    /// Tasks it runs now: its load without its lead runs.
    #[must_use]
    pub const fn running_tasks(&self) -> u32 {
        self.load.saturating_sub(self.leads)
    }
}

/// Lanes a machine keeps for leads on top of its task limit, so a message to
/// a lead is answered while every task slot is busy. A machine whose limit is
/// 0 runs nothing and keeps none.
pub const LEAD_SLOTS: u32 = 1;

/// How many lanes a runner may hold at once for a task limit: the limit plus
/// [`LEAD_SLOTS`], or 0 when the limit is 0.
#[must_use]
pub const fn lane_capacity(task_limit: u32) -> u32 {
    if task_limit == 0 {
        0
    } else {
        task_limit.saturating_add(LEAD_SLOTS)
    }
}

/// Input for [`crate::store::MachineStore::register_machine`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewMachine {
    pub name: String,
    pub endpoint_id: String,
    pub is_hub: bool,
    pub trust: MachineTrust,
    pub max_parallel: u32,
}

/// What a runner reports about its machine in `hello` and `heartbeat`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MachineReport {
    pub capabilities: Json,
    pub backends: Json,
    pub gh_login: bool,
    pub load: u32,
}

/// A backend account the space uses (Plan.md §5.3 `accounts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: AccountId,
    pub label: String,
    pub backend: BackendKind,
    pub max_parallel: Option<u32>,
    pub cooldown_until: Option<Timestamp>,
}

/// A future wake-up (Plan.md §7.2 `timers`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    pub id: TimerId,
    pub project_id: ProjectId,
    pub lane_id: LaneId,
    pub agent_id: Option<AgentId>,
    pub task_ref: Option<TaskId>,
    pub category: TimerCategory,
    pub due_at: Timestamp,
    /// Schedules only: a recurrence rule plus a named time zone.
    pub recurrence: Option<Recurrence>,
    /// Owner-created schedules can skip when lateness exceeds this grace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missed_grace_minutes: Option<u16>,
    /// An owner routine that only reads this pull request: an occurrence
    /// whose head, checks and reviews match the last one a run handled is
    /// logged as checked with no change, without a model run (#910).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watch_pr: Option<Box<PrWatch>>,
    /// An owner routine's own triage model: its occurrences are triaged by
    /// it before the lead wakes (see [`crate::triage`]). `None` follows the
    /// project's setting for routines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triage_model: Option<String>,
    /// The backend that runs [`Self::triage_model`]; `None` runs it on the
    /// hub machine's first free backend.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triage_backend: Option<BackendKind>,
    pub instruction: String,
    pub status: TimerStatus,
    pub created_by: TimerCreator,
    pub created_by_call: Option<String>,
    pub last_fired_at: Option<Timestamp>,
    pub fire_count: u32,
    /// Whether the events it fires count as work you requested, taken from
    /// its creator (docs/milestone-8.md §1 decision 3).
    pub requested: bool,
}

impl Timer {
    /// Whether to skip an overdue automatically scheduled occurrence.
    #[must_use]
    pub fn skips_late_at(&self, now: Timestamp) -> bool {
        self.category == TimerCategory::Schedule
            && self.created_by == TimerCreator::User
            && self.recurrence.is_some()
            && self.missed_grace_minutes.is_some_and(|minutes| {
                now.saturating_since(self.due_at) > Duration::from_secs(u64::from(minutes) * 60)
            })
    }
}

/// The pull request a routine watches (#910): `owner/name#number`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrWatch {
    /// `owner/name`.
    pub repository: String,
    pub number: u64,
}

impl PrWatch {
    /// Whether `name` is a plausible `owner/name`: two non-empty parts of
    /// letters, digits, `-`, `_` and `.`, neither starting with a dot.
    #[must_use]
    pub fn valid_repository(name: &str) -> bool {
        let mut parts = name.split('/');
        let part = |part: Option<&str>| {
            part.is_some_and(|part| {
                !part.is_empty()
                    && !part.starts_with('.')
                    && part
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
            })
        };
        part(parts.next()) && part(parts.next()) && parts.next().is_none()
    }
}

impl fmt::Display for PrWatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.repository, self.number)
    }
}

impl FromStr for PrWatch {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let wrong = || format!("expected owner/name#number, not {text:?}");
        let (repository, number) = text.trim().rsplit_once('#').ok_or_else(wrong)?;
        let number: u64 = number.parse().map_err(|_| wrong())?;
        if number == 0 || !Self::valid_repository(repository) {
            return Err(wrong());
        }
        Ok(Self {
            repository: repository.to_owned(),
            number,
        })
    }
}

/// Longest configurable grace before skipping a missed owner routine, in minutes.
pub const MAX_MISSED_GRACE_MINUTES: u16 = 24 * 60;

/// The most timers a project may have that have not ended, active or paused
/// (docs/milestone-8.md §1 decision 5).
pub const MAX_LIVE_TIMERS: usize = 20;
/// The shortest interval an agent's routine may repeat at.
pub const MIN_SCHEDULE_INTERVAL: Duration = Duration::from_secs(15 * 60);
/// The soonest an agent's follow-up may be due.
pub const MIN_FOLLOW_UP_DELAY: Duration = Duration::from_secs(60);

/// When a routine fires: a rule of our own, not RRULE, evaluated in a named
/// time zone so "9am daily" stays 9am across daylight-saving changes
/// (docs/milestone-8.md §1 decision 1). Stored as JSON in
/// `timers.recurrence`, for example
/// `{"rule": "weekdays", "days": ["mon", "fri"], "hour": 8, "minute": 30,
/// "zone": "Europe/Berlin"}`. The hub computes the occurrences.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recurrence {
    #[serde(flatten)]
    pub rule: Rule,
    /// IANA time zone name, for example `Europe/Berlin`.
    pub zone: String,
}

/// The cadence of a [`Recurrence`]. Times are local to its zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "rule", rename_all = "snake_case")]
pub enum Rule {
    /// Every `minutes` minutes of elapsed time.
    Interval { minutes: u32 },
    /// Every day at a local time.
    Daily { hour: u8, minute: u8 },
    /// On the named days of the week at a local time.
    Weekdays {
        days: Vec<Weekday>,
        hour: u8,
        minute: u8,
    },
    /// Every month on `day` at a local time; in a shorter month, on its
    /// last day.
    Monthly { day: u8, hour: u8, minute: u8 },
}

impl Recurrence {
    /// The dreaming cadence a project has until someone changes it: daily at
    /// 02:00 in `zone`. A project dreams unless dreaming was turned off.
    #[must_use]
    pub fn default_dreaming(zone: &str) -> Self {
        Self {
            rule: Rule::Daily { hour: 2, minute: 0 },
            zone: zone.to_owned(),
        }
    }

    /// Checks the rule's fields; [`crate::recurrence::check`] also checks
    /// the zone.
    ///
    /// # Errors
    ///
    /// What is wrong, in a sentence.
    pub fn check(&self) -> Result<(), String> {
        if self.zone.trim().is_empty() {
            return Err("a recurrence needs a time zone, for example Europe/Berlin".into());
        }
        let time = |hour: u8, minute: u8| {
            if hour < 24 && minute < 60 {
                Ok(())
            } else {
                Err(format!("{hour:02}:{minute:02} is not a time of day"))
            }
        };
        match &self.rule {
            Rule::Interval { minutes } if *minutes == 0 => {
                Err("an interval must be at least one minute".into())
            }
            Rule::Interval { .. } => Ok(()),
            Rule::Daily { hour, minute } => time(*hour, *minute),
            Rule::Weekdays { days, .. } if days.is_empty() => {
                Err("name at least one day of the week".into())
            }
            Rule::Weekdays { hour, minute, .. } => time(*hour, *minute),
            Rule::Monthly { day, .. } if !(1..=31).contains(day) => {
                Err(format!("{day} is not a day of the month"))
            }
            Rule::Monthly { hour, minute, .. } => time(*hour, *minute),
        }
    }

    /// The shortest time between two occurrences, near enough to compare
    /// with [`MIN_SCHEDULE_INTERVAL`]: a calendar rule repeats at most daily.
    #[must_use]
    pub fn min_interval(&self) -> Duration {
        match self.rule {
            Rule::Interval { minutes } => Duration::from_secs(u64::from(minutes) * 60),
            _ => Duration::from_secs(23 * 60 * 60),
        }
    }
}

impl fmt::Display for Recurrence {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.rule {
            Rule::Interval { minutes } => return write!(f, "every {minutes} minutes"),
            Rule::Daily { hour, minute } => write!(f, "daily at {hour:02}:{minute:02}")?,
            Rule::Weekdays { days, hour, minute } => {
                let days: Vec<&str> = days.iter().map(|day| day.as_str()).collect();
                write!(f, "on {} at {hour:02}:{minute:02}", days.join(","))?;
            }
            Rule::Monthly { day, hour, minute } => {
                write!(f, "monthly on day {day} at {hour:02}:{minute:02}")?;
            }
        }
        write!(f, " {}", self.zone)
    }
}

/// Input for [`crate::store::TimerStore::create_timer`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewTimer {
    pub project_id: ProjectId,
    pub lane_id: LaneId,
    pub agent_id: Option<AgentId>,
    pub task_ref: Option<TaskId>,
    pub category: TimerCategory,
    pub due_at: Timestamp,
    pub recurrence: Option<Recurrence>,
    pub instruction: String,
    pub created_by: TimerCreator,
    pub created_by_call: Option<String>,
    /// See [`Timer::requested`].
    pub requested: bool,
}

/// One option on a decision; each carries one complete call (Plan.md §9.4).
/// An approval's options say in `effect` whether choosing them performs the
/// stored call: `{"approve": true}` or `{"approve": false}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionOption {
    pub label: String,
    pub effect: Json,
}

impl DecisionOption {
    /// Whether choosing this option performs the stored call.
    #[must_use]
    pub fn approves(&self) -> bool {
        self.effect.get("approve") == Some(&Json::Bool(true))
    }
}

/// A paused tool call shown to you (Plan.md §9.4 `decisions`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Decision {
    pub id: DecisionId,
    pub project_id: ProjectId,
    pub lane_id: LaneId,
    pub task_id: Option<TaskId>,
    pub session_id: Option<SessionId>,
    pub run_id: Option<RunId>,
    pub tool_call_id: Option<String>,
    pub tool: String,
    pub arguments: Json,
    pub arguments_hash: String,
    pub kind: DecisionKind,
    pub question: String,
    pub context: String,
    pub options: Vec<DecisionOption>,
    pub recommended: Option<u32>,
    pub offers_standing_rule: bool,
    pub status: DecisionStatus,
    /// A [`DecisionAnswer`], once answered.
    pub answer: Option<Json>,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    /// What performing the approved call did, once it was performed or
    /// refused: `{"performed": true, ...}` or `{"performed": false, "error": ...}`.
    pub outcome: Option<Json>,
    /// The asking run's agent, when an open proposal is listed for the client.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposed_by: Option<String>,
    /// The asking run’s trace, when a run opened this decision.
    #[serde(default)]
    pub trace_id: Option<String>,
    /// Whether it notifies you; a proposal or a limitation report waits in
    /// the Inbox's Later group instead. True from hubs that do not say.
    #[serde(default = "urgent_by_default")]
    pub urgent: bool,
}

fn urgent_by_default() -> bool {
    true
}

impl Decision {
    /// Whether this is a dream's advisory change to the project instructions.
    #[must_use]
    pub fn is_instruction_proposal(&self) -> bool {
        self.kind == DecisionKind::Proposal
            && self
                .options
                .iter()
                .any(|option| option.effect["dream_proposal"] == true)
    }

    /// The option the answer chose, if answered.
    #[must_use]
    pub fn chosen(&self) -> Option<&DecisionOption> {
        let option = self.answer.as_ref()?.get("option")?.as_u64()?;
        self.options.get(usize::try_from(option).ok()?)
    }

    /// Whether the decision was answered with an option that performs the
    /// stored call.
    #[must_use]
    pub fn approved(&self) -> bool {
        self.status == DecisionStatus::Answered
            && self.chosen().is_some_and(DecisionOption::approves)
    }
}

/// Input for [`crate::store::DecisionStore::open_decision`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewDecision {
    pub project_id: ProjectId,
    pub lane_id: LaneId,
    pub task_id: Option<TaskId>,
    pub session_id: Option<SessionId>,
    pub run_id: Option<RunId>,
    pub tool_call_id: Option<String>,
    pub tool: String,
    pub arguments: Json,
    pub arguments_hash: String,
    pub kind: DecisionKind,
    pub question: String,
    pub context: String,
    pub options: Vec<DecisionOption>,
    pub recommended: Option<u32>,
    pub offers_standing_rule: bool,
    pub expires_at: Option<Timestamp>,
    pub created_at: Timestamp,
    /// See [`Decision::urgent`].
    pub urgent: bool,
}

/// Your answer to a decision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DecisionAnswer {
    /// Index into the decision's options.
    pub option: u32,
    pub note: Option<String>,
    /// "Always allow this here".
    pub standing_rule: bool,
    pub answered_at: Timestamp,
}

str_enum! {
    /// Who answered a decision, as `threadlane decisions stats` groups them.
    /// Ordered so you come first.
    #[derive(PartialOrd, Ord)]
    pub enum AnsweredBy {
        You => "you",
        Rule => "rule",
        Classifier => "classifier",
        Default => "default",
    }
}

/// One row of decision stats: the closed decisions of one project and tool
/// that one kind of answerer settled.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionStat {
    pub project: String,
    pub tool: String,
    pub answered_by: AnsweredBy,
    pub count: u32,
    /// Answered with an option that does not approve, or expired.
    pub declined: u32,
    /// Input-kind questions among `count`: an answer to one approves nothing.
    #[serde(default)]
    pub questions: u32,
    /// Median seconds from asking to your answer; `None` unless you answered.
    pub median_wait_secs: Option<u64>,
}

str_enum! {
    /// One cell of the mode matrix (Plan.md §2.3), and what a binding's
    /// override sets a tier's cell to.
    ///
    /// Ordered from least to most strict, so `max` gives the stricter cell.
    #[derive(PartialOrd, Ord)]
    pub enum Cell {
        Allow => "allow",
        Review => "review",
        Ask => "ask",
        Block => "block",
    }
}

/// "Always allow this here" (Plan.md §2.3 "Standing rules"): one agent, one
/// project, one tool, and the target fields of its arguments.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StandingRule {
    pub id: StandingRuleId,
    pub project_id: ProjectId,
    pub agent_id: AgentId,
    pub tool: String,
    /// The arguments' target fields, matched exactly; every other field,
    /// such as a title or a body, is ignored (docs/milestone-9.md decision 4).
    pub pattern: Json,
    /// The tool's tier when the rule was made.
    pub tier: Tier,
    pub created_from_decision: Option<DecisionId>,
    pub created_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
    /// How many calls it has allowed.
    pub uses: u32,
}

/// Input for [`crate::store::DecisionStore::answer_with_rule`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewStandingRule {
    pub project_id: ProjectId,
    pub agent_id: AgentId,
    pub tool: String,
    pub pattern: Json,
    pub tier: Tier,
    pub created_at: Timestamp,
    /// Other pending decisions the rule covers, answered by it in the same
    /// transaction so a card raised before you said "always" asks no more.
    pub answers: Vec<DecisionId>,
}

/// Result of answering a decision. Answering is idempotent (Plan.md §9.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answered {
    /// The answer was recorded and an answer event inserted.
    Recorded(EventId),
    /// The decision was no longer pending; nothing changed.
    Ignored,
}

/// Delivery pacing for one space. Missing settings disable their respective limits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pacing {
    /// Maximum non-urgent deliveries in a rolling hour.
    pub rate: Option<u32>,
    /// Local hours during which non-urgent deliveries wait.
    pub quiet: Option<QuietHours>,
    /// Minutes to collect low-urgency messages into a digest.
    pub digest_minutes: Option<u32>,
}

/// An outgoing message (Plan.md §10.1 `outbox`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutboxMessage {
    pub id: OutboxId,
    pub project_id: Option<ProjectId>,
    pub lane_id: Option<LaneId>,
    pub session_id: Option<SessionId>,
    pub run_id: Option<RunId>,
    pub tool_call_id: Option<String>,
    pub kind: OutboxKind,
    pub decision_id: Option<DecisionId>,
    pub channel: String,
    pub body: Json,
    pub urgency: Urgency,
    pub status: OutboxStatus,
    pub not_before: Option<Timestamp>,
    pub attempts: u32,
    pub channel_message_id: Option<String>,
    pub created_at: Timestamp,
    pub sent_at: Option<Timestamp>,
    /// Position in the order messages were delivered, set when sent. The
    /// client's feed cursor; ids are not used because pacing can deliver a
    /// later message first.
    pub delivery_seq: Option<i64>,
    /// The sending run’s trace, when this row belongs to a run.
    #[serde(default)]
    pub trace_id: Option<String>,
}

impl OutboxMessage {
    /// Whether this message is subject to delivery pacing.
    #[must_use]
    pub fn is_paced(&self) -> bool {
        self.kind == OutboxKind::Message && self.urgency != Urgency::High
    }

    /// Stable key for adapters to use when a delivery is repeated.
    #[must_use]
    pub fn delivery_key(&self) -> String {
        self.tool_call_id
            .clone()
            .unwrap_or_else(|| format!("outbox:{}", self.id))
    }
}

/// Input for [`crate::store::OutboxStore::enqueue`].
#[derive(Debug, Clone, PartialEq)]
pub struct NewOutboxMessage {
    pub project_id: Option<ProjectId>,
    pub lane_id: Option<LaneId>,
    pub session_id: Option<SessionId>,
    pub run_id: Option<RunId>,
    /// Unique; makes sending idempotent (Plan.md invariant 6).
    pub tool_call_id: Option<String>,
    pub kind: OutboxKind,
    pub decision_id: Option<DecisionId>,
    pub channel: String,
    pub body: Json,
    pub urgency: Urgency,
    pub not_before: Option<Timestamp>,
    pub created_at: Timestamp,
}

/// One version of one memory file (Plan.md §8).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryFile {
    pub id: MemoryFileId,
    /// Path relative to the memory root, for example `projects/3/notes/build.md`.
    pub path: String,
    pub content: String,
    /// Increments on every write, starting at 1.
    pub version: i64,
    /// The run that wrote this version; `None` when you wrote it yourself
    /// ([`crate::store::MemoryStore::write_by_owner`]), or for a row from
    /// before milestone 5.
    pub written_by_run: Option<RunId>,
    pub deleted: bool,
    pub written_at: Timestamp,
}

/// Who changes memory, for every write of [`crate::store::MemoryStore`]
/// (Plan.md §8.3 "every write is versioned with the run that made it").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryAuthor {
    /// Observed source version for a conditional write. Zero means absent.
    pub expected_version: Option<i64>,
    /// The writing run's lease; a stale one writes nothing (invariant 10).
    pub lease: Lease,
    pub run_id: RunId,
    /// What the change is keyed on: a change repeated with the same key
    /// writes nothing more and returns what the first wrote (invariant 5).
    pub call_key: String,
    pub at: Timestamp,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enums_round_trip_through_their_stored_form() {
        for mode in Mode::ALL {
            assert_eq!(mode.as_str().parse::<Mode>(), Ok(*mode));
        }
        for kind in EventKind::ALL {
            assert_eq!(kind.as_str().parse::<EventKind>(), Ok(*kind));
            let json = serde_json::to_value(kind).expect("serializes");
            assert_eq!(json, Json::String(kind.as_str().to_owned()));
        }
        assert!("bogus".parse::<TaskStatus>().is_err());
    }

    #[test]
    fn tasks_move_only_along_the_lifecycle_of_plan_5_2() {
        use TaskStatus::*;
        let allowed = [
            (Proposed, Queued),
            (Proposed, Cancelled),
            (Queued, Running),
            (Queued, Cancelled),
            (Running, WaitingOnYou),
            (Running, Sleeping),
            (Running, Queued),
            (Running, InReview),
            (Running, Done),
            (Running, Failed),
            (Running, Cancelled),
            (InReview, Queued),
            (InReview, Done),
            (InReview, WaitingOnYou),
            (InReview, Cancelled),
            (WaitingOnYou, Queued),
            (WaitingOnYou, Cancelled),
            (Sleeping, Queued),
            (Sleeping, Cancelled),
        ];
        for &from in TaskStatus::ALL {
            for &to in TaskStatus::ALL {
                assert_eq!(
                    from.can_become(to),
                    allowed.contains(&(from, to)),
                    "{from} to {to}"
                );
            }
        }
        assert!(TaskOrigin::User.is_requested() && TaskOrigin::UserRoutine.is_requested());
        assert!(!TaskOrigin::Agent.is_requested() && !TaskOrigin::Event.is_requested());
    }

    #[test]
    fn a_recurrence_is_plain_json_with_its_zone() {
        let weekly = Recurrence {
            rule: Rule::Weekdays {
                days: vec![Weekday::Mon, Weekday::Fri],
                hour: 8,
                minute: 30,
            },
            zone: "Europe/Berlin".into(),
        };
        let json = serde_json::json!({
            "rule": "weekdays", "days": ["mon", "fri"], "hour": 8, "minute": 30,
            "zone": "Europe/Berlin",
        });
        assert_eq!(serde_json::to_value(&weekly).unwrap(), json);
        assert_eq!(serde_json::from_value::<Recurrence>(json).unwrap(), weekly);
        assert_eq!(weekly.to_string(), "on mon,fri at 08:30 Europe/Berlin");
        assert!(weekly.check().is_ok());
        let every = |minutes| Recurrence {
            rule: Rule::Interval { minutes },
            zone: "UTC".into(),
        };
        assert_eq!(every(20).min_interval(), Duration::from_secs(1200));
        assert!(every(0).check().is_err());
        for bad in [
            Rule::Daily {
                hour: 24,
                minute: 0,
            },
            Rule::Monthly {
                day: 0,
                hour: 9,
                minute: 0,
            },
            Rule::Weekdays {
                days: Vec::new(),
                hour: 9,
                minute: 0,
            },
        ] {
            let recurrence = Recurrence {
                rule: bad,
                zone: "UTC".into(),
            };
            assert!(recurrence.check().is_err(), "{recurrence:?}");
        }
    }

    #[test]
    fn modes_order_from_least_to_most_independent() {
        assert_eq!(Mode::Autonomous.stricter(Mode::Assisted), Mode::Assisted);
        assert_eq!(Mode::Autonomous.stepped_down(), Mode::Assisted);
        assert_eq!(Mode::Assisted.stepped_down(), Mode::OnRequest);
        assert_eq!(Mode::OnRequest.stepped_down(), Mode::OnRequest);
        assert_eq!(Mode::Off.stepped_down(), Mode::Off);
    }
}
