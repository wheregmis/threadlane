//! One `codex exec --json` process and the events read from it.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::fmt;
use std::io;
use std::mem;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use tempfile::TempDir;
use threadlane_core::backend::{BackendError, BackendEvent, BackendRun, NativeSession};
pub use threadlane_core::codex_policy::RULES_FILE;
use threadlane_core::codex_policy::{RULE_SUFFIX, is_generated_rules};
use threadlane_core::time::{Clock, Timestamp};
use threadlane_mcp::{McpServer, SERVER_NAME};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdout, Command};
use tokio::task::JoinHandle;

use crate::stream::StreamParser;

/// The variable that carries the tool server's bearer token to codex, which
/// reads it through `bearer_token_env_var`. Codex leaves variables whose
/// names contain `TOKEN` out of the shells it runs by default.
pub(crate) const TOKEN_ENV: &str = "THREADLANE_MCP_TOKEN";

/// How much of stderr is kept for error messages.
const STDERR_TAIL_BYTES: usize = 8 * 1024;
/// How long codex may take to exit after its turn ended.
const EXIT_AFTER_TURN: Duration = Duration::from_secs(10);
/// How long codex may take to exit after closing stdout.
const EXIT_AFTER_EOF: Duration = Duration::from_secs(10);
/// How long to wait for a killed process to be reaped.
const KILL_WAIT: Duration = Duration::from_secs(5);
/// How long to wait for the rest of stderr once the process has exited.
const STDERR_DRAIN: Duration = Duration::from_secs(1);

/// Everything needed to spawn codex for a run.
pub(crate) struct Launch {
    pub(crate) program: PathBuf,
    pub(crate) home: Option<PathBuf>,
    pub(crate) working_dir: PathBuf,
    pub(crate) prompt: String,
    pub(crate) images: Vec<PathBuf>,
    pub(crate) model: Option<String>,
    pub(crate) appended_instructions: String,
    /// The tool server's URL; its token goes in [`TOKEN_ENV`].
    pub(crate) mcp_url: Option<String>,
    /// A read-only sandbox with web search off, instead of full access.
    pub(crate) read_only: bool,
    /// Trust the working directory, so codex loads [`RULES_FILE`].
    pub(crate) trusted: bool,
    pub(crate) output_schema: Option<PathBuf>,
    /// Keep no session on disk (one-shot questions).
    pub(crate) ephemeral: bool,
}

impl Launch {
    /// The command line, without the program.
    pub(crate) fn args(&self, session: &NativeSession) -> Vec<OsString> {
        let mut args: Vec<String> = vec!["exec".into()];
        if let NativeSession::Resume { .. } = session {
            args.push("resume".into());
        }
        args.extend(["--json".into(), "--skip-git-repo-check".into()]);
        let sandbox = if self.read_only {
            "read-only"
        } else {
            "danger-full-access"
        };
        let mut config = vec![
            format!("sandbox_mode={}", toml_string(sandbox)),
            "approval_policy=\"never\"".to_owned(),
        ];
        if self.read_only {
            config.push("web_search=\"disabled\"".to_owned());
        }
        if !self.appended_instructions.is_empty() {
            config.push(format!(
                "developer_instructions={}",
                toml_string(&self.appended_instructions)
            ));
        }
        if let Some(url) = &self.mcp_url {
            let server = format!("mcp_servers.{SERVER_NAME}");
            config.extend([
                format!("{server}.url={}", toml_string(url)),
                format!("{server}.bearer_token_env_var={}", toml_string(TOKEN_ENV)),
                format!("{server}.required=true"),
                // The gate is in the system's tools, so codex asks nothing.
                format!("{server}.default_tools_approval_mode=\"approve\""),
            ]);
        }
        if self.trusted {
            config.push(format!(
                "projects={{{}={{trust_level=\"trusted\"}}}}",
                toml_string(&self.working_dir.display().to_string())
            ));
        }
        for value in config {
            args.extend(["-c".into(), value]);
        }
        if let Some(model) = &self.model {
            let (model, effort) = threadlane_core::backend::split_effort(model);
            args.extend(["--model".into(), model.into()]);
            if let Some(effort) = effort {
                args.extend([
                    "-c".into(),
                    format!("model_reasoning_effort={}", toml_string(effort)),
                ]);
            }
        }
        if let Some(schema) = &self.output_schema {
            args.extend(["--output-schema".into(), schema.display().to_string()]);
        }
        if self.ephemeral {
            args.push("--ephemeral".into());
        }
        if self.read_only || self.ephemeral {
            args.push("--ignore-user-config".into());
            for feature in [
                "shell_tool",
                "unified_exec",
                "view_image",
                "apps",
                "plugins",
                "multi_agent",
                "multi_agent_v2",
                "computer_use",
                "image_generation",
                "goals",
                "memories",
            ] {
                args.extend(["--disable".into(), feature.into()]);
            }
        }
        for path in &self.images {
            args.push(format!("--image={}", path.display()));
        }
        if let NativeSession::Resume { id } = session {
            args.push(id.clone());
        }
        // The prompt is read from stdin.
        args.push("-".into());
        args.into_iter().map(OsString::from).collect()
    }

    fn spawn(&self, session: &NativeSession, token: Option<&str>) -> io::Result<Process> {
        let mut command = Command::new(&self.program);
        command
            .args(self.args(session))
            .current_dir(&self.working_dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        if let Some(home) = &self.home {
            command.env("CODEX_HOME", home);
        }
        if let Some(token) = token {
            command.env(TOKEN_ENV, token);
        }
        let mut child = command.spawn()?;
        let (Some(mut stdin), Some(stdout), Some(mut stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            return Err(io::Error::other("codex's pipes were not set up"));
        };
        let prompt = self.prompt.clone();
        let stdin_task = tokio::spawn(async move {
            // Dropping `stdin` at the end closes it, which ends the prompt.
            if let Err(error) = stdin.write_all(prompt.as_bytes()).await {
                tracing::debug!(%error, "could not write the prompt to codex");
            }
        });
        let tail = Arc::new(Mutex::new(Vec::new()));
        let stderr_task = tokio::spawn({
            let tail = Arc::clone(&tail);
            async move {
                let mut chunk = [0u8; 4096];
                loop {
                    match stderr.read(&mut chunk).await {
                        Ok(0) | Err(_) => break,
                        Ok(read) => {
                            let mut tail = tail.lock().expect("lock poisoned");
                            tail.extend_from_slice(&chunk[..read]);
                            let excess = tail.len().saturating_sub(STDERR_TAIL_BYTES);
                            tail.drain(..excess);
                        }
                    }
                }
            }
        });
        Ok(Process {
            child,
            stdout: BufReader::new(stdout),
            stderr: tail,
            stderr_task: Some(stderr_task),
            stdin_task,
        })
    }
}

impl fmt::Debug for Launch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Launch")
            .field("program", &self.program)
            .field("home", &self.home)
            .field("working_dir", &self.working_dir)
            .field("prompt_len", &self.prompt.len())
            .field("model", &self.model)
            .field(
                "appended_instructions_len",
                &self.appended_instructions.len(),
            )
            .field("mcp_url", &self.mcp_url)
            .field("read_only", &self.read_only)
            .field("trusted", &self.trusted)
            .field("output_schema", &self.output_schema)
            .field("ephemeral", &self.ephemeral)
            .finish()
    }
}

/// `value` as a TOML basic string, the form `-c key=value` parses.
pub(crate) fn toml_string(value: &str) -> String {
    // JSON string escapes are TOML's, except that TOML also escapes DEL.
    serde_json::to_string(value)
        .unwrap_or_default()
        .replace('\u{7f}', "\\u007f")
}

/// The deny rules, command prefixes such as `git push`, as a codex execution
/// policy file: one `prefix_rule` per rule that forbids every command
/// starting with those words.
pub fn execution_policy(deny_rules: &[String]) -> String {
    deny_rules
        .iter()
        .map(|rule| {
            let words: Vec<String> = rule.split_whitespace().map(toml_string).collect();
            format!("prefix_rule(pattern = [{}{RULE_SUFFIX}\n", words.join(", "))
        })
        .collect()
}

/// A run's deny rules file. An interrupted run may leave it behind;
/// Git checkpoints also exclude recognized, untracked runtime rules, and
/// the path is listed in the clone's `info/exclude` so the agent's own
/// commits leave it out too (#838).
#[derive(Debug)]
pub(crate) struct RulesFile(PathBuf);

impl RulesFile {
    pub(crate) async fn write(working_dir: &Path, deny_rules: &[String]) -> io::Result<Self> {
        // Reject an indexed path even if its checkout is missing or looks generated.
        // Plain task directories are also supported and do not require Git.
        let in_git = working_dir.ancestors().any(|dir| dir.join(".git").exists());
        if in_git {
            let indexed = Command::new("git")
                .current_dir(working_dir)
                .args(["ls-files", "--", RULES_FILE])
                .kill_on_drop(true)
                .output()
                .await?;
            if !indexed.status.success() {
                return Err(io::Error::other(
                    "could not check whether the deny rules path is tracked",
                ));
            }
            if !indexed.stdout.is_empty() {
                return Err(rules_collision());
            }
        }
        for dir in [working_dir.join(".codex"), working_dir.join(".codex/rules")] {
            match std::fs::symlink_metadata(&dir) {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => return Err(rules_collision()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {
                    std::fs::create_dir(&dir)?;
                }
                Err(error) => return Err(error),
            }
        }
        let path = working_dir.join(RULES_FILE);
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_file() => {
                let contents = std::fs::read_to_string(&path)?;
                if !is_generated_rules(&contents) {
                    return Err(rules_collision());
                }
                // Replace only a leftover we recognize, without truncating a hard link.
                std::fs::remove_file(&path)?;
            }
            Ok(_) => return Err(rules_collision()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        use io::Write as _;
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let rules = Self(path);
        file.write_all(execution_policy(deny_rules).as_bytes())?;
        // Only once the file is ours, so a refused run never hides a
        // repository's own file. Best effort: without it the rules still
        // work, but a `git add -A` in the run could commit them.
        if in_git && let Err(error) = exclude_from_git(working_dir).await {
            tracing::warn!(%error, "could not keep the deny rules out of Git");
        }
        Ok(rules)
    }
}

/// Lists [`RULES_FILE`] in the repository's `info/exclude`, shared by all
/// its worktrees, so an agent's own `git add -A` or `git add .` leaves the
/// generated rules out of the task's commits (#838). A tracked file is not
/// affected, and nothing outside this clone changes.
async fn exclude_from_git(working_dir: &Path) -> io::Result<()> {
    let output = Command::new("git")
        .current_dir(working_dir)
        .args(["rev-parse", "--show-prefix", "--git-path", "info/exclude"])
        .kill_on_drop(true)
        .output()
        .await?;
    if !output.status.success() {
        return Err(io::Error::other(
            "could not find the repository's info/exclude",
        ));
    }
    let stdout = String::from_utf8(output.stdout)
        .map_err(|_| io::Error::other("the info/exclude path is not UTF-8"))?;
    let mut lines = stdout.lines();
    let (Some(prefix), Some(exclude)) = (lines.next(), lines.next()) else {
        return Err(io::Error::other("git did not name the info/exclude path"));
    };
    // Anchored, so only this path and not a same-named file elsewhere.
    let pattern = format!("/{}{RULES_FILE}", escape_glob(prefix));
    let path = working_dir.join(exclude);
    let existing = match std::fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if existing.lines().any(|line| line.trim_end() == pattern) {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let separator = if existing.is_empty() || existing.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    use io::Write as _;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)?;
    write!(
        file,
        "{separator}# Threadlane writes this Codex rules file for each run.\n{pattern}\n"
    )
}

/// Escapes gitignore glob syntax, so a directory name matches literally.
fn escape_glob(path: &str) -> String {
    let mut escaped = String::with_capacity(path.len());
    for ch in path.chars() {
        if matches!(ch, '\\' | '*' | '?' | '[' | ']' | '!' | '#') {
            escaped.push('\\');
        }
        escaped.push(ch);
    }
    escaped
}

fn rules_collision() -> io::Error {
    io::Error::new(
        io::ErrorKind::AlreadyExists,
        format!("refusing to overwrite repository content at {RULES_FILE}"),
    )
}

impl Drop for RulesFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        // `.codex/rules`, then `.codex`, only if nothing else is in them.
        let mut dir = self.0.parent();
        for _ in 0..2 {
            match dir {
                Some(path) if std::fs::remove_dir(path).is_ok() => dir = path.parent(),
                _ => break,
            }
        }
    }
}

/// A spawned codex process.
#[derive(Debug)]
struct Process {
    child: Child,
    stdout: BufReader<ChildStdout>,
    stderr: Arc<Mutex<Vec<u8>>>,
    stderr_task: Option<JoinHandle<()>>,
    stdin_task: JoinHandle<()>,
}

impl Process {
    /// Kills the process unless it has already exited, and reaps it.
    async fn kill(&mut self) -> io::Result<()> {
        if self.child.try_wait()?.is_some() {
            return Ok(());
        }
        self.child.start_kill()?;
        match tokio::time::timeout(KILL_WAIT, self.child.wait()).await {
            Ok(status) => status.map(drop),
            Err(_) => Err(io::Error::other("codex did not exit after being killed")),
        }
    }

    /// Waits up to `limit` for the process to exit on its own, then kills it.
    async fn exit_within(&mut self, limit: Duration) -> Option<ExitStatus> {
        if let Ok(Ok(status)) = tokio::time::timeout(limit, self.child.wait()).await {
            return Some(status);
        }
        tracing::debug!("codex did not exit in time; killing it");
        if let Err(error) = self.kill().await {
            tracing::warn!(%error, "could not kill codex");
        }
        None
    }

    async fn stderr_text(&mut self, secret: Option<&str>) -> String {
        if let Some(task) = self.stderr_task.take() {
            let _ = tokio::time::timeout(STDERR_DRAIN, task).await;
        }
        let tail = self.stderr.lock().expect("lock poisoned");
        let text = String::from_utf8_lossy(&tail).trim().to_owned();
        match secret {
            Some(secret) if !secret.is_empty() => text.replace(secret, "<redacted>"),
            _ => text,
        }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        self.stdin_task.abort();
        if let Some(task) = &self.stderr_task {
            task.abort();
        }
    }
}

/// A run of the Codex backend.
pub(crate) struct CodexRun {
    launch: Launch,
    process: Option<Process>,
    parser: StreamParser,
    pending: VecDeque<BackendEvent>,
    /// The line being read. Kept here so a cancelled `next_event` loses nothing.
    line: Vec<u8>,
    done: bool,
    /// When Codex said it had reached a usage limit.
    limit_at: Option<Timestamp>,
    /// Whether a usage limit's reset has been looked for.
    reset_read: bool,
    /// Tells when Codex said what it said, and whether a reset has passed.
    clock: Arc<dyn Clock>,
    server: Option<McpServer>,
    rules: Option<RulesFile>,
    /// Holds a one-shot question's answer schema; removed with the run.
    _scratch: Option<TempDir>,
}

impl fmt::Debug for CodexRun {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CodexRun")
            .field("launch", &self.launch)
            .field("pid", &self.process.as_ref().and_then(|p| p.child.id()))
            .field("pending", &self.pending.len())
            .field("done", &self.done)
            .field("server", &self.server)
            .field("rules", &self.rules)
            .finish_non_exhaustive()
    }
}

impl CodexRun {
    /// Spawns codex for `session`.
    pub(crate) fn start(
        launch: Launch,
        session: &NativeSession,
        server: Option<McpServer>,
        rules: Option<RulesFile>,
        scratch: Option<TempDir>,
        clock: Arc<dyn Clock>,
    ) -> io::Result<Self> {
        let process = launch.spawn(session, server.as_ref().map(McpServer::token))?;
        let resuming = match session {
            NativeSession::Resume { id } => Some(id.clone()),
            NativeSession::Start { .. } => None,
        };
        Ok(Self {
            launch,
            process: Some(process),
            parser: StreamParser::new(resuming),
            pending: VecDeque::new(),
            line: Vec::new(),
            done: false,
            limit_at: None,
            reset_read: false,
            clock,
            server,
            rules,
            _scratch: scratch,
        })
    }

    /// Marks the run ended and removes its deny rules file.
    fn end(&mut self) {
        self.done = true;
        self.rules = None;
    }

    async fn take_line(&mut self) {
        let bytes = mem::take(&mut self.line);
        let events = self.parser.line(&String::from_utf8_lossy(&bytes));
        // Before the wait for the process to exit: a time of day in the
        // message is on this day, whatever day the wait ends on.
        if events
            .iter()
            .any(|event| matches!(event, BackendEvent::UsageLimit { .. }))
        {
            self.limit_at = Some(self.clock.now());
        }
        self.pending.extend(events);
        if !self.parser.ended() {
            return;
        }
        let by_turn = self.parser.ended_by_turn();
        if let Some(process) = self.process.as_mut() {
            if by_turn {
                process.exit_within(EXIT_AFTER_TURN).await;
            } else if let Err(error) = process.kill().await {
                tracing::warn!(%error, "could not kill codex");
            }
        }
        self.end();
    }

    /// Gives a usage limit that is next to be returned its confirmed reset,
    /// if there is one. The event stays queued meanwhile and the mark is set
    /// last, so a cancelled `next_event` loses nothing and looks again.
    async fn read_reset(&mut self) {
        if self.reset_read
            || !matches!(
                self.pending.front(),
                Some(BackendEvent::UsageLimit { resets_at: None })
            )
        {
            return;
        }
        let said = self.parser.limit_said().unwrap_or_default();
        let said_at = self.limit_at.unwrap_or_else(|| self.clock.now());
        let confirmed = crate::reset::confirmed(
            self.launch.home.as_deref(),
            said,
            said_at,
            self.clock.as_ref(),
        )
        .await;
        if let Some(BackendEvent::UsageLimit { resets_at }) = self.pending.front_mut() {
            *resets_at = confirmed;
        }
        self.reset_read = true;
    }

    async fn on_eof(&mut self) {
        // Whatever Codex said, it said before it closed its output.
        let closed_at = self.clock.now();
        let secret = self.server.as_ref().map(|server| server.token().to_owned());
        if let Some(process) = self.process.as_mut() {
            let status = process.exit_within(EXIT_AFTER_EOF).await;
            let stderr = process.stderr_text(secret.as_deref()).await;
            let status =
                status.map_or_else(|| "did not exit".to_owned(), |status| status.to_string());
            let event = self.parser.closed(&stderr, &status);
            if matches!(event, BackendEvent::UsageLimit { .. }) {
                self.limit_at = Some(closed_at);
            }
            self.pending.push_back(event);
        }
        self.end();
    }
}

#[async_trait]
impl BackendRun for CodexRun {
    async fn next_event(&mut self) -> Option<BackendEvent> {
        loop {
            self.read_reset().await;
            if let Some(event) = self.pending.pop_front() {
                return Some(event);
            }
            if self.done {
                return None;
            }
            let Some(process) = self.process.as_mut() else {
                self.end();
                return None;
            };
            match process.stdout.read_until(b'\n', &mut self.line).await {
                Ok(0) if self.line.is_empty() => self.on_eof().await,
                Ok(_) => self.take_line().await,
                Err(error) => {
                    if let Err(error) = process.kill().await {
                        tracing::warn!(%error, "could not kill codex");
                    }
                    self.pending.push_back(BackendEvent::Failed {
                        error: format!("could not read codex's output: {error}"),
                    });
                    self.end();
                }
            }
        }
    }

    // exec reads stdin for its initial prompt only, so fold_in uses the default.
    async fn stop(&mut self) -> Result<(), BackendError> {
        self.end();
        self.pending.clear();
        let killed = match self.process.as_mut() {
            Some(process) => process.kill().await,
            None => Ok(()),
        };
        if let Some(server) = self.server.take() {
            server.shutdown().await;
        }
        killed.map_err(|error| BackendError::Failed(format!("could not stop codex: {error}")))?;
        self.process = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn launch() -> Launch {
        Launch {
            program: "codex".into(),
            home: None,
            working_dir: "/work/app".into(),
            prompt: String::new(),
            images: Vec::new(),
            model: None,
            appended_instructions: String::new(),
            mcp_url: None,
            read_only: false,
            trusted: false,
            output_schema: None,
            ephemeral: false,
        }
    }

    #[test]
    fn images_are_separate_arguments_on_start_and_resume() {
        let mut launch = launch();
        launch.images = vec![
            "/tmp/images here/0.png".into(),
            "/tmp/images here/1.jpg".into(),
        ];
        for session in [
            NativeSession::Start {
                id: "ignored".into(),
            },
            NativeSession::Resume { id: "abc".into() },
        ] {
            let args = launch.args(&session);
            let attach: Vec<_> = args
                .iter()
                .filter_map(|arg| arg.to_str()?.strip_prefix("--image="))
                .collect();
            assert_eq!(attach, ["/tmp/images here/0.png", "/tmp/images here/1.jpg"]);
            assert_eq!(args.last().unwrap(), "-");
        }
    }

    #[test]
    fn minimal_command_lines() {
        let start = launch().args(&NativeSession::Start {
            id: "ignored".into(),
        });
        assert_eq!(
            start,
            [
                "exec",
                "--json",
                "--skip-git-repo-check",
                "-c",
                "sandbox_mode=\"danger-full-access\"",
                "-c",
                "approval_policy=\"never\"",
                "-"
            ]
            .map(OsString::from)
        );
        let resume = launch().args(&NativeSession::Resume { id: "abc".into() });
        assert_eq!(resume[..2], ["exec", "resume"].map(OsString::from));
        assert_eq!(resume[resume.len() - 2..], ["abc", "-"].map(OsString::from));
    }

    #[test]
    fn values_are_toml_strings() {
        assert_eq!(toml_string("a \"b\"\n\\ \u{7f}"), r#""a \"b\"\n\\ \u007f""#);
    }

    #[test]
    fn each_rule_is_a_forbidding_prefix_rule() {
        let file = execution_policy(&["git push".into(), "gh  pr create".into()]);
        let lines: Vec<&str> = file.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(
            lines[0]
                .starts_with(r#"prefix_rule(pattern = ["git", "push"], decision = "forbidden""#)
        );
        assert!(lines[1].starts_with(
            r#"prefix_rule(pattern = ["gh", "pr", "create"], decision = "forbidden""#
        ));
    }

    #[tokio::test]
    async fn the_rules_file_goes_away_with_its_directories_unless_they_hold_more() {
        let dir = tempfile::tempdir().unwrap();
        let rules = RulesFile::write(dir.path(), &["git push".into()])
            .await
            .unwrap();
        assert!(dir.path().join(RULES_FILE).is_file());
        drop(rules);
        assert!(!dir.path().join(".codex").exists());

        std::fs::create_dir_all(dir.path().join(".codex")).unwrap();
        std::fs::write(dir.path().join(".codex/config.toml"), "").unwrap();
        drop(
            RulesFile::write(dir.path(), &["git push".into()])
                .await
                .unwrap(),
        );
        assert!(!dir.path().join(".codex/rules").exists());
        assert!(
            dir.path().join(".codex/config.toml").is_file(),
            "the repository's own file stays"
        );
    }
    #[tokio::test]
    async fn an_agents_own_git_add_leaves_the_rules_out_of_its_commits() {
        let git = threadlane_testkit::git::git;
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--quiet", "--initial-branch", "main"]);
        let exclude = dir.path().join(".git/info/exclude");
        std::fs::create_dir_all(exclude.parent().unwrap()).unwrap();
        std::fs::write(&exclude, "*.log").unwrap();
        let work = dir.path().join("app[1]");
        std::fs::create_dir(&work).unwrap();
        for _ in 0..2 {
            let rules = RulesFile::write(&work, &["git push".into()]).await.unwrap();
            assert!(work.join(RULES_FILE).is_file());
            std::fs::write(work.join("work.txt"), "done\n").unwrap();
            git(dir.path(), &["add", "-A"]);
            assert_eq!(
                git(dir.path(), &["diff", "--cached", "--name-only"]).trim(),
                "app[1]/work.txt"
            );
            drop(rules);
        }
        let patterns = std::fs::read_to_string(&exclude).unwrap();
        assert!(patterns.starts_with("*.log\n"), "{patterns}");

        // A run refused over the repository's own file leaves Git as it was.
        let other = dir.path().join("other");
        std::fs::create_dir_all(other.join(".codex/rules")).unwrap();
        std::fs::write(other.join(RULES_FILE), "# repo-owned rules").unwrap();
        RulesFile::write(&other, &["git push".into()])
            .await
            .unwrap_err();
        assert_eq!(std::fs::read_to_string(&exclude).unwrap(), patterns);
        assert_eq!(
            patterns
                .lines()
                .filter(|line| *line == format!("/app\\[1\\]/{RULES_FILE}"))
                .count(),
            1,
            "listed once: {patterns}"
        );
    }

    #[tokio::test]
    async fn writing_rules_recovers_a_recognizable_leftover_but_not_a_repo_collision() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(RULES_FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, execution_policy(&["echo previous".into()])).unwrap();
        let expected = execution_policy(&["echo fixture".into()]);
        let rules = RulesFile::write(dir.path(), &["echo fixture".into()])
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
        drop(rules);
        assert!(!path.exists());

        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, "# repo-owned rules").unwrap();
        let error = RulesFile::write(dir.path(), &["echo fixture".into()])
            .await
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "# repo-owned rules"
        );

        let git = threadlane_testkit::git::git;
        git(dir.path(), &["init", "--quiet", "--initial-branch", "main"]);
        std::fs::write(&path, &expected).unwrap();
        git(dir.path(), &["add", "--", RULES_FILE]);
        let error = RulesFile::write(dir.path(), &["echo other".into()])
            .await
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);
        std::fs::remove_file(&path).unwrap();
        let error = RulesFile::write(dir.path(), &["echo other".into()])
            .await
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
        assert!(!path.exists());
    }

    /// A clock that reads `from` when made and moves on in real time.
    #[derive(Debug)]
    struct Moving {
        from: Timestamp,
        made: std::time::Instant,
    }

    impl Clock for Moving {
        fn now(&self) -> Timestamp {
            self.from + self.made.elapsed()
        }

        fn sleep_until(&self, deadline: Timestamp) -> threadlane_core::time::Sleep {
            Box::pin(tokio::time::sleep(deadline.saturating_since(self.now())))
        }
    }

    /// The last event of a run of a codex that says `limit` as its turn
    /// fails and takes `exit_after` seconds to exit, on a clock that reads
    /// `from` as it starts.
    async fn limit_read(limit: &str, exit_after: u32, from: Timestamp) -> Option<BackendEvent> {
        let dir = tempfile::tempdir().unwrap();
        let program = dir.path().join("codex");
        threadlane_testkit::script::write_executable(
            &program,
            &format!(
                "#!/bin/sh\ncat > /dev/null\ncat <<'LINES'\n{}\n{}\nLINES\nsleep {exit_after}\nexit 1\n",
                serde_json::json!({"type": "thread.started", "thread_id": "t"}),
                serde_json::json!({"type": "turn.failed", "error": {"message": limit}}),
            ),
        );
        let launch = Launch {
            program,
            // No login, so no usage read over the network.
            home: Some(dir.path().join("no-login")),
            working_dir: dir.path().to_owned(),
            ..launch()
        };
        let session = NativeSession::Start { id: String::new() };
        let clock = Arc::new(Moving {
            from,
            made: std::time::Instant::now(),
        });
        let mut run = CodexRun::start(launch, &session, None, None, None, clock).unwrap();
        let mut last = None;
        while let Some(event) = run.next_event().await {
            last = Some(event);
        }
        last
    }

    #[tokio::test]
    async fn a_time_of_day_said_before_midnight_is_on_that_day_after_the_exit_wait() {
        // Codex runs in this machine's zone; without one it states nothing.
        let Ok(zone) = jiff::tz::TimeZone::try_system() else {
            return;
        };
        let local = |text: &str| {
            let local: jiff::civil::DateTime = text.parse().unwrap();
            let instant = zone.to_ambiguous_timestamp(local).compatible().unwrap();
            Timestamp::from_millis(instant.as_millisecond())
        };
        let said = "You've hit your usage limit. Try again at 12:05 AM.";
        // Said just before midnight, and Codex exits seconds after it:
        // this morning's 12:05 has passed, so the fallback cooldown, not a
        // wait until tomorrow's.
        assert_eq!(
            limit_read(said, 3, local("2026-12-09T23:59:58.500")).await,
            Some(BackendEvent::UsageLimit { resets_at: None })
        );
        // Said after midnight, the same words are minutes away.
        assert_eq!(
            limit_read(said, 0, local("2026-12-10T00:00:05")).await,
            Some(BackendEvent::UsageLimit {
                resets_at: Some(local("2026-12-10T00:06:00"))
            })
        );
    }
}
