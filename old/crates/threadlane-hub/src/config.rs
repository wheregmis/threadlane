//! Hub configuration, read from `hub.toml` in the hub's data directory.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::Context;
use serde::Deserialize;
use threadlane_backend_claude::ClaudeConfig;
use threadlane_backend_codex::CodexConfig;
use threadlane_core::model::{BackendKind, Mode, SpaceSettings};
use threadlane_runner::RunnerConfig;
use threadlane_store::Bootstrap;
use threadlane_transport_local::SOCKET_FILE;

use crate::settings::HubSettings;

/// Name of the configuration file inside the data directory.
pub const CONFIG_FILE: &str = "hub.toml";
/// The machine configuration in the service's home: the machine-level tables
/// of `hub.toml`, shared by every space on this computer.
pub const MACHINE_CONFIG_FILE: &str = "threadlane.toml";
/// A space's own configuration in its directory: the space-level tables of
/// `hub.toml`, plus the overrides a space may keep for itself.
pub const SPACE_CONFIG_FILE: &str = "space.toml";
/// The tables `threadlane.toml` may hold.
const MACHINE_TABLES: &[&str] = &["runner", "backends", "iroh", "log", "power", "github"];
/// The tables `space.toml` may hold.
const SPACE_TABLES: &[&str] = &[
    "space",
    "timing",
    "runs",
    "remote_workers",
    "iroh",
    "backends",
    "triage",
];
/// The keys of `[iroh]` that belong to the machine.
const MACHINE_IROH_KEYS: &[&str] = &["enabled", "local_discovery"];
/// The keys of `[iroh]` a space keeps: each space has its own endpoint.
const SPACE_IROH_KEYS: &[&str] = &["bind"];
/// The keys of a `[backends.*]` table a space may override: its own login
/// and model. The program stays the machine's.
const SPACE_BACKEND_KEYS: &[&str] = &["config_dir", "home", "model"];
/// Name of the database file inside the data directory.
pub const DATABASE_FILE: &str = "hub.db";
/// Name of the lock file that keeps a second process off the database.
pub const LOCK_FILE: &str = "hub.lock";
/// Name of the directory holding the embedded runner's lane directories.
pub const LANES_DIR: &str = "lanes";
/// Name of the directory holding the embedded runner's clones and task
/// worktrees.
pub const WORKSPACES_DIR: &str = "workspaces";
/// The directory of skills imported into the space.
pub const IMPORTED_SKILLS_DIR: &str = "imported-skills";
/// Name of the file holding the hub's iroh secret key, readable only by its owner.
pub const KEY_FILE: &str = "hub.key";

/// How the hub writes its logs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogFormat {
    /// Human-readable lines.
    #[default]
    Pretty,
    /// One JSON object per line.
    Json,
}

/// The `[log]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogConfig {
    pub format: LogFormat,
    /// A `tracing` filter such as `info` or `threadlane_store=debug,info`.
    /// `RUST_LOG` overrides it.
    pub filter: String,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            format: LogFormat::Pretty,
            filter: "info,swarm_discovery=off".to_owned(),
        }
    }
}

/// The `[space]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SpaceConfig {
    pub name: String,
    pub mode_ceiling: Mode,
    /// Name of the independent Reviewer for task submissions in this space.
    pub reviewer: Option<String>,
}

impl Default for SpaceConfig {
    fn default() -> Self {
        let defaults = SpaceSettings::default();
        Self {
            name: defaults.name,
            mode_ceiling: defaults.mode_ceiling,
            reviewer: None,
        }
    }
}

/// The `[timing]` table. Defaults are the starting points in Plan.md.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TimingConfig {
    /// Lease length (Plan.md §6.4).
    pub lease_ttl_secs: u64,
    /// How often runners renew their leases (Plan.md §6.4).
    pub heartbeat_secs: u64,
    /// Slow poll that finds anything a lost wake hint missed (Plan.md §6.5).
    pub poll_secs: u64,
    /// Scheduler pass interval (Plan.md §7.3).
    pub scheduler_secs: u64,
    /// A lead lane resumes its latest session if it was active this recently
    /// (Plan.md §4.4 rule 5).
    pub idle_window_secs: u64,
    /// A session older than this is closed and a fresh one started
    /// (Plan.md §8.6).
    pub session_max_age_secs: u64,
    /// First retry backoff, doubled per attempt (Plan.md §4.9).
    pub retry_backoff_base_secs: u64,
    /// The longest retry backoff.
    pub retry_backoff_max_secs: u64,
    /// How long an account cools down after a usage limit that gave no
    /// reset time (Plan.md §5.3).
    pub usage_limit_fallback_secs: u64,
    /// How long a decision waits on you before it expires as declined with
    /// "no response" (docs/milestone-9.md decision 8).
    pub decision_expiry_secs: u64,
}

impl Default for TimingConfig {
    fn default() -> Self {
        Self {
            lease_ttl_secs: 60,
            heartbeat_secs: 20,
            poll_secs: 30,
            scheduler_secs: 10,
            idle_window_secs: 30 * 60,
            session_max_age_secs: 24 * 60 * 60,
            retry_backoff_base_secs: 10,
            retry_backoff_max_secs: 10 * 60,
            // shortcut: Codex's "try again at 3:45 PM" is not parsed, so this is
            // its whole cooldown; parse the reset time if 30 minutes wastes quota.
            usage_limit_fallback_secs: 30 * 60,
            decision_expiry_secs: 24 * 60 * 60,
        }
    }
}

impl TimingConfig {
    /// Lease length as a duration.
    #[must_use]
    pub fn lease_ttl(&self) -> Duration {
        Duration::from_secs(self.lease_ttl_secs)
    }

    /// Poll interval as a duration.
    #[must_use]
    pub fn poll(&self) -> Duration {
        Duration::from_secs(self.poll_secs)
    }
}

/// The `[runs]` table: limits and retries of runs (Plan.md §4.5, §4.9, §8.5).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RunsConfig {
    /// Events reaching this many failed attempts die.
    pub max_attempts: u32,
    /// From this many attempts on, events are retried one at a time.
    pub isolate_after_attempts: u32,
    /// Wall-time limit of one run.
    pub wall_time_limit_secs: u64,
    /// Turn limit of one run; `0` means none.
    pub max_turns: u32,
    /// How many recent messages a new lead session is shown.
    pub recent_messages: u32,
    /// An ended task's worktrees are removed once nothing in them would be
    /// lost; ones kept for uncommitted or unpushed work are checked again
    /// after this many days. The task branch stays. `0` keeps them all.
    pub worktree_cleanup_days: u32,
    /// An ended task's worktrees are kept at least this many days after its
    /// last run before they are removed, unless the disk is low on space.
    /// `0` removes them as soon as nothing in them would be lost.
    pub worktree_retention_days: u32,
    /// Below this many MB free on the disk holding the task worktrees, you
    /// are warned and ended tasks' worktrees are removed without waiting for
    /// their retention. `0` never checks.
    pub low_disk_space_mb: u64,
    /// Terminal tasks older than this many days have heavy artifacts compacted.
    /// `0` disables compaction.
    pub task_compaction_days: u32,
    /// Terminal tasks older than this many days are pruned. `0` disables
    /// age-based pruning.
    pub task_pruning_days: u32,
    /// Maximum terminal tasks retained per project. `0` disables the cap.
    pub max_terminal_tasks_per_project: u32,
}

impl Default for RunsConfig {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            isolate_after_attempts: 2,
            // Engineering tasks that build and test a workspace need this much;
            // at 10 minutes and 40 turns most of them timed out at least once.
            wall_time_limit_secs: 30 * 60,
            max_turns: 150,
            recent_messages: 5,
            worktree_cleanup_days: 3,
            worktree_retention_days: 0,
            low_disk_space_mb: crate::settings::DEFAULT_LOW_DISK_SPACE_MB,
            task_compaction_days: 14,
            task_pruning_days: 90,
            max_terminal_tasks_per_project: 500,
        }
    }
}

/// The `[runner]` table: the hub's embedded runner (docs/milestone-1.md §8).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RunnerTable {
    /// How many lanes the embedded runner works at once.
    pub max_parallel: u32,
    /// How long to wait after a message from you before starting a run, so
    /// several messages in a row get one reply (Plan.md §4.8).
    pub debounce_secs: u64,
}

impl Default for RunnerTable {
    fn default() -> Self {
        let defaults = RunnerConfig::default();
        Self {
            max_parallel: defaults.max_parallel,
            debounce_secs: defaults.debounce.as_secs(),
        }
    }
}

/// The `[backends.claude]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ClaudeTable {
    /// The `claude` executable: a path, or a name looked up on `PATH`.
    pub program: PathBuf,
    /// Sets `CLAUDE_CONFIG_DIR`, for a separate login (Plan.md §9.3).
    pub config_dir: Option<PathBuf>,
    /// The model runs use when neither the agent nor its binding names one.
    /// Unset means Claude's own default.
    pub model: Option<String>,
}

impl Default for ClaudeTable {
    fn default() -> Self {
        Self {
            program: ClaudeConfig::default().program,
            config_dir: None,
            model: None,
        }
    }
}

impl ClaudeTable {
    /// How the embedded runner starts Claude, with the space's imported
    /// skills ([`DataDir::imported_skills_root`]).
    #[must_use]
    pub fn claude_config(&self, imported_skills: Option<PathBuf>) -> ClaudeConfig {
        ClaudeConfig {
            imported_skills,
            program: self.program.clone(),
            config_dir: self.config_dir.clone(),
        }
    }
}

/// The `[backends.codex]` table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CodexTable {
    /// The `codex` executable: a path, or a name looked up on `PATH`.
    pub program: PathBuf,
    /// Sets `CODEX_HOME`, for a separate login (Plan.md §9.3).
    pub home: Option<PathBuf>,
    /// The model runs use when neither the agent nor its binding names one.
    /// Unset means Codex's own default.
    pub model: Option<String>,
}

impl Default for CodexTable {
    fn default() -> Self {
        Self {
            program: CodexConfig::default().program,
            home: None,
            model: None,
        }
    }
}

impl CodexTable {
    /// How the embedded runner starts Codex, with the space's imported
    /// skills ([`DataDir::imported_skills_root`]).
    #[must_use]
    pub fn codex_config(&self, imported_skills: Option<PathBuf>) -> CodexConfig {
        CodexConfig {
            imported_skills,
            program: self.program.clone(),
            home: self.home.clone(),
        }
    }
}

/// Settings for the Antigravity CLI.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AntigravityTable {
    pub program: PathBuf,
    pub model: Option<String>,
}

impl Default for AntigravityTable {
    fn default() -> Self {
        Self {
            program: "agy".into(),
            model: None,
        }
    }
}

/// Settings for the OpenCode 2 CLI.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OpencodeTable {
    /// The program to run. Unset means `opencode2`, or `opencode` when only
    /// that is installed; a set program is run as given.
    pub program: Option<PathBuf>,
    pub model: Option<String>,
}

impl OpencodeTable {
    /// The backend these settings describe.
    #[must_use]
    pub fn backend(&self) -> threadlane_backend_opencode::OpencodeBackend {
        self.program.clone().map_or_else(
            threadlane_backend_opencode::OpencodeBackend::with_default_program,
            threadlane_backend_opencode::OpencodeBackend::new,
        )
    }
}

/// The `[backends]` table: one sub-table per backend.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BackendsConfig {
    pub claude: ClaudeTable,
    pub codex: CodexTable,
    pub antigravity: AntigravityTable,
    pub opencode: OpencodeTable,
}

/// The `[iroh]` table: the client interface over iroh (Plan.md §3.5).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct IrohConfig {
    /// Serve clients over iroh, beside the Unix socket.
    pub enabled: bool,
    /// Announce the hub on the local network, so clients find it there even
    /// after its address changes.
    pub local_discovery: bool,
    /// The UDP address to listen on. Unset means every interface, IPv4 and
    /// IPv6, on a free port.
    pub bind: Option<SocketAddr>,
}

impl Default for IrohConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            local_discovery: true,
            bind: None,
        }
    }
}

/// The `[github]` table: how the hub reaches GitHub (Plan.md §6.6).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GithubConfig {
    /// The `gh` executable the GitHub poller and the embedded runner's
    /// forge run: a path, or a name looked up on `PATH`.
    pub gh: PathBuf,
}

impl Default for GithubConfig {
    fn default() -> Self {
        Self { gh: "gh".into() }
    }
}

/// The `[power]` table: how the hub keeps its machine working.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct PowerConfig {
    /// On macOS, keep the machine from idle sleep while the hub runs, so
    /// timers fire on time and leases do not lapse.
    pub keep_awake: bool,
}

impl Default for PowerConfig {
    fn default() -> Self {
        Self { keep_awake: true }
    }
}

/// A worker identity and its initial, explicit project binding.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteWorkerConfig {
    pub name: String,
    pub public_key: String,
    pub project: String,
}

/// Everything in `hub.toml`. Every table is optional.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HubConfig {
    pub space: SpaceConfig,
    pub log: LogConfig,
    pub timing: TimingConfig,
    pub runs: RunsConfig,
    pub runner: RunnerTable,
    pub remote_workers: Vec<RemoteWorkerConfig>,
    pub backends: BackendsConfig,
    pub iroh: IrohConfig,
    pub github: GithubConfig,
    pub power: PowerConfig,
    /// `[triage]`: the cheap model that triages each kind of lead wake
    /// (`routine`, `follow_up`, `github`, `outside_event`) before the lead
    /// wakes, for projects whose Setup does not set their own. Off when
    /// absent.
    pub triage: BTreeMap<String, TriageEntry>,
}

/// One kind of wake in `[triage]`: a model name, which runs on the hub
/// machine's first free backend, or `{ backend = "codex", model = "…" }`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum TriageEntry {
    Model(String),
    On { backend: BackendKind, model: String },
}

impl HubConfig {
    /// `[triage]` as a setting, unchecked.
    fn triage(&self) -> threadlane_core::triage::Triage {
        let mut triage = threadlane_core::triage::Triage::default();
        for (kind, entry) in &self.triage {
            let (backend, model) = match entry {
                TriageEntry::Model(model) => (None, model),
                TriageEntry::On { backend, model } => (Some(*backend), model),
            };
            // Keep blank models so checking sees every kind named.
            triage.models.insert(kind.clone(), model.clone());
            if let Some(backend) = backend {
                triage.backends.insert(kind.clone(), backend);
            }
        }
        triage
    }
}

impl HubConfig {
    /// Parses a configuration file's contents.
    ///
    /// # Errors
    ///
    /// Fails on invalid TOML, unknown keys, or inconsistent timing.
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let config: Self = toml::from_str(text).context("invalid hub configuration")?;
        config.validate()?;
        Ok(config)
    }

    /// Reads `hub.toml` from `data_dir`, or the defaults if there is none.
    ///
    /// # Errors
    ///
    /// Fails if the file exists but cannot be read or parsed.
    pub fn load(data_dir: &Path) -> anyhow::Result<Self> {
        let path = data_dir.join(CONFIG_FILE);
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text).with_context(|| format!("in {}", path.display())),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
        }
    }

    /// Reads a space's configuration inside a service: `hub.toml` in
    /// `space_dir` if it is still there, then `threadlane.toml` at
    /// `machine_file`, then `space.toml` in `space_dir`. A key set by a
    /// later file wins over the same key in an earlier one, so an old
    /// `hub.toml` keeps working and its machine-level keys apply only where
    /// `threadlane.toml` doesn't set them.
    ///
    /// # Errors
    ///
    /// Fails if a file cannot be read or parsed, `threadlane.toml` holds a
    /// space-level table, `space.toml` holds a machine-level one, or the
    /// result is invalid.
    pub fn load_layered(machine_file: &Path, space_dir: &Path) -> anyhow::Result<Self> {
        let mut merged = read_table(&space_dir.join(CONFIG_FILE))?.unwrap_or_default();
        if let Some(machine) = read_table(machine_file)? {
            check_machine_table(&machine)
                .with_context(|| format!("in {}", machine_file.display()))?;
            merge_tables(&mut merged, machine);
        }
        let space_file = space_dir.join(SPACE_CONFIG_FILE);
        if let Some(space) = read_table(&space_file)? {
            check_space_table(&space).with_context(|| format!("in {}", space_file.display()))?;
            merge_tables(&mut merged, space);
        }
        let config: Self = toml::Value::Table(merged)
            .try_into()
            .with_context(|| format!("invalid configuration for {}", space_dir.display()))?;
        config
            .validate()
            .with_context(|| format!("in the configuration for {}", space_dir.display()))?;
        Ok(config)
    }

    /// Reads the machine configuration alone, for what the service needs
    /// before any space opens: its log and power settings.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or parsed or holds a space-level table.
    pub fn load_machine(machine_file: &Path) -> anyhow::Result<Self> {
        let Some(machine) = read_table(machine_file)? else {
            return Ok(Self::default());
        };
        check_machine_table(&machine).with_context(|| format!("in {}", machine_file.display()))?;
        let config: Self = toml::Value::Table(machine)
            .try_into()
            .with_context(|| format!("invalid configuration in {}", machine_file.display()))?;
        config.validate()?;
        Ok(config)
    }

    fn validate(&self) -> anyhow::Result<()> {
        let timing = &self.timing;
        anyhow::ensure!(
            timing.lease_ttl_secs > 0,
            "timing.lease_ttl_secs must be positive"
        );
        anyhow::ensure!(
            timing.heartbeat_secs > 0 && timing.heartbeat_secs < timing.lease_ttl_secs,
            "timing.heartbeat_secs must be positive and shorter than the lease"
        );
        anyhow::ensure!(timing.poll_secs > 0, "timing.poll_secs must be positive");
        anyhow::ensure!(
            timing.scheduler_secs > 0,
            "timing.scheduler_secs must be positive"
        );
        anyhow::ensure!(
            timing.retry_backoff_base_secs > 0
                && timing.retry_backoff_max_secs >= timing.retry_backoff_base_secs,
            "timing.retry_backoff_base_secs must be positive and at most retry_backoff_max_secs"
        );
        anyhow::ensure!(
            timing.usage_limit_fallback_secs > 0,
            "timing.usage_limit_fallback_secs must be positive"
        );
        anyhow::ensure!(
            timing.session_max_age_secs > 0,
            "timing.session_max_age_secs must be positive"
        );
        anyhow::ensure!(
            timing.decision_expiry_secs > 0,
            "timing.decision_expiry_secs must be positive"
        );
        let runs = &self.runs;
        anyhow::ensure!(runs.max_attempts > 0, "runs.max_attempts must be positive");
        anyhow::ensure!(
            runs.isolate_after_attempts > 0,
            "runs.isolate_after_attempts must be positive"
        );
        anyhow::ensure!(
            runs.wall_time_limit_secs > 0,
            "runs.wall_time_limit_secs must be positive"
        );
        anyhow::ensure!(
            !self.space.name.trim().is_empty(),
            "space.name must not be empty"
        );
        let runner = &self.runner;
        anyhow::ensure!(
            runner.max_parallel > 0,
            "runner.max_parallel must be positive"
        );
        anyhow::ensure!(
            runner.debounce_secs < timing.lease_ttl_secs,
            "runner.debounce_secs must be shorter than the lease"
        );
        anyhow::ensure!(
            !self.github.gh.as_os_str().is_empty(),
            "github.gh must not be empty"
        );
        let claude = &self.backends.claude;
        let codex = &self.backends.codex;
        let opencode_program = self
            .backends
            .opencode
            .program
            .clone()
            .unwrap_or_else(|| threadlane_backend_opencode::DEFAULT_PROGRAM.into());
        for (name, program, dir, dir_key, model) in [
            (
                "claude",
                &claude.program,
                &claude.config_dir,
                "config_dir",
                &claude.model,
            ),
            (
                "antigravity",
                &self.backends.antigravity.program,
                &None,
                "",
                &self.backends.antigravity.model,
            ),
            (
                "opencode",
                &opencode_program,
                &None,
                "",
                &self.backends.opencode.model,
            ),
            ("codex", &codex.program, &codex.home, "home", &codex.model),
        ] {
            anyhow::ensure!(
                !program.as_os_str().is_empty(),
                "backends.{name}.program must not be empty"
            );
            anyhow::ensure!(
                dir.as_ref().is_none_or(|dir| !dir.as_os_str().is_empty()),
                "backends.{name}.{dir_key} must not be empty when set"
            );
            anyhow::ensure!(
                model
                    .as_ref()
                    .is_none_or(|model| !model.trim().is_empty() && model.trim() == model),
                "backends.{name}.model must be a model name without surrounding spaces"
            );
        }
        threadlane_core::triage::check_triage(&self.triage())
            .map_err(|error| anyhow::anyhow!("[triage]: {error}"))?;
        Ok(())
    }

    /// What a brand-new database is initialized with.
    #[must_use]
    pub fn bootstrap(&self) -> Bootstrap {
        Bootstrap {
            space: SpaceSettings {
                name: self.space.name.clone(),
                mode_ceiling: self.space.mode_ceiling,
                ..SpaceSettings::default()
            },
            ..Bootstrap::default()
        }
    }

    /// The settings `HubCore` runs with.
    #[must_use]
    pub fn settings(&self) -> HubSettings {
        let timing = &self.timing;
        let runs = &self.runs;
        HubSettings {
            reviewer: self.space.reviewer.clone(),
            lease_ttl: timing.lease_ttl(),
            poll: timing.poll(),
            idle_window: Duration::from_secs(timing.idle_window_secs),
            session_max_age: Duration::from_secs(timing.session_max_age_secs),
            max_attempts: runs.max_attempts,
            retry_backoff_base: Duration::from_secs(timing.retry_backoff_base_secs),
            retry_backoff_max: Duration::from_secs(timing.retry_backoff_max_secs),
            isolate_after_attempts: runs.isolate_after_attempts,
            wall_time_limit: Duration::from_secs(runs.wall_time_limit_secs),
            max_turns: (runs.max_turns > 0).then_some(runs.max_turns),
            recent_messages: runs.recent_messages,
            worktree_cleanup: (runs.worktree_cleanup_days > 0)
                .then(|| Duration::from_secs(u64::from(runs.worktree_cleanup_days) * 24 * 60 * 60)),
            worktree_retention: Duration::from_secs(
                u64::from(runs.worktree_retention_days) * 24 * 60 * 60,
            ),
            low_disk_space: (runs.low_disk_space_mb > 0)
                .then(|| runs.low_disk_space_mb.saturating_mul(1024 * 1024)),
            task_compaction: (runs.task_compaction_days > 0)
                .then(|| Duration::from_secs(u64::from(runs.task_compaction_days) * 24 * 60 * 60)),
            task_pruning: (runs.task_pruning_days > 0)
                .then(|| Duration::from_secs(u64::from(runs.task_pruning_days) * 24 * 60 * 60)),
            max_terminal_tasks_per_project: (runs.max_terminal_tasks_per_project > 0)
                .then_some(runs.max_terminal_tasks_per_project as usize),
            pruning_interval: HubSettings::default().pruning_interval,
            pruning_batch_size: HubSettings::default().pruning_batch_size,
            usage_limit_fallback: Duration::from_secs(timing.usage_limit_fallback_secs),
            scheduler: Duration::from_secs(timing.scheduler_secs),
            decision_expiry: Duration::from_secs(timing.decision_expiry_secs),
            default_models: [
                (BackendKind::Claude, &self.backends.claude.model),
                (BackendKind::Codex, &self.backends.codex.model),
                (BackendKind::Antigravity, &self.backends.antigravity.model),
                (BackendKind::Opencode, &self.backends.opencode.model),
            ]
            .into_iter()
            .filter_map(|(kind, model)| Some((kind, model.clone()?)))
            .collect(),
            triage: threadlane_core::triage::check_triage(&self.triage()).unwrap_or_default(),
        }
    }

    /// How the embedded runner works in `data_dir`.
    #[must_use]
    pub fn runner_config(&self, data_dir: &DataDir) -> RunnerConfig {
        RunnerConfig {
            lanes_dir: data_dir.lanes(),
            imported_skills: Some(data_dir.imported_skills()),
            max_parallel: self.runner.max_parallel,
            debounce: Duration::from_secs(self.runner.debounce_secs),
            heartbeat: Duration::from_secs(self.timing.heartbeat_secs),
            poll: self.timing.poll(),
        }
    }
}

/// Reads a TOML file as a table, or `None` if there is no file.
pub(crate) fn read_table(path: &Path) -> anyhow::Result<Option<toml::Table>> {
    match std::fs::read_to_string(path) {
        Ok(text) => text
            .parse::<toml::Table>()
            .map(Some)
            .with_context(|| format!("invalid TOML in {}", path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("reading {}", path.display())),
    }
}

/// Copies `over` onto `base`: tables merge key by key, anything else replaces.
pub(crate) fn merge_tables(base: &mut toml::Table, over: toml::Table) {
    for (key, value) in over {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(base)), toml::Value::Table(over)) => merge_tables(base, over),
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

fn check_machine_table(table: &toml::Table) -> anyhow::Result<()> {
    for (key, value) in table {
        anyhow::ensure!(
            MACHINE_TABLES.contains(&key.as_str()),
            "[{key}] belongs to a space: put it in that space's {SPACE_CONFIG_FILE}"
        );
        if key == "iroh" {
            for iroh_key in value.as_table().into_iter().flat_map(toml::Table::keys) {
                anyhow::ensure!(
                    MACHINE_IROH_KEYS.contains(&iroh_key.as_str()),
                    "iroh.{iroh_key} belongs to a space: each space has its own endpoint, so put it in that space's {SPACE_CONFIG_FILE}"
                );
            }
        }
    }
    Ok(())
}

fn check_space_table(table: &toml::Table) -> anyhow::Result<()> {
    for (key, value) in table {
        anyhow::ensure!(
            SPACE_TABLES.contains(&key.as_str()),
            "[{key}] belongs to the machine: put it in {MACHINE_CONFIG_FILE}"
        );
        if key == "iroh" {
            for iroh_key in value.as_table().into_iter().flat_map(toml::Table::keys) {
                anyhow::ensure!(
                    SPACE_IROH_KEYS.contains(&iroh_key.as_str()),
                    "iroh.{iroh_key} belongs to the machine: put it in {MACHINE_CONFIG_FILE}"
                );
            }
        }
        if key == "backends" {
            for (backend, keys) in value.as_table().into_iter().flatten() {
                for backend_key in keys.as_table().into_iter().flat_map(toml::Table::keys) {
                    anyhow::ensure!(
                        SPACE_BACKEND_KEYS.contains(&backend_key.as_str()),
                        "backends.{backend}.{backend_key} belongs to the machine: put it in {MACHINE_CONFIG_FILE}"
                    );
                }
            }
        }
    }
    Ok(())
}

/// Splits an old `hub.toml` into what goes in `space.toml` and what belongs
/// to the machine, for adopting a hub directory into a service.
pub(crate) fn split_legacy(table: toml::Table) -> (toml::Table, toml::Table) {
    let mut space = toml::Table::new();
    let mut machine = toml::Table::new();
    for (key, value) in table {
        match (key.as_str(), value) {
            ("iroh" | "backends", toml::Value::Table(inner)) => {
                let (space_part, machine_part) = split_nested(&key, inner);
                if !space_part.is_empty() {
                    space.insert(key.clone(), toml::Value::Table(space_part));
                }
                if !machine_part.is_empty() {
                    machine.insert(key, toml::Value::Table(machine_part));
                }
            }
            (name, value) if MACHINE_TABLES.contains(&name) => {
                machine.insert(key, value);
            }
            (_, value) => {
                space.insert(key, value);
            }
        }
    }
    (space, machine)
}

fn split_nested(key: &str, inner: toml::Table) -> (toml::Table, toml::Table) {
    let mut space = toml::Table::new();
    let mut machine = toml::Table::new();
    if key == "iroh" {
        for (name, value) in inner {
            if SPACE_IROH_KEYS.contains(&name.as_str()) {
                space.insert(name, value);
            } else {
                machine.insert(name, value);
            }
        }
        return (space, machine);
    }
    for (backend, value) in inner {
        let toml::Value::Table(keys) = value else {
            machine.insert(backend, value);
            continue;
        };
        let (mut own, mut shared) = (toml::Table::new(), toml::Table::new());
        for (name, value) in keys {
            if SPACE_BACKEND_KEYS.contains(&name.as_str()) {
                own.insert(name, value);
            } else {
                shared.insert(name, value);
            }
        }
        if !own.is_empty() {
            space.insert(backend.clone(), toml::Value::Table(own));
        }
        if !shared.is_empty() {
            machine.insert(backend, toml::Value::Table(shared));
        }
    }
    (space, machine)
}

/// Paths inside one hub's data directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
}

impl DataDir {
    /// The data directory at `root`. Touches nothing on disk.
    #[must_use]
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The directory itself.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The hub's database file.
    #[must_use]
    pub fn database(&self) -> PathBuf {
        self.root.join(DATABASE_FILE)
    }

    /// The lock file that keeps a second process out.
    #[must_use]
    pub fn lock(&self) -> PathBuf {
        self.root.join(LOCK_FILE)
    }

    /// The client interface's Unix socket.
    #[must_use]
    pub fn socket(&self) -> PathBuf {
        self.root.join(SOCKET_FILE)
    }

    /// The hub's iroh secret key.
    #[must_use]
    pub fn key(&self) -> PathBuf {
        self.root.join(KEY_FILE)
    }

    /// Where the embedded runner keeps one working directory per lane.
    #[must_use]
    pub fn lanes(&self) -> PathBuf {
        self.root.join(LANES_DIR)
    }

    /// Where the embedded runner keeps its clones and task worktrees.
    #[must_use]
    pub fn workspaces(&self) -> PathBuf {
        self.root.join(WORKSPACES_DIR)
    }

    /// Where this space's runner on this machine keeps the skills imported
    /// into it (#884). Absolute: providers read it from other directories.
    #[must_use]
    pub fn imported_skills(&self) -> PathBuf {
        let path = self.root.join(IMPORTED_SKILLS_DIR);
        std::path::absolute(&path).unwrap_or(path)
    }

    /// The directory under [`Self::imported_skills`] the backends list.
    #[must_use]
    pub fn imported_skills_root(&self) -> PathBuf {
        threadlane_core::skill_import::skills_root(&self.imported_skills())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, text: &str) {
        std::fs::write(dir.join(name), text).unwrap();
    }

    #[test]
    fn a_hub_toml_alone_loads_as_before() {
        let dir = tempfile::tempdir().unwrap();
        write(
            dir.path(),
            CONFIG_FILE,
            "[space]\nname = \"Work\"\n[runner]\nmax_parallel = 3\n[iroh]\nbind = \"127.0.0.1:7000\"",
        );
        let layered =
            HubConfig::load_layered(&dir.path().join(MACHINE_CONFIG_FILE), dir.path()).unwrap();
        assert_eq!(layered, HubConfig::load(dir.path()).unwrap());
    }

    #[test]
    fn the_machine_config_wins_over_an_old_hub_toml_and_the_space_config_over_both() {
        let home = tempfile::tempdir().unwrap();
        let space = tempfile::tempdir().unwrap();
        write(
            space.path(),
            CONFIG_FILE,
            "[space]\nname = \"Old\"\n[runner]\nmax_parallel = 3\ndebounce_secs = 1\n\
             [backends.claude]\nprogram = \"/old/claude\"\nmodel = \"old-model\"",
        );
        write(
            home.path(),
            MACHINE_CONFIG_FILE,
            "[runner]\nmax_parallel = 5\n[backends.claude]\nprogram = \"/machine/claude\"\nmodel = \"machine-model\"",
        );
        write(
            space.path(),
            SPACE_CONFIG_FILE,
            "[space]\nname = \"Work\"\n[backends.claude]\nmodel = \"space-model\"\nconfig_dir = \"/work/claude\"",
        );
        let config =
            HubConfig::load_layered(&home.path().join(MACHINE_CONFIG_FILE), space.path()).unwrap();
        assert_eq!(config.space.name, "Work");
        assert_eq!(config.runner.max_parallel, 5, "the machine's");
        assert_eq!(config.runner.debounce_secs, 1, "the machine doesn't set it");
        assert_eq!(config.backends.claude.program, Path::new("/machine/claude"));
        assert_eq!(config.backends.claude.model.as_deref(), Some("space-model"));
        assert_eq!(
            config.backends.claude.config_dir.as_deref(),
            Some(Path::new("/work/claude"))
        );
    }

    #[test]
    fn each_file_keeps_to_its_own_tables() {
        let home = tempfile::tempdir().unwrap();
        let space = tempfile::tempdir().unwrap();
        let machine_file = home.path().join(MACHINE_CONFIG_FILE);
        for (text, expected) in [
            ("[space]\nname = \"Work\"", "[space] belongs to a space"),
            (
                "[iroh]\nbind = \"127.0.0.1:7000\"",
                "iroh.bind belongs to a space",
            ),
        ] {
            write(home.path(), MACHINE_CONFIG_FILE, text);
            let error = format!(
                "{:#}",
                HubConfig::load_layered(&machine_file, space.path()).unwrap_err()
            );
            assert!(error.contains(expected), "{error}");
        }
        std::fs::remove_file(&machine_file).unwrap();
        for (text, expected) in [
            (
                "[runner]\nmax_parallel = 4",
                "[runner] belongs to the machine",
            ),
            (
                "[iroh]\nenabled = false",
                "iroh.enabled belongs to the machine",
            ),
            (
                "[backends.codex]\nprogram = \"/x/codex\"",
                "backends.codex.program belongs to the machine",
            ),
        ] {
            write(space.path(), SPACE_CONFIG_FILE, text);
            let error = format!(
                "{:#}",
                HubConfig::load_layered(&machine_file, space.path()).unwrap_err()
            );
            assert!(error.contains(expected), "{error}");
        }
    }

    #[test]
    fn an_old_hub_toml_splits_into_space_and_machine_parts() {
        let table: toml::Table = "[space]\nname = \"Work\"\n[timing]\npoll_secs = 2\n\
             [runner]\nmax_parallel = 3\n[iroh]\nenabled = true\nbind = \"127.0.0.1:7000\"\n\
             [backends.codex]\nprogram = \"/x/codex\"\nhome = \"/work/codex\""
            .parse()
            .unwrap();
        let (space, machine) = split_legacy(table);
        let space_keys: Vec<_> = space.keys().map(String::as_str).collect();
        let machine_keys: Vec<_> = machine.keys().map(String::as_str).collect();
        assert_eq!(space_keys, ["backends", "iroh", "space", "timing"]);
        assert_eq!(machine_keys, ["backends", "iroh", "runner"]);
        assert_eq!(space["iroh"].as_table().unwrap().len(), 1);
        assert_eq!(
            space["backends"]["codex"]["home"].as_str(),
            Some("/work/codex")
        );
        assert_eq!(
            machine["backends"]["codex"]["program"].as_str(),
            Some("/x/codex")
        );
        check_space_table(&space).unwrap();
        check_machine_table(&machine).unwrap();
    }

    #[test]
    fn empty_config_uses_plan_defaults() {
        let config = HubConfig::parse("").unwrap();
        assert_eq!(config, HubConfig::default());
        assert_eq!(config.timing.lease_ttl(), Duration::from_secs(60));
        assert_eq!(config.timing.poll(), Duration::from_secs(30));
        assert_eq!(config.settings(), HubSettings::default());
    }

    #[test]
    fn run_settings_parse() {
        let config = HubConfig::parse(
            r#"
            [timing]
            idle_window_secs = 600
            session_max_age_secs = 3600
            retry_backoff_base_secs = 5
            retry_backoff_max_secs = 60
            usage_limit_fallback_secs = 120

            [runs]
            max_attempts = 3
            isolate_after_attempts = 1
            wall_time_limit_secs = 300
            max_turns = 0
            recent_messages = 2
            worktree_cleanup_days = 0
            worktree_retention_days = 2
            low_disk_space_mb = 0
            "#,
        )
        .unwrap();
        let settings = config.settings();
        assert_eq!(settings.idle_window, Duration::from_secs(600));
        assert_eq!(settings.session_max_age, Duration::from_secs(3600));
        assert_eq!(settings.retry_backoff_base, Duration::from_secs(5));
        assert_eq!(settings.retry_backoff_max, Duration::from_secs(60));
        assert_eq!(settings.usage_limit_fallback, Duration::from_secs(120));
        assert_eq!(settings.max_attempts, 3);
        assert_eq!(settings.isolate_after_attempts, 1);
        assert_eq!(settings.wall_time_limit, Duration::from_secs(300));
        assert_eq!(settings.max_turns, None, "0 means no turn limit");
        assert_eq!(settings.recent_messages, 2);
        assert_eq!(settings.worktree_cleanup, None);
        assert_eq!(
            settings.worktree_retention,
            Duration::from_secs(2 * 24 * 60 * 60)
        );
        assert_eq!(settings.low_disk_space, None);
        assert_eq!(
            HubConfig::default().settings().low_disk_space,
            Some(5 * 1024 * 1024 * 1024)
        );
        assert_eq!(
            HubConfig::default().settings().worktree_cleanup,
            Some(Duration::from_secs(3 * 24 * 60 * 60))
        );
        assert_eq!(settings.lease_ttl, Duration::from_secs(60));
    }

    #[test]
    fn triage_is_off_by_default_and_read_from_its_table() {
        assert!(HubConfig::parse("").unwrap().settings().triage.is_off());
        let config =
            HubConfig::parse("[triage]\nroutine = \" haiku \"\ngithub = \"haiku\"").unwrap();
        let triage = config.settings().triage;
        assert_eq!(triage.model("routine"), Some("haiku"));
        assert_eq!(triage.model("github"), Some("haiku"));
        assert_eq!(triage.model("follow_up"), None);
        assert_eq!(
            triage.backend("routine"),
            None,
            "a bare model runs on any backend"
        );
        let chosen = HubConfig::parse(
            "[triage]\nroutine = \"haiku\"\ngithub = { backend = \"codex\", model = \"gpt-5-mini\" }",
        )
        .unwrap()
        .settings()
        .triage;
        assert_eq!(chosen.backend("github"), Some(BackendKind::Codex));
        assert_eq!(chosen.model("github"), Some("gpt-5-mini"));
        assert_eq!(chosen.model("routine"), Some("haiku"));
        assert!(
            HubConfig::parse("[triage]\ngithub = { backend = \"nope\", model = \"m\" }").is_err()
        );
        let error = HubConfig::parse("[triage]\nuser_message = \"haiku\"").unwrap_err();
        assert!(
            format!("{error:#}").contains("cannot be triaged"),
            "{error:#}"
        );
    }

    #[test]
    fn bad_run_settings_are_rejected() {
        assert!(HubConfig::parse("[runs]\nmax_attempts = 0").is_err());
        assert!(HubConfig::parse("[runs]\nisolate_after_attempts = 0").is_err());
        assert!(HubConfig::parse("[runs]\nwall_time_limit_secs = 0").is_err());
        assert!(HubConfig::parse("[runs]\nmax_atempts = 3").is_err());
        assert!(HubConfig::parse("[timing]\nretry_backoff_base_secs = 0").is_err());
        assert!(HubConfig::parse("[timing]\nsession_max_age_secs = 0").is_err());
        assert!(
            HubConfig::parse("[timing]\nretry_backoff_base_secs = 60\nretry_backoff_max_secs = 10")
                .is_err()
        );
        assert!(HubConfig::parse("[timing]\nusage_limit_fallback_secs = 0").is_err());
    }

    #[test]
    fn full_config_parses() {
        let config = HubConfig::parse(
            r#"
            [space]
            name = "Work"
            mode_ceiling = "assisted"

            [log]
            format = "json"
            filter = "threadlane_store=debug,info"

            [timing]
            lease_ttl_secs = 90
            heartbeat_secs = 30
            "#,
        )
        .unwrap();
        assert_eq!(config.space.name, "Work");
        assert_eq!(config.space.mode_ceiling, Mode::Assisted);
        assert_eq!(config.log.format, LogFormat::Json);
        assert_eq!(config.timing.lease_ttl_secs, 90);
        assert_eq!(config.timing.poll_secs, 30, "unset keys keep defaults");
        assert_eq!(config.bootstrap().space.name, "Work");
    }

    #[test]
    fn bad_config_is_rejected() {
        assert!(HubConfig::parse("[space]\nnmae = \"typo\"").is_err());
        assert!(HubConfig::parse("[space]\nmode_ceiling = \"yolo\"").is_err());
        assert!(HubConfig::parse("[timing]\nheartbeat_secs = 60").is_err());
        assert!(HubConfig::parse("[space]\nname = \" \"").is_err());
    }

    #[test]
    fn runner_and_backend_settings_parse() {
        let config = HubConfig::parse(
            r#"
            [timing]
            heartbeat_secs = 15
            poll_secs = 45

            [runner]
            max_parallel = 3
            debounce_secs = 5

            [backends.claude]
            program = "/opt/claude/bin/claude"
            config_dir = "/Users/me/.claude-work"
            model = "haiku"

            [backends.codex]
            program = "/opt/codex/bin/codex"
            home = "/Users/me/.codex-work"
            model = "gpt-5-codex"
            "#,
        )
        .unwrap();
        let runner = config.runner_config(&DataDir::new("/data"));
        assert_eq!(
            runner,
            RunnerConfig {
                lanes_dir: PathBuf::from("/data/lanes"),
                imported_skills: Some(PathBuf::from("/data/imported-skills")),
                max_parallel: 3,
                debounce: Duration::from_secs(5),
                heartbeat: Duration::from_secs(15),
                poll: Duration::from_secs(45),
            }
        );
        assert_eq!(
            config.backends.claude.claude_config(None),
            ClaudeConfig {
                program: PathBuf::from("/opt/claude/bin/claude"),
                config_dir: Some(PathBuf::from("/Users/me/.claude-work")),
                imported_skills: None,
            }
        );
        assert_eq!(
            config.backends.codex.codex_config(None),
            CodexConfig {
                program: PathBuf::from("/opt/codex/bin/codex"),
                home: Some(PathBuf::from("/Users/me/.codex-work")),
                imported_skills: None,
            }
        );
        let models = config.settings().default_models;
        assert_eq!(models.get(&BackendKind::Claude), Some(&"haiku".to_owned()));
        assert_eq!(
            models.get(&BackendKind::Codex),
            Some(&"gpt-5-codex".to_owned())
        );
    }

    #[test]
    fn runner_and_backend_defaults() {
        let config = HubConfig::default();
        let runner = config.runner_config(&DataDir::new("/data"));
        assert_eq!(
            runner,
            RunnerConfig {
                imported_skills: Some(PathBuf::from("/data/imported-skills")),
                ..RunnerConfig::new("/data/lanes")
            }
        );
        assert_eq!(
            config.backends.claude.claude_config(None),
            ClaudeConfig::default()
        );
        assert_eq!(
            config.backends.codex.codex_config(None),
            CodexConfig::default()
        );
        assert!(config.settings().default_models.is_empty());
    }

    #[test]
    fn bad_runner_and_backend_settings_are_rejected() {
        for bad in [
            "[runner]\nmax_parallel = 0",
            "[runner]\ndebounce_secs = 60",
            "[runner]\ndebounce = 2",
            "[backends.claude]\nprogram = \"\"",
            "[backends.claude]\nconfig_dir = \"\"",
            "[backends.claude]\nmodel = \"\"",
            "[backends.claude]\nmodel = \" haiku\"",
            "[backends.claude]\nmodle = \"haiku\"",
            "[backends.antigravity]\nprogram = \"\"",
            "[backends.antigravity]\nmodel = \" bad\"",
            "[backends.opencode]\nprogram = \"\"",
            "[backends.opencode]\nmodel = \" bad\"",
            "[backends.codex]\nprogram = \"\"",
            "[backends.codex]\nhome = \"\"",
            "[backends.codex]\nmodel = \" gpt\"",
            "[backends.codex]\nconfig_dir = \"/x\"",
            "[backends.gemini]\nmodel = \"x\"",
        ] {
            assert!(HubConfig::parse(bad).is_err(), "{bad:?} is rejected");
        }
        assert!(
            HubConfig::parse("[runner]\ndebounce_secs = 0").is_ok(),
            "no debounce is allowed"
        );
    }

    #[test]
    fn power_settings_parse() {
        assert!(HubConfig::default().power.keep_awake);
        let config = HubConfig::parse("[power]\nkeep_awake = false").unwrap();
        assert!(!config.power.keep_awake);
        assert!(HubConfig::parse("[power]\nkeep_awake = \"yes\"").is_err());
        assert!(HubConfig::parse("[power]\nkeepawake = true").is_err());
    }

    #[test]
    fn iroh_settings_parse() {
        let config = HubConfig::default();
        assert!(config.iroh.enabled && config.iroh.local_discovery);
        assert_eq!(config.iroh.bind, None);
        let config = HubConfig::parse(
            "[iroh]\nenabled = false\nlocal_discovery = false\nbind = \"127.0.0.1:7720\"",
        )
        .unwrap();
        assert!(!config.iroh.enabled && !config.iroh.local_discovery);
        assert_eq!(config.iroh.bind, Some("127.0.0.1:7720".parse().unwrap()));
        assert!(HubConfig::parse("[iroh]\nrelay = true").is_err());
        assert!(HubConfig::parse("[iroh]\nbind = \"not an address\"").is_err());
    }

    #[test]
    fn missing_file_means_defaults() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(HubConfig::load(dir.path()).unwrap(), HubConfig::default());
        std::fs::write(dir.path().join(CONFIG_FILE), "[space]\nname = \"Personal\"").unwrap();
        assert_eq!(HubConfig::load(dir.path()).unwrap().space.name, "Personal");
    }

    #[test]
    fn an_opencode_program_set_on_purpose_is_kept() {
        assert_eq!(HubConfig::default().backends.opencode.program, None);
        let config = HubConfig::parse("[backends.opencode]\nprogram = \"opencode2\"").unwrap();
        assert_eq!(
            config.backends.opencode.backend().program(),
            Path::new("opencode2")
        );
    }
}
