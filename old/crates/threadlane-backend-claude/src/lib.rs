//! Drives the Claude command-line agent (Plan.md §5.7).
//!
//! See `docs/milestone-1.md` §5. [`ClaudeBackend`] runs `claude -p` with the
//! stream-json output format, serves the run's tools to it through a
//! [`threadlane_mcp::McpServer`], and maps its output to
//! [`BackendEvent`](threadlane_core::backend::BackendEvent)s.

mod run;
mod stream;
mod usage;

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use async_trait::async_trait;
use serde_json::{Value as Json, json};
use threadlane_core::backend::{
    AgentBackend, AskRequest, BackendError, BackendRun, ModelChoice, Probe, RunRequest,
    with_warnings,
};
use threadlane_core::model::BackendKind;
use threadlane_mcp::{McpServer, SERVER_NAME};
use tokio::process::Command;

use crate::run::{ClaudeRun, Launch};

/// How long `claude --version` and `claude auth status` may take.
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Where and how to run Claude.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeConfig {
    /// The `claude` executable: a path, or a name looked up on `PATH`.
    pub program: PathBuf,
    /// Sets `CLAUDE_CONFIG_DIR`, so this membership uses a separate login
    /// (Plan.md §9.3). `None` uses the machine's ordinary login.
    pub config_dir: Option<PathBuf>,
    /// The skills imported into this runner's space (#884), listed beside
    /// the personal ones.
    pub imported_skills: Option<PathBuf>,
}

impl Default for ClaudeConfig {
    fn default() -> Self {
        Self {
            program: PathBuf::from("claude"),
            config_dir: None,
            imported_skills: None,
        }
    }
}

/// The Claude command-line agent as an [`AgentBackend`].
#[derive(Debug, Clone)]
pub struct ClaudeBackend {
    config: ClaudeConfig,
}

impl ClaudeBackend {
    /// A backend that runs `config.program`.
    #[must_use]
    pub fn new(config: ClaudeConfig) -> Self {
        Self { config }
    }

    fn command(&self) -> Command {
        let mut command = Command::new(&self.config.program);
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(dir) = &self.config.config_dir {
            command.env("CLAUDE_CONFIG_DIR", dir);
        }
        command
    }

    /// Runs `claude <args>` to completion and returns its output.
    async fn output(&self, args: &[&str]) -> Result<std::process::Output, ProbeError> {
        let mut command = self.command();
        command.args(args);
        match tokio::time::timeout(PROBE_TIMEOUT, command.output()).await {
            Err(_) => Err(ProbeError::Timeout),
            Ok(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(ProbeError::NotInstalled)
            }
            Ok(Err(error)) => Err(ProbeError::Io(error)),
            Ok(Ok(output)) => Ok(output),
        }
    }
}

impl ClaudeBackend {
    /// Personal skills: `skills` under the configured Claude home.
    fn skills_dir(&self) -> Option<PathBuf> {
        self.config
            .config_dir
            .clone()
            .or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from))
            .or_else(|| std::env::home_dir().map(|dir| dir.join(".claude")))
            .map(|dir| dir.join("skills"))
    }
}

/// Whether the SKILL.md frontmatter sets `disable-model-invocation: true`, which keeps
/// Claude's Skill tool from starting it. Reads only that one key.
/// How much of a SKILL.md is read for its frontmatter.
const FRONTMATTER_BYTES: u64 = 64 * 1024;

fn model_invocation_disabled(file: &Path) -> bool {
    use std::io::Read as _;
    let mut head = Vec::new();
    std::fs::File::open(file)
        .and_then(|f| f.take(FRONTMATTER_BYTES).read_to_end(&mut head))
        .is_ok_and(|_| frontmatter_disables_model_invocation(&String::from_utf8_lossy(&head)))
}

/// The personal skill directories under `root` with a usable SKILL.md, sorted.
fn personal_skills(root: &Path) -> Result<Vec<String>, BackendError> {
    let mut names = Vec::new();
    let entries = match std::fs::read_dir(root) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(BackendError::Failed(format!(
                "cannot list personal skills: {e}"
            )));
        }
    };
    for entry in entries {
        let entry = entry.map_err(|e| BackendError::Failed(e.to_string()))?;
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if !threadlane_core::model::SkillBinding::valid_name(&name) {
            continue;
        }
        let file = entry.path().join("SKILL.md");
        match std::fs::metadata(&file) {
            Ok(meta) if meta.is_file() => {
                if !model_invocation_disabled(&file) {
                    names.push(name);
                }
            }
            Ok(_) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
                ) => {}
            Err(e) => {
                return Err(BackendError::Failed(format!(
                    "cannot read personal skill {name}: {e}"
                )));
            }
        }
    }
    names.sort();
    Ok(names)
}

// shortcut: a top-level `key: value` line, not full YAML; switch to a YAML parser if skills use block forms.
fn frontmatter_disables_model_invocation(text: &str) -> bool {
    let mut lines = text.lines();
    if lines.next().map(str::trim_end) != Some("---") {
        return false;
    }
    lines
        .take_while(|line| line.trim_end() != "---")
        .filter_map(|line| line.split_once(':'))
        .any(|(key, value)| {
            let unquote = |text: &str| text.trim().trim_matches(['"', '\'']).to_owned();
            let value = value.split(" #").next().unwrap_or_default();
            !key.starts_with(char::is_whitespace)
                && unquote(key) == "disable-model-invocation"
                && matches!(unquote(value).as_str(), "true" | "True" | "TRUE")
        })
}

impl Default for ClaudeBackend {
    fn default() -> Self {
        Self::new(ClaudeConfig::default())
    }
}

enum ProbeError {
    NotInstalled,
    Timeout,
    Io(std::io::Error),
}

/// The newest release of `package` in the npm registry, where this CLI is
/// published (T-0890). The read blocks, so it runs off the async threads.
async fn npm_latest(package: &'static str) -> Result<Option<String>, BackendError> {
    use threadlane_core::cli_update::{LATEST_TIMEOUT, npm_latest_url, npm_latest_version};
    tokio::task::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .timeout_global(Some(LATEST_TIMEOUT))
            .build()
            .into();
        let body = agent
            .get(&npm_latest_url(package))
            .call()
            .map_err(|error| BackendError::Failed(format!("npm registry: {error}")))?
            .body_mut()
            .with_config()
            .limit(256 * 1024)
            .read_to_string()
            .map_err(|error| BackendError::Failed(format!("npm registry: {error}")))?;
        Ok(npm_latest_version(&body))
    })
    .await
    .map_err(|error| BackendError::Failed(format!("npm registry: {error}")))?
}

#[async_trait]
impl AgentBackend for ClaudeBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Claude
    }

    async fn installed_skills(&self, _cwd: Option<&Path>) -> Result<Vec<String>, BackendError> {
        let (personal, imported) = (self.skills_dir(), self.config.imported_skills.clone());
        // Directory and file reads block: keep them off the async threads.
        tokio::task::spawn_blocking(move || {
            let list = |root: Option<PathBuf>| root.map_or(Ok(Vec::new()), |r| personal_skills(&r));
            let (mut names, imported) = (list(personal)?, list(imported)?);
            // A name both have is ambiguous, so neither is offered.
            let (shared, imported): (Vec<_>, Vec<_>) =
                imported.into_iter().partition(|name| names.contains(name));
            names.retain(|name| !shared.contains(name));
            names.extend(imported);
            names.sort();
            Ok(names)
        })
        .await
        .map_err(|e| BackendError::Failed(format!("cannot list personal skills: {e}")))?
    }

    fn imported_skills(&self) -> Option<&Path> {
        self.config.imported_skills.as_deref()
    }

    async fn unusable_skill(&self, name: &str) -> Option<String> {
        let file = self.skills_dir()?.join(name).join("SKILL.md");
        (threadlane_core::model::SkillBinding::valid_name(name) && model_invocation_disabled(&file))
            .then(|| {
                "sets disable-model-invocation and can only be started by slash command; \
                 remove that line from its SKILL.md or unbind it"
                    .to_owned()
            })
    }

    async fn latest_cli_version(&self) -> Result<Option<String>, BackendError> {
        npm_latest("@anthropic-ai/claude-code").await
    }

    fn can_update_cli(&self) -> bool {
        true
    }

    async fn update_cli(&self) -> Result<(), BackendError> {
        let mut command = Command::new(&self.config.program);
        command.arg("update");
        if let Some(dir) = &self.config.config_dir {
            command.env("CLAUDE_CONFIG_DIR", dir);
        }
        threadlane_core::cli_update::run_update(command, "claude update").await
    }

    async fn probe(&self) -> Result<Probe, BackendError> {
        let failed = |what: &str, error: ProbeError| match error {
            ProbeError::NotInstalled => BackendError::NotInstalled,
            ProbeError::Timeout => BackendError::Timeout,
            ProbeError::Io(error) => BackendError::Failed(format!("{what}: {error}")),
        };
        let version = match self.output(&["--version"]).await {
            Ok(output) if output.status.success() => output,
            Ok(output) => {
                return Err(BackendError::Failed(format!(
                    "claude --version failed ({}): {}",
                    output.status,
                    String::from_utf8_lossy(&output.stderr).trim()
                )));
            }
            Err(ProbeError::NotInstalled) => {
                return Ok(Probe {
                    installed: false,
                    version: None,
                    logged_in: false,
                    account_label: None,
                    usage: Vec::new(),
                });
            }
            Err(error) => return Err(failed("claude --version", error)),
        };
        let version = String::from_utf8_lossy(&version.stdout)
            .split_whitespace()
            .next()
            .map(str::to_owned);

        let auth = self
            .output(&["auth", "status"])
            .await
            .map_err(|error| failed("claude auth status", error))?;
        let logged_in = match serde_json::from_slice::<Json>(&auth.stdout) {
            Ok(status) => status.get("loggedIn").and_then(Json::as_bool) == Some(true),
            // Logged out may be reported only through the exit status.
            Err(_) if !auth.status.success() => false,
            Err(error) => {
                return Err(BackendError::Failed(format!(
                    "claude auth status printed something other than JSON: {error}"
                )));
            }
        };
        Ok(Probe {
            installed: true,
            version,
            logged_in,
            account_label: None,
            usage: Vec::new(),
        })
    }

    async fn list_models(&self) -> Result<Vec<ModelChoice>, BackendError> {
        use tokio::io::{AsyncBufReadExt as _, AsyncWriteExt as _};
        let mut command = self.command();
        command.stdin(Stdio::piped()).args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
        ]);
        let mut child = command.spawn().map_err(|error| {
            if error.kind() == std::io::ErrorKind::NotFound {
                BackendError::NotInstalled
            } else {
                BackendError::Failed(format!("could not start claude: {error}"))
            }
        })?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(BackendError::Failed("claude has no pipes".to_owned()));
        };
        // The initialize reply lists the models with their efforts; no turn is started.
        let reply = async {
            stdin
                .write_all(
                    b"{\"type\":\"control_request\",\"request_id\":\"models\",\"request\":{\"subtype\":\"initialize\"}}\n",
                )
                .await?;
            let mut lines = tokio::io::BufReader::new(stdout).lines();
            while let Some(line) = lines.next_line().await? {
                if let Ok(message) = serde_json::from_str::<Json>(&line)
                    && message["type"] == "control_response"
                {
                    return Ok(Some(message));
                }
            }
            Ok::<_, std::io::Error>(None)
        };
        let reply = tokio::time::timeout(PROBE_TIMEOUT, reply)
            .await
            .map_err(|_| BackendError::Timeout)?
            .map_err(|error| BackendError::Failed(format!("claude models: {error}")))?
            .ok_or_else(|| {
                BackendError::Failed("claude exited before listing models".to_owned())
            })?;
        drop(child);
        Ok(models(&reply))
    }

    async fn run(&self, mut request: RunRequest) -> Result<Box<dyn BackendRun>, BackendError> {
        // Imported skills are read by path, so only personal ones need the user's settings.
        let user_settings = request.skills.iter().any(|name| {
            self.imported_skills()
                .and_then(|root| threadlane_core::skill_import::imported_file(root, name))
                .is_none()
        });
        let warnings = self.apply_skills(&mut request).await?;
        if !request.working_dir.is_dir() {
            return Err(BackendError::Failed(format!(
                "working directory {} does not exist",
                request.working_dir.display()
            )));
        }
        let system_tools: Vec<String> = request
            .tools
            .as_ref()
            .map(|endpoint| {
                endpoint
                    .definitions()
                    .into_iter()
                    .map(|tool| tool.name)
                    .collect()
            })
            .unwrap_or_default();
        if !system_tools.is_empty() {
            request
                .appended_instructions
                .push_str(&tool_names_note(&system_tools));
        }
        let (server, config_dir, mcp_config) = match request.tools {
            Some(endpoint) => {
                let server = McpServer::start(endpoint).await.map_err(|error| {
                    BackendError::Failed(format!("could not start the tool server: {error}"))
                })?;
                let dir = tempfile::Builder::new()
                    .prefix("threadlane-claude-")
                    .tempdir()
                    .map_err(|error| {
                        BackendError::Failed(format!("could not create a temp directory: {error}"))
                    })?;
                let path = dir.path().join("mcp.json");
                write_private(&path, &mcp_config(&server))
                    .await
                    .map_err(|error| {
                        BackendError::Failed(format!("could not write the MCP config: {error}"))
                    })?;
                (Some(server), Some(dir), Some(path))
            }
            None => (None, None, None),
        };
        let launch = Launch {
            program: self.config.program.clone(),
            config_dir: self.config.config_dir.clone(),
            working_dir: request.working_dir,
            prompt: request.prompt,
            images: request.images,
            model: request.model,
            appended_instructions: request.appended_instructions,
            mcp_config,
            remove_builtin_tools: request.remove_builtin_tools,
            deny_rules: request.deny_rules,
            max_turns: request.max_turns,
            user_settings,
            single_use: request.single_use,
            stream_text: request.stream_text,
            system_tools,
        };
        match ClaudeRun::start(launch, request.session, server, config_dir) {
            Ok(run) => Ok(with_warnings(warnings, Box::new(run))),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(BackendError::NotInstalled)
            }
            Err(error) => Err(BackendError::Failed(format!(
                "could not start claude: {error}"
            ))),
        }
    }

    async fn usage(&self) -> Vec<threadlane_core::backend::UsageWindow> {
        usage::read(self.config.config_dir.as_deref()).await
    }

    async fn ask(&self, request: AskRequest) -> Result<Json, BackendError> {
        let dir = tempfile::tempdir().map_err(|e| BackendError::Failed(e.to_string()))?;
        let mut command = self.command();
        command
            .current_dir(dir.path())
            .env("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1")
            .args([
                "-p",
                "--output-format",
                "json",
                "--tools",
                "",
                "--strict-mcp-config",
                "--no-session-persistence",
                "--setting-sources",
                "",
                "--json-schema",
            ])
            .arg(request.answer_schema.to_string());
        if let Some(model) = &request.model {
            let (model, effort) = threadlane_core::backend::split_effort(model);
            command.arg("--model").arg(model);
            if let Some(effort) = effort {
                command.arg("--effort").arg(effort);
            }
        }
        command.arg("--").arg(request.question);
        let output = tokio::time::timeout(request.timeout, command.output())
            .await
            .map_err(|_| BackendError::Timeout)?
            .map_err(|e| {
                if e.kind() == std::io::ErrorKind::NotFound {
                    BackendError::NotInstalled
                } else {
                    BackendError::Failed(e.to_string())
                }
            })?;
        let result: Json = serde_json::from_slice(&output.stdout)
            .map_err(|e| BackendError::Failed(format!("invalid Claude result: {e}")))?;
        if result["type"] != "result" {
            return Err(BackendError::Failed("missing Claude result".into()));
        }
        match stream::StreamParser::new(false).result(
            result
                .as_object()
                .ok_or_else(|| BackendError::Failed("invalid result".into()))?,
        ) {
            threadlane_core::backend::BackendEvent::UsageLimit { resets_at } => {
                Err(BackendError::UsageLimit { resets_at })
            }
            threadlane_core::backend::BackendEvent::Finished { .. } if output.status.success() => {
                result
                    .get("structured_output")
                    .cloned()
                    .ok_or_else(|| BackendError::Failed("missing structured answer".into()))
            }
            _ => Err(BackendError::Failed(
                "Claude could not answer the question".into(),
            )),
        }
    }
}

/// Tells a run how claude names the system's tools (#993). Instructions
/// and messages name them bare (`github_cli`), and an agent that calls the
/// bare name is refused with "No such tool available", which it read as
/// the tool being withheld. The examples are tools this run is served.
fn tool_names_note(system_tools: &[String]) -> String {
    let prefix = format!("mcp__{SERVER_NAME}__");
    let preferred = ["github_cli", "memory_view", "send_message"];
    let mut examples: Vec<&str> = preferred
        .iter()
        .copied()
        .filter(|name| system_tools.iter().any(|tool| tool == name))
        .collect();
    examples.extend(
        system_tools
            .iter()
            .map(String::as_str)
            .filter(|name| !preferred.contains(name)),
    );
    let examples = examples
        .iter()
        .take(2)
        .map(|name| format!("{name} is {prefix}{name}"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "\n\nThe system's tools come from the MCP server \"{SERVER_NAME}\": call each by its full name, \
         {prefix} followed by the name instructions and messages use ({examples}). \
         \"No such tool available\" for a bare name means the prefix was left out, not that the tool is withheld; \
         for a full name it means this run is not offered that tool."
    )
}

fn mcp_config(server: &McpServer) -> String {
    json!({
        "mcpServers": {
            SERVER_NAME: {
                "type": "http",
                "url": server.url(),
                "headers": {"Authorization": format!("Bearer {}", server.token())},
            }
        }
    })
    .to_string()
}

/// Writes a file only the current user can read: it holds the bearer token.
async fn write_private(path: &Path, contents: &str) -> std::io::Result<()> {
    use tokio::io::AsyncWriteExt;

    let mut options = tokio::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut file = options.open(path).await?;
    file.write_all(contents.as_bytes()).await?;
    file.flush().await
}

/// The models in Claude's initialize reply, except its "default" alias.
fn models(reply: &Json) -> Vec<ModelChoice> {
    reply["response"]["response"]["models"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|model| model["value"] != "default")
        .filter_map(|model| {
            let id = model["value"].as_str()?;
            Some(ModelChoice {
                id: id.to_owned(),
                name: model["displayName"].as_str().unwrap_or(id).to_owned(),
                efforts: model["supportedEffortLevels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|effort| effort.as_str().map(str::to_owned))
                    .collect(),
            })
        })
        .collect()
}

#[cfg(test)]
mod frontmatter_tests {
    use super::frontmatter_disables_model_invocation as disables;

    #[test]
    fn reads_the_flag_in_its_yaml_spellings() {
        for text in [
            "---\ndisable-model-invocation: true\n---",
            "---\ndisable-model-invocation: true # manual only\n---",
            "---\n\"disable-model-invocation\": True\n---",
            "---\r\n'disable-model-invocation':TRUE\r\n---\r\n",
        ] {
            assert!(disables(text), "{text:?}");
        }
        for text in [
            "---\ndisable-model-invocation: false\n---",
            "---\nname: x\n---\ndisable-model-invocation: true",
            "disable-model-invocation: true",
            "---\n  disable-model-invocation: true\n---",
        ] {
            assert!(!disables(text), "{text:?}");
        }
    }
}

#[cfg(test)]
mod model_tests {
    /// Reads the real npm registry; run by hand with `--ignored`.
    #[tokio::test]
    #[ignore = "reads the npm registry over the network"]
    async fn the_newest_release_is_read_from_npm() {
        let latest = super::npm_latest("@anthropic-ai/claude-code")
            .await
            .unwrap();
        let latest = latest.expect("npm lists a version");
        assert!(
            threadlane_core::cli_update::is_newer_version("2.0.0", &latest),
            "{latest}"
        );
    }

    #[test]
    fn initialize_models_keep_their_efforts_without_the_default_alias() {
        let models = super::models(
            &serde_json::json!({"type": "control_response", "response": {
            "response": {"models": [
                {"value": "default", "displayName": "Default"},
                {"value": "opus", "displayName": "Opus 5.5", "supportedEffortLevels": ["low", "max"]},
                {"value": "claude-haiku-4-5-20251001", "displayName": "Haiku 4.5"}
            ]}}}),
        );
        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "opus");
        assert_eq!(models[0].efforts, ["low", "max"]);
        assert!(models[1].efforts.is_empty());
    }

    /// T-0889: the list is whatever the installed CLI reports, with no
    /// static list or alias filter in between. Claude Code 2.1.357 moved the
    /// `opus` and `sonnet` aliases to 5.6 and added pinned 5.5 ids; 2.1.325
    /// still named 5.5, so a sync on that CLI could never show 5.6.
    #[test]
    fn a_newer_cli_lists_its_new_models_and_the_pinned_ids_they_replace() {
        let entry =
            |value: &str, name: &str| serde_json::json!({"value": value, "displayName": name});
        let reply = serde_json::json!({"type": "control_response", "response": {"response": {
            "models": [
                entry("default", "Default (recommended)"),
                entry("opus", "Opus 5.6"),
                entry("claude-opus-5-5", "Opus 5.5"),
                entry("fable", "Fable 5.2"),
                entry("sonnet", "Sonnet 5.6"),
                entry("claude-sonnet-5-5", "Sonnet 5.5"),
                entry("haiku", "Haiku 5.5"),
                entry("claude-opus-4-6", "Opus 4.6"),
            ]
        }}});
        let listed = super::models(&reply)
            .into_iter()
            .map(|model| (model.id, model.name))
            .collect::<Vec<_>>();
        let expected = [
            ("opus", "Opus 5.6"),
            ("claude-opus-5-5", "Opus 5.5"),
            ("fable", "Fable 5.2"),
            ("sonnet", "Sonnet 5.6"),
            ("claude-sonnet-5-5", "Sonnet 5.5"),
            ("haiku", "Haiku 5.5"),
            ("claude-opus-4-6", "Opus 4.6"),
        ]
        .map(|(id, name)| (id.to_owned(), name.to_owned()));
        assert_eq!(listed, expected);
    }
}

#[cfg(test)]
mod tests {
    use super::tool_names_note;

    #[test]
    fn the_tool_names_note_gives_examples_from_the_tools_this_run_has() {
        let note = tool_names_note(&["list_tasks".to_owned(), "github_cli".to_owned()]);
        assert!(
            note.contains("(github_cli is mcp__threadlane__github_cli, list_tasks is mcp__threadlane__list_tasks)"),
            "{note}"
        );
        assert!(!note.contains("memory_view"), "{note}");
        assert!(
            note.contains("for a full name it means this run is not offered that tool"),
            "{note}"
        );
    }
}
