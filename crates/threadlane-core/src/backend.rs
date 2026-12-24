//! Driving one command-line agent (Plan.md §5.7).

use std::fmt;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use crate::ids::MachineId;
use crate::model::{BackendKind, ReportedUsage, Urgency};
use crate::time::Timestamp;
use crate::tools::ToolEndpoint;

/// What [`AgentBackend::probe`] found on this machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Probe {
    pub installed: bool,
    pub version: Option<String>,
    pub logged_in: bool,
    /// The account label this membership uses, if known.
    pub account_label: Option<String>,
    /// How much of the provider's plan limits this login has used, when the
    /// backend can read it. Empty when unknown.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub usage: Vec<UsageWindow>,
}

/// One limit window a provider reported, such as its 5-hour or weekly limit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageWindow {
    /// `5-hour`, `Weekly`.
    pub label: String,
    /// 0 to 100.
    pub used_percent: u8,
    pub resets_at: Option<Timestamp>,
}

impl UsageWindow {
    /// A window from a provider's percentage, clamped to 0 to 100.
    #[must_use]
    pub fn new(label: impl Into<String>, used_percent: f64, resets_at: Option<Timestamp>) -> Self {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped to 0..=100 first"
        )]
        let used_percent = used_percent.round().clamp(0.0, 100.0) as u8;
        Self {
            label: label.into(),
            used_percent,
            resets_at,
        }
    }
}

/// The usage windows reported in a machine's `backends` object for `kind`.
#[must_use]
pub fn reported_usage(backends: &Json, kind: BackendKind) -> Vec<UsageWindow> {
    backends
        .get(kind.as_str())
        .and_then(|probe| probe.get("usage"))
        .and_then(|usage| serde_json::from_value(usage.clone()).ok())
        .unwrap_or_default()
}

/// The usage to store for a machine after it reports `backends` at `now`:
/// each usable backend that read its usage gets a new reading stamped `now`;
/// one that could not read it keeps its earlier reading, with its earlier
/// time, while the account is the same; a backend logged out, gone or on
/// another account drops its reading.
#[must_use]
pub fn merge_usage(
    previous: &[ReportedUsage],
    backends: &Json,
    now: Timestamp,
) -> Vec<ReportedUsage> {
    BackendKind::ALL
        .iter()
        .filter_map(|kind| {
            let probe =
                serde_json::from_value::<Probe>(backends.get(kind.as_str())?.clone()).ok()?;
            if !probe.usable() {
                return None;
            }
            if !probe.usage.is_empty() {
                return Some(ReportedUsage {
                    backend: *kind,
                    account_label: probe.account_label,
                    windows: probe.usage,
                    reported_at: now,
                });
            }
            previous
                .iter()
                .find(|old| old.backend == *kind && old.account_label == probe.account_label)
                .cloned()
        })
        .collect()
}

impl Probe {
    /// Whether runs can be started on this backend.
    #[must_use]
    pub fn usable(&self) -> bool {
        self.installed && self.logged_in
    }
}

/// Encodes probe results as the `backends` object of a
/// [`MachineReport`](crate::model::MachineReport): backend name to [`Probe`].
#[must_use]
pub fn encode_backends(probes: &[(BackendKind, Probe)]) -> Json {
    let map = probes
        .iter()
        .map(|(kind, probe)| {
            let probe = serde_json::to_value(probe).unwrap_or(Json::Null);
            (kind.as_str().to_owned(), probe)
        })
        .collect();
    Json::Object(map)
}

/// The backends a machine reported as installed and logged in, in the order
/// of [`BackendKind::ALL`]. Entries that do not decode are ignored.
#[must_use]
pub fn usable_backends(backends: &Json) -> Vec<BackendKind> {
    usable_probes(backends)
        .into_iter()
        .map(|(kind, _)| kind)
        .collect()
}

fn usable_probes(backends: &Json) -> Vec<(BackendKind, Probe)> {
    BackendKind::ALL
        .iter()
        .filter_map(|kind| {
            let probe =
                serde_json::from_value::<Probe>(backends.get(kind.as_str())?.clone()).ok()?;
            probe.usable().then_some((*kind, probe))
        })
        .collect()
}

/// The label of the account `kind` runs on, on `machine`: the one its probe
/// reported, else one for this backend on this machine, so that its usage
/// limit can still be recorded (Plan.md §5.3).
#[must_use]
pub fn account_label(kind: BackendKind, reported: Option<&str>, machine: MachineId) -> String {
    match reported {
        Some(label) if !label.trim().is_empty() => label.trim().to_owned(),
        _ => format!("{kind}@machine-{machine}"),
    }
}

/// The usable backends of `machine` whose account is not in `cooling`, the
/// labels of the accounts cooling down now (Plan.md §5.3, §5.4 item 4).
#[must_use]
pub fn free_backends(backends: &Json, machine: MachineId, cooling: &[String]) -> Vec<BackendKind> {
    usable_probes(backends)
        .into_iter()
        .filter(|(kind, probe)| {
            let label = account_label(*kind, probe.account_label.as_deref(), machine);
            !cooling.contains(&label)
        })
        .map(|(kind, _)| kind)
        .collect()
}

/// Hard-gated commands that every task run must always refuse in every mode,
/// modeled on Noop's hard gates (`src/gates.ts`): all direct `git push` and
/// `gh pr create` (so pushes/PRs go through `publish_branch` and
/// `open_pull_request` with tracking and zero bypass via flag reordering),
/// repo/secret/auth admin, process kills, and repository registration.
pub const HARD_DENY_RULES: &[&str] = &[
    "git push",
    "gh pr create",
    "gh repo delete",
    "gh repo archive",
    "gh repo unarchive",
    "gh repo rename",
    "gh repo edit",
    "gh repo create",
    "gh repo fork",
    "gh repo sync",
    "gh repo autolink",
    "gh repo deploy-key",
    "gh secret",
    "gh variable",
    "gh auth",
    "gh gist",
    "gh project",
    "pkill",
    "killall",
    // Registering a repository is the user's call, not a task agent's.
    "threadlane repo add",
];

/// High-impact `SharedHardToUndo` GitHub commands refused below `Mode::Autonomous`
/// and on tainted runs so they route through gated tools / classifier review;
/// lifted on untainted `Mode::Autonomous` runs.
pub const GATED_DENY_RULES: &[&str] = &[
    "gh pr merge",
    "gh pr close",
    "gh pr review",
    "gh pr update-branch",
    "gh pr lock",
    "gh pr unlock",
    "gh pr revert",
    "gh issue delete",
    "gh issue transfer",
    "gh issue develop",
    "gh issue lock",
    "gh issue unlock",
    "gh issue pin",
    "gh issue unpin",
    "gh release",
    "gh run cancel",
    "gh run delete",
    "gh cache delete",
    "gh workflow enable",
    "gh workflow disable",
    "gh label delete",
];

/// Reversible GitHub write commands additionally denied on tainted runs (in any
/// mode, including `Autonomous`) so external content cannot steer shell `gh`
/// writes past classifier review.
pub const TAINTED_DENY_RULES: &[&str] = &[
    "gh pr comment",
    "gh pr ready",
    "gh pr edit",
    "gh pr reopen",
    "gh issue comment",
    "gh issue create",
    "gh issue new",
    "gh issue edit",
    "gh issue close",
    "gh issue reopen",
    "gh label",
    "gh workflow run",
    "gh run rerun",
];

/// Default deny rules (`HARD_DENY_RULES`).
pub const DENY_RULES: &[&str] = HARD_DENY_RULES;

/// The deny rules enforced on an untainted task run in `mode`.
#[must_use]
pub fn deny_rules_for_mode(mode: crate::model::Mode) -> Vec<String> {
    deny_rules_for_run(mode, false)
}

/// The deny rules enforced on a task run in `mode` and taint state `tainted`.
#[must_use]
pub fn deny_rules_for_run(mode: crate::model::Mode, tainted: bool) -> Vec<String> {
    let mut rules: Vec<String> = HARD_DENY_RULES.iter().map(|r| (*r).to_owned()).collect();
    if mode != crate::model::Mode::Autonomous || tainted {
        rules.extend(GATED_DENY_RULES.iter().map(|r| (*r).to_owned()));
    }
    if tainted {
        rules.extend(TAINTED_DENY_RULES.iter().map(|r| (*r).to_owned()));
    }
    rules
}

/// Whether a run starts the backend's session or resumes it (Plan.md §4.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum NativeSession {
    /// Start a new session. `id` is the identifier to give it where the
    /// backend lets the caller choose (Claude); a backend that assigns its
    /// own (Codex) ignores it and reports the real one in
    /// [`BackendEvent::SessionStarted`].
    Start { id: String },
    /// Resume this session. If the backend no longer has it, the run ends
    /// with [`BackendEvent::SessionMissing`] and nothing else.
    Resume { id: String },
}

/// Everything needed to start or resume one run (Plan.md §5.7 "Run").
#[derive(Clone)]
pub struct RunRequest {
    /// Must be the same directory every time a session is resumed: backends
    /// file their sessions by working directory.
    pub working_dir: PathBuf,
    /// The per-run prompt (Plan.md §8.5 items 4 to 7).
    pub prompt: String,
    /// Owner images in the same order as the prompt events.
    pub images: Vec<crate::attachment::ImageAttachment>,
    /// Stable across runs until memory changes (Plan.md §8.5 items 1 to 3).
    pub appended_instructions: String,
    pub skills: Vec<String>,
    pub model: Option<String>,
    /// Start the backend's session or resume it.
    pub session: NativeSession,
    /// The system's tools, served to the agent through the tool server.
    pub tools: Option<Arc<dyn ToolEndpoint>>,
    /// Direct commands the backend must refuse (Plan.md §9.2), as command
    /// prefixes like those in [`DENY_RULES`]; the driver translates them.
    pub deny_rules: Vec<String>,
    /// Remove every built-in tool of the backend, leaving only the system's
    /// tools (leads and dreaming, Plan.md §5.1).
    pub remove_builtin_tools: bool,
    pub wall_time_limit: Duration,
    pub max_turns: Option<u32>,
    /// The session ends with this run and is never resumed (a review), so a backend
    /// need not pay to keep its prompt cache for long.
    pub single_use: bool,
    /// Also report assistant text as it is written, as
    /// [`BackendEvent::TextDelta`], for a Lead reply streamed to the
    /// client (#860). A backend that cannot may ignore it.
    pub stream_text: bool,
}

impl fmt::Debug for RunRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RunRequest")
            .field("working_dir", &self.working_dir)
            .field("prompt_len", &self.prompt.len())
            .field(
                "appended_instructions_len",
                &self.appended_instructions.len(),
            )
            .field("model", &self.model)
            .field("session", &self.session)
            .field("has_tools", &self.tools.is_some())
            .field("deny_rules", &self.deny_rules)
            .field("remove_builtin_tools", &self.remove_builtin_tools)
            .field("wall_time_limit", &self.wall_time_limit)
            .field("max_turns", &self.max_turns)
            .field("stream_text", &self.stream_text)
            .finish()
    }
}

/// One thing the agent did, mirrored to the hub (Plan.md §4.6).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[non_exhaustive]
pub enum BackendEvent {
    /// The backend reported its own session id.
    SessionStarted { native_session_id: String },
    /// The session to resume does not exist on this machine. Terminal.
    SessionMissing,
    /// Assistant text.
    Text { text: String },
    /// A piece of assistant text still being written, produced only when
    /// [`RunRequest::stream_text`] asks for it (#860). The finished block
    /// follows as [`Self::Text`]. Never journaled: the runner sends the
    /// text so far to live followers and keeps no row of it.
    TextDelta { text: String },
    /// The text of the `send_message` call being written, in full so far,
    /// from its streamed input (#860). Produced only when
    /// [`RunRequest::stream_text`] asks for it; the finished call follows
    /// as [`Self::ToolUse`]. Never journaled, like [`Self::TextDelta`].
    /// `urgency` is the call's urgency once written, `None` while it is
    /// not: a reply that may turn out low could be held for a digest.
    ReplyDraft {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        urgency: Option<Urgency>,
    },
    /// The model reasoned before its next step: a Claude `thinking` block
    /// or a Codex `reasoning` item. Only a signal: the reasoning itself is
    /// never kept, since it would be stored in the journal.
    Thinking,
    /// The agent used a tool (its own or the system's). For the system's
    /// tools `name` is the bare tool name (`send_message`), without any
    /// prefix the backend adds.
    ToolUse {
        call_id: Option<String>,
        name: String,
        input: Json,
    },
    /// A tool returned.
    ToolResult {
        call_id: Option<String>,
        output: Json,
        is_error: bool,
    },
    /// The account reached its usage limit (Plan.md §5.3).
    UsageLimit { resets_at: Option<Timestamp> },
    /// The run finished. `final_text` becomes the run's rationale.
    Finished {
        final_text: Option<String>,
        usage: Json,
    },
    /// The run failed.
    Failed { error: String },
    /// The backend is between turns and can accept another user message.
    TurnBoundary,
    /// The runner changed the run to keep it going, such as skipping a skill it could not resolve.
    Warning { message: String },
}

/// Failure text meaning the backend will not run the chosen model at all.
/// shortcut: matched on the CLIs' wording; upgrade when they report a code.
const MODEL_REJECTED_TEXT: &[&str] = &[
    "model is not supported",
    "issue with the selected model",
    "model_not_found",
];

/// Whether a backend failure is the model being refused, which no retry
/// can fix.
#[must_use]
pub fn rejects_model(error: &str) -> bool {
    MODEL_REJECTED_TEXT.iter().any(|text| error.contains(text))
}

/// One model a backend offers, with the reasoning efforts it accepts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub efforts: Vec<String>,
}

/// Splits a stored model such as `opus#high` into the model and its
/// reasoning effort, the form agents and bindings keep both in.
#[must_use]
pub fn split_effort(model: &str) -> (&str, Option<&str>) {
    match model.rsplit_once('#') {
        Some((model, effort)) if !model.is_empty() && !effort.is_empty() => (model, Some(effort)),
        _ => (model, None),
    }
}

impl BackendEvent {
    /// Whether this event ends the run.
    #[must_use]
    pub fn is_terminal(&self) -> bool {
        matches!(
            self,
            Self::Finished { .. }
                | Self::Failed { .. }
                | Self::UsageLimit { .. }
                | Self::SessionMissing
        )
    }
}

/// A one-shot question with a structured answer and no tools (Plan.md §5.7 "Ask").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AskRequest {
    pub question: String,
    /// JSON schema the answer must satisfy.
    pub answer_schema: Json,
    pub model: Option<String>,
    pub timeout: Duration,
}

/// Why a backend operation failed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BackendError {
    #[error("backend not installed")]
    NotInstalled,
    #[error("backend not logged in")]
    NotLoggedIn,
    #[error("usage limit reached")]
    UsageLimit { resets_at: Option<Timestamp> },
    #[error("timed out")]
    Timeout,
    #[error("backend failed: {0}")]
    Failed(String),
}

/// A run in progress.
#[async_trait]
pub trait BackendRun: Send + fmt::Debug {
    /// The next event, or `None` once the run has ended.
    async fn next_event(&mut self) -> Option<BackendEvent>;
    /// Offers trusted user input after a turn boundary. Returns false when unsupported.
    async fn fold_in(&mut self, _message: &str) -> Result<bool, BackendError> {
        Ok(false)
    }

    /// Lets the run go on after a turn boundary with input of its own, such
    /// as telling the agent how to call a tool it misnamed (#993). Called
    /// only where the runner would fold in user input, never while the lane
    /// waits on a decision. Returns false when the run has nothing to add.
    async fn go_on(&mut self) -> Result<bool, BackendError> {
        Ok(false)
    }

    /// Halts the run on cancel or limit.
    async fn stop(&mut self) -> Result<(), BackendError>;
}

/// Drives one command-line agent: probe, run, events, ask, stop.
#[async_trait]
pub trait AgentBackend: Send + Sync + fmt::Debug {
    fn kind(&self) -> BackendKind;
    /// Installed skill names available on this machine. No paths or file contents cross the link.
    async fn installed_skills(
        &self,
        _cwd: Option<&std::path::Path>,
    ) -> Result<Vec<String>, BackendError> {
        Ok(Vec::new())
    }

    /// The directory of skills imported into this runner's space (#884), for
    /// a backend that lists them in [`Self::installed_skills`]. The provider
    /// does not load it itself, so a run is told where each one is.
    fn imported_skills(&self) -> Option<&std::path::Path> {
        None
    }

    /// Why this backend cannot load the skills imported into this runner's
    /// space, if it cannot (#906): it does not read them, or its CLI refused
    /// their folder on its last listing. The reason reads after the
    /// backend's name and says what to do.
    fn imported_skills_unsupported(&self) -> Option<String> {
        self.imported_skills()
            .is_none()
            .then(|| "does not load skills that Threadlane imports".to_owned())
    }

    /// Why an installed skill `name` cannot be used by a run, if it cannot. It reads as
    /// "<backend> skill \"name\" <reason>". The skill is then left out of [`Self::installed_skills`].
    async fn unusable_skill(&self, _name: &str) -> Option<String> {
        None
    }

    /// Resolve identifiers on the runner and ask the provider to use its own installed skills.
    /// A skill the runner cannot resolve is skipped; the returned warnings say which and why.
    async fn apply_skills(&self, request: &mut RunRequest) -> Result<Vec<String>, BackendError> {
        if request.skills.is_empty() {
            return Ok(Vec::new());
        }
        let prefix = match self.kind() {
            BackendKind::Claude => "/",
            BackendKind::Codex => "$",
            // Headless Antigravity runs use name-based activation with slash commands disabled.
            BackendKind::Antigravity => "",
            // OpenCode lists no installed skills yet, so no bound skill reaches here.
            BackendKind::Opencode => "",
        };
        let installed = match self.installed_skills(Some(&request.working_dir)).await {
            Ok(installed) => installed,
            Err(BackendError::NotInstalled) => return Err(BackendError::NotInstalled),
            // A listing that fails must not block the run: skip every bound skill instead.
            Err(error) => {
                return Ok(request
                    .skills
                    .iter()
                    .map(|name| {
                        format!(
                            "{} skill {name:?} was skipped for this run: the skill list could not be read ({error}).",
                            self.kind()
                        )
                    })
                    .collect());
            }
        };
        let mut personal = None;
        let mut mentions = Vec::new();
        let mut imported = Vec::new();
        let mut warnings = Vec::new();
        for name in &request.skills {
            let import = self
                .imported_skills()
                .and_then(|root| crate::skill_import::imported_file(root, name));
            if crate::model::SkillBinding::valid_name(name) && installed.contains(name) {
                if let Some(file) = import {
                    imported.push(format!("- {name}: {}", file.display()));
                    continue;
                }
                mentions.push(format!("{prefix}{name}"));
                continue;
            }
            if let Some(reason) = self.unusable_skill(name).await {
                warnings.push(format!(
                    "{} skill {name:?} was skipped for this run: it {reason}.",
                    self.kind()
                ));
                continue;
            }
            // Listed outside any repository, a personal skill the run directory drops is shadowed.
            if personal.is_none() {
                personal = Some(self.installed_skills(None).await.unwrap_or_default());
            }
            let reason = if personal
                .as_ref()
                .is_some_and(|skills| skills.contains(name))
            {
                "the repository has a skill with the same name as the personal one"
            } else if import.is_some() {
                "another skill has the same name as the imported one"
            } else {
                "it is not installed on this runner"
            };
            warnings.push(format!(
                "{} skill {name:?} was skipped for this run: {reason}.",
                self.kind()
            ));
        }
        if mentions.is_empty() && imported.is_empty() {
            return Ok(warnings);
        }
        if request.remove_builtin_tools {
            return Err(BackendError::Failed(format!(
                "{} profile skills require native tools, which are disabled for this run",
                self.kind()
            )));
        }
        // Never a leading slash command: Claude would pass the whole prompt as skill arguments.
        let mut skills = String::new();
        if !mentions.is_empty() {
            skills = format!(
                "Use these installed skills for this run: {}\n\n",
                mentions.join(" ")
            );
        }
        if !imported.is_empty() {
            skills.push_str(&format!(
                "Use these imported skills for this run. Read each SKILL.md before you start; \
                 paths in it are relative to its directory:\n{}\n\n",
                imported.join("\n")
            ));
        }
        request.prompt.insert_str(0, &skills);
        Ok(warnings)
    }

    async fn probe(&self) -> Result<Probe, BackendError>;
    /// The login's current plan usage, for backends that can read it. Never
    /// fails: a usage that cannot be read is empty.
    async fn usage(&self) -> Vec<UsageWindow> {
        Vec::new()
    }

    /// The models this backend can run here, as its CLI lists them.
    async fn list_models(&self) -> Result<Vec<ModelChoice>, BackendError> {
        Ok(Vec::new())
    }

    /// The newest published version of this backend's CLI (T-0890).
    /// `Ok(None)` when it is published nowhere this backend reads.
    async fn latest_cli_version(&self) -> Result<Option<String>, BackendError> {
        Ok(None)
    }

    /// Whether [`AgentBackend::update_cli`] can update this backend's CLI.
    fn can_update_cli(&self) -> bool {
        false
    }

    /// Runs the CLI's own update command. The hub calls it only when the
    /// owner asked for the update.
    async fn update_cli(&self) -> Result<(), BackendError> {
        Err(BackendError::Failed(
            "Threadlane cannot update this CLI; update it yourself".to_owned(),
        ))
    }
    /// Starts a new session or resumes `request.resume`.
    async fn run(&self, request: RunRequest) -> Result<Box<dyn BackendRun>, BackendError>;
    async fn ask(&self, request: AskRequest) -> Result<Json, BackendError>;
}

/// Puts `warnings` ahead of the run's own events, as [`BackendEvent::Warning`].
#[must_use]
pub fn with_warnings(warnings: Vec<String>, run: Box<dyn BackendRun>) -> Box<dyn BackendRun> {
    if warnings.is_empty() {
        return run;
    }
    Box::new(Warned {
        warnings: warnings.into_iter(),
        run,
    })
}

#[derive(Debug)]
struct Warned {
    warnings: std::vec::IntoIter<String>,
    run: Box<dyn BackendRun>,
}

#[async_trait]
impl BackendRun for Warned {
    async fn next_event(&mut self) -> Option<BackendEvent> {
        match self.warnings.next() {
            Some(message) => Some(BackendEvent::Warning { message }),
            None => self.run.next_event().await,
        }
    }

    async fn fold_in(&mut self, message: &str) -> Result<bool, BackendError> {
        self.run.fold_in(message).await
    }

    async fn go_on(&mut self) -> Result<bool, BackendError> {
        self.run.go_on().await
    }

    async fn stop(&mut self) -> Result<(), BackendError> {
        self.run.stop().await
    }
}

#[cfg(test)]
mod rejects_model_tests {
    #[test]
    fn an_effort_is_split_from_its_model() {
        assert_eq!(super::split_effort("opus#high"), ("opus", Some("high")));
        assert_eq!(super::split_effort("opus"), ("opus", None));
        assert_eq!(super::split_effort("opus#"), ("opus#", None));
    }

    #[test]
    fn known_model_refusals_are_recognised() {
        assert!(super::rejects_model(
            "The 'gpt-6.2-sol' model is not supported when using Codex with a ChatGPT account."
        ));
        assert!(!super::rejects_model("unexpected status 500"));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        GATED_DENY_RULES, HARD_DENY_RULES, TAINTED_DENY_RULES, deny_rules_for_mode,
        deny_rules_for_run,
    };
    use crate::model::Mode;

    #[test]
    fn thinking_is_journaled_as_a_bare_signal() {
        // The hub reads `{"type": "thinking"}` as the step "Thinking".
        let entry = serde_json::to_value(super::BackendEvent::Thinking).unwrap();
        assert_eq!(entry, serde_json::json!({ "type": "thinking" }));
        assert_eq!(
            serde_json::from_value::<super::BackendEvent>(entry).unwrap(),
            super::BackendEvent::Thinking
        );
        assert!(!super::BackendEvent::Thinking.is_terminal());
    }

    #[test]
    fn deny_rules_are_mode_and_taint_aware_and_keep_hard_gates() {
        let on_request = deny_rules_for_mode(Mode::OnRequest);
        let assisted = deny_rules_for_mode(Mode::Assisted);
        let autonomous = deny_rules_for_mode(Mode::Autonomous);
        let tainted_autonomous = deny_rules_for_run(Mode::Autonomous, true);

        assert_eq!(on_request, assisted);
        assert_eq!(
            autonomous,
            HARD_DENY_RULES
                .iter()
                .map(|r| (*r).to_owned())
                .collect::<Vec<_>>()
        );

        let is_denied = |rules: &[String], cmd: &str| rules.iter().any(|r| cmd.starts_with(r));

        // Hard-gated commands are denied in every mode, including untainted Autonomous.
        for cmd in [
            "git push origin threadlane/T-0001",
            "git push origin --force",
            "git push origin HEAD:main",
            "git push --all",
            "gh pr create --title x",
            "gh repo delete acme/app",
            "gh secret set TOKEN",
            "gh variable set VAR",
            "gh auth token",
            "pkill -9 node",
            "killall claude",
            "threadlane repo add foo",
        ] {
            assert!(is_denied(&on_request, cmd), "on_request: {cmd}");
            assert!(is_denied(&autonomous, cmd), "autonomous: {cmd}");
            assert!(
                is_denied(&tainted_autonomous, cmd),
                "tainted_autonomous: {cmd}"
            );
        }

        // Gated SharedHardToUndo commands are denied below Autonomous and on tainted runs.
        for cmd in GATED_DENY_RULES {
            assert!(is_denied(&on_request, cmd), "on_request: {cmd}");
            assert!(is_denied(&assisted, cmd), "assisted: {cmd}");
            assert!(!is_denied(&autonomous, cmd), "autonomous: {cmd}");
            assert!(
                is_denied(&tainted_autonomous, cmd),
                "tainted_autonomous: {cmd}"
            );
        }

        // Reversible gh writes are allowed in untainted runs, but denied when tainted.
        for cmd in TAINTED_DENY_RULES {
            assert!(!is_denied(&on_request, cmd), "on_request: {cmd}");
            assert!(!is_denied(&autonomous, cmd), "autonomous: {cmd}");
            assert!(
                is_denied(&tainted_autonomous, cmd),
                "tainted_autonomous: {cmd}"
            );
        }

        // Read-only gh commands are never denied.
        for cmd in ["gh issue list", "gh pr view 1", "gh repo view acme/app"] {
            assert!(!is_denied(&on_request, cmd), "on_request: {cmd}");
            assert!(!is_denied(&autonomous, cmd), "autonomous: {cmd}");
            assert!(
                !is_denied(&tainted_autonomous, cmd),
                "tainted_autonomous: {cmd}"
            );
        }
    }
}

#[cfg(test)]
mod usage_tests {
    use serde_json::json;

    use super::{UsageWindow, merge_usage};
    use crate::model::{BackendKind, ReportedUsage};
    use crate::time::Timestamp;

    fn window(used: u8) -> UsageWindow {
        UsageWindow {
            label: "5-hour".into(),
            used_percent: used,
            resets_at: None,
        }
    }

    fn probe(account: &str, usage: &[UsageWindow]) -> serde_json::Value {
        json!({"installed": true, "version": null, "logged_in": true,
               "account_label": account, "usage": usage})
    }

    #[test]
    fn a_fresh_reading_is_stamped_and_an_unreadable_one_keeps_its_old_time() {
        let earlier = Timestamp::from_millis(1_000);
        let now = Timestamp::from_millis(9_000);
        let previous = vec![
            ReportedUsage {
                backend: BackendKind::Claude,
                account_label: Some("me@claude".into()),
                windows: vec![window(10)],
                reported_at: earlier,
            },
            ReportedUsage {
                backend: BackendKind::Codex,
                account_label: Some("me@codex".into()),
                windows: vec![window(20)],
                reported_at: earlier,
            },
        ];
        let backends = json!({
            "claude": probe("me@claude", &[window(40)]),
            "codex": probe("me@codex", &[]),
        });
        let merged = merge_usage(&previous, &backends, now);
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].windows, vec![window(40)]);
        assert_eq!(merged[0].reported_at, now);
        assert_eq!(merged[1], previous[1], "codex keeps its earlier reading");
    }

    #[test]
    fn a_logged_out_missing_or_switched_backend_drops_its_reading() {
        let earlier = Timestamp::from_millis(1_000);
        let old = |backend| ReportedUsage {
            backend,
            account_label: Some("old".into()),
            windows: vec![window(5)],
            reported_at: earlier,
        };
        let previous = vec![
            old(BackendKind::Claude),
            old(BackendKind::Codex),
            old(BackendKind::Antigravity),
        ];
        let backends = json!({
            "claude": {"installed": true, "logged_in": false, "version": null,
                       "account_label": "old"},
            "antigravity": probe("new", &[]),
        });
        assert!(merge_usage(&previous, &backends, Timestamp::from_millis(2_000)).is_empty());
    }
}
