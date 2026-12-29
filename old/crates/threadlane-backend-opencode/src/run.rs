use crate::{Profile, failed, spawn_error};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::{collections::VecDeque, fmt, process::Stdio, time::Duration};
use threadlane_core::backend::{BackendError, BackendEvent as Event, BackendRun};
use threadlane_core::time::{Clock, SystemClock};
use threadlane_mcp::SERVER_NAME;
use tokio::{
    io::{AsyncBufReadExt, BufReader, Lines},
    process::{Child, ChildStdout, Command},
};

/// An OpenCode `error` row as a backend error.
pub(super) fn row_error(error: &Value) -> BackendError {
    let kind = error["type"].as_str().unwrap_or("");
    let message = error["message"].as_str().unwrap_or("OpenCode run failed");
    let lower = format!("{kind} {message}").to_lowercase();
    // shortcut: matched on wording besides HTTP 429; upgrade when OpenCode reports a code.
    if error["status"] == 429
        || [
            "rate limit",
            "rate-limit",
            "quota",
            "usage limit",
            "free-limit",
            "insufficient credit",
        ]
        .iter()
        .any(|s| lower.contains(s))
    {
        BackendError::UsageLimit {
            resets_at: error["retryAfterMs"]
                .as_u64()
                .map(|ms| SystemClock.now() + Duration::from_millis(ms)),
        }
    } else {
        failed(message)
    }
}

/// A resumed session that does not exist on this machine.
pub(super) struct Missing(pub(super) bool);

impl fmt::Debug for Missing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OpencodeMissingSession")
    }
}

#[async_trait]
impl BackendRun for Missing {
    async fn next_event(&mut self) -> Option<Event> {
        (!std::mem::replace(&mut self.0, true)).then_some(Event::SessionMissing)
    }
    async fn stop(&mut self) -> Result<(), BackendError> {
        self.0 = true;
        Ok(())
    }
}

pub(super) struct Run {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    _profile: Profile,
    started: bool,
    last_text: Option<String>,
    usage: (u64, u64, f64),
    pending: VecDeque<Event>,
    done: bool,
}

impl fmt::Debug for Run {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OpencodeRun")
            .field("pid", &self.child.id())
            .finish_non_exhaustive()
    }
}

impl Run {
    pub(super) fn start(mut cmd: Command, profile: Profile) -> Result<Self, BackendError> {
        let mut child = cmd
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(spawn_error)?;
        let lines = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| failed("missing opencode stdout"))?,
        )
        .lines();
        Ok(Self {
            child,
            lines,
            _profile: profile,
            started: false,
            last_text: None,
            usage: (0, 0, 0.0),
            pending: VecDeque::new(),
            done: false,
        })
    }

    /// Reads the run to its end and returns its last assistant text.
    pub(super) async fn final_text(&mut self) -> Result<Option<String>, BackendError> {
        loop {
            match self.read().await? {
                Event::Finished { final_text, .. } => return Ok(final_text),
                Event::Failed { error } => return Err(failed(error)),
                _ => {}
            }
        }
    }

    async fn read(&mut self) -> Result<Event, BackendError> {
        loop {
            if let Some(event) = self.pending.pop_front() {
                return Ok(event);
            }
            let Some(line) = self.lines.next_line().await.map_err(failed)? else {
                let status = self.child.wait().await.map_err(failed)?;
                if !status.success() {
                    return Err(failed(format!("opencode exited with {status}")));
                }
                let (input, output, cost) = self.usage;
                return Ok(Event::Finished {
                    final_text: self.last_text.take(),
                    usage: json!({"input_tokens": input, "output_tokens": output, "cost": cost}),
                });
            };
            // OpenCode may print log lines; only JSON rows are events.
            let Ok(row) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if !self.started
                && let Some(id) = row["sessionID"].as_str().filter(|id| !id.is_empty())
            {
                self.started = true;
                self.pending.push_back(Event::SessionStarted {
                    native_session_id: id.to_owned(),
                });
            }
            let part = &row["part"];
            match row["type"].as_str() {
                Some("text") => {
                    if let Some(text) = part["text"].as_str().filter(|t| !t.is_empty()) {
                        self.last_text = Some(text.to_owned());
                        self.pending.push_back(Event::Text { text: text.into() });
                    }
                }
                Some("tool_use") => {
                    let state = &part["state"];
                    let is_error = state["status"] == "error";
                    let name = part["tool"].as_str().unwrap_or("tool");
                    let prefix = format!("{SERVER_NAME}_");
                    let call_id = part["id"]
                        .as_str()
                        .or_else(|| part["callID"].as_str())
                        .map(str::to_owned);
                    self.pending.push_back(Event::ToolUse {
                        call_id: call_id.clone(),
                        name: name.strip_prefix(&prefix).unwrap_or(name).into(),
                        input: state["input"].clone(),
                    });
                    self.pending.push_back(Event::ToolResult {
                        call_id,
                        output: state[if is_error { "error" } else { "output" }].clone(),
                        is_error,
                    });
                }
                Some("step_finish") => {
                    let tokens = &part["tokens"];
                    self.usage.0 += tokens["input"].as_u64().unwrap_or(0);
                    self.usage.1 += tokens["output"].as_u64().unwrap_or(0);
                    self.usage.2 += part["cost"].as_f64().unwrap_or(0.0);
                }
                Some("error") => return Err(row_error(&row["error"])),
                _ => {}
            }
        }
    }
}

#[async_trait]
impl BackendRun for Run {
    async fn next_event(&mut self) -> Option<Event> {
        if self.done {
            return None;
        }
        let event = match self.read().await {
            Ok(event) => event,
            Err(BackendError::UsageLimit { resets_at }) => Event::UsageLimit { resets_at },
            Err(error) => Event::Failed {
                error: error.to_string(),
            },
        };
        if event.is_terminal() {
            let _ = self.stop().await;
        }
        Some(event)
    }
    async fn stop(&mut self) -> Result<(), BackendError> {
        self.done = true;
        self.child.kill().await.map_err(failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_free_limit_waits_for_opencodes_retry_time() {
        let error = json!({"type":"provider.free-limit","message":"Free usage limit reached.","status":429,"retryAfterMs":8_244_000});
        assert!(matches!(
            row_error(&error),
            BackendError::UsageLimit { resets_at: Some(_) }
        ));
        assert!(matches!(
            row_error(&json!({"type":"provider.no-route","message":"Model unavailable"})),
            BackendError::Failed(_)
        ));
    }
}
