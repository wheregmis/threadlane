//! Drives the OpenCode 2 CLI (`opencode run --format json`) in its own private server.
mod run;

use async_trait::async_trait;
use serde_json::{Map, Value, json};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tempfile::TempDir;
use threadlane_core::{
    backend::{
        AgentBackend, AskRequest, BackendError, BackendRun, ModelChoice, NativeSession, Probe,
        RunRequest, with_warnings,
    },
    model::BackendKind,
};
use threadlane_mcp::{McpServer, SERVER_NAME};
use tokio::process::Command;

const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// The agent every run uses; its permissions come from the run.
const AGENT: &str = "threadlane-runner";

#[derive(Debug, Clone)]
pub struct OpencodeBackend {
    program: PathBuf,
}

/// The program OpenCode 2 installs as, and the backend's default.
pub const DEFAULT_PROGRAM: &str = "opencode2";
/// The name earlier OpenCode 2 installs used.
const OLD_PROGRAM: &str = "opencode";

impl OpencodeBackend {
    /// A backend running `program`, exactly as configured.
    #[must_use]
    pub fn new(program: PathBuf) -> Self {
        Self { program }
    }

    /// A backend running the default `opencode2`, or `opencode` when only
    /// that is on the `PATH`, as on machines that installed OpenCode 2 under
    /// the old name.
    #[must_use]
    pub fn with_default_program() -> Self {
        Self::new(default_program(std::env::var_os("PATH").as_deref()))
    }

    /// The program this backend runs.
    #[must_use]
    pub fn program(&self) -> &Path {
        &self.program
    }

    fn command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.kill_on_drop(true)
            .stdin(Stdio::null())
            .env("OPENCODE_DISABLE_AUTOUPDATE", "1");
        cmd
    }
}

/// `opencode2`, or `opencode` when `opencode2` is not on `path` and
/// `opencode` is.
fn default_program(path: Option<&std::ffi::OsStr>) -> PathBuf {
    let on_path = |name: &str| {
        path.is_some_and(|path| {
            std::env::split_paths(path).any(|dir| is_executable(&dir.join(name)))
        })
    };
    PathBuf::from(if !on_path(DEFAULT_PROGRAM) && on_path(OLD_PROGRAM) {
        OLD_PROGRAM
    } else {
        DEFAULT_PROGRAM
    })
}

#[cfg(unix)]
fn is_executable(file: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::metadata(file)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(file: &Path) -> bool {
    file.is_file()
}

fn failed(error: impl std::fmt::Display) -> BackendError {
    BackendError::Failed(error.to_string())
}

fn spawn_error(error: std::io::Error) -> BackendError {
    if error.kind() == std::io::ErrorKind::NotFound {
        BackendError::NotInstalled
    } else {
        failed(error)
    }
}

/// The run's private config: the agent, its permissions, the system's tools and the
/// appended instructions. Handed over in `OPENCODE_CONFIG_CONTENT`, which only a
/// `--standalone` server reads (the background service would not see it).
struct Profile {
    dir: TempDir,
    config: Value,
    _server: Option<McpServer>,
}

impl Profile {
    async fn create(request: Option<&RunRequest>) -> Result<Self, BackendError> {
        let mut builder = tempfile::Builder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(std::fs::Permissions::from_mode(0o700));
        }
        let dir = builder
            .prefix("threadlane-opencode-")
            .tempdir()
            .map_err(failed)?;
        let mut config = Map::new();
        let mut permission = Map::new();
        match request {
            Some(r) if !r.remove_builtin_tools => {
                let mut shell = Map::new();
                shell.insert("*".into(), "allow".into());
                for rule in &r.deny_rules {
                    shell.insert(format!("{rule}*"), "deny".into());
                }
                permission.insert("*".into(), "allow".into());
                permission.insert("bash".into(), shell.into());
            }
            _ => {
                permission.insert("*".into(), "deny".into());
            }
        }
        let mut server = None;
        if let Some(r) = request {
            if !r.appended_instructions.is_empty() {
                let path = dir.path().join("instructions.md");
                std::fs::write(&path, &r.appended_instructions).map_err(failed)?;
                config.insert("instructions".into(), json!([path]));
            }
            if let Some(endpoint) = &r.tools {
                let mcp = McpServer::start(endpoint.clone()).await.map_err(failed)?;
                config.insert(
                    "mcp".into(),
                    json!({SERVER_NAME: {
                        "type": "remote",
                        "url": mcp.url(),
                        "headers": {"Authorization": format!("Bearer {}", mcp.token())},
                        "enabled": true,
                        // Plain tool calls, so each one reaches the hub under its own name.
                        "codemode": false
                    }}),
                );
                permission.insert(format!("{SERVER_NAME}_*"), "allow".into());
                server = Some(mcp);
            }
        }
        config.insert(
            "agent".into(),
            json!({AGENT: {"mode": "primary", "description": "Threadlane run", "permission": permission}}),
        );
        Ok(Self {
            dir,
            config: config.into(),
            _server: server,
        })
    }

    fn configure(&self, cmd: &mut Command, work: &Path, model: Option<&str>) {
        // OpenCode takes its project folder from $PWD, not the process working directory.
        cmd.current_dir(work)
            .env("PWD", work)
            .env("OPENCODE_CONFIG_CONTENT", self.config.to_string())
            .args([
                "run",
                "--standalone",
                "--format",
                "json",
                "--auto",
                "--agent",
                AGENT,
            ]);
        if let Some(model) = model {
            cmd.arg("--model").arg(model);
        }
    }
}

/// OpenCode creates a session for an unknown `--session` id, so check it exists first.
async fn session_exists(
    backend: &OpencodeBackend,
    work: &Path,
    id: &str,
) -> Result<bool, BackendError> {
    let output = backend
        .command()
        .current_dir(work)
        .env("PWD", work)
        .args(["session", "export", "--standalone", id])
        .stdout(Stdio::null())
        .output();
    let output = tokio::time::timeout(PROBE_TIMEOUT, output)
        .await
        .map_err(|_| BackendError::Timeout)?
        .map_err(spawn_error)?;
    if output.status.success() {
        return Ok(true);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stderr.contains("Session not found") {
        Ok(false)
    } else {
        Err(failed(format!(
            "opencode session export failed: {}",
            stderr.trim()
        )))
    }
}

/// The JSON value in a model's reply, tolerating a code fence around it.
fn json_answer(text: &str) -> Option<Value> {
    let text = text.trim();
    let text = text
        .strip_prefix("```json")
        .or_else(|| text.strip_prefix("```"))
        .and_then(|rest| rest.strip_suffix("```"))
        .unwrap_or(text);
    serde_json::from_str(text.trim()).ok()
}

/// The major version in `opencode --version` output such as "opencode v2.4.1".
fn major_version(version: &str) -> Option<u32> {
    let word = version.split_whitespace().last()?;
    word.trim_start_matches('v').split('.').next()?.parse().ok()
}

#[async_trait]
impl AgentBackend for OpencodeBackend {
    fn kind(&self) -> BackendKind {
        BackendKind::Opencode
    }

    async fn probe(&self) -> Result<Probe, BackendError> {
        let probe = async {
            let mut report = Probe {
                installed: false,
                version: None,
                logged_in: false,
                account_label: None,
                usage: Vec::new(),
            };
            let dir = tempfile::tempdir().map_err(failed)?;
            let output = match self
                .command()
                .current_dir(dir.path())
                .arg("--version")
                .output()
                .await
            {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(report),
                other => other.map_err(failed)?,
            };
            if !output.status.success() {
                return Err(failed(format!(
                    "{} --version failed",
                    self.program.display()
                )));
            }
            let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
            if major_version(&version).is_none_or(|major| major < 2) {
                return Err(failed(format!(
                    "Threadlane needs OpenCode 2 or later, found {version:?}"
                )));
            }
            report.installed = true;
            report.version = Some(version);
            // Any listed model means a provider is usable (OpenCode's free models need no sign-in).
            let models = self
                .command()
                .current_dir(dir.path())
                .arg("models")
                .output()
                .await
                .map_err(failed)?;
            report.logged_in = models.status.success() && !models.stdout.trim_ascii().is_empty();
            Ok(report)
        };
        tokio::time::timeout(PROBE_TIMEOUT, probe)
            .await
            .map_err(|_| BackendError::Timeout)?
    }

    // shortcut: `opencode models` names no variants, so efforts stay empty; read the
    // server's model.list when it reports them outside a long-lived service.
    async fn list_models(&self) -> Result<Vec<ModelChoice>, BackendError> {
        let dir = tempfile::tempdir().map_err(failed)?;
        let output = self
            .command()
            .current_dir(dir.path())
            .arg("models")
            .output();
        let output = tokio::time::timeout(PROBE_TIMEOUT, output)
            .await
            .map_err(|_| BackendError::Timeout)?
            .map_err(spawn_error)?;
        if !output.status.success() {
            return Err(failed("opencode models failed"));
        }
        Ok(String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .filter(|id| id.contains('/') && !id.contains(char::is_whitespace))
            .map(|id| ModelChoice {
                id: id.to_owned(),
                name: id.to_owned(),
                efforts: Vec::new(),
            })
            .collect())
    }

    async fn run(&self, mut request: RunRequest) -> Result<Box<dyn BackendRun>, BackendError> {
        let warnings = self.apply_skills(&mut request).await?;
        if let NativeSession::Resume { id } = &request.session
            && !session_exists(self, &request.working_dir, id).await?
        {
            return Ok(Box::new(run::Missing(false)));
        }
        let profile = Profile::create(Some(&request)).await?;
        let mut cmd = self.command();
        profile.configure(&mut cmd, &request.working_dir, request.model.as_deref());
        if let NativeSession::Resume { id } = &request.session {
            cmd.arg("--session").arg(id);
        }
        for (index, image) in request.images.iter().enumerate() {
            // A generated name: an attachment name is display text and may hold a path.
            let (_, extension) = image
                .format()
                .ok_or_else(|| failed("unsupported chat image"))?;
            let path = profile.dir.path().join(format!("{index}.{extension}"));
            std::fs::write(&path, image.bytes()).map_err(failed)?;
            cmd.arg("--file").arg(path);
        }
        cmd.arg("--").arg(&request.prompt);
        Ok(with_warnings(
            warnings,
            Box::new(run::Run::start(cmd, profile)?),
        ))
    }

    async fn ask(&self, request: AskRequest) -> Result<Value, BackendError> {
        let profile = Profile::create(None).await?;
        let mut cmd = self.command();
        profile.configure(&mut cmd, profile.dir.path(), request.model.as_deref());
        cmd.arg("--").arg(format!(
            "{}\n\nReply with only a JSON value that matches this JSON Schema, with no other text:\n{}",
            request.question, request.answer_schema
        ));
        let mut run = run::Run::start(cmd, profile)?;
        let finished = tokio::time::timeout(request.timeout, run.final_text())
            .await
            .map_err(|_| BackendError::Timeout)??;
        finished
            .as_deref()
            .and_then(json_answer)
            .ok_or_else(|| failed("opencode returned no JSON answer"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fenced_or_bare_answer_is_read_as_json() {
        assert_eq!(json_answer("{\"ok\":true}"), Some(json!({"ok":true})));
        assert_eq!(
            json_answer("```json\n{\"ok\":true}\n```"),
            Some(json!({"ok":true}))
        );
        assert_eq!(json_answer("sure: {\"ok\":true}"), None);
    }

    #[cfg(unix)]
    #[test]
    fn the_default_program_falls_back_to_the_old_name() {
        let with_new = tempfile::tempdir().unwrap();
        let with_old = tempfile::tempdir().unwrap();
        for (dir, name) in [(&with_new, DEFAULT_PROGRAM), (&with_old, OLD_PROGRAM)] {
            threadlane_testkit::script::write_executable(&dir.path().join(name), "#!/bin/sh\n");
        }
        let path =
            |dirs: &[&TempDir]| std::env::join_paths(dirs.iter().map(|dir| dir.path())).unwrap();
        let default = PathBuf::from(DEFAULT_PROGRAM);
        // Only the old name installed: use it.
        assert_eq!(
            default_program(Some(&path(&[&with_old]))),
            PathBuf::from(OLD_PROGRAM)
        );
        // opencode2 installed, alone or beside the old name: keep it.
        assert_eq!(default_program(Some(&path(&[&with_new]))), default);
        assert_eq!(
            default_program(Some(&path(&[&with_old, &with_new]))),
            default
        );
        // Neither installed: keep the default, so the probe reports it missing.
        assert_eq!(default_program(Some(&path(&[]))), default);
        assert_eq!(default_program(None), default);
    }

    #[test]
    fn a_configured_program_is_run_as_given() {
        // Even the default's own name, set on purpose, is never swapped.
        for program in [DEFAULT_PROGRAM, "/opt/opencode/bin/opencode2"] {
            assert_eq!(
                OpencodeBackend::new(program.into()).program(),
                Path::new(program)
            );
        }
    }

    #[test]
    fn only_opencode_2_is_accepted() {
        assert_eq!(major_version("opencode v2.4.1"), Some(2));
        assert_eq!(major_version("1.19.5"), Some(1));
        assert_eq!(major_version("garbage"), None);
    }
}
